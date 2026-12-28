//! Affichage des barres et des menus décrits par `bars`.
use super::*;
use bars::{Image, Item, Kind, Place, Run, Setup, Show, When};
use lang::t;
use widgets::{Bar, Colors, Icon, Style, rect, width};

const GAP: f32 = 1.;

/// État affiché par les menus. Une copie, pour rester utilisable pendant que
/// les volets sont modifiés.
pub struct Live {
    settings: Preferences,
    shown: places::Shown,
    favorite: bool,
    dark: bool,
    linked: bool,
    mode: LayoutMode,
    tree: bool,
    hidden: bool,
    preview: bool,
    viewer: bool,
    executable: bool,
    tool: Option<Tool>,
    view: View,
    checks: bool,
    scope: Scope,
    here: PathBuf,
    home: PathBuf,
    volumes: Vec<PathBuf>,
    recents: Vec<PathBuf>,
    layouts: Vec<String>,
    scripts: Vec<String>,
    /// Sélection, dossiers signalés. Bornée, car relue à chaque image.
    picked: Vec<(PathBuf, bool)>,
    travel: (bool, bool),
    undo: bool,
    columns: Vec<Column>,
    grouping: GroupBy,
    sieve: sieve::Sieve,
    present: std::sync::Arc<Vec<(String, usize)>>,
}
impl Live {
    pub fn label(&self, item: &Item) -> String {
        // Ces commandes disent ce qu'elles vont faire.
        let state = match item.action() {
            _ if !item.label.is_empty() => return t(&item.label).to_owned(),
            Some(Action::Dark) if self.dark => "Thème clair",
            Some(Action::Dark) => "Thème sombre",
            Some(Action::NavLock) if self.linked => "Délier la navigation",
            Some(Action::NavLock) => "Lier la navigation",
            Some(Action::ToggleRestore) if self.settings.restore => {
                "Désactiver la restauration de session"
            }
            Some(Action::DualTree) if self.settings.dual_tree => "Arbre partagé",
            Some(Action::DualTree) => "Un arbre par volet",
            Some(Action::Favorite) if self.favorite => "Retirer des favoris",
            Some(Action::Favorite) => "Ajouter ce dossier aux favoris",
            _ => return item.title(),
        };
        t(state).into()
    }
    fn on(&self, item: &Item) -> bool {
        match item.known().map(|c| &c.action) {
            Some(Action::Preview) => self.preview,
            Some(Action::Tool(t)) => self.tool == Some(*t),
            Some(Action::Utilities) => self.tool.is_some(),
            Some(Action::Tree) => self.tree,
            Some(Action::Hidden) => self.hidden,
            Some(Action::Checkboxes) => self.checks,
            Some(Action::Flat(mode)) => self.scope == Scope::Flat(*mode),
            Some(Action::Display(view)) => self.view == *view,
            Some(Action::Layout(mode) | Action::ToggleLayout(mode)) => self.mode == *mode,
            _ => false,
        }
    }
    fn key(&self, item: &Item) -> String {
        let own = item.keys.first().map(String::as_str);
        let key = own
            .or_else(|| {
                item.known()
                    .map(|c| keys::first(&self.settings.shortcuts, c))
            })
            .unwrap_or_default();
        commands::pretty(key)
    }
    fn hint(&self, item: &Item) -> String {
        if let Some(launcher) = item.as_launcher(Toolbar::Favorites)
            && item.hint.is_empty()
        {
            return launcher.hint();
        }
        let text = if item.hint.is_empty() {
            self.label(item)
        } else {
            item.hint.clone()
        };
        match self.key(item) {
            key if key.is_empty() => text,
            key => format!("{text}   {key}"),
        }
    }
}

pub fn rgb([r, g, b]: [u8; 3]) -> Color32 {
    Color32::from_rgb(r, g, b)
}

