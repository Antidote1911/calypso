//! Types de fichiers : groupes par extension, type MIME ou famille, avec leurs
//! propres clics, menu, dépôt, bulle et texte des mosaïques.
use super::*;
use lang::t;
use sieve::{CLASSES, Class};
use widgets::Icon;

pub const CLICKS: [&str; 4] = [
    "Double-clic ou Entrée",
    "Ctrl + double-clic",
    "Maj + double-clic",
    "Bouton central",
];
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Kind {
    pub name: String,
    /// Famille connue de Calypso, en plus des extensions.
    pub class: Option<Class>,
    /// Séparées par des points-virgules, sans point : `jpg;png`.
    pub extensions: String,
    /// `image/*;application/pdf`.
    pub mimes: String,
    /// Voir `CLICKS`. Vide : réglage général.
    pub clicks: [String; 4],
    /// Lignes ajoutées au menu du clic droit.
    pub menu: Vec<String>,
    /// Lancé avec les fichiers posés sur un fichier de ce type.
    pub drop: String,
    /// Champs propres, sinon ceux des préférences.
    pub tip: Vec<Column>,
    pub tile: Vec<Column>,
}
pub fn standard() -> Vec<Kind> {
    CLASSES
        .iter()
        .map(|(class, label, ..)| Kind {
            name: (*label).into(),
            class: Some(*class),
            ..Default::default()
        })
        .collect()
}
impl Kind {
    fn matches(&self, extension: &str, mime: &str, e: &Entry) -> bool {
        let listed = |list: &str, test: &dyn Fn(&str) -> bool| {
            list.split([';', ',', ' '])
                .map(|t| t.trim().trim_start_matches(['*', '.']))
                .any(|t| !t.is_empty() && test(t))
        };
        listed(&self.extensions, &|t| t.eq_ignore_ascii_case(extension))
            || self.mimes.split([';', ',', ' ']).any(|m| {
                let m = m.trim();
                m.strip_suffix('*')
                    .map_or(!m.is_empty() && m == mime, |start| {
                        !start.is_empty() && mime.starts_with(start)
                    })
            })
            || self.class.is_some_and(|c| c.holds(e, mime))
    }
    /// Rien n'est réglé : inutile de chercher plus loin.
    fn idle(&self) -> bool {
        self.clicks.iter().all(String::is_empty)
            && self.menu.is_empty()
            && self.drop.is_empty()
            && self.tip.is_empty()
            && self.tile.is_empty()
    }
}
/// Premier type qui convient. Les groupes personnels passent avant les familles.
pub fn find<'a>(list: &'a [Kind], e: &Entry) -> Option<&'a Kind> {
    if e.dir || list.iter().all(Kind::idle) {
        return None;
    }
    let extension = sieve::extension(e);
    let types = mime::shared();
    let mime = types.of(&e.name, &e.key).unwrap_or_default();
    let fits = |k: &&Kind| k.matches(&extension, mime, e);
    let own = list.iter().filter(|k| k.class.is_none()).find(fits);
    own.or_else(|| list.iter().filter(|k| k.class.is_some()).find(fits))
}
/// Commande, script « @nom », application « app:chemin » ou étapes d'un script.
pub fn action(text: &str) -> Option<Action> {
    let text = text.trim();
    if text.is_empty() {
        None
    } else if let Some(name) = text.strip_prefix('@') {
        Some(Action::Execute(name.into()))
    } else if let Some(path) = text.strip_prefix("app:") {
        Some(Action::OpenApp(path.into()))
    } else {
        Some(
            commands::find(text)
                .map_or_else(|| Action::RunSteps(text.to_owned()), |c| c.action.clone()),
        )
    }
}
fn title(text: &str) -> String {
    if text.is_empty() {
        "Réglage général".into()
    } else if let Some(path) = text.strip_prefix("app:") {
        let stem = Path::new(path).file_stem().unwrap_or_default();
        format!("Application · {}", stem.to_string_lossy())
    } else if let Some(name) = text.strip_prefix('@') {
        format!("Script · {name}")
    } else {
        commands::find(text).map_or_else(|| text.to_owned(), |c| c.label.into())
    }
}
/// Lignes ajoutées au menu du clic droit.
pub fn rows(ui: &mut Ui, kind: &Kind) -> Option<Action> {
    let mut out = None;
    if !kind.menu.is_empty() {
        ui.separator();
    }
    for text in &kind.menu {
        let pic = if commands::find(text).is_some() {
            menus::Pic::command(text)
        } else {
            menus::Pic::Drawn(Icon::Play)
        };
        if menus::line(ui, &pic, title(text), |b| b).clicked() {
            out = action(text);
            ui.close();
        }
    }
    out
}

