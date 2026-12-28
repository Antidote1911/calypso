use crate::groups::{GroupBy, GroupHeader};
use crate::search::{Cancel, Scope};
use crate::sieve;
use crate::status;
use chrono::{DateTime, Local};
use rustix::fs::{CWD, RenameFlags, renameat_with, statvfs};
use std::collections::BTreeSet;
use std::fs;
use std::io::{self, Read};
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub fn size(n: u64) -> String {
    let mut value = n as f64;
    let mut unit = "o";
    for next in ["Ko", "Mo", "Go", "To", "Po"] {
        if value < 1024.0 {
            break;
        }
        value /= 1024.0;
        unit = next;
    }
    if unit == "o" {
        format!("{n} o")
    } else {
        format!("{value:.1} {unit}").replace('.', ",")
    }
}

pub fn name(path: &Path) -> String {
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}
pub fn permission_text(bits: u32) -> String {
    "rwxrwxrwx"
        .chars()
        .enumerate()
        .map(|(i, c)| {
            let set = bits & (1 << (8 - i)) != 0;
            match i {
                2 if bits & 0o4000 != 0 => {
                    if set {
                        's'
                    } else {
                        'S'
                    }
                }
                5 if bits & 0o2000 != 0 => {
                    if set {
                        's'
                    } else {
                        'S'
                    }
                }
                8 if bits & 0o1000 != 0 => {
                    if set {
                        't'
                    } else {
                        'T'
                    }
                }
                _ if set => c,
                _ => '-',
            }
        })
        .collect()
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub path: PathBuf,
    pub name: String,
    pub key: String,
    pub dir: bool,
    pub link: bool,
    pub kind: String,
    pub bytes: u64,
    pub modified: Option<SystemTime>,
    pub date: String,
    pub mode: String,
    pub group: usize,
    pub depth: usize,
    pub tags: String,
    pub measured: bool,
    pub mark: crate::preferences::Mark,
    pub extra: crate::columns::Extra,
    /// Valeurs longues à lire, posées pour le tri.
    pub info: Option<std::sync::Arc<crate::columns::Info>>,
}

fn date_text(at: Option<SystemTime>) -> String {
    at.map(|t| {
        DateTime::<Local>::from(t)
            .format("%d/%m/%y  %H:%M")
            .to_string()
    })
    .unwrap_or_default()
}
impl Entry {
    /// Refait les textes tirés des valeurs.
    pub fn dress(&mut self) {
        self.date = date_text(self.modified);
    }
    pub fn read(path: PathBuf) -> Self {
        // Afficher le contenu de /mnt ne doit pas réveiller chaque partage.
        let mount = crate::linux::remote_root(&path);
        let meta = if mount {
            None
        } else {
            path.symlink_metadata().ok()
        };
        let link = meta.as_ref().is_some_and(|m| m.is_symlink());
        let dir = mount || meta.as_ref().is_some_and(|m| m.is_dir()) || (link && path.is_dir());
        let name = name(&path);
        let kind = if link {
            "Lien".into()
        } else if dir {
            "Dossier".into()
        } else {
            path.extension()
                .and_then(|s| s.to_str())
                .map(str::to_uppercase)
                .unwrap_or_else(|| "Fichier".into())
        };
        let modified = meta.as_ref().and_then(|m| m.modified().ok());
        let date = date_text(modified);
        let bytes = if dir {
            0
        } else {
            meta.as_ref().map_or(0, |m| m.len())
        };
        let extra = crate::columns::Extra::read(&path, meta.as_ref());
        let mode = meta
            .map(|m| permission_text(m.permissions().mode()))
            .unwrap_or_default();
        Self {
            path,
            group: 0,
            depth: 0,
            tags: String::new(),
            measured: false,
            mark: Default::default(),
            extra,
            info: None,
            key: name.to_lowercase(),
            name,
            dir,
            link,
            kind,
            bytes,
            modified,
            date,
            mode,
        }
    }
}

#[derive(Default)]
pub struct Listing {
    pub watched: BTreeSet<PathBuf>,
    pub rows: Vec<Entry>,
    pub hidden: usize,
    pub space: Option<(u64, u64)>,
    pub skipped: usize,
}

pub fn scan(path: &Path, hidden: bool) -> io::Result<Listing> {
    scan_progress(path, hidden, |_| Ok(()))
}
pub fn scan_progress(
    path: &Path,
    hidden: bool,
    mut progress: impl FnMut(&[Entry]) -> io::Result<()>,
) -> io::Result<Listing> {
    if let Some((archive, inner)) = crate::vault::split(path) {
        return crate::vault::listing(&archive, &inner, hidden);
    }
    let mut list = Listing::default();
    for item in fs::read_dir(path)? {
        let Ok(item) = item else {
            list.skipped += 1;
            continue;
        };
        if !hidden && item.file_name().as_encoded_bytes().starts_with(b".")
            || rules::never(&item.file_name())
        {
            list.hidden += 1;
        } else {
            list.rows.push(Entry::read(item.path()));
            progress(&list.rows)?;
        }
    }
    list.space = space(path);
    Ok(list)
}
pub fn space(path: &Path) -> Option<(u64, u64)> {
    statvfs(path).ok().map(|space| {
        (
            space.f_bavail.saturating_mul(space.f_frsize),
            space.f_blocks.saturating_mul(space.f_frsize),
        )
    })
}

