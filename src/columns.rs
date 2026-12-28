//! Colonnes : libellés, largeurs, valeurs lues en arrière-plan et ordre naturel.
use super::*;
use lang::t;
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::HashMap;
use std::os::unix::fs::MetadataExt;
use std::sync::{Arc, Condvar, Mutex};
use std::time::SystemTime;

/// Largeur automatique du nom : ce qui reste, sans descendre plus bas.
pub const LEAST_NAME: f32 = 170.;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shown {
    pub col: Column,
    /// Zéro : largeur automatique.
    #[serde(default)]
    pub width: u16,
}
pub const ALL: [Column; 25] = [
    Column::Name,
    Column::Size,
    Column::Kind,
    Column::Date,
    Column::Mode,
    Column::Ext,
    Column::Created,
    Column::Accessed,
    Column::Owner,
    Column::OwnerGroup,
    Column::Label,
    Column::Stars,
    Column::Tags,
    Column::Note,
    Column::Target,
    Column::Dimensions,
    Column::Duration,
    Column::Title,
    Column::Artist,
    Column::Album,
    Column::Taken,
    Column::Sum,
    Column::Own1,
    Column::Own2,
    Column::Own3,
];
pub fn standard() -> Vec<Shown> {
    ALL[..5]
        .iter()
        .map(|&col| Shown { col, width: 0 })
        .collect()
}
/// Reprise des colonnes masquées par un ancien réglage.
pub fn from_mask(mask: u8) -> Vec<Shown> {
    let bits = [0, 1, 2, 4, 8];
    standard()
        .into_iter()
        .zip(bits)
        .filter(|(_, bit)| mask & bit == 0)
        .map(|(s, _)| s)
        .collect()
}
/// Une présentation enregistrée contient toujours le nom, une seule fois.
pub fn valid(saved: &[Shown], mask: u8) -> Vec<Shown> {
    if saved.is_empty() {
        return from_mask(mask);
    }
    let mut out: Vec<Shown> = vec![];
    for s in saved {
        if ALL.contains(&s.col) && !out.iter().any(|o| o.col == s.col) {
            out.push(*s);
        }
    }
    if !out.iter().any(|s| s.col == Column::Name) {
        out.insert(
            0,
            Shown {
                col: Column::Name,
                width: 0,
            },
        );
    }
    out
}
pub fn toggle(list: &mut Vec<Shown>, col: Column) {
    if col == Column::Name {
        return;
    }
    if let Some(i) = list.iter().position(|s| s.col == col) {
        list.remove(i);
    } else {
        list.push(Shown { col, width: 0 });
    }
}
/// Déplace une colonne avant celle de rang `to`, compté avant le retrait.
pub fn shift(list: &mut Vec<Shown>, from: usize, to: usize) {
    if from < list.len() && to <= list.len() {
        let item = list.remove(from);
        list.insert(if to > from { to - 1 } else { to }, item);
    }
}

impl Column {
    pub fn label(self) -> &'static str {
        t(match self {
            Self::Name => "Nom",
            Self::Location => "Emplacement",
            Self::Group => "Lot",
            Self::Size => "Taille",
            Self::Kind => "Type",
            Self::Date => "Modifié",
            Self::Mode => "Droits",
            Self::Ext => "Extension",
            Self::Created => "Créé",
            Self::Accessed => "Accédé",
            Self::Owner => "Propriétaire",
            Self::OwnerGroup => "Groupe",
            Self::Label => "Étiquette",
            Self::Stars => "Note",
            Self::Tags => "Mots-clés",
            Self::Note => "Commentaire",
            Self::Target => "Cible du lien",
            Self::Dimensions => "Dimensions",
            Self::Duration => "Durée",
            Self::Title => "Titre",
            Self::Artist => "Artiste",
            Self::Album => "Album",
            Self::Taken => "Prise de vue",
            Self::Sum => "SHA-256",
            Self::Own1 => coded::column_title(0),
            Self::Own2 => coded::column_title(1),
            Self::Own3 => coded::column_title(2),
            Self::Manual => "Ordre libre",
        })
    }
    pub fn width(self) -> f32 {
        match self {
            Self::Size => 70.,
            Self::Kind | Self::Stars => 61.,
            Self::Date | Self::Created | Self::Accessed | Self::Taken => 117.,
            Self::Mode | Self::Ext | Self::Duration | Self::Label => 86.,
            Self::Owner | Self::OwnerGroup | Self::Dimensions => 96.,
            Self::Group => 46.,
            Self::Location | Self::Target | Self::Sum => 210.,
            _ => 140.,
        }
    }
    pub fn right(self) -> bool {
        matches!(
            self,
            Self::Size | Self::Date | Self::Created | Self::Accessed | Self::Taken | Self::Duration
        )
    }
    /// Valeur lue dans le contenu du fichier, en arrière-plan.
    pub fn need(self) -> Option<Need> {
        match self {
            Self::Dimensions
            | Self::Duration
            | Self::Title
            | Self::Artist
            | Self::Album
            | Self::Taken => Some(Need::Media),
            Self::Sum => Some(Need::Sum),
            Self::Own1 => Some(Need::Own1),
            Self::Own2 => Some(Need::Own2),
            Self::Own3 => Some(Need::Own3),
            _ => None,
        }
    }
}

