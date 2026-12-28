//! Filtre d'affichage : types, extensions, date et taille. Il reste actif
//! d'un dossier à l'autre dans l'onglet, sans être enregistré.
use super::*;
use lang::t;
use std::time::SystemTime;
use widgets::Icon;

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
pub enum Class {
    Images,
    Videos,
    Audio,
    Documents,
    Archives,
    Code,
    Programs,
}
pub const CLASSES: [(Class, &str, Icon, &[&str]); 7] = [
    (Class::Images, "Images", Icon::Picture, &["image-x-generic"]),
    (Class::Videos, "Vidéos", Icon::Video, &["video-x-generic"]),
    (
        Class::Audio,
        "Musique et sons",
        Icon::Play,
        &["audio-x-generic"],
    ),
    (
        Class::Documents,
        "Documents",
        Icon::File,
        &["x-office-document", "application-pdf", "text-x-generic"],
    ),
    (
        Class::Archives,
        "Archives",
        Icon::Stack,
        &["package-x-generic", "application-zip"],
    ),
    (
        Class::Code,
        "Code et données",
        Icon::Terminal,
        &["text-x-script", "text-x-source"],
    ),
    (
        Class::Programs,
        "Programmes",
        Icon::Play,
        &["application-x-executable"],
    ),
];
pub const AGES: [(u16, &str); 5] = [
    (0, "Toutes les dates"),
    (1, "Dernières 24 heures"),
    (7, "7 derniers jours"),
    (30, "30 derniers jours"),
    (365, "12 derniers mois"),
];
const MIB: u64 = 1024 * 1024;
pub const SIZES: [(u64, &str); 4] = [
    (0, "Toutes les tailles"),
    (MIB, "Plus de 1 Mo"),
    (100 * MIB, "Plus de 100 Mo"),
    (1024 * MIB, "Plus de 1 Go"),
];

