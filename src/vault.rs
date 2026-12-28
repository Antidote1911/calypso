//! Une archive se parcourt comme un dossier : `/x/a.zip/dossier/fichier`.
//! Lire extrait vers un dossier privé ; modifier réécrit l'archive à côté puis
//! la remplace d'un seul geste.
use super::*;
use files::{Listing, Operation, Request, permission_text};
use jobs::{Progress, Report};
use packed::Member;
use std::collections::HashMap;
use std::fs::{self, File};
use std::io;
use std::process::{Command, Stdio};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::SystemTime;

/// Archive et chemin intérieur, si ce chemin passe par une archive.
pub fn split(path: &Path) -> Option<(PathBuf, PathBuf)> {
    // Presque toujours faux : aucun accès au disque dans ce cas.
    let likely = |p: &&Path| archives::suffix(p).is_some();
    let archive = path.ancestors().filter(likely).find(|p| p.is_file())?;
    let inner = path.strip_prefix(archive).ok()?.to_owned();
    Some((archive.to_owned(), inner))
}
/// Élément rangé dans une archive, l'archive elle-même exclue.
pub fn inside(path: &Path) -> bool {
    split(path).is_some_and(|(_, inner)| !inner.as_os_str().is_empty())
}
/// Dossier réel le plus proche, pour lancer un programme.
pub fn outside(path: &Path) -> PathBuf {
    match split(path) {
        Some((archive, _)) => archive.parent().unwrap_or(Path::new("/")).to_owned(),
        None => path.to_owned(),
    }
}

// ---- Mots de passe de la session -------------------------------------------

fn keys() -> &'static Mutex<HashMap<PathBuf, String>> {
    static KEYS: OnceLock<Mutex<HashMap<PathBuf, String>>> = OnceLock::new();
    KEYS.get_or_init(Default::default)
}
/// Gardé en mémoire seulement, jusqu'à la fermeture.
pub fn remember(archive: &Path, pass: &str) {
    let mut keys = keys().lock().unwrap();
    if pass.is_empty() {
        keys.remove(archive);
    } else {
        keys.insert(archive.to_owned(), pass.to_owned());
    }
}
fn key(archive: &Path) -> String {
    keys()
        .lock()
        .unwrap()
        .get(archive)
        .cloned()
        .unwrap_or_default()
}

// ---- Lecture ---------------------------------------------------------------

type Stamp = (PathBuf, u64, Option<SystemTime>, String);
fn stamp(archive: &Path) -> io::Result<Stamp> {
    let m = archive.metadata()?;
    Ok((archive.to_owned(), m.len(), m.modified().ok(), key(archive)))
}
/// Catalogue, gardé pour les dernières archives ouvertes.
pub fn members(archive: &Path) -> io::Result<Arc<Vec<Member>>> {
    type Kept = Vec<(Stamp, Arc<Vec<Member>>)>;
    static CACHE: Mutex<Kept> = Mutex::new(Vec::new());
    let stamp = stamp(archive)?;
    if let Some((_, list)) = CACHE.lock().unwrap().iter().find(|(s, _)| *s == stamp) {
        return Ok(list.clone());
    }
    let list = Arc::new(packed::catalog(archive, &stamp.3)?);
    let mut cache = CACHE.lock().unwrap();
    cache.retain(|(s, _)| s.0 != stamp.0);
    cache.insert(0, (stamp, list.clone()));
    cache.truncate(4);
    Ok(list)
}
/// Contenu d'un dossier de l'archive.
pub fn listing(archive: &Path, inner: &Path, hidden: bool) -> io::Result<Listing> {
    let list = members(archive)?;
    let mut rows: BTreeMap<PathBuf, Entry> = BTreeMap::new();
    let mut known = inner.as_os_str().is_empty();
    let mut out = Listing::default();
    for m in list.iter() {
        let Ok(rel) = m.path.strip_prefix(inner) else {
            continue;
        };
        known |= m.dir || rel != Path::new("");
        let Some(first) = rel.iter().next() else {
            continue;
        };
        let deeper = rel.iter().nth(1).is_some();
        let path = archive.join(inner).join(first);
        if let Some(e) = rows.get_mut(&path) {
            if !deeper {
                e.modified = m.modified;
                e.dress();
            }
            continue;
        }
        rows.insert(path.clone(), entry(path, m, deeper));
    }
    if !known {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            "Ce dossier n’existe pas dans l’archive",
        ));
    }
    for e in rows.into_values() {
        if !hidden && e.name.starts_with('.') || files::rules::never(e.name.as_ref()) {
            out.hidden += 1;
        } else {
            out.rows.push(e);
        }
    }
    out.space = files::space(archive);
    Ok(out)
}
fn entry(path: PathBuf, m: &Member, deeper: bool) -> Entry {
    let mut e = Entry::read(path);
    e.dir = deeper || m.dir;
    e.link = m.link && !deeper;
    e.kind = if e.link {
        "Lien".into()
    } else if e.dir {
        "Dossier".into()
    } else {
        e.path
            .extension()
            .and_then(|s| s.to_str())
            .map_or("Fichier".into(), str::to_uppercase)
    };
    if !e.dir {
        e.bytes = m.bytes;
    }
    if !deeper {
        e.modified = m.modified;
        e.mode = m
            .mode
            .map(|m| permission_text(m & 0o7777))
            .unwrap_or_default();
    }
    e.extra.locked = false;
    e.extra.broken = false;
    e.dress();
    e
}