pub fn expanded_listing(
    root: &Path,
    hidden: bool,
    expanded: &BTreeSet<PathBuf>,
    mut progress: impl FnMut() -> io::Result<()>,
) -> io::Result<Listing> {
    let mut list = scan_progress(root, hidden, |_| progress())?;
    let mut i = 0;
    while i < list.rows.len() {
        let parent = &list.rows[i];
        i += 1;
        if parent.dir && !parent.link && parent.depth < 64 && expanded.contains(&parent.path) {
            progress()?;
            match scan_progress(&parent.path, hidden, |_| progress()) {
                Ok(mut children) => {
                    for child in &mut children.rows {
                        child.depth = parent.depth + 1;
                    }
                    list.rows.extend(children.rows);
                    list.skipped += children.skipped;
                    list.hidden += children.hidden;
                }
                Err(_) => list.skipped += 1,
            }
        }
    }
    Ok(list)
}

pub fn subdirs(path: &Path, hidden: bool) -> io::Result<Vec<PathBuf>> {
    let mut result = Vec::new();
    for ent in fs::read_dir(path)?.flatten() {
        if !hidden && ent.file_name().as_encoded_bytes().starts_with(b".") {
            continue;
        }
        if ent.file_type().is_ok_and(|f| f.is_dir()) {
            result.push(ent.path())
        }
    }
    result.sort_by(|a, b| compare_names(&name(a).to_lowercase(), &name(b).to_lowercase()));
    Ok(result)
}

#[derive(Debug, Copy, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Column {
    #[default]
    Name,
    Location,
    Group,
    Size,
    Kind,
    Date,
    Mode,
    Ext,
    Created,
    Accessed,
    Owner,
    OwnerGroup,
    Label,
    Stars,
    Tags,
    Note,
    Target,
    Dimensions,
    Duration,
    Title,
    Artist,
    Album,
    Taken,
    Sum,
    /// Remplies par des scripts.
    Own1,
    Own2,
    Own3,
    /// Ordre libre, choisi à la souris.
    Manual,
}
/// Règles de tri communes à tous les volets.
pub mod rules {
    use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
    static PLAIN: AtomicBool = AtomicBool::new(false);
    static MIXED: AtomicBool = AtomicBool::new(false);
    static STEADY: AtomicBool = AtomicBool::new(false);
    pub fn set(natural: bool, mixed: bool, steady: bool) {
        PLAIN.store(!natural, Relaxed);
        MIXED.store(mixed, Relaxed);
        STEADY.store(steady, Relaxed);
    }
    /// Noms que Calypso ne montre nulle part.
    static NEVER: std::sync::RwLock<Option<crate::pattern::Pattern>> = std::sync::RwLock::new(None);
    pub fn forbid(mask: &str) {
        *NEVER.write().unwrap() = crate::pattern::Pattern::new(mask, false, false)
            .ok()
            .map(crate::pattern::Pattern::whole);
    }
    pub fn never(name: &std::ffi::OsStr) -> bool {
        NEVER
            .read()
            .unwrap()
            .as_ref()
            .is_some_and(|p| p.matches(&name.to_string_lossy()))
    }
    pub fn natural() -> bool {
        !PLAIN.load(Relaxed)
    }
    /// Dossiers mêlés aux fichiers.
    pub fn mixed() -> bool {
        MIXED.load(Relaxed)
    }
    /// Dossiers toujours par nom.
    pub fn steady() -> bool {
        STEADY.load(Relaxed)
    }
}
pub fn compare_names(a: &str, b: &str) -> std::cmp::Ordering {
    if rules::natural() {
        crate::columns::natural(a, b)
    } else {
        a.cmp(b)
    }
}
fn compare(a: &Entry, b: &Entry, col: Column) -> std::cmp::Ordering {
    match col {
        Column::Group => a.group.cmp(&b.group),
        Column::Location => a.path.parent().cmp(&b.path.parent()),
        Column::Name => compare_names(&a.key, &b.key),
        Column::Size => a.bytes.cmp(&b.bytes),
        Column::Kind => a.kind.cmp(&b.kind),
        Column::Date => a.modified.cmp(&b.modified),
        Column::Mode => a.mode.cmp(&b.mode),
        Column::Ext => a.path.extension().cmp(&b.path.extension()),
        Column::Created => a.extra.created.cmp(&b.extra.created),
        Column::Accessed => a.extra.accessed.cmp(&b.extra.accessed),
        Column::Owner => a.extra.uid.cmp(&b.extra.uid),
        Column::OwnerGroup => a.extra.gid.cmp(&b.extra.gid),
        Column::Label => a.mark.label.cmp(&b.mark.label),
        Column::Stars => a.mark.stars.cmp(&b.mark.stars),
        Column::Tags => a.mark.tags.cmp(&b.mark.tags),
        Column::Note => a.mark.note.cmp(&b.mark.note),
        Column::Target => a.extra.target.cmp(&b.extra.target),
        _ => match (&a.info, &b.info) {
            (Some(x), Some(y)) => x.compare(y, col),
            (x, y) => x.is_some().cmp(&y.is_some()),
        },
    }
}

