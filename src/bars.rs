//! Modèle unique des barres et des menus. Une barre et un menu sont la même
//! chose : une liste d'éléments. La migration reprend les quatre anciens
//! réglages (barre Opérations, menus, barre flottante et lanceurs).
use super::*;
use lang::t;
use launchers::Argument;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

fn standard<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    #[default]
    Button,
    Menu,
    /// Une action et, à côté, une flèche qui ouvre un menu.
    MenuButton,
    Separator,
    /// Repousse la suite vers la droite.
    Space,
    /// Champ de filtre du volet actif.
    Filter,
    /// Accueil et favoris, un bouton chacun.
    Places,
    /// Lignes de gestion des favoris, dans un menu.
    Favorites,
    /// Champs.
    Address,
    Search,
    Sizes,
    FreeSpace,
    /// Listes tenues à jour.
    Volumes,
    Recents,
    Layouts,
    Scripts,
    Columns,
    Groupings,
    /// Filtre d'affichage par type, date et taille.
    Sieve,
    /// Façons d'ouvrir la sélection.
    Openers,
}
impl Kind {
    /// Champ de saisie ou affichage, réservé aux barres horizontales.
    pub fn field(self) -> bool {
        matches!(
            self,
            Self::Filter | Self::Address | Self::Search | Self::Sizes | Self::FreeSpace
        )
    }
    pub fn dynamic(self) -> bool {
        matches!(
            self,
            Self::Places
                | Self::Favorites
                | Self::Volumes
                | Self::Recents
                | Self::Layouts
                | Self::Scripts
                | Self::Columns
                | Self::Groupings
                | Self::Sieve
                | Self::Openers
        )
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Show {
    /// Icône et texte, puis icône seule quand la place manque.
    #[default]
    Auto,
    Both,
    Icon,
    Text,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Image {
    /// Celle de la commande.
    #[default]
    Auto,
    None,
    /// Celle d'une autre commande.
    Command(String),
    /// Nom dans le thème d'icônes, ou chemin complet.
    Named(String),
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Run {
    #[default]
    Nothing,
    /// Identifiant de `commands::list`.
    Command(String),
    Script(String),
    /// Instructions propres au bouton, une par ligne.
    Steps(String),
    Folder(PathBuf),
    Program {
        command: String,
        desktop: Option<PathBuf>,
        argument: Argument,
    },
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Item {
    #[serde(skip_serializing_if = "standard")]
    pub kind: Kind,
    /// Vide : le nom de la commande.
    #[serde(skip_serializing_if = "standard")]
    pub label: String,
    #[serde(skip_serializing_if = "standard")]
    pub hint: String,
    #[serde(skip_serializing_if = "standard")]
    pub icon: Image,
    #[serde(skip_serializing_if = "standard")]
    pub show: Show,
    #[serde(skip_serializing_if = "standard")]
    pub color: Option<[u8; 3]>,
    #[serde(skip_serializing_if = "standard")]
    pub background: Option<[u8; 3]>,
    /// Disparaît en premier quand la fenêtre est étroite.
    #[serde(skip_serializing_if = "standard")]
    pub optional: bool,
    #[serde(skip_serializing_if = "standard")]
    pub keys: Vec<String>,
    #[serde(skip_serializing_if = "standard")]
    pub run: Run,
    /// Clics droit et central.
    #[serde(skip_serializing_if = "standard")]
    pub right: Run,
    #[serde(skip_serializing_if = "standard")]
    pub middle: Run,
    #[serde(skip_serializing_if = "standard")]
    pub when: When,
    /// Motifs que la sélection et le dossier doivent respecter.
    #[serde(skip_serializing_if = "standard")]
    pub types: String,
    #[serde(skip_serializing_if = "standard")]
    pub folders: String,
    /// Masquer un élément indisponible au lieu de le griser.
    #[serde(skip_serializing_if = "standard")]
    pub hide: bool,
    /// Largeur d'un champ. Zéro : automatique.
    #[serde(skip_serializing_if = "standard")]
    pub width: u16,
    /// Le champ prend la place libre.
    #[serde(skip_serializing_if = "standard")]
    pub stretch: bool,
    #[serde(skip_serializing_if = "standard")]
    pub items: Vec<Item>,
}
/// Ce que la sélection doit contenir pour que l'élément soit utile.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum When {
    #[default]
    Always,
    Selection,
    Single,
    Folder,
    File,
    Image,
    Archive,
    /// Résultats de recherche ou vue à plat.
    Results,
}

fn command(id: &str) -> Item {
    Item {
        run: Run::Command(id.into()),
        ..Default::default()
    }
}
fn named(id: &str, label: &str) -> Item {
    Item {
        label: label.into(),
        ..command(id)
    }
}
fn only(kind: Kind) -> Item {
    Item {
        kind,
        ..Default::default()
    }
}
fn menu(label: &str, show: Show, optional: bool, items: Vec<Item>) -> Item {
    Item {
        kind: Kind::Menu,
        label: label.into(),
        show,
        optional,
        items,
        ..Default::default()
    }
}
fn symbol(id: &str) -> Item {
    Item {
        show: Show::Icon,
        ..command(id)
    }
}

impl Item {
    pub fn separator() -> Self {
        only(Kind::Separator)
    }
    pub fn space() -> Self {
        only(Kind::Space)
    }
    pub fn script(name: &str) -> Self {
        Self {
            label: name.into(),
            run: Run::Script(name.into()),
            ..Default::default()
        }
    }
    /// Commande dans un menu.
    pub fn command(id: &str) -> Self {
        command(id)
    }
    /// Commande dans une barre, avec son menu habituel quand elle en a un.
    pub fn tool(id: &str) -> Self {
        let items = match id {
            "copy" => vec![
                named("copy", "Copier vers la destination"),
                named("clip-copy", "Copier"),
                command("paste"),
                command("copy-path"),
                named("archive-create", "Créer une archive…"),
            ],
            "move" => vec![
                named("move", "Déplacer vers la destination"),
                command("cut"),
                named("swap", "Permuter les volets"),
            ],
            "rename" => vec![
                command("rename"),
                named("batch-rename", "Renommer en série…"),
            ],
            "new-folder" | "new-file" => vec![
                command("new-folder"),
                command("new-file"),
                command("new-tab"),
            ],
            "trash" => vec![
                named("trash", "Mettre à la corbeille"),
                named("open-trash", "Ouvrir la corbeille…"),
            ],
            _ => vec![],
        };
        Self {
            kind: if items.is_empty() {
                Kind::Button
            } else {
                Kind::MenuButton
            },
            items,
            ..command(id)
        }
    }
    fn launcher(l: &Launcher) -> Self {
        Self {
            label: l.name.clone(),
            icon: Image::Named(l.icon.clone()),
            show: if l.compact { Show::Icon } else { Show::Auto },
            run: Run::Program {
                command: l.command.clone(),
                desktop: l.desktop.clone(),
                argument: l.argument,
            },
            ..Default::default()
        }
    }
    pub fn as_launcher(&self, toolbar: Toolbar) -> Option<Launcher> {
        let Run::Program {
            command,
            desktop,
            argument,
        } = &self.run
        else {
            return None;
        };
        Some(Launcher {
            name: self.label.clone(),
            command: command.clone(),
            desktop: desktop.clone(),
            icon: match &self.icon {
                Image::Named(name) => name.clone(),
                _ => String::new(),
            },
            argument: *argument,
            toolbar,
            compact: self.show == Show::Icon,
        })
    }
    pub fn known(&self) -> Option<&'static commands::Command> {
        match &self.run {
            Run::Command(id) => commands::find(id),
            _ => None,
        }
    }
    pub fn action(&self) -> Option<Action> {
        self.act(&self.run)
    }
    pub fn act(&self, run: &Run) -> Option<Action> {
        match run {
            Run::Nothing => None,
            Run::Command(id) => commands::find(id).map(|c| c.action.clone()),
            Run::Script(name) => Some(Action::Execute(name.clone())),
            Run::Steps(text) => Some(Action::RunSteps(text.clone())),
            Run::Folder(path) => Some(Action::Go(path.clone())),
            Run::Program { .. } => Item {
                run: run.clone(),
                ..self.clone()
            }
            .as_launcher(Toolbar::Favorites)
            .map(|l| Action::Launch(Box::new(l))),
        }
    }
    /// Programmes externes lancés par cet élément et ses menus.
    pub fn externals(&self) -> Vec<String> {
        let mut out: Vec<_> = [&self.run, &self.right, &self.middle]
            .into_iter()
            .flat_map(|run| match run {
                Run::Program {
                    command, desktop, ..
                } => vec![
                    desktop
                        .as_ref()
                        .map_or(command.clone(), |d| d.display().to_string()),
                ],
                Run::Steps(text) => text
                    .lines()
                    .filter(|l| l.trim_start().starts_with("exec"))
                    .map(|l| l.trim().to_owned())
                    .collect(),
                _ => vec![],
            })
            .collect();
        out.extend(self.items.iter().flat_map(Item::externals));
        out
    }
    /// Nom pour les listes d'édition.
    pub fn title(&self) -> String {
        match self.kind {
            Kind::Separator => t("Séparateur").into(),
            Kind::Space => t("Espace extensible").into(),
            Kind::Filter => t("Champ de filtre").into(),
            Kind::Places => t("Accueil et favoris").into(),
            Kind::Favorites => t("Liste des favoris").into(),
            Kind::Address => t("Champ de chemin").into(),
            Kind::Search => t("Champ de recherche").into(),
            Kind::Sizes => t("Taille des miniatures").into(),
            Kind::FreeSpace => t("Espace libre").into(),
            Kind::Volumes => t("Volumes").into(),
            Kind::Recents => t("Dossiers récents").into(),
            Kind::Layouts => t("Dispositions").into(),
            Kind::Scripts => t("Scripts").into(),
            Kind::Columns => t("Colonnes affichées").into(),
            Kind::Groupings => t("Choix du regroupement").into(),
            Kind::Sieve => t("Filtre d’affichage").into(),
            Kind::Openers => t("Applications pour ouvrir").into(),
            _ if !self.label.is_empty() => t(&self.label).into(),
            _ => match &self.run {
                Run::Command(id) => t(self.known().map_or(id.as_str(), |c| c.label)).into(),
                Run::Script(name) => name.clone(),
                Run::Folder(path) => name(path),
                _ => t("Sans nom").into(),
            },
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Place {
    #[default]
    Top,
    Bottom,
    Left,
    Right,
    Floating,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Bar {
    pub id: String,
    pub name: String,
    pub place: Place,
    pub visible: bool,
    #[serde(skip_serializing_if = "standard")]
    pub large: bool,
    /// Affichage des éléments qui n'en imposent pas un.
    #[serde(skip_serializing_if = "standard")]
    pub show: Show,
    #[serde(skip_serializing_if = "standard")]
    pub locked: bool,
    /// Barre flottante dans une vraie fenêtre.
    #[serde(skip_serializing_if = "standard")]
    pub window: bool,
    /// Barre flottante en colonne.
    #[serde(skip_serializing_if = "standard")]
    pub upright: bool,
    /// Barre flottante repliée sur son titre hors du pointeur.
    #[serde(skip_serializing_if = "standard")]
    pub shy: bool,
    /// Affichée seulement dans cette vue, ou dans ces dossiers.
    #[serde(skip_serializing_if = "standard")]
    pub view: Option<View>,
    #[serde(skip_serializing_if = "standard")]
    pub folder: String,
    pub items: Vec<Item>,
}
impl Bar {
    pub fn vertical(&self) -> bool {
        matches!(self.place, Place::Left | Place::Right)
    }
    pub fn fits(&self, view: View, folder: &Path) -> bool {
        self.view.is_none_or(|v| v == view) && folder_matches(&self.folder, folder)
    }
}
/// Un motif sans barre oblique porte sur le nom, sinon sur le chemin entier.
pub fn folder_matches(mask: &str, folder: &Path) -> bool {
    if mask.trim().is_empty() {
        return true;
    }
    let text = if mask.contains('/') {
        folder.display().to_string()
    } else {
        name(folder)
    };
    pattern::Pattern::new(mask, false, false).is_ok_and(|p| p.matches(&text))
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Setup {
    pub bars: Vec<Bar>,
    /// Clic droit sur un fichier.
    pub context: Vec<Item>,
    /// Autres menus du clic droit, dans l'ordre de `OTHERS`.
    pub contexts: Vec<Vec<Item>>,
}
/// Menus du clic droit, le premier étant `context`.
pub const CONTEXTS: [&str; 7] = [
    "Fichier",
    "Fond de liste",
    "Onglet",
    "Arborescence",
    "Chemin",
    "En-têtes",
    "Visionneuse",
];
pub const BACKGROUND: usize = 0;
pub const TAB: usize = 1;
pub const BRANCH: usize = 2;
pub const CRUMB: usize = 3;
pub const HEADER: usize = 4;
pub const VIEWER: usize = 5;

pub const FLOATING: &str = "floating";
/// Emplacement d'une liste : la barre (ou le menu contextuel, juste après la
/// dernière barre), puis les menus imbriqués.
pub type Spot = [usize];

/// Tient à jour un chemin après une insertion dans `spot`.
pub fn after_insert(path: &mut [usize], spot: &Spot, at: usize) {
    if path.len() > spot.len() && path.starts_with(spot) && path[spot.len()] >= at {
        path[spot.len()] += 1;
    }
}
/// Même chose après un retrait. Faux si l'élément désigné est parti avec.
pub fn after_remove(path: &mut [usize], removed: &[usize]) -> bool {
    let Some((&i, spot)) = removed.split_last() else {
        return true;
    };
    if path.len() > spot.len() && path.starts_with(spot) {
        let own = &mut path[spot.len()];
        if *own == i {
            return false;
        }
        if *own > i {
            *own -= 1;
        }
    }
    true
}

/// Barre Opérations. Les séparateurs gardent les groupes de la version 0.3.
fn operations(ids: &[String]) -> Vec<Item> {
    let mut items = vec![];
    for (i, id) in ids.iter().enumerate() {
        if matches!(i, 3 | 4 | 5 | 7) {
            items.push(Item::separator());
        }
        items.push(Item::tool(id));
    }
    items.push(Item::space());
    items.push(named("utilities", "Outils"));
    items
}
const TOOLS: [&str; 10] = [
    "copy",
    "move",
    "rename",
    "new-folder",
    "trash",
    "sync",
    "properties",
    "terminal",
    "preview",
    "queue",
];

fn main_bar() -> Vec<Item> {
    let top = |label, items| menu(label, Show::Text, false, items);
    let pick = |label, items| menu(label, Show::Auto, true, items);
    vec![
        top(
            "Fichier",
            vec![
                command("new-tab"),
                command("new-window"),
                command("close-tab"),
                named("reopen-tab", "Rouvrir l’onglet fermé"),
                command("new-folder"),
                command("new-file"),
                named("archive-create", "Créer une archive…"),
                named("archive-extract", "Extraire une archive…"),
                named("archive-browse", "Parcourir une archive…"),
                named("export-csv", "Liste de dossier…"),
                command("checksums"),
                command("split-file"),
                command("join-files"),
                command("sweep"),
                named("collections", "Collections…"),
                named("open-trash", "Ouvrir la corbeille…"),
                named("permissions", "Droits, propriétaire et dates…"),
                command("properties"),
                command("quit"),
            ],
        ),
        top(
            "Édition",
            vec![
                named("undo", "Annuler une opération…"),
                command("cut"),
                named("clip-copy", "Copier"),
                command("paste"),
                command("select-all"),
                command("checkboxes"),
                command("invert-selection"),
                Item {
                    items: vec![
                        command("copy-as"),
                        command("move-as"),
                        command("copy-newer"),
                        command("move-newer"),
                        command("copy-existing"),
                        command("duplicate"),
                    ],
                    ..menu("Copier ou déplacer", Show::Auto, false, vec![])
                },
                Item {
                    items: vec![
                        command("link"),
                        command("link-relative"),
                        command("link-hard"),
                    ],
                    ..menu("Créer un lien", Show::Auto, false, vec![])
                },
                named("paste-as", "Coller dans un nouveau fichier…"),
                command("copy-path"),
                command("rename"),
                named("batch-rename", "Renommer en série…"),
                named("metadata", "Métadonnées…"),
                named("hex", "Hexadécimal…"),
                named("annotate", "Étiquettes et notes…"),
                command("trash"),
                named("delete", "Supprimer définitivement…"),
                named("wipe", "Effacer le contenu et supprimer…"),
            ],
        ),
        top(
            "Aller",
            vec![
                command("back"),
                command("forward"),
                command("up"),
                command("home"),
                command("edit-path"),
                Item::separator(),
                Item {
                    items: vec![only(Kind::Recents)],
                    ..menu("Dossiers récents", Show::Auto, false, vec![])
                },
                Item {
                    items: vec![only(Kind::Volumes)],
                    ..menu("Volumes", Show::Auto, false, vec![])
                },
            ],
        ),
        top(
            "Outils",
            vec![
                named("network", "Réseau et volumes…"),
                named("find", "Rechercher…"),
                named("duplicates", "Trouver les doublons…"),
                named("sync", "Synchroniser…"),
                named("queue", "Transferts et journal"),
                named("group", "Regrouper…"),
                command("compare-names"),
                command("nav-lock"),
                named("folder-sizes", "Calculer la taille des dossiers"),
                named("flat", "Vue à plat · fichiers"),
                named("flat-folders", "Vue à plat · avec dossiers"),
                named("convert-images", "Convertir les images…"),
                named("terminal", "Ouvrir un terminal"),
                command("filter"),
                command("reload"),
            ],
        ),
        top(
            "Paramètres",
            vec![
                command("dark"),
                named("launchers", "Lanceurs d’applications…"),
                named("studio", "Scripts, barres et menus…"),
                command("floating"),
                named("shortcuts", "Commandes et raccourcis…"),
                named("layouts", "Dispositions enregistrées…"),
                command("restore-session"),
                named("tree", "Afficher / masquer l’arbre"),
                named("hidden", "Afficher / masquer les fichiers cachés"),
                command("about"),
                named("settings", "Configuration générale…"),
                command("file-types"),
                command("desktop"),
                named("customize", "Personnaliser les barres…"),
            ],
        ),
        Item::space(),
        pick(
            "Vue",
            vec![
                command("view-details"),
                command("view-rich"),
                command("view-list"),
                command("view-small"),
                command("view-large"),
                named("view-tiles", "Mosaïques"),
                command("view-thumbnails"),
                Item::separator(),
                Item {
                    items: vec![
                        only(Kind::Groupings),
                        Item::separator(),
                        command("group-order"),
                        command("groups-fold"),
                        command("groups-unfold"),
                    ],
                    ..menu("Regrouper", Show::Auto, false, vec![])
                },
                command("sort-manual"),
                command("sort-forget"),
            ],
        ),
        symbol("view-details"),
        Item {
            label: "Mosaïques".into(),
            ..symbol("view-tiles")
        },
        symbol("view-thumbnails"),
        Item::separator(),
        pick(
            "Dossier",
            vec![
                named("flat", "Vue à plat · fichiers"),
                named("flat-folders", "Vue à plat · avec dossiers"),
                command("normal-view"),
                command("folder-format"),
                command("save-format"),
                command("clear-format"),
                command("lock-format"),
                command("checkboxes"),
                command("tree"),
                command("hidden"),
                command("reload"),
            ],
        ),
        symbol("tree"),
        symbol("hidden"),
        pick(
            "Filtre",
            vec![
                only(Kind::Sieve),
                Item::separator(),
                named("filter", "Filtrer par nom…"),
            ],
        ),
        Item::separator(),
        pick(
            "Lister",
            vec![
                command("single-pane"),
                named("panes-vertical", "Deux volets côte à côte"),
                named("panes-horizontal", "Deux volets superposés"),
                named("swap", "Permuter les volets"),
                command("dual-tree"),
                named("layouts", "Dispositions…"),
                named("styles", "Styles…"),
                named("tab-groups", "Groupes d’onglets…"),
                named("find", "Panneau d’outils"),
                command("preview"),
                named("fullscreen", "Visionneuse plein écran"),
                command("quick-look"),
                command("viewer-window"),
                command("viewer-linked"),
                command("slideshow"),
            ],
        ),
        Item {
            label: "Volets superposés".into(),
            ..symbol("toggle-horizontal")
        },
        Item {
            label: "Volets côte à côte".into(),
            ..symbol("toggle-vertical")
        },
        Item {
            label: "Panneau d’aperçu".into(),
            ..symbol("preview")
        },
        Item::separator(),
        only(Kind::Filter),
    ]
}
fn places_bar() -> Vec<Item> {
    let list = |label, icon: &str, items| Item {
        icon: Image::Command(icon.into()),
        ..menu(label, Show::Auto, false, items)
    };
    vec![
        only(Kind::Places),
        Item::separator(),
        Item {
            hint: "Ajouter un lanceur d’application".into(),
            ..named("launchers", "Lanceur")
        },
        Item::space(),
        list(
            "Favoris",
            "favorite",
            vec![
                command("favorite"),
                Item::separator(),
                only(Kind::Favorites),
            ],
        ),
        list(
            "Accès rapide",
            "home",
            vec![
                command("home"),
                command("root"),
                command("temporary"),
                command("other-folder"),
            ],
        ),
    ]
}
fn only_when(when: When, item: Item) -> Item {
    Item {
        when,
        hide: true,
        ..item
    }
}
fn contexts() -> Vec<Vec<Item>> {
    let sub = |label: &str, kind| Item {
        items: vec![only(kind)],
        ..menu(label, Show::Auto, false, vec![])
    };
    vec![
        vec![
            sub("Regrouper", Kind::Groupings),
            sub("Filtre d’affichage", Kind::Sieve),
            command("paste"),
            named("paste-as", "Coller dans un nouveau fichier…"),
            command("new-file"),
            command("new-folder"),
            command("reload"),
            command("terminal"),
            command("folder-properties"),
        ],
        vec![
            command("tab-edit"),
            command("tab-lock"),
            command("tab-duplicate"),
            command("tab-detach"),
            command("tab-close-others"),
            command("reopen-tab"),
            command("tab-close"),
        ],
        vec![
            command("on-open-tab"),
            command("on-open-other"),
            Item::separator(),
            command("on-new-folder"),
            command("on-rename"),
            command("on-cut"),
            command("on-copy"),
            command("on-paste"),
            command("on-trash"),
            Item::separator(),
            command("on-favorite"),
            command("pin-branch"),
            command("folder-icon"),
            command("on-copy-path"),
            command("on-terminal"),
            command("on-properties"),
        ],
        vec![
            command("on-open-tab"),
            command("on-open-other"),
            Item::separator(),
            command("on-copy-path"),
            command("on-paste"),
            command("on-new-folder"),
            command("on-favorite"),
            command("on-terminal"),
            command("on-properties"),
            Item::separator(),
            command("edit-path"),
        ],
        vec![
            only(Kind::Columns),
            Item::separator(),
            named("save-format", "Mémoriser pour ce dossier"),
            named("clear-format", "Réinitialiser"),
        ],
        vec![
            command("open-default"),
            command("fullscreen"),
            command("viewer-window"),
            command("slideshow"),
            command("keep-photo"),
            command("compare-photos"),
            Item::separator(),
            command("wallpaper"),
            command("print"),
            command("locate"),
            command("copy-path"),
            command("metadata"),
            command("properties"),
        ],
    ]
}
/// Commandes absentes des menus de la version 0.3.
const ADDED: [&str; 20] = [
    "file-types",
    "desktop",
    "checksums",
    "split-file",
    "join-files",
    "sweep",
    "quick-look",
    "viewer-window",
    "viewer-linked",
    "open-with",
    "duplicate",
    "delete",
    "wipe",
    "paste-as",
    "new-window",
    "styles",
    "tab-groups",
    "folder-icon",
    "tab-edit",
    "tab-detach",
];
fn context() -> Vec<Item> {
    vec![
        menu(
            "Ouvrir",
            Show::Auto,
            false,
            vec![
                only(Kind::Openers),
                only(Kind::Separator),
                named("open-with", "Autre application…"),
            ],
        ),
        only_when(
            When::Folder,
            named("open-tab", "Ouvrir dans un nouvel onglet"),
        ),
        only_when(When::Results, command("reveal")),
        only_when(When::Image, named("metadata", "Métadonnées…")),
        only_when(When::File, named("hex", "Hexadécimal…")),
        only_when(When::Archive, command("extract-here")),
        only_when(When::Archive, command("extract-folder")),
        only_when(
            When::Archive,
            named("archive-extract", "Extraire l’archive…"),
        ),
        command("cut"),
        named("clip-copy", "Copier"),
        named("copy", "Copier vers l’autre volet"),
        command("move"),
        command("rename"),
        named("batch-rename", "Renommer en série…"),
        command("duplicate"),
        named("annotate", "Étiquettes et notes…"),
        command("copy-path"),
        named("archive-create", "Créer une archive…"),
        named("permissions", "Droits, propriétaire et dates…"),
        named("trash", "Mettre à la corbeille"),
        named("delete", "Supprimer définitivement…"),
        command("properties"),
    ]
}

impl Setup {
    /// Réglages d'origine.
    pub fn standard() -> Self {
        let bar = |id: &str, name: &str, items| Bar {
            id: id.into(),
            name: name.into(),
            place: Place::Top,
            visible: true,
            items,
            ..Default::default()
        };
        let tools = TOOLS.map(String::from);
        Self {
            bars: vec![
                bar(Toolbar::Menu.id(), "Menus", main_bar()),
                bar(Toolbar::Operations.id(), "Opérations", operations(&tools)),
                bar(Toolbar::Favorites.id(), "Favoris", places_bar()),
                Bar {
                    place: Place::Floating,
                    visible: false,
                    ..bar(
                        FLOATING,
                        "Barre flottante",
                        TOOLS.iter().map(|id| command(id)).collect(),
                    )
                },
            ],
            context: context(),
            contexts: contexts(),
        }
    }
    /// Ajoute ce qui n'existait pas dans une version plus ancienne.
    pub fn complete(mut self) -> Self {
        let origin = contexts();
        if self.contexts.is_empty() {
            // Ces actions étaient ajoutées d'office en tête du menu.
            let auto = context().into_iter().filter(|i| i.when != When::Always);
            // « Ouvrir » reste la première ligne.
            let at = usize::from(
                self.context
                    .first()
                    .is_some_and(|i| i.items.iter().any(|i| i.kind == Kind::Openers)),
            );
            self.context.splice(at..at, auto);
        }
        let known = self.contexts.len().min(origin.len());
        self.contexts.truncate(origin.len());
        self.contexts.extend(origin.into_iter().skip(known));
        self
    }
    /// Identifiant libre pour une nouvelle barre.
    pub fn fresh_id(&self) -> String {
        (1..)
            .map(|n| format!("barre-{n}"))
            .find(|id| self.bars.iter().all(|b| b.id != *id))
            .unwrap_or_default()
    }
    pub fn builtin(id: &str) -> bool {
        id == FLOATING || Toolbar::ALL.iter().any(|t| t.id() == id)
    }
    pub fn index_of(&self, id: &str) -> usize {
        self.bars
            .iter()
            .position(|b| b.id == id)
            .unwrap_or(usize::MAX)
    }
    pub fn bar_mut(&mut self, id: &str) -> Option<&mut Bar> {
        self.bars.iter_mut().find(|b| b.id == id)
    }

    // ---- Listes modifiables ------------------------------------------------

    /// Toutes les barres et tous les menus, avec un nom lisible.
    pub fn spots(&self) -> Vec<(String, Vec<usize>)> {
        fn nested(items: &[Item], name: &str, spot: &[usize], out: &mut Vec<(String, Vec<usize>)>) {
            for (i, item) in items.iter().enumerate() {
                if matches!(item.kind, Kind::Menu | Kind::MenuButton) {
                    let name = format!("{name} › {}", item.title());
                    let spot = [spot, &[i]].concat();
                    out.push((name.clone(), spot.clone()));
                    nested(&item.items, &name, &spot, out);
                }
            }
        }
        let mut out = vec![];
        for (i, bar) in self.bars.iter().enumerate() {
            out.push((bar.name.clone(), vec![i]));
            nested(&bar.items, &bar.name, &[i], &mut out);
        }
        let all = std::iter::once(&self.context).chain(&self.contexts);
        for (k, (items, name)) in all.zip(CONTEXTS).enumerate() {
            let name = format!("Clic droit › {name}");
            let spot = [self.bars.len() + k];
            out.push((name.clone(), spot.to_vec()));
            nested(items, &name, &spot, &mut out);
        }
        out
    }
    pub fn items_mut(&mut self, spot: &Spot) -> Option<&mut Vec<Item>> {
        let (first, rest) = spot.split_first()?;
        let mut items = if *first == self.bars.len() {
            &mut self.context
        } else if *first > self.bars.len() {
            self.contexts.get_mut(first - self.bars.len() - 1)?
        } else {
            &mut self.bars[*first].items
        };
        for &i in rest {
            items = &mut items.get_mut(i)?.items;
        }
        Some(items)
    }
    /// Rend à une liste son contenu d'origine. Faux si elle n'en a pas.
    pub fn reset(&mut self, spot: &Spot) -> bool {
        let Some((&first, rest)) = spot.split_first() else {
            return false;
        };
        let origin = Self::standard();
        let mut here = &self.context;
        let mut from = &origin.context;
        if first > self.bars.len() {
            let k = first - self.bars.len() - 1;
            let (Some(own), Some(old)) = (self.contexts.get(k), origin.contexts.get(k)) else {
                return false;
            };
            here = own;
            from = old;
        } else if first < self.bars.len() {
            let Some(bar) = self.bars.get(first) else {
                return false;
            };
            let Some(old) = origin.bars.iter().find(|b| b.id == bar.id) else {
                return false;
            };
            here = &bar.items;
            from = &old.items;
        }
        for &i in rest {
            let Some(item) = here.get(i) else {
                return false;
            };
            let Some(old) = from
                .iter()
                .find(|o| !o.items.is_empty() && o.label == item.label && o.run == item.run)
            else {
                return false;
            };
            here = &item.items;
            from = &old.items;
        }
        let from = from.clone();
        // Les lanceurs ne font pas partie des réglages d'origine : ils restent.
        let kept = if rest.is_empty() {
            self.launchers()
        } else {
            vec![]
        };
        if let Some(items) = self.items_mut(spot) {
            *items = from;
        }
        if rest.is_empty() {
            self.set_launchers(&kept);
        }
        true
    }
    /// Tout rétablir. Les lanceurs et les barres ajoutées restent.
    pub fn reset_all(&mut self) {
        for i in 0..self.bars.len() + CONTEXTS.len() {
            self.reset(&[i]);
        }
        for old in Self::standard().bars {
            if let Some(bar) = self.bar_mut(&old.id) {
                bar.visible = old.visible;
            }
        }
    }
    /// Un champ ou un espace n'a de sens que dans une barre, et inversement.
    pub fn accepts(&self, spot: &Spot, item: &Item) -> bool {
        if spot
            .first()
            .and_then(|i| self.bars.get(*i))
            .is_some_and(|b| b.locked)
        {
            return false;
        }
        let bar = match spot {
            [i] => self.bars.get(*i),
            _ => None,
        };
        match (bar.map(|b| b.place), item.kind) {
            (None, kind) => !kind.field() && kind != Kind::Space,
            (Some(Place::Top | Place::Bottom), kind) => !matches!(
                kind,
                Kind::Favorites | Kind::Columns | Kind::Groupings | Kind::Sieve | Kind::Openers
            ),
            (Some(Place::Left | Place::Right), kind) => {
                !kind.field()
                    && !matches!(
                        kind,
                        Kind::Favorites
                            | Kind::Columns
                            | Kind::Groupings
                            | Kind::Sieve
                            | Kind::Openers
                    )
            }
            (Some(Place::Floating), kind) => matches!(
                kind,
                Kind::Button | Kind::Menu | Kind::MenuButton | Kind::Separator
            ),
        }
    }
    pub fn insert(&mut self, spot: &Spot, at: usize, item: Item) -> bool {
        match self.items_mut(spot) {
            Some(items) if at <= items.len() => {
                items.insert(at, item);
                true
            }
            _ => false,
        }
    }
    pub fn remove(&mut self, path: &[usize]) -> Option<Item> {
        let (&i, spot) = path.split_last()?;
        let items = self.items_mut(spot)?;
        (i < items.len()).then(|| items.remove(i))
    }
    pub fn forget_script(&mut self, name: &str) {
        fn clean(items: &mut Vec<Item>, name: &str) {
            items.retain(|i| !matches!(&i.run, Run::Script(s) if s == name));
            for item in items {
                clean(&mut item.items, name);
            }
        }
        for bar in &mut self.bars {
            clean(&mut bar.items, name);
        }
        clean(&mut self.context, name);
        for items in &mut self.contexts {
            clean(items, name);
        }
    }
    /// Autre élément qui porte ce raccourci.
    pub fn key_owner(&self, key: &str, except: &[usize]) -> Option<String> {
        fn seek(items: &[Item], key: &str, at: &[usize], except: &[usize]) -> Option<String> {
            items.iter().enumerate().find_map(|(i, item)| {
                let here = [at, &[i]].concat();
                if here != except && item.keys.iter().any(|k| k == key) {
                    return Some(item.title());
                }
                seek(&item.items, key, &here, except)
            })
        }
        self.bars
            .iter()
            .enumerate()
            .find_map(|(i, b)| seek(&b.items, key, &[i], except))
            .or_else(|| seek(&self.context, key, &[self.bars.len()], except))
    }
    pub fn by_key(&self, key: &str) -> Option<Action> {
        fn seek(items: &[Item], key: &str) -> Option<Action> {
            items.iter().find_map(|i| {
                if i.keys.iter().any(|k| k == key) {
                    i.action()
                } else {
                    seek(&i.items, key)
                }
            })
        }
        self.bars
            .iter()
            .find_map(|b| seek(&b.items, key))
            .or_else(|| seek(&self.context, key))
    }

    // ---- Commandes d'une barre ---------------------------------------------

    #[cfg(test)]
    pub fn commands_in(&self, bar: &str) -> Vec<String> {
        self.bars
            .iter()
            .filter(|b| b.id == bar)
            .flat_map(|b| &b.items)
            .filter_map(|i| match &i.run {
                Run::Command(id) => Some(id.clone()),
                _ => None,
            })
            .collect()
    }
    /// Place d'un ajout : avant l'espace qui pousse la suite à droite.
    fn tail(items: &[Item]) -> usize {
        items
            .iter()
            .position(|i| i.kind == Kind::Space)
            .unwrap_or(items.len())
    }

    // ---- Lanceurs ----------------------------------------------------------

    pub fn launchers(&self) -> Vec<Launcher> {
        self.launcher_items()
            .into_iter()
            .filter_map(|(slot, item)| item.as_launcher(slot))
            .collect()
    }
    fn launcher_items(&self) -> Vec<(Toolbar, &Item)> {
        Toolbar::ALL
            .into_iter()
            .flat_map(|slot| {
                self.bars
                    .iter()
                    .filter(move |b| b.id == slot.id())
                    .flat_map(|b| &b.items)
                    .filter(|i| matches!(i.run, Run::Program { .. }))
                    .map(move |i| (slot, i))
            })
            .collect()
    }
    /// Rang d'un élément dans `launchers`.
    pub fn launcher_index(&self, item: &Item) -> Option<usize> {
        self.launcher_items()
            .iter()
            .position(|(_, i)| std::ptr::eq(*i, item))
    }
    /// Remplace les lanceurs en gardant leur place parmi les autres éléments.
    pub fn set_launchers(&mut self, list: &[Launcher]) {
        for slot in Toolbar::ALL {
            let Some(bar) = self.bar_mut(slot.id()) else {
                continue;
            };
            let mut new = list
                .iter()
                .filter(|l| l.toolbar == slot)
                .map(Item::launcher)
                .collect::<VecDeque<_>>();
            let mut last = None;
            let mut items = vec![];
            for item in bar.items.drain(..) {
                if !matches!(item.run, Run::Program { .. }) {
                    items.push(item);
                } else if let Some(mut next) = new.pop_front() {
                    if next.as_launcher(slot) == item.as_launcher(slot) {
                        // Conserver couleurs, bulle et raccourcis.
                        next = item;
                    }
                    items.push(next);
                    last = Some(items.len());
                }
            }
            let at = last.unwrap_or_else(|| {
                items
                    .iter()
                    .position(|i| matches!(&i.run, Run::Command(c) if c == "launchers"))
                    .unwrap_or_else(|| Self::tail(&items))
            });
            items.splice(at..at, new);
            bar.items = items;
        }
    }
}

// ---- Reprise des réglages 0.3 ---------------------------------------------

/// Les quatre anciens stockages.
pub struct Legacy<'a> {
    pub toolbar: &'a Option<Vec<String>>,
    pub menus: &'a BTreeMap<String, Vec<String>>,
    pub buttons: &'a Option<Vec<String>>,
    pub floating: bool,
    pub launchers: &'a [Launcher],
}
impl Legacy<'_> {
    fn empty(&self) -> bool {
        self.toolbar.is_none()
            && self.menus.is_empty()
            && self.buttons.is_none()
            && !self.floating
            && self.launchers.is_empty()
    }
    /// « #2 » désigne l'ancienne position, « @nom » un script, sinon une commande.
    fn item(key: &str, origin: &[Item], tool: bool) -> Option<Item> {
        if let Some(i) = key.strip_prefix('#').and_then(|i| i.parse::<usize>().ok()) {
            return origin.get(i).cloned();
        }
        if let Some(name) = key.strip_prefix('@') {
            return Some(Item::script(name));
        }
        // Une commande inconnue est gardée : elle vient peut-être d'ailleurs.
        let id = commands::find(key).map_or(key, |c| c.id);
        Some(if tool { Item::tool(id) } else { command(id) })
    }
    pub fn migrate(&self) -> Option<Setup> {
        if self.empty() {
            return None;
        }
        let mut setup = Setup::standard();
        if let Some(keys) = self.toolbar {
            let ids: Vec<_> = keys
                .iter()
                .map(|k| commands::find(k).map_or(k.as_str(), |c| c.id).to_owned())
                .collect();
            if let Some(bar) = setup.bar_mut(Toolbar::Operations.id()) {
                bar.items = operations(&ids);
            }
        }
        for (section, keys) in self.menus {
            // Les numéros de la version 0.3 ignorent les ajouts faits depuis.
            let origin = |items: &[Item]| {
                let items: Vec<_> = items
                    .iter()
                    .filter(|i| {
                        i.kind != Kind::Menu && !i.known().is_some_and(|c| ADDED.contains(&c.id))
                    })
                    .cloned()
                    .collect();
                let items = &items[..];
                keys.iter()
                    .filter_map(|k| Self::item(k, items, false))
                    .collect()
            };
            if section == "Clic droit · fichiers" {
                // Les actions selon le type n'étaient pas dans la liste numérotée.
                // « Ouvrir » y était une simple commande.
                let (mut auto, listed): (Vec<_>, Vec<_>) = setup
                    .context
                    .drain(..)
                    .flat_map(|i| match i.kind {
                        Kind::Menu => vec![
                            only_when(When::Archive, command("open-default")),
                            command("open"),
                        ],
                        _ => vec![i],
                    })
                    .partition(|i| i.when != When::Always);
                auto.extend(origin(&listed));
                setup.context = auto;
                continue;
            }
            let button = section.strip_prefix("Bouton · ");
            let slot = match button {
                Some(_) => Toolbar::Operations,
                None => Toolbar::Menu,
            };
            let Some(bar) = setup.bar_mut(slot.id()) else {
                continue;
            };
            for item in &mut bar.items {
                let same = match button {
                    Some(label) => {
                        item.kind == Kind::MenuButton
                            && item.known().is_some_and(|c| c.label == label)
                    }
                    None => item.kind == Kind::Menu && &item.label == section,
                };
                if same {
                    item.items = origin(&item.items);
                }
            }
        }
        if let Some(bar) = setup.bar_mut(FLOATING) {
            bar.visible = self.floating;
            if let Some(keys) = self.buttons {
                bar.items = keys
                    .iter()
                    .filter_map(|k| Self::item(k, &[], false))
                    .collect();
            }
        }
        setup.set_launchers(self.launchers);
        Some(setup)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn older_setups_receive_the_new_context_menus() {
        let mut old = Setup::standard();
        old.contexts.clear();
        old.context.retain(|i| i.when == When::Always);
        assert_eq!(old.complete(), Setup::standard());
        // Un menu vidé exprès le reste.
        let mut own = Setup::standard();
        own.contexts[TAB].clear();
        assert_eq!(own.clone().complete(), own);
        assert_eq!(CONTEXTS.len(), own.contexts.len() + 1);
        for item in own.contexts.iter().flatten() {
            assert!(item.kind != Kind::Button || item.action().is_some());
        }
    }
    #[test]
    fn folder_conditions_use_the_name_or_the_path() {
        let here = Path::new("/home/moi/Images/2024");
        assert!(folder_matches("", here));
        assert!(folder_matches("20*", here));
        assert!(folder_matches("*/Images/*", here));
        assert!(!folder_matches("Images", here));
    }

    fn launcher(name: &str, toolbar: Toolbar, compact: bool) -> Launcher {
        Launcher {
            name: name.into(),
            command: format!("/usr/bin/{name} --option"),
            icon: name.into(),
            argument: Argument::Selection,
            toolbar,
            compact,
            desktop: None,
        }
    }
    fn commands_known(items: &[Item]) {
        for item in items {
            if matches!(item.run, Run::Command(_)) {
                assert!(item.known().is_some(), "{item:?}");
            }
            commands_known(&item.items);
        }
    }

    #[test]
    fn standard_setup_is_complete_and_roundtrips() {
        let setup = Setup::standard();
        for bar in &setup.bars {
            commands_known(&bar.items);
        }
        commands_known(&setup.context);
        let json = serde_json::to_string(&setup).unwrap();
        assert_eq!(serde_json::from_str::<Setup>(&json).unwrap(), setup);
        let mut names: Vec<_> = setup.spots().into_iter().map(|(n, _)| n).collect();
        let count = names.len();
        names.dedup();
        assert_eq!(names.len(), count);
    }

    #[test]
    fn untouched_preferences_stay_on_the_standard_setup() {
        let legacy = Legacy {
            toolbar: &None,
            menus: &BTreeMap::new(),
            buttons: &None,
            floating: false,
            launchers: &[],
        };
        assert!(legacy.migrate().is_none());
    }

    #[test]
    fn the_four_old_stores_are_kept() {
        let list = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let menus = BTreeMap::from([
            (
                "Fichier".to_string(),
                list(&["#13", "@Mes photos", "Copier", "#0"]),
            ),
            ("Bouton · Copier".to_string(), list(&["#2"])),
            ("Clic droit · fichiers".to_string(), list(&["#12", "#0"])),
        ]);
        let launchers = [
            launcher("a", Toolbar::Operations, true),
            launcher("b", Toolbar::Favorites, false),
            launcher("c", Toolbar::Operations, false),
        ];
        let setup = Legacy {
            toolbar: &Some(list(&["Miniatures", "Copier", "Commande future"])),
            menus: &menus,
            buttons: &Some(list(&["Doublons", "@Mes photos"])),
            floating: true,
            launchers: &launchers,
        }
        .migrate()
        .unwrap();
        let titles = |items: &[Item]| items.iter().map(Item::title).collect::<Vec<_>>();
        assert_eq!(
            titles(&setup.bars[0].items[0].items),
            ["Quitter", "Mes photos", "Copier", "Nouvel onglet"]
        );
        assert_eq!(
            titles(&setup.bars[1].items),
            [
                "Miniatures",
                "Copier",
                "Commande future",
                "a",
                "c",
                "Espace extensible",
                "Outils"
            ]
        );
        assert_eq!(titles(&setup.bars[1].items[1].items), ["Coller"]);
        assert_eq!(titles(&setup.context)[8..], ["Propriétés", "Ouvrir"]);
        assert!(setup.bars[3].visible);
        assert_eq!(titles(&setup.bars[3].items), ["Doublons", "Mes photos"]);
        let mut back = setup.launchers();
        back.sort_by(|a, b| a.name.cmp(&b.name));
        assert_eq!(back, launchers);
    }

    #[test]
    fn launchers_keep_their_place_and_decoration() {
        let mut setup = Setup::standard();
        setup.set_launchers(&[
            launcher("a", Toolbar::Operations, false),
            launcher("b", Toolbar::Operations, false),
        ]);
        let bar = setup.index_of("operations");
        let at = setup.bars[bar]
            .items
            .iter()
            .position(|i| i.label == "a")
            .unwrap();
        setup.bars[bar].items[at].color = Some([1, 2, 3]);
        setup.bars[bar].items.swap(0, at);
        let mut list = setup.launchers();
        assert_eq!(list[0].name, "a");
        list.push(launcher("c", Toolbar::Operations, false));
        list.remove(1);
        setup.set_launchers(&list);
        assert_eq!(setup.bars[bar].items[0].color, Some([1, 2, 3]));
        assert_eq!(setup.launchers().len(), 2);
        assert_eq!(setup.launcher_index(&setup.bars[bar].items[0]), Some(0));
        // Rétablir la barre ne perd pas les programmes ajoutés.
        assert!(setup.reset(&[bar]));
        assert_eq!(setup.launchers().len(), 2);
        assert_eq!(setup.commands_in("operations").len(), 11);
    }

    #[test]
    fn paths_follow_edits_and_lists_refuse_strangers() {
        let mut path = [0, 2, 1];
        after_insert(&mut path, &[0], 2);
        after_insert(&mut path, &[0, 3], 5);
        after_insert(&mut path, &[1], 0);
        assert_eq!(path, [0, 3, 1]);
        assert!(after_remove(&mut path, &[0, 0]));
        assert_eq!(path, [0, 2, 1]);
        assert!(!after_remove(&mut path, &[0, 2]));

        let mut setup = Setup::standard();
        assert!(setup.accepts(&[0], &Item::space()));
        assert!(!setup.accepts(&[0, 0], &Item::space()));
        assert!(!setup.accepts(&[3], &only(Kind::Filter)));
        assert!(!setup.accepts(&[1], &only(Kind::Favorites)));
        assert!(setup.accepts(&[4], &Item::separator()));
        assert!(setup.remove(&[0, 99]).is_none());
        assert!(!setup.insert(&[0, 0], 99, Item::separator()));
        setup.set_launchers(&[launcher("a", Toolbar::Operations, false)]);
        assert!(setup.remove(&[0, 0]).is_some());
        setup.bars[3].visible = true;
        setup.reset_all();
        assert_eq!(setup.launchers().len(), 1);
        setup.set_launchers(&[]);
        assert_eq!(setup, Setup::standard());
    }

    #[test]
    fn edit_reset_scripts_and_keys() {
        let mut setup = Setup::standard();

        let script = Item {
            keys: vec!["Ctrl+9".into()],
            ..Item::script("trier")
        };
        setup.items_mut(&[0, 0]).unwrap().insert(0, script.clone());
        setup.items_mut(&[4]).unwrap().push(script);
        assert!(setup.by_key("Ctrl+9") == Some(Action::Execute("trier".into())));
        setup.forget_script("trier");
        assert!(setup.by_key("Ctrl+9").is_none());
        setup.items_mut(&[0, 0]).unwrap().clear();
        assert!(setup.reset(&[0, 0]));
        assert!(setup.reset(&[1]));
        assert_eq!(setup, Setup::standard());
        assert!(!setup.reset(&[0, 5]));
        assert!(setup.items_mut(&[11]).is_none());
    }
}
