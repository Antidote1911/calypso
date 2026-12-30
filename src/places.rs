//! Favoris rangés en dossiers, alias, dossiers appariés, dossiers fréquents et
//! racines de l'arborescence.
use super::*;
use lang::t;
use menus::{Pic, line, sub};
use search::Scope;
use serde::{Deserialize, Serialize};
use widgets::{Icon, rect};

/// Un favori. Un simple chemin s'écrit comme avant la version 0.4.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Fav {
    Path(PathBuf),
    Named {
        path: PathBuf,
        #[serde(default)]
        name: String,
        /// Nom dans le thème d'icônes, ou chemin d'une image.
        #[serde(default)]
        icon: String,
    },
    Folder {
        folder: String,
        items: Vec<Fav>,
    },
    Separator(()),
}
impl Fav {
    pub fn path(&self) -> Option<&Path> {
        match self {
            Self::Path(p) | Self::Named { path: p, .. } => Some(p),
            _ => None,
        }
    }
    pub fn label(&self) -> String {
        match self {
            Self::Path(p) => name(p),
            Self::Named { path, name, .. } if name.is_empty() => files::name(path),
            Self::Named { name, .. } => name.clone(),
            Self::Folder { folder, .. } => folder.clone(),
            Self::Separator(()) => "Séparateur".into(),
        }
    }
    fn icon(&self) -> &str {
        match self {
            Self::Named { icon, .. } => icon,
            _ => "",
        }
    }
}
pub fn contains(list: &[Fav], path: &Path) -> bool {
    list.iter().any(|f| match f {
        Fav::Folder { items, .. } => contains(items, path),
        f => f.path() == Some(path),
    })
}
/// Ajoute le dossier, ou le retire où qu'il soit rangé.
pub fn toggle(list: &mut Vec<Fav>, path: &Path) {
    fn remove(list: &mut Vec<Fav>, path: &Path) {
        list.retain(|f| f.path() != Some(path));
        for f in list {
            if let Fav::Folder { items, .. } = f {
                remove(items, path);
            }
        }
    }
    if contains(list, path) {
        remove(list, path);
    } else {
        list.push(Fav::Path(path.to_owned()));
    }
}
pub fn each(list: &mut [Fav], visit: &mut dyn FnMut(&mut PathBuf)) {
    for f in list {
        match f {
            Fav::Path(p) | Fav::Named { path: p, .. } => visit(p),
            Fav::Folder { items, .. } => each(items, visit),
            Fav::Separator(()) => {}
        }
    }
}
/// Sans les chemins que le fichier de réglages ne peut pas écrire.
pub fn storable(list: &[Fav]) -> Vec<Fav> {
    list.iter()
        .filter(|f| f.path().is_none_or(|p| p.to_str().is_some()))
        .map(|f| match f {
            Fav::Folder { folder, items } => Fav::Folder {
                folder: folder.clone(),
                items: storable(items),
            },
            f => f.clone(),
        })
        .collect()
}
fn list_at<'a>(list: &'a mut Vec<Fav>, spot: &[usize]) -> Option<&'a mut Vec<Fav>> {
    match spot.split_first() {
        None => Some(list),
        Some((&i, rest)) => match list.get_mut(i)? {
            Fav::Folder { items, .. } => list_at(items, rest),
            _ => None,
        },
    }
}
fn at<'a>(list: &'a mut Vec<Fav>, path: &[usize]) -> Option<&'a mut Fav> {
    let (&i, spot) = path.split_last()?;
    list_at(list, spot)?.get_mut(i)
}
/// Déplace un favori avant la place `to`. Un dossier n'entre pas dans lui-même.
pub fn shift(list: &mut Vec<Fav>, from: &[usize], to: &[usize]) -> bool {
    if to.starts_with(from) || to.is_empty() || from.is_empty() {
        return false;
    }
    let mut to = to.to_vec();
    let (&i, spot) = from.split_last().unwrap();
    let Some(home) = list_at(list, spot).filter(|l| i < l.len()) else {
        return false;
    };
    let item = home.remove(i);
    bars::after_remove(&mut to, from);
    let (&n, spot) = to.split_last().unwrap();
    match list_at(list, spot) {
        Some(home) => home.insert(n.min(home.len()), item),
        None => list.push(item),
    }
    true
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Root {
    Home,
    Favorites,
    Pinned,
    Frequent,
    Recent,
    Volumes,
    Network,
    Collections,
    Searches,
    Trash,
    HomeTree,
    System,
}
impl Root {
    pub const ALL: [(Self, &'static str); 12] = [
        (Self::Home, "Accueil"),
        (Self::Favorites, "Favoris"),
        (Self::Pinned, "Branches épinglées"),
        (Self::Frequent, "Dossiers fréquents"),
        (Self::Recent, "Dossiers récents"),
        (Self::Volumes, "Volumes"),
        (Self::Network, "Réseau"),
        (Self::Collections, "Collections"),
        (Self::Searches, "Recherches enregistrées"),
        (Self::Trash, "Corbeille"),
        (Self::HomeTree, "Dossier personnel, dépliable"),
        (Self::System, "Système de fichiers"),
    ];
    pub fn label(self) -> &'static str {
        Self::ALL.iter().find(|r| r.0 == self).map_or("", |r| r.1)
    }
    pub fn standard() -> Vec<Self> {
        vec![
            Self::Home,
            Self::Favorites,
            Self::Pinned,
            Self::Volumes,
            Self::HomeTree,
            Self::System,
        ]
    }
}
/// Ligne de l'arborescence.
pub struct Row {
    pub depth: usize,
    pub icon: Icon,
    pub label: String,
    pub path: Option<PathBuf>,
    /// Branche dépliable sur le disque.
    pub tree: bool,
    /// Section à déplier, avec sa clé.
    pub section: Option<String>,
    pub action: Option<Action>,
    /// Place parmi les favoris.
    pub fav: Option<Vec<usize>>,
    pub image: String,
    pub line: bool,
}
impl Row {
    fn new(depth: usize, icon: Icon, label: impl Into<String>, path: Option<PathBuf>) -> Self {
        Self {
            depth,
            icon,
            label: label.into(),
            path,
            tree: false,
            section: None,
            action: None,
            fav: None,
            image: String::new(),
            line: false,
        }
    }
}
/// Favori tiré dans l'arborescence.
pub struct FavDrag(pub Vec<usize>);

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Pair {
    pub name: String,
    pub sides: [PathBuf; 2],
    /// Lier aussi la navigation des deux volets.
    pub linked: bool,
}
impl Pair {
    pub fn title(&self) -> String {
        if self.name.is_empty() {
            format!("{} ↔ {}", name(&self.sides[0]), name(&self.sides[1]))
        } else {
            self.name.clone()
        }
    }
    /// Racines à lier pour deux dossiers placés au même endroit de la paire.
    fn roots(&self, here: &[PathBuf; 2]) -> Option<[PathBuf; 2]> {
        for flip in [false, true] {
            let [a, b] = if flip {
                [&self.sides[1], &self.sides[0]]
            } else {
                [&self.sides[0], &self.sides[1]]
            };
            if let (Ok(x), Ok(y)) = (here[0].strip_prefix(a), here[1].strip_prefix(b))
                && x == y
            {
                return Some([a.clone(), b.clone()]);
            }
        }
        None
    }
}

/// Visites d'un dossier : nombre, et jour de la dernière.
pub type Visits = BTreeMap<PathBuf, (u32, u64)>;
fn today() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() / 86_400)
}
pub fn count_visit(visits: &mut Visits, path: &Path, day: u64) {
    if path.to_str().is_none() {
        return;
    }
    let v = visits.entry(path.to_owned()).or_default();
    *v = (v.0.saturating_add(1), day);
    if visits.len() > 400 {
        let keep: BTreeSet<_> = frequent(visits, day, 300).into_iter().collect();
        visits.retain(|p, _| keep.contains(p) || p == path);
    }
}
/// Les plus visités ; une visite perd la moitié de son poids en deux semaines.
pub fn frequent(visits: &Visits, day: u64, most: usize) -> Vec<PathBuf> {
    let mut list: Vec<_> = visits
        .iter()
        .map(|(p, (n, last))| {
            let age = day.saturating_sub(*last) as f64;
            (f64::from(*n) * 0.5f64.powf(age / 14.), p)
        })
        .collect();
    list.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(b.1)));
    list.into_iter().take(most).map(|v| v.1.clone()).collect()
}
/// `/projets/x` devient `/long/chemin/projets/x`. Un vrai dossier passe devant.
pub fn resolve(aliases: &BTreeMap<String, PathBuf>, text: &str) -> Option<PathBuf> {
    let rest = text.strip_prefix('/')?;
    let (first, tail) = rest.split_once('/').unwrap_or((rest, ""));
    let path = aliases.get(first)?;
    if Path::new("/").join(first).symlink_metadata().is_ok() {
        return None;
    }
    Some(if tail.is_empty() {
        path.clone()
    } else {
        path.join(tail)
    })
}

