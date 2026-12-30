mod actions;
mod archives;
mod attributes;
mod backup;
mod bars;
mod barview;
mod bundles;
mod button;
mod commands;
mod custom;
mod customize;
mod daemon;
mod desktop;
mod dialogs;
mod dnd;
mod general;
mod groups;
mod instances;
mod jobs;
mod journal;
mod keys;
mod kinds;
mod lasso;
mod linux;
mod look;
mod menus;
mod metadata;
mod mime;
mod network;
mod packed;
mod reader;
mod recipe;
mod rename;
mod script;
mod search;
mod session;
mod sieve;
mod status;
mod studio;
mod sync;
mod utility;
use crate::lang::t;
use dialogs::Output;
use jobs::{Job, Queue};
use operations::Special;
use search::Scope;
use utility::{Tool, Utility};
mod clause;
mod coded;
mod columns;
mod engine;
mod exotic;
mod files;
mod formats;
mod labels;
mod lang;
mod launchers;
mod navigate;
mod opener;
mod operations;
mod order;
mod pattern;
mod photo;
mod pick;
mod places;
mod plan;
mod preferences;
mod properties;
mod tabs;
mod target;
mod themes;
mod thumbcache;
mod thumbnails;
mod tips;
mod tools;
mod tree;
mod typing;
mod vault;
mod video;
use launchers::{Launcher, Toolbar};
use preferences::{Preferences, View};
mod view;
mod widgets;

use eframe::egui::{self, *};
use files::*;
use groups::GroupBy;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant};

fn app_icon() -> egui::IconData {
    let tree = resvg::usvg::Tree::from_data(
        include_bytes!("../packaging/calypso.svg"),
        &Default::default(),
    )
    .expect("Icône intégrée");
    let mut surface = resvg::tiny_skia::Pixmap::new(128, 128).unwrap();
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::identity(),
        &mut surface.as_mut(),
    );
    let rgba = surface
        .pixels()
        .iter()
        .flat_map(|pixel| {
            let p = pixel.demultiply();
            [p.red(), p.green(), p.blue(), p.alpha()]
        })
        .collect();
    egui::IconData {
        rgba,
        width: 128,
        height: 128,
    }
}

fn is_root() -> bool {
    rustix::process::geteuid().is_root()
}

fn window_title() -> &'static str {
    if is_root() {
        "Calypso [ROOT]"
    } else {
        "Calypso"
    }
}

