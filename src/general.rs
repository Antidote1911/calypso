use super::*;
use lang::t;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct General {
    pub confirm_transfers: bool,
    pub show_queue: bool,
    pub hidden: bool,
    pub tree: bool,
    pub tree_follow: bool,
    /// Sections de l'arborescence, dans l'ordre.
    pub roots: Vec<places::Root>,
    pub preview: bool,
    pub layout: LayoutMode,
    /// Ouvrir une image dans Calypso plutôt que dans l'application du bureau.
    pub viewer: bool,
    pub viewer_full: bool,
    pub remember_formats: bool,
    pub status: Vec<status::Field>,
    pub status_slider: bool,
    pub status_space: bool,
    pub tips: bool,
    pub tip_picture: bool,
    /// Contenu des bulles : dossiers, images, médias, autres.
    pub tip_fields: [Vec<Column>; 4],
    /// Lignes du nom sous une miniature.
    pub thumb_lines: u8,
    pub thumb_fill: bool,
    pub thumb_folders: bool,
    /// Partager `~/.cache/thumbnails`.
    pub thumb_cache: bool,
    /// Miniatures à gauche de la visionneuse, et leur largeur.
    pub strip: bool,
    pub strip_width: u16,
    pub slideshow_seconds: u16,
    pub video_sound: bool,
    pub file_icons: themes::Source,
    pub bar_icons: themes::Source,
    /// `image2` avant `image10`.
    pub natural_sort: bool,
    pub mix_folders: bool,
    pub folders_by_name: bool,
    /// F2 modifie le nom dans la liste.
    pub rename_in_list: bool,
    pub single_click: bool,
    /// Un clic simple ajoute à la sélection ou en retire.
    pub sticky_clicks: bool,
    pub click_zone: Zone,
    /// Commande du bouton central.
    pub middle: String,
    pub drop: operations::Landing,
    pub look: look::Look,
    pub menu_icons: bool,
    pub parallel: bool,
    pub unattended: bool,
    pub verify_copies: bool,
    /// Motifs de noms jamais montrés.
    pub never: String,
    pub share_tags: bool,
    pub zebra: bool,
    pub grid: bool,
    pub size_bars: bool,
    pub near_dates: bool,
    /// Le nom reste visible quand la liste défile de côté.
    pub frozen: bool,
    /// Fond de la visionneuse : thème, noir, blanc, gris, damier.
    pub photo_back: u8,
    /// Boutons retirés de la barre de la visionneuse.
    pub photo_hidden: std::collections::BTreeSet<String>,
    /// Une seule fenêtre : un second lancement ouvre un onglet.
    pub single: bool,
    /// Ctrl+Tab montre la liste des onglets.
    pub tab_list: bool,
    pub tabs_top: bool,
    /// Mio par seconde, 0 sans limite.
    pub speed_limit: u32,
}
/// Partie de la ligne qui répond au clic, en vue Détails.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Zone {
    Name,
    Column,
    #[default]
    Row,
}

impl Default for General {
    fn default() -> Self {
        Self {
            confirm_transfers: false,
            show_queue: true,
            hidden: false,
            tree: true,
            tree_follow: true,
            roots: places::Root::standard(),
            preview: false,
            layout: LayoutMode::Vertical,
            viewer: true,
            viewer_full: false,
            remember_formats: false,
            status: status::standard(),
            status_slider: true,
            status_space: true,
            tips: true,
            tip_picture: true,
            tip_fields: tips::standard(),
            thumb_lines: 2,
            thumb_fill: false,
            thumb_folders: true,
            thumb_cache: true,
            strip: true,
            strip_width: 150,
            slideshow_seconds: 4,
            video_sound: true,
            file_icons: Default::default(),
            bar_icons: Default::default(),
            natural_sort: true,
            mix_folders: false,
            folders_by_name: false,
            rename_in_list: true,
            single_click: false,
            sticky_clicks: false,
            click_zone: Zone::Row,
            middle: "open-tab".into(),
            drop: Default::default(),
            look: Default::default(),
            menu_icons: true,
            parallel: true,
            unattended: false,
            verify_copies: false,
            share_tags: false,
            zebra: false,
            grid: false,
            size_bars: false,
            near_dates: false,
            frozen: false,
            photo_back: 0,
            photo_hidden: Default::default(),
            single: false,
            tab_list: true,
            tabs_top: false,
            never: String::new(),
            speed_limit: 0,
        }
    }
}

