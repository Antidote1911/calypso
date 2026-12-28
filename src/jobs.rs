use crate::{archives, files::*, search, sync};
use std::collections::VecDeque;
use std::fs;
use std::io::{self, Read, Write};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::Relaxed},
};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Skip,
    Both,
    Backup,
    Merge,
    /// Remplacer sans garder l'ancienne version.
    Replace,
    /// Remplacer seulement une version plus ancienne.
    Newer,
    /// Ignorer si le contenu est identique, sinon demander.
    Same,
}
pub struct Conflict {
    pub from: PathBuf,
    pub to: PathBuf,
    pub backup: bool,
    pub merge: bool,
    pub all: bool,
    pub answer: Option<Choice>,
}
#[derive(Default)]
pub struct Progress {
    pub cursor: AtomicUsize,
    pub links: Mutex<std::collections::HashMap<(u64, u64), crate::files::LinkCopy>>,
    pub merge_dirs: AtomicBool,
    pub paused: AtomicBool,
    pub stop: AtomicBool,
    pub done: AtomicUsize,
    pub count: AtomicUsize,
    pub bytes: AtomicU64,
    pub total_bytes: AtomicU64,
    pub preparing: AtomicBool,
    pub verifying: AtomicBool,
    pub current: Mutex<String>,
    pub conflict: Mutex<Option<Conflict>>,
    pub(crate) apply_all: Mutex<Option<Choice>>,
    pub ctx: Option<eframe::egui::Context>,
    /// Ignorer les fichiers identiques avant de demander.
    pub skip_same: AtomicBool,
    /// Seulement ce qui existe déjà à destination.
    pub existing: AtomicBool,
    /// Ne rien demander : les erreurs sont réunies à la fin.
    pub quiet: AtomicBool,
    pub verify: AtomicBool,
    /// Octets par seconde. Zéro : sans limite.
    pub limit: AtomicU64,
    pub failed: Mutex<Vec<(PathBuf, String)>>,
    /// Débit relevé chaque seconde.
    pub speed: Mutex<VecDeque<u64>>,
}
impl Progress {
    // Measure logical file data in the worker. A local rename does not read the tree.
    fn measure(&self, path: &Path) -> io::Result<u64> {
        let mut bytes = 0u64;
        for item in walkdir::WalkDir::new(path).follow_root_links(false) {
            self.check()?;
            // Let the transfer report an inaccessible source at the normal point,
            // after any conflict decision, rather than failing during estimation.
            if let Ok(entry) = item
                && entry.file_type().is_file()
                && let Ok(meta) = entry.metadata()
            {
                bytes = bytes.saturating_add(meta.len());
            }
        }
        Ok(bytes)
    }
    fn prepare(&self, req: &Request) -> io::Result<()> {
        self.preparing.store(true, Relaxed);
        let local = (req.op == Operation::Move)
            .then(|| req.dest.metadata().ok().map(|m| m.dev()))
            .flatten();
        let mut bytes = 0u64;
        for src in &req.sources {
            self.start(src)?;
            if local.is_some_and(|dev| src.symlink_metadata().is_ok_and(|m| m.dev() == dev)) {
                continue;
            }
            bytes = bytes.saturating_add(self.measure(src)?);
        }
        self.total_bytes.store(bytes, Relaxed);
        self.preparing.store(false, Relaxed);
        Ok(())
    }
    pub fn discount(&self, amount: u64) {
        // Only the worker changes the estimate. Skipped files and hard links
        // require no writes and must not inflate the measured throughput.
        self.total_bytes.store(
            self.total_bytes.load(Relaxed).saturating_sub(amount),
            Relaxed,
        );
    }
    pub fn fraction(&self) -> f32 {
        let total = self.total_bytes.load(Relaxed);
        let done = self.cursor.load(Relaxed).max(self.done.load(Relaxed));
        let count = self.count.load(Relaxed);
        if total > 0 && done < count {
            (self.bytes.load(Relaxed) as f64 / total as f64).min(1.) as f32
        } else {
            (done as f32 / count.max(1) as f32).min(1.)
        }
    }
    pub fn status(&self) -> &'static str {
        if self.stop.load(Relaxed) {
            "Arrêt en cours"
        } else if self.conflict.lock().unwrap().is_some() {
            "Conflit"
        } else if self.paused.load(Relaxed) {
            "En pause"
        } else if self.preparing.load(Relaxed) {
            "Calcul de la taille"
        } else if self.verifying.load(Relaxed) {
            "Vérification"
        } else {
            "En cours"
        }
    }
    pub fn check(&self) -> io::Result<()> {
        while self.paused.load(Relaxed) && !self.stop.load(Relaxed) {
            std::thread::sleep(Duration::from_millis(70));
        }
        if self.stop.load(Relaxed) {
            Err(io::Error::other("Opération arrêtée"))
        } else {
            Ok(())
        }
    }
    pub fn start(&self, path: &Path) -> io::Result<()> {
        self.check()?;
        *self.current.lock().unwrap() = path.display().to_string();
        Ok(())
    }
    pub fn stream(&self, src: &mut impl Read, out: &mut impl Write) -> io::Result<()> {
        let mut buf = vec![0; 256 * 1024];
        let start = Instant::now();
        let mut done = 0u64;
        loop {
            self.check()?;
            let n = src.read(&mut buf)?;
            if n == 0 {
                return Ok(());
            }
            out.write_all(&buf[..n])?;
            self.bytes.fetch_add(n as u64, Relaxed);
            done += n as u64;
            let limit = self.limit.load(Relaxed);
            if limit > 0 {
                let due = Duration::from_secs_f64(done as f64 / limit as f64);
                if let Some(wait) = due.checked_sub(start.elapsed()) {
                    std::thread::sleep(wait.min(Duration::from_millis(500)));
                }
            }
        }
    }
    fn decide(&self, src: &Path, dest: &Path, backup: bool, merge: bool) -> io::Result<Choice> {
        if merge && self.merge_dirs.load(Relaxed) {
            return Ok(Choice::Merge);
        }
        if let Some(choice) = *self.apply_all.lock().unwrap()
            && (!matches!(choice, Choice::Backup | Choice::Replace | Choice::Newer) || backup)
            && (choice != Choice::Merge || merge)
        {
            return Ok(choice);
        }
        if backup && self.skip_same.load(Relaxed) && same_content(src, dest, self)? {
            return Ok(Choice::Skip);
        }
        if self.quiet.load(Relaxed) {
            return Err(io::Error::other("Nom déjà utilisé"));
        }
        let Some(ctx) = &self.ctx else {
            return Err(io::ErrorKind::AlreadyExists.into());
        };
        *self.conflict.lock().unwrap() = Some(Conflict {
            from: src.into(),
            to: dest.into(),
            backup,
            merge,
            all: false,
            answer: None,
        });
        ctx.request_repaint();
        loop {
            self.check()?;
            {
                let mut conflict = self.conflict.lock().unwrap();
                if let Some(c) = conflict.as_ref()
                    && let Some(answer) = c.answer
                {
                    if answer == Choice::Same {
                        // Comparé ici, puis de nouveau demandé s'il diffère.
                        if c.all {
                            self.skip_same.store(true, Relaxed);
                        }
                        *conflict = None;
                        drop(conflict);
                        if same_content(src, dest, self)? {
                            return Ok(Choice::Skip);
                        }
                        return self.decide(src, dest, backup, merge);
                    }
                    if c.all {
                        if answer == Choice::Merge {
                            self.merge_dirs.store(true, Relaxed)
                        } else {
                            *self.apply_all.lock().unwrap() = Some(answer);
                        }
                    }
                    *conflict = None;
                    return Ok(answer);
                }
            }
            std::thread::sleep(Duration::from_millis(60));
        }
    }
}

