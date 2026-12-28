//! Raccourcis : plusieurs combinaisons par commande, suites de touches,
//! activation séparée et conflits.
//!
//! Une valeur enregistrée contient des combinaisons séparées par des espaces.
//! Un `!` en tête désactive la combinaison, une virgule sépare les temps d'une
//! suite : `F5 !Ctrl+Insert Ctrl+K,Ctrl+C`.
use super::*;
use commands::{Command, chord, pretty};
use lang::t;
use menus::Pic;
use widgets::Icon;

type Map = BTreeMap<String, String>;
/// Endroit où une combinaison agit. Sans préfixe, elle agit dans la liste et l'arbre.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Spot {
    List,
    Tree,
    Viewer,
}
const SPOTS: [(Spot, &str, &str); 3] = [
    (Spot::List, "liste:", "Liste"),
    (Spot::Tree, "arbre:", "Arborescence"),
    (Spot::Viewer, "vue:", "Visionneuse"),
];
/// Sépare le préfixe d'endroit d'une combinaison.
fn placed(value: &str) -> (Option<(Spot, &'static str)>, &str) {
    for (spot, prefix, name) in SPOTS {
        if let Some(rest) = value.strip_prefix(prefix) {
            return (Some((spot, name)), rest);
        }
    }
    (None, value)
}
/// 2 : prévue pour cet endroit. 1 : générale. 0 : ailleurs.
fn suits(value: &str, spot: Spot) -> u8 {
    match placed(value).0 {
        Some((s, _)) => 2 * u8::from(s == spot),
        None => u8::from(spot != Spot::Viewer),
    }
}
/// Délai entre deux temps d'une suite.
const PAUSE: Duration = Duration::from_millis(1800);

/// Touches qui déplacent dans la liste ou servent à écrire.
const RESERVED: [&str; 14] = [
    "Tab",
    "Ctrl+Tab",
    "Ctrl+Shift+Tab",
    "Space",
    "Escape",
    "ArrowUp",
    "ArrowDown",
    "ArrowLeft",
    "ArrowRight",
    "Home",
    "End",
    "PageUp",
    "PageDown",
    "Insert",
];

/// Valeur d'une commande. Les anciennes préférences la classent par libellé.
fn value<'a>(custom: &'a Map, c: &'a Command) -> &'a str {
    custom
        .get(c.id)
        .or_else(|| custom.get(c.label))
        .map_or(c.key, String::as_str)
}
fn active(value: &str) -> impl Iterator<Item = &str> {
    value.split_whitespace().filter(|k| !k.starts_with('!'))
}
/// Les flèches ont été enregistrées un temps sans leur préfixe.
fn same(saved: &str, typed: &str) -> bool {
    saved == typed || typed.contains("Arrow") && typed.replace("Arrow", "") == saved
}
/// Première combinaison active, celle que montrent les menus.
pub fn first<'a>(custom: &'a Map, c: &'a Command) -> &'a str {
    active(value(custom, c))
        .find(|v| placed(v).0.is_none())
        .unwrap_or_default()
}
/// Raccourcis des scripts : clés de la forme `@Nom`.
fn scripts(custom: &Map) -> impl Iterator<Item = (&str, &str)> {
    custom
        .iter()
        .filter_map(|(k, v)| Some((k.strip_prefix('@')?, v.as_str())))
}
/// Ce qui utilise déjà cette combinaison.
pub fn owner(key: &str, custom: &Map) -> Option<String> {
    commands::list()
        .iter()
        .find(|c| active(value(custom, c)).any(|k| k == key))
        .map(|c| c.label.to_owned())
        .or_else(|| {
            scripts(custom)
                .find(|(_, v)| active(v).any(|k| k == key))
                .map(|(name, _)| format!("Script {name}"))
        })
        .or_else(|| {
            RESERVED
                .contains(&key)
                .then(|| "une touche fixe".to_owned())
        })
}
/// Combinaisons partagées, y compris une suite cachée par son premier temps.
fn conflicts(custom: &Map) -> Vec<(String, Vec<String>)> {
    let mut all: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for c in commands::list() {
        for k in active(value(custom, c)) {
            all.entry(k).or_default().push(c.label.into());
        }
    }
    for (name, v) in scripts(custom) {
        for k in active(v) {
            all.entry(k).or_default().push(format!("Script {name}"));
        }
    }
    let mut out = vec![];
    for (k, names) in &all {
        let mut names = names.clone();
        for (other, more) in &all {
            if other.starts_with(&format!("{k},")) {
                names.extend(more.iter().cloned());
            }
        }
        if names.len() > 1 {
            out.push((k.to_string(), names));
        }
    }
    out
}
fn shown(keys: &str) -> String {
    let (spot, keys) = placed(keys);
    let keys: Vec<_> = keys.split(',').map(pretty).collect();
    let keys = keys.join(" puis ");
    match spot {
        Some((_, name)) => format!("{keys} ({name})"),
        None => keys,
    }
}

impl Calypso {
    /// Action d'une touche. `None` avec une suite entamée : attendre.
    pub fn command_key(&mut self, key: Key, mods: Modifiers, spot: Spot) -> Option<Action> {
        let mut k = chord(key, mods);
        if let Some((start, at)) = self.sequence.take()
            && at.elapsed() < PAUSE
        {
            if key == Key::Escape {
                return None;
            }
            k = format!("{start},{k}");
        }
        let custom = &self.settings.shortcuts;
        // L'endroit précis passe avant le réglage général.
        let find = |rank: u8| {
            let hit = |v: &str| active(v).any(|v| suits(v, spot) == rank && same(placed(v).1, &k));
            commands::list()
                .iter()
                .find(|c| hit(value(custom, c)))
                .map(|c| c.action.clone())
                .or_else(|| {
                    scripts(custom)
                        .find(|(_, v)| hit(v))
                        .map(|(name, _)| Action::Execute(name.into()))
                })
        };
        let found = find(2).or_else(|| find(1)).or_else(|| {
            let bars = (spot != Spot::Viewer).then_some(&self.bars)?;
            bars.by_key(&k)
                .or_else(|| bars.by_key(&k.replace("Arrow", "")))
        });
        if found.is_none() {
            let start = format!("{k},");
            let longer =
                |v: &str| active(v).any(|v| suits(v, spot) > 0 && placed(v).1.starts_with(&start));
            if commands::list().iter().any(|c| longer(value(custom, c)))
                || scripts(custom).any(|(_, v)| longer(v))
            {
                self.notify(format!("{} puis…", shown(&k)));
                self.sequence = Some((k, Instant::now()));
            }
        }
        found
    }
}

/// Ctrl, Maj, Alt et Super arrivent aussi comme des touches ordinaires.
pub fn modifier(key: Key) -> bool {
    use Key::*;
    matches!(
        key,
        ShiftLeft
            | ShiftRight
            | ControlLeft
            | ControlRight
            | AltLeft
            | AltRight
            | SuperLeft
            | SuperRight
    )
}
pub fn pressed(ui: &Ui) -> Option<(Key, Modifiers)> {
    ui.input(|i| {
        i.events.iter().find_map(|e| match e {
            egui::Event::Key {
                key,
                modifiers,
                pressed: true,
                ..
            } if !modifier(*key) => Some((*key, *modifiers)),
            // Le système transforme ces trois combinaisons.
            egui::Event::Copy => Some((Key::C, Modifiers::COMMAND)),
            egui::Event::Cut => Some((Key::X, Modifiers::COMMAND)),
            egui::Event::Paste(_) => Some((Key::V, Modifiers::COMMAND)),
            _ => None,
        })
    })
}

#[derive(Default)]
pub struct Editor {
    search: String,
    /// Recherche par touche : la prochaine frappe devient le filtre.
    by_key: bool,
    /// Combinaison cherchée.
    wanted: String,
    /// Commande qui attend une combinaison, et temps déjà frappés.
    capture: Option<(String, String)>,
    note: String,
}
enum Change {
    Add(String),
    Set(String, String),
    Reset(String),
}
impl Editor {
    pub fn capturing(&self) -> bool {
        self.capture.is_some() || self.by_key
    }
    fn listen(&mut self, ui: &mut Ui, app: &mut Calypso) {
        if !self.capturing() {
            return;
        }
        let Some((key, m)) = pressed(ui) else { return };
        ui.input_mut(|i| i.events.clear());
        let k = chord(key, m);
        if self.by_key {
            self.by_key = false;
            if key != Key::Escape {
                self.wanted = k;
            }
            return;
        }
        let (id, start) = self.capture.take().unwrap();
        if key == Key::Escape {
            return;
        }
        let k = if start.is_empty() {
            k
        } else {
            format!("{start},{k}")
        };
        self.note = match owner(&k, &app.settings.shortcuts) {
            _ if RESERVED.contains(&k.as_str()) => {
                self.note = format!("{} sert déjà à se déplacer dans la liste", shown(&k));
                return;
            }
            Some(name) => format!("{} sert aussi à « {name} »", shown(&k)),
            None => app
                .bars
                .key_owner(&k, &[])
                .map(|n| format!("{} sert aussi au bouton « {n} »", shown(&k)))
                .unwrap_or_default(),
        };
        let old = current(app, &id);
        if !old.split_whitespace().any(|v| v == k) {
            store(app, &id, format!("{old} {k}").trim().to_owned());
        }
    }
    pub fn ui(&mut self, ui: &mut Ui, app: &mut Calypso, height: f32) {
        self.listen(ui, app);
        ui.horizontal(|ui| {
            ui.add(
                TextEdit::singleline(&mut self.search)
                    .hint_text(t("Nom de la commande"))
                    .desired_width(220.),
            );
            let label = if self.by_key {
                "Tapez la combinaison…".to_owned()
            } else if self.wanted.is_empty() {
                "Chercher par touche".to_owned()
            } else {
                shown(&self.wanted)
            };
            if ui.selectable_label(self.by_key, label).clicked() {
                self.by_key = true;
                self.capture = None;
            }
            if !self.wanted.is_empty() && ui.button("×").clicked() {
                self.wanted.clear();
            }
        });
        let clash = conflicts(&app.settings.shortcuts);
        if !clash.is_empty() {
            CollapsingHeader::new(
                RichText::new(format!("{} conflit(s)", clash.len())).color(widgets::RED),
            )
            .id_salt("conflits")
            .show(ui, |ui| {
                for (k, names) in &clash {
                    ui.label(format!("{} · {}", shown(k), names.join(", ")));
                }
            });
        }
        if let Some((_, start)) = &mut self.capture {
            ui.horizontal(|ui| {
                ui.strong(if start.is_empty() {
                    "Tapez la combinaison. Échap renonce.".to_owned()
                } else {
                    format!("{} puis…", shown(start))
                });
            });
        } else if !self.note.is_empty() {
            ui.colored_label(widgets::RED, &self.note);
        } else {
            ui.weak(t(
                "Cliquez sur une combinaison pour la désactiver, la retirer ou la prolonger.",
            ));
        }
        let words = self.search.to_lowercase();
        let mut rows: Vec<(String, String, String, &str)> = commands::list()
            .iter()
            .map(|c| {
                (
                    c.id.to_owned(),
                    c.label.to_owned(),
                    value(&app.settings.shortcuts, c).to_owned(),
                    c.group(),
                )
            })
            .collect();
        for name in app.settings.personal.scripts.keys() {
            let id = format!("@{name}");
            let v = current(app, &id);
            rows.push((id, format!("Script {name}"), v, "Scripts"));
        }
        rows.retain(|(id, label, v, _)| {
            words
                .split_whitespace()
                .all(|w| label.to_lowercase().contains(w) || id.contains(w))
                && (self.wanted.is_empty()
                    || v.split_whitespace()
                        .any(|k| k.trim_start_matches('!') == self.wanted))
        });
        rows.sort_by_key(|r| {
            commands::GROUPS
                .iter()
                .position(|g| *g == r.3)
                .unwrap_or(usize::MAX)
        });
        let mut change = None;
        ScrollArea::vertical()
            .id_salt("raccourcis")
            .max_height(height)
            .min_scrolled_height(height)
            .auto_shrink(false)
            .show_rows(ui, 24., rows.len(), |ui, range| {
                for (id, label, v, group) in &rows[range] {
                    ui.push_id(id, |ui| {
                        ui.horizontal(|ui| {
                            ui.set_height(24.);
                            let (_, spot) = ui.allocate_space(vec2(225., 22.));
                            let c = widgets::Colors::new(ui.visuals().dark_mode);
                            widgets::text(ui, spot, label, c.text, Align::LEFT);
                            ui.interact(spot, ui.scope_id().with("nom"), Sense::hover())
                                .on_hover_text(*group);
                            for (i, k) in v.split_whitespace().enumerate() {
                                self.one(ui, id, v, i, k, &mut change);
                            }
                            if ui.button("+").on_hover_text(t("Ajouter")).clicked() {
                                change = Some(Change::Add(id.clone()));
                            }
                            let own = app.settings.shortcuts.contains_key(id)
                                || app.settings.shortcuts.contains_key(label);
                            if own
                                && ui
                                    .button("↺")
                                    .on_hover_text(t("Raccourcis d’origine"))
                                    .clicked()
                            {
                                change = Some(Change::Reset(id.clone()));
                            }
                        });
                    });
                }
            });
        match change {
            Some(Change::Add(id)) => {
                self.capture = Some((id, String::new()));
                self.note.clear();
            }
            Some(Change::Set(id, v)) => store(app, &id, v),
            Some(Change::Reset(id)) => {
                app.settings.shortcuts.remove(&id);
                if let Some(c) = commands::find(&id) {
                    app.settings.shortcuts.remove(c.label);
                }
                app.dirty = true;
            }
            None => {}
        }
    }
    fn one(
        &mut self,
        ui: &mut Ui,
        id: &str,
        all: &str,
        i: usize,
        k: &str,
        change: &mut Option<Change>,
    ) {
        let off = k.starts_with('!');
        let name = k.trim_start_matches('!');
        let mut text = RichText::new(shown(name));
        if off {
            text = text.strikethrough().weak();
        }
        let replaced = |new: Option<String>| {
            let keys: Vec<String> = all
                .split_whitespace()
                .enumerate()
                .filter_map(|(n, v)| {
                    if n == i {
                        new.clone()
                    } else {
                        Some(v.to_owned())
                    }
                })
                .collect();
            Change::Set(id.to_owned(), keys.join(" "))
        };
        ui.menu_button(text, |ui| {
            let (pic, label) = if off {
                (Icon::Play, "Activer")
            } else {
                (Icon::Pause, "Désactiver")
            };
            if menus::line(ui, &Pic::Drawn(pic), label, |b| b).clicked() {
                *change = Some(replaced(Some(if off {
                    name.to_owned()
                } else {
                    format!("!{name}")
                })));
                ui.close();
            }
            ui.separator();
            let (now, bare) = placed(name);
            let places = SPOTS.map(|(_, prefix, title)| (prefix, title));
            for (prefix, title) in [("", "Liste et arborescence")].into_iter().chain(places) {
                let chosen = now.map_or("Liste et arborescence", |n| n.1) == title;
                if ui.radio(chosen, t(title)).clicked() {
                    let off = if off { "!" } else { "" };
                    *change = Some(replaced(Some(format!("{off}{prefix}{bare}"))));
                    ui.close();
                }
            }
            ui.separator();
            if menus::line(ui, &Pic::command("delete"), t("Retirer"), |b| b).clicked() {
                *change = Some(replaced(None));
                ui.close();
            }
            if menus::line(
                ui,
                &Pic::Drawn(Icon::Plus),
                t("Ajouter une suite qui commence ainsi…"),
                |b| b,
            )
            .clicked()
            {
                self.capture = Some((id.to_owned(), name.to_owned()));
                self.note.clear();
                ui.close();
            }
        });
    }
    /// Fenêtre séparée.
    pub fn window(&mut self, ui: &mut Ui, app: &mut Calypso) -> bool {
        ui.set_width((ui.ctx().content_rect().width() - 60.).clamp(460., 710.));
        ui.heading(t("Commandes et raccourcis"));
        let height = (ui.ctx().content_rect().height() - 235.).clamp(115., 456.);
        self.ui(ui, app, height);
        ui.separator();
        ui.horizontal(|ui| {
            if ui.button(t("Rétablir tous les raccourcis")).clicked() {
                app.settings.shortcuts.clear();
                app.dirty = true;
            }
            if ui.button(t("Personnaliser les barres…")).clicked() {
                app.pending = Some((app.active, Action::EditBars));
                return true;
            }
            ui.button(t("Fermer")).clicked()
        })
        .inner
    }
}
fn current(app: &Calypso, id: &str) -> String {
    let custom = &app.settings.shortcuts;
    match commands::find(id) {
        Some(c) => value(custom, c).to_owned(),
        None => custom.get(id).cloned().unwrap_or_default(),
    }
}
fn store(app: &mut Calypso, id: &str, v: String) {
    if let Some(c) = commands::find(id) {
        app.settings.shortcuts.remove(c.label);
        app.settings.shortcuts.insert(c.id.into(), v);
    } else if v.is_empty() {
        app.settings.shortcuts.remove(id);
    } else {
        app.settings.shortcuts.insert(id.into(), v);
    }
    app.dirty = true;
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn several_keys_disabled_keys_and_old_labels() {
        let copy = commands::find("copy").unwrap();
        let mut custom = Map::from([("Copier".into(), "!F5 Ctrl+K,Ctrl+C F9".into())]);
        assert_eq!(first(&custom, copy), "Ctrl+K,Ctrl+C");
        assert_eq!(owner("F9", &custom).as_deref(), Some("Copier"));
        assert_eq!(owner("F5", &custom), None);
        // Ctrl+K lance déjà le calcul des tailles : la suite serait cachée.
        assert!(conflicts(&custom).iter().any(|(k, _)| k == "Ctrl+K"));
        custom.insert("copy".into(), "F9".into());
        assert_eq!(first(&custom, copy), "F9");
        custom.insert("@Trier".into(), "F9".into());
        let list = conflicts(&custom);
        assert_eq!(
            list,
            [("F9".into(), vec!["Copier".into(), "Script Trier".into()])]
        );
    }
    #[test]
    fn standard_keys_do_not_clash() {
        assert_eq!(conflicts(&Map::new()), []);
        for c in commands::list() {
            for k in active(c.key) {
                assert!(!RESERVED.contains(&k), "{} · {k}", c.label);
            }
        }
    }

    #[test]
    fn a_place_wins_over_the_general_key() {
        assert_eq!(suits("arbre:F5", Spot::Tree), 2);
        assert_eq!(suits("arbre:F5", Spot::List), 0);
        assert_eq!((suits("F5", Spot::List), suits("F5", Spot::Viewer)), (1, 0));
        assert_eq!(placed("vue:Ctrl+K,A").1, "Ctrl+K,A");
        assert_eq!(shown("vue:F5"), "F5 (Visionneuse)");
    }
}
