use super::*;
use crate::lasso::{Lasso, Mode};
use crate::utility::Tool as Panel;
use Action::*;
use lang::t;
use widgets::{
    BLUE, Colors, Icon, RED, band_button, button, child, fill, outline, rect, text, tri, width,
};

/// Réserver le bandeau avant les volets, la visionneuse et l’aperçu rapide.
pub(super) fn content_area(ui: &mut Ui, root: bool) -> Rect {
    let mut area = ui.max_rect();
    if root {
        let size = (look::size() + 2.).max(15.);
        let height = (size + 19.).min(area.height());
        let strip = rect(area.left(), area.top(), area.width(), height);
        fill(ui, strip, widgets::rgb(0xb91c2d));
        let mut banner = child(ui, strip, "root-banner");
        banner.centered_and_justified(|ui| {
            let warning = RichText::new(t("⚠  MODE ADMINISTRATEUR (ROOT)"))
                .strong()
                .color(Color32::WHITE)
                .size(size);
            ui.add(Label::new(warning).selectable(false));
        });
        area.min.y = strip.bottom();
    }
    area
}

pub(super) fn separator(ui: &mut Ui, r: Rect, c: Colors, id: &str, horizontal: bool) -> f32 {
    fill(ui, r, c.face);
    outline(ui, r, c.edge);
    let response = ui
        .interact(r, ui.make_persistent_id(id), Sense::drag())
        .on_hover_cursor(if horizontal {
            CursorIcon::ResizeVertical
        } else {
            CursorIcon::ResizeHorizontal
        });
    if response.hovered() || response.dragged() {
        fill(ui, r, BLUE)
    }
    if horizontal {
        response.drag_delta().y
    } else {
        response.drag_delta().x
    }
}

pub(super) fn file_icon(entry: &Entry) -> Icon {
    if entry.link {
        Icon::Link
    } else if entry.dir {
        Icon::Folder
    } else if video::is_video(&entry.path) {
        Icon::Video
    } else if is_image(&entry.path) {
        Icon::Picture
    } else if matches!(entry.kind.as_str(), "SH" | "RUN" | "APPIMAGE") {
        Icon::Terminal
    } else {
        Icon::File
    }
}

fn entry_icon(ui: &Ui, center: Pos2, side: f32, e: &Entry) {
    let own = labels::get(e.mark.label)
        .map(|l| l.icon)
        .unwrap_or_default();
    if (own.is_empty() || !themes::app(ui, center, side, &own))
        && !themes::entry(ui, center, side, e)
    {
        widgets::drawn(ui, center, file_icon(e));
    }
    emblem(ui, center, side, e);
    if let Some(sign) = sync::sign(&e.path) {
        sync_sign(ui, center, side, sign);
    }
}
/// Résultat de la synchronisation, en haut à gauche de l'icône.
fn sync_sign(ui: &Ui, center: Pos2, side: f32, sign: sync::Sign) {
    use sync::{Kind, Sign};
    let s = (side * 0.22).clamp(4., 9.);
    let at = center - vec2(side / 2. - s * 0.6, side / 2. - s * 0.6);
    let (ink, bars): (Color32, &[[f32; 4]]) = match sign {
        Sign::Inside => (widgets::BLUE, &[]),
        Sign::Difference(Kind::New) => (
            dialogs::tint(3),
            &[[-0.55, 0., 0.55, 0.], [0., -0.55, 0., 0.55]],
        ),
        Sign::Difference(Kind::Different) => (
            widgets::GOLD,
            &[[-0.5, -0.25, 0.5, -0.25], [-0.5, 0.25, 0.5, 0.25]],
        ),
        Sign::Difference(Kind::Extra) => (RED, &[[-0.55, 0., 0.55, 0.]]),
        Sign::Difference(Kind::Incompatible) => {
            (RED, &[[-0.4, -0.4, 0.4, 0.4], [0.4, -0.4, -0.4, 0.4]])
        }
    };
    let painter = ui.painter();
    // Un dossier qui contient des différences n'a qu'un point plus petit.
    let radius = if bars.is_empty() { s * 0.65 } else { s };
    painter.circle(at, radius, ink, Stroke::new(1., Color32::WHITE));
    for [a, b, c, d] in bars {
        let ends = [at + vec2(*a, *b) * s, at + vec2(*c, *d) * s];
        painter.line_segment(ends, Stroke::new(1.3, Color32::WHITE));
    }
}
/// Lien cassé ou lecture seule, dans l'angle de l'icône.
fn emblem(ui: &Ui, center: Pos2, side: f32, e: &Entry) {
    if !e.extra.broken && !e.extra.locked {
        return;
    }
    let s = (side * 0.22).clamp(3.5, 9.);
    let at = center + vec2(side / 2. - s * 0.6, side / 2. - s * 0.6);
    let painter = ui.painter();
    if e.extra.broken {
        painter.circle_filled(at, s, RED);
        let d = s * 0.45;
        let stroke = Stroke::new(1.3, Color32::WHITE);
        painter.line_segment([at - vec2(d, d), at + vec2(d, d)], stroke);
        painter.line_segment([at + vec2(d, -d), at + vec2(-d, d)], stroke);
    } else {
        // Cadenas.
        let body = Rect::from_center_size(at + vec2(0., s * 0.25), vec2(s * 1.5, s * 1.1));
        painter.circle_stroke(
            at - vec2(0., s * 0.35),
            s * 0.45,
            Stroke::new(1.2, widgets::GOLD),
        );
        painter.rect_filled(body, 1., widgets::GOLD);
    }
}

/// Onglet tiré : volet et rang.
struct TabDrag(usize, usize);
/// Surligne la partie du nom qui correspond à la frappe.
fn highlight(ui: &Ui, cell: Rect, label: &str, typed: &str) {
    let lower = label.to_lowercase();
    let Some(at) = lower.find(&typed.to_lowercase()) else {
        return;
    };
    let count = lower[..at].chars().count();
    let before: String = label.chars().take(count).collect();
    let hit: String = label
        .chars()
        .skip(count)
        .take(typed.chars().count())
        .collect();
    let x = cell.left() + width(ui, &before);
    let area = rect(x, cell.top() + 2., width(ui, &hit), cell.height() - 4.);
    fill(ui, area.intersect(cell), widgets::GOLD.gamma_multiply(0.45));
}
/// Vrai si le bouton droit vient d'être lâché.
fn asked(ui: &Ui) -> bool {
    ui.input(|i| i.pointer.button_released(PointerButton::Secondary))
}
/// Dépôt interne. Lâcher des éléments dans le dossier qui les contient déjà, ou
/// un dossier sur lui-même, ne fait rien.
pub(super) fn dropped(files: &[PathBuf], dest: PathBuf, ask: bool) -> Option<Action> {
    if files.contains(&dest) {
        return None;
    }
    let files: Vec<_> = files
        .iter()
        .filter(|f| f.parent() != Some(dest.as_path()))
        .cloned()
        .collect();
    (!files.is_empty()).then_some(Action::Drop(files, dest, ask))
}

/// Zone d'où l'on tire le fichier lui-même : icône et nom. Ailleurs dans la
/// ligne ou la cellule, le geste trace un rectangle de sélection.
fn grip(ctx: &egui::Context, row: Rect, e: &Entry, mode: View, name_width: f32, pad: f32) -> Rect {
    let name = widgets::quick_width(ctx, &e.name);
    match mode {
        View::Details | View::Rich => {
            let indent = e.depth as f32 * 16.;
            let w = (indent + pad + 9. + name).min(name_width);
            rect(row.left(), row.top(), w, row.height())
        }
        View::List | View::Small => {
            let w = (31. + name + 6.).min(row.width() - 4.);
            rect(row.left(), row.top(), w, row.height())
        }
        View::Tiles => {
            let pad = if !e.dir && video::is_video(&e.path) {
                62.
            } else {
                32.
            };
            let info = format!("{}  ·  {}", e.kind, size(e.bytes));
            let w = (pad + name.max(widgets::quick_width(ctx, &info)) + 6.).min(row.width() - 6.);
            rect(row.left(), row.top() + 4., w, row.height() - 8.)
        }
        // Deux zones séparées : voir `Thumbnails::boxes`.
        View::Thumbnails | View::Large => row,
    }
}

