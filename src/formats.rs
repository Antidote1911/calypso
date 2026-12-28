//! Formats de dossier : présentation enregistrée pour un dossier, une branche,
//! un motif, un type de contenu ou partout.
use super::*;
use columns::Shown;
use lang::t;
use preferences::FolderFormat;
use serde::{Deserialize, Serialize};
use sieve::{CLASSES, Class, Sieve};

/// Dossiers mémorisés automatiquement, au plus.
const MOST: usize = 2000;

/// Où s'applique une règle. Un dossier seul est rangé dans `formats`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Reach {
    Below(PathBuf),
    /// Motif sur le nom, ou sur le chemin s'il contient une barre.
    Pattern(String),
    Content(Class),
    All,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rule {
    pub reach: Reach,
    pub format: FolderFormat,
}
impl Reach {
    fn label(&self) -> String {
        match self {
            Self::Below(p) => format!("{} et ses sous-dossiers", p.display()),
            Self::Pattern(s) => format!("Motif « {s} »"),
            Self::Content(k) => format!("Contenu : {}", class_name(*k)),
            Self::All => "Tous les dossiers".into(),
        }
    }
    /// Du plus précis au plus général.
    fn rank(&self, path: &Path, tab: Option<&Tab>) -> Option<(u8, usize)> {
        match self {
            Self::Below(p) => path
                .starts_with(p)
                .then(|| (0, usize::MAX - p.components().count())),
            Self::Pattern(s) => {
                let text = if s.contains('/') {
                    path.display().to_string()
                } else {
                    name(path)
                };
                let options = glob::MatchOptions {
                    case_sensitive: false,
                    ..Default::default()
                };
                glob::Pattern::new(s)
                    .is_ok_and(|g| g.matches_with(&text, options))
                    .then_some((1, 0))
            }
            Self::Content(k) => tab.is_some_and(|t| mostly(t, *k)).then_some((2, 0)),
            Self::All => Some((3, 0)),
        }
    }
}
fn class_name(class: Class) -> &'static str {
    CLASSES.iter().find(|k| k.0 == class).map_or("", |k| k.1)
}
/// Au moins 60 % des fichiers sont de ce type.
fn mostly(tab: &Tab, class: Class) -> bool {
    let (mut hits, mut count) = (0, 0);
    for e in tab.list.rows.iter().filter(|e| !e.dir).take(2000) {
        count += 1;
        let mime = mime::shared().of(&e.name, &e.key).unwrap_or_default();
        hits += usize::from(class.holds(e, mime));
    }
    count > 0 && hits * 10 >= count * 6
}
fn best<'a>(rules: &'a [Rule], path: &Path, tab: Option<&Tab>) -> Option<&'a Rule> {
    rules
        .iter()
        .filter_map(|r| Some((r.reach.rank(path, tab)?, r)))
        .min_by_key(|(rank, _)| *rank)
        .map(|(_, r)| r)
}

