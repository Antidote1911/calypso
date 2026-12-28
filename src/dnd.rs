//! Glisser-déposer avec les autres applications sous Wayland. winit ne le
//! propose pas : une file d'événements à part partage sa connexion.
//!
//! Un fil dédié lit cette file. Il ne touche jamais à l'interface : il dépose
//! des nouvelles dans un canal et réveille la fenêtre.
use super::*;
use eframe::egui::Pos2;
use raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle};
use std::io::{Read, Write};
use std::os::fd::AsFd;
use std::os::unix::net::UnixStream;
use wayland_client::backend::{Backend, ObjectId};
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::{
    wl_data_device::{self, WlDataDevice},
    wl_data_device_manager::{DndAction, WlDataDeviceManager},
    wl_data_offer::{self, WlDataOffer},
    wl_data_source::{self, WlDataSource},
    wl_pointer::{self, WlPointer},
    wl_registry::WlRegistry,
    wl_seat::WlSeat,
    wl_surface::WlSurface,
};
use wayland_client::{
    Connection, Dispatch, Proxy, QueueHandle, WEnum, delegate_noop, event_created_child,
};

const LIST: &str = "text/uri-list";

pub enum News {
    /// Position dans la fenêtre, en points du bureau.
    Over(f32, f32),
    /// Fichiers survolant la fenêtre.
    Files(Vec<PathBuf>),
    Left,
    /// Lâchés ici ; vrai si un déplacement est demandé.
    Dropped(bool),
    /// Notre propre glisser est terminé.
    Finished,
}
enum Order {
    Start(Vec<PathBuf>),
    Stop,
}
pub struct Link {
    news: mpsc::Receiver<News>,
    orders: mpsc::Sender<Order>,
    wake: UnixStream,
    thread: Option<std::thread::JoinHandle<()>>,
    /// Fichiers partis d'ici.
    outgoing: Option<Vec<PathBuf>>,
    /// Le relâchement du bouton n'arrivera jamais : il faut le simuler.
    release: bool,
    pointer: Pos2,
    /// Fichiers et relâchement reçus dans le désordre.
    dropped: Option<bool>,
    holding: bool,
    /// Le pointeur du glisser est au-dessus de la fenêtre.
    inside: bool,
    /// L'autre application demande un déplacement pour le dépôt en cours.
    pub moving: bool,
}

struct State {
    ctx: Context,
    news: mpsc::Sender<News>,
    seat: WlSeat,
    manager: WlDataDeviceManager,
    device: WlDataDevice,
    surface: ObjectId,
    /// Dernier appui : il autorise le début d'un glisser.
    serial: u32,
    types: Vec<String>,
    offer: Option<WlDataOffer>,
    action: DndAction,
    /// Le glisser en cours vient de Calypso.
    own: bool,
}
impl State {
    fn tell(&self, news: News) {
        let _ = self.news.send(news);
        self.ctx.request_repaint();
    }
    fn start(&mut self, files: &[PathBuf], conn: &Connection, queue: &QueueHandle<Self>) {
        let Ok(surface) = WlSurface::from_id(conn, self.surface.clone()) else {
            self.tell(News::Finished);
            return;
        };
        let source = self
            .manager
            .create_data_source(queue, linux::uri_list(files));
        source.offer(LIST.into());
        source.offer("text/plain;charset=utf-8".into());
        if source.version() >= 3 {
            source.set_actions(DndAction::Copy | DndAction::Move);
        }
        self.device
            .start_drag(Some(&source), &surface, None, self.serial);
        self.own = true;
    }
    /// Demande la liste des fichiers ; elle se lit dans un autre fil, car
    /// l'autre application peut tarder.
    fn read(&self, offer: &WlDataOffer, conn: &Connection) {
        let Ok((mut reader, writer)) = std::io::pipe() else {
            return;
        };
        offer.receive(LIST.into(), writer.as_fd());
        let _ = conn.flush();
        drop(writer);
        let (news, ctx) = (self.news.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let mut text = String::new();
            if (&mut reader)
                .take(16 << 20)
                .read_to_string(&mut text)
                .is_err()
            {
                return;
            }
            let files: Vec<_> = text
                .lines()
                .filter(|l| !l.starts_with('#'))
                .filter_map(linux::from_uri)
                .filter(|p| p.is_absolute() && p.file_name().is_some())
                .collect();
            let _ = news.send(News::Files(files));
            ctx.request_repaint();
        });
    }
    fn forget(&mut self) {
        if let Some(offer) = self.offer.take() {
            offer.destroy();
        }
        self.action = DndAction::empty();
    }
}

