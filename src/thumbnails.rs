use crate::{
    files::{self, Entry},
    network, themes, thumbcache, video,
    widgets::*,
};
use eframe::egui::*;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::SystemTime;

pub const MIN: u16 = 48;
pub const MAX: u16 = 256;
const CAPACITY: usize = 64 * 1024 * 1024;
const WORKERS: usize = 2;
/// Façon de dessiner une case.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    pub side: u16,
    /// Lignes au plus pour le nom.
    pub lines: u8,
    /// Remplir un carré en rognant l'image.
    pub fill: bool,
    /// Icônes seules, sans image.
    pub plain: bool,
    /// Images contenues dans les dossiers.
    pub folders: bool,
}
impl Style {
    pub fn simple(side: u16) -> Self {
        Self {
            side,
            lines: 1,
            fill: false,
            plain: false,
            folders: false,
        }
    }
    /// Hauteur d'une case, nom compris.
    pub fn height(self) -> f32 {
        f32::from(self.side) + 12. + label_height(self.lines)
    }
}
fn label_height(lines: u8) -> f32 {
    let line = (super::look::size() * 1.3).ceil();
    (4. + line * f32::from(lines.max(1))).max(20.)
}

#[derive(Clone, Hash, PartialEq, Eq)]
struct Key {
    path: PathBuf,
    modified: Option<SystemTime>,
    bytes: u64,
    edge: usize,
    dir: bool,
}

struct Cached {
    texture: Option<TextureHandle>,
    bytes: usize,
    used: u64,
}

pub struct Thumbnails {
    cache: HashMap<Key, Cached>,
    busy: HashSet<Key>,
    tx: mpsc::Sender<(Key, Option<ColorImage>)>,
    rx: mpsc::Receiver<(Key, Option<ColorImage>)>,
    frame: u64,
    bytes: usize,
    /// Cache disque commun aux applications du bureau.
    pub shared: bool,
}
impl Default for Thumbnails {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            cache: HashMap::new(),
            busy: HashSet::new(),
            tx,
            rx,
            frame: 0,
            bytes: 0,
            shared: false,
        }
    }
}
impl Thumbnails {
    pub fn retry_failed(&mut self) {
        self.cache.retain(|_, entry| entry.texture.is_some());
    }
    pub fn collect(&mut self, ctx: &Context) {
        self.frame += 1;
        while let Ok((key, pic)) = self.rx.try_recv() {
            self.busy.remove(&key);
            let bytes = pic.as_ref().map_or(0, |p| p.pixels().len() * 4);
            let texture =
                pic.map(|image| ctx.load_texture("miniature", image, TextureOptions::LINEAR));
            while self.bytes + bytes > CAPACITY || self.cache.len() >= 512 {
                let Some(old) = self
                    .cache
                    .iter()
                    .min_by_key(|(_, e)| e.used)
                    .map(|(k, _)| k.clone())
                else {
                    break;
                };
                self.bytes -= self.cache.remove(&old).unwrap().bytes;
            }
            self.bytes += bytes;
            self.cache.insert(
                key,
                Cached {
                    texture,
                    bytes,
                    used: self.frame,
                },
            );
        }
    }

