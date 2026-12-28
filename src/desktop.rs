//! Fenêtre « Intégration au bureau ». Rien ne change sans un clic ici.
use super::*;
use daemon::Files;
use lang::t;

const FOLDER: &str = "inode/directory";
struct State {
    default: String,
    running: bool,
    autostart: bool,
    service: bool,
    shortcuts: bool,
}
pub struct Window {
    rx: mpsc::Receiver<State>,
    state: Option<State>,
    error: String,
}
fn look(ctx: &Context) -> mpsc::Receiver<State> {
    let (tx, rx) = mpsc::channel();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let files = Files::here();
        let has = |f: fn(&Files) -> &PathBuf| files.as_ref().is_some_and(|x| daemon::ours(f(x)));
        let query = ["query".as_ref(), "default".as_ref(), FOLDER.as_ref()];
        let _ = tx.send(State {
            default: operations::output("xdg-mime", &query)
                .unwrap_or_default()
                .trim()
                .into(),
            running: daemon::running(),
            autostart: has(|f| &f.autostart),
            service: has(|f| &f.service),
            shortcuts: daemon::shortcuts_known(),
        });
        ctx.request_repaint();
    });
    rx
}
fn set_default(id: &str) -> std::io::Result<()> {
    let done = std::process::Command::new("xdg-mime")
        .args(["default", id, FOLDER])
        .status()?;
    if done.success() {
        Ok(())
    } else {
        Err(std::io::Error::other("xdg-mime a refusé ce réglage"))
    }
}
impl Window {
    pub fn new(ctx: &Context) -> Self {
        Self {
            rx: look(ctx),
            state: None,
            error: String::new(),
        }
    }
    pub fn ui(&mut self, ui: &mut Ui, app: &mut Calypso) -> bool {
        ui.set_width(600.);
        ui.heading(t("Intégration au bureau"));
        if let Ok(s) = self.rx.try_recv() {
            self.state = Some(s);
        }
        let mut done = None;
        if let (Some(s), Some(files), Ok(exe)) =
            (&mut self.state, Files::here(), instances::executable())
        {
            ui.strong(t("Gestionnaire de fichiers par défaut"));
            let known = if s.default.is_empty() {
                "aucun"
            } else {
                &s.default
            };
            ui.label(format!("Les dossiers s’ouvrent avec : {known}"));
            ui.horizontal(|ui| {
                let own = s.default == "calypso.desktop";
                if ui
                    .add_enabled(!own, Button::new(t("Choisir Calypso")))
                    .clicked()
                {
                    done = Some((|| {
                        // Sans fichier installé, le bureau ne connaît pas Calypso.
                        let known = launchers::applications()
                            .iter()
                            .any(|a| a.id() == "calypso.desktop");
                        if !known {
                            daemon::install(&files.launcher, &daemon::launcher(&exe))?;
                        }
                        set_default("calypso.desktop")
                    })());
                    if done.as_ref().is_some_and(Result::is_ok) {
                        app.settings.manager_before.clone_from(&s.default);
                        app.dirty = true;
                    }
                }
                let before = app.settings.manager_before.clone();
                if own && !before.is_empty() && ui.button(format!("Revenir à {before}")).clicked()
                {
                    done = Some(set_default(&before));
                }
            });
            ui.add_space(8.);
            ui.strong(t("Veille"));
            ui.label(t(
                "Une icône de notification ouvre Calypso, même sans fenêtre.",
            ));
            ui.horizontal(|ui| {
                ui.label(if s.running {
                    t("En marche")
                } else {
                    t("Arrêtée")
                });
                if s.running {
                    if ui.button(t("Arrêter")).clicked() {
                        daemon::quit();
                        done = Some(Ok(()));
                    }
                } else if ui.button(t("Démarrer")).clicked() {
                    done = Some(instances::spawn(&[daemon::ARG.as_ref()]).map(drop));
                }
            });
            if ui
                .checkbox(&mut s.autostart, t("Démarrer la veille avec la session"))
                .changed()
            {
                done = Some(if s.autostart {
                    daemon::install(&files.autostart, &daemon::autostart(&exe))
                } else {
                    daemon::remove(&files.autostart)
                });
            }
            if ui
                .checkbox(
                    &mut s.service,
                    t("Répondre à « Ouvrir le dossier » des autres applications"),
                )
                .on_hover_text(t(
                    "Les navigateurs s’en servent pour montrer un téléchargement.",
                ))
                .changed()
            {
                done = Some(if s.service {
                    daemon::install(&files.service, &daemon::service(&exe))
                } else {
                    daemon::remove(&files.service)
                });
            }
            ui.weak(if s.shortcuts {
                t("Raccourci global : le bureau demande la touche au démarrage de la veille.")
            } else {
                "Raccourci global : ce bureau ne le propose pas aux applications. Associez une \
                 touche à la commande « calypso » dans ses propres réglages."
            });
        } else {
            ui.spinner();
        }
        if let Some(r) = done {
            self.error = r.err().map(|e| e.to_string()).unwrap_or_default();
            // La veille met un instant à démarrer ou à s'arrêter.
            std::thread::sleep(Duration::from_millis(250));
            self.rx = look(ui.ctx());
        }
        if !self.error.is_empty() {
            ui.colored_label(widgets::RED, &self.error);
        }
        ui.button(t("Fermer")).clicked()
    }
}