#[derive(Default)]
pub struct Selection {
    pub paths: BTreeSet<PathBuf>,
    pub folders: usize,
    pub bytes: u64,
    pub anchor: Option<usize>,
    pub cursor: Option<usize>,
}
impl Selection {
    pub fn add(&mut self, e: &Entry) {
        if self.paths.insert(e.path.clone()) {
            self.folders += usize::from(e.dir);
            self.bytes += e.bytes;
        }
    }
    pub fn toggle(&mut self, e: &Entry) {
        if self.paths.remove(&e.path) {
            self.folders -= usize::from(e.dir);
            self.bytes -= e.bytes;
        } else {
            self.add(e);
        }
    }
}

pub struct Tab {
    pub grouping: GroupBy,
    pub group_reverse: bool,
    /// Rang de chaque nom dans l'ordre libre.
    pub ranks: std::sync::Arc<std::collections::HashMap<String, usize>>,
    /// Garder la présentation en changeant de dossier.
    pub pinned: bool,
    /// Parts du camembert, recalculées à la demande.
    pub shares: Option<std::sync::Arc<Vec<status::Share>>>,
    /// Nom le plus long, pour la largeur des colonnes de la vue Liste.
    pub longest: String,
    pub folded: BTreeSet<String>,
    pub headers: Vec<GroupHeader>,
    pub scope: Scope,
    pub cancel: Cancel,
    pub locked: bool,
    pub title: String,
    pub color: u8,
    /// Verrou souple : dossier repris en quittant l'onglet.
    pub home: Option<PathBuf>,
    /// Même numéro que l'onglet lié de l'autre volet, 0 sans lien.
    pub partner: u32,
    pub used: std::time::Instant,
    pub checks: bool,
    pub expanded: BTreeSet<PathBuf>,
    pub reveal_path: Option<PathBuf>,
    pub path: PathBuf,
    pub history: Vec<PathBuf>,
    pub next: Vec<PathBuf>,
    pub generation: u64,
    pub busy: bool,
    pub error: Option<String>,
    pub list: Listing,
    pub filtered: Vec<usize>,
    pub total: u64,
    pub folders: usize,
    pub selection: Selection,
    pub filter: String,
    /// Filtre d'affichage par type, date et taille.
    pub sieve: sieve::Sieve,
    /// Éléments écartés par ce filtre.
    pub masked: usize,
    pub filter_regex: bool,
    /// Le filtre écrit n'est pas une expression valable.
    pub filter_bad: bool,
    /// Extensions du dossier et leur nombre.
    pub present: std::sync::Arc<Vec<(String, usize)>>,
    pub sort: Column,
    pub reverse: bool,
    pub reveal: Option<usize>,
    pub lasso: Option<crate::lasso::Lasso>,
    /// Second critère de tri.
    pub then: Option<(Column, bool)>,
    /// Sélection d'avant la dernière commande.
    pub previous: BTreeSet<PathBuf>,
    pub rename: Option<crate::typing::Rename>,
    /// Défilement horizontal de la vue Détails.
    pub shift: f32,
    /// Dernières valeurs lues utilisées par le tri.
    pub sorted: (u64, u64),
}

