//! Fenêtres « Créer une archive » et « Extraire ».
use super::*;
use archives::{Options, suffix};
use lang::t;

const FORMATS: [(&str, &str); 7] = [
    (".zip", "ZIP"),
    (".7z", "7z"),
    (".tar", "TAR"),
    (".tar.gz", "TAR.GZ"),
    (".tar.xz", "TAR.XZ"),
    (".tar.zst", "TAR.ZST"),
    (".rar", "RAR"),
];
const LEVELS: [(Option<u8>, &str); 5] = [
    (Some(0), "Aucune"),
    (Some(1), "Rapide"),
    (None, "Normale"),
    (Some(7), "Forte"),
    (Some(9), "Maximale"),
];
fn has_rar() -> bool {
    static FOUND: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *FOUND.get_or_init(|| linux::installed("rar"))
}
fn stem(file: &str) -> &str {
    let cut = suffix(Path::new(file)).map_or(0, str::len);
    &file[..file.len() - cut]
}

pub struct Pack {
    folder: PathBuf,
    paths: Vec<PathBuf>,
    name: String,
    ext: &'static str,
    options: Options,
    split: bool,
    /// Une archive par élément.
    each: bool,
    first: bool,
}
impl Pack {
    pub fn new(t: &Tab) -> Result<Self, &'static str> {
        let paths = selected(t);
        if paths.is_empty() {
            return Err("Sélectionnez les éléments à archiver");
        }
        if paths.iter().any(|p| vault::inside(p)) {
            return Err("Extrayez d’abord ces éléments de leur archive");
        }
        let name = match &paths[..] {
            [one] => name(one),
            _ => name(&t.path),
        };
        Ok(Self {
            folder: t.path.clone(),
            paths,
            name,
            ext: ".zip",
            options: Options::default(),
            split: false,
            each: false,
            first: true,
        })
    }
    /// Sources et archive de chaque lot.
    fn plan(&self) -> Vec<(Vec<PathBuf>, PathBuf)> {
        let at = |label: &str| self.folder.join(format!("{label}{}", self.ext));
        if !self.each {
            return vec![(self.paths.clone(), at(self.name.trim()))];
        }
        self.paths
            .iter()
            .map(|p| {
                let folder = p.parent().unwrap_or(&self.folder);
                let target = folder.join(format!("{}{}", name(p), self.ext));
                (vec![p.clone()], target)
            })
            .collect()
    }
    pub fn ui(&mut self, ui: &mut Ui, app: &mut Calypso) -> bool {
        ui.set_width(430.);
        ui.heading(t("Créer une archive"));
        ui.separator();
        let many = self.paths.len() > 1;
        if many {
            ui.checkbox(
                &mut self.each,
                format!("Une archive par élément ({})", self.paths.len()),
            );
        }
        let mut enter = false;
        ui.add_enabled_ui(!self.each, |ui| {
            let field = TextEdit::singleline(&mut self.name).desired_width(f32::INFINITY);
            let field = ui.add(field);
            if std::mem::take(&mut self.first) {
                widgets::focus_text(&field, &self.name);
            }
            enter = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        });
        ui.horizontal_wrapped(|ui| {
            for (ext, label) in FORMATS {
                if ext != ".rar" || has_rar() {
                    ui.selectable_value(&mut self.ext, ext, t(label));
                }
            }
        });
        let o = &mut self.options;
        if self.ext != ".tar" {
            ui.horizontal(|ui| {
                ui.label(t("Compression"));
                for (value, label) in LEVELS {
                    ui.selectable_value(&mut o.level, value, t(label));
                }
            });
        }
        let seven = matches!(self.ext, ".zip" | ".7z");
        if seven {
            ui.horizontal(|ui| {
                ui.checkbox(&mut self.split, t("Découper en volumes de"));
                o.volume = o.volume.max(if self.split { 1 } else { 0 });
                ui.add_enabled(
                    self.split,
                    DragValue::new(&mut o.volume)
                        .range(u32::from(self.split)..=1_000_000)
                        .suffix(" Mio"),
                );
            });
            ui.add(
                TextEdit::singleline(&mut o.pass)
                    .password(true)
                    .hint_text(t("Mot de passe facultatif · AES-256"))
                    .desired_width(f32::INFINITY),
            );
        }
        if self.ext == ".zip" && o.pass.is_empty() && !self.split {
            ui.add(
                TextEdit::multiline(&mut o.comment)
                    .hint_text(t("Commentaire facultatif"))
                    .desired_rows(2)
                    .desired_width(f32::INFINITY),
            );
        }
        ui.weak(t(
            "Un lien symbolique ou un fichier spécial empêche la création.",
        ));
        let plan = self.plan();
        let taken = plan.iter().find(|(_, t)| {
            t.symlink_metadata().is_ok()
                || self.split && {
                    let first = format!("{}.001", t.display());
                    Path::new(&first).symlink_metadata().is_ok()
                }
        });
        let mut valid = self.each || valid_name(self.name.trim());
        if let Some((_, t)) = taken {
            valid = false;
            ui.colored_label(widgets::RED, format!("Déjà présent · {}", name(t)));
        }
        let mut close = false;
        ui.horizontal(|ui| {
            if ui.add_enabled(valid, Button::new(t("Créer"))).clicked() || valid && enter {
                let mut options = self.options.clone();
                if !self.split {
                    options.volume = 0;
                }
                if !seven {
                    options.pass.clear();
                    options.volume = 0;
                }
                for (paths, target) in plan {
                    app.enqueue(Job::Pack(paths, target, Box::new(options.clone())));
                }
                close = true;
            }
            close |= ui.button(t("Annuler")).clicked();
        });
        close
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Where {
    Separate,
    Here,
    Other,
}
pub struct Unpack {
    list: Vec<PathBuf>,
    to: Where,
    pass: String,
}
/// Archives sélectionnées, ou un message.
pub fn chosen(t: &Tab) -> Result<Vec<PathBuf>, &'static str> {
    let list = selected(t);
    if list.is_empty() || list.iter().any(|p| suffix(p).is_none() || p.is_dir()) {
        return Err("Sélectionnez une ou plusieurs archives");
    }
    if list.iter().any(|p| vault::inside(p)) {
        return Err("Copiez d’abord cette archive hors de l’autre");
    }
    Ok(list)
}
impl Unpack {
    pub fn new(t: &Tab) -> Result<Self, &'static str> {
        Ok(Self {
            list: chosen(t)?,
            to: Where::Separate,
            pass: String::new(),
        })
    }
    pub fn ui(&mut self, ui: &mut Ui, app: &mut Calypso) -> bool {
        ui.set_width(430.);
        ui.heading(t("Extraire"));
        ui.separator();
        match &self.list[..] {
            [one] => ui.label(name(one)),
            many => ui.label(format!("{} archives", many.len())),
        };
        let first = name(&self.list[0]);
        let label = if self.list.len() == 1 {
            format!("Dans un dossier « {} »", stem(&first))
        } else {
            "Chacune dans son dossier".into()
        };
        ui.radio_value(&mut self.to, Where::Separate, label);
        ui.radio_value(&mut self.to, Where::Here, t("Directement ici"));
        let two = app.mode != LayoutMode::Single;
        ui.add_enabled_ui(two, |ui| {
            let other = app.panes[1 - app.active].tab().path.display().to_string();
            ui.radio_value(
                &mut self.to,
                Where::Other,
                t("Dans l’autre volet, chacune dans son dossier"),
            )
            .on_hover_text(other);
        });
        ui.add(
            TextEdit::singleline(&mut self.pass)
                .password(true)
                .hint_text(t("Mot de passe facultatif"))
                .desired_width(f32::INFINITY),
        );
        let mut close = false;
        ui.horizontal(|ui| {
            if ui.button(t("Extraire")).clicked() {
                if !self.pass.is_empty() {
                    for a in &self.list {
                        vault::remember(a, &self.pass);
                    }
                }
                app.unfold(self.list.clone(), self.to as u8);
                close = true;
            }
            close |= ui.button(t("Annuler")).clicked();
        });
        close
    }
}
impl Calypso {
    /// 0 : chacune dans son dossier, 1 : ici, 2 : dans l'autre volet.
    fn unfold(&mut self, list: Vec<PathBuf>, to: u8) {
        let p = self.active;
        if to == 2 && self.mode == LayoutMode::Single {
            self.notify("Ouvrez deux volets avec F4");
            return;
        }
        let side = if to == 2 { 1 - p } else { p };
        let dest = self.panes[side].tab().path.clone();
        self.enqueue(Job::Unfold(list, dest, to != 1));
    }
    pub fn unfold_selected(&mut self, to: u8) {
        match chosen(self.panes[self.active].tab()) {
            Ok(list) => self.unfold(list, to),
            Err(e) => self.notify(e),
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_lose_the_whole_suffix() {
        assert_eq!(stem("photos.tar.zst"), "photos");
        assert_eq!(stem("a.7z.001"), "a");
        assert_eq!(stem("sans"), "sans");
    }
}
