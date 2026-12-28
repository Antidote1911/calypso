//! Lignes des menus : icône, texte et raccourci. Les icônes se coupent dans
//! les préférences.
use super::*;
use bars::{Image, Item, Kind, Run};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use widgets::Icon;

static HIDDEN: AtomicBool = AtomicBool::new(false);
pub fn show_icons(on: bool) {
    HIDDEN.store(!on, Relaxed);
}
/// Commandes dont l'icône de barre est absente ou trop générale : noms
/// freedesktop, puis icône dessinée par Calypso si le thème n'en a aucun.
type Names = &'static [&'static str];
#[rustfmt::skip]
const PICTURES: &[(&str, Names, Icon)] = &[
    ("sync", &["folder-sync", "view-refresh"], Icon::Compare),
    ("find", &["edit-find"], Icon::Find),
    ("queue", &["view-task", "document-save", "folder-download"], Icon::Details),
    ("duplicates", &["edit-duplicate", "edit-copy"], Icon::Copy),
    ("flat", &["view-list-text", "view-list-details"], Icon::Details),
    ("flat-folders", &["view-list-tree"], Icon::Tree),
    ("normal-view", &["view-restore", "edit-undo", "view-list-icons"], Icon::Tiles),
    ("checkboxes", &["checkbox", "view-task", "dialog-ok-apply"], Icon::Details),
    ("batch-rename", &["edit-rename", "document-edit"], Icon::Rename),
    ("folder-sizes", &["accessories-calculator", "office-chart-pie", "view-statistics"], Icon::Info),
    ("new-file", &["document-new"], Icon::New),
    ("archive-create", &["archive-insert", "package-x-generic", "document-save"], Icon::Plus),
    ("archive-extract", &["archive-extract", "extract-archive", "package-x-generic"], Icon::Up),
    ("archive-browse", &["package-x-generic", "archive-remove", "document-open"], Icon::Folder),
    ("export-csv", &["document-export", "document-save-as"], Icon::File),
    ("convert-images", &["image-x-generic", "transform-scale"], Icon::Picture),
    ("annotate", &["tag", "document-edit"], Icon::Star),
    ("collections", &["folder-favorites", "bookmarks"], Icon::Star),
    ("layouts", &["view-split-left-right", "view-grid"], Icon::Split),
    ("reopen-tab", &["edit-undo", "tab-new"], Icon::Back),
    ("undo", &["edit-undo"], Icon::Back),
    ("swap", &["exchange-positions", "object-flip-horizontal"], Icon::Compare),
    ("compare-names", &["document-compare", "vcs-diff"], Icon::Compare),
    ("copy-path", &["edit-copy-path", "link", "insert-link"], Icon::Link),
    ("on-copy-path", &["edit-copy-path", "link", "insert-link"], Icon::Link),
    ("open-trash", &["edit-undo", "user-trash"], Icon::Trash),
    ("permissions", &["object-locked", "document-encrypt", "dialog-password"], Icon::Info),
    ("nav-lock", &["link", "insert-link"], Icon::Link),
    ("network", &["network-connect", "folder-remote", "network-workgroup"], Icon::Drive),
    ("metadata", &["document-properties"], Icon::Info),
    ("hex", &["code-context", "format-text-code", "text-x-hex"], Icon::Viewer),
    ("select-all", &["edit-select-all"], Icon::Details),
    ("invert-selection", &["edit-select-invert", "edit-select-all"], Icon::Compare),
    ("select-none", &["edit-select-none", "edit-clear"], Icon::Close),
    ("select-pattern", &["edit-find-replace", "edit-find"], Icon::Find),
    ("select-extension", &["edit-select", "edit-select-all"], Icon::File),
    ("select-stem", &["edit-select", "edit-select-all"], Icon::File),
    ("select-files", &["document-multiple", "edit-select-all"], Icon::File),
    ("select-folders", &["folder", "edit-select-all"], Icon::Folder),
    ("select-other", &["edit-select", "edit-select-all"], Icon::Split),
    ("select-previous", &["edit-undo"], Icon::Back),
    ("copy-cells", &["table", "edit-copy"], Icon::Copy),
    ("copy-cells-plain", &["table", "edit-copy"], Icon::Copy),
    ("new-tab", &["tab-new"], Icon::Plus),
    ("tab-duplicate", &["tab-duplicate", "tab-new"], Icon::Copy),
    ("tab-lock", &["object-locked", "document-encrypt"], Icon::Info),
    ("tab-close-others", &["tab-close-other", "window-close"], Icon::Close),
    ("tab-close", &["tab-close", "window-close"], Icon::Close),
    ("close-tab", &["tab-close", "window-close"], Icon::Close),
    ("studio", &["code-context", "text-x-script", "format-text-code"], Icon::Play),
    ("floating", &["window-duplicate", "window-new", "view-restore"], Icon::Stack),
    ("view-list", &["view-list-text", "view-list-compact"], Icon::Details),
    ("view-small", &["view-list-icons", "view-grid"], Icon::Tiles),
    ("view-large", &["view-list-icons", "view-grid"], Icon::Tiles),
    ("view-rich", &["view-list-details", "view-preview"], Icon::Details),
    ("folder-format", &["document-properties", "view-list-details"], Icon::Details),
    ("lock-format", &["object-locked", "changes-prevent"], Icon::Stack),
    ("sort-manual", &["view-sort", "transform-move", "object-order-front"], Icon::Stack),
    ("sort-forget", &["edit-clear-all", "edit-clear"], Icon::Reload),
    ("group-order", &["view-sort-descending", "view-sort"], Icon::Stack),
    ("groups-fold", &["collapse-all", "go-up"], Icon::Up),
    ("groups-unfold", &["expand-all", "go-down"], Icon::Next),
    ("group", &["view-group", "view-categories", "object-group"], Icon::Stack),
    ("open-default", &["document-open"], Icon::File),
    ("open", &["document-open"], Icon::File),
    ("open-with", &["system-run", "document-open"], Icon::Play),
    ("open-tab", &["tab-new"], Icon::Plus),
    ("on-open-tab", &["tab-new"], Icon::Plus),
    ("on-open-other", &["view-split-left-right"], Icon::Split),
    ("shortcuts", &["configure-shortcuts", "input-keyboard"], Icon::Menu),
    ("palette", &["system-search", "edit-find"], Icon::Find),
    ("settings", &["configure", "preferences-system"], Icon::Info),
    ("customize", &["configure-toolbars", "configure"], Icon::Rename),
    ("launchers", &["system-run", "applications-other"], Icon::Plus),
    ("cut", &["edit-cut"], Icon::Move),
    ("on-cut", &["edit-cut"], Icon::Move),
    ("clip-copy", &["edit-copy"], Icon::Copy),
    ("on-copy", &["edit-copy"], Icon::Copy),
    ("paste", &["edit-paste"], Icon::File),
    ("on-paste", &["edit-paste"], Icon::File),
    ("paste-as", &["edit-paste-special", "edit-paste"], Icon::New),
    ("go", &["go-jump", "folder-open"], Icon::Next),
    ("sort", &["view-sort-ascending", "view-sort"], Icon::Details),
    ("edit-path", &["edit-entry", "document-edit", "edit-rename"], Icon::Rename),
    ("filter", &["view-filter", "filter"], Icon::Find),
    ("show-all", &["edit-clear-all", "edit-clear", "view-refresh"], Icon::Close),
    ("about", &["help-about", "help-contents"], Icon::Info),
    ("save-format", &["document-save"], Icon::Star),
    ("clear-format", &["edit-clear", "document-revert"], Icon::Close),
    ("dark", &["weather-clear-night", "contrast"], Icon::Hidden),
    ("restore-session", &["document-open-recent", "view-history"], Icon::Reload),
    ("quit", &["application-exit"], Icon::Close),
    ("extract-here", &["archive-extract", "extract-archive"], Icon::Stack),
    ("extract-folder", &["archive-extract", "extract-archive"], Icon::Stack),
    ("extract-other", &["archive-extract", "extract-archive"], Icon::Stack),
    ("quick-look", &["view-preview", "zoom-fit-best"], Icon::Viewer),
    ("viewer-window", &["window-new", "view-preview"], Icon::Viewer),
    ("viewer-linked", &["window-new", "insert-link"], Icon::Viewer),
    ("compare-photos", &["view-split-left-right", "document-compare"], Icon::Compare),
    ("keep-photo", &["starred", "rating", "bookmark-new"], Icon::Star),
    ("wallpaper", &["preferences-desktop-wallpaper"], Icon::Picture),
    ("print", &["document-print"], Icon::File),
    ("locate", &["mark-location", "find-location"], Icon::Info),
    ("checksums", &["checksum", "document-properties"], Icon::Info),
    ("split-file", &["edit-cut", "view-split-left-right"], Icon::Compare),
    ("join-files", &["merge", "object-group"], Icon::Stack),
    ("sweep", &["edit-clear-all", "edit-find"], Icon::Find),
    ("desktop", &["preferences-desktop", "user-desktop"], Icon::Home),
    ("file-types", &["preferences-desktop-filetype-association", "preferences-desktop-default-applications"], Icon::File),
    ("tab-edit", &["document-edit", "edit-rename"], Icon::Rename),
    ("tab-detach", &["tab-detach", "window-new"], Icon::Split),
    ("new-window", &["window-new"], Icon::New),
    ("tab-groups", &["tab-duplicate", "tab-new"], Icon::Stack),
    ("styles", &["preferences-desktop-theme", "view-split-left-right"], Icon::Split),
    ("folder-icon", &["folder-image", "folder"], Icon::Folder),
    ("places", &["bookmarks-organize", "bookmarks"], Icon::Star),
    ("pin-branch", &["window-pin", "pin"], Icon::Link),
    ("temporary", &["folder-temp", "folder"], Icon::Folder),
    ("delete", &["edit-delete", "edit-delete-remove"], Icon::Close),
    ("wipe", &["edit-delete-shred", "edit-delete-remove", "edit-delete"], Icon::Trash),
    ("duplicate", &["edit-duplicate", "edit-copy"], Icon::Copy),
    ("fullscreen", &["view-fullscreen"], Icon::Viewer),
    ("slideshow", &["view-presentation", "media-playback-start"], Icon::Play),
    ("utilities", &["tools", "configure"], Icon::Details),
];
fn special(id: &str) -> Option<(Names, Icon)> {
    PICTURES.iter().find(|p| p.0 == id).map(|p| (p.1, p.2))
}