/// Disponibilité d'un élément pour la sélection en cours.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Access {
    Yes,
    Grey,
    Gone,
}
/// Lignes d'un menu, sous-menus compris.
pub fn rows(ui: &mut Ui, items: &[Item], live: &Live) -> Option<Action> {
    let mut action = None;
    // Un séparateur n'apparaît qu'entre deux lignes visibles.
    let mut pending = false;
    let mut content = false;
    for item in items {
        let access = live.access(item);
        if item.kind == Kind::Separator {
            pending = content;
            continue;
        }
        if access == Access::Gone || item.kind == Kind::Space || item.kind.field() {
            continue;
        }
        let known = item.kind.dynamic() || !item.items.is_empty() || item.action().is_some();
        if !known {
            continue;
        }
        if std::mem::take(&mut pending) {
            ui.separator();
        }
        content = true;
        ui.add_enabled_ui(access == Access::Yes, |ui| {
            if let Some(a) = row(ui, item, live) {
                action = Some(a);
            }
        });
    }
    action
}
fn row(ui: &mut Ui, item: &Item, live: &Live) -> Option<Action> {
    let mut action = None;
    match item.kind {
        Kind::Favorites => return places::menu(ui, &live.shown),
        Kind::Columns => {
            for col in columns::ALL.into_iter().skip(1) {
                let mut on = live.columns.contains(&col);
                if ui.checkbox(&mut on, col.label()).changed() {
                    action = Some(Action::ToggleColumn(col));
                }
            }
        }
        Kind::Sieve => {
            if let Some(new) = sieve::rows(ui, &live.sieve, &live.present) {
                action = Some(Action::Sift(Box::new(new)));
            }
        }
        Kind::Openers => {
            let key = if live.picked.len() == 1
                && opener::prefers_desktop(&live.picked[0].0, &live.settings.desktop_open)
            {
                String::new()
            } else {
                commands::find("open").map_or(String::new(), |c| live.shortcut(c))
            };
            let usual = opener::Usual {
                viewer: live.viewer,
                executable: live.executable,
                key: &key,
            };
            return opener::rows(ui, &live.picked, &usual);
        }
        kind if kind.dynamic() => {
            let list = live.quick(kind);
            if list.is_empty() {
                ui.weak(t("Aucun élément"));
            }
            ScrollArea::vertical().max_height(420.).show(ui, |ui| {
                for q in list {
                    let pic = match (&q.action, q.icon) {
                        (Action::Go(path), Icon::Folder) => menus::Pic::Folder(path.clone()),
                        (_, icon) => menus::Pic::Drawn(icon),
                    };
                    let row = menus::line(ui, &pic, &q.label, |b| b.selected(q.on));
                    if row.on_hover_text(t(&q.hint)).clicked() {
                        action = Some(q.action);
                        ui.close();
                    }
                }
            });
        }
        Kind::Menu | Kind::MenuButton if !item.items.is_empty() => {
            if item.items.iter().any(|i| i.kind == Kind::Openers) {
                // La recherche est prête quand le sous-menu s'ouvre.
                opener::find(ui.ctx(), &live.picked);
            }
            menus::sub(ui, &menus::Pic::of(item), live.label(item), |ui| {
                ui.set_min_width(210.);
                action = rows(ui, &item.items, live);
            });
        }
        _ => {
            let act = item.action()?;
            let pic = menus::Pic::of(item);
            let mut response = menus::line(ui, &pic, live.label(item), |button| {
                let button = button.shortcut_text(live.key(item)).selected(live.on(item));
                match item.background {
                    Some(c) => button.fill(rgb(c)),
                    None => button,
                }
            });
            if !item.hint.is_empty() {
                response = response.on_hover_text(&item.hint);
            }
            if response.clicked() {
                action = Some(act);
                ui.close();
            }
        }
    }
    action
}
/// Élément d'un groupe tenu à jour.
#[derive(Clone)]
struct Quick {
    icon: Icon,
    label: String,
    hint: String,
    action: Action,
    on: bool,
}
impl Live {
    /// Description écrite en tête d'un script.
    pub fn about(&self, script: &str) -> String {
        self.settings
            .personal
            .scripts
            .get(script)
            .map(|b| script::meta(b).description)
            .unwrap_or_default()
    }
    /// Raccourci d'une commande, tel qu'affiché.
    pub fn shortcut(&self, c: &commands::Command) -> String {
        commands::pretty(keys::first(&self.settings.shortcuts, c))
    }
    fn quick(&self, kind: Kind) -> Vec<Quick> {
        let folder = |icon, label: String, path: &Path| Quick {
            icon,
            label,
            hint: path.display().to_string(),
            action: Action::Go(path.to_owned()),
            on: false,
        };
        match kind {
            Kind::Places => std::iter::once(folder(Icon::Home, "Accueil".into(), &self.home))
                .chain(
                    // Les groupes restent dans le menu Favoris.
                    self.shown
                        .favorites
                        .iter()
                        .filter_map(|f| Some(folder(Icon::Folder, f.label(), f.path()?))),
                )
                .collect(),
            Kind::Volumes => self
                .volumes
                .iter()
                .map(|p| folder(Icon::Drive, name(p), p))
                .collect(),
            Kind::Recents => self
                .recents
                .iter()
                .take(20)
                .map(|p| folder(Icon::Folder, name(p), p))
                .collect(),
            Kind::Layouts => self
                .layouts
                .iter()
                .map(|n| Quick {
                    icon: Icon::Split,
                    label: n.clone(),
                    hint: "Rappeler cette disposition".into(),
                    action: Action::Restore(n.clone()),
                    on: false,
                })
                .collect(),
            Kind::Scripts => self
                .scripts
                .iter()
                .map(|n| Quick {
                    icon: Icon::Play,
                    label: n.clone(),
                    hint: "Exécuter ce script".into(),
                    action: Action::Execute(n.clone()),
                    on: false,
                })
                .collect(),
            Kind::Groupings => GroupBy::choices()
                .into_iter()
                .map(|(by, label)| Quick {
                    icon: Icon::Stack,
                    label: label.into(),
                    hint: String::new(),
                    action: Action::Group(by),
                    on: by == self.grouping,
                })
                .collect(),
            _ => vec![],
        }
    }
    fn access(&self, item: &Item) -> Access {
        let one = (self.picked.len() == 1).then(|| &self.picked[0]);
        let file = |test: fn(&Path) -> bool| {
            !self.picked.is_empty() && self.picked.iter().all(|(p, dir)| !dir && test(p))
        };
        let fits = match item.when {
            When::Always => true,
            When::Selection => !self.picked.is_empty(),
            When::Single => one.is_some(),
            When::Folder => one.is_some_and(|(_, dir)| *dir),
            When::File => file(|_| true),
            When::Image => file(is_image),
            When::Archive => file(|p| archives::suffix(p).is_some()),
            When::Results => self.scope != Scope::Folder,
        } && (item.types.trim().is_empty()
            || !self.picked.is_empty()
                && pattern::Pattern::new(&item.types, false, false)
                    .is_ok_and(|m| self.picked.iter().all(|(p, _)| m.matches(&name(p)))))
            && bars::folder_matches(&item.folders, &self.here);
        let usable = fits && item.action().is_none_or(|a| self.usable(&a));
        match (usable, item.hide) {
            (true, _) => Access::Yes,
            (_, true) => Access::Gone,
            _ => Access::Grey,
        }
    }
    fn usable(&self, action: &Action) -> bool {
        use Action::*;
        match action {
            Op(Operation::Mkdir | Operation::Touch) => true,
            Op(_) | Clip(_) | Batch | Annotate | Open | OpenDefault | Hex | Metadata | Browse
            | Reveal | OpenPicked | Watch | OpenApp(_) | OpenEach => !self.picked.is_empty(),
            Launch(app) => {
                app.argument != launchers::Argument::Selection || !self.picked.is_empty()
            }
            Back => self.travel.0,
            Forward => self.travel.1,
            Undo => self.undo,
            _ => true,
        }
    }
}
// ---- Répartition de la largeur --------------------------------------------

