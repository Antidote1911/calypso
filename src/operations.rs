//! Fenêtres des opérations : confirmation, conflits, ouvrir avec, coller en
//! fichier, menu de dépôt, annulation, attributs et file des transferts.
use super::*;
use jobs::{Choice, Past};
use lang::t;
use std::os::unix::fs::MetadataExt;
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::time::SystemTime;

/// Ce que fait un dépôt sans touche enfoncée.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Landing {
    #[default]
    Copy,
    /// Déplacer sur le même disque, copier ailleurs.
    Auto,
    Move,
    Ask,
}
pub const DROPS: [(Landing, &str); 4] = [
    (Landing::Copy, "Copier"),
    (Landing::Auto, "Déplacer sur le même disque, sinon copier"),
    (Landing::Move, "Déplacer"),
    (Landing::Ask, "Demander"),
];
pub struct DropMenu {
    files: Vec<PathBuf>,
    dest: PathBuf,
    at: egui::Pos2,
    fresh: bool,
}
pub const MODES: [(Mode, &str); 6] = [
    (Mode::Ask, "Demander"),
    (Mode::Newer, "Mettre à jour : absents ou plus récents"),
    (
        Mode::Existing,
        "Seulement ceux qui existent déjà, si plus récents",
    ),
    (Mode::Skip, "Ignorer"),
    (Mode::Both, "Garder les deux"),
    (Mode::Replace, "Remplacer sans sauvegarde"),
];

fn choice<T: PartialEq + Copy>(ui: &mut Ui, id: &str, list: &[(T, &str)], value: &mut T) {
    let label = list.iter().find(|l| l.0 == *value).map_or("", |l| l.1);
    ComboBox::from_id_salt(id)
        .selected_text(t(label))
        .width(300.)
        .show_ui(ui, |ui| {
            for (v, label) in list {
                ui.selectable_value(value, *v, t(label));
            }
        });
}
fn stamp(t: Option<SystemTime>) -> String {
    t.map_or("date inconnue".into(), |t| {
        chrono::DateTime::<chrono::Local>::from(t)
            .format("%d/%m/%Y  %H:%M:%S")
            .to_string()
    })
}
fn disk(path: &Path) -> Option<u64> {
    path.ancestors()
        .find_map(|p| p.metadata().ok())
        .map(|m| m.dev())
}
/// Disques touchés. `None` : l'opération doit rester seule.
pub fn disks(job: &Job) -> Option<BTreeSet<u64>> {
    let req = journal::request(job)?;
    let mut out = BTreeSet::from([disk(&req.dest)?]);
    for src in &req.sources {
        out.insert(src.symlink_metadata().ok()?.dev());
    }
    Some(out)
}

/// Contenu du presse-papiers à enregistrer.
pub enum Pasted {
    Text(String),
    Image(usize, usize, Vec<u8>),
}
pub struct PasteAs {
    data: Pasted,
    folder: PathBuf,
    name: String,
    first: bool,
}
impl PasteAs {
    fn bytes(&self) -> Result<Vec<u8>, String> {
        match &self.data {
            Pasted::Text(text) => Ok(text.clone().into_bytes()),
            Pasted::Image(w, h, rgba) => {
                let lower = self.name.to_lowercase();
                let pic = image::RgbaImage::from_raw(*w as u32, *h as u32, rgba.clone())
                    .ok_or("Image du presse-papiers illisible")?;
                let mut pic = image::DynamicImage::ImageRgba8(pic);
                let format = image::ImageFormat::from_path(&lower)
                    .map_err(|_| "Utilisez une extension d’image, par exemple .png")?;
                if format == image::ImageFormat::Jpeg {
                    pic = image::DynamicImage::ImageRgb8(pic.to_rgb8());
                }
                let mut out = std::io::Cursor::new(vec![]);
                pic.write_to(&mut out, format).map_err(|e| e.to_string())?;
                Ok(out.into_inner())
            }
        }
    }
    fn ui(&mut self, ui: &mut Ui, app: &mut Calypso) -> bool {
        ui.heading(t("Coller dans un nouveau fichier"));
        ui.label(match &self.data {
            Pasted::Text(t) => format!("Texte de {} caractères", t.chars().count()),
            Pasted::Image(w, h, _) => format!("Image de {w} × {h}"),
        });
        ui.label(self.folder.display().to_string());
        let field = ui.add(TextEdit::singleline(&mut self.name).desired_width(f32::INFINITY));
        if self.first {
            widgets::focus_text(&field, &self.name);
            self.first = false;
        }
        let enter = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        let mut close = false;
        ui.horizontal(|ui| {
            let valid = valid_name(&self.name);
            if ui.add_enabled(valid, Button::new(t("Créer"))).clicked() || valid && enter {
                match self.bytes() {
                    Ok(data) => {
                        app.enqueue(Job::Write(self.folder.join(&self.name), data));
                        close = true;
                    }
                    Err(e) => app.notify(e),
                }
            }
            close |= ui.button(t("Annuler")).clicked();
        });
        close
    }
}

pub struct OpenWith {
    files: Vec<PathBuf>,
    folder: PathBuf,
    choices: AppList,
    other: String,
}
/// Même liste dans « Ouvrir avec » et dans les propriétés du fichier.
pub struct AppList {
    pub mime: String,
    pub default: String,
    apps: Vec<launchers::DesktopApp>,
    search: String,
    all: bool,
}
pub fn output(program: &str, args: &[&std::ffi::OsStr]) -> Option<String> {
    let out = std::process::Command::new(program)
        .args(args)
        .output()
        .ok()?;
    let text = String::from_utf8(out.stdout).ok()?.trim().to_owned();
    (out.status.success() && !text.is_empty()).then_some(text)
}
pub fn mime_of(path: &Path) -> String {
    if path.is_dir() {
        return "inode/directory".into();
    }
    let name = name(path);
    if let Some(mime) = mime::shared().of(&name, &name.to_lowercase()) {
        return mime.into();
    }
    output(
        "xdg-mime",
        &["query".as_ref(), "filetype".as_ref(), path.as_ref()],
    )
    .unwrap_or_else(|| "application/octet-stream".into())
}
/// `mimeapps.list` : applications ajoutées et retirées pour un type.
fn associations(mime: &str) -> (Vec<String>, Vec<String>) {
    let mut dirs: Vec<_> = dirs::config_dir().into_iter().collect();
    dirs.extend(
        launchers::data_dirs()
            .iter()
            .map(|d| d.join("applications")),
    );
    let (mut added, mut removed) = (vec![], vec![]);
    for dir in dirs {
        let text = std::fs::read_to_string(dir.join("mimeapps.list")).unwrap_or_default();
        let mut section = "";
        for line in text.lines().map(str::trim) {
            if line.starts_with('[') {
                section = line;
            } else if let Some((key, list)) = line.split_once('=')
                && key == mime
            {
                let out = match section {
                    "[Added Associations]" | "[Default Applications]" => &mut added,
                    "[Removed Associations]" => &mut removed,
                    _ => continue,
                };
                out.extend(list.split(';').filter(|s| !s.is_empty()).map(str::to_owned));
            }
        }
    }
    (added, removed)
}
/// Applications installées : celle par défaut, celles qui conviennent, les autres.
pub fn ranked(mime: &str) -> (Vec<launchers::DesktopApp>, String) {
    let default = default_app(mime).unwrap_or_default();
    let (added, removed) = associations(mime);
    let mut apps = launchers::applications();
    let media = mime.split('/').next().unwrap_or_default();
    // Un éditeur de texte ouvre aussi un script ou un fichier de configuration.
    let text = media == "text" || mime.ends_with("+xml") || mime.ends_with("json");
    for app in &mut apps {
        let id = app.id();
        app.fits = id == default
            || !removed.contains(&id)
                && (added.contains(&id)
                    || app
                        .mimes
                        .iter()
                        .any(|m| m == mime || text && m == "text/plain"));
    }
    apps.sort_by_key(|a| (a.id() != default, !a.fits));
    (apps, default)
}
pub fn default_app(mime: &str) -> Option<String> {
    output(
        "xdg-mime",
        &["query".as_ref(), "default".as_ref(), mime.as_ref()],
    )
}