/// Image d'une ligne.
#[derive(Clone)]
pub enum Pic {
    None,
    Drawn(Icon),
    Themed(Names, Icon),
    /// Icône choisie, et nom affiché en repli.
    Named(String, String),
    Folder(PathBuf),
    /// Icône et nom d'une application.
    App(String, String),
}
impl Pic {
    pub fn command(id: &str) -> Self {
        match (special(id), commands::find(id)) {
            (Some((names, icon)), _) => Self::Themed(names, icon),
            (None, Some(c)) => Self::Drawn(c.icon),
            _ => Self::None,
        }
    }
    fn kind(kind: Kind) -> Self {
        match kind {
            Kind::Recents => Self::Themed(&["document-open-recent", "view-history"], Icon::Reload),
            Kind::Volumes => Self::Drawn(Icon::Drive),
            Kind::Layouts => Self::Drawn(Icon::Split),
            Kind::Scripts => Self::Drawn(Icon::Play),
            Kind::Groupings => Self::command("group"),
            Kind::Openers => Self::command("open"),
            Kind::Sieve => Self::command("filter"),
            Kind::Columns => Self::Themed(&["view-column", "table"], Icon::Details),
            Kind::Favorites => Self::Drawn(Icon::Star),
            Kind::Places => Self::Drawn(Icon::Home),
            _ => Self::None,
        }
    }
    pub fn of(item: &Item) -> Self {
        match &item.icon {
            Image::None => return Self::None,
            Image::Command(id) => return Self::command(id),
            Image::Named(name) => return Self::Named(name.clone(), item.title()),
            Image::Auto => {}
        }
        match &item.run {
            Run::Command(id) => Self::command(id),
            Run::Script(_) | Run::Steps(_) => Self::Drawn(Icon::Play),
            Run::Folder(path) => Self::Folder(path.clone()),
            Run::Program { .. } => Self::command("open-with"),
            Run::Nothing => match Self::kind(item.kind) {
                // Un sous-menu prend l'icône de sa première ligne.
                Self::None => item.items.first().map_or(Self::None, Self::of),
                pic => pic,
            },
        }
    }
    pub fn paint(&self, ui: &Ui, at: Pos2) {
        match self {
            Self::None => {}
            Self::Drawn(icon) => widgets::icon(ui, at, *icon),
            Self::Themed(names, icon) => {
                if !themes::named(ui, at, names) {
                    widgets::drawn(ui, at, *icon);
                }
            }
            Self::Named(name, title) => launchers::paint(ui, at, name, title, themes::SMALL),
            Self::App(name, title) => launchers::paint(ui, at, name, title, themes::SMALL),
            Self::Folder(path) => widgets::place(ui, at, Icon::Folder, Some(path)),
        }
    }
}

