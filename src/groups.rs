//! Regroupement de la liste, par n'importe quelle colonne.
use super::*;
use chrono::{DateTime, Datelike, Local, NaiveDate};
use std::time::SystemTime;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum GroupBy {
    #[default]
    None,
    Kind,
    Date,
    Label,
    Folder,
    By(Column),
}
pub struct GroupHeader {
    pub title: String,
    pub count: usize,
    pub folded: bool,
    /// Premier fichier du groupe, dans la liste affichée.
    pub first: usize,
}
/// Se range après toutes les autres clés.
const LAST: &str = "\u{10ffff}";

impl GroupBy {
    pub fn choices() -> Vec<(Self, &'static str)> {
        let mut out = vec![
            (Self::None, "Aucun groupe"),
            (Self::Kind, "Type"),
            (Self::Date, "Date de modification"),
            (Self::By(Column::Size), "Taille"),
            (Self::By(Column::Name), "Première lettre"),
            (Self::Label, "Étiquette et mots-clés"),
            (Self::Folder, "Dossier d’origine"),
        ];
        out.extend(
            columns::ALL
                .into_iter()
                .filter(|c| {
                    !matches!(
                        c,
                        Column::Name | Column::Size | Column::Kind | Column::Date | Column::Sum
                    )
                })
                .map(|c| (Self::By(c), c.label())),
        );
        out
    }
    pub fn label(self) -> &'static str {
        Self::choices()
            .into_iter()
            .find(|c| c.0 == self)
            .map_or("Aucun groupe", |c| c.1)
    }
    pub fn need(self) -> Option<columns::Need> {
        match self {
            Self::By(col) => col.need(),
            _ => None,
        }
    }
    /// Clé de rangement et titre.
    pub fn key(self, e: &Entry) -> (String, String) {
        let plain = |title: String| (title.to_lowercase(), title);
        match self {
            Self::None => plain(String::new()),
            Self::Kind => plain(e.kind.clone()),
            Self::Date => period(e.modified, Local::now().date_naive()),
            Self::Label => match e.tags.split(' ').next().filter(|s| !s.is_empty()) {
                Some(tag) => plain(tag.to_owned()),
                None => (LAST.into(), "Sans étiquette".into()),
            },
            Self::Folder => plain(e.path.parent().unwrap_or(&e.path).display().to_string()),
            Self::By(col) => by_column(e, col),
        }
    }
}
fn by_column(e: &Entry, col: Column) -> (String, String) {
    let today = || Local::now().date_naive();
    let step = |n: usize, title: &str| (format!("{n:02}"), title.to_owned());
    match col {
        Column::Name => match e.name.trim_start_matches('.').chars().next() {
            Some(ch) if ch.is_alphabetic() => {
                let ch = unaccent(ch);
                (format!("1{ch}"), ch.to_string())
            }
            Some(ch) if ch.is_ascii_digit() => ("0".into(), "0 – 9".into()),
            _ => (LAST.into(), "Autres".into()),
        },
        Column::Size => {
            if e.dir && !e.measured {
                return step(0, "Dossiers");
            }
            const KIB: u64 = 1024;
            const STEPS: [(u64, &str); 7] = [
                (1, "Vides"),
                (10 * KIB, "Moins de 10 Ko"),
                (100 * KIB, "10 à 100 Ko"),
                (KIB * KIB, "100 Ko à 1 Mo"),
                (16 * KIB * KIB, "1 à 16 Mo"),
                (128 * KIB * KIB, "16 à 128 Mo"),
                (KIB * KIB * KIB, "128 Mo à 1 Go"),
            ];
            let n = STEPS.iter().position(|s| e.bytes < s.0);
            step(
                n.unwrap_or(STEPS.len()) + 1,
                n.map_or("Plus de 1 Go", |n| STEPS[n].1),
            )
        }
        Column::Date => period(e.modified, today()),
        Column::Created => period(e.extra.created, today()),
        Column::Accessed => period(e.extra.accessed, today()),
        Column::Taken => {
            let raw = e.info.as_ref().map_or("", |i| i.taken.as_str());
            match (raw.get(..4), raw.get(5..7).and_then(|m| m.parse().ok())) {
                (Some(year), Some(month @ 1..=12)) => {
                    let order = year.parse::<i32>().map_or(9999, |y| 9999 - y);
                    (
                        format!("{order:05}{:02}", 12 - month),
                        format!("{} {year}", MONTHS[month - 1]),
                    )
                }
                _ => (LAST.into(), "Sans date de prise de vue".into()),
            }
        }
        Column::Duration => {
            const STEPS: [(f64, &str); 4] = [
                (60., "Moins d’une minute"),
                (300., "1 à 5 minutes"),
                (1200., "5 à 20 minutes"),
                (3600., "20 minutes à 1 heure"),
            ];
            let Some(seconds) = e.info.as_ref().and_then(|i| i.seconds) else {
                return (LAST.into(), "Sans durée".into());
            };
            let n = STEPS.iter().position(|s| seconds < s.0);
            step(
                n.unwrap_or(STEPS.len()),
                n.map_or("Plus d’une heure", |n| STEPS[n].1),
            )
        }
        Column::Stars => {
            let n = usize::from(e.mark.stars.min(5));
            let title = match n {
                0 => "Sans note".into(),
                n => "★".repeat(n),
            };
            (format!("{}", 9 - n), title)
        }
        _ => {
            let text = match col.need() {
                Some(_) => e.info.as_ref().map(|i| i.text(col)).unwrap_or_default(),
                None => e.text(col),
            };
            if text.trim().is_empty() {
                (LAST.into(), format!("{} : non renseigné", col.label()))
            } else {
                (text.to_lowercase(), text)
            }
        }
    }
}
const MONTHS: [&str; 12] = [
    "Janvier",
    "Février",
    "Mars",
    "Avril",
    "Mai",
    "Juin",
    "Juillet",
    "Août",
    "Septembre",
    "Octobre",
    "Novembre",
    "Décembre",
];
fn unaccent(ch: char) -> char {
    match ch.to_lowercase().next().unwrap_or(ch) {
        'à' | 'â' | 'ä' | 'á' | 'ã' | 'å' => 'A',
        'ç' => 'C',
        'é' | 'è' | 'ê' | 'ë' => 'E',
        'î' | 'ï' | 'í' | 'ì' => 'I',
        'ñ' => 'N',
        'ô' | 'ö' | 'ó' | 'ò' | 'õ' => 'O',
        'ù' | 'û' | 'ü' | 'ú' => 'U',
        'ÿ' | 'ý' => 'Y',
        other => other.to_uppercase().next().unwrap_or(other),
    }
}
/// Période en clair, de la plus récente à la plus ancienne.
fn period(time: Option<SystemTime>, today: NaiveDate) -> (String, String) {
    let Some(time) = time else {
        return (LAST.into(), "Sans date".into());
    };
    let day = DateTime::<Local>::from(time).date_naive();
    let age = (today - day).num_days();
    let monday =
        |d: NaiveDate| d - chrono::Duration::days(d.weekday().num_days_from_monday().into());
    let weeks = (monday(today) - monday(day)).num_days() / 7;
    let months = (today.year() - day.year()) * 12 + today.month() as i32 - day.month() as i32;
    let (n, title) = match () {
        _ if age < 0 => (0, "Dans le futur"),
        _ if age == 0 => (1, "Aujourd’hui"),
        _ if age == 1 => (2, "Hier"),
        _ if weeks == 0 => (3, "Cette semaine"),
        _ if weeks == 1 => (4, "Semaine dernière"),
        _ if months == 0 => (5, "Ce mois-ci"),
        _ if months == 1 => (6, "Mois dernier"),
        _ if day.year() == today.year() => (7, "Plus tôt cette année"),
        _ => {
            let year = day.year();
            return (format!("8{:06}", 100_000 - year), year.to_string());
        }
    };
    (n.to_string(), title.into())
}

