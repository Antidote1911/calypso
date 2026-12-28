//! Visionneuse d'images intégrée : elle remplit la fenêtre de Calypso, ou
//! l'écran. Zoom à la molette, déplacement en tirant, rotation de l'affichage.
use super::*;
use egui::{Color32, Mesh, Pos2, Rect, Sense, Shape, TextureHandle, Vec2, pos2, vec2};
use lang::t;
use std::sync::Arc;
use widgets::{Colors, Icon, button, child, fill, rect};

/// Plus grand côté décodé quand la visionneuse est ouverte.
pub const LARGE: u32 = 8192;
/// Dans le volet d'aperçu.
pub const SMALL: u32 = 960;
const BAR: f32 = 34.;
/// Largeur minimale de la colonne de miniatures.
const STRIP: f32 = 70.;
/// Limites du curseur de zoom.
const ZOOMS: (f32, f32) = (0.05, 8.);

#[derive(Default)]
pub struct Stage {
    /// Pixels de l'écran par pixel de l'image. Zéro : ajuster à la fenêtre.
    zoom: f32,
    pan: Vec2,
    /// Quarts de tour vers la droite.
    turns: u8,
    /// La fenêtre occupe tout l'écran.
    pub full: bool,
    /// Ouverte directement en plein écran : F11 la referme.
    pub from_full: bool,
    /// Rangs, dans la liste du volet, des fichiers que l'on peut montrer.
    files: Vec<usize>,
    source: Option<Arc<Vec<(String, usize)>>>,
    /// Dernier fichier amené au milieu des miniatures.
    followed: Option<PathBuf>,
    /// Aperçu rapide, posé sur la liste.
    pub quick: bool,
    /// Fenêtre réservée à la visionneuse : la fermer ferme tout.
    pub solo: bool,
    /// La visionneuse s'ouvrira dès que le fichier sera choisi.
    pub starting: bool,
    /// Image comparée à celle de la sélection.
    pub second: Option<(PathBuf, TextureHandle)>,
    /// Fenêtre à prévenir quand la sélection change, et dernier fichier montré.
    follower: Option<(PathBuf, Option<PathBuf>, Instant)>,
}
/// Latitude et longitude en degrés.
pub type Place = (f64, f64);
pub const BACKS: [&str; 5] = ["Thème", "Noir", "Blanc", "Gris", "Damier"];
/// Photos retenues pendant un tri.
pub const KEPT: &str = "Photos retenues";
/// Boutons de la barre, avec le nom montré pour les choisir.
const BUTTONS: [(&str, &str); 11] = [
    ("bande", "Miniatures"),
    ("avant", "Précédente"),
    ("après", "Suivante"),
    ("réel", "Taille réelle"),
    ("adapter", "Adapter"),
    ("gauche", "Pivoter à gauche"),
    ("droite", "Pivoter à droite"),
    ("retenir", "Retenir"),
    ("diaporama", "Diaporama"),
    ("écran", "Plein écran"),
    ("externe", "Autre application"),
];

impl Stage {
    /// Une autre image est affichée.
    pub fn reset(&mut self) {
        self.zoom = 0.;
        self.pan = Vec2::ZERO;
        self.turns = 0;
    }
    pub fn turn(&mut self, quarters: u8) {
        self.turns = (self.turns + quarters) % 4;
        self.pan = Vec2::ZERO;
    }
    pub fn fit(&mut self) {
        self.zoom = 0.;
        self.pan = Vec2::ZERO;
    }
    /// Change l'échelle sans bouger le point `anchor`, compté depuis le centre.
    fn scale_to(&mut self, now: f32, wanted: f32, anchor: Vec2) {
        let next = wanted.clamp(0.02_f32.min(now), 32.);
        self.pan = anchor - (anchor - self.pan) * (next / now);
        self.zoom = next;
    }
    /// L'image ne peut pas quitter la fenêtre.
    fn hold(&mut self, shown: Vec2, body: Vec2) {
        let room = ((shown - body) / 2.).max(Vec2::ZERO);
        self.pan = self.pan.clamp(-room, room);
    }
}

