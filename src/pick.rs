//! Sélection par motif et commandes de sélection.
use super::*;
use lang::t;
use pattern::Pattern;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pick {
    /// Dialogue de motif.
    Pattern,
    SameExtension,
    SameStem,
    Files,
    Folders,
    /// Les mêmes noms dans l'autre volet.
    ToOther,
    Previous,
    Nothing,
}
#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum How {
    #[default]
    Replace,
    Add,
    Remove,
}
#[derive(Default)]
pub struct Picker {
    pattern: String,
    regex: bool,
    case: bool,
    folders: bool,
    how: How,
    filter: clause::Filter,
    composed: bool,
    started: bool,
}
impl Picker {
    pub fn starting(pattern: &str) -> Self {
        Self {
            pattern: pattern.into(),
            folders: true,
            ..Default::default()
        }
    }
    fn found<'a>(&self, tab: &'a Tab) -> Result<Vec<&'a Entry>, String> {
        if self.composed {
            let ready = clause::Ready::new(&self.filter)?.ok_or("Ajoutez une clause")?;
            return Ok(tab
                .filtered
                .iter()
                .map(|&i| &tab.list.rows[i])
                .filter(|e| ready.keeps(e))
                .collect());
        }
        let pattern = Pattern::new(&self.pattern, self.regex, self.case)?;
        Ok(tab
            .filtered
            .iter()
            .map(|&i| &tab.list.rows[i])
            .filter(|e| (self.folders || !e.dir) && pattern.matches(&e.name))
            .collect())
    }
    pub fn ui(&mut self, ui: &mut Ui, tab: &mut Tab) -> bool {
        ui.heading(t("Sélectionner par motif"));
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.composed, false, t("Motif"));
            ui.selectable_value(&mut self.composed, true, t("Filtre composé"));
        });
        if self.composed {
            ScrollArea::vertical()
                .max_height(300.)
                .show(ui, |ui| self.filter.ui(ui, "pick"));
        }
        let field = ui.add_enabled(
            !self.composed,
            TextEdit::singleline(&mut self.pattern)
                .hint_text(if self.regex {
                    t("^IMG_\\d+")
                } else {
                    t("*.(jpg|png), photo*, rapport")
                })
                .desired_width(400.),
        );
        if !std::mem::replace(&mut self.started, true) {
            widgets::focus_text(&field, &self.pattern);
        }
        let enter = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.how, How::Replace, t("Remplacer"));
            ui.selectable_value(&mut self.how, How::Add, t("Ajouter"));
            ui.selectable_value(&mut self.how, How::Remove, t("Retirer"));
        });
        ui.horizontal(|ui| {
            if !self.composed {
                ui.checkbox(&mut self.regex, t("Expression régulière"));
                ui.checkbox(&mut self.case, t("Respecter la casse"));
                ui.checkbox(&mut self.folders, t("Dossiers aussi"));
            }
        });
        let found = self
            .found(tab)
            .map(|l| l.iter().map(|e| e.path.clone()).collect::<BTreeSet<_>>());
        match &found {
            Ok(list) => ui.weak(format!("{} élément(s) trouvé(s)", list.len())),
            Err(_) if !self.composed && self.pattern.is_empty() => {
                ui.weak(t("Sans joker, le texte est cherché partout."))
            }
            Err(e) => ui.colored_label(widgets::RED, e),
        };
        let mut close = false;
        ui.horizontal(|ui| {
            let ready = found.is_ok();
            if ui
                .add_enabled(ready, Button::new(t("Sélectionner")))
                .clicked()
                || ready && enter
            {
                let paths = found.unwrap_or_default();
                let how = self.how;
                let old = tab.selection.paths.clone();
                tab.choose(|e| match how {
                    How::Replace => paths.contains(&e.path),
                    How::Add => old.contains(&e.path) || paths.contains(&e.path),
                    How::Remove => old.contains(&e.path) && !paths.contains(&e.path),
                });
                close = true;
            }
            close |= ui.button(t("Fermer")).clicked();
        });
        close
    }
}
impl Tab {
    /// Garde la sélection pour « Sélection précédente ».
    pub fn remember(&mut self) {
        if !self.selection.paths.is_empty() {
            self.previous = self.selection.paths.clone();
        }
    }
    pub fn choose(&mut self, keep: impl Fn(&Entry) -> bool) {
        self.remember();
        let mut selection = Selection::default();
        for (n, &i) in self.filtered.iter().enumerate() {
            let e = &self.list.rows[i];
            if keep(e) {
                selection.add(e);
                selection.cursor.get_or_insert(n);
            }
        }
        selection.anchor = selection.cursor;
        self.reveal = selection.cursor;
        self.selection = selection;
    }
    /// Déplace le focus seul.
    pub fn focus(&mut self, i: usize) {
        self.selection.cursor = Some(i.min(self.filtered.len().saturating_sub(1)));
        self.reveal = self.selection.cursor;
    }
    /// Bascule l'élément qui a le focus, puis avance s'il le faut.
    pub fn flip(&mut self, advance: bool) {
        if self.filtered.is_empty() {
            return;
        }
        let i = self
            .selection
            .cursor
            .unwrap_or(0)
            .min(self.filtered.len() - 1);
        self.selection.toggle(&self.list.rows[self.filtered[i]]);
        self.selection.anchor = Some(i);
        self.focus(if advance { i + 1 } else { i });
    }
}
fn stem(name: &str) -> &str {
    match name.rfind('.') {
        Some(i) if i > 0 => &name[..i],
        _ => name,
    }
}
impl Calypso {
    pub fn pick(&mut self, p: usize, kind: Pick) {
        let chosen = self.panes[p].tab().selection.paths.clone();
        let names: BTreeSet<String> = chosen.iter().map(|f| name(f).to_lowercase()).collect();
        let q = if kind == Pick::ToOther { 1 - p } else { p };
        if matches!(kind, Pick::SameExtension | Pick::SameStem | Pick::ToOther) && names.is_empty()
        {
            self.notify("Sélectionnez d’abord un élément");
            return;
        }
        let tab = self.panes[q].tab_mut();
        match kind {
            Pick::Pattern => {
                self.dialog = Some(Dialog::Pick(Picker::starting("")));
                return;
            }
            Pick::SameExtension => {
                let ext = |f: &Path| f.extension().map(|e| e.to_string_lossy().to_lowercase());
                let wanted: BTreeSet<_> = chosen.iter().map(|f| ext(f)).collect();
                tab.choose(|e| !e.dir && wanted.contains(&ext(&e.path)));
            }
            Pick::SameStem => {
                let wanted: BTreeSet<_> = names.iter().map(|n| stem(n)).collect();
                tab.choose(|e| wanted.contains(stem(&e.key)));
            }
            Pick::Files => tab.choose(|e| !e.dir),
            Pick::Folders => tab.choose(|e| e.dir),
            Pick::ToOther => tab.choose(|e| names.contains(&e.key)),
            Pick::Previous => {
                let old = tab.previous.clone();
                tab.choose(|e| old.contains(&e.path));
            }
            Pick::Nothing => tab.choose(|_| false),
        }
        let count = self.panes[q].tab().selection.paths.len();
        self.notify(format!("{count} élément(s) sélectionné(s)"));
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> (tempfile::TempDir, Tab) {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("Photo")).unwrap();
        for n in ["photo.jpg", "photo.raw", "note.txt", "Plage.JPG"] {
            std::fs::write(dir.path().join(n), b"x").unwrap();
        }
        let mut tab = Tab::new(dir.path().into());
        tab.list = scan(dir.path(), false).unwrap();
        tab.sort_rows();
        (dir, tab)
    }
    fn names(tab: &Tab) -> Vec<String> {
        tab.selection.paths.iter().map(|p| name(p)).collect()
    }
    #[test]
    fn patterns_replace_add_and_remove() {
        let (_dir, mut tab) = sample();
        let mut picker = Picker::starting("*.jpg");
        assert_eq!(picker.found(&tab).unwrap().len(), 2);
        picker.case = true;
        assert_eq!(picker.found(&tab).unwrap().len(), 1);
        picker.pattern = "(".into();
        picker.regex = true;
        assert!(picker.found(&tab).is_err());
        let folders = Picker {
            folders: false,
            ..Picker::starting("photo")
        };
        assert_eq!(folders.found(&tab).unwrap().len(), 2);
        tab.choose(|e| e.key.ends_with("jpg"));
        assert_eq!(names(&tab), ["Plage.JPG", "photo.jpg"]);
        tab.choose(|_| false);
        assert_eq!(tab.previous.len(), 2);
    }
    #[test]
    fn focus_moves_without_selecting() {
        let (_dir, mut tab) = sample();
        tab.select(1, false, false);
        let before = names(&tab);
        tab.focus(3);
        assert_eq!(names(&tab), before);
        tab.flip(true);
        assert_eq!(tab.selection.paths.len(), 2);
        assert_eq!(tab.selection.cursor, Some(4));
        tab.flip(true);
        assert_eq!(tab.selection.cursor, Some(4));
        assert_eq!(tab.selection.paths.len(), 3);
    }
}