impl Calypso {
    pub fn visited(&mut self, path: &Path) {
        count_visit(&mut self.settings.visits, path, today());
    }
    pub fn frequent(&self) -> Vec<PathBuf> {
        let mut list = frequent(&self.settings.visits, today(), 14);
        list.retain(|p| *p != self.home && !contains(&self.favorites, p));
        list.truncate(10);
        list
    }
    /// Lignes de l'arbre, dans l'ordre choisi.
    pub fn tree_lines(&mut self, slot: usize, current: &Path) -> Vec<Row> {
        let mut rows = vec![];
        let roots = self.settings.general.roots.clone();
        let home = if roots.contains(&Root::HomeTree) {
            &self.home
        } else {
            Path::new("/")
        };
        self.follow[slot].update(current, home, self.settings.general.tree_follow);
        for root in roots {
            let key = format!("{root:?}");
            let open = self.open_roots.contains(&key);
            let mut section = |icon, empty: bool| {
                if !empty {
                    let mut row = Row::new(0, icon, root.label(), None);
                    row.section = Some(key.clone());
                    rows.push(row);
                }
                open && !empty
            };
            match root {
                Root::Home => {
                    let home = Some(self.home.clone());
                    rows.push(Row::new(0, Icon::Home, "Accueil", home));
                }
                Root::Favorites => {
                    if section(Icon::Star, false) {
                        self.favorite_lines(&self.favorites, 1, &mut vec![], &mut rows);
                    }
                }
                Root::Pinned => {
                    let pins = self.settings.pins.clone();
                    if section(Icon::Link, pins.is_empty()) {
                        for path in pins {
                            let label = name(&path);
                            let node = (1, path, label, Icon::Folder);
                            self.branch_lines(slot, current, node, &mut rows);
                        }
                    }
                }
                Root::Frequent | Root::Recent => {
                    let list = if root == Root::Frequent {
                        self.frequent()
                    } else {
                        self.settings.recents.iter().take(12).cloned().collect()
                    };
                    if section(Icon::Reload, list.is_empty()) {
                        for p in list {
                            rows.push(Row::new(1, Icon::Folder, name(&p), Some(p)));
                        }
                    }
                }
                Root::Volumes => {
                    for path in &self.mounts {
                        if !network::is_gvfs(path) || !self.shows(Root::Network) {
                            let path = Some(path.clone());
                            let label = name(path.as_ref().unwrap());
                            rows.push(Row::new(0, Icon::Drive, label, path));
                        }
                    }
                }
                Root::Network => {
                    if section(Icon::Drive, false) {
                        for path in self.mounts.iter().filter(|m| network::is_gvfs(m)) {
                            let label = name(path);
                            rows.push(Row::new(1, Icon::Drive, label, Some(path.clone())));
                        }
                        let mut row = Row::new(1, Icon::Drive, "Sites et volumes…", None);
                        row.action = Some(Action::Network);
                        rows.push(row);
                    }
                }
                Root::Collections => {
                    let all = &self.settings.collections;
                    if section(Icon::Stack, all.is_empty()) {
                        for label in all.keys() {
                            let depth = 1 + label.matches('/').count();
                            let short = label.rsplit('/').next().unwrap_or(label);
                            let mut row = Row::new(depth, Icon::Stack, short, None);
                            let paths = collection(all, label);
                            let scope = Scope::Collection(label.clone(), paths);
                            row.action = Some(Action::Results(scope));
                            rows.push(row);
                        }
                    }
                }
                Root::Searches => {
                    let all = &self.settings.personal.searches;
                    if section(Icon::Find, all.is_empty()) {
                        for (label, q) in all {
                            let mut row = Row::new(1, Icon::Find, label, None);
                            row.action = Some(Action::Results(Scope::Find(q.clone())));
                            rows.push(row);
                        }
                    }
                }
                Root::Trash => {
                    let mut row = Row::new(0, Icon::Trash, "Corbeille", None);
                    row.action = Some(Action::Bin);
                    rows.push(row);
                }
                Root::HomeTree => {
                    let node = (0, self.home.clone(), name(&self.home), Icon::Home);
                    self.branch_lines(slot, current, node, &mut rows);
                }
                Root::System => {
                    let node = (0, "/".into(), root.label().to_owned(), Icon::Drive);
                    self.branch_lines(slot, current, node, &mut rows);
                }
            }
        }
        rows
    }
    fn shows(&self, root: Root) -> bool {
        self.settings.general.roots.contains(&root)
    }
    fn favorite_lines(
        &self,
        list: &[Fav],
        depth: usize,
        spot: &mut Vec<usize>,
        rows: &mut Vec<Row>,
    ) {
        for (i, f) in list.iter().enumerate() {
            spot.push(i);
            let icon = Icon::Folder;
            let mut row = Row::new(depth, icon, f.label(), f.path().map(Path::to_owned));
            row.fav = Some(spot.clone());
            row.image = f.icon().to_owned();
            row.line = matches!(f, Fav::Separator(()));
            let mut inside = None;
            if let Fav::Folder { folder, items } = f {
                let key = format!("favori {spot:?} {folder}");
                inside = self.open_roots.contains(&key).then_some(items);
                row.icon = Icon::Star;
                row.section = Some(key);
            }
            rows.push(row);
            if let Some(items) = inside {
                self.favorite_lines(items, depth + 1, spot, rows);
            }
            spot.pop();
        }
    }
    fn branch_lines(
        &mut self,
        slot: usize,
        current: &Path,
        root: (usize, PathBuf, String, Icon),
        rows: &mut Vec<Row>,
    ) {
        let mut nodes = vec![root];
        while let Some((depth, path, label, icon)) = nodes.pop() {
            if self.follow[slot].expanded.contains(&path) && depth < 30 {
                if !self.children.contains_key(&path) {
                    self.load_branch(&path);
                }
                if let Some(sub) = self.children.get(&path) {
                    for d in tree::with_current(sub, &path, current).into_iter().rev() {
                        let label = name(&d);
                        nodes.push((depth + 1, d, label, Icon::Folder));
                    }
                }
            }
            let mut row = Row::new(depth, icon, label, Some(path));
            row.tree = true;
            rows.push(row);
        }
    }
    /// Vrai une fois quand un glisser reste au-dessus de la même ligne.
    pub fn hovering(&mut self, path: &Path) -> bool {
        let now = Instant::now();
        match &self.hover {
            Some((p, since)) if p == path => {
                if now.saturating_duration_since(*since) > Duration::from_millis(700) {
                    // Une seule ouverture par passage.
                    self.hover = Some((path.to_owned(), now + Duration::from_secs(3600)));
                    return true;
                }
            }
            _ => self.hover = Some((path.to_owned(), now)),
        }
        self.ctx.request_repaint_after(Duration::from_millis(120));
        false
    }
    /// Tri des favoris directement dans l'arborescence.
    pub fn favorite_drag(
        &mut self,
        ui: &Ui,
        row: Rect,
        resp: &egui::Response,
        spot: &[usize],
        group: bool,
    ) {
        if resp.drag_started() {
            resp.dnd_set_drag_payload(FavDrag(spot.to_vec()));
        }
        if !egui::DragAndDrop::has_payload_of_type::<FavDrag>(ui.ctx())
            || !ui
                .input(|i| i.pointer.latest_pos())
                .is_some_and(|p| row.contains(p) && ui.clip_rect().contains(p))
        {
            return;
        }
        let low = ui.input(|i| i.pointer.latest_pos()).unwrap_or_default().y > row.center().y;
        let mut to = spot.to_vec();
        if group && low {
            to.push(usize::MAX);
            widgets::outline(ui, row, widgets::BLUE);
        } else {
            *to.last_mut().unwrap() += usize::from(low);
            let y = if low { row.bottom() - 1. } else { row.top() };
            widgets::fill(ui, rect(row.left(), y, row.width(), 2.), widgets::BLUE);
        }
        if ui.input(|i| i.pointer.any_released())
            && let Some(drag) = egui::DragAndDrop::take_payload::<FavDrag>(ui.ctx())
            && shift(&mut self.favorites, &drag.0, &to)
        {
            self.dirty = true;
        }
    }
    /// Ouvre une paire dans les deux volets.
    pub fn open_pair(&mut self, pair: &Pair) {
        if self.mode == LayoutMode::Single {
            self.mode = LayoutMode::Vertical;
        }
        self.linked = None;
        let active = self.active;
        for p in 0..2 {
            if self.panes[p].tab().path != pair.sides[p] {
                self.action(p, Action::Go(pair.sides[p].clone()));
            }
        }
        self.active = active;
        // Un onglet verrouillé a pu ouvrir le dossier à côté.
        let here = self.panes.each_ref().map(|p| p.tab().path.clone());
        if pair.linked && here == pair.sides {
            self.linked = Some(pair.sides.clone());
        }
    }
    /// Racines de la navigation liée : celles d'une paire si les volets y sont.
    pub fn link_roots(&self) -> [PathBuf; 2] {
        let here = self.panes.each_ref().map(|p| p.tab().path.clone());
        self.settings
            .pairs
            .iter()
            .find_map(|p| p.roots(&here))
            .unwrap_or(here)
    }
    pub fn drop_favorite(&mut self, files: &[PathBuf], at: Option<&[usize]>) {
        for path in files.iter().filter(|p| p.is_dir()) {
            if contains(&self.favorites, path) {
                continue;
            }
            self.favorites.push(Fav::Path(path.clone()));
            if let Some(to) = at {
                let from = [self.favorites.len() - 1];
                shift(&mut self.favorites, &from, to);
            }
        }
        self.dirty = true;
    }
}