/// Fichiers parcourus par les flèches et montrés en miniatures.
pub fn viewable(path: &Path) -> bool {
    is_image(path) || is_pdf(path) || video::is_video(path)
}
/// Position du curseur pour une échelle : chaque doublement prend la même place.
fn to_ratio(zoom: f32) -> f32 {
    (zoom / ZOOMS.0).ln() / (ZOOMS.1 / ZOOMS.0).ln()
}
fn from_ratio(ratio: f32) -> f32 {
    ZOOMS.0 * (ZOOMS.1 / ZOOMS.0).powf(ratio)
}

/// Échelle « Adapter ». Une petite image n'est pas agrandie, sauf si une
/// version plus nette arrive.
fn fitted(image: Vec2, body: Vec2, reduced: bool) -> f32 {
    let scale = (body.x / image.x).min(body.y / image.y).max(0.0001);
    if reduced { scale } else { scale.min(1.) }
}

/// Coins de la texture pour un nombre de quarts de tour vers la droite.
fn corners(turns: u8) -> [Pos2; 4] {
    let mut out = [pos2(0., 0.), pos2(1., 0.), pos2(1., 1.), pos2(0., 1.)];
    out.rotate_right(turns as usize % 4);
    out
}

fn draw(ui: &Ui, body: Rect, place: Rect, texture: &TextureHandle, turns: u8) {
    let mut mesh = Mesh::with_texture(texture.id());
    let spots = [
        place.left_top(),
        place.right_top(),
        place.right_bottom(),
        place.left_bottom(),
    ];
    for (pos, uv) in spots.into_iter().zip(corners(turns)) {
        mesh.vertices.push(egui::epaint::Vertex {
            pos,
            uv,
            color: Color32::WHITE,
        });
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    ui.painter_at(body).add(Shape::mesh(mesh));
}
/// Accord demandé avant d'ouvrir une carte en ligne.
pub fn map(ui: &mut Ui, app: &mut Calypso, path: &Path, place: &Option<Place>) -> bool {
    ui.heading(t("Lieu de la photo"));
    ui.label(name(path));
    let Some((lat, lon)) = place else {
        ui.spinner();
        return ui.button(t("Annuler")).clicked();
    };
    ui.label(format!("{lat:.5}, {lon:.5}"));
    ui.label(t("La carte s’ouvre dans votre navigateur.\nLe site openstreetmap.org recevra ces coordonnées."));
    let mut close = false;
    ui.horizontal(|ui| {
        if ui.button(t("Ouvrir la carte")).clicked() {
            let url =
                format!("https://www.openstreetmap.org/?mlat={lat}&mlon={lon}#map=15/{lat}/{lon}");
            app.program("xdg-open", vec![url.into()], "/".into());
            close = true;
        }
        if ui.button(t("Copier")).clicked() {
            app.ctx.copy_text(format!("{lat}, {lon}"));
            close = true;
        }
        close |= ui.button(t("Annuler")).clicked();
    });
    close
}

impl Calypso {
    /// Fond derrière l'image.
    fn photo_ground(&self, ui: &Ui, body: Rect, c: Colors) {
        let grey = Color32::from_gray;
        match self.settings.general.photo_back {
            1 => fill(ui, body, Color32::BLACK),
            2 => fill(ui, body, Color32::WHITE),
            3 => fill(ui, body, grey(119)),
            4 => {
                fill(ui, body, grey(200));
                let mut mesh = Mesh::default();
                let side = 12.;
                let (nx, ny) = ((body.width() / side) as i32, (body.height() / side) as i32);
                for y in 0..=ny {
                    for x in (y % 2..=nx).step_by(2) {
                        let at = body.min + vec2(x as f32, y as f32) * side;
                        let tile = Rect::from_min_size(at, Vec2::splat(side));
                        mesh.add_colored_rect(tile, grey(155));
                    }
                }
                ui.painter_at(body).add(Shape::mesh(mesh));
            }
            _ => fill(ui, body, c.bg),
        }
    }
    pub fn quick_look(&mut self) {
        if self.fullscreen.is_some() {
            self.close_viewer();
        } else if self.panes[self.active].tab().selection.paths.is_empty() {
            self.notify("Sélectionnez un fichier");
        } else {
            self.open_viewer(false);
            self.stage.quick = true;
        }
    }
    pub fn viewer_window(&mut self, linked: bool) {
        use instances::{NEW, VIEW, folder, spawn};
        let tab = self.panes[self.active].tab();
        let path = tab.first().map_or(tab.path.clone(), |e| e.path.clone());
        match spawn(&[NEW.as_ref(), VIEW.as_ref(), path.as_os_str()]) {
            Ok(id) if linked => {
                self.stage.follower =
                    folder().map(|d| (d.join(format!("{id}.sock")), Some(path), Instant::now()));
            }
            Ok(_) => {}
            Err(e) => self.notify(format!("Visionneuse · {e}")),
        }
    }
    /// Ouvre la visionneuse d'une fenêtre à part, et prévient celle qui suit.
    pub fn viewer_windows(&mut self) {
        let tab = self.panes[self.active].tab();
        if self.stage.starting {
            if tab.busy || tab.generation == 0 {
                return;
            }
            self.stage.starting = false;
            self.open_viewer(false);
            return;
        }
        let Some((socket, last, since)) = &mut self.stage.follower else {
            return;
        };
        if !socket.exists() {
            // Fermée, sauf pendant son démarrage.
            if since.elapsed() > Duration::from_secs(8) {
                self.stage.follower = None;
            }
            return;
        }
        let now = tab
            .selection
            .cursor
            .and_then(|i| tab.filtered.get(i))
            .map(|&i| &tab.list.rows[i])
            .filter(|e| !e.dir && tab.selection.paths.contains(&e.path))
            .map(|e| e.path.clone());
        if let Some(path) = now.filter(|p| Some(p) != last.as_ref()) {
            *last = Some(path.clone());
            let socket = socket.clone();
            std::thread::spawn(move || instances::call(&socket, &instances::Call::Show(path)));
        }
    }
    pub fn compare_photos(&mut self) {
        let list: Vec<_> = selected(self.panes[self.active].tab())
            .into_iter()
            .filter(|p| is_image(p))
            .collect();
        let [a, b] = &list[..] else {
            self.notify("Sélectionnez deux images");
            return;
        };
        let shown = self.panes[self.active].tab().selection.cursor;
        let tab = self.panes[self.active].tab();
        let first = shown
            .and_then(|i| tab.filtered.get(i))
            .map(|&i| tab.list.rows[i].path.clone());
        let other = if first.as_ref() == Some(b) { a } else { b }.clone();
        self.open_viewer(false);
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let pic = vault::fetch(&other).and_then(|p| files::decode_large(&p, LARGE));
            let pic = pic.map(files::pixels).map_err(|e| e.to_string());
            let _ = tx.send(Event::Second(other, pic));
            ctx.request_repaint();
        });
    }
    /// Fichier montré, ou choisi dans la liste.
    fn photo_path(&self) -> Option<PathBuf> {
        let tab = self.panes[self.active].tab();
        let shown = self.viewer.requested.clone();
        shown.or_else(|| tab.first().map(|e| e.path.clone()))
    }
    fn is_kept(&self) -> bool {
        self.viewer.requested.as_ref().is_some_and(|p| {
            let kept = self.settings.collections.get(KEPT);
            kept.is_some_and(|l| l.contains(p))
        })
    }
    /// Ajoute à la collection « Photos retenues », ou en retire.
    pub fn keep_photo(&mut self) {
        let Some(path) = self.photo_path().filter(|p| p.to_str().is_some()) else {
            self.notify("Sélectionnez une photo");
            return;
        };
        let list = self.settings.collections.entry(KEPT.into()).or_default();
        let message = if let Some(i) = list.iter().position(|p| *p == path) {
            list.remove(i);
            format!("Écartée · {} dans « {KEPT} »", list.len())
        } else {
            list.push(path);
            format!("Retenue · {} dans « {KEPT} »", list.len())
        };
        self.notify(message);
        self.dirty = true;
        self.update_collections();
    }
    pub fn wallpaper(&mut self) {
        let Some(path) = self
            .photo_path()
            .filter(|p| is_image(p) && !vault::inside(p))
        else {
            self.notify("Sélectionnez une image");
            return;
        };
        let script = dirs::config_dir()
            .map(|d| d.join("packarch/scripts/image"))
            .filter(|p| p.is_file());
        if let Some(script) = script {
            let args = vec!["--wallpaper".into(), path.into()];
            self.program(&script.to_string_lossy(), args, "/".into());
        } else if linux::installed("plasma-apply-wallpaperimage") {
            self.program("plasma-apply-wallpaperimage", vec![path.into()], "/".into());
        } else {
            // Le portail du bureau demande lui-même confirmation.
            let uri = linux::uri_list(std::slice::from_ref(&path));
            let args = [
                "call",
                "--session",
                "--dest",
                "org.freedesktop.portal.Desktop",
                "--object-path",
                "/org/freedesktop/portal/desktop",
                "--method",
                "org.freedesktop.portal.Wallpaper.SetWallpaperURI",
                "",
                uri.trim(),
                "{'show-preview': <true>}",
            ];
            let args = args.into_iter().map(Into::into).collect();
            self.program("gdbus", args, "/".into());
        }
        self.notify("Fond d’écran demandé au bureau");
    }
    pub fn print(&mut self) {
        let files = selected(self.panes[self.active].tab());
        if files.is_empty() {
            self.notify("Sélectionnez les fichiers à imprimer");
        } else if !linux::installed("lp") {
            self.notify("L’impression demande CUPS (commande « lp »), absent ici");
        } else {
            let mut args = vec!["--".into()];
            args.extend(files.into_iter().map(Into::into));
            self.program("lp", args, "/".into());
        }
    }
    pub fn locate(&mut self) {
        let Some(path) = self.photo_path() else {
            self.notify("Sélectionnez une photo");
            return;
        };
        if !linux::installed("exiftool") {
            self.notify("La lecture du lieu demande ExifTool");
            return;
        }
        let window = operations::Window::Map(path.clone(), None);
        self.dialog = Some(Dialog::Window(Box::new(window)));
        self.spawn(move || {
            let place = vault::fetch(&path).ok().and_then(|p| {
                let out = std::process::Command::new("exiftool")
                    .args([
                        "-config",
                        "",
                        "-n",
                        "-j",
                        "-GPSLatitude",
                        "-GPSLongitude",
                        "--",
                    ])
                    .arg(p)
                    .output()
                    .ok()?;
                let json: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
                Some((
                    json[0]["GPSLatitude"].as_f64()?,
                    json[0]["GPSLongitude"].as_f64()?,
                ))
            });
            Event::Place(path, place)
        });
    }
    /// Ouvre la visionneuse sur le fichier choisi du volet actif.
    pub fn open_viewer(&mut self, full: bool) {
        if self.fullscreen.is_some() {
            return;
        }
        self.fullscreen = Some(self.see_preview);
        self.stage.second = None;
        self.see_preview = true;
        self.stage.reset();
        self.stage.from_full = full;
        self.stage.followed = None;
        if full {
            self.viewer_screen(true);
        }
        if self.panes[self.active].tab().selection.paths.is_empty() {
            self.advance_slide(true);
        }
    }
    pub fn close_viewer(&mut self) {
        if self.stage.solo {
            self.ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        if let Some(previous) = self.fullscreen.take() {
            self.see_preview = previous;
            self.stage.quick = false;
            self.stage.second = None;
            self.slide = None;
            if self.stage.full {
                self.viewer_screen(false);
            }
        }
    }
    pub fn viewer_screen(&mut self, full: bool) {
        self.stage.full = full;
        self.ctx
            .send_viewport_cmd(egui::ViewportCommand::Fullscreen(full));
    }
    /// Touches propres à une image. Vrai si la touche a servi.
    pub fn photo_key(&mut self, key: Key, mods: egui::Modifiers) -> bool {
        if key == Key::Space && (self.stage.quick || mods.shift) {
            self.close_viewer();
            return true;
        }
        if key == Key::F && mods.command {
            if let Some(Content::Reader(r)) = &mut self.viewer.current {
                r.focus = true;
            }
            return true;
        }
        if key == Key::M && mods.is_none() {
            self.keep_photo();
            return true;
        }
        if key == Key::B && mods.is_none() {
            let back = &mut self.settings.general.photo_back;
            *back = (*back + 1) % BACKS.len() as u8;
            self.dirty = true;
            return true;
        }
        if key == Key::T && mods.is_none() {
            self.settings.general.strip ^= true;
            self.dirty = true;
            return true;
        }
        if mods.command || mods.alt || !matches!(self.viewer.current, Some(Content::Image(_))) {
            return false;
        }
        match key {
            Key::Plus | Key::Equals => self.stage_step = 1.25,
            Key::Minus => self.stage_step = 0.8,
            Key::Num0 => self.stage.fit(),
            Key::Num1 => self.stage_step = -1.,
            Key::R => self.stage.turn(if mods.shift { 3 } else { 1 }),
            _ => return false,
        }
        true
    }
    /// Refait la liste des fichiers que la visionneuse sait montrer si celle
    /// du volet a changé. Chaque filtrage du volet crée un nouveau `present`.
    fn viewer_files(&mut self) {
        let tab = self.panes[self.active].tab();
        if self
            .stage
            .source
            .as_ref()
            .is_some_and(|old| Arc::ptr_eq(old, &tab.present))
        {
            return;
        }
        self.stage.source = Some(tab.present.clone());
        self.stage.files = (0..tab.filtered.len())
            .filter(|&i| {
                let entry = tab.entry(i);
                !entry.dir && viewable(&entry.path)
            })
            .collect();
    }
    /// Place du fichier affiché dans cette liste.
    fn viewer_rank(&self) -> Option<usize> {
        let path = self.viewer.requested.as_ref()?;
        let tab = self.panes[self.active].tab();
        let shown = |i: usize| tab.filtered.get(i).map(|&row| &tab.list.rows[row].path);
        if let Some(cursor) = tab.selection.cursor
            && shown(cursor) == Some(path)
        {
            return self.stage.files.binary_search(&cursor).ok();
        }
        self.stage
            .files
            .iter()
            .position(|&i| shown(i) == Some(path))
    }
    /// Miniatures des fichiers du dossier, à gauche. Rend la place restante.
    pub fn viewer_strip(&mut self, ui: &mut Ui, r: Rect, c: Colors) -> Rect {
        self.viewer_files();
        if !self.settings.general.strip || self.stage.files.is_empty() || r.width() < 360. {
            return r;
        }
        let most = (r.width() / 2.).min(f32::from(thumbnails::MAX) + 30.);
        let width = f32::from(self.settings.general.strip_width).clamp(STRIP, most);
        let panel = rect(r.left(), r.top(), width, r.height());
        let edge = rect(panel.right(), r.top(), 4., r.height());
        let moved = view::separator(ui, edge, c, "bord des miniatures", false);
        if moved != 0. {
            // Le pointeur donne la largeur : les petits déplacements s'ajoutent sans perte.
            if let Some(pos) = ui.input(|i| i.pointer.latest_pos()) {
                self.settings.general.strip_width =
                    (pos.x - r.left()).clamp(STRIP, most).round() as u16;
                self.dirty = true;
            }
        }
        fill(ui, panel, c.face);
        let current = self.viewer_rank();
        let asked = self.viewer.requested.clone();
        let first_time = self.stage.followed.is_none();
        let follow = self.stage.followed != asked || moved != 0.;
        let side = (width - 26.).clamp(32., thumbnails::MAX.into());
        let height = side * 0.75 + 34.;
        let mut inner = child(ui, panel, "miniatures de la visionneuse");
        let mut chosen = None;
        let (tab, thumbs) = (self.panes[self.active].tab(), &mut self.thumbs);
        let files = &self.stage.files;
        egui::ScrollArea::vertical()
            .id_salt("miniatures")
            .auto_shrink(false)
            .show_viewport(&mut inner, |ui, seen| {
                let top = ui.max_rect().min;
                let cell = |n: usize| rect(top.x, top.y + n as f32 * height, width - 12., height);
                ui.set_height(files.len() as f32 * height);
                if follow && let Some(n) = current {
                    // À l'ouverture, au milieu ; ensuite, seulement si elle est hors de vue.
                    let centre = first_time.then_some(egui::Align::Center);
                    ui.scroll_to_rect(cell(n), centre);
                }
                let first = (seen.top() / height).max(0.) as usize;
                let last = ((seen.bottom() / height).ceil() as usize).min(files.len());
                for (n, &file) in files.iter().enumerate().take(last).skip(first) {
                    let Some(&row) = tab.filtered.get(file) else {
                        continue;
                    };
                    let entry = &tab.list.rows[row];
                    let spot = cell(n).shrink2(vec2(3., 1.));
                    let response = ui
                        .interact(
                            spot,
                            ui.make_persistent_id(("miniature", n)),
                            Sense::click(),
                        )
                        .on_hover_text(&entry.name);
                    if current == Some(n) {
                        ui.painter().rect_filled(spot, 4., c.selected);
                    } else if response.hovered() {
                        ui.painter().rect_filled(spot, 4., c.hover);
                    }
                    thumbs.draw(ui, spot, entry, thumbnails::Style::simple(side as u16), c);
                    if response.clicked() {
                        chosen = Some(file);
                    }
                }
            });
        // Tant que le fichier demandé n'est pas dans la liste, on le cherchera encore.
        if current.is_some() {
            self.stage.followed = asked;
        }
        if let Some(index) = chosen {
            let tab = self.panes[self.active].tab_mut();
            tab.select(index, false, false);
            tab.reveal = Some(index);
            if self.slide.is_some() {
                self.slide = Some(Instant::now());
            }
            ui.ctx().request_repaint();
        }
        let mut rest = r;
        rest.min.x = edge.right();
        rest
    }
    /// Titre : nom, rang, dimensions et poids.
    pub fn viewer_title(&mut self, label: &str) -> String {
        let mut out = label.to_owned();
        self.viewer_files();
        if let Some(at) = self.viewer_rank() {
            out += &format!("   ·   {} / {}", at + 1, self.stage.files.len());
        }
        let vector = self
            .viewer
            .requested
            .as_ref()
            .is_some_and(|p| is_pdf(p) || p.extension().is_some_and(|e| e == "svg"));
        if let Some(Content::Image(t)) = &self.viewer.current
            && self.viewer.edge == LARGE
            && !vector
        {
            let [w, h] = t.resolution();
            // Une image plus grande a été réduite : ses dimensions seraient fausses.
            if w.max(h) < LARGE as usize {
                out += &format!("   ·   {w} × {h}");
            }
        }
        if let Some((bytes, _)) = self.viewer.signature {
            out += &format!("   ·   {}", files::size(bytes));
        }
        if self.is_kept() {
            out += "   ·   ★ retenue";
        }
        if self.slide.is_some() {
            out += &format!(
                "   ·   Diaporama, {} s",
                self.settings.general.slideshow_seconds
            );
        }
        out
    }
    /// Image et barre de commandes. `surface` reçoit la souris.
    pub fn photo(
        &mut self,
        ui: &mut Ui,
        body: Rect,
        texture: &TextureHandle,
        surface: &egui::Response,
        c: Colors,
    ) {
        let bar = rect(body.left(), body.bottom() - BAR, body.width(), BAR);
        let mut body = body;
        body.max.y -= BAR;
        self.photo_ground(ui, body, c);
        // À deux, chaque image prend une moitié ; zoom et position sont communs.
        let second = self.stage.second.clone();
        let whole = body;
        if second.is_some() {
            body.max.x = body.center().x - 2.;
        }
        let density = ui.ctx().pixels_per_point();
        let mut image = texture.resolution_vec2() / density;
        if self.stage.turns % 2 == 1 {
            image = image.yx();
        }
        let reduced =
            self.viewer.edge < LARGE && texture.resolution_vec2().max_elem() >= SMALL as f32 - 1.;
        let fit = fitted(image, body.size(), reduced);
        let scale = |stage: &Stage| if stage.zoom == 0. { fit } else { stage.zoom };
        let pointer = ui.input(|i| i.pointer.latest_pos());
        let inside = surface.hovered() && pointer.is_some_and(|p| body.contains(p));
        let step = std::mem::take(&mut self.stage_step);
        if step != 0. {
            let now = scale(&self.stage);
            let wanted = if step < 0. { 1. } else { now * step };
            self.stage.scale_to(now, wanted, Vec2::ZERO);
        }
        if inside {
            let (wheel, pinch) = ui.input(|i| (i.smooth_scroll_delta().y, i.zoom_delta()));
            let factor = if pinch != 1. {
                pinch
            } else {
                (wheel / 320.).exp()
            };
            if factor != 1. {
                let now = scale(&self.stage);
                let anchor = pointer.unwrap_or(body.center()) - body.center();
                self.stage.scale_to(now, now * factor, anchor);
            }
        }
        if surface.dragged_by(egui::PointerButton::Primary) {
            self.stage.pan += surface.drag_delta();
        }
        if inside && surface.middle_clicked() {
            if self.stage.zoom == 0. {
                let anchor = pointer.unwrap_or(body.center()) - body.center();
                self.stage.scale_to(fit, 1., anchor);
            } else {
                self.stage.fit();
            }
        }
        let close = inside && surface.double_clicked();
        let shown = image * scale(&self.stage);
        self.stage.hold(shown, body.size());
        let place = Rect::from_center_size(body.center() + self.stage.pan, shown);
        if inside && (shown.x > body.width() || shown.y > body.height()) {
            ui.set_cursor_icon(if surface.dragged() {
                egui::CursorIcon::Grabbing
            } else {
                egui::CursorIcon::Grab
            });
        }
        draw(ui, body, place, texture, self.stage.turns);
        if let Some((path, other)) = &second {
            let mut half = whole;
            half.min.x = body.right() + 4.;
            let mut size = other.resolution_vec2() / density;
            if self.stage.turns % 2 == 1 {
                size = size.yx();
            }
            // La même part de l'image est montrée, même à une autre définition.
            let k = (shown.x / size.x).min(shown.y / size.y);
            let spot = Rect::from_center_size(half.center() + self.stage.pan, size * k);
            draw(ui, half, spot, other, self.stage.turns);
            let label = rect(half.left() + 6., half.top() + 4., half.width() - 12., 20.);
            fill(ui, label, c.face.gamma_multiply(0.8));
            widgets::text(ui, label, &name(path), c.text, Align::Center);
        }
        let zoom = scale(&self.stage);
        self.photo_bar(ui, bar, zoom, reduced, c);
        if close {
            self.close_viewer();
        }
    }
    fn photo_bar(&mut self, ui: &mut Ui, bar: Rect, zoom: f32, reduced: bool, c: Colors) {
        fill(ui, bar, c.face);
        let empty = ui.interact(bar, ui.make_persistent_id("fond de barre"), Sense::click());
        empty.context_menu(|ui| {
            ui.weak(t("Boutons"));
            let hidden = &mut self.settings.general.photo_hidden;
            for (id, label) in BUTTONS {
                let mut on = !hidden.contains(id);
                if ui.checkbox(&mut on, t(label)).changed() {
                    if on {
                        hidden.remove(id);
                    } else {
                        hidden.insert(id.to_owned());
                    }
                    self.dirty = true;
                }
            }
            ui.separator();
            ui.weak(t("Fond   B"));
            for (i, label) in BACKS.iter().enumerate() {
                let back = &mut self.settings.general.photo_back;
                self.dirty |= ui.radio_value(back, i as u8, t(label)).changed();
            }
        });
        let hidden = self.settings.general.photo_hidden.clone();
        let mut ui = child(ui, bar.shrink2(vec2(6., 4.)), "barre de la visionneuse");
        let ui = &mut ui;
        let mut x = bar.left() + 6.;
        let wide = bar.width() >= 800.;
        let mut put = |ui: &mut Ui, id: &str, kind: Icon, label: &str, tip: &str, on: bool| {
            if hidden.contains(id) {
                return false;
            }
            let w = if label.is_empty() {
                28.
            } else {
                widgets::quick_width(ui.ctx(), label) + if kind == Icon::None { 16. } else { 34. }
            };
            let r = rect(x, bar.top() + 4., w, BAR - 8.);
            x += w + 3.;
            button(ui, r, ("visionneuse", id), kind, label, on)
                .on_hover_text(tip)
                .clicked()
        };
        let strip = self.settings.general.strip;
        if put(
            ui,
            "bande",
            Icon::Tiles,
            "",
            "Miniatures à gauche   T",
            strip,
        ) {
            self.settings.general.strip = !strip;
            self.dirty = true;
        }
        if put(ui, "avant", Icon::Back, "", "Image précédente   ←", false) {
            self.advance_slide(false);
        }
        if put(ui, "après", Icon::Next, "", "Image suivante   →", false) {
            self.advance_slide(true);
        }
        let shown = if reduced {
            "…".to_owned()
        } else {
            format!("{:.0} %", zoom * 100.)
        };
        if put(ui, "réel", Icon::None, &shown, "Taille réelle   1", false) {
            self.stage_step = -1.;
        }
        let fit = self.stage.zoom == 0.;
        if put(
            ui,
            "adapter",
            Icon::None,
            "Adapter",
            "Ajuster à la fenêtre   0",
            fit,
        ) {
            self.stage.fit();
        }
        if put(
            ui,
            "gauche",
            Icon::None,
            "⟲",
            "Pivoter à gauche   Maj+R",
            false,
        ) {
            self.stage.turn(3);
        }
        if put(ui, "droite", Icon::None, "⟳", "Pivoter à droite   R", false) {
            self.stage.turn(1);
        }
        let kept = self.is_kept();
        let tip = "Retenir pour la collection « Photos retenues »   M";
        if put(ui, "retenir", Icon::Star, "", tip, kept) {
            self.keep_photo();
        }
        let playing = self.slide.is_some();
        let kind = if playing { Icon::Pause } else { Icon::Play };
        let label = |s: &'static str| if wide { s } else { "" };
        if put(
            ui,
            "diaporama",
            kind,
            label("Diaporama"),
            "Diaporama   Espace",
            playing,
        ) {
            self.slide = (!playing).then(Instant::now);
        }
        let full = self.stage.full;
        if put(
            ui,
            "écran",
            Icon::Viewer,
            label("Plein écran"),
            "Plein écran   F11",
            full,
        ) {
            self.viewer_screen(!full);
        }
        if put(
            ui,
            "externe",
            Icon::Link,
            label("Autre application"),
            "Ouvrir avec l’application par défaut",
            false,
        ) {
            self.pending = Some((self.active, Action::OpenDefault));
        }
        // Le curseur occupe la fin de la barre, comme dans la fenêtre principale.
        let end = bar.right() - 6.;
        let long = (end - x - 62.).min(170.);
        if long >= 50. {
            let start = end - long - 56.;
            let small = rect(start, bar.top() + 4., 26., BAR - 8.);
            let rail = rect(small.right() + 2., small.top(), long, small.height());
            let large = rect(rail.right() + 2., small.top(), 26., small.height());
            if button(ui, small, "zoom-moins", Icon::None, "−", false)
                .on_hover_text(t("Réduire   −"))
                .clicked()
            {
                self.stage_step = 0.8;
            }
            if button(ui, large, "zoom-plus", Icon::None, "+", false)
                .on_hover_text(t("Agrandir   +"))
                .clicked()
            {
                self.stage_step = 1.25;
            }
            let (response, moved) = thumbnails::track(ui, rail, "zoom-image", to_ratio(zoom), c);
            if response.double_clicked() {
                self.stage.fit();
            } else if let Some(ratio) = moved {
                self.stage.scale_to(zoom, from_ratio(ratio), Vec2::ZERO);
                ui.ctx().request_repaint();
            }
            response.on_hover_text(format!("Zoom · {shown} · double-clic pour ajuster"));
        }
        if self.stage_step != 0. || self.slide.is_some() != playing {
            ui.ctx().request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn zoom_keeps_the_point_under_the_mouse_and_the_image_in_view() {
        let mut stage = Stage::default();
        let anchor = vec2(100., -40.);
        stage.scale_to(0.5, 1., anchor);
        // Le point visé était à (200, -80) pixels du centre de l'image.
        assert_eq!(stage.pan + vec2(200., -80.) * stage.zoom, anchor);
        stage.pan = vec2(5000., -5000.);
        stage.hold(vec2(1000., 300.), vec2(600., 400.));
        assert_eq!(stage.pan, vec2(200., 0.));
        stage.turn(3);
        stage.turn(2);
        assert_eq!(stage.turns, 1);
    }
    #[test]
    fn the_slider_covers_every_scale_and_comes_back_to_the_same_one() {
        assert!(to_ratio(ZOOMS.0).abs() < 1e-5 && (to_ratio(ZOOMS.1) - 1.).abs() < 1e-5);
        for zoom in [0.05, 0.24, 1., 2.63, 8.] {
            assert!((from_ratio(to_ratio(zoom)) / zoom - 1.).abs() < 1e-4);
        }
    }
    #[test]
    fn small_images_keep_their_size_and_turns_go_right() {
        assert_eq!(fitted(vec2(100., 50.), vec2(800., 600.), false), 1.);
        assert_eq!(fitted(vec2(100., 50.), vec2(800., 600.), true), 8.);
        assert_eq!(fitted(vec2(1600., 600.), vec2(800., 600.), false), 0.5);
        // Après un quart de tour à droite, le haut à gauche montre le bas à gauche.
        assert_eq!(corners(1)[0], pos2(0., 1.));
        assert_eq!(corners(1)[1], pos2(0., 0.));
    }
}
