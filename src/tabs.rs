//! Onglets : nom, couleur, verrou, liaison entre volets, groupes enregistrés,
//! styles et sélecteur Ctrl+Tab.
use super::*;
use dialogs::tint;
use lang::t;
use preferences::{SavedTab, Workspace};
use search::Scope;

impl SavedTab {
    pub fn of(t: &Tab) -> Self {
        Self {
            // Un verrou souple garde son dossier de départ.
            path: t.home.clone().unwrap_or_else(|| t.path.clone()),
            sort: t.sort,
            reverse: t.reverse,
            locked: t.locked,
            checks: t.checks,
            title: t.title.clone(),
            color: t.color,
            roam: t.home.is_some(),
            partner: t.partner,
        }
    }
    pub fn tab(self) -> Tab {
        let mut tab = Tab::new(self.path.clone());
        tab.sort = self.sort;
        tab.reverse = self.reverse;
        tab.locked = self.locked;
        tab.checks = self.checks;
        tab.title = self.title;
        tab.color = self.color;
        tab.home = self.roam.then_some(self.path);
        tab.partner = self.partner;
        tab
    }
}
impl Tab {
    pub fn label(&self) -> String {
        if !self.title.is_empty() {
            self.title.clone()
        } else if self.scope == Scope::Folder {
            name(&self.path)
        } else {
            self.scope.label().to_owned()
        }
    }
    /// Un onglet à verrou souple reprend son dossier quand on le quitte.
    pub fn go_home(&mut self) -> bool {
        match &self.home {
            Some(home) if *home != self.path || self.scope != Scope::Folder => {
                let home = home.clone();
                self.visit(home);
                self.generation = 0;
                true
            }
            _ => false,
        }
    }
}

/// Ensemble d'onglets rouverts d'un coup.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Group {
    pub tabs: Vec<SavedTab>,
    /// Fermer les onglets présents, sauf ceux qui sont verrouillés.
    pub replace: bool,
}
/// Fenêtre « Modifier l'onglet ».
pub struct Editor {
    pane: usize,
    index: usize,
    path: PathBuf,
    title: String,
    color: u8,
    lock: u8,
    partner: Option<usize>,
}
impl Editor {
    pub fn new(app: &Calypso, pane: usize, index: usize) -> Self {
        let t = &app.panes[pane].tabs[index];
        Self {
            pane,
            index,
            path: t.path.clone(),
            title: t.title.clone(),
            color: t.color,
            lock: match (&t.home, t.locked) {
                (Some(_), _) => 2,
                (None, true) => 1,
                _ => 0,
            },
            partner: app.partner_of(pane, index),
        }
    }
    pub fn ui(&mut self, ui: &mut Ui, app: &mut Calypso) -> bool {
        ui.heading(t("Modifier l’onglet"));
        ui.weak(self.path.display().to_string());
        ui.horizontal(|ui| {
            ui.label(t("Nom"));
            ui.add(
                TextEdit::singleline(&mut self.title)
                    .desired_width(270.)
                    .hint_text(name(&self.path)),
            );
        });
        ui.horizontal(|ui| {
            ui.label(t("Couleur"));
            for (i, label) in ["Aucune", "Rouge", "Or", "Vert", "Bleu", "Violet"]
                .iter()
                .enumerate()
            {
                let mut text = RichText::new(t(label));
                if i > 0 {
                    text = text.color(tint(i));
                }
                ui.selectable_value(&mut self.color, i as u8, text);
            }
        });
        for (value, label, hint) in [
            (0, "Libre", ""),
            (1, "Verrouillé", "Ouvrir un dossier crée un nouvel onglet."),
            (
                2,
                "Verrouillé, navigation permise",
                "L’onglet revient à son dossier dès que vous en choisissez un autre.",
            ),
        ] {
            ui.radio_value(&mut self.lock, value, t(label))
                .on_hover_text(t(hint));
        }
        let other = &app.panes[1 - self.pane];
        ui.horizontal(|ui| {
            ui.label(t("Lié à l’onglet de l’autre volet"));
            let now = self.partner.and_then(|i| other.tabs.get(i));
            ComboBox::from_id_salt("partenaire")
                .selected_text(now.map_or("aucun".into(), Tab::label))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.partner, None, t("aucun"));
                    for (i, t) in other.tabs.iter().enumerate() {
                        ui.selectable_value(&mut self.partner, Some(i), t.label());
                    }
                });
        });
        ui.weak(t("Choisir l’un affiche aussi l’autre."));
        let mut close = false;
        ui.horizontal(|ui| {
            if ui.button(t("OK")).clicked() {
                self.apply(app);
                close = true;
            }
            close |= ui.button(t("Annuler")).clicked();
        });
        close
    }
    fn apply(&self, app: &mut Calypso) {
        let Some(t) = app.panes[self.pane].tabs.get_mut(self.index) else {
            return;
        };
        if t.path != self.path {
            return;
        }
        self.title.trim().clone_into(&mut t.title);
        t.color = self.color;
        t.locked = self.lock == 1;
        t.home = (self.lock == 2).then(|| t.home.clone().unwrap_or_else(|| t.path.clone()));
        app.pair_tabs(self.pane, self.index, self.partner);
    }
}

