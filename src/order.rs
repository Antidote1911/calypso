//! Ordre libre : les fichiers restent où on les pose dans la liste.
use super::*;
use std::collections::HashMap;
use std::sync::Arc;

type Orders = BTreeMap<PathBuf, Vec<String>>;

pub fn ranks(orders: &Orders, folder: &Path) -> Arc<HashMap<String, usize>> {
    Arc::new(orders.get(folder).map_or_else(HashMap::new, |names| {
        names
            .iter()
            .enumerate()
            .map(|(i, n)| (n.clone(), i))
            .collect()
    }))
}
/// Place `moved` avant `target`, ou à la fin.
fn arrange(names: &[String], moved: &BTreeSet<String>, target: Option<&String>) -> Vec<String> {
    // La cible peut être tirée elle aussi : on prend alors la suivante qui reste.
    let target = target
        .and_then(|t| names.iter().position(|n| n == t))
        .and_then(|i| names[i..].iter().find(|n| !moved.contains(*n)));
    let taken = names.iter().filter(|n| moved.contains(*n)).cloned();
    let mut rest: Vec<String> = names
        .iter()
        .filter(|n| !moved.contains(*n))
        .cloned()
        .collect();
    let at = target
        .and_then(|t| rest.iter().position(|n| n == t))
        .unwrap_or(rest.len());
    rest.splice(at..at, taken);
    rest
}

impl Tab {
    /// L'ordre libre ne vaut que pour le contenu direct d'un dossier.
    pub fn arrangeable(&self) -> bool {
        self.sort == Column::Manual
            && self.scope == Scope::Folder
            && self.grouping == GroupBy::None
            && self.expanded.is_empty()
    }
}
impl Calypso {
    fn keep_order(&mut self, p: usize, names: Vec<String>) {
        let folder = self.panes[p].tab().path.clone();
        if folder.to_str().is_none() {
            self.notify("Chemin non UTF-8 : l’ordre ne peut pas être enregistré");
            return;
        }
        self.settings.orders.insert(folder.clone(), names);
        self.dirty = true;
        let ranks = ranks(&self.settings.orders, &folder);
        for tab in self.panes.iter_mut().flat_map(|p| &mut p.tabs) {
            if tab.path == folder {
                tab.ranks = ranks.clone();
                if tab.sort == Column::Manual {
                    tab.sort_rows();
                }
            }
        }
    }
    pub fn sort_manual(&mut self, p: usize) {
        let tab = self.panes[p].tab_mut();
        if tab.scope != Scope::Folder {
            self.notify("L’ordre libre s’applique à un dossier, pas à des résultats");
            return;
        }
        // On part de l'ordre affiché, sauf si un ordre existe déjà.
        let names = tab
            .ranks
            .is_empty()
            .then(|| tab.list.rows.iter().map(|e| e.name.clone()).collect());
        tab.sort = Column::Manual;
        tab.then = None;
        tab.reverse = false;
        match names {
            Some(names) => self.keep_order(p, names),
            None => tab.sort_rows(),
        }
        self.notify("Ordre libre : tirez les fichiers pour les ranger");
    }
    pub fn forget_order(&mut self, p: usize) {
        let folder = self.panes[p].tab().path.clone();
        self.settings.orders.remove(&folder);
        self.dirty = true;
        for tab in self.panes.iter_mut().flat_map(|p| &mut p.tabs) {
            if tab.path == folder {
                tab.ranks = Default::default();
                if tab.sort == Column::Manual {
                    tab.sort = Column::Name;
                }
                tab.sort_rows();
            }
        }
    }
    pub fn reorder(&mut self, p: usize, files: &[PathBuf], at: usize) {
        let tab = self.panes[p].tab();
        if !tab.arrangeable() {
            return;
        }
        let names: Vec<String> = tab.list.rows.iter().map(|e| e.name.clone()).collect();
        let moved = files.iter().map(|f| name(f)).collect();
        let target = tab.filtered.get(at).map(|&i| tab.list.rows[i].name.clone());
        let names = arrange(&names, &moved, target.as_ref());
        self.keep_order(p, names);
    }
    /// Un fichier renommé garde sa place.
    pub fn rename_in_order(&mut self, old: &Path, new: &Path) {
        if old.parent() == new.parent()
            && let Some(folder) = old.parent()
            && let Some(names) = self.settings.orders.get_mut(folder)
        {
            let old = name(old);
            for n in names.iter_mut().filter(|n| **n == old) {
                *n = name(new);
                self.dirty = true;
            }
        }
        // Un dossier renommé garde son ordre.
        if let Some(names) = self.settings.orders.remove(old) {
            self.settings.orders.insert(new.to_owned(), names);
            self.dirty = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn files_go_before_the_target_and_new_ones_last() {
        let list = |s: &str| s.chars().map(|c| c.to_string()).collect::<Vec<_>>();
        let set = |s: &str| list(s).into_iter().collect::<BTreeSet<_>>();
        let go = |moved, to: Option<&str>| {
            arrange(&list("abcdef"), &set(moved), to.map(String::from).as_ref()).concat()
        };
        assert_eq!(go("e", Some("b")), "aebcdf");
        assert_eq!(go("af", Some("d")), "bcafde");
        assert_eq!(go("cd", Some("c")), "abcdef");
        assert_eq!(go("cd", Some("d")), "abcdef");
        assert_eq!(go("a", None), "bcdefa");
        let mut tab = Tab::new("/essai".into());
        for n in ["a", "b", "c", "neuf"] {
            tab.list
                .rows
                .push(Entry::read(format!("/essai/{n}").into()));
        }
        let orders = [("/essai".into(), list("cab"))].into();
        tab.ranks = ranks(&orders, Path::new("/essai"));
        tab.sort = Column::Manual;
        tab.sort_rows();
        let names: Vec<_> = tab.list.rows.iter().map(|e| &*e.name).collect();
        assert_eq!(names, ["c", "a", "b", "neuf"]);
        assert!(tab.arrangeable());
    }
}