impl General {
    pub fn style(&self, view: View, side: u16) -> thumbnails::Style {
        let base = thumbnails::Style {
            side,
            lines: self.thumb_lines.clamp(1, 4),
            fill: self.thumb_fill,
            plain: false,
            folders: self.thumb_folders,
        };
        match view {
            View::Large => thumbnails::Style {
                side: 48,
                plain: true,
                ..base
            },
            View::Rich => thumbnails::Style {
                side: (side / 2).clamp(28, 128),
                ..base
            },
            _ => base,
        }
    }
    pub fn rules(&self) {
        menus::show_icons(self.menu_icons);
        rules::forbid(&self.never);
        rules::set(self.natural_sort, self.mix_folders, self.folders_by_name);
    }
}

fn icon_source(ui: &mut Ui, id: &str, source: &mut themes::Source, list: &[(String, String)]) {
    use themes::Source;
    let title = |id: &str| {
        list.iter()
            .find(|(i, _)| i == id)
            .map_or_else(|| id.to_owned(), |(_, label)| label.clone())
    };
    let system = match themes::active() {
        Some(id) => format!("Thème du système ({})", title(&id)),
        None => "Thème du système".into(),
    };
    let current = match source {
        Source::Calypso => "Calypso".into(),
        Source::System => system.clone(),
        Source::Theme(id) => title(id),
        Source::Stack(_) => "Plusieurs jeux".into(),
    };
    ComboBox::from_id_salt(("icones", id))
        .width(215.)
        .height(300.)
        .selected_text(current)
        .truncate()
        .show_ui(ui, |ui| {
            ui.selectable_value(source, Source::System, system);
            ui.selectable_value(source, Source::Calypso, t("Calypso"));
            if !matches!(source, Source::Stack(_)) && ui.button(t("Plusieurs jeux…")).clicked() {
                let first = match source {
                    Source::Theme(id) => vec![id.clone(), String::new()],
                    _ => vec![String::new()],
                };
                *source = Source::Stack(first);
            }
            ui.separator();
            for (id, label) in list {
                ui.selectable_value(source, Source::Theme(id.clone()), label);
            }
        });
}

/// Ordre des jeux : le premier qui possède une icône la fournit.
fn icon_stack(ui: &mut Ui, label: &str, ids: &mut Vec<String>, list: &[(String, String)]) {
    ui.push_id(("pile", label), |ui| {
        ui.strong(format!("{label} · du premier au dernier"));
        let mut swap = None;
        let mut gone = None;
        let count = ids.len();
        for (i, id) in ids.iter().enumerate() {
            ui.horizontal(|ui| {
                if ui.add_enabled(i > 0, Button::new(t("Monter"))).clicked() {
                    swap = Some(i);
                }
                if ui
                    .add_enabled(count > 1, Button::new(t("Retirer")))
                    .clicked()
                {
                    gone = Some(i);
                }
                let name = list.iter().find(|(n, _)| n == id).map(|n| n.1.as_str());
                ui.label(if id.is_empty() {
                    t("Thème du système")
                } else {
                    name.unwrap_or(id)
                });
            });
        }
        if let Some(i) = swap {
            ids.swap(i, i - 1);
        }
        if let Some(i) = gone {
            ids.remove(i);
        }
        ComboBox::from_id_salt("ajouter")
            .height(300.)
            .selected_text(t("Ajouter un jeu…"))
            .show_ui(ui, |ui| {
                if !ids.iter().any(String::is_empty) && ui.button(t("Thème du système")).clicked()
                {
                    ids.push(String::new());
                }
                for (id, title) in list {
                    if !ids.contains(id) && ui.button(t(title)).clicked() {
                        ids.push(id.clone());
                    }
                }
            });
    });
}