impl Tab {
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            grouping: GroupBy::None,
            group_reverse: false,
            ranks: Default::default(),
            pinned: false,
            shares: None,
            longest: String::new(),
            folded: Default::default(),
            headers: vec![],
            scope: Scope::Folder,
            cancel: Cancel::default(),
            locked: false,
            title: String::new(),
            color: 0,
            home: None,
            partner: 0,
            used: std::time::Instant::now(),
            checks: false,
            expanded: BTreeSet::new(),
            reveal_path: None,
            history: vec![],
            next: vec![],
            generation: 0,
            busy: true,
            error: None,
            list: Listing::default(),
            filtered: vec![],
            total: 0,
            folders: 0,
            selection: Selection::default(),
            filter: String::new(),
            sieve: Default::default(),
            masked: 0,
            filter_regex: false,
            filter_bad: false,
            present: Default::default(),
            sort: Column::Name,
            reverse: false,
            reveal: None,
            lasso: None,
            then: None,
            previous: BTreeSet::new(),
            rename: None,
            shift: 0.,
            sorted: (0, 0),
        }
    }
    pub fn read_failed(&mut self, message: String) {
        self.busy = false;
        self.list = Listing::default();
        self.refilter();
        self.error = Some(message);
    }
    pub fn visit(&mut self, path: PathBuf) {
        self.rename = None;
        self.reveal_path = None;
        self.expanded.clear();
        self.scope = Scope::Folder;
        if self.path != path {
            self.history.push(std::mem::replace(&mut self.path, path));
            self.next.clear();
            self.filter.clear();
            self.sieve.extensions.clear();
        }
    }
    /// Efface Précédent et Suivant.
    pub fn forget(&mut self) {
        self.history.clear();
        self.next.clear();
    }
    pub fn travel(&mut self, back: bool) -> bool {
        self.rename = None;
        self.reveal_path = None;
        let (from, to) = if back {
            (&mut self.history, &mut self.next)
        } else {
            (&mut self.next, &mut self.history)
        };
        if let Some(path) = from.pop() {
            self.scope = Scope::Folder;
            self.expanded.clear();
            to.push(std::mem::replace(&mut self.path, path));
            self.filter.clear();
            self.sieve.extensions.clear();
            true
        } else {
            false
        }
    }
    pub fn sort_rows(&mut self) {
        let col = self.sort;
        let reverse = self.reverse;
        let then = self.then;
        let (mixed, steady) = (rules::mixed(), rules::steady());
        let ranks = self.ranks.clone();
        self.list.rows.sort_unstable_by(|a, b| {
            if col == Column::Manual {
                // Les nouveaux fichiers se rangent à la fin, par nom.
                let rank = |e: &Entry| ranks.get(&e.name).copied().unwrap_or(usize::MAX);
                return rank(a)
                    .cmp(&rank(b))
                    .then_with(|| b.dir.cmp(&a.dir))
                    .then_with(|| compare_names(&a.key, &b.key))
                    .then_with(|| a.path.cmp(&b.path));
            }
            if !mixed && a.dir != b.dir {
                return b.dir.cmp(&a.dir);
            }
            let names = compare_names(&a.key, &b.key).then_with(|| a.path.cmp(&b.path));
            if steady && a.dir && b.dir {
                return names;
            }
            let flip = |o: std::cmp::Ordering, r: bool| if r { o.reverse() } else { o };
            flip(compare(a, b, col), reverse)
                .then_with(|| match then {
                    Some((col, reverse)) => flip(compare(a, b, col), reverse),
                    None => std::cmp::Ordering::Equal,
                })
                .then(if reverse { names.reverse() } else { names })
        });
        if self.scope == Scope::Folder && !self.expanded.is_empty() {
            let mut by_parent = std::collections::BTreeMap::<PathBuf, Vec<Entry>>::new();
            for entry in self.list.rows.drain(..).rev() {
                by_parent
                    .entry(entry.path.parent().unwrap_or(&self.path).to_owned())
                    .or_default()
                    .push(entry);
            }
            let mut stack = by_parent.remove(&self.path).unwrap_or_default();
            while let Some(entry) = stack.pop() {
                if let Some(children) = by_parent.remove(&entry.path) {
                    stack.extend(children);
                }
                self.list.rows.push(entry);
            }
        }
        self.refilter();
    }
    pub fn refilter(&mut self) {
        let needle = self.filter.to_lowercase();
        let mask = if needle.contains(['*', '?', '[']) {
            glob::Pattern::new(&needle).ok()
        } else {
            None
        };
        let expression = (self.filter_regex && !needle.is_empty())
            .then(|| crate::pattern::Pattern::new(&self.filter, true, false));
        self.filter_bad = matches!(expression, Some(Err(_)));
        let expression = expression.and_then(Result::ok);
        self.filtered.clear();
        self.headers.clear();
        let mut groups = std::collections::BTreeMap::<(String, String), Vec<usize>>::new();
        self.folders = 0;
        self.total = 0;
        let mut keep = Selection::default();
        self.masked = 0;
        let sift = self.sieve.active();
        let mut found = std::collections::HashMap::<String, usize>::new();
        for (i, e) in self.list.rows.iter().enumerate() {
            if !e.dir {
                *found.entry(sieve::extension(e)).or_default() += 1;
            }
            if sift && !self.sieve.keeps(e) {
                self.masked += 1;
                continue;
            }
            let matches = if self.filter_bad {
                true
            } else if let Some(re) = &expression {
                re.matches(&e.name)
            } else if let Some(tag) = needle.strip_prefix('#') {
                !e.tags.is_empty() && e.tags.contains(tag)
            } else if let Some(mask) = &mask {
                mask.matches(&e.key)
            } else {
                e.key.contains(&needle)
            };
            if matches {
                if self.grouping != GroupBy::None {
                    let key = self.grouping.key(e);
                    let collapsed = self.folded.contains(&key.1);
                    groups.entry(key).or_default().push(i);
                    if collapsed {
                        continue;
                    }
                } else {
                    self.filtered.push(i);
                }
                self.total += e.bytes;
                self.folders += usize::from(e.dir);
                if self.selection.paths.contains(&e.path) {
                    keep.add(e)
                }
            }
        }
        let mut found: Vec<_> = found.into_iter().collect();
        found.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        self.present = std::sync::Arc::new(found);
        let mut groups: Vec<_> = groups.into_iter().collect();
        if self.group_reverse {
            groups.reverse();
        }
        for ((_, title), indices) in groups {
            let folded = self.folded.contains(&title);
            self.headers.push(GroupHeader {
                title,
                folded,
                first: self.filtered.len(),
                count: indices.len(),
            });
            if !folded {
                self.filtered.extend(indices);
            }
        }
        let preferred = self.reveal_path.take();
        let wanted = preferred.clone().filter(|_| self.scope == Scope::Folder);
        if let Some(path) = &preferred
            && let Some(i) = self
                .filtered
                .iter()
                .position(|&i| self.list.rows[i].path == *path)
        {
            keep = Selection::default();
            keep.add(self.entry(i));
        }
        keep.cursor = self
            .filtered
            .iter()
            .position(|&i| keep.paths.contains(&self.list.rows[i].path));
        keep.anchor = keep.cursor;
        self.selection = keep;
        self.reveal = preferred.and(self.selection.cursor);
        if self.reveal.is_none() {
            // Le fichier attendu n'est pas encore dans la liste.
            self.reveal_path = wanted;
        }
        self.shares = None;
        self.longest = self
            .filtered
            .iter()
            .map(|&i| &self.list.rows[i].name)
            .max_by_key(|n| n.chars().count())
            .cloned()
            .unwrap_or_default();
        self.refresh_lasso();
    }
    pub fn entry(&self, n: usize) -> &Entry {
        &self.list.rows[self.filtered[n]]
    }
    pub fn select(&mut self, i: usize, ctrl: bool, shift: bool) {
        if i >= self.filtered.len() {
            return;
        }
        let anchor = self.selection.anchor.unwrap_or(i);
        if !ctrl {
            self.selection = Selection::default()
        }
        if shift {
            for j in i.min(anchor)..=i.max(anchor) {
                self.selection.add(&self.list.rows[self.filtered[j]])
            }
            self.selection.anchor = Some(anchor);
        } else {
            self.selection.toggle(&self.list.rows[self.filtered[i]]);
            self.selection.anchor = Some(i);
        }
        self.selection.cursor = Some(i);
    }
    pub fn first(&self) -> Option<&Entry> {
        if let Some(&index) = self.selection.cursor.and_then(|i| self.filtered.get(i))
            && self.selection.paths.contains(&self.list.rows[index].path)
        {
            return Some(&self.list.rows[index]);
        }
        let path = self.selection.paths.first()?;
        self.list.rows.iter().find(|e| &e.path == path)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Operation {
    #[default]
    Copy,
    Move,
    Rename,
    Mkdir,
    Touch,
    Trash,
    /// Suppression définitive.
    Delete,
    /// Écrasement du contenu, puis suppression.
    Wipe,
    Duplicate,
    Symlink,
    RelativeLink,
    HardLink,
}
impl Operation {
    pub fn is_link(self) -> bool {
        matches!(self, Self::Symlink | Self::RelativeLink | Self::HardLink)
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Copy => "Copier",
            Self::Move => "Déplacer",
            Self::Rename => "Renommer",
            Self::Mkdir => "Nouveau dossier",
            Self::Touch => "Nouveau fichier",
            Self::Trash => "Mettre à la corbeille",
            Self::Delete => "Supprimer définitivement",
            Self::Wipe => "Effacer le contenu et supprimer",
            Self::Duplicate => "Dupliquer",
            Self::Symlink => "Créer un lien symbolique",
            Self::RelativeLink => "Créer un lien relatif",
            Self::HardLink => "Créer un lien physique",
        }
    }
}

