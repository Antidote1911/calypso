//! Thèmes d'icônes freedesktop : recherche, rendu en arrière-plan et cache.
use crate::files::{self, Entry};
use crate::launchers::data_dirs;
use crate::mime;
use crate::widgets::{Colors, Icon, rect, rgb};
use eframe::egui::*;
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, mpsc};
use std::{fs, io};

const CAPACITY: usize = 24 * 1024 * 1024;
const MAX_ICONS: usize = 2048;
pub const SMALL: f32 = 16.;

/// Provenance des icônes choisie par l'utilisateur.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Source {
    Calypso,
    #[default]
    System,
    Theme(String),
    /// Du plus important au moins important. Vide : le thème du système.
    Stack(Vec<String>),
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Group {
    Files,
    Bars,
}

type Names = &'static [&'static str];

// ---- Description et recherche -------------------------------------------

type Sections = HashMap<String, HashMap<String, String>>;
fn ini(text: &str) -> Sections {
    let mut all = Sections::new();
    let mut section = String::new();
    for line in text.lines().map(str::trim) {
        if let Some(name) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            section = name.into();
        } else if !line.starts_with(['#', ';'])
            && let Some((key, value)) = line.split_once('=')
        {
            all.entry(section.clone())
                .or_default()
                .insert(key.trim().into(), value.trim().into());
        }
    }
    all
}

#[derive(Clone, Debug, PartialEq)]
enum Fit {
    Fixed,
    Threshold(i32),
    Scalable(i32, i32),
}
#[derive(Clone, Debug)]
struct Folder {
    path: String,
    size: i32,
    scale: i32,
    fit: Fit,
}
impl Folder {
    /// Zéro quand la taille convient, sinon l'écart de la spécification.
    fn distance(&self, size: i32, scale: i32) -> i32 {
        let (low, high) = match self.fit {
            Fit::Fixed => (self.size, self.size),
            Fit::Threshold(t) => (self.size - t, self.size + t),
            Fit::Scalable(min, max) => (min, max),
        };
        if self.scale == scale && (low..=high).contains(&size) {
            return 0;
        }
        let want = size * scale;
        let gap = (low * self.scale - want)
            .max(want - high * self.scale)
            .max(0);
        // Une taille juste à une autre échelle reste moins bonne qu'une exacte.
        gap.max(1)
    }
}

pub struct Theme {
    label: String,
    parents: Vec<String>,
    folders: Vec<Folder>,
    roots: Vec<PathBuf>,
}
impl Theme {
    fn load(bases: &[PathBuf], id: &str) -> Option<Self> {
        if id.is_empty() || id.starts_with('.') || id.contains('/') {
            return None;
        }
        let roots: Vec<_> = bases
            .iter()
            .map(|b| b.join(id))
            .filter(|p| p.is_dir())
            .collect();
        let text = roots
            .iter()
            .find_map(|r| fs::read_to_string(r.join("index.theme")).ok())?;
        let all = ini(&text);
        let head = all.get("Icon Theme")?;
        let list = |key: &str| {
            head.get(key)
                .map(|v| v.split(',').map(str::trim).filter(|s| !s.is_empty()))
                .into_iter()
                .flatten()
                .map(str::to_owned)
        };
        let mut seen = HashSet::new();
        let folders = list("Directories")
            .chain(list("ScaledDirectories"))
            .filter(|d| seen.insert(d.clone()) && !d.split('/').any(|p| p == ".."))
            .filter_map(|path| {
                let f = all.get(&path)?;
                let int = |key: &str| f.get(key).and_then(|v| v.parse::<i32>().ok());
                let size = int("Size")?;
                let fit = match f.get("Type").map(String::as_str) {
                    Some("Fixed") => Fit::Fixed,
                    Some("Scalable") => Fit::Scalable(
                        int("MinSize").unwrap_or(size),
                        int("MaxSize").unwrap_or(size),
                    ),
                    _ => Fit::Threshold(int("Threshold").unwrap_or(2)),
                };
                Some(Folder {
                    size,
                    scale: int("Scale").unwrap_or(1).max(1),
                    fit,
                    path,
                })
            })
            .collect();
        Some(Self {
            label: head.get("Name").cloned().unwrap_or_else(|| id.into()),
            parents: list("Inherits").collect(),
            folders,
            roots,
        })
    }
    fn find(&self, order: &[usize], name: &str) -> Option<PathBuf> {
        order.iter().find_map(|&i| {
            self.roots.iter().find_map(|root| {
                let dir = root.join(&self.folders[i].path);
                ["svg", "png"]
                    .iter()
                    .map(|ext| dir.join(format!("{name}.{ext}")))
                    .find(|p| p.is_file())
            })
        })
    }
}

/// Dossiers contenant des thèmes, le plus prioritaire en premier.
fn bases() -> Vec<PathBuf> {
    let mut bases: Vec<_> = dirs::home_dir()
        .map(|h| h.join(".icons"))
        .into_iter()
        .collect();
    bases.extend(data_dirs().into_iter().map(|d| d.join("icons")));
    bases
}