/// À appeler hors du fil de l’interface. Certains bureaux acceptent la commande
/// sans modifier l’association effective.
pub fn set_default(mime: &str, id: &str) -> Result<(), String> {
    let result = std::process::Command::new("xdg-mime")
        .args(["default", id, mime])
        .output()
        .map_err(|e| format!("xdg-mime · {e}"))?;
    if !result.status.success() || default_app(mime).as_deref() != Some(id) {
        let error = String::from_utf8_lossy(&result.stderr);
        return Err(if error.trim().is_empty() {
            format!("Le bureau n’a pas enregistré {id} pour {mime}")
        } else {
            format!("Association impossible pour {mime} · {}", error.trim())
        });
    }
    opener::forget();
    Ok(())
}

impl AppList {
    pub fn new(mime: String) -> Self {
        let (apps, default) = ranked(&mime);
        Self {
            all: !apps.iter().any(|a| a.fits),
            mime,
            apps,
            default,
            search: String::new(),
        }
    }

    pub fn current(&self) -> Option<&launchers::DesktopApp> {
        self.apps.iter().find(|a| a.id() == self.default)
    }

    pub fn pick(&mut self, ui: &mut Ui) -> Option<&launchers::DesktopApp> {
        ui.horizontal(|ui| {
            ui.add(
                TextEdit::singleline(&mut self.search)
                    .desired_width(200.)
                    .hint_text(t("Rechercher une application")),
            );
            ui.checkbox(&mut self.all, t("Toutes les applications"));
        });
        let needle = self.search.to_lowercase();
        let mut picked = None;
        ScrollArea::vertical()
            .max_height(258.)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for a in &self.apps {
                    if !(a.fits || self.all || !needle.is_empty())
                        || !a.name.to_lowercase().contains(&needle)
                    {
                        continue;
                    }
                    ui.horizontal(|ui| {
                        let (spot, _) = ui.allocate_exact_size(vec2(22., 22.), Sense::hover());
                        launchers::paint(ui, spot.center(), &a.icon, &a.name, 20.);
                        if ui
                            .add_sized([248., 24.], Button::new(&a.name).truncate())
                            .on_hover_text(a.id())
                            .clicked()
                        {
                            picked = Some(a);
                        }
                        if a.id() == self.default {
                            ui.weak(t("par défaut"));
                        }
                    });
                }
            });
        picked
    }
}

impl OpenWith {
    fn new(files: Vec<PathBuf>, folder: PathBuf) -> Self {
        let choices = AppList::new(mime_of(&files[0]));
        Self {
            files,
            folder,
            choices,
            other: String::new(),
        }
    }
    fn ui(&mut self, ui: &mut Ui, app: &mut Calypso) -> bool {
        ui.heading(t("Ouvrir avec"));
        let count = self.files.len();
        let mime = &self.choices.mime;
        ui.weak(if count == 1 {
            format!("{} · {mime}", name(&self.files[0]))
        } else {
            format!("{count} éléments · {mime}")
        });
        let mut close = false;
        if let Some(chosen) = self.choices.pick(ui) {
            let mut args = vec!["launch".into(), chosen.path.clone().into_os_string()];
            args.extend(self.files.iter().map(|f| f.clone().into_os_string()));
            app.program("gio", args, self.folder.clone());
            close = true;
        }
        ui.separator();
        ui.horizontal(|ui| {
            ui.label(t("Autre programme"));
            ui.add(
                TextEdit::singleline(&mut self.other)
                    .desired_width(200.)
                    .hint_text(t("gimp --new-instance")),
            );
            if ui
                .add_enabled(!self.other.trim().is_empty(), Button::new(t("Lancer")))
                .clicked()
            {
                match launchers::split(&self.other) {
                    Ok(words) => {
                        let program = words[0].clone();
                        let mut args: Vec<_> = words[1..].iter().map(Into::into).collect();
                        args.extend(self.files.iter().map(|f| f.clone().into_os_string()));
                        app.program(&program, args, self.folder.clone());
                        close = true;
                    }
                    Err(e) => app.notify(e),
                }
            }
        });
        close |= ui.button(t("Fermer")).clicked();
        close
    }
}