/// Réponse donnée d'avance aux conflits de noms.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Mode {
    #[default]
    Ask,
    /// Absents de la destination, ou plus récents.
    Newer,
    /// Seulement ce que la destination contient déjà, en plus ancien.
    Existing,
    Skip,
    Both,
    Replace,
}
#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct Request {
    /// Dans les dossiers, ne copier que les fichiers qui passent ce filtre.
    #[serde(default, skip_serializing_if = "is_empty")]
    pub filter: crate::clause::Filter,
    pub op: Operation,
    #[serde(with = "crate::journal::paths")]
    pub sources: Vec<PathBuf>,
    #[serde(with = "crate::journal::path")]
    pub dest: PathBuf,
    /// Nouveau nom, ou masque de noms pour une copie.
    pub input: String,
    #[serde(default)]
    pub mode: Mode,
}
fn is_empty(f: &crate::clause::Filter) -> bool {
    f.rules.is_empty()
}
impl Request {
    pub fn summary(&self) -> String {
        let source = match self.sources.as_slice() {
            [file] => name(file),
            [first, rest @ ..] => format!("{} (+{})", name(first), rest.len()),
            [] => String::new(),
        };
        format!("{source} → {}", self.dest.display())
    }
}
pub fn valid_name(input: &str) -> bool {
    !input.trim().is_empty()
        && !matches!(input, "." | "..")
        && !input.contains(['/', char::from(0)])
}