// ---- Extraction ------------------------------------------------------------

/// Extrait des éléments dans `out`, rangés par leur seul nom. Une liste vide
/// extrait tout.
pub fn pull(archive: &Path, wanted: &[PathBuf], out: &Path, p: &Progress) -> io::Result<()> {
    let pass = key(archive);
    // Chemin de sortie d'un membre, s'il est demandé.
    let place = |path: &Path| -> Option<PathBuf> {
        if wanted.is_empty() {
            return Some(out.join(path));
        }
        let top = wanted.iter().find(|w| path.starts_with(w))?;
        let base = top.parent().unwrap_or(Path::new(""));
        Some(out.join(path.strip_prefix(base).ok()?))
    };
    packed::spill(archive, &pass, &place, p)
}
static DIR: OnceLock<PathBuf> = OnceLock::new();
pub fn session() -> io::Result<&'static Path> {
    if let Some(d) = DIR.get() {
        return Ok(d);
    }
    let dir = tempfile::Builder::new()
        .prefix("calypso-lu-")
        .tempdir()?
        .keep();
    Ok(DIR.get_or_init(|| dir))
}
/// Efface les fichiers extraits pour être lus.
pub fn clean() {
    if let Some(dir) = DIR.get() {
        let _ = fs::remove_dir_all(dir);
    }
}
/// Fichier réel à lire : une copie extraite si le chemin est dans une archive.
pub fn fetch(path: &Path) -> io::Result<PathBuf> {
    let Some((archive, inner)) = split(path).filter(|(_, i)| !i.as_os_str().is_empty()) else {
        return Ok(path.to_owned());
    };
    let mark = blake3::hash(format!("{:?}{inner:?}", stamp(&archive)?).as_bytes());
    let dir = session()?.join(&mark.to_hex()[..24]);
    let done = dir.join(inner.file_name().unwrap_or_default());
    if done.exists() {
        return Ok(done);
    }
    let stage = tempfile::Builder::new()
        .prefix("tmp-")
        .tempdir_in(session()?)?;
    pull(
        &archive,
        std::slice::from_ref(&inner),
        stage.path(),
        &Progress::default(),
    )?;
    let from = stage.path().join(inner.file_name().unwrap_or_default());
    if !from.exists() {
        return Err(io::ErrorKind::NotFound.into());
    }
    // Une modification serait perdue : le fichier est en lecture seule.
    if from.is_file() {
        let mut perms = from.metadata()?.permissions();
        perms.set_readonly(true);
        fs::set_permissions(&from, perms)?;
    }
    fs::create_dir_all(&dir)?;
    match fs::rename(&from, &done) {
        Err(_) if done.exists() => Ok(done),
        Err(e) => Err(e),
        Ok(()) => Ok(done),
    }
}

// ---- Modification ----------------------------------------------------------