pub struct Running {
    pub id: u64,
    /// Disques occupés ; `None` si le lot doit rester seul.
    pub disks: Option<std::collections::BTreeSet<u64>>,
    /// Dernier relevé du débit.
    pub sampled: (Instant, u64),
    pub resume: Option<Request>,
    pub undo: bool,
    pub label: String,
    pub started: Instant,
    pub progress: Arc<Progress>,
}
#[derive(Default)]
pub struct Queue {
    pub recovery: Vec<Request>,
    pub resuming: Option<usize>,
    pub saved_cursor: Vec<usize>,
    /// Lots sans surveillance à relancer.
    pub failed: Vec<Request>,
    pub waiting: VecDeque<Job>,
    pub running: Vec<Running>,
    pub log: VecDeque<(String, bool)>,
    /// Heure et contenu, de la plus ancienne à la plus récente.
    pub undo: Vec<(String, Past)>,
}
impl Queue {
    /// Élément atteint par chaque lot qu'on saura reprendre.
    pub fn cursors(&self) -> Vec<usize> {
        self.running
            .iter()
            .filter(|r| r.resume.is_some())
            .map(|r| r.progress.cursor.load(Relaxed))
            .collect()
    }
}
pub struct Undo {
    pub from: PathBuf,
    pub to: PathBuf,
    device: u64,
    inode: u64,
    /// Élément créé par l'opération : l'annuler le met à la corbeille.
    pub created: Option<std::time::SystemTime>,
}
impl Undo {
    /// L'origine n'existe plus : annuler mettra l'élément à la corbeille.
    pub fn forget_origin(&mut self) -> io::Result<()> {
        self.created = Some(self.from.symlink_metadata()?.modified()?);
        self.to = self.from.clone();
        Ok(())
    }
    pub fn created(path: &Path) -> io::Result<Self> {
        let modified = path.symlink_metadata()?.modified()?;
        Ok(Self {
            created: Some(modified),
            ..Self::new(path, path)?
        })
    }
    fn new(from: &Path, to: &Path) -> io::Result<Self> {
        let meta = from.symlink_metadata()?;
        Ok(Self {
            from: from.into(),
            to: to.into(),
            device: meta.dev(),
            inode: meta.ino(),
            created: None,
        })
    }
    fn valid(&self) -> bool {
        self.from.symlink_metadata().is_ok_and(|m| {
            m.dev() == self.device
                    && m.ino() == self.inode
                    // Un fichier modifié depuis n'est plus celui de l'opération.
                    && self
                        .created
                        .is_none_or(|t| m.is_dir() || m.modified().ok() == Some(t))
        })
    }
}
#[derive(Default)]
pub struct Report {
    pub message: String,
    pub undo: Vec<Undo>,
    /// Éléments mis à la corbeille, avec l'heure du début.
    pub trashed: Vec<(PathBuf, std::time::SystemTime)>,
    /// Ce qui reste à refaire après un lot sans surveillance.
    pub failed: Option<Request>,
}
/// Une opération qu'on peut annuler.
pub enum Past {
    Moves(Vec<Undo>),
    Trashed(Vec<(PathBuf, std::time::SystemTime)>),
}
impl Past {
    pub fn title(&self) -> String {
        let count = |n: usize| format!("{n} élément{}", if n > 1 { "s" } else { "" });
        match self {
            Self::Trashed(list) => format!("Corbeille · {}", count(list.len())),
            Self::Moves(list) if list.iter().all(|u| u.created.is_some()) => {
                format!("Création · {}", count(list.len()))
            }
            Self::Moves(list) => format!("Déplacement ou renommage · {}", count(list.len())),
        }
    }
    pub fn lines(&self) -> Vec<String> {
        match self {
            Self::Trashed(list) => list.iter().map(|(p, _)| p.display().to_string()).collect(),
            Self::Moves(list) => list
                .iter()
                .map(|u| match u.created {
                    Some(_) => u.from.display().to_string(),
                    None => format!("{}   →   {}", u.from.display(), u.to.display()),
                })
                .collect(),
        }
    }
    pub fn job(self) -> Job {
        match self {
            Self::Moves(list) => Job::Undo(list),
            Self::Trashed(list) => Job::Untrash(list),
        }
    }
}
/// Remet en place ce qu'une opération a mis à la corbeille.
fn untrash(wanted: &[(PathBuf, std::time::SystemTime)]) -> io::Result<()> {
    let list = trash::os_limited::list().map_err(io::Error::other)?;
    let mut found = vec![];
    for (path, since) in wanted {
        let since = since
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as i64)
            - 1;
        let item = list
            .iter()
            .filter(|i| i.original_path() == *path && i.time_deleted >= since)
            .min_by_key(|i| i.time_deleted)
            .ok_or_else(|| {
                io::Error::other(format!("Absent de la corbeille · {}", path.display()))
            })?;
        found.push(item.clone());
    }
    trash::os_limited::restore_all(found).map_err(io::Error::other)
}
pub enum Job {
    Program(crate::script::Program),
    Metadata(PathBuf, Box<crate::metadata::Fields>),
    Permissions(PathBuf, u32),
    Restore(Vec<trash::TrashItem>),
    Files(Request),
    Rename(Vec<(PathBuf, PathBuf)>),
    Undo(Vec<Undo>),
    Untrash(Vec<(PathBuf, std::time::SystemTime)>),
    /// Nouveau fichier et son contenu.
    Write(PathBuf, Vec<u8>),
    /// Droits, propriétaire et dates.
    Attributes(crate::attributes::Change),
    Unpack(PathBuf, PathBuf, String, Option<PathBuf>),
    Pack(Vec<PathBuf>, PathBuf, Box<archives::Options>),
    /// Archives, destination, et un dossier par archive ou non.
    Unfold(Vec<PathBuf>, PathBuf, bool),
    Export(String, PathBuf),
    Split(PathBuf, u64, PathBuf),
    Join(PathBuf, PathBuf),
    Sync(sync::Plan),
    Convert(Vec<PathBuf>, PathBuf, Box<crate::recipe::Recipe>),
}
impl Job {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Program(_) => "Script externe",
            Self::Metadata(..) => "Écrire les métadonnées",
            Self::Restore(_) => "Restaurer depuis la corbeille",
            Self::Permissions(..) => "Modifier les droits",
            Self::Files(req) => req.op.label(),
            Self::Rename(_) => "Renommer en série",
            Self::Undo(_) | Self::Untrash(_) => "Annuler une opération",
            Self::Attributes(_) => "Modifier les attributs",
            Self::Write(..) => "Créer un fichier",
            Self::Pack(..) => "Créer une archive",
            Self::Unpack(..) | Self::Unfold(..) => "Extraire l’archive",
            Self::Export(..) => "Exporter la liste",
            Self::Split(..) => "Découper un fichier",
            Self::Join(..) => "Joindre les morceaux",
            Self::Sync(_) => "Synchroniser",
            Self::Convert(..) => "Convertir les images",
        }
    }
    pub fn run(self, p: &Progress) -> Result<Report, String> {
        let mut report = Report::default();
        let label = self.label();
        let result = match self {
            Self::Program(program) => program.run(p).map(|log| {
                report.message = format!("Script externe{log}");
            }),
            Self::Metadata(path, fields) => fields.write(&path, p),
            Self::Restore(items) => trash::os_limited::restore_all(items).map_err(io::Error::other),
            Self::Permissions(path, mode) => crate::linux::chmod(&path, mode),
            Self::Files(req) => files(&req, p, &mut report),
            Self::Rename(items) => rename_all(&items, p, &mut report),
            Self::Untrash(items) => untrash(&items),
            Self::Attributes(change) => change.apply(p),
            Self::Write(path, data) if crate::vault::inside(&path) => {
                crate::vault::write(&path, &data, p)
            }
            Self::Write(path, data) => fs::File::create_new(&path)
                .and_then(|mut f| f.write_all(&data))
                .and_then(|_| {
                    report.undo.push(Undo::created(&path)?);
                    Ok(())
                }),
            Self::Undo(items) => {
                if !items.iter().all(Undo::valid) {
                    return Err(
                        "Un élément a changé depuis l’opération. Annulation refusée.".into(),
                    );
                }
                let (made, items): (Vec<_>, Vec<_>) =
                    items.into_iter().partition(|u| u.created.is_some());
                for u in made.iter().rev() {
                    trash::delete(&u.from).map_err(|e| e.to_string())?;
                    p.done.fetch_add(1, Relaxed);
                }
                if items.is_empty() {
                    return Ok(Report {
                        message: format!("{label} · {} à la corbeille", made.len()),
                        ..Default::default()
                    });
                }
                let pairs = items
                    .into_iter()
                    .rev()
                    .map(|u| (u.from, u.to))
                    .collect::<Vec<_>>();
                rename_all(&pairs, p, &mut report)
            }
            Self::Unpack(file, dest, pass, prefix) => {
                crate::packed::unpack(&file, &dest, &pass, prefix.as_deref(), p)
            }
            Self::Pack(paths, dest, options) => archives::create(&paths, &dest, &options, p),
            Self::Unfold(list, dest, separate) => {
                crate::vault::unfold(&list, &dest, separate, p, &mut report)
            }
            Self::Export(data, path) => archives::export(&data, &path),
            Self::Split(path, part, dest) => crate::tools::split(&path, part, &dest, p),
            Self::Join(first, dest) => crate::tools::join(&first, &dest, p),
            Self::Sync(plan) => plan.apply(p),
            Self::Convert(paths, dest, recipe) => crate::recipe::run(&paths, &dest, &recipe, p),
        };
        let done = p.done.load(Relaxed);
        if let Err(e) = result {
            return Err(format!(
                "{label} · {done} traité(s)\n{}\n{e}",
                p.current.lock().unwrap()
            ));
        }
        if report.message.is_empty() {
            report.message = if done > 0 {
                format!("{label} · {done} traité(s)")
            } else {
                format!("{label} · terminé")
            };
        }
        Ok(report)
    }
}

