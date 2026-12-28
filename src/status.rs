//! Barre d'état : champs choisis, dans l'ordre voulu.
use super::*;
use eframe::egui::{Rect, Shape, pos2, vec2};
use lang::t;
use serde::{Deserialize, Serialize};
use sieve::{CLASSES, Class, Sieve};
use std::sync::Arc;
use widgets::{Colors, Icon, RED, fill, rect, text, width};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Field {
    Folders,
    Files,
    Hidden,
    Bytes,
    Duration,
    Extensions,
    Pie,
    View,
    Format,
}
pub const FIELDS: [(Field, &str); 9] = [
    (Field::Folders, "Dossiers"),
    (Field::Files, "Fichiers"),
    (Field::Hidden, "Éléments masqués"),
    (Field::Bytes, "Poids"),
    (Field::Duration, "Durée des sons et vidéos"),
    (Field::Extensions, "Compte par extension"),
    (Field::Pie, "Camembert des types"),
    (Field::View, "Vue"),
    (Field::Format, "Origine du format"),
];
pub fn standard() -> Vec<Field> {
    vec![Field::Folders, Field::Files, Field::Hidden, Field::Bytes]
}
fn label(field: Field) -> &'static str {
    FIELDS.iter().find(|f| f.0 == field).map_or("", |f| f.1)
}
/// Part d'un type dans le dossier.
pub struct Share {
    class: Option<Class>,
    count: usize,
    bytes: u64,
}
impl Share {
    fn name(&self) -> &'static str {
        CLASSES
            .iter()
            .find(|k| Some(k.0) == self.class)
            .map_or("Autres", |k| k.1)
    }
    fn color(&self) -> Color32 {
        const COLORS: [u32; 7] = [
            0x4c9be8, 0xe0653f, 0x9b6be0, 0xe0b23f, 0x8d7355, 0x4fb873, 0xd9569c,
        ];
        CLASSES
            .iter()
            .position(|k| Some(k.0) == self.class)
            .map_or(Color32::GRAY, |i| widgets::rgb(COLORS[i]))
    }
}
fn shares(rows: &[Entry]) -> Vec<Share> {
    let mut out: Vec<Share> = CLASSES
        .iter()
        .map(|k| Some(k.0))
        .chain([None])
        .map(|class| Share {
            class,
            count: 0,
            bytes: 0,
        })
        .collect();
    let db = mime::shared();
    for e in rows.iter().filter(|e| !e.dir) {
        let mime = db.of(&e.name, &e.key).unwrap_or_default();
        let n = CLASSES
            .iter()
            .position(|k| k.0.holds(e, mime))
            .unwrap_or(CLASSES.len());
        out[n].count += 1;
        out[n].bytes += e.bytes;
    }
    out.retain(|s| s.count > 0);
    out
}
/// Secteurs `(début, fin)` en tours. Le poids décide, ou le nombre si tout est vide.
fn slices(list: &[Share]) -> Vec<(f32, f32)> {
    let bytes: u64 = list.iter().map(|s| s.bytes).sum();
    let value = |s: &Share| {
        if bytes > 0 {
            s.bytes as f64
        } else {
            s.count as f64
        }
    };
    let total: f64 = list.iter().map(value).sum();
    let mut at = 0.;
    list.iter()
        .map(|s| {
            let from = at;
            at += value(s) / total.max(1.);
            (from as f32, at as f32)
        })
        .collect()
}
fn pie(ui: &Ui, center: egui::Pos2, radius: f32, list: &[Share], edge: Color32) {
    // Des triangles : le lissage des polygones déborde sur les secteurs très fins.
    let mut mesh = egui::Mesh::default();
    for (s, (from, to)) in list.iter().zip(slices(list)) {
        let count = ((to - from) * 64.).ceil().max(1.) as u32;
        let hub = mesh.vertices.len() as u32;
        mesh.colored_vertex(center, s.color());
        for n in 0..=count {
            let turn = from + (to - from) * n as f32 / count as f32 - 0.25;
            let spot = center + egui::Vec2::angled(turn * std::f32::consts::TAU) * radius;
            mesh.colored_vertex(spot, s.color());
            if n > 0 {
                mesh.add_triangle(hub, hub + n, hub + n + 1);
            }
        }
    }
    ui.painter().add(Shape::mesh(mesh));
    ui.painter()
        .circle_stroke(center, radius, Stroke::new(1.5, edge));
}
/// Durée totale et nombre de fichiers encore à lire.
fn duration(tab: &Tab, details: &mut columns::Details) -> (f64, usize, usize) {
    let chosen = &tab.selection.paths;
    let all = !(0..tab.filtered.len().min(3000)).any(|i| {
        let e = tab.entry(i);
        !e.dir && chosen.contains(&e.path)
    });
    let (mut sum, mut count, mut waiting) = (0., 0, 0);
    for &i in tab.filtered.iter().take(3000) {
        let e = &tab.list.rows[i];
        if e.dir
            || !(video::is_video(&e.path) || video::is_audio(&e.path))
            || !all && !chosen.contains(&e.path)
        {
            continue;
        }
        count += 1;
        match details.get(e, columns::Need::Media) {
            Some(info) => sum += info.seconds.unwrap_or(0.),
            None => waiting += 1,
        }
    }
    (sum, count, waiting)
}
fn extension_label(ext: &str) -> String {
    if ext.is_empty() {
        "sans ext.".into()
    } else {
        ext.to_owned()
    }
}

