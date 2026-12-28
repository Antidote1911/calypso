//! Motifs de noms : `*.(mp3|m4a)`, `*.jpg;*.png`, ou expression régulière.
use regex::{Regex, RegexBuilder};

#[derive(Clone, Debug)]
pub struct Pattern(Regex, bool);

impl Pattern {
    /// Sans joker, le texte est cherché n'importe où dans le nom.
    pub fn new(text: &str, regex: bool, case: bool) -> Result<Self, String> {
        let source = if regex {
            text.to_owned()
        } else {
            let parts: Vec<_> = text
                .split(';')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(translate)
                .collect();
            if parts.is_empty() {
                return Err("Motif vide".into());
            }
            parts.join("|")
        };
        RegexBuilder::new(&source)
            .case_insensitive(!case)
            .size_limit(1 << 20)
            .build()
            .map(|r| Self(r, false))
            .map_err(|_| "Motif invalide".into())
    }
    /// Le motif doit couvrir tout le nom.
    pub fn whole(mut self) -> Self {
        self.1 = true;
        self
    }
    pub fn matches(&self, name: &str) -> bool {
        if self.1 {
            self.0.find(name).is_some_and(|m| m.len() == name.len())
        } else {
            self.0.is_match(name)
        }
    }
}
fn translate(mask: &str) -> String {
    let wild = mask.contains(['*', '?', '(', '[']);
    if !wild {
        return format!("(?:{})", regex::escape(mask));
    }
    let mut out = String::from("(?:^");
    let mut depth = 0;
    let mut chars = mask.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '*' => out.push_str(".*"),
            '?' => out.push('.'),
            '(' => {
                depth += 1;
                out.push_str("(?:");
            }
            ')' if depth > 0 => {
                depth -= 1;
                out.push(')');
            }
            '|' if depth > 0 => out.push('|'),
            '[' => {
                // Classe de caractères, recopiée si elle est fermée.
                let rest: String = chars.clone().take_while(|c| *c != ']').collect();
                if !rest.is_empty() && chars.clone().any(|c| c == ']') {
                    let inner = rest.replace('\\', "\\\\").replace('[', "\\[");
                    let inner = match inner.strip_prefix('!') {
                        Some(not) => format!("^{not}"),
                        None => inner,
                    };
                    out.push_str(&format!("[{inner}]"));
                    for _ in 0..=rest.chars().count() {
                        chars.next();
                    }
                } else {
                    out.push_str("\\[");
                }
            }
            c => out.push_str(&regex::escape(&c.to_string())),
        }
    }
    out.push_str(&")".repeat(depth));
    out.push_str("$)");
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn masks_groups_lists_and_regex() {
        let is = |p: &str, n: &str| Pattern::new(p, false, false).unwrap().matches(n);
        assert!(is("*.(mp3|m4a)", "Chanson.M4A"));
        assert!(!is("*.(mp3|m4a)", "chanson.mp3.txt"));
        assert!(is("*.jpg; *.png", "a.png"));
        assert!(is("photo", "Mes photos.txt"));
        assert!(is("im?ge[0-9].*", "image7.gif"));
        assert!(!is("[!a]*", "abc"));
        assert!(is("a+b (1)*", "a+b 1 fin"));
        assert!(is("x[", "x["));
        assert!(
            Pattern::new("^IMG_\\d+", true, true)
                .unwrap()
                .matches("IMG_12")
        );
        assert!(!Pattern::new("^IMG", true, true).unwrap().matches("img"));
        assert!(Pattern::new("(", true, false).is_err());
        assert!(Pattern::new(" ; ", false, false).is_err());
    }
}