#[derive(Default)]
pub struct Library {
    bases: Vec<PathBuf>,
    pixmaps: Vec<PathBuf>,
    themes: HashMap<String, Option<Theme>>,
    orders: HashMap<(String, i32, i32), Vec<usize>>,
}
impl Library {
    pub fn system() -> Self {
        Self {
            pixmaps: data_dirs().into_iter().map(|d| d.join("pixmaps")).collect(),
            bases: bases(),
            ..Default::default()
        }
    }
    fn theme(&mut self, id: &str) -> Option<&Theme> {
        if !self.themes.contains_key(id) {
            self.themes.insert(id.into(), Theme::load(&self.bases, id));
        }
        self.themes[id].as_ref()
    }
    /// Le thème, ses parents en profondeur, puis `hicolor`. Les cycles s'arrêtent.
    fn chain(&mut self, id: &str) -> Vec<String> {
        let mut out: Vec<String> = vec![];
        // Une pile tient dans un seul nom, un jeu par ligne.
        let mut stack: Vec<_> = id.split('\n').rev().map(str::to_owned).collect();
        while let Some(id) = stack.pop() {
            if id == "hicolor" || out.contains(&id) || out.len() >= 32 {
                continue;
            }
            if let Some(theme) = self.theme(&id) {
                stack.extend(theme.parents.iter().rev().cloned());
                out.push(id);
            }
        }
        if self.theme("hicolor").is_some() {
            out.push("hicolor".into());
        }
        out
    }
    /// Comme GTK, on épuise les noms dans un thème avant de passer à son parent.
    pub fn find(&mut self, id: &str, names: &[String], size: i32, scale: i32) -> Option<PathBuf> {
        for id in self.chain(id) {
            let theme = self.themes[&id].as_ref()?;
            let order = self
                .orders
                .entry((id.clone(), size, scale))
                .or_insert_with(|| {
                    let mut order: Vec<_> = (0..theme.folders.len()).collect();
                    order.sort_by_key(|&i| {
                        let f = &theme.folders[i];
                        // À égalité, réduire une grande image vaut mieux qu'agrandir.
                        (f.distance(size, scale), f.size * f.scale < size * scale)
                    });
                    order
                });
            if let Some(path) = names.iter().find_map(|name| theme.find(order, name)) {
                return Some(path);
            }
        }
        None
    }
    fn loose(&self, name: &str) -> Option<PathBuf> {
        self.bases.iter().chain(&self.pixmaps).find_map(|dir| {
            ["svg", "png"]
                .iter()
                .map(|ext| dir.join(format!("{name}.{ext}")))
                .find(|p| p.is_file())
        })
    }
    fn names(&mut self, id: &str) -> Vec<(String, String)> {
        const KINDS: [(&str, &str); 7] = [
            ("app", "Applications"),
            ("action", "Actions"),
            ("place", "Emplacements"),
            ("mime", "Types de fichiers"),
            ("device", "Périphériques"),
            ("status", "États"),
            ("emblem", "Emblèmes"),
        ];
        let mut found = BTreeMap::new();
        let mut seen = HashSet::new();
        for id in self.chain(id) {
            let Some(theme) = self.theme(&id) else {
                continue;
            };
            for folder in &theme.folders {
                let path = folder.path.to_lowercase();
                let kind = KINDS
                    .iter()
                    .find(|(key, _)| path.contains(key))
                    .map_or("Autres", |k| k.1);
                for root in &theme.roots {
                    let dir = root.join(&folder.path);
                    // Beaucoup de thèmes pointent plusieurs tailles vers un dossier.
                    let real = dir.canonicalize().unwrap_or_else(|_| dir.clone());
                    if !seen.insert(real) {
                        continue;
                    }
                    for item in fs::read_dir(&dir).into_iter().flatten().flatten() {
                        let name = item.file_name();
                        let name = name.to_string_lossy();
                        if let Some(name) = name
                            .strip_suffix(".svg")
                            .or_else(|| name.strip_suffix(".png"))
                            .filter(|n| !n.ends_with("-symbolic"))
                        {
                            found.entry(name.to_owned()).or_insert(kind);
                        }
                    }
                }
            }
        }
        found.into_iter().map(|(n, k)| (n, k.into())).collect()
    }
    /// Thèmes utilisables pour un gestionnaire de fichiers, sans les curseurs.
    pub fn installed(&self) -> Vec<(String, String)> {
        let mut found = BTreeMap::new();
        for base in &self.bases {
            for item in fs::read_dir(base).into_iter().flatten().flatten() {
                let id = item.file_name().to_string_lossy().into_owned();
                if id == "hicolor" || found.contains_key(&id) {
                    continue;
                }
                let Some(theme) = Theme::load(&self.bases, &id) else {
                    continue;
                };
                let useful = theme.folders.iter().any(|f| {
                    let p = f.path.to_lowercase();
                    p.contains("places") || p.contains("mimetypes") || p.contains("actions")
                });
                if useful {
                    found.insert(id, theme.label);
                }
            }
        }
        let mut list: Vec<_> = found.into_iter().collect();
        list.sort_by_key(|(id, label)| (label.to_lowercase(), id.clone()));
        list
    }
}