#[derive(Clone, Copy, Debug, Default)]
pub struct Size {
    pub full: f32,
    small: Option<f32>,
    optional: bool,
    /// Un champ n'a pas de sens dans le menu de débordement.
    fixed: bool,
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum Fit {
    Full,
    Small,
    Gone,
    /// Rangé dans le menu « Autres commandes ».
    More,
}
/// Du moins gênant au plus gênant : retirer les éléments facultatifs, réduire
/// à l'icône, puis ranger dans un menu. Toujours en partant de la droite, la
/// partie placée après l'espace extensible en dernier.
fn fit(sizes: &[Size], space: usize, room: f32, more: f32) -> Vec<Fit> {
    let mut fits = vec![Fit::Full; sizes.len()];
    let mut used: f32 = sizes.iter().map(|s| s.full).sum();
    for i in (0..sizes.len()).rev() {
        if used > room && sizes[i].optional {
            fits[i] = Fit::Gone;
            used -= sizes[i].full;
        }
    }
    let order: Vec<_> = (0..space).rev().chain((space..sizes.len()).rev()).collect();
    for &i in &order {
        if used > room
            && fits[i] == Fit::Full
            && let Some(small) = sizes[i].small
        {
            fits[i] = Fit::Small;
            used -= sizes[i].full - small;
        }
    }
    if used > room {
        used += more;
        for &i in &order {
            if used <= room {
                break;
            }
            if fits[i] == Fit::Gone || sizes[i].fixed || sizes[i].full == 0. {
                continue;
            }
            used -= if fits[i] == Fit::Small {
                sizes[i].small.unwrap_or_default()
            } else {
                sizes[i].full
            };
            fits[i] = Fit::More;
        }
    }
    fits
}
/// Masque les séparateurs en tête, en queue ou doublés.
fn tidy(kinds: &[Kind], fits: &mut [Fit]) {
    let mut last = None;
    let mut content = false;
    for i in 0..kinds.len() {
        let shown = matches!(fits[i], Fit::Full | Fit::Small);
        match kinds[i] {
            Kind::Separator => {
                if !content || last.is_some() {
                    fits[i] = Fit::Gone;
                } else if shown {
                    last = Some(i);
                }
            }
            Kind::Space => {
                if let Some(i) = last.take() {
                    fits[i] = Fit::Gone;
                }
                content = false;
            }
            _ if shown => {
                content = true;
                last = None;
            }
            _ => {}
        }
    }
    if let Some(i) = last {
        fits[i] = Fit::Gone;
    }
}

enum Cell<'a> {
    Item(usize, &'a Item, Access),
    Quick(Box<Quick>),
}
impl Cell<'_> {
    fn kind(&self) -> Kind {
        match self {
            Self::Item(_, item, _) => item.kind,
            Self::Quick(_) => Kind::Button,
        }
    }
}
fn cells<'a>(bar: &'a bars::Bar, live: &Live) -> Vec<Cell<'a>> {
    let mut cells = vec![];
    for (i, item) in bar.items.iter().enumerate() {
        let access = live.access(item);
        match item.kind {
            Kind::Favorites | Kind::Columns | Kind::Groupings | Kind::Sieve | Kind::Openers => {}
            _ if access == Access::Gone => {}
            kind if kind.dynamic() => cells.extend(
                live.quick(kind)
                    .into_iter()
                    .map(|q| Cell::Quick(Box::new(q))),
            ),
            // Une commande d'une autre version de Calypso n'est pas montrée.
            Kind::Button if item.action().is_none() => {}
            _ => cells.push(Cell::Item(i, item, access)),
        }
    }
    cells
}
/// Réserve une bande sur un bord de `r`.
pub fn dock(r: &mut Rect, place: Place, thick: f32) -> Rect {
    let mut area = *r;
    match place {
        Place::Bottom => {
            area.min.y = area.max.y - thick;
            r.max.y -= thick;
        }
        Place::Left => {
            area.max.x = area.min.x + thick;
            r.min.x += thick;
        }
        Place::Right => {
            area.min.x = area.max.x - thick;
            r.max.x -= thick;
        }
        _ => {
            area.max.y = area.min.y + thick;
            r.min.y += thick;
        }
    }
    area
}
/// Sous les boutons : seul le vide de la barre répond au clic droit.
fn blank(ui: &mut Ui, r: Rect, bar: &bars::Bar, action: &mut Option<Action>) {
    let slot = Toolbar::ALL.into_iter().find(|s| s.id() == bar.id);
    let empty = ui.interact(r, ui.make_persistent_id("vide"), Sense::click());
    if let Some(files) = received(ui, &empty) {
        *action = Some(Action::OnBar(bar.id.clone(), files));
    }
    empty.context_menu(|ui| {
        if let Some(a) = bar_menu(ui, None, slot) {
            *action = Some(a);
        }
    });
}
/// Barre verticale : une icône par ligne, le nom en bulle.
fn column(
    ui: &mut Ui,
    r: Rect,
    c: Colors,
    setup: &Setup,
    bar: &bars::Bar,
    live: &Live,
) -> Option<Action> {
    let look = Look {
        show: Show::Icon,
        ..Look::of(bar)
    };
    let mut action = None;
    widgets::fill(ui, r, c.bar);
    let edge = if bar.place == Place::Left {
        r.right() - 1.
    } else {
        r.left()
    };
    widgets::fill(ui, rect(edge, r.top(), 1., r.height()), c.line);
    blank(ui, r, bar, &mut action);
    let cells = cells(bar, live);
    let step = look.side + 12.;
    let height = |cell: &Cell| match cell.kind() {
        Kind::Separator => 8.,
        Kind::Space => 0.,
        kind if kind.field() => 0.,
        _ => step,
    };
    let total: f32 = cells.iter().map(height).sum();
    let mut y = r.top() + 4.;
    let room = (r.height() - 8. - total).max(0.);
    let mut spaced = false;
    for (n, cell) in cells.iter().enumerate() {
        let h = height(cell);
        let area = rect(r.left() + 2., y, r.width() - 5., h - 1.);
        if y + h > r.bottom() - 2. {
            // Le reste passe dans un menu.
            let rest: Vec<_> = cells[n..]
                .iter()
                .filter_map(|c| match c {
                    Cell::Item(_, item, _) => Some((*item).clone()),
                    Cell::Quick(_) => None,
                })
                .collect();
            let area = rect(r.left() + 2., r.bottom() - 14., r.width() - 5., 13.);
            let button = widgets::button(ui, area, "suite", Icon::Menu, "", false)
                .on_hover_text(t("Autres commandes"));
            Popup::menu(&button).show(|ui| {
                if let Some(a) = rows(ui, &rest, live) {
                    action = Some(a);
                }
            });
            break;
        }
        match cell {
            Cell::Quick(q) => {
                let response = widgets::button(ui, area, ("rapide", n), q.icon, "", q.on)
                    .on_hover_text(format!("{}\n{}", q.label, q.hint));
                if response.clicked() {
                    action = Some(q.action.clone());
                }
            }
            Cell::Item(_, item, _) if item.kind == Kind::Separator => {
                let line = rect(r.left() + 6., y + 3., r.width() - 12., 1.);
                widgets::fill(ui, line, c.line);
            }
            Cell::Item(_, item, _) if item.kind == Kind::Space => {
                if !std::mem::replace(&mut spaced, true) {
                    y += room;
                }
            }
            Cell::Item(_, item, _) if item.kind.field() => {}
            Cell::Item(i, item, access) => {
                action = tool(ui, area, *i, item, *access, setup, live, look).or(action);
            }
        }
        y += h;
    }
    action
}
/// Un bouton, un menu ou un bouton-menu.
#[allow(clippy::too_many_arguments)]
fn tool(
    ui: &mut Ui,
    area: Rect,
    n: usize,
    item: &Item,
    access: Access,
    setup: &Setup,
    live: &Live,
    look: Look,
) -> Option<Action> {
    let mut ui = widgets::child(ui, area, ("outil", n));
    if access == Access::Grey {
        ui.disable();
    }
    let ui = &mut ui;
    let mut action = None;
    let title = live.label(item);
    let mut image = picture(item, look);
    let bare = look.show == Show::Icon;
    if bare && image.is_none() && area.width() <= look.side + 16. {
        // Barre verticale : une pastille remplace l'icône absente.
        image = Some(Image::Named(String::new()));
    }
    let bare = bare && image.is_some();
    let split = item.kind == Kind::MenuButton && area.width() > look.side + 16.;
    let mut label = if bare { String::new() } else { title.clone() };
    if item.kind == Kind::Menu && look.show != Show::Text && area.width() > look.side + 16. {
        label.push_str("  ▾");
    }
    let mut main = area;
    if split {
        main.max.x -= 15.;
    }
    let style = Style {
        active: live.on(item),
        image: image.is_some(),
        side: look.side,
        color: item.color.map(rgb),
        background: item.background.map(rgb),
        ..Default::default()
    };
    let response = widgets::styled_button(ui, main, "élément", &label, style, |ui, at| {
        if let Some(image) = &image {
            paint(ui, at, image, &title, look.side);
        }
    });
    let launcher = setup.launcher_index(item);
    let slot = launcher.map(|i| setup.launchers()[i].toolbar);
    let mut open = |ui: &Ui, response: &Response| {
        menus::popup(ui, response, &item.items).show(|ui| {
            if let Some(a) = rows(ui, &item.items, live) {
                action = Some(a);
            }
        });
    };
    if item.kind == Kind::Menu {
        open(ui, &response);
        if !live.hint(item).starts_with(&title) || bare {
            response.clone().on_hover_text(live.hint(item));
        }
    } else {
        response.clone().on_hover_text(live.hint(item));
        if split {
            let arrow = widgets::button(
                ui,
                rect(main.right() + 1., main.top(), 14., main.height()),
                "menu",
                Icon::Menu,
                "",
                false,
            );
            open(ui, &arrow);
        }
        if response.clicked() {
            action = item.action();
        }
    }
    if response.middle_clicked() {
        action = item.act(&item.middle).or(action);
    }
    if let Some(run) = item.act(&item.right) {
        if response.secondary_clicked() {
            action = Some(run);
        }
    } else {
        // Un menu occupe déjà l'identifiant habituel de sa fenêtre.
        Popup::context_menu(&response)
            .id(response.id.with("clic droit"))
            .show(|ui| {
                if let Some(a) = bar_menu(ui, launcher, slot) {
                    action = Some(a);
                }
            });
    }
    match &item.run {
        Run::Program { .. } => {
            if let (Some(files), Some(app)) = (
                received(ui, &response),
                item.as_launcher(Toolbar::Favorites),
            ) {
                action = Some(Action::LaunchWith(Box::new(app), files));
            }
        }
        Run::Folder(to) => {
            if let Some(files) = received(ui, &response) {
                let shift = ui.input(|s| s.modifiers.shift);
                action = view::dropped(&files, to.clone(), shift).or(action);
            }
        }
        Run::Script(_) | Run::Steps(_) => {
            if let Some(files) = received(ui, &response) {
                action = item.action().map(|a| Action::With(files, Box::new(a)));
            }
        }
        _ => {}
    }
    action
}