impl Calypso {
    /// Aperçu rapide, posé sur la liste assombrie. Cliquer à côté le ferme.
    pub fn quick_layer(&mut self, ui: &mut Ui, whole: Rect) {
        if self.fullscreen.is_none() || !self.stage.quick {
            return;
        }
        let back = ui.interact(
            whole,
            ui.make_persistent_id("autour de l’aperçu"),
            Sense::click_and_drag(),
        );
        fill(ui, whole, Color32::from_black_alpha(120));
        let r = whole.shrink2(whole.size() * vec2(0.1, 0.07));
        let c = Colors::new(self.dark);
        ui.painter().rect(
            r.expand(1.),
            3.,
            c.face,
            Stroke::new(1., c.edge),
            egui::StrokeKind::Outside,
        );
        // Prend les clics de sa barre de titre.
        ui.interact(r, ui.make_persistent_id("aperçu rapide"), Sense::click());
        self.viewer_panel(ui, r, c);
        if back.clicked() {
            self.close_viewer();
        }
    }
    pub fn render(&mut self, ui: &mut Ui, mut r: Rect) {
        let c = Colors::new(self.dark);
        fill(ui, r, c.face);
        if self.fullscreen.is_some() && !self.stage.quick {
            self.viewer_panel(ui, r, c);
            return;
        }
        // L'aperçu rapide prend la place du volet latéral.
        let side = self.see_preview && !self.stage.quick;
        let live = self.live(self.active);
        self.toolbars(ui, &mut r, c, &live);
        if self.customize.is_some() {
            ui.disable();
        }
        if self.utility.tool.is_some() {
            let maximum = (r.height() - 190.).max(130.);
            let h = if self.utility.folded {
                29.
            } else {
                self.utility.height.min(maximum)
            };
            let panel = rect(r.left(), r.bottom() - h, r.width(), h);
            let d = separator(
                ui,
                rect(r.left(), panel.top() - 4., r.width(), 4.),
                c,
                "utility-divider",
                true,
            );
            if d != 0. {
                self.utility.height = (h - d).clamp(95., maximum);
                self.utility.folded = false;
            }
            self.tools_panel(ui, panel, c);
            r.max.y -= h + 4.;
        }
        let dual_tree = self.settings.dual_tree
            && self.tree
            && self.mode != LayoutMode::Single
            && (self.mode == LayoutMode::Horizontal || r.width() >= 1020.);
        let show_tree = self.tree
            && r.width() >= 760.
            && !dual_tree
            && (self.mode == LayoutMode::Single
                || !side
                || r.width() >= 1040.
                || r.height() >= 350.);
        if ui.input(|i| i.pointer.any_pressed()) || !(show_tree || dual_tree) {
            self.tree_focus = None;
        } else if self.tree_focus.is_some() {
            self.tree_focus = Some(if dual_tree { self.active } else { 0 });
        }
        if show_tree {
            let w = self.tree_width.min(r.width() * 0.26);
            let area = rect(r.left(), r.top(), w, r.height());
            self.tree_panel(ui, area, c, None, &live);
            let d = separator(
                ui,
                rect(r.left() + w, r.top(), 4., r.height()),
                c,
                "tree-divider",
                false,
            );
            if d != 0. {
                self.tree_width = (w + d).clamp(135., r.width() * 0.26);
            }
            r.min.x += w + 4.;
        }
        let compact = self.mode == LayoutMode::Vertical && r.width() < 825. && side;
        if side {
            let w = self.preview_width.min(r.width() * 0.36);
            self.viewer_panel(ui, rect(r.right() - w, r.top(), w, r.height()), c);
            let d = separator(
                ui,
                rect(r.right() - w - 4., r.top(), 4., r.height()),
                c,
                "preview-divider",
                false,
            );
            if d != 0. {
                self.preview_width = (w - d).clamp(155., (r.width() * 0.36).max(155.));
            }
            r.max.x -= w + 4.;
        }
        if self.mode == LayoutMode::Single {
            self.display(ui, r, self.active, c, &live);
        } else {
            let horizontal = r.height() >= 350.
                && (self.mode == LayoutMode::Horizontal || compact || r.width() < 550.);
            let extent = if horizontal { r.height() } else { r.width() };
            let limit = f32::min(if horizontal { 135. } else { 270. }, (extent - 4.) * 0.5);
            let split = (extent * self.fraction)
                .round()
                .clamp(limit, extent - limit - 4.);
            let mut first = r;
            let mut second = r;
            let grip = if horizontal {
                first.max.y = first.top() + split;
                second.min.y = first.bottom() + 4.;
                rect(r.left(), first.bottom(), r.width(), 4.)
            } else {
                first.max.x = first.left() + split;
                second.min.x = first.right() + 4.;
                rect(first.right(), r.top(), 4., r.height())
            };
            let d = separator(ui, grip, c, "panes", horizontal);
            if d != 0. {
                self.fraction = ((split + d) / extent).clamp(0.20, 0.8)
            }
            if dual_tree {
                for (p, region) in [&mut first, &mut second].into_iter().enumerate() {
                    if region.width() < 430. {
                        if self.tree_focus == Some(p) {
                            self.tree_focus = None;
                        }
                        continue;
                    }
                    let w = self.tree_width.min(region.width() * 0.32);
                    let mut area = child(ui, *region, ("dual-tree", p));
                    self.tree_panel(
                        &mut area,
                        rect(region.left(), region.top(), w, region.height()),
                        c,
                        Some(p),
                        &live,
                    );
                    let d = separator(
                        &mut area,
                        rect(region.left() + w, region.top(), 4., region.height()),
                        c,
                        "dual-tree-divider",
                        false,
                    );
                    if d != 0. {
                        self.tree_width = (w + d).clamp(115., 420.);
                    }
                    region.min.x += w + 4.;
                }
            }
            self.display(ui, first, 0, c, &live);
            self.display(ui, second, 1, c, &live);
        }
    }

