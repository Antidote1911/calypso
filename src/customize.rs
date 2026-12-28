//! Mode Personnaliser : les vraies barres se modifient à la souris. Rien n'est
//! enregistré avant **OK**.
use super::*;
use bars::{Item, Kind, Place, Setup, Show, Spot, after_insert, after_remove};
use barview::{Live, Look, measure, paint, picture};
use button::Editor;
use lang::t;
use menus::Pic;
use widgets::Icon;
use widgets::{Bar, Colors, Style, fill, outline, rect, text, width};

const LINE: f32 = 25.;
/// Survol nécessaire pour ouvrir un menu pendant un glisser, en secondes.
const WAIT: f64 = 0.45;

struct Drag {
    item: Item,
    /// Chemin de l'élément tiré. Absent : il vient des éléments à ajouter.
    from: Option<Vec<usize>>,
}
struct Target {
    spot: Vec<usize>,
    at: usize,
    line: Rect,
    layer: LayerId,
    allowed: bool,
}
pub struct Customize {
    /// État rendu par **Annuler**.
    pub before: Setup,
    undo: Vec<Setup>,
    redo: Vec<Setup>,
    drag: Option<Drag>,
    target: Option<Target>,
    /// Menu déplié, désigné par son chemin. Vide : aucun.
    open: Vec<usize>,
    selected: Option<Vec<usize>>,
    hover: Option<(Vec<usize>, f64)>,
    anchors: BTreeMap<Vec<usize>, Rect>,
    /// Liste d'origine proposée dans la fenêtre.
    origin: usize,
    /// Un élément a reçu le clic de cette image.
    hit: bool,
    /// Rubrique du catalogue. Absente : réglages des barres.
    group: Option<usize>,
    seek: String,
    /// Barre dont les réglages sont dépliés.
    detail: Option<usize>,
    clip: Option<Item>,
    editor: Option<Box<Editor>>,
    /// Texte collé en attente d'import.
    import: Option<String>,
    set_name: String,
    request: Option<Request>,
    /// Barres verrouillées, relevées au début du dessin.
    locked: BTreeSet<usize>,
}
/// Demande du menu contextuel, traitée après le dessin.
enum Request {
    Edit(Vec<usize>),
    Remove(Vec<usize>),
    Insert(Vec<usize>, usize, Box<Item>),
    Replace(Vec<usize>, Box<Item>),
}
/// Contenu échangé en texte.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Exchange {
    Item(Box<Item>),
    Bar(bars::Bar),
    Setup(Setup),
}
impl Exchange {
    pub fn read(text: &str) -> Result<Self, String> {
        if text.len() > 1 << 20 {
            return Err("Texte trop long".into());
        }
        serde_json::from_str(text.trim())
            .map_err(|_| "Ce texte ne décrit ni un bouton, ni une barre".into())
    }
    fn externals(&self) -> Vec<String> {
        let items: Vec<&Item> = match self {
            Self::Item(item) => vec![&**item],
            Self::Bar(bar) => bar.items.iter().collect(),
            Self::Setup(s) => s
                .bars
                .iter()
                .flat_map(|b| &b.items)
                .chain(&s.context)
                .chain(s.contexts.iter().flatten())
                .collect(),
        };
        items.into_iter().flat_map(Item::externals).collect()
    }
}
fn blank_button() -> Item {
    Item {
        label: "Nouveau bouton".into(),
        ..Default::default()
    }
}
fn blank_menu() -> Item {
    Item {
        label: "Nouveau menu".into(),
        kind: Kind::Menu,
        ..Default::default()
    }
}
fn novelties() -> Vec<Item> {
    let mut out = vec![
        blank_button(),
        blank_menu(),
        Item::separator(),
        Item::space(),
    ];
    out.extend(
        [
            Kind::Filter,
            Kind::Address,
            Kind::Search,
            Kind::Sizes,
            Kind::FreeSpace,
            Kind::Places,
            Kind::Volumes,
            Kind::Recents,
            Kind::Layouts,
            Kind::Scripts,
            Kind::Favorites,
            Kind::Columns,
            Kind::Groupings,
            Kind::Sieve,
            Kind::Openers,
        ]
        .map(|kind| Item {
            kind,
            ..Default::default()
        }),
    );
    out
}

/// Range des largeurs sur une ou plusieurs lignes. `grow` désigne l'espace
/// extensible, qui prend la place restante quand tout tient sur une ligne.
fn arrange(widths: &[f32], grow: Option<usize>, room: f32) -> (Vec<(f32, usize, f32)>, usize) {
    let total: f32 = widths.iter().sum();
    let extra = (room - total).max(0.);
    let (mut x, mut row) = (0., 0);
    let cells = widths
        .iter()
        .enumerate()
        .map(|(i, &w)| {
            let w = if total <= room && grow == Some(i) {
                w + extra
            } else {
                w
            };
            if x > 0. && x + w > room + 0.5 {
                x = 0.;
                row += 1;
            }
            let cell = (x, row, w);
            x += w;
            cell
        })
        .collect();
    (cells, row + 1)
}

/// Rang d'insertion sous le pointeur, avec le trait qui le montre.
fn insertion(cells: &[Rect], area: Rect, pos: Pos2, vertical: bool) -> (usize, Rect) {
    if vertical {
        let at = cells
            .iter()
            .position(|r| pos.y < r.center().y)
            .unwrap_or(cells.len());
        let y = match cells.get(at) {
            Some(r) => r.top(),
            None => cells.last().map_or(area.top() + 2., Rect::bottom),
        };
        return (at, rect(area.left(), y - 1., area.width(), 2.));
    }
    // La ligne la plus proche, puis le premier élément dont le milieu est à droite.
    let gap = |r: &Rect| (pos.y - r.center().y).abs();
    let Some(near) = cells.iter().min_by(|a, b| gap(a).total_cmp(&gap(b))) else {
        return (
            0,
            rect(area.left() + 9., area.top() + 3., 2., area.height() - 6.),
        );
    };
    let same = |r: &Rect| (r.center().y - near.center().y).abs() < 1.;
    let row: Vec<_> = (0..cells.len()).filter(|&i| same(&cells[i])).collect();
    let next = row.iter().find(|&&i| pos.x < cells[i].center().x);
    let (at, x) = match next {
        Some(&i) => (i, cells[i].left()),
        None => {
            let last = row[row.len() - 1];
            (last + 1, cells[last].right())
        }
    };
    (at, rect(x - 1., near.top(), 2., near.height()))
}