impl Dispatch<WlRegistry, GlobalListContents> for State {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: <WlRegistry as Proxy>::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}
delegate_noop!(State: ignore WlSeat);
delegate_noop!(State: ignore WlSurface);
delegate_noop!(State: WlDataDeviceManager);
impl Dispatch<WlPointer, ()> for State {
    fn event(
        state: &mut Self,
        _: &WlPointer,
        event: wl_pointer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_pointer::Event::Button {
            serial,
            state: WEnum::Value(wl_pointer::ButtonState::Pressed),
            ..
        } = event
        {
            state.serial = serial;
        }
    }
}
impl Dispatch<WlDataDevice, ()> for State {
    fn event(
        state: &mut Self,
        _: &WlDataDevice,
        event: wl_data_device::Event,
        _: &(),
        conn: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use wl_data_device::Event::*;
        match event {
            // Les types suivent dans des événements de cette offre.
            DataOffer { .. } => state.types.clear(),
            Enter {
                serial,
                surface,
                x,
                y,
                id: Some(offer),
            } => {
                state.forget();
                if surface.id() != state.surface || !state.types.iter().any(|t| t == LIST) {
                    offer.accept(serial, None);
                    offer.destroy();
                    return;
                }
                offer.accept(serial, Some(LIST.into()));
                if offer.version() >= 3 {
                    offer.set_actions(DndAction::Copy | DndAction::Move, DndAction::Copy);
                }
                if !state.own {
                    state.read(&offer, conn);
                }
                state.offer = Some(offer);
                state.tell(News::Over(x as f32, y as f32));
            }
            Motion { x, y, .. } if state.offer.is_some() => {
                state.tell(News::Over(x as f32, y as f32));
            }
            Leave if state.offer.is_some() => {
                state.forget();
                state.tell(News::Left);
            }
            Drop => {
                if let Some(offer) = &state.offer {
                    if offer.version() >= 3 && !state.action.is_empty() {
                        offer.finish();
                    }
                    let moving = state.action == DndAction::Move;
                    state.forget();
                    state.tell(News::Dropped(moving));
                }
            }
            Selection { id: Some(offer) } => offer.destroy(),
            _ => {}
        }
    }
    event_created_child!(State, WlDataDevice, [
        wl_data_device::EVT_DATA_OFFER_OPCODE => (WlDataOffer, ()),
    ]);
}
impl Dispatch<WlDataOffer, ()> for State {
    fn event(
        state: &mut Self,
        _: &WlDataOffer,
        event: wl_data_offer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_data_offer::Event::Offer { mime_type } => state.types.push(mime_type),
            wl_data_offer::Event::Action {
                dnd_action: WEnum::Value(action),
            } => state.action = action,
            _ => {}
        }
    }
}
impl Dispatch<WlDataSource, String> for State {
    fn event(
        state: &mut Self,
        source: &WlDataSource,
        event: wl_data_source::Event,
        list: &String,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use wl_data_source::Event::*;
        match event {
            Send { mime_type, fd } => {
                let list = list.clone();
                // Ni un lecteur lent ni une extraction ne doivent bloquer la file.
                std::thread::spawn(move || {
                    let paths: Vec<_> = list
                        .lines()
                        .filter_map(linux::from_uri)
                        .map(|p| vault::fetch(&p).unwrap_or(p))
                        .collect();
                    let text = if mime_type == LIST {
                        linux::uri_list(&paths)
                    } else {
                        let names = paths.iter().map(|p| p.display().to_string());
                        names.collect::<Vec<_>>().join("\n")
                    };
                    let _ = std::fs::File::from(fd).write_all(text.as_bytes());
                });
            }
            Cancelled | DndFinished => {
                source.destroy();
                state.own = false;
                state.tell(News::Finished);
            }
            // Avant la version 3, aucune fin n'est annoncée après le dépôt.
            DndDropPerformed if source.version() < 3 => state.tell(News::Finished),
            _ => {}
        }
    }
}

fn connect(
    cc: &eframe::CreationContext<'_>,
    news: mpsc::Sender<News>,
) -> Option<(Connection, wayland_client::EventQueue<State>, State)> {
    let RawDisplayHandle::Wayland(display) = cc.display_handle().ok()?.as_raw() else {
        return None;
    };
    let RawWindowHandle::Wayland(window) = cc.window_handle().ok()?.as_raw() else {
        return None;
    };
    // SAFETY : winit garde la connexion et la surface jusqu'à la fermeture, et
    // `Link::stop` termine le fil avant.
    let (backend, surface) = unsafe {
        (
            Backend::from_foreign_display(display.display.as_ptr().cast()),
            ObjectId::from_ptr(WlSurface::interface(), window.surface.as_ptr().cast()).ok()?,
        )
    };
    let conn = Connection::from_backend(backend);
    let (globals, queue) = registry_queue_init::<State>(&conn).ok()?;
    let handle = queue.handle();
    let seat: WlSeat = globals.bind(&handle, 1..=5, ()).ok()?;
    let manager: WlDataDeviceManager = globals.bind(&handle, 1..=3, ()).ok()?;
    let device = manager.get_data_device(&seat, &handle, ());
    seat.get_pointer(&handle, ());
    let state = State {
        ctx: cc.egui_ctx.clone(),
        news,
        seat,
        manager,
        device,
        surface,
        serial: 0,
        types: vec![],
        offer: None,
        action: DndAction::empty(),
        own: false,
    };
    Some((conn, queue, state))
}
fn run(
    conn: Connection,
    mut queue: wayland_client::EventQueue<State>,
    mut state: State,
    orders: mpsc::Receiver<Order>,
    mut wake: UnixStream,
) {
    use rustix::event::{PollFd, PollFlags, poll};
    let handle = queue.handle();
    loop {
        if queue.dispatch_pending(&mut state).is_err() {
            return;
        }
        while let Ok(order) = orders.try_recv() {
            match order {
                Order::Start(files) => state.start(&files, &conn, &handle),
                Order::Stop => {
                    state.forget();
                    if state.device.version() >= 2 {
                        state.device.release();
                    }
                    if state.seat.version() >= 5 {
                        state.seat.release();
                    }
                    let _ = conn.flush();
                    return;
                }
            }
        }
        let _ = conn.flush();
        let Some(guard) = queue.prepare_read() else {
            continue;
        };
        let ready = {
            let fd = guard.connection_fd();
            let mut fds = [
                PollFd::new(&fd, PollFlags::IN),
                PollFd::new(&wake, PollFlags::IN),
            ];
            if poll(&mut fds, None).is_err() {
                continue;
            }
            fds.each_ref().map(|f| f.revents())
        };
        if ready[0].contains(PollFlags::IN) {
            let _ = guard.read();
        } else {
            drop(guard);
            if ready[0].intersects(PollFlags::ERR | PollFlags::HUP) {
                return;
            }
        }
        if !ready[1].is_empty() {
            let _ = wake.read(&mut [0; 64]);
        }
    }
}

