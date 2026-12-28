//! Type MIME d'après le nom, selon la base partagée freedesktop.
//! Le contenu des fichiers n'est jamais lu : la liste doit rester immédiate.
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::OnceLock;

#[derive(Default)]
struct Rule {
    weight: u32,
    mime: String,
}
#[derive(Default)]
pub struct Database {
    /// Nom complet, puis fin de nom avec son point. La clé respecte la casse
    /// seulement pour les règles marquées « cs ».
    exact: HashMap<String, Rule>,
    suffix: HashMap<String, Rule>,
    cased: HashMap<String, Rule>,
    patterns: Vec<(glob::Pattern, usize, Rule)>,
    icons: HashMap<String, String>,
    generic: HashMap<String, String>,
    /// Anciens noms d'un type : les thèmes les gardent souvent longtemps.
    aliases: HashMap<String, Vec<String>>,
}

impl Database {
    pub fn load(dirs: &[PathBuf]) -> Self {
        let mut db = Self::default();
        for dir in dirs {
            let read = |file: &str| fs::read_to_string(dir.join("mime").join(file));
            for line in read("globs2").unwrap_or_default().lines() {
                db.rule(line);
            }
            for (file, map) in [("icons", &mut db.icons), ("generic-icons", &mut db.generic)] {
                for line in read(file).unwrap_or_default().lines() {
                    if let Some((mime, icon)) = line.split_once(':') {
                        map.entry(mime.into()).or_insert_with(|| icon.into());
                    }
                }
            }
            for line in read("aliases").unwrap_or_default().lines() {
                if let Some((old, mime)) = line.split_once(' ') {
                    db.aliases.entry(mime.into()).or_default().push(old.into());
                }
            }
        }
        db
    }
    fn rule(&mut self, line: &str) {
        let mut parts = line.split(':');
        let (Some(weight), Some(mime), Some(glob)) = (parts.next(), parts.next(), parts.next())
        else {
            return;
        };
        let Ok(weight) = weight.parse() else {
            return;
        };
        let cased = parts
            .next()
            .is_some_and(|f| f.split(',').any(|f| f == "cs"));
        let rule = Rule {
            weight,
            mime: mime.into(),
        };
        let special = |s: &str| s.contains(['*', '?', '[']);
        let map = match glob.strip_prefix('*') {
            Some(end) if end.starts_with('.') && !special(end) => {
                let (map, key) = if cased {
                    (&mut self.cased, end.to_owned())
                } else {
                    (&mut self.suffix, end.to_lowercase())
                };
                Some((map, key))
            }
            _ if !special(glob) => Some((&mut self.exact, glob.to_lowercase())),
            _ => None,
        };
        if let Some((map, key)) = map {
            // À poids égal, le dossier de l'utilisateur est lu en premier et gagne.
            if map.get(&key).is_none_or(|old| old.weight < weight) {
                map.insert(key, rule);
            }
        } else if let Ok(pattern) = glob::Pattern::new(&glob.to_lowercase()) {
            self.patterns.push((pattern, glob.len(), rule));
        }
    }
    /// `lower` est le nom en minuscules.
    pub fn of(&self, name: &str, lower: &str) -> Option<&str> {
        if let Some(rule) = self.exact.get(lower) {
            return Some(&rule.mime);
        }
        let mut best: Option<(u32, usize, &str)> = None;
        let mut offer = |rule: &'_ Rule, len: usize, mime| {
            if best.is_none_or(|(w, l, _)| (rule.weight, len) > (w, l)) {
                best = Some((rule.weight, len, mime));
            }
        };
        for (text, map) in [(name, &self.cased), (lower, &self.suffix)] {
            for (i, _) in text.match_indices('.') {
                if let Some(rule) = map.get(&text[i..]) {
                    offer(rule, text.len() - i, rule.mime.as_str());
                }
            }
        }
        for (pattern, len, rule) in &self.patterns {
            if pattern.matches(lower) {
                offer(rule, *len, rule.mime.as_str());
            }
        }
        best.map(|(_, _, mime)| mime)
    }
    /// Noms d'icônes, du plus précis au plus général.
    pub fn icon_names(&self, mime: &str) -> Vec<String> {
        let mut names = vec![];
        names.extend(self.icons.get(mime).cloned());
        names.push(mime.replace('/', "-"));
        for old in self.aliases.get(mime).into_iter().flatten() {
            names.push(old.replace('/', "-"));
        }
        names.extend(self.generic.get(mime).cloned());
        let media = mime.split('/').next().unwrap_or_default();
        names.push(format!("{media}-x-generic"));
        names.push("text-x-generic".into());
        names.dedup();
        names
    }
}

pub fn shared() -> &'static Database {
    static DB: OnceLock<Database> = OnceLock::new();
    DB.get_or_init(|| Database::load(&crate::launchers::data_dirs()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn weights_lengths_case_and_literals() {
        let dir = tempfile::tempdir().unwrap();
        let mime = dir.path().join("mime");
        fs::create_dir(&mime).unwrap();
        fs::write(
            mime.join("globs2"),
            "# essai\n80:text/html:*.html\n50:application/gzip:*.gz\n50:application/x-compressed-tar:*.tar.gz\n\
             50:text/x-c++src:*.C:cs\n50:text/x-csrc:*.c\n50:text/x-makefile:makefile\n10:text/x-readme:readme*\n\
             40:text/bas:*.html\n",
        )
        .unwrap();
        fs::write(
            mime.join("generic-icons"),
            "application/gzip:package-x-generic\n",
        )
        .unwrap();
        fs::write(mime.join("aliases"), "text/x-html text/html\n").unwrap();
        fs::write(mime.join("icons"), "text/x-csrc:special\n").unwrap();
        let db = Database::load(&[dir.path().into(), dir.path().join("absent")]);
        let of = |n: &str| db.of(n, &n.to_lowercase());
        assert_eq!(of("Page.HTML"), Some("text/html"));
        assert_eq!(of("a.b.tar.gz"), Some("application/x-compressed-tar"));
        assert_eq!(of("été.gz"), Some("application/gzip"));
        assert_eq!(of("x.C"), Some("text/x-c++src"));
        assert_eq!(of("x.c"), Some("text/x-csrc"));
        assert_eq!(of("Makefile"), Some("text/x-makefile"));
        assert_eq!(of("README.inconnu"), Some("text/x-readme"));
        assert_eq!(of("rien"), None);
        assert_eq!(
            db.icon_names("application/gzip"),
            [
                "application-gzip",
                "package-x-generic",
                "application-x-generic",
                "text-x-generic"
            ]
        );
        assert_eq!(db.icon_names("text/x-csrc")[0], "special");
        assert_eq!(
            db.icon_names("text/html"),
            ["text-html", "text-x-html", "text-x-generic"]
        );
    }
}
