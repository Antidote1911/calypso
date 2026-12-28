//! Conversion d'images : recadrage, rotation, taille, format et qualité, avec
//! un aperçu du résultat et de son poids.
use super::*;
use eframe::egui::{
    self, Color32, Pos2, Rect, Sense, Stroke, StrokeKind, TextureHandle, pos2, vec2,
};
use image::DynamicImage;
use jobs::Progress;
use lang::t;
use std::io;
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;

const FORMATS: [&str; 6] = ["jpg", "png", "webp", "avif", "tiff", "bmp"];

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Recipe {
    pub edge: u32,
    pub format: String,
    pub quality: u8,
    /// Quarts de tour vers la droite.
    pub turns: u8,
    pub mirror: bool,
    /// Parts retirées à gauche, en haut, à droite et en bas, en millièmes.
    pub crop: [u16; 4],
    pub metadata: bool,
}
impl Default for Recipe {
    fn default() -> Self {
        Self {
            edge: 1920,
            format: "jpg".into(),
            quality: 88,
            turns: 0,
            mirror: false,
            crop: [0; 4],
            metadata: true,
        }
    }
}
impl Recipe {
    /// Le recadrage se fait sur l'image d'origine, avant la rotation.
    fn shape(&self, pic: DynamicImage, most: u32) -> DynamicImage {
        let (w, h) = (pic.width(), pic.height());
        let part = |n: u32, cut: u16| (u64::from(n) * u64::from(cut.min(1000)) / 1000) as u32;
        let (x, y) = (part(w, self.crop[0]), part(h, self.crop[1]));
        let across = w.saturating_sub(x + part(w, self.crop[2])).max(1);
        let down = h.saturating_sub(y + part(h, self.crop[3])).max(1);
        let mut pic = if self.crop == [0; 4] {
            pic
        } else {
            pic.crop_imm(x.min(w - 1), y.min(h - 1), across, down)
        };
        if self.mirror {
            pic = pic.fliph();
        }
        pic = match self.turns % 4 {
            1 => pic.rotate90(),
            2 => pic.rotate180(),
            3 => pic.rotate270(),
            _ => pic,
        };
        let edge = self.edge.min(most);
        if pic.width().max(pic.height()) > edge {
            pic = pic.resize(edge, edge, image::imageops::FilterType::Lanczos3);
        }
        pic
    }
    fn encode(&self, pic: &DynamicImage, to: &Path) -> io::Result<()> {
        use image::codecs::jpeg::JpegEncoder;
        match self.format.as_str() {
            "jpg" => {
                let mut out = io::BufWriter::new(std::fs::File::create(to)?);
                // Le JPEG n'a pas de transparence : fond blanc.
                let mut flat =
                    image::RgbImage::from_pixel(pic.width(), pic.height(), image::Rgb([255; 3]));
                if pic.color().has_alpha() {
                    for (to, from) in flat.pixels_mut().zip(pic.to_rgba8().pixels()) {
                        let a = u32::from(from[3]);
                        for i in 0..3 {
                            to[i] = ((u32::from(from[i]) * a + 255 * (255 - a)) / 255) as u8;
                        }
                    }
                } else {
                    flat = pic.to_rgb8();
                }
                JpegEncoder::new_with_quality(&mut out, self.quality.clamp(1, 100))
                    .encode_image(&flat)
                    .map_err(io::Error::other)?;
                out.into_inner().map_err(|e| e.into_error())?.sync_all()
            }
            "avif" => {
                let png = to.with_extension("source.png");
                pic.save(&png).map_err(io::Error::other)?;
                let mut cmd = std::process::Command::new("avifenc");
                cmd.args(["-s", "7", "-q", &self.quality.to_string()])
                    .arg(&png)
                    .arg(to);
                let done = exotic::bounded(&mut cmd, 120);
                std::fs::remove_file(&png)?;
                done
            }
            "bmp" => pic.to_rgb8().save(to).map_err(io::Error::other),
            _ => pic.save(to).map_err(io::Error::other),
        }
    }
    fn lossy(&self) -> bool {
        matches!(self.format.as_str(), "jpg" | "avif")
    }
}
pub fn run(paths: &[PathBuf], dest: &Path, r: &Recipe, p: &Progress) -> io::Result<()> {
    p.count.store(paths.len(), Relaxed);
    for path in paths {
        p.start(path)?;
        let mut out = dest
            .join(
                path.file_stem()
                    .ok_or_else(|| io::Error::other("Nom invalide"))?,
            )
            .into_os_string();
        out.push(format!(" - converti.{}", r.format));
        let out = PathBuf::from(out);
        let stage = archives::staging(&out)?;
        let temp = stage.path().join(format!("image.{}", r.format));
        let real = vault::fetch(path)?;
        // Sans recadrage, inutile de garder plus que la taille finale.
        let most = if r.crop == [0; 4] {
            r.edge.saturating_mul(2)
        } else {
            16384
        };
        let pic = r.shape(files::decode_large(&real, most)?, 16384);
        p.check()?;
        r.encode(&pic, &temp)?;
        if r.metadata && linux::installed("exiftool") {
            // L'image est déjà redressée : l'ancienne orientation serait fausse.
            let mut cmd = std::process::Command::new("exiftool");
            cmd.args([
                "-config",
                "",
                "-q",
                "-q",
                "-overwrite_original",
                "-TagsFromFile",
            ])
            .arg(&real)
            .args(["-all:all", "--ThumbnailImage", "-Orientation#=1"])
            .arg(&temp);
            // BMP et d'autres formats n'acceptent pas de balises.
            let _ = exotic::bounded(&mut cmd, 30);
        }
        p.check()?;
        files::rename_new(&temp, &out)?;
        p.done.fetch_add(1, Relaxed);
    }
    Ok(())
}