pub struct Bar<'a> {
    pub tab: &'a mut Tab,
    pub view: View,
    pub origin: &'a str,
    pub details: &'a mut columns::Details,
    pub fields: &'a [Field],
}
impl Bar<'_> {
    pub fn show(self, ui: &mut Ui, r: Rect, c: Colors) {
        let mut x = r.left() + 3.;
        let end = r.right() - 3.;
        for &field in self.fields {
            let t = &mut *self.tab;
            let mut hint = String::new();
            let mut icon = None;
            let mut color = c.text;
            let files = t.filtered.len() - t.folders.min(t.filtered.len());
            let info = match field {
                Field::Folders => {
                    icon = Some(Icon::Folder);
                    format!("{} / {}", t.selection.folders, t.folders)
                }
                Field::Files => {
                    icon = Some(Icon::File);
                    let chosen = t.selection.paths.len() - t.selection.folders;
                    format!("{chosen} / {files}")
                }
                Field::Hidden => {
                    if t.list.hidden == 0 {
                        continue;
                    }
                    color = RED;
                    format!("{} masqué(s)", t.list.hidden)
                }
                Field::Bytes => {
                    if t.list.skipped > 0 {
                        format!("{} illisible(s)", t.list.skipped)
                    } else {
                        let long = format!("{} / {}", size(t.selection.bytes), size(t.total));
                        if x + width(ui, &long) + 8. <= end {
                            long
                        } else if t.selection.paths.is_empty() {
                            size(t.total)
                        } else {
                            size(t.selection.bytes)
                        }
                    }
                }
                Field::Duration => {
                    let (sum, count, waiting) = duration(t, self.details);
                    if count == 0 {
                        continue;
                    }
                    icon = Some(Icon::Play);
                    hint = format!("Durée de {count} son(s) ou vidéo(s)");
                    let more = if waiting > 0 { " …" } else { "" };
                    format!("{}{more}", video::clock(sum))
                }
                Field::Extensions => {
                    if t.present.is_empty() {
                        continue;
                    }
                    let lines: Vec<_> = t
                        .present
                        .iter()
                        .map(|(e, n)| format!("{} {n}", extension_label(e)))
                        .collect();
                    hint = lines[..lines.len().min(30)].join("\n");
                    let mut out = lines[..lines.len().min(3)].join("  ");
                    if lines.len() > 3 {
                        out += &format!("  +{}", lines.len() - 3);
                    }
                    out
                }
                Field::Pie => {
                    let list = t
                        .shares
                        .get_or_insert_with(|| Arc::new(shares(&t.list.rows)))
                        .clone();
                    if list.is_empty() || x + 24. > end {
                        continue;
                    }
                    pie_button(ui, rect(x, r.top(), 22., r.height()), t, &list, c);
                    x += 25.;
                    fill(ui, rect(x - 3., r.top() + 3., 1., 17.), c.line);
                    continue;
                }
                Field::View => self.view.label().to_owned(),
                Field::Format => {
                    icon = Some(Icon::Details);
                    hint = "D’où vient le format de ce dossier".into();
                    self.origin.to_owned()
                }
            };
            let left = if icon.is_some() { 20. } else { 3. };
            let w = left + width(ui, &info) + 7.;
            if x + w > end {
                continue;
            }
            if let Some(icon) = icon {
                widgets::place(ui, pos2(x + 9., r.center().y), icon, None);
            }
            text(
                ui,
                rect(x + left, r.top(), w - left, r.height()),
                &info,
                color,
                Align::LEFT,
            );
            if !hint.is_empty() {
                ui.interact(
                    rect(x, r.top(), w, r.height()),
                    ui.make_persistent_id(("champ", r.left() as i32, field as u8)),
                    Sense::hover(),
                )
                .on_hover_text(hint);
            }
            x += w;
            fill(ui, rect(x - 2., r.top() + 3., 1., 17.), c.line);
            x += 2.;
        }
    }
}
fn pie_button(ui: &mut Ui, r: Rect, tab: &mut Tab, list: &[Share], c: Colors) {
    let id = ui.make_persistent_id(("camembert", r.left() as i32));
    let response = ui
        .interact(r, id, Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(t("Types de fichiers, par poids. Cliquer pour le détail"));
    pie(ui, r.center(), 8., list, c.face);
    let mut flip = None;
    Popup::menu(&response)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            let (area, _) = ui.allocate_exact_size(vec2(250., 130.), Sense::hover());
            pie(ui, area.center(), 60., list, c.edge);
            for s in list {
                let on = s.class.is_some_and(|k| tab.sieve.classes.contains(&k));
                let line = format!("      {}", s.name());
                let button = Button::new(line)
                    .selected(on)
                    .shortcut_text(format!("{}  ·  {}", s.count, size(s.bytes)))
                    .min_size(vec2(250., 0.));
                let answer = ui.add_enabled(s.class.is_some(), button);
                let dot = answer.rect.left_center() + vec2(12., 0.);
                ui.painter().circle_filled(dot, 5., s.color());
                if answer
                    .on_hover_text(t("N’afficher que ces fichiers"))
                    .clicked()
                {
                    flip = s.class;
                }
            }
        });
    if let Some(class) = flip {
        Sieve::flip(&mut tab.sieve.classes, class);
        tab.refilter();
    }
}

