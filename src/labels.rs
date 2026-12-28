//! Étiquettes libres : nom, couleur, fond, icône et motif. Partage facultatif
//! avec Dolphin par les attributs étendus.
use super::*;
use lang::t;
use pattern::Pattern;
use preferences::Mark;
use std::sync::RwLock;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Label {
    pub name: String,
    pub color: [u8; 3],
    /// Toute la ligne prend un voile de cette couleur.
    pub fill: bool,
    pub icon: String,
    /// Posée d'elle-même sur les noms qui correspondent.
    pub pattern: String,
}
impl Default for Label {
    fn default() -> Self {
        Self {
            name: "Nouvelle étiquette".into(),
            color: [0x2f, 0x80, 0xc8],
            fill: false,
            icon: String::new(),
            pattern: String::new(),
        }
    }
}
pub fn standard() -> Vec<Label> {
    (1..6)
        .map(|i| {
            let c = dialogs::tint(i);
            Label {
                name: ["Rouge", "Or", "Vert", "Bleu", "Violet"][i - 1].into(),
                color: [c.r(), c.g(), c.b()],
                ..Default::default()
            }
        })
        .collect()
}
struct Set {
    list: Vec<Label>,
    patterns: Vec<Option<Pattern>>,
}
static SET: RwLock<Set> = RwLock::new(Set {
    list: vec![],
    patterns: vec![],
});
static SHARE: AtomicBool = AtomicBool::new(false);
pub fn set(list: &[Label], share: bool) {
    let patterns = list
        .iter()
        .map(|l| {
            let text = l.pattern.trim();
            (!text.is_empty())
                .then(|| Pattern::new(text, false, false).ok())
                .flatten()
        })
        .collect();
    *SET.write().unwrap() = Set {
        list: list.to_vec(),
        patterns,
    };
    SHARE.store(share, Relaxed);
}
/// Étiquette d'un rang, compté à partir de 1.
pub fn get(i: usize) -> Option<Label> {
    let set = SET.read().unwrap();
    set.list.get(i.checked_sub(1)?).cloned()
}
pub fn title(i: usize) -> String {
    get(i).map(|l| l.name).unwrap_or_default()
}
pub fn color(i: usize) -> Color32 {
    let set = SET.read().unwrap();
    i.checked_sub(1)
        .and_then(|i| set.list.get(i))
        .map_or(widgets::BLUE, |l| {
            let [r, g, b] = l.color;
            Color32::from_rgb(r, g, b)
        })
}
fn by_name(name: &str) -> usize {
    let set = SET.read().unwrap();
    let hit = |p: &Option<Pattern>| p.as_ref().is_some_and(|p| p.matches(name));
    set.patterns.iter().position(hit).map_or(0, |i| i + 1)
}

const TAGS: &str = "user.xdg.tags";
const STARS: &str = "user.baloo.rating";
const NOTE: &str = "user.xdg.comment";
/// Lit les étiquettes d'autres applications, si le partage est demandé.
pub fn shared(path: &Path) -> Option<Mark> {
    if !SHARE.load(Relaxed) || linux::remote_root(path) {
        return None;
    }
    let text = |key| {
        let bytes = xattr::get(path, key).ok().flatten()?;
        String::from_utf8(bytes).ok()
    };
    let (tags, stars, note) = (text(TAGS), text(STARS), text(NOTE));
    if tags.is_none() && stars.is_none() && note.is_none() {
        return None;
    }
    let tags = tags.unwrap_or_default();
    // Une étiquette du même nom que les nôtres en donne la couleur.
    let set = SET.read().unwrap();
    let label = tags
        .split(',')
        .find_map(|t| set.list.iter().position(|l| l.name == t.trim()))
        .map_or(0, |i| i + 1);
    let rest: Vec<_> = tags
        .split(',')
        .map(str::trim)
        .filter(|t| !t.is_empty() && !(label > 0 && *t == set.list[label - 1].name))
        .collect();
    Some(Mark {
        label,
        tags: rest.join(", "),
        // Dolphin compte sur dix.
        stars: stars
            .and_then(|s| s.trim().parse::<u8>().ok())
            .map_or(0, |n| n.min(10).div_ceil(2)),
        note: note.unwrap_or_default(),
    })
}
/// Écrit une étiquette sur le fichier lui-même.
pub fn share(path: &Path, mark: &Mark) -> std::io::Result<()> {
    if !SHARE.load(Relaxed) {
        return Ok(());
    }
    let mut tags: Vec<String> = mark
        .tags
        .split([',', ';'])
        .map(|t| t.trim().to_owned())
        .filter(|t| !t.is_empty())
        .collect();
    if mark.label > 0 {
        tags.insert(0, title(mark.label));
    }
    let stars = if mark.stars > 0 {
        (mark.stars * 2).to_string()
    } else {
        String::new()
    };
    for (key, value) in [
        (TAGS, tags.join(",")),
        (STARS, stars),
        (NOTE, mark.note.clone()),
    ] {
        if !value.is_empty() {
            xattr::set(path, key, value.as_bytes())?;
        } else if xattr::get(path, key)?.is_some() {
            xattr::remove(path, key)?;
        }
    }
    Ok(())
}
/// Pose sur un fichier de la liste ses étiquettes connues.
pub fn dress(marks: &BTreeMap<PathBuf, Mark>, e: &mut Entry) {
    if let Some(own) = marks.get(&e.path) {
        e.mark = own.clone();
    } else if let Some(found) = shared(&e.path) {
        e.mark = found;
    } else {
        e.mark = Mark::default();
    }
    if e.mark.label == 0 {
        e.mark.label = by_name(&e.name);
    }
    e.tags = if e.mark == Mark::default() {
        String::new()
    } else {
        e.mark.filter_text()
    };
}