#[derive(Debug)]
pub enum Edit {
    Remove(PathBuf),
    Rename(PathBuf, PathBuf),
    /// Fichier ou dossier réel, et sa place dans l'archive.
    Add(PathBuf, PathBuf),
    Mkdir(PathBuf),
}
/// Nouveau chemin d'un membre, ou rien s'il disparaît.
fn moved(path: &Path, edits: &[Edit]) -> Option<PathBuf> {
    for e in edits {
        match e {
            Edit::Remove(gone) if path.starts_with(gone) => return None,
            Edit::Rename(from, to) => {
                if let Ok(rest) = path.strip_prefix(from) {
                    return Some(if rest.as_os_str().is_empty() {
                        to.clone()
                    } else {
                        to.join(rest)
                    });
                }
            }
            _ => {}
        }
    }
    Some(path.to_owned())
}
fn utf8(path: &Path) -> io::Result<&str> {
    path.to_str()
        .filter(|s| !s.contains(['\\', '\n', '\r']))
        .ok_or_else(|| io::Error::other("Nom refusé par ce format d’archive"))
}
/// Vérifie que les fichiers ajoutés sont ordinaires.
fn plain_tree(root: &Path) -> io::Result<()> {
    for item in walkdir::WalkDir::new(root).follow_root_links(false) {
        let item = item?;
        if !item.file_type().is_file() && !item.file_type().is_dir() {
            return Err(io::Error::other(format!(
                "Lien ou fichier spécial · {}",
                item.path().display()
            )));
        }
    }
    Ok(())
}
pub fn amend(archive: &Path, edits: &[Edit], p: &Progress) -> io::Result<()> {
    let suffix = archives::suffix(archive);
    if matches!(suffix, Some(".rar" | ".iso")) {
        return Err(io::Error::other("Ce format d’archive est en lecture seule"));
    }
    let before = stamp(archive)?;
    let list = members(archive)?;
    let mut names = BTreeSet::new();
    let mut folders = BTreeSet::new();
    for m in list.iter() {
        if let Some(path) = moved(&m.path, edits) {
            if !m.dir && !names.insert(path.clone()) {
                return Err(io::Error::other(format!(
                    "Nom déjà utilisé · {}",
                    path.display()
                )));
            }
            folders.extend(path.ancestors().skip(1).map(Path::to_owned));
            if m.dir {
                folders.insert(path);
            }
        }
    }
    for e in edits {
        if let Edit::Add(src, at) = e {
            plain_tree(src)?;
            if names.contains(at) || folders.contains(at) {
                return Err(io::Error::other(format!(
                    "Nom déjà utilisé · {}",
                    at.display()
                )));
            }
            if archive.canonicalize()?.starts_with(src.canonicalize()?) {
                return Err(io::Error::other("Le dossier contient l’archive elle-même"));
            }
        }
    }
    if names.intersection(&folders).next().is_some() {
        return Err(io::Error::other(
            "Un fichier et un dossier auraient le même nom",
        ));
    }
    let meta = archive.metadata()?;
    let parent = archive.parent().unwrap_or(Path::new("/"));
    let stage = tempfile::Builder::new()
        .prefix(".calypso-")
        .tempdir_in(parent)?;
    // 7-Zip ajoute lui-même une extension à un nom qui n'en a pas.
    let new = stage
        .path()
        .join(format!("archive{}", suffix.unwrap_or("")));
    let sealed = !before.3.is_empty() || suffix == Some(".zip") && packed::sealed(archive)?;
    match suffix {
        Some(".zip") if !sealed => zip(archive, &new, edits, p)?,
        Some(".zip" | ".7z") => seven(archive, stage.path(), &new, edits, &list, &before.3, p)?,
        _ => tar(archive, &new, edits, p)?,
    }
    p.check()?;
    // Relire avant de remplacer : une archive abîmée ne doit jamais prendre la place.
    packed::catalog_as(&new, suffix, &before.3)?;
    if stamp(archive)? != before {
        return Err(io::Error::other("L’archive a changé pendant l’opération"));
    }
    fs::set_permissions(&new, meta.permissions())?;
    File::open(&new)?.sync_all()?;
    fs::rename(&new, archive)?;
    File::open(parent)?.sync_all()
}
/// Fichiers et dossiers à ajouter, avec leur place.
fn additions(edits: &[Edit]) -> io::Result<Vec<(Option<PathBuf>, PathBuf)>> {
    let mut out = vec![];
    for e in edits {
        match e {
            Edit::Mkdir(at) => out.push((None, at.clone())),
            Edit::Add(src, at) => {
                for item in walkdir::WalkDir::new(src).sort_by_file_name() {
                    let item = item?;
                    let rel = item.path().strip_prefix(src).map_err(io::Error::other)?;
                    let to = if rel.as_os_str().is_empty() {
                        at.clone()
                    } else {
                        at.join(rel)
                    };
                    let file = item.file_type().is_file().then(|| item.path().to_owned());
                    out.push((file, to));
                }
            }
            _ => {}
        }
    }
    Ok(out)
}
fn zip(archive: &Path, new: &Path, edits: &[Edit], p: &Progress) -> io::Result<()> {
    let mut old = zip::ZipArchive::new(File::open(archive)?)?;
    let mut out = zip::ZipWriter::new(File::create_new(new)?);
    out.set_raw_comment(old.comment().to_vec().into_boxed_slice());
    for i in 0..old.len() {
        p.check()?;
        let item = old.by_index_raw(i)?;
        let clean = packed::tidy(Path::new(item.name()));
        let Some(to) = moved(&clean, edits) else {
            continue;
        };
        if to == clean {
            out.raw_copy_file(item)?;
        } else {
            let mut name = utf8(&to)?.to_owned();
            if item.is_dir() {
                name.push('/');
            }
            out.raw_copy_file_rename(item, name)?;
        }
    }
    for (file, at) in additions(edits)? {
        p.start(&at)?;
        match file {
            None => out.add_directory(utf8(&at)?, archives::zip_options(None, None))?,
            Some(src) => {
                let mut input = File::open(&src)?;
                let meta = input.metadata()?;
                out.start_file(utf8(&at)?, archives::zip_options(Some(&meta), None))?;
                p.stream(&mut input, &mut out)?;
            }
        }
    }
    out.finish()?.sync_all()
}
fn tar(archive: &Path, new: &Path, edits: &[Edit], p: &Progress) -> io::Result<()> {
    let mut old = archives::tar_input(archive)?;
    let output = archives::Packer::new(File::create_new(new)?, archives::suffix(archive), None)?;
    let mut out = tar::Builder::new(output);
    out.follow_symlinks(false);
    for item in old.entries()? {
        p.check()?;
        let mut item = item?;
        let path = packed::tidy(&item.path()?);
        let mut header = item.header().clone();
        if path.as_os_str().is_empty() {
            // Racine « ./ ».
            out.append(&header, io::empty())?;
            continue;
        }
        let Some(to) = moved(&path, edits) else {
            continue;
        };
        match item.link_name()?.map(|l| l.into_owned()) {
            Some(target) => {
                let hard = header.entry_type().is_hard_link();
                let target = if hard {
                    moved(&packed::tidy(&target), edits).ok_or_else(|| {
                        io::Error::other("Un lien physique dépend d’un fichier supprimé")
                    })?
                } else {
                    target
                };
                out.append_link(&mut header, &to, &target)?;
            }
            None => out.append_data(&mut header, &to, &mut item)?,
        }
    }
    for (file, at) in additions(edits)? {
        p.start(&at)?;
        match file {
            Some(src) => archives::tar_file(&mut out, &src, &at, p)?,
            None => {
                let mut header = tar::Header::new_gnu();
                header.set_entry_type(tar::EntryType::Directory);
                header.set_mode(0o755);
                header.set_size(0);
                header.set_mtime(chrono::Utc::now().timestamp().max(0) as u64);
                out.append_data(&mut header, &at, io::empty())?;
            }
        }
    }
    out.into_inner()?.finish()?.sync_all()
}
fn seven(
    archive: &Path,
    stage: &Path,
    new: &Path,
    edits: &[Edit],
    list: &[Member],
    pass: &str,
    p: &Progress,
) -> io::Result<()> {
    fs::copy(archive, new)?;
    let kind = if archives::suffix(archive) == Some(".zip") {
        "-tzip"
    } else {
        "-t7z"
    };
    let run = |verb: &str, extra: &[&str], names: &[PathBuf], dir: &Path| {
        for chunk in names.chunks(400) {
            let mut cmd = Command::new("7z");
            cmd.current_dir(dir)
                .args([verb, "-spd", "-y", "-mmt=2", kind])
                .args(extra)
                .stdout(Stdio::null());
            if !pass.is_empty() {
                cmd.arg("-p");
            }
            cmd.arg("--").arg(new).args(chunk);
            packed::attend(packed::seven(&mut cmd, pass)?, p)?;
        }
        io::Result::Ok(())
    };
    let mut gone = vec![];
    let mut names = vec![];
    for m in list {
        match moved(&m.path, edits) {
            None => gone.push(m.path.clone()),
            Some(to) if to != m.path => names.extend([m.path.clone(), to]),
            _ => {}
        }
    }
    run("d", &[], &gone, stage)?;
    run("rn", &[], &names, stage)?;
    // p7zip 16 suit les liens vers les dossiers, mais pour un fichier il
    // archiverait le texte du lien à la place du contenu.
    let tree = stage.join("ajouts");
    fs::create_dir(&tree)?;
    let mut tops = BTreeSet::new();
    for e in edits {
        let at = match e {
            Edit::Add(_, at) | Edit::Mkdir(at) => at,
            _ => continue,
        };
        let place = tree.join(at);
        fs::create_dir_all(place.parent().unwrap_or(&tree))?;
        match e {
            Edit::Add(src, _) if src.is_dir() => {
                std::os::unix::fs::symlink(src.canonicalize()?, &place)?;
            }
            Edit::Add(src, _) => {
                p.start(src)?;
                if fs::hard_link(src, &place).is_err() {
                    // Entre volumes, préparer une copie dans le dossier privé.
                    let mut input = File::open(src)?;
                    let meta = input.metadata()?;
                    let mut output = File::create_new(&place)?;
                    p.stream(&mut input, &mut output)?;
                    output.set_modified(meta.modified()?)?;
                    output.set_permissions(meta.permissions())?;
                }
            }
            _ => fs::create_dir_all(&place)?,
        }
        tops.insert(at.clone());
    }
    let mut options = vec![];
    if kind == "-tzip" && !pass.is_empty() {
        options.push("-mem=AES256");
    }
    run("a", &options, &tops.into_iter().collect::<Vec<_>>(), &tree)
}
/// Place libre dans l'archive : « nom (2).txt » si le nom est pris.
fn vacant(list: &[Member], taken: &BTreeSet<PathBuf>, at: PathBuf) -> PathBuf {
    let busy = |p: &Path| taken.contains(p) || list.iter().any(|m| m.path.starts_with(p));
    if !busy(&at) {
        return at;
    }
    let stem = at
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let ext = at.extension().map(|e| format!(".{}", e.to_string_lossy()));
    (2..)
        .map(|n| at.with_file_name(format!("{stem} ({n}){}", ext.as_deref().unwrap_or(""))))
        .find(|p| !busy(p))
        .unwrap()
}