/// Aspect commun aux éléments d'une barre.
#[derive(Clone, Copy)]
pub struct Look {
    pub side: f32,
    pub show: Show,
}
impl Look {
    pub fn of(bar: &bars::Bar) -> Self {
        Self {
            side: if bar.large { 24. } else { themes::SMALL },
            show: bar.show,
        }
    }
    pub fn plain() -> Self {
        Self {
            side: themes::SMALL,
            show: Show::Auto,
        }
    }
    pub fn row(self) -> f32 {
        self.side + 16.
    }
    /// Un élément sans préférence suit la barre.
    pub fn shown(self, item: &Item) -> Show {
        if item.show == Show::Auto {
            self.show
        } else {
            item.show
        }
    }
}
fn field_width(item: &Item, room: f32) -> f32 {
    let auto = match item.kind {
        Kind::Address => (room * 0.3).clamp(160., 520.),
        Kind::Sizes => 130.,
        Kind::FreeSpace => 150.,
        _ => (room * 0.21).clamp(140., 290.),
    };
    match item.width {
        0 => auto,
        w => f32::from(w).clamp(40., room.max(40.)),
    }
}
pub fn measure(ui: &Ui, room: f32, item: &Item, live: &Live, look: Look) -> Size {
    let optional = item.optional;
    match item.kind {
        Kind::Separator => Size {
            full: 8.,
            optional,
            ..Default::default()
        },
        Kind::Space => Size::default(),
        kind if kind.field() => Size {
            full: field_width(item, room) + GAP,
            fixed: true,
            ..Default::default()
        },
        _ => {
            let show = look.shown(item);
            let image = picture(item, look).is_some();
            let arrow = match item.kind {
                Kind::MenuButton => 15.,
                Kind::Menu if show != Show::Text => 14.,
                _ => 0.,
            };
            let text = width(ui, &live.label(item));
            let small = image.then_some(look.side + 11. + arrow + GAP);
            let full = text + if image { look.side + 15. } else { 13. } + arrow + GAP;
            Size {
                full: match (show, small) {
                    (Show::Icon, Some(small)) => small,
                    _ => full,
                },
                small: small.filter(|_| show == Show::Auto),
                optional,
                fixed: false,
            }
        }
    }
}
pub fn picture(item: &Item, look: Look) -> Option<Image> {
    match (&item.icon, look.shown(item)) {
        (Image::None, _) | (_, Show::Text) => None,
        (Image::Auto, _) => match &item.run {
            Run::Folder(_) => Some(Image::Named("folder".into())),
            _ => {
                let c = item.known()?;
                (c.icon != Icon::None).then(|| Image::Command(c.id.into()))
            }
        },
        (image, _) => Some(image.clone()),
    }
}
pub fn paint(ui: &Ui, center: Pos2, image: &Image, label: &str, side: f32) {
    match image {
        Image::Command(id) => {
            if let Some(c) = commands::find(id) {
                widgets::icon_at(ui, center, c.icon, side);
            }
        }
        Image::Named(icon) => launchers::paint(ui, center, icon, label, side),
        Image::Auto | Image::None => {}
    }
}
/// Fichiers lâchés sur un bouton, depuis Calypso ou une autre application.
fn received(ui: &Ui, response: &Response) -> Option<Vec<PathBuf>> {
    if let Some(files) = response.dnd_release_payload::<Vec<PathBuf>>() {
        return Some(files.to_vec());
    }
    ui.input(|i| {
        let over = i
            .pointer
            .latest_pos()
            .is_some_and(|p| response.rect.contains(p));
        let files: Vec<_> = i
            .raw
            .dropped_files
            .iter()
            .map(|f| f.path().to_owned())
            .collect();
        (over && !files.is_empty()).then_some(files)
    })
}