impl Link {
    /// Rien sous X11 : winit y reçoit déjà les fichiers.
    pub fn new(cc: &eframe::CreationContext<'_>) -> Option<Self> {
        let (tx, news) = mpsc::channel();
        let (conn, queue, state) = connect(cc, tx)?;
        let (orders, rx) = mpsc::channel();
        let (wake, other) = UnixStream::pair().ok()?;
        wake.set_nonblocking(true).ok()?;
        let thread = std::thread::spawn(move || run(conn, queue, state, rx, other));
        Some(Self {
            news,
            orders,
            wake,
            thread: Some(thread),
            outgoing: None,
            release: false,
            pointer: Pos2::ZERO,
            dropped: None,
            holding: false,
            inside: false,
            moving: false,
        })
    }
    fn order(&mut self, order: Order) {
        let _ = self.orders.send(order);
        let _ = self.wake.write(&[1]);
    }
    /// À appeler avant que winit ne ferme la connexion.
    pub fn stop(&mut self) {
        self.order(Order::Stop);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
    /// Un glisser commencé dans une liste devient aussitôt celui du bureau. Il
    /// revient par le même chemin que ceux des autres applications. Le bouton
    /// droit reste interne, pour le menu de dépôt.
    pub fn hand_over(&mut self, ctx: &Context) {
        if self.outgoing.is_some() || self.holding || !ctx.input(|i| i.pointer.primary_down()) {
            return;
        }
        if let Some(files) = egui::DragAndDrop::payload::<Vec<PathBuf>>(ctx) {
            egui::DragAndDrop::clear_payload(ctx);
            self.order(Order::Start(files.to_vec()));
            self.outgoing = Some(files.to_vec());
            self.release = true;
            ctx.request_repaint();
        }
    }
    /// Traduit les nouvelles en gestes ordinaires : chaque cible de dépôt de
    /// l'interface les comprend sans rien savoir de Wayland.
    pub fn feed(&mut self, ctx: &Context, input: &mut egui::RawInput) {
        let button = |pos, modifiers| egui::Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed: false,
            modifiers,
        };
        if std::mem::take(&mut self.release) {
            input
                .events
                .push(button(Pos2::new(-10., -10.), Modifiers::NONE));
            input.events.push(egui::Event::PointerGone);
        }
        while let Ok(news) = self.news.try_recv() {
            match news {
                News::Over(x, y) => {
                    self.pointer = Pos2::new(x, y) / ctx.zoom_factor();
                    self.inside = true;
                    if !self.holding
                        && let Some(files) = &self.outgoing
                    {
                        egui::DragAndDrop::set_payload(ctx, files.clone());
                        self.holding = true;
                    }
                    input.events.push(egui::Event::PointerMoved(self.pointer));
                }
                // Une liste arrivée après le départ du pointeur est périmée.
                News::Files(files) if self.inside && !files.is_empty() => {
                    egui::DragAndDrop::set_payload(ctx, files);
                    self.holding = true;
                }
                News::Files(_) => self.dropped = None,
                News::Left => {
                    egui::DragAndDrop::clear_payload(ctx);
                    self.holding = false;
                    self.inside = false;
                    input.events.push(egui::Event::PointerGone);
                }
                News::Dropped(moving) => self.dropped = Some(moving),
                News::Finished => self.outgoing = None,
            }
        }
        if self.holding
            && let Some(moving) = self.dropped.take()
        {
            self.holding = false;
            self.inside = false;
            self.moving = moving;
            input.events.push(egui::Event::PointerMoved(self.pointer));
            input.events.push(button(self.pointer, Modifiers::NONE));
        }
    }
}