fn main() -> eframe::Result<()> {
    // Appelé par ssh-add pour la phrase d'une clé.
    if network::askpass() {
        return Ok(());
    }
    match std::env::args_os()
        .nth(1)
        .as_deref()
        .and_then(|s| s.to_str())
    {
        Some("--liste-commandes" | "--list-commands") => {
            use std::io::Write;
            let mut out = std::io::stdout().lock();
            for c in commands::list() {
                if writeln!(out, "{}\t{}\t{}", c.label, c.key, c.id).is_err() {
                    break;
                }
            }
            return Ok(());
        }
        Some(daemon::ARG) => {
            if let Err(e) = daemon::run() {
                eprintln!("Calypso · veille · {e}");
            }
            return Ok(());
        }
        Some("--version" | "-V") => {
            println!("Calypso {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        Some("--help" | "-h") => {
            println!(
                "Calypso · gestionnaire de fichiers Linux\n\ncalypso [dossier-source] [dossier-destination]\n\nSans argument, la session précédente est restaurée si cette option est activée.\nF1 affiche les raccourcis dans l’application.\n--liste-commandes affiche les noms pour les scripts."
            );
            return Ok(());
        }
        _ => (),
    }
    let launch = instances::Launch::read(std::env::args_os().skip(1));
    if instances::hand_over(&launch) {
        return Ok(());
    }
    let opts = eframe::NativeOptions {
        clipboard_shortcuts: false,
        viewport: ViewportBuilder::default()
            .with_title(window_title())
            .with_inner_size([1320., 775.])
            .with_min_inner_size([780., 440.])
            .with_icon(app_icon())
            .with_app_id("calypso"),
        ..Default::default()
    };
    eframe::run_native(
        "Calypso",
        opts,
        Box::new(move |cc| {
            let mut app = Calypso::new(&cc.egui_ctx, launch);
            app.link = dnd::Link::new(cc);
            app.event_script("demarrage");
            Ok(Box::new(app))
        }),
    )
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
enum LayoutMode {
    Single,
    #[default]
    Vertical,
    Horizontal,
}

struct Pane {
    tabs: Vec<Tab>,
    current: usize,
    view: View,
    side: u16,
    /// Places calculées au dernier affichage.
    plan: plan::Plan,
    /// Présentation à retrouver en sortant d'un dossier au format enregistré.
    base: Option<preferences::FolderFormat>,
    worn: Option<(PathBuf, preferences::FolderFormat)>,
    /// D'où vient le format actif.
    origin: String,
    judge: bool,
    layout: Vec<columns::Shown>,
    address: Option<String>,
}
impl Pane {
    fn new(path: PathBuf, view: View, side: u16) -> Self {
        Self {
            tabs: vec![Tab::new(path)],
            current: 0,
            view,
            side,
            plan: Default::default(),
            base: None,
            worn: None,
            origin: String::new(),
            judge: false,
            layout: columns::standard(),
            address: None,
        }
    }
    fn tab(&self) -> &Tab {
        &self.tabs[self.current]
    }
    fn tab_mut(&mut self) -> &mut Tab {
        &mut self.tabs[self.current]
    }
}

enum Event {
    Bin(Result<Vec<trash::TrashItem>, String>),
    Chunk(u64, Vec<Entry>),
    Reading(u64),
    Patch(u64, BTreeSet<PathBuf>, Result<Listing, String>),
    Read(u64, Result<Listing, String>),
    Tree(u64, PathBuf, Result<Vec<PathBuf>, String>),
    Done(u64, Result<jobs::Report, String>),
    Compared(u64, Result<sync::Plan, String>),
    Sizes(u64, Result<BTreeMap<PathBuf, u64>, String>),
    OpenError(String),
    Association(String, String, Result<(), String>),
    /// Seconde image à comparer.
    Second(PathBuf, Result<egui::ColorImage, String>),
    /// Montage distant refait, ou non.
    Linked(PathBuf, Result<(), String>),
    /// Coordonnées lues dans une photo.
    Place(PathBuf, Option<photo::Place>),
    Remote(instances::Call, mpsc::Sender<String>),
    /// Fichier, page, nombre de pages, plus grand côté demandé.
    Preview(PathBuf, usize, usize, u32, Result<Preview, String>),
}
/// Une collection et ses sous-collections, nommées « parent/enfant ».
fn collection(all: &BTreeMap<String, Vec<PathBuf>>, label: &str) -> Vec<PathBuf> {
    let under = format!("{label}/");
    let found: BTreeSet<_> = all
        .iter()
        .filter(|(n, _)| *n == label || n.starts_with(&under))
        .flat_map(|(_, p)| p)
        .collect();
    found.into_iter().cloned().collect()
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Shelf {
    Layouts,
    Collections,
    Searches,
    Groups,
    Styles,
}
enum Content {
    Image(TextureHandle),
    Movie(video::Player),
    Text(String),
    Reader(Box<reader::Reader>),
    Message(String),
}
#[derive(Default)]
struct Viewer {
    page: usize,
    pages: usize,
    /// Plus grand côté demandé pour l'image affichée.
    edge: u32,
    requested: Option<PathBuf>,
    loading: bool,
    current: Option<Content>,
    signature: Option<(u64, Option<std::time::SystemTime>)>,
    /// Images d'une animation, leur durée, et début de la lecture.
    frames: Vec<(TextureHandle, Duration)>,
    since: Option<Instant>,
}
impl Viewer {
    /// Image de l'animation à cet instant, et temps avant la suivante.
    fn frame(&self) -> Option<(TextureHandle, Duration)> {
        let total: Duration = self.frames.iter().map(|f| f.1).sum();
        let mut at = self.since?.elapsed().as_millis() % total.as_millis().max(1);
        for (texture, time) in &self.frames {
            if at < time.as_millis() {
                let left = time.as_millis() - at;
                return Some((texture.clone(), Duration::from_millis(left as u64)));
            }
            at -= time.as_millis();
        }
        None
    }
}
enum Dialog {
    Properties(Box<properties::Properties>),
    General(Box<general::Editor>),
    Grouping,
    Studio(Box<custom::Editor>),
    Hex(Box<metadata::Hex>),
    Network(Box<network::Network>),
    Browse(Box<packed::Browser>),
    Bin(linux::Bin),
    Window(Box<operations::Window>),
    Launchers(Box<launchers::Editor>),
    Batch(Box<rename::Batch>),
    Sync,
    Library(Shelf),
    Settings(Box<keys::Editor>),
    Pick(pick::Picker),
    Palette(String),
    Mark(preferences::Mark),
    Confirm(Request, bool),
    Notice(String, String),
}
#[derive(Clone, PartialEq)]
enum Action {
    General,
    OpenDefault,
    RunFile,
    /// Visionneuse intégrée, quel que soit le réglage du double-clic.
    Watch,
    /// Sélection ouverte avec ce fichier `.desktop`.
    OpenApp(PathBuf),
    OpenEach,
    Group(GroupBy),
    FlipGroups,
    FoldGroups(bool),
    SortManual,
    ForgetOrder,
    /// Fichiers posés avant ce rang, dans l'ordre libre.
    Reorder(Vec<PathBuf>, usize),
    GroupDialog,
    Floating,
    Studio,
    EditBars,
    Execute(String),
    RunSteps(String),
    Sift(Box<sieve::Sieve>),
    /// Vide les filtres par nom et par type.
    ShowAll,
    /// Disposition enregistrée.
    Restore(String),
    OpenPicked,
    /// Onglet désigné : verrouiller, dupliquer, fermer les autres, fermer.
    OnTab(u8),
    NewWindow,
    /// Visionneuse à part, qui suit ou non la sélection.
    ViewerWindow(bool),
    QuickLook,
    ComparePhotos,
    KeepPhoto,
    JoinParts,
    FileTypes,
    Desktop,
    Wallpaper,
    Print,
    Locate,
    Unfold(u8),
    FolderIcon,
    /// Fichiers lâchés dans le vide d'une barre.
    OnBar(String, Vec<PathBuf>),
    /// Lance l'action avec ces fichiers pour sélection.
    With(Vec<PathBuf>, Box<Action>),
    On(target::On),
    LaunchWith(Box<Launcher>, Vec<PathBuf>),
    Hex,
    Metadata,
    Network,
    Browse,
    Bin,
    DualTree,
    NavLock,
    Open,
    Expand(PathBuf),
    SaveFormat,
    ClearFormat,
    PinFormat,
    EditFormat,
    ToggleColumn(Column),
    Pick(pick::Pick),
    CopyCells(bool),
    Palette,
    /// Pas dans l'historique : négatif vers l'arrière.
    Jump(isize),
    MoveTab(usize, usize, usize, usize),
    Results(Scope),
    Flat(bool),
    Normal,
    Reveal,
    Tool(Tool),
    SizeFolders,
    Batch,
    Archive(Output),
    Library(Shelf),
    Customize,
    Annotate,
    Checkboxes,
    Undo,
    Clip(bool),
    Paste,
    Transfer(Vec<PathBuf>, PathBuf, bool),
    /// Dépôt ; vrai pour ouvrir le menu.
    Drop(Vec<PathBuf>, PathBuf, bool),
    Extra(Special),
    OpenTab(PathBuf),
    Reopen,
    Lock(usize),
    CloseOthers(usize),
    ToggleRestore,
    /// Fenêtre des favoris, alias et paires.
    Places,
    OpenPair(places::Pair),
    PinBranch,
    Go(PathBuf),
    Up,
    Home,
    Back,
    Forward,
    Reload,
    EditPath,
    Filter,
    SelectAll,
    Invert,
    Compare,
    NewTab,
    CloseTab(usize),
    SwitchTab(usize),
    Layout(LayoutMode),
    Swap,
    Tree,
    Preview,
    Fullscreen,
    Slideshow,
    Hidden,
    Display(View),
    EditLauncher(Option<usize>, Toolbar),
    Launch(Box<Launcher>),
    CloseCurrent,
    GoOther,
    ToggleLayout(LayoutMode),
    Utilities,
    Dark,
    Favorite,
    Props,
    FolderProps,
    Op(Operation),
    CopyPath,
    Terminal,
    About,
    Quit,
}

struct Calypso {
    script: Option<script::Run>,
    /// Glisser-déposer avec le bureau, sous Wayland.
    link: Option<dnd::Link>,
    drop_menu: Option<operations::DropMenu>,
    custom: custom::State,
    ctx: Context,
    tx: mpsc::Sender<Event>,
    rx: mpsc::Receiver<Event>,
    seq: u64,
    panes: [Pane; 2],
    active: usize,
    mode: LayoutMode,
    fraction: f32,
    hidden: bool,
    dark: bool,
    home: PathBuf,
    favorites: Vec<places::Fav>,
    /// Sections ouvertes de l'arborescence.
    open_roots: BTreeSet<String>,
    /// Cible sous un glisser immobile, et depuis quand.
    hover: Option<(PathBuf, Instant)>,
    tree: bool,
    tree_width: f32,
    children: BTreeMap<PathBuf, Vec<PathBuf>>,
    tree_epoch: u64,
    loading: BTreeSet<PathBuf>,
    follow: [tree::Follow; 2],
    see_preview: bool,
    viewer: Viewer,
    thumbs: thumbnails::Thumbnails,
    bars: bars::Setup,
    customize: Option<Box<customize::Customize>>,
    settings: Preferences,
    dirty: bool,
    /// Réglages lus ou écrits en dernier, pour fusionner avec les autres fenêtres.
    baseline: serde_json::Value,
    /// Cette fenêtre garde la session.
    first: bool,
    server: Option<instances::Server>,
    switcher: Option<tabs::Switcher>,
    watcher: session::Watcher,
    network_reads: network::Reads,
    closed: Vec<PathBuf>,
    queue: Queue,
    utility: Utility,
    meta: metadata::Panel,
    clipboard: linux::Clipboard,
    mounts: Vec<PathBuf>,
    linked: Option<[PathBuf; 2]>,
    /// Premier temps d'une suite de touches.
    sequence: Option<(String, Instant)>,
    zoom: f32,
    stage: photo::Stage,
    /// Zoom demandé au clavier : un facteur, ou -1 pour la taille réelle.
    stage_step: f32,
    fullscreen: Option<bool>,
    slide: Option<Instant>,
    config: Option<PathBuf>,
    preview_width: f32,
    filter_focus: bool,
    address_focus: bool,
    dialog: Option<Dialog>,
    toast: Option<(String, Instant)>,
    pending: Option<(usize, Action)>,
    /// Dossier et onglet sous le dernier clic droit.
    target: Option<PathBuf>,
    clicked_tab: Option<usize>,
    typing: Option<typing::Typing>,
    /// Placer le curseur à la fin du chemin saisi.
    address_end: bool,
    /// Proposition surlignée sous le chemin.
    suggestion: usize,
    details: columns::Details,
    /// Arbre qui reçoit les touches et chemins de ses lignes visibles.
    tree_focus: Option<usize>,
    tree_rows: Vec<PathBuf>,
    media_at: Instant,
}

impl Calypso {
    fn new(ctx: &Context, launch: instances::Launch) -> Self {
        let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/"));
        let first =
            !launch.new && instances::folder().is_none_or(|d| instances::others(&d).is_empty());
        let restore_session = first && launch.paths.is_empty();
        let layout = launch.layout.as_deref().and_then(instances::take_layout);
        let mounts = linux::mounts();
        // Un fichier donné en argument ouvre son dossier.
        let is_file = |p: &Path| !linux::remote_root(p) && p.is_file();
        let asked = launch.paths.first().filter(|p| is_file(p)).cloned();
        let solo = launch.viewer;
        let mut args = launch.paths.into_iter().map(|p| match p.parent() {
            Some(parent) if is_file(&p) => parent.to_owned(),
            _ => p,
        });
        let left = args.next().unwrap_or_else(|| home.clone());
        let right = args.next().unwrap_or_else(|| {
            dirs::document_dir()
                .filter(|d| network::is_remote(d) || d.is_dir())
                .unwrap_or_else(|| PathBuf::from("/"))
        });
        let mut favorites = vec![];
        for p in [
            dirs::desktop_dir(),
            dirs::document_dir(),
            dirs::download_dir(),
            dirs::picture_dir(),
            dirs::audio_dir(),
            dirs::video_dir(),
        ]
        .into_iter()
        .flatten()
        {
            if p != home
                && (network::is_remote(&p) || p.is_dir())
                && !places::contains(&favorites, &p)
            {
                favorites.push(places::Fav::Path(p))
            }
        }
        let (tx, rx) = mpsc::channel();
        let mut config = preferences::path();
        let mut dialog = None;
        if let Some(path) = &config {
            backup::daily(path);
        }
        let mut settings = match config.as_deref().map(Preferences::load).transpose() {
            Ok(value) => value.unwrap_or_default(),
            Err(err) => {
                dialog = Some(Dialog::Notice(
                    "Préférences illisibles".into(),
                    format!(
                        "{err}\nLes changements ne seront pas enregistrés pour préserver le fichier existant."
                    ),
                ));
                config = None;
                Preferences::default()
            }
        };
        let mut baseline = serde_json::to_value(&settings).unwrap_or_default();
        if let Some(path) = &config
            && !settings.personal.actions_installed
            && let Err(err) = actions::install(path, &mut settings)
                .and_then(|()| settings.save_changes(path, &mut baseline))
        {
            dialog = Some(Dialog::Notice(
                "Installation des actions du clic droit impossible".into(),
                err.to_string(),
            ));
        }
        let look = &settings.general.look;
        if look.font.is_empty() {
            widgets::font(ctx, "", 0);
        }
        look.apply(ctx);
        if look.follow {
            look::ask_desktop(ctx);
            if let Some(dark) = look::desktop() {
                settings.dark = dark;
            }
        }
        widgets::setup(ctx, settings.dark);
        themes::start(
            ctx,
            &settings.general.file_icons,
            &settings.general.bar_icons,
        );
        if let Some(paths) = &settings.favorites {
            favorites = paths.clone();
        }
        let session = if settings.restore && restore_session {
            settings.session.clone()
        } else {
            layout
        };
        lang::start(&settings.language);
        let mut app = Self {
            script: None,
            link: None,
            drop_menu: None,
            custom: Default::default(),
            ctx: ctx.clone(),
            tx,
            rx,
            seq: 0,
            panes: [
                Pane::new(left, settings.views[0], settings.sizes[0]),
                Pane::new(right, settings.views[1], settings.sizes[1]),
            ],
            thumbs: Default::default(),
            customize: None,
            bars: settings
                .bars
                .clone()
                .map_or_else(bars::Setup::standard, bars::Setup::complete),
            config,
            dark: settings.dark,
            mode: settings.general.layout,
            hidden: settings.general.hidden,
            tree: settings.general.tree,
            see_preview: settings.general.preview,
            settings,
            dirty: false,
            baseline,
            first,
            server: None,
            switcher: None,
            watcher: Default::default(),
            network_reads: Default::default(),
            closed: vec![],
            queue: Queue::default(),
            utility: Utility::default(),
            meta: Default::default(),
            clipboard: Default::default(),
            mounts,
            linked: None,
            sequence: None,
            zoom: 0.,
            stage: Default::default(),
            stage_step: 0.,
            fullscreen: None,
            slide: None,
            active: 0,
            fraction: 0.5,

            home: home.clone(),
            favorites,
            open_roots: BTreeSet::from(["Favorites".into(), "Pinned".into()]),
            hover: None,
            tree_width: 217.,
            children: BTreeMap::new(),
            tree_epoch: 0,
            loading: BTreeSet::new(),
            follow: std::array::from_fn(|_| tree::Follow::new(&home)),
            viewer: Viewer::default(),
            preview_width: 298.,
            filter_focus: false,
            address_focus: false,
            dialog,
            toast: None,
            pending: None,
            target: None,
            clicked_tab: None,
            typing: None,
            address_end: false,
            suggestion: 0,
            details: columns::Details::new(ctx),
            tree_focus: None,
            tree_rows: vec![],
            media_at: Instant::now(),
        };
        if let Some(workspace) = session {
            app.restore(workspace);
        }
        app.panes[0].tab_mut().reveal_path = asked;
        app.stage.solo = solo;
        app.stage.starting = solo;
        app.server = instances::Server::start(app.tx.clone(), ctx.clone());
        themes::impose(&app.settings.folder_icons);
        app.settings.general.rules();
        labels::set(&app.settings.labels, app.settings.general.share_tags);
        coded::set_columns(&app.settings.personal);
        app.restore_journal();
        app.use_folder_format(0);
        app.use_folder_format(1);
        app.reload(0);
        app.reload(1);
        app
    }
    fn spawn(&self, job: impl FnOnce() -> Event + Send + 'static) {
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(job());
            ctx.request_repaint();
        });
    }
    fn reload(&mut self, p: usize) {
        self.read_tab(p, false);
    }
    fn read_tab(&mut self, p: usize, preserve: bool) {
        self.seq += 1;
        let id = self.seq;
        let tab = self.panes[p].tab_mut();
        tab.generation = id;
        tab.busy = true;
        tab.error = None;
        tab.cancel = search::Cancel::default();
        tab.ranks = order::ranks(&self.settings.orders, &tab.path);
        let stop = tab.cancel.0.clone();
        let scope = tab.scope.clone();
        let expanded = tab.expanded.clone();
        if !preserve {
            self.details.forget_waiting();
            tab.list = Listing::default();
            tab.selection = Selection::default();
            tab.filtered.clear();
            tab.headers.clear();
            tab.folders = 0;
            tab.total = 0;
        }
        let path = tab.path.clone();
        let remote = scope == Scope::Folder
            && (linux::remote(&path) || expanded.iter().any(|d| linux::remote(d)));
        if remote && !self.network_reads.start(tab) {
            return;
        }
        let hidden = self.hidden;
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        self.spawn(move || {
            let mut last = Instant::now();
            let mut activity = last;
            let mut progress = || {
                search::check(&stop)?;
                if remote && activity.elapsed() >= Duration::from_secs(1) {
                    let _ = tx.send(Event::Reading(id));
                    activity = Instant::now();
                }
                Ok(())
            };
            let mut sent = 0;
            let mut step = 256;
            let report = |rows: &[Entry]| {
                progress()?;
                if !preserve
                    && rows.len() > sent
                    && (rows.len() - sent >= step || last.elapsed() >= Duration::from_millis(250))
                {
                    let _ = tx.send(Event::Chunk(id, rows[sent..].to_vec()));
                    ctx.request_repaint();
                    sent = rows.len();
                    last = Instant::now();
                    step = (step * 4).min(32768);
                }
                Ok(())
            };
            Event::Read(
                id,
                if scope == Scope::Folder && !expanded.is_empty() {
                    expanded_listing(&path, hidden, &expanded, progress)
                } else {
                    search::read_with(&path, &scope, hidden, &stop, None, report)
                }
                .map_err(|e| e.to_string()),
            )
        });
    }
    fn refresh_all(&mut self) {
        self.refresh_tree();
        for p in 0..2 {
            let pane = &mut self.panes[p];
            for t in &mut pane.tabs {
                t.generation = 0
            }
            self.read_tab(p, true);
        }
    }
    /// Relit les branches ouvertes. Leur ancien contenu reste affiché en
    /// attendant, sinon l'arbre reviendrait en haut.
    fn refresh_tree(&mut self) {
        self.tree_epoch += 1;
        self.loading.clear();
        self.children
            .retain(|path, _| self.follow.iter().any(|tree| tree.expanded.contains(path)));
        for path in self.children.keys().cloned().collect::<Vec<_>>() {
            self.read_branch(path);
        }
    }
    fn load_branch(&mut self, path: &Path) {
        self.children.insert(path.to_owned(), vec![]);
        self.read_branch(path.to_owned());
    }
    fn read_branch(&mut self, path: PathBuf) {
        self.loading.insert(path.clone());
        let hidden = self.hidden;
        let epoch = self.tree_epoch;
        self.spawn(move || {
            let data = subdirs(&path, hidden).map_err(|e| e.to_string());
            Event::Tree(epoch, path, data)
        });
    }
    fn notify(&mut self, msg: impl Into<String>) {
        self.toast = Some((t(&msg.into()).to_owned(), Instant::now()));
        self.ctx.request_repaint_after(Duration::from_secs(4));
    }
    fn notice(&mut self, title: &str, msg: impl Into<String>) {
        self.dialog = Some(Dialog::Notice(t(title).into(), t(&msg.into()).into()));
    }
    fn receive(&mut self) {
        while let Ok(event) = self.rx.try_recv() {
            match event {
                Event::Linked(path, result) => match result {
                    Ok(()) => {
                        self.notify("Reconnecté");
                        for p in 0..2 {
                            if self.panes[p].tab().path == path {
                                self.read_tab(p, true);
                            }
                        }
                    }
                    Err(e) => self.notify(format!("Reconnexion impossible · {e}")),
                },
                Event::Second(path, result) => match result {
                    Ok(pic) => {
                        let load = self
                            .ctx
                            .load_texture("seconde", pic, TextureOptions::LINEAR);
                        self.stage.second = Some((path, load));
                    }
                    Err(e) => self.notify(e),
                },
                Event::Place(path, place) => {
                    if let Some(Dialog::Window(w)) = &mut self.dialog
                        && let operations::Window::Map(asked, slot) = &mut **w
                        && *asked == path
                    {
                        if place.is_none() {
                            self.dialog = None;
                            self.notify("Cette image n’indique pas de lieu");
                        } else {
                            *slot = place;
                        }
                    }
                }
                Event::Remote(call, reply) => self.remote(call, &reply),
                Event::Bin(result) => {
                    if let Some(Dialog::Bin(bin)) = &mut self.dialog {
                        match result {
                            Ok(mut items) => {
                                items.sort_by_key(|t| std::cmp::Reverse(t.time_deleted));
                                bin.items = items;
                                bin.loading = false;
                            }
                            Err(e) => self.notice("Lecture de la corbeille", e),
                        }
                    }
                }
                Event::Reading(id) => self.network_reads.progress(id),
                Event::Chunk(id, mut rows) => {
                    if let Some(t) = self
                        .panes
                        .iter_mut()
                        .flat_map(|p| &mut p.tabs)
                        .find(|t| t.generation == id && t.busy)
                    {
                        for e in &mut rows {
                            labels::dress(&self.settings.marks, e);
                        }
                        let reveal = t.reveal_path.take();
                        t.list.rows.extend(rows);
                        t.refilter();
                        t.reveal_path = reveal;
                        self.ctx.request_repaint();
                        break;
                    }
                }
                Event::Patch(id, paths, result) => {
                    if let Some(t) = self
                        .panes
                        .iter_mut()
                        .flat_map(|p| &mut p.tabs)
                        .find(|t| t.generation == id)
                    {
                        t.busy = false;
                        match result {
                            Ok(mut changed) => {
                                let affected =
                                    |path: &Path| path.ancestors().any(|a| paths.contains(a));
                                t.list.rows.retain(|e| !affected(&e.path));
                                t.list.watched.retain(|dir| !affected(dir));
                                for path in changed.watched {
                                    if t.list.watched.len() < 4096 {
                                        t.list.watched.insert(path);
                                    }
                                }
                                for e in &mut changed.rows {
                                    labels::dress(&self.settings.marks, e);
                                }
                                t.list.rows.append(&mut changed.rows);
                                t.list.space = changed.space;
                                t.error = None;
                                t.sort_rows();
                            }
                            Err(e) => t.error = Some(e),
                        }
                        self.watcher.invalidate(id);
                    }
                }
                Event::Read(id, result) => {
                    self.network_reads.finish(id);
                    self.watcher.invalidate(id);
                    let Some(tab) = self
                        .panes
                        .iter_mut()
                        .flat_map(|p| &mut p.tabs)
                        .find(|t| t.generation == id && t.busy)
                    else {
                        continue;
                    };
                    tab.busy = false;
                    match result {
                        Ok(mut list) => {
                            for entry in &mut list.rows {
                                labels::dress(&self.settings.marks, entry);
                            }
                            tab.list = list;
                            tab.sort_rows()
                        }
                        Err(e) => {
                            // Catalogue chiffré : demander le mot de passe.
                            if self.dialog.is_none()
                                && let Some((archive, _)) = vault::split(&tab.path)
                                && matches!(
                                    archives::suffix(&archive),
                                    Some(".7z" | ".rar" | ".7z.001")
                                )
                            {
                                let base = vault::outside(&archive);
                                let window = packed::Browser::new(archive, base, &self.ctx);
                                self.dialog = Some(Dialog::Browse(Box::new(window)));
                            }
                            tab.read_failed(e);
                        }
                    }
                    self.judge_content(id);
                    let lost = self.panes.iter().map(|p| p.tab());
                    let lost = lost.filter(|t| t.error.is_some() && network::is_gvfs(&t.path));
                    if let Some(path) = lost.map(|t| t.path.clone()).next() {
                        self.relink(&path);
                    }
                }
                Event::Tree(epoch, path, result) => {
                    if epoch == self.tree_epoch {
                        self.loading.remove(&path);
                        match result {
                            Ok(v) => {
                                self.children.insert(path, v);
                            }
                            Err(e) => {
                                // Une branche déjà lue a simplement disparu.
                                if self.children.remove(&path).is_none_or(|old| old.is_empty()) {
                                    self.children.insert(path.clone(), vec![]);
                                    self.notify(format!("{} — {e}", path.display()));
                                }
                            }
                        }
                    }
                }
                Event::Done(id, result) => {
                    let Some(at) = self.queue.running.iter().position(|r| r.id == id) else {
                        continue;
                    };
                    let running = self.queue.running.remove(at);
                    if result.is_err()
                        && let Some(req) = journal::remaining(&running)
                    {
                        self.queue.recovery.push(req);
                    }
                    let now = chrono::Local::now().format("%H:%M:%S").to_string();
                    let (msg, ok) = match result {
                        Ok(report) => {
                            self.relocate_links(&report.undo);
                            for past in [
                                (!report.undo.is_empty()).then_some(jobs::Past::Moves(report.undo)),
                                (!report.trashed.is_empty())
                                    .then_some(jobs::Past::Trashed(report.trashed)),
                            ]
                            .into_iter()
                            .flatten()
                            {
                                if !running.undo {
                                    self.queue.undo.push((now.clone(), past));
                                }
                                if self.queue.undo.len() > 40 {
                                    self.queue.undo.remove(0);
                                }
                            }
                            let complete = report.failed.is_none();
                            if let Some(req) = report.failed {
                                self.queue.failed.push(req);
                                self.show_tool(Tool::Queue);
                            }
                            self.notify(report.message.lines().next().unwrap_or_default());
                            (report.message, complete)
                        }
                        Err(e) => {
                            self.stop_script();
                            self.show_tool(Tool::Queue);
                            self.notify("Opération interrompue · voir le journal");
                            (e, false)
                        }
                    };
                    self.queue.log.push_front((format!("{now}   {msg}"), ok));
                    self.queue.log.truncate(150);
                    self.save_journal();
                    self.refresh_all();
                    self.start_next();
                    if ok && running.resume.is_some() {
                        self.event_script("transfert");
                    }
                }
                Event::Compared(id, out) => {
                    if self.utility.sync_id == id {
                        self.utility.sync_stop = None;
                        match out {
                            Ok(plan) => {
                                self.utility.sync = Some(plan);
                                self.utility.signed = false;
                            }
                            Err(e) => self.notice("Comparaison", e),
                        }
                    }
                }
                Event::Sizes(id, out) => {
                    self.utility.sizes = None;
                    match out {
                        Ok(values) => {
                            if let Some(tab) = self
                                .panes
                                .iter_mut()
                                .flat_map(|p| &mut p.tabs)
                                .find(|t| t.generation == id)
                            {
                                for entry in &mut tab.list.rows {
                                    if let Some(&v) = values.get(&entry.path) {
                                        entry.bytes = v;
                                        entry.measured = true;
                                    }
                                }
                                tab.sort_rows();
                            }
                        }
                        Err(e) => self.notify(e),
                    }
                }
                Event::OpenError(msg) => self.notice("Ouverture impossible", msg),
                Event::Association(mime, id, result) => {
                    if let Some(Dialog::Properties(props)) = &mut self.dialog {
                        props.association_done(&mime, &id, &result);
                    }
                    match result {
                        Ok(()) => {
                            self.dirty |= self.settings.desktop_open.insert(mime);
                            self.notify(t("Application par défaut modifiée"));
                        }
                        Err(err) => self.notify(err),
                    }
                }
                Event::Preview(path, page, pages, edge, result) => {
                    self.viewer.loading = false;
                    if self.viewer.requested.as_ref() == Some(&path) && page == self.viewer.page {
                        self.viewer.pages = pages;
                        self.viewer.edge = edge;
                        self.viewer.current = Some(match result {
                            Ok(media @ (Preview::Movie | Preview::Audio)) => {
                                Content::Movie(video::Player::new(
                                    &self.ctx,
                                    path,
                                    matches!(media, Preview::Audio),
                                    self.settings.general.video_sound,
                                ))
                            }
                            Ok(Preview::Picture(pic)) => Content::Image(self.ctx.load_texture(
                                "aperçu",
                                pic,
                                TextureOptions::LINEAR,
                            )),
                            Ok(Preview::Animation(list)) => {
                                let load = |(pic, time)| {
                                    let options = TextureOptions::LINEAR;
                                    (self.ctx.load_texture("animation", pic, options), time)
                                };
                                self.viewer.frames = list.into_iter().map(load).collect();
                                self.viewer.since = Some(Instant::now());
                                Content::Image(self.viewer.frames[0].0.clone())
                            }
                            Ok(Preview::Reader(raw)) => {
                                Content::Reader(Box::new(reader::Reader::new(raw)))
                            }
                            Ok(Preview::Text(t)) => Content::Text(t),
                            Ok(Preview::Unsupported) => {
                                Content::Message("Aperçu indisponible".into())
                            }
                            Err(e) => Content::Message(e),
                        })
                    }
                }
            }
        }
    }
    fn update_viewer(&mut self) {
        if !self.see_preview {
            self.viewer.current = None;
            self.viewer.requested = None;
            return;
        }
        let tab = self.panes[self.active].tab();
        let current = tab
            .selection
            .cursor
            .and_then(|i| tab.filtered.get(i))
            .map(|&i| &tab.list.rows[i].path)
            .filter(|path| tab.selection.paths.contains(*path))
            .or_else(|| tab.selection.paths.first())
            .cloned();
        let signature = if tab.selection.paths.is_empty() {
            None
        } else {
            tab.selection
                .cursor
                .and_then(|i| tab.filtered.get(i))
                .map(|&i| &tab.list.rows[i])
                .filter(|e| Some(&e.path) == current.as_ref())
                .or_else(|| tab.first())
                .map(|e| (e.bytes, e.modified))
        };
        if self.viewer.requested != current || self.viewer.signature != signature {
            self.viewer.page = 1;
            self.viewer.pages = 1;
            self.viewer.signature = signature;
            self.viewer.current = None;
            self.zoom = 0.;
            self.stage.reset();
            self.viewer.requested = current.clone();
            self.viewer.frames.clear();
        }
        if let Some((texture, left)) = self.viewer.frame() {
            self.viewer.current = Some(Content::Image(texture));
            self.ctx.request_repaint_after(left);
        }
        if let Some(Content::Movie(player)) = &mut self.viewer.current {
            player.update(&self.ctx)
        }
        let edge = if self.fullscreen.is_some() {
            photo::LARGE
        } else {
            photo::SMALL
        };
        // L'aperçu réduit reste affiché pendant le chargement en pleine définition.
        let sharper = self.viewer.edge < edge
            && self.viewer.frames.is_empty()
            && matches!(self.viewer.current, Some(Content::Image(_)));
        if !self.viewer.loading
            && (self.viewer.current.is_none() || sharper)
            && let Some(path) = current
        {
            self.viewer.loading = true;
            let (page, mut pages) = (self.viewer.page, self.viewer.pages);
            self.spawn(move || {
                // Un document bureautique est montré comme le PDF qu'il donne.
                let paper = if is_pdf(&path) {
                    vault::fetch(&path).ok()
                } else if exotic::is_office(&path) {
                    match vault::fetch(&path).and_then(|p| exotic::office(&p)) {
                        Ok(p) => Some(p),
                        Err(e) => {
                            return Event::Preview(path, page, pages, edge, Err(e.to_string()));
                        }
                    }
                } else {
                    None
                };
                let result = if let Some(file) = paper.filter(|p| p.is_file()) {
                    if page <= 1 {
                        pages = video::pdf_count(&file);
                    }
                    video::pdf_at(
                        &file,
                        if edge > photo::SMALL { 2400 } else { 800 },
                        page.max(1),
                    )
                    .map(Preview::Picture)
                } else {
                    preview(&path, edge)
                }
                .map_err(|e| e.to_string());
                Event::Preview(path, page, pages, edge, result)
            });
        }
    }
    /// La préparation peut lire un partage réseau ou extraire un fichier.
    fn external(
        &self,
        prepare: impl FnOnce() -> std::io::Result<std::process::Command> + Send + 'static,
    ) {
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let mut cmd = match prepare() {
                Ok(cmd) => cmd,
                Err(err) => {
                    let _ = tx.send(Event::OpenError(err.to_string()));
                    ctx.request_repaint();
                    return;
                }
            };
            let program = cmd.get_program().to_string_lossy().into_owned();
            let msg = match cmd.stdin(std::process::Stdio::null()).status() {
                Ok(status) if status.success() => return,
                Ok(status) => format!("{program} — {status}"),
                Err(e) => format!("{program} — {e}"),
            };
            let _ = tx.send(Event::OpenError(msg));
            ctx.request_repaint();
        });
    }
    fn ask(&mut self, op: Operation) {
        let p = self.active;
        if op == Operation::Rename && self.settings.general.rename_in_list && self.start_rename(p) {
            return;
        }
        let tab = self.panes[p].tab();
        let sources = selected(tab);
        let create = matches!(op, Operation::Mkdir | Operation::Touch);
        if !create && sources.is_empty() {
            self.notify("Sélectionnez un fichier ou un dossier");
            return;
        }
        if op == Operation::Rename && sources.len() != 1 {
            self.action(p, Action::Batch);
            return;
        }
        let dest = if matches!(op, Operation::Copy | Operation::Move) {
            if self.mode == LayoutMode::Single {
                self.notify("Ouvrez le deuxième volet pour choisir la destination");
                return;
            }
            let dst = self.panes[1 - p].tab();
            if dst.error.is_some() || dst.busy {
                self.notify("Destination indisponible");
                return;
            }
            dst.path.clone()
        } else {
            tab.path.clone()
        };
        // Les liens vont dans l'autre volet s'il est ouvert.
        let dest = if op.is_link() && self.mode != LayoutMode::Single {
            self.panes[1 - p].tab().path.clone()
        } else {
            dest
        };
        let input = if op == Operation::Rename {
            name(&sources[0])
        } else {
            String::new()
        };
        self.request_files(Request {
            op,
            sources: if create { vec![] } else { sources },
            dest,
            input,
            ..Default::default()
        });
    }
    fn request_files(&mut self, req: Request) {
        let direct = matches!(
            req.op,
            Operation::Copy | Operation::Move | Operation::Duplicate
        ) || req.op.is_link();
        if direct && !self.settings.general.confirm_transfers {
            self.submit_files(req);
        } else {
            self.dialog = Some(Dialog::Confirm(req, true));
        }
    }
    fn submit_files(&mut self, req: Request) {
        if req.op == Operation::Move
            && self
                .clipboard
                .local
                .as_ref()
                .is_some_and(|(paths, cut)| *cut && *paths == req.sources)
        {
            self.clipboard.spent();
        }
        self.enqueue(Job::Files(req));
    }
    fn launch(&mut self, app: &Launcher, folder: &Path, files: &BTreeSet<PathBuf>) {
        let mut cmd = match app.prepare(folder, files) {
            Ok(cmd) => cmd,
            Err(message) => {
                self.notice("Lanceur", message);
                return;
            }
        };
        let title = app.name.clone();
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let result = cmd.stdin(std::process::Stdio::null()).status();
            let reason = match result {
                Ok(status) if status.success() => return,
                Ok(status) => status.to_string(),
                Err(e) => e.to_string(),
            };
            let _ = tx.send(Event::OpenError(format!("{title} — {reason}")));
            ctx.request_repaint();
        });
    }
    fn action(&mut self, p: usize, a: Action) {
        use Action::*;
        self.active = p;
        self.panes[p].address = None;
        let pane = &mut self.panes[p];
        let path = pane.tab().path.clone();
        match a {
            General => self.dialog = Some(Dialog::General(Box::new(general::Editor::new(self)))),
            Browse => {
                if let Some(e) = pane
                    .tab()
                    .first()
                    .filter(|e| archives::suffix(&e.path).is_some())
                {
                    self.dialog = Some(Dialog::Browse(Box::new(packed::Browser::new(
                        e.path.clone(),
                        path,
                        &self.ctx,
                    ))));
                } else {
                    self.notify("Sélectionnez une archive")
                }
            }
            Network => self.dialog = Some(Dialog::Network(Box::default())),
            Metadata => self.show_tool(crate::Tool::Metadata),
            Hex => {
                if let Some(e) = pane.tab().first().filter(|e| !e.dir && !e.link) {
                    self.dialog = Some(Dialog::Hex(Box::new(metadata::Hex::new(
                        e.path.clone(),
                        0,
                        self.ctx.clone(),
                    ))));
                } else {
                    self.notify("Sélectionnez un fichier ordinaire")
                }
            }
            Execute(key) => self.run_script(&key),
            RunSteps(body) => self.run_steps(&body),
            Restore(name) => {
                if let Some(workspace) = self.settings.layouts.get(&name).cloned() {
                    self.restore(workspace);
                    self.refresh_all();
                }
            }
            OpenPicked => {
                let folders: Vec<_> = selected_entries(pane.tab())
                    .filter(|e| e.dir)
                    .take(20)
                    .map(|e| e.path.clone())
                    .collect();
                if folders.is_empty() {
                    self.notify("Sélectionnez un dossier");
                }
                for folder in folders {
                    self.action(p, OpenTab(folder));
                }
            }
            OnTab(what) => {
                let i = self.clicked_tab.take().unwrap_or(pane.current);
                let Some(tab) = pane.tabs.get(i) else {
                    return;
                };
                let next = match what {
                    4 => {
                        let window = tabs::Editor::new(self, p, i);
                        let window = operations::Window::Tab(Box::new(window));
                        self.dialog = Some(Dialog::Window(Box::new(window)));
                        return;
                    }
                    5 => {
                        let path = tab.path.clone();
                        if pane.tabs.len() > 1 && !pane.tabs[i].locked {
                            self.action(p, CloseTab(i));
                        }
                        self.new_window(&path);
                        return;
                    }
                    0 => Lock(i),
                    1 => OpenTab(tab.path.clone()),
                    2 => CloseOthers(i),
                    _ => CloseTab(i),
                };
                self.action(p, next);
            }
            NewWindow => self.new_window(&path),
            Unfold(to) => self.unfold_selected(to),
            ViewerWindow(linked) => self.viewer_window(linked),
            QuickLook => self.quick_look(),
            ComparePhotos => self.compare_photos(),
            KeepPhoto => self.keep_photo(),
            JoinParts => self.join_parts(),
            Desktop => {
                let w = operations::Window::Desktop(desktop::Window::new(&self.ctx));
                self.dialog = Some(Dialog::Window(Box::new(w)));
            }
            FileTypes => {
                let w = operations::Window::Kinds(Box::new(kinds::Editor::new()));
                self.dialog = Some(Dialog::Window(Box::new(w)));
            }
            Wallpaper => self.wallpaper(),
            Print => self.print(),
            Locate => self.locate(),
            FolderIcon => self.folder_icon(p),
            With(files, next) => {
                let mut chosen = Selection::default();
                for f in files {
                    chosen.add(&Entry::read(f));
                }
                let tab = pane.tab_mut();
                let old = std::mem::replace(&mut tab.selection, chosen);
                self.action(p, *next);
                self.panes[p].tab_mut().selection = old;
            }
            OnBar(bar, files) => self.on_bar(&bar, &files),
            On(on) => self.on_target(p, on),
            LaunchWith(app, files) => {
                let app = Launcher { argument: launchers::Argument::Selection, ..*app };
                self.launch(&app, &path, &files.into_iter().collect());
            }
            EditBars => self.start_customize(),
            Studio => self.dialog = Some(Dialog::Studio(Box::default())),
            Floating => {
                if let Some(bar) = self.bars.bar_mut(bars::FLOATING) {
                    bar.visible = !bar.visible;
                    self.dirty = true;
                }
            }
            Bin => self.bin(),
            DualTree => {
                self.settings.dual_tree = !self.settings.dual_tree;
                self.tree = true;
                self.dirty = true;
            }
            NavLock => {
                if self.linked.is_some() {
                    self.linked = None;
                    self.notify("Navigation indépendante");
                } else if self.mode == LayoutMode::Single {
                    self.notify("Ouvrez deux volets avec F4");
                } else {
                    self.linked = Some(self.link_roots());
                    self.notify("Navigation liée");
                }
            }
            Go(target) => {
                if pane.tab().locked {
                    self.action(p, OpenTab(target));
                    return;
                }
                if target != path {
                    self.settings.recents.retain(|r| *r != target);
                    self.settings.recents.insert(0, target.clone());
                    self.settings.recents.truncate(40);
                    self.visited(&target);
                    self.dirty = true;
                }
                self.panes[p].tab_mut().visit(target);
                self.use_folder_format(p);
                self.reload(p);
                self.follow_linked(p);
                self.event_script("dossier");
            }
            Home => self.action(p, Go(self.home.clone())),
            Up => {
                if let Some(parent) = path.parent() {
                    self.action(p, Go(parent.to_owned()))
                }
            }
            Back | Forward => {
                if pane.tab().locked {
                    self.notify("Déverrouillez cet onglet pour parcourir son historique");
                    return;
                }
                if pane.tab_mut().travel(matches!(a, Back)) {
                    self.use_folder_format(p);
                    self.reload(p);
                    self.follow_linked(p);
                }
            }
            Reload => {
                self.thumbs.retry_failed();
                themes::refresh();
                if matches!(&self.viewer.current, Some(Content::Movie(player)) if player.error.is_some()) {
                    self.viewer.current = None;
                }
                self.mounts = linux::mounts();
                self.refresh_tree();
                self.reload(p)
            }
            EditPath => {
                pane.address = Some(path.display().to_string());
                self.address_focus = true
            }
            Filter => self.filter_focus = true,
            Watch => self.open_viewer(self.settings.general.viewer_full),
            OpenApp(desktop) => self.open_app(p, desktop),
            OpenEach => self.open_each(p),
            RunFile => {
                if let Some(e) = pane.tab().first() {
                    let target = e.path.clone();
                    self.external(move || opener::run(&target, &path));
                }
            }
            OpenDefault => {
                if let Some(e) = pane.tab().first() {
                    let target = e.path.clone();
                    self.external(move || Ok(opener::by_default(&target, &path)));
                }
            }
            Open => {
                if let Some(next) = self.kind_click(p, 0).filter(|a| *a != Open) {
                    self.action(p, next);
                    return;
                }
                let pane = &mut self.panes[p];
                if let Some(e) = pane.tab().first() {
                    let target = e.path.clone();
                    if !e.dir && opener::prefers_desktop(&target, &self.settings.desktop_open) {
                        self.external(move || Ok(opener::by_default(&target, &path)));
                    } else if e.dir || archives::suffix(&target).is_some() && !vault::inside(&target) {
                        self.action(p, Go(target))
                    } else if self.settings.general.viewer && is_image(&target) {
                        self.active = p;
                        self.open_viewer(self.settings.general.viewer_full);
                    } else {
                        self.external(move || Ok(opener::command(&target, &path)))
                    }
                }
            }
            NewTab => self.action(p, OpenTab(path)),
            OpenTab(target) => {
                pane.tabs.push(Tab::new(target));
                pane.current = pane.tabs.len() - 1;
                self.use_folder_format(p);
                self.reload(p);
                self.event_script("onglet");
            }
            CloseTab(i) => {
                if pane.tabs.len() > 1 && i < pane.tabs.len() {
                    if pane.tabs[i].locked || pane.tabs[i].home.is_some() {
                        self.notify("Cet onglet est verrouillé");
                        return;
                    }
                    self.closed.push(pane.tabs.remove(i).path);
                    if i < pane.current || pane.current >= pane.tabs.len() {
                        pane.current -= 1
                    }
                    self.read_tab(p, true);
                }
            }
            SwitchTab(i) => self.switch_tab(p, i),
            Lock(i) => {
                if let Some(t) = pane.tabs.get_mut(i) {
                    t.locked = !t.locked && t.home.take().is_none();
                }
            }
            CloseOthers(i) => {
                if i >= pane.tabs.len() {
                    return;
                }
                let mut pos = 0;
                let mut current = 0;
                pane.tabs.retain(|t| {
                    let keep = t.locked || t.home.is_some() || pos == i;
                    if keep && pos < i {
                        current += 1;
                    }
                    if !keep {
                        self.closed.push(t.path.clone());
                    }
                    pos += 1;
                    keep
                });
                pane.current = current;
                self.read_tab(p, true);
            }
            Reopen => {
                if let Some(path) = self.closed.pop() {
                    self.action(p, OpenTab(path));
                }
            }
            Checkboxes => pane.tab_mut().checks = !pane.tab().checks,
            ToggleRestore => {
                self.settings.restore = !self.settings.restore;
                self.dirty = true;
            }
            ToggleColumn(col) => columns::toggle(&mut pane.layout, col),
            Pick(kind) => self.pick(p, kind),
            CopyCells(head) => self.copy_cells(p, head),
            Palette => self.dialog = Some(Dialog::Palette(String::new())),
            Jump(steps) => {
                if pane.tab().locked {
                    self.notify("Déverrouillez cet onglet pour parcourir son historique");
                    return;
                }
                let mut moved = false;
                for _ in 0..steps.unsigned_abs() {
                    moved |= pane.tab_mut().travel(steps < 0);
                }
                if moved {
                    self.use_folder_format(p);
                    self.reload(p);
                    self.follow_linked(p);
                }
            }
            MoveTab(from, i, to, at) => self.move_tab(from, i, to, at),
            SaveFormat => {
                let format = preferences::FolderFormat::of(pane);
                self.save_format(p, None, format);
                self.notify("Présentation enregistrée pour ce dossier");
            }
            ClearFormat => self.clear_format(p),
            PinFormat => self.pin_format(p),
            EditFormat => {
                let editor = formats::Editor::new(p, pane);
                let window = operations::Window::Format(Box::new(editor));
                self.dialog = Some(Dialog::Window(Box::new(window)));
            }
            Expand(target) => {
                let tab = pane.tab_mut();
                if tab.expanded.contains(&target) {
                    tab.expanded.retain(|p| !p.starts_with(&target));
                } else {
                    tab.expanded.insert(target);
                }
                self.read_tab(p, true);
            }
            Results(scope) => {
                let mut tab = Tab::new(path);
                if matches!(scope, Scope::Duplicates(_)) {
                    tab.sort = Column::Group;
                    tab.checks = true;
                }
                tab.scope = scope;
                pane.tabs.push(tab);
                pane.current = pane.tabs.len() - 1;
                pane.view = View::Details;
                self.reload(p);
            }
            Flat(files) => {
                let same = pane.tab().scope == Scope::Flat(files);
                let tab = pane.tab_mut();
                tab.scope = if same {
                    Scope::Folder
                } else {
                    Scope::Flat(files)
                };
                tab.filter.clear();
                self.reload(p);
            }
            Normal => {
                pane.tab_mut().scope = Scope::Folder;
                self.reload(p);
            }
            Reveal => {
                if let Some(e) = pane.tab().first()
                    && let Some(parent) = e.path.parent()
                {
                    let mut tab = Tab::new(parent.to_owned());
                    tab.reveal_path = Some(e.path.clone());
                    pane.tabs.push(tab);
                    pane.current = pane.tabs.len() - 1;
                    self.reload(p);
                } else {
                    self.notify("Sélectionnez un élément");
                }
            }
            Tool(tool) => self.show_tool(tool),
            SizeFolders => {
                let t = pane.tab();
                let id = t.generation;
                let paths: Vec<_> = t
                    .filtered
                    .iter()
                    .map(|&i| &t.list.rows[i])
                    .filter(|e| {
                        e.dir
                            && !e.link
                            && (t.selection.paths.is_empty() || t.selection.paths.contains(&e.path))
                    })
                    .map(|e| e.path.clone())
                    .collect();
                if paths.is_empty() {
                    self.notify("Aucun dossier à mesurer");
                    return;
                }
                let cancel = search::Cancel::default();
                let stop = cancel.0.clone();
                self.utility.sizes = Some(cancel);
                self.spawn(move || {
                    Event::Sizes(
                        id,
                        search::folder_sizes(paths, &stop).map_err(|e| e.to_string()),
                    )
                });
            }
            Batch => {
                let paths = selected(pane.tab());
                if paths.is_empty() {
                    self.notify("Sélectionnez les éléments à renommer");
                } else {
                    self.dialog = Some(Dialog::Batch(Box::new(rename::Batch::new(paths))));
                }
            }
            Archive(output) => self.output_dialog(output),
            Library(collections) => {
                self.utility.input.clear();
                self.utility.name_focus=true;
                self.dialog = Some(Dialog::Library(collections));
            }
            Customize => {
                self.dialog = Some(Dialog::Settings(Box::default()));
            }
            Annotate => {
                if let Some(e) = pane.tab().first() {
                    self.dialog = Some(Dialog::Mark(
                        self.settings
                            .marks
                            .get(&e.path)
                            .cloned()
                            .unwrap_or_default(),
                    ));
                } else {
                    self.notify("Sélectionnez au moins un élément");
                }
            }
            Undo => {
                if self.queue.undo.is_empty() {
                    self.notify("Aucune opération à annuler");
                } else {
                    self.dialog = Some(Dialog::Window(Box::new(operations::Window::Undo(0))));
                }
            }
            Clip(cut) => {
                let paths = selected(pane.tab());
                if paths.is_empty() {
                    self.notify("Aucune sélection");
                    return;
                }
                self.notify(format!(
                    "{} élément(s) à {}",
                    paths.len(),
                    if cut { "déplacer" } else { "copier" }
                ));
                self.clipboard.put(paths, cut);
            }
            Paste => {
                if let Some((paths, cut)) = self.clipboard.read() {
                    self.action(p, Transfer(paths, path, cut));
                } else if self.clipboard.content().is_some() {
                    self.window(p, Special::PasteAs);
                } else {
                    self.notify("Aucun fichier dans le presse-papiers");
                }
            }
            Drop(files, dest, ask) => self.drop_files(p, files, dest, ask),
            Extra(kind) => self.window(p, kind),
            Transfer(sources, dest, cut) => {
                if !sources.is_empty() {
                    self.request_files(Request {
                        sources,
                        dest,
                        op: if cut { Operation::Move } else { Operation::Copy },
                        input: String::new(),
                        ..Default::default()
                    });
                }
            }
            Places => {
                let window = operations::Window::Places(Box::default());
                self.dialog = Some(Dialog::Window(Box::new(window)));
            }
            OpenPair(pair) => self.open_pair(&pair),
            PinBranch => {
                let target = self.target.take().unwrap_or(path);
                let pins = &mut self.settings.pins;
                if pins.contains(&target) {
                    pins.retain(|p| *p != target);
                    self.notify("Branche retirée des épingles");
                } else {
                    pins.push(target);
                    self.open_roots.insert("Pinned".into());
                    self.notify("Branche épinglée en haut de l’arborescence");
                }
                self.dirty = true;
            }
            SelectAll | Invert | Compare => {
                let other = self.panes[1 - p].tab();
                let mut selection = Selection::default();
                let tab = self.panes[p].tab();
                if matches!(a, Compare) {
                    if self.mode == LayoutMode::Single || other.busy || other.error.is_some() {
                        self.notify("Deux dossiers accessibles sont nécessaires");
                        return;
                    }
                    let names: BTreeSet<_> =
                        other.list.rows.iter().map(|e| e.path.file_name()).collect();
                    for i in &tab.filtered {
                        let e = &tab.list.rows[*i];
                        if !names.contains(&e.path.file_name()) {
                            selection.add(e)
                        }
                    }
                    self.notify(format!(
                        "{} nom(s) absent(s) de la destination",
                        selection.paths.len()
                    ));
                } else {
                    for i in &tab.filtered {
                        let e = &tab.list.rows[*i];
                        if matches!(a, SelectAll) || !tab.selection.paths.contains(&e.path) {
                            selection.add(e)
                        }
                    }
                }
                self.panes[p].tab_mut().selection = selection;
            }
            CopyPath => self.ctx.copy_text(
                pane.tab()
                    .selection
                    .paths
                    .first()
                    .unwrap_or(&path)
                    .display()
                    .to_string(),
            ),
            Terminal => self.program("xdg-terminal-exec", vec![], path),
            Layout(mode) => {
                self.mode = mode;
                if mode == LayoutMode::Single {
                    self.linked = None;
                }
            }
            Swap => {
                self.panes.swap(0, 1);
                if let Some(roots) = &mut self.linked {
                    roots.swap(0, 1);
                }
                self.active = 1 - p
            }
            Tree => self.tree = !self.tree,
            Preview => self.see_preview = !self.see_preview,
            Fullscreen => self.toggle_fullscreen(),
            Slideshow => {
                if self.fullscreen.is_none() {
                    self.toggle_fullscreen();
                }
                self.slide = Some(Instant::now());
                if !self.viewer.requested.as_deref().is_some_and(is_image) {
                    self.advance_slide(true);
                }
            }
            Hidden => {
                self.hidden = !self.hidden;
                self.refresh_all()
            }
            FlipGroups => {
                let t = pane.tab_mut();
                t.group_reverse ^= true;
                t.refilter();
            }
            FoldGroups(all) => pane.tab_mut().fold_all(all),
            SortManual => self.sort_manual(p),
            ForgetOrder => self.forget_order(p),
            Reorder(files, at) => self.reorder(p, &files, at),
            GroupDialog => self.dialog = Some(Dialog::Grouping),
            Sift(sieve) => {
                let t = pane.tab_mut();
                t.sieve = *sieve;
                t.refilter();
            }
            ShowAll => {
                let t = pane.tab_mut();
                t.sieve = Default::default();
                t.filter.clear();
                t.refilter();
            }
            Group(by) => {
                let t = pane.tab_mut();
                t.grouping = by;
                t.folded.clear();
                t.sorted = (0, 0);
                t.refilter();
                t.reveal = t.selection.cursor;
            }
            Display(value) => {
                pane.view = value;
                pane.tab_mut().reveal = pane.tab().selection.cursor;
            }
            EditLauncher(index, slot) => {
                self.dialog = Some(Dialog::Launchers(Box::new(launchers::Editor::new(
                    &self.bars.launchers(),
                    index,
                    slot,
                ))))
            }
            CloseCurrent => {
                let current = pane.current;
                self.action(p, CloseTab(current));
            }
            GoOther => {
                let other = self.panes[1 - p].tab().path.clone();
                self.action(p, Go(other));
            }
            ToggleLayout(mode) => {
                let next = if mode == LayoutMode::Single && self.mode == mode {
                    LayoutMode::Vertical
                } else if self.mode == mode {
                    LayoutMode::Single
                } else {
                    mode
                };
                self.action(p, Layout(next));
            }
            Utilities => {
                if self.utility.tool.is_some() {
                    self.utility.tool = None;
                } else {
                    self.action(p, Tool(crate::Tool::Find));
                }
            }
            Launch(app) => {
                let chosen = pane.tab().selection.paths.clone();
                self.launch(&app, &path, &chosen);
            }
            Dark => {
                self.settings.general.look.follow = false;
                self.dirty = true;
                self.dark = !self.dark;
                widgets::setup(&self.ctx, self.dark)
            }
            Favorite => {
                places::toggle(&mut self.favorites, &path);
            }
            Props | FolderProps => {
                let mut paths = if a == FolderProps { Vec::new() } else { selected(pane.tab()) };
                if paths.is_empty() {
                    paths.push(path);
                }
                self.dialog = Some(Dialog::Properties(Box::new(properties::Properties::new(
                    paths, self.ctx.clone(),
                ))));
            }
            Op(op) => self.ask(op),
            About => self.notice(
                concat!("Calypso ",env!("CARGO_PKG_VERSION")),
                concat!(
                    "Gestionnaire de fichiers Linux · Rust / egui\nRaccourcis par défaut · voir aussi Paramètres → Commandes et raccourcis\n\n",
                    "Tab     Changer de volet     •     Ctrl+Tab     Onglet suivant\n",
                    "Ctrl+Maj+F    Recherche récursive     •     Ctrl+Maj+D    Doublons\n",
                    "Ctrl+Maj+S    Synchronisation     •     Ctrl+J    Journal\n",
                    "Ctrl+M    Renommer en série     •     Ctrl+B    Collections\n",
                    "Ctrl+Maj+R    Réseau     •     Ctrl+Maj+A   Parcourir une archive\n",
                    "Ctrl+G   Groupes     •     Ctrl+F10    Scripts et menus\n",
                    "Ctrl+F9   Personnaliser les barres\n",
                    "Ctrl+Maj+M   Métadonnées     •     Ctrl+Maj+H    Hexadécimal\n",
                    "Ctrl+L     Modifier le chemin\n",
                    "Ctrl+F     Filtrer le dossier\n",
                    "Ctrl+T / Ctrl+W     Nouvel onglet / Fermer\n",
                    "Ctrl+1 2 3 5 7 8   Détails, mosaïques, miniatures, petites icônes,\n                   détails avec miniatures, liste\n",
                    "Ctrl+H     Fichiers cachés\n",
                    "Espace     Lecture / pause de la vidéo\n",
                    "F3     Aperçu       F4     Double volet\n",
                    "F5     Copier        F6     Déplacer\n",
                    "F2     Renommer     F7     Nouveau dossier\n",
                    "Suppr     Corbeille\n\n",
                    "Ctrl+Alt+P     Configuration générale\n",
                    "Les copies et déplacements démarrent directement par défaut."
                ),
            ),
            Quit => {
                if self.queue.running.is_empty() {
                    self.ctx.send_viewport_cmd(ViewportCommand::Close)
                } else {
                    self.notify("Opération encore en cours")
                }
            }
        }
    }
    fn relocate_links(&mut self, undo: &[jobs::Undo]) {
        // Lors d'un échange de noms, chaque chemin est à la fois source et cible.
        let old: BTreeSet<_> = undo.iter().map(|u| &u.to).collect();
        let crossed = undo.iter().any(|u| u.from != u.to && old.contains(&u.from));
        if crossed {
            let hold = |n: usize| PathBuf::from(format!("/.calypso-nom-{n}"));
            for (n, u) in undo.iter().enumerate() {
                self.relocate_path(&u.to, &hold(n));
            }
            for (n, u) in undo.iter().enumerate() {
                self.relocate_path(&hold(n), &u.from);
            }
        } else {
            for operation in undo {
                self.relocate_path(&operation.to, &operation.from);
            }
        }
        self.update_collections();
    }
    fn relocate_path(&mut self, old: &Path, new: &Path) {
        if new.to_str().is_none() {
            return;
        }
        let remap = |path: &Path| -> Option<PathBuf> {
            let rest = path.strip_prefix(old).ok()?;
            Some(if rest.as_os_str().is_empty() {
                new.to_owned()
            } else {
                new.join(rest)
            })
        };
        let marks = self
            .settings
            .marks
            .keys()
            .filter_map(|path| Some((path.clone(), remap(path)?)))
            .collect::<Vec<_>>();
        for (src, dst) in marks {
            if let Some(mark) = self.settings.marks.remove(&src) {
                self.settings.marks.insert(dst, mark);
                self.dirty = true;
            }
        }
        for path in self
            .settings
            .collections
            .values_mut()
            .flatten()
            .chain(&mut self.settings.pins)
            .chain(self.settings.pairs.iter_mut().flat_map(|p| &mut p.sides))
            .chain(self.settings.aliases.values_mut())
        {
            if let Some(p) = remap(path) {
                *path = p;
                self.dirty = true;
            }
        }
        let mut found = false;
        places::each(&mut self.favorites, &mut |path| {
            if let Some(p) = remap(path) {
                *path = p;
                found = true;
            }
        });
        self.dirty |= found;
        for pane in &mut self.panes {
            let tab = pane.tab_mut();
            if tab.selection.paths.remove(old) {
                tab.selection.paths.insert(new.to_owned());
            }
            if tab.expanded.remove(old) {
                tab.expanded.insert(new.to_owned());
            }
        }
        self.rename_in_order(old, new);
    }
    fn update_collections(&mut self) {
        for t in self.panes.iter_mut().flat_map(|pane| &mut pane.tabs) {
            if let Scope::Collection(label, paths) = &mut t.scope {
                *paths = collection(&self.settings.collections, label);
            }
        }
    }
    fn follow_linked(&mut self, p: usize) {
        let Some(roots) = &self.linked else {
            return;
        };
        let Ok(relative) = self.panes[p].tab().path.strip_prefix(&roots[p]) else {
            self.linked = None;
            self.notify("Vous avez quitté les dossiers liés");
            return;
        };
        let target = roots[1 - p].join(relative);
        if !self.panes[1 - p].tab().locked && (network::is_remote(&target) || target.is_dir()) {
            self.panes[1 - p].tab_mut().visit(target);
            self.use_folder_format(1 - p);
            self.reload(1 - p);
        } else {
            self.notify("Dossier correspondant indisponible ou onglet verrouillé");
        }
    }
    fn toggle_fullscreen(&mut self) {
        if self.fullscreen.is_some() {
            self.close_viewer();
        } else {
            self.open_viewer(true);
        }
    }
    fn advance_slide(&mut self, forward: bool) {
        self.stage.second = None;
        let t = self.panes[self.active].tab_mut();
        let count = t.filtered.len();
        let start = t.selection.cursor.or_else(|| {
            t.filtered
                .iter()
                .position(|&i| t.selection.paths.contains(&t.list.rows[i].path))
        });
        for delta in 1..=count {
            let index = if forward {
                (start.unwrap_or(count - 1) + delta) % count
            } else {
                (start.unwrap_or(0) + count - delta) % count
            };
            let entry = t.entry(index);
            if !entry.dir
                && (is_image(&entry.path) || self.slide.is_none() && photo::viewable(&entry.path))
            {
                t.select(index, false, false);
                t.reveal = Some(index);
                if self.slide.is_some() {
                    self.slide = Some(Instant::now());
                }
                return;
            }
        }
        self.slide = None;
        self.notify("Aucune image disponible");
    }
    fn keys(&mut self) {
        if self
            .queue
            .running
            .iter()
            .any(|j| j.progress.conflict.lock().unwrap().is_some())
            || self.ctx.text_edit_focused()
            || egui::Popup::is_any_open(&self.ctx)
            || self.dialog.is_some()
            || self.drop_menu.is_some()
        {
            return;
        }
        use Key::*;
        let p = self.active;
        if self.fullscreen.is_none() && self.customize.is_none() && self.type_ahead() {
            return;
        }
        if self
            .ctx
            .input(|i| i.events.contains(&egui::Event::WindowFocused(true)))
            && self.settings.general.look.follow
        {
            look::ask_desktop(&self.ctx);
        }
        let Some((key, mods)) = self.ctx.input(|i| {
            i.events.iter().find_map(|e| match e {
                egui::Event::Key {
                    key,
                    modifiers,
                    pressed: true,
                    ..
                } if !keys::modifier(*key) => Some((*key, *modifiers)),
                _ => None,
            })
        }) else {
            return;
        };
        if self.fullscreen.is_some() {
            if let Some(action) = self.command_key(key, mods, keys::Spot::Viewer) {
                self.action(p, action);
                return;
            }
            if self.photo_key(key, mods) {
                self.ctx.request_repaint();
                return;
            }
            match key {
                F11 if !self.stage.from_full => self.viewer_screen(!self.stage.full),
                Escape | F11 | F3 | Enter => self.close_viewer(),
                ArrowLeft | ArrowUp | PageUp => self.advance_slide(false),
                ArrowRight | ArrowDown | PageDown => self.advance_slide(true),
                Space if matches!(self.viewer.current, Some(Content::Movie(_))) => {
                    if let Some(Content::Movie(player)) = &mut self.viewer.current {
                        player.toggle(&self.ctx);
                    }
                }
                Space | F10 => {
                    self.slide = if self.slide.is_some() {
                        None
                    } else {
                        Some(Instant::now())
                    }
                }
                _ => (),
            }
            return;
        }
        if self.customize.is_some() {
            self.customize_key(key, mods);
            return;
        }
        if key == F3 && !mods.command && !mods.alt && self.typing.is_some() {
            self.jump_typed(if mods.shift { -1 } else { 1 });
            return;
        }
        let tree = self.tree_focus.filter(|_| self.tree);
        if let Some(slot) = tree
            && self.tree_key(slot, key, mods)
        {
            self.ctx.input_mut(|input| input.consume_key(mods, key));
            return;
        }
        if let Some(action) = self.command_key(
            key,
            mods,
            if tree.is_some() {
                keys::Spot::Tree
            } else {
                keys::Spot::List
            },
        ) {
            self.ctx.input_mut(|input| input.consume_key(mods, key));
            self.action(p, action);
            return;
        }
        let pressed = |k| key == k;
        if pressed(Insert) && mods.is_none() || pressed(Space) && mods.command_only() {
            self.ctx.input_mut(|input| input.consume_key(mods, key));
            self.panes[p].tab_mut().flip(pressed(Insert));
            return;
        }
        if !mods.command && !mods.alt && matches!(key, Key::Home | Key::End | PageUp | PageDown) {
            let pane = &mut self.panes[p];
            let plan = std::mem::take(&mut pane.plan);
            let t = pane.tab_mut();
            if t.filtered.is_empty() {
                return;
            }
            let last = t.filtered.len() - 1;
            let i = t.selection.cursor.unwrap_or(0);
            let next = match key {
                Key::Home => 0,
                Key::End => last,
                _ => plan.leap(i, key == PageDown).min(last),
            };
            t.select(next, false, mods.shift);
            t.reveal = Some(next);
            pane.plan = plan;
            return;
        }
        if pressed(Key::Tab) && mods.command {
            self.cycle_tabs(p, mods.shift);
            return;
        }
        if pressed(Key::Tab) && !mods.command && self.mode != LayoutMode::Single {
            self.ctx.input_mut(|i| {
                i.consume_key(mods, Key::Tab);
            });
            self.ctx.memory_mut(|m| m.move_focus(FocusDirection::None));
            self.active = 1 - p;
            return;
        }
        if pressed(Escape) {
            if self.panes[p].tab_mut().cancel_lasso() {
                return;
            }
            self.stop_script();
            if self.typing.take().is_some() {
                return;
            }
            if self.utility.tool.is_some() {
                self.utility.tool = None;
                return;
            }
            self.panes[p].tab_mut().remember();
            self.panes[p].tab_mut().selection = Selection::default();
            return;
        }
        if pressed(Space)
            && mods.is_none()
            && let Some(Content::Movie(player)) = &mut self.viewer.current
        {
            self.ctx.input_mut(|input| input.consume_key(mods, key));
            player.toggle(&self.ctx);
            return;
        }
        if !mods.alt && matches!(key, ArrowDown | ArrowUp | ArrowLeft | ArrowRight) {
            let plan = std::mem::take(&mut self.panes[p].plan);
            let tab = self.panes[p].tab_mut();
            let count = tab.filtered.len();
            if count > 0 {
                let next = match tab.selection.cursor {
                    None => 0,
                    Some(i) => plan.arrow(i, key, count),
                };
                if mods.command {
                    tab.focus(next);
                } else {
                    tab.select(next, false, mods.shift);
                    tab.reveal = Some(next);
                }
                self.ctx.input_mut(|input| input.consume_key(mods, key));
                self.ctx.memory_mut(|m| m.move_focus(FocusDirection::None));
            }
            self.panes[p].plan = plan;
        }
    }

    fn modal(&mut self, ctx: &Context) {
        let Some(mut dialog) = self.dialog.take() else {
            return;
        };
        let mut accepted = false;
        let mut cancel = false;
        let response = widgets::modal("dialog").show(ctx, |ui| {
            ui.set_width(425.);
            ui.spacing_mut().item_spacing = vec2(8., 10.);
            match &mut dialog {
                Dialog::Properties(props) => cancel = props.ui(ui, self),
                Dialog::General(editor) => cancel = editor.ui(ui, self),
                Dialog::Network(d) => cancel = d.ui(ui, self),
                Dialog::Hex(d) => cancel = d.ui(ui),
                Dialog::Studio(d) => {
                    cancel = ScrollArea::vertical()
                        .id_salt("studio")
                        .max_height((ctx.content_rect().height() - 64.).max(230.))
                        // Sinon la hauteur du premier onglet affiché resterait.
                        .min_scrolled_height((ctx.content_rect().height() - 64.).max(230.))
                        .show(ui, |ui| d.ui(ui, self))
                        .inner
                }
                Dialog::Grouping => {
                    ui.heading(t("Regrouper la liste"));
                    let tab = self.panes[self.active].tab_mut();
                    let now = tab.grouping;
                    ScrollArea::vertical().max_height(300.).show(ui, |ui| {
                        for (by, label) in GroupBy::choices() {
                            if ui.selectable_label(now == by, label).clicked() {
                                self.pending = Some((self.active, Action::Group(by)));
                                cancel = true;
                            }
                        }
                    });
                    let tab = self.panes[self.active].tab_mut();
                    if !tab.headers.is_empty() {
                        ui.horizontal(|ui| {
                            if ui.button(t("Tout replier")).clicked() {
                                tab.fold_all(true);
                                cancel = true;
                            }
                            if ui.button(t("Tout déplier")).clicked() {
                                tab.fold_all(false);
                                cancel = true;
                            }
                        });
                    }
                    cancel |= ui.button(t("Fermer")).clicked();
                }
                Dialog::Bin(bin) => cancel = self.bin_ui(ui, bin),
                Dialog::Window(window) => cancel = window.ui(ui, self),
                Dialog::Batch(batch) => {
                    let mut form = serde_json::to_value(&**batch).unwrap_or_default();
                    if custom::preset(
                        ui,
                        "rename-preset",
                        &mut self.custom.rename_name,
                        &mut self.settings.personal.renames,
                        &mut form,
                        &mut self.dirty,
                    ) && let Ok(template) = serde_json::from_value::<rename::Batch>(form)
                    {
                        batch.apply(template);
                    }

                    let (close, job) = batch.ui(ui);
                    cancel = close;
                    if let Some(job) = job {
                        self.enqueue(job);
                    }
                }
                Dialog::Library(collections) => cancel = self.library_dialog(ui, collections),
                Dialog::Settings(d) => cancel = d.window(ui, self),
                Dialog::Pick(picker) => cancel = picker.ui(ui, self.panes[self.active].tab_mut()),
                Dialog::Palette(text) => cancel = self.palette(ui, text),
                Dialog::Mark(mark) => {
                    cancel = self.mark_dialog(ui, mark);
                    if cancel && self.dirty {
                        for pane in &mut self.panes {
                            let tab = pane.tab_mut();
                            for e in &mut tab.list.rows {
                                labels::dress(&self.settings.marks, e);
                            }
                            tab.refilter();
                        }
                    }
                }
                Dialog::Browse(b) => cancel = b.show(ui, self),
                Dialog::Sync => cancel = self.confirm_sync(ui),
                Dialog::Launchers(editor) => {
                    let old = self.bars.launchers();
                    let mut list = old.clone();
                    cancel = editor.ui(ui, &mut list);
                    if list != old {
                        self.bars.set_launchers(&list);
                        self.dirty = true;
                    }
                }
                Dialog::Notice(title, msg) => {
                    ui.heading(title.as_str());
                    ui.separator();
                    ui.label(msg.as_str());
                    cancel =
                        ui.button(t("Fermer")).clicked() || ctx.input(|i| i.key_pressed(Key::Enter))
                }
                Dialog::Confirm(req, first) => {
                    let (valid, enter) = operations::confirm(ui, req, first);
                    ui.horizontal(|ui| {
                        accepted = ui.add_enabled(valid, Button::new(req.op.label())).clicked()
                            || (valid && enter);
                        cancel = ui.button(t("Annuler")).clicked();
                    });
                }
            }
        });
        // Un seul appel : il consomme la touche Échap.
        let closed = response.should_close();
        if accepted && let Dialog::Confirm(req, _) = dialog {
            if let Some(i) = self.queue.resuming.take() {
                self.queue.recovery.remove(i);
            }
            self.submit_files(req);
        } else if !cancel && !closed {
            self.dialog = Some(dialog)
        } else if matches!(dialog, Dialog::Confirm(..)) {
            self.queue.resuming = None;
            self.stop_script();
        } else if closed {
            // Échap sur une question : ne pas la reposer sans fin.
            self.stop_script();
        }
    }
}