/// Applique un masque : la première `*` d'une partie reprend celle d'origine.
/// `*-copie.*` change `photo.jpg` en `photo-copie.jpg`.
pub fn masked(name: &str, mask: &str) -> String {
    if !mask.contains('*') {
        return mask.to_owned();
    }
    let cut = |s: &str| match s.rfind('.') {
        Some(i) if i > 0 => (s[..i].to_owned(), Some(s[i + 1..].to_owned())),
        _ => (s.to_owned(), None),
    };
    let (stem, ext) = cut(name);
    let (left, right) = cut(mask);
    let mut out = left.replacen('*', &stem, 1);
    match right {
        Some(right) => {
            let ext = right.replacen('*', &ext.unwrap_or_default(), 1);
            if !ext.is_empty() {
                out.push('.');
                out.push_str(&ext);
            }
        }
        None if left == "*" => return name.to_owned(),
        None => {}
    }
    out
}
/// Dossiers demandés, un par ligne. `a/b` crée les deux, `jour{01..31}` une série.
pub fn folder_list(input: &str) -> Result<Vec<PathBuf>, String> {
    let mut out = vec![];
    for line in input.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let names = match line.split_once('{').and_then(|(a, rest)| {
            let (range, b) = rest.split_once('}')?;
            let (from, to) = range.split_once("..")?;
            let width = from.len();
            let (x, y) = (from.parse::<u32>().ok()?, to.parse::<u32>().ok()?);
            (x <= y && y - x < 1000)
                .then(|| (x..=y).map(|n| format!("{a}{n:0width$}{b}")).collect())
        }) {
            Some(series) => series,
            None => vec![line.to_owned()],
        };
        for name in names {
            let path = PathBuf::from(&name);
            let plain = path
                .components()
                .all(|c| matches!(c, std::path::Component::Normal(_)));
            if !plain || name.contains('\0') {
                return Err(format!("Nom invalide · {name}"));
            }
            out.push(path);
        }
    }
    if out.is_empty() || out.len() > 2000 {
        return Err("Indiquez au moins un nom".into());
    }
    Ok(out)
}
pub fn rename_new(src: &Path, dest: &Path) -> io::Result<()> {
    renameat_with(CWD, src, CWD, dest, RenameFlags::NOREPLACE).map_err(Into::into)
}

pub struct LinkCopy {
    path: PathBuf,
    identity: (u64, u64),
    mtime: SystemTime,
    len: u64,
}
fn attrs(source: &Path, out: &Path) -> io::Result<()> {
    use std::os::unix::ffi::OsStrExt;
    let names = match xattr::list(source) {
        Ok(names) => names,
        Err(e) if e.kind() == io::ErrorKind::Unsupported => return Ok(()),
        Err(e) => return Err(e),
    };
    for key in names {
        if (key.as_bytes().starts_with(b"user.")
            || key == "system.posix_acl_access"
            || key == "system.posix_acl_default")
            && let Some(value) = xattr::get(source, &key)?
        {
            xattr::set(out, &key, &value).map_err(|e| {
                io::Error::other(format!("Attribut {} · {e}", key.to_string_lossy()))
            })?;
        }
    }
    Ok(())
}
fn copy_node(source: &Path, out: &Path, progress: &crate::jobs::Progress) -> io::Result<()> {
    progress.start(source)?;
    use std::os::unix::fs::MetadataExt;
    let meta = source.symlink_metadata()?;
    if meta.is_symlink() {
        symlink(fs::read_link(source)?, out)
    } else if meta.is_dir() {
        fs::create_dir(out)?;
        for child in fs::read_dir(source)? {
            let item = child?;
            copy_node(&item.path(), &out.join(item.file_name()), progress)?;
        }
        fs::set_permissions(
            out,
            fs::Permissions::from_mode(meta.permissions().mode() & 0o777),
        )?;
        attrs(source, out)?;
        fs::File::open(out)?.set_modified(meta.modified()?)
    } else if meta.is_file() {
        let key = (meta.dev(), meta.ino());
        if meta.nlink() > 1
            && let Some(link) = progress.links.lock().unwrap().get(&key)
            && link.len == meta.len()
            && link.mtime == meta.modified()?
            && link.path.symlink_metadata().is_ok_and(|m| {
                m.is_file()
                    && (m.dev(), m.ino()) == link.identity
                    && m.len() == link.len
                    && m.modified().ok() == Some(link.mtime)
            })
        {
            fs::hard_link(&link.path, out)?;
            progress.discount(meta.len());
            return Ok(());
        }
        let mut src = fs::File::open(source)?;
        let mut file = fs::File::create_new(out)?;
        progress.stream(&mut src, &mut file)?;
        if src.metadata()?.modified()? != meta.modified()? || file.metadata()?.len() != meta.len() {
            return Err(io::Error::other("La source a changé pendant la copie"));
        }
        file.set_permissions(fs::Permissions::from_mode(
            meta.permissions().mode() & 0o777,
        ))?;
        attrs(source, out)?;
        file.set_modified(meta.modified()?)?;
        if meta.nlink() > 1 {
            let m = file.metadata()?;
            progress.links.lock().unwrap().insert(
                key,
                LinkCopy {
                    path: out.into(),
                    identity: (m.dev(), m.ino()),
                    mtime: meta.modified()?,
                    len: meta.len(),
                },
            );
        }
        Ok(())
    } else {
        Err(io::Error::other("Fichier spécial non pris en charge"))
    }
}