/// Contenu du menu Favoris.
pub struct Shown {
    pub favorites: Vec<Fav>,
    pub frequent: Vec<PathBuf>,
    pub pairs: Vec<Pair>,
}
fn picture(f: &Fav) -> Pic {
    let icon = f.icon();
    if icon.is_empty() {
        f.path()
            .map_or(Pic::Drawn(Icon::Star), |p| Pic::Folder(p.to_owned()))
    } else {
        Pic::Named(icon.to_owned(), f.label())
    }
}
fn favorite_rows(ui: &mut Ui, list: &[Fav], action: &mut Option<Action>) {
    for (i, f) in list.iter().enumerate() {
        match f {
            Fav::Separator(()) => {
                ui.separator();
            }
            Fav::Folder { folder, items } => {
                ui.push_id(i, |ui| {
                    sub(ui, &Pic::Drawn(Icon::Star), folder, |ui| {
                        ui.set_min_width(200.);
                        if items.is_empty() {
                            ui.weak(t("Vide"));
                        }
                        favorite_rows(ui, items, action);
                    });
                });
            }
            f => {
                let path = f.path().unwrap();
                if line(ui, &picture(f), f.label(), |b| b)
                    .on_hover_text(path.display().to_string())
                    .clicked()
                {
                    *action = Some(Action::Go(path.to_owned()));
                    ui.close();
                }
            }
        }
    }
}
pub fn menu(ui: &mut Ui, shown: &Shown) -> Option<Action> {
    let mut action = None;
    ScrollArea::vertical().max_height(420.).show(ui, |ui| {
        favorite_rows(ui, &shown.favorites, &mut action);
    });
    ui.separator();
    if !shown.frequent.is_empty() {
        let clock = Pic::Themed(&["document-open-recent", "view-history"], Icon::Reload);
        sub(ui, &clock, "Dossiers fréquents", |ui| {
            ui.set_min_width(200.);
            for path in &shown.frequent {
                if line(ui, &Pic::Folder(path.clone()), name(path), |b| b)
                    .on_hover_text(path.display().to_string())
                    .clicked()
                {
                    action = Some(Action::Go(path.clone()));
                    ui.close();
                }
            }
        });
    }
    if !shown.pairs.is_empty() {
        sub(ui, &Pic::Drawn(Icon::Compare), "Dossiers appariés", |ui| {
            ui.set_min_width(200.);
            for pair in &shown.pairs {
                let hint = pair.sides.each_ref().map(|s| s.display().to_string());
                if line(ui, &Pic::Drawn(Icon::Compare), pair.title(), |b| b)
                    .on_hover_text(hint.join("\n"))
                    .clicked()
                {
                    action = Some(Action::OpenPair(pair.clone()));
                    ui.close();
                }
            }
        });
    }
    if line(ui, &Pic::Drawn(Icon::Star), "Gérer les favoris…", |b| b).clicked() {
        action = Some(Action::Places);
        ui.close();
    }
    action
}

