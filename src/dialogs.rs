use super::*;
use lang::t;
use preferences::Mark;
#[derive(Clone, PartialEq)]
pub enum Output {
    Pack,
    Extract,
    Csv,
    Images,
    Sums,
    Split,
    Sweep,
}
/// Couleurs fixes des onglets.
pub fn tint(i: usize) -> Color32 {
    [
        widgets::BLUE,
        widgets::RED,
        widgets::GOLD,
        widgets::GREEN,
        widgets::BLUE,
        widgets::rgb(0xad7cdd),
    ][i.min(5)]
}
impl Calypso {
    pub fn output_dialog(&mut self, output: Output) {
        use operations::Window;
        let tab = self.panes[self.active].tab();
        let window = match output {
            Output::Pack => bundles::Pack::new(tab)
                .map(|w| Window::Pack(Box::new(w)))
                .map_err(Into::into),
            Output::Extract => bundles::Unpack::new(tab)
                .map(|w| Window::Unpack(Box::new(w)))
                .map_err(Into::into),
            Output::Images => recipe::Window::new(self)
                .map(|w| Window::Convert(Box::new(w)))
                .map_err(Into::into),
            Output::Csv => Ok(Window::Listing(Box::new(tools::Listing::new(self)))),
            Output::Sums => tools::Sums::new(self).map(|w| Window::Sums(Box::new(w))),
            Output::Split => tools::Split::new(self)
                .map(|w| Window::Split(Box::new(w)))
                .map_err(Into::into),
            Output::Sweep => Ok(Window::Sweep(tools::Sweep::new(tab.path.clone()))),
        };
        match window {
            Ok(w) => self.dialog = Some(Dialog::Window(Box::new(w))),
            Err(e) => self.notify(e),
        }
    }
    pub fn confirm_sync(&mut self, ui: &mut Ui) -> bool {
        let Some(plan) = &self.utility.sync else {
            return true;
        };
        ui.heading(t("Synchroniser les dossiers"));
        let rev = plan.rows.iter().filter(|r| r.selected && r.reverse).count();
        ui.label(format!(
            "A   {}\nB   {}",
            plan.from.display(),
            plan.to.display()
        ));
        ui.strong(format!(
            "A → B     {} élément(s)       B → A     {rev} élément(s)",
            plan.count() - rev
        ));
        let changed = plan
            .rows
            .iter()
            .filter(|r| r.selected && r.kind == sync::Kind::Different)
            .count();
        ui.label(format!("{} élément(s) à copier dont {changed} remplacement(s). Les versions antérieures seront conservées avec le suffixe « avant Calypso ».",plan.count()));
        let gone = plan.removals();
        if gone.is_empty() {
            ui.label(t("Aucune suppression."));
        } else {
            ui.colored_label(
                widgets::RED,
                format!("{} élément(s) de B iront à la corbeille :", gone.len()),
            );
            ScrollArea::vertical()
                .id_salt("mirror")
                .max_height(130.)
                .show(ui, |ui| {
                    for r in gone.iter().take(500) {
                        ui.label(format!(
                            "{}{}",
                            r.relative.display(),
                            if r.directory {
                                "/  (tout le dossier)"
                            } else {
                                ""
                            }
                        ));
                    }
                });
        }
        let label = if gone.is_empty() {
            "Synchroniser".to_owned()
        } else {
            format!("Synchroniser et supprimer {}", gone.len())
        };
        let mut close = false;
        ui.horizontal(|ui| {
            if ui.button(label).clicked() {
                if let Some(plan) = self.utility.sync.take() {
                    self.enqueue(Job::Sync(plan));
                    self.show_tool(Tool::Queue);
                }
                close = true;
            }
            if ui.button(t("Annuler")).clicked() {
                close = true;
            }
        });
        close
    }
    pub fn library_dialog(&mut self, ui: &mut Ui, shelf: &mut Shelf) -> bool {
        ui.set_width(550.);
        ui.horizontal(|ui| {
            ui.selectable_value(shelf, Shelf::Layouts, t("Dispositions"));
            ui.selectable_value(shelf, Shelf::Collections, t("Collections"));
            ui.selectable_value(shelf, Shelf::Searches, t("Recherches"));
            ui.selectable_value(shelf, Shelf::Groups, t("Groupes d’onglets"));
            ui.selectable_value(shelf, Shelf::Styles, t("Styles"));
        });
        match shelf {
            Shelf::Searches => return self.searches_shelf(ui),
            Shelf::Groups => return self.groups_shelf(ui),
            Shelf::Styles => return self.styles_shelf(ui),
            _ => {}
        }
        let collections = &(*shelf == Shelf::Collections);
        ui.separator();
        let p = self.active;
        let tab = self.panes[p].tab();
        let mut open = None;
        let mut remove = None;
        let mut add = None;
        let mut subtract = None;
        let mut close = false;
        if *collections {
            ui.label(t("Grouper des références sans déplacer les originaux. Les opérations sur les fichiers s’appliquent aux originaux. « Voyages/Bretagne » range une collection dans une autre."));
        } else {
            ui.label(t(
                "Enregistrer les deux volets, leurs onglets, les tris, l’arbre et l’aperçu.",
            ));
            ui.checkbox(
                &mut self.utility.windows,
                t("Avec les autres fenêtres de Calypso"),
            )
            .on_hover_text(t(
                "La taille est reprise. Sous Wayland, le bureau choisit l’emplacement.",
            ));
        }
        let count = if tab.selection.paths.is_empty() {
            tab.filtered.len()
        } else {
            tab.selection.paths.len()
        };
        let items: Vec<_> = if *collections {
            self.settings
                .collections
                .keys()
                .map(|name| {
                    let count = collection(&self.settings.collections, name).len();
                    (name.clone(), count)
                })
                .collect()
        } else {
            self.settings
                .layouts
                .iter()
                .map(|(name, w)| (name.clone(), w.tabs.iter().map(Vec::len).sum()))
                .collect()
        };
        ui.horizontal(|ui| {
            let field = ui.add(
                TextEdit::singleline(&mut self.utility.input)
                    .hint_text(t("Nom"))
                    .desired_width(270.),
            );
            if self.utility.name_focus {
                widgets::focus_text(&field, &self.utility.input);
                self.utility.name_focus = false;
            }
            let name = self.utility.input.trim().to_owned();
            let valid = !name.is_empty()
                && !items.iter().any(|(n, _)| n == &name)
                && (!*collections || count > 0);
            if ui
                .add_enabled(
                    valid,
                    Button::new(if *collections {
                        format!("Créer avec {count} élément(s)")
                    } else {
                        "Enregistrer la disposition".into()
                    }),
                )
                .clicked()
                || valid && field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))
            {
                add = Some(name);
                self.utility.input.clear();
            }
        });
        ui.separator();
        ScrollArea::vertical().max_height(225.).show(ui, |ui| {
            for (name, count) in items {
                ui.horizontal(|ui| {
                    if ui
                        .add_sized(
                            [215., 22.],
                            Button::new(format!(
                                "{}{}  ({count})",
                                "      ".repeat(name.matches('/').count()),
                                name.rsplit('/').next().unwrap_or(&name)
                            ))
                            .truncate(),
                        )
                        .on_hover_text(t(&name))
                        .clicked()
                    {
                        open = Some(name.clone());
                    }
                    if *collections {
                        if ui
                            .button(t("Ajouter"))
                            .on_hover_text(t(
                                "Ajouter la sélection, ou toute la liste si elle est vide",
                            ))
                            .clicked()
                        {
                            add = Some(name.clone());
                        }
                        if ui
                            .add_enabled(
                                !tab.selection.paths.is_empty(),
                                Button::new(t("Détacher")),
                            )
                            .on_hover_text(t("Retirer les références sélectionnées"))
                            .clicked()
                        {
                            subtract = Some(name.clone());
                        }
                    }
                    if ui
                        .button(t("Supprimer"))
                        .on_hover_text(t("Supprimer uniquement l’enregistrement de Calypso"))
                        .clicked()
                    {
                        remove = Some(name);
                    }
                });
            }
        });
        if let Some(name) = subtract
            && let Some(entries) = self.settings.collections.get_mut(&name)
        {
            entries.retain(|p| !tab.selection.paths.contains(p));
            self.dirty = true;
        }
        if let Some(name) = add {
            if *collections {
                let paths = if tab.selection.paths.is_empty() {
                    tab.filtered
                        .iter()
                        .map(|&i| tab.list.rows[i].path.clone())
                        .collect::<Vec<_>>()
                } else {
                    tab.selection.paths.iter().cloned().collect()
                };
                let items = self.settings.collections.entry(name).or_default();
                items.extend(paths.into_iter().filter(|p| p.to_str().is_some()));
                items.sort();
                items.dedup();
            } else {
                let layout = if self.utility.windows {
                    self.all_windows()
                } else {
                    self.snapshot()
                };
                self.settings.layouts.insert(name, layout);
            }
            self.dirty = true;
        }
        if let Some(name) = remove {
            if *collections {
                self.settings.collections.remove(&name);
            } else {
                self.settings.layouts.remove(&name);
            }
            self.dirty = true;
        }
        if *collections && self.dirty {
            self.update_collections();
            for p in 0..2 {
                if matches!(self.panes[p].tab().scope, Scope::Collection(..)) {
                    self.read_tab(p, true);
                }
            }
        }
        if let Some(name) = open {
            if *collections {
                let items = collection(&self.settings.collections, &name);
                self.action(p, Action::Results(Scope::Collection(name, items)));
            } else if let Some(workspace) = self.settings.layouts.get(&name).cloned() {
                let windows = workspace.windows.clone();
                self.restore(workspace);
                self.refresh_all();
                self.open_windows(&windows);
            }
            close = true;
        }
        ui.separator();
        close || ui.button(t("Fermer")).clicked()
    }
    /// Recherches enregistrées : chacune est relancée à l'ouverture.
    fn searches_shelf(&mut self, ui: &mut Ui) -> bool {
        ui.label(t("Une recherche ouverte d’ici est refaite aussitôt, dans ses dossiers ou dans le dossier actif."));
        let p = self.active;
        let mut open = None;
        let mut gone = None;
        ScrollArea::vertical().max_height(260.).show(ui, |ui| {
            if self.settings.personal.searches.is_empty() {
                ui.weak(t(
                    "Enregistrez une recherche avec « Préréglages », dans le panneau Rechercher.",
                ));
            }
            for (name, q) in &self.settings.personal.searches {
                ui.horizontal(|ui| {
                    let button = Button::new(t(name)).truncate();
                    if ui.add_sized([215., 22.], button).clicked() {
                        open = Some(q.clone());
                    }
                    if ui.button(t("Supprimer")).clicked() {
                        gone = Some(name.clone());
                    }
                    let place = match q.roots.as_slice() {
                        [] => "dossier actif".to_owned(),
                        [one] => one.display().to_string(),
                        many => format!("{} dossiers", many.len()),
                    };
                    ui.weak(place);
                });
            }
        });
        if let Some(name) = gone {
            self.settings.personal.searches.remove(&name);
            self.dirty = true;
        }
        ui.separator();
        if let Some(q) = open {
            self.utility.query = q.clone();
            self.action(p, Action::Results(Scope::Find(q)));
            return true;
        }
        ui.button(t("Fermer")).clicked()
    }
    pub fn mark_dialog(&mut self, ui: &mut Ui, mark: &mut Mark) -> bool {
        ui.heading(t("Étiquettes et notes"));
        let paths = self.panes[self.active].tab().selection.paths.clone();
        ui.label(format!(
            "{} élément(s) · {}",
            paths.len(),
            if self.settings.general.share_tags {
                "écrites aussi sur les fichiers"
            } else {
                "données conservées dans Calypso"
            }
        ));
        ui.horizontal_wrapped(|ui| {
            ui.set_max_width(560.);
            ui.label(t("Étiquette"));
            ui.selectable_value(&mut mark.label, 0, t("Aucune"));
            for (i, l) in self.settings.labels.iter().enumerate() {
                let text = RichText::new(&l.name).color(labels::color(i + 1));
                ui.selectable_value(&mut mark.label, i + 1, text);
            }
        });
        ui.horizontal(|ui| {
            ui.label(t("Évaluation"));
            ui.add(Slider::new(&mut mark.stars, 0..=5).suffix(" / 5"));
        });
        ui.add(
            TextEdit::singleline(&mut mark.tags)
                .hint_text(t("Mots-clés"))
                .desired_width(f32::INFINITY),
        );
        ui.add(
            TextEdit::multiline(&mut mark.note)
                .hint_text(t("Description"))
                .desired_rows(3)
                .desired_width(f32::INFINITY),
        );
        let mut close = false;
        ui.collapsing(t("Gérer les étiquettes"), |ui| labels::manager(ui, self));
        ui.horizontal(|ui| {
            let save = ui.button(t("Appliquer")).clicked();
            let clear = ui.button(t("Effacer")).clicked();
            if save || clear {
                let mut refused = 0;
                for path in &paths {
                    let shown = if clear { Mark::default() } else { mark.clone() };
                    refused += usize::from(labels::share(path, &shown).is_err());
                    if clear || *mark == Mark::default() {
                        self.settings.marks.remove(path);
                    } else if path.to_str().is_some() {
                        self.settings.marks.insert(path.clone(), mark.clone());
                    }
                }
                if refused > 0 {
                    self.notify(format!(
                        "{refused} fichier(s) refusent les attributs étendus"
                    ));
                }
                self.dirty = true;
                close = true;
            }
            if ui.button(t("Annuler")).clicked() {
                close = true;
            }
        });
        close
    }
}