/// Taille des parts écrites pour de bon sur le disque, l'une après l'autre.
const PART: u64 = 64 * 1024 * 1024;
/// Copie un gros fichier dans un partiel gardé après une panne, puis repris.
/// `None` : une autre copie écrit déjà ce partiel.
pub fn copy_resumable(
    src: &Path,
    parent: &Path,
    dest: &Path,
    part: u64,
    progress: &crate::jobs::Progress,
) -> io::Result<Option<()>> {
    use std::io::{Read, Seek, SeekFrom};
    use std::os::unix::ffi::OsStrExt;
    progress.start(src)?;
    let mut source = fs::File::open(src)?;
    let meta = source.metadata()?;
    // Une source modifiée ne reprend pas l'ancien partiel.
    let mut id = blake3::Hasher::new();
    id.update(src.as_os_str().as_bytes());
    id.update(b"\0");
    id.update(dest.as_os_str().as_bytes());
    id.update(format!("{:?} {}", meta.modified()?, meta.len()).as_bytes());
    let id = id.finalize().to_hex();
    let temp = parent.join(format!(".calypso-{}.partiel", &id[..20]));
    let mut file = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&temp)?;
    if matches!(file.try_lock(), Err(fs::TryLockError::WouldBlock)) {
        return Ok(None);
    }
    let copy = (|| {
        // Une part n'est commencée qu'après l'écriture réelle des précédentes :
        // seule la dernière peut être abîmée.
        let mut at = file.metadata()?.len().min(meta.len()).saturating_sub(1) / part * part;
        if at > 0 {
            let tail = at.min(1024 * 1024);
            let read = |f: &mut fs::File| -> io::Result<Vec<u8>> {
                let mut data = vec![0; tail as usize];
                f.seek(SeekFrom::Start(at - tail))?;
                f.read_exact(&mut data)?;
                Ok(data)
            };
            if read(&mut source)? != read(&mut file)? {
                at = 0;
            }
        }
        file.set_len(at)?;
        source.seek(SeekFrom::Start(at))?;
        file.seek(SeekFrom::Start(at))?;
        progress.discount(at);
        while at < meta.len() {
            progress.stream(&mut (&mut source).take(part), &mut file)?;
            file.sync_data()?;
            let now = file.metadata()?.len();
            if now == at {
                break;
            }
            at = now;
        }
        if source.metadata()?.modified()? != meta.modified()? || at != meta.len() {
            // Ce partiel ne servira plus.
            let _ = fs::remove_file(&temp);
            return Err(io::Error::other("La source a changé pendant la copie"));
        }
        file.set_permissions(fs::Permissions::from_mode(
            meta.permissions().mode() & 0o777,
        ))?;
        attrs(src, &temp)?;
        file.set_modified(meta.modified()?)?;
        progress.check()?;
        rename_new(&temp, dest)
    })();
    if copy.is_err() && progress.stop.load(std::sync::atomic::Ordering::Relaxed) {
        // Arrêt voulu : rien ne doit rester.
        let _ = fs::remove_file(&temp);
    }
    copy.map(Some)
}

pub fn copy_new(src: &Path, dest: &Path, progress: &crate::jobs::Progress) -> io::Result<()> {
    let parent = dest
        .parent()
        .ok_or_else(|| io::Error::other("Destination invalide"))?;
    if src.symlink_metadata()?.is_dir() && parent.canonicalize()?.starts_with(src.canonicalize()?) {
        return Err(io::Error::other(
            "Impossible de copier un dossier dans lui-même",
        ));
    }
    if dest.symlink_metadata().is_ok() {
        return Err(io::Error::from(io::ErrorKind::AlreadyExists));
    }
    let meta = src.symlink_metadata()?;
    if meta.is_file()
        && meta.len() >= 2 * PART
        && std::os::unix::fs::MetadataExt::nlink(&meta) == 1
        && copy_resumable(src, parent, dest, PART, progress)?.is_some()
    {
        return Ok(());
    }
    // Publish only a complete copy. NOREPLACE also covers a concurrent new destination.
    let staging = tempfile::Builder::new()
        .prefix(".calypso-")
        .tempdir_in(parent)?;
    let temp = staging.path().join("item");
    copy_node(src, &temp, progress)?;
    progress.check()?;
    rename_new(&temp, dest)?;
    for item in progress.links.lock().unwrap().values_mut() {
        if let Ok(rel) = item.path.strip_prefix(&temp) {
            item.path = if rel.as_os_str().is_empty() {
                dest.to_owned()
            } else {
                dest.join(rel)
            };
        }
    }
    Ok(())
}

#[cfg(test)]
impl Request {
    pub fn run(&self) -> Result<String, String> {
        crate::jobs::Job::Files(self.clone())
            .run(&crate::jobs::Progress::default())
            .map(|r| r.message)
    }
}

pub fn is_pdf(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("pdf"))
}