impl Class {
    pub fn holds(self, e: &Entry, mime: &str) -> bool {
        let office = mime.contains("officedocument")
            || mime.contains("opendocument")
            || mime.contains("ms-excel")
            || mime.contains("ms-powerpoint")
            || matches!(
                mime,
                "application/pdf"
                    | "application/msword"
                    | "application/rtf"
                    | "application/epub+zip"
                    | "text/plain"
                    | "text/markdown"
                    | "text/csv"
                    | "text/rtf"
            );
        match self {
            Self::Images => mime.starts_with("image/") || is_image(&e.path),
            Self::Videos => mime.starts_with("video/") || video::is_video(&e.path),
            Self::Audio => mime.starts_with("audio/") || video::is_audio(&e.path),
            Self::Documents => office,
            Self::Archives => archives::suffix(&e.path).is_some(),
            Self::Code => {
                mime.starts_with("text/") && !office
                    || [
                        "json",
                        "xml",
                        "javascript",
                        "yaml",
                        "toml",
                        "shellscript",
                        "x-python",
                        "x-perl",
                        "x-ruby",
                        "x-php",
                        "sql",
                    ]
                    .iter()
                    .any(|k| mime.contains(k))
                        && !mime.starts_with("image/")
            }
            Self::Programs => {
                e.mode.as_bytes().get(2) == Some(&b'x') && !e.link
                    || mime == "application/x-desktop"
                    || mime == "application/vnd.appimage"
            }
        }
    }
}
/// Extension en minuscules, vide si elle manque.
pub fn extension(e: &Entry) -> String {
    e.path
        .extension()
        .map(|x| x.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Sieve {
    pub classes: BTreeSet<Class>,
    pub extensions: BTreeSet<String>,
    /// Jours, zéro pour toutes les dates.
    pub days: u16,
    pub bytes: u64,
    pub no_folders: bool,
    /// Montrer les fichiers qui ne correspondent pas.
    pub invert: bool,
}
impl Sieve {
    fn files(&self) -> bool {
        !self.classes.is_empty() || !self.extensions.is_empty() || self.days > 0 || self.bytes > 0
    }
    pub fn active(&self) -> bool {
        self.files() || self.no_folders
    }
    /// Type ou extension, puis date, puis taille.
    pub fn keeps(&self, e: &Entry) -> bool {
        if e.dir {
            return !self.no_folders;
        }
        if !self.files() {
            return true;
        }
        let sort = self.classes.is_empty() && self.extensions.is_empty()
            || !self.extensions.is_empty() && self.extensions.contains(&extension(e))
            || !self.classes.is_empty() && {
                let mime = mime::shared().of(&e.name, &e.key).unwrap_or_default();
                self.classes.iter().any(|c| c.holds(e, mime))
            };
        let recent = self.days == 0
            || e.modified.is_some_and(|t| {
                // Une date future compte comme récente.
                SystemTime::now()
                    .duration_since(t)
                    .map_or(true, |d| d.as_secs() <= u64::from(self.days) * 86_400)
            });
        (sort && recent && e.bytes >= self.bytes) != self.invert
    }
    /// Résumé pour la barre d'état.
    pub fn label(&self) -> String {
        let mut out: Vec<String> = CLASSES
            .iter()
            .filter(|c| self.classes.contains(&c.0))
            .map(|c| c.1.to_owned())
            .collect();
        out.extend(self.extensions.iter().map(|e| {
            if e.is_empty() {
                "sans extension".to_owned()
            } else {
                format!(".{e}")
            }
        }));
        let picked = |list: &[(u64, &str)], v: u64| {
            list.iter()
                .find(|x| x.0 == v && v > 0)
                .map(|x| x.1.to_owned())
        };
        out.extend(picked(
            &AGES.map(|(d, l)| (u64::from(d), l)),
            self.days.into(),
        ));
        out.extend(picked(&SIZES, self.bytes));
        let mut text = out.join(", ");
        if self.invert && self.files() {
            text = format!("sauf {text}");
        }
        if self.no_folders {
            if !text.is_empty() {
                text.push_str(", ");
            }
            text.push_str("sans dossiers");
        }
        text
    }
    pub fn flip<T: Ord>(set: &mut BTreeSet<T>, value: T) {
        if !set.remove(&value) {
            set.insert(value);
        }
    }
}

/// Lignes du menu Filtre. Rend le nouveau filtre s'il a changé.
pub fn rows(ui: &mut Ui, now: &Sieve, present: &[(String, usize)]) -> Option<Sieve> {
    use menus::{Pic, line, sub};
    let mut new = now.clone();
    if line(ui, &Pic::command("show-all"), "Tout afficher", |b| {
        b.selected(!now.active())
    })
    .clicked()
    {
        new = Sieve::default();
    }
    ui.separator();
    for (class, label, icon, names) in CLASSES {
        let on = now.classes.contains(&class);
        if line(ui, &Pic::Themed(names, icon), label, |b| b.selected(on)).clicked() {
            Sieve::flip(&mut new.classes, class);
        }
    }
    ui.separator();
    sub(ui, &Pic::Drawn(Icon::File), "Extensions présentes", |ui| {
        ui.set_min_width(190.);
        if present.is_empty() {
            ui.weak(t("Aucun fichier"));
        }
        ScrollArea::vertical().max_height(380.).show(ui, |ui| {
            for (ext, count) in present {
                let on = now.extensions.contains(ext);
                let label = if ext.is_empty() {
                    "Sans extension".to_owned()
                } else {
                    format!(".{ext}")
                };
                let button = Button::new(label)
                    .shortcut_text(count.to_string())
                    .selected(on)
                    .min_size(vec2(180., 0.));
                if ui.add(button).clicked() {
                    Sieve::flip(&mut new.extensions, ext.clone());
                }
            }
        });
    });
    let clock = Pic::Themed(&["view-calendar", "document-open-recent"], Icon::Reload);
    sub(ui, &clock, "Date de modification", |ui| {
        for (days, label) in AGES {
            if ui.selectable_label(now.days == days, t(label)).clicked() {
                new.days = days;
            }
        }
    });
    sub(ui, &Pic::command("folder-sizes"), "Taille", |ui| {
        for (bytes, label) in SIZES {
            if ui.selectable_label(now.bytes == bytes, t(label)).clicked() {
                new.bytes = bytes;
            }
        }
    });
    ui.separator();
    ui.checkbox(&mut new.no_folders, t("Masquer les dossiers"));
    ui.add_enabled(
        now.files(),
        Checkbox::new(&mut new.invert, t("Inverser : tout sauf ces fichiers")),
    );
    if !new.files() {
        new.invert = false;
    }
    (new != *now).then_some(new)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn file(name: &str, bytes: u64, age: u64) -> Entry {
        let mut e = Entry::read(format!("/essai/{name}").into());
        e.bytes = bytes;
        e.modified = Some(SystemTime::now() - Duration::from_secs(age * 86_400));
        e
    }
    fn shown(tab: &Tab) -> Vec<&str> {
        (0..tab.filtered.len())
            .map(|i| tab.entry(i).name.as_str())
            .collect()
    }
    #[test]
    fn classes_dates_sizes_and_counters() {
        let mut t = Tab::new("/essai".into());
        t.list.rows = vec![
            file("a.JPG", 5 * MIB, 0),
            file("b.pdf", 10, 3),
            file("c.zip", 200 * MIB, 40),
            file("d.jpg", 10, 400),
            file("sansrien", 1, 0),
        ];
        let mut dir = file("dossier", 0, 0);
        dir.dir = true;
        t.list.rows.push(dir);
        t.refilter();
        assert_eq!((shown(&t).len(), t.masked), (6, 0));
        assert_eq!(
            t.present[..],
            [
                ("jpg".to_owned(), 2),
                (String::new(), 1),
                ("pdf".to_owned(), 1),
                ("zip".to_owned(), 1)
            ]
        );
        t.sieve.classes.insert(Class::Images);
        t.refilter();
        assert_eq!(shown(&t), ["a.JPG", "d.jpg", "dossier"]);
        assert_eq!(t.masked, 3);
        t.sieve.days = 30;
        t.sieve.no_folders = true;
        t.refilter();
        assert_eq!(shown(&t), ["a.JPG"]);
        t.sieve.invert = true;
        t.refilter();
        assert_eq!(shown(&t), ["b.pdf", "c.zip", "d.jpg", "sansrien"]);
        assert_eq!(
            t.sieve.label(),
            "sauf Images, 30 derniers jours, sans dossiers"
        );
        // Le filtre par nom s'ajoute à celui-ci.
        t.filter = "pdf".into();
        t.refilter();
        assert_eq!(shown(&t), ["b.pdf"]);
        t.sieve = Sieve {
            bytes: 100 * MIB,
            ..Default::default()
        };
        t.filter.clear();
        t.refilter();
        assert_eq!(shown(&t), ["c.zip", "dossier"]);
        t.sieve = Sieve {
            extensions: [String::new()].into(),
            no_folders: true,
            ..Default::default()
        };
        t.refilter();
        assert_eq!(shown(&t), ["sansrien"]);
    }
}