impl Calypso {
    pub fn live(&self, p: usize) -> Live {
        let tab = self.panes[p].tab();
        let kind: BTreeSet<_> = tab
            .filtered
            .iter()
            .take(if tab.selection.folders > 0 { 5000 } else { 0 })
            .map(|&i| &tab.list.rows[i])
            .filter(|e| e.dir && tab.selection.paths.contains(&e.path))
            .take(200)
            .map(|e| &e.path)
            .collect();
        Live {
            settings: Preferences {
                shortcuts: self.settings.shortcuts.clone(),
                desktop_open: self.settings.desktop_open.clone(),
                restore: self.settings.restore,
                dual_tree: self.settings.dual_tree,
                ..Default::default()
            },
            shown: places::Shown {
                favorites: self.favorites.clone(),
                frequent: self.frequent(),
                pairs: self.settings.pairs.clone(),
            },
            favorite: places::contains(&self.favorites, &tab.path),
            dark: self.dark,
            linked: self.linked.is_some(),
            mode: self.mode,
            tree: self.tree,
            hidden: self.hidden,
            preview: self.see_preview,
            viewer: self.settings.general.viewer,
            executable: tab.selection.paths.len() == 1
                && tab
                    .first()
                    .is_some_and(|e| !e.dir && e.mode.contains(['x', 's', 't'])),
            tool: self.utility.tool,
            view: self.panes[p].view,
            checks: tab.checks,
            scope: tab.scope.clone(),
            here: tab.path.clone(),
            home: self.home.clone(),
            volumes: self.mounts.clone(),
            recents: self.settings.recents.clone(),
            layouts: self.settings.layouts.keys().cloned().collect(),
            scripts: self.settings.personal.scripts.keys().cloned().collect(),
            picked: tab
                .selection
                .paths
                .iter()
                .take(200)
                .map(|path| (path.clone(), kind.contains(path)))
                .collect(),
            travel: (!tab.history.is_empty(), !tab.next.is_empty()),
            undo: !self.queue.undo.is_empty(),
            columns: self.panes[p].layout.iter().map(|s| s.col).collect(),
            grouping: tab.grouping,
            sieve: tab.sieve.clone(),
            present: tab.present.clone(),
        }
    }
    /// Dessine les barres fixes et réduit `r` à la place qui reste.
    pub fn toolbars(&mut self, ui: &mut Ui, r: &mut Rect, c: Colors, live: &Live) {
        if self.customize.is_some() {
            self.edit_bars(ui, r, live);
            return;
        }
        // Sorties le temps du dessin, car un champ modifie le volet.
        let setup = std::mem::take(&mut self.bars);
        let mut action = None;
        let mut filter = false;
        for place in [Place::Top, Place::Bottom, Place::Left, Place::Right] {
            for bar in &setup.bars {
                if !bar.visible || bar.place != place || !bar.fits(live.view, &live.here) {
                    continue;
                }
                let area = dock(r, place, Look::of(bar).row());
                let mut region = widgets::child(ui, area, ("barre", &bar.id));
                action = if bar.vertical() {
                    column(&mut region, area, c, &setup, bar, live)
                } else {
                    self.toolbar(&mut region, area, c, &setup, bar, live, &mut filter)
                }
                .or(action);
            }
        }
        self.bars = setup;
        if self.filter_focus && !filter {
            self.filter_focus = false;
            self.notify("Le champ de filtre n’est dans aucune barre visible");
        }
        if let Some(a) = action {
            self.pending = Some((self.active, a));
        }
    }
    #[allow(clippy::too_many_arguments)]
    fn toolbar(
        &mut self,
        ui: &mut Ui,
        r: Rect,
        c: Colors,
        setup: &Setup,
        bar: &bars::Bar,
        live: &Live,
        filter: &mut bool,
    ) -> Option<Action> {
        let look = Look::of(bar);
        let mut action = None;
        let cells = cells(bar, live);
        let mut sizes: Vec<_> = cells
            .iter()
            .map(|cell| match cell {
                Cell::Quick(q) => Size {
                    full: width(ui, &q.label) + 31. + GAP,
                    optional: true,
                    ..Default::default()
                },
                Cell::Item(_, item, _) => measure(ui, r.width(), item, live, look),
            })
            .collect();
        let kinds: Vec<_> = cells.iter().map(Cell::kind).collect();
        let space = kinds
            .iter()
            .position(|k| *k == Kind::Space)
            .unwrap_or(cells.len());
        let room = r.width() - 15.;
        // Un champ étiré prend ce qui reste, à la place de l'espace.
        let free = room - sizes.iter().map(|s| s.full).sum::<f32>();
        let stretch = cells
            .iter()
            .position(|c| matches!(c, Cell::Item(_, i, _) if i.stretch && i.kind.field()));
        if let Some(i) = stretch.filter(|_| free > 0.) {
            sizes[i].full += free;
        }
        let mut fits = fit(&sizes, space, room, 28.);
        tidy(&kinds, &mut fits);
        let hidden: Vec<Item> = cells
            .iter()
            .zip(&fits)
            .filter(|(cell, f)| **f == Fit::More && cell.kind() != Kind::Separator)
            .filter_map(|(cell, _)| match cell {
                Cell::Item(_, item, _) => Some((*item).clone()),
                Cell::Quick(_) => None,
            })
            .collect();
        let length = |i: usize| match fits[i] {
            Fit::Full => sizes[i].full,
            Fit::Small => sizes[i].small.unwrap_or_default(),
            _ => 0.,
        };
        let mut line = Bar::new(ui, r, c);
        blank(ui, r, bar, &mut action);
        for (i, cell) in cells.iter().enumerate() {
            if i == space {
                action = more(ui, &mut line, &hidden, live).or(action);
                let right: f32 = (i..cells.len()).map(length).sum();
                line.x = line.x.max(r.right() - 6. - right);
            }
            if matches!(fits[i], Fit::Gone | Fit::More) {
                continue;
            }
            let area = rect(line.x, line.y, length(i) - GAP, line.h);
            match cell {
                Cell::Quick(q) => {
                    let id = ("rapide", i);
                    let response = widgets::button(ui, area, id, q.icon, &q.label, q.on)
                        .on_hover_text(t(&q.hint));
                    if response.clicked() {
                        action = Some(q.action.clone());
                    }
                    if let (Action::Go(to), Some(files)) = (&q.action, received(ui, &response)) {
                        let shift = ui.input(|s| s.modifiers.shift);
                        action = view::dropped(&files, to.clone(), shift).or(action);
                    }
                }
                Cell::Item(_, item, _) if item.kind == Kind::Separator => {
                    line.sep(ui);
                    continue;
                }
                Cell::Item(_, item, _) if item.kind == Kind::Space => {}
                Cell::Item(n, item, _) if item.kind.field() => {
                    let area = Rect::from_center_size(
                        area.center() + vec2(0., 0.5),
                        vec2(area.width(), 24.),
                    );
                    // Un seul filtre peut recevoir la frappe.
                    if item.kind != Kind::Filter || !std::mem::replace(filter, true) {
                        action = self.field(ui, area, *n, item, c).or(action);
                    }
                }
                Cell::Item(n, item, access) => {
                    let small = fits[i] == Fit::Small;
                    let look = Look {
                        show: if small { Show::Icon } else { look.shown(item) },
                        ..look
                    };
                    action = tool(ui, area, *n, item, *access, setup, live, look).or(action);
                }
            }
            line.x += length(i);
        }
        if space == cells.len() {
            action = more(ui, &mut line, &hidden, live).or(action);
        }
        action
    }
    fn field(&mut self, ui: &mut Ui, r: Rect, n: usize, item: &Item, c: Colors) -> Option<Action> {
        let p = self.active;
        let inner = rect(r.left() + 5., r.top() + 1., r.width() - 10., 22.);
        match item.kind {
            Kind::Filter => self.filter_field(ui, r, c),
            Kind::Sizes => {
                let pane = &mut self.panes[p];
                if thumbnails::slider(ui, r.shrink2(vec2(6., 1.)), &mut pane.side, c) {
                    pane.view = View::Thumbnails;
                    pane.tab_mut().reveal = pane.tab().selection.cursor;
                    ui.ctx().request_repaint();
                }
            }
            Kind::FreeSpace => {
                if let Some((free, total)) = self.panes[p].tab().list.space {
                    let bar = rect(r.left() + 4., r.center().y - 3., 43., 6.);
                    let used = 1. - (free as f32 / total.max(1) as f32).clamp(0., 1.);
                    ui.painter().rect_filled(bar, 3., c.edge);
                    let part = rect(bar.left(), bar.top(), 43. * used, 6.);
                    ui.painter().rect_filled(part, 3., widgets::BLUE);
                    let label = format!("{} libres", size(free));
                    let at = rect(bar.right() + 6., r.top(), r.width() - 54., r.height());
                    widgets::text(ui, at, &label, c.text, Align::LEFT);
                }
            }
            Kind::Address | Kind::Search => {
                widgets::fill(ui, r, c.bg);
                widgets::outline(ui, r, c.edge);
                // Texte gardé pendant la frappe seulement.
                let id = ui.make_persistent_id(("champ", n));
                let address = item.kind == Kind::Address;
                let here = self.panes[p].tab().path.display().to_string();
                let start = if address { here } else { String::new() };
                let mut value: String =
                    ui.data(|d| d.get_temp(id)).unwrap_or_else(|| start.clone());
                let response = ui.put(
                    inner,
                    TextEdit::singleline(&mut value)
                        .id(id.with("texte"))
                        .frame(egui::Frame::NONE)
                        .clip_text(true)
                        .desired_width(inner.width())
                        .hint_text(if address {
                            t("Chemin")
                        } else {
                            t("Rechercher un nom")
                        }),
                );
                if response.has_focus() {
                    ui.data_mut(|d| d.insert_temp(id, value.clone()));
                } else {
                    if address || response.lost_focus() {
                        ui.data_mut(|d| d.remove::<String>(id));
                    }
                    if response.lost_focus()
                        && ui.input(|i| i.key_pressed(Key::Enter))
                        && !value.trim().is_empty()
                    {
                        return Some(if address {
                            Action::Go(self.typed_path(&value))
                        } else {
                            Action::Results(Scope::Find(search::Query {
                                pattern: value,
                                hidden: self.hidden,
                                ..Default::default()
                            }))
                        });
                    }
                }
            }
            _ => {}
        }
        None
    }
    fn filter_field(&mut self, ui: &mut Ui, search: Rect, c: Colors) {
        let p = self.active;
        widgets::fill(ui, search, c.bg);
        widgets::outline(ui, search, c.edge);
        // La loupe ouvre le filtre par type.
        let lens = rect(search.left(), search.top(), 23., search.height());
        let lens = ui
            .interact(lens, ui.make_persistent_id("loupe"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(t("Filtrer par type, date ou taille"));
        let on = self.panes[p].tab().sieve.active();
        if on || lens.hovered() {
            widgets::fill(
                ui,
                lens.rect.shrink(1.),
                if on { c.selected } else { c.hover },
            );
        }
        widgets::icon(ui, lens.rect.center(), Icon::Find);
        Popup::menu(&lens)
            .width(264.)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                let tab = self.panes[p].tab_mut();
                if ui
                    .checkbox(
                        &mut tab.filter_regex,
                        t("Expression régulière dans le champ"),
                    )
                    .changed()
                {
                    tab.refilter();
                }
                if !self.settings.filters.is_empty() {
                    menus::sub(
                        ui,
                        &menus::Pic::command("filter"),
                        t("Filtres récents"),
                        |ui| {
                            ui.set_min_width(190.);
                            for old in self.settings.filters.clone() {
                                if ui.button(&old).clicked() {
                                    tab.filter = old;
                                    tab.refilter();
                                    ui.close();
                                }
                            }
                            ui.separator();
                            if ui.button(t("Effacer cette liste")).clicked() {
                                self.settings.filters.clear();
                                self.dirty = true;
                                ui.close();
                            }
                        },
                    );
                }
                ui.separator();
                let tab = self.panes[p].tab();
                if let Some(new) = sieve::rows(ui, &tab.sieve, &tab.present) {
                    self.pending = Some((p, Action::Sift(Box::new(new))));
                }
            });
        let field = rect(
            search.left() + 23.,
            search.top() + 1.,
            search.width() - 45.,
            22.,
        );
        let tab = self.panes[p].tab_mut();
        let ink = tab.filter_bad.then_some(widgets::RED);
        let resp = ui.put(
            field,
            TextEdit::singleline(&mut tab.filter)
                .text_color_opt(ink)
                .frame(egui::Frame::NONE)
                .clip_text(true)
                .id_salt(("filter", p))
                .desired_width(field.width())
                .hint_text(format!("Filtrer dans {}", name(&tab.path))),
        );
        if self.filter_focus {
            widgets::focus_text(&resp, &tab.filter);
            self.filter_focus = false
        }
        if resp.changed() {
            tab.refilter()
        }
        if resp.lost_focus() && !tab.filter.trim().is_empty() && !tab.filter_bad {
            let text = tab.filter.clone();
            let list = &mut self.settings.filters;
            if list.first() != Some(&text) {
                list.retain(|f| *f != text);
                list.insert(0, text);
                list.truncate(15);
                self.dirty = true;
            }
        }
        if resp.has_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
            resp.surrender_focus()
        }
        if !tab.filter.is_empty()
            && (widgets::button(
                ui,
                rect(search.right() - 21., search.top() + 2., 19., 20.),
                "clear",
                Icon::Close,
                "",
                false,
            )
            .clicked()
                || (resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Escape))))
        {
            tab.filter.clear();
            tab.refilter()
        }
    }
    pub fn floating(&mut self, ctx: &Context) {
        if self.fullscreen.is_some() {
            return;
        }
        if self.customize.is_some() {
            self.customize_windows(ctx);
            return;
        }
        let live = self.live(self.active);
        let mut action = None;
        for bar in &mut self.bars.bars {
            if bar.place != Place::Floating || !bar.visible {
                continue;
            }
            if !bar.fits(live.view, &live.here) {
                continue;
            }
            let mut open = true;
            let mut content = |ui: &mut Ui| {
                let layout = if bar.upright {
                    egui::Layout::top_down(Align::LEFT)
                } else {
                    egui::Layout::left_to_right(Align::Center).with_main_wrap(true)
                };
                let room = vec2(ui.available_width(), if bar.upright { 0. } else { 24. });
                ui.allocate_ui_with_layout(room, layout, |ui| {
                    for item in &bar.items {
                        let access = live.access(item);
                        if access == Access::Gone {
                            continue;
                        }
                        let on = access == Access::Yes;
                        if let Some(a) = loose(ui, item, on, &live, Look::of(bar)) {
                            action = Some(a);
                        }
                    }
                });
            };
            if bar.window {
                // Une vraie fenêtre. Sa place revient au bureau.
                let builder = ViewportBuilder::default()
                    .with_title(format!("{} · {}", window_title(), bar.name))
                    .with_inner_size(if bar.upright {
                        [150., 340.]
                    } else {
                        [354., 90.]
                    })
                    .with_window_type(egui::X11WindowType::Utility)
                    .with_always_on_top();
                ctx.show_viewport_immediate(
                    ViewportId::from_hash_of(("barre", &bar.id)),
                    builder,
                    |ui, _| {
                        egui::Frame::central_panel(ui.style()).show(ui, |ui| {
                            ui.set_min_size(ui.available_size());
                            content(ui);
                        });
                        if ui.input(|i| i.viewport().close_requested()) {
                            open = false;
                        }
                    },
                );
            } else {
                let id = Id::unique(("barre", &bar.id));
                // Repliée, elle reste ouverte tant qu'un de ses menus l'est.
                let folded = bar.shy
                    && !egui::Popup::is_any_open(ctx)
                    && !ctx
                        .memory(|m| m.area_rect(id))
                        .zip(ctx.pointer_latest_pos())
                        .is_some_and(|(r, p)| r.expand(3.).contains(p));
                egui::Window::new(&bar.name)
                    .id(id)
                    .open(&mut open)
                    .default_width(if bar.upright { 150. } else { 354. })
                    .default_pos(pos2(260., 160.))
                    .resizable(!bar.shy)
                    .show(ctx, |ui| {
                        if !folded {
                            content(ui);
                        }
                    });
            }
            if !open {
                bar.visible = false;
                self.dirty = true;
            }
        }
        if let Some(a) = action {
            self.pending = Some((self.active, a));
        }
    }
}