pub fn is_image(path: &Path) -> bool {
    let own = matches!(
        path.extension()
            .and_then(|e| e.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str(),
        "png"
            | "jpg"
            | "jpeg"
            | "jpe"
            | "jfif"
            | "webp"
            | "bmp"
            | "gif"
            | "ico"
            | "tif"
            | "tiff"
            | "svg"
    );
    own || crate::exotic::tool(path).is_some()
}

fn vector_picture(path: &Path, edge: u32) -> io::Result<eframe::egui::ColorImage> {
    if path.metadata()?.len() > 4 * 1024 * 1024 {
        return Err(io::Error::other("SVG trop volumineux"));
    }
    vector(&fs::read_to_string(path)?, edge)
}
pub fn vector(xml: &str, edge: u32) -> io::Result<eframe::egui::ColorImage> {
    use resvg::{tiny_skia, usvg};
    // External files and embedded subdocuments are not needed to draw vector shapes.
    let options = usvg::Options {
        image_href_resolver: usvg::ImageHrefResolver {
            resolve_string: Box::new(|_, _| None),
            resolve_data: Box::new(|_, _, _| None),
        },
        ..Default::default()
    };
    let tree = usvg::Tree::from_str(xml, &options).map_err(io::Error::other)?;
    let size = tree.size();
    let scale = edge as f32 / size.width().max(size.height());
    let w = (size.width() * scale).round().clamp(1., edge as f32) as u32;
    let h = (size.height() * scale).round().clamp(1., edge as f32) as u32;
    let mut surface =
        tiny_skia::Pixmap::new(w, h).ok_or_else(|| io::Error::other("Dimensions SVG invalides"))?;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut surface.as_mut(),
    );
    Ok(eframe::egui::ColorImage::from_rgba_premultiplied(
        [w as usize, h as usize],
        surface.data(),
    ))
}

pub fn picture(path: &Path, edge: u32) -> io::Result<eframe::egui::ColorImage> {
    if path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("svg"))
    {
        return vector_picture(path, edge);
    }
    decode(path, edge).map(pixels)
}
pub fn pixels(picture: image::DynamicImage) -> eframe::egui::ColorImage {
    let rgba = picture.into_rgba8();
    eframe::egui::ColorImage::from_rgba_unmultiplied(
        [rgba.width() as usize, rgba.height() as usize],
        rgba.as_raw(),
    )
}
pub fn decode(path: &Path, edge: u32) -> io::Result<image::DynamicImage> {
    decode_within(path, edge, 128 * 1024 * 1024)
}
/// Pour une seule image à la fois.
pub fn decode_large(path: &Path, edge: u32) -> io::Result<image::DynamicImage> {
    decode_within(path, edge, 512 * 1024 * 1024)
}
fn decode_within(path: &Path, edge: u32, memory: u64) -> io::Result<image::DynamicImage> {
    use image::ImageDecoder;
    if let Some(done) = crate::exotic::converted(path, edge <= crate::photo::SMALL) {
        let (_dir, file) = done?;
        return decode_within(&file, edge, memory.max(512 * 1024 * 1024));
    }
    let mut reader = image::ImageReader::open(path)?.with_guessed_format()?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(memory);
    limits.max_image_width = Some(16384);
    limits.max_image_height = Some(16384);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().map_err(io::Error::other)?;
    if decoder.total_bytes() > memory {
        return Err(io::Error::other("Image trop volumineuse"));
    }
    let orientation = decoder.orientation().ok();
    let raw = image::DynamicImage::from_decoder(decoder).map_err(io::Error::other)?;
    let mut pic = if raw.width().max(raw.height()) > edge {
        raw.thumbnail(edge, edge)
    } else {
        raw
    };
    if let Some(o) = orientation {
        pic.apply_orientation(o)
    }
    Ok(pic)
}

pub enum Preview {
    Picture(eframe::egui::ColorImage),
    Movie,
    Reader(crate::reader::Raw),
    /// Images et durées.
    Animation(Vec<(eframe::egui::ColorImage, std::time::Duration)>),
    Audio,
    Text(String),
    Unsupported,
}
pub fn preview(path: &Path, edge: u32) -> io::Result<Preview> {
    let shown = path;
    let path = &*crate::vault::fetch(path)?;
    if !path.metadata()?.is_file() {
        return Ok(Preview::Unsupported);
    }
    if crate::archives::suffix(path).is_some() {
        return crate::archives::listing(path).map(Preview::Text);
    }
    if is_pdf(path) {
        return crate::video::pdf_page(path, 800).map(Preview::Picture);
    }
    if crate::video::is_audio(path)
        && (!crate::video::is_video(path)
            || crate::video::probe(path, &Default::default()).is_none_or(|p| p.streams.is_empty()))
    {
        return Ok(Preview::Audio);
    }
    if crate::video::is_video(path) {
        return Ok(Preview::Movie);
    }
    if is_image(path) {
        if let Some(list) = crate::exotic::frames(path) {
            return Ok(Preview::Animation(list));
        }
        let svg = path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("svg"));
        if edge <= crate::photo::SMALL || svg {
            return picture(path, edge.min(2048)).map(Preview::Picture);
        }
        // Une seule image à la fois : une grande photo peut prendre plus de place.
        return decode_within(path, edge, 512 * 1024 * 1024)
            .map(pixels)
            .map(Preview::Picture);
    }
    let mut data = vec![];
    fs::File::open(path)?.take(24576).read_to_end(&mut data)?;
    // Recognize common video containers even if the file lost its extension.
    if crate::video::container_header(&data)
        && crate::video::probe(path, &Default::default()).is_some_and(|p| !p.streams.is_empty())
    {
        return Ok(Preview::Movie);
    }
    Ok(match crate::reader::load(path, shown)? {
        Some(raw) => Preview::Reader(raw),
        None => Preview::Unsupported,
    })
}