#[derive(Default)]
pub struct Editor {
    at: usize,
    search: String,
    apps: Vec<launchers::DesktopApp>,
    steps: String,
}
impl Editor {
    pub fn new() -> Self {
        let mut apps = launchers::applications();
        apps.sort_by_key(|a| a.name.to_lowercase());
        Self {
            apps,
            ..Default::default()
        }
    }
    /// Liste des commandes, scripts et applications.
    fn choose(
        &mut self,
        ui: &mut Ui,
        id: impl std::hash::Hash + std::fmt::Debug,
        shown: &str,
        scripts: &BTreeMap<String, String>,
        none: bool,
    ) -> Option<String> {
        let mut out = None;
        ComboBox::from_id_salt(id)
            .width(250.)
            .height(330.)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .selected_text(shown)
            .show_ui(ui, |ui| {
                ui.add(TextEdit::singleline(&mut self.search).hint_text(t("Rechercher")));
                let wanted = clause::plain(&self.search);
                let hit = |l: &str| wanted.is_empty() || clause::plain(l).contains(&wanted);
                if none && ui.button(t("Réglage général")).clicked() {
                    out = Some(String::new());
                }
                for name in scripts.keys().filter(|n| hit(n)) {
                    if ui.button(format!("Script · {name}")).clicked() {
                        out = Some(format!("@{name}"));
                    }
                }
                for c in commands::list().iter().filter(|c| hit(c.label)) {
                    if ui.button(t(c.label)).clicked() {
                        out = Some(c.id.into());
                    }
                }
                for a in self.apps.iter().filter(|a| hit(&a.name)) {
                    if ui.button(format!("Application · {}", a.name)).clicked() {
                        out = Some(format!("app:{}", a.path.display()));
                    }
                }
                ui.separator();
                ui.add(TextEdit::singleline(&mut self.steps).hint_text(t("Copier VERS=/tmp")));
                let line = self.steps.trim();
                if ui
                    .add_enabled(!line.is_empty(), Button::new(t("Utiliser cette ligne")))
                    .clicked()
                {
                    out = Some(std::mem::take(&mut self.steps));
                }
                if out.is_some() {
                    self.search.clear();
                    ui.close();
                }
            });
        out
    }
    pub fn ui(&mut self, ui: &mut Ui, app: &mut Calypso) -> bool {
        ui.set_width(700.);
        ui.heading(t("Types de fichiers"));
        let scripts = app.settings.personal.scripts.clone();
        let mut list = std::mem::take(&mut app.settings.kinds);
        let before = list.clone();
        self.at = self.at.min(list.len().saturating_sub(1));
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(170.);
                for (i, k) in list.iter().enumerate() {
                    let mark = if k.idle() { "" } else { "  •" };
                    ui.selectable_value(&mut self.at, i, format!("{}{mark}", k.name));
                }
                if ui.button(t("Nouveau type")).clicked() {
                    self.at = list.len();
                    list.push(Kind {
                        name: "Nouveau type".into(),
                        ..Default::default()
                    });
                }
                if ui.button(t("Types d’origine")).clicked() {
                    list.retain(|k| k.class.is_none());
                    list.splice(0..0, standard());
                }
            });
            // Un trait vertical prendrait toute la hauteur de l'écran.
            ui.add_space(14.);
            ui.vertical(|ui| {
                let Some(k) = list.get_mut(self.at) else {
                    return;
                };
                let mut gone = false;
                Grid::new("type")
                    .num_columns(2)
                    .spacing([10., 6.])
                    .show(ui, |ui| {
                        ui.label(t("Nom"));
                        ui.horizontal(|ui| {
                            ui.add(TextEdit::singleline(&mut k.name).desired_width(200.));
                            gone = k.class.is_none() && ui.button(t("Supprimer")).clicked();
                        });
                        ui.end_row();
                        ui.label(if k.class.is_some() {
                            t("Extensions en plus")
                        } else {
                            t("Extensions")
                        });
                        ui.add(
                            TextEdit::singleline(&mut k.extensions).hint_text(t("jpg;png;webp")),
                        );
                        ui.end_row();
                        ui.label(t("Types MIME"));
                        ui.add(
                            TextEdit::singleline(&mut k.mimes)
                                .hint_text(t("image/*;application/pdf")),
                        );
                        ui.end_row();
                        for (i, label) in CLICKS.iter().enumerate() {
                            ui.label(t(label));
                            let shown = title(&k.clicks[i]);
                            if let Some(v) = self.choose(ui, ("clic", i), &shown, &scripts, true) {
                                k.clicks[i] = v;
                            }
                            ui.end_row();
                        }
                        ui.label(t("Fichiers posés dessus"));
                        let shown = if k.drop.is_empty() {
                            "Rien de particulier".into()
                        } else {
                            title(&k.drop)
                        };
                        if let Some(v) = self.choose(ui, "dépôt", &shown, &scripts, true) {
                            k.drop = v;
                        }
                        ui.end_row();
                        ui.label(t("Menu du clic droit"));
                        ui.vertical(|ui| {
                            let mut drop = None;
                            for (i, text) in k.menu.iter().enumerate() {
                                ui.horizontal(|ui| {
                                    ui.label(title(text));
                                    if ui.small_button(t("Retirer")).clicked() {
                                        drop = Some(i);
                                    }
                                });
                            }
                            if let Some(i) = drop {
                                k.menu.remove(i);
                            }
                            if let Some(v) = self.choose(ui, "menu", "Ajouter…", &scripts, false)
                            {
                                k.menu.push(v);
                            }
                        });
                        ui.end_row();
                        for (label, fields, slow) in [
                            ("Bulle", &mut k.tip, true),
                            ("Mosaïque", &mut k.tile, false),
                        ] {
                            ui.label(t(label));
                            let shown: Vec<_> = fields.iter().map(|c| c.label()).collect();
                            let shown = if shown.is_empty() {
                                "Réglage général".into()
                            } else {
                                shown.join(", ")
                            };
                            ui.menu_button(shown, |ui| {
                                ScrollArea::vertical().max_height(280.).show(ui, |ui| {
                                    for c in columns::ALL {
                                        if c == Column::Name || !slow && c.need().is_some() {
                                            continue;
                                        }
                                        let mut on = fields.contains(&c);
                                        if ui.checkbox(&mut on, c.label()).changed() {
                                            fields.retain(|x| *x != c);
                                            if on {
                                                fields.push(c);
                                            }
                                        }
                                    }
                                });
                            });
                            ui.end_row();
                        }
                    });
                if gone {
                    list.remove(self.at);
                }
            });
        });
        app.dirty |= list != before;
        app.settings.kinds = list;
        ui.weak(t("Vos types passent avant les familles d’origine."));
        ui.button(t("Fermer")).clicked()
    }
}
impl Calypso {
    /// Action réglée pour le premier fichier choisi.
    pub fn kind_click(&self, p: usize, click: usize) -> Option<Action> {
        let e = self.panes[p].tab().first()?;
        action(&find(&self.settings.kinds, e)?.clicks[click])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn own_types_win_and_actions_are_read() {
        let mut list = standard();
        let e = |n: &str| Entry::read(n.into());
        // Rien de réglé : aucune recherche.
        assert!(find(&list, &e("/x/a.png")).is_none());
        list[0].clicks[0] = "copy".into();
        assert_eq!(find(&list, &e("/x/a.png")).unwrap().name, "Images");
        list.push(Kind {
            name: "Plans".into(),
            extensions: ".dwg; *.PNG".into(),
            mimes: "text/x-c*".into(),
            ..Default::default()
        });
        assert_eq!(find(&list, &e("/x/a.png")).unwrap().name, "Plans");
        assert_eq!(find(&list, &e("/x/a.jpg")).unwrap().name, "Images");
        assert!(find(&list, &e("/x/a.zzz")).is_none());
        assert!(action("").is_none());
        assert!(action("copy") == Some(commands::find("copy").unwrap().action.clone()));
        assert!(action("@trier") == Some(Action::Execute("trier".into())));
        assert!(matches!(
            action("Copier VERS=/tmp"),
            Some(Action::RunSteps(_))
        ));
    }
}
