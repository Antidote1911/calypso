//! Chemin, historique, onglets et clavier de l'arborescence.
use super::*;
use lang::t;

/// Sépare un chemin saisi en dossier déjà complet et début de nom.
pub fn split(text: &str) -> (&str, &str) {
    match text.rfind('/') {
        Some(i) => text.split_at(i + 1),
        None => ("", text),
    }
}
/// Dossiers qui continuent le nom saisi.
pub fn completions(names: &[String], prefix: &str) -> Vec<String> {
    let needle = prefix.to_lowercase();
    let dotted = prefix.starts_with('.');
    names
        .iter()
        .filter(|n| n.to_lowercase().starts_with(&needle) && (dotted || !n.starts_with('.')))
        .take(12)
        .cloned()
        .collect()
}
impl Calypso {
    /// Contenu d'un dossier déjà lu, ou demande de lecture.
    pub fn branch(&mut self, path: &Path) -> Vec<PathBuf> {
        match self.children.get(path) {
            Some(list) => list.clone(),
            None => {
                self.load_branch(path);
                vec![]
            }
        }
    }
    /// Propositions pour le chemin en cours de saisie dans ce volet.
    pub fn suggest(&mut self, p: usize) -> Vec<String> {
        let Some(text) = self.panes[p].address.clone() else {
            return vec![];
        };
        let (dir, prefix) = split(&text);
        if dir.is_empty() && !prefix.is_empty() && prefix.starts_with('~') {
            return vec!["~/".into()];
        }
        let active = std::mem::replace(&mut self.active, p);
        let folder = self.typed_path(dir);
        self.active = active;
        // Rien à lire sur un partage réseau pendant la frappe.
        if network::is_remote(&folder) && !self.children.contains_key(&folder) {
            return vec![];
        }
        if !self.children.contains_key(&folder) && !folder.is_dir() {
            return vec![];
        }
        let names: Vec<_> = self.branch(&folder).iter().map(|f| name(f)).collect();
        completions(&names, prefix)
            .into_iter()
            .map(|n| format!("{dir}{n}/"))
            .collect()
    }
    pub fn move_tab(&mut self, from: usize, i: usize, to: usize, at: usize) {
        if from > 1 || to > 1 || i >= self.panes[from].tabs.len() {
            return;
        }
        if from != to && self.panes[from].tabs.len() == 1 {
            // Un volet garde toujours un onglet : on le copie.
            let path = self.panes[from].tab().path.clone();
            self.panes[to]
                .tabs
                .insert(at.min(self.panes[to].tabs.len()), Tab::new(path));
        } else {
            let tab = self.panes[from].tabs.remove(i);
            let at = if from == to && at > i { at - 1 } else { at };
            let at = at.min(self.panes[to].tabs.len());
            self.panes[to].tabs.insert(at, tab);
        }
        if from == to {
            let end = self.panes[to].tabs.len() - 1;
            let at = if at > i { at - 1 } else { at };
            self.panes[to].current = at.min(end);
        } else {
            let last = self.panes[from].tabs.len() - 1;
            let pane = &mut self.panes[from];
            if pane.current > i || pane.current > last {
                pane.current = pane.current.saturating_sub(1);
            }
            self.panes[to].current = at.min(self.panes[to].tabs.len() - 1);
            self.read_tab(from, true);
        }
        self.active = to;
        self.read_tab(to, true);
    }
    /// Touches de l'arborescence. Vrai si la touche a servi.
    pub fn tree_key(&mut self, key: Key, mods: Modifiers) -> bool {
        if !mods.is_none() {
            return false;
        }
        let p = self.active;
        let here = self.panes[p].tab().path.clone();
        let rows = std::mem::take(&mut self.tree_rows);
        let at = rows.iter().position(|(path, _)| *path == here);
        let go = |i: Option<usize>| i.and_then(|i| rows.get(i)).map(|r| r.0.clone());
        let last = rows.len().saturating_sub(1);
        let mut target = None;
        let used = match key {
            Key::ArrowDown => {
                target = go(Some(at.map_or(0, |i| (i + 1).min(last))));
                true
            }
            Key::ArrowUp => {
                target = go(Some(at.map_or(0, |i| i.saturating_sub(1))));
                true
            }
            Key::Home => {
                target = go(Some(0));
                true
            }
            Key::End => {
                target = go(Some(last));
                true
            }
            Key::ArrowRight => {
                if !self.expanded.insert(here.clone()) {
                    target = go(at.map(|i| i + 1)).filter(|t| t.starts_with(&here));
                }
                true
            }
            Key::ArrowLeft => {
                if !self.expanded.remove(&here) {
                    target = here.parent().map(Path::to_owned);
                }
                true
            }
            Key::Enter | Key::Escape | Key::Tab => {
                self.tree_focus = false;
                true
            }
            _ => false,
        };
        self.tree_rows = rows;
        if let Some(target) = target
            && target != here
        {
            self.action(p, Action::Go(target));
        }
        used
    }
    /// Lettres tapées dans l'arborescence : prochaine branche visible.
    pub fn tree_typed(&mut self, text: &str) {
        let here = &self.panes[self.active].tab().path;
        let needle = clause::plain(text);
        let count = self.tree_rows.len();
        let at = self
            .tree_rows
            .iter()
            .position(|(p, _)| p == here)
            .unwrap_or(0);
        let start = if text.chars().count() == 1 {
            at + 1
        } else {
            at
        };
        let found = (0..count)
            .map(|k| &self.tree_rows[(start + k) % count].0)
            .find(|p| name(p).to_lowercase().starts_with(&needle))
            .cloned();
        if let Some(path) = found
            && path != *here
        {
            self.action(self.active, Action::Go(path));
        }
    }
    /// Trie par une colonne lue en arrière-plan, au fil des réponses.
    pub fn sort_media(&mut self) {
        for pane in &mut self.panes {
            let tab = pane.tab_mut();
            let state = (tab.generation, self.details.version);
            let Some(need) = tab.sort.need().or(tab.grouping.need()) else {
                continue;
            };
            if tab.busy || tab.sorted == state {
                continue;
            }
            if self.media_at.elapsed() < Duration::from_millis(400) {
                self.ctx.request_repaint_after(Duration::from_millis(400));
                continue;
            }
            self.media_at = Instant::now();
            for e in &mut tab.list.rows {
                e.info = self.details.get(e, need);
            }
            tab.sorted = state;
            tab.sort_rows();
        }
    }
    /// Sélection en tableau, colonnes affichées.
    pub fn copy_cells(&mut self, p: usize, head: bool) {
        let cols: Vec<_> = self.panes[p].layout.iter().map(|s| s.col).collect();
        let tab = self.panes[p].tab();
        let mut lines = vec![];
        if head {
            lines.push(
                cols.iter()
                    .map(|c| c.label())
                    .collect::<Vec<_>>()
                    .join("\t"),
            );
        }
        let mut waiting = false;
        for &i in &tab.filtered {
            let e = &tab.list.rows[i];
            if !tab.selection.paths.is_empty() && !tab.selection.paths.contains(&e.path) {
                continue;
            }
            let cells: Vec<_> = cols
                .iter()
                .map(|&col| match col.need() {
                    Some(need) if !e.dir => match self.details.get(e, need) {
                        Some(info) => info.text(col),
                        None => {
                            waiting = true;
                            String::new()
                        }
                    },
                    _ => e.text(col).trim().to_owned(),
                })
                .map(|v| v.replace(['\t', '\n'], " "))
                .collect();
            lines.push(cells.join("\t"));
        }
        if waiting {
            self.notify("Certaines valeurs sont encore en lecture. Réessayez dans un instant.");
            return;
        }
        let count = lines.len() - usize::from(head);
        self.ctx.copy_text(lines.join("\n"));
        self.notify(format!("{count} ligne(s) copiée(s)"));
    }
    /// Recherche d'une commande par son nom.
    pub fn palette(&mut self, ui: &mut Ui, text: &mut String) -> bool {
        ui.heading(t("Trouver une commande"));
        let field = ui.add(
            TextEdit::singleline(text)
                .hint_text(t("Nom de la commande"))
                .desired_width(410.),
        );
        field.request_focus();
        let needle = text.to_lowercase();
        let words: Vec<_> = needle.split_whitespace().collect();
        let found: Vec<_> = commands::list()
            .iter()
            .filter(|c| {
                let label = clause::plain(c.label);
                words.iter().all(|w| label.contains(w) || c.id.contains(w))
            })
            .collect();
        let scripts: Vec<(String, String)> = self
            .settings
            .personal
            .scripts
            .iter()
            .map(|(name, body)| (name.clone(), script::meta(body).description))
            .filter(|(name, about)| {
                let text = clause::plain(&format!("{name} {about}"));
                words.iter().all(|w| text.contains(w))
            })
            .collect();
        let mut run = None;
        let mut script = None;
        if ui.input(|i| i.key_pressed(Key::Enter)) {
            run = found.first().copied();
            if run.is_none() {
                script = scripts.first().map(|s| s.0.clone());
            }
        }
        ScrollArea::vertical()
            .max_height(300.)
            .min_scrolled_height(300.)
            .auto_shrink(false)
            .show(ui, |ui| {
                for (i, c) in found.iter().enumerate() {
                    let key = commands::pretty(keys::first(&self.settings.shortcuts, c));
                    let button = Button::new(t(c.label))
                        .shortcut_text(key)
                        .selected(i == 0)
                        .min_size(vec2(ui.available_width(), 22.));
                    if ui.add(button).clicked() {
                        run = Some(c);
                    }
                }
                for (name, about) in &scripts {
                    let button = Button::new(format!("Script · {name}"))
                        .shortcut_text(about)
                        .min_size(vec2(ui.available_width(), 22.));
                    if ui.add(button).clicked() {
                        script = Some(name.clone());
                    }
                }
                if found.is_empty() && scripts.is_empty() {
                    ui.weak(t("Aucune commande"));
                }
            });
        let action = script
            .map(Action::Execute)
            .or_else(|| run.map(|c| c.action.clone()));
        let done = action.is_some();
        if let Some(action) = action {
            self.pending = Some((self.active, action));
        }
        done
    }
}
impl Entry {
    /// Valeur immédiate d'une colonne.
    pub fn text(&self, col: Column) -> String {
        match col {
            Column::Name => self.name.clone(),
            Column::Size if self.dir && !self.measured => String::new(),
            Column::Size => size(self.bytes),
            Column::Kind => self.kind.clone(),
            Column::Date => self.date.clone(),
            Column::Mode => self.mode.clone(),
            Column::Ext if self.dir => String::new(),
            Column::Ext => self
                .path
                .extension()
                .map(|e| e.to_string_lossy().into_owned())
                .unwrap_or_default(),
            Column::Created => columns::moment(self.extra.created),
            Column::Accessed => columns::moment(self.extra.accessed),
            Column::Owner => columns::owner(self.extra.uid, false),
            Column::OwnerGroup => columns::owner(self.extra.gid, true),
            Column::Label => labels::title(self.mark.label),
            Column::Stars => "★".repeat(self.mark.stars.min(5).into()),
            Column::Tags => self.mark.tags.clone(),
            Column::Note => self.mark.note.clone(),
            Column::Target => self
                .extra
                .target
                .as_ref()
                .map(|t| t.display().to_string())
                .unwrap_or_default(),
            Column::Group => format!("#{}", self.group),
            _ => String::new(),
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn typed_paths_are_completed() {
        let names: Vec<String> = ["Documents", "docs", ".config", "Images"]
            .map(String::from)
            .into();
        assert_eq!(split("/home/moi/do"), ("/home/moi/", "do"));
        assert_eq!(split("do"), ("", "do"));
        assert_eq!(completions(&names, "do"), ["Documents", "docs"]);
        assert_eq!(completions(&names, ""), ["Documents", "docs", "Images"]);
        assert_eq!(completions(&names, ".c"), [".config"]);
    }
}