pub struct Attributes {
    paths: Vec<PathBuf>,
    folders: bool,
    recursive: bool,
    /// Bits identiques pour tous, bits mélangés, puis valeur choisie.
    old: u32,
    mixed: u32,
    mode: u32,
    touched: u32,
    smart: bool,
    owner: String,
    group: String,
    modified: String,
    accessed: String,
    admin: bool,
}
const DATE: &str = "%d/%m/%Y %H:%M:%S";
fn date(text: &str) -> Result<Option<SystemTime>, String> {
    if text.trim().is_empty() {
        return Ok(None);
    }
    chrono::NaiveDateTime::parse_from_str(text.trim(), DATE)
        .ok()
        .and_then(|d| d.and_local_timezone(chrono::Local).earliest())
        .map(|d| Some(d.into()))
        .ok_or_else(|| format!("Date illisible · {text}"))
}
/// Numéro d'un compte ou d'un groupe, donné par son nom ou directement.
fn account(text: &str, file: &str) -> Result<Option<u32>, String> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    if let Ok(n) = text.parse() {
        return Ok(Some(n));
    }
    let unknown = || format!("Nom inconnu · {text}");
    let line = output("getent", &[file.as_ref(), text.as_ref()]).ok_or_else(unknown)?;
    line.split(':')
        .nth(2)
        .and_then(|n| n.parse().ok())
        .map(Some)
        .ok_or_else(unknown)
}
impl Attributes {
    pub fn new(paths: Vec<PathBuf>) -> Self {
        let metas: Vec<_> = paths
            .iter()
            .filter_map(|p| p.symlink_metadata().ok())
            .collect();
        let first = metas.first().map_or(0, |m| m.mode() & 0o7777);
        let mixed = metas.iter().fold(0, |m, x| m | (x.mode() & 0o7777 ^ first));
        let one = metas.first().filter(|_| metas.len() == 1);
        let when = |t: std::io::Result<SystemTime>| {
            t.map_or(String::new(), |t| {
                chrono::DateTime::<chrono::Local>::from(t)
                    .format(DATE)
                    .to_string()
            })
        };
        Self {
            folders: metas.iter().any(|m| m.is_dir()),
            recursive: false,
            old: first,
            mixed,
            mode: first,
            touched: 0,
            smart: true,
            owner: String::new(),
            group: String::new(),
            modified: one.map_or(String::new(), |m| when(m.modified())),
            accessed: String::new(),
            admin: false,
            paths,
        }
    }
    fn change(&self) -> Result<attributes::Change, String> {
        let unchanged = Attributes::new(self.paths.clone());
        Ok(attributes::Change {
            paths: self.paths.clone(),
            recursive: self.recursive,
            set: self.mode & self.touched,
            clear: !self.mode & self.touched,
            smart: self.smart,
            uid: account(&self.owner, "passwd")?,
            gid: account(&self.group, "group")?,
            modified: if self.modified == unchanged.modified {
                None
            } else {
                date(&self.modified)?
            },
            accessed: date(&self.accessed)?,
            admin: self.admin,
        })
    }
    fn ui(&mut self, ui: &mut Ui, app: &mut Calypso) -> bool {
        ui.heading(t("Droits, propriétaire et dates"));
        ui.label(if self.paths.len() == 1 {
            self.paths[0].display().to_string()
        } else {
            format!("{} éléments", self.paths.len())
        });
        ui.separator();
        Grid::new("droits").show(ui, |ui| {
            for title in ["", "Lecture", "Écriture", "Exécution"] {
                ui.label(t(title));
            }
            ui.end_row();
            for (shift, who) in [(6, "Propriétaire"), (3, "Groupe"), (0, "Autres")] {
                ui.label(who);
                for mask in [4, 2, 1] {
                    let bit = mask << shift;
                    let unknown = self.mixed & !self.touched & bit != 0;
                    let mut on = self.mode & bit != 0 && !unknown;
                    if ui
                        .add(egui::Checkbox::without_text(&mut on).indeterminate(unknown))
                        .changed()
                    {
                        self.touched |= bit;
                        self.mode = self.mode & !bit | if on { bit } else { 0 };
                    }
                }
                ui.end_row();
            }
        });
        let all = self.mixed & !self.touched == 0;
        ui.weak(if all {
            format!("Mode {:03o}", self.mode & 0o777)
        } else {
            "Un trait indique des droits différents, laissés tels quels.".into()
        });
        if self.folders {
            ui.checkbox(
                &mut self.recursive,
                t("Appliquer aussi au contenu des dossiers"),
            );
        }
        if self.recursive && ui.is_visible() {
            // Tout le contenu reçoit alors les cases visibles.
            ui.checkbox(
                &mut self.smart,
                t("Exécution réservée aux dossiers et aux programmes"),
            );
            if self.touched == 0
                && ui
                    .button(t("Appliquer toutes les cases ci-dessus"))
                    .clicked()
            {
                self.touched = 0o777;
                self.mode = self.old;
            }
        }
        Grid::new("identité").num_columns(2).show(ui, |ui| {
            for (label, value, hint) in [
                ("Propriétaire", &mut self.owner, "inchangé"),
                ("Groupe", &mut self.group, "inchangé"),
                ("Modifié le", &mut self.modified, "inchangé"),
                ("Accédé le", &mut self.accessed, "inchangé"),
            ] {
                ui.label(t(label));
                ui.add(
                    TextEdit::singleline(value)
                        .desired_width(210.)
                        .hint_text(hint),
                );
                ui.end_row();
            }
        });
        ui.weak(t("Dates au format 31/12/2026 23:59:00."));
        ui.checkbox(&mut self.admin, t("En tant qu’administrateur"))
            .on_hover_text(t("Demande le mot de passe pour cette seule opération, par polkit. Ne concerne pas les dates."));
        let mut close = false;
        ui.horizontal(|ui| {
            if ui.button(t("Appliquer")).clicked() {
                match self.change() {
                    Ok(change) => {
                        app.enqueue(Job::Attributes(change));
                        close = true;
                    }
                    Err(e) => app.notify(e),
                }
            }
            close |= ui.button(t("Annuler")).clicked();
        });
        close
    }
}

pub enum Window {
    /// Les associations se lisent hors du fil d'affichage.
    Loading(mpsc::Receiver<OpenWith>),
    OpenWith(OpenWith),
    PasteAs(PasteAs),
    Attributes(Attributes),
    Format(Box<formats::Editor>),
    Places(Box<places::Manager>),
    Tab(Box<tabs::Editor>),
    Pack(Box<bundles::Pack>),
    Convert(Box<recipe::Window>),
    Sums(Box<tools::Sums>),
    Kinds(Box<kinds::Editor>),
    Desktop(desktop::Window),
    Form(coded::Form),
    Listing(Box<tools::Listing>),
    Split(Box<tools::Split>),
    Sweep(tools::Sweep),
    Map(PathBuf, Option<photo::Place>),
    Unpack(Box<bundles::Unpack>),
    Icon(Box<button::Picker>, PathBuf),
    /// Question d'un script.
    Ask(script::Ask),
    /// Rang de l'opération choisie, 0 pour la dernière.
    Undo(usize),
}
impl Window {
    pub fn ui(&mut self, ui: &mut Ui, app: &mut Calypso) -> bool {
        match self {
            Self::Loading(rx) => {
                if let Ok(w) = rx.try_recv() {
                    *self = Self::OpenWith(w);
                    return false;
                }
                ui.heading(t("Ouvrir avec"));
                ui.spinner();
                ui.button(t("Fermer")).clicked()
            }
            Self::OpenWith(w) => w.ui(ui, app),
            Self::PasteAs(w) => w.ui(ui, app),
            Self::Attributes(w) => w.ui(ui, app),
            Self::Format(w) => w.ui(ui, app),
            Self::Places(w) => w.ui(ui, app),
            Self::Tab(w) => w.ui(ui, app),
            Self::Pack(w) => w.ui(ui, app),
            Self::Convert(w) => w.ui(ui, app),
            Self::Sums(w) => w.ui(ui, app),
            Self::Kinds(w) => w.ui(ui, app),
            Self::Desktop(w) => w.ui(ui, app),
            Self::Form(w) => w.ui(ui, app),
            Self::Listing(w) => w.ui(ui, app),
            Self::Split(w) => w.ui(ui, app),
            Self::Sweep(w) => w.ui(ui, app),
            Self::Map(path, place) => photo::map(ui, app, path, place),
            Self::Unpack(w) => w.ui(ui, app),
            Self::Icon(picker, path) => {
                ui.heading(format!("Icône de « {} »", name(path)));
                ui.horizontal(|ui| {
                    ui.label(t("Fond de la liste dans ce dossier"));
                    let backs = &mut app.settings.folder_backs;
                    let mut color = backs.get(path).copied().unwrap_or([255; 3]);
                    if ui.color_edit_button_srgb(&mut color).changed() {
                        backs.insert(path.clone(), color);
                        app.dirty = true;
                    }
                    if backs.contains_key(path) && ui.button(t("Fond du thème")).clicked() {
                        backs.remove(path);
                        app.dirty = true;
                    }
                });
                if app.settings.folder_icons.contains_key(path)
                    && ui.button(t("Reprendre l’icône du thème")).clicked()
                {
                    app.settings.folder_icons.remove(path);
                } else if let Some(icon) = picker.ui(ui) {
                    if icon.is_empty() {
                        return true;
                    }
                    app.settings.folder_icons.insert(path.clone(), icon);
                } else {
                    return false;
                }
                app.dirty = true;
                themes::impose(&app.settings.folder_icons);
                true
            }
            Self::Ask(w) => w.ui(ui, app),
            Self::Undo(i) => app.undo_ui(ui, i),
        }
    }
}