/// Première valeur désignant un thème réellement installé.
fn active_theme(library: &mut Library) -> String {
    let run = |program: &str, args: &[&str]| {
        let out = Command::new(program).args(args).output().ok()?;
        let text = String::from_utf8(out.stdout).ok()?;
        out.status
            .success()
            .then(|| text.trim().trim_matches(['\'', '"']).to_owned())
    };
    let config = |file: &str, section: &str, key: &str| {
        let text = fs::read_to_string(dirs::config_dir()?.join(file)).ok()?;
        ini(&text).get(section)?.get(key).cloned()
    };
    let desktop = std::env::var("XDG_CURRENT_DESKTOP")
        .unwrap_or_default()
        .to_uppercase();
    let kde = || config("kdeglobals", "Icons", "Theme");
    let gtk = || {
        ["gtk-4.0/settings.ini", "gtk-3.0/settings.ini"]
            .iter()
            .find_map(|f| config(f, "Settings", "gtk-icon-theme-name"))
    };
    let gnome = || {
        run(
            "gsettings",
            &["get", "org.gnome.desktop.interface", "icon-theme"],
        )
    };
    let mut candidates = vec![];
    if desktop.contains("KDE") {
        candidates.push(kde());
    } else if desktop.contains("XFCE") {
        candidates.push(run(
            "xfconf-query",
            &["-c", "xsettings", "-p", "/Net/IconThemeName"],
        ));
    }
    let setting = gnome();
    // Hors de GNOME, « Adwaita » est souvent la valeur jamais réglée.
    if setting.as_deref() == Some("Adwaita") && !desktop.contains("GNOME") {
        candidates.push(gtk());
        candidates.push(kde());
    }
    candidates.extend([setting, gtk(), kde()]);
    candidates.push(Some("Adwaita".into()));
    candidates
        .into_iter()
        .flatten()
        .find(|id| library.theme(id).is_some())
        .unwrap_or_else(|| "hicolor".into())
}

// ---- Rendu ----------------------------------------------------------------

fn hex(c: Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())
}
/// Remplace la couleur de texte prévue par les thèmes qui suivent les couleurs
/// du bureau. Sans cela, une icône pour fond sombre disparaît sur fond clair.
fn recolor(xml: &str, tint: Color32) -> String {
    let mut out = String::with_capacity(xml.len());
    let mut rest = xml;
    while let Some(i) = rest.find(".ColorScheme-Text") {
        let after = i + ".ColorScheme-Text".len();
        let tail = &rest[after..];
        let body = tail.trim_start();
        match (body.starts_with('{'), tail.find('}')) {
            (true, Some(end)) => {
                out.push_str(&rest[..after]);
                out.push_str(&format!(" {{ color:{}; }}", hex(tint)));
                rest = &tail[end + 1..];
            }
            _ => {
                out.push_str(&rest[..after]);
                rest = tail;
            }
        }
    }
    out.push_str(rest);
    out
}
fn render(path: &Path, edge: u32, tint: Color32) -> io::Result<ColorImage> {
    if path.metadata()?.len() > 2_000_000 {
        return Err(io::Error::other("Icône trop volumineuse"));
    }
    let symbolic = path
        .file_stem()
        .is_some_and(|s| s.to_string_lossy().ends_with("-symbolic"));
    let mut image = if path.extension().is_some_and(|e| e == "svg") {
        files::vector(&recolor(&fs::read_to_string(path)?, tint), edge)?
    } else {
        files::picture(path, edge)?
    };
    if symbolic {
        for p in image.pixels_mut() {
            *p = tint.gamma_multiply(f32::from(p.a()) / 255.);
        }
    }
    Ok(image)
}

// ---- Service d'affichage --------------------------------------------------