/// Onglets proposés par Ctrl+Tab, le plus récemment utilisé en premier.
pub struct Switcher {
    pane: usize,
    order: Vec<usize>,
    at: usize,
}
impl Calypso {
    fn partner_of(&self, p: usize, i: usize) -> Option<usize> {
        let id = self.panes[p].tabs.get(i)?.partner;
        (id != 0)
            .then(|| self.panes[1 - p].tabs.iter().position(|t| t.partner == id))
            .flatten()
    }
    fn pair_tabs(&mut self, p: usize, i: usize, with: Option<usize>) {
        let old = self.panes[p].tabs[i].partner;
        let taken = with.map(|w| self.panes[1 - p].tabs[w].partner);
        for t in self.panes.iter_mut().flat_map(|p| &mut p.tabs) {
            if t.partner != 0 && (t.partner == old || Some(t.partner) == taken) {
                t.partner = 0;
            }
        }
        if let Some(w) = with {
            let used = self.panes.iter().flat_map(|p| &p.tabs).map(|t| t.partner);
            let id = used.max().unwrap_or(0) + 1;
            self.panes[p].tabs[i].partner = id;
            self.panes[1 - p].tabs[w].partner = id;
        }
    }
    pub fn switch_tab(&mut self, p: usize, i: usize) {
        if i >= self.panes[p].tabs.len() {
            return;
        }
        let pane = &mut self.panes[p];
        if i != pane.current {
            pane.tab_mut().go_home();
        }
        pane.current = i;
        pane.tab_mut().used = Instant::now();
        self.read_tab(p, true);
        if let Some(other) = self.partner_of(p, i)
            && self.panes[1 - p].current != other
        {
            let pane = &mut self.panes[1 - p];
            pane.tab_mut().go_home();
            pane.current = other;
            pane.tab_mut().used = Instant::now();
            self.read_tab(1 - p, true);
        }
    }
    /// Ctrl+Tab : ouvre la liste, puis avance tant que Ctrl reste enfoncé.
    pub fn cycle_tabs(&mut self, p: usize, back: bool) {
        let n = self.panes[p].tabs.len();
        if n < 2 {
            return;
        }
        let step = |at: usize, n: usize| if back { (at + n - 1) % n } else { (at + 1) % n };
        if let Some(s) = &mut self.switcher {
            s.at = step(s.at, s.order.len());
            return;
        }
        let pane = &self.panes[p];
        if !self.settings.general.tab_list {
            self.action(p, Action::SwitchTab(step(pane.current, n)));
            return;
        }
        let mut order: Vec<usize> = (0..n).collect();
        order.sort_by_key(|&i| (i != pane.current, std::cmp::Reverse(pane.tabs[i].used)));
        self.switcher = Some(Switcher {
            pane: p,
            at: step(0, n),
            order,
        });
    }
    /// Dessine la liste ; relâcher Ctrl valide.
    pub fn switcher(&mut self, ctx: &Context) {
        let Some(s) = &self.switcher else {
            return;
        };
        let pane = &self.panes[s.pane];
        if s.order.iter().any(|&i| i >= pane.tabs.len()) {
            self.switcher = None;
            return;
        }
        let mut chosen = None;
        egui::Area::new(Id::unique("sélecteur d’onglets"))
            .order(Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, vec2(0., 0.))
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_width(430.);
                    ui.strong(t("Onglets"));
                    ScrollArea::vertical().max_height(420.).show(ui, |ui| {
                        for (n, &i) in s.order.iter().enumerate() {
                            let t = &pane.tabs[i];
                            let text = format!("{}    {}", t.label(), t.path.display());
                            let row = Button::selectable(n == s.at, text).truncate();
                            let r = ui.add_sized([420., 25.], row);
                            if n == s.at {
                                r.scroll_to_me(None);
                            }
                            if r.clicked() {
                                chosen = Some(i);
                            }
                        }
                    });
                });
            });
        let released = ctx.input(|i| !i.modifiers.command && !i.modifiers.ctrl);
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.switcher = None;
        } else if released || chosen.is_some() {
            let (p, i) = (s.pane, chosen.unwrap_or(s.order[s.at]));
            self.switcher = None;
            self.action(p, Action::SwitchTab(i));
        } else {
            ctx.request_repaint_after(Duration::from_millis(50));
        }
    }
    pub fn open_group(&mut self, p: usize, group: &Group) {
        let pane = &mut self.panes[p];
        let new: Vec<_> = group
            .tabs
            .iter()
            .filter(|t| t.path.is_absolute())
            .map(|t| {
                // La liaison ne vaut que dans la disposition d'origine.
                let mut tab = t.clone().tab();
                tab.partner = 0;
                tab
            })
            .collect();
        if new.is_empty() {
            return;
        }
        if group.replace {
            pane.tabs.retain(|t| t.locked || t.home.is_some());
        }
        pane.current = pane.tabs.len();
        pane.tabs.extend(new);
        self.use_folder_format(p);
        self.reload(p);
    }
    pub fn style_now(&self) -> Workspace {
        Workspace {
            tabs: Default::default(),
            current: [0; 2],
            windows: vec![],
            ..self.snapshot()
        }
    }
    /// Change la présentation sans toucher aux dossiers.
    pub fn wear_style(&mut self, style: &Workspace) {
        let style = Workspace {
            tabs: Default::default(),
            current: self.panes.each_ref().map(|p| p.current),
            active: self.active,
            hidden: self.hidden,
            windows: vec![],
            ..style.clone()
        };
        let linked = self.linked.clone();
        self.restore(style);
        self.linked = linked.filter(|_| self.mode != LayoutMode::Single);
    }
    /// Pages « Groupes d'onglets » et « Styles » de la bibliothèque.
    pub fn groups_shelf(&mut self, ui: &mut Ui) -> bool {
        let p = self.active;
        ui.label(t(
            "Enregistrer les onglets du volet actif pour les rouvrir ensemble.",
        ));
        let label = self.shelf_name(ui, "Enregistrer ces onglets");
        if let Some(label) = label {
            let tabs = self.panes[p]
                .tabs
                .iter()
                .filter(|t| t.scope == Scope::Folder && t.path.to_str().is_some())
                .map(SavedTab::of)
                .collect();
            let group = Group {
                tabs,
                replace: false,
            };
            self.settings.tab_groups.insert(label, group);
            self.dirty = true;
        }
        ui.separator();
        let (mut open, mut gone, mut changed) = (None, None, false);
        ScrollArea::vertical().max_height(225.).show(ui, |ui| {
            for (label, group) in &mut self.settings.tab_groups {
                ui.horizontal(|ui| {
                    let text = format!("{label}  ({})", group.tabs.len());
                    let list: Vec<_> = group
                        .tabs
                        .iter()
                        .map(|t| t.path.display().to_string())
                        .collect();
                    if ui
                        .add_sized([215., 22.], Button::new(text).truncate())
                        .on_hover_text(list.join("\n"))
                        .clicked()
                    {
                        open = Some(group.clone());
                    }
                    changed |= ui
                        .checkbox(&mut group.replace, t("Remplacer les onglets"))
                        .changed();
                    if ui.button(t("Supprimer")).clicked() {
                        gone = Some(label.clone());
                    }
                });
            }
        });
        if let Some(label) = gone {
            self.settings.tab_groups.remove(&label);
            changed = true;
        }
        self.dirty |= changed;
        ui.separator();
        if let Some(group) = open {
            self.open_group(p, &group);
            return true;
        }
        ui.button(t("Fermer")).clicked()
    }
    pub fn styles_shelf(&mut self, ui: &mut Ui) -> bool {
        ui.label(t(
            "Un style change les volets, l’arbre, l’aperçu et les vues, sans changer de dossiers.",
        ));
        if let Some(label) = self.shelf_name(ui, "Enregistrer la présentation actuelle") {
            let style = self.style_now();
            self.settings.styles.insert(label, style);
            self.dirty = true;
        }
        ui.separator();
        let mut open = None;
        let mut gone = None;
        ScrollArea::vertical().max_height(225.).show(ui, |ui| {
            for (label, style) in standard_styles() {
                if ui
                    .add_sized([215., 22.], Button::new(t(label)).truncate())
                    .clicked()
                {
                    open = Some(style);
                }
            }
            for (label, style) in &self.settings.styles {
                ui.horizontal(|ui| {
                    if ui
                        .add_sized([215., 22.], Button::new(t(label)).truncate())
                        .clicked()
                    {
                        open = Some(style.clone());
                    }
                    if ui.button(t("Supprimer")).clicked() {
                        gone = Some(label.clone());
                    }
                });
            }
        });
        if let Some(label) = gone {
            self.settings.styles.remove(&label);
            self.dirty = true;
        }
        ui.separator();
        if let Some(style) = open {
            self.wear_style(&style);
            return true;
        }
        ui.button(t("Fermer")).clicked()
    }
    fn shelf_name(&mut self, ui: &mut Ui, button: &str) -> Option<String> {
        ui.horizontal(|ui| {
            let field = ui.add(
                TextEdit::singleline(&mut self.utility.input)
                    .hint_text(t("Nom"))
                    .desired_width(230.),
            );
            let label = self.utility.input.trim().to_owned();
            let enter = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            let good = !label.is_empty();
            let done = ui.add_enabled(good, Button::new(button)).clicked() || good && enter;
            done.then(|| {
                self.utility.input.clear();
                label
            })
        })
        .inner
    }
}
fn standard_styles() -> [(&'static str, Workspace); 3] {
    let base = Workspace {
        split: 500,
        tree: true,
        tree_width: 217,
        preview_width: 298,
        sizes: [112; 2],
        columns: std::array::from_fn(|_| columns::standard()),
        ..Default::default()
    };
    [
        (
            "Explorateur · un volet et l’arbre",
            Workspace {
                mode: LayoutMode::Single,
                ..base.clone()
            },
        ),
        (
            "Commandant · deux volets",
            Workspace {
                mode: LayoutMode::Vertical,
                tree: false,
                ..base.clone()
            },
        ),
        (
            "Photos · miniatures et aperçu",
            Workspace {
                mode: LayoutMode::Single,
                preview: true,
                views: [View::Thumbnails; 2],
                sizes: [160; 2],
                ..base
            },
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn soft_locks_return_home_and_survive_saving() {
        let mut t = Tab::new("/usr".into());
        t.home = Some("/usr".into());
        t.title = "Système".into();
        t.color = 3;
        assert!(!t.go_home());
        t.visit("/usr/bin".into());
        let saved = SavedTab::of(&t);
        assert_eq!(saved.path, Path::new("/usr"));
        let back = saved.tab();
        assert_eq!((back.label(), back.color), ("Système".into(), 3));
        assert_eq!(back.home.as_deref(), Some(Path::new("/usr")));
        assert!(t.go_home() && t.path == Path::new("/usr"));
        // Réglages écrits avant ces champs.
        let old: SavedTab = serde_json::from_str(r#"{"path":"/a","locked":true}"#).unwrap();
        let tab = old.tab();
        assert!(tab.locked && tab.home.is_none() && tab.label() == "a");
    }
}