    /// Zones occupées par l'icône ou l'image, puis par le nom. Le reste de la
    /// case est vide : on peut y commencer un rectangle de sélection.
    pub fn boxes(&self, ctx: &Context, cell: Rect, e: &Entry, style: Style) -> [Rect; 2] {
        let area = picture_area(cell, style);
        let shown = self
            .cache
            .get(&key(e, style.side))
            .filter(|_| !style.plain && !e.dir)
            .and_then(|c| c.texture.as_ref())
            .map(|t| placed(area, t.resolution_vec2(), style).0.size())
            .unwrap_or_else(|| {
                Vec2::splat(themes::large(
                    area.size().min(Vec2::splat(style.side.into())),
                ))
            });
        let label = label_area(cell, style.lines);
        let galley = caption(
            ctx,
            &e.name,
            label.width() - 8.,
            style.lines,
            Color32::BLACK,
        );
        let size = (galley.size() + vec2(10., 4.)).min(label.size());
        [
            Rect::from_center_size(area.center(), shown).expand(3.),
            Rect::from_min_size(pos2(label.center().x - size.x / 2., label.top()), size),
        ]
    }
    fn lookup(&mut self, ctx: &Context, entry: &Entry, style: Style) -> Option<(TextureId, Vec2)> {
        let path = &entry.path;
        let picture = files::is_image(path)
            || video::is_video(path)
            || files::is_pdf(path)
            || path.extension().is_none() && entry.bytes >= 12;
        let wanted = if entry.dir {
            // Lire un dossier distant pour l'illustrer serait trop lent.
            style.folders && !network::is_remote(path)
        } else {
            picture
        };
        if style.plain || !wanted {
            return None;
        }
        let key = key(entry, style.side);
        if let Some(item) = self.cache.get_mut(&key) {
            item.used = self.frame;
            return item.texture.as_ref().map(|t| (t.id(), t.resolution_vec2()));
        }
        // No backlog of off-screen files after a scroll or folder change.
        let room = self.cache.len() < 512 && self.bytes + key.edge * key.edge * 4 <= CAPACITY;
        if self.busy.len() < WORKERS
            && !self.busy.contains(&key)
            && (room || self.cache.values().any(|e| e.used + 1 < self.frame))
        {
            self.busy.insert(key.clone());
            let tx = self.tx.clone();
            let ctx = ctx.clone();
            let shared = self.shared;
            std::thread::spawn(move || {
                let pic = if key.dir {
                    thumbcache::folder(&key.path, key.edge, shared)
                } else {
                    thumbcache::load(&key.path, key.edge, shared)
                };
                let _ = tx.send((key, pic));
                ctx.request_repaint();
            });
        }
        None
    }
    /// Taille de l'image, une fois lue.
    pub fn measure(&mut self, ctx: &Context, e: &Entry, style: Style) -> Option<Vec2> {
        self.lookup(ctx, e, style).map(|t| t.1)
    }
    pub fn paint(&mut self, ui: &Ui, area: Rect, e: &Entry, style: Style, c: Colors) -> bool {
        let Some((id, original)) = self.lookup(ui.ctx(), e, style) else {
            return false;
        };
        if e.dir {
            // Les images dépassent d'un dossier ouvert.
            let side = themes::large(area.size().min(Vec2::splat(style.side.into())));
            if !themes::entry(ui, area.center(), side, e) {
                return false;
            }
            let w = side * 0.66;
            let inner =
                Rect::from_center_size(area.center() + vec2(0., side * 0.09), vec2(w, w * 0.75));
            ui.painter()
                .rect_filled(inner.expand(1.5), 1., Color32::WHITE);
            ui.painter()
                .image(id, inner, rect(0., 0., 1., 1.), Color32::WHITE);
            return true;
        }
        let (fit, uv) = placed(area, original, style);
        ui.painter().image(id, fit, uv, Color32::WHITE);
        outline(ui, fit.expand(1.), c.edge);
        if (video::is_video(&e.path) || e.path.extension().is_none())
            && fit.width().min(fit.height()) >= 24.
        {
            let center = fit.left_bottom() + vec2(12., -12.);
            ui.painter()
                .circle_filled(center, 9., Color32::from_black_alpha(180));
            tri(ui, center, true, Color32::WHITE);
        }
        true
    }
    pub fn draw(&mut self, ui: &Ui, r: Rect, e: &Entry, style: Style, c: Colors) {
        let area = picture_area(r, style);
        let movie = !e.dir && video::is_video(&e.path);
        if !self.paint(ui, area, e, style, c) {
            let sym = if movie {
                Icon::Video
            } else {
                super::view::file_icon(e)
            };
            let center = area.center();
            let side = themes::large(area.size().min(Vec2::splat(style.side.into())));
            if themes::entry(ui, center, side, e) {
                // Le thème fournit aussi les grandes tailles.
            } else if e.dir {
                let w = area.width().min(area.height()).min(78.) * 0.85;
                let x = center.x - w / 2.;
                let y = center.y - w * 0.38;
                let painter = ui.painter();
                painter.rect_filled(rect(x, y, w * 0.44, w * 0.24), 3., rgb(0xefa314));
                painter.rect_filled(rect(x, y + w * 0.1, w, w * 0.65), 3., rgb(0xf7b830));
                painter.rect_filled(
                    rect(x + 2., y + w * 0.14, w - 4., w * 0.3),
                    2.,
                    rgb(0xfff0c4),
                );
                painter.rect_filled(rect(x, y + w * 0.24, w, w * 0.51), 3., rgb(0xffce56));
            } else {
                let p = Rect::from_center_size(center, vec2(29., 36.));
                ui.painter().rect_filled(p, 2., c.bar);
                outline(ui, p, c.edge);
                drawn(ui, center, sym);
            }
        }
        let label = label_area(r, style.lines);
        let color = if e.dir { c.folder } else { c.text };
        let galley = caption(ui.ctx(), &e.name, label.width() - 8., style.lines, color);
        let pos = pos2(label.center().x, label.top() + 2.);
        ui.painter().galley(pos, galley, color);
    }
}
/// Nom centré, coupé après le nombre de lignes demandé.
fn caption(
    ctx: &Context,
    name: &str,
    width: f32,
    lines: u8,
    color: Color32,
) -> std::sync::Arc<Galley> {
    let font = FontId::proportional(super::look::size());
    let mut job = eframe::egui::text::LayoutJob::simple(name.to_owned(), font, color, width);
    job.wrap = eframe::egui::text::TextWrapping {
        max_width: width,
        max_rows: lines.max(1).into(),
        break_anywhere: lines <= 1,
        ..Default::default()
    };
    job.halign = Align::Center;
    ctx.fonts_mut(|f| f.layout_job(job))
}
fn picture_area(r: Rect, style: Style) -> Rect {
    rect(
        r.left() + 4.,
        r.top() + 5.,
        r.width() - 8.,
        r.height() - label_height(style.lines) - 10.,
    )
}
fn label_area(r: Rect, lines: u8) -> Rect {
    let h = label_height(lines);
    rect(r.left() + 2., r.bottom() - h - 3., r.width() - 4., h)
}
/// Place de l'image et partie montrée.
fn placed(area: Rect, original: Vec2, style: Style) -> (Rect, Rect) {
    let whole = rect(0., 0., 1., 1.);
    if style.fill {
        let side = area.width().min(area.height()).min(style.side.into());
        let cut = Vec2::splat(original.min_elem()) / original;
        let uv = Rect::from_center_size(pos2(0.5, 0.5), cut);
        return (Rect::from_center_size(area.center(), Vec2::splat(side)), uv);
    }
    let scale = area.width().min(style.side as f32) / original.x;
    let fit = Rect::from_center_size(
        area.center(),
        original * scale.min(area.height() / original.y),
    );
    (fit, whole)
}
fn key(e: &Entry, side: u16) -> Key {
    Key {
        path: e.path.clone(),
        modified: e.modified,
        // Le poids d'un dossier peut être calculé après coup.
        bytes: if e.dir { 0 } else { e.bytes },
        // Les deux tailles du cache commun.
        edge: if side <= 128 { 128 } else { 256 },
        dir: e.dir,
    }
}

