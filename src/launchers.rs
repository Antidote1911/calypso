use crate::lang::t;
use crate::{themes, widgets};
use eframe::egui::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Toolbar {
    Menu,
    Operations,
    #[default]
    Favorites,
}
impl Toolbar {
    pub const ALL: [Self; 3] = [Self::Menu, Self::Operations, Self::Favorites];
    /// Identifiant de la barre dans `bars`.
    pub fn id(self) -> &'static str {
        match self {
            Self::Menu => "menus",
            Self::Operations => "operations",
            Self::Favorites => "favorites",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Menu => "Menus",
            Self::Operations => "Opérations",
            Self::Favorites => "Favoris",
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Argument {
    #[default]
    None,
    Folder,
    Selection,
}

#[derive(Default, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Launcher {
    pub name: String,
    pub command: String,
    pub desktop: Option<PathBuf>,
    pub icon: String,
    pub argument: Argument,
    pub toolbar: Toolbar,
    pub compact: bool,
}

impl Launcher {
    fn words(&self) -> Result<Vec<String>, String> {
        let words = shlex::split(self.command.trim()).ok_or("Guillemets non fermés")?;
        let program = words
            .first()
            .filter(|s| !s.is_empty())
            .ok_or("Indiquez une commande")?;
        if program.contains('/') && !Path::new(program).is_absolute() {
            return Err("Indiquez un chemin absolu ou un programme du PATH".into());
        }
        Ok(words)
    }
    fn validate(&self) -> Result<(), String> {
        if self.name.trim().is_empty() {
            return Err("Choisissez un nom".into());
        }
        if let Some(path) = &self.desktop {
            if !path.is_absolute() || path.extension().is_none_or(|s| s != "desktop") {
                return Err("Fichier .desktop invalide".into());
            }
        } else {
            self.words()?;
        }
        Ok(())
    }
    // Paths are passed as distinct arguments, without a shell or substitutions.
    pub fn prepare(&self, folder: &Path, selection: &BTreeSet<PathBuf>) -> Result<Command, String> {
        self.validate()?;
        let mut cmd = if let Some(path) = &self.desktop {
            let mut gio = Command::new("gio");
            gio.arg("launch").arg(path);
            gio
        } else {
            let words = self.words()?;
            let mut cmd = Command::new(&words[0]);
            cmd.args(&words[1..]);
            cmd
        };
        match self.argument {
            Argument::None => {}
            Argument::Folder => {
                cmd.arg(folder);
            }
            Argument::Selection if selection.is_empty() => {
                return Err("Sélectionnez au moins un élément".into());
            }
            Argument::Selection => {
                cmd.args(selection);
            }
        }
        cmd.current_dir(folder);
        Ok(cmd)
    }
    pub fn hint(&self) -> String {
        let detail = match self.argument {
            Argument::None => "Lancer",
            Argument::Selection => "Ouvrir la sélection avec",
            Argument::Folder => "Ouvrir le dossier avec",
        };
        format!("{detail} {}\nClic droit pour modifier", self.name)
    }
}

pub fn data_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(home) = dirs::data_dir() {
        dirs.push(home)
    }
    let search = std::env::var_os("XDG_DATA_DIRS")
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    dirs.extend(std::env::split_paths(&search).filter(|p| p.is_absolute()));
    dirs
}

#[derive(Clone)]
pub struct DesktopApp {
    pub name: String,
    pub path: PathBuf,
    pub icon: String,
    pub mimes: Vec<String>,
    /// Convient au fichier en cours (« Ouvrir avec »).
    pub fits: bool,
}
impl DesktopApp {
    /// Identifiant freedesktop : le nom du fichier.
    pub fn id(&self) -> String {
        crate::files::name(&self.path)
    }
}
/// Découpe une ligne de commande en mots, guillemets compris, sans shell.
pub fn split(text: &str) -> Result<Vec<String>, String> {
    Launcher {
        command: text.into(),
        ..Default::default()
    }
    .words()
}
pub fn desktop_entry(path: PathBuf, contents: &str) -> Option<DesktopApp> {
    let fields: HashMap<_, _> = contents
        .lines()
        .map(str::trim)
        .skip_while(|line| *line != "[Desktop Entry]")
        .skip(1)
        .take_while(|line| !line.starts_with('['))
        .filter_map(|line| line.split_once('='))
        .collect();
    if fields.get("Type") != Some(&"Application")
        || ["NoDisplay", "Hidden"]
            .iter()
            .any(|key| fields.get(key) == Some(&"true"))
    {
        return None;
    }
    let name = fields
        .get("Name[fr]")
        .or_else(|| fields.get("Name"))?
        .to_string();
    Some(DesktopApp {
        name,
        path,
        icon: fields.get("Icon").copied().unwrap_or("").into(),
        mimes: fields
            .get("MimeType")
            .map(|m| {
                m.split(';')
                    .filter(|s| !s.is_empty())
                    .map(Into::into)
                    .collect()
            })
            .unwrap_or_default(),
        fits: false,
    })
}
pub fn applications() -> Vec<DesktopApp> {
    let mut apps = Vec::new();
    let mut seen = BTreeSet::new();
    for dir in data_dirs() {
        let Ok(entries) = fs::read_dir(dir.join("applications")) else {
            continue;
        };
        for item in entries.flatten() {
            let path = item.path();
            if path.extension().is_some_and(|s| s == "desktop")
                && seen.insert(item.file_name())
                && path
                    .metadata()
                    .is_ok_and(|m| m.is_file() && m.len() < 512 * 1024)
                && let Ok(contents) = fs::read_to_string(&path)
                && let Some(entry) = desktop_entry(path, &contents)
            {
                apps.push(entry)
            }
        }
    }
    apps.sort_by_cached_key(|a| a.name.to_lowercase());
    apps
}

