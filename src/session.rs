use super::*;
use preferences::{SavedTab, Workspace};
use search::Scope;

impl Calypso {
    pub fn snapshot(&self) -> Workspace {
        Workspace {
            tabs: self.panes.each_ref().map(|pane| {
                let temporary_only = !pane.tabs.iter().any(|t| t.scope == Scope::Folder);
                pane.tabs
                    .iter()
                    .filter(|t| {
                        t.path.to_str().is_some()
                            && (t.scope == Scope::Folder
                                || temporary_only && std::ptr::eq(*t, pane.tab()))
                    })
                    .map(SavedTab::of)
                    .collect()
            }),
            current: self.panes.each_ref().map(|p| {
                p.tabs
                    .iter()
                    .take(p.current)
                    .filter(|t| t.scope == Scope::Folder && t.path.to_str().is_some())
                    .count()
            }),
            active: self.active,
            mode: self.mode,
            hidden: self.hidden,
            tree: self.tree,
            preview: self.fullscreen.unwrap_or(self.see_preview),
            disabled: [0; 2],
            columns: self.panes.each_ref().map(|p| p.usual().2),
            dual_tree: self.settings.dual_tree,
            split: (self.fraction * 1000.).round() as u16,
            tree_width: self.tree_width as u16,
            preview_width: self.preview_width as u16,
            views: self.panes.each_ref().map(|p| p.usual().0),
            sizes: self.panes.each_ref().map(|p| p.usual().1),
            window: None,
            windows: vec![],
        }
    }
    pub fn restore(&mut self, workspace: Workspace) {
        self.linked = None;
        for (i, tabs) in workspace.tabs.into_iter().enumerate() {
            let pane = &mut self.panes[i];
            let tabs: Vec<_> = tabs
                .into_iter()
                .filter(|t| t.path.is_absolute())
                .map(SavedTab::tab)
                .collect();
            if !tabs.is_empty() {
                pane.tabs = tabs;
            }
            pane.current = workspace.current[i].min(pane.tabs.len() - 1);
            pane.address = None;
            pane.side = workspace.sizes[i].clamp(thumbnails::MIN, thumbnails::MAX);
            pane.view = workspace.views[i];
            pane.layout = columns::valid(&workspace.columns[i], workspace.disabled[i]);
        }
        self.active = workspace.active.min(1);
        self.mode = workspace.mode;
        self.hidden = workspace.hidden;
        self.tree = workspace.tree;
        self.settings.dual_tree = workspace.dual_tree;
        self.see_preview = workspace.preview;
        self.fraction = (workspace.split as f32 / 1000.).clamp(0.2, 0.8);
        self.tree_width = (workspace.tree_width as f32).clamp(135., 800.);
        self.preview_width = (workspace.preview_width as f32).clamp(155., 1200.);
    }
    pub fn save_changes(&mut self) {
        let Some(path) = &self.config else { return };
        // Seule la première fenêtre garde la session.
        let session = if self.first {
            self.settings.restore.then(|| self.snapshot())
        } else {
            self.settings.session.clone()
        };
        let fav = Some(places::storable(&self.favorites));
        if self.settings.dark == self.dark
            && self.settings.views == self.panes.each_ref().map(|p| p.usual().0)
            && self.settings.sizes == self.panes.each_ref().map(|p| p.usual().1)
            && self.settings.favorites == fav
            && self.settings.session == session
            && !self.dirty
        {
            return;
        }
        self.settings.dark = self.dark;
        let origin = bars::Setup::standard();
        // Une personnalisation en cours n'est pas encore validée.
        let bars = self.customize.as_ref().map_or(&self.bars, |c| &c.before);
        self.settings.bars = (*bars != origin).then(|| bars.clone());
        self.settings.views = self.panes.each_ref().map(|p| p.usual().0);
        self.settings.sizes = self.panes.each_ref().map(|p| p.usual().1);
        self.settings.favorites = fav;
        self.settings.session = session;
        self.dirty = false;
        if let Err(e) = self.settings.save_changes(path, &mut self.baseline) {
            self.config = None;
            self.notice("Préférences non enregistrées", e.to_string());
        }
    }
    pub fn watch(&mut self) {
        self.ctx.request_repaint_after(Duration::from_millis(330));
        if self.watcher.next.is_some_and(|t| t > Instant::now()) {
            return;
        }
        self.remember_formats();
        let now = Instant::now();
        self.watcher.next = Some(now + Duration::from_millis(300));
        for tab in self.panes.iter_mut().flat_map(|p| &mut p.tabs) {
            self.network_reads.expire(tab, now);
        }
        let mut moves = BTreeMap::<u32, (Option<PathBuf>, Option<PathBuf>)>::new();
        for (i, pane) in self.panes.iter().enumerate() {
            let tab = pane.tab();
            let slot = &mut self.watcher.slots[i];
            if slot.id != tab.generation || slot.dirty {
                let mut dirs = BTreeSet::new();
                if tab.error.is_none() && !network::is_remote(&tab.path) {
                    match tab.scope {
                        Scope::Folder => {
                            dirs.insert(tab.path.clone());
                            dirs.extend(tab.expanded.iter().cloned());
                        }
                        Scope::Flat(_) | Scope::Find(_) => {
                            dirs.insert(tab.path.clone());
                            dirs.extend(tab.list.watched.iter().cloned());
                        }
                        Scope::Duplicates(_) | Scope::Collection(..) => (),
                    }
                    // Un dossier local peut contenir des montages dépliés.
                    dirs.retain(|dir| !network::is_remote(dir));
                }
                slot.set(tab.generation, dirs);
            }
            slot.read(&mut moves);
        }
        let mut moved = false;
        for (old, new) in moves.into_values() {
            // Noms provisoires d'un échange : l'opération s'en charge à la fin.
            let hold = |p: &PathBuf| name(p).starts_with(".calypso-");
            if let (Some(old), Some(new)) = (old, new)
                && !hold(&old)
                && !hold(&new)
            {
                self.relocate_path(&old, &new);
                moved = true;
            }
        }
        if moved {
            self.update_collections();
        }
        for i in 0..2 {
            let tab = self.panes[i].tab_mut();
            if tab.busy {
                continue;
            }
            let slot = &mut self.watcher.slots[i];
            let mut paths = std::mem::take(&mut slot.changed);
            if std::mem::take(&mut slot.full)
                || paths.len() > 512
                || paths.contains(&tab.path)
                || (tab.scope == Scope::Folder
                    && !self.hidden
                    && paths.iter().any(|p| {
                        p.file_name()
                            .is_some_and(|f| f.as_encoded_bytes().starts_with(b"."))
                    }))
            {
                self.read_tab(i, true);
                continue;
            }
            if paths.is_empty() {
                continue;
            }
            for p in &paths {
                if let Some(parent) = p.parent() {
                    self.children.remove(parent);
                }
            }
            let original = paths.clone();
            paths.retain(|p| !p.ancestors().skip(1).any(|a| original.contains(a)));
            let root = tab.path.clone();
            let hidden = self.hidden;
            let scope = tab.scope.clone();
            let expanded = tab.expanded.clone();
            let stop = tab.cancel.0.clone();
            let id = tab.generation;
            tab.busy = true;
            self.spawn(move || {
                let result = if scope == Scope::Folder {
                    patch_folder(&root, &paths, &expanded, hidden)
                } else {
                    search::read_with(&root, &scope, hidden, &stop, Some(&paths), |_| Ok(()))
                };
                Event::Patch(id, paths, result.map_err(|e| e.to_string()))
            });
        }
    }
}
fn patch_folder(
    root: &Path,
    paths: &BTreeSet<PathBuf>,
    expanded: &BTreeSet<PathBuf>,
    hidden: bool,
) -> std::io::Result<Listing> {
    let mut list = Listing {
        space: space(root),
        ..Default::default()
    };
    for path in paths {
        if !path.starts_with(root)
            || !hidden
                && path
                    .file_name()
                    .is_some_and(|n| n.as_encoded_bytes().starts_with(b"."))
            || path.file_name().is_some_and(rules::never)
            || path.symlink_metadata().is_err()
        {
            continue;
        }
        let mut entry = Entry::read(path.clone());
        let depth = path
            .components()
            .count()
            .saturating_sub(root.components().count() + 1);
        entry.depth = depth;
        let open = entry.dir && !entry.link && expanded.contains(path);
        list.rows.push(entry);
        if open {
            let mut sub = expanded_listing(path, hidden, expanded, || Ok(()))?;
            for e in &mut sub.rows {
                e.depth += depth + 1;
            }
            list.rows.extend(sub.rows);
        }
    }
    Ok(list)
}