fn templates() -> Vec<PathBuf> {
    let mut list: Vec<_> = dirs::template_dir()
        .filter(|d| Some(d) != dirs::home_dir().as_ref())
        .and_then(|d| std::fs::read_dir(d).ok())
        .into_iter()
        .flatten()
        .flatten()
        .map(|d| d.path())
        .filter(|p| p.is_file())
        .collect();
    list.sort();
    list
}

/// Corps du dialogue de confirmation. Renvoie valide, validé par Entrée.
pub fn confirm(ui: &mut Ui, req: &mut Request, first: &mut bool) -> (bool, bool) {
    use Operation::*;
    let enter = ui.input(|i| i.key_pressed(Key::Enter));
    ui.heading(req.op.label());
    ui.separator();
    match req.op {
        Mkdir => {
            ui.label(req.dest.display().to_string());
            let field = ui.add(
                TextEdit::multiline(&mut req.input)
                    .desired_width(f32::INFINITY)
                    .desired_rows(1)
                    // Maj+Entrée ajoute une ligne, Entrée valide.
                    .return_key(egui::KeyboardShortcut::new(Modifiers::SHIFT, Key::Enter))
                    .hint_text(t("Nom")),
            );
            if *first {
                field.request_focus();
                *first = false;
            }
            let list = folder_list(&req.input);
            match &list {
                Ok(list) if list.len() > 1 => {
                    ui.weak(format!("{} dossiers seront créés", list.len()));
                }
                Err(e) if !req.input.trim().is_empty() => {
                    ui.colored_label(widgets::RED, e);
                }
                _ => {
                    ui.weak(t("Un dossier par ligne (Maj+Entrée). a/b crée les deux, jour{01..31} une série."));
                }
            }
            (list.is_ok(), enter)
        }
        Rename | Touch => {
            let parent = if req.op == Rename {
                req.sources
                    .first()
                    .and_then(|p| p.parent())
                    .unwrap_or(&req.dest)
            } else {
                &req.dest
            };
            ui.label(parent.display().to_string());
            if req.op == Touch {
                let list = templates();
                if !list.is_empty() {
                    let label = req
                        .sources
                        .first()
                        .map_or("Fichier vide".into(), |p| name(p));
                    ComboBox::from_label("Modèle")
                        .selected_text(label)
                        .show_ui(ui, |ui| {
                            if ui.button(t("Fichier vide")).clicked() {
                                req.sources.clear();
                            }
                            for path in list {
                                if ui.button(name(&path)).clicked() {
                                    if req.input.is_empty() {
                                        req.input = name(&path);
                                    }
                                    req.sources = vec![path];
                                }
                            }
                        });
                }
            }
            let field = ui.add(
                TextEdit::singleline(&mut req.input)
                    .desired_width(f32::INFINITY)
                    .hint_text(t("Nom")),
            );
            if *first {
                widgets::focus_text(&field, &req.input);
                *first = false
            }
            (valid_name(&req.input), field.lost_focus() && enter)
        }
        _ => {
            let count = req.sources.len();
            let s = if count == 1 { "" } else { "s" };
            ui.label(format!("{count} élément{s} sélectionné{s}"));
            for item in req.sources.iter().take(4) {
                ui.label(item.display().to_string());
            }
            if count > 4 {
                ui.label("…");
            }
            let removal = matches!(req.op, Trash | Delete | Wipe);
            if removal && req.sources.iter().any(|s| vault::inside(s)) {
                ui.colored_label(
                    widgets::RED,
                    t("Ils seront retirés de l’archive, sans passer par la corbeille."),
                );
                return (true, enter);
            }
            match req.op {
                Copy | Move => {
                    let mut dest = req.dest.display().to_string();
                    let mut valid = true;
                    Grid::new("destination").num_columns(2).show(ui, |ui| {
                        ui.label(t("Vers"));
                        // Un chemin non UTF-8 ne survivrait pas à la saisie.
                        let field = ui.add_enabled(
                            req.dest.to_str().is_some(),
                            TextEdit::singleline(&mut dest).desired_width(300.),
                        );
                        if field.changed() {
                            req.dest = dest.into();
                        }
                        ui.end_row();
                        ui.label(t("Nouveau nom"));
                        ui.add(
                            TextEdit::singleline(&mut req.input)
                                .desired_width(300.)
                                .hint_text(t("inchangé, ou un masque : *-copie.*")),
                        );
                        ui.end_row();
                        ui.label(t("Si le nom existe"));
                        choice(ui, "conflits", &MODES, &mut req.mode);
                        ui.end_row();
                    });
                    let count = req.filter.rules.len();
                    egui::CollapsingHeader::new(if count == 0 {
                        "Ne prendre que certains fichiers".to_owned()
                    } else {
                        format!("Ne prendre que certains fichiers · {count} clause(s)")
                    })
                    .id_salt("filtre")
                    .show(ui, |ui| {
                        ui.weak(t(
                            "Sous-dossiers compris. Seuls les dossiers utiles sont créés.",
                        ));
                        req.filter.ui(ui, "copy");
                    });
                    valid &= clause::Ready::new(&req.filter).is_ok();
                    if !req.dest.is_dir() && vault::split(&req.dest).is_none() {
                        ui.colored_label(widgets::RED, t("Ce dossier n’existe pas"));
                        valid = false;
                    }
                    if !req.input.is_empty() {
                        let new: Vec<_> = req
                            .sources
                            .iter()
                            .map(|s| masked(&name(s), &req.input))
                            .collect();
                        let distinct = new.iter().collect::<BTreeSet<_>>().len() == new.len();
                        if !new.iter().all(|n| valid_name(n)) || !distinct {
                            ui.colored_label(
                                widgets::RED,
                                t("Ce masque donne un nom invalide ou deux fois le même"),
                            );
                            valid = false;
                        } else {
                            ui.weak(format!("{}   →   {}", name(&req.sources[0]), new[0]));
                        }
                    }
                    (valid, enter)
                }
                Delete | Wipe => {
                    ui.colored_label(
                        widgets::RED,
                        t("La suppression est définitive : rien ne passe par la corbeille."),
                    );
                    if req.op == Wipe {
                        ui.label(t("Chaque fichier est d’abord écrasé par des zéros. Sur un SSD, ou avec Btrfs et ZFS, d’anciennes copies peuvent subsister sur le disque."));
                    }
                    (true, false)
                }
                _ => (true, enter && !matches!(req.op, Trash)),
            }
        }
    }
}