/// Icône d'un programme, ou une pastille avec l'initiale de son nom.
pub fn paint(ui: &Ui, center: Pos2, icon: &str, name: &str, side: f32) {
    if !icon.is_empty() && themes::app(ui, center, side, icon) {
        return;
    }
    let target = Rect::from_center_size(center, Vec2::splat(side + 2.));
    let letter = name
        .chars()
        .next()
        .unwrap_or('?')
        .to_uppercase()
        .to_string();
    let color = [
        widgets::BLUE,
        widgets::GREEN,
        widgets::rgb(0x9262b1),
        widgets::rgb(0xd67a23),
    ][letter.as_bytes()[0] as usize % 4];
    ui.painter().rect_filled(target, 3., color);
    ui.painter().text(
        center,
        Align2::CENTER_CENTER,
        letter,
        FontId::proportional(side * 0.8),
        Color32::WHITE,
    );
}

pub struct Editor {
    items: Vec<Launcher>,
    index: Option<usize>,
    draft: Launcher,
    apps: Option<Vec<DesktopApp>>,
    query: String,
    focus: bool,
}
impl Editor {
    pub fn new(items: &[Launcher], index: Option<usize>, slot: Toolbar) -> Self {
        let draft = index.map(|i| items[i].clone()).unwrap_or(Launcher {
            toolbar: slot,
            ..Launcher::default()
        });
        Self {
            items: items.to_vec(),
            index,
            draft,
            apps: None,
            query: String::new(),
            focus: true,
        }
    }
    fn picker(&mut self, ui: &mut Ui) {
        ui.heading(t("Applications installées"));
        let field = ui.add(
            TextEdit::singleline(&mut self.query)
                .desired_width(f32::INFINITY)
                .hint_text(t("Rechercher une application…")),
        );
        if self.focus {
            field.request_focus();
            self.focus = false
        }
        let q = self.query.to_lowercase();
        let mut chosen = None;
        ScrollArea::vertical()
            .id_salt(&q)
            .max_height(225.)
            .min_scrolled_height(130.)
            .show(ui, |ui| {
                let mut found = false;
                for app in self
                    .apps
                    .as_ref()
                    .unwrap()
                    .iter()
                    .filter(|app| app.name.to_lowercase().contains(&q))
                {
                    found = true;
                    if ui
                        .selectable_label(false, &app.name)
                        .on_hover_text(app.path.display().to_string())
                        .clicked()
                    {
                        chosen = Some(app.clone())
                    }
                }
                if !found {
                    ui.label(t("Aucune application trouvée"));
                }
            });
        if let Some(app) = chosen {
            self.draft.name = app.name;
            self.draft.desktop = Some(app.path);
            self.draft.icon = app.icon;
            self.draft.command.clear();
            self.apps = None;
        } else if ui.button(t("Retour")).clicked() {
            self.apps = None
        }
    }
    pub fn ui(&mut self, ui: &mut Ui, output: &mut Vec<Launcher>) -> bool {
        ui.set_width(492.);
        ui.spacing_mut().item_spacing = vec2(6., 7.);
        if self.apps.is_some() {
            self.picker(ui);
            return false;
        }
        ui.heading(t("Lanceurs d’applications"));
        let mut select = self.index;
        if !self.items.is_empty() {
            ComboBox::from_id_salt("choix-lanceur")
                .width(480.)
                .selected_text(
                    self.index
                        .map_or("Ajouter un lanceur…", |i| self.items[i].name.as_str()),
                )
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut select, None, t("Ajouter un lanceur…"));
                    for (i, launcher) in self.items.iter().enumerate() {
                        ui.selectable_value(
                            &mut select,
                            Some(i),
                            format!("{}  ·  {}", launcher.toolbar.label(), launcher.name),
                        );
                    }
                });
            if select != self.index {
                *self = Self::new(&self.items, select, self.draft.toolbar)
            }
        }
        ui.separator();
        let l = &mut self.draft;
        ui.horizontal(|ui| {
            ui.label(t("Barre"));
            for slot in [Toolbar::Menu, Toolbar::Operations, Toolbar::Favorites] {
                ui.selectable_value(&mut l.toolbar, slot, slot.label());
            }
        });
        ui.horizontal(|ui| {
            ui.label(t("Nom"));
            ui.add(
                TextEdit::singleline(&mut l.name)
                    .desired_width(200.)
                    .char_limit(64),
            );
            if ui.button(t("Applications installées…")).clicked() {
                self.query.clear();
                self.focus = true;
                self.apps = Some(applications())
            }
        });
        if let Some(path) = l.desktop.clone() {
            ui.horizontal(|ui| {
                if ui.button(t("Saisir une commande")).clicked() {
                    l.desktop = None;
                    l.icon.clear();
                }
                ui.add(Label::new(crate::files::name(&path)).truncate())
                    .on_hover_text(path.display().to_string());
            });
        } else {
            ui.horizontal(|ui| {
                ui.label(t("Commande"));
                ui.add(
                    TextEdit::singleline(&mut l.command)
                        .desired_width(386.)
                        .hint_text(t("Programme et arguments, par ex. firefox --new-window")),
                );
            });
        }
        ui.horizontal(|ui| {
            ui.label(t("Transmettre"));
            ui.selectable_value(&mut l.argument, Argument::None, t("Rien"));
            ui.selectable_value(&mut l.argument, Argument::Folder, t("Dossier actif"));
            ui.selectable_value(&mut l.argument, Argument::Selection, t("Sélection"));
        });
        ui.checkbox(&mut l.compact, t("Afficher uniquement l’icône"));
        let valid = l.validate();
        if let Err(message) = &valid {
            ui.weak(message);
        } else {
            let before = self.index.unwrap_or(self.items.len());
            let position = 1 + self.items[..before]
                .iter()
                .filter(|item| item.toolbar == l.toolbar)
                .count();
            ui.weak(format!("Barre {} · Position {position}", l.toolbar.label()));
        }
        ui.separator();
        let mut done = false;
        ui.horizontal(|ui| {
            if let Some(i) = self.index {
                if ui.button(t("Retirer")).clicked() {
                    self.items.remove(i);
                    output.clone_from(&self.items);
                    done = true
                }
                for (left, label) in [(true, "À gauche"), (false, "À droite")] {
                    let other = if left {
                        (0..i).rev().find(|&j| self.items[j].toolbar == l.toolbar)
                    } else {
                        (i + 1..self.items.len()).find(|&j| self.items[j].toolbar == l.toolbar)
                    };
                    if ui
                        .add_enabled(other.is_some(), Button::new(t(label)))
                        .clicked()
                        && let Some(j) = other
                    {
                        self.items.swap(i, j);
                        self.index = Some(j);
                    }
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .add_enabled(valid.is_ok(), Button::new(t("Enregistrer")))
                    .clicked()
                {
                    l.name = l.name.trim().to_owned();
                    if l.desktop.is_none()
                        && let Ok(words) = l.words()
                    {
                        l.icon = crate::files::name(Path::new(&words[0]));
                    }
                    if let Some(i) = self.index {
                        self.items[i] = l.clone()
                    } else {
                        self.items.push(l.clone())
                    }
                    output.clone_from(&self.items);
                    done = true
                }
                if ui.button(t("Annuler")).clicked() {
                    done = true
                }
            });
        });
        done
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn read_only_the_main_app_record() {
        let desktop = "[Desktop Entry]\nType=Application\nName=Photos\nName[fr]=Mes photos\nIcon=photos\n[Desktop Action Open]\nName=Open\nIcon=folder\n";
        let app = desktop_entry("/tmp/photos.desktop".into(), desktop).unwrap();
        assert_eq!(app.name, "Mes photos");
        assert_eq!(app.icon, "photos");
        for key in ["Hidden=true", "NoDisplay=true", "Type=Link"] {
            let input = desktop.replace("Name=Photos", &format!("Name=Photos\n{key}"));
            assert!(desktop_entry("/tmp/photos.desktop".into(), &input).is_none());
        }
    }
}
