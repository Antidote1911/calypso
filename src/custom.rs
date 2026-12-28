use super::*;
use bars::{Item, Kind};
use lang::t;
use serde::{Deserialize, Serialize};

#[derive(Default, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Personal {
    /// Trois réglages de la version 0.3, repris par `bars`.
    #[serde(skip_serializing)]
    pub menus: BTreeMap<String, Vec<String>>,
    pub scripts: BTreeMap<String, String>,
    /// Conserver aussi les suppressions après le premier lancement.
    pub actions_installed: bool,
    /// Droits accordés aux scripts en Rhai.
    pub grants: BTreeMap<String, coded::Grant>,
    /// Scripts des trois colonnes libres.
    pub columns: [String; 3],
    /// Scripts lancés par un événement, si `events_on` le permet.
    pub events: BTreeMap<String, String>,
    pub events_on: bool,
    pub profiles: BTreeMap<String, BTreeMap<String, String>>,
    pub searches: BTreeMap<String, search::Query>,
    pub renames: BTreeMap<String, serde_json::Value>,
    #[serde(deserialize_with = "sync::presets")]
    pub syncs: BTreeMap<String, sync::Options>,
    #[serde(skip_serializing)]
    pub floating: bool,
    #[serde(skip_serializing)]
    pub buttons: Option<Vec<String>>,
}
#[derive(Default)]
pub struct State {
    pub search_name: String,
    pub sync_name: String,
    pub rename_name: String,
}
#[derive(Default)]
pub struct Editor {
    tab: usize,
    spot: Vec<usize>,
    studio: studio::Studio,
    profile: String,
}
/// Liste modifiable d'une barre ou d'un menu.
fn rows(
    ui: &mut Ui,
    values: &mut Vec<Item>,
    scripts: &BTreeMap<String, String>,
    bar: bool,
) -> bool {
    let mut dirty = false;
    ComboBox::from_id_salt("add")
        .width(260.)
        .height(320.)
        .selected_text(t("Ajouter…"))
        .show_ui(ui, |ui| {
            let mut add = None;
            if ui.button(t("Séparateur")).clicked() {
                add = Some(Item::separator());
            }
            if bar && ui.button(t("Espace extensible")).clicked() {
                add = Some(Item::space());
            }
            for key in scripts.keys() {
                if ui.button(format!("Script · {key}")).clicked() {
                    add = Some(Item::script(key));
                }
            }
            ui.separator();
            for c in commands::list() {
                if ui.button(t(c.label)).clicked() {
                    add = Some(if bar {
                        Item::tool(c.id)
                    } else {
                        Item::command(c.id)
                    });
                }
            }
            if let Some(item) = add {
                values.push(item);
                dirty = true;
                ui.close();
            }
        });
    ScrollArea::vertical()
        .max_height((ui.ctx().content_rect().height() - 352.).clamp(115., 320.))
        .min_scrolled_height((ui.ctx().content_rect().height() - 352.).clamp(115., 320.))
        .show(ui, |ui| {
            let mut remove = None;
            for i in 0..values.len() {
                ui.horizontal(|ui| {
                    if ui.add_enabled(i > 0, Button::new("↑")).clicked() {
                        values.swap(i, i - 1);
                        dirty = true;
                    }
                    if ui
                        .add_enabled(i + 1 < values.len(), Button::new("↓"))
                        .clicked()
                    {
                        values.swap(i, i + 1);
                        dirty = true;
                    }
                    if ui.button(t("Retirer")).clicked() {
                        remove = Some(i);
                    }
                    let title = values[i].title();
                    if values[i].kind == Kind::Separator || values[i].kind == Kind::Space {
                        ui.weak(title);
                    } else {
                        ui.label(title);
                    }
                });
            }
            if let Some(i) = remove {
                values.remove(i);
                dirty = true;
            }
        });
    dirty
}
pub fn preset<T: Clone>(
    ui: &mut Ui,
    id: &str,
    label: &mut String,
    items: &mut BTreeMap<String, T>,
    value: &mut T,
    dirty: &mut bool,
) -> bool {
    let mut loaded = false;
    ui.push_id(id, |ui| {
        ui.menu_button(t("Préréglages"), |ui| {
            ui.set_min_width(245.);
            ui.horizontal(|ui| {
                ui.add(
                    TextEdit::singleline(label)
                        .desired_width(150.)
                        .hint_text(t("Nom du préréglage")),
                );
                if ui
                    .add_enabled(!label.trim().is_empty(), Button::new(t("Enregistrer")))
                    .clicked()
                {
                    items.insert(label.trim().into(), value.clone());
                    *dirty = true;
                    ui.close();
                }
            });
            let mut del = None;
            ScrollArea::vertical().max_height(240.).show(ui, |ui| {
                for (key, v) in items.iter() {
                    ui.horizontal(|ui| {
                        if ui.small_button("×").on_hover_text(t("Supprimer")).clicked() {
                            del = Some(key.clone());
                        }
                        if ui.button(key).clicked() {
                            *value = v.clone();
                            label.clone_from(key);
                            loaded = true;
                            ui.close();
                        }
                    });
                }
            });
            if let Some(k) = del {
                items.remove(&k);
                *dirty = true;
            }
        });
    });
    loaded
}
impl Editor {
    pub fn ui(&mut self, ui: &mut Ui, app: &mut Calypso) -> bool {
        ui.set_width(720.);
        ui.heading(t("Personnaliser Calypso"));
        ui.horizontal(|ui| {
            for (i, label) in [
                "Scripts",
                "Barres et menus",
                "Profils de raccourcis",
                "Événements",
            ]
            .into_iter()
            .enumerate()
            {
                ui.selectable_value(&mut self.tab, i, t(label));
            }
        });
        ui.separator();
        if self.tab == 0 {
            return self.studio.ui(ui, app) || ui.button(t("Fermer")).clicked();
        }
        let data = &mut app.settings.personal;
        match self.tab {
            1 => {
                let setup = &mut app.bars;
                let spots = setup.spots();
                // La liste choisie peut avoir disparu avec son menu.
                if !spots.iter().any(|(_, s)| *s == self.spot) {
                    self.spot = vec![0];
                }
                let title = |spot: &[usize]| {
                    spots
                        .iter()
                        .find(|(_, s)| s == spot)
                        .map_or("", |(name, _)| name)
                };
                ui.horizontal(|ui| {
                    ComboBox::from_id_salt("menu-choice")
                        .width(300.)
                        .height(360.)
                        .selected_text(title(&self.spot))
                        .show_ui(ui, |ui| {
                            for (name, spot) in &spots {
                                ui.selectable_value(&mut self.spot, spot.clone(), t(name));
                            }
                        });
                    if let [i] = self.spot[..]
                        && let Some(bar) = setup.bars.get_mut(i)
                    {
                        app.dirty |= ui
                            .checkbox(&mut bar.visible, t("Afficher cette barre"))
                            .changed();
                    }
                });
                let bar = self.spot.len() == 1 && self.spot[0] < setup.bars.len();
                if let Some(items) = setup.items_mut(&self.spot) {
                    app.dirty |= rows(ui, items, &data.scripts, bar);
                }
                if ui.button(t("Rétablir cette liste")).clicked() {
                    app.dirty |= setup.reset(&self.spot);
                }
            }
            3 => {
                app.dirty |= ui
                    .checkbox(&mut data.events_on, t("Autoriser les scripts automatiques"))
                    .changed();
                ui.weak(t("Un script automatique agit sans que vous l’ayez lancé. Il ne part pas si un autre est en cours."));
                Grid::new("événements").show(ui, |ui| {
                    for (id, label) in script::EVENTS {
                        ui.label(t(label));
                        let value = data.events.entry(id.into()).or_default();
                        ComboBox::from_id_salt(id)
                            .selected_text(if value.is_empty() {
                                t("Aucun")
                            } else {
                                value.as_str()
                            })
                            .show_ui(ui, |ui| {
                                for name in
                                    std::iter::once(&String::new()).chain(data.scripts.keys())
                                {
                                    let label = if name.is_empty() {
                                        "Aucun"
                                    } else {
                                        name.as_str()
                                    };
                                    app.dirty |= ui
                                        .selectable_value(value, name.clone(), t(label))
                                        .changed();
                                }
                            });
                        ui.end_row();
                    }
                });
                data.events.retain(|_, v| !v.is_empty());
            }
            _ => {
                ui.label(t(
                    "Chaque profil conserve l’ensemble des raccourcis personnalisés.",
                ));
                ui.horizontal(|ui| {
                    ui.add(TextEdit::singleline(&mut self.profile).hint_text(t("Nouveau profil")));
                    if ui
                        .add_enabled(
                            !self.profile.trim().is_empty(),
                            Button::new(t("Enregistrer les raccourcis actuels")),
                        )
                        .clicked()
                    {
                        data.profiles
                            .insert(self.profile.trim().into(), app.settings.shortcuts.clone());
                        app.dirty = true;
                    }
                });
                let mut del = None;
                for (label, keys) in &data.profiles {
                    ui.horizontal(|ui| {
                        if ui.button(t("Appliquer")).clicked() {
                            app.settings.shortcuts = keys.clone();
                            app.dirty = true;
                            self.profile = label.clone();
                        }
                        if ui.button(t("Supprimer")).clicked() {
                            del = Some(label.clone());
                        }
                        ui.label(t(label));
                        if &app.settings.shortcuts == keys {
                            ui.weak(t("Actif"));
                        }
                    });
                }
                if let Some(k) = del {
                    data.profiles.remove(&k);
                    app.dirty = true;
                }
                if ui.button(t("Modifier les raccourcis…")).clicked() {
                    app.pending = Some((app.active, Action::Customize));
                    return true;
                }
            }
        }
        ui.separator();
        ui.button(t("Fermer")).clicked()
    }
}
/// Vérifie une suite d'instructions sans l'exécuter.
pub fn check(body: &str) -> Result<(), String> {
    script::parse(body).map(|_| ())
}