impl Calypso {
    pub fn program(&self, program: &str, args: Vec<std::ffi::OsString>, dir: PathBuf) {
        let mut cmd = std::process::Command::new(program);
        self.external(move || {
            cmd.current_dir(vault::outside(&dir));
            for arg in args {
                let path = Path::new(&arg);
                // Un fichier d'archive est d'abord extrait.
                cmd.arg(if path.is_absolute() {
                    vault::fetch(path).map_or(arg.clone(), Into::into)
                } else {
                    arg
                });
            }
            Ok(cmd)
        });
    }
    pub fn window(&mut self, p: usize, kind: Special) {
        let tab = self.panes[p].tab();
        let paths = selected(tab);
        let folder = tab.path.clone();
        match kind {
            Special::OpenWith | Special::Attributes if paths.is_empty() => {
                self.notify("Sélectionnez au moins un élément");
            }
            Special::OpenWith => {
                let (tx, rx) = mpsc::channel();
                let ctx = self.ctx.clone();
                std::thread::spawn(move || {
                    let _ = tx.send(OpenWith::new(paths, folder));
                    ctx.request_repaint();
                });
                self.dialog = Some(Dialog::Window(Box::new(Window::Loading(rx))));
            }
            Special::Attributes => {
                self.dialog = Some(Dialog::Window(Box::new(Window::Attributes(
                    Attributes::new(paths),
                ))));
            }
            Special::PasteAs => {
                let Some(data) = self.clipboard.content() else {
                    self.notify("Aucun texte ni image dans le presse-papiers");
                    return;
                };
                let name = match data {
                    Pasted::Text(_) => "Texte collé.txt",
                    Pasted::Image(..) => "Image collée.png",
                };
                let mut path = folder.join(name);
                if path.symlink_metadata().is_ok() {
                    path = jobs::available(&path, "copie");
                }
                self.dialog = Some(Dialog::Window(Box::new(Window::PasteAs(PasteAs {
                    data,
                    folder,
                    name: files::name(&path),
                    first: true,
                }))));
            }
            Special::Send(moving, mode, ask) => {
                if paths.is_empty() {
                    self.notify("Sélectionnez un fichier ou un dossier");
                    return;
                }
                let dest = if self.mode == LayoutMode::Single {
                    folder
                } else {
                    self.panes[1 - p].tab().path.clone()
                };
                let req = Request {
                    filter: Default::default(),
                    op: if moving {
                        Operation::Move
                    } else {
                        Operation::Copy
                    },
                    sources: paths,
                    dest,
                    input: if ask { "*.*".into() } else { String::new() },
                    mode,
                };
                if ask {
                    self.dialog = Some(Dialog::Confirm(req, true));
                } else {
                    self.request_files(req);
                }
            }
        }
    }
    /// Dépôt : `ask` ouvre le menu, comme le bouton droit.
    pub fn drop_files(&mut self, p: usize, files: Vec<PathBuf>, dest: PathBuf, ask: bool) {
        let mut mods = self.ctx.input(|i| i.modifiers);
        if let Some(link) = &mut self.link {
            mods.shift |= std::mem::take(&mut link.moving);
        }
        let mode = self.settings.general.drop;
        if ask || mode == Landing::Ask && !mods.any() {
            let at = self
                .ctx
                .input(|i| i.pointer.latest_pos())
                .unwrap_or_default();
            self.drop_menu = Some(DropMenu {
                files,
                dest,
                at,
                fresh: true,
            });
            return;
        }
        if mods.command && mods.shift {
            self.request_files(Request {
                op: Operation::Symlink,
                sources: files,
                dest,
                ..Default::default()
            });
            return;
        }
        let same = || {
            disk(&dest).is_some_and(|d| {
                files
                    .iter()
                    .all(|f| f.symlink_metadata().is_ok_and(|m| m.dev() == d))
            })
        };
        let moving = mods.shift
            || !mods.command
                && match mode {
                    Landing::Move => true,
                    Landing::Auto => same(),
                    _ => false,
                };
        self.action(p, Action::Transfer(files, dest, moving));
    }
    pub fn drop_menu(&mut self, ctx: &Context) {
        let Some(menu) = &mut self.drop_menu else {
            return;
        };
        let mut chosen = None;
        let area = egui::Area::new(Id::unique("menu de dépôt"))
            .order(egui::Order::Foreground)
            .fixed_pos(menu.at)
            .constrain(true)
            .show(ctx, |ui| {
                egui::Frame::menu(ui.style())
                    .show(ui, |ui| {
                        ui.weak(format!(
                            "{} élément(s) vers {}",
                            menu.files.len(),
                            name(&menu.dest)
                        ));
                        use Operation::*;
                        for (op, label) in [
                            (Copy, "Copier ici"),
                            (Move, "Déplacer ici"),
                            (Symlink, "Créer des liens ici"),
                            (RelativeLink, "Créer des liens relatifs ici"),
                            (HardLink, "Créer des liens physiques ici"),
                        ] {
                            if ui.button(t(label)).clicked() {
                                chosen = Some(op);
                            }
                        }
                        ui.separator();
                        ui.button(t("Annuler")).clicked()
                    })
                    .inner
            });
        let away = !menu.fresh
            && ctx.input(|i| i.pointer.any_pressed())
            && !area.response.contains_pointer();
        menu.fresh = false;
        if chosen.is_none() && !area.inner && !away && !ctx.input(|i| i.key_pressed(Key::Escape)) {
            return;
        }
        let menu = self.drop_menu.take().unwrap();
        if let Some(op) = chosen {
            self.request_files(Request {
                op,
                sources: menu.files,
                dest: menu.dest,
                ..Default::default()
            });
        }
    }
    fn undo_ui(&mut self, ui: &mut Ui, chosen: &mut usize) -> bool {
        ui.set_width(560.);
        ui.heading(t("Annuler une opération"));
        if self.queue.undo.is_empty() {
            ui.label(t("Rien à annuler."));
            return ui.button(t("Fermer")).clicked();
        }
        *chosen = (*chosen).min(self.queue.undo.len() - 1);
        ui.weak(t("La plus récente est en premier. Les remplacements et les suppressions définitives n’y figurent pas."));
        ScrollArea::vertical()
            .id_salt("actions")
            .max_height(170.)
            .show(ui, |ui| {
                for (i, (time, past)) in self.queue.undo.iter().rev().enumerate() {
                    ui.selectable_value(chosen, i, format!("{time}   {}", past.title()));
                }
            });
        ui.separator();
        let at = self.queue.undo.len() - 1 - *chosen;
        let lines = self.queue.undo[at].1.lines();
        for line in lines.iter().take(5) {
            ui.add(Label::new(line).truncate()).on_hover_text(line);
        }
        if lines.len() > 5 {
            ui.label(format!("… et {} autre(s)", lines.len() - 5));
        }
        if matches!(&self.queue.undo[at].1, Past::Moves(l) if l.iter().any(|u| u.created.is_some()))
        {
            ui.weak(t("Les éléments créés iront à la corbeille."));
        }
        let mut close = false;
        ui.horizontal(|ui| {
            if ui.button(t("Annuler cette opération")).clicked() {
                let (_, past) = self.queue.undo.remove(at);
                self.enqueue(past.job());
                close = true;
            }
            close |= ui.button(t("Fermer")).clicked();
        });
        close
    }
    pub fn conflicts(&mut self, ctx: &Context) {
        let c = widgets::Colors::new(self.dark);
        for running in &self.queue.running {
            let p = &running.progress;
            let mut guard = p.conflict.lock().unwrap();
            let Some(conflict) = guard.as_mut().filter(|c| c.answer.is_none()) else {
                continue;
            };
            let thumbs = &mut self.thumbs;
            widgets::modal("conflit").show(ctx, |ui| {
                ui.set_width(600.);
                ui.heading(t("Ce nom existe déjà"));
                ui.label(name(&conflict.to));
                ui.separator();
                let [new, old] = [&conflict.from, &conflict.to].map(|p| Entry::read(p.clone()));
                ui.columns(2, |cols| {
                    for (ui, title, e, other) in [
                        (0, "Nouveau, à copier", &new, &old),
                        (1, "Déjà présent", &old, &new),
                    ]
                    .map(|(i, t, a, b)| (i, t, a, b))
                    .into_iter()
                    .zip(cols.iter_mut())
                    .map(|((_, t, a, b), ui)| (ui, t, a, b))
                    {
                        ui.strong(t(title));
                        let (spot, _) = ui
                            .allocate_exact_size(vec2(ui.available_width(), 130.), Sense::hover());
                        thumbs.draw(ui, spot, e, thumbnails::Style::simple(120), c);
                        let folder = e.path.parent().unwrap_or(&e.path).display().to_string();
                        ui.add(Label::new(&folder).truncate())
                            .on_hover_text(&folder);
                        let mark = |more: bool, text: &str| {
                            if more {
                                format!("  · {text}")
                            } else {
                                String::new()
                            }
                        };
                        if !e.dir {
                            ui.label(format!(
                                "{}{}",
                                size(e.bytes),
                                mark(e.bytes > other.bytes, "plus gros")
                            ));
                        }
                        ui.label(format!(
                            "{}{}",
                            stamp(e.modified),
                            mark(e.modified > other.modified, "plus récent")
                        ));
                    }
                });
                ui.separator();
                ui.checkbox(
                    &mut conflict.all,
                    t("Appliquer ce choix aux conflits suivants de ce lot"),
                );
                let mut answer = None;
                ui.horizontal_wrapped(|ui| {
                    if conflict.merge && ui.button(t("Fusionner")).clicked() {
                        answer = Some(Choice::Merge);
                    }
                    if conflict.backup {
                        for (label, value, hint) in [
                            (
                                "Remplacer",
                                Choice::Replace,
                                "L’ancienne version est perdue.",
                            ),
                            (
                                "Garder le plus récent",
                                Choice::Newer,
                                "Remplace seulement une version plus ancienne.",
                            ),
                            (
                                "Ignorer si identique",
                                Choice::Same,
                                "Compare les contenus. S’ils diffèrent, la question revient.",
                            ),
                            (
                                "Renommer l’ancien",
                                Choice::Backup,
                                "Le fichier présent devient « avant Calypso ».",
                            ),
                        ] {
                            if ui.button(t(label)).on_hover_text(t(hint)).clicked() {
                                answer = Some(value);
                            }
                        }
                    }
                    if ui
                        .button(t("Renommer le nouveau"))
                        .on_hover_text(t(
                            "Garde les deux : le nouveau reçoit « copie » dans son nom.",
                        ))
                        .clicked()
                    {
                        answer = Some(Choice::Both);
                    }
                    if ui.button(t("Ignorer")).clicked() {
                        answer = Some(Choice::Skip);
                    }
                });
                if ui.button(t("Arrêter le lot")).clicked()
                    || ui.input(|i| i.key_pressed(Key::Escape))
                {
                    p.stop.store(true, Relaxed);
                }
                conflict.answer = answer;
            });
            return;
        }
    }
    pub fn start_next(&mut self) {
        let options = &self.settings.general;
        let mut taken = BTreeSet::new();
        let mut alone = false;
        for job in &self.queue.running {
            match &job.disks {
                Some(d) => taken.extend(d.iter().copied()),
                None => alone = true,
            }
        }
        let mut i = 0;
        while i < self.queue.waiting.len() && !alone {
            if !(self.queue.running.is_empty() || options.parallel) {
                return;
            }
            let disks = operations::disks(&self.queue.waiting[i]);
            let free = match &disks {
                Some(d) => d.is_disjoint(&taken),
                None => self.queue.running.is_empty() && i == 0,
            };
            if !free {
                // Un lot suivant ne double jamais celui qui touche au même disque.
                match disks {
                    Some(d) => taken.extend(d),
                    None => alone = true,
                }
                i += 1;
                continue;
            }
            let job = self.queue.waiting.remove(i).unwrap();
            let progress = Arc::new(jobs::Progress {
                ctx: Some(self.ctx.clone()),
                ..Default::default()
            });
            progress.quiet.store(options.unattended, Relaxed);
            progress.verify.store(options.verify_copies, Relaxed);
            progress
                .limit
                .store(options.speed_limit as u64 * 1024 * 1024, Relaxed);
            self.seq += 1;
            let id = self.seq;
            taken.extend(disks.iter().flatten().copied());
            alone = disks.is_none();
            self.queue.running.push(jobs::Running {
                id,
                disks,
                resume: journal::request(&job).cloned(),
                undo: matches!(job, Job::Undo(_) | Job::Untrash(_)),
                label: job.label().into(),
                started: Instant::now(),
                sampled: (Instant::now(), 0),
                progress: progress.clone(),
            });
            self.spawn(move || {
                let failed =
                    "Erreur interne pendant l’opération. Vérifiez le dernier élément traité.";
                let work = std::panic::AssertUnwindSafe(|| job.run(&progress));
                let result = std::panic::catch_unwind(work).unwrap_or_else(|_| Err(failed.into()));
                Event::Done(id, result)
            });
        }
        self.save_journal();
    }
    /// Relève le débit une fois par seconde.
    pub fn sample_speed(&mut self) {
        for job in &mut self.queue.running {
            let (time, before) = job.sampled;
            let elapsed = time.elapsed().as_secs_f64();
            if elapsed < 1. {
                continue;
            }
            let bytes = job.progress.bytes.load(Relaxed);
            let mut speed = job.progress.speed.lock().unwrap();
            speed.push_back((bytes.saturating_sub(before) as f64 / elapsed) as u64);
            if speed.len() > 120 {
                speed.pop_front();
            }
            job.sampled = (Instant::now(), bytes);
        }
    }
    pub fn queue_panel(&mut self, ui: &mut Ui) {
        self.recovery_ui(ui);
        for job in &self.queue.running {
            running_ui(ui, job);
        }
        let options = &mut self.settings.general;
        let before = options.clone();
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut options.parallel, t("En parallèle par disque"))
                .on_hover_text(t("Deux lots avancent ensemble s’ils n’ont aucun disque en commun."));
            ui.checkbox(&mut options.unattended, t("Sans surveillance"))
                .on_hover_text(t("Ne pose aucune question. Les erreurs et les conflits sont réunis à la fin, avec une relance possible. S’applique aux prochains lots."));
            ui.label(t("Débit maximal"));
            ui.add(
                DragValue::new(&mut options.speed_limit)
                    .range(0..=10_000)
                    .custom_formatter(|v, _| if v == 0. { "sans limite".into() } else { format!("{v:.0} Mio/s") }),
            );
        });
        if *options != before {
            for job in &self.queue.running {
                job.progress
                    .limit
                    .store(options.speed_limit as u64 * 1024 * 1024, Relaxed);
            }
            self.dirty = true;
        }
        ui.horizontal_wrapped(|ui| {
            ui.strong(format!("File d’attente ({})", self.queue.waiting.len()));
            if ui
                .add_enabled(
                    !self.queue.waiting.is_empty(),
                    Button::new(t("Vider la file")),
                )
                .clicked()
            {
                self.queue.waiting.clear();
                self.save_journal();
            }
            if ui
                .add_enabled(
                    !self.queue.undo.is_empty(),
                    Button::new(t("Annuler une opération…")),
                )
                .clicked()
            {
                self.pending = Some((self.active, Action::Undo));
            }
            if ui.button(t("Effacer le journal")).clicked() {
                self.queue.log.clear();
                self.save_journal();
            }
        });
        ui.separator();
        let mut change = None;
        let count = self.queue.waiting.len();
        for (i, job) in self.queue.waiting.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.label(format!("{} · {}", i + 1, job.label()));
                for (label, to, on) in [("↑", -1isize, i > 0), ("↓", 1, i + 1 < count)] {
                    if ui.add_enabled(on, Button::new(t(label)).small()).clicked() {
                        change = Some((i, Some(i.saturating_add_signed(to))));
                    }
                }
                if ui.button(t("Retirer")).clicked() {
                    change = Some((i, None));
                }
                if let Some(req) = journal::request(job) {
                    let route = req.summary();
                    ui.add(Label::new(&route).truncate()).on_hover_text(route);
                }
            });
        }
        if let Some((i, to)) = change {
            match to {
                Some(to) => self.queue.waiting.swap(i, to),
                None => drop(self.queue.waiting.remove(i)),
            }
            self.save_journal();
        }
        let mut retry = None;
        for (i, req) in self.queue.failed.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.colored_label(
                    widgets::RED,
                    format!("{} · {} échec(s)", req.op.label(), req.sources.len()),
                );
                if ui.button(t("Relancer")).clicked() {
                    retry = Some((i, true));
                }
                if ui.button(t("Oublier")).clicked() {
                    retry = Some((i, false));
                }
            });
        }
        if let Some((i, again)) = retry {
            let req = self.queue.failed.remove(i);
            if again {
                self.enqueue(Job::Files(req));
            }
        }
        ui.strong(t("Journal"));
        if self.queue.log.is_empty() {
            ui.weak(t("Les opérations terminées apparaîtront ici."));
        }
        for (text, ok) in &self.queue.log {
            if *ok {
                ui.label(t(text));
            } else {
                ui.colored_label(widgets::RED, text);
            }
        }
    }
}
fn running_ui(ui: &mut Ui, job: &jobs::Running) {
    let p = &job.progress;
    let count = p.count.load(Relaxed);
    let done = p.done.load(Relaxed).max(p.cursor.load(Relaxed));
    let bytes = p.bytes.load(Relaxed);
    let total = p.total_bytes.load(Relaxed);
    let speed = p.speed.lock().unwrap().clone();
    // Moyenne des dernières secondes : plus juste que depuis le début.
    let recent = speed.len().min(5);
    let rate = if recent > 0 {
        speed.iter().rev().take(5).sum::<u64>() / recent as u64
    } else {
        (bytes as f64 / job.started.elapsed().as_secs_f64().max(0.1)) as u64
    };
    ui.horizontal_wrapped(|ui| {
        ui.strong(&job.label);
        ui.label(p.status());
        if p.preparing.load(Relaxed) || count == 0 {
            ui.spinner();
        } else {
            ui.label(format!("Élément {} sur {count}", (done + 1).min(count)));
        }
        if total > 0 {
            ui.label(format!("{} / {}", size(bytes), size(total)));
        } else if bytes > 0 {
            ui.label(size(bytes));
        }
        if rate > 0 && !p.paused.load(Relaxed) {
            ui.label(format!("{}/s", size(rate)));
            if total > bytes {
                ui.label(format!("reste {}", duration((total - bytes) / rate)));
            }
        }
        if ui
            .button(if p.paused.load(Relaxed) {
                t("Reprendre")
            } else {
                t("Pause")
            })
            .clicked()
        {
            p.paused.fetch_xor(true, Relaxed);
        }
        if ui.button(t("Arrêter")).clicked() {
            p.stop.store(true, Relaxed);
        }
    });
    let current = p.current.lock().unwrap().clone();
    let route = match &job.resume {
        Some(r) => format!("{current}   →   {}", r.dest.display()),
        None => current,
    };
    ui.add(Label::new(&route).truncate()).on_hover_text(&route);
    if !p.preparing.load(Relaxed) && count > 0 {
        let fraction = p.fraction();
        ui.add(
            ProgressBar::new(fraction)
                .text(format!("{:.0} %", fraction * 100.))
                .desired_height(18.),
        );
    }
    if speed.len() > 2 {
        let top = *speed.iter().max().unwrap();
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.), Sense::hover());
        let step = r.width() / 119.;
        let points: Vec<_> = speed
            .iter()
            .enumerate()
            .map(|(i, v)| {
                let up = *v as f32 / top.max(1) as f32;
                egui::pos2(
                    r.left() + i as f32 * step,
                    r.bottom() - 2. - up * (r.height() - 4.),
                )
            })
            .collect();
        ui.painter()
            .rect_filled(r, 2., widgets::BLUE.gamma_multiply(0.08));
        ui.painter().add(egui::Shape::line(
            points,
            egui::Stroke::new(1.5, widgets::BLUE),
        ));
        ui.painter().text(
            r.right_top() + vec2(-4., 2.),
            egui::Align2::RIGHT_TOP,
            format!("max. {}/s", size(top)),
            egui::FontId::proportional(11.),
            ui.visuals().weak_text_color(),
        );
    }
}
pub fn duration(seconds: u64) -> String {
    match seconds {
        0..60 => format!("{seconds} s"),
        60..3600 => format!("{} min {:02} s", seconds / 60, seconds % 60),
        _ => format!("{} h {:02} min", seconds / 3600, seconds / 60 % 60),
    }
}

