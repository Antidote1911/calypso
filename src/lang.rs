//! Langue de l'interface. Les textes du code sont en français ; un fichier de
//! langue donne, par ligne, le texte français, une tabulation et sa traduction.
use super::*;
use std::collections::HashMap;
use std::sync::OnceLock;

type Texts = HashMap<&'static str, &'static str>;
static TEXTS: OnceLock<Texts> = OnceLock::new();
const ENGLISH: &str = include_str!("../langues/en.txt");

/// `\\n` marque un retour à la ligne dans le fichier.
fn lines(text: &'static str) -> &'static str {
    if text.contains("\\n") {
        text.replace("\\n", "\n").leak()
    } else {
        text
    }
}
fn parse(file: &str) -> Texts {
    // Lu une fois : les textes restent en mémoire.
    let file: &'static str = file.to_owned().leak();
    file.lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| l.split_once('\t'))
        .filter(|(from, to)| !from.is_empty() && !to.trim().is_empty())
        .map(|(from, to)| (lines(from), lines(to)))
        .collect()
}
pub fn folder() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join("calypso/langues"))
}
/// Langues proposées : code et nom.
pub fn available() -> Vec<(String, String)> {
    let mut out = vec![
        (String::new(), "Français".into()),
        ("en".into(), "English".into()),
    ];
    let files = folder().and_then(|d| std::fs::read_dir(d).ok());
    for file in files.into_iter().flatten().flatten() {
        let name = file.file_name().to_string_lossy().into_owned();
        if let Some(code) = name.strip_suffix(".txt")
            && !out.iter().any(|l| l.0 == code)
        {
            out.push((code.into(), code.into()));
        }
    }
    out
}
/// Choisie une fois, au lancement : beaucoup de textes sont déjà placés.
pub fn start(code: &str) {
    if code.is_empty() {
        return;
    }
    let mut texts = if code == "en" {
        parse(ENGLISH)
    } else {
        Texts::new()
    };
    // Un fichier personnel complète ou corrige la traduction fournie.
    if !code.contains(['/', '.'])
        && let Some(dir) = folder()
        && let Ok(own) = std::fs::read_to_string(dir.join(format!("{code}.txt")))
    {
        texts.extend(parse(&own));
    }
    let _ = TEXTS.set(texts);
}
/// Texte dans la langue choisie, ou le texte lui-même.
pub fn t(text: &str) -> &str {
    TEXTS
        .get()
        .and_then(|m| m.get(text))
        .map_or(text, |found| found)
}
/// Écrit les textes connus et leur traduction anglaise, pour servir de modèle.
pub fn model() -> Vec<u8> {
    let mut out = String::from(
        "# Remplacez le texte après la tabulation. Nom du fichier : code de la langue.\n",
    );
    out.push_str(ENGLISH);
    out.into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dictionary_is_sound() {
        let mut seen = std::collections::HashSet::new();
        for line in ENGLISH.lines() {
            let (from, to) = line.split_once('\t').unwrap_or_else(|| panic!("{line}"));
            assert!(!to.trim().is_empty() && !to.contains('\t'), "{line}");
            assert!(seen.insert(from), "en double : {from}");
        }
        let texts = parse("# note\nOuvrir\tOpen\nvide\t\n");
        assert_eq!((texts.len(), texts["Ouvrir"]), (1, "Open"));
        for c in commands::list() {
            assert!(seen.contains(c.label), "sans traduction : {}", c.label);
        }
        // Les trois dernières portent le nom d'un script.
        for c in &columns::ALL[..columns::ALL.len() - 3] {
            assert!(seen.contains(c.label()), "{}", c.label());
        }
    }
}