/// Bouton dont le texte laisse la place de l'icône.
fn button(label: impl Into<String>) -> Button<'static> {
    let label = label.into();
    let button = if HIDDEN.load(Relaxed) {
        Button::new(label)
    } else {
        let hole = egui::Atom::custom(egui::IdSalt::new("icône"), vec2(themes::SMALL, 16.));
        Button::new((hole, label))
    };
    // Le menu s'élargit au lieu de couper un libellé en deux.
    button.wrap_mode(egui::TextWrapMode::Extend)
}
fn stamp(ui: &Ui, response: &Response, pic: &Pic) {
    if !HIDDEN.load(Relaxed) && ui.is_rect_visible(response.rect) {
        let x = ui.spacing().button_padding.x + themes::SMALL / 2.;
        pic.paint(ui, response.rect.left_center() + vec2(x, 0.));
    }
}
/// Une ligne de menu.
pub fn line(
    ui: &mut Ui,
    pic: &Pic,
    label: impl Into<String>,
    style: impl FnOnce(Button<'static>) -> Button<'static>,
) -> Response {
    let response = ui.add(style(button(label)));
    stamp(ui, &response, pic);
    response
}
/// Un sous-menu.
pub fn sub<R>(
    ui: &mut Ui,
    pic: &Pic,
    label: impl Into<String>,
    content: impl FnOnce(&mut Ui) -> R,
) -> Response {
    use egui::containers::menu::{MenuButton, SubMenuButton, is_in_menu};
    let response = if is_in_menu(ui) {
        let button = button(label).right_text(SubMenuButton::arrow_atom(None));
        SubMenuButton::from_button(button).ui(ui, content).0
    } else {
        MenuButton::from_button(button(label)).ui(ui, content).0
    };
    stamp(ui, &response, pic);
    response
}

/// Menu d'une barre. Quand un menu voisin est ouvert, le survol suffit.
pub fn popup<'a>(ui: &Ui, response: &Response, items: &[Item]) -> Popup<'a> {
    let mut popup = Popup::menu(response).width(264.);
    let id = popup.get_id();
    let key = Id::unique("menu de barre ouvert");
    let here = response.rect.center();
    let last = ui.data(|d| d.get_temp::<(Id, Pos2)>(key));
    if response.hovered()
        && !response.clicked()
        && let Some((open, at)) = last
        && open != id
        && Popup::is_id_open(ui.ctx(), open)
        // Seulement le long de la même barre.
        && ((at.y - here.y).abs() < 3. || (at.x - here.x).abs() < 3.)
    {
        popup = popup.open_memory(Some(egui::SetOpenCommand::Bool(true)));
        ui.data_mut(|d| d.insert_temp(key, (id, here)));
        ui.ctx().request_repaint();
    } else if popup.is_open() {
        ui.data_mut(|d| d.insert_temp(key, (id, here)));
    }
    if items.iter().any(|i| i.kind == Kind::Sieve) {
        // On coche souvent plusieurs types de suite.
        popup = popup.close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
    }
    popup
}

#[cfg(test)]
mod tests {
    use super::*;
    fn walk(items: &[Item], bare: &mut Vec<String>) {
        for i in items {
            if !matches!(i.kind, Kind::Separator | Kind::Space)
                && !i.kind.field()
                && matches!(Pic::of(i), Pic::None | Pic::Drawn(Icon::None))
            {
                bare.push(i.title());
            }
            walk(&i.items, bare);
        }
    }
    #[test]
    fn every_menu_line_has_a_picture() {
        let setup = bars::Setup::standard();
        let mut bare = vec![];
        for bar in &setup.bars {
            for menu in &bar.items {
                walk(&menu.items, &mut bare);
            }
        }
        walk(&setup.context, &mut bare);
        for menu in &setup.contexts {
            walk(menu, &mut bare);
        }
        assert_eq!(bare, Vec::<String>::new());
        for c in commands::list() {
            assert!(
                !matches!(Pic::command(c.id), Pic::None | Pic::Drawn(Icon::None)),
                "{}",
                c.id
            );
        }
        for (id, ..) in PICTURES {
            assert!(commands::find(id).is_some(), "{id}");
        }
    }
}