#[derive(Clone, PartialEq, Eq, Hash)]
enum What {
    Names(Names),
    Mime(&'static str),
    App(Arc<str>),
}
#[derive(Clone, PartialEq, Eq, Hash)]
struct Key {
    what: What,
    theme: Arc<str>,
    symbolic: bool,
    /// Taille logique, échelle de l'écran et pixels réels.
    size: i32,
    scale: i32,
    px: u32,
    tint: Color32,
}
enum Request {
    Icon(Key),
    Detect,
    List,
    Names,
    Reset,
}
enum Answer {
    Icon(Key, Option<ColorImage>),
    Active(String),
    List(Vec<(String, String)>),
    Names(Vec<(String, String)>),
}

fn resolve(library: &mut Library, key: &Key) -> Option<PathBuf> {
    let names: Vec<String> = match &key.what {
        What::Names(names) => names.iter().map(|s| s.to_string()).collect(),
        What::Mime(mime) => mime::shared().icon_names(mime),
        What::App(name) => {
            if Path::new(&**name).is_absolute() {
                return Some(PathBuf::from(&**name)).filter(|p| p.is_file());
            }
            if name.is_empty() || name.contains('/') {
                return None;
            }
            let name = [".png", ".svg", ".xpm"]
                .iter()
                .find_map(|ext| name.strip_suffix(ext))
                .unwrap_or(name);
            let names = [name.to_owned()];
            return library
                .find(&key.theme, &names, key.size, key.scale)
                .or_else(|| library.loose(name));
        }
    };
    let drawn = names.iter().map(|n| format!("{n}-symbolic"));
    if key.symbolic {
        // Les thèmes récents ne fournissent les actions qu'en version symbolique.
        let all: Vec<_> = names.iter().cloned().chain(drawn).collect();
        library.find(&key.theme, &all, key.size, key.scale)
    } else {
        library
            .find(&key.theme, &names, key.size, key.scale)
            .or_else(|| {
                let drawn: Vec<_> = drawn.collect();
                library.find(&key.theme, &drawn, key.size, key.scale)
            })
    }
}

fn work(rx: mpsc::Receiver<Request>, tx: mpsc::Sender<Answer>, ctx: Context) {
    let mut library = Library::system();
    for request in rx {
        let answer = match request {
            Request::Reset => {
                library = Library::system();
                continue;
            }
            Request::Detect => Answer::Active(active_theme(&mut library)),
            Request::List => Answer::List(library.installed()),
            Request::Names => {
                let id = active_theme(&mut library);
                Answer::Names(library.names(&id))
            }
            Request::Icon(key) => {
                let image =
                    resolve(&mut library, &key).and_then(|p| render(&p, key.px, key.tint).ok());
                Answer::Icon(key, image)
            }
        };
        if tx.send(answer).is_err() {
            return;
        }
        ctx.request_repaint();
    }
}

enum State {
    Waiting,
    Missing,
    Ready(TextureHandle),
}
struct Slot {
    state: State,
    bytes: usize,
    used: u64,
}
struct Service {
    tx: mpsc::Sender<Request>,
    rx: mpsc::Receiver<Answer>,
    cache: HashMap<Key, Slot>,
    bytes: usize,
    frame: u64,
    files: Source,
    bars: Source,
    active: Option<Arc<str>>,
    installed: Vec<(String, String)>,
    names: Option<Vec<(String, String)>>,
    special: HashMap<PathBuf, Names>,
    /// Icônes choisies pour certains dossiers.
    imposed: HashMap<PathBuf, Arc<str>>,
}
thread_local! {
    // Absent dans les tests : les icônes dessinées servent alors de repli.
    static SERVICE: RefCell<Option<Service>> = const { RefCell::new(None) };
}

#[derive(PartialEq, Eq, Debug)]
enum Drawn {
    /// Affichée, ou en cours de chargement.
    Yes,
    No,
}

impl Service {
    fn new(ctx: &Context, files: Source, bars: Source) -> Self {
        let (tx, requests) = mpsc::channel();
        let (answers, rx) = mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || work(requests, answers, ctx));
        let _ = tx.send(Request::Detect);
        let mut special = HashMap::new();
        for (path, names) in [
            (dirs::desktop_dir(), &["user-desktop", "folder"] as Names),
            (dirs::document_dir(), &["folder-documents", "folder"]),
            (
                dirs::download_dir(),
                &["folder-download", "folder-downloads", "folder"],
            ),
            (
                dirs::picture_dir(),
                &["folder-pictures", "folder-images", "folder"],
            ),
            (
                dirs::audio_dir(),
                &["folder-music", "folder-sound", "folder"],
            ),
            (
                dirs::video_dir(),
                &["folder-videos", "folder-video", "folder"],
            ),
            (
                dirs::public_dir(),
                &["folder-publicshare", "folder-public", "folder"],
            ),
            (dirs::template_dir(), &["folder-templates", "folder"]),
            (dirs::home_dir(), &["user-home", "folder-home", "folder"]),
        ] {
            // L'accueil passe en dernier : un dossier XDG absent y renvoie souvent.
            if let Some(path) = path {
                special.insert(path, names);
            }
        }
        Self {
            imposed: HashMap::new(),
            tx,
            rx,
            cache: HashMap::new(),
            bytes: 0,
            frame: 0,
            files,
            bars,
            active: None,
            installed: vec![],
            names: None,
            special,
        }
    }
    fn tick(&mut self, ctx: &Context) {
        self.frame += 1;
        // L'état seul ne suffit pas : une fenêtre réduite ne dessine plus, et sa
        // perte de focus passerait inaperçue.
        if ctx.input(|i| i.events.contains(&Event::WindowFocused(true))) {
            // Le thème a pu changer dans les réglages du bureau.
            let _ = self.tx.send(Request::Detect);
        }
        while let Ok(answer) = self.rx.try_recv() {
            match answer {
                Answer::Active(id) => self.active = Some(id.into()),
                Answer::List(list) => self.installed = list,
                Answer::Names(list) => self.names = Some(list),
                Answer::Icon(key, image) => {
                    let bytes = image.as_ref().map_or(0, |i| i.pixels().len() * 4);
                    let state = image.map_or(State::Missing, |i| {
                        State::Ready(ctx.load_texture("icone", i, TextureOptions::LINEAR))
                    });
                    self.trim(bytes);
                    self.bytes += bytes;
                    let slot = Slot {
                        state,
                        bytes,
                        used: self.frame,
                    };
                    if let Some(old) = self.cache.insert(key, slot) {
                        self.bytes -= old.bytes;
                    }
                }
            }
        }
    }
    fn trim(&mut self, more: usize) {
        while self.bytes + more > CAPACITY || self.cache.len() >= MAX_ICONS {
            let old = self
                .cache
                .iter()
                .filter(|(_, s)| !matches!(s.state, State::Waiting))
                .min_by_key(|(_, s)| s.used)
                .map(|(k, _)| k.clone());
            let Some(old) = old else {
                return;
            };
            self.bytes -= self.cache.remove(&old).unwrap().bytes;
        }
    }
    fn paint(
        &mut self,
        ui: &Ui,
        center: Pos2,
        side: f32,
        what: What,
        source: &Source,
        look: (bool, Color32),
    ) -> Drawn {
        let theme = match source {
            Source::Calypso => return Drawn::No,
            Source::System => match &self.active {
                Some(id) => id.clone(),
                None => return Drawn::Yes,
            },
            Source::Theme(id) => id.as_str().into(),
            Source::Stack(ids) => {
                let Some(active) = &self.active else {
                    return Drawn::Yes;
                };
                let ids: Vec<&str> = ids
                    .iter()
                    .map(|i| if i.is_empty() { active } else { i.as_str() })
                    .collect();
                ids.join("\n").into()
            }
        };
        let ppp = ui.ctx().pixels_per_point();
        let key = Key {
            what,
            theme,
            symbolic: look.0,
            size: side.round() as i32,
            scale: (ppp - 0.01).ceil().max(1.) as i32,
            px: (side * ppp).round().max(1.) as u32,
            tint: look.1,
        };
        let Some(slot) = self.cache.get_mut(&key) else {
            let _ = self.tx.send(Request::Icon(key.clone()));
            let slot = Slot {
                state: State::Waiting,
                bytes: 0,
                used: self.frame,
            };
            self.cache.insert(key, slot);
            return Drawn::Yes;
        };
        slot.used = self.frame;
        match &slot.state {
            State::Waiting => Drawn::Yes,
            State::Missing => Drawn::No,
            State::Ready(texture) => {
                // Alignée sur les pixels de l'écran, l'icône reste nette.
                let [w, h] = texture.resolution().map(|n| n as f32);
                let zoom = (key.px as f32 / w.max(h)).min(if side > 24. { 2. } else { 99. });
                let size = vec2(w, h) * zoom / ppp;
                let min = center - size / 2.;
                let min = pos2((min.x * ppp).round() / ppp, (min.y * ppp).round() / ppp);
                ui.painter().image(
                    texture.id(),
                    Rect::from_min_size(min, size),
                    rect(0., 0., 1., 1.),
                    Color32::WHITE,
                );
                Drawn::Yes
            }
        }
    }
    fn source(&self, group: Group) -> Source {
        match group {
            Group::Files => self.files.clone(),
            Group::Bars => self.bars.clone(),
        }
    }
}