pub fn available(path: &Path, suffix: &str) -> PathBuf {
    let stem = path.file_stem().unwrap_or_default();
    for i in 1u64.. {
        let mut file = stem.to_owned();
        file.push(format!(" ({suffix} {i})"));
        if let Some(ext) = path.extension() {
            file.push(".");
            file.push(ext);
        }
        let out = path.with_file_name(file);
        if out.symlink_metadata().is_err() {
            return out;
        }
    }
    unreachable!()
}

fn same_content(a: &Path, b: &Path, p: &Progress) -> io::Result<bool> {
    let (x, y) = (a.symlink_metadata()?, b.symlink_metadata()?);
    Ok(x.is_file()
        && y.is_file()
        && x.len() == y.len()
        && search::digest(a, &p.stop)? == search::digest(b, &p.stop)?)
}
fn newer(src: &Path, dest: &Path) -> io::Result<bool> {
    let time = |p: &Path| p.symlink_metadata()?.modified();
    // Deux secondes de tolérance, pour les systèmes de fichiers FAT.
    Ok(time(src)? > time(dest)? + Duration::from_secs(2))
}
fn verify_copy(src: &Path, dst: &Path, p: &Progress) -> io::Result<()> {
    for item in walkdir::WalkDir::new(src).follow_root_links(false) {
        p.check()?;
        let item = item?;
        let original = item.path();
        let rel = original.strip_prefix(src).map_err(io::Error::other)?;
        let target = if rel.as_os_str().is_empty() {
            dst.to_owned()
        } else {
            dst.join(rel)
        };
        let meta = target.symlink_metadata()?;
        let equal = if item.file_type().is_file() && meta.is_file() {
            search::digest(original, &p.stop)? == search::digest(&target, &p.stop)?
        } else if item.file_type().is_symlink() && meta.is_symlink() {
            fs::read_link(original)? == fs::read_link(target)?
        } else {
            item.file_type().is_dir() && meta.is_dir()
        };
        if !equal {
            return Err(io::Error::other(
                "Vérification échouée. La source est conservée.",
            ));
        }
    }
    Ok(())
}