/// Élément d'une barre flottante, placé à la suite des autres.
fn loose(ui: &mut Ui, item: &Item, on: bool, live: &Live, look: Look) -> Option<Action> {
    let mut action = None;
    match item.kind {
        Kind::Menu | Kind::MenuButton => {
            ui.menu_button(live.label(item), |ui| {
                ui.set_min_width(230.);
                action = rows(ui, &item.items, live);
            });
        }
        Kind::Separator => {
            ui.separator();
        }
        Kind::Button => {
            let run = item.action()?;
            let image = picture(item, look);
            let bare = look.shown(item) == Show::Icon && image.is_some();
            let title = live.label(item);
            let label = if bare { String::new() } else { title.clone() };
            let side = look.side;
            let mut w = if bare { 11. } else { width(ui, &label) + 15. };
            if image.is_some() {
                w += side;
            }
            let (_, area) = ui.allocate_space(vec2(w, side + 9.));
            let style = Style {
                active: live.on(item),
                image: image.is_some(),
                side,
                color: item.color.map(rgb),
                background: item.background.map(rgb),
                ..Default::default()
            };
            let id = ui.next_auto_id();
            // Un enfant à part : le grisé ne doit pas gêner le retour à la ligne.
            let mut ui = widgets::child(ui, area, id);
            if !on {
                ui.disable();
            }
            let ui = &mut ui;
            let response = widgets::styled_button(ui, area, id, &label, style, |ui, at| {
                if let Some(image) = &image {
                    paint(ui, at, image, &title, side);
                }
            });
            if response.middle_clicked() {
                action = item.act(&item.middle);
            } else if response.secondary_clicked() {
                action = item.act(&item.right);
            } else if response.on_hover_text(live.hint(item)).clicked() {
                action = Some(run);
            }
        }
        _ => {}
    }
    action
}
/// Clic droit sur une barre ou sur l'un de ses boutons.
fn bar_menu(ui: &mut Ui, launcher: Option<usize>, slot: Option<Toolbar>) -> Option<Action> {
    let mut action = None;
    if let Some(slot) = slot {
        if launcher.is_some()
            && menus::line(
                ui,
                &menus::Pic::command("rename"),
                t("Modifier ce lanceur…"),
                |b| b,
            )
            .clicked()
        {
            action = Some(Action::EditLauncher(launcher, slot));
        }
        if menus::line(
            ui,
            &menus::Pic::Drawn(Icon::Plus),
            t("Ajouter un lanceur…"),
            |b| b,
        )
        .clicked()
        {
            action = Some(Action::EditLauncher(None, slot));
        }
    }
    if menus::line(
        ui,
        &menus::Pic::command("customize"),
        t("Personnaliser les barres…"),
        |b| b,
    )
    .clicked()
    {
        action = Some(Action::EditBars);
    }
    if action.is_some() {
        ui.close();
    }
    action
}
fn more(ui: &mut Ui, line: &mut Bar, hidden: &[Item], live: &Live) -> Option<Action> {
    if hidden.is_empty() {
        return None;
    }
    let mut action = None;
    let response = line.item(ui, Icon::Menu, "", "Autres commandes", false);
    menus::popup(ui, &response, hidden).show(|ui| {
        action = rows(ui, hidden, live);
    });
    action
}

