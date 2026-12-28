//! Page « Scripts » : gestionnaire et éditeur coloré, avec complétion.
use super::*;
use eframe::egui::text::LayoutJob;
use lang::t;

#[derive(Default)]
pub struct Studio {
    /// Nom enregistré du script ouvert.
    open: Option<String>,
    name: String,
    body: String,
    rights: coded::Rights,
    message: String,
    painted: Option<(String, bool, LayoutJob)>,
    cursor: Option<usize>,
}
/// Propositions pour le mot en cours : texte à insérer, aide, lettres à remplacer.
fn complete(body: &str, cursor: usize) -> (usize, Vec<(String, String)>) {
    let before: String = body.chars().take(cursor).collect();
    let line = before.rsplit('\n').next().unwrap_or_default();
    if coded::is_coded(body) {
        let start = line.rfind(|c: char| !c.is_alphanumeric() && c != '_');
        let word = &line[start.map_or(0, |i| i + line[i..].chars().next().unwrap().len_utf8())..];
        if word.chars().count() < 2 {
            return (0, vec![]);
        }
        let hits = coded::API
            .iter()
            .filter(|(t, _)| t.trim_start_matches("fn ").starts_with(word) || t.starts_with(word));
        let list = hits.map(|(t, about)| ((*t).to_owned(), (*about).to_owned()));
        return (word.chars().count(), list.take(6).collect());
    }
    let line = line.trim_start();
    let word = line.strip_prefix("commande ").unwrap_or(line);
    if word.chars().count() < 2 {
        return (0, vec![]);
    }
    // Après une commande complète : ses arguments.
    let known = commands::list()
        .iter()
        .find(|c| word.starts_with(&format!("{} ", c.label)));
    if let Some(c) = known {
        let last = word.rsplit(' ').next().unwrap_or_default();
        let list = script::arguments(c.id).iter();
        let list = list.filter(|(k, _)| k.starts_with(last));
        let list = list.map(|(k, about)| (format!("{k}="), (*about).to_owned()));
        return (last.chars().count(), list.collect());
    }
    let wanted = clause::plain(word);
    let list = commands::list()
        .iter()
        .filter(|c| clause::plain(c.label).starts_with(&wanted));
    let list = list.map(|c| (c.label.to_owned(), commands::pretty(c.key)));
    (word.chars().count(), list.take(6).collect())
}
fn check(body: &str) -> Result<(), String> {
    if coded::is_coded(body) {
        coded::Code::new(body, Default::default(), Default::default()).map(drop)
    } else {
        custom::check(body)
    }
}
impl Studio {
    fn load(&mut self, app: &Calypso, name: &str) {
        self.body = app
            .settings
            .personal
            .scripts
            .get(name)
            .cloned()
            .unwrap_or_default();
        self.rights = app.rights(name, &self.body);
        self.name = name.into();
        self.open = Some(name.into());
        self.message.clear();
    }
    fn save(&mut self, app: &mut Calypso) -> bool {
        let name = self.name.trim().to_owned();
        if let Err(e) = check(&self.body) {
            self.message = e;
            return false;
        }
        let personal = &mut app.settings.personal;
        personal.scripts.insert(name.clone(), self.body.clone());
        let grant = coded::Grant {
            sum: coded::sum(&self.body),
            rights: self.rights,
        };
        if self.rights == Default::default() {
            personal.grants.remove(&name);
        } else {
            personal.grants.insert(name.clone(), grant);
        }
        coded::set_columns(personal);
        app.details.forget();
        app.dirty = true;
        self.open = Some(name.clone());
        self.name = name;
        self.message = "Enregistré".into();
        true
    }
    /// Vrai pour fermer la fenêtre et laisser le script agir.
    pub fn ui(&mut self, ui: &mut Ui, app: &mut Calypso) -> bool {
        let mut close = false;
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(170.);
                self.manager(ui, app);
            });
            ui.add_space(8.);
            ui.vertical(|ui| {
                close = self.editor(ui, app);
            });
        });
        close
    }
    fn manager(&mut self, ui: &mut Ui, app: &mut Calypso) {
        let mut pick = None;
        ScrollArea::vertical()
            .id_salt("scripts")
            .max_height(210.)
            .show(ui, |ui| {
                ui.set_min_width(160.);
                for (name, body) in &app.settings.personal.scripts {
                    let label = if coded::is_coded(body) {
                        format!("{name}  (Rhai)")
                    } else {
                        name.clone()
                    };
                    let hint = script::meta(body).description;
                    let r = ui.selectable_label(self.open.as_ref() == Some(name), label);
                    let r = if hint.is_empty() {
                        r
                    } else {
                        r.on_hover_text(hint)
                    };
                    if r.clicked() {
                        pick = Some(name.clone());
                    }
                }
            });
        if let Some(name) = pick {
            self.load(app, &name);
        }
        ui.menu_button(t("Nouveau"), |ui| {
            let mut start = None;
            if ui.button(t("Suite de commandes")).clicked() {
                start = Some("filtre *.jpg\ncommande Tout sélectionner\n");
            }
            if ui.button(t("Programme Rhai")).clicked() {
                start = Some(coded::EXAMPLE);
            }
            if let Some(text) = start {
                *self = Self {
                    body: text.into(),
                    ..Default::default()
                };
                ui.close();
            }
        });
        if ui
            .add_enabled(self.open.is_some(), Button::new(t("Supprimer")))
            .clicked()
            && let Some(name) = self.open.take()
        {
            let personal = &mut app.settings.personal;
            personal.scripts.remove(&name);
            personal.grants.remove(&name);
            coded::set_columns(personal);
            app.bars.forget_script(&name);
            app.dirty = true;
            *self = Self::default();
        }
        let tab = app.panes[app.active].tab();
        let named = !self.name.trim().is_empty() && valid_name(self.name.trim());
        if ui
            .add_enabled(named, Button::new(t("Exporter ici")))
            .on_hover_text(t("Écrit le script dans le dossier ouvert"))
            .clicked()
        {
            let to = tab.path.join(format!("{}.calypso", self.name.trim()));
            app.enqueue(Job::Write(to, self.body.clone().into_bytes()));
        }
        let tab = app.panes[app.active].tab();
        let file = tab.first().map(|e| e.path.clone());
        let file = file.filter(|p| p.extension().is_some_and(|e| e == "calypso"));
        if ui
            .add_enabled(file.is_some(), Button::new(t("Importer la sélection")))
            .on_disabled_hover_text(t("Sélectionnez un fichier .calypso"))
            .clicked()
            && let Some(path) = file
        {
            // Aucun droit repris : l'utilisateur lit, puis accorde.
            match std::fs::read(&path)
                .map(|b| String::from_utf8_lossy(&b[..b.len().min(256 * 1024)]).into_owned())
            {
                Ok(body) => {
                    *self = Self {
                        name: path
                            .file_stem()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into(),
                        body,
                        message: "Relisez ce script avant de l’enregistrer".into(),
                        ..Default::default()
                    }
                }
                Err(e) => self.message = e.to_string(),
            }
        }
    }
    fn editor(&mut self, ui: &mut Ui, app: &mut Calypso) -> bool {
        ui.horizontal(|ui| {
            ui.label(t("Nom"));
            ui.add(TextEdit::singleline(&mut self.name).desired_width(210.));
            let coded = coded::is_coded(&self.body);
            ui.weak(if coded {
                t("Rhai")
            } else {
                t("Suite de commandes")
            });
        });
        let coded = coded::is_coded(&self.body);
        let before = self.body.clone();
        let painted = &mut self.painted;
        let mut layouter = |ui: &Ui, text: &dyn egui::TextBuffer, _wrap: f32| {
            let (text, dark) = (text.as_str(), ui.visuals().dark_mode);
            if !painted.as_ref().is_some_and(|p| p.0 == text && p.1 == dark) {
                let kind = if coded { "x.rs" } else { "x.sh" };
                *painted = Some((
                    text.to_owned(),
                    dark,
                    reader::highlight(ui, text, Path::new(kind)),
                ));
            }
            ui.fonts_mut(|f| f.layout_job(painted.as_ref().unwrap().2.clone()))
        };
        let shown = ScrollArea::both()
            .id_salt("éditeur")
            .max_height(230.)
            .show(ui, |ui| {
                TextEdit::multiline(&mut self.body)
                    .code_editor()
                    .desired_rows(12)
                    .desired_width(520.)
                    .layouter(&mut layouter)
                    .show(ui)
            });
        let shown = shown.inner;
        if let Some(range) = shown.cursor_range {
            self.cursor = Some(range.primary.index.into());
        }
        if self.body != before {
            // Un texte modifié perd ses droits.
            self.rights = Default::default();
            self.message.clear();
        }
        let at = self.cursor.unwrap_or(0).min(self.body.chars().count());
        let (typed, list) = complete(&self.body, at);
        ui.horizontal_wrapped(|ui| {
            ui.set_min_height(22.);
            ui.set_max_width(520.);
            let accept = ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Space));
            for (n, (text, about)) in list.into_iter().enumerate() {
                let title = text.lines().next().unwrap_or_default().to_owned();
                let b = ui.small_button(title).on_hover_text(if n == 0 {
                    format!("{about}\nCtrl+Espace")
                } else {
                    about
                });
                if b.clicked() || accept && n == 0 {
                    let byte = |n: usize| {
                        self.body
                            .char_indices()
                            .nth(n)
                            .map_or(self.body.len(), |(i, _)| i)
                    };
                    let (from, to) = (byte(at - typed), byte(at));
                    self.body.replace_range(from..to, &text);
                    let end = at - typed + text.chars().count();
                    self.cursor = Some(end);
                    self.rights = Default::default();
                    let mut state = shown.state.clone();
                    let cursor = egui::text::CCursor::new(end);
                    state
                        .cursor
                        .set_char_range(Some(egui::text::CCursorRange::one(cursor)));
                    state.store(ui.ctx(), shown.response.id);
                    shown.response.request_focus();
                    break;
                }
            }
        });
        if coded {
            ui.horizontal(|ui| {
                ui.label(t("Droits accordés"));
                ui.checkbox(&mut self.rights.read, t("Lire des fichiers"));
                ui.checkbox(&mut self.rights.act, t("Agir (lancer des commandes)"))
                    .on_hover_text(t("Les commandes gardent leurs confirmations. « exec » lance un programme avec vos droits."));
            });
            ui.horizontal(|ui| {
                ui.label(t("Remplit la colonne"));
                let personal = &mut app.settings.personal;
                let mut changed = false;
                for (i, column) in personal.columns.iter_mut().enumerate() {
                    let name = self.open.clone().unwrap_or_default();
                    let mut on = !name.is_empty() && *column == name;
                    let label = coded::column_title(i);
                    if ui
                        .add_enabled(!name.is_empty(), egui::Checkbox::new(&mut on, t(label)))
                        .on_hover_text(t("Demande une fonction colonne(f). La colonne s’ajoute par un clic droit sur les titres."))
                        .changed()
                    {
                        *column = if on { name } else { String::new() };
                        changed = true;
                    }
                }
                if changed {
                    coded::set_columns(personal);
                    app.details.forget();
                    app.dirty = true;
                }
            });
        } else {
            ui.weak(t(
                "Les commandes externes utilisent vos droits. Voir docs/scripts.md.",
            ));
        }
        let mut close = false;
        ui.horizontal(|ui| {
            let named = !self.name.trim().is_empty();
            if ui
                .add_enabled(named, Button::new(t("Enregistrer")))
                .clicked()
            {
                self.save(app);
            }
            if ui.button(t("Vérifier")).clicked() {
                self.message = check(&self.body).err().unwrap_or("Aucune erreur".into());
            }
            if ui
                .add_enabled(named, Button::new(t("Enregistrer et exécuter")))
                .clicked()
                && self.save(app)
            {
                app.pending = Some((app.active, Action::Execute(self.name.clone())));
                close = true;
            }
        });
        if !self.message.is_empty() {
            ui.label(&self.message);
        }
        close
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn words_are_completed() {
        let find = |t: &str| {
            let (n, list) = complete(t, t.chars().count());
            (n, list.into_iter().map(|l| l.0).collect::<Vec<_>>())
        };
        assert_eq!(find("//!\nlet été = fich"), (4, vec!["fichiers()".into()]));
        assert_eq!(find("//!\nf").0, 0);
        assert!(
            find("commande tout sel")
                .1
                .contains(&"Tout sélectionner".into())
        );
        let copy = commands::find("copy").unwrap().label;
        assert_eq!(find(&format!("{copy} SI")), (2, vec!["SI_CONFLIT=".into()]));
        assert!(check(coded::EXAMPLE).is_ok() && check("//!\nlet = ").is_err());
    }
}