pub fn with_backup(dest: &Path, work: impl FnOnce() -> io::Result<()>) -> io::Result<()> {
    if !dest.symlink_metadata()?.is_file() {
        return Err(io::Error::other(
            "Remplacement réservé aux fichiers ordinaires",
        ));
    }
    let backup = available(dest, "avant Calypso");
    rename_new(dest, &backup)?;
    if let Err(e) = work() {
        if rename_new(&backup, dest).is_err() {
            return Err(io::Error::other(format!(
                "{e} · ancienne version dans {}",
                backup.display()
            )));
        }
        return Err(e);
    }
    Ok(())
}

/// Remplace sans copie de secours. L'ancienne version n'est effacée qu'une fois
/// la nouvelle en place.
fn with_discard(dest: &Path, work: impl FnOnce() -> io::Result<()>) -> io::Result<()> {
    if !dest.symlink_metadata()?.is_file() {
        return Err(io::Error::other(
            "Remplacement réservé aux fichiers ordinaires",
        ));
    }
    let parent = dest.parent().unwrap_or(dest);
    let hold = tempfile::Builder::new()
        .prefix(".calypso-")
        .tempdir_in(parent)?;
    let old = hold.path().join("ancien");
    rename_new(dest, &old)?;
    if let Err(e) = work() {
        if rename_new(&old, dest).is_err() {
            let kept = hold.keep();
            return Err(io::Error::other(format!(
                "{e} · ancienne version dans {}",
                kept.display()
            )));
        }
        return Err(e);
    }
    Ok(())
}