fn is_menu(item: &Item) -> bool {
    matches!(item.kind, Kind::Menu | Kind::MenuButton)
}
/// Largeur d'un élément pendant l'édition.
fn extent(ui: &Ui, room: f32, item: &Item, live: &Live, look: Look) -> f32 {
    match item.kind {
        Kind::Separator => 13.,
        Kind::Space => width(ui, "Espace") + 24.,
        kind if kind.dynamic() => width(ui, &item.title()) + 14.,
        kind if kind.field() => {
            let least = width(ui, &item.title()) + 14.;
            measure(ui, room, item, live, look).full.max(least)
        }
        _ => measure(ui, room, item, live, look).full.max(22.),
    }
}
#[allow(clippy::too_many_arguments)]
fn draw(
    ui: &mut Ui,
    r: Rect,
    id: impl std::hash::Hash + std::fmt::Debug,
    item: &Item,
    live: &Live,
    row: bool,
    active: bool,
    look: Look,
) -> Response {
    let c = Colors::new(ui.visuals().dark_mode);
    let mut style = Style {
        active,
        drag: true,
        image: row,
        side: look.side,
        ..Default::default()
    };
    let title = live.label(item);
    let r = r.shrink2(vec2(0.5, 0.));
    match item.kind {
        Kind::Separator => {
            let res = widgets::styled_button(ui, r, id, "", style, |_, _| {});
            let line = if row {
                rect(r.left() + 6., r.center().y, r.width() - 12., 1.)
            } else {
                rect(r.center().x, r.top() + 3., 1., r.height() - 6.)
            };
            fill(ui, line, c.edge);
            res
        }
        kind if kind == Kind::Space || kind.field() || kind.dynamic() => {
            style.color = Some(c.dim);
            let label = match item.kind {
                Kind::Space => "Espace".into(),
                _ => item.title(),
            };
            let res = widgets::styled_button(ui, r, id, &label, style, |_, _| {});
            if !row {
                outline(ui, r, c.line);
            }
            res
        }
        _ => {
            let image = picture(item, look);
            let shown = look.shown(item);
            let bare = !row && image.is_some() && shown == Show::Icon;
            let mut label = if bare { String::new() } else { title.clone() };
            if is_menu(item) && (row || !bare && shown != Show::Text) {
                label.push_str("  ▾");
            }
            style.image |= image.is_some();
            style.color = item.color.map(barview::rgb);
            style.background = item.background.map(barview::rgb);
            widgets::styled_button(ui, r, id, &label, style, |ui, at| {
                if let Some(image) = &image {
                    paint(ui, at, image, &title, look.side);
                }
            })
        }
    }
}

