//! Frappe directe dans la liste, et renommage sur place.
use super::*;

/// Au-delà, une nouvelle lettre recommence la recherche.
const PAUSE: Duration = Duration::from_millis(1500);

pub struct Typing {
    pub text: String,
    pub pane: usize,
    at: Instant,
}
/// Lignes dont le nom commence par le texte, sinon qui le contiennent.
pub fn hits(tab: &Tab, text: &str) -> Vec<usize> {
    let text = text.to_lowercase();
    let rows = |test: &dyn Fn(&str) -> bool| -> Vec<usize> {
        (0..tab.filtered.len())
            .filter(|&i| test(&tab.entry(i).key))
            .collect()
    };
    let first = rows(&|k| k.starts_with(&text));
    if first.is_empty() {
        rows(&|k| k.contains(&text))
    } else {
        first
    }
}
impl Calypso {
    /// Lettres tapées dans la liste. Vrai si elles ont servi.
    pub fn type_ahead(&mut self) -> bool {
        let typed: String = self.ctx.input(|i| {
            if i.modifiers.command || i.modifiers.alt {
                return String::new();
            }
            i.events
                .iter()
                .filter_map(|e| match e {
                    egui::Event::Text(t) => Some(t.as_str()),
                    _ => None,
                })
                .collect()
        });
        if typed.is_empty() {
            return false;
        }
        let p = self.active;
        let fresh = match &self.typing {
            Some(t) => t.pane != p || t.at.elapsed() > PAUSE,
            None => true,
        };
        if fresh {
            // Un premier caractère spécial choisit une autre action.
            match typed.as_str() {
                " " => return false,
                "/" | "~" => {
                    self.panes[p].address = Some(typed);
                    self.address_focus = true;
                    self.address_end = true;
                    return true;
                }
                "*" | "?" => {
                    self.dialog = Some(Dialog::Pick(pick::Picker::starting("*")));
                    return true;
                }
                ">" | ":" => {
                    self.dialog = Some(Dialog::Palette(String::new()));
                    return true;
                }
                "#" => {
                    self.panes[p].tab_mut().filter = typed;
                    self.panes[p].tab_mut().refilter();
                    self.filter_focus = true;
                    return true;
                }
                _ => {}
            }
        }
        let text = match self.typing.take() {
            Some(t) if !fresh => t.text + typed.as_str(),
            _ => typed,
        };
        if self.tree_focus.is_some() && self.tree {
            self.tree_typed(&text);
            self.typing = Some(Typing {
                text,
                pane: p,
                at: Instant::now(),
            });
            return true;
        }
        self.typing = Some(Typing {
            text,
            pane: p,
            at: Instant::now(),
        });
        self.jump_typed(0);
        self.ctx.request_repaint_after(PAUSE);
        true
    }
    /// Va au résultat courant, suivant ou précédent.
    pub fn jump_typed(&mut self, step: isize) -> bool {
        let Some(typing) = &mut self.typing else {
            return false;
        };
        typing.at = Instant::now();
        let tab = self.panes[typing.pane].tab_mut();
        let found = hits(tab, &typing.text);
        if found.is_empty() {
            return true;
        }
        let here = tab.selection.cursor.unwrap_or(0);
        let next = match step {
            0 => found.iter().find(|&&i| i >= here).unwrap_or(&found[0]),
            1 => found.iter().find(|&&i| i > here).unwrap_or(&found[0]),
            _ => found
                .iter()
                .rev()
                .find(|&&i| i < here)
                .unwrap_or(&found[found.len() - 1]),
        };
        let next = *next;
        tab.select(next, false, false);
        tab.reveal = Some(next);
        true
    }
    /// La bulle reste un peu plus longtemps que la frappe, pour F3.
    pub fn typing_shown(&mut self, p: usize) -> Option<String> {
        let old = PAUSE * 4;
        if self.typing.as_ref().is_some_and(|t| t.at.elapsed() > old) {
            self.typing = None;
        }
        self.typing
            .as_ref()
            .filter(|t| t.pane == p)
            .map(|t| t.text.clone())
    }
}