type Shown = (egui::ColorImage, u64, [u32; 2]);
pub struct Window {
    paths: Vec<PathBuf>,
    dest: PathBuf,
    recipe: Recipe,
    source: Option<(TextureHandle, Arc<DynamicImage>)>,
    loading: Option<mpsc::Receiver<Result<DynamicImage, String>>>,
    /// Réglages déjà montrés à droite.
    drawn: Option<Recipe>,
    after: Option<(TextureHandle, u64, [u32; 2])>,
    drawing: Option<mpsc::Receiver<Result<Shown, String>>>,
    error: String,
    corner: Option<Pos2>,
    preset: String,
}
impl Window {
    pub fn new(app: &Calypso) -> Result<Self, &'static str> {
        let t = app.panes[app.active].tab();
        let paths = selected(t);
        let svg = |p: &Path| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("svg"));
        if paths.is_empty() || paths.iter().any(|p| !is_image(p) || svg(p)) {
            return Err("Sélectionnez des images, par exemple JPEG ou PNG");
        }
        if vault::split(&t.path).is_some() {
            return Err("Copiez d’abord ces images hors de l’archive");
        }
        let (tx, rx) = mpsc::channel();
        let (first, ctx) = (paths[0].clone(), app.ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(files::decode_large(&first, 1600).map_err(|e| e.to_string()));
            ctx.request_repaint();
        });
        Ok(Self {
            paths,
            dest: t.path.clone(),
            recipe: app.settings.recipes.get("").cloned().unwrap_or_default(),
            source: None,
            loading: Some(rx),
            drawn: None,
            after: None,
            drawing: None,
            error: String::new(),
            corner: None,
            preset: String::new(),
        })
    }
    fn refresh(&mut self, ctx: &Context) {
        if let Some(rx) = &self.loading
            && let Ok(r) = rx.try_recv()
        {
            self.loading = None;
            match r {
                Ok(pic) => {
                    let small = files::pixels(pic.thumbnail(700, 700));
                    let texture = ctx.load_texture("avant", small, Default::default());
                    self.source = Some((texture, Arc::new(pic)));
                }
                Err(e) => self.error = e,
            }
        }
        if let Some(rx) = &self.drawing
            && let Ok(r) = rx.try_recv()
        {
            self.drawing = None;
            match r {
                Ok((pic, bytes, size)) => {
                    let texture = ctx.load_texture("après", pic, Default::default());
                    self.after = Some((texture, bytes, size));
                    self.error.clear();
                }
                Err(e) => self.error = e,
            }
        }
        // Un seul calcul à la fois, et pas pendant un geste.
        if self.drawn.as_ref() != Some(&self.recipe) {
            ctx.request_repaint_after(Duration::from_millis(80));
        }
        let busy = self.drawing.is_some() || ctx.input(|i| i.pointer.any_down());
        if !busy
            && self.drawn.as_ref() != Some(&self.recipe)
            && let Some((_, pic)) = &self.source
        {
            self.drawn = Some(self.recipe.clone());
            let (tx, rx) = mpsc::channel();
            self.drawing = Some(rx);
            let (pic, recipe, ctx) = (pic.clone(), self.recipe.clone(), ctx.clone());
            std::thread::spawn(move || {
                let work = || -> io::Result<Shown> {
                    let shaped = recipe.shape((*pic).clone(), 1600);
                    let dir = tempfile::tempdir()?;
                    let file = dir.path().join(format!("essai.{}", recipe.format));
                    recipe.encode(&shaped, &file)?;
                    let bytes = file.metadata()?.len();
                    let size = [shaped.width(), shaped.height()];
                    Ok((files::picture(&file, 700)?, bytes, size))
                };
                let _ = tx.send(work().map_err(|e| e.to_string()));
                ctx.request_repaint();
            });
        }
    }
    pub fn ui(&mut self, ui: &mut Ui, app: &mut Calypso) -> bool {
        self.refresh(ui.ctx());
        ui.set_width(680.);
        ui.heading(t("Convertir les images"));
        ui.weak(match &self.paths[..] {
            [one] => name(one),
            many => format!("{} images · aperçu de la première", many.len()),
        });
        ui.horizontal(|ui| {
            self.before(ui);
            let (area, _) = ui.allocate_exact_size(vec2(330., 220.), Sense::hover());
            ui.painter()
                .rect_filled(area, 3., ui.visuals().extreme_bg_color);
            if let Some((t, _, _)) = &self.after {
                paint(ui, area, t);
            }
        });
        ui.horizontal(|ui| {
            ui.add_sized(
                [330., 18.],
                Label::new(t("Avant · tirez pour recadrer")).halign(Align::LEFT),
            );
            if !self.error.is_empty() {
                ui.colored_label(widgets::RED, &self.error);
            } else if let Some((_, bytes, [w, h])) = &self.after {
                // L'aperçu part d'une image d'au plus 1600 pixels.
                let limit = if self.recipe.edge > 1600 {
                    "aperçu réduit "
                } else {
                    ""
                };
                ui.label(format!("Après · {limit}{w} × {h} · {}", size(*bytes)));
            } else {
                ui.spinner();
            }
        });
        let r = &mut self.recipe;
        ui.horizontal(|ui| {
            ui.label(t("Format"));
            for f in FORMATS {
                if f != "avif" || linux::installed("avifenc") {
                    ui.selectable_value(&mut r.format, f.to_owned(), f.to_uppercase());
                }
            }
            ui.label(t("Côté maximal"));
            ui.add(DragValue::new(&mut r.edge).range(16..=16384).suffix(" px"));
        });
        ui.horizontal(|ui| {
            ui.add_enabled(
                r.lossy(),
                egui::Slider::new(&mut r.quality, 1..=100).text("Qualité"),
            );
            if ui
                .button("⟲")
                .on_hover_text(t("Pivoter à gauche"))
                .clicked()
            {
                r.turns = (r.turns + 3) % 4;
            }
            if ui
                .button("⟳")
                .on_hover_text(t("Pivoter à droite"))
                .clicked()
            {
                r.turns = (r.turns + 1) % 4;
            }
            ui.checkbox(&mut r.mirror, t("Miroir"));
            if ui
                .add_enabled(r.crop != [0; 4], Button::new(t("Image entière")))
                .clicked()
            {
                r.crop = [0; 4];
            }
        });
        ui.add_enabled(
            linux::installed("exiftool"),
            egui::Checkbox::new(
                &mut r.metadata,
                t("Garder les métadonnées (date, appareil, lieu…)"),
            ),
        )
        .on_disabled_hover_text(t("ExifTool n’est pas installé"));
        ui.horizontal(|ui| {
            ui.label(t("Préréglages"));
            let mut gone = None;
            for (label, saved) in app.settings.recipes.iter().filter(|(l, _)| !l.is_empty()) {
                let b = ui
                    .button(t(label))
                    .on_hover_text(t("Clic droit pour supprimer"));
                if b.clicked() {
                    // Le recadrage vaut pour une image, pas pour un préréglage.
                    self.recipe = saved.clone();
                }
                if b.secondary_clicked() {
                    gone = Some(label.clone());
                }
            }
            if let Some(label) = gone {
                app.settings.recipes.remove(&label);
                app.dirty = true;
            }
            ui.add(
                TextEdit::singleline(&mut self.preset)
                    .hint_text(t("Nom"))
                    .desired_width(110.),
            );
            let label = self.preset.trim().to_owned();
            if ui
                .add_enabled(!label.is_empty(), Button::new(t("Enregistrer")))
                .clicked()
            {
                let saved = Recipe {
                    crop: [0; 4],
                    ..self.recipe.clone()
                };
                app.settings.recipes.insert(label, saved);
                self.preset.clear();
                app.dirty = true;
            }
        });
        ui.weak(t(
            "Les originaux sont conservés. Les copies portent le suffixe « - converti ».",
        ));
        let mut close = false;
        ui.horizontal(|ui| {
            if ui.button(t("Convertir")).clicked() {
                // Les derniers réglages reviennent la fois suivante.
                let last = Recipe {
                    crop: [0; 4],
                    turns: 0,
                    mirror: false,
                    ..self.recipe.clone()
                };
                app.settings.recipes.insert(String::new(), last);
                app.dirty = true;
                app.enqueue(Job::Convert(
                    std::mem::take(&mut self.paths),
                    self.dest.clone(),
                    Box::new(self.recipe.clone()),
                ));
                close = true;
            }
            close |= ui.button(t("Annuler")).clicked();
        });
        close
    }
    /// Image d'origine et cadre tracé à la souris.
    fn before(&mut self, ui: &mut Ui) {
        let (area, response) = ui.allocate_exact_size(vec2(330., 220.), Sense::drag());
        ui.painter()
            .rect_filled(area, 3., ui.visuals().extreme_bg_color);
        let Some((texture, _)) = &self.source else {
            return;
        };
        let place = paint(ui, area, texture);
        if response.drag_started() {
            self.corner = response.interact_pointer_pos();
        }
        if let (Some(a), Some(b)) = (self.corner, response.interact_pointer_pos()) {
            let drawn = Rect::from_two_pos(a, b).intersect(place);
            if drawn.width() > 6. && drawn.height() > 6. {
                let part = |v: f32, of: f32| (v / of * 1000.).round().clamp(0., 1000.) as u16;
                self.recipe.crop = [
                    part(drawn.left() - place.left(), place.width()),
                    part(drawn.top() - place.top(), place.height()),
                    part(place.right() - drawn.right(), place.width()),
                    part(place.bottom() - drawn.bottom(), place.height()),
                ];
            }
        }
        if response.drag_stopped() {
            self.corner = None;
        }
        let [l, t, r, b] = self.recipe.crop.map(|v| f32::from(v) / 1000.);
        if self.recipe.crop != [0; 4] {
            let at = |x: f32, y: f32| place.min + vec2(x * place.width(), y * place.height());
            let kept = Rect::from_min_max(at(l, t), at(1. - r, 1. - b));
            let shade = Color32::from_black_alpha(130);
            let p = ui.painter();
            for part in [
                Rect::from_min_max(place.min, pos2(place.right(), kept.top())),
                Rect::from_min_max(pos2(place.left(), kept.bottom()), place.max),
                Rect::from_min_max(pos2(place.left(), kept.top()), kept.left_bottom()),
                Rect::from_min_max(kept.right_top(), pos2(place.right(), kept.bottom())),
            ] {
                p.rect_filled(part, 0., shade);
            }
            p.rect_stroke(
                kept,
                0.,
                Stroke::new(1.5, Color32::WHITE),
                StrokeKind::Inside,
            );
        }
    }
}
fn paint(ui: &Ui, area: Rect, t: &TextureHandle) -> Rect {
    let full = t.resolution_vec2();
    let k = (area.width() / full.x).min(area.height() / full.y).min(1.);
    let place = Rect::from_center_size(area.center(), full * k);
    let whole = Rect::from_min_max(pos2(0., 0.), pos2(1., 1.));
    ui.painter().image(t.id(), place, whole, Color32::WHITE);
    place
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn crops_turns_and_keeps_the_original() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("a.png");
        let mut pic = image::RgbaImage::from_pixel(100, 50, image::Rgba([255, 0, 0, 255]));
        for x in 50..100 {
            for y in 0..50 {
                pic.put_pixel(x, y, image::Rgba([0, 0, 255, 0]));
            }
        }
        pic.save(&src).unwrap();
        let recipe = Recipe {
            crop: [500, 0, 0, 200],
            turns: 1,
            format: "jpg".into(),
            ..Default::default()
        };
        run(
            std::slice::from_ref(&src),
            dir.path(),
            &recipe,
            &Progress::default(),
        )
        .unwrap();
        let out = image::open(dir.path().join("a - converti.jpg"))
            .unwrap()
            .to_rgb8();
        assert_eq!(out.dimensions(), (40, 50));
        // Transparent devient blanc.
        assert!(out.get_pixel(10, 10).0.iter().all(|v| *v > 245));
        assert_eq!(image::image_dimensions(&src).unwrap(), (100, 50));
        // Une copie déjà là n'est jamais écrasée.
        assert!(run(&[src], dir.path(), &recipe, &Progress::default()).is_err());
    }
}