impl eframe::App for Calypso {
    fn raw_input_hook(&mut self, ctx: &Context, input: &mut egui::RawInput) {
        if let Some(link) = &mut self.link {
            link.feed(ctx, input);
        }
        // Winit normally turns Ctrl+V into a text paste and discards URI lists.
        if ctx.text_edit_focused() {
            for event in &mut input.events {
                if let egui::Event::Key {
                    key,
                    modifiers,
                    pressed: true,
                    ..
                } = event
                    && modifiers.command_only()
                    && let Some(replacement) = self.clipboard.text_event(*key)
                {
                    *event = replacement;
                }
            }
        }
    }
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if !self.queue.running.is_empty() && ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.notify("Une opération est encore en cours");
        }
        if self
            .customize
            .as_ref()
            .is_some_and(|c| c.before != self.bars)
            && ctx.input(|i| i.viewport().close_requested())
        {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.notify("Choisissez OK ou Annuler avant de quitter");
        }
        self.receive();
        if self.queue.cursors() != self.queue.saved_cursor {
            self.save_journal();
        }
        self.watch();
        if !self.queue.running.is_empty() {
            self.sample_speed();
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        if self.customize.is_none() {
            if self.settings.general.look.follow
                && let Some(dark) = look::desktop()
                && dark != self.dark
            {
                self.dark = dark;
                self.dirty = true;
                self.restyle();
            }
            self.tick_script();
        }
        self.keys();
        if self.slide.is_some_and(|time| {
            time.elapsed() >= Duration::from_secs(self.settings.general.slideshow_seconds.into())
        }) && !self.viewer.loading
        {
            self.advance_slide(true);
        }
        self.update_viewer();
        self.viewer_windows();
        self.thumbs.collect(&ctx);
        self.details.collect();
        self.sort_media();
        themes::tick(&ctx);
        // Les signes ne restent que pendant la synchronisation.
        let plan = self.utility.sync.as_ref();
        let plan = plan.filter(|_| self.utility.tool == Some(Tool::Sync));
        if plan.is_some() != self.utility.signed {
            sync::annotate(plan);
            self.utility.signed = plan.is_some();
        }
        let area = view::content_area(ui, is_root());
        self.render(ui, area);
        self.quick_layer(ui, area);
        self.floating(&ctx);
        if let Some((p, a)) = self.pending.take() {
            self.action(p, a);
            ctx.request_repaint();
        }
        self.modal(&ctx);
        self.switcher(&ctx);
        self.drop_menu(&ctx);
        if let Some(link) = &mut self.link {
            link.hand_over(&ctx);
        }
        if self.dialog.is_none() {
            self.conflicts(&ctx);
        }
        if !ctx.input(|i| i.pointer.any_down()) {
            self.save_changes()
        }
    }
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.save_changes();
        if let Some(link) = &mut self.link {
            link.stop();
        }
    }
}

#[cfg(test)]
mod tests;

fn selected(t: &Tab) -> Vec<PathBuf> {
    selected_entries(t).map(|e| e.path.clone()).collect()
}

fn selected_entries(t: &Tab) -> impl Iterator<Item = &Entry> {
    t.filtered.iter().map(|&i| &t.list.rows[i]).filter(|e| {
        let p = &e.path;
        t.selection.paths.contains(p)
            && !p.ancestors().skip(1).any(|a| t.selection.paths.contains(a))
    })
}

#[cfg(test)]
mod workflow_tests;