pub fn slider(ui: &mut Ui, r: Rect, side: &mut u16, c: Colors) -> bool {
    let ratio = f32::from(*side - MIN) / f32::from(MAX - MIN);
    let (response, moved) = track(ui, r, "taille-miniatures", ratio, c);
    if let Some(ratio) = moved {
        *side = MIN + (ratio * f32::from(MAX - MIN)).round() as u16;
    }
    if response.double_clicked() {
        *side = 112
    }
    let hint = format!("Miniatures · {} px", *side);
    if moved.is_some() {
        response.show_tooltip_text(hint);
    } else {
        response.on_hover_text(hint);
    }
    moved.is_some()
}
/// Curseur dessiné à `ratio`, entre 0 et 1. Rend la nouvelle position voulue.
pub fn track(ui: &mut Ui, r: Rect, id: &str, ratio: f32, c: Colors) -> (Response, Option<f32>) {
    let response = ui
        .interact(r, ui.make_persistent_id(id), Sense::click_and_drag())
        .on_hover_cursor(CursorIcon::PointingHand);
    let rail = r.shrink2(vec2(7., 0.));
    let active = response.clicked() || response.dragged();
    let moved = response
        .interact_pointer_pos()
        .filter(|_| active)
        .map(|pt| ((pt.x - rail.left()) / rail.width()).clamp(0., 1.));
    let x = rail.left() + moved.unwrap_or(ratio).clamp(0., 1.) * rail.width();
    let p = ui.painter();
    let y = r.center().y;
    p.line_segment(
        [rail.left_center(), rail.right_center()],
        Stroke::new(4., c.edge),
    );
    p.line_segment(
        [rail.left_center(), pos2(x, y)],
        Stroke::new(4., rgb(0x3da9d6)),
    );
    p.circle(
        pos2(x, y),
        if response.hovered() || active {
            6.5
        } else {
            5.5
        },
        c.bar,
        Stroke::new(1.4, if active { BLUE } else { c.dim }),
    );
    (response, moved)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn work_is_bounded_and_file_replacements_invalidate_the_cache() {
        let dir = tempfile::tempdir().unwrap();
        for i in 0..5 {
            image::RgbImage::new(16, 8)
                .save(dir.path().join(format!("x{i}.png")))
                .unwrap()
        }
        let mut list = files::scan(dir.path(), false).unwrap();
        let mut thumbs = Thumbnails::default();
        let ctx = Context::default();
        for item in &list.rows {
            thumbs.lookup(&ctx, item, Style::simple(144));
        }
        assert_eq!(thumbs.busy.len(), WORKERS);
        for _ in 0..200 {
            thumbs.collect(&ctx);
            if thumbs.busy.is_empty() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(
            thumbs
                .lookup(&ctx, &list.rows[0], Style::simple(144))
                .is_some()
        );
        assert!(thumbs.busy.is_empty());
        list.rows[0].bytes += 1;
        assert!(
            thumbs
                .lookup(&ctx, &list.rows[0], Style::simple(144))
                .is_none()
        );
    }
}