impl Customize {
    fn new(before: Setup) -> Self {
        Self {
            before,
            undo: vec![],
            redo: vec![],
            drag: None,
            target: None,
            open: vec![],
            selected: None,
            hover: None,
            anchors: BTreeMap::new(),
            origin: 0,
            hit: false,
            group: None,
            seek: String::new(),
            detail: None,
            clip: None,
            editor: None,
            import: None,
            set_name: String::new(),
            request: None,
            locked: BTreeSet::new(),
        }
    }
    fn commit(&mut self, setup: &mut Setup, next: Setup) -> bool {
        if next == *setup {
            return false;
        }
        self.undo.push(std::mem::replace(setup, next));
        self.redo.clear();
        true
    }
    fn forget_paths(&mut self) {
        self.open.clear();
        self.selected = None;
    }
    fn step(&mut self, setup: &mut Setup, back: bool) {
        let (from, to) = if back {
            (&mut self.undo, &mut self.redo)
        } else {
            (&mut self.redo, &mut self.undo)
        };
        if let Some(state) = from.pop() {
            to.push(std::mem::replace(setup, state));
            self.forget_paths();
        }
    }
    fn remove(&mut self, setup: &mut Setup, path: &[usize]) {
        let mut next = setup.clone();
        if next.remove(path).is_some() && self.commit(setup, next) {
            if !after_remove(&mut self.open, path) {
                self.open.clear();
            }
            self.selected = None;
        }
    }
    /// Fin d'un glisser.
    fn release(&mut self, setup: &mut Setup, copy: bool) {
        let Some(drag) = self.drag.take() else {
            return;
        };
        let Some(target) = self.target.take() else {
            if let Some(from) = drag.from.filter(|_| !copy) {
                self.remove(setup, &from);
            }
            return;
        };
        if !target.allowed {
            return;
        }
        let mut next = setup.clone();
        let mut place = [&target.spot[..], &[target.at]].concat();
        let mut open = std::mem::take(&mut self.open);
        match drag.from.filter(|_| !copy) {
            Some(from) => {
                let mut old = from;
                // Reposer un élément au même endroit ne compte pas.
                let same = old[..old.len() - 1] == target.spot[..]
                    && (old[old.len() - 1] == target.at || old[old.len() - 1] + 1 == target.at);
                if same || !next.insert(&target.spot, target.at, drag.item) {
                    self.open = open;
                    return;
                }
                after_insert(&mut old, &target.spot, target.at);
                after_insert(&mut open, &target.spot, target.at);
                next.remove(&old);
                after_remove(&mut place, &old);
                if !after_remove(&mut open, &old) {
                    open.clear();
                }
            }
            None => {
                if next.insert(&target.spot, target.at, drag.item) {
                    after_insert(&mut open, &target.spot, target.at);
                }
            }
        }
        if self.commit(setup, next) {
            self.selected = Some(place);
        }
        self.open = open;
    }
    /// Clic, début de glisser et ouverture d'un menu au survol.
    fn handle(&mut self, ui: &Ui, response: &Response, item: &Item, path: Vec<usize>) {
        self.anchors.insert(path.clone(), response.rect);
        if response.drag_started_by(PointerButton::Primary) {
            self.hit = true;
            if self.locked.contains(&path[0]) {
                return;
            }
            self.selected = Some(path.clone());
            self.drag = Some(Drag {
                item: item.clone(),
                from: Some(path),
            });
            return;
        }
        if response.double_clicked() {
            self.request = Some(Request::Edit(path.clone()));
        }
        if response.secondary_clicked() {
            self.selected = Some(path.clone());
        }
        Popup::context_menu(response)
            .id(response.id.with("édition"))
            .show(|ui| {
                if let Some(request) = self.item_menu(ui, item, &path) {
                    self.request = Some(request);
                    ui.close();
                }
            });
        if response.clicked() {
            self.hit = true;
            if is_menu(item) && !self.open.starts_with(&path) {
                self.open = path.clone();
            } else {
                // Refermer ce menu, ou ceux qui sont plus loin dans la cascade.
                self.open = path[..path.len() - 1].to_vec();
                if self.open.len() == 1 && ui.layer_id().order != Order::Foreground {
                    self.open.clear();
                }
            }
            self.selected = Some(path);
            return;
        }
        let Some(drag) = &self.drag else {
            return;
        };
        let over = ui
            .input(|i| i.pointer.latest_pos())
            .is_some_and(|p| response.rect.contains(p) && widgets::on_top(ui, p));
        if !over || !is_menu(item) || drag.from.as_ref() == Some(&path) {
            return;
        }
        let now = ui.input(|i| i.time);
        match &self.hover {
            Some((old, since)) if *old == path => {
                if now - since >= WAIT && !self.open.starts_with(&path) {
                    self.open = path;
                }
            }
            _ => self.hover = Some((path, now)),
        }
        ui.request_repaint_after(Duration::from_millis(100));
    }
    fn aim(&mut self, ui: &Ui, setup: &Setup, spot: &Spot, area: Rect, cells: &[Rect], row: bool) {
        let (Some(drag), Some(pos)) = (&self.drag, ui.input(|i| i.pointer.latest_pos())) else {
            return;
        };
        if !area.intersect(ui.clip_rect()).contains(pos) || !widgets::on_top(ui, pos) {
            return;
        }
        let (at, line) = insertion(cells, area, pos, row);
        // Un menu ne peut pas entrer dans lui-même.
        let inside = drag
            .from
            .as_ref()
            .is_some_and(|from| spot.starts_with(from) && !ui.input(|i| i.modifiers.command));
        self.target = Some(Target {
            spot: spot.to_vec(),
            at,
            line,
            layer: ui.layer_id(),
            allowed: !inside && setup.accepts(spot, &drag.item),
        });
    }
    /// Menu du clic droit sur un élément.
    fn item_menu(&mut self, ui: &mut Ui, item: &Item, path: &[usize]) -> Option<Request> {
        let mut out = None;
        let (&at, spot) = path.split_last()?;
        ui.set_min_width(210.);
        let new = |item| Request::Insert(spot.to_vec(), at, Box::new(item));
        let change = |item| Request::Replace(path.to_vec(), Box::new(item));
        if !matches!(item.kind, Kind::Separator | Kind::Space)
            && menus::line(ui, &Pic::command("rename"), t("Modifier…"), |b| b).clicked()
        {
            out = Some(Request::Edit(path.to_vec()));
        }
        let line = |ui: &mut Ui, id: &str, label: &str, key: &str| {
            menus::line(ui, &Pic::command(id), label, |b| b.shortcut_text(key)).clicked()
        };
        if line(ui, "cut", "Couper", "Ctrl+X") {
            self.clip = Some(item.clone());
            out = Some(Request::Remove(path.to_vec()));
        }
        if line(ui, "clip-copy", "Copier", "Ctrl+C") {
            self.clip = Some(item.clone());
            ui.close();
        }
        if let Some(clip) = &self.clip
            && line(ui, "paste", "Coller avant", "Ctrl+V")
        {
            out = Some(new(clip.clone()));
        }
        if line(ui, "duplicate", "Dupliquer", "") {
            out = Some(new(item.clone()));
        }
        if line(ui, "delete", "Supprimer", "Suppr") {
            out = Some(Request::Remove(path.to_vec()));
        }
        ui.separator();
        menus::sub(ui, &Pic::Drawn(Icon::Plus), t("Insérer avant"), |ui| {
            for item in novelties() {
                let label = item.title();
                if menus::line(ui, &Pic::of(&item), label, |b| b).clicked() {
                    out = Some(new(item));
                }
            }
        });
        if menus::line(ui, &Pic::Drawn(Icon::Split), t("Début de groupe"), |b| b).clicked() {
            out = Some(new(Item::separator()));
        }
        if matches!(item.kind, Kind::Button | Kind::Menu | Kind::MenuButton) {
            menus::sub(ui, &Pic::command("swap"), t("Convertir en"), |ui| {
                for (kind, label) in [
                    (Kind::Button, "Bouton"),
                    (Kind::Menu, "Menu"),
                    (Kind::MenuButton, "Bouton avec menu"),
                ] {
                    // Un menu garni ne devient un bouton qu'une fois vidé.
                    let ok = kind != Kind::Button || item.items.is_empty();
                    let button = Button::new(t(label)).selected(kind == item.kind);
                    if ui
                        .add_enabled(ok, button)
                        .on_disabled_hover_text(t("Videz d’abord ce menu"))
                        .clicked()
                    {
                        let mut item = item.clone();
                        if item.label.is_empty() {
                            item.label = item.title();
                        }
                        item.kind = kind;
                        out = Some(change(item));
                    }
                }
            });
            menus::sub(ui, &Pic::Drawn(Icon::Viewer), t("Afficher"), |ui| {
                for show in [Show::Auto, Show::Both, Show::Icon, Show::Text] {
                    if ui
                        .selectable_label(item.show == show, button::show_name(show))
                        .clicked()
                    {
                        out = Some(change(Item {
                            show,
                            ..item.clone()
                        }));
                    }
                }
            });
        }
        ui.separator();
        if menus::line(
            ui,
            &Pic::command("copy-path"),
            t("Copier comme texte"),
            |b| b,
        )
        .clicked()
        {
            if let Ok(text) = serde_json::to_string_pretty(&Exchange::Item(Box::new(item.clone())))
            {
                ui.ctx().copy_text(text);
            }
            ui.close();
        }
        out
    }
    fn answer(&mut self, setup: &mut Setup) {
        let Some(request) = self.request.take() else {
            return;
        };
        let locked = |path: &[usize]| {
            path.first()
                .and_then(|i| setup.bars.get(*i))
                .is_some_and(|b| b.locked)
        };
        let mut next = setup.clone();
        match request {
            Request::Edit(path) => {
                if let Some(item) = next.remove(&path)
                    && !matches!(item.kind, Kind::Separator | Kind::Space)
                    && !locked(&path)
                {
                    self.open.clear();
                    self.editor = Some(Box::new(Editor::new(path, item)));
                }
            }
            Request::Remove(path) => {
                if !locked(&path) {
                    self.remove(setup, &path);
                }
            }
            Request::Insert(spot, at, item) => {
                if next.accepts(&spot, &item) && next.insert(&spot, at, *item) {
                    after_insert(&mut self.open, &spot, at);
                    self.commit(setup, next);
                    self.selected = Some([&spot[..], &[at]].concat());
                }
            }
            Request::Replace(path, item) => {
                if let Some((&at, spot)) = path.split_last()
                    && next.accepts(spot, &item)
                    && next.remove(&path).is_some()
                {
                    next.insert(spot, at, *item);
                    self.commit(setup, next);
                }
            }
        }
    }
    /// Barre verticale : une case par élément.
    fn pillar(&mut self, ui: &mut Ui, setup: &Setup, index: usize, live: &Live, r: &mut Rect) {
        let bar = &setup.bars[index];
        let look = Look {
            show: Show::Icon,
            ..Look::of(bar)
        };
        let area = barview::dock(r, bar.place, look.row());
        let c = Colors::new(ui.visuals().dark_mode);
        fill(ui, area, c.bar);
        outline(ui, area.shrink(1.), widgets::BLUE.gamma_multiply(0.6));
        let mut y = area.top() + 4.;
        let mut rects = vec![];
        for (i, item) in bar.items.iter().enumerate() {
            let h = match item.kind {
                Kind::Separator => 11.,
                _ => look.side + 11.,
            };
            let r = rect(area.left() + 3., y, area.width() - 6., h);
            let path = vec![index, i];
            let active = self.selected.as_ref() == Some(&path) || self.open.starts_with(&path);
            let plain = matches!(item.kind, Kind::Button | Kind::Menu | Kind::MenuButton);
            let response = if plain && picture(item, look).is_some() || item.kind == Kind::Separator
            {
                draw(
                    ui,
                    r,
                    ("édition", index, i),
                    item,
                    live,
                    item.kind == Kind::Separator,
                    active,
                    look,
                )
            } else {
                // Pas d'icône : l'initiale du nom.
                let style = Style {
                    active,
                    drag: true,
                    ..Default::default()
                };
                let first: String = live.label(item).chars().take(1).collect();
                widgets::styled_button(ui, r, ("édition", index, i), &first, style, |_, _| {})
            };
            let response = response.on_hover_text(live.label(item));
            self.handle(ui, &response, item, path);
            rects.push(r);
            y += h;
        }
        self.aim(ui, setup, &[index], area, &rects, true);
    }
    /// Une barre complète, sur plusieurs lignes si la fenêtre est étroite.
    fn strip(&mut self, ui: &mut Ui, setup: &Setup, index: usize, live: &Live, r: &mut Rect) {
        let bar = &setup.bars[index];
        let look = Look::of(bar);
        let items = &bar.items;
        let w = r.width();
        let line = look.row();
        let widths: Vec<_> = items.iter().map(|i| extent(ui, w, i, live, look)).collect();
        let grow = items.iter().position(|i| i.kind == Kind::Space);
        let (cells, rows) = arrange(&widths, grow, w - 15.);
        let area = barview::dock(r, bar.place, line * rows as f32);
        let c = Colors::new(ui.visuals().dark_mode);
        Bar::new(ui, area, c);
        outline(ui, area.shrink(1.), widgets::BLUE.gamma_multiply(0.6));
        let mut rects = vec![];
        for (i, (item, (x, row, w))) in items.iter().zip(cells).enumerate() {
            let r = rect(
                area.left() + 9. + x,
                area.top() + 2. + line * row as f32,
                w,
                line - 5.,
            );
            let path = vec![index, i];
            let active = self.selected.as_ref() == Some(&path) || self.open.starts_with(&path);
            let id = ("édition", index, i);
            let response = draw(ui, r, id, item, live, false, active, look);
            self.handle(ui, &response, item, path);
            rects.push(r);
        }
        if items.is_empty() {
            text(
                ui,
                area.shrink2(vec2(14., 0.)),
                "Barre vide. Déposez un élément ici.",
                c.dim,
                Align::LEFT,
            );
        }
        self.aim(ui, setup, &[index], area, &rects, false);
    }
    /// Le menu déplié et ses parents.
    fn menus(&mut self, ctx: &Context, setup: &mut Setup, live: &Live) {
        let first = if self.open.first() >= Some(&setup.bars.len()) {
            1
        } else {
            2
        };
        for depth in first..=self.open.len() {
            let Some(spot) = self.open.get(..depth).map(<[_]>::to_vec) else {
                break;
            };
            let Some(anchor) = self.anchors.get(&spot).copied() else {
                break;
            };
            let Some(items) = setup.items_mut(&spot).map(|i| i.clone()) else {
                self.open.clear();
                break;
            };
            let pos = if depth == first {
                anchor.left_bottom()
            } else {
                anchor.right_top()
            };
            egui::Area::new(Id::unique(("menu édité", &spot)))
                .order(Order::Foreground)
                .fixed_pos(pos)
                .constrain(true)
                .show(ctx, |ui| {
                    egui::Frame::menu(ui.style()).show(ui, |ui| {
                        ui.spacing_mut().item_spacing = Vec2::ZERO;
                        let w = items
                            .iter()
                            .map(|i| width(ui, &live.label(i)) + 48.)
                            .fold(180., f32::max);
                        ScrollArea::vertical()
                            .max_height(ctx.content_rect().height() - 40.)
                            .min_scrolled_height(ctx.content_rect().height() - 40.)
                            .show(ui, |ui| {
                                self.lines(ui, setup, &spot, &items, live, w);
                            });
                    });
                });
        }
    }
    fn lines(
        &mut self,
        ui: &mut Ui,
        setup: &Setup,
        spot: &Spot,
        items: &[Item],
        live: &Live,
        w: f32,
    ) {
        let mut rects = vec![];
        for (i, item) in items.iter().enumerate() {
            let h = if item.kind == Kind::Separator {
                11.
            } else {
                LINE
            };
            let (_, r) = ui.allocate_space(vec2(w, h));
            let path = [spot, &[i]].concat();
            let active = self.selected.as_ref() == Some(&path) || self.open.starts_with(&path);
            let response = draw(
                ui,
                r,
                ("ligne", &path),
                item,
                live,
                true,
                active,
                Look::plain(),
            );
            self.handle(ui, &response, item, path);
            rects.push(r);
        }
        if items.is_empty() {
            let (_, r) = ui.allocate_space(vec2(w, LINE));
            let c = Colors::new(ui.visuals().dark_mode);
            text(ui, r, "Menu vide", c.dim, Align::Center);
        }
        let area = ui.min_rect().expand(5.);
        self.aim(ui, setup, spot, area, &rects, true);
    }
    /// Éléments d'une liste, à tirer vers une barre ou un menu.
    fn stock(&mut self, ui: &mut Ui, salt: &str, items: &[Item], live: &Live) {
        let room = ui.available_width();
        let widths: Vec<_> = items
            .iter()
            .map(|i| match i.kind {
                // Trop fin pour être saisi : il porte son nom.
                Kind::Separator => width(ui, "Séparateur") + 18.,
                _ => extent(ui, 700., i, live, Look::plain()) + 4.,
            })
            .collect();
        let (cells, rows) = arrange(&widths, None, room);
        let (_, area) = ui.allocate_space(vec2(room, rows as f32 * 28.));
        for (i, (item, (x, row, w))) in items.iter().zip(cells).enumerate() {
            let r = rect(area.left() + x, area.top() + row as f32 * 28., w - 4., 26.);
            let response = if item.kind == Kind::Separator {
                let style = Style {
                    drag: true,
                    color: Some(Colors::new(ui.visuals().dark_mode).dim),
                    ..Default::default()
                };
                widgets::styled_button(ui, r, (salt, i), "Séparateur", style, |_, _| {})
            } else {
                draw(ui, r, (salt, i), item, live, false, false, Look::plain())
            };
            let response = response.on_hover_text(t("Glisser vers une barre ou un menu"));
            outline(ui, r, Colors::new(ui.visuals().dark_mode).line);
            if response.drag_started_by(PointerButton::Primary) {
                self.hit = true;
                self.drag = Some(Drag {
                    item: item.clone(),
                    from: None,
                });
            }
        }
    }
    /// Fenêtre de réglage. Renvoie la fin demandée : vrai pour **OK**.
    fn panel(
        &mut self,
        ui: &mut Ui,
        setup: &mut Setup,
        live: &Live,
        sets: &mut BTreeMap<String, Setup>,
        scripts: &[String],
    ) -> Option<bool> {
        let mut end = None;
        ui.set_width(600.);
        ui.weak(t(
            "Glissez pour déplacer, Ctrl duplique, lâcher dehors retire. \
             Double-clic ou clic droit pour modifier.",
        ));
        ui.horizontal(|ui| {
            if ui
                .selectable_label(self.group.is_none(), t("Barres"))
                .clicked()
            {
                self.group = None;
            }
            for (i, name) in commands::GROUPS
                .into_iter()
                .chain(["Scripts", "Nouveau", "Origine"])
                .enumerate()
            {
                if ui
                    .selectable_label(self.group == Some(i), t(name))
                    .clicked()
                {
                    self.group = Some(i);
                }
            }
        });
        ui.separator();
        let mut next = setup.clone();
        ScrollArea::vertical()
            .id_salt("réglages")
            .max_height(270.)
            .min_scrolled_height(270.)
            .auto_shrink(false)
            .show(ui, |ui| match self.group {
                None => self.settings(ui, &mut next, sets),
                Some(i) => self.catalog(ui, i, live, scripts),
            });
        ui.separator();
        ui.horizontal(|ui| {
            let mut step = None;
            for (possible, label, hint, back) in [
                (!self.undo.is_empty(), "Défaire", "Ctrl+Z", true),
                (!self.redo.is_empty(), "Refaire", "Ctrl+Y", false),
            ] {
                if ui
                    .add_enabled(possible, Button::new(t(label)))
                    .on_hover_text(t(hint))
                    .clicked()
                {
                    step = Some(back);
                }
            }
            if ui
                .button(t("Tout rétablir"))
                .on_hover_text(t("Barres et menus d’origine. Les lanceurs sont gardés."))
                .clicked()
            {
                next.reset_all();
            }
            if ui
                .button(t("Coller un texte…"))
                .on_hover_text(t(
                    "Importer un bouton, une barre ou un jeu copié comme texte",
                ))
                .clicked()
            {
                self.import = Some(String::new());
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button(t("Annuler")).clicked() {
                    end = Some(false);
                }
                if ui.button(t("     OK     ")).clicked() {
                    end = Some(true);
                }
            });
            if let Some(back) = step {
                self.step(setup, back);
                next = setup.clone();
            }
        });
        if self.commit(setup, next) {
            self.forget_paths();
        }
        end
    }
    /// Commandes et éléments à glisser.
    fn catalog(&mut self, ui: &mut Ui, group: usize, live: &Live, scripts: &[String]) {
        let count = commands::GROUPS.len();
        if group == count + 1 {
            ui.label(t("Éléments vides, champs et listes tenues à jour :"));
            self.stock(ui, "nouveau", &novelties(), live);
            return;
        }
        if group == count + 2 {
            let mut origin = Setup::standard();
            let mut spots = origin.spots();
            self.origin = self.origin.min(spots.len() - 1);
            ComboBox::from_id_salt("origine")
                .width(360.)
                .height(320.)
                .selected_text(&spots[self.origin].0)
                .show_ui(ui, |ui| {
                    for (i, (name, _)) in spots.iter().enumerate() {
                        ui.selectable_value(&mut self.origin, i, t(name));
                    }
                });
            let (_, spot) = spots.swap_remove(self.origin);
            if let Some(items) = origin.items_mut(&spot) {
                self.stock(ui, "origine", items, live);
            }
            return;
        }
        if group == count {
            if scripts.is_empty() {
                ui.weak(t("Aucun script. Créez-en un avec Ctrl+F10."));
            }
            for name in scripts {
                let about = live.about(name);
                let note = if about.is_empty() {
                    "Script enregistré"
                } else {
                    &about
                };
                self.offer(ui, Item::script(name), live, "", note);
            }
            return;
        }
        ui.add(
            TextEdit::singleline(&mut self.seek)
                .hint_text(t("Chercher dans toutes les commandes"))
                .desired_width(300.),
        );
        let needle = self.seek.trim().to_lowercase();
        for c in commands::list() {
            let fits = if needle.is_empty() {
                c.group() == commands::GROUPS[group]
            } else {
                c.label.to_lowercase().contains(&needle) || c.id.contains(&needle)
            };
            if fits {
                let key = live.shortcut(c);
                self.offer(ui, Item::tool(c.id), live, &key, c.group());
            }
        }
    }
    /// Une ligne du catalogue.
    fn offer(&mut self, ui: &mut Ui, item: Item, live: &Live, key: &str, note: &str) {
        let (_, r) = ui.allocate_space(vec2(ui.available_width(), LINE));
        let id = ("catalogue", item.title(), note);
        let response = draw(ui, r, id, &item, live, true, false, Look::plain());
        let c = Colors::new(ui.visuals().dark_mode);
        let area = r.shrink2(vec2(10., 0.));
        text(ui, area, key, c.text, Align::RIGHT);
        let mut middle = area;
        middle.min.x += area.width() * 0.55;
        text(ui, middle, note, c.dim, Align::LEFT);
        if response
            .on_hover_text(t("Glisser vers une barre ou un menu"))
            .drag_started_by(PointerButton::Primary)
        {
            self.hit = true;
            self.drag = Some(Drag { item, from: None });
        }
    }
    fn settings(&mut self, ui: &mut Ui, next: &mut Setup, sets: &mut BTreeMap<String, Setup>) {
        const PLACES: [(Place, &str); 5] = [
            (Place::Top, "Haut"),
            (Place::Bottom, "Bas"),
            (Place::Left, "Gauche"),
            (Place::Right, "Droite"),
            (Place::Floating, "Flottante"),
        ];
        let mut order = None;
        let mut gone = None;
        let mut double = None;
        for i in 0..next.bars.len() {
            let open = self.detail == Some(i);
            ui.horizontal(|ui| {
                let bar = &mut next.bars[i];
                ui.checkbox(&mut bar.visible, "")
                    .on_hover_text(t("Afficher"));
                let name = if bar.name.is_empty() {
                    "Sans nom"
                } else {
                    &bar.name
                };
                let button = Button::new(t(name))
                    .selected(open)
                    .min_size(vec2(230., 22.));
                if ui.add(button).clicked() {
                    self.detail = (!open).then_some(i);
                }
                if ui.add_enabled(i > 0, Button::new(t("Monter"))).clicked() {
                    order = Some((i, i - 1));
                }
                if ui
                    .add_enabled(i + 1 < next.bars.len(), Button::new(t("Descendre")))
                    .clicked()
                {
                    order = Some((i, i + 1));
                }
                self.origin_button(ui, next, i);
            });
            if !open {
                continue;
            }
            let bar = &mut next.bars[i];
            ui.indent(("barre", i), |ui| {
                ui.horizontal(|ui| {
                    ui.label(t("Nom"));
                    ui.add(TextEdit::singleline(&mut bar.name).desired_width(170.));
                    ComboBox::from_id_salt("place")
                        .width(90.)
                        .selected_text(PLACES.iter().find(|p| p.0 == bar.place).map_or("", |p| p.1))
                        .show_ui(ui, |ui| {
                            for (place, name) in PLACES {
                                ui.selectable_value(&mut bar.place, place, t(name));
                            }
                        });
                    ComboBox::from_id_salt("textes")
                        .width(120.)
                        .selected_text(button::show_name(bar.show))
                        .show_ui(ui, |ui| {
                            for show in [Show::Auto, Show::Both, Show::Icon, Show::Text] {
                                ui.selectable_value(&mut bar.show, show, button::show_name(show));
                            }
                        });
                });
                ui.horizontal(|ui| {
                    ui.checkbox(&mut bar.large, t("Grandes icônes"));
                    ui.checkbox(&mut bar.locked, t("Verrouillée"));
                    if bar.place == Place::Floating {
                        ui.checkbox(&mut bar.window, t("Fenêtre séparée"))
                            .on_hover_text(t("Peut sortir de Calypso, vers un autre écran"));
                        ui.checkbox(&mut bar.upright, t("En colonne"));
                        ui.add_enabled(!bar.window, Checkbox::new(&mut bar.shy, t("Se replie")))
                            .on_hover_text(t("Montre ses boutons quand le pointeur passe dessus"));
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(t("Seulement en vue"));
                    const VIEWS: [(Option<View>, &str); 4] = [
                        (None, "Toutes"),
                        (Some(View::Details), "Détails"),
                        (Some(View::Tiles), "Mosaïque"),
                        (Some(View::Thumbnails), "Miniatures"),
                    ];
                    ComboBox::from_id_salt("vue")
                        .width(100.)
                        .selected_text(VIEWS.iter().find(|v| v.0 == bar.view).map_or("", |v| v.1))
                        .show_ui(ui, |ui| {
                            for (view, name) in VIEWS {
                                ui.selectable_value(&mut bar.view, view, t(name));
                            }
                        });
                    ui.label(t("et dans"));
                    ui.add(
                        TextEdit::singleline(&mut bar.folder)
                            .hint_text(t("*/Images*"))
                            .desired_width(150.),
                    );
                });
                ui.horizontal(|ui| {
                    if ui.button(t("Dupliquer")).clicked() {
                        double = Some(i);
                    }
                    if ui.button(t("Copier comme texte")).clicked()
                        && let Ok(text) = serde_json::to_string_pretty(&Exchange::Bar(bar.clone()))
                    {
                        ui.ctx().copy_text(text);
                    }
                    if ui
                        .add_enabled(!Setup::builtin(&bar.id), Button::new(t("Supprimer")))
                        .on_disabled_hover_text(t("Une barre d’origine se masque seulement"))
                        .clicked()
                    {
                        gone = Some(i);
                    }
                });
            });
        }
        if let Some((a, b)) = order {
            next.bars.swap(a, b);
            if self.detail == Some(a) {
                self.detail = Some(b);
            }
        }
        if let Some(i) = double {
            let mut bar = next.bars[i].clone();
            bar.id = next.fresh_id();
            bar.name = format!("{} (copie)", bar.name);
            bar.locked = false;
            next.bars.insert(i + 1, bar);
            self.detail = Some(i + 1);
        }
        if let Some(i) = gone {
            next.bars.remove(i);
            self.detail = None;
        }
        if ui.button(t("Nouvelle barre")).clicked() {
            next.bars.push(bars::Bar {
                id: next.fresh_id(),
                name: "Nouvelle barre".into(),
                visible: true,
                ..Default::default()
            });
            self.detail = Some(next.bars.len() - 1);
        }
        ui.separator();
        ui.label(t("Menus du clic droit"));
        ui.horizontal_wrapped(|ui| {
            for (k, name) in bars::CONTEXTS.into_iter().enumerate() {
                let i = next.bars.len() + k;
                let open = self.open.first() == Some(&i);
                let response = ui.add(Button::new(t(name)).selected(open));
                self.anchors.insert(vec![i], response.rect);
                if response.clicked() {
                    self.hit = true;
                    self.open = if open { vec![] } else { vec![i] };
                }
                // Pendant un glisser, le survol suffit.
                if self.drag.is_some()
                    && ui
                        .input(|i| i.pointer.latest_pos())
                        .is_some_and(|p| response.rect.contains(p) && widgets::on_top(ui, p))
                {
                    self.open = vec![i];
                }
            }
        });
        ui.separator();
        ui.label(t("Jeux de barres enregistrés"));
        let mut gone = None;
        for (name, set) in sets.iter() {
            ui.horizontal(|ui| {
                ui.add_sized([230., 22.], Label::new(name).truncate());
                if ui.button(t("Utiliser")).clicked() {
                    *next = set.clone().complete();
                    self.detail = None;
                }
                if ui.button(t("Copier comme texte")).clicked()
                    && let Ok(text) = serde_json::to_string_pretty(&Exchange::Setup(set.clone()))
                {
                    ui.ctx().copy_text(text);
                }
                if ui.button(t("Supprimer")).clicked() {
                    gone = Some(name.clone());
                }
            });
        }
        if let Some(name) = gone {
            sets.remove(&name);
        }
        ui.horizontal(|ui| {
            ui.add(
                TextEdit::singleline(&mut self.set_name)
                    .hint_text(t("Nom du jeu"))
                    .desired_width(222.),
            );
            let name = self.set_name.trim().to_owned();
            let label = if sets.contains_key(&name) {
                "Remplacer"
            } else {
                "Enregistrer les barres actuelles"
            };
            if ui
                .add_enabled(!name.is_empty(), Button::new(t(label)))
                .clicked()
            {
                sets.insert(name, next.clone());
                self.set_name.clear();
            }
        });
    }
    /// Import d'un texte, commandes externes montrées d'abord.
    fn import_ui(&mut self, ui: &mut Ui, setup: &mut Setup) {
        let Some(mut text) = self.import.take() else {
            return;
        };
        let mut keep = true;
        ui.set_width(500.);
        ui.label(t(
            "Collez ici le texte d’un bouton, d’une barre ou d’un jeu.",
        ));
        ScrollArea::vertical()
            .id_salt("texte importé")
            .max_height(160.)
            .show(ui, |ui| {
                ui.add(
                    TextEdit::multiline(&mut text)
                        .code_editor()
                        .desired_rows(7)
                        .desired_width(485.),
                );
            });
        let read = (!text.trim().is_empty()).then(|| Exchange::read(&text));
        if let Some(Err(e)) = &read {
            ui.colored_label(widgets::RED, e);
        }
        if let Some(Ok(found)) = &read {
            let runs = found.externals();
            if runs.is_empty() {
                ui.label(t("Aucun programme externe."));
            } else {
                ui.colored_label(
                    widgets::RED,
                    t("Ces programmes pourront être lancés par les boutons :"),
                );
                for run in runs.iter().take(12) {
                    ui.monospace(run);
                }
                if runs.len() > 12 {
                    ui.label(format!("et {} autres", runs.len() - 12));
                }
            }
        }
        ui.horizontal(|ui| {
            let ready = matches!(read, Some(Ok(_)));
            if ui.add_enabled(ready, Button::new(t("Importer"))).clicked()
                && let Some(Ok(found)) = read
            {
                let mut next = setup.clone();
                match found {
                    // Un bouton seul se pose avec Ctrl+V ou le clic droit.
                    Exchange::Item(item) => self.clip = Some(*item),
                    Exchange::Bar(mut bar) => {
                        bar.id = next.fresh_id();
                        bar.visible = true;
                        next.bars.push(bar);
                    }
                    Exchange::Setup(set) => next = set.complete(),
                }
                self.commit(setup, next);
                keep = false;
            }
            keep &= !ui.button(t("Fermer")).clicked();
        });
        self.import = keep.then_some(text);
    }
    fn origin_button(&mut self, ui: &mut Ui, next: &mut Setup, i: usize) {
        let mut reset = next.clone();
        let possible = reset.reset(&[i]) && reset != *next;
        if ui
            .add_enabled(possible, Button::new(t("Rétablir")))
            .on_hover_text(t("Contenu d’origine. Les lanceurs sont gardés."))
            .clicked()
        {
            *next = reset;
        }
    }
    /// Élément tiré, repère d'insertion et effet du lâcher.
    fn ghost(&self, ctx: &Context, live: &Live) {
        let (Some(drag), Some(pos)) = (&self.drag, ctx.input(|i| i.pointer.latest_pos())) else {
            return;
        };
        let copy = ctx.input(|i| i.modifiers.command);
        let color = match &self.target {
            Some(t) if t.allowed => widgets::BLUE,
            _ => widgets::RED,
        };
        let title = live.label(&drag.item);
        let label = match &self.target {
            Some(t) if !t.allowed => format!("{title} · impossible ici"),
            Some(_) if copy && drag.from.is_some() => format!("{title} · dupliquer"),
            None if drag.from.is_some()
                && !copy
                && ctx
                    .layer_id_at(pos)
                    .is_none_or(|l| l.order == Order::Background) =>
            {
                format!("{title} · retirer")
            }
            _ => title,
        };
        if let Some(t) = self.target.as_ref().filter(|t| t.allowed) {
            ctx.layer_painter(t.layer).rect_filled(t.line, 0., color);
        }
        let layer = LayerId::new(Order::Tooltip, Id::unique("élément tiré"));
        let painter = ctx.layer_painter(layer);
        let galley = painter.layout_no_wrap(label, FontId::proportional(13.), Color32::WHITE);
        let size = galley.size() + vec2(14., 8.);
        let mut at = pos + vec2(14., 12.);
        at.x = at.x.min(ctx.content_rect().right() - size.x).max(0.);
        painter.rect_filled(Rect::from_min_size(at, size), 3., color);
        painter.galley(at + vec2(7., 4.), galley, Color32::WHITE);
        ctx.set_cursor_icon(match &self.target {
            Some(t) if !t.allowed => CursorIcon::NotAllowed,
            _ => CursorIcon::Grabbing,
        });
    }
}