/// Partie du nom sélectionnée par F2.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Part {
    #[default]
    Stem,
    Extension,
    All,
}
impl Part {
    fn next(self) -> Self {
        match self {
            Self::Stem => Self::Extension,
            Self::Extension => Self::All,
            Self::All => Self::Stem,
        }
    }
    /// Caractères à sélectionner.
    pub fn range(self, name: &str, dir: bool) -> std::ops::Range<usize> {
        let count = name.chars().count();
        let dot = (!dir)
            .then(|| name.chars().collect::<Vec<_>>())
            .and_then(|c| c.iter().rposition(|c| *c == '.'))
            .filter(|&i| i > 0);
        match (self, dot) {
            (Self::Stem, Some(i)) => 0..i,
            (Self::Extension, Some(i)) => i + 1..count,
            _ => 0..count,
        }
    }
}
pub struct Rename {
    pub path: PathBuf,
    pub text: String,
    dir: bool,
    part: Part,
    /// La sélection de texte doit être posée.
    fresh: bool,
}
pub enum Edited {
    /// Nouveau nom, et déplacement vers un voisin.
    Keep(String, isize),
    Cancel,
}
impl Rename {
    pub fn new(e: &Entry) -> Self {
        Self {
            path: e.path.clone(),
            text: e.name.clone(),
            dir: e.dir,
            part: Part::Stem,
            fresh: true,
        }
    }
    pub fn ui(&mut self, ui: &mut Ui, area: Rect, colors: widgets::Colors) -> Option<Edited> {
        let mut out = None;
        // Avant le champ, qui garderait ces touches pour lui.
        let mut step = 0;
        ui.input_mut(|i| {
            if i.consume_key(Modifiers::NONE, Key::F2) {
                self.part = self.part.next();
                self.fresh = true;
            }
            if i.consume_key(Modifiers::NONE, Key::Escape) {
                out = Some(Edited::Cancel);
            }
            if i.consume_key(Modifiers::NONE, Key::ArrowDown)
                || i.consume_key(Modifiers::NONE, Key::Tab)
            {
                step = 1;
            } else if i.consume_key(Modifiers::NONE, Key::ArrowUp)
                || i.consume_key(Modifiers::SHIFT, Key::Tab)
            {
                step = -1;
            }
        });
        if out.is_some() {
            return out;
        }
        widgets::fill(ui, area, colors.bg);
        let bad = !valid_name(&self.text);
        let edge = if bad { widgets::RED } else { widgets::BLUE };
        widgets::outline(ui, area, edge);
        let id = Id::unique(("renommage", &self.path));
        let output = TextEdit::singleline(&mut self.text)
            .id(id)
            .lock_focus(true)
            .frame(egui::Frame::NONE)
            .margin(egui::Margin::symmetric(3, 1))
            .desired_width(area.width() - 6.)
            .show(&mut widgets::child(ui, area, "renommage"));
        let response = output.response.response;
        if std::mem::take(&mut self.fresh) {
            response.request_focus();
            let range = self.part.range(&self.text, self.dir);
            let mut state = output.state;
            state
                .cursor
                .set_char_range(Some(egui::text::CCursorRange::two(
                    egui::text::CCursor::new(range.start),
                    egui::text::CCursor::new(range.end),
                )));
            state.store(ui.ctx(), id);
            ui.ctx().request_repaint();
            return None;
        }
        if step != 0 && !bad {
            return Some(Edited::Keep(self.text.clone(), step));
        }
        if response.lost_focus() {
            // Cliquer ailleurs valide, comme Entrée. Un nom impossible est rendu.
            return Some(if bad {
                Edited::Cancel
            } else {
                Edited::Keep(self.text.clone(), 0)
            });
        }
        None
    }
}
impl Calypso {
    pub fn start_rename(&mut self, p: usize) -> bool {
        self.typing = None;
        let tab = self.panes[p].tab_mut();
        if tab.selection.paths.len() != 1 {
            return false;
        }
        let Some(e) = tab.first() else {
            return false;
        };
        let rename = Rename::new(e);
        tab.reveal = tab.selection.cursor;
        tab.rename = Some(rename);
        true
    }
    pub fn finish_rename(&mut self, p: usize, edited: Edited) {
        let tab = self.panes[p].tab_mut();
        let Some(rename) = tab.rename.take() else {
            return;
        };
        let Edited::Keep(text, step) = edited else {
            return;
        };
        if step != 0
            && let Some(i) = (0..tab.filtered.len()).find(|&i| tab.entry(i).path == rename.path)
            && let Some(next) = i.checked_add_signed(step)
            && next < tab.filtered.len()
        {
            tab.select(next, false, false);
            tab.reveal = Some(next);
            tab.rename = Some(Rename::new(tab.entry(next)));
        }
        if text != name(&rename.path) {
            let dest = rename.path.parent().unwrap_or(&rename.path).to_owned();
            if step == 0 {
                // Retrouver le fichier à sa nouvelle place.
                tab.reveal_path = Some(dest.join(&text));
            }
            self.submit_files(Request {
                op: Operation::Rename,
                sources: vec![rename.path],
                dest,
                input: text,
                ..Default::default()
            });
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parts_of_a_name() {
        let all = |n: &str, dir| {
            [Part::Stem, Part::Extension, Part::All].map(|p| {
                let r = p.range(n, dir);
                n.chars().skip(r.start).take(r.len()).collect::<String>()
            })
        };
        assert_eq!(all("été.tar.gz", false), ["été.tar", "gz", "été.tar.gz"]);
        assert_eq!(all("v1.2", true), ["v1.2"; 3]);
        assert_eq!(all(".bashrc", false), [".bashrc"; 3]);
    }
    #[test]
    fn typed_letters_prefer_the_start_of_names() {
        let dir = tempfile::tempdir().unwrap();
        for n in ["banane", "abricot", "cabane"] {
            std::fs::write(dir.path().join(n), b"").unwrap();
        }
        let mut tab = Tab::new(dir.path().into());
        tab.list = scan(dir.path(), false).unwrap();
        tab.sort_rows();
        assert_eq!(hits(&tab, "BA"), [1]);
        assert_eq!(hits(&tab, "ban"), [1]);
        assert_eq!(hits(&tab, "an"), [1, 2]);
        assert!(hits(&tab, "zz").is_empty());
    }
}