#[cfg(test)]
mod tests {
    use super::*;

    fn size(full: f32, small: Option<f32>) -> Size {
        Size {
            full,
            small,
            ..Default::default()
        }
    }
    #[test]
    fn width_is_shared_step_by_step() {
        let mut sizes = vec![
            size(80., Some(27.)),
            size(80., Some(27.)),
            size(80., Some(27.)),
            Size::default(),
            size(60., Some(27.)),
            size(40., None),
        ];
        sizes[5].optional = true;
        let at = |room| fit(&sizes, 3, room, 28.);
        use Fit::*;
        assert_eq!(at(340.), [Full; 6]);
        assert_eq!(at(320.), [Full, Full, Full, Full, Full, Gone]);
        assert_eq!(at(250.), [Full, Full, Small, Full, Full, Gone]);
        assert_eq!(at(150.), [Small, Small, Small, Full, Full, Gone]);
        assert_eq!(at(110.), [Small, Small, Small, Full, Small, Gone]);
        assert_eq!(at(100.), [Small, More, More, Full, Small, Gone]);
        // Trop étroit pour tout : jamais de panique, l'espace reste.
        assert_eq!(at(0.), [More, More, More, Full, More, Gone]);
        for room in 0..340 {
            let used: f32 = at(room as f32)
                .iter()
                .zip(&sizes)
                .map(|(f, s)| match f {
                    Full => s.full,
                    Small => s.small.unwrap(),
                    _ => 0.,
                })
                .sum();
            assert!(used <= room as f32);
        }
    }
    #[test]
    fn stray_separators_disappear() {
        use Kind::*;
        let kinds = [
            Separator, Button, Separator, Separator, Button, Separator, Space, Separator, Button,
            Separator,
        ];
        let mut fits = vec![Fit::Full; kinds.len()];
        tidy(&kinds, &mut fits);
        let shown: Vec<_> = (0..kinds.len()).filter(|&i| fits[i] == Fit::Full).collect();
        assert_eq!(shown, [1, 2, 4, 6, 8]);
    }
}
