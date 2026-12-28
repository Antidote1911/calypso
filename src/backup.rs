//! Sauvegarde et restauration des préférences, effacement des historiques.
use super::*;
use lang::t;
use std::{fs, io};

const KEEP: usize = 10;
fn folder(config: &Path) -> Option<PathBuf> {
    Some(config.parent()?.join("sauvegardes"))
}
/// Seules nos propres copies sont listées, la plus récente en premier.
fn copies(config: &Path) -> Vec<PathBuf> {
    let Some(dir) = folder(config) else {
        return vec![];
    };
    let mut out: Vec<_> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            let n = name(p);
            n.starts_with("preferences-") && n.ends_with(".json")
        })
        .collect();
    out.sort();
    out.reverse();
    out
}
fn copy(config: &Path) -> io::Result<PathBuf> {
    let dir = folder(config).ok_or_else(|| io::Error::other("Dossier de configuration absent"))?;
    fs::create_dir_all(&dir)?;
    let stamp = chrono::Local::now().format("%Y-%m-%d_%H-%M-%S%.3f");
    let to = dir.join(format!("preferences-{stamp}.json"));
    fs::copy(config, &to)?;
    for old in copies(config).into_iter().skip(KEEP) {
        fs::remove_file(old)?;
    }
    Ok(to)
}
/// Une copie par jour, au premier lancement.
pub fn daily(config: &Path) {
    let today = format!("preferences-{}", chrono::Local::now().format("%Y-%m-%d"));
    let done = copies(config)
        .first()
        .is_some_and(|p| name(p).starts_with(&today));
    if config.is_file() && !done {
        // Un échec ne doit pas empêcher de démarrer.
        let _ = copy(config);
    }
}

#[derive(Default)]
pub struct Editor {
    path: String,
    sure: Option<Option<PathBuf>>,
    note: String,
}
impl Editor {
    pub fn copies(&mut self, ui: &mut Ui, app: &mut Calypso) -> bool {
        let Some(config) = app.config.clone() else {
            ui.colored_label(
                widgets::RED,
                t("Le fichier de préférences n’est pas lisible : rien n’est enregistré."),
            );
            return false;
        };
        ui.horizontal(|ui| {
            if ui.button(t("Sauvegarder maintenant")).clicked() {
                app.dirty = true;
                app.save_changes();
                self.note = match copy(&config) {
                    Ok(p) => format!("Copie créée · {}", p.display()),
                    Err(e) => e.to_string(),
                };
            }
            if ui.button(t("Tout réinitialiser…")).clicked() {
                self.sure = Some(None);
            }
        });
        ui.horizontal(|ui| {
            ui.add(
                TextEdit::singleline(&mut self.path)
                    .hint_text(t("Fichier, par exemple ~/calypso.json"))
                    .desired_width(290.),
            );
            let path = app.typed_path(&self.path);
            let named = !self.path.trim().is_empty();
            if ui
                .add_enabled(named && !path.exists(), Button::new(t("Exporter")))
                .on_disabled_hover_text(t("Donnez un nom de fichier qui n’existe pas encore"))
                .clicked()
            {
                app.dirty = true;
                app.save_changes();
                self.note = match fs::copy(&config, &path) {
                    Ok(_) => format!("Exporté · {}", path.display()),
                    Err(e) => e.to_string(),
                };
            }
            if ui
                .add_enabled(named && path.is_file(), Button::new(t("Restaurer…")))
                .clicked()
            {
                self.sure = Some(Some(path));
            }
        });
        for p in copies(&config) {
            ui.horizontal(|ui| {
                if ui.button(t("Restaurer…")).clicked() {
                    self.sure = Some(Some(p.clone()));
                }
                let n = name(&p);
                ui.label(
                    n.trim_start_matches("preferences-")
                        .trim_end_matches(".json"),
                );
            });
        }
        let mut close = false;
        if let Some(from) = self.sure.clone() {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(
                    widgets::RED,
                    match &from {
                        Some(p) => format!("Remplacer vos réglages par {} ?", name(p)),
                        None => "Revenir à tous les réglages d’origine ?".into(),
                    },
                );
                if ui.button(t("Oui, après une copie")).clicked() {
                    self.sure = None;
                    match app.adopt(from.as_deref(), &config) {
                        Ok(()) => close = true,
                        Err(e) => self.note = e.to_string(),
                    }
                }
                if ui.button(t("Non")).clicked() {
                    self.sure = None;
                }
            });
        }
        if !self.note.is_empty() {
            ui.weak(&self.note);
        }
        close
    }
    pub fn privacy(&mut self, ui: &mut Ui, app: &mut Calypso) {
        let recents = app.settings.recents.len();
        ui.horizontal(|ui| {
            if ui
                .add_enabled(
                    recents > 0,
                    Button::new(t("Effacer les dossiers récents et fréquents")),
                )
                .clicked()
            {
                app.settings.recents.clear();
                app.settings.visits.clear();
                app.dirty = true;
            }
            ui.weak(format!("{recents} dossier(s)"));
        });
        ui.horizontal(|ui| {
            if ui.button(t("Effacer l’historique des onglets")).clicked() {
                for tab in app.panes.iter_mut().flat_map(|p| &mut p.tabs) {
                    tab.forget();
                }
                app.closed.clear();
                app.dirty = true;
            }
            ui.weak(t("Précédent, Suivant et onglets fermés"));
        });
        ui.horizontal(|ui| {
            if ui.button(t("Effacer la session enregistrée")).clicked() {
                app.settings.session = None;
                app.dirty = true;
            }
            ui.weak(t(
                "Elle est réécrite si la restauration au démarrage est active",
            ));
        });
        ui.weak(t(
            "Les sauvegardes de préférences contiennent aussi les dossiers récents de leur date.",
        ));
    }
}