fn with<R>(f: impl FnOnce(&mut Service) -> R) -> Option<R> {
    SERVICE.with_borrow_mut(|s| s.as_mut().map(f))
}

pub fn start(ctx: &Context, files: &Source, bars: &Source) {
    let service = Service::new(ctx, files.clone(), bars.clone());
    SERVICE.with_borrow_mut(|s| *s = Some(service));
}
pub fn configure(files: &Source, bars: &Source) {
    with(|s| {
        s.files = files.clone();
        s.bars = bars.clone();
    });
}
pub fn tick(ctx: &Context) {
    with(|s| s.tick(ctx));
}
/// Relire les thèmes, par exemple après l'installation ou la mise à jour de l'un.
pub fn refresh() {
    with(|s| {
        s.cache.clear();
        s.bytes = 0;
        let _ = s.tx.send(Request::Reset);
        let _ = s.tx.send(Request::Detect);
    });
}
pub fn request_list() {
    with(|s| {
        let _ = s.tx.send(Request::List);
    });
}
/// Icônes du thème actif et de ses parents : nom et catégorie.
pub fn request_names() {
    with(|s| {
        s.names = None;
        let _ = s.tx.send(Request::Names);
    });
}
pub fn take_names() -> Option<Vec<(String, String)>> {
    with(|s| s.names.take()).flatten()
}
pub fn installed() -> Vec<(String, String)> {
    with(|s| s.installed.clone()).unwrap_or_default()
}
pub fn active() -> Option<String> {
    with(|s| s.active.as_deref().map(str::to_owned)).flatten()
}

/// Crée dans le dossier personnel un jeu presque vide, à compléter.
pub fn skeleton() -> io::Result<PathBuf> {
    let base = dirs::data_dir()
        .ok_or_else(|| io::Error::other("Dossier personnel introuvable"))?
        .join("icons");
    fs::create_dir_all(&base)?;
    skeleton_in(&base)
}
fn skeleton_in(base: &Path) -> io::Result<PathBuf> {
    let mut n = 1;
    let dir = loop {
        let dir = base.join(format!("Mon-jeu-{n}"));
        match fs::create_dir(&dir) {
            Ok(()) => break dir,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists && n < 1000 => n += 1,
            Err(e) => return Err(e),
        }
    };
    let kinds = ["actions", "places", "mimetypes", "devices", "apps"];
    let mut index = format!(
        "[Icon Theme]\nName=Mon jeu {n}\nComment=À compléter\nInherits=hicolor\nDirectories={}\n",
        kinds.map(|k| format!("scalable/{k}")).join(",")
    );
    for kind in kinds {
        fs::create_dir_all(dir.join("scalable").join(kind))?;
        index.push_str(&format!(
            "\n[scalable/{kind}]\nSize=48\nMinSize=8\nMaxSize=512\nType=Scalable\n"
        ));
    }
    fs::write(dir.join("index.theme"), index)?;
    fs::write(
        dir.join("LISEZ-MOI.txt"),
        "Déposez vos images SVG ou PNG dans « scalable », par exemple :\n\
         places/folder.svg, places/user-home.svg, mimetypes/image-x-generic.svg,\n\
         mimetypes/application-pdf.svg, actions/edit-copy.svg, actions/edit-delete.svg.\n\
         Une icône absente est prise dans le jeu suivant de la pile.\n\
         F5 dans Calypso relit les images.\n",
    )?;
    Ok(dir)
}