// ---- Opérations du gestionnaire --------------------------------------------

/// Traite une demande qui touche une archive ; `None` si elle n'en touche pas.
pub fn files(req: &Request, p: &Progress, report: &mut Report) -> Option<io::Result<()>> {
    use Operation::*;
    let from = req.sources.iter().any(|s| inside(s));
    let into = match req.op {
        Copy | Move | Mkdir | Touch | Symlink | RelativeLink | HardLink => split(&req.dest),
        _ => None,
    };
    (from || into.is_some()).then(|| work(req, into, p, report))
}
/// Renommage en série dans une seule archive.
pub fn rename(items: &[(PathBuf, PathBuf)], p: &Progress) -> Option<io::Result<()>> {
    if !items.iter().any(|(a, _)| inside(a)) {
        return None;
    }
    Some((|| {
        let mut edits = vec![];
        let mut archive = None;
        for (a, b) in items {
            let ((one, from), (two, to)) = split(a).zip(split(b)).ok_or_else(other_place)?;
            if one != two || archive.as_ref().is_some_and(|x| *x != one) {
                return Err(other_place());
            }
            archive = Some(one);
            edits.push(Edit::Rename(from, to));
        }
        amend(&archive.ok_or_else(other_place)?, &edits, p)?;
        p.done.store(items.len(), Relaxed);
        Ok(())
    })())
}
fn other_place() -> io::Error {
    io::Error::other("Choisissez des éléments d’une même archive")
}
fn work(
    req: &Request,
    into: Option<(PathBuf, PathBuf)>,
    p: &Progress,
    report: &mut Report,
) -> io::Result<()> {
    use Operation::*;
    let mut inner: BTreeMap<PathBuf, Vec<PathBuf>> = BTreeMap::new();
    let mut real = vec![];
    for s in &req.sources {
        match split(s).filter(|(_, i)| !i.as_os_str().is_empty()) {
            Some((archive, path)) => inner.entry(archive).or_default().push(path),
            None => real.push(s.clone()),
        }
    }
    p.count.store(req.sources.len().max(1), Relaxed);
    let count = req.sources.len();
    match req.op {
        Trash | Delete | Wipe => {
            if !real.is_empty() {
                return Err(other_place());
            }
            for (archive, list) in &inner {
                let edits: Vec<_> = list.iter().cloned().map(Edit::Remove).collect();
                amend(archive, &edits, p)?;
            }
            report.message = format!("{count} élément(s) supprimé(s) de l’archive");
        }
        Rename => {
            let (archive, list) = inner.into_iter().next().ok_or_else(other_place)?;
            let [from] = &list[..] else {
                return Err(other_place());
            };
            if !valid_name(&req.input) {
                return Err(io::Error::other("Nom invalide"));
            }
            let to = from.with_file_name(&req.input);
            if members(&archive)?.iter().any(|m| m.path.starts_with(&to)) {
                return Err(io::ErrorKind::AlreadyExists.into());
            }
            amend(&archive, &[Edit::Rename(from.clone(), to)], p)?;
        }
        Mkdir | Touch => {
            let (archive, dir) = into.ok_or_else(other_place)?;
            let list = members(&archive)?;
            let stage = tempfile::tempdir()?;
            let mut edits = vec![];
            let names = if req.op == Mkdir {
                files::folder_list(&req.input).map_err(io::Error::other)?
            } else {
                vec![PathBuf::from(&req.input)]
            };
            for name in names {
                let at = dir.join(name);
                if list.iter().any(|m| m.path.starts_with(&at)) {
                    return Err(io::ErrorKind::AlreadyExists.into());
                }
                edits.push(if req.op == Mkdir {
                    Edit::Mkdir(at)
                } else {
                    let empty = match req.sources.first() {
                        Some(model) => fetch(model)?,
                        None => {
                            let path = stage.path().join("vide");
                            File::create(&path)?;
                            path
                        }
                    };
                    Edit::Add(empty, at)
                });
            }
            amend(&archive, &edits, p)?;
        }
        Symlink | RelativeLink | HardLink => {
            return Err(io::Error::other(
                "Pas de lien vers l’intérieur d’une archive",
            ));
        }
        Copy | Move | Duplicate => {
            let into = match req.op {
                Duplicate => {
                    let (archive, list) = inner.iter().next().ok_or_else(other_place)?;
                    let dir = list[0].parent().unwrap_or(Path::new("")).to_owned();
                    Some((archive.clone(), dir))
                }
                _ => into,
            };
            return match into {
                Some((archive, dir)) => insert(req, &archive, &dir, &inner, &real, p, report),
                None => bring(req, &inner, real, p, report),
            };
        }
    }
    p.done.store(count.max(1), Relaxed);
    Ok(())
}
/// Vers un vrai dossier : extraction à côté, puis déplacement ordinaire, qui
/// gère les conflits, les filtres et l'annulation.
fn bring(
    req: &Request,
    inner: &BTreeMap<PathBuf, Vec<PathBuf>>,
    real: Vec<PathBuf>,
    p: &Progress,
    report: &mut Report,
) -> io::Result<()> {
    if !real.is_empty() || inner.len() != 1 {
        return Err(other_place());
    }
    let (archive, list) = inner.iter().next().ok_or_else(other_place)?;
    let stage = tempfile::Builder::new()
        .prefix(".calypso-")
        .tempdir_in(&req.dest)?;
    pull(archive, list, stage.path(), p)?;
    let staged: Vec<_> = list
        .iter()
        .map(|l| stage.path().join(l.file_name().unwrap_or_default()))
        .collect();
    if let Some(lost) = staged.iter().position(|s| s.symlink_metadata().is_err()) {
        return Err(io::Error::other(format!(
            "Absent de l’archive · {}",
            list[lost].display()
        )));
    }
    p.done.store(0, Relaxed);
    p.bytes.store(0, Relaxed);
    let next = Request {
        sources: staged.clone(),
        op: Operation::Move,
        ..req.clone()
    };
    jobs::files(&next, p, report)?;
    // Une reprise ne peut pas repartir du dossier provisoire.
    report.failed = None;
    // Le déplacement s'annulerait vers ce dossier, déjà effacé.
    for u in &mut report.undo {
        u.forget_origin()?;
    }
    if req.op == Operation::Move {
        let gone: Vec<_> = list
            .iter()
            .zip(&staged)
            .filter(|(_, s)| s.symlink_metadata().is_err())
            .map(|(l, _)| Edit::Remove(l.clone()))
            .collect();
        if !gone.is_empty() {
            amend(archive, &gone, p)?;
        }
    }
    report.message = format!(
        "{} élément(s) extrait(s) de {} → {}",
        p.done.load(Relaxed),
        name(archive),
        req.dest.display()
    );
    Ok(())
}
/// Vers une archive.
fn insert(
    req: &Request,
    archive: &Path,
    dir: &Path,
    inner: &BTreeMap<PathBuf, Vec<PathBuf>>,
    real: &[PathBuf],
    p: &Progress,
    report: &mut Report,
) -> io::Result<()> {
    let filter = clause::Ready::new(&req.filter).map_err(io::Error::other)?;
    if filter.is_some() || !req.input.is_empty() && req.op != Operation::Duplicate {
        return Err(io::Error::other(
            "Le filtre et le changement de nom ne s’appliquent pas vers une archive",
        ));
    }
    let list = members(archive)?;
    let same = real.is_empty() && inner.keys().all(|a| a == archive);
    let mut taken = BTreeSet::new();
    let mut edits = vec![];
    let mut place = |path: &Path| {
        let at = vacant(
            &list,
            &taken,
            dir.join(path.file_name().unwrap_or_default()),
        );
        taken.insert(at.clone());
        at
    };
    let stage = tempfile::tempdir()?;
    if same && req.op == Operation::Move {
        for from in inner.values().flatten() {
            if dir.starts_with(from) {
                return Err(io::Error::other(
                    "Impossible de déplacer un dossier dans lui-même",
                ));
            }
            if from.parent() != Some(dir) {
                edits.push(Edit::Rename(from.clone(), place(from)));
            }
        }
        if edits.is_empty() {
            return Ok(());
        }
    } else {
        for (i, (other, wanted)) in inner.iter().enumerate() {
            let out = stage.path().join(i.to_string());
            fs::create_dir(&out)?;
            pull(other, wanted, &out, p)?;
            for w in wanted {
                let src = out.join(w.file_name().unwrap_or_default());
                edits.push(Edit::Add(src, place(w)));
            }
        }
        for src in real {
            edits.push(Edit::Add(src.clone(), place(src)));
        }
    }
    amend(archive, &edits, p)?;
    if req.op == Operation::Move && !same {
        for (other, wanted) in inner {
            let gone: Vec<_> = wanted.iter().cloned().map(Edit::Remove).collect();
            amend(other, &gone, p)?;
        }
        // Les originaux restent récupérables.
        for src in real {
            let before = SystemTime::now();
            trash::delete(src).map_err(io::Error::other)?;
            report.trashed.push((src.clone(), before));
        }
    }
    p.done.store(req.sources.len(), Relaxed);
    report.message = format!(
        "{} élément(s) ajouté(s) à {}",
        req.sources.len(),
        name(archive)
    );
    Ok(())
}

