//! Commandes qui portent sur un dossier désigné : arborescence et chemin.
use super::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum On {
    OpenTab,
    OpenOther,
    NewFolder,
    Rename,
    Clip(bool),
    Paste,
    Trash,
    Favorite,
    CopyPath,
    Terminal,
    Properties,
}
impl Calypso {
    /// Sans dossier désigné, la commande porte sur celui du volet.
    pub fn on_target(&mut self, p: usize, on: On) {
        let here = self.panes[p].tab().path.clone();
        let path = self.target.take().unwrap_or(here);
        let fixed = path.parent().is_none() || path == self.home || self.mounts.contains(&path);
        if fixed && matches!(on, On::Rename | On::Trash | On::Clip(true)) {
            self.notify("Ce dossier ne peut pas être déplacé ni renommé");
            return;
        }
        let request = |op, input| Request {
            op,
            sources: vec![path.clone()],
            dest: path.parent().unwrap_or(&path).to_owned(),
            input,
            ..Default::default()
        };
        match on {
            On::OpenTab => self.action(p, Action::OpenTab(path)),
            On::OpenOther => {
                if self.mode == LayoutMode::Single {
                    self.mode = LayoutMode::Vertical;
                }
                self.action(1 - p, Action::Go(path));
                self.active = p;
            }
            On::NewFolder => self.request_files(Request {
                op: Operation::Mkdir,
                sources: vec![],
                dest: path,
                input: String::new(),
                ..Default::default()
            }),
            On::Rename => self.request_files(request(Operation::Rename, name(&path))),
            On::Trash => self.request_files(request(Operation::Trash, String::new())),
            On::Clip(cut) => {
                self.notify(if cut {
                    "Dossier à déplacer"
                } else {
                    "Dossier à copier"
                });
                self.clipboard.put(vec![path], cut);
            }
            On::Paste => match self.clipboard.read() {
                Some((paths, cut)) => self.action(p, Action::Transfer(paths, path, cut)),
                None => self.notify("Aucun fichier dans le presse-papiers"),
            },
            On::Favorite => {
                places::toggle(&mut self.favorites, &path);
                self.dirty = true;
            }
            On::CopyPath => self.ctx.copy_text(path.display().to_string()),
            On::Terminal => self.program("xdg-terminal-exec", vec![], path),
            On::Properties => {
                self.dialog = Some(Dialog::Properties(Box::new(properties::Properties::new(
                    vec![path],
                    self.ctx.clone(),
                ))));
            }
        }
    }
    pub fn folder_icon(&mut self, p: usize) {
        let tab = self.panes[p].tab();
        let chosen = tab.first().filter(|e| e.dir).map(|e| e.path.clone());
        let path = self.target.take().or(chosen);
        match path {
            Some(path) => {
                let picker = Box::new(button::Picker::new());
                let window = operations::Window::Icon(picker, path);
                self.dialog = Some(Dialog::Window(Box::new(window)));
            }
            None => self.notify("Sélectionnez un dossier"),
        }
    }
    /// Ajoute à une barre les dossiers et applications qu'on y lâche.
    pub fn on_bar(&mut self, id: &str, files: &[PathBuf]) {
        use bars::{Image, Item, Run};
        let spot = [self.bars.index_of(id)];
        let mut added = 0;
        for path in files {
            let desktop = path.extension().is_some_and(|e| e == "desktop");
            let app = desktop
                .then(|| std::fs::read_to_string(path).ok())
                .flatten()
                .and_then(|text| launchers::desktop_entry(path.clone(), &text));
            let program = |label: String, icon: Image, command: String, desktop| Item {
                label,
                icon,
                run: Run::Program {
                    command,
                    desktop,
                    argument: launchers::Argument::Selection,
                },
                ..Default::default()
            };
            let executable = || {
                use std::os::unix::fs::PermissionsExt;
                path.metadata()
                    .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
            };
            let item = if path.is_dir() {
                Item {
                    label: name(path),
                    run: Run::Folder(path.clone()),
                    ..Default::default()
                }
            } else if let Some(app) = app {
                let icon = Image::Named(app.icon.clone());
                program(app.name.clone(), icon, String::new(), Some(app.path))
            } else if executable() && path.to_str().is_some() {
                let command = shlex::try_quote(path.to_str().unwrap())
                    .map(|s| s.into_owned())
                    .unwrap_or_default();
                program(name(path), Image::Auto, command, None)
            } else {
                continue;
            };
            let at = self.bars.items_mut(&spot).map_or(0, |list| {
                list.iter()
                    .position(|i| i.kind == bars::Kind::Space)
                    .unwrap_or(list.len())
            });
            added += usize::from(self.bars.insert(&spot, at, item));
        }
        if added > 0 {
            self.dirty = true;
            self.notify("Bouton ajouté · Ctrl+F9 pour le modifier");
        } else {
            self.notify("Lâchez ici un dossier, une application ou un programme");
        }
    }
    /// Chemin saisi : `~`, `$VARIABLE` et chemins relatifs au dossier actif.
    pub fn typed_path(&self, text: &str) -> PathBuf {
        let text = text.trim();
        if text == "~" {
            return self.home.clone();
        }
        if let Some(rest) = text.strip_prefix("~/") {
            return self.home.join(rest);
        }
        if let Some(path) = places::resolve(&self.settings.aliases, text) {
            return path;
        }
        if let Some(rest) = text.strip_prefix('$') {
            let (var, tail) = rest.split_once('/').unwrap_or((rest, ""));
            if let Some(value) = std::env::var_os(var) {
                return PathBuf::from(value).join(tail);
            }
        }
        self.panes[self.active].tab().path.join(text)
    }
}
