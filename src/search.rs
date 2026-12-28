use crate::clause::{Filter, Ready, loose, plain, within};
use crate::files::{Entry, Listing, scan_progress};
use crate::linux;
use crate::pattern::Pattern;
use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use walkdir::WalkDir;

#[derive(Default, Clone, PartialEq, Eq)]
pub enum Scope {
    #[default]
    Folder,
    Flat(bool),
    Find(Query),
    Duplicates(Query),
    Collection(String, Vec<PathBuf>),
}
impl Scope {
    pub fn label(&self) -> &str {
        match self {
            Self::Folder => "",
            Self::Flat(true) => "À plat · fichiers",
            Self::Flat(false) => "À plat",
            Self::Find(_) => "Résultats",
            Self::Duplicates(_) => "Doublons",
            Self::Collection(name, _) => name,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Query {
    pub pattern: String,
    pub text: String,
    pub min_kb: u64,
    pub max_kb: u64,
    pub days: u32,
    pub recursive: bool,
    pub case: bool,
    pub folders: bool,
    pub hidden: bool,
    pub regex: bool,
    pub text_regex: bool,
    /// « ete » trouve « Été ».
    pub accents: bool,
    /// Noms à ignorer ; un dossier ignoré n'est pas parcouru.
    pub exclude: String,
    pub from: String,
    pub to: String,
    /// Dossiers à parcourir à la place du dossier ouvert.
    pub roots: Vec<PathBuf>,
    pub filter: Filter,
    /// Interroger l'index du système au lieu du disque.
    pub indexed: bool,
    pub twins: Twins,
}
/// Ce qui fait un doublon.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Twins {
    #[default]
    Content,
    Name,
    NameSize,
    Size,
}
pub const TWINS: [(Twins, &str); 4] = [
    (Twins::Content, "Même contenu"),
    (Twins::NameSize, "Même nom et même taille"),
    (Twins::Name, "Même nom"),
    (Twins::Size, "Même taille"),
];
impl Default for Query {
    fn default() -> Self {
        Self {
            pattern: String::new(),
            text: String::new(),
            min_kb: 0,
            max_kb: 0,
            days: 0,
            recursive: true,
            case: false,
            folders: true,
            hidden: false,
            regex: false,
            text_regex: false,
            accents: false,
            exclude: String::new(),
            from: String::new(),
            to: String::new(),
            roots: vec![],
            filter: Filter::default(),
            indexed: false,
            twins: Twins::Content,
        }
    }
}

#[derive(Default)]
pub struct Cancel(pub Arc<AtomicBool>);
impl Drop for Cancel {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}
pub fn check(stop: &AtomicBool) -> io::Result<()> {
    if stop.load(Ordering::Relaxed) {
        Err(io::Error::other("Analyse arrêtée"))
    } else {
        Ok(())
    }
}

pub fn walk(
    root: &Path,
    hidden: bool,
    recursive: bool,
) -> impl Iterator<Item = walkdir::Result<walkdir::DirEntry>> {
    WalkDir::new(root)
        .min_depth(1)
        .max_depth(if recursive { usize::MAX } else { 1 })
        .follow_links(false)
        .into_iter()
        .filter_entry(move |e| hidden || !e.file_name().as_encoded_bytes().starts_with(b"."))
}

fn contains(
    path: &Path,
    pattern: &regex::bytes::Regex,
    stop: &AtomicBool,
    overlap: usize,
) -> io::Result<bool> {
    let mut file = File::open(path)?;
    let mut bytes = vec![0; 65536 + overlap];
    let mut offset = 0;
    loop {
        check(stop)?;
        let n = file.read(&mut bytes[offset..])?;
        if n == 0 {
            return Ok(false);
        }
        let total = n + offset;
        if pattern.is_match(&bytes[..total]) {
            return Ok(true);
        }
        offset = total.min(overlap);
        bytes.copy_within(total - offset..total, 0);
    }
}
pub fn digest(path: &Path, stop: &AtomicBool) -> io::Result<blake3::Hash> {
    let mut input = File::open(path)?;
    let mut state = blake3::Hasher::new();
    let mut buf = vec![0u8; 128 * 1024];
    loop {
        check(stop)?;
        let n = input.read(&mut buf)?;
        if n == 0 {
            return Ok(state.finalize());
        }
        state.update(&buf[..n]);
    }
}

fn duplicates(list: &mut Listing, twins: Twins, stop: &AtomicBool) -> io::Result<()> {
    use std::os::unix::fs::MetadataExt;
    let mut sizes = BTreeMap::<u64, Vec<Entry>>::new();
    let mut seen = std::collections::HashSet::new();
    for e in list.rows.drain(..) {
        if let Ok(meta) = e.path.symlink_metadata()
            && meta.is_file()
            && seen.insert((meta.dev(), meta.ino()))
        {
            sizes.entry(e.bytes).or_default().push(e);
        }
    }
    if twins != Twins::Content {
        let mut same = BTreeMap::<(String, u64), Vec<Entry>>::new();
        for e in sizes.into_values().flatten() {
            let name = if twins == Twins::Size {
                String::new()
            } else {
                e.key.clone()
            };
            let bytes = if twins == Twins::Name { 0 } else { e.bytes };
            same.entry((name, bytes)).or_default().push(e);
        }
        for (n, mut rows) in same.into_values().filter(|r| r.len() > 1).enumerate() {
            for e in &mut rows {
                e.group = n as _;
                e.group += 1;
            }
            list.rows.extend(rows);
        }
        return check(stop);
    }
    let mut group = 0;
    for (_, rows) in sizes.into_iter().rev().filter(|(_, r)| r.len() > 1) {
        let mut hashes = HashMap::<blake3::Hash, Vec<Entry>>::new();
        for row in rows {
            check(stop)?;
            match digest(&row.path, stop) {
                Ok(hash) => hashes.entry(hash).or_default().push(row),
                Err(_) => list.skipped += 1,
            }
        }
        let mut groups: Vec<_> = hashes
            .into_iter()
            .filter(|(_, rows)| rows.len() > 1)
            .collect();
        groups.sort_by_key(|(hash, _)| *hash.as_bytes());
        for (_, mut rows) in groups {
            group += 1;
            for e in &mut rows {
                e.group = group;
            }
            list.rows.extend(rows);
        }
    }
    check(stop)
}

#[cfg(test)]
pub fn read(root: &Path, scope: &Scope, hidden: bool, stop: &AtomicBool) -> io::Result<Listing> {
    read_with(root, scope, hidden, stop, None, |_| Ok(()))
}
pub fn read_with(
    root: &Path,
    scope: &Scope,
    hidden: bool,
    stop: &AtomicBool,
    changed: Option<&std::collections::BTreeSet<PathBuf>>,
    mut report: impl FnMut(&[Entry]) -> io::Result<()>,
) -> io::Result<Listing> {
    let query = match scope {
        Scope::Folder => return scan_progress(root, hidden, report),
        Scope::Collection(_, paths) => {
            let mut list = Listing::default();
            for path in paths {
                check(stop)?;
                if path.symlink_metadata().is_ok() {
                    list.rows.push(Entry::read(path.clone()));
                    report(&list.rows)?;
                } else {
                    list.skipped += 1;
                }
            }
            list.space = crate::files::space(root);
            return Ok(list);
        }
        Scope::Flat(files) => &Query {
            folders: !files,
            hidden,
            ..Default::default()
        },
        Scope::Find(q) | Scope::Duplicates(q) => q,
    };
    let dup = matches!(scope, Scope::Duplicates(_));
    let bad = |e: String| io::Error::other(e);
    let needle = if query.accents && !query.regex {
        plain(&query.pattern)
    } else {
        query.pattern.clone()
    };
    let masks = (!needle.trim().is_empty())
        .then(|| Pattern::new(&needle, query.regex, query.case))
        .transpose()
        .map_err(bad)?;
    let exclude = (!query.exclude.trim().is_empty())
        .then(|| Pattern::new(&query.exclude, false, false).map(|p| p.whole()))
        .transpose()
        .map_err(bad)?;
    let filter = Ready::new(&query.filter).map_err(bad)?;
    let content = (!query.text.is_empty() && !dup)
        .then(|| {
            let source = if query.text_regex {
                query.text.clone()
            } else if query.accents {
                loose(&query.text)
            } else {
                regex::escape(&query.text)
            };
            regex::bytes::RegexBuilder::new(&source)
                .case_insensitive(!query.case)
                .size_limit(1 << 22)
                .build()
        })
        .transpose()
        .map_err(|_| io::Error::other("Expression de contenu invalide"))?;
    let overlap = if query.text_regex {
        4096
    } else {
        query.text.len() * 4
    };
    let mut roots: Vec<&Path> = if query.roots.is_empty() {
        vec![root]
    } else {
        query.roots.iter().map(PathBuf::as_path).collect()
    };
    // Un dossier contenu dans un autre serait parcouru deux fois.
    if query.recursive {
        let all = roots.clone();
        roots.retain(|r| !all.iter().any(|o| o != r && r.starts_with(o)));
    }
    roots.sort_unstable();
    roots.dedup();
    let enter = |e: &walkdir::DirEntry| {
        let name = e.file_name();
        (query.hidden || !name.as_encoded_bytes().starts_with(b"."))
            && !crate::files::rules::never(name)
            && !exclude
                .as_ref()
                .is_some_and(|x| x.matches(&name.to_string_lossy()))
    };
    let mut list = Listing::default();
    for r in &roots {
        if let Err(e) = fs::read_dir(r) {
            if roots.len() == 1 {
                return Err(e);
            }
            list.skipped += 1;
        }
    }
    let iter: Box<dyn Iterator<Item = walkdir::Result<walkdir::DirEntry>> + '_> =
        if let Some(paths) = changed {
            Box::new(
                paths
                    .iter()
                    .filter(|p| p.symlink_metadata().is_ok())
                    .flat_map(|p| {
                        WalkDir::new(p)
                            .max_depth(if query.recursive { usize::MAX } else { 0 })
                            .follow_root_links(false)
                            .into_iter()
                            .filter_entry(enter)
                    }),
            )
        } else if query.indexed && !dup {
            let found = indexed(&query.pattern)?;
            Box::new(
                found
                    .into_iter()
                    .filter(|p| {
                        roots.iter().any(|r| {
                            p.strip_prefix(r).is_ok_and(|rest| {
                                query.hidden
                                    || !rest
                                        .components()
                                        .any(|c| c.as_os_str().as_encoded_bytes().starts_with(b"."))
                            })
                        })
                    })
                    .flat_map(|p| WalkDir::new(p).max_depth(0).follow_root_links(false)),
            )
        } else {
            Box::new(roots.iter().flat_map(|r| {
                WalkDir::new(r)
                    .min_depth(1)
                    .max_depth(if query.recursive { usize::MAX } else { 1 })
                    .follow_links(false)
                    .into_iter()
                    .filter_entry(enter)
            }))
        };
    for item in iter {
        check(stop)?;
        let Ok(item) = item else {
            list.skipped += 1;
            continue;
        };
        if item.file_type().is_dir() && query.recursive && !dup && list.watched.len() < 4096 {
            list.watched.insert(item.path().to_owned());
        }
        if item.file_type().is_dir() && (!query.folders || dup || content.is_some()) {
            continue;
        }
        if !item.file_type().is_file() && (dup || content.is_some()) {
            continue;
        }
        if let Some(masks) = &masks {
            let name = item.file_name().to_string_lossy();
            let hit = if query.accents {
                masks.matches(&plain(&name))
            } else {
                masks.matches(&name)
            };
            if !hit {
                continue;
            }
        }
        let e = Entry::read(item.into_path());
        if (!query.folders && e.dir)
            || e.bytes < query.min_kb.saturating_mul(1024)
            || (query.max_kb > 0 && e.bytes > query.max_kb.saturating_mul(1024))
            || (query.days > 0
                && e.modified.is_none_or(|t| {
                    t.elapsed().unwrap_or_default().as_secs() > query.days as u64 * 86400
                }))
            || !(query.from.trim().is_empty() && query.to.trim().is_empty())
                && !within(e.modified, &query.from, &query.to)
            || filter.as_ref().is_some_and(|f| !f.keeps(&e))
        {
            continue;
        }
        if let Some(re) = &content {
            match contains(&e.path, re, stop, overlap) {
                Ok(true) => (),
                Ok(false) => continue,
                Err(_) => {
                    list.skipped += 1;
                    continue;
                }
            }
        }
        if list.rows.len() >= 200_000 {
            return Err(io::Error::other(
                "Plus de 200 000 résultats. Précisez le masque ou le dossier.",
            ));
        }
        list.rows.push(e);
        if !dup {
            report(&list.rows)?;
        }
    }
    if dup {
        duplicates(&mut list, query.twins, stop)?;
    }
    check(stop)?;
    list.space = crate::files::space(root);
    Ok(list)
}

/// Outils d'index reconnus, dans l'ordre de préférence.
const INDEXERS: [&str; 5] = [
    "plocate",
    "baloosearch6",
    "baloosearch",
    "localsearch",
    "tracker3",
];
pub fn indexer() -> Option<&'static str> {
    static FOUND: std::sync::OnceLock<Option<&str>> = std::sync::OnceLock::new();
    *FOUND.get_or_init(|| {
        let path = std::env::var_os("PATH")?;
        INDEXERS
            .into_iter()
            .find(|n| std::env::split_paths(&path).any(|d| d.join(n).is_file()))
    })
}
fn indexed(pattern: &str) -> io::Result<Vec<PathBuf>> {
    use std::os::unix::ffi::OsStrExt;
    let tool = indexer().ok_or_else(|| io::Error::other("Aucun index installé sur ce système"))?;
    // Le mot le plus long du motif suffit : le reste est vérifié ensuite.
    let word = pattern
        .split(|c: char| !c.is_alphanumeric())
        .max_by_key(|w| w.len())
        .filter(|w| w.len() >= 2)
        .ok_or_else(|| {
            io::Error::other("L’index demande un nom d’au moins deux lettres ou chiffres")
        })?;
    if pattern.contains([';', '|']) {
        return Err(io::Error::other(
            "L’index n’accepte qu’un seul motif à la fois",
        ));
    }
    let args: &[&str] = match tool {
        "plocate" => &["-0", "-i", "-b", "--limit", "200000", "--", word],
        "localsearch" | "tracker3" => &["search", "--limit=200000", "--", word],
        _ => &["-l", "200000", word],
    };
    let out = std::process::Command::new(tool).args(args).output()?;
    // plocate rend 1 quand il ne trouve rien.
    if !out.status.success() && !out.stderr.is_empty() {
        return Err(io::Error::other(format!(
            "{tool} · {}",
            String::from_utf8_lossy(&out.stderr).trim()
        )));
    }
    let end = if tool == "plocate" { 0 } else { b'\n' };
    Ok(out
        .stdout
        .split(|b| *b == end)
        .filter_map(|line| {
            if line.starts_with(b"/") {
                Some(PathBuf::from(std::ffi::OsStr::from_bytes(line)))
            } else {
                let text = String::from_utf8_lossy(line);
                let at = text.find("file://")?;
                linux::from_uri(
                    text[at..]
                        .split_whitespace()
                        .next()?
                        .trim_end_matches('\u{1b}'),
                )
            }
        })
        .collect())
}

pub fn folder_sizes(paths: Vec<PathBuf>, stop: &AtomicBool) -> io::Result<BTreeMap<PathBuf, u64>> {
    let mut sizes = BTreeMap::new();
    for path in paths {
        let mut total = 0u64;
        for item in walk(&path, true, true) {
            check(stop)?;
            let item = item?;
            if item.file_type().is_file() {
                total = total.saturating_add(item.metadata()?.len());
            }
        }
        sizes.insert(path, total);
    }
    Ok(sizes)
}