/// Compare les nombres par leur valeur : `image2` avant `image10`.
pub fn natural(a: &str, b: &str) -> Ordering {
    let (mut x, mut y) = (a.as_bytes(), b.as_bytes());
    loop {
        let (Some(&p), Some(&q)) = (x.first(), y.first()) else {
            return x.len().cmp(&y.len()).then_with(|| a.cmp(b));
        };
        if p.is_ascii_digit() && q.is_ascii_digit() {
            let take = |s: &[u8]| s.iter().take_while(|c| c.is_ascii_digit()).count();
            let (n, m) = (take(x), take(y));
            let zeros = |s: &[u8]| s.iter().take_while(|c| **c == b'0').count();
            let (left, right) = (&x[zeros(&x[..n])..n], &y[zeros(&y[..m])..m]);
            let order = left.len().cmp(&right.len()).then_with(|| left.cmp(right));
            if order != Ordering::Equal {
                return order;
            }
            (x, y) = (&x[n..], &y[m..]);
        } else if p != q {
            return p.cmp(&q);
        } else {
            (x, y) = (&x[1..], &y[1..]);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Need {
    Media,
    Sum,
    Own1,
    Own2,
    Own3,
}
/// Valeurs longues à lire.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Info {
    pub size: Option<(u32, u32)>,
    pub seconds: Option<f64>,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub track: String,
    pub year: String,
    /// `AAAA:MM:JJ hh:mm:ss`, comme dans l'EXIF.
    pub taken: String,
    pub camera: String,
    pub sum: String,
}
impl Info {
    pub fn text(&self, col: Column) -> String {
        match col {
            Column::Dimensions => self
                .size
                .map(|(w, h)| format!("{w} × {h}"))
                .unwrap_or_default(),
            Column::Duration => self.seconds.map(video::clock).unwrap_or_default(),
            Column::Title => self.title.clone(),
            Column::Artist => self.artist.clone(),
            Column::Album => self.album.clone(),
            Column::Taken => taken(&self.taken),
            Column::Sum | Column::Own1 | Column::Own2 | Column::Own3 => self.sum.clone(),
            _ => String::new(),
        }
    }
    pub fn compare(&self, other: &Self, col: Column) -> Ordering {
        match col {
            Column::Dimensions => {
                let area = |i: &Self| i.size.map(|(w, h)| u64::from(w) * u64::from(h));
                area(self).cmp(&area(other))
            }
            Column::Duration => self
                .seconds
                .unwrap_or(-1.)
                .total_cmp(&other.seconds.unwrap_or(-1.)),
            Column::Taken => self.taken.cmp(&other.taken),
            _ => natural(
                &self.text(col).to_lowercase(),
                &other.text(col).to_lowercase(),
            ),
        }
    }
}
fn taken(raw: &str) -> String {
    let b = raw.as_bytes();
    if b.len() < 16 || !raw.is_ascii() {
        return String::new();
    }
    format!(
        "{}/{}/{}  {}",
        &raw[8..10],
        &raw[5..7],
        &raw[2..4],
        &raw[11..16]
    )
}

/// Date et appareil d'un bloc EXIF. Les décalages viennent du fichier : chaque
/// lecture est vérifiée.
pub fn exif(raw: &[u8]) -> (String, String) {
    fn seek(raw: &[u8]) -> Option<(String, String)> {
        let raw = raw.strip_prefix(b"Exif\0\0").unwrap_or(raw);
        let little = match raw.get(..2)? {
            b"II" => true,
            b"MM" => false,
            _ => return None,
        };
        let short = |at: usize| -> Option<usize> {
            let b: [u8; 2] = raw.get(at..at.checked_add(2)?)?.try_into().ok()?;
            Some(usize::from(if little {
                u16::from_le_bytes(b)
            } else {
                u16::from_be_bytes(b)
            }))
        };
        let long = |at: usize| -> Option<usize> {
            let b: [u8; 4] = raw.get(at..at.checked_add(4)?)?.try_into().ok()?;
            Some(if little {
                u32::from_le_bytes(b)
            } else {
                u32::from_be_bytes(b)
            } as usize)
        };
        let find = |dir: usize, tag: usize| -> Option<usize> {
            let count = short(dir)?.min(512);
            (0..count)
                .map(|i| dir + 2 + i * 12)
                .find(|&at| short(at) == Some(tag))
        };
        let text = |at: usize| -> Option<String> {
            let count = long(at + 4)?.min(128);
            let start = if count <= 4 { at + 8 } else { long(at + 8)? };
            let bytes = raw.get(start..start.checked_add(count)?)?;
            Some(
                String::from_utf8_lossy(bytes)
                    .trim_end_matches('\0')
                    .trim()
                    .to_owned(),
            )
        };
        let first = long(4)?;
        let camera = find(first, 0x0110).and_then(text).unwrap_or_default();
        let date = find(first, 0x8769)
            .and_then(|at| long(at + 8))
            .and_then(|dir| find(dir, 0x9003))
            .or_else(|| find(first, 0x0132))
            .and_then(text)
            .unwrap_or_default();
        Some((date, camera))
    }
    seek(raw).unwrap_or_default()
}
fn picture_info(path: &Path, info: &mut Info) -> Option<()> {
    use image::ImageDecoder;
    let reader = image::ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?;
    let mut decoder = reader.into_decoder().ok()?;
    info.size = Some(decoder.dimensions());
    if let Ok(Some(raw)) = decoder.exif_metadata() {
        (info.taken, info.camera) = exif(&raw);
    }
    Some(())
}
pub fn media(path: &Path) -> Info {
    let mut info = Info::default();
    if is_image(path) {
        picture_info(path, &mut info);
    } else if video::is_audio(path) || video::is_video(path) {
        let tags = video::tags(path);
        info.size = tags.size;
        info.seconds = tags.seconds;
        let get = |name: &str| tags.fields.get(name).cloned().unwrap_or_default();
        info.title = get("title");
        info.artist = get("artist");
        info.album = get("album");
        info.track = get("track");
        info.year = get("date");
    }
    info
}

pub type Key = (PathBuf, Option<SystemTime>, u64);
type Job = (Key, Need);
#[derive(Default)]
struct Shared {
    jobs: Mutex<(Vec<Job>, bool)>,
    wake: Condvar,
}
/// Lecture en arrière-plan. Les dernières demandes passent en premier : ce sont
/// les lignes visibles.
pub struct Details {
    cache: HashMap<Key, [Option<Arc<Info>>; 5]>,
    busy: std::collections::HashSet<Job>,
    shared: Arc<Shared>,
    rx: mpsc::Receiver<(Job, Info)>,
    /// Change à chaque valeur reçue.
    pub version: u64,
}
impl Details {
    pub fn new(ctx: &Context) -> Self {
        let shared = Arc::new(Shared::default());
        let (tx, rx) = mpsc::channel();
        for _ in 0..3 {
            let (shared, tx, ctx) = (shared.clone(), tx.clone(), ctx.clone());
            std::thread::spawn(move || {
                loop {
                    let job = {
                        let mut state = shared.jobs.lock().unwrap();
                        loop {
                            if state.1 {
                                return;
                            }
                            match state.0.pop() {
                                Some(job) => break job,
                                None => state = shared.wake.wait(state).unwrap(),
                            }
                        }
                    };
                    let path = &job.0.0;
                    let info = match job.1 {
                        _ if !path.is_file() => Info::default(),
                        Need::Media => media(path),
                        Need::Sum => Info {
                            sum: utility::sha256(path).unwrap_or_else(|_| "illisible".into()),
                            ..Default::default()
                        },
                        own => Info {
                            sum: coded::column_value(own as usize - 2, path),
                            ..Default::default()
                        },
                    };
                    if tx.send((job, info)).is_err() {
                        return;
                    }
                    ctx.request_repaint();
                }
            });
        }
        Self {
            cache: HashMap::new(),
            busy: Default::default(),
            shared,
            rx,
            version: 0,
        }
    }
    /// Relit tout, par exemple quand un script de colonne a changé.
    pub fn forget(&mut self) {
        self.cache.clear();
        self.version += 1;
    }
    pub fn collect(&mut self) {
        while let Ok(((key, need), info)) = self.rx.try_recv() {
            self.busy.remove(&(key.clone(), need));
            if self.cache.len() > 60_000 {
                self.cache.clear();
            }
            self.cache.entry(key).or_default()[need as usize] = Some(Arc::new(info));
            self.version += 1;
        }
    }
    fn key(e: &Entry) -> Key {
        (e.path.clone(), e.modified, e.bytes)
    }
    /// Valeur connue, ou demande de lecture.
    pub fn get(&mut self, e: &Entry, need: Need) -> Option<Arc<Info>> {
        if e.dir {
            return None;
        }
        let key = Self::key(e);
        if let Some(info) = self.cache.get(&key).and_then(|c| c[need as usize].clone()) {
            return Some(info);
        }
        let job = (key, need);
        if self.busy.insert(job.clone()) {
            self.shared.jobs.lock().unwrap().0.push(job);
            self.shared.wake.notify_one();
        }
        None
    }
    /// Abandonne ce qui n'a pas commencé, par exemple en changeant de dossier.
    pub fn forget_waiting(&mut self) {
        for job in self.shared.jobs.lock().unwrap().0.drain(..) {
            self.busy.remove(&job);
        }
    }
}
impl Drop for Details {
    fn drop(&mut self) {
        self.shared.jobs.lock().unwrap().1 = true;
        self.shared.wake.notify_all();
    }
}

/// Noms des comptes, lus une fois.
fn accounts(file: &str) -> HashMap<u32, String> {
    std::fs::read_to_string(file)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| {
            let mut parts = l.split(':');
            let name = parts.next()?;
            Some((parts.nth(1)?.parse().ok()?, name.to_owned()))
        })
        .collect()
}
pub fn owner(id: u32, group: bool) -> String {
    static NAMES: std::sync::OnceLock<[HashMap<u32, String>; 2]> = std::sync::OnceLock::new();
    NAMES.get_or_init(|| [accounts("/etc/passwd"), accounts("/etc/group")])[usize::from(group)]
        .get(&id)
        .cloned()
        .unwrap_or_else(|| id.to_string())
}
/// Renseignements immédiats, lus avec le dossier.
#[derive(Clone, Debug, Default)]
pub struct Extra {
    pub created: Option<SystemTime>,
    pub accessed: Option<SystemTime>,
    pub uid: u32,
    pub gid: u32,
    pub target: Option<PathBuf>,
    pub broken: bool,
    /// Lecture seule pour l'utilisateur.
    pub locked: bool,
}
impl Extra {
    pub fn read(path: &Path, meta: Option<&std::fs::Metadata>) -> Self {
        let Some(m) = meta else {
            return Self::default();
        };
        let target = m
            .is_symlink()
            .then(|| std::fs::read_link(path).ok())
            .flatten();
        Self {
            created: m.created().ok(),
            accessed: m.accessed().ok(),
            uid: m.uid(),
            gid: m.gid(),
            locked: !m.is_symlink()
                && rustix::fs::access(path, rustix::fs::Access::WRITE_OK).is_err(),
            broken: target.is_some() && !path.exists(),
            target,
        }
    }
}
pub fn moment(t: Option<SystemTime>) -> String {
    t.map(|t| {
        chrono::DateTime::<chrono::Local>::from(t)
            .format("%d/%m/%y  %H:%M")
            .to_string()
    })
    .unwrap_or_default()
}

/// Date récente dite simplement ; les autres gardent leur forme habituelle.
pub fn near(t: Option<SystemTime>, now: SystemTime) -> Option<String> {
    use chrono::{DateTime, Local};
    let t = t?;
    let seconds = now.duration_since(t).ok()?.as_secs();
    let (at, today) = (DateTime::<Local>::from(t), DateTime::<Local>::from(now));
    let days = (today.date_naive() - at.date_naive()).num_days();
    Some(match (seconds, days) {
        (0..60, _) => "à l’instant".into(),
        (60..3600, _) => format!("il y a {} min", seconds / 60),
        (_, 0) => format!("aujourd’hui {}", at.format("%H:%M")),
        (_, 1) => format!("hier {}", at.format("%H:%M")),
        (_, 2..7) => format!("il y a {days} jours"),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn near_dates() {
        let now = SystemTime::now();
        let ago = |s| near(Some(now - std::time::Duration::from_secs(s)), now);
        assert_eq!(ago(20).unwrap(), "à l’instant");
        assert_eq!(ago(300).unwrap(), "il y a 5 min");
        assert_eq!(ago(3 * 86400).unwrap(), "il y a 3 jours");
        assert!(ago(30 * 86400).is_none() && near(None, now).is_none());
        let later = now + std::time::Duration::from_secs(60);
        assert!(near(Some(later), now).is_none());
    }

    #[test]
    fn numbers_sort_by_value() {
        let mut names = [
            "image10", "image2", "image02", "a", "image", "image2b", "é1",
        ];
        names.sort_by(|a, b| natural(a, b));
        assert_eq!(
            names,
            [
                "a", "image", "image02", "image2", "image2b", "image10", "é1"
            ]
        );
        let huge = "9".repeat(60);
        assert_eq!(natural(&huge, "10"), Ordering::Greater);
        assert_eq!(natural("x007", "x007"), Ordering::Equal);
    }
    #[test]
    fn layouts_keep_the_name_and_read_old_masks() {
        let cols = |l: &[Shown]| l.iter().map(|s| s.col).collect::<Vec<_>>();
        assert_eq!(
            cols(&valid(&[], 0b1010)),
            [Column::Name, Column::Size, Column::Date]
        );
        let odd = [
            Shown {
                col: Column::Size,
                width: 50,
            },
            Shown {
                col: Column::Size,
                width: 90,
            },
            Shown {
                col: Column::Group,
                width: 0,
            },
        ];
        let mut list = valid(&odd, 0);
        assert_eq!(cols(&list), [Column::Name, Column::Size]);
        toggle(&mut list, Column::Name);
        toggle(&mut list, Column::Ext);
        assert_eq!(cols(&list), [Column::Name, Column::Size, Column::Ext]);
        shift(&mut list, 2, 0);
        shift(&mut list, 1, 3);
        assert_eq!(cols(&list), [Column::Ext, Column::Size, Column::Name]);
        toggle(&mut list, Column::Ext);
        assert_eq!(list.len(), 2);
    }
    #[test]
    fn exif_dates_are_found_and_broken_blocks_ignored() {
        // Petit-boutiste : IFD0 → sous-dossier EXIF → DateTimeOriginal.
        let mut raw = b"II*\0\x08\0\0\0".to_vec();
        raw.extend(1u16.to_le_bytes());
        raw.extend(0x8769u16.to_le_bytes());
        raw.extend(4u16.to_le_bytes());
        raw.extend(1u32.to_le_bytes());
        raw.extend(26u32.to_le_bytes());
        raw.extend(0u32.to_le_bytes());
        raw.extend(1u16.to_le_bytes());
        raw.extend(0x9003u16.to_le_bytes());
        raw.extend(2u16.to_le_bytes());
        raw.extend(20u32.to_le_bytes());
        raw.extend(44u32.to_le_bytes());
        raw.extend(0u32.to_le_bytes());
        raw.extend(b"2024:07:14 18:30:05\0");
        assert_eq!(exif(&raw).0, "2024:07:14 18:30:05");
        assert_eq!(taken(&exif(&raw).0), "14/07/24  18:30");
        for end in 0..raw.len() {
            exif(&raw[..end]);
        }
        raw[4] = 0xff;
        raw[7] = 0xff;
        assert_eq!(exif(&raw).0, "");
        assert_eq!(taken("n'importe quoi"), "");
    }
}
