//! Actions fournies avec Calypso. Après la première copie, ce sont des scripts
//! et des entrées de menu ordinaires, modifiables dans Ctrl+F10.
use super::*;
use bars::{BACKGROUND, Image, Item, Setup, When};
use std::io::{self, Write};

const TEXT: &str = "(*.(txt|text|md|markdown|rst|org|log|csv|tsv|conf|config|cfg|ini|desktop|service|timer|rules|\
    toml|json|jsonc|xml|yaml|yml|html|htm|css|scss|js|ts|jsx|tsx|php|py|rb|pl|lua|sh|bash|zsh|fish|\
    rs|c|h|cpp|hpp|cc|java|go|sql|tex|diff|patch|calypso)|.bashrc|.zshrc|.profile|.env|Makefile|PKGBUILD|\
    README|LICENSE|hosts|hostname|fstab|crypttab|resolv.conf|locale.gen|vconsole.conf)";

// Les scripts sont des données lues par bash, sans droit d’exécution requis.
// Ne jamais tronquer une copie existante, même au démarrage de deux fenêtres.
fn helper(dir: &Path, name: &str, body: &str) -> io::Result<String> {
    let path = dir.join(name);
    let text = path
        .to_str()
        .filter(|s| !s.contains(['\n', '\r', '{', '}']))
        .ok_or_else(|| io::Error::other("Chemin de configuration incompatible avec les scripts"))?;
    let quoted = shlex::try_quote(text).map_err(io::Error::other)?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    tmp.write_all(body.as_bytes())?;
    if let Err(e) = tmp.persist_noclobber(&path)
        && e.error.kind() != io::ErrorKind::AlreadyExists
    {
        return Err(e.error);
    }
    Ok(format!("exec /bin/bash {quoted}"))
}

pub fn install(config: &Path, settings: &mut Preferences) -> io::Result<()> {
    if settings.personal.actions_installed {
        return Ok(());
    }
    let dir = config.parent().unwrap_or(Path::new(".")).join("scripts");
    std::fs::create_dir_all(&dir)?;
    let mount = helper(&dir, "monter-iso.sh", include_str!("actions/monter-iso.sh"))?;
    let admin = helper(
        &dir,
        "administrateur.sh",
        include_str!("actions/administrateur.sh"),
    )?;
    let open = format!("{admin} /usr/bin/calypso --nouvelle-fenetre");

    let mut bars = settings
        .bars
        .take()
        .map_or_else(Setup::standard, Setup::complete);
    let mut entry = |title: &str, body: String, icon: Image, when, types: &str| {
        // Ne pas rattacher un script personnel homonyme à une action fournie.
        let slot = settings.personal.scripts.entry(title.into());
        if let std::collections::btree_map::Entry::Vacant(slot) = slot {
            slot.insert(body);
            Some(Item {
                icon,
                when,
                types: types.into(),
                hide: true,
                ..Item::script(title)
            })
        } else {
            None
        }
    };
    let lock = Image::Command("permissions".into());
    let single = "si {nombre} != 1\nmessage Sélectionnez un seul fichier\narrêter\nfin";
    let items = [
        entry(
            "Ouvrir en root",
            format!("{open} {{fichier}}"),
            lock.clone(),
            When::Folder,
            "",
        ),
        entry(
            "Monter l’ISO",
            format!("{single}\n{mount} {{fichier}}\ncommande open-tab CHEMIN={{sortie}}"),
            Image::Named("media-optical".into()),
            When::File,
            "*.iso",
        ),
        entry(
            "Définir comme fond d’écran",
            format!("{single}\ncommande wallpaper"),
            Image::Command("wallpaper".into()),
            When::Image,
            "",
        ),
        entry(
            "Éditer en root",
            format!("{admin} /usr/bin/geany --new-instance --no-session -- {{selection}}"),
            Image::Named("geany".into()),
            When::File,
            TEXT,
        ),
    ];
    let at = bars.context.len().min(1);
    bars.context.splice(at..at, items.into_iter().flatten());
    if let Some(item) = entry(
        "Ouvrir ce dossier en root",
        format!("{open} {{source}}"),
        lock,
        When::Always,
        "",
    ) {
        bars.contexts[BACKGROUND].insert(0, item);
    }
    settings.bars = Some(bars);
    settings.personal.actions_installed = true;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use bars::Run;

    #[test]
    fn supplied_scripts_are_valid_and_match_their_targets() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("profil d’été '1'/preferences.json");
        let mut prefs = Preferences::default();
        install(&path, &mut prefs).unwrap();
        let bars = prefs.bars.unwrap();
        for item in bars.context.iter().chain(&bars.contexts[BACKGROUND]) {
            if let Run::Script(name) = &item.run {
                assert!(item.hide);
                custom::check(&prefs.personal.scripts[name]).unwrap();
            }
        }
        let matches = |title: &str, name: &str| {
            let item = bars.context.iter().find(|i| i.label == title).unwrap();
            pattern::Pattern::new(&item.types, false, false)
                .unwrap()
                .matches(name)
        };
        assert!(matches("Monter l’ISO", "image d'essai.ISO"));
        assert!(!matches("Monter l’ISO", "image.iso.bak"));
        for name in [
            "notes.TXT",
            ".bashrc",
            "essai.rs",
            "fiche.md",
            "options.conf",
        ] {
            assert!(matches("Éditer en root", name));
        }
        for name in ["rapport.pdf", "photo.png", "Makefile.iso", "binaire"] {
            assert!(!matches("Éditer en root", name));
        }
        assert_eq!(bars.context[1].when, When::Folder);
        assert_eq!(bars.context[3].when, When::Image);
        assert!(
            prefs.personal.scripts["Ouvrir en root"]
                .contains("/usr/bin/calypso --nouvelle-fenetre {fichier}")
        );
        assert!(prefs.personal.scripts["Ouvrir ce dossier en root"].contains("{source}"));
        assert!(
            prefs.personal.scripts["Éditer en root"]
                .contains("/usr/bin/geany --new-instance --no-session -- {selection}")
        );
    }

    #[test]
    fn setup_preserves_custom_menus_scripts_and_deletions() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("preferences.json");
        let helper = home.path().join("scripts/monter-iso.sh");
        std::fs::create_dir(helper.parent().unwrap()).unwrap();
        std::fs::write(&helper, "personnel").unwrap();
        let mut prefs = Preferences::default();
        let mut bars = Setup::standard();
        bars.context = vec![Item::command("properties")];
        prefs.bars = Some(bars);
        prefs
            .personal
            .scripts
            .insert("Ouvrir en root".into(), "message perso".into());
        install(&path, &mut prefs).unwrap();
        assert_eq!(std::fs::read_to_string(&helper).unwrap(), "personnel");
        assert_eq!(prefs.personal.scripts["Ouvrir en root"], "message perso");
        let bars = prefs.bars.as_mut().unwrap();
        assert_eq!(bars.context[0], Item::command("properties"));
        assert!(!bars.context.iter().any(|i| i.label == "Ouvrir en root"));
        bars.forget_script("Monter l’ISO");
        prefs.personal.scripts.remove("Monter l’ISO");
        std::fs::remove_file(&helper).unwrap();
        prefs.save(&path).unwrap();
        let mut loaded = Preferences::load(&path).unwrap();
        install(&path, &mut loaded).unwrap();
        assert_eq!(loaded, prefs);
        assert!(!helper.exists());
    }
}