#[derive(Default)]
pub struct Watcher {
    slots: [Slot; 2],
    next: Option<Instant>,
}
#[derive(Default)]
struct Slot {
    id: u64,
    dirty: bool,
    handle: Option<inotify::Inotify>,
    dirs: BTreeMap<inotify::WatchDescriptor, PathBuf>,
    changed: BTreeSet<PathBuf>,
    full: bool,
}
type Moves = BTreeMap<u32, (Option<PathBuf>, Option<PathBuf>)>;
impl Slot {
    fn set(&mut self, id: u64, dirs: BTreeSet<PathBuf>) {
        use inotify::WatchMask as W;
        if id != self.id {
            self.changed.clear();
            self.full = false;
        }
        self.id = id;
        self.dirty = false;
        if self.dirs.values().collect::<BTreeSet<_>>() == dirs.iter().collect() {
            return;
        }
        self.dirs.clear();
        self.handle = None;
        if dirs.is_empty() {
            return;
        }
        let Ok(handle) = inotify::Inotify::init() else {
            return;
        };
        let mask = W::CREATE
            | W::DELETE
            | W::CLOSE_WRITE
            | W::ATTRIB
            | W::MOVED_FROM
            | W::MOVED_TO
            | W::DELETE_SELF
            | W::MOVE_SELF;
        for dir in dirs {
            if let Ok(wd) = handle.watches().add(&dir, mask) {
                self.dirs.insert(wd, dir);
            }
        }
        self.handle = Some(handle);
    }
    fn read(&mut self, moves: &mut Moves) {
        use inotify::EventMask as M;
        let Some(h) = &mut self.handle else { return };
        let mut buf = [0; 32768];
        for _ in 0..8 {
            let Ok(events) = h.read_events(&mut buf) else {
                break;
            };
            for e in events {
                if e.mask.contains(M::Q_OVERFLOW) {
                    self.full = true;
                    continue;
                }
                let Some(dir) = self.dirs.get(&e.wd) else {
                    continue;
                };
                let Some(name) = e.name else {
                    if e.mask.intersects(M::DELETE_SELF | M::MOVE_SELF) {
                        self.changed.insert(dir.clone());
                        self.dirty = true;
                    }
                    continue;
                };
                let p = dir.join(name);
                if e.cookie != 0 {
                    if e.mask.contains(M::MOVED_FROM) {
                        moves.entry(e.cookie).or_default().0 = Some(p.clone());
                    }
                    if e.mask.contains(M::MOVED_TO) {
                        moves.entry(e.cookie).or_default().1 = Some(p.clone());
                    }
                }
                self.changed.insert(p);
            }
        }
    }
}
impl Watcher {
    #[cfg(test)]
    pub fn watches(&self, dir: &Path) -> bool {
        self.slots
            .iter()
            .any(|slot| slot.dirs.values().any(|p| p == dir))
    }