impl FolderFormat {
    pub fn of(pane: &Pane) -> Self {
        let tab = pane.tab();
        Self {
            view: pane.view,
            side: pane.side,
            sort: tab.sort,
            reverse: tab.reverse,
            checks: tab.checks,
            disabled: 0,
            columns: pane.layout.clone(),
            then: tab.then,
            grouping: tab.grouping,
            group_reverse: tab.group_reverse,
            sieve: tab.sieve.clone(),
        }
    }
    fn give(&self, pane: &mut Pane) {
        pane.view = self.view;
        pane.side = self.side.clamp(thumbnails::MIN, thumbnails::MAX);
        pane.layout = columns::valid(&self.columns, self.disabled);
        let tab = pane.tab_mut();
        tab.sort = self.sort;
        tab.reverse = self.reverse;
        tab.then = self.then;
        tab.checks = self.checks;
        tab.grouping = self.grouping;
        tab.group_reverse = self.group_reverse;
        tab.sieve = self.sieve.clone();
        tab.sorted = (0, 0);
    }
}
impl Pane {
    /// Vue, taille et colonnes hors de tout format enregistré.
    pub fn usual(&self) -> (View, u16, Vec<Shown>) {
        match &self.base {
            Some(b) => (b.view, b.side, columns::valid(&b.columns, 0)),
            None => (self.view, self.side, self.layout.clone()),
        }
    }
    fn wear(&mut self, format: &FolderFormat, origin: String) {
        if self.base.is_none() {
            self.base = Some(FolderFormat::of(self));
        }
        format.give(self);
        self.origin = origin;
        self.note();
    }
    /// Présentation de référence du dossier ouvert.
    fn note(&mut self) {
        self.worn = Some((self.tab().path.clone(), FolderFormat::of(self)));
    }
}
impl Calypso {
    /// À l'arrivée dans un dossier.
    pub fn use_folder_format(&mut self, p: usize) {
        let pane = &mut self.panes[p];
        pane.judge = false;
        if pane.tab().scope != Scope::Folder {
            return;
        }
        if pane.tab().pinned {
            pane.origin = "Format verrouillé dans cet onglet".into();
            pane.note();
            return;
        }
        let path = pane.tab().path.clone();
        if let Some(f) = self.settings.formats.get(&path) {
            pane.wear(f, "Enregistré pour ce dossier".into());
            return;
        }
        let rules = &self.settings.format_rules;
        match best(rules, &path, None) {
            Some(rule) => pane.wear(&rule.format, rule.reach.label()),
            None => {
                if let Some(base) = pane.base.take() {
                    base.give(pane);
                }
                pane.origin = "Format habituel, sans règle".into();
                pane.note();
            }
        }
        // Une règle de contenu attend que le dossier soit lu.
        pane.judge = rules.iter().any(|r| matches!(r.reach, Reach::Content(_)));
    }
    /// Le contenu du dossier est connu.
    pub fn judge_content(&mut self, id: u64) {
        let Some(pane) = self
            .panes
            .iter_mut()
            .find(|p| p.judge && p.tab().generation == id)
        else {
            return;
        };
        pane.judge = false;
        let path = pane.tab().path.clone();
        if let Some(rule) = best(&self.settings.format_rules, &path, Some(pane.tab()))
            && matches!(rule.reach, Reach::Content(_))
        {
            pane.wear(&rule.format, rule.reach.label());
            pane.tab_mut().sort_rows();
        }
    }
    /// Mémorise les changements, si le réglage le demande.
    pub fn remember_formats(&mut self) {
        for pane in &mut self.panes {
            let tab = pane.tab();
            if tab.scope != Scope::Folder || tab.busy || tab.pinned {
                continue;
            }
            let now = FolderFormat::of(pane);
            match &pane.worn {
                Some((path, worn)) if *path == pane.tab().path => {
                    if *worn == now || !self.settings.general.remember_formats {
                        continue;
                    }
                    let path = path.clone();
                    let known = self.settings.formats.contains_key(&path);
                    if path.to_str().is_none() || !known && self.settings.formats.len() >= MOST {
                        continue;
                    }
                    if pane.base.is_none() {
                        pane.base = Some(worn.clone());
                    }
                    self.settings.formats.insert(path, now);
                    self.dirty = true;
                    pane.origin = "Mémorisé pour ce dossier".into();
                    pane.note();
                }
                _ => pane.note(),
            }
        }
    }
    pub fn save_format(&mut self, p: usize, reach: Option<Reach>, format: FolderFormat) {
        let pane = &mut self.panes[p];
        let path = pane.tab().path.clone();
        if path.to_str().is_none() {
            self.notify("Chemin non UTF-8");
            return;
        }
        // En quittant le dossier, on retrouvera la présentation d'avant.
        if pane.base.is_none() {
            pane.base = pane
                .worn
                .take()
                .filter(|w| w.0 == path)
                .map(|w| w.1)
                .or_else(|| Some(FolderFormat::of(pane)));
        }
        match reach {
            None => {
                self.settings.formats.insert(path, format);
            }
            Some(reach) => {
                let rules = &mut self.settings.format_rules;
                rules.retain(|r| r.reach != reach);
                rules.push(Rule { reach, format });
            }
        }
        self.dirty = true;
        self.reapply(p);
    }
    fn reapply(&mut self, p: usize) {
        self.use_folder_format(p);
        let id = self.panes[p].tab().generation;
        self.judge_content(id);
        self.panes[p].tab_mut().sort_rows();
    }
    pub fn clear_format(&mut self, p: usize) {
        let path = self.panes[p].tab().path.clone();
        let known = self.settings.formats.remove(&path).is_some();
        self.dirty = true;
        if !known && self.panes[p].base.is_none() {
            self.panes[p].layout = columns::standard();
        }
        self.reapply(p);
        self.notify("Présentation du dossier réinitialisée");
    }
    pub fn pin_format(&mut self, p: usize) {
        let tab = self.panes[p].tab_mut();
        tab.pinned ^= true;
        let pinned = tab.pinned;
        self.use_folder_format(p);
        self.panes[p].tab_mut().sort_rows();
        self.notify(if pinned {
            "Format verrouillé : il ne change plus de dossier en dossier"
        } else {
            "Format déverrouillé"
        });
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Target {
    Folder,
    Below,
    Pattern,
    Content,
    All,
}
pub struct Editor {
    p: usize,
    format: FolderFormat,
    target: Target,
    pattern: String,
    class: Class,
}
impl Editor {
    pub fn new(p: usize, pane: &Pane) -> Self {
        Self {
            p,
            format: FolderFormat::of(pane),
            target: Target::Folder,
            pattern: format!("{}*", name(&pane.tab().path)),
            class: Class::Images,
        }
    }
    fn reach(&self, path: &Path) -> Option<Reach> {
        match self.target {
            Target::Folder => None,
            Target::Below => Some(Reach::Below(path.to_owned())),
            Target::Pattern => Some(Reach::Pattern(self.pattern.trim().to_owned())),
            Target::Content => Some(Reach::Content(self.class)),
            Target::All => Some(Reach::All),
        }
    }
    pub fn ui(&mut self, ui: &mut Ui, app: &mut Calypso) -> bool {
        let p = self.p;
        let path = app.panes[p].tab().path.clone();
        ui.set_width(620.);
        ui.heading(t("Format de dossier"));
        ui.add(Label::new(path.display().to_string()).truncate());
        ui.weak(format!("Format actif : {}", app.panes[p].origin));
        ui.separator();
        ScrollArea::vertical().max_height(430.).show(ui, |ui| {
            ui.columns(2, |cols| {
                self.columns(&mut cols[0]);
                self.display(&mut cols[1]);
            });
            ui.separator();
            self.scope(ui, app, &path);
        });
        ui.separator();
        let mut close = false;
        ui.horizontal(|ui| {
            if ui
                .button(t("Appliquer sans enregistrer"))
                .on_hover_text(t("Jusqu’au prochain dossier"))
                .clicked()
            {
                self.format.give(&mut app.panes[p]);
                app.panes[p].tab_mut().sort_rows();
                close = true;
            }
            let bad = self.target == Target::Pattern
                && (self.pattern.trim().is_empty()
                    || glob::Pattern::new(self.pattern.trim()).is_err());
            if ui
                .add_enabled(!bad, Button::new(t("Enregistrer")))
                .on_disabled_hover_text(t("Motif incorrect"))
                .clicked()
            {
                app.save_format(p, self.reach(&path), self.format.clone());
                app.notify("Format enregistré");
                close = true;
            }
            close |= ui.button(t("Annuler")).clicked();
        });
        close
    }
    fn columns(&mut self, ui: &mut Ui) {
        ui.strong(t("Colonnes"));
        let list = &mut self.format.columns;
        let mut shift = None;
        for (i, s) in list.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.add_enabled_ui(i > 0, |ui| {
                    if ui.small_button("⬆").clicked() {
                        shift = Some((i, i - 1));
                    }
                });
                ui.add_enabled_ui(i + 1 < list.len(), |ui| {
                    if ui.small_button("⬇").clicked() {
                        shift = Some((i, i + 2));
                    }
                });
                ui.label(s.col.label());
            });
        }
        if let Some((from, to)) = shift {
            columns::shift(list, from, to);
        }
        ui.menu_button(t("Choisir les colonnes…"), |ui| {
            ScrollArea::vertical().max_height(320.).show(ui, |ui| {
                for col in columns::ALL {
                    let mut on = list.iter().any(|s| s.col == col);
                    let fixed = col == Column::Name;
                    if ui
                        .add_enabled(!fixed, Checkbox::new(&mut on, col.label()))
                        .clicked()
                    {
                        columns::toggle(list, col);
                    }
                }
            });
        });
    }
    fn display(&mut self, ui: &mut Ui) {
        let f = &mut self.format;
        egui::Grid::new("format").num_columns(2).show(ui, |ui| {
            ui.label(t("Vue"));
            ComboBox::from_id_salt("format-vue")
                .width(180.)
                .selected_text(f.view.label())
                .show_ui(ui, |ui| {
                    for (view, label) in View::ALL {
                        ui.selectable_value(&mut f.view, view, t(label));
                    }
                });
            ui.end_row();
            ui.label(t("Miniatures"));
            ui.add(Slider::new(&mut f.side, thumbnails::MIN..=thumbnails::MAX).suffix(" px"));
            ui.end_row();
            ui.label(t("Trier par"));
            sort_box(ui, "format-tri", &mut f.sort, true);
            ui.end_row();
            ui.label("");
            ui.checkbox(&mut f.reverse, t("Ordre décroissant"));
            ui.end_row();
            ui.label(t("Puis par"));
            ui.horizontal(|ui| {
                let mut on = f.then.is_some();
                if ui.checkbox(&mut on, "").changed() {
                    f.then = on.then_some((Column::Name, false));
                }
                if let Some((col, reverse)) = &mut f.then {
                    sort_box(ui, "format-puis", col, false);
                    ui.checkbox(reverse, t("Déc."));
                }
            });
            ui.end_row();
            ui.label(t("Regrouper"));
            ComboBox::from_id_salt("format-groupe")
                .width(180.)
                .selected_text(f.grouping.label())
                .show_ui(ui, |ui| {
                    for (by, label) in GroupBy::choices() {
                        ui.selectable_value(&mut f.grouping, by, t(label));
                    }
                });
            ui.end_row();
            ui.label("");
            ui.checkbox(&mut f.group_reverse, t("Groupes en ordre inverse"));
            ui.end_row();
        });
        ui.checkbox(&mut f.checks, t("Cases à cocher"));
        ui.menu_button(
            if f.sieve.active() {
                format!("Filtre : {}", f.sieve.label())
            } else {
                "Filtre : tout afficher".into()
            },
            |ui| {
                for (class, label, ..) in CLASSES {
                    let mut on = f.sieve.classes.contains(&class);
                    if ui.checkbox(&mut on, t(label)).changed() {
                        Sieve::flip(&mut f.sieve.classes, class);
                    }
                }
                ui.separator();
                ui.checkbox(&mut f.sieve.no_folders, t("Masquer les dossiers"));
            },
        );
    }
    fn scope(&mut self, ui: &mut Ui, app: &mut Calypso, path: &Path) {
        ui.strong(t("Enregistrer pour"));
        ui.horizontal_wrapped(|ui| {
            for (target, label) in [
                (Target::Folder, "Ce dossier"),
                (Target::Below, "Ce dossier et ses sous-dossiers"),
                (Target::Pattern, "Un motif"),
                (Target::Content, "Un type de contenu"),
                (Target::All, "Tous les dossiers"),
            ] {
                ui.radio_value(&mut self.target, target, t(label));
            }
        });
        match self.target {
            Target::Pattern => {
                ui.horizontal(|ui| {
                    ui.add(TextEdit::singleline(&mut self.pattern).desired_width(260.));
                    ui.weak(t("Exemples : Photos*  ou  /mnt/*/films"));
                });
            }
            Target::Content => {
                ui.horizontal(|ui| {
                    ComboBox::from_id_salt("format-contenu")
                        .selected_text(class_name(self.class))
                        .show_ui(ui, |ui| {
                            for (class, label, ..) in CLASSES {
                                ui.selectable_value(&mut self.class, class, t(label));
                            }
                        });
                    ui.weak(t("quand 60 % des fichiers sont de ce type"));
                });
            }
            _ => {}
        }
        ui.add_space(4.);
        let count = app.settings.formats.len() + app.settings.format_rules.len();
        let mut changed = false;
        ui.collapsing(format!("Formats enregistrés ({count})"), |ui| {
            let (rules, formats) = (&mut app.settings.format_rules, &mut app.settings.formats);
            let mut gone = None;
            for (i, rule) in rules.iter().enumerate() {
                ui.horizontal(|ui| {
                    if ui.small_button(t("Supprimer")).clicked() {
                        gone = Some(i);
                    }
                    if ui
                        .link(rule.reach.label())
                        .on_hover_text(t("Reprendre ce format ci-dessus"))
                        .clicked()
                    {
                        self.format = rule.format.clone();
                        self.format.columns = columns::valid(&rule.format.columns, 0);
                    }
                });
            }
            if let Some(i) = gone {
                rules.remove(i);
                changed = true;
            }
            let mut gone = None;
            for (folder, format) in formats.iter() {
                ui.horizontal(|ui| {
                    if ui.small_button(t("Supprimer")).clicked() {
                        gone = Some(folder.clone());
                    }
                    if ui.link(folder.display().to_string()).clicked() {
                        self.format = format.clone();
                        self.format.columns = columns::valid(&format.columns, format.disabled);
                    }
                });
            }
            if let Some(folder) = gone {
                formats.remove(&folder);
                changed |= folder == path;
                app.dirty = true;
            }
        });
        if changed {
            app.dirty = true;
            app.reapply(self.p);
        }
    }
}
fn sort_box(ui: &mut Ui, id: &str, col: &mut Column, manual: bool) {
    ComboBox::from_id_salt(id)
        .width(150.)
        .selected_text(col.label())
        .show_ui(ui, |ui| {
            for k in columns::ALL
                .into_iter()
                .chain(manual.then_some(Column::Manual))
            {
                ui.selectable_value(col, k, k.label());
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rule(reach: Reach, side: u16) -> Rule {
        let text = r#"{"view":"List","side":96,"sort":"Name","reverse":false,"checks":false}"#;
        let mut format: FolderFormat = serde_json::from_str(text).unwrap();
        format.side = side;
        Rule { reach, format }
    }
    #[test]
    fn the_most_precise_rule_wins() {
        let rules = [
            rule(Reach::All, 1),
            rule(Reach::Content(Class::Images), 2),
            rule(Reach::Pattern("photos*".into()), 3),
            rule(Reach::Below("/a".into()), 4),
            rule(Reach::Below("/a/b".into()), 5),
            rule(Reach::Pattern("/mnt/*/films".into()), 6),
        ];
        let side = |path: &str, tab: Option<&Tab>| {
            best(&rules, Path::new(path), tab).map(|r| r.format.side)
        };
        assert_eq!(side("/a/b/c", None), Some(5));
        assert_eq!(side("/a/bc", None), Some(4));
        assert_eq!(side("/x/Photos 2024", None), Some(3));
        assert_eq!(side("/mnt/disque/films", None), Some(6));
        assert_eq!(side("/x", None), Some(1));
        let mut tab = Tab::new("/x".into());
        for n in ["a.jpg", "b.png", "c.txt"] {
            tab.list.rows.push(Entry::read(format!("/x/{n}").into()));
        }
        assert_eq!(side("/x", Some(&tab)), Some(2));
        tab.list.rows.push(Entry::read("/x/d.txt".into()));
        assert_eq!(side("/x", Some(&tab)), Some(1));
        assert!(best(&rules[1..4], Path::new("/x"), None).is_none());
        let text = serde_json::to_string(&rules.to_vec()).unwrap();
        assert_eq!(serde_json::from_str::<Vec<Rule>>(&text).unwrap(), rules);
    }
}