fn names(kind: Icon) -> Names {
    use Icon::*;
    match kind {
        None | Menu => &[],
        Folder => &["folder"],
        New => &["folder-new"],
        File => &["text-x-generic"],
        Copy => &["edit-copy"],
        Move => &["edit-move", "transform-move", "go-jump"],
        Trash => &["user-trash", "edit-delete"],
        Rename => &["edit-rename", "document-edit"],
        Info => &["document-properties", "dialog-information"],
        Compare => &["folder-sync", "document-compare", "kompare", "vcs-diff"],
        Home => &["user-home", "go-home"],
        Star => &["bookmarks", "starred", "emblem-favorite"],
        Drive => &["drive-harddisk"],
        Picture => &["image-x-generic"],
        Video => &["video-x-generic"],
        Play => &["media-playback-start"],
        Pause => &["media-playback-pause"],
        Details => &["view-list-details", "view-list"],
        Tiles => &["view-list-icons", "view-grid"],
        Tree => &["view-list-tree", "sidebar-show"],
        Split => &["view-split-left-right", "view-dual"],
        Stack => &["view-split-top-bottom"],
        Viewer => &["view-preview", "document-preview"],
        Hidden => &["view-hidden", "view-conceal"],
        Back => &["go-previous"],
        Next => &["go-next"],
        Up => &["go-up"],
        Reload => &["view-refresh"],
        Find => &["edit-find"],
        Close => &["window-close"],
        Plus => &["list-add"],
        Terminal => &["utilities-terminal"],
        Link => &["insert-link", "emblem-symbolic-link"],
    }
}
fn ink(ui: &Ui) -> Color32 {
    Colors::new(ui.visuals().dark_mode).text
}

/// Dessine une icône de Calypso dans le thème choisi. Faux : utiliser le repli.
pub fn draw(ui: &Ui, center: Pos2, kind: Icon, group: Group) -> bool {
    draw_at(ui, center, kind, group, SMALL)
}
pub fn draw_at(ui: &Ui, center: Pos2, kind: Icon, group: Group, side: f32) -> bool {
    match kind {
        Icon::None => return true,
        // Simple flèche de menu, sans équivalent dans les thèmes.
        Icon::Menu => return false,
        _ => {}
    }
    let look = (group == Group::Bars, ink(ui));
    with(|s| {
        let source = s.source(group);
        s.paint(ui, center, side, What::Names(names(kind)), &source, look) == Drawn::Yes
    })
    .unwrap_or(false)
}
/// Première icône trouvée parmi ces noms, pour un menu.
pub fn named(ui: &Ui, center: Pos2, names: &'static [&'static str]) -> bool {
    let look = (true, ink(ui));
    with(|s| {
        let source = s.source(Group::Bars);
        s.paint(ui, center, SMALL, What::Names(names), &source, look) == Drawn::Yes
    })
    .unwrap_or(false)
}
/// Bouton posé sur le bandeau coloré d'un volet : une icône d'une seule couleur,
/// claire au repos, sombre quand le survol éclaircit le fond.
pub fn band(ui: &Ui, center: Pos2, kind: Icon, lit: bool) -> bool {
    let names = match kind {
        Icon::Home => &["go-home"] as Names,
        Icon::Compare => &["exchange-positions", "object-flip-horizontal"],
        _ => names(kind),
    };
    let tint = if lit { ink(ui) } else { Color32::WHITE };
    with(|s| {
        let source = s.bars.clone();
        s.paint(ui, center, SMALL, What::Names(names), &source, (true, tint)) == Drawn::Yes
    })
    .unwrap_or(false)
}
pub fn impose(list: &std::collections::BTreeMap<PathBuf, String>) {
    with(|s| {
        s.imposed = list
            .iter()
            .map(|(p, i)| (p.clone(), i.as_str().into()))
            .collect();
    });
}
/// Dossier, avec l'icône propre à Images, Musique et aux autres dossiers XDG.
pub fn folder(ui: &Ui, center: Pos2, side: f32, path: &Path) -> bool {
    let look = (false, ink(ui));
    with(|s| {
        if let Some(icon) = s.imposed.get(path) {
            let what = What::App(icon.clone());
            let source = match &s.files {
                Source::Calypso => Source::System,
                other => other.clone(),
            };
            if s.paint(ui, center, side, what, &source, look) == Drawn::Yes {
                return true;
            }
        }
        let names = s.special.get(path).copied().unwrap_or(&["folder"]);
        let source = s.files.clone();
        s.paint(ui, center, side, What::Names(names), &source, look) == Drawn::Yes
    })
    .unwrap_or(false)
}
/// La taille suit la place disponible, par tailles courantes des thèmes.
pub fn large(room: Vec2) -> f32 {
    [256., 128., 96., 64., 48.]
        .into_iter()
        .find(|s| *s <= room.min_elem())
        .unwrap_or(32.)
}
fn kind_of(e: &Entry) -> What {
    let db = mime::shared();
    if let Some(mime) = db.of(&e.name, &e.key) {
        What::Mime(mime)
    } else if e.mode.as_bytes().get(2) == Some(&b'x') && !e.link {
        What::Names(&["application-x-executable", "text-x-script"])
    } else {
        What::Names(&["text-x-generic", "unknown"])
    }
}
pub fn entry(ui: &Ui, center: Pos2, side: f32, e: &Entry) -> bool {
    let drawn = if e.dir {
        folder(ui, center, side, &e.path)
    } else {
        let look = (false, ink(ui));
        with(|s| {
            let source = s.files.clone();
            s.paint(ui, center, side, kind_of(e), &source, look) == Drawn::Yes
        })
        .unwrap_or(false)
    };
    if drawn && e.link {
        // Petite flèche, dessinée ici pour rester lisible à 16 px.
        let s = (side * 0.45).clamp(7., 20.);
        let r = Rect::from_min_size(
            pos2(center.x - side / 2., center.y + side / 2. - s),
            Vec2::splat(s),
        );
        let p = ui.painter();
        p.rect(
            r,
            1.,
            Color32::WHITE,
            Stroke::new(1., rgb(0x6b7680)),
            StrokeKind::Inside,
        );
        let at = |x: f32, y: f32| r.min + vec2(x, y) * s;
        let line = Stroke::new((s / 7.).max(1.), rgb(0x1c62b0));
        p.line_segment([at(0.28, 0.72), at(0.7, 0.3)], line);
        p.line_segment([at(0.4, 0.3), at(0.7, 0.3)], line);
        p.line_segment([at(0.7, 0.3), at(0.7, 0.6)], line);
    }
    drawn
}
/// Icône d'une application. Elle suit toujours un thème, même avec les icônes
/// dessinées par Calypso pour les fichiers.
pub fn app(ui: &Ui, center: Pos2, side: f32, name: &str) -> bool {
    with(|s| {
        let source = match &s.files {
            Source::Calypso => Source::System,
            other => other.clone(),
        };
        let look = (false, ink(ui));
        s.paint(ui, center, side, What::App(name.into()), &source, look) == Drawn::Yes
    })
    .unwrap_or(false)
}