fn transfer(
    src: &Path,
    dest: &Path,
    moving: bool,
    p: &Progress,
    report: &mut Report,
) -> io::Result<bool> {
    let mut target = dest.to_owned();
    let mut backup = false;
    let mut discard = false;
    if p.existing.load(Relaxed)
        && !src.symlink_metadata()?.is_dir()
        && dest.symlink_metadata().is_err()
    {
        return Ok(false);
    }
    if let Ok(existing) = dest.symlink_metadata() {
        let meta = src.symlink_metadata()?;
        let replace = meta.is_file()
            && existing.is_file()
            && (existing.ino() != meta.ino() || existing.dev() != meta.dev());
        let merge = meta.is_dir()
            && existing.is_dir()
            && !dest.canonicalize()?.starts_with(src.canonicalize()?)
            && !src.canonicalize()?.starts_with(dest.canonicalize()?);
        match p.decide(src, dest, replace, merge)? {
            Choice::Merge if merge => {
                let mut complete = true;
                let undo_len = report.undo.len();
                for child in fs::read_dir(src)? {
                    let child = child?;
                    p.start(&child.path())?;
                    complete &= transfer(
                        &child.path(),
                        &dest.join(child.file_name()),
                        moving,
                        p,
                        report,
                    )?;
                }
                if moving && complete {
                    fs::remove_dir(src)?;
                    report.undo.truncate(undo_len);
                }
                return Ok(complete);
            }
            Choice::Merge => return Err(io::Error::other("Fusion impossible")),
            Choice::Skip => {
                if p.total_bytes.load(Relaxed) > 0
                    && (!moving
                        || dest
                            .parent()
                            .and_then(|d| d.metadata().ok())
                            .is_some_and(|m| m.dev() != meta.dev()))
                {
                    p.discount(p.measure(src)?);
                }
                return Ok(false);
            }
            Choice::Both => target = available(dest, "copie"),
            Choice::Backup => backup = true,
            Choice::Replace => discard = true,
            Choice::Newer => {
                if !newer(src, dest)? {
                    p.discount(p.measure(src)?);
                    return Ok(false);
                }
                discard = true;
            }
            Choice::Same => return Err(io::Error::other("Choix incomplet")),
        }
    }
    let mut run = || {
        if moving {
            match rename_new(src, &target) {
                Ok(()) => {
                    if !backup && !discard {
                        report.undo.push(Undo::new(&target, src)?);
                    }
                    return Ok(());
                }
                Err(e) if e.kind() == io::ErrorKind::CrossesDevices => (),
                Err(e) => return Err(e),
            }
        }
        copy_new(src, &target, p)?;
        if !moving {
            if p.verify.load(Relaxed) {
                p.verifying.store(true, Relaxed);
                verify_copy(src, &target, p)?;
                p.verifying.store(false, Relaxed);
            }
            if !backup && !discard {
                report.undo.push(Undo::created(&target)?);
            }
        }
        if moving {
            p.verifying.store(true, Relaxed);
            p.start(src)?;
            verify_copy(src, &target, p)?;
            p.verifying.store(false, Relaxed);
            p.check()?;
            trash::delete(src).map_err(|e| {
                io::Error::other(format!("Copie vérifiée, mais la source est conservée. {e}"))
            })?;
        }
        Ok(())
    };
    if discard {
        with_discard(dest, run)?;
    } else if backup {
        with_backup(dest, run)?;
    } else {
        run()?;
    }
    Ok(true)
}

