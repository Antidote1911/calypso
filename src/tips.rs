//! Bulle d'un fichier : miniature et renseignements choisis pour son type.
use super::*;
use columns::Details;
use eframe::egui::{Rect, vec2};
use lang::t;
use preferences::Mark;
use widgets::Colors;

pub const KINDS: [&str; 4] = ["Dossiers", "Images", "Sons et vidéos", "Autres fichiers"];

pub fn standard() -> [Vec<Column>; 4] {
    use Column::*;
    [
        vec![Date, Target],
        vec![Kind, Size, Dimensions, Taken, Date],
        vec![Kind, Size, Duration, Dimensions, Title, Artist, Album, Date],
        vec![Kind, Size, Date, Target],
    ]
}
pub fn kind(e: &Entry) -> usize {
    if e.dir {
        0
    } else if is_image(&e.path) {
        1
    } else if video::is_video(&e.path) || video::is_audio(&e.path) {
        2
    } else {
        3
    }
}
pub struct Tip<'a> {
    pub entry: &'a Entry,
    pub mark: Option<&'a Mark>,
    /// Dossier à rappeler, dans une liste de résultats.
    pub folder: Option<&'a Path>,
    /// Faux si la vue montre déjà l'image.
    pub picture: bool,
}
impl Tip<'_> {
    pub fn show(
        &self,
        ui: &mut Ui,
        fields: &[Column],
        details: &mut Details,
        thumbs: &mut thumbnails::Thumbnails,
        c: Colors,
    ) {
        let e = self.entry;
        ui.set_max_width(340.);
        ui.add(Label::new(RichText::new(&e.name).strong()).wrap());
        if self.picture && !e.dir {
            let side = 176;
            let style = thumbnails::Style::simple(side);
            let known = is_image(&e.path) || video::is_video(&e.path) || is_pdf(&e.path);
            if known && let Some(size) = thumbs.measure(ui.ctx(), e, style) {
                let fit = size * (f32::from(side) / size.max_elem()).min(1.);
                let (spot, _) = ui.allocate_exact_size(fit + vec2(4., 4.), Sense::hover());
                thumbs.paint(ui, Rect::from_center_size(spot.center(), fit), e, style, c);
            }
        }
        egui::Grid::new("bulle").num_columns(2).show(ui, |ui| {
            for &col in fields {
                let value = match col.need() {
                    Some(_) if e.dir => continue,
                    Some(need) => details
                        .get(e, need)
                        .map_or_else(|| "…".into(), |i| i.text(col)),
                    None => e.text(col),
                };
                if !value.is_empty() {
                    ui.weak(col.label());
                    ui.add(Label::new(value).wrap());
                    ui.end_row();
                }
            }
            if let Some(folder) = self.folder {
                ui.weak(t("Dossier"));
                ui.add(Label::new(folder.display().to_string()).wrap());
                ui.end_row();
            }
        });
        if let Some(m) = self.mark {
            ui.label(format!("{}  {}", "★".repeat(m.stars.min(5).into()), m.tags));
            if !m.note.is_empty() {
                ui.label(&m.note);
            }
        }
    }
}
/// Choix du contenu, par type.
pub fn chooser(ui: &mut Ui, tips: &mut [Vec<Column>; 4]) {
    for (name, list) in KINDS.iter().zip(tips) {
        ui.menu_button(format!("{name} ({})", list.len()), |ui| {
            ScrollArea::vertical().max_height(320.).show(ui, |ui| {
                for col in columns::ALL.into_iter().filter(|k| *k != Column::Name) {
                    let mut on = list.contains(&col);
                    if ui.checkbox(&mut on, col.label()).changed() {
                        if on {
                            list.push(col);
                        } else {
                            list.retain(|k| *k != col);
                        }
                    }
                }
            });
        });
    }
}