/// Aperçu d'une source avant de l'appliquer.
pub fn preview(ui: &mut Ui, source: &Source, group: Group) {
    let kinds: &[Icon] = match group {
        Group::Files => &[Icon::Folder, Icon::Home, Icon::Drive],
        Group::Bars => &[
            Icon::Copy,
            Icon::Move,
            Icon::Rename,
            Icon::New,
            Icon::Trash,
            Icon::Compare,
            Icon::Info,
            Icon::Find,
            Icon::Details,
            Icon::Split,
        ],
    };
    let mimes: &[&'static str] = match group {
        Group::Files => &[
            "text/plain",
            "image/png",
            "audio/mpeg",
            "video/mp4",
            "application/pdf",
            "application/zip",
            "text/x-python",
        ],
        Group::Bars => &[],
    };
    let count = kinds.len()
        + if *source == Source::Calypso {
            3
        } else {
            mimes.len()
        };
    let (area, _) = ui.allocate_exact_size(vec2(count as f32 * 24., 22.), Sense::hover());
    let mut center = area.left_center() + vec2(12., 0.);
    for &kind in kinds {
        let look = (group == Group::Bars, ink(ui));
        let what = What::Names(names(kind));
        let done = with(|s| s.paint(ui, center, SMALL, what, source, look) == Drawn::Yes);
        if done != Some(true) {
            crate::widgets::drawn(ui, center, kind);
        }
        center.x += 24.;
    }
    if group == Group::Files && *source == Source::Calypso {
        for kind in [Icon::File, Icon::Picture, Icon::Video] {
            crate::widgets::drawn(ui, center, kind);
            center.x += 24.;
        }
        return;
    }
    for &mime in mimes {
        let look = (false, ink(ui));
        let done = with(|s| s.paint(ui, center, SMALL, What::Mime(mime), source, look));
        if done != Some(Drawn::Yes) {
            crate::widgets::drawn(ui, center, Icon::File);
        }
        center.x += 24.;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(base: &Path, file: &str, text: &str) {
        let path = base.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    fn library(base: &Path) -> Library {
        Library {
            bases: vec![base.join("moi"), base.join("sys")],
            pixmaps: vec![base.join("pixmaps")],
            ..Default::default()
        }
    }
    fn found(lib: &mut Library, theme: &str, names: &[&str], size: i32, scale: i32) -> String {
        let names: Vec<_> = names.iter().map(|s| s.to_string()).collect();
        lib.find(theme, &names, size, scale)
            .map(|p| {
                let mut parts: Vec<_> = p.iter().rev().take(4).collect();
                parts.reverse();
                parts
                    .iter()
                    .map(|s| s.to_string_lossy())
                    .collect::<Vec<_>>()
                    .join("/")
            })
            .unwrap_or_default()
    }

    #[test]
    fn inheritance_layouts_sizes_and_cycles() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        // Deux rangements opposés, un parent absent et un cycle A → B → A.
        put(
            d,
            "sys/A/index.theme",
            "[Icon Theme]\nName=Le A\nInherits=absent,B\nDirectories=16x16/places,48x48/places,16x16@2x/places\n\
             [16x16/places]\nSize=16\nType=Fixed\n[48x48/places]\nSize=48\n[16x16@2x/places]\nSize=16\nScale=2\n",
        );
        put(
            d,
            "sys/B/index.theme",
            "[Icon Theme]\nName=B\nInherits=A,hicolor\nDirectories=mimetypes/s\n\
             [mimetypes/s]\nSize=64\nType=Scalable\nMinSize=8\nMaxSize=512\n",
        );
        put(
            d,
            "sys/hicolor/index.theme",
            "[Icon Theme]\nName=H\nDirectories=32/apps\n[32/apps]\nSize=32\n",
        );
        for f in [
            "sys/A/16x16/places/folder.png",
            "sys/A/48x48/places/folder.svg",
            "sys/A/16x16@2x/places/folder.png",
            "sys/A/16x16/places/general.svg",
            "sys/B/mimetypes/s/precis.svg",
            "sys/B/mimetypes/s/folder.svg",
            "sys/hicolor/32/apps/app.png",
            "pixmaps/vieux.png",
        ] {
            put(d, f, "");
        }
        let mut lib = library(d);
        assert_eq!(lib.chain("A"), ["A", "B", "hicolor"]);
        let l = &mut lib;
        assert_eq!(
            found(l, "A", &["folder"], 16, 1),
            "A/16x16/places/folder.png"
        );
        assert_eq!(
            found(l, "A", &["folder"], 16, 2),
            "A/16x16@2x/places/folder.png"
        );
        assert_eq!(
            found(l, "A", &["folder"], 96, 1),
            "A/48x48/places/folder.svg"
        );
        assert_eq!(
            found(l, "A", &["precis"], 16, 1),
            "B/mimetypes/s/precis.svg"
        );
        // Un nom général du thème actif passe avant un nom précis du parent.
        assert_eq!(
            found(l, "A", &["precis", "general"], 16, 1),
            "A/16x16/places/general.svg"
        );
        assert_eq!(found(l, "A", &["app"], 16, 1), "hicolor/32/apps/app.png");
        assert_eq!(
            found(l, "inconnu", &["app"], 16, 1),
            "hicolor/32/apps/app.png"
        );
        assert_eq!(found(l, "A", &["rien"], 16, 1), "");
        assert!(l.loose("vieux").is_some());
        assert!(Theme::load(&l.bases, "../sys/A").is_none());
        let ids: Vec<_> = l.installed().into_iter().map(|(id, _)| id).collect();
        assert_eq!(ids, ["B", "A"]);
        // Une surcharge personnelle du même thème est prioritaire.
        put(d, "moi/A/16x16/places/folder.png", "");
        let path = library(d).find("A", &["folder".into()], 16, 1).unwrap();
        assert!(path.starts_with(d.join("moi")));
    }

    #[test]
    fn stacks_follow_their_order() {
        let base = tempfile::tempdir().unwrap();
        let first = skeleton_in(base.path()).unwrap();
        let second = skeleton_in(base.path()).unwrap();
        assert_ne!(first, second);
        for (dir, name) in [(&first, "folder"), (&second, "folder"), (&second, "text")] {
            fs::write(dir.join(format!("scalable/places/{name}.svg")), "<svg/>").unwrap();
        }
        let mut lib = library(base.path());
        lib.bases = vec![base.path().into()];
        let mut get = |stack: &str, name: &str| lib.find(stack, &[name.into()], 48, 1).unwrap();
        assert!(get("Mon-jeu-1\nMon-jeu-2", "folder").starts_with(&first));
        assert!(get("Mon-jeu-1\nMon-jeu-2", "text").starts_with(&second));
        assert!(get("Mon-jeu-2\nMon-jeu-1", "folder").starts_with(&second));
    }
    #[test]
    fn light_icons_are_recolored() {
        let dir = tempfile::tempdir().unwrap();
        let svg = |class: &str| {
            format!(
                "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"16\" height=\"16\"><style>\
                 .ColorScheme-Text {{ color:#dfdfdf; }} .ColorScheme-Highlight {{ color:#0000ff; }}\
                 </style><path style=\"fill:currentColor\" class=\"{class}\" d=\"M0 0H16V16H0Z\"/></svg>"
            )
        };
        let red = Color32::from_rgb(200, 10, 20);
        for (file, class, expected) in [
            ("a.svg", "ColorScheme-Text", red),
            ("b.svg", "ColorScheme-Highlight", Color32::BLUE),
            ("c-symbolic.svg", "ColorScheme-Highlight", red),
        ] {
            put(dir.path(), file, &svg(class));
            let image = render(&dir.path().join(file), 32, red).unwrap();
            assert_eq!(image.resolution(), [32, 32]);
            assert_eq!(image.pixels()[40], expected, "{file}");
        }
        assert_eq!(recolor("x .ColorScheme-Text", red), "x .ColorScheme-Text");
    }

    #[test]
    fn entries_choose_a_kind_without_reading_contents() {
        let dir = tempfile::tempdir().unwrap();
        let make = |name: &str, mode: &str| {
            let mut e = Entry::read(dir.path().join(name));
            e.mode = mode.into();
            e
        };
        assert!(matches!(
            kind_of(&make("sans-extension-xyz", "rwxr-xr-x")),
            What::Names(n) if n[0] == "application-x-executable"
        ));
        assert!(matches!(
            kind_of(&make("sans-extension-xyz", "rw-r--r--")),
            What::Names(n) if n[0] == "text-x-generic"
        ));
        assert_eq!(large(vec2(140., 100.)), 96.);
        assert_eq!(large(vec2(40., 30.)), 32.);
    }

    /// `cargo test --release mesure_themes -- --ignored --nocapture`
    #[test]
    #[ignore = "dépend des thèmes installés"]
    fn mesure_themes() {
        let start = std::time::Instant::now();
        let mut lib = Library::system();
        let id = active_theme(&mut lib);
        eprintln!(
            "actif {id} en {:?}, chaîne {:?}",
            start.elapsed(),
            lib.chain(&id)
        );
        let start = std::time::Instant::now();
        eprintln!("{} thèmes en {:?}", lib.installed().len(), start.elapsed());
        for file in [
            "a.txt", "a.png", "a.py", "a.rs", "a.pdf", "a.tar.gz", "a.mp3", "a.iso", "a.odt",
            "a.zzz",
        ] {
            let mime = mime::shared().of(file, file).unwrap_or("?");
            let start = std::time::Instant::now();
            let path = lib.find(&id, &mime::shared().icon_names(mime), 16, 1);
            let looked = start.elapsed();
            let done = path.as_ref().map(|p| render(p, 16, Color32::BLACK).is_ok());
            eprintln!(
                "{file} {mime} {looked:?} +rendu {:?} {done:?} {path:?}",
                start.elapsed()
            );
        }
    }
}
