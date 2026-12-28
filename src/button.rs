//! Éditeur d'un bouton ou d'un menu, et choix de son icône.
use super::*;
use bars::{Image, Item, Kind, Run, Setup, Show, When};
use lang::t;
use launchers::{Argument, DesktopApp};

const CELL: f32 = 46.;

pub struct Editor {
    /// Emplacement de l'élément modifié.
    pub path: Vec<usize>,
    pub item: Item,
    capture: bool,
    note: String,
    icons: Option<Picker>,
    /// Applications installées, lues à la première demande.
    apps: Option<Vec<DesktopApp>>,
    seek: String,
    /// Fonction affichée : clic gauche, droit ou central.
    which: usize,
    /// Texte de la commande, pour garder une saisie incomplète.
    pub test: Option<Action>,
}
pub struct Picker {
    /// Le champ de recherche attend le curseur.
    fresh: bool,
    names: Option<Vec<(String, String)>>,
    seek: String,
    group: String,
}

pub fn show_name(show: Show) -> &'static str {
    match show {
        Show::Auto => "Automatique",
        Show::Both => "Icône et texte",
        Show::Icon => "Icône seule",
        Show::Text => "Texte seul",
    }
}
fn when_name(when: When) -> &'static str {
    match when {
        When::Always => "Toujours",
        When::Selection => "Quelque chose est sélectionné",
        When::Single => "Un seul élément sélectionné",
        When::Folder => "Un dossier sélectionné",
        When::File => "Des fichiers sélectionnés",
        When::Image => "Des images sélectionnées",
        When::Archive => "Des archives sélectionnées",
        When::Results => "Résultats ou vue à plat",
    }
}
fn color(ui: &mut Ui, label: &str, value: &mut Option<[u8; 3]>) {
    let mut on = value.is_some();
    if ui.checkbox(&mut on, t(label)).changed() {
        *value = on.then_some([70, 130, 200]);
    }
    if let Some(rgb) = value {
        ui.color_edit_button_srgb(rgb);
    }
}
/// Première frappe de cette image.
impl Picker {
    pub fn new() -> Self {
        themes::request_names();
        Self {
            fresh: true,
            names: None,
            seek: String::new(),
            group: String::new(),
        }
    }
    /// Renvoie l'icône choisie, ou une chaîne vide pour refermer.
    pub fn ui(&mut self, ui: &mut Ui) -> Option<String> {
        let mut chosen = None;
        if self.names.is_none() {
            self.names = themes::take_names();
        }
        ui.horizontal(|ui| {
            let field = ui.add(
                TextEdit::singleline(&mut self.seek)
                    .hint_text(t("Chercher une icône, ou coller le chemin d’une image"))
                    .desired_width(330.),
            );
            if std::mem::take(&mut self.fresh) {
                field.request_focus();
            }
            let all = "Toutes les catégories";
            ComboBox::from_id_salt("catégorie-icône")
                .selected_text(if self.group.is_empty() {
                    all
                } else {
                    &self.group
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.group, String::new(), all);
                    let kinds: BTreeSet<_> = self
                        .names
                        .iter()
                        .flatten()
                        .map(|(_, k)| k.clone())
                        .collect();
                    for kind in kinds {
                        ui.selectable_value(&mut self.group, kind.clone(), kind);
                    }
                });
            if ui.button(t("Fermer")).clicked() {
                chosen = Some(String::new());
            }
        });
        let typed = self.seek.trim();
        if typed.starts_with('/') {
            let path = Path::new(typed);
            if is_image(path) && path.is_file() {
                let (_, r) = ui.allocate_space(vec2(CELL, CELL));
                launchers::paint(ui, r.center(), typed, "", 32.);
                if ui.button(t("Utiliser cette image")).clicked() {
                    chosen = Some(typed.to_owned());
                }
            } else {
                ui.weak(t("Indiquez une image existante."));
            }
            return chosen;
        }
        let Some(names) = &self.names else {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(t("Lecture du thème…"));
            });
            ui.request_repaint_after(Duration::from_millis(80));
            return chosen;
        };
        let needle = typed.to_lowercase();
        let shown: Vec<_> = names
            .iter()
            .filter(|(n, k)| {
                (self.group.is_empty() || *k == self.group) && n.to_lowercase().contains(&needle)
            })
            .collect();
        ui.weak(format!("{} icône(s)", shown.len()));
        let across = (ui.available_width() / CELL).floor().max(1.) as usize;
        ScrollArea::vertical()
            .id_salt("grille-icônes")
            .max_height(230.)
            .min_scrolled_height(230.)
            .auto_shrink(false)
            .show_rows(ui, CELL, shown.len().div_ceil(across), |ui, range| {
                for row in range {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::ZERO;
                        for (name, _) in shown.iter().skip(row * across).take(across) {
                            let (r, response) =
                                ui.allocate_exact_size(Vec2::splat(CELL), Sense::click());
                            if response.hovered() {
                                let fill = ui.visuals().widgets.hovered.bg_fill;
                                ui.painter().rect_filled(r.shrink(1.), 3., fill);
                            }
                            launchers::paint(ui, r.center(), name, "", 32.);
                            if response.on_hover_text(t(name)).clicked() {
                                chosen = Some(name.clone());
                            }
                        }
                    });
                }
            });
        chosen
    }
}