pub struct Editor {
    options: General,
    dark: bool,
    restore: bool,
    dual_tree: bool,
    sizes: [u16; 2],
    views: [View; 2],
    page: usize,
    search: String,
    keys: keys::Editor,
    look: look::Editor,
    backup: backup::Editor,
}
const PAGES: [&str; 12] = [
    "Démarrage et volets",
    "Liste et souris",
    "Couleurs",
    "Texte et densité",
    "Icônes",
    "Transferts",
    "Aperçu et lecture",
    "Raccourcis",
    "Barres et scripts",
    "Sauvegarde",
    "Vie privée",
    "Listes et miniatures",
];
/// Réglages de chaque page, pour la recherche.
const WORDS: [&str; 12] = [
    "restaurer onglets session disposition démarrage fichiers cachés arborescence arbre suivre replier branches sections racines favoris corbeille haut ctrl+tab liste fenêtre unique volet côte superposés vue détails mosaïques miniatures taille",
    "tri nombres mêler dossiers nom renommer f2 clic ouvrir sélection zone cliquable bouton central jamais montrer masquer",
    "thème sombre clair suivre bureau couleur fond texte sélection survol importer exporter copier",
    "police taille texte hauteur lignes échelle densité zoom",
    "icônes thème système calypso fichiers dossiers barres boutons menus",
    "confirmer copie déplacement file attente vérifier glisser déposer transfert",
    "aperçu visionneuse image photo double clic plein écran vidéo son diaporama délai",
    "raccourcis clavier touches commandes conflits suites",
    "barres menus boutons scripts lanceurs personnaliser événements",
    "sauvegarder restaurer exporter réinitialiser copies préférences",
    "effacer historique récents session vie privée",
    "format dossier mémoriser miniatures nom lignes remplir cache alternées quadrillage relatives figées barre état champs durée extension camembert bulle infobulle espace curseur",
];

impl Editor {
    pub fn new(app: &Calypso) -> Self {
        themes::request_list();
        Self {
            page: 0,
            search: String::new(),
            keys: Default::default(),
            look: look::Editor::new(app.dark),
            backup: Default::default(),
            dark: app.dark,
            restore: app.settings.restore,
            dual_tree: app.settings.dual_tree,
            sizes: app.panes.each_ref().map(|p| p.side),
            views: app.panes.each_ref().map(|p| p.view),
            options: General {
                layout: app.mode,
                hidden: app.hidden,
                tree: app.tree,
                preview: app.see_preview,
                ..app.settings.general.clone()
            },
        }
    }

    fn apply(&self, app: &mut Calypso) {
        // La file de transferts modifie ces réglages de son côté.
        let live = &app.settings.general;
        let options = General {
            parallel: live.parallel,
            unattended: live.unattended,
            speed_limit: live.speed_limit,
            ..self.options.clone()
        };
        let before = std::mem::replace(&mut app.settings.general, options).never;
        themes::configure(&self.options.file_icons, &self.options.bar_icons);
        self.options.rules();
        for pane in &mut app.panes {
            for tab in &mut pane.tabs {
                tab.sort_rows();
            }
        }
        if app.settings.general.never != before {
            for p in 0..2 {
                app.read_tab(p, true);
            }
        }
        app.settings.restore = self.restore;
        app.settings.dual_tree = self.dual_tree;
        app.dirty = true;
        app.dark = self.dark;
        if self.options.look.follow {
            look::ask_desktop(&app.ctx);
        }
        app.restyle();
        let active = app.active;
        app.action(active, Action::Layout(self.options.layout));
        for i in 0..2 {
            app.panes[i].side = self.sizes[i];
            if self.views[i] != app.panes[i].view {
                app.action(i, Action::Display(self.views[i]));
            }
        }
        app.active = active;
        app.tree = self.options.tree;
        app.see_preview = self.options.preview;
        if app.hidden != self.options.hidden {
            app.action(active, Action::Hidden);
        }
    }

