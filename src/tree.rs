//! Chaque arbre suit le dossier de son volet et garde ses propres branches ouvertes.
use super::*;

#[derive(Default)]
pub struct Follow {
    pub expanded: BTreeSet<PathBuf>,
    /// Dernier dossier suivi. Replier ensuite une branche à la main est respecté.
    seen: Option<PathBuf>,
    /// Vrai tant que la ligne n'est pas en vue.
    pending: bool,
    tries: u8,
    offset: egui::Vec2,
    view: egui::Vec2,
}

/// Le dossier courant et ses parents jusqu'à la racine affichée.
fn branches(target: &Path, home: &Path) -> BTreeSet<PathBuf> {
    let root = if target.starts_with(home) {
        home
    } else {
        Path::new("/")
    };
    target
        .ancestors()
        .take_while(|p| p.starts_with(root))
        .map(Path::to_owned)
        .collect()
}

/// Sous-dossiers à montrer. Celui qui mène au dossier courant reste présent même
/// s'il est caché.
pub fn with_current(sub: &[PathBuf], parent: &Path, current: &Path) -> Vec<PathBuf> {
    let mut list = sub.to_vec();
    if let Ok(rest) = current.strip_prefix(parent)
        && let Some(next) = rest.components().next()
    {
        let next = parent.join(next);
        if !list.contains(&next) {
            let key = name(&next).to_lowercase();
            let at = list.partition_point(|p| name(p).to_lowercase() < key);
            list.insert(at, next);
        }
    }
    list
}

/// Nouveau défilement si la plage `[start, start + size]` sort de la vue.
fn scroll(offset: f32, view: f32, start: f32, size: f32, center: bool) -> Option<f32> {
    if start >= offset && start + size <= offset + view {
        return None;
    }
    let target = if center {
        start + size / 2. - view / 2.
    } else {
        start
    };
    Some(target.max(0.))
}

impl Follow {
    pub fn new(home: &Path) -> Self {
        Self {
            expanded: BTreeSet::from([home.to_owned()]),
            ..Self::default()
        }
    }

    pub fn update(&mut self, current: &Path, home: &Path, enabled: bool) {
        if !enabled {
            self.seen = None;
            self.pending = false;
        } else if self.seen.as_deref() != Some(current) {
            self.expanded = branches(current, home);
            self.seen = Some(current.to_owned());
            self.pending = true;
            self.tries = 0;
        }
    }

    pub fn remember(&mut self, offset: egui::Vec2, view: egui::Vec2) {
        self.offset = offset;
        self.view = view;
    }
}

impl Calypso {
    /// Défilement à appliquer, `row` étant la ligne et le retrait du dossier courant.
    pub fn tree_scroll(
        &mut self,
        slot: usize,
        row: Option<(usize, f32)>,
        height: f32,
    ) -> [Option<f32>; 2] {
        let current = self.follow[slot].seen.clone();
        let follow = &mut self.follow[slot];
        let (true, Some((row, indent)), Some(current)) = (follow.pending, row, current) else {
            return [None; 2];
        };
        if follow.view.y <= 0. {
            // La hauteur visible n'est connue qu'après un premier affichage.
            self.ctx.request_repaint();
            return [None; 2];
        }
        let x = scroll(follow.offset.x, follow.view.x, indent, 90., false);
        let start = row as f32 * height;
        let y = scroll(follow.offset.y, follow.view.y, start, height, true);
        // Une branche lue plus tard peut encore déplacer la ligne, et un premier
        // défilement est limité par l'ancienne hauteur de la liste.
        if !self.loading.iter().any(|p| current.starts_with(p)) {
            follow.tries += 1;
            follow.pending = (x.is_some() || y.is_some()) && follow.tries < 10;
            self.ctx.request_repaint();
        }
        [x, y]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn paths(list: &[&str]) -> BTreeSet<PathBuf> {
        list.iter().map(PathBuf::from).collect()
    }

    #[test]
    fn only_the_current_folder_and_its_parents_stay_open() {
        let home = Path::new("/home/moi");
        let mut tree = Follow::new(home);
        tree.update(Path::new("/home/moi/a/b"), home, true);
        assert_eq!(
            tree.expanded,
            paths(&["/home/moi", "/home/moi/a", "/home/moi/a/b"])
        );
        tree.update(Path::new("/home/moi/c"), home, true);
        assert_eq!(tree.expanded, paths(&["/home/moi", "/home/moi/c"]));
        tree.update(home, home, true);
        assert_eq!(tree.expanded, paths(&["/home/moi"]));
        tree.update(Path::new("/usr/bin"), home, true);
        assert_eq!(tree.expanded, paths(&["/", "/usr", "/usr/bin"]));
        tree.update(Path::new("/home/moineau"), home, true);
        assert_eq!(tree.expanded, paths(&["/", "/home", "/home/moineau"]));
        tree.update(Path::new("/"), home, true);
        assert_eq!(tree.expanded, paths(&["/"]));
    }

    #[test]
    fn manual_changes_last_until_navigation_and_survive_when_follow_is_off() {
        let home = Path::new("/m");
        let current = Path::new("/m/a");
        let mut tree = Follow::new(home);
        tree.update(current, home, true);
        tree.expanded.remove(current);
        tree.expanded.insert("/m/b".into());
        tree.update(current, home, true);
        assert_eq!(tree.expanded, paths(&["/m", "/m/b"]));
        tree.update(Path::new("/m/c"), home, true);
        assert_eq!(tree.expanded, paths(&["/m", "/m/c"]));
        tree.update(current, home, false);
        assert_eq!(tree.expanded, paths(&["/m", "/m/c"]));
        assert!(!tree.pending);
        tree.update(current, home, true);
        assert_eq!(tree.expanded, paths(&["/m", "/m/a"]));
    }

    #[test]
    fn hidden_branch_is_kept_in_order() {
        let sub = [PathBuf::from("/m/a"), "/m/z".into()];
        let at = |c: &str| with_current(&sub, Path::new("/m"), Path::new(c));
        assert_eq!(at("/m/.config/x")[0], Path::new("/m/.config"));
        assert_eq!(at("/m/K")[1], Path::new("/m/K"));
        assert_eq!(at("/m/a/b").len(), 2);
        assert_eq!(at("/autre").len(), 2);
        assert_eq!(at("/m").len(), 2);
    }
    #[test]
    fn scrolls_only_when_needed() {
        assert_eq!(scroll(0., 100., 40., 20., true), None);
        assert_eq!(scroll(0., 100., 200., 20., true), Some(160.));
        assert_eq!(scroll(300., 100., 10., 20., true), Some(0.));
        assert_eq!(scroll(0., 100., 120., 50., false), Some(120.));
    }
}