/// Fenêtres et transferts réglés, utilisables comme commandes.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Special {
    OpenWith,
    Attributes,
    PasteAs,
    /// Déplacer, réponse aux conflits, demander avant.
    Send(bool, Mode, bool),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_changes_are_checked_against_the_desktop() {
        use std::os::unix::fs::PermissionsExt;
        // Isoler XDG et le faux xdg-mime des autres tests et du vrai bureau.
        if std::env::var_os("CALYPSO_TEST_MIME").is_none() {
            let tmp = tempfile::tempdir().unwrap();
            let tool = tmp.path().join("xdg-mime");
            std::fs::write(&tool, r#"#!/bin/sh
case "$1" in
    default) [ "$2" = ignored.desktop ] || echo "$2 $3" > "$HOME/choice" ;;
    query) read -r app mime < "$HOME/choice" && [ "$2" = default ] && [ "$3" = "$mime" ] && echo "$app" ;;
    *) exit 1 ;;
esac
"#).unwrap();
            std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
            let status = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "operations::tests::default_changes_are_checked_against_the_desktop",
                ])
                .env("CALYPSO_TEST_MIME", "1")
                .env("HOME", tmp.path())
                .env("PATH", tmp.path())
                .status()
                .unwrap();
            assert!(status.success());
            return;
        }
        let mime = "text/x-shellscript";
        set_default(mime, "geany.desktop").unwrap();
        assert!(set_default(mime, "ignored.desktop").is_err());
        assert_eq!(default_app(mime).as_deref(), Some("geany.desktop"));
    }

    fn run(req: Request) -> Result<jobs::Report, String> {
        Job::Files(req).run(&jobs::Progress::default())
    }
    #[test]
    fn masks_and_folder_lists() {
        assert_eq!(masked("photo.jpg", "*-copie.*"), "photo-copie.jpg");
        assert_eq!(masked("photo.jpg", "*.png"), "photo.png");
        assert_eq!(masked("LISEZMOI", "*.*"), "LISEZMOI");
        assert_eq!(masked("a.tar.gz", "*"), "a.tar.gz");
        let list = folder_list("a/b\njour{08..10}").unwrap();
        assert_eq!(
            list,
            ["a/b", "jour08", "jour09", "jour10"].map(PathBuf::from)
        );
        assert!(folder_list("../x").is_err() && folder_list("/x").is_err());
    }
    #[test]
    fn update_modes_links_and_undo() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = (dir.path().join("a"), dir.path().join("b"));
        std::fs::create_dir(&a).unwrap();
        std::fs::create_dir(&b).unwrap();
        let write = |p: PathBuf, text: &str, age: u64| {
            std::fs::write(&p, text).unwrap();
            let t = SystemTime::now() - Duration::from_secs(age);
            std::fs::File::open(&p).unwrap().set_modified(t).unwrap();
        };
        write(a.join("vieux"), "source", 500);
        write(b.join("vieux"), "gardé", 10);
        write(a.join("neuf"), "source", 10);
        write(b.join("neuf"), "ancien", 500);
        write(a.join("seul"), "source", 10);
        let sources: Vec<_> = ["vieux", "neuf", "seul"]
            .iter()
            .map(|n| a.join(n))
            .collect();
        let req = |mode| Request {
            sources: sources.clone(),
            dest: b.clone(),
            mode,
            ..Default::default()
        };
        run(req(Mode::Existing)).unwrap();
        let read = |n| std::fs::read_to_string(b.join(n)).unwrap();
        assert_eq!(
            (read("vieux"), read("neuf")),
            ("gardé".into(), "source".into())
        );
        assert!(!b.join("seul").exists());
        run(req(Mode::Newer)).unwrap();
        assert_eq!(read("seul"), "source");
        // Aucun dossier de travail ne reste.
        assert_eq!(std::fs::read_dir(&b).unwrap().count(), 3);
        let out = run(Request {
            op: Operation::RelativeLink,
            sources: vec![a.join("neuf")],
            dest: b.clone(),
            ..Default::default()
        })
        .unwrap();
        assert_eq!(out.undo.len(), 1);
        let link = b.join("neuf (lien 1)");
        assert_eq!(std::fs::read_link(&link).unwrap(), Path::new("../a/neuf"));
        assert_eq!(std::fs::read(&link).unwrap(), b"source");
        run(Request {
            op: Operation::Delete,
            sources: vec![link.clone()],
            ..Default::default()
        })
        .unwrap();
        assert!(link.symlink_metadata().is_err() && a.join("neuf").exists());
        run(Request {
            op: Operation::Wipe,
            sources: vec![a.clone()],
            ..Default::default()
        })
        .unwrap();
        assert!(!a.exists());
    }
    #[test]
    fn unattended_batches_collect_failures() {
        let dir = tempfile::tempdir().unwrap();
        let b = dir.path().join("b");
        std::fs::create_dir(&b).unwrap();
        for n in ["x", "y"] {
            std::fs::write(dir.path().join(n), n).unwrap();
        }
        std::fs::write(b.join("x"), "déjà").unwrap();
        let progress = jobs::Progress::default();
        progress.quiet.store(true, Relaxed);
        let report = Job::Files(Request {
            sources: vec![dir.path().join("x"), dir.path().join("y")],
            dest: b.clone(),
            ..Default::default()
        })
        .run(&progress)
        .unwrap();
        assert_eq!(report.failed.unwrap().sources, vec![dir.path().join("x")]);
        assert_eq!(std::fs::read(b.join("x")).unwrap(), "déjà".as_bytes());
        assert!(b.join("y").exists());
    }
    #[test]
    fn a_created_file_changed_since_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let report = run(Request {
            op: Operation::Touch,
            dest: dir.path().into(),
            input: "n".into(),
            ..Default::default()
        })
        .unwrap();
        std::thread::sleep(Duration::from_millis(20));
        std::fs::write(dir.path().join("n"), "travail").unwrap();
        assert!(
            Job::Undo(report.undo)
                .run(&jobs::Progress::default())
                .is_err()
        );
        assert!(dir.path().join("n").exists());
    }
    #[test]
    fn dates_and_accounts() {
        assert!(date("31/12/2026 23:59:00").unwrap().is_some());
        assert!(date("").unwrap().is_none() && date("hier").is_err());
        assert_eq!(account("1000", "passwd"), Ok(Some(1000)));
        assert_eq!(account("root", "passwd"), Ok(Some(0)));
    }
}