impl Editor {
    pub fn new(path: Vec<usize>, item: Item) -> Self {
        Self {
            path,
            item,
            capture: false,
            note: String::new(),
            icons: None,
            apps: None,
            seek: String::new(),
            which: 0,
            test: None,
        }
    }
    /// Retour arrière et Échap appartiennent à la capture d'un raccourci.
    pub fn busy(&self) -> bool {
        self.capture
    }
    /// Échap referme d'abord le choix d'icône.
    pub fn step_back(&mut self) -> bool {
        self.icons.take().is_some()
    }
    /// Vrai pour **OK**, faux pour **Annuler**.
    pub fn ui(
        &mut self,
        ui: &mut Ui,
        setup: &Setup,
        shortcuts: &BTreeMap<String, String>,
        scripts: &[String],
    ) -> Option<bool> {
        let mut end = None;
        ui.set_width(560.);
        if let Some(picker) = &mut self.icons {
            if let Some(name) = picker.ui(ui) {
                if !name.is_empty() {
                    self.item.icon = Image::Named(name);
                }
                self.icons = None;
            }
            return None;
        }
        let field = self.item.kind.field();
        Grid::new("bouton")
            .num_columns(2)
            .spacing([12., 7.])
            .show(ui, |ui| {
                if !field {
                    ui.label(t("Nom"));
                    let known = self.item.known().map(|c| c.label).unwrap_or_default();
                    ui.add(
                        TextEdit::singleline(&mut self.item.label)
                            .hint_text(known)
                            .desired_width(390.),
                    );
                    ui.end_row();
                    ui.label(t("Bulle d’aide"));
                    ui.add(TextEdit::singleline(&mut self.item.hint).desired_width(390.));
                    ui.end_row();
                    ui.label(t("Icône"));
                    ui.horizontal(|ui| {
                        let (_, r) = ui.allocate_space(Vec2::splat(28.));
                        let look = barview::Look {
                            side: 24.,
                            show: Show::Both,
                        };
                        if let Some(image) = barview::picture(&self.item, look) {
                            barview::paint(ui, r.center(), &image, &self.item.title(), 24.);
                        }
                        if ui.button(t("Choisir…")).clicked() {
                            self.icons = Some(Picker::new());
                        }
                        ui.selectable_value(&mut self.item.icon, Image::Auto, t("Automatique"));
                        ui.selectable_value(&mut self.item.icon, Image::None, t("Aucune"));
                    });
                    ui.end_row();
                    ui.label(t("Affichage"));
                    ui.horizontal(|ui| {
                        ComboBox::from_id_salt("affichage")
                            .selected_text(show_name(self.item.show))
                            .show_ui(ui, |ui| {
                                for show in [Show::Auto, Show::Both, Show::Icon, Show::Text] {
                                    ui.selectable_value(&mut self.item.show, show, show_name(show));
                                }
                            });
                        color(ui, "Texte", &mut self.item.color);
                        color(ui, "Fond", &mut self.item.background);
                    });
                    ui.end_row();
                } else {
                    ui.label(t("Largeur"));
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::DragValue::new(&mut self.item.width)
                                .range(0..=1200)
                                .custom_formatter(|v, _| match v as u16 {
                                    0 => "Automatique".into(),
                                    w => format!("{w} px"),
                                }),
                        );
                        ui.checkbox(&mut self.item.stretch, t("Prendre la place libre"));
                    });
                    ui.end_row();
                }
                if self.item.kind == Kind::Button || self.item.kind == Kind::MenuButton {
                    ui.label(t("Raccourcis"));
                    self.keys(ui, setup, shortcuts);
                    ui.end_row();
                }
                ui.label(t("Disponible"));
                ui.horizontal(|ui| {
                    ComboBox::from_id_salt("disponible")
                        .width(220.)
                        .selected_text(when_name(self.item.when))
                        .show_ui(ui, |ui| {
                            for when in [
                                When::Always,
                                When::Selection,
                                When::Single,
                                When::Folder,
                                When::File,
                                When::Image,
                                When::Archive,
                                When::Results,
                            ] {
                                ui.selectable_value(&mut self.item.when, when, when_name(when));
                            }
                        });
                    ui.checkbox(&mut self.item.hide, t("Masquer sinon"));
                });
                ui.end_row();
                ui.label(t("Seulement pour"));
                ui.horizontal(|ui| {
                    ui.add(
                        TextEdit::singleline(&mut self.item.types)
                            .hint_text(t("Fichiers : *.(mp3|flac)"))
                            .desired_width(185.),
                    );
                    ui.add(
                        TextEdit::singleline(&mut self.item.folders)
                            .hint_text(t("Dossiers : */Images*"))
                            .desired_width(185.),
                    );
                });
                ui.end_row();
            });
        if matches!(self.item.kind, Kind::Button | Kind::MenuButton) {
            ui.separator();
            ui.horizontal(|ui| {
                ui.label(t("Fonction"));
                for (i, name) in ["Clic gauche", "Clic droit", "Clic central"]
                    .into_iter()
                    .enumerate()
                {
                    ui.selectable_value(&mut self.which, i, t(name));
                }
            });
            self.function(ui, scripts);
        }
        ui.separator();
        ui.horizontal(|ui| {
            let run = [&self.item.run, &self.item.right, &self.item.middle][self.which];
            let action = self.item.act(run);
            if ui
                .add_enabled(action.is_some(), Button::new(t("Tester")))
                .on_hover_text(t("Exécute la fonction dans le volet actif"))
                .clicked()
            {
                self.test = action;
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button(t("Annuler")).clicked() {
                    end = Some(false);
                }
                if ui.button(t("     OK     ")).clicked() {
                    end = Some(true);
                }
            });
        });
        end
    }
    fn keys(&mut self, ui: &mut Ui, setup: &Setup, shortcuts: &BTreeMap<String, String>) {
        ui.horizontal_wrapped(|ui| {
            let mut gone = None;
            for (i, key) in self.item.keys.iter().enumerate() {
                let label = format!("{}  ×", commands::pretty(key));
                if ui.button(label).on_hover_text(t("Retirer")).clicked() {
                    gone = Some(i);
                }
            }
            if let Some(i) = gone {
                self.item.keys.remove(i);
            }
            if self.capture {
                ui.strong(t("Tapez la combinaison (Échap pour renoncer)"));
                if let Some((key, mods)) = keys::pressed(ui) {
                    ui.input_mut(|i| i.events.clear());
                    self.capture = false;
                    self.note.clear();
                    let chord = commands::chord(key, mods);
                    if key != Key::Escape && !self.item.keys.contains(&chord) {
                        match keys::owner(&chord, shortcuts) {
                            Some(name) => {
                                self.note = format!(
                                    "{} est déjà pris par « {name} »",
                                    commands::pretty(&chord)
                                );
                            }
                            None => {
                                if let Some(name) = setup.key_owner(&chord, &self.path) {
                                    self.note = format!("Aussi utilisé par « {name} »");
                                }
                                self.item.keys.push(chord);
                            }
                        }
                    }
                }
            } else if ui.button(t("Ajouter…")).clicked() {
                self.capture = true;
                self.note.clear();
            }
            if !self.note.is_empty() {
                ui.colored_label(widgets::RED, &self.note);
            }
        });
    }
    fn function(&mut self, ui: &mut Ui, scripts: &[String]) {
        let run = match self.which {
            0 => &mut self.item.run,
            1 => &mut self.item.right,
            _ => &mut self.item.middle,
        };
        const KINDS: [&str; 6] = [
            "Aucune",
            "Commande de Calypso",
            "Script enregistré",
            "Suite d’instructions",
            "Dossier",
            "Programme",
        ];
        let now = match run {
            Run::Nothing => 0,
            Run::Command(_) => 1,
            Run::Script(_) => 2,
            Run::Steps(_) => 3,
            Run::Folder(_) => 4,
            Run::Program { .. } => 5,
        };
        let mut next = now;
        ui.horizontal(|ui| {
            ComboBox::from_id_salt(("fonction", self.which))
                .width(190.)
                .selected_text(KINDS[now])
                .show_ui(ui, |ui| {
                    for (i, name) in KINDS.into_iter().enumerate() {
                        ui.selectable_value(&mut next, i, t(name));
                    }
                });
            if next != now {
                self.seek.clear();
                *run = match next {
                    1 => Run::Command("copy".into()),
                    2 => Run::Script(scripts.first().cloned().unwrap_or_default()),
                    3 => Run::Steps(String::new()),
                    4 => Run::Folder(PathBuf::from("/")),
                    5 => Run::Program {
                        command: String::new(),
                        desktop: None,
                        argument: Argument::Selection,
                    },
                    _ => Run::Nothing,
                };
            }
            match run {
                Run::Command(id) => {
                    ui.label(commands::find(id).map_or(id.as_str(), |c| c.label));
                }
                Run::Script(name) => {
                    ComboBox::from_id_salt("script")
                        .width(220.)
                        .selected_text(name.as_str())
                        .show_ui(ui, |ui| {
                            for s in scripts {
                                ui.selectable_value(name, s.clone(), s);
                            }
                        });
                    if scripts.is_empty() {
                        ui.weak(t("Aucun script. Créez-en un avec Ctrl+F10."));
                    }
                }
                Run::Folder(path) => {
                    let mut text = path.display().to_string();
                    if ui
                        .add(TextEdit::singleline(&mut text).desired_width(320.))
                        .changed()
                    {
                        *path = text.into();
                    }
                }
                _ => {}
            }
        });
        match run {
            Run::Command(id) => {
                ui.add(TextEdit::singleline(&mut self.seek).hint_text(t("Chercher une commande")));
                let needle = self.seek.to_lowercase();
                ScrollArea::vertical()
                    .id_salt("commandes")
                    .max_height(120.)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        for c in commands::list() {
                            if c.label.to_lowercase().contains(&needle)
                                && ui.selectable_label(id == c.id, t(c.label)).clicked()
                            {
                                *id = c.id.into();
                            }
                        }
                    });
            }
            Run::Steps(text) => {
                ui.add(
                    TextEdit::multiline(text)
                        .code_editor()
                        .desired_rows(5)
                        .desired_width(545.)
                        .hint_text(t("commande Copier\naller ../Images\nexec gimp {selection}")),
                );
                match custom::check(text) {
                    Ok(()) => ui.weak(t("Mêmes instructions que les scripts, une par ligne.")),
                    Err(e) => ui.colored_label(widgets::RED, e),
                };
            }
            Run::Program {
                command,
                desktop,
                argument,
            } => {
                ui.horizontal(|ui| {
                    match desktop {
                        Some(path) => {
                            ui.label(format!("Application : {}", name(path)));
                            if ui.button(t("Saisir une commande")).clicked() {
                                *desktop = None;
                            }
                        }
                        None => {
                            ui.label(t("Commande"));
                            ui.add(TextEdit::singleline(command).desired_width(280.));
                        }
                    }
                    ComboBox::from_id_salt("argument")
                        .width(150.)
                        .selected_text(argument_name(*argument))
                        .show_ui(ui, |ui| {
                            for a in [Argument::None, Argument::Folder, Argument::Selection] {
                                ui.selectable_value(argument, a, argument_name(a));
                            }
                        });
                });
                ui.add(
                    TextEdit::singleline(&mut self.seek).hint_text(t("Chercher une application")),
                );
                let needle = self.seek.to_lowercase();
                let apps = self.apps.get_or_insert_with(launchers::applications);
                ScrollArea::vertical()
                    .id_salt("applications")
                    .max_height(120.)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        for app in apps
                            .iter()
                            .filter(|a| a.name.to_lowercase().contains(&needle))
                        {
                            let on = desktop.as_ref() == Some(&app.path);
                            if ui.selectable_label(on, &app.name).clicked() {
                                *desktop = Some(app.path.clone());
                                if self.which == 0 {
                                    if self.item.label.is_empty() {
                                        self.item.label = app.name.clone();
                                    }
                                    self.item.icon = Image::Named(app.icon.clone());
                                }
                            }
                        }
                    });
            }
            _ => {}
        }
    }
}
fn argument_name(a: Argument) -> &'static str {
    match a {
        Argument::None => "Sans argument",
        Argument::Folder => "Dossier actif",
        Argument::Selection => "Sélection",
    }
}