/// Extrait des archives entières : ici, ou chacune dans son dossier.
pub fn unfold(
    list: &[PathBuf],
    dest: &Path,
    separate: bool,
    p: &Progress,
    report: &mut Report,
) -> io::Result<()> {
    p.count.store(list.len(), Relaxed);
    for archive in list {
        let stage = tempfile::Builder::new()
            .prefix(".calypso-")
            .tempdir_in(dest)?;
        let out = stage.path().join("contenu");
        fs::create_dir(&out)?;
        pull(archive, &[], &out, p)?;
        if separate {
            let label = name(archive);
            let cut = archives::suffix(archive).map_or(0, str::len);
            let mut target = dest.join(&label[..label.len() - cut]);
            if target.symlink_metadata().is_ok() {
                target = jobs::available(&target, "extrait");
            }
            files::rename_new(&out, &target)?;
            report.undo.push(jobs::Undo::created(&target)?);
        } else {
            let mut sources: Vec<_> = fs::read_dir(&out)?
                .map(|e| e.map(|e| e.path()))
                .collect::<Result<_, _>>()?;
            sources.sort();
            let req = Request {
                sources,
                dest: dest.to_owned(),
                op: Operation::Move,
                ..Default::default()
            };
            let from = report.undo.len();
            jobs::files(&req, p, report)?;
            report.failed = None;
            for u in &mut report.undo[from..] {
                u.forget_origin()?;
            }
        }
    }
    p.done.store(list.len(), Relaxed);
    report.message = format!("{} archive(s) extraite(s) → {}", list.len(), dest.display());
    Ok(())
}