    fn tree_panel(
        &mut self,
        ui: &mut Ui,
        r: Rect,
        c: Colors,
        pane: Option<usize>,
        live: &barview::Live,
    ) {
        let head = rect(r.left(), r.top(), r.width(), 25.);
        fill(ui, head, c.face);
        text(
            ui,
            head.shrink2(vec2(5., 0.)),
            t("Arborescence"),
            c.text,
            Align::LEFT,
        );
        if button(
            ui,
            rect(r.right() - 23., r.top() + 1., 22., 22.),
            "hide-tree",
            Icon::Close,
            "",
            false,
        )
        .on_hover_text(t("Masquer l’arborescence"))
        .clicked()
        {
            self.tree = false
        }
        let mut body = r;
        body.min.y += 25.;
        fill(ui, body, c.bg);
        let mut area = child(ui, body, "tree");
        // Un arbre partagé garde un seul suivi, quel que soit le volet actif.
        let p = pane.unwrap_or(self.active);
        let slot = pane.unwrap_or(0);
        let current = self.panes[p].tab().path.clone();
        let rows = self.tree_lines(slot, &current);
        if ui.input(|i| i.pointer.any_pressed())
            && let Some(pos) = ui.input(|i| i.pointer.interact_pos())
            && r.contains(pos)
            && widgets::on_top(ui, pos)
        {
            self.active = p;
            self.tree_focus = Some(slot);
        }
        if self.tree_focus == Some(slot) {
            self.tree_rows = rows
                .iter()
                .filter(|row| row.tree)
                .filter_map(|row| row.path.clone())
                .collect();
        }
        let at = rows
            .iter()
            .rposition(|r| r.tree && r.path.as_ref() == Some(&current))
            .map(|n| (n, rows[n].depth as f32 * 16.));
        let line_height = look::row();
        let step = line_height + area.spacing().item_spacing.y;
        let [x, y] = self.tree_scroll(slot, at, step);
        let mut scroll = ScrollArea::both().id_salt("branches").auto_shrink(false);
        if let Some(x) = x {
            scroll = scroll.horizontal_scroll_offset(x);
        }
        if let Some(y) = y {
            scroll = scroll.vertical_scroll_offset(y);
        }
        // Après le premier clic, le repli peut placer un autre dossier sous la souris.
        let repeat = self.settings.general.tree_follow
            && ui.input(|i| {
                i.pointer.button_double_clicked(PointerButton::Primary)
                    || i.pointer.button_triple_clicked(PointerButton::Primary)
            });
        let shown = scroll.show_rows(&mut area, line_height, rows.len(), |ui, range| {
            for n in range {
                let line = &rows[n];
                let (sym, label, target) = (&line.icon, &line.label, &line.path);
                let expand = &line.tree;
                let indent = 16. * line.depth as f32;
                let (row, _) = ui.allocate_exact_size(
                    vec2(
                        body.width().max(indent + width(ui, label) + 42.),
                        line_height,
                    ),
                    Sense::hover(),
                );
                let x = row.left() + indent;
                let hi = *expand && target.as_ref() == Some(&current);
                let mut hit = row;
                hit.min.x = x + 17.;
                let resp = ui.interact(
                    hit,
                    ui.make_persistent_id(("branch", n)),
                    if line.fav.is_some() {
                        Sense::click_and_drag()
                    } else {
                        Sense::click()
                    },
                );
                if line.line {
                    let y = row.center().y;
                    fill(ui, rect(x + 20., y, row.right() - x - 26., 1.), c.edge);
                }
                if let Some(spot) = &line.fav {
                    self.favorite_drag(ui, row, &resp, spot, line.section.is_some());
                }
                // Attendre au-dessus d'une branche fermée pendant un glisser l'ouvre.
                if egui::DragAndDrop::has_payload_of_type::<Vec<PathBuf>>(ui.ctx())
                    && ui
                        .input(|i| i.pointer.latest_pos())
                        .is_some_and(|p| row.contains(p))
                    && let Some(path) = target
                    && *expand
                    && !self.follow[slot].expanded.contains(path)
                    && self.hovering(path)
                {
                    self.follow[slot].expanded.insert(path.clone());
                }
                if hi {
                    fill(ui, row, c.selected);
                    let strong = if self.tree_focus == Some(slot) {
                        1.
                    } else {
                        0.45
                    };
                    outline(ui, row, BLUE.gamma_multiply(strong))
                } else if resp.hovered() {
                    fill(ui, row, c.hover)
                }
                if let Some(path) = target {
                    if *expand {
                        let arrow = rect(x, row.top(), 17., line_height);
                        let expanded = &mut self.follow[slot].expanded;
                        let open = expanded.contains(path);
                        tri(ui, arrow.center(), !open, c.dim);
                        let arrow =
                            ui.interact(arrow, ui.make_persistent_id(("arrow", n)), Sense::click());
                        if !repeat && (arrow.clicked() || resp.double_clicked()) {
                            if open {
                                expanded.remove(path);
                            } else {
                                expanded.insert(path.clone());
                            }
                        }
                    }
                    if let Some(files) = resp.dnd_release_payload::<Vec<PathBuf>>()
                        && let Some(a) = dropped(&files, path.clone(), asked(ui))
                    {
                        self.pending = Some((p, a));
                    }
                    if !repeat && resp.clicked() {
                        self.pending = Some((p, Go(path.clone())))
                    }
                    if resp.middle_clicked() {
                        self.pending = Some((p, OpenTab(path.clone())));
                    }
                    resp.context_menu(|ui| {
                        let items = &self.bars.contexts[bars::BRANCH];
                        if let Some(a) = barview::rows(ui, items, live) {
                            self.target = Some(path.clone());
                            self.pending = Some((p, a));
                        }
                    });
                } else if let Some(key) = &line.section {
                    let arrow = rect(x, row.top(), 17., line_height);
                    tri(ui, arrow.center(), !self.open_roots.contains(key), c.dim);
                    let arrow =
                        ui.interact(arrow, ui.make_persistent_id(("section", n)), Sense::click());
                    if !repeat
                        && (resp.clicked() || arrow.clicked())
                        && !self.open_roots.remove(key)
                    {
                        self.open_roots.insert(key.clone());
                    }
                    // Des dossiers lâchés sur « Favoris » y sont ajoutés.
                    if matches!(sym, Icon::Star)
                        && let Some(files) = resp.dnd_release_payload::<Vec<PathBuf>>()
                    {
                        let inside = line.fav.as_ref().map(|s| [&s[..], &[usize::MAX]].concat());
                        self.drop_favorite(&files, inside.as_deref());
                    }
                    if line.fav.is_some() || key == "Favorites" {
                        resp.context_menu(|ui| {
                            if ui.button(t("Gérer les favoris…")).clicked() {
                                self.pending = Some((p, Places));
                                ui.close();
                            }
                        });
                    }
                } else if let Some(a) = &line.action
                    && !repeat
                    && resp.clicked()
                {
                    self.pending = Some((p, a.clone()));
                }
                if line.line {
                    continue;
                }
                let spot = pos2(x + 26., row.center().y);
                if line.image.is_empty() {
                    widgets::place(ui, spot, *sym, target.as_deref());
                } else {
                    menus::Pic::Named(line.image.clone(), label.clone()).paint(ui, spot);
                }
                text(
                    ui,
                    rect(x + 38., row.top(), row.width() - indent - 38., line_height),
                    label,
                    c.text,
                    Align::LEFT,
                );
            }
        });
        self.follow[slot].remember(shown.state.clamped_offset(), shown.inner_rect.size());
    }
    fn viewer_panel(&mut self, ui: &mut Ui, r: Rect, c: Colors) {
        let mut body = r;
        body.min.y += 26.;
        fill(ui, body, c.bg);
        if self.fullscreen.is_some() && !self.stage.quick {
            body = self.viewer_strip(ui, body, c);
        }
        let surface = ui.interact(
            body,
            ui.make_persistent_id("visionneuse"),
            Sense::click_and_drag(),
        );
        surface.context_menu(|ui| {
            let live = self.live(self.active);
            if let Some(a) = barview::rows(ui, &self.bars.contexts[bars::VIEWER], &live) {
                self.pending = Some((self.active, a));
            }
        });
        let head = rect(r.left() + 5., r.top(), r.width() - 31., 26.);
        let label = self
            .viewer
            .requested
            .as_deref()
            .map(name)
            .unwrap_or_else(|| "Aperçu".into());
        if self.fullscreen.is_some() {
            let title = self.viewer_title(&label);
            text(ui, head, &title, c.text, Align::LEFT);
        } else {
            text(
                ui,
                rect(head.left(), head.top(), head.width() - 25., head.height()),
                &label,
                c.text,
                Align::LEFT,
            );
            if button(
                ui,
                rect(r.right() - 49., r.top() + 2., 22., 22.),
                "fullscreen",
                Icon::Viewer,
                "",
                false,
            )
            .on_hover_text(t("Plein écran   F11"))
            .clicked()
            {
                self.toggle_fullscreen();
            }
        }
        if button(
            ui,
            rect(r.right() - 24., r.top() + 2., 22., 22.),
            "hide-viewer",
            Icon::Close,
            "",
            false,
        )
        .clicked()
        {
            if self.fullscreen.is_some() {
                self.toggle_fullscreen();
            } else {
                self.see_preview = false;
            }
        }
        if self.viewer.pages > 1 {
            let mut controls = child(
                ui,
                rect(body.left() + 4., body.top() + 3., body.width() - 8., 27.),
                "pdf",
            );
            let mut page = self.viewer.page;
            controls.horizontal(|ui| {
                if ui.add_enabled(page > 1, Button::new("←")).clicked() {
                    page -= 1;
                }
                ui.add(
                    DragValue::new(&mut page)
                        .prefix("Page ")
                        .range(1..=self.viewer.pages),
                );
                ui.label(format!("/ {}", self.viewer.pages));
                if ui
                    .add_enabled(page < self.viewer.pages, Button::new("→"))
                    .clicked()
                {
                    page += 1;
                }
            });
            if page != self.viewer.page {
                self.viewer.page = page;
                self.viewer.current = None;
                ui.ctx().request_repaint();
            }
            body.min.y += 30.;
        }
        match &mut self.viewer.current {
            Some(Content::Movie(player)) => video_controls(ui, body, player, c),
            Some(Content::Image(t)) if self.fullscreen.is_some() => {
                let texture = t.clone();
                self.photo(ui, body, &texture, &surface, c);
            }
            Some(Content::Image(t)) => {
                let controls = rect(body.left(), body.bottom() - 30., body.width(), 30.);
                fill(ui, controls, c.face);
                body.max.y -= 30.;
                let mut area = child(ui, controls.shrink(3.), "zoom");
                area.horizontal(|ui| {
                    for (label, value) in
                        [("Adapter", 0.), ("50 %", 0.5), ("100 %", 1.), ("200 %", 2.)]
                    {
                        if ui.selectable_label(self.zoom == value, label).clicked() {
                            self.zoom = value;
                        }
                    }
                });
                let factor = (body.width() / t.resolution_vec2().x)
                    .min(body.height() / t.resolution_vec2().y)
                    .min(1.);
                let mut region = child(ui, body, "image-preview");
                ScrollArea::both()
                    .id_salt((&label, self.zoom.to_bits()))
                    .auto_shrink(false)
                    .show(&mut region, |ui| {
                        let size =
                            t.resolution_vec2() * if self.zoom == 0. { factor } else { self.zoom };
                        let (space, _) =
                            ui.allocate_exact_size(size.max(body.size()), Sense::hover());
                        ui.painter().image(
                            t.id(),
                            Rect::from_center_size(space.center(), size),
                            rect(0., 0., 1., 1.),
                            Color32::WHITE,
                        );
                    });
            }
            Some(Content::Reader(reader)) => reader.ui(ui, body, c),
            Some(Content::Text(t)) => {
                let mut region = child(ui, body.shrink(5.), "viewer");
                ScrollArea::both().id_salt(&label).show(&mut region, |ui| {
                    ui.monospace(t);
                });
            }
            Some(Content::Message(s)) => text(ui, body, s, c.dim, Align::Center),
            None => text(
                ui,
                body,
                if self.viewer.loading {
                    "Chargement…"
                } else {
                    "Sélectionnez un fichier"
                },
                c.dim,
                Align::Center,
            ),
        }
    }
    fn display(&mut self, root: &mut Ui, r: Rect, p: usize, c: Colors, live: &barview::Live) {
        let mut region = child(root, r, ("display", p));
        let ui = &mut region;
        let press = ui.input(|i| {
            (i.pointer.any_pressed())
                .then(|| i.pointer.interact_pos())
                .flatten()
        });
        // Une fenêtre posée sur le volet, comme la barre flottante, n'y touche pas.
        if press.is_some_and(|pt| r.contains(pt) && widgets::on_top(ui, pt))
            && ui.is_enabled()
            && self.dialog.is_none()
            && !Popup::is_any_open(ui.ctx())
        {
            self.active = p;
        }
        let active = self.active == p;
        let suggestions = self.suggest(p);
        let pane = &mut self.panes[p];
        let mut action = None;
        let mut nav = rect(r.left(), r.top(), r.width(), 28.);
        fill(ui, nav, if active { c.src } else { c.dst });
        nav = nav.shrink2(vec2(2., 2.));
        for (sym, a, hint) in [
            (Icon::Back, Back, "Précédent"),
            (Icon::Next, Forward, "Suivant"),
            (Icon::Up, Up, "Dossier parent"),
            (Icon::Reload, Reload, "Actualiser"),
            (Icon::Home, Home, "Accueil"),
        ] {
            if r.width() < 390. && matches!(sym, Icon::Home | Icon::Reload) {
                continue;
            }
            let response = band_button(ui, rect(nav.left(), nav.top(), 23., 24.), hint, sym);
            if matches!(a, Back | Forward) {
                let tab = pane.tab();
                let (list, way) = if a == Back {
                    (&tab.history, -1)
                } else {
                    (&tab.next, 1)
                };
                Popup::context_menu(&response).show(|ui| {
                    if list.is_empty() {
                        ui.weak(t("Aucun dossier"));
                    }
                    for (n, path) in list.iter().rev().take(25).enumerate() {
                        let pic = menus::Pic::Folder(path.clone());
                        if menus::line(ui, &pic, name(path), |b| b)
                            .on_hover_text(path.display().to_string())
                            .clicked()
                        {
                            action = Some(Jump(way * (n as isize + 1)));
                            ui.close();
                        }
                    }
                });
            }
            if response.on_hover_text(t(hint)).clicked() {
                action = Some(a)
            }
            nav.min.x += 23.;
        }
        if self.mode != LayoutMode::Single {
            nav.max.x -= 24.;
            if band_button(
                ui,
                rect(nav.right() + 1., nav.top(), 23., 24.),
                "swap",
                Icon::Compare,
            )
            .on_hover_text(t("Permuter les volets"))
            .clicked()
            {
                action = Some(Swap)
            }
        }
        let path = pane.tab().path.clone();
        let mut leave = false;
        let mut typed = None;
        let mut wanted = None;
        if let Some(addr) = &mut pane.address {
            let mut chosen = None;
            if !suggestions.is_empty() {
                let count = suggestions.len();
                ui.input_mut(|i| {
                    if i.consume_key(Modifiers::NONE, Key::ArrowDown) {
                        self.suggestion = (self.suggestion + 1) % count;
                    }
                    if i.consume_key(Modifiers::NONE, Key::ArrowUp) {
                        self.suggestion = (self.suggestion + count - 1) % count;
                    }
                    if i.consume_key(Modifiers::NONE, Key::Tab) {
                        chosen = suggestions.get(self.suggestion).cloned();
                    }
                });
            } else {
                ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Tab));
            }
            fill(ui, nav, c.bg);
            let resp = ui.put(
                nav.shrink(1.),
                TextEdit::singleline(addr)
                    .id_salt("path")
                    .lock_focus(true)
                    .desired_width(nav.width() - 2.)
                    .frame(egui::Frame::NONE),
            );
            if resp.changed() {
                self.suggestion = 0;
            }
            if self.address_focus {
                if !std::mem::take(&mut self.address_end) {
                    widgets::focus_text(&resp, addr);
                } else {
                    widgets::focus_end(&resp, addr);
                }
                self.address_focus = false
            }
            if !suggestions.is_empty() && resp.has_focus() {
                egui::Area::new(ui.make_persistent_id("propositions"))
                    .order(Order::Foreground)
                    .fixed_pos(nav.left_bottom())
                    .show(ui.ctx(), |ui| {
                        egui::Frame::menu(ui.style()).show(ui, |ui| {
                            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                            for (i, text) in suggestions.iter().enumerate() {
                                let row = ui.selectable_label(i == self.suggestion, t(text));
                                // Le champ perdrait le curseur avant la fin du clic.
                                if row.is_pointer_button_down_on() {
                                    chosen = Some(text.clone());
                                }
                            }
                        });
                    });
            }
            if let Some(text) = chosen {
                *addr = text;
                self.suggestion = 0;
                widgets::focus_end(&resp, addr);
                ui.ctx().request_repaint();
            } else if resp.lost_focus() {
                if ui.input(|i| i.key_pressed(Key::Enter)) {
                    typed = Some(addr.clone());
                }
                leave = true;
            }
        } else {
            fill(ui, nav, if active { c.path } else { c.face });
            outline(ui, nav, c.edge);
            let disk = rect(nav.left() + 1., nav.top() + 1., 22., 22.);
            if button(
                ui,
                disk,
                "root",
                if self.linked.is_some() {
                    Icon::Link
                } else {
                    Icon::Drive
                },
                "",
                self.linked.is_some(),
            )
            .on_hover_text(t("Racine  /"))
            .clicked()
            {
                action = Some(Go("/".into()))
            }
            let mut end = nav.left() + 23.;
            let mut crumbs = vec![];
            let mut room = nav.width() - 75.;
            for ancestor in path.ancestors() {
                if ancestor == Path::new("/") && path != Path::new("/") {
                    break;
                }
                let label = name(ancestor);
                let w = width(ui, &label) + 19.;
                if w > room && !crumbs.is_empty() {
                    break;
                }
                crumbs.push((ancestor, label, w.min(room.max(15.))));
                room -= w;
            }
            for (dest, label, w) in crumbs.into_iter().rev() {
                let crumb = rect(end, nav.top() + 1., w, 22.);
                let resp = ui
                    .interact(
                        crumb,
                        ui.make_persistent_id(("crumb", dest)),
                        Sense::click(),
                    )
                    .on_hover_text(dest.display().to_string());
                if resp.hovered() {
                    fill(ui, crumb, c.hover)
                }
                let arrow = rect(end, crumb.top(), 13., 22.);
                let siblings = ui.interact(
                    arrow,
                    ui.make_persistent_id(("voisins", dest)),
                    Sense::click(),
                );
                if siblings.hovered() {
                    fill(ui, arrow, c.selected);
                }
                let parent = dest.parent().unwrap_or(dest);
                Popup::menu(&siblings).show(|ui| match self.children.get(parent) {
                    None => {
                        wanted = Some(parent.to_path_buf());
                        ui.weak(t("Lecture…"));
                    }
                    Some(list) => {
                        ui.set_min_width(180.);
                        if list.is_empty() {
                            ui.weak(t("Aucun dossier"));
                        }
                        ScrollArea::vertical().max_height(420.).show(ui, |ui| {
                            for folder in list {
                                let on = path.starts_with(folder);
                                if ui.selectable_label(on, name(folder)).clicked() {
                                    action = Some(Go(folder.clone()));
                                    ui.close();
                                }
                            }
                        });
                    }
                });
                tri(ui, crumb.left_center() + vec2(6., 0.), true, c.text);
                text(
                    ui,
                    rect(end + 14., crumb.top(), w - 14., 22.),
                    &label,
                    c.text,
                    Align::LEFT,
                );
                if let Some(files) = resp.dnd_release_payload::<Vec<PathBuf>>() {
                    action = dropped(&files, dest.to_path_buf(), asked(ui));
                }
                if resp.middle_clicked() {
                    action = Some(OpenTab(dest.to_path_buf()));
                }
                resp.context_menu(|ui| {
                    if let Some(a) = barview::rows(ui, &self.bars.contexts[bars::CRUMB], live) {
                        self.target = Some(dest.to_path_buf());
                        action = Some(a);
                    }
                });
                if resp.clicked() {
                    action = Some(if path == dest {
                        EditPath
                    } else {
                        Go(dest.to_owned())
                    })
                }
                end += w;
            }
            let blank = rect(end, nav.top(), nav.right() - end - 18., 24.);
            if ui
                .interact(blank, ui.make_persistent_id("edit"), Sense::click())
                .on_hover_text(t("Saisir le chemin   Ctrl+L"))
                .clicked()
            {
                action = Some(EditPath)
            }
            let btn = button(
                ui,
                rect(nav.right() - 18., nav.top() + 1., 17., 22.),
                "history",
                Icon::Menu,
                "",
                false,
            );
            Popup::menu(&btn).show(|ui| {
                if ui.button(t("Modifier le chemin    Ctrl+L")).clicked() {
                    action = Some(EditPath);
                    ui.close()
                }
                for prev in pane.tab().history.iter().rev().take(12) {
                    if ui.button(prev.display().to_string()).clicked() {
                        action = Some(Go(prev.clone()));
                        ui.close()
                    }
                }
            });
        }
        if leave {
            pane.address = None
        }
        if let Some(text) = typed {
            action = Some(Go(self.typed_path(&text)));
        }
        if let Some(folder) = wanted
            && !self.loading.contains(&folder)
        {
            self.load_branch(&folder);
        }
        let shown_typing = self.typing_shown(p);
        let pane = &mut self.panes[p];
        let mut body = r;
        body.min.y += 28.;
        let top_tabs = self.settings.general.tabs_top;
        let tabs_at = body.top();
        if top_tabs {
            body.min.y += 26.;
            body.max.y -= 23.;
        } else {
            body.max.y -= 49.;
        }
        let back = self
            .settings
            .folder_backs
            .get(&pane.tab().path)
            .map_or(c.bg, |[r, g, b]| Color32::from_rgb(*r, *g, *b));
        fill(ui, body, back);
        let mode = pane.view;
        let side = pane.side;
        let details = mode.rows();
        let pictures = mode.pictures();
        let style = self.settings.general.style(mode, side);
        self.thumbs.shared = self.settings.general.thumb_cache;
        // Place réservée à l'icône ou à la miniature, avant le nom.
        let pad = if mode == View::Rich {
            f32::from(style.side) + 18.
        } else {
            31.
        };
        let tab = pane.tab_mut();
        let special = tab.scope != Scope::Folder;
        if special {
            let header = rect(body.left(), body.top(), body.width(), 24.);
            fill(ui, header, c.path);
            let info = if tab.busy {
                format!(
                    "{} · {} résultat(s) · Analyse…",
                    tab.scope.label(),
                    tab.filtered.len()
                )
            } else {
                format!(
                    "{} · {} résultat(s) · {} ignoré(s)",
                    tab.scope.label(),
                    tab.filtered.len(),
                    tab.list.skipped
                )
            };
            text(
                ui,
                rect(header.left() + 7., header.top(), header.width() - 38., 24.),
                &info,
                c.text,
                Align::LEFT,
            );
            if button(
                ui,
                rect(header.right() - 24., header.top(), 23., 23.),
                "normal",
                Icon::Close,
                "",
                false,
            )
            .on_hover_text(t("Revenir au dossier"))
            .clicked()
            {
                action = Some(Normal);
            }
            body.min.y += 24.;
        }
        // Les colonnes gardent leur largeur : la liste défile si la place manque.
        let mut cols: Vec<(Column, f32)> = pane
            .layout
            .iter()
            .map(|s| {
                let auto = if s.col == Column::Name {
                    0.
                } else {
                    s.col.width()
                };
                (
                    s.col,
                    if s.width > 0 {
                        f32::from(s.width)
                    } else {
                        auto
                    },
                )
            })
            .collect();
        let after = cols
            .iter()
            .position(|k| k.0 == Column::Name)
            .map_or(0, |i| i + 1);
        if special {
            cols.insert(
                after,
                (Column::Location, (body.width() * 0.3).clamp(140., 310.)),
            );
        }
        let tab = pane.tab_mut();
        if matches!(tab.scope, Scope::Duplicates(_)) {
            cols.insert(after, (Column::Group, Column::Group.width()));
        }
        let fixed: f32 = cols.iter().map(|k| k.1).sum();
        for k in &mut cols {
            if k.0 == Column::Name && k.1 == 0. {
                k.1 = (body.width() - fixed).max(columns::LEAST_NAME);
            }
        }
        let total: f32 = cols.iter().map(|k| k.1).sum();
        let total = total.max(body.width());
        let name_at: f32 = cols
            .iter()
            .take_while(|k| k.0 != Column::Name)
            .map(|k| k.1)
            .sum();
        let name_width = cols
            .iter()
            .find(|k| k.0 == Column::Name)
            .map_or(0., |k| k.1);
        // Le nom figé est dessiné en dernier, par-dessus les autres colonnes.
        let general = &self.settings.general;
        let frozen = details && general.frozen && cols.first().is_some_and(|k| k.0 == Column::Name);
        let (zebra, lined) = (details && general.zebra, details && general.grid);
        let (near, bars) = (general.near_dates, general.size_bars);
        let mut turn: Vec<usize> = (0..cols.len()).collect();
        if frozen {
            turn.rotate_left(1);
        }
        tab.shift = if details {
            tab.shift.clamp(0., total - body.width())
        } else {
            0.
        };
        let mut resize = None;
        let mut reorder = None;
        if details {
            let head = rect(body.left(), body.top(), body.width(), 24.);
            let mut zone = child(ui, head, "en-têtes");
            zone.set_clip_rect(head.intersect(ui.clip_rect()));
            let ui = &mut zone;
            let drag_id = ui.make_persistent_id("colonne tirée");
            let mut x = body.left() - tab.shift;
            let edges: Vec<f32> = cols
                .iter()
                .map(|k| {
                    let left = x;
                    x += k.1;
                    left
                })
                .collect();
            let special_col = |col| matches!(col, Column::Location | Column::Group);
            for &i in &turn {
                let (col, w) = &cols[i];
                let left = if frozen && i == 0 {
                    body.left()
                } else {
                    edges[i]
                };
                let head = rect(left, body.top(), *w, 24.);
                if frozen && i == 0 {
                    fill(ui, head, c.path);
                }
                let response = ui.interact(
                    head,
                    ui.make_persistent_id(("column", *col as u8)),
                    Sense::click_and_drag(),
                );
                if response.hovered() {
                    fill(ui, head, c.hover)
                }
                fill(ui, rect(head.right() - 1., head.top(), 1., 24.), c.line);
                fill(ui, rect(head.left(), head.bottom() - 1., *w, 1.), c.edge);
                let right = col.right();
                let label = col.label();
                text(
                    ui,
                    head.shrink2(vec2(5., 0.)),
                    label,
                    c.text,
                    if right { Align::RIGHT } else { Align::LEFT },
                );
                let order = if tab.sort == *col {
                    Some((tab.reverse, c.text))
                } else {
                    tab.then.filter(|t| t.0 == *col).map(|t| (t.1, c.line))
                };
                if let Some((reverse, color)) = order {
                    let pos = if right {
                        head.left() + 9.
                    } else {
                        (head.left() + width(ui, label) + 16.).min(head.right() - 8.)
                    };
                    let y = head.center().y;
                    if reverse {
                        tri(ui, pos2(pos, y), false, color)
                    } else {
                        ui.painter().add(Shape::convex_polygon(
                            vec![
                                pos2(pos - 4., y + 2.),
                                pos2(pos + 4., y + 2.),
                                pos2(pos, y - 2.),
                            ],
                            color,
                            Stroke::NONE,
                        ));
                    }
                }
                // Reste ouvert pour cocher plusieurs colonnes.
                Popup::context_menu(&response)
                    .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                    .show(|ui| {
                        let items = &self.bars.contexts[bars::HEADER];
                        if let Some(a) = barview::rows(ui, items, live) {
                            action = Some(a);
                        }
                    });
                if response.clicked() {
                    if ui.input(|i| i.modifiers.shift) && tab.sort != *col {
                        // Second critère.
                        let flip = tab.then.is_some_and(|t| t.0 == *col && !t.1);
                        tab.then = Some((*col, flip));
                    } else {
                        tab.reverse = tab.sort == *col && !tab.reverse;
                        if tab.sort != *col {
                            tab.then = None;
                        }
                        tab.sort = *col;
                    }
                    tab.sorted = (0, 0);
                    tab.sort_rows()
                }
                if response.drag_started() && !special_col(*col) {
                    ui.data_mut(|d| d.insert_temp(drag_id, i));
                }
            }
            // Après tous les en-têtes, pour passer au-dessus du suivant.
            for &i in &turn {
                let (col, w) = &cols[i];
                let left = if frozen && i == 0 {
                    body.left()
                } else {
                    edges[i]
                };
                let head = rect(left, body.top(), *w, 24.);
                let label = col.label();
                // Bord droit : largeur, ou ajustement par double-clic.
                let edge = ui
                    .interact(
                        rect(head.right() - 4., head.top(), 7., 24.),
                        ui.make_persistent_id(("bord", *col as u8)),
                        Sense::click_and_drag(),
                    )
                    .on_hover_cursor(CursorIcon::ResizeHorizontal);
                if edge.dragged_by(PointerButton::Primary) {
                    resize = Some((*col, (w + edge.drag_delta().x).max(28.)));
                }
                if edge.double_clicked() {
                    let mut best = width(ui, label) + 30.;
                    for &i in tab.filtered.iter().take(3000) {
                        let e = &tab.list.rows[i];
                        let value = match col.need() {
                            Some(need) => self
                                .details
                                .get(e, need)
                                .map(|v| v.text(*col))
                                .unwrap_or_default(),
                            None => e.text(*col),
                        };
                        let extra = if *col == Column::Name {
                            e.depth as f32 * 16. + 44.
                        } else {
                            14.
                        };
                        best = best.max(width(ui, &value) + extra);
                    }
                    resize = Some((*col, best.min(1500.)));
                }
            }
            // Colonne tirée : un trait montre où elle se posera.
            if let Some(from) = ui.data(|d| d.get_temp::<usize>(drag_id)) {
                let pos = ui.input(|i| i.pointer.latest_pos()).unwrap_or_default();
                let to = edges
                    .iter()
                    .zip(&cols)
                    .position(|(left, k)| pos.x < left + k.1 / 2.)
                    .unwrap_or(cols.len());
                let at = edges.get(to).copied().unwrap_or(x);
                fill(ui, rect(at - 1., head.top(), 2., 24.), BLUE);
                ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
                if !ui.input(|i| i.pointer.primary_down()) {
                    ui.data_mut(|d| d.remove::<usize>(drag_id));
                    // Lot et Emplacement ne font pas partie de la présentation.
                    let own = |n: usize| cols[..n].iter().filter(|k| !special_col(k.0)).count();
                    reorder = Some((own(from), own(to)));
                }
            }
            body.min.y += 24.;
        }
        let mut view = child(ui, body, "files");
        view.style_mut().always_scroll_the_only_direction = true;
        let narrow = look::row();
        let fit = |least: f32| (body.width() / least).floor().max(1.);
        let (cell, across) = match mode {
            View::Details => (vec2(total, narrow), 1.),
            View::Rich => (vec2(total, f32::from(style.side) + 8.), 1.),
            View::List => {
                let w = widgets::quick_width(ui.ctx(), &tab.longest) * 1.06 + 46.;
                (vec2(w.clamp(110., 420.).min(body.width()), narrow), 1.)
            }
            View::Small => (vec2(0., narrow), fit(210.)),
            View::Tiles => (vec2(0., 53.), fit(166.)),
            View::Large => (vec2(0., style.height()), fit(104.)),
            View::Thumbnails => (vec2(0., style.height()), fit(side as f32 + 14.)),
        };
        let cell = vec2(
            if cell.x > 0. {
                cell.x
            } else {
                body.width() / across
            },
            cell.y,
        );
        let sideways = mode == View::List;
        let plan = plan::Plan::new(
            cell,
            body.size(),
            across as usize,
            sideways,
            narrow.max(22.),
            tab,
        );
        if (pane.plan.across, pane.plan.sideways) != (plan.across, sideways) {
            let t = pane.tab_mut();
            t.reveal = t.reveal.or(t.selection.cursor);
        }
        let tab = pane.tab_mut();
        let mut scroll = ScrollArea::new([details || sideways, !sideways])
            .id_salt((&tab.path, tab.scope.label(), &tab.filter, mode as u8))
            .auto_shrink(false)
            .animated(false);
        if let Some(i) = tab.reveal.take() {
            let spot = plan.cell(i).center();
            scroll = if sideways {
                scroll.horizontal_scroll_offset((spot.x - body.width() * 0.5).max(0.))
            } else {
                scroll.vertical_scroll_offset((spot.y - body.height() * 0.5).max(0.))
            };
        }
        let pointer = ui.input(|i| i.pointer.latest_pos().filter(|_| i.pointer.any_down()));
        let lasso_menu = ui.make_persistent_id("menu du rectangle");
        if pointer.is_none() && tab.lasso.take().is_some() && asked(ui) {
            Popup::open_id(ui.ctx(), lasso_menu);
            let at = ui.input(|i| i.pointer.latest_pos());
            ui.data_mut(|d| d.insert_temp(lasso_menu, at));
        }
        if Popup::is_id_open(ui.ctx(), lasso_menu)
            && let Some(at) = ui
                .data(|d| d.get_temp::<Option<egui::Pos2>>(lasso_menu))
                .flatten()
        {
            Popup::new(lasso_menu, ui.ctx().clone(), at, ui.layer_id())
                .kind(egui::PopupKind::Menu)
                .layout(egui::Layout::top_down_justified(Align::Min))
                .style(egui::containers::menu::menu_style)
                .open_memory(None)
                .show(|ui| {
                    let items = if tab.selection.paths.is_empty() {
                        &self.bars.contexts[bars::BACKGROUND]
                    } else {
                        &self.bars.context
                    };
                    if let Some(a) = barview::rows(ui, items, live) {
                        action = Some(a);
                    }
                });
        }
        if let (Some(pos), Some(lasso)) = (pointer, &tab.lasso) {
            let (speed, room) = if sideways {
                let speed = Lasso::speed(pos.x, body.left(), body.right());
                (speed, plan.size.x - body.width())
            } else {
                let speed = Lasso::speed(pos.y, body.top(), body.bottom());
                (speed, plan.size.y - body.height())
            };
            let step = speed * ui.input(|i| i.stable_dt).min(0.05);
            let target = (lasso.offset + step).clamp(0., room.max(0.));
            if speed != 0. && target != lasso.offset {
                scroll = if sideways {
                    scroll.horizontal_scroll_offset(target)
                } else {
                    scroll.vertical_scroll_offset(target)
                };
                ui.ctx().request_repaint();
            }
        }
        let mut lasso_from = None;
        let clicked_blank = ui.interact(
            body,
            ui.make_persistent_id("background"),
            Sense::click_and_drag(),
        );
        if clicked_blank.clicked() && !ui.input(|i| i.modifiers.command || i.modifiers.shift) {
            tab.selection = Selection::default()
        }
        if clicked_blank.drag_started() {
            lasso_from = ui.input(|i| i.pointer.press_origin());
        }
        clicked_blank.context_menu(|ui| {
            if let Some(a) = barview::rows(ui, &self.bars.contexts[bars::BACKGROUND], live) {
                action = Some(a);
            }
        });
        if tab.filtered.is_empty() && tab.headers.is_empty() {
            let s = if let Some(err) = &tab.error {
                err.as_str()
            } else if tab.busy {
                "Lecture du dossier…"
            } else if !tab.filter.is_empty() || tab.masked > 0 {
                "Aucun résultat"
            } else {
                "Dossier vide"
            };
            text(
                ui,
                rect(body.left() + 8., body.top() + 9., body.width() - 16., 24.),
                s,
                c.dim,
                Align::LEFT,
            );
        }
        let mut fold = None;
        let mut pick_group = None;
        let mut renaming = None;
        let mut wheel = None;
        // Fichiers de ce dossier que l'on range à la main.
        let ranging = tab
            .arrangeable()
            .then(|| egui::DragAndDrop::payload::<Vec<PathBuf>>(ui.ctx()))
            .flatten()
            .filter(|f| f.iter().all(|f| f.parent() == Some(tab.path.as_path())))
            .filter(|_| !ui.input(|i| i.pointer.secondary_down()) && !asked(ui));
        // Le milieu d'un dossier reçoit les fichiers, ses bords les rangent.
        let inside = |cell: Rect, pos: egui::Pos2| {
            let middle = if across == 1. {
                cell.shrink2(vec2(0., cell.height() * 0.25))
            } else {
                cell.shrink2(vec2(cell.width() * 0.25, 0.))
            };
            middle.contains(pos)
        };
        let now = std::time::SystemTime::now();
        let largest = if bars {
            let rows = tab.filtered.iter().map(|&i| tab.list.rows[i].bytes);
            rows.max().unwrap_or(0)
        } else {
            0
        };
        let shown = scroll.show_viewport(&mut view, |ui, viewport| {
            let base = ui.max_rect().min.to_vec2();
            ui.allocate_space(plan.size);
            for block in plan.shown(viewport) {
                let Some(h) = block.header.and_then(|n| tab.headers.get(n)) else {
                    continue;
                };
                let line = plan.header(block).translate(base);
                fill(ui, line, c.path);
                // Le titre reste visible quand la liste défile de côté.
                let left = line.left().max(body.left());
                tri(ui, pos2(left + 11., line.center().y), h.folded, c.text);
                text(
                    ui,
                    rect(
                        left + 22.,
                        line.top(),
                        line.right() - left - 24.,
                        line.height(),
                    ),
                    &format!("{}    ·    {}", h.title, h.count),
                    c.text,
                    Align::LEFT,
                );
                let answer = ui
                    .interact(
                        line,
                        ui.make_persistent_id(("group", &h.title)),
                        Sense::click(),
                    )
                    .on_hover_cursor(CursorIcon::PointingHand);
                if answer.hovered() {
                    outline(ui, line, c.line);
                }
                let arrow = answer
                    .interact_pointer_pos()
                    .is_some_and(|pt| pt.x < left + 20.);
                if answer.clicked() && (arrow || h.folded) || answer.double_clicked() && !arrow {
                    fold = Some(h.title.clone());
                } else if answer.clicked() {
                    let add = ui.input(|i| i.modifiers.command) || tab.checks;
                    pick_group = Some((h.title.clone(), add));
                }
            }
            for i in plan.touched(viewport).into_iter().flatten() {
                {
                    let row = plan.cell(i).translate(base);
                    let w = row.width();
                    // Partie de la ligne occupée par le nom.
                    let mut lead = row;
                    if details {
                        lead.min.x += name_at;
                        if frozen {
                            lead.min.x = lead.min.x.max(body.left());
                        }
                        lead.max.x = lead.min.x + name_width;
                    }
                    let parts = self.thumbs.boxes(ui.ctx(), row, tab.entry(i), style);
                    let zone = match self.settings.general.click_zone {
                        _ if pictures => parts[0],
                        _ if !details => grip(ui.ctx(), row, tab.entry(i), mode, name_width, pad),
                        general::Zone::Row => row,
                        general::Zone::Column => lead,
                        general::Zone::Name => {
                            grip(ui.ctx(), lead, tab.entry(i), mode, name_width, pad)
                        }
                    };
                    let response = ui.interact(
                        zone,
                        ui.make_persistent_id(("file", i)),
                        Sense::click_and_drag(),
                    );
                    let response = if pictures {
                        response.union(ui.interact(
                            parts[1],
                            ui.make_persistent_id(("nom", i)),
                            Sense::click_and_drag(),
                        ))
                    } else {
                        response
                    };
                    // Pour les lecteurs d'écran.
                    response.widget_info(|| {
                        let e = tab.entry(i);
                        let chosen = tab.selection.paths.contains(&e.path);
                        let title = format!("{}, {}, {}", e.name, e.kind, size(e.bytes));
                        egui::WidgetInfo::selected(egui::Role::ListItem, true, chosen, title)
                    });
                    if response.drag_started()
                        && let Some(from) = ui.input(|s| s.pointer.press_origin())
                    {
                        let e = tab.entry(i);
                        let chosen = tab.selection.paths.contains(&e.path);
                        let middle = ui.input(|s| s.pointer.middle_down());
                        let held = !details
                            || grip(ui.ctx(), lead, e, mode, name_width, pad).contains(from);
                        if !middle && held {
                            if !chosen {
                                tab.select(i, false, false);
                            }
                            response.dnd_set_drag_payload(selected(tab));
                        } else {
                            lasso_from = Some(from);
                        }
                    }
                    let blocked = ranging.is_some()
                        && !ui
                            .input(|s| s.pointer.latest_pos())
                            .is_some_and(|pos| inside(row, pos));
                    if tab.entry(i).dir
                        && !blocked
                        && let Some(files) = response.dnd_release_payload::<Vec<PathBuf>>()
                    {
                        action = dropped(&files, tab.entry(i).path.clone(), asked(ui));
                    }
                    let into = !tab.entry(i).dir
                        && !blocked
                        && archives::suffix(&tab.entry(i).path).is_some();
                    let after = kinds::find(&self.settings.kinds, tab.entry(i))
                        .and_then(|k| kinds::action(&k.drop));
                    if !blocked
                        && (into || after.is_some())
                        && let Some(files) = response.dnd_release_payload::<Vec<PathBuf>>()
                        && !files.contains(&tab.entry(i).path)
                    {
                        // Une archive reçoit les fichiers comme un dossier.
                        action = match after {
                            Some(a) => Some(With(files.to_vec(), Box::new(a))),
                            None => dropped(&files, tab.entry(i).path.clone(), asked(ui)),
                        };
                    }
                    if response.middle_clicked() {
                        let own = kinds::find(&self.settings.kinds, tab.entry(i));
                        let own = own.and_then(|k| kinds::action(&k.clicks[3]));
                        let id = &self.settings.general.middle;
                        if own.is_some() {
                            if !tab.selection.paths.contains(&tab.entry(i).path) {
                                tab.select(i, false, false);
                            }
                            action = own;
                        } else if id == "open-tab" {
                            if tab.entry(i).dir {
                                action = Some(OpenTab(tab.entry(i).path.clone()));
                            }
                        } else if let Some(command) = commands::find(id) {
                            if !tab.selection.paths.contains(&tab.entry(i).path) {
                                tab.select(i, false, false);
                            }
                            action = Some(command.action.clone());
                        }
                    }
                    if response.clicked()
                        || (response.secondary_clicked()
                            && !tab.selection.paths.contains(&tab.entry(i).path))
                    {
                        let m = ui.input(|s| s.modifiers);
                        let sticky = self.settings.general.sticky_clicks;
                        tab.select(i, m.command || tab.checks || sticky, m.shift);
                    }
                    let arrow = response.clicked()
                        && details
                        && !tab.checks
                        && tab.entry(i).dir
                        && response.interact_pointer_pos().is_some_and(|pt| {
                            let x = pt.x - lead.left() - tab.entry(i).depth as f32 * 16.;
                            (0.0..16.).contains(&x)
                        });
                    if arrow && !special && !tab.entry(i).link {
                        action = Some(Expand(tab.entry(i).path.clone()));
                    } else if response.double_clicked()
                        || arrow
                        || self.settings.general.single_click
                            && response.clicked()
                            && ui.input(|i| i.modifiers.is_none())
                    {
                        tab.select(i, false, false);
                        let m = ui.input(|s| s.modifiers);
                        let click = if m.command {
                            1
                        } else if m.shift {
                            2
                        } else {
                            0
                        };
                        action = (click > 0)
                            .then(|| kinds::find(&self.settings.kinds, tab.entry(i)))
                            .flatten()
                            .and_then(|k| kinds::action(&k.clicks[click]))
                            .or(Some(Open));
                    }
                    response.context_menu(|ui| {
                        if let Some(a) = barview::rows(ui, &self.bars.context, live) {
                            action = Some(a);
                        }
                        if let Some(k) = kinds::find(&self.settings.kinds, tab.entry(i))
                            && let Some(a) = kinds::rows(ui, k)
                        {
                            action = Some(a);
                        }
                    });
                    let focused = active && tab.selection.cursor == Some(i);
                    if tab
                        .rename
                        .as_ref()
                        .is_some_and(|r| r.path == tab.entry(i).path)
                    {
                        renaming = Some(match mode {
                            View::Details | View::Rich => {
                                let indent = tab.entry(i).depth as f32 * 16.;
                                let mut area = lead;
                                area.min.x += indent + pad;
                                Rect::from_center_size(
                                    area.center(),
                                    vec2(area.width(), narrow.min(area.height())),
                                )
                            }
                            View::List | View::Small => {
                                rect(row.left() + 28., row.top(), w - 30., row.height())
                            }
                            View::Tiles => rect(row.left() + 30., row.top() + 5., w - 34., 22.),
                            View::Thumbnails | View::Large => {
                                rect(row.left() + 2., parts[1].top(), w - 4., 22.)
                            }
                        });
                    }
                    let e = tab.entry(i);
                    let selected = tab.selection.paths.contains(&e.path);
                    let cell = row;
                    let row = if pictures { cell } else { zone };
                    let row_left = cell.left();
                    if zebra && i % 2 == 1 {
                        fill(ui, cell, c.line.gamma_multiply(0.35));
                    }
                    if lined {
                        fill(ui, rect(cell.left(), cell.bottom() - 1., w, 1.), c.line);
                    }
                    if pictures {
                        // Le nom porte la couleur ; l'image n'a qu'un voile.
                        let tint = if selected {
                            Some(if active { c.selected } else { c.line })
                        } else {
                            response.hovered().then_some(c.hover)
                        };
                        if let Some(tint) = tint {
                            let p = ui.painter();
                            p.rect_filled(parts[0], 4., tint.gamma_multiply(0.45));
                            p.rect_filled(parts[1], 4., tint);
                        }
                        if focused && !selected {
                            ui.painter().rect_stroke(
                                parts[1],
                                4.,
                                Stroke::new(1., c.dim),
                                StrokeKind::Inside,
                            );
                        }
                    } else {
                        if focused && !selected {
                            outline(ui, row, c.dim);
                        }
                        if selected {
                            fill(ui, row, if active { c.selected } else { c.line });
                            if active {
                                outline(ui, row, BLUE.gamma_multiply(0.4))
                            }
                        } else if response.hovered() {
                            fill(ui, row, c.hover)
                        }
                    }
                    let mark = Some(&e.mark).filter(|m| **m != Default::default());
                    let label = labels::get(e.mark.label);
                    let color = if label.is_some() {
                        labels::color(e.mark.label)
                    } else if e.dir {
                        c.folder
                    } else {
                        c.text
                    };
                    if let Some(l) = &label {
                        let ink = labels::color(e.mark.label);
                        fill(ui, rect(row.left(), row.top(), 3., row.height()), ink);
                        if l.fill && !selected {
                            fill(ui, row, ink.gamma_multiply(0.14));
                        }
                    }
                    if self.settings.general.tips && self.dialog.is_none() {
                        let tip = tips::Tip {
                            entry: e,
                            mark,
                            folder: e.path.parent().filter(|_| special),
                            picture: self.settings.general.tip_picture
                                && !(mode == View::Thumbnails && side >= 160),
                        };
                        let own = kinds::find(&self.settings.kinds, e).map(|k| &k.tip);
                        let fields = own
                            .filter(|f| !f.is_empty())
                            .unwrap_or(&self.settings.general.tip_fields[tips::kind(e)]);
                        let (details, thumbs) = (&mut self.details, &mut self.thumbs);
                        response.clone().on_hover_ui(|ui| {
                            tip.show(ui, fields, details, thumbs, c);
                        });
                    }
                    if pictures {
                        self.thumbs.draw(ui, row, e, style, c);
                    } else if matches!(mode, View::List | View::Small) {
                        entry_icon(ui, row.left_center() + vec2(15., 0.), themes::SMALL, e);
                        let area = rect(cell.left() + 28., cell.top(), w - 32., cell.height());
                        if let Some(hit) = shown_typing.as_deref() {
                            highlight(ui, area, &e.name, hit);
                        }
                        text(ui, area, &e.name, color, Align::LEFT);
                    } else if mode == View::Tiles {
                        let pad = if !e.dir && video::is_video(&e.path) {
                            let frame = rect(cell.left() + 4., cell.top() + 4., 52., 45.);
                            if !self
                                .thumbs
                                .paint(ui, frame, e, thumbnails::Style::simple(52), c)
                            {
                                entry_icon(ui, frame.center(), 32., e);
                            }
                            62.
                        } else {
                            entry_icon(ui, row.left_center() + vec2(16., 0.), themes::SMALL, e);
                            32.
                        };
                        text(
                            ui,
                            rect(cell.left() + pad, cell.top() + 6., w - pad - 3., 20.),
                            &e.name,
                            color,
                            Align::LEFT,
                        );
                        let own = kinds::find(&self.settings.kinds, e).map(|k| &k.tile);
                        let sub = if let Some(own) = own.filter(|f| !f.is_empty()) {
                            let parts: Vec<_> = own.iter().map(|k| e.text(*k)).collect();
                            parts.join("  ·  ")
                        } else if e.dir {
                            e.kind.clone()
                        } else {
                            format!("{}  ·  {}", e.kind, size(e.bytes))
                        };
                        text(
                            ui,
                            rect(cell.left() + pad, cell.top() + 25., w - pad - 3., 20.),
                            &sub,
                            c.dim,
                            Align::LEFT,
                        );
                    } else {
                        let mut x = cell.left() + if frozen { name_width } else { 0. };
                        for &k in &turn {
                            let (col, cw) = &cols[k];
                            if frozen && k == 0 {
                                x = cell.left().max(body.left());
                            }
                            let full = rect(x, cell.top(), *cw, cell.height());
                            let mut cell = full.shrink2(vec2(5., 0.));
                            x += cw;
                            if frozen && k == 0 && full.left() > row_left {
                                fill(ui, full, back);
                                if selected {
                                    fill(ui, full, if active { c.selected } else { c.line });
                                }
                            }
                            if lined {
                                let edge = rect(full.right() - 1., full.top(), 1., full.height());
                                fill(ui, edge, c.line);
                            }
                            if cell.right() < body.left() || cell.left() > body.right() {
                                continue;
                            }
                            let align = if col.right() {
                                Align::RIGHT
                            } else {
                                Align::LEFT
                            };
                            if *col == Column::Name {
                                cell.min.x += e.depth as f32 * 16.;
                                if tab.checks {
                                    let check = rect(cell.left(), cell.center().y - 6., 12., 12.);
                                    outline(ui, check, c.dim);
                                    if selected {
                                        fill(ui, check.shrink(2.), BLUE);
                                    }
                                    cell.min.x += 4.;
                                } else if e.dir {
                                    tri(
                                        ui,
                                        cell.left_center() + vec2(3., 0.),
                                        !tab.expanded.contains(&e.path),
                                        c.folder,
                                    )
                                }
                                if mode == View::Rich {
                                    let side = f32::from(style.side);
                                    let frame = rect(cell.left() + 9., row.top() + 4., side, side);
                                    if !self.thumbs.paint(ui, frame, e, style, c) {
                                        let side = themes::large(frame.size());
                                        entry_icon(ui, frame.center(), side, e);
                                    }
                                } else {
                                    let at = cell.left_center() + vec2(19., 0.);
                                    entry_icon(ui, at, themes::SMALL, e);
                                }
                                cell.min.x += pad;
                                if let Some(hit) = shown_typing.as_deref() {
                                    highlight(ui, cell, &e.name, hit);
                                }
                                text(ui, cell, &e.name, color, align);
                                continue;
                            }
                            let value = match col.need() {
                                Some(_) if e.dir => String::new(),
                                Some(need) => match self.details.get(e, need) {
                                    Some(info) => info.text(*col),
                                    None => "…".into(),
                                },
                                None if *col == Column::Location => {
                                    let folder = e.path.parent().unwrap_or(&tab.path);
                                    let relative = folder.strip_prefix(&tab.path).unwrap_or(folder);
                                    if relative.as_os_str().is_empty() {
                                        ".".into()
                                    } else {
                                        relative.display().to_string()
                                    }
                                }
                                None if near && *col == Column::Date => {
                                    columns::near(e.modified, now).unwrap_or_else(|| e.text(*col))
                                }
                                None => e.text(*col),
                            };
                            if bars && *col == Column::Size && e.bytes > 0 && largest > 0 {
                                // Racine carrée : les petits fichiers restent visibles.
                                let part = (e.bytes as f32 / largest as f32).sqrt();
                                let mut bar = full.shrink2(vec2(2., 3.));
                                bar.min.x = bar.max.x - bar.width() * part;
                                fill(ui, bar, BLUE.gamma_multiply(0.22));
                            }
                            if !value.is_empty() {
                                let tint = match col {
                                    Column::Location => c.dim,
                                    Column::Group => c.folder,
                                    _ => color,
                                };
                                text(ui, cell, &value, tint, align);
                            }
                        }
                    }
                }
            }
        });
        let scrolled = shown.state.clamped_offset();
        tab.shift = scrolled.x;
        let offset = if sideways { scrolled.x } else { scrolled.y };
        let origin = body.min.to_vec2() - scrolled;
        if let Some(files) = ranging
            && let Some(pos) = ui.input(|i| i.pointer.latest_pos())
            && body.contains(pos)
            && widgets::on_top(ui, pos)
        {
            let at = pos - origin;
            let into = plan
                .touched(Rect::from_min_size(at, vec2(0.5, 0.5)))
                .first()
                .is_some_and(|r| {
                    let e = tab.entry(r.start);
                    e.dir && !files.contains(&e.path) && inside(plan.cell(r.start), at)
                });
            if !into {
                let (n, line) = plan.gap(at, tab.filtered.len());
                fill(
                    &ui.new_child(egui::UiBuilder::new().max_rect(body)),
                    line.translate(origin).intersect(body),
                    BLUE,
                );
                if ui.input(|i| i.pointer.primary_released()) {
                    egui::DragAndDrop::clear_payload(ui.ctx());
                    action = Some(Reorder(files.to_vec(), n));
                }
            }
        }
        if let Some(from) = lasso_from {
            let mode = ui.input(|i| {
                if i.modifiers.command || tab.checks || i.pointer.middle_down() {
                    Mode::Invert
                } else if i.modifiers.shift {
                    Mode::Add
                } else {
                    Mode::Replace
                }
            });
            tab.lasso = Some(Lasso::new(from - origin, mode, tab, offset));
        }
        if let Some(pos) = pointer {
            let ctx = ui.ctx().clone();
            let thumbs = &self.thumbs;
            let boxes = |cell: Rect, e: &Entry| {
                if pictures {
                    thumbs.boxes(&ctx, cell, e, style)
                } else {
                    [grip(&ctx, cell, e, mode, 0., pad); 2]
                }
            };
            tab.drag_lasso(pos - origin, &plan, (!details).then_some(&boxes));
        }
        if let Some(lasso) = &mut tab.lasso {
            lasso.offset = offset;
            let area = lasso.rect().translate(origin);
            let painter = ui.painter().with_clip_rect(body);
            painter.rect_filled(area, 0., BLUE.gamma_multiply(0.18));
            painter.rect_stroke(area, 0., Stroke::new(1., BLUE), StrokeKind::Inside);
        }
        let edited = match (renaming, &mut tab.rename) {
            (Some(area), Some(rename)) => {
                let mut layer = child(ui, body, "renommer");
                rename.ui(&mut layer, area, c)
            }
            _ => None,
        };
        if let Some(typed) = &shown_typing {
            let count = typing::hits(tab, typed).len();
            let label = match count {
                0 => format!("{typed}   ·   aucun nom"),
                1 => format!("{typed}   ·   1 nom"),
                n => format!("{typed}   ·   {n} noms, F3 pour le suivant"),
            };
            let w = width(ui, &label) + 20.;
            let area = rect(body.left() + 8., body.bottom() - 32., w, 24.);
            ui.painter().rect_filled(area, 4., BLUE);
            text(ui, area, &label, Color32::WHITE, Align::Center);
        }
        if ui.is_enabled()
            && let Some(pos) = ui.input(|i| i.pointer.latest_pos())
            && r.contains(pos)
            && widgets::on_top(ui, pos)
        {
            // Boutons latéraux de la souris.
            if ui.input(|i| i.pointer.button_pressed(PointerButton::Extra1)) {
                action = Some(Back);
            }
            if ui.input(|i| i.pointer.button_pressed(PointerButton::Extra2)) {
                action = Some(Forward);
            }
            let (turn, mods) = ui.input(|i| {
                let turn: f32 = i
                    .events
                    .iter()
                    .map(|e| match e {
                        egui::Event::MouseWheel { delta, .. } => delta.y + delta.x,
                        _ => 0.,
                    })
                    .sum();
                (turn, i.modifiers)
            });
            if turn != 0. && body.contains(pos) {
                if mods.command_only() && mode != View::Details {
                    wheel = Some(turn);
                } else if mods.shift_only() && (!details || total <= body.width() + 0.5) {
                    action = Some(if turn > 0. { Back } else { Forward });
                }
            }
        }
        if let Some(title) = fold {
            tab.fold(&title);
        } else if let Some((title, add)) = pick_group {
            tab.select_group(&title, add);
        }
        pane.plan = plan;
        if let Some(turn) = wheel {
            let step = if turn > 0. { 16 } else { -16 };
            pane.side = pane
                .side
                .saturating_add_signed(step)
                .clamp(thumbnails::MIN, thumbnails::MAX);
            if pane.view != View::Rich {
                pane.view = View::Thumbnails;
            }
        }
        if let Some((col, w)) = resize
            && let Some(s) = pane.layout.iter_mut().find(|s| s.col == col)
        {
            s.width = w.round() as u16;
        }
        if let Some((from, to)) = reorder {
            columns::shift(&mut pane.layout, from, to);
        }
        let tabs_y = if top_tabs { tabs_at } else { body.bottom() };
        let tabs = rect(r.left(), tabs_y, r.width(), 26.);
        fill(ui, tabs, c.face);
        fill(ui, rect(tabs.left(), tabs.top(), tabs.width(), 1.), c.edge);
        let mut left = tabs.left();
        let mut tab_line = None;
        let mut hovered = None;
        let cap = ((tabs.width() - 56.) / pane.tabs.len() as f32).clamp(72., 188.);
        let max_tabs = ((tabs.width() - 56.) / cap).floor().max(1.) as usize;
        let start = (pane.current + 1).saturating_sub(max_tabs);
        for (i, t) in pane.tabs.iter().enumerate().skip(start).take(max_tabs) {
            let label = match (t.locked, &t.home) {
                (_, Some(_)) => format!("◦ {}", t.label()),
                (true, _) => format!("• {}", t.label()),
                _ => t.label(),
            };
            let w = (width(ui, &label) + 42.).min(cap);
            let slot = rect(left, tabs.top(), w, 25.);
            let resp = ui
                .interact(
                    slot,
                    ui.make_persistent_id(("tab", i)),
                    Sense::click_and_drag(),
                )
                .on_hover_text(t.path.display().to_string());
            if resp.drag_started_by(PointerButton::Primary) {
                resp.dnd_set_drag_payload(TabDrag(p, i));
            }
            if resp.dnd_hover_payload::<TabDrag>().is_some() {
                let after = ui
                    .input(|s| s.pointer.latest_pos())
                    .is_some_and(|pos| pos.x > slot.center().x);
                let x = if after { slot.right() } else { slot.left() };
                fill(ui, rect(x - 1., slot.top(), 3., 25.), BLUE);
                tab_line = Some(i + usize::from(after));
            }
            if pane.current == i {
                fill(ui, slot, c.bg);
                fill(
                    ui,
                    rect(left, slot.bottom() - 2., w, 2.),
                    if active { c.src } else { c.dst },
                )
            } else if resp.hovered() {
                fill(ui, slot, c.hover)
            }
            if t.color > 0 {
                let ink = dialogs::tint(usize::from(t.color));
                fill(ui, slot.shrink2(vec2(1., 0.)), ink.gamma_multiply(0.22));
                fill(ui, rect(left + 1., slot.top(), w - 2., 3.), ink);
            }
            fill(
                ui,
                rect(slot.right() - 1., slot.top() + 1., 1., 24.),
                c.edge,
            );
            widgets::place(
                ui,
                slot.left_center() + vec2(12., 0.),
                Icon::Folder,
                Some(&t.path),
            );
            text(
                ui,
                rect(left + 24., slot.top(), w - 28., 25.),
                &label,
                c.text,
                Align::LEFT,
            );
            if let Some(files) = resp.dnd_release_payload::<Vec<PathBuf>>() {
                action = dropped(&files, t.path.clone(), asked(ui));
            } else if i != pane.current && resp.dnd_hover_payload::<Vec<PathBuf>>().is_some() {
                hovered = Some(i);
            }
            if resp.clicked() {
                action = Some(SwitchTab(i))
            }
            if resp.middle_clicked() {
                action = Some(CloseTab(i))
            }
            resp.context_menu(|ui| {
                if let Some(a) = barview::rows(ui, &self.bars.contexts[bars::TAB], live) {
                    self.clicked_tab = Some(i);
                    action = Some(a);
                }
            });
            left += w;
        }
        if let Some(i) = hovered {
            // Clé propre à l'onglet : deux onglets peuvent montrer le même dossier.
            let key = PathBuf::from(format!("onglet {p} {i}"));
            if self.hovering(&key) {
                action = Some(SwitchTab(i));
            }
        }
        let pane = &mut self.panes[p];
        // Onglet lâché sur la bande, de ce volet ou de l'autre.
        let strip = ui.interact(tabs, ui.make_persistent_id("bande"), Sense::hover());
        let over = ui
            .input(|s| s.pointer.latest_pos())
            .is_some_and(|pos| tabs.contains(pos));
        if over
            && ui.input(|s| s.pointer.any_released())
            && let Some(drag) = egui::DragAndDrop::payload::<TabDrag>(ui.ctx())
        {
            egui::DragAndDrop::clear_payload(ui.ctx());
            let at = tab_line.unwrap_or(pane.tabs.len());
            action = Some(MoveTab(drag.0, drag.1, p, at));
        }
        drop(strip);
        if button(
            ui,
            rect(left, tabs.top() + 1., 24., 24.),
            "new-tab",
            Icon::Plus,
            "",
            false,
        )
        .on_hover_text(t("Nouvel onglet    Ctrl+T"))
        .clicked()
        {
            action = Some(NewTab)
        }
        if pane.tabs.len() > 1 {
            let resp = button(
                ui,
                rect(tabs.right() - 25., tabs.top() + 1., 23., 24.),
                "list-tabs",
                Icon::Menu,
                "",
                false,
            );
            Popup::menu(&resp).show(|ui| {
                for (i, t) in pane.tabs.iter().enumerate() {
                    let text = format!("{}    {}", t.label(), t.path.display());
                    if ui.button(text).clicked() {
                        action = Some(SwitchTab(i));
                        ui.close()
                    }
                }
            });
        }
        let status = rect(r.left(), r.bottom() - 23., r.width(), 23.);
        fill(ui, status, c.face);
        fill(
            ui,
            rect(status.left(), status.top(), status.width(), 1.),
            c.line,
        );
        let bar_width = if status.width() >= 430. { 43. } else { 27. };
        let disk = if status.width() >= 350. && self.settings.general.status_space {
            let free = pane.tab().list.space.map_or(0, |s| s.0);
            let label = width(ui, &format!("{} libres", size(free))) + 10.;
            status.right() - bar_width - label.max(86.)
        } else {
            status.right() - 4.
        };
        let slider_width = (status.width() * 0.235).clamp(72., 136.);
        let slider_width = if self.settings.general.status_slider {
            slider_width
        } else {
            0.
        };
        let slider = rect(
            disk - slider_width - 5.,
            status.top() + 1.,
            slider_width,
            21.,
        );
        let left_status = rect(
            status.left(),
            status.top(),
            slider.left() - status.left() - 2.,
            status.height(),
        );
        if self.settings.general.status_slider && thumbnails::slider(ui, slider, &mut pane.side, c)
        {
            if pane.view != View::Rich {
                pane.view = View::Thumbnails;
            }
            pane.tab_mut().reveal = pane.tab().selection.cursor;
            ui.ctx().request_repaint();
        }
        if self.dialog.is_none()
            && ui.input(|i| {
                i.pointer.hover_pos().is_some_and(|pt| body.contains(pt))
                    && self.customize.is_none()
                    && !i.raw.dropped_files.is_empty()
            })
        {
            let files = ui.input(|i| {
                i.raw
                    .dropped_files
                    .iter()
                    .map(|f| f.path().to_owned())
                    .collect::<Vec<_>>()
            });
            if !files.is_empty() {
                action = Some(Action::Drop(files, pane.tab().path.clone(), false));
            }
        }
        if let Some(files) = clicked_blank.dnd_release_payload::<Vec<PathBuf>>() {
            action = dropped(&files, pane.tab().path.clone(), asked(ui));
        }
        if active && let Some(job) = self.queue.running.first() {
            let fraction = job.progress.fraction();
            let summary = format!(
                "{:.0} % · File ({}) · {} · {}",
                fraction * 100.,
                self.queue.waiting.len(),
                job.label,
                job.progress.status()
            );
            if ui
                .interact(left_status, ui.make_persistent_id("jobs"), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(format!("{summary}\nAfficher les transferts et le journal"))
                .clicked()
            {
                action = Some(Tool(Panel::Queue));
            }
            text(
                ui,
                left_status.shrink2(vec2(6., 0.)),
                &summary,
                c.text,
                Align::LEFT,
            );
            let rail = rect(
                left_status.left(),
                left_status.bottom() - 3.,
                left_status.width(),
                3.,
            );
            fill(ui, rail, c.edge);
            fill(
                ui,
                rect(rail.left(), rail.top(), rail.width() * fraction, 3.),
                BLUE,
            );
        } else if active
            && let Some((msg, time)) = &self.toast
            && time.elapsed() < Duration::from_secs(4)
        {
            text(
                ui,
                left_status.shrink2(vec2(6., 0.)),
                msg,
                c.text,
                Align::LEFT,
            )
        } else {
            let left_status = sieve_pill(ui, left_status, pane.tab_mut());
            let zone = ui.interact(
                left_status,
                ui.make_persistent_id("champs d’état"),
                Sense::click(),
            );
            let general = &mut self.settings.general;
            Popup::context_menu(&zone)
                .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                .show(|ui| {
                    ui.strong(t("Barre d’état"));
                    let mut changed = status::chooser(ui, &mut general.status);
                    ui.separator();
                    changed |= ui
                        .checkbox(&mut general.status_slider, t("Curseur de taille"))
                        .changed();
                    changed |= ui
                        .checkbox(&mut general.status_space, t("Espace disque"))
                        .changed();
                    self.dirty |= changed;
                });
            let (view, origin) = (pane.view, pane.origin.clone());
            status::Bar {
                tab: pane.tab_mut(),
                view,
                origin: &origin,
                details: &mut self.details,
                fields: &general.status,
            }
            .show(ui, left_status, c);
        }
        if disk < status.right() - 4.
            && let Some((free, total)) = pane.tab().list.space
        {
            let bar = rect(disk, status.center().y - 3., bar_width, 6.);
            let used = 1. - (free as f32 / total.max(1) as f32).clamp(0., 1.);
            ui.painter().rect_filled(bar, 3., c.edge);
            ui.painter().rect_filled(
                rect(disk, bar.top(), bar.width() * used, 6.),
                3.,
                widgets::rgb(0x3da9d6),
            );
            let label = rect(
                bar.right() + 4.,
                status.top(),
                status.right() - bar.right() - 6.,
                23.,
            );
            text(
                ui,
                label,
                &format!("{} libres", size(free)),
                c.text,
                Align::RIGHT,
            );
            ui.interact(
                bar.union(label),
                ui.make_persistent_id("space"),
                Sense::hover(),
            )
            .on_hover_text(format!("{} libres sur {}", size(free), size(total)));
        }
        if let Some(edited) = edited {
            self.finish_rename(p, edited);
        }
        if let Some(a) = action {
            self.pending = Some((p, a))
        }
    }
}