    pub fn invalidate(&mut self, id: u64) {
        for slot in &mut self.slots {
            if slot.id == id {
                slot.dirty = true;
            }
        }
    }
    #[cfg(test)]
    pub fn poll(&mut self, paths: [Option<PathBuf>; 2]) -> [bool; 2] {
        let mut result = [false; 2];
        for (i, path) in paths.into_iter().enumerate() {
            let slot = &mut self.slots[i];
            slot.set(i as u64 + 1, path.into_iter().collect());
            slot.read(&mut Moves::new());
            result[i] =
                !std::mem::take(&mut slot.changed).is_empty() || std::mem::take(&mut slot.full);
        }
        result
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn follows_subdirectories_and_rename_pairs() {
        let d = tempfile::tempdir().unwrap();
        let sub = d.path().join("sub");
        std::fs::create_dir(&sub).unwrap();
        let a = sub.join("a");
        let b = sub.join("b");
        std::fs::write(&a, b"test").unwrap();
        let mut w = Slot::default();
        w.set(1, [d.path().to_owned(), sub.clone()].into());
        std::fs::rename(&a, &b).unwrap();
        let mut moves = Moves::new();
        w.read(&mut moves);
        assert!(
            moves
                .into_values()
                .any(|(old, new)| old.as_ref() == Some(&a) && new.as_ref() == Some(&b))
        );
        let changed = patch_folder(d.path(), &w.changed, &[sub].into(), false).unwrap();
        assert_eq!(changed.rows.len(), 1);
        assert_eq!(changed.rows[0].path, b);
        assert_eq!(changed.rows[0].depth, 1);
    }
}