/// Nouveau fichier dans une archive.
pub fn write(path: &Path, data: &[u8], p: &Progress) -> io::Result<()> {
    let (archive, at) = split(path).ok_or_else(other_place)?;
    let stage = tempfile::tempdir()?;
    let file = stage.path().join("contenu");
    fs::write(&file, data)?;
    amend(&archive, &[Edit::Add(file, at)], p)
}
#[cfg(test)]
/// Lit au plus `max` octets d'un fichier, réel ou non.
pub fn head(path: &Path, max: u64) -> io::Result<Vec<u8>> {
    let mut out = vec![];
    use std::io::Read;
    File::open(fetch(path)?)?.take(max).read_to_end(&mut out)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn run(req: Request) -> Result<(), String> {
        jobs::Job::Files(req).run(&Progress::default()).map(drop)
    }
    fn names(dir: &Path) -> Vec<String> {
        let mut list: Vec<_> = files::scan(dir, true)
            .unwrap()
            .rows
            .into_iter()
            .map(|e| e.name)
            .collect();
        list.sort();
        list
    }
    fn tree(root: &Path) -> PathBuf {
        let top = root.join("projet");
        fs::create_dir_all(top.join("été/vide")).unwrap();
        fs::write(top.join("été/note.txt"), "bonjour").unwrap();
        fs::write(top.join("a *.txt"), "a").unwrap();
        fs::write(top.join("rien"), "").unwrap();
        fs::set_permissions(
            top.join("rien"),
            std::os::unix::fs::PermissionsExt::from_mode(0o755),
        )
        .unwrap();
        top
    }
    /// Lire, copier, déplacer, renommer, créer et supprimer dans chaque format.
    #[test]
    fn every_format_works_like_a_folder() {
        let base = tempfile::tempdir().unwrap();
        std::thread::scope(|s| {
            for ext in [
                ".zip", ".tar", ".tar.gz", ".tar.xz", ".tar.zst", ".tar.bz2", ".7z",
            ] {
                if ext == ".7z" && !linux::installed("7z") {
                    continue;
                }
                let root = base.path().join(&ext[1..]);
                s.spawn(move || like_a_folder(&root, ext));
            }
        });
    }
    fn like_a_folder(root: &Path, ext: &str) {
        fs::create_dir(root).unwrap();
        let top = tree(root);
        let file = root.join(format!("p{ext}"));
        archives::create(
            std::slice::from_ref(&top),
            &file,
            &Default::default(),
            &Progress::default(),
        )
        .unwrap();
        let inner = file.join("projet");
        assert_eq!(names(&file), ["projet"], "{ext}");
        assert_eq!(names(&inner), ["a *.txt", "rien", "été"], "{ext}");
        assert!(files::scan(&file.join("absent"), true).is_err());
        let rows = files::scan(&inner, true).unwrap().rows;
        assert!(rows.iter().find(|e| e.name == "été").unwrap().dir);
        let note = files::scan(&inner.join("été"), true).unwrap().rows;
        assert!(note.iter().any(|e| e.bytes == 7 && e.modified.is_some()));
        // Lire sans rien changer.
        assert_eq!(head(&inner.join("été/note.txt"), 99).unwrap(), b"bonjour");
        // Sortir par copie, avec un conflit réglé en gardant les deux.
        let out = root.join("sortie");
        fs::create_dir(&out).unwrap();
        fs::write(out.join("a *.txt"), "ancien").unwrap();
        run(Request {
            sources: vec![inner.join("été"), inner.join("a *.txt")],
            dest: out.clone(),
            op: Operation::Copy,
            mode: files::Mode::Both,
            ..Default::default()
        })
        .unwrap();
        assert_eq!(fs::read(out.join("été/note.txt")).unwrap(), b"bonjour");
        assert!(out.join("été/vide").is_dir());
        assert_eq!(fs::read(out.join("a *.txt")).unwrap(), b"ancien");
        assert_eq!(names(&out).len(), 3, "{:?}", names(&out));
        // Ajouter un dossier, un nom déjà pris, un dossier vide et un fichier.
        let more = root.join("ajout");
        fs::create_dir(&more).unwrap();
        fs::write(more.join("x"), "neuf").unwrap();
        fs::write(root.join("rien"), "plein").unwrap();
        run(Request {
            sources: vec![more.clone(), root.join("rien")],
            dest: inner.clone(),
            op: Operation::Copy,
            ..Default::default()
        })
        .unwrap();
        assert_eq!(
            head(&inner.join("ajout/x"), 9)
                .unwrap_or_else(|e| panic!("{ext} {e} {:?}", names(&inner))),
            b"neuf",
            "{ext}"
        );
        assert_eq!(head(&inner.join("rien (2)"), 9).unwrap(), b"plein");
        assert_eq!(head(&inner.join("rien"), 9).unwrap(), b"");
        let make = |op, input: &str| {
            run(Request {
                dest: inner.clone(),
                op,
                input: input.into(),
                ..Default::default()
            })
        };
        make(Operation::Mkdir, "neuf").unwrap();
        make(Operation::Touch, "vide.txt").unwrap();
        assert!(make(Operation::Touch, "vide.txt").is_err());
        // Renommer un dossier entraîne son contenu.
        run(Request {
            sources: vec![inner.join("été")],
            op: Operation::Rename,
            input: "hiver".into(),
            ..Default::default()
        })
        .unwrap();
        assert_eq!(head(&inner.join("hiver/note.txt"), 99).unwrap(), b"bonjour");
        // Échange de deux noms en un seul lot.
        let swap = [
            (inner.join("a *.txt"), inner.join("rien (2)")),
            (inner.join("rien (2)"), inner.join("a *.txt")),
        ];
        super::rename(&swap, &Progress::default()).unwrap().unwrap();
        assert_eq!(head(&inner.join("a *.txt"), 9).unwrap(), b"plein", "{ext}");
        // Déplacer dans l'archive, puis hors de l'archive.
        run(Request {
            sources: vec![inner.join("ajout/x")],
            dest: inner.join("neuf"),
            op: Operation::Move,
            ..Default::default()
        })
        .unwrap();
        run(Request {
            sources: vec![inner.join("neuf/x")],
            dest: root.to_owned(),
            op: Operation::Move,
            ..Default::default()
        })
        .unwrap();
        assert_eq!(fs::read(root.join("x")).unwrap(), b"neuf");
        assert!(head(&inner.join("neuf/x"), 9).is_err());
        run(Request {
            sources: vec![inner.join("hiver"), inner.join("rien")],
            op: Operation::Delete,
            ..Default::default()
        })
        .unwrap();
        let left = names(&inner);
        assert!(
            !left.iter().any(|n| n == "hiver" || n == "rien"),
            "{ext} {left:?}"
        );
        // Aucun dossier provisoire oublié.
        assert!(!names(root).iter().any(|n| n.starts_with(".calypso-")));
        // Une archive entière, directement ici puis dans son dossier.
        let here = root.join("ici");
        fs::create_dir(&here).unwrap();
        for separate in [false, true] {
            jobs::Job::Unfold(vec![file.clone()], here.clone(), separate)
                .run(&Progress::default())
                .unwrap();
        }
        assert_eq!(names(&here), ["p", "projet"], "{ext}");
        assert_eq!(fs::read(here.join("p/projet/a *.txt")).unwrap(), b"plein");
    }
    #[test]
    fn links_are_shown_but_refused_and_damage_never_replaces() {
        let root = tempfile::tempdir().unwrap();
        let file = root.path().join("l.tar");
        let mut tar = tar::Builder::new(File::create(&file).unwrap());
        let mut header = tar::Header::new_gnu();
        header.set_entry_type(tar::EntryType::Symlink);
        header.set_size(0);
        tar.append_link(&mut header, "lien", "/etc/passwd").unwrap();
        tar.into_inner().unwrap();
        assert!(files::scan(&file, true).unwrap().rows[0].link);
        assert!(fetch(&file.join("lien")).is_err());
        // Le lien survit à une modification.
        amend(&file, &[Edit::Mkdir("d".into())], &Progress::default()).unwrap();
        assert_eq!(names(&file), ["d", "lien"]);
        assert!(
            files::scan(&file, true)
                .unwrap()
                .rows
                .iter()
                .any(|e| e.link)
        );
        let bad = root.path().join("x.zip");
        fs::write(&bad, "pas un zip").unwrap();
        assert!(amend(&bad, &[Edit::Mkdir("d".into())], &Progress::default()).is_err());
        assert_eq!(fs::read(&bad).unwrap(), b"pas un zip");
        assert_eq!(split(Path::new("/usr/bin")), None);
    }
    #[test]
    fn protected_archives_stay_protected() {
        if !linux::installed("7z") {
            return;
        }
        let root = tempfile::tempdir().unwrap();
        let top = tree(root.path());
        for (ext, pass) in [("zip", "secret"), ("7z", "clé")] {
            let file = root.path().join(format!("secret.{ext}"));
            let options = archives::Options {
                pass: pass.into(),
                ..Default::default()
            };
            archives::create(
                std::slice::from_ref(&top),
                &file,
                &options,
                &Progress::default(),
            )
            .unwrap();
            let note = file.join("projet/été/note.txt");
            assert!(head(&note, 9).is_err());
            remember(&file, pass);
            assert_eq!(head(&note, 9).unwrap(), b"bonjour");
            let add = root.path().join("ajout");
            fs::write(&add, "caché").unwrap();
            amend(
                &file,
                &[Edit::Add(add, "ajout".into())],
                &Progress::default(),
            )
            .unwrap();
            assert_eq!(head(&file.join("ajout"), 9).unwrap(), "caché".as_bytes());
            remember(&file, "");
            assert!(head(&file.join("ajout"), 9).is_err());
        }
    }
}