    pub fn ui(&mut self, ui: &mut Ui, app: &mut Calypso) -> bool {
        let screen = ui.ctx().content_rect();
        ui.set_width((screen.width() - 60.).clamp(520., 790.));
        ui.horizontal(|ui| {
            ui.heading(t("Préférences"));
            ui.add_space(12.);
            let field = ui.add(
                TextEdit::singleline(&mut self.search)
                    .hint_text(t("Rechercher un réglage"))
                    .desired_width(230.),
            );
            if field.changed()
                && let Some(first) = (0..PAGES.len()).find(|&i| self.fits(i))
                && !self.fits(self.page)
            {
                self.page = first;
            }
        });
        ui.separator();
        let height = (screen.height() - 166.).clamp(200., 470.);
        let mut close = false;
        let room = vec2(ui.available_width(), height);
        ui.allocate_ui_with_layout(room, Layout::left_to_right(Align::Min), |ui| {
            ui.set_max_height(height);
            ui.vertical(|ui| {
                ui.set_width(150.);
                for (i, name) in PAGES.iter().enumerate() {
                    let text = if self.fits(i) {
                        RichText::new(t(name))
                    } else {
                        RichText::new(t(name)).weak()
                    };
                    let button = Button::selectable(self.page == i, text);
                    let button = button.min_size(vec2(150., 24.));
                    if ui.add(button).clicked() {
                        self.page = i;
                    }
                }
            });
            ui.separator();
            ui.vertical(|ui| {
                ui.set_height(height);
                ui.strong(t(PAGES[self.page]));
                if self.page == 7 {
                    ui.weak(t("Les raccourcis changent tout de suite, sans Appliquer."));
                    self.keys.ui(ui, app, height - 120.);
                    return;
                }
                ScrollArea::vertical()
                    .id_salt(("page", self.page))
                    .max_height(height - 28.)
                    .auto_shrink(false)
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 6.;
                        close = self.show(ui, app);
                    });
            });
        });
        ui.separator();
        ui.horizontal(|ui| {
            if (self.page < 7 || self.page == 11)
                && ui.button(t("Valeurs d’origine de cette page")).clicked()
            {
                self.reset();
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button(t("Annuler")).clicked() {
                    close = true;
                }
                if ui.button(t("Appliquer")).clicked() {
                    self.apply(app);
                }
                if ui.button(t("OK")).clicked() {
                    self.apply(app);
                    close = true;
                }
            });
        });
        close
    }
    /// Page contenant tous les mots cherchés.
    fn fits(&self, page: usize) -> bool {
        let all = format!("{} {}", PAGES[page].to_lowercase(), WORDS[page]);
        self.search
            .to_lowercase()
            .split_whitespace()
            .all(|w| all.contains(w))
    }
    fn reset(&mut self) {
        let d = Preferences::default();
        let (o, g) = (&mut self.options, d.general);
        match self.page {
            0 => {
                self.restore = d.restore;
                self.dual_tree = d.dual_tree;
                self.sizes = d.sizes;
                self.views = d.views;
                o.hidden = g.hidden;
                o.tree = g.tree;
                o.tree_follow = g.tree_follow;
                o.roots = g.roots;
                o.layout = g.layout;
                o.single = g.single;
                o.tab_list = g.tab_list;
                o.tabs_top = g.tabs_top;
            }
            1 => {
                o.natural_sort = g.natural_sort;
                o.mix_folders = g.mix_folders;
                o.folders_by_name = g.folders_by_name;
                o.rename_in_list = g.rename_in_list;
                o.single_click = g.single_click;
                o.sticky_clicks = g.sticky_clicks;
                o.click_zone = g.click_zone;
                o.middle = g.middle;
                o.never = g.never;
            }
            11 => {
                o.remember_formats = g.remember_formats;
                o.status = g.status;
                o.status_slider = g.status_slider;
                o.status_space = g.status_space;
                o.tips = g.tips;
                o.tip_picture = g.tip_picture;
                o.tip_fields = g.tip_fields;
                o.zebra = g.zebra;
                o.grid = g.grid;
                o.size_bars = g.size_bars;
                o.near_dates = g.near_dates;
                o.frozen = g.frozen;
                o.thumb_lines = g.thumb_lines;
                o.thumb_fill = g.thumb_fill;
                o.thumb_folders = g.thumb_folders;
                o.thumb_cache = g.thumb_cache;
            }
            2 => {
                self.dark = d.dark;
                o.look.follow = false;
                o.look.light.clear();
                o.look.night.clear();
            }
            3 => {
                o.look = look::Look {
                    follow: o.look.follow,
                    light: std::mem::take(&mut o.look.light),
                    night: std::mem::take(&mut o.look.night),
                    ..Default::default()
                };
            }
            4 => {
                o.file_icons = g.file_icons;
                o.bar_icons = g.bar_icons;
                o.menu_icons = g.menu_icons;
            }
            5 => {
                o.confirm_transfers = g.confirm_transfers;
                o.show_queue = g.show_queue;
                o.verify_copies = g.verify_copies;
                o.drop = g.drop;
            }
            _ => {
                o.preview = g.preview;
                o.video_sound = g.video_sound;
                o.viewer = g.viewer;
                o.viewer_full = g.viewer_full;
                o.strip = g.strip;
                o.strip_width = g.strip_width;
                o.slideshow_seconds = g.slideshow_seconds;
            }
        }
    }
    fn show(&mut self, ui: &mut Ui, app: &mut Calypso) -> bool {
        match self.page {
            0 => {
                ui.horizontal(|ui| {
                    // Toujours dans les deux langues : il faut pouvoir revenir.
                    ui.label("Langue / Language");
                    let list = lang::available();
                    let now = &mut app.settings.language;
                    let before = now.clone();
                    ComboBox::from_id_salt("langue")
                        .selected_text(list.iter().find(|l| l.0 == *now).map_or("?", |l| &l.1))
                        .show_ui(ui, |ui| {
                            for (code, name) in &list {
                                ui.selectable_value(now, code.clone(), name);
                            }
                        });
                    if *now != before {
                        app.dirty = true;
                        app.notify("Au prochain lancement / After restart");
                    }
                    if ui
                        .button("Créer une traduction ici")
                        .on_hover_text(
                            "Écrit un modèle dans le dossier ouvert. À placer ensuite dans ~/.config/calypso/langues, sous le nom de = allemand, it = italien : de.txt, it.txt.",
                        )
                        .clicked()
                    {
                        let to = app.panes[app.active].tab().path.join("traduction-calypso.txt");
                        app.enqueue(Job::Write(to, lang::model()));
                    }
                });
                ui.checkbox(
                    &mut self.restore,
                    t("Restaurer les onglets et la disposition au démarrage"),
                );
                ui.horizontal(|ui| {
                    ui.checkbox(&mut self.options.hidden, t("Afficher les fichiers cachés"));
                });
                ui.horizontal(|ui| {
                    ui.checkbox(&mut self.options.tree, t("Arborescence"));
                    ui.add_enabled(
                        self.options.tree && self.options.layout != LayoutMode::Single,
                        Checkbox::new(&mut self.dual_tree, t("Un arbre par volet")),
                    );
                    ui.add_enabled(
                        self.options.tree,
                        Checkbox::new(&mut self.options.tree_follow, t("Suivre le dossier actif")),
                    )
                    .on_hover_text(t("Déplier le dossier courant et replier les autres branches à chaque changement de dossier."));
                });
                ui.horizontal(|ui| {
                    for (mode, label) in [
                        (LayoutMode::Single, "Un volet"),
                        (LayoutMode::Vertical, "Côte à côte"),
                        (LayoutMode::Horizontal, "Superposés"),
                    ] {
                        ui.selectable_value(&mut self.options.layout, mode, t(label));
                    }
                });
                ui.horizontal(|ui| {
                    ui.checkbox(&mut self.options.tabs_top, t("Onglets en haut"));
                    ui.checkbox(&mut self.options.tab_list, t("Ctrl+Tab montre la liste"));
                    ui.checkbox(&mut self.options.single, t("Une seule fenêtre"))
                        .on_hover_text(t(
                            "Relancer Calypso ouvre un onglet dans la fenêtre existante.",
                        ));
                });
                egui::CollapsingHeader::new(t("Sections de l’arborescence"))
                    .id_salt("racines")
                    .show(ui, |ui| places::roots_ui(ui, &mut self.options.roots));
                Grid::new("vues").spacing([14., 5.]).show(ui, |ui| {
                    for i in 0..2 {
                        ui.label(format!("Volet {}", i + 1));
                        ComboBox::from_id_salt(("vue", i))
                            .width(170.)
                            .selected_text(self.views[i].label())
                            .show_ui(ui, |ui| {
                                for (view, label) in View::ALL {
                                    ui.selectable_value(&mut self.views[i], view, t(label));
                                }
                            });
                        ui.label(t("Miniatures"));
                        ui.add(
                            Slider::new(&mut self.sizes[i], thumbnails::MIN..=thumbnails::MAX)
                                .suffix(" px"),
                        );
                        ui.end_row();
                    }
                });
            }
            1 => {
                ui.checkbox(
                    &mut self.options.natural_sort,
                    t("Trier les nombres par valeur : image2 avant image10"),
                );
                ui.horizontal(|ui| {
                    ui.checkbox(
                        &mut self.options.mix_folders,
                        t("Mêler dossiers et fichiers"),
                    );
                    ui.checkbox(
                        &mut self.options.folders_by_name,
                        t("Dossiers toujours par nom"),
                    );
                });
                ui.checkbox(
                    &mut self.options.rename_in_list,
                    t("Renommer dans la liste avec F2"),
                );
                ui.horizontal(|ui| {
                    ui.checkbox(&mut self.options.single_click, t("Ouvrir d’un seul clic"));
                    ui.checkbox(
                        &mut self.options.sticky_clicks,
                        t("Le clic bascule sans effacer la sélection"),
                    );
                });
                ui.horizontal(|ui| {
                    ui.label(t("Zone cliquable"));
                    for (zone, name) in [
                        (Zone::Name, "Nom"),
                        (Zone::Column, "Colonne Nom"),
                        (Zone::Row, "Ligne entière"),
                    ] {
                        ui.selectable_value(&mut self.options.click_zone, zone, t(name));
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(t("Ne jamais montrer"));
                    ui.add(
                        TextEdit::singleline(&mut self.options.never)
                            .desired_width(280.)
                            .hint_text(t("Thumbs.db;desktop.ini;*.pyc")),
                    )
                    .on_hover_text(t("Masqués dans les listes et les recherches, même avec les fichiers cachés. Les copies les prennent quand même."));
                });
                if ui.button(t("Types de fichiers…")).clicked() {
                    app.pending = Some((app.active, Action::FileTypes));
                    return true;
                }
                ui.horizontal(|ui| {
                    ui.label(t("Bouton central sur un fichier"));
                    let id = &mut self.options.middle;
                    let label = commands::find(id).map_or("Aucune action", |c| c.label);
                    ComboBox::from_id_salt("bouton central")
                        .width(240.)
                        .height(300.)
                        .selected_text(t(label))
                        .show_ui(ui, |ui| {
                            ui.selectable_value(id, String::new(), t("Aucune action"));
                            for c in commands::list() {
                                ui.selectable_value(id, c.id.into(), t(c.label));
                            }
                        });
                });
            }
            2 => {
                ui.checkbox(
                    &mut self.options.look.follow,
                    t("Suivre le thème clair ou sombre du bureau"),
                );
                ui.add_enabled(
                    !self.options.look.follow,
                    Checkbox::new(&mut self.dark, t("Thème sombre")),
                );
                ui.separator();
                self.look.shades(ui, &mut self.options.look);
            }
            3 => self.look.sizes(ui, &mut self.options.look),
            4 => {
                let list = themes::installed();
                Grid::new("icones").spacing([14., 5.]).show(ui, |ui| {
                    for (label, source, group) in [
                        (
                            "Fichiers et dossiers",
                            &mut self.options.file_icons,
                            themes::Group::Files,
                        ),
                        (
                            "Barres et boutons",
                            &mut self.options.bar_icons,
                            themes::Group::Bars,
                        ),
                    ] {
                        ui.label(t(label));
                        icon_source(ui, label, source, &list);
                        themes::preview(ui, source, group);
                        ui.end_row();
                    }
                });
                for (label, source) in [
                    ("Fichiers et dossiers", &mut self.options.file_icons),
                    ("Barres et boutons", &mut self.options.bar_icons),
                ] {
                    if let themes::Source::Stack(ids) = source {
                        icon_stack(ui, label, ids, &list);
                    }
                }
                ui.horizontal(|ui| {
                    if ui
                        .button(t("Créer un jeu à compléter"))
                        .on_hover_text(t(
                            "Dans vos icônes personnelles, avec les dossiers et un mode d’emploi",
                        ))
                        .clicked()
                    {
                        match themes::skeleton() {
                            Ok(dir) => {
                                themes::refresh();
                                themes::request_list();
                                app.pending = Some((app.active, Action::Go(dir)));
                            }
                            Err(e) => app.notify(e.to_string()),
                        }
                    }
                    let tab = app.panes[app.active].tab();
                    let file = tab.first().map(|e| e.path.clone());
                    let file = file.filter(|p| archives::suffix(p).is_some());
                    if ui
                        .add_enabled(
                            file.is_some(),
                            Button::new(t("Importer l’archive sélectionnée")),
                        )
                        .on_hover_text(t("L’extrait dans vos icônes personnelles. F5 ensuite."))
                        .on_disabled_hover_text(t(
                            "Sélectionnez une archive de thème dans la liste",
                        ))
                        .clicked()
                        && let Some(path) = file
                        && let Some(base) = dirs::data_dir()
                    {
                        app.enqueue(Job::Unfold(vec![path], base.join("icons"), false));
                    }
                });
                ui.checkbox(
                    &mut self.options.menu_icons,
                    t("Afficher les icônes dans les menus"),
                );
                ui.weak(t(
                    "F5 relit les thèmes après une installation ou une mise à jour.",
                ));
            }
            5 => {
                ui.checkbox(
                    &mut self.options.confirm_transfers,
                    t("Demander confirmation avant chaque copie ou déplacement"),
                );
                ui.checkbox(
                    &mut self.options.show_queue,
                    t("Afficher la file d’attente au lancement d’un transfert"),
                );
                ui.checkbox(
                    &mut self.options.verify_copies,
                    t("Relire et comparer chaque fichier après la copie"),
                );
                ui.horizontal(|ui| {
                    ui.label(t("Glisser-déposer"));
                    let list = operations::DROPS;
                    let label = list.iter().find(|l| l.0 == self.options.drop).unwrap().1;
                    ComboBox::from_id_salt("dépôt")
                        .selected_text(t(label))
                        .width(300.)
                        .show_ui(ui, |ui| {
                            for (v, label) in list {
                                ui.selectable_value(&mut self.options.drop, v, t(label));
                            }
                        });
                });
                ui.weak(t("Maj déplace, Ctrl copie, Ctrl+Maj crée un lien. Le bouton droit ouvre un menu."));
            }
            11 => {
                let o = &mut self.options;
                ui.checkbox(
                    &mut o.remember_formats,
                    t("Mémoriser la présentation de chaque dossier modifié"),
                )
                .on_hover_text(t(
                    "Vue, tri, colonnes, groupes et filtre, jusqu’à 2000 dossiers.",
                ));
                ui.separator();
                ui.strong(t("Vue Détails"));
                ui.horizontal(|ui| {
                    ui.checkbox(&mut o.zebra, t("Lignes alternées"));
                    ui.checkbox(&mut o.grid, t("Quadrillage"));
                    ui.checkbox(&mut o.size_bars, t("Barres de taille"));
                });
                ui.horizontal(|ui| {
                    ui.checkbox(&mut o.near_dates, t("Dates relatives"))
                        .on_hover_text(t("Par exemple « il y a 5 min » ou « hier 14:30 »."));
                    ui.checkbox(
                        &mut o.frozen,
                        t("Garder le nom visible en défilant de côté"),
                    );
                });
                ui.separator();
                ui.strong(t("Miniatures"));
                ui.horizontal(|ui| {
                    ui.label(t("Lignes pour le nom"));
                    ui.add(Slider::new(&mut o.thumb_lines, 1..=4));
                });
                ui.checkbox(&mut o.thumb_fill, t("Remplir un carré, en rognant l’image"));
                ui.checkbox(
                    &mut o.thumb_folders,
                    t("Montrer les images dans les dossiers"),
                );
                ui.checkbox(
                    &mut o.thumb_cache,
                    t("Partager les miniatures avec les autres applications"),
                )
                .on_hover_text(t(
                    "Dossier ~/.cache/thumbnails, selon la norme freedesktop.",
                ));
                ui.separator();
                ui.strong(t("Barre d’état"));
                status::chooser(ui, &mut o.status);
                ui.horizontal(|ui| {
                    ui.checkbox(&mut o.status_slider, t("Curseur de taille"));
                    ui.checkbox(&mut o.status_space, t("Espace disque"));
                });
                ui.separator();
                ui.checkbox(&mut o.tips, t("Afficher une bulle au survol d’un fichier"));
                ui.add_enabled_ui(o.tips, |ui| {
                    ui.checkbox(&mut o.tip_picture, t("Avec une miniature"));
                    ui.horizontal(|ui| tips::chooser(ui, &mut o.tip_fields));
                });
            }
            6 => {
                ui.horizontal(|ui| {
                    ui.checkbox(&mut self.options.preview, t("Afficher le volet d’aperçu"));
                    ui.checkbox(
                        &mut self.options.video_sound,
                        t("Son des vidéos par défaut"),
                    );
                });
                ui.checkbox(
                    &mut self.options.viewer,
                    t("Ouvrir les images dans la visionneuse de Calypso"),
                )
                .on_hover_text(t("Décoché : double-cliquer ouvre l’application du bureau."));
                ui.indent("visionneuse", |ui| {
                    ui.add_enabled(
                        self.options.viewer,
                        egui::Checkbox::new(
                            &mut self.options.viewer_full,
                            t("Directement en plein écran"),
                        ),
                    );
                });
                ui.checkbox(
                    &mut self.options.strip,
                    t("Miniatures à gauche dans la visionneuse"),
                );
                ui.horizontal(|ui| {
                    ui.label(t("Fond de la visionneuse"));
                    for (i, label) in photo::BACKS.iter().enumerate() {
                        ui.selectable_value(&mut self.options.photo_back, i as u8, t(label));
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(t("Délai du diaporama"));
                    ui.add(Slider::new(&mut self.options.slideshow_seconds, 1..=60).suffix(" s"));
                });
            }
            8 => {
                for (label, about, action) in [
                    (
                        "Personnaliser les barres…",
                        "Déplacer, ajouter et modifier les boutons à la souris",
                        Action::EditBars,
                    ),
                    (
                        "Scripts et événements…",
                        "Enregistrer des suites de commandes",
                        Action::Studio,
                    ),
                ] {
                    ui.horizontal(|ui| {
                        if ui.button(t(label)).clicked() {
                            app.pending = Some((app.active, action));
                        }
                        ui.weak(about);
                    });
                }
                return app.pending.is_some();
            }
            9 => return self.backup.copies(ui, app),
            _ => self.backup.privacy(ui, app),
        }
        false
    }
}