fn relative(from: &Path, to: &Path) -> PathBuf {
    let shared = from
        .components()
        .zip(to.components())
        .take_while(|(a, b)| a == b)
        .count();
    let mut out: PathBuf = from.components().skip(shared).map(|_| "..").collect();
    out.extend(to.components().skip(shared));
    out
}
/// Écrase le contenu d'un fichier avant de l'effacer. Sans garantie sur un SSD
/// ou un système de fichiers à copie sur écriture.
fn wipe(path: &Path, p: &Progress) -> io::Result<()> {
    let meta = path.symlink_metadata()?;
    if meta.is_dir() {
        for child in fs::read_dir(path)? {
            wipe(&child?.path(), p)?;
        }
        return fs::remove_dir(path);
    }
    // Un lien physique partagerait l'écrasement avec ses autres noms.
    if meta.is_file() && meta.nlink() == 1 {
        let mut file = fs::OpenOptions::new().write(true).open(path)?;
        let zeros = vec![0u8; 256 * 1024];
        let mut left = meta.len();
        while left > 0 {
            p.check()?;
            let n = left.min(zeros.len() as u64) as usize;
            file.write_all(&zeros[..n])?;
            left -= n as u64;
        }
        file.sync_all()?;
    }
    fs::remove_file(path)
}
/// Un élément du lot. Faux s'il a été ignoré.
fn single(
    req: &Request,
    src: &Path,
    file: &std::ffi::OsStr,
    p: &Progress,
    report: &mut Report,
) -> io::Result<bool> {
    use Operation::*;
    match req.op {
        Copy | Move => {
            let target = if req.input.is_empty() {
                req.dest.join(file)
            } else {
                let name = masked(&file.to_string_lossy(), &req.input);
                if !valid_name(&name) {
                    return Err(io::Error::other(format!("Nom invalide · {name}")));
                }
                req.dest.join(name)
            };
            return transfer(src, &target, req.op == Move, p, report);
        }
        Rename => {
            let dest = src.with_file_name(&req.input);
            rename_new(src, &dest)?;
            report.undo.push(Undo::new(&dest, src)?);
        }
        Trash => {
            let before = std::time::SystemTime::now();
            trash::delete(src).map_err(io::Error::other)?;
            report.trashed.push((src.to_owned(), before));
        }
        Delete => {
            let meta = src.symlink_metadata()?;
            if meta.is_dir() {
                fs::remove_dir_all(src)?;
            } else {
                fs::remove_file(src)?;
            }
        }
        Wipe => wipe(src, p)?,
        Duplicate => {
            let target = available(src, "copie");
            copy_new(src, &target, p)?;
            report.undo.push(Undo::created(&target)?);
        }
        Symlink | RelativeLink | HardLink => {
            let mut target = req.dest.join(file);
            if target.symlink_metadata().is_ok() {
                target = available(&target, "lien");
            }
            match req.op {
                HardLink => fs::hard_link(src, &target)?,
                RelativeLink => {
                    let folder = req.dest.canonicalize()?;
                    let parent = src.parent().unwrap_or(src).canonicalize()?;
                    std::os::unix::fs::symlink(relative(&folder, &parent.join(file)), &target)?;
                }
                _ => std::os::unix::fs::symlink(src, &target)?,
            }
            report.undo.push(Undo::created(&target)?);
        }
        Mkdir | Touch => unreachable!(),
    }
    Ok(true)
}
/// Copie ou déplace seulement les fichiers qui passent le filtre. Les dossiers
/// d'origine restent en place.
fn sifted(
    req: &Request,
    filter: &crate::clause::Ready,
    p: &Progress,
    report: &mut Report,
) -> io::Result<()> {
    if !req.input.is_empty() && req.sources.len() > 1 && !req.input.contains('*') {
        return Err(io::Error::other("Un même nom pour plusieurs éléments"));
    }
    let mut list = vec![];
    for src in &req.sources {
        let file = src
            .file_name()
            .ok_or_else(|| io::Error::other("Chemin invalide"))?;
        let top = if req.input.is_empty() {
            req.dest.join(file)
        } else {
            req.dest.join(masked(&file.to_string_lossy(), &req.input))
        };
        if src.symlink_metadata()?.is_dir()
            && req.dest.canonicalize()?.starts_with(src.canonicalize()?)
        {
            return Err(io::Error::other(
                "Impossible de copier un dossier dans lui-même",
            ));
        }
        for item in walkdir::WalkDir::new(src).follow_root_links(false) {
            p.check()?;
            let item = item?;
            if item.file_type().is_dir()
                || !filter.keeps(&crate::files::Entry::read(item.path().to_owned()))
            {
                continue;
            }
            let rel = item.path().strip_prefix(src).map_err(io::Error::other)?;
            let target = if rel.as_os_str().is_empty() {
                top.clone()
            } else {
                top.join(rel)
            };
            list.push((item.path().to_owned(), target));
        }
    }
    p.count.store(list.len(), Relaxed);
    let mut done = 0;
    for (n, (src, target)) in list.iter().enumerate() {
        p.start(src)?;
        fs::create_dir_all(target.parent().unwrap_or(&req.dest))?;
        done += usize::from(transfer(src, target, req.op == Operation::Move, p, report)?);
        p.done.store(done, Relaxed);
        p.cursor.store(n + 1, Relaxed);
    }
    report.message = format!(
        "{done} fichier(s) sur {} retenus par le filtre · {}",
        list.len(),
        req.summary()
    );
    Ok(())
}
pub fn files(req: &Request, p: &Progress, report: &mut Report) -> io::Result<()> {
    use Operation::*;
    if let Some(result) = crate::vault::files(req, p, report) {
        return result;
    }
    if matches!(req.op, Rename | Touch) && !valid_name(&req.input) {
        return Err(io::Error::other("Nom invalide"));
    }
    if req.op == Mkdir {
        let list = folder_list(&req.input).map_err(io::Error::other)?;
        for rel in &list {
            let path = req.dest.join(rel);
            // Le premier dossier absent du chemin suffit pour l'annulation.
            let first = path
                .ancestors()
                .take_while(|a| a.symlink_metadata().is_err())
                .last()
                .map(Path::to_owned);
            let Some(first) = first else {
                return Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    format!("Existe déjà · {}", path.display()),
                ));
            };
            fs::create_dir_all(&path)?;
            report.undo.push(Undo::created(&first)?);
            p.done.fetch_add(1, Relaxed);
        }
        return Ok(());
    }
    if req.op == Touch {
        let path = req.dest.join(&req.input);
        match req.sources.first() {
            // À partir d'un modèle.
            Some(model) => copy_new(model, &path, p)?,
            None => fs::File::create_new(&path).map(drop)?,
        }
        report.undo.push(Undo::created(&path)?);
        return Ok(());
    }
    if req.op == Rename && req.sources.len() != 1 {
        return Err(io::Error::other("Sélection invalide"));
    }
    p.count.store(req.sources.len(), Relaxed);
    if matches!(req.op, Copy | Move) {
        p.prepare(req)?;
    }
    p.existing
        .store(req.mode == crate::files::Mode::Existing, Relaxed);
    if let Some(choice) = match req.mode {
        Mode::Ask => None,
        Mode::Newer | Mode::Existing => Some(Choice::Newer),
        Mode::Skip => Some(Choice::Skip),
        Mode::Both => Some(Choice::Both),
        Mode::Replace => Some(Choice::Replace),
    } {
        *p.apply_all.lock().unwrap() = Some(choice);
        p.merge_dirs.store(req.mode != Mode::Skip, Relaxed);
    }
    if let Some(filter) = crate::clause::Ready::new(&req.filter).map_err(io::Error::other)?
        && matches!(req.op, Copy | Move)
    {
        return sifted(req, &filter, p, report);
    }
    let mut skipped = 0;
    for (index, src) in req.sources.iter().enumerate() {
        p.start(src)?;
        let file = src
            .file_name()
            .ok_or_else(|| io::Error::other("Chemin invalide"))?;
        match single(req, src, file, p, report) {
            Ok(true) => {}
            Ok(false) => {
                skipped += 1;
                p.cursor.store(index + 1, Relaxed);
                continue;
            }
            Err(e) if p.quiet.load(Relaxed) && !p.stop.load(Relaxed) => {
                p.verifying.store(false, Relaxed);
                p.failed.lock().unwrap().push((src.clone(), e.to_string()));
                p.cursor.store(index + 1, Relaxed);
                continue;
            }
            Err(e) => return Err(e),
        }
        p.done.fetch_add(1, Relaxed);
        p.cursor.store(index + 1, Relaxed);
    }
    if matches!(req.op, Copy | Move) {
        let done = p.done.load(Relaxed);
        let verb = if req.op == Copy {
            "copié"
        } else {
            "déplacé"
        };
        let suffix = if done > 1 { "s" } else { "" };
        report.message = format!("{done} élément{suffix} {verb}{suffix}");
        if skipped > 0 {
            report.message.push_str(&format!(
                ", {skipped} ignoré{}",
                if skipped > 1 { "s" } else { "" }
            ));
        }
        let bytes = p.bytes.load(Relaxed);
        if bytes > 0 {
            report.message.push_str(&format!(" · {}", size(bytes)));
        }
        report.message.push_str(&format!(" · {}", req.summary()));
    }
    let failed = p.failed.lock().unwrap();
    if !failed.is_empty() {
        if report.message.is_empty() {
            report.message = format!("{} · {}", req.op.label(), p.done.load(Relaxed));
        }
        report
            .message
            .push_str(&format!("\n{} échec(s) :", failed.len()));
        for (path, e) in failed.iter().take(20) {
            report
                .message
                .push_str(&format!("\n{} — {e}", path.display()));
        }
        report.failed = Some(Request {
            sources: failed.iter().map(|f| f.0.clone()).collect(),
            ..req.clone()
        });
    }
    Ok(())
}