/// Gestion des étiquettes, dans le dialogue « Étiquettes et notes ».
pub fn manager(ui: &mut Ui, app: &mut Calypso) -> bool {
    let mut changed = false;
    let mut gone = None;
    let list = &mut app.settings.labels;
    ScrollArea::vertical().max_height(230.).show(ui, |ui| {
        Grid::new("étiquettes").spacing([8., 5.]).show(ui, |ui| {
            for title in [
                "",
                "Nom",
                "Motif, ex. *.tmp;*.bak",
                "Icône du thème",
                "",
                "",
            ] {
                ui.weak(t(title));
            }
            ui.end_row();
            for (i, l) in list.iter_mut().enumerate() {
                changed |= ui.color_edit_button_srgb(&mut l.color).changed();
                for (text, w) in [
                    (&mut l.name, 130.),
                    (&mut l.pattern, 150.),
                    (&mut l.icon, 110.),
                ] {
                    let field = TextEdit::singleline(text).desired_width(w);
                    changed |= ui.add(field).changed();
                }
                changed |= ui.checkbox(&mut l.fill, t("Fond")).changed();
                if ui.button(t("Supprimer")).clicked() {
                    gone = Some(i + 1);
                }
                ui.end_row();
            }
        });
    });
    if ui.button(t("Ajouter une étiquette")).clicked() {
        list.push(Label::default());
        changed = true;
    }
    if let Some(i) = gone {
        list.remove(i - 1);
        // Les rangs suivants avancent d'un cran.
        for m in app.settings.marks.values_mut() {
            if m.label == i {
                m.label = 0;
            } else if m.label > i {
                m.label -= 1;
            }
        }
        app.settings.marks.retain(|_, m| *m != Mark::default());
        changed = true;
    }
    changed |= ui
        .checkbox(
            &mut app.settings.general.share_tags,
            t("Partager avec Dolphin et les autres applications"),
        )
        .on_hover_text(t(
            "Les étiquettes, la note et le commentaire sont écrits sur le fichier \
             (user.xdg.tags). Ils le suivent quand il est copié.",
        ))
        .changed();
    if changed {
        set(&app.settings.labels, app.settings.general.share_tags);
        app.dirty = true;
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn labels_follow_patterns_and_shared_tags() {
        let mut list = standard();
        assert_eq!(list[0].name, "Rouge");
        list[2].pattern = "*.calypso-essai".into();
        set(&list, true);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.calypso-essai");
        std::fs::write(&path, "").unwrap();
        let mut e = Entry::read(path.clone());
        dress(&BTreeMap::new(), &mut e);
        assert_eq!((e.mark.label, title(3).as_str()), (3, "Vert"));
        let mark = Mark {
            label: 1,
            stars: 4,
            tags: "mer; été".into(),
            note: "x".into(),
        };
        if share(&path, &mark).is_ok() {
            assert_eq!(
                xattr::get(&path, TAGS).unwrap().unwrap(),
                "Rouge,mer,été".as_bytes()
            );
            let back = shared(&path).unwrap();
            assert_eq!(
                (back.label, back.stars, back.tags.as_str()),
                (1, 4, "mer, été")
            );
            share(&path, &Mark::default()).unwrap();
            assert!(shared(&path).is_none());
        }
        set(&standard(), false);
        assert!(shared(&path).is_none());
    }
}
