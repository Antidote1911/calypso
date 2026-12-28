//! Filtre composé : clauses Et, Ou, Non et sous-groupes. Il sert à la
//! recherche, à la sélection, à la copie et à la synchronisation.
use super::*;
use chrono::{DateTime, Local, NaiveDate};
use lang::t;
use pattern::Pattern;
use serde::{Deserialize, Serialize};
use sieve::{CLASSES, Class};
use std::time::SystemTime;

/// Sans accents ni casse, pour comparer des textes.
pub fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars().flat_map(char::to_lowercase) {
        match ch {
            'œ' => out.push_str("oe"),
            'æ' => out.push_str("ae"),
            'ß' => out.push_str("ss"),
            // Accents combinants des noms venus de macOS.
            '\u{300}'..='\u{36f}' => {}
            _ => out.push(base(ch)),
        }
    }
    out
}
/// Retire les accents en gardant la casse.
pub fn strip(text: &str) -> String {
    text.chars()
        .filter(|c| !('\u{300}'..='\u{36f}').contains(c))
        .flat_map(|ch| {
            let low = ch.to_lowercase().next().unwrap_or(ch);
            let up = low != ch;
            let out = match low {
                'œ' => "oe".to_owned(),
                'æ' => "ae".to_owned(),
                _ => base(low).to_string(),
            };
            if up { out.to_uppercase() } else { out }
                .chars()
                .collect::<Vec<_>>()
        })
        .collect()
}
fn base(ch: char) -> char {
    match ch {
        'à' | 'â' | 'ä' | 'á' | 'ã' | 'å' | 'ā' | 'ą' => 'a',
        'ç' | 'ć' | 'č' => 'c',
        'é' | 'è' | 'ê' | 'ë' | 'ē' | 'ę' | 'ě' => 'e',
        'î' | 'ï' | 'í' | 'ì' | 'ī' => 'i',
        'ñ' | 'ń' | 'ň' => 'n',
        'ô' | 'ö' | 'ó' | 'ò' | 'õ' | 'ō' | 'ø' => 'o',
        'ù' | 'û' | 'ü' | 'ú' | 'ū' | 'ů' => 'u',
        'ÿ' | 'ý' => 'y',
        'ś' | 'š' => 's',
        'ź' | 'ż' | 'ž' => 'z',
        'ł' => 'l',
        'ř' => 'r',
        'ď' => 'd',
        'ť' => 't',
        'ğ' => 'g',
        other => other,
    }
}
/// Expression qui accepte les variantes accentuées de chaque lettre.
pub fn loose(text: &str) -> String {
    const SETS: [&str; 9] = [
        "aàâäáãå",
        "cç",
        "eéèêë",
        "iîïíì",
        "nñ",
        "oôöóòõ",
        "uùûüú",
        "yÿý",
        "sš",
    ];
    plain(text)
        .chars()
        .map(|ch| {
            SETS.iter()
                .find(|s| s.starts_with(ch))
                .map_or_else(|| regex::escape(&ch.to_string()), |s| format!("[{s}]"))
        })
        .collect()
}
/// `31/12/2024` ou `2024-12-31`.
pub fn day(text: &str) -> Option<NaiveDate> {
    let text = text.trim();
    ["%d/%m/%Y", "%Y-%m-%d", "%d.%m.%Y"]
        .iter()
        .find_map(|f| NaiveDate::parse_from_str(text, f).ok())
}
/// La date tombe entre deux jours compris. Une borne vide est ouverte.
pub fn within(time: Option<SystemTime>, from: &str, to: &str) -> bool {
    let Some(time) = time else {
        return false;
    };
    let on = DateTime::<Local>::from(time).date_naive();
    day(from).is_none_or(|d| on >= d) && day(to).is_none_or(|d| on <= d)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum When {
    #[default]
    Modified,
    Created,
    Accessed,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Test {
    Name {
        mask: String,
        regex: bool,
    },
    Folder(String),
    Class(Class),
    Directory,
    /// En kibioctets ; zéro n'impose rien.
    Size {
        least: u64,
        most: u64,
    },
    Recent {
        when: When,
        days: u32,
    },
    Between {
        when: When,
        from: String,
        to: String,
    },
    Dimensions {
        width: u32,
        height: u32,
    },
    Label(String),
    Stars(u8),
    Group(Filter),
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rule {
    #[serde(default)]
    pub not: bool,
    pub test: Test,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Filter {
    /// Une clause suffit. Sinon il les faut toutes.
    pub any: bool,
    pub rules: Vec<Rule>,
}
/// Filtre prêt à l'emploi, motifs compilés.
#[derive(Clone)]
pub struct Ready {
    any: bool,
    rules: Vec<(bool, Check)>,
}
#[derive(Clone)]
enum Check {
    Name(Pattern),
    Folder(Pattern),
    Group(Ready),
    Other(Test),
}
impl Test {
    fn kinds() -> [(&'static str, Self); 11] {
        let when = When::Modified;
        [
            (
                "Nom",
                Self::Name {
                    mask: String::new(),
                    regex: false,
                },
            ),
            ("Dossier parent", Self::Folder(String::new())),
            ("Type", Self::Class(Class::Images)),
            ("Est un dossier", Self::Directory),
            ("Taille", Self::Size { least: 0, most: 0 }),
            ("Date récente", Self::Recent { when, days: 7 }),
            (
                "Date entre",
                Self::Between {
                    when,
                    from: String::new(),
                    to: String::new(),
                },
            ),
            (
                "Dimensions",
                Self::Dimensions {
                    width: 0,
                    height: 0,
                },
            ),
            ("Étiquette", Self::Label(String::new())),
            ("Note", Self::Stars(1)),
            ("Sous-groupe", Self::Group(Filter::default())),
        ]
    }
    fn label(&self) -> &'static str {
        Self::kinds()
            .into_iter()
            .find(|(_, t)| std::mem::discriminant(t) == std::mem::discriminant(self))
            .map_or("", |k| k.0)
    }
}
fn time(e: &Entry, when: When) -> Option<SystemTime> {
    match when {
        When::Modified => e.modified,
        When::Created => e.extra.created,
        When::Accessed => e.extra.accessed,
    }
}
impl Ready {
    /// `None` pour un filtre vide, qui accepte tout.
    pub fn new(filter: &Filter) -> Result<Option<Self>, String> {
        if filter.rules.is_empty() {
            return Ok(None);
        }
        let mut rules = vec![];
        for r in &filter.rules {
            let check = match &r.test {
                Test::Name { mask, regex } => Check::Name(Pattern::new(mask, *regex, false)?),
                Test::Folder(mask) => Check::Folder(Pattern::new(mask, false, false)?),
                Test::Between { from, to, .. } => {
                    for text in [from, to] {
                        if !text.trim().is_empty() && day(text).is_none() {
                            return Err(format!("Date incorrecte · {text}"));
                        }
                    }
                    Check::Other(r.test.clone())
                }
                Test::Group(inner) => match Self::new(inner)? {
                    Some(inner) => Check::Group(inner),
                    None => continue,
                },
                other => Check::Other(other.clone()),
            };
            rules.push((r.not, check));
        }
        Ok((!rules.is_empty()).then_some(Self {
            any: filter.any,
            rules,
        }))
    }
    pub fn keeps(&self, e: &Entry) -> bool {
        let mut results = self.rules.iter().map(|(not, c)| c.passes(e) != *not);
        if self.any {
            results.any(|r| r)
        } else {
            results.all(|r| r)
        }
    }
}
impl Check {
    fn passes(&self, e: &Entry) -> bool {
        match self {
            Self::Name(p) => p.matches(&e.name),
            Self::Folder(p) => e.path.parent().is_some_and(|d| {
                d.components()
                    .any(|c| p.matches(&c.as_os_str().to_string_lossy()))
            }),
            Self::Group(g) => g.keeps(e),
            Self::Other(t) => match t {
                Test::Class(class) => {
                    !e.dir && class.holds(e, mime::shared().of(&e.name, &e.key).unwrap_or_default())
                }
                Test::Directory => e.dir,
                Test::Size { least, most } => {
                    !e.dir
                        && e.bytes >= least.saturating_mul(1024)
                        && (*most == 0 || e.bytes <= most.saturating_mul(1024))
                }
                Test::Recent { when, days } => time(e, *when).is_some_and(|t| {
                    t.elapsed()
                        .map_or(true, |d| d.as_secs() <= u64::from(*days) * 86_400)
                }),
                Test::Between { when, from, to } => within(time(e, *when), from, to),
                Test::Dimensions { width, height } => {
                    let known = e.info.as_ref().and_then(|i| i.size);
                    known
                        .or_else(|| {
                            is_image(&e.path)
                                .then(|| image::image_dimensions(&e.path).ok())
                                .flatten()
                        })
                        .is_some_and(|(w, h)| w >= *width && h >= *height)
                }
                Test::Label(text) => e.tags.contains(&text.trim().to_lowercase()),
                Test::Stars(n) => e.mark.stars >= *n,
                Test::Name { .. } | Test::Folder(_) | Test::Group(_) => false,
            },
        }
    }
}

fn when_box(ui: &mut Ui, id: egui::Id, when: &mut When) {
    let names = [
        (When::Modified, "Modifié"),
        (When::Created, "Créé"),
        (When::Accessed, "Accédé"),
    ];
    let now = names.iter().find(|n| n.0 == *when).map_or("", |n| n.1);
    ComboBox::from_id_salt(id.with("quand"))
        .width(80.)
        .selected_text(now)
        .show_ui(ui, |ui| {
            for (w, name) in names {
                ui.selectable_value(when, w, t(name));
            }
        });
}
fn test_ui(ui: &mut Ui, id: egui::Id, test: &mut Test) {
    let day_field = |ui: &mut Ui, text: &mut String| {
        let bad = !text.trim().is_empty() && day(text).is_none();
        let mut field = TextEdit::singleline(text)
            .desired_width(80.)
            .hint_text("31/12/2024");
        if bad {
            field = field.text_color(widgets::RED);
        }
        ui.add(field);
    };
    match test {
        Test::Name { mask, regex } => {
            ui.add(
                TextEdit::singleline(mask)
                    .desired_width(190.)
                    .hint_text(t("*.(jpg|png)")),
            );
            ui.checkbox(regex, t("Expression"));
        }
        Test::Folder(mask) | Test::Label(mask) => {
            ui.add(TextEdit::singleline(mask).desired_width(190.));
        }
        Test::Class(class) => {
            let now = CLASSES.iter().find(|k| k.0 == *class).map_or("", |k| k.1);
            ComboBox::from_id_salt(id.with("type"))
                .selected_text(now)
                .show_ui(ui, |ui| {
                    for (k, label, ..) in CLASSES {
                        ui.selectable_value(class, k, t(label));
                    }
                });
        }
        Test::Directory => {}
        Test::Size { least, most } => {
            ui.label(t("de"));
            ui.add(DragValue::new(least).suffix(" Kio"));
            ui.label("à");
            ui.add(DragValue::new(most).suffix(" Kio"))
                .on_hover_text(t("0 : sans limite"));
        }
        Test::Recent { when, days } => {
            when_box(ui, id, when);
            ui.label(t("depuis moins de"));
            ui.add(DragValue::new(days).range(1..=36_500).suffix(" jours"));
        }
        Test::Between { when, from, to } => {
            when_box(ui, id, when);
            ui.label(t("du"));
            day_field(ui, from);
            ui.label(t("au"));
            day_field(ui, to);
        }
        Test::Dimensions { width, height } => {
            ui.label(t("au moins"));
            ui.add(DragValue::new(width));
            ui.label("×");
            ui.add(DragValue::new(height));
        }
        Test::Stars(n) => {
            ui.label(t("au moins"));
            ui.add(DragValue::new(n).range(1..=5));
        }
        Test::Group(_) => {}
    }
}
impl Filter {
    pub fn ui(&mut self, ui: &mut Ui, id: &str) {
        self.level(ui, egui::Id::unique(("clauses", id)), 0);
        if let Err(e) = Ready::new(self) {
            ui.colored_label(widgets::RED, e);
        }
    }
    fn level(&mut self, ui: &mut Ui, id: egui::Id, depth: usize) {
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.any, false, t("Toutes les clauses"));
            ui.selectable_value(&mut self.any, true, t("Une seule suffit"));
            ui.menu_button(t("+ Clause"), |ui| {
                for (label, test) in Test::kinds() {
                    if matches!(test, Test::Group(_)) && depth >= 3 {
                        continue;
                    }
                    if ui.button(t(label)).clicked() {
                        self.rules.push(Rule { not: false, test });
                        ui.close();
                    }
                }
            });
        });
        let mut gone = None;
        for (i, rule) in self.rules.iter_mut().enumerate() {
            let id = id.with(i);
            ui.push_id(id, |ui| {
                ui.horizontal(|ui| {
                    if ui.small_button("×").on_hover_text(t("Retirer")).clicked() {
                        gone = Some(i);
                    }
                    ui.toggle_value(&mut rule.not, "Non");
                    ui.label(rule.test.label());
                    test_ui(ui, id, &mut rule.test);
                });
                if let Test::Group(inner) = &mut rule.test {
                    ui.indent(id.with("groupe"), |ui| inner.level(ui, id, depth + 1));
                }
            });
        }
        if let Some(i) = gone {
            self.rules.remove(i);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn file(name: &str, bytes: u64) -> Entry {
        let mut e = Entry::read(format!("/a/photos/{name}").into());
        e.bytes = bytes;
        e.modified = Some(SystemTime::now());
        e
    }
    fn rule(not: bool, test: Test) -> Rule {
        Rule { not, test }
    }
    #[test]
    fn groups_negations_and_empty_filters() {
        assert!(Ready::new(&Filter::default()).unwrap().is_none());
        let name = |mask: &str| Test::Name {
            mask: mask.into(),
            regex: false,
        };
        // Image, et (gros ou nommé plage), et pas dans « brouillon ».
        let filter = Filter {
            any: false,
            rules: vec![
                rule(false, Test::Class(Class::Images)),
                rule(
                    false,
                    Test::Group(Filter {
                        any: true,
                        rules: vec![
                            rule(
                                false,
                                Test::Size {
                                    least: 100,
                                    most: 0,
                                },
                            ),
                            rule(false, name("plage")),
                        ],
                    }),
                ),
                rule(true, Test::Folder("brouillon".into())),
            ],
        };
        let ready = Ready::new(&filter).unwrap().unwrap();
        assert!(ready.keeps(&file("x.jpg", 200 * 1024)));
        assert!(ready.keeps(&file("Plage.png", 1)));
        assert!(!ready.keeps(&file("x.jpg", 1)) && !ready.keeps(&file("plage.txt", 1)));
        let mut e = file("plage.jpg", 1);
        e.path = "/a/brouillon/plage.jpg".into();
        assert!(!ready.keeps(&e));
        let text = serde_json::to_string(&filter).unwrap();
        assert_eq!(serde_json::from_str::<Filter>(&text).unwrap(), filter);
        let hollow = Filter {
            any: true,
            rules: vec![rule(false, Test::Group(Filter::default()))],
        };
        assert!(Ready::new(&hollow).unwrap().is_none());
    }
    #[test]
    fn dates_and_accents() {
        assert_eq!(day("1/2/2024"), day("2024-02-01"));
        assert!(day("32/1/2024").is_none());
        let now = Some(SystemTime::now());
        assert!(within(now, "2020-01-01", "") && !within(now, "", "2020-01-01"));
        assert!(!within(None, "", ""));
        assert_eq!(plain("Été À L’Œuvre"), "ete a l’oeuvre");
        assert_eq!(plain("e\u{301}te\u{301}"), "ete");
        let re = regex::Regex::new(&format!("(?i){}", loose("ete.")).to_string()).unwrap();
        assert!(re.is_match("ÉTÉ.") && !re.is_match("etex"));
        let bad = Filter {
            any: false,
            rules: vec![rule(
                false,
                Test::Between {
                    when: When::Modified,
                    from: "hier".into(),
                    to: String::new(),
                },
            )],
        };
        assert!(Ready::new(&bad).is_err());
    }
}
