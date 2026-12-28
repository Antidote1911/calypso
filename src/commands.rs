use super::*;
use Action::*;
use std::collections::HashMap;
use std::sync::OnceLock;
use widgets::Icon;

pub struct Command {
    /// Nom stable, enregistré dans les préférences.
    pub id: &'static str,
    /// Nom affiché, aussi accepté par les scripts.
    pub label: &'static str,
    pub key: &'static str,
    pub icon: Icon,
    pub action: Action,
}
fn c(
    id: &'static str,
    label: &'static str,
    key: &'static str,
    icon: Icon,
    action: Action,
) -> Command {
    Command {
        id,
        label,
        key,
        icon,
        action,
    }
}
struct Registry {
    list: Vec<Command>,
    /// Identifiants et libellés, sans ambiguïté entre les deux.
    names: HashMap<&'static str, usize>,
}
fn registry() -> &'static Registry {
    static ALL: OnceLock<Registry> = OnceLock::new();
    ALL.get_or_init(|| {
        let list = build();
        let mut names = HashMap::new();
        for (i, c) in list.iter().enumerate() {
            names.insert(c.label, i);
        }
        for (i, c) in list.iter().enumerate() {
            names.insert(c.id, i);
        }
        Registry { list, names }
    })
}
pub fn list() -> &'static [Command] {
    &registry().list
}
/// Par identifiant ou par libellé.
pub fn find(name: &str) -> Option<&'static Command> {
    let all = registry();
    all.names.get(name).map(|&i| &all.list[i])
}
/// Raccourci tel qu'on le lit sur un clavier français.
pub fn pretty(key: &str) -> String {
    key.split('+')
        .map(|k| match k {
            "Shift" => "Maj",
            "Delete" => "Suppr",
            "Enter" => "Entrée",
            "Comma" => ",",
            "ArrowUp" => "Haut",
            "ArrowDown" => "Bas",
            "ArrowLeft" => "Gauche",
            "ArrowRight" => "Droite",
            "Space" => "Espace",
            other => other,
        })
        .collect::<Vec<_>>()
        .join("+")
}
fn build() -> Vec<Command> {
    vec![
        c("copy", "Copier", "F5", Icon::Copy, Op(Operation::Copy)),
        c("move", "Déplacer", "F6", Icon::Move, Op(Operation::Move)),
        c(
            "rename",
            "Renommer",
            "F2",
            Icon::Rename,
            Op(Operation::Rename),
        ),
        c(
            "new-folder",
            "Nouveau dossier",
            "F7",
            Icon::New,
            Op(Operation::Mkdir),
        ),
        c(
            "trash",
            "Corbeille",
            "Delete",
            Icon::Trash,
            Op(Operation::Trash),
        ),
        c(
            "sync",
            "Comparer",
            "Ctrl+Shift+S",
            Icon::Compare,
            Tool(crate::Tool::Sync),
        ),
        c("properties", "Propriétés", "Alt+Enter", Icon::Info, Props),
        c(
            "terminal",
            "Terminal",
            "Ctrl+Alt+T",
            Icon::Terminal,
            Terminal,
        ),
        c("preview", "Aperçu", "F3", Icon::Viewer, Preview),
        c(
            "find",
            "Rechercher",
            "Ctrl+Shift+F",
            Icon::Find,
            Tool(crate::Tool::Find),
        ),
        c(
            "duplicates",
            "Doublons",
            "Ctrl+Shift+D",
            Icon::Copy,
            Tool(crate::Tool::Duplicates),
        ),
        c(
            "queue",
            "Transferts",
            "Ctrl+J",
            Icon::Stack,
            Tool(crate::Tool::Queue),
        ),
        c("flat", "Vue à plat", "Ctrl+Shift+V", Icon::Tree, Flat(true)),
        c(
            "checkboxes",
            "Cases à cocher",
            "Ctrl+Shift+C",
            Icon::Details,
            Checkboxes,
        ),
        c(
            "batch-rename",
            "Renommer en série",
            "Ctrl+M",
            Icon::Rename,
            Batch,
        ),
        c(
            "folder-sizes",
            "Calculer les tailles",
            "Ctrl+K",
            Icon::Drive,
            SizeFolders,
        ),
        c(
            "new-file",
            "Nouveau fichier",
            "Ctrl+N",
            Icon::File,
            Op(Operation::Touch),
        ),
        c(
            "archive-create",
            "Créer une archive",
            "Ctrl+Shift+Z",
            Icon::Folder,
            Archive(Output::Pack),
        ),
        c(
            "archive-extract",
            "Extraire une archive",
            "Ctrl+Shift+E",
            Icon::Folder,
            Archive(Output::Extract),
        ),
        c(
            "archive-browse",
            "Parcourir une archive",
            "Ctrl+Shift+A",
            Icon::Folder,
            Browse,
        ),
        c(
            "export-csv",
            "Liste de dossier",
            "",
            Icon::Details,
            Archive(Output::Csv),
        ),
        c(
            "convert-images",
            "Convertir les images",
            "",
            Icon::Picture,
            Archive(Output::Images),
        ),
        c(
            "annotate",
            "Étiquettes et notes",
            "Ctrl+E",
            Icon::Star,
            Annotate,
        ),
        c(
            "collections",
            "Collections",
            "Ctrl+B",
            Icon::Folder,
            Library(Shelf::Collections),
        ),
        c(
            "layouts",
            "Dispositions",
            "Ctrl+Shift+L",
            Icon::Split,
            Library(Shelf::Layouts),
        ),
        c(
            "reopen-tab",
            "Rouvrir l’onglet",
            "Ctrl+Shift+T",
            Icon::Reload,
            Reopen,
        ),
        c(
            "reveal",
            "Voir dans le dossier",
            "Ctrl+Enter",
            Icon::Folder,
            Reveal,
        ),
        c("undo", "Annuler une opération", "Ctrl+Z", Icon::Back, Undo),
        c("swap", "Permuter", "Ctrl+U", Icon::Compare, Swap),
        c(
            "compare-names",
            "Comparer les noms",
            "",
            Icon::Compare,
            Compare,
        ),
        c(
            "copy-path",
            "Copier le chemin",
            "Ctrl+Shift+P",
            Icon::Link,
            CopyPath,
        ),
        c("reload", "Actualiser", "Ctrl+R", Icon::Reload, Reload),
        c("hidden", "Fichiers cachés", "Ctrl+H", Icon::Hidden, Hidden),
        c("tree", "Arborescence", "F8", Icon::Tree, Tree),
        c("favorite", "Favori", "Ctrl+D", Icon::Star, Favorite),
        c("fullscreen", "Plein écran", "F11", Icon::Viewer, Fullscreen),
        c("slideshow", "Diaporama", "F10", Icon::Play, Slideshow),
        c("open-trash", "Restaurer des fichiers", "", Icon::Trash, Bin),
        c(
            "permissions",
            "Droits d’accès",
            "",
            Icon::Info,
            Extra(Special::Attributes),
        ),
        c("dual-tree", "Deux arbres", "", Icon::Tree, DualTree),
        c(
            "nav-lock",
            "Navigation liée",
            "Ctrl+Shift+N",
            Icon::Link,
            NavLock,
        ),
        c(
            "network",
            "Réseau et volumes",
            "Ctrl+Shift+R",
            Icon::Drive,
            Network,
        ),
        c(
            "metadata",
            "Métadonnées",
            "Ctrl+Shift+M",
            Icon::Info,
            Metadata,
        ),
        c("hex", "Hexadécimal", "Ctrl+Shift+H", Icon::Info, Hex),
        c(
            "select-all",
            "Tout sélectionner",
            "Ctrl+A",
            Icon::Details,
            SelectAll,
        ),
        c(
            "invert-selection",
            "Inverser la sélection",
            "Ctrl+I",
            Icon::Details,
            Invert,
        ),
        c(
            "toggle-panes",
            "Un ou deux volets",
            "F4",
            Icon::Split,
            ToggleLayout(LayoutMode::Single),
        ),
        c(
            "single-pane",
            "Un seul volet",
            "",
            Icon::Details,
            Layout(LayoutMode::Single),
        ),
        c(
            "panes-vertical",
            "Volets côte à côte",
            "",
            Icon::Split,
            Layout(LayoutMode::Vertical),
        ),
        c(
            "panes-horizontal",
            "Volets superposés",
            "",
            Icon::Split,
            Layout(LayoutMode::Horizontal),
        ),
        c(
            "view-details",
            "Détails",
            "Ctrl+1",
            Icon::Details,
            Display(View::Details),
        ),
        c(
            "view-thumbnails",
            "Miniatures",
            "Ctrl+3",
            Icon::Picture,
            Display(View::Thumbnails),
        ),
        c(
            "view-tiles",
            "Mosaïque",
            "Ctrl+2",
            Icon::Tiles,
            Display(View::Tiles),
        ),
        c(
            "view-list",
            "Liste",
            "Ctrl+8",
            Icon::Details,
            Display(View::List),
        ),
        c(
            "view-small",
            "Petites icônes",
            "Ctrl+5",
            Icon::Tiles,
            Display(View::Small),
        ),
        c(
            "view-large",
            "Grandes icônes",
            "",
            Icon::Tiles,
            Display(View::Large),
        ),
        c(
            "view-rich",
            "Détails avec miniatures",
            "Ctrl+7",
            Icon::Details,
            Display(View::Rich),
        ),
        c(
            "folder-format",
            "Format de dossier…",
            "",
            Icon::Details,
            EditFormat,
        ),
        c(
            "lock-format",
            "Verrouiller le format",
            "",
            Icon::Stack,
            PinFormat,
        ),
        c("sort-manual", "Ordre libre", "", Icon::Stack, SortManual),
        c(
            "sort-forget",
            "Oublier l’ordre libre",
            "",
            Icon::Reload,
            ForgetOrder,
        ),
        c(
            "group-order",
            "Inverser l’ordre des groupes",
            "",
            Icon::Stack,
            FlipGroups,
        ),
        c(
            "groups-fold",
            "Replier tous les groupes",
            "",
            Icon::Up,
            FoldGroups(true),
        ),
        c(
            "groups-unfold",
            "Déplier tous les groupes",
            "",
            Icon::Next,
            FoldGroups(false),
        ),
        c("new-tab", "Nouvel onglet", "Ctrl+T", Icon::Folder, NewTab),
        c(
            "up",
            "Dossier parent",
            "Alt+ArrowUp Backspace",
            Icon::Back,
            Up,
        ),
        c("home", "Dossier personnel", "", Icon::Folder, Home),
        c("studio", "Scripts et menus", "Ctrl+F10", Icon::Menu, Studio),
        c(
            "floating",
            "Barre flottante",
            "Ctrl+F12",
            Icon::Stack,
            Floating,
        ),
        c("group", "Regrouper", "Ctrl+G", Icon::Stack, GroupDialog),
        c(
            "open-default",
            "Ouvrir avec le système",
            "",
            Icon::File,
            OpenDefault,
        ),
        c(
            "shortcuts",
            "Personnaliser",
            "Ctrl+Comma",
            Icon::Menu,
            Customize,
        ),
        c(
            "settings",
            "Configuration générale",
            "Ctrl+Alt+P",
            Icon::Menu,
            General,
        ),
        // Touches gérées par la fenêtre elle-même : affichées, non modifiables.
        c("open", "Ouvrir", "Enter", Icon::File, Open),
        c(
            "close-tab",
            "Fermer l’onglet",
            "Ctrl+W",
            Icon::Close,
            CloseCurrent,
        ),
        c("cut", "Couper", "Ctrl+X", Icon::None, Clip(true)),
        c(
            "clip-copy",
            "Copier dans le presse-papiers",
            "Ctrl+C",
            Icon::None,
            Clip(false),
        ),
        c("paste", "Coller", "Ctrl+V", Icon::None, Paste),
        c("back", "Précédent", "Alt+ArrowLeft", Icon::Back, Back),
        c("forward", "Suivant", "Alt+ArrowRight", Icon::Next, Forward),
        c("show-all", "Tout afficher", "", Icon::Close, ShowAll),
        c("go", "Aller à un dossier", "", Icon::Folder, EditPath),
        c("sort", "Trier", "", Icon::Details, Customize),
        c(
            "edit-path",
            "Saisir le chemin",
            "Ctrl+L",
            Icon::Rename,
            EditPath,
        ),
        c("filter", "Filtrer", "Ctrl+F", Icon::Find, Filter),
        // Reste joignable même si toutes les barres sont masquées.
        c(
            "customize",
            "Personnaliser les barres",
            "Ctrl+F9",
            Icon::Rename,
            EditBars,
        ),
        c("about", "Aide et raccourcis", "F1", Icon::Info, About),
        c(
            "flat-folders",
            "Vue à plat avec dossiers",
            "",
            Icon::Tree,
            Flat(false),
        ),
        c("normal-view", "Affichage normal", "", Icon::Details, Normal),
        c(
            "save-format",
            "Mémoriser la présentation du dossier",
            "",
            Icon::Star,
            SaveFormat,
        ),
        c(
            "clear-format",
            "Oublier la présentation du dossier",
            "",
            Icon::Close,
            ClearFormat,
        ),
        c("dark", "Thème clair ou sombre", "", Icon::None, Dark),
        c(
            "launchers",
            "Lanceurs d’applications",
            "",
            Icon::Plus,
            EditLauncher(None, Toolbar::Favorites),
        ),
        c(
            "restore-session",
            "Restaurer la session au démarrage",
            "",
            Icon::None,
            ToggleRestore,
        ),
        c("quit", "Quitter", "", Icon::Close, Quit),
        c(
            "root",
            "Système de fichiers",
            "",
            Icon::Drive,
            Go("/".into()),
        ),
        c(
            "temporary",
            "Dossier temporaire",
            "",
            Icon::Folder,
            Go("/tmp".into()),
        ),
        c(
            "other-folder",
            "Dossier de l’autre volet",
            "",
            Icon::Folder,
            GoOther,
        ),
        c(
            "toggle-vertical",
            "Basculer côte à côte",
            "",
            Icon::Split,
            ToggleLayout(LayoutMode::Vertical),
        ),
        c(
            "toggle-horizontal",
            "Basculer superposés",
            "",
            Icon::Stack,
            ToggleLayout(LayoutMode::Horizontal),
        ),
        c("utilities", "Panneau d’outils", "", Icon::Find, Utilities),
        c(
            "select-pattern",
            "Sélectionner par motif",
            "Ctrl+S",
            Icon::Find,
            Pick(pick::Pick::Pattern),
        ),
        c(
            "select-extension",
            "Sélectionner la même extension",
            "",
            Icon::None,
            Pick(pick::Pick::SameExtension),
        ),
        c(
            "select-stem",
            "Sélectionner le même nom sans extension",
            "",
            Icon::None,
            Pick(pick::Pick::SameStem),
        ),
        c(
            "select-files",
            "Sélectionner les fichiers",
            "",
            Icon::File,
            Pick(pick::Pick::Files),
        ),
        c(
            "select-folders",
            "Sélectionner les dossiers",
            "",
            Icon::Folder,
            Pick(pick::Pick::Folders),
        ),
        c(
            "select-other",
            "Sélectionner les mêmes noms dans l’autre volet",
            "",
            Icon::Split,
            Pick(pick::Pick::ToOther),
        ),
        c(
            "select-previous",
            "Sélection précédente",
            "",
            Icon::Back,
            Pick(pick::Pick::Previous),
        ),
        c(
            "select-none",
            "Ne rien sélectionner",
            "",
            Icon::None,
            Pick(pick::Pick::Nothing),
        ),
        c(
            "copy-cells",
            "Copier les colonnes en texte",
            "",
            Icon::Copy,
            CopyCells(true),
        ),
        c(
            "copy-cells-plain",
            "Copier les colonnes sans en-têtes",
            "",
            Icon::Copy,
            CopyCells(false),
        ),
        c(
            "palette",
            "Trouver une commande",
            "Ctrl+Shift+K",
            Icon::Find,
            Palette,
        ),
        c(
            "open-tab",
            "Ouvrir la sélection dans un onglet",
            "",
            Icon::Folder,
            OpenPicked,
        ),
        c(
            "delete",
            "Supprimer définitivement",
            "Shift+Delete",
            Icon::Close,
            Op(Operation::Delete),
        ),
        c(
            "wipe",
            "Effacer le contenu et supprimer",
            "",
            Icon::Close,
            Op(Operation::Wipe),
        ),
        c(
            "duplicate",
            "Dupliquer",
            "",
            Icon::Copy,
            Op(Operation::Duplicate),
        ),
        c(
            "link",
            "Créer un lien symbolique",
            "",
            Icon::Link,
            Op(Operation::Symlink),
        ),
        c(
            "link-relative",
            "Créer un lien relatif",
            "",
            Icon::Link,
            Op(Operation::RelativeLink),
        ),
        c(
            "link-hard",
            "Créer un lien physique",
            "",
            Icon::Link,
            Op(Operation::HardLink),
        ),
        c(
            "copy-as",
            "Copier sous…",
            "Shift+F5",
            Icon::Copy,
            Extra(Special::Send(false, Mode::Ask, true)),
        ),
        c(
            "move-as",
            "Déplacer sous…",
            "Shift+F6",
            Icon::Move,
            Extra(Special::Send(true, Mode::Ask, true)),
        ),
        c(
            "copy-newer",
            "Copier ce qui est plus récent",
            "",
            Icon::Copy,
            Extra(Special::Send(false, Mode::Newer, false)),
        ),
        c(
            "move-newer",
            "Déplacer ce qui est plus récent",
            "",
            Icon::Move,
            Extra(Special::Send(true, Mode::Newer, false)),
        ),
        c(
            "copy-existing",
            "Mettre à jour l’existant seulement",
            "",
            Icon::Copy,
            Extra(Special::Send(false, Mode::Existing, false)),
        ),
        c(
            "open-with",
            "Ouvrir avec…",
            "Ctrl+Shift+O",
            Icon::File,
            Extra(Special::OpenWith),
        ),
        c(
            "paste-as",
            "Coller dans un nouveau fichier",
            "",
            Icon::New,
            Extra(Special::PasteAs),
        ),
        c(
            "folder-properties",
            "Propriétés du dossier",
            "",
            Icon::Info,
            FolderProps,
        ),
        c("tab-lock", "Verrouiller l’onglet", "", Icon::Link, OnTab(0)),
        c(
            "tab-duplicate",
            "Dupliquer l’onglet",
            "",
            Icon::Copy,
            OnTab(1),
        ),
        c(
            "tab-close-others",
            "Fermer les autres onglets",
            "",
            Icon::Close,
            OnTab(2),
        ),
        c("extract-here", "Extraire ici", "", Icon::Stack, Unfold(1)),
        c(
            "extract-folder",
            "Extraire dans un dossier",
            "",
            Icon::Stack,
            Unfold(0),
        ),
        c(
            "extract-other",
            "Extraire vers l’autre volet",
            "",
            Icon::Stack,
            Unfold(2),
        ),
        c(
            "quick-look",
            "Aperçu rapide",
            "Shift+Space",
            Icon::Viewer,
            QuickLook,
        ),
        c(
            "viewer-window",
            "Visionneuse dans une fenêtre",
            "",
            Icon::Viewer,
            ViewerWindow(false),
        ),
        c(
            "viewer-linked",
            "Visionneuse qui suit la sélection",
            "",
            Icon::Viewer,
            ViewerWindow(true),
        ),
        c(
            "compare-photos",
            "Comparer deux images",
            "",
            Icon::Compare,
            ComparePhotos,
        ),
        c(
            "keep-photo",
            "Retenir ou écarter cette photo",
            "",
            Icon::Star,
            KeepPhoto,
        ),
        c(
            "wallpaper",
            "Définir comme fond d’écran",
            "",
            Icon::Picture,
            Wallpaper,
        ),
        c("print", "Imprimer", "", Icon::File, Print),
        c(
            "locate",
            "Lieu de la photo sur une carte",
            "",
            Icon::Info,
            Locate,
        ),
        c(
            "checksums",
            "Sommes de contrôle",
            "",
            Icon::Info,
            Archive(Output::Sums),
        ),
        c(
            "split-file",
            "Découper un fichier",
            "",
            Icon::Compare,
            Archive(Output::Split),
        ),
        c(
            "join-files",
            "Joindre les morceaux",
            "",
            Icon::Stack,
            JoinParts,
        ),
        c(
            "sweep",
            "Dossiers vides et gros fichiers",
            "",
            Icon::Find,
            Archive(Output::Sweep),
        ),
        c("file-types", "Types de fichiers", "", Icon::File, FileTypes),
        c("desktop", "Intégration au bureau", "", Icon::Home, Desktop),
        c(
            "tab-edit",
            "Nom, couleur et verrou de l’onglet",
            "",
            Icon::Rename,
            OnTab(4),
        ),
        c(
            "tab-detach",
            "Détacher l’onglet dans une fenêtre",
            "",
            Icon::Split,
            OnTab(5),
        ),
        c(
            "new-window",
            "Nouvelle fenêtre",
            "Ctrl+Alt+N",
            Icon::New,
            NewWindow,
        ),
        c(
            "tab-groups",
            "Groupes d’onglets",
            "",
            Icon::Stack,
            Library(Shelf::Groups),
        ),
        c("styles", "Styles", "", Icon::Split, Library(Shelf::Styles)),
        c(
            "folder-icon",
            "Changer l’icône du dossier",
            "",
            Icon::Folder,
            FolderIcon,
        ),
        c(
            "places",
            "Favoris, alias et dossiers appariés",
            "",
            Icon::Star,
            Places,
        ),
        c(
            "pin-branch",
            "Épingler dans l’arborescence",
            "",
            Icon::Link,
            PinBranch,
        ),
        c("tab-close", "Fermer cet onglet", "", Icon::Close, OnTab(3)),
        c(
            "on-open-tab",
            "Ouvrir dans un onglet",
            "",
            Icon::Folder,
            On(target::On::OpenTab),
        ),
        c(
            "on-open-other",
            "Ouvrir dans l’autre volet",
            "",
            Icon::Split,
            On(target::On::OpenOther),
        ),
        c(
            "on-new-folder",
            "Nouveau sous-dossier",
            "",
            Icon::New,
            On(target::On::NewFolder),
        ),
        c(
            "on-rename",
            "Renommer ce dossier",
            "",
            Icon::Rename,
            On(target::On::Rename),
        ),
        c(
            "on-cut",
            "Couper ce dossier",
            "",
            Icon::None,
            On(target::On::Clip(true)),
        ),
        c(
            "on-copy",
            "Copier ce dossier",
            "",
            Icon::None,
            On(target::On::Clip(false)),
        ),
        c(
            "on-paste",
            "Coller dans ce dossier",
            "",
            Icon::None,
            On(target::On::Paste),
        ),
        c(
            "on-trash",
            "Mettre ce dossier à la corbeille",
            "",
            Icon::Trash,
            On(target::On::Trash),
        ),
        c(
            "on-favorite",
            "Ajouter ou retirer des favoris",
            "",
            Icon::Star,
            On(target::On::Favorite),
        ),
        c(
            "on-copy-path",
            "Copier ce chemin",
            "",
            Icon::None,
            On(target::On::CopyPath),
        ),
        c(
            "on-terminal",
            "Terminal dans ce dossier",
            "",
            Icon::Terminal,
            On(target::On::Terminal),
        ),
        c(
            "on-properties",
            "Propriétés de ce dossier",
            "",
            Icon::Info,
            On(target::On::Properties),
        ),
    ]
}
/// Rubriques du catalogue.
pub const GROUPS: [&str; 6] = [
    "Fichiers",
    "Sélection",
    "Navigation",
    "Affichage",
    "Outils",
    "Réglages",
];
impl Command {
    pub fn group(&self) -> &'static str {
        GROUPS[match self.id {
            id if id.starts_with("on-") => 0,
            id if id.starts_with("select-") || id.ends_with("-selection") => 1,
            "compare-names" | "checkboxes" | "copy-path" => 1,
            "back" | "forward" | "up" | "home" | "root" | "temporary" | "other-folder" | "swap"
            | "favorite" | "edit-path" | "nav-lock" | "reveal" | "network" | "open-trash"
            | "open" | "open-tab" | "new-tab" | "reopen-tab" | "close-tab" | "reload" => 2,
            id if id.starts_with("tab-") => 2,
            id if id.starts_with("view-") || id.starts_with("panes-") => 3,
            "show-all" | "folder-format" => 3,
            id if id.starts_with("sort-") || id.starts_with("group") => 3,
            id if id.starts_with("toggle-") || id.ends_with("-format") => 3,
            "tree" | "dual-tree" | "hidden" | "flat" | "flat-folders" | "normal-view" | "group"
            | "preview" | "fullscreen" | "slideshow" | "single-pane" | "dark" | "filter"
            | "floating" | "layouts" => 3,
            "settings" | "shortcuts" | "customize" | "studio" | "launchers" | "restore-session"
            | "about" | "quit" => 5,
            "find" | "duplicates" | "sync" | "queue" | "utilities" | "terminal" | "hex"
            | "metadata" | "folder-sizes" | "export-csv" | "collections" => 4,
            _ => 0,
        }]
    }
}
pub fn chord(key: Key, m: Modifiers) -> String {
    // egui dit « Left » ; les raccourcis disent « ArrowLeft ».
    let name = match key {
        Key::ArrowLeft => "ArrowLeft",
        Key::ArrowRight => "ArrowRight",
        Key::ArrowUp => "ArrowUp",
        Key::ArrowDown => "ArrowDown",
        _ => key.name(),
    };
    format!(
        "{}{}{}{}",
        if m.command || m.ctrl { "Ctrl+" } else { "" },
        if m.alt { "Alt+" } else { "" },
        if m.shift { "Shift+" } else { "" },
        name
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_are_unique_and_stable() {
        let mut names = BTreeSet::new();
        for c in list() {
            assert!(names.insert(c.id), "{}", c.id);
            assert!(names.insert(c.label), "{}", c.label);
            assert!(c.id.bytes().all(|b| b.is_ascii_lowercase() || b == b'-'));
            assert_eq!(find(c.id).unwrap().label, find(c.label).unwrap().label);
        }
        assert_eq!(pretty("Alt+Shift+ArrowLeft"), "Alt+Maj+Gauche");
        // Chaque raccourci d'origine doit pouvoir être produit par une touche.
        for step in list()
            .iter()
            .flat_map(|c| c.key.split_whitespace())
            .flat_map(|k| k.split(','))
        {
            let name = step.rsplit('+').next().unwrap();
            let key = Key::from_name(name).unwrap_or_else(|| panic!("{step}"));
            let m = Modifiers {
                alt: step.contains("Alt+"),
                shift: step.contains("Shift+"),
                command: step.contains("Ctrl+"),
                ..Default::default()
            };
            assert_eq!(chord(key, m), step);
        }
    }
}