impl Calypso {
    /// Remplace les préférences par celles d'un fichier, ou par celles d'origine.
    fn adopt(&mut self, from: Option<&Path>, config: &Path) -> io::Result<()> {
        // `load` rend les réglages d'origine pour un fichier absent.
        if from.is_some_and(|p| !p.is_file()) {
            return Err(io::Error::other("Fichier absent"));
        }
        let settings = from.map_or_else(|| Ok(Preferences::default()), Preferences::load)?;
        self.dirty = true;
        self.save_changes();
        copy(config)?;
        self.bars = settings
            .bars
            .clone()
            .map_or_else(bars::Setup::standard, bars::Setup::complete);
        if let Some(f) = &settings.favorites {
            self.favorites = f.clone();
        }
        self.dark = settings.dark;
        self.mode = settings.general.layout;
        self.hidden = settings.general.hidden;
        self.tree = settings.general.tree;
        self.see_preview = settings.general.preview;
        for i in 0..2 {
            self.panes[i].view = settings.views[i];
            self.panes[i].side = settings.sizes[i];
        }
        self.settings = settings;
        self.settings.general.rules();
        labels::set(&self.settings.labels, self.settings.general.share_tags);
        coded::set_columns(&self.settings.personal);
        self.restyle();
        themes::configure(
            &self.settings.general.file_icons,
            &self.settings.general.bar_icons,
        );
        self.reload(0);
        self.reload(1);
        self.dirty = true;
        Ok(())
    }
    /// Applique couleurs, police et échelle.
    pub fn restyle(&mut self) {
        self.settings.general.look.apply(&self.ctx);
        widgets::setup(&self.ctx, self.dark);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_ten_of_our_copies_stay() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("preferences.json");
        fs::write(&config, "{}").unwrap();
        let saves = folder(&config).unwrap();
        fs::create_dir(&saves).unwrap();
        fs::write(saves.join("autre.json"), "à garder").unwrap();
        for i in 10..30 {
            fs::write(saves.join(format!("preferences-2001-01-{i}.json")), "").unwrap();
        }
        daily(&config);
        assert_eq!(copies(&config).len(), KEEP);
        assert!(saves.join("autre.json").exists());
        let newest = copies(&config)[0].clone();
        daily(&config);
        assert_eq!(copies(&config)[0], newest);
    }
}
