use crate::{
    clause::{Filter, Ready},
    files::{Entry, copy_new},
    jobs::{Progress, with_backup},
    pattern::Pattern,
    search::{check, digest},
};
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

/// Ce qui rend deux fichiers identiques.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Method {
    #[default]
    Content,
    /// Taille et date.
    Date,
    Size,
}
pub const METHODS: [(Method, &str); 3] = [
    (Method::Content, "Contenu"),
    (Method::Date, "Taille et date"),
    (Method::Size, "Taille seule"),
];
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Options {
    pub both: bool,
    pub hidden: bool,
    pub method: Method,
    /// Accepter une heure d'écart, pour les disques FAT et l'heure d'été.
    pub hour: bool,
    /// Proposer la suppression de ce qui n'existe que dans la destination.
    pub mirror: bool,
    pub exclude: String,
    pub filter: Filter,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            both: false,
            hidden: false,
            method: Method::Content,
            hour: false,
            mirror: false,
            exclude: String::new(),
            filter: Filter::default(),
        }
    }
}
/// Les préréglages de la version 0.3 étaient deux cases à cocher.
pub fn presets<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<BTreeMap<String, Options>, D::Error> {
    #[derive(serde::Deserialize)]
    #[serde(untagged)]
    enum Stored {
        Old([bool; 2]),
        New(Box<Options>),
    }
    let map: BTreeMap<String, Stored> = serde::Deserialize::deserialize(d)?;
    Ok(map
        .into_iter()
        .map(|(name, v)| {
            let options = match v {
                Stored::Old([both, hidden]) => Options {
                    both,
                    hidden,
                    ..Default::default()
                },
                Stored::New(o) => *o,
            };
            (name, options)
        })
        .collect())
}
fn close_dates(a: &std::fs::Metadata, b: &std::fs::Metadata, hour: bool) -> io::Result<bool> {
    let (a, b) = (a.modified()?, b.modified()?);
    let gap = a
        .duration_since(b)
        .unwrap_or_else(|e| e.duration())
        .as_secs();
    Ok(gap <= 2 || hour && (3598..=3602).contains(&gap))
}
/// État d'un fichier lors de la comparaison par date ou par taille.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mark {
    Hash(blake3::Hash),
    Stamp(u64, std::time::SystemTime),
}
fn mark(path: &Path, method: Method, stop: &AtomicBool) -> io::Result<Mark> {
    if method == Method::Content {
        return digest(path, stop).map(Mark::Hash);
    }
    let meta = path.symlink_metadata()?;
    Ok(Mark::Stamp(meta.len(), meta.modified()?))
}
fn unchanged(path: &Path, mark: Mark, stop: &AtomicBool) -> io::Result<bool> {
    let method = match mark {
        Mark::Hash(_) => Method::Content,
        Mark::Stamp(..) => Method::Date,
    };
    Ok(self::mark(path, method, stop)? == mark)
}
#[derive(PartialEq, Eq, Clone, Copy, Debug)]
pub enum Kind {
    New,
    Different,
    Extra,
    Incompatible,
}
impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Self::New => "À copier",
            Self::Different => "Différent",
            Self::Extra => "Destination seule",
            Self::Incompatible => "Type incompatible",
        }
    }
}
pub struct Difference {
    pub relative: PathBuf,
    pub reverse: bool,
    pub kind: Kind,
    pub selected: bool,
    source: Option<Mark>,
    target: Option<Mark>,
    pub directory: bool,
}
impl Difference {
    pub fn actionable(&self) -> bool {
        matches!(self.kind, Kind::New | Kind::Different)
    }
}
pub struct Plan {
    pub displayed: [PathBuf; 2],
    pub both: bool,
    pub mirror: bool,
    pub from: PathBuf,
    pub to: PathBuf,
    pub rows: Vec<Difference>,
    pub same: usize,
    pub skipped: usize,
}
/// Signe affiché sur un élément des deux volets.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sign {
    Difference(Kind),
    /// Dossier qui contient des différences.
    Inside,
}
type Signs = std::collections::HashMap<PathBuf, Sign>;
thread_local! {
    static SIGNS: std::cell::RefCell<Signs> = Default::default();
}
pub fn sign(path: &Path) -> Option<Sign> {
    SIGNS.with_borrow(|s| s.get(path).copied())
}
/// Marque les deux volets d'après la comparaison, ou efface les signes.
pub fn annotate(plan: Option<&Plan>) {
    SIGNS.set(plan.map(Plan::signs).unwrap_or_default());
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Node {
    File,
    Dir,
    Other,
}
fn index(root: &Path, options: &Options, stop: &AtomicBool) -> io::Result<BTreeMap<PathBuf, Node>> {
    let mut result = BTreeMap::new();
    let exclude = (!options.exclude.trim().is_empty())
        .then(|| Pattern::new(&options.exclude, false, false).map(Pattern::whole))
        .transpose()
        .map_err(io::Error::other)?;
    let filter = Ready::new(&options.filter).map_err(io::Error::other)?;
    let mut items = walkdir::WalkDir::new(root)
        .min_depth(1)
        .follow_links(false)
        .into_iter();
    while let Some(item) = items.next() {
        check(stop)?;
        let item = item?;
        let own = item.file_name();
        if !options.hidden && own.as_encoded_bytes().starts_with(b".")
            || exclude
                .as_ref()
                .is_some_and(|x| x.matches(&own.to_string_lossy()))
        {
            // Contenu ignoré aussi, donc jamais proposé à la suppression.
            if item.file_type().is_dir() {
                items.skip_current_dir();
            }
            continue;
        }
        if let Some(f) = &filter
            && !item.file_type().is_dir()
            && !f.keeps(&Entry::read(item.path().to_owned()))
        {
            continue;
        }
        let relative = item.path().strip_prefix(root).map_err(io::Error::other)?;
        let file_type = item.file_type();
        let kind = if file_type.is_file() {
            Node::File
        } else if file_type.is_dir() {
            Node::Dir
        } else {
            Node::Other
        };
        result.insert(relative.to_path_buf(), kind);
    }
    Ok(result)
}
impl Plan {
    fn signs(&self) -> Signs {
        let mut out = Signs::new();
        for row in &self.rows {
            for (i, root) in self.displayed.iter().enumerate() {
                // Un élément d'un seul côté n'existe pas de l'autre.
                let here = match row.kind {
                    Kind::New => (i == 0) != row.reverse,
                    Kind::Extra => i == 1,
                    _ => true,
                };
                if here {
                    out.insert(root.join(&row.relative), Sign::Difference(row.kind));
                }
                for parent in row.relative.ancestors().skip(1) {
                    if !parent.as_os_str().is_empty() {
                        out.entry(root.join(parent)).or_insert(Sign::Inside);
                    }
                }
            }
        }
        out
    }
    pub fn compare(
        from: &Path,
        to: &Path,
        options: &Options,
        stop: &AtomicBool,
    ) -> io::Result<Self> {
        let (both, method) = (options.both, options.method);
        let displayed = [from.to_owned(), to.to_owned()];
        let from = from.canonicalize()?;
        let to = to.canonicalize()?;
        if from.starts_with(&to) || to.starts_with(&from) || !from.is_dir() || !to.is_dir() {
            return Err(io::Error::other(
                "Choisissez deux dossiers distincts et non imbriqués.",
            ));
        }
        let left = index(&from, options, stop)?;
        let right = index(&to, options, stop)?;
        let mut plan = Plan {
            displayed,
            both,
            mirror: options.mirror && !both,
            from,
            to,
            rows: vec![],
            same: 0,
            skipped: 0,
        };
        let keys = left.keys().chain(right.keys()).collect::<BTreeSet<_>>();
        let mut blocked = BTreeSet::<PathBuf>::new();
        for path in keys {
            check(stop)?;
            if path.ancestors().skip(1).any(|p| blocked.contains(p)) {
                plan.skipped += 1;
                continue;
            }
            let mut source = None;
            let mut target = None;
            let mut reverse = false;
            let kind = match (left.get(path), right.get(path)) {
                (Some(Node::Other), _) | (_, Some(Node::Other)) => {
                    blocked.insert(path.clone());
                    plan.skipped += 1;
                    continue;
                }
                (None, Some(node)) if both => {
                    reverse = true;
                    if *node == Node::File {
                        target = Some(mark(&plan.to.join(path), method, stop)?);
                    }
                    Kind::New
                }
                (None, node) => {
                    if plan.mirror && node == Some(&Node::File) {
                        target = Some(mark(&plan.to.join(path), method, stop)?);
                    }
                    Kind::Extra
                }
                (Some(node), None) => {
                    if *node == Node::File {
                        source = Some(mark(&plan.from.join(path), method, stop)?);
                    }
                    Kind::New
                }
                (Some(Node::File), Some(Node::File)) => {
                    let (a, b) = (plan.from.join(path), plan.to.join(path));
                    let (x, y) = (a.metadata()?, b.metadata()?);
                    // Deux tailles différentes dispensent de lire le contenu.
                    let method = if method == Method::Content && x.len() != y.len() {
                        Method::Size
                    } else {
                        method
                    };
                    source = Some(mark(&a, method, stop)?);
                    target = Some(mark(&b, method, stop)?);
                    let same = x.len() == y.len()
                        && match method {
                            Method::Content => source == target,
                            Method::Date => close_dates(&x, &y, options.hour)?,
                            Method::Size => true,
                        };
                    if same {
                        plan.same += 1;
                        continue;
                    }
                    if both {
                        reverse = y.modified()? > x.modified()?;
                    }
                    Kind::Different
                }
                (Some(Node::Dir), Some(Node::Dir)) => continue,
                _ => {
                    blocked.insert(path.clone());
                    Kind::Incompatible
                }
            };
            plan.rows.push(Difference {
                relative: path.clone(),
                reverse,
                kind,
                selected: kind == Kind::New,
                source,
                target,
                directory: left.get(path).or_else(|| right.get(path)) == Some(&Node::Dir),
            });
        }
        plan.rows.sort_by_key(|r| !r.actionable());
        Ok(plan)
    }
    pub fn count(&self) -> usize {
        self.rows
            .iter()
            .filter(|r| r.selected && r.actionable())
            .count()
    }
    /// Éléments à mettre à la corbeille, sans ceux d'un dossier déjà compté.
    pub fn removals(&self) -> Vec<&Difference> {
        let chosen: BTreeSet<_> = self
            .rows
            .iter()
            .filter(|r| self.mirror && r.selected && r.kind == Kind::Extra)
            .map(|r| r.relative.as_path())
            .collect();
        // Un dossier n'est supprimé que si tout son contenu est coché.
        let kept: Vec<_> = self
            .rows
            .iter()
            .filter(|r| r.kind == Kind::Extra && !chosen.contains(r.relative.as_path()))
            .map(|r| r.relative.as_path())
            .collect();
        let whole = |p: &Path| !kept.iter().any(|k| k.starts_with(p));
        self.rows
            .iter()
            .filter(|r| {
                chosen.contains(r.relative.as_path())
                    && whole(&r.relative)
                    && !r
                        .relative
                        .ancestors()
                        .skip(1)
                        .any(|a| chosen.contains(a) && whole(a))
            })
            .collect()
    }
    fn remove(&self, p: &Progress) -> io::Result<()> {
        for row in self.removals() {
            let path = self.to.join(&row.relative);
            p.start(&path)?;
            if self.to.canonicalize()? != self.to || path.canonicalize()? != path {
                return Err(io::Error::other("Chemin remplacé après la comparaison"));
            }
            if self.from.join(&row.relative).symlink_metadata().is_ok() {
                return Err(io::Error::other(
                    "La source contient de nouveau cet élément. Relancez la comparaison.",
                ));
            }
            let known: BTreeMap<_, _> = self
                .rows
                .iter()
                .filter(|r| r.relative.starts_with(&row.relative))
                .map(|r| (r.relative.as_path(), r))
                .collect();
            // Un fichier apparu ou modifié depuis l'analyse bloque la suppression.
            for item in walkdir::WalkDir::new(&path).follow_root_links(false) {
                let item = item?;
                let rel = item
                    .path()
                    .strip_prefix(&self.to)
                    .map_err(io::Error::other)?;
                let same = match known.get(rel) {
                    None => false,
                    Some(r) => match r.target {
                        Some(mark) => unchanged(item.path(), mark, &p.stop)?,
                        None => r.directory && item.file_type().is_dir(),
                    },
                };
                if !same {
                    return Err(io::Error::other(format!(
                        "Contenu modifié, caché ou exclu, suppression refusée · {}",
                        item.path().display()
                    )));
                }
            }
            trash::delete(&path).map_err(io::Error::other)?;
            p.done.fetch_add(1, Relaxed);
        }
        Ok(())
    }
    pub fn apply(&self, p: &Progress) -> io::Result<()> {
        p.count.store(self.count() + self.removals().len(), Relaxed);
        for change in self.rows.iter().filter(|r| r.selected && r.actionable()) {
            let (origin, destination, source_hash, target_hash) = if change.reverse {
                (&self.to, &self.from, change.target, change.source)
            } else {
                (&self.from, &self.to, change.source, change.target)
            };
            let src = origin.join(&change.relative);
            let dst = destination.join(&change.relative);
            p.start(&src)?;
            if self.to.canonicalize()? != self.to
                || self.from.canonicalize()? != self.from
                || src.canonicalize()? != src
            {
                return Err(io::Error::other("Chemin remplacé après la comparaison"));
            }
            let parent = dst
                .parent()
                .ok_or_else(|| io::Error::other("Destination invalide"))?;
            let mut current = destination.clone();
            for component in parent.strip_prefix(destination).map_err(io::Error::other)? {
                current.push(component);
                match current.symlink_metadata() {
                    Ok(meta) if meta.is_dir() => (),
                    Err(e) if e.kind() == io::ErrorKind::NotFound => std::fs::create_dir(&current)?,
                    _ => return Err(io::Error::other("Destination modifiée ou lien symbolique")),
                }
            }
            if change.directory {
                if !src.is_dir() {
                    return Err(io::Error::other("Dossier source modifié"));
                }
                std::fs::create_dir(&dst)?;
            } else {
                let same = match source_hash {
                    Some(mark) => unchanged(&src, mark, &p.stop)?,
                    None => false,
                };
                if !src.symlink_metadata()?.is_file() || !same {
                    return Err(io::Error::other("Source modifiée depuis la comparaison."));
                }
                if let Some(expected) = target_hash {
                    if !dst.symlink_metadata()?.is_file() || !unchanged(&dst, expected, &p.stop)? {
                        return Err(io::Error::other(
                            "Destination modifiée depuis la comparaison.",
                        ));
                    }
                    with_backup(&dst, || copy_new(&src, &dst, p))?;
                } else {
                    copy_new(&src, &dst, p)?;
                }
            }
            p.done.fetch_add(1, Relaxed);
        }
        self.remove(p)
    }
}