/// Les noms libérés par le lot lui-même peuvent être repris : ces éléments
/// passent par un nom provisoire, ce qui permet les échanges.
fn rename_all(items: &[(PathBuf, PathBuf)], p: &Progress, report: &mut Report) -> io::Result<()> {
    if let Some(result) = crate::vault::rename(items, p) {
        return result;
    }
    p.count.store(items.len(), Relaxed);
    let sources: std::collections::HashSet<_> = items.iter().map(|i| &i.0).collect();
    let targets: std::collections::HashSet<_> = items.iter().map(|i| &i.1).collect();
    if targets.len() != items.len() {
        return Err(io::Error::other("Deux éléments auraient le même nom"));
    }
    for (from, to) in items {
        p.start(from)?;
        if to.symlink_metadata().is_ok() && !sources.contains(to) {
            return Err(io::Error::other(format!(
                "Nom déjà utilisé · {}",
                to.display()
            )));
        }
    }
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let mut first = vec![];
    let mut second = vec![];
    for (n, (from, to)) in items.iter().enumerate() {
        if sources.contains(to) || targets.contains(from) {
            let hold = from.with_file_name(format!(".calypso-nom-{stamp}-{n}"));
            first.push((from.clone(), hold.clone()));
            second.push((hold, to.clone()));
        } else {
            second.push((from.clone(), to.clone()));
        }
    }
    let mut done: Vec<&(PathBuf, PathBuf)> = vec![];
    for pair in first.iter().chain(&second) {
        if let Err(e) = p.start(&pair.0).and_then(|_| rename_new(&pair.0, &pair.1)) {
            let failed: Vec<_> = done
                .iter()
                .rev()
                .filter(|(from, to)| rename_new(to, from).is_err())
                .map(|(_, to)| to.display().to_string())
                .collect();
            p.done.store(failed.len(), Relaxed);
            if failed.is_empty() {
                return Err(e);
            }
            return Err(io::Error::other(format!(
                "{e}\nNon restaurés · {}",
                failed.join(", ")
            )));
        }
        done.push(pair);
    }
    for (from, to) in items {
        report.undo.push(Undo::new(to, from)?);
        p.done.fetch_add(1, Relaxed);
    }
    Ok(())
}