/// Fenêtre « Favoris, alias et paires ».
#[derive(Default)]
pub struct Manager {
    page: usize,
    picked: Vec<usize>,
    alias: String,
    path: String,
}
impl Manager {
    pub fn ui(&mut self, ui: &mut Ui, app: &mut Calypso) -> bool {
        ui.set_width(610.);
        ui.horizontal(|ui| {
            for (i, label) in ["Favoris", "Alias", "Dossiers appariés"].iter().enumerate() {
                ui.selectable_value(&mut self.page, i, t(label));
            }
        });
        ui.separator();
        match self.page {
            0 => self.favorites(ui, app),
            1 => self.aliases(ui, app),
            _ => pairs(ui, app),
        }
        ui.separator();
        ui.button(t("Fermer")).clicked()
    }
    fn favorites(&mut self, ui: &mut Ui, app: &mut Calypso) {
        let here = app.panes[app.active].tab().path.clone();
        let before = app.favorites.clone();
        // Un ajout se place juste après l'élément choisi, ou dans le dossier choisi.
        let spot = match at(&mut app.favorites, &self.picked) {
            Some(Fav::Folder { items, .. }) => [&self.picked[..], &[items.len()]].concat(),
            Some(_) => {
                let mut s = self.picked.clone();
                *s.last_mut().unwrap() += 1;
                s
            }
            None => vec![app.favorites.len()],
        };
        let mut add = None;
        ui.horizontal(|ui| {
            if ui
                .add_enabled(!contains(&before, &here), Button::new(t("+ Ce dossier")))
                .on_hover_text(here.display().to_string())
                .clicked()
            {
                add = Some(Fav::Path(here.clone()));
            }
            if ui.button(t("+ Dossier de favoris")).clicked() {
                add = Some(Fav::Folder {
                    folder: "Nouveau groupe".into(),
                    items: vec![],
                });
            }
            if ui.button(t("+ Séparateur")).clicked() {
                add = Some(Fav::Separator(()));
            }
            ui.weak(t("Tirez une ligne pour la déplacer."));
        });
        if let Some(new) = add {
            let (&n, list) = spot.split_last().unwrap();
            if let Some(list) = list_at(&mut app.favorites, list) {
                list.insert(n.min(list.len()), new);
                self.picked = spot;
            }
        }
        let mut moved = None;
        ScrollArea::vertical()
            .max_height(270.)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 1.;
                self.rows(ui, &app.favorites, &mut vec![], &mut moved);
                let (end, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 14.), Sense::hover());
                let over = ui
                    .input(|i| i.pointer.latest_pos())
                    .is_some_and(|p| end.contains(p));
                if over && ui.input(|i| i.pointer.any_released()) {
                    moved = Some(vec![app.favorites.len()]);
                }
            });
        if let Some(to) = moved
            && let Some(drag) = egui::DragAndDrop::take_payload::<FavDrag>(ui.ctx())
            && shift(&mut app.favorites, &drag.0, &to)
        {
            self.picked.clear();
        }
        ui.separator();
        let mut gone = false;
        match at(&mut app.favorites, &self.picked) {
            Some(Fav::Folder { folder, .. }) => {
                ui.horizontal(|ui| {
                    ui.label(t("Nom du groupe"));
                    ui.add(TextEdit::singleline(folder).desired_width(230.));
                    gone = ui.button(t("Supprimer le groupe et son contenu")).clicked();
                });
            }
            Some(Fav::Separator(())) => gone = ui.button(t("Supprimer le séparateur")).clicked(),
            Some(f) => {
                let mut path = f.path().unwrap().display().to_string();
                let fixed = f.path().unwrap().to_str().is_none();
                let mut label = match f {
                    Fav::Named { name, .. } => name.clone(),
                    _ => String::new(),
                };
                let mut icon = f.icon().to_owned();
                let mut changed = false;
                Grid::new("favori").num_columns(2).show(ui, |ui| {
                    let mut field = |ui: &mut Ui, title: &str, text: &mut String, hint: String| {
                        ui.label(t(title));
                        let edit = TextEdit::singleline(text)
                            .desired_width(400.)
                            .hint_text(hint);
                        changed |= ui.add_enabled(!fixed, edit).changed();
                        ui.end_row();
                    };
                    field(ui, "Nom", &mut label, name(f.path().unwrap()));
                    field(ui, "Chemin", &mut path, String::new());
                    let hint = "nom d’icône ou image, ex. folder-music";
                    field(ui, "Icône", &mut icon, hint.into());
                });
                if changed {
                    *f = if label.is_empty() && icon.is_empty() {
                        Fav::Path(path.into())
                    } else {
                        Fav::Named {
                            path: path.into(),
                            name: label,
                            icon,
                        }
                    };
                }
                gone = ui.button(t("Supprimer ce favori")).clicked();
            }
            None => {
                ui.weak(t("Choisissez une ligne pour la modifier."));
            }
        }
        if gone && let Some((&i, spot)) = self.picked.split_last() {
            if let Some(list) = list_at(&mut app.favorites, spot) {
                list.remove(i);
            }
            self.picked.clear();
        }
        app.dirty |= app.favorites != before;
    }
    fn rows(
        &mut self,
        ui: &mut Ui,
        list: &[Fav],
        spot: &mut Vec<usize>,
        moved: &mut Option<Vec<usize>>,
    ) {
        for (i, f) in list.iter().enumerate() {
            spot.push(i);
            let (r, resp) =
                ui.allocate_exact_size(vec2(ui.available_width(), 24.), Sense::click_and_drag());
            let visuals = ui.visuals().clone();
            if *spot == self.picked {
                widgets::fill(ui, r, visuals.selection.bg_fill);
            } else if resp.hovered() {
                widgets::fill(ui, r, visuals.widgets.hovered.weak_bg_fill);
            }
            let x = r.left() + 14. + (spot.len() - 1) as f32 * 18.;
            let dim = visuals.weak_text_color();
            if let Fav::Separator(()) = f {
                widgets::fill(ui, rect(x, r.center().y, r.right() - x - 8., 1.), dim);
            } else {
                picture(f).paint(ui, pos2(x, r.center().y));
                let end = r.right() - 12.;
                let at = rect(x + 14., r.top(), end - x - 14., r.height());
                let ink = visuals.text_color();
                widgets::text(ui, at, &f.label(), ink, Align::LEFT);
                if let Some(path) = f.path() {
                    let at = rect(at.left() + 220., r.top(), at.width() - 220., r.height());
                    widgets::text(ui, at, &path.display().to_string(), dim, Align::LEFT);
                }
            }
            if resp.clicked() {
                self.picked.clone_from(spot);
            }
            if resp.drag_started() {
                resp.dnd_set_drag_payload(FavDrag(spot.clone()));
            }
            // Haut de la ligne : avant ; bas : après, ou dans le dossier.
            if egui::DragAndDrop::has_payload_of_type::<FavDrag>(ui.ctx())
                && let Some(pos) = ui.input(|i| i.pointer.latest_pos())
                && r.contains(pos)
                && ui.clip_rect().contains(pos)
            {
                let low = pos.y > r.center().y;
                let mut to = spot.clone();
                if low && let Fav::Folder { items, .. } = f {
                    to.push(items.len());
                    widgets::outline(ui, r, widgets::BLUE);
                } else {
                    *to.last_mut().unwrap() += usize::from(low);
                    let y = if low { r.bottom() - 1. } else { r.top() };
                    widgets::fill(ui, rect(x - 8., y, r.right() - x, 2.), widgets::BLUE);
                }
                if ui.input(|i| i.pointer.any_released()) {
                    *moved = Some(to);
                }
            }
            if let Fav::Folder { items, .. } = f {
                self.rows(ui, items, spot, moved);
            }
            spot.pop();
        }
    }
    fn aliases(&mut self, ui: &mut Ui, app: &mut Calypso) {
        ui.label(t("Un alias raccourcit un chemin. Avec « projets », taper /projets/site dans le champ d’adresse ouvre le dossier voulu."));
        ui.horizontal(|ui| {
            ui.label("/");
            ui.add(
                TextEdit::singleline(&mut self.alias)
                    .desired_width(130.)
                    .hint_text(t("projets")),
            );
            ui.label("→");
            ui.add(TextEdit::singleline(&mut self.path).desired_width(270.));
            if ui.button(t("Ce dossier")).clicked() {
                self.path = app.panes[app.active].tab().path.display().to_string();
            }
        });
        let label = self.alias.trim().trim_matches('/').to_owned();
        let path = PathBuf::from(self.path.trim());
        let real = !label.is_empty() && Path::new("/").join(&label).symlink_metadata().is_ok();
        let good = !label.is_empty() && !label.contains('/') && !real;
        if real {
            ui.colored_label(
                widgets::RED,
                format!("/{label} existe déjà sur ce système."),
            );
        }
        if ui
            .add_enabled(
                good && path.is_absolute(),
                Button::new(t("Ajouter ou remplacer")),
            )
            .clicked()
        {
            app.settings.aliases.insert(label, path);
            app.dirty = true;
            self.alias.clear();
            self.path.clear();
        }
        ui.separator();
        let mut gone = None;
        ScrollArea::vertical().max_height(230.).show(ui, |ui| {
            for (label, path) in &app.settings.aliases {
                ui.horizontal(|ui| {
                    if ui.small_button("×").on_hover_text(t("Supprimer")).clicked() {
                        gone = Some(label.clone());
                    }
                    if ui.button(format!("/{label}")).clicked() {
                        self.alias.clone_from(label);
                        self.path = path.display().to_string();
                    }
                    ui.label(path.display().to_string());
                });
            }
        });
        if let Some(label) = gone {
            app.settings.aliases.remove(&label);
            app.dirty = true;
        }
    }
}
fn pairs(ui: &mut Ui, app: &mut Calypso) {
    ui.label(t("Une paire ouvre deux dossiers côte à côte. La navigation liée et la synchronisation s’en servent."));
    let sides = app.panes.each_ref().map(|p| p.tab().path.clone());
    let known = app.settings.pairs.iter().any(|p| p.sides == sides);
    let good = !known && sides[0] != sides[1] && sides.iter().all(|s| s.to_str().is_some());
    if ui
        .add_enabled(good, Button::new(t("Ajouter les dossiers des deux volets")))
        .on_hover_text(sides.each_ref().map(|s| s.display().to_string()).join("\n"))
        .clicked()
    {
        app.settings.pairs.push(Pair {
            sides,
            ..Default::default()
        });
        app.dirty = true;
    }
    ui.separator();
    let mut gone = None;
    let mut open = None;
    let mut changed = false;
    ScrollArea::vertical().max_height(270.).show(ui, |ui| {
        for (i, pair) in app.settings.pairs.iter_mut().enumerate() {
            ui.push_id(i, |ui| {
                let hint = format!("{} ↔ {}", name(&pair.sides[0]), name(&pair.sides[1]));
                ui.horizontal(|ui| {
                    if ui.small_button("×").on_hover_text(t("Supprimer")).clicked() {
                        gone = Some(i);
                    }
                    if ui.button(t("Ouvrir")).clicked() {
                        open = Some(pair.clone());
                    }
                    changed |= ui
                        .add(
                            TextEdit::singleline(&mut pair.name)
                                .desired_width(210.)
                                .hint_text(hint),
                        )
                        .changed();
                    changed |= ui
                        .checkbox(&mut pair.linked, t("Lier la navigation"))
                        .changed();
                });
                for side in &pair.sides {
                    ui.weak(format!("        {}", side.display()));
                }
            });
        }
    });
    if let Some(i) = gone {
        app.settings.pairs.remove(i);
        changed = true;
    }
    app.dirty |= changed;
    if let Some(pair) = open {
        app.pending = Some((app.active, Action::OpenPair(pair)));
    }
}
/// Choix et ordre des racines, dans les préférences.
pub fn roots_ui(ui: &mut Ui, roots: &mut Vec<Root>) {
    let mut swap = None;
    let mut gone = None;
    for (i, root) in roots.iter().enumerate() {
        ui.horizontal(|ui| {
            if ui.add_enabled(i > 0, Button::new("↑").small()).clicked() {
                swap = Some(i - 1);
            }
            let last = i + 1 == roots.len();
            if ui.add_enabled(!last, Button::new("↓").small()).clicked() {
                swap = Some(i);
            }
            if ui.small_button("×").on_hover_text(t("Masquer")).clicked() {
                gone = Some(i);
            }
            ui.label(root.label());
        });
    }
    if let Some(i) = swap {
        roots.swap(i, i + 1);
    }
    if let Some(i) = gone {
        roots.remove(i);
    }
    ui.menu_button(t("+ Racine"), |ui| {
        for (root, label) in Root::ALL {
            if !roots.contains(&root) && ui.button(t(label)).clicked() {
                roots.push(root);
                ui.close();
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    fn p(text: &str) -> Fav {
        Fav::Path(text.into())
    }
    #[test]
    fn favorites_read_old_lists_and_move_between_folders() {
        let old: Vec<Fav> = serde_json::from_str(r#"["/a","/b"]"#).unwrap();
        assert_eq!(old, [p("/a"), p("/b")]);
        let mut list = vec![
            p("/a"),
            Fav::Separator(()),
            Fav::Folder {
                folder: "G".into(),
                items: vec![p("/c")],
            },
            Fav::Named {
                path: "/d".into(),
                name: "Dé".into(),
                icon: String::new(),
            },
        ];
        let text = serde_json::to_string(&list).unwrap();
        assert_eq!(serde_json::from_str::<Vec<Fav>>(&text).unwrap(), list);
        // /a entre dans le groupe, qui recule d'un rang.
        assert!(shift(&mut list, &[0], &[2, 0]));
        assert_eq!(list[1].label(), "G");
        assert!(matches!(&list[1], Fav::Folder { items, .. } if items[0] == p("/a")));
        assert!(!shift(&mut list, &[1], &[1, 0]), "pas dans lui-même");
        assert!(!shift(&mut list, &[9], &[0]));
        assert!(shift(&mut list, &[1, 1], &[0]));
        assert_eq!(list[0], p("/c"));
        assert!(contains(&list, Path::new("/a")));
        toggle(&mut list, Path::new("/a"));
        assert!(!contains(&list, Path::new("/a")));
        toggle(&mut list, Path::new("/z"));
        assert_eq!(list.last(), Some(&p("/z")));
    }
    #[test]
    fn visits_fade_and_aliases_yield_to_real_folders() {
        let mut v = Visits::new();
        for _ in 0..8 {
            count_visit(&mut v, Path::new("/vieux"), 100);
        }
        for _ in 0..3 {
            count_visit(&mut v, Path::new("/neuf"), 142);
        }
        assert_eq!(frequent(&v, 100, 1), [PathBuf::from("/vieux")]);
        assert_eq!(frequent(&v, 142, 1), [PathBuf::from("/neuf")]);
        for n in 0..500 {
            count_visit(&mut v, Path::new(&format!("/x{n}")), 142);
        }
        assert!(v.len() <= 401 && v.contains_key(Path::new("/neuf")));
        let aliases = BTreeMap::from([
            ("prj-calypso".to_owned(), PathBuf::from("/long/projets")),
            ("usr".to_owned(), "/faux".into()),
        ]);
        let go = |t: &str| resolve(&aliases, t);
        assert_eq!(go("/prj-calypso/a/b"), Some("/long/projets/a/b".into()));
        assert_eq!(go("/prj-calypso"), Some("/long/projets".into()));
        assert!(go("/usr/bin").is_none() && go("prj-calypso").is_none());
    }
    #[test]
    fn pairs_link_from_their_roots() {
        let pair = Pair {
            sides: ["/a".into(), "/b".into()],
            ..Default::default()
        };
        let roots = |x: &str, y: &str| pair.roots(&[x.into(), y.into()]);
        assert_eq!(roots("/a/x", "/b/x"), Some(["/a".into(), "/b".into()]));
        assert_eq!(roots("/b", "/a"), Some(["/b".into(), "/a".into()]));
        assert!(roots("/a/x", "/b/y").is_none());
    }
}