/// Rappelle le filtre d'affichage. Un clic montre tout.
fn sieve_pill(ui: &mut Ui, r: Rect, t: &mut Tab) -> Rect {
    if !t.sieve.active() {
        return r;
    }
    let label = format!("{} masqué(s)  ×", t.masked);
    let w = (width(ui, &label) + 14.).min(r.width());
    let area = rect(r.left() + 2., r.top() + 2., w, 19.);
    let id = ui.make_persistent_id(("filtre actif", r.left() as i32));
    let response = ui
        .interact(area, id, Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(format!(
            "Filtre : {}\nCliquer pour tout afficher",
            t.sieve.label()
        ));
    ui.painter().rect_filled(area, 4., BLUE);
    text(ui, area, &label, Color32::WHITE, Align::Center);
    if response.clicked() {
        t.sieve = Default::default();
        t.refilter();
    }
    let mut rest = r;
    rest.min.x = area.right() + 4.;
    rest
}

fn video_controls(ui: &mut Ui, area: Rect, player: &mut video::Player, c: Colors) {
    let mut display = area;
    display.max.y -= 54.;
    let footer = rect(area.left(), display.bottom(), area.width(), 54.);
    fill(ui, footer, c.face);
    if let Some(tex) = &player.texture
        && player.error.is_none()
    {
        let original = tex.resolution_vec2();
        let scale = (display.width() / original.x).min(display.height() / original.y);
        ui.painter().image(
            tex.id(),
            Rect::from_center_size(display.center(), original * scale),
            rect(0., 0., 1., 1.),
            Color32::WHITE,
        );
    } else if let Some(error) = &player.error {
        let mut place = child(ui, display.shrink(8.), "video-error");
        place.centered_and_justified(|ui| ui.label(error));
    } else if player.audio_only {
        text(ui, display, "Audio", c.dim, Align::Center);
    } else {
        text(ui, display, "Chargement…", c.dim, Align::Center);
    }
    let toggle = button(
        ui,
        rect(footer.left() + 4., footer.top() + 23., 30., 27.),
        "play",
        if player.playing {
            Icon::Pause
        } else {
            Icon::Play
        },
        "",
        false,
    )
    .on_hover_text(if player.playing {
        t("Pause")
    } else {
        t("Lecture")
    });
    let surface = ui.interact(display, ui.make_persistent_id("video"), Sense::click());
    if toggle.clicked() || surface.clicked() {
        player.toggle(ui.ctx())
    }
    let current = player.scrub.unwrap_or(player.position);
    let mut time = video::clock(current);
    if let Some(duration) = player.duration {
        time.push_str(&format!(" / {}", video::clock(duration)));
        let track = rect(
            footer.left() + 10.,
            footer.top() + 3.,
            footer.width() - 20.,
            18.,
        );
        let resp = ui
            .interact(
                track,
                ui.make_persistent_id("seek"),
                Sense::click_and_drag(),
            )
            .on_hover_cursor(CursorIcon::PointingHand);
        let proportion = (current / duration).clamp(0., 1.) as f32;
        let knob = track.left_center() + vec2(proportion * track.width(), 0.);
        ui.painter().line_segment(
            [track.left_center(), track.right_center()],
            Stroke::new(3., c.edge),
        );
        ui.painter()
            .line_segment([track.left_center(), knob], Stroke::new(3., BLUE));
        ui.painter().circle_filled(knob, 5., BLUE);
        if (resp.clicked() || resp.dragged())
            && let Some(pt) = resp.interact_pointer_pos()
        {
            player.scrub =
                Some(duration * f64::from(((pt.x - track.left()) / track.width()).clamp(0., 1.)));
        }
        if (resp.clicked() || resp.drag_stopped())
            && let Some(at) = player.scrub.take()
        {
            player.start(ui.ctx(), at, player.playing)
        }
    }
    let right = rect(
        footer.left() + 40.,
        footer.top() + 22.,
        footer.width() - 46.,
        28.,
    );
    text(ui, right, &time, c.text, Align::LEFT);
    if !player.audio_only
        && right.width() > width(ui, &time) + 45.
        && button(
            ui,
            rect(right.right() - 45., right.top(), 45., 26.),
            "audio",
            Icon::None,
            "Son",
            player.sound,
        )
        .on_hover_text(t("Activer ou couper le son"))
        .clicked()
    {
        player.toggle_sound();
    }
}