impl Calypso {
    pub fn start_customize(&mut self) {
        if self.customize.is_none() {
            self.customize = Some(Box::new(Customize::new(self.bars.clone())));
        }
    }
    pub fn end_customize(&mut self, keep: bool) {
        let Some(edit) = self.customize.take() else {
            return;
        };
        if keep {
            self.dirty |= self.bars != edit.before;
        } else {
            self.bars = edit.before;
        }
    }
    /// Barres du haut pendant l'édition. Renvoie leur hauteur.
    pub fn edit_bars(&mut self, ui: &mut Ui, r: &mut Rect, live: &Live) {
        let Some(mut edit) = self.customize.take() else {
            return;
        };
        edit.target = None;
        edit.hit = false;
        edit.anchors.clear();
        edit.locked = (0..self.bars.bars.len())
            .filter(|&i| self.bars.bars[i].locked)
            .collect();
        for place in [Place::Top, Place::Bottom, Place::Left, Place::Right] {
            for (i, bar) in self.bars.bars.iter().enumerate() {
                if bar.visible && bar.place == place {
                    if bar.vertical() {
                        edit.pillar(ui, &self.bars, i, live, r);
                    } else {
                        edit.strip(ui, &self.bars, i, live, r);
                    }
                }
            }
        }
        self.customize = Some(edit);
    }
    /// Fenêtres du mode, puis fin du glisser.
    pub fn customize_windows(&mut self, ctx: &Context) {
        let Some(mut edit) = self.customize.take() else {
            return;
        };
        let live = self.live(self.active);
        for (i, bar) in self.bars.bars.iter().enumerate() {
            if bar.place == Place::Floating && bar.visible {
                egui::Window::new(&bar.name)
                    .id(Id::unique(("barre", &bar.id)))
                    .default_width(354.)
                    .default_pos(pos2(260., 160.))
                    .show(ctx, |ui| {
                        let top = ui.cursor().left_top();
                        let mut room = rect(top.x, top.y, ui.available_width(), 2000.);
                        edit.strip(ui, &self.bars, i, &live, &mut room);
                        ui.allocate_space(vec2(room.width(), room.top() - top.y));
                    });
            }
        }
        let scripts: Vec<_> = self.settings.personal.scripts.keys().cloned().collect();
        if let Some(mut editor) = edit.editor.take() {
            let end = egui::Window::new(format!("Modifier « {} »", live.label(&editor.item)))
                .id(Id::unique("éditeur de bouton"))
                .collapsible(false)
                .resizable(false)
                .default_pos(pos2(120., 110.))
                .show(ctx, |ui| {
                    editor.ui(ui, &self.bars, &self.settings.shortcuts, &scripts)
                })
                .and_then(|r| r.inner)
                .flatten();
            if let Some(action) = editor.test.take() {
                self.pending = Some((self.active, action));
            }
            match end {
                None => edit.editor = Some(editor),
                Some(true) => {
                    edit.request = Some(Request::Replace(editor.path, Box::new(editor.item)));
                }
                Some(false) => {}
            }
        }
        if edit.import.is_some() {
            egui::Window::new("Coller un texte")
                .collapsible(false)
                .resizable(false)
                .default_pos(pos2(160., 130.))
                .show(ctx, |ui| edit.import_ui(ui, &mut self.bars));
        }
        let screen = ctx.content_rect();
        let end = egui::Window::new("Personnaliser les barres")
            .id(Id::unique("personnaliser"))
            .collapsible(true)
            .resizable(false)
            .default_pos(pos2(
                (screen.center().x - 300.).max(0.),
                (screen.bottom() - 455.).max(100.),
            ))
            .show(ctx, |ui| {
                ScrollArea::vertical()
                    .max_height((screen.height() - 90.).max(150.))
                    .min_scrolled_height((screen.height() - 90.).max(150.))
                    .show(ui, |ui| {
                        let sets = &mut self.settings.bar_sets;
                        let count = sets.len();
                        let end = edit.panel(ui, &mut self.bars, &live, sets, &scripts);
                        self.dirty |= count != sets.len();
                        end
                    })
                    .inner
            })
            .and_then(|r| r.inner)
            .flatten();
        edit.menus(ctx, &mut self.bars, &live);
        edit.answer(&mut self.bars);
        edit.ghost(ctx, &live);
        let (down, clicked, pos, copy) = ctx.input(|i| {
            (
                i.pointer.primary_down(),
                i.pointer.primary_pressed(),
                i.pointer.latest_pos(),
                i.modifiers.command,
            )
        });
        if edit.drag.is_some() {
            if !down {
                // Lâcher sur une fenêtre, à côté d'une liste, ne retire rien.
                let near = pos
                    .and_then(|p| ctx.layer_id_at(p))
                    .is_some_and(|l| l.order != Order::Background);
                if pos.is_some() && (edit.target.is_some() || !near) {
                    edit.release(&mut self.bars, copy);
                } else {
                    edit.drag = None;
                }
                edit.hover = None;
                ctx.request_repaint();
            }
        } else if clicked && !edit.open.is_empty() {
            // Un clic ailleurs referme le menu.
            let bars = pos.is_some_and(|p| edit.anchors.values().any(|r| r.contains(p)));
            let menu = pos
                .and_then(|p| ctx.layer_id_at(p))
                .is_some_and(|l| l.order == Order::Foreground);
            if !bars && !menu {
                edit.open.clear();
            }
        }
        self.customize = Some(edit);
        if let Some(keep) = end {
            self.end_customize(keep);
        }
    }
    pub fn customize_key(&mut self, key: Key, mods: Modifiers) {
        let Some(mut edit) = self.customize.take() else {
            return;
        };
        if edit.editor.as_ref().is_some_and(|e| e.busy()) {
            self.customize = Some(edit);
            return;
        }
        let mut quit = false;
        match key {
            Key::Escape if edit.editor.as_mut().is_some_and(|e| e.step_back()) => {}
            Key::Escape if edit.editor.take().is_some() || edit.import.take().is_some() => {}
            Key::Escape if edit.drag.take().is_some() => {}
            Key::Escape if !edit.open.is_empty() => edit.open.clear(),
            Key::Escape if edit.before == self.bars => quit = true,
            Key::Escape => self.notify("Choisissez OK pour garder les changements, ou Annuler"),
            Key::Z if mods.command && edit.drag.is_none() => {
                edit.step(&mut self.bars, !mods.shift);
            }
            Key::Y if mods.command && edit.drag.is_none() => edit.step(&mut self.bars, false),
            Key::C | Key::X | Key::V
                if mods.command && edit.drag.is_none() && edit.editor.is_none() =>
            {
                if let Some(path) = edit.selected.clone()
                    && let Some((&at, spot)) = path.split_last()
                {
                    if key == Key::V {
                        if let Some(clip) = edit.clip.clone() {
                            edit.request = Some(Request::Insert(spot.to_vec(), at, Box::new(clip)));
                        }
                    } else if let Some(item) = self
                        .bars
                        .items_mut(spot)
                        .and_then(|items| items.get(at).cloned())
                    {
                        edit.clip = Some(item);
                        if key == Key::X {
                            edit.request = Some(Request::Remove(path));
                        }
                    }
                }
            }
            Key::Delete if edit.drag.is_none() && edit.editor.is_none() => {
                edit.request = edit.selected.clone().map(Request::Remove);
            }
            _ => {}
        }
        self.customize = Some(edit);
        if quit {
            self.end_customize(false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(spot: &[usize], at: usize) -> Option<Target> {
        Some(Target {
            spot: spot.to_vec(),
            at,
            line: Rect::ZERO,
            layer: LayerId::background(),
            allowed: true,
        })
    }
    fn drag(setup: &mut Setup, path: &[usize]) -> Option<Drag> {
        let (&i, spot) = path.split_last().unwrap();
        Some(Drag {
            item: setup.items_mut(spot).unwrap()[i].clone(),
            from: Some(path.to_vec()),
        })
    }

    #[test]
    fn text_exchange_shows_programs_and_keeps_everything() {
        let mut menu = blank_menu();
        menu.items = vec![
            Item {
                run: bars::Run::Steps("commande Copier\nexec rm {selection}".into()),
                keys: vec!["Ctrl+K".into()],
                hide: true,
                ..blank_button()
            },
            Item {
                right: bars::Run::Program {
                    command: "gimp".into(),
                    desktop: None,
                    argument: Default::default(),
                },
                ..blank_button()
            },
        ];
        let text = serde_json::to_string(&Exchange::Item(Box::new(menu.clone()))).unwrap();
        let read = Exchange::read(&text).unwrap();
        assert_eq!(read.externals(), ["exec rm {selection}", "gimp"]);
        assert_eq!(read, Exchange::Item(Box::new(menu)));
        assert!(Exchange::read("{\"Bar\": 3}").is_err());
        assert!(Exchange::read("coucou").is_err());
        // Tout ce que propose le catalogue trouve au moins une place.
        let setup = Setup::standard();
        for item in novelties() {
            assert!(
                setup.accepts(&[1], &item) || setup.accepts(&[0, 0], &item),
                "{}",
                item.title()
            );
        }
    }
    #[test]
    fn locked_bars_refuse_changes_and_requests_can_be_undone() {
        let mut setup = Setup::standard();
        let mut edit = Customize::new(setup.clone());
        let before = setup.clone();
        edit.request = Some(Request::Insert(vec![1], 0, Box::new(blank_button())));
        edit.answer(&mut setup);
        assert_eq!(setup.bars[1].items[0].title(), "Nouveau bouton");
        assert_eq!(edit.selected, Some(vec![1, 0]));
        edit.request = Some(Request::Remove(vec![1, 0]));
        edit.answer(&mut setup);
        assert_eq!(setup, before);
        setup.bars[1].locked = true;
        let locked = setup.clone();
        for request in [
            Request::Remove(vec![1, 0]),
            Request::Insert(vec![1], 0, Box::new(blank_button())),
            Request::Replace(vec![1, 0], Box::new(blank_button())),
        ] {
            edit.request = Some(request);
            edit.answer(&mut setup);
            assert_eq!(setup, locked);
        }
    }
    #[test]
    fn bars_wrap_and_the_space_takes_the_rest() {
        let (cells, rows) = arrange(&[50., 30., 20.], Some(1), 200.);
        assert_eq!(rows, 1);
        assert_eq!(cells, [(0., 0, 50.), (50., 0, 130.), (180., 0, 20.)]);
        let (cells, rows) = arrange(&[50., 30., 40.], Some(1), 85.);
        assert_eq!(rows, 2);
        assert_eq!(cells, [(0., 0, 50.), (50., 0, 30.), (0., 1, 40.)]);
        // Un élément plus large que la barre ne boucle pas.
        assert_eq!(arrange(&[500., 10.], None, 100.).1, 2);
        assert_eq!(arrange(&[], None, 100.), (vec![], 1));
    }
    #[test]
    fn insertion_follows_the_pointer() {
        let area = rect(0., 0., 100., 64.);
        let cells = [
            rect(0., 0., 40., 30.),
            rect(40., 0., 40., 30.),
            rect(0., 32., 40., 30.),
        ];
        let at = |x, y| insertion(&cells, area, pos2(x, y), false).0;
        assert_eq!([at(5., 10.), at(30., 10.), at(95., 10.)], [0, 1, 2]);
        assert_eq!([at(5., 50.), at(90., 50.)], [2, 3]);
        let rows = [rect(0., 0., 50., 20.), rect(0., 20., 50., 20.)];
        let at = |y| insertion(&rows, area, pos2(9., y), true).0;
        assert_eq!([at(2.), at(15.), at(60.)], [0, 1, 2]);
        assert_eq!(insertion(&[], area, pos2(9., 9.), false).0, 0);
        assert_eq!(insertion(&[], area, pos2(9., 9.), true).0, 0);
    }
    #[test]
    fn drops_move_copy_remove_and_undo() {
        let start = Setup::standard();
        let mut setup = start.clone();
        let mut edit = Customize::new(start.clone());
        // De la barre Opérations vers le menu Fichier, resté déplié.
        edit.open = vec![0, 0];
        edit.drag = drag(&mut setup, &[1, 0]);
        edit.target = target(&[0, 0], 1);
        edit.release(&mut setup, false);
        assert_eq!(setup.items_mut(&[0, 0]).unwrap()[1].title(), "Copier");
        assert_eq!(setup.bars[1].items.len(), start.bars[1].items.len() - 1);
        assert_eq!(edit.selected, Some(vec![0, 0, 1]));
        assert_eq!(edit.open, [0, 0]);
        // Déplacer le menu déplié le referme.
        edit.drag = drag(&mut setup, &[0, 0]);
        edit.target = target(&[0], 3);
        edit.release(&mut setup, false);
        assert_eq!(setup.bars[0].items[2].title(), "Fichier");
        assert!(edit.open.is_empty());
        // Même place, avant ou après : rien à défaire.
        for at in [2, 3] {
            edit.drag = drag(&mut setup, &[0, 2]);
            edit.target = target(&[0], at);
            edit.release(&mut setup, false);
        }
        assert_eq!(edit.undo.len(), 2);
        // Dupliquer, puis retirer en lâchant dehors.
        edit.drag = drag(&mut setup, &[1, 0]);
        edit.target = target(&[1], 0);
        edit.release(&mut setup, true);
        assert_eq!(setup.bars[1].items[0], setup.bars[1].items[1]);
        edit.drag = drag(&mut setup, &[1, 0]);
        edit.target = None;
        edit.release(&mut setup, false);
        assert_eq!(edit.undo.len(), 4);
        let end = setup.clone();
        for _ in 0..9 {
            edit.step(&mut setup, true);
        }
        assert_eq!(setup, start);
        for _ in 0..9 {
            edit.step(&mut setup, false);
        }
        assert_eq!(setup, end);
        // Une cible refusée ne change rien.
        edit.drag = drag(&mut setup, &[0, 0]);
        edit.target = target(&[0, 1], 0).map(|t| Target {
            allowed: false,
            ..t
        });
        edit.release(&mut setup, false);
        assert_eq!(setup, end);
    }
}