/// Choix et ordre des champs. Rend vrai après un changement.
pub fn chooser(ui: &mut Ui, fields: &mut Vec<Field>) -> bool {
    let before = fields.clone();
    let mut shift = None;
    let count = fields.len();
    for (i, field) in before.iter().enumerate() {
        ui.horizontal(|ui| {
            let mut on = true;
            if ui.checkbox(&mut on, label(*field)).changed() {
                fields.retain(|f| f != field);
            }
            if i > 0 && ui.small_button("⬆").clicked() {
                shift = Some((i, i - 1));
            }
            if i + 1 < count && ui.small_button("⬇").clicked() {
                shift = Some((i, i + 1));
            }
        });
    }
    if let Some((a, b)) = shift
        && fields.len() == count
    {
        fields.swap(a, b);
    }
    for (field, label) in FIELDS {
        if !before.contains(&field) {
            let mut on = false;
            if ui.checkbox(&mut on, t(label)).changed() {
                fields.push(field);
            }
        }
    }
    *fields != before
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shares_add_up_and_use_counts_for_empty_files() {
        let file = |n: &str, bytes| {
            let mut e = Entry::read(format!("/essai/{n}").into());
            e.bytes = bytes;
            e
        };
        let list = shares(&[file("a.jpg", 30), file("b.png", 30), file("c.zip", 40)]);
        let names: Vec<_> = list.iter().map(|s| (s.name(), s.count)).collect();
        assert_eq!(names, [("Images", 2), ("Archives", 1)]);
        let cut = slices(&list);
        assert!((cut[0].1 - 0.6).abs() < 1e-5 && (cut[1].1 - 1.).abs() < 1e-5);
        let empty = shares(&[file("a.jpg", 0), file("x.zzz", 0)]);
        assert_eq!(empty[1].name(), "Autres");
        assert_eq!(slices(&empty)[0], (0., 0.5));
        assert!(slices(&shares(&[])).is_empty());
    }
}
