use super::*;
use jobs::Job;
use lang::t;
use search::{Cancel, Query, Scope};
use widgets::{Colors, Icon, button, child, fill, rect};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Find,
    Duplicates,
    Sync,
    Queue,
    Metadata,
}
impl Tool {
    pub fn label(self) -> &'static str {
        match self {
            Self::Find => "Rechercher",
            Self::Duplicates => "Doublons",
            Self::Sync => "Synchroniser",
            Self::Queue => "Transferts et journal",
            Self::Metadata => "Métadonnées",
        }
    }
}
pub struct Utility {
    pub tool: Option<Tool>,
    pub height: f32,
    pub query: Query,
    pub sync: Option<sync::Plan>,
    pub sync_id: u64,
    pub sync_stop: Option<Cancel>,
    pub sizes: Option<Cancel>,
    pub focus: bool,
    pub folded: bool,
    pub options: sync::Options,
    /// Dossier dont on garde les fichiers lors du tri des doublons.
    pub favoured: Option<PathBuf>,
    pub input: String,
    pub name_focus: bool,
    pub windows: bool,
    /// Les volets portent les signes de la comparaison.
    pub signed: bool,
}
impl Default for Utility {
    fn default() -> Self {
        Self {
            tool: None,
            height: 250.,
            query: Query::default(),
            sync: None,
            sync_id: 0,
            sync_stop: None,
            sizes: None,
            focus: false,
            folded: false,
            options: sync::Options::default(),
            favoured: None,
            input: String::new(),
            name_focus: false,
            windows: false,
            signed: false,
        }
    }
}
impl Calypso {
    pub fn show_tool(&mut self, tool: Tool) {
        self.utility.focus = matches!(tool, Tool::Find | Tool::Duplicates);
        self.utility.folded = false;
        self.utility.tool = Some(tool);
    }
    pub fn enqueue(&mut self, job: Job) {
        if self.settings.general.show_queue && journal::request(&job).is_some() {
            self.show_tool(Tool::Queue);
        }
        self.queue.waiting.push_back(job);
        self.start_next();
        self.save_journal();
    }
    pub fn tools_panel(&mut self, ui: &mut Ui, r: Rect, c: Colors) {
        let head = rect(r.left(), r.top(), r.width(), 29.);
        fill(ui, head, c.bar);
        fill(
            ui,
            rect(r.left(), head.bottom(), r.width(), r.height() - 29.),
            c.face,
        );
        let mut bar = widgets::Bar::new(ui, head, c);
        for (icon, tool) in [
            (Icon::Find, Tool::Find),
            (Icon::Copy, Tool::Duplicates),
            (Icon::Compare, Tool::Sync),
            (Icon::Stack, Tool::Queue),
            (Icon::Info, Tool::Metadata),
        ] {
            if bar
                .item(
                    ui,
                    icon,
                    tool.label(),
                    tool.label(),
                    self.utility.tool == Some(tool),
                )
                .clicked()
            {
                self.show_tool(tool);
            }
        }
        if button(
            ui,
            rect(r.right() - 54., r.top() + 2., 24., 24.),
            "fold-tools",
            Icon::Menu,
            "",
            false,
        )
        .on_hover_text(t("Réduire ou agrandir"))
        .clicked()
        {
            self.utility.folded = !self.utility.folded;
        }
        if button(
            ui,
            rect(r.right() - 27., r.top() + 2., 24., 24.),
            "close-tools",
            Icon::Close,
            "",
            false,
        )
        .clicked()
        {
            self.utility.tool = None;
        }
        if self.utility.folded {
            return;
        }
        let mut area = child(
            ui,
            rect(
                r.left() + 9.,
                head.bottom() + 6.,
                r.width() - 18.,
                r.height() - 39.,
            ),
            "tools-body",
        );
        area.spacing_mut().item_spacing = vec2(8., 5.);
        match self.utility.tool {
            Some(Tool::Find | Tool::Duplicates) => {
                ScrollArea::vertical()
                    .id_salt("search-options")
                    .show(&mut area, |ui| self.find_panel(ui));
            }
            Some(Tool::Sync) => self.sync_panel(&mut area),
            Some(Tool::Queue) => {
                ScrollArea::vertical()
                    .id_salt("transfer-panel")
                    .show(&mut area, |ui| self.queue_panel(ui));
            }
            Some(Tool::Metadata) => self.meta_panel(&mut area),
            None => (),
        }
    }
    fn find_panel(&mut self, ui: &mut Ui) {
        let dup = self.utility.tool == Some(Tool::Duplicates);
        let p = self.active;
        let other = self.panes[1 - p].tab().path.clone();
        let tab = self.panes[p].tab();
        let q = &mut self.utility.query;
        let mut run = false;
        let mut stop = false;
        let mut extras = false;
        let mut save = false;
        ui.horizontal(|ui| {
            ui.strong(t("Dans"));
            let short = tab.path.strip_prefix(&self.home).map_or_else(
                |_| tab.path.display().to_string(),
                |p| format!("~/{}", p.display()),
            );
            ui.add_sized(
                [(ui.available_width() - 419.).max(60.), 22.],
                Label::new(short).truncate(),
            )
            .on_hover_text(tab.path.display().to_string());
            if tab.busy && tab.scope != Scope::Folder {
                stop = ui.button(t("Arrêter l’analyse")).clicked();
            } else {
                run = ui
                    .button(if dup {
                        t("Chercher les doublons")
                    } else {
                        t("Rechercher")
                    })
                    .clicked();
            }
            custom::preset(
                ui,
                "search-preset",
                &mut self.custom.search_name,
                &mut self.settings.personal.searches,
                q,
                &mut self.dirty,
            );
            if ui.button(t("Réinitialiser")).clicked() {
                *q = Query::default();
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(t("Nom"));
            let field = ui.add(
                TextEdit::singleline(&mut q.pattern)
                    .desired_width(220.)
                    .hint_text(t("*.jpg;*.png  ou  vacances")),
            );
            if self.utility.focus {
                widgets::focus_text(&field, &q.pattern);
                self.utility.focus = false;
            }
            run |= field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            if !dup {
                ui.label(t("Contenu"));
                let field = ui.add(
                    TextEdit::singleline(&mut q.text)
                        .desired_width(220.)
                        .hint_text(t("Texte à retrouver")),
                );
                run |= field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                ui.checkbox(&mut q.folders, t("Dossiers"));
            } else {
                let now = search::TWINS.iter().find(|t| t.0 == q.twins);
                ComboBox::from_id_salt("twins")
                    .width(190.)
                    .selected_text(now.map_or("", |t| t.1))
                    .show_ui(ui, |ui| {
                        for (t, label) in search::TWINS {
                            ui.selectable_value(&mut q.twins, t, label);
                        }
                    });
            }
            ui.checkbox(&mut q.case, t("Respecter la casse"));
            ui.checkbox(&mut q.recursive, t("Sous-dossiers"));
            ui.checkbox(&mut q.hidden, t("Cachés"));
            ui.checkbox(&mut q.accents, t("Ignorer les accents"));
            ui.checkbox(&mut q.regex, t("Expression régulière"));
            if !dup {
                ui.add_enabled(
                    !q.text.is_empty(),
                    Checkbox::new(&mut q.text_regex, t("Expression pour le contenu")),
                );
                if let Some(tool) = search::indexer() {
                    ui.checkbox(&mut q.indexed, t("Utiliser l’index"))
                        .on_hover_text(format!(
                            "Réponse immédiate de {tool}. Les fichiers créés depuis sa dernière mise à jour manquent."
                        ));
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(t("Exclure"));
            ui.add(
                TextEdit::singleline(&mut q.exclude)
                    .desired_width(170.)
                    .hint_text(t("node_modules;*.tmp")),
            );
            ui.label(t("Modifié du"));
            for text in [&mut q.from, &mut q.to] {
                let bad = !text.trim().is_empty() && clause::day(text).is_none();
                let mut field = TextEdit::singleline(text)
                    .desired_width(80.)
                    .hint_text("31/12/2024");
                if bad {
                    field = field.text_color(widgets::RED);
                }
                ui.add(field);
            }
            ui.weak(t("(première et dernière date)"));
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(t("Dossiers"));
            let mut gone = None;
            for (i, root) in q.roots.iter().enumerate() {
                if ui
                    .button(format!("{}  ×", name(root)))
                    .on_hover_text(format!("{}\nCliquer pour retirer", root.display()))
                    .clicked()
                {
                    gone = Some(i);
                }
            }
            if let Some(i) = gone {
                q.roots.remove(i);
            }
            if q.roots.is_empty() {
                ui.weak(t("dossier ouvert"));
            }
            for (label, path) in [("+ Ce dossier", &tab.path), ("+ Autre volet", &other)] {
                if !q.roots.contains(path) && ui.button(t(label)).clicked() {
                    q.roots.push(path.clone());
                }
            }
            let picked = tab.selection.paths.iter().filter(|p| p.is_dir());
            if ui
                .button(t("+ Sélection"))
                .on_hover_text(t("Ajouter les dossiers sélectionnés"))
                .clicked()
            {
                let new: Vec<_> = picked.filter(|p| !q.roots.contains(p)).cloned().collect();
                q.roots.extend(new);
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(t("Taille de"));
            ui.add(DragValue::new(&mut q.min_kb).suffix(" Kio"));
            ui.label("à");
            ui.add(DragValue::new(&mut q.max_kb).suffix(" Kio"));
            ui.separator();
            ui.label(t("Modifié depuis"));
            ui.add(DragValue::new(&mut q.days).suffix(" jours"));
            ui.weak(t("0 désactive la limite"));
        });
        let count = q.filter.rules.len();
        egui::CollapsingHeader::new(if count == 0 {
            "Filtre composé".to_owned()
        } else {
            format!("Filtre composé · {count} clause(s)")
        })
        .id_salt("clauses")
        .show(ui, |ui| q.filter.ui(ui, "find"));
        ui.separator();
        ui.horizontal_wrapped(|ui|{
            match tab.scope{
                Scope::Find(_)|Scope::Duplicates(_)=>{
                    ui.strong(format!("{} résultat(s) · {} ignoré(s)",tab.filtered.len(),tab.list.skipped));
                    if matches!(tab.scope,Scope::Duplicates(_)){
                        extras=ui.button(t("Sélectionner sauf un par groupe")).clicked();
                        ui.label(t("en gardant ceux de"));
                        let mut parents:BTreeSet<&Path>=tab.filtered.iter().take(5000).filter_map(|&i|tab.list.rows[i].path.parent()).collect();
                        parents.insert(&tab.path);
                        ComboBox::from_id_salt("favoured").width(180.)
                            .selected_text(self.utility.favoured.as_deref().map_or("n’importe où".into(),name))
                            .show_ui(ui,|ui|{
                                ui.selectable_value(&mut self.utility.favoured,None,t("n’importe où"));
                                for d in parents.into_iter().take(200){
                                    ui.selectable_value(&mut self.utility.favoured,Some(d.to_owned()),d.display().to_string());
                                }
                            });
                    }
                    save=ui.button(t("Enregistrer en collection…")).clicked();
                    if ui.button(t("Voir dans le dossier")).clicked(){self.pending=Some((p,Action::Reveal));}
                }
                _=>{ui.weak(if dup{t("Les fichiers de même taille sont comparés par contenu. Les liens physiques sont comptés une seule fois.")}else{t("Les résultats s’ouvrent dans un onglet. Le filtre du haut permet d’affiner la liste.")});}
            }
        });
        if run {
            let query = q.clone();
            self.action(
                p,
                Action::Results(if dup {
                    Scope::Duplicates(query)
                } else {
                    Scope::Find(query)
                }),
            );
        } else if stop {
            self.panes[p].tab_mut().cancel = Cancel::default();
        } else if extras {
            let tab = self.panes[p].tab_mut();
            tab.remember();
            let mut selection = Selection::default();
            for id in extra_copies(tab, self.utility.favoured.as_deref()) {
                selection.add(&tab.list.rows[id]);
            }
            tab.selection = selection;
        } else if save {
            self.action(p, Action::Library(Shelf::Collections));
        }
    }
    fn sync_panel(&mut self, ui: &mut Ui) {
        let p = self.active;
        let from = self.panes[p].tab().path.clone();
        let to = self.panes[1 - p].tab().path.clone();
        let mut analyse = false;
        let mut apply = false;
        let mut reverse = false;
        let busy = self.utility.sync_stop.is_some();
        ui.horizontal(|ui| {
            if busy {
                ui.spinner();
                ui.label(t("Comparaison…"));
                if ui.button(t("Arrêter")).clicked() {
                    self.utility.sync_stop = None;
                    self.utility.sync_id = 0;
                }
            } else {
                analyse = ui
                    .add_enabled(
                        self.mode != LayoutMode::Single,
                        Button::new(t("Comparer")),
                    )
                    .clicked();
                reverse = ui.button(t("Inverser")).clicked();
                let before = self.utility.options.clone();
                custom::preset(
                    ui,
                    "sync-preset",
                    &mut self.custom.sync_name,
                    &mut self.settings.personal.syncs,
                    &mut self.utility.options,
                    &mut self.dirty,
                );
                let o = &mut self.utility.options;
                let now = sync::METHODS.iter().find(|m| m.0 == o.method);
                ComboBox::from_id_salt("sync-method")
                    .selected_text(now.map_or("", |m| m.1))
                    .show_ui(ui, |ui| {
                        for (m, label) in sync::METHODS {
                            ui.selectable_value(&mut o.method, m, t(label));
                        }
                    });
                if ui.checkbox(&mut o.both, t("Deux sens")).changed() && o.both {
                    o.mirror = false;
                }
                if ui
                    .checkbox(&mut o.mirror, t("Miroir"))
                    .on_hover_text(t("Montre aussi ce qui n’existe que dans la destination, à cocher pour le mettre à la corbeille."))
                    .changed()
                    && o.mirror
                {
                    o.both = false;
                }
                ui.menu_button(t("Options"), |ui| {
                    ui.set_min_width(430.);
                    ui.checkbox(&mut o.hidden, t("Fichiers cachés"));
                    ui.add_enabled(
                        o.method == sync::Method::Date,
                        Checkbox::new(&mut o.hour, t("Accepter une heure d’écart exacte")),
                    );
                    ui.horizontal(|ui| {
                        ui.label(t("Exclure"));
                        ui.add(
                            TextEdit::singleline(&mut o.exclude)
                                .hint_text(t("*.tmp;node_modules;.git")),
                        );
                    });
                    ui.separator();
                    ui.label(t("Ne comparer que les fichiers qui vérifient :"));
                    o.filter.ui(ui, "sync");
                });
                if before != self.utility.options {
                    self.utility.sync = None;
                }
            }
            if self.mode == LayoutMode::Single {
                ui.label(t("Ouvrez deux volets avec F4."));
            } else {
                ui.add(
                    Label::new(format!(
                        "{}   {}   {}",
                        name(&from),
                        if self.utility.options.both { "↔" } else { "→" },
                        name(&to)
                    ))
                    .truncate(),
                )
                .on_hover_text(format!("{}\n{}", from.display(), to.display()));
            }
        });
        if reverse {
            self.active = 1 - p;
            self.utility.sync = None;
        }
        if analyse {
            self.seq += 1;
            let id = self.seq;
            let cancelled = Cancel::default();
            let stop = cancelled.0.clone();
            self.utility.sync_id = id;
            self.utility.sync_stop = Some(cancelled);
            self.utility.sync = None;
            let options = self.utility.options.clone();
            self.spawn(move || {
                Event::Compared(
                    id,
                    sync::Plan::compare(&from, &to, &options, &stop).map_err(|e| e.to_string()),
                )
            });
            return;
        }
        if let Some(plan) = &mut self.utility.sync {
            if [from, to] != plan.displayed || self.mode == LayoutMode::Single {
                ui.label(t(
                    "Les volets ont changé. Relancez la comparaison pour ces dossiers.",
                ));
                return;
            }
            ui.horizontal_wrapped(|ui| {
                ui.strong(format!(
                    "{} identiques · {} écarts · {} ignorés",
                    plan.same,
                    plan.rows.len(),
                    plan.skipped
                ));
                if ui.button(t("Nouveaux seuls")).clicked() {
                    for r in &mut plan.rows {
                        r.selected = r.kind == sync::Kind::New;
                    }
                }
                if ui.button(t("Tout copier")).clicked() {
                    for r in &mut plan.rows {
                        r.selected = r.actionable();
                    }
                }
                if ui.button(t("Décocher")).clicked() {
                    for r in &mut plan.rows {
                        r.selected = false;
                    }
                }
                if plan.mirror {
                    let extra = |r: &sync::Difference| r.kind == sync::Kind::Extra;
                    let all = plan.rows.iter().filter(|r| extra(r)).all(|r| r.selected);
                    if ui
                        .button(if all {
                            t("Garder les fichiers en trop")
                        } else {
                            t("Cocher les suppressions")
                        })
                        .clicked()
                    {
                        for r in plan.rows.iter_mut().filter(|r| extra(r)) {
                            r.selected = !all;
                        }
                    }
                }
                let count = plan.count() + plan.removals().len();
                apply = ui
                    .add_enabled(count > 0, Button::new(format!("Synchroniser ({count})…")))
                    .clicked();
            });
            ui.separator();
            ScrollArea::vertical().id_salt("sync-list").show_rows(
                ui,
                21.,
                plan.rows.len(),
                |ui, range| {
                    for i in range {
                        let row = &mut plan.rows[i];
                        ui.horizontal(|ui| {
                            ui.add_enabled(
                                row.actionable() || plan.mirror && row.kind == sync::Kind::Extra,
                                Checkbox::without_text(&mut row.selected),
                            );
                            if plan.both && row.actionable() {
                                let arrow = if row.reverse { "←" } else { "→" };
                                if row.kind == sync::Kind::Different {
                                    if ui
                                        .small_button(arrow)
                                        .on_hover_text(t("Inverser le sens pour ce fichier"))
                                        .clicked()
                                    {
                                        row.reverse = !row.reverse;
                                    }
                                } else {
                                    ui.label(arrow);
                                }
                            }
                            let color = match row.kind {
                                sync::Kind::New => widgets::GREEN,
                                sync::Kind::Different => widgets::GOLD,
                                sync::Kind::Extra if plan.mirror && row.selected => widgets::RED,
                                _ => ui.visuals().weak_text_color(),
                            };
                            ui.add_sized(
                                [145., 20.],
                                Label::new(
                                    RichText::new(
                                        if plan.mirror && row.kind == sync::Kind::Extra {
                                            t("À supprimer")
                                        } else {
                                            row.kind.label()
                                        },
                                    )
                                    .color(color),
                                ),
                            );
                            ui.add(Label::new(row.relative.display().to_string()).truncate());
                        });
                    }
                },
            );
        } else if !busy {
            if self.utility.options.both {
                ui.label(t("Copie des éléments manquants de chaque côté. Pour les fichiers différents, la flèche propose la version la plus récente."));
            } else {
                ui.label(t("Copie de la source vers la destination, sous-dossiers compris. Aucune suppression."));
            }
            ui.weak(t("Les fichiers différents sont décochés par défaut. Les liens symboliques sont ignorés."));
        }
        if apply {
            self.dialog = Some(Dialog::Sync);
        }
    }
}

/// Copies en trop : une par groupe est gardée, de préférence dans `favoured`.
fn extra_copies(tab: &Tab, favoured: Option<&Path>) -> Vec<usize> {
    let mut keep = BTreeMap::new();
    for &id in &tab.filtered {
        let e = &tab.list.rows[id];
        let good = favoured.is_some_and(|d| e.path.starts_with(d));
        let best = keep.entry(e.group).or_insert((good, id));
        if good && !best.0 {
            *best = (good, id);
        }
    }
    tab.filtered
        .iter()
        .copied()
        .filter(|id| keep[&tab.list.rows[*id].group].1 != *id)
        .collect()
}

/// Somme SHA-256 par l'outil du système.
pub fn sha256(path: &Path) -> std::io::Result<String> {
    let file = std::fs::File::open(path)?;
    let out = std::process::Command::new("sha256sum")
        .stdin(file)
        .output()?;
    let text = String::from_utf8_lossy(&out.stdout);
    match text.split_whitespace().next() {
        Some(sum) if out.status.success() && sum.len() == 64 => Ok(sum.to_owned()),
        _ => Err(std::io::Error::other("sha256sum a échoué")),
    }
}