impl Tab {
    /// Sélectionne tout un groupe.
    pub fn select_group(&mut self, title: &str, add: bool) {
        let Some(head) = self.headers.iter().find(|h| h.title == title && !h.folded) else {
            return;
        };
        let range = head.first..head.first + head.count;
        if !add {
            self.remember();
            self.selection = Selection::default();
        }
        for i in range.clone() {
            self.selection.add(&self.list.rows[self.filtered[i]]);
        }
        self.selection.anchor = Some(range.start);
        self.selection.cursor = Some(range.start);
    }
    pub fn fold(&mut self, title: &str) {
        if !self.folded.remove(title) {
            self.folded.insert(title.to_owned());
        }
        self.refilter();
    }
    pub fn fold_all(&mut self, folded: bool) {
        self.folded = if folded {
            self.headers.iter().map(|h| h.title.clone()).collect()
        } else {
            BTreeSet::new()
        };
        self.refilter();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn at(y: i32, m: u32, d: u32) -> Option<SystemTime> {
        use chrono::TimeZone;
        Some(Local.with_ymd_and_hms(y, m, d, 12, 0, 0).unwrap().into())
    }
    #[test]
    fn periods_go_from_recent_to_old() {
        // Mercredi 13 mars 2024.
        let today = NaiveDate::from_ymd_opt(2024, 3, 13).unwrap();
        let cases = [
            (at(2024, 3, 14), "Dans le futur"),
            (at(2024, 3, 13), "Aujourd’hui"),
            (at(2024, 3, 12), "Hier"),
            (at(2024, 3, 11), "Cette semaine"),
            (at(2024, 3, 10), "Semaine dernière"),
            (at(2024, 3, 1), "Ce mois-ci"),
            (at(2024, 2, 20), "Mois dernier"),
            (at(2024, 1, 2), "Plus tôt cette année"),
            (at(2023, 12, 31), "2023"),
            (at(1999, 5, 5), "1999"),
            (None, "Sans date"),
        ];
        let keys: Vec<_> = cases.iter().map(|(t, _)| period(*t, today)).collect();
        for (key, (_, title)) in keys.iter().zip(&cases) {
            assert_eq!(key.1, *title);
        }
        assert!(keys.is_sorted_by(|a, b| a.0 < b.0));
    }
    #[test]
    fn letters_sizes_and_reverse_order() {
        let mut tab = Tab::new("/essai".into());
        for (n, bytes) in [
            ("Été.txt", 0),
            ("elan", 5000),
            ("9.png", 2 << 20),
            ("_x", 5 << 30),
        ] {
            let mut e = Entry::read(format!("/essai/{n}").into());
            e.bytes = bytes;
            tab.list.rows.push(e);
        }
        let titles = |t: &Tab| {
            t.headers
                .iter()
                .map(|h| h.title.clone())
                .collect::<Vec<_>>()
        };
        tab.grouping = GroupBy::By(Column::Name);
        tab.refilter();
        assert_eq!(titles(&tab), ["0 – 9", "E", "Autres"]);
        tab.select_group("E", false);
        assert_eq!(tab.selection.paths.len(), 2);
        tab.select_group("Autres", true);
        assert_eq!(tab.selection.paths.len(), 3);
        tab.grouping = GroupBy::By(Column::Size);
        tab.group_reverse = true;
        tab.refilter();
        assert_eq!(
            titles(&tab),
            ["Plus de 1 Go", "1 à 16 Mo", "Moins de 10 Ko", "Vides"]
        );
        tab.fold_all(true);
        assert!(tab.filtered.is_empty() && tab.headers.iter().all(|h| h.folded));
        tab.fold("Vides");
        assert_eq!(tab.filtered.len(), 1);
        for (by, label) in GroupBy::choices() {
            assert_eq!(by.label(), label);
            let text = serde_json::to_string(&by).unwrap();
            assert_eq!(serde_json::from_str::<GroupBy>(&text).unwrap(), by);
        }
    }
}
