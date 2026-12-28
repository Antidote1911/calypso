use crate::lang::t;
use crate::themes;
use eframe::egui::*;

pub const fn rgb(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}
pub const BLUE: Color32 = rgb(0x397ec4);
pub const GREEN: Color32 = rgb(0x37a675);
pub const RED: Color32 = rgb(0xd94a3f);
pub const GOLD: Color32 = rgb(0xf6b92b);

#[derive(Clone, Copy)]
pub struct Colors {
    pub bar: Color32,
    pub face: Color32,
    pub text: Color32,
    pub line: Color32,
    pub edge: Color32,
    pub bg: Color32,
    pub hover: Color32,
    pub selected: Color32,
    pub folder: Color32,
    pub dim: Color32,
    pub src: Color32,
    pub dst: Color32,
    pub path: Color32,
}
impl Colors {
    /// Couleurs choisies par l'utilisateur.
    pub fn new(dark: bool) -> Self {
        crate::look::colors(dark)
    }
    pub fn standard(dark: bool) -> Self {
        if dark {
            Self {
                bar: rgb(0x303134),
                face: rgb(0x27282b),
                text: rgb(0xe4e4e6),
                line: rgb(0x48494c),
                edge: rgb(0x5e6164),
                bg: rgb(0x1e1f21),
                hover: rgb(0x394857),
                selected: rgb(0x245588),
                folder: rgb(0x77bafe),
                dim: rgb(0xadb3ba),
                src: rgb(0x315e89),
                dst: rgb(0x754040),
                path: rgb(0x233d55),
            }
        } else {
            Self {
                bar: rgb(0xf5f6f7),
                face: rgb(0xefefef),
                text: rgb(0x101419),
                line: rgb(0xd6d6d6),
                edge: rgb(0xa6a6a6),
                bg: Color32::WHITE,
                hover: rgb(0xe4f2ff),
                selected: rgb(0xcde8ff),
                folder: rgb(0x0038c5),
                dim: rgb(0x626568),
                src: rgb(0x6a96cb),
                dst: rgb(0xababab),
                path: rgb(0xd6e3f1),
            }
        }
    }
}

pub fn setup(ctx: &Context, dark: bool) {
    ctx.set_visuals(if dark {
        Visuals::dark()
    } else {
        Visuals::light()
    });
    ctx.global_style_mut(|s| {
        s.spacing.item_spacing = vec2(4., 4.);
        s.spacing.button_padding = vec2(5., 2.);
        s.spacing.interact_size.y = 22.;
        s.visuals.override_text_color = Some(Colors::new(dark).text);
        if crate::look::custom(dark) {
            let c = Colors::new(dark);
            s.visuals.panel_fill = c.bar;
            s.visuals.window_fill = c.bar;
            s.visuals.extreme_bg_color = c.bg;
            s.visuals.selection.bg_fill = c.selected;
        }
        s.visuals.menu_corner_radius = 2.into();
        s.visuals.window_corner_radius = 3.into();
        s.visuals.widgets.inactive.corner_radius = 2.into();
        s.visuals.widgets.hovered.corner_radius = 2.into();
        s.visuals.widgets.active.corner_radius = 2.into();
        s.text_styles.insert(
            TextStyle::Body,
            FontId::proportional(crate::look::size() + 0.5),
        );
        s.text_styles.insert(
            TextStyle::Button,
            FontId::proportional(crate::look::size() + 0.5),
        );
    });
}
/// Un fichier choisi absent ou illisible laisse la police d'origine.
pub fn font(ctx: &Context, chosen: &str, face: u32) {
    let mut fonts = FontDefinitions::default();
    for file in [
        chosen,
        "/usr/share/fonts/noto/NotoSans-Regular.ttf",
        "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    ] {
        if let Ok(data) = std::fs::read(file) {
            fonts.font_data.insert(
                "desktop".into(),
                FontData {
                    index: if file == chosen { face } else { 0 },
                    ..FontData::from_owned(data)
                }
                .into(),
            );
            fonts
                .families
                .get_mut(&FontFamily::Proportional)
                .unwrap()
                .insert(0, "desktop".into());
            for path in [
                "/usr/share/fonts/TTF/DejaVuSans.ttf",
                "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
                "/usr/share/fonts/noto/NotoSansSymbols2-Regular.ttf",
            ] {
                if let Ok(bytes) = std::fs::read(path) {
                    fonts
                        .font_data
                        .insert("symbols".into(), FontData::from_owned(bytes).into());
                    fonts
                        .families
                        .get_mut(&FontFamily::Proportional)
                        .unwrap()
                        .push("symbols".into());
                    break;
                }
            }
            ctx.set_fonts(fonts);
            break;
        }
    }
}

pub fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(pos2(x, y), vec2(w.max(0.), h.max(0.)))
}
pub fn fill(ui: &Ui, r: Rect, c: Color32) {
    ui.painter().rect_filled(r, 0., c);
}
pub fn outline(ui: &Ui, r: Rect, c: Color32) {
    ui.painter()
        .rect_stroke(r, 0., Stroke::new(1., c), StrokeKind::Inside);
}
pub fn child(ui: &mut Ui, r: Rect, salt: impl std::hash::Hash + std::fmt::Debug) -> Ui {
    let mut u = ui.new_child(
        UiBuilder::new()
            .id_salt(salt)
            .max_rect(r)
            .layout(Layout::top_down(Align::Min)),
    );
    u.set_clip_rect(ui.clip_rect().intersect(r));
    u.spacing_mut().item_spacing = Vec2::ZERO;
    u
}
pub fn text(ui: &Ui, r: Rect, s: &str, c: Color32, align: Align) {
    if r.width() < 1. || r.height() < 1. {
        return;
    }
    let point = match align {
        Align::LEFT => r.left_center(),
        Align::RIGHT => r.right_center(),
        _ => r.center(),
    };
    ui.painter()
        .with_clip_rect(r.intersect(ui.clip_rect()))
        .text(
            point,
            Align2([align, Align::Center]),
            s,
            FontId::proportional(crate::look::size()),
            c,
        );
}
pub fn width(ui: &Ui, s: &str) -> f32 {
    ui.painter()
        .layout_no_wrap(
            s.to_owned(),
            FontId::proportional(crate::look::size()),
            Color32::WHITE,
        )
        .size()
        .x
        .ceil()
}
/// Largeur sans mise en page, pour mesurer beaucoup de noms à la fois.
/// Dialogue placé sous les listes et les menus qu'il ouvre. Au même plan, un
/// clic très bref le ferait repasser devant eux.
pub fn modal(id: &'static str) -> eframe::egui::Modal {
    use eframe::egui::{Id, Modal, Order};
    let id = Id::unique(id);
    Modal::new(id).area(Modal::default_area(id).order(Order::Middle))
}
pub fn quick_width(ctx: &Context, s: &str) -> f32 {
    let font = FontId::proportional(crate::look::size());
    ctx.fonts_mut(|f| s.chars().map(|ch| f.glyph_width(&font, ch)).sum::<f32>())
        .ceil()
}
pub fn tri(ui: &Ui, p: Pos2, right: bool, c: Color32) {
    let points = if right {
        [vec2(-2., -4.), vec2(2., 0.), vec2(-2., 4.)]
    } else {
        [vec2(-4., -2.), vec2(4., -2.), vec2(0., 2.)]
    };
    ui.painter().add(Shape::convex_polygon(
        points.map(|v| p + v).to_vec(),
        c,
        Stroke::NONE,
    ));
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    None,
    Folder,
    New,
    File,
    Copy,
    Move,
    Trash,
    Rename,
    Info,
    Compare,
    Home,
    Star,
    Drive,
    Picture,
    Video,
    Play,
    Pause,
    Details,
    Tiles,
    Tree,
    Split,
    Stack,
    Viewer,
    Hidden,
    Back,
    Next,
    Up,
    Reload,
    Find,
    Close,
    Plus,
    Menu,
    Terminal,
    Link,
}
/// Icône d'une barre ou d'un bouton, dans le thème choisi.
pub fn icon(ui: &Ui, center: Pos2, kind: Icon) {
    if !themes::draw(ui, center, kind, themes::Group::Bars) {
        drawn(ui, center, kind);
    }
}
/// La même, à une taille donnée.
pub fn icon_at(ui: &Ui, center: Pos2, kind: Icon, side: f32) {
    if !themes::draw_at(ui, center, kind, themes::Group::Bars, side) {
        drawn(ui, center, kind);
    }
}
/// Icône d'un fichier ou d'un emplacement, réglée séparément.
pub fn place(ui: &Ui, center: Pos2, kind: Icon, path: Option<&std::path::Path>) {
    let done = match path {
        Some(path) if kind == Icon::Folder => themes::folder(ui, center, themes::SMALL, path),
        _ => themes::draw(ui, center, kind, themes::Group::Files),
    };
    if !done {
        drawn(ui, center, kind);
    }
}
/// Icônes intégrées à Calypso, aussi utilisées en repli.
pub fn drawn(ui: &Ui, center: Pos2, kind: Icon) {
    use Icon::*;
    let p = ui.painter();
    let base = pos2((center.x - 9.).round(), (center.y - 9.).round());
    let at = |x: f32, y: f32| base + vec2(x, y);
    let box_at = |x, y, w, h| Rect::from_min_size(at(x, y), vec2(w, h));
    let block = |x, y, w, h, c| {
        p.rect_filled(box_at(x, y, w, h), 1., c);
    };
    let line = |x, y, xx, yy, c, w| {
        p.line_segment([at(x, y), at(xx, yy)], Stroke::new(w, c));
    };
    let poly = |v: &[(f32, f32)], c| {
        p.add(Shape::convex_polygon(
            v.iter().map(|&(x, y)| at(x, y)).collect(),
            c,
            Stroke::NONE,
        ));
    };
    let border = |x, y, w, h, c| {
        p.rect_stroke(
            box_at(x, y, w, h),
            1.,
            Stroke::new(1., c),
            StrokeKind::Inside,
        );
    };
    let white = Color32::WHITE;
    let gray = rgb(0x79848e);
    let ink = ui.visuals().text_color();
    let page = |x, y| {
        block(x, y, 11., 14., white);
        border(x, y, 11., 14., gray);
        poly(
            &[(x + 7., y + 1.), (x + 10., y + 1.), (x + 10., y + 4.)],
            rgb(0xb9cddc),
        );
    };
    match kind {
        None => {}
        Play => poly(&[(5., 2.), (16., 9.), (5., 16.)], BLUE),
        Pause => {
            block(4., 2., 4., 14., BLUE);
            block(11., 2., 4., 14., BLUE);
        }
        Video => {
            block(0., 2., 18., 14., rgb(0x485765));
            block(3., 4., 12., 10., BLUE);
            for x in [1., 16.] {
                for y in [4., 8., 12.] {
                    block(x, y, 1., 2., white);
                }
            }
            poly(&[(7., 5.5), (13., 9.), (7., 12.5)], white);
        }
        Folder | New => {
            block(1., 2., 7., 5., rgb(0xf7a600));
            block(1., 4., 16., 12., rgb(0xe5a534));
            block(2., 5., 14., 3., rgb(0xffedb9));
            block(1., 7., 16., 8., rgb(0xffcf57));
            block(1., 12., 16., 3., rgb(0xffc442));
            if kind == New {
                p.circle_filled(at(13., 13.), 5., GREEN);
                line(10., 13., 16., 13., white, 1.7);
                line(13., 10., 13., 16., white, 1.7);
            }
        }
        Picture => {
            block(1., 2., 16., 14., BLUE);
            block(2., 3., 14., 11., rgb(0x91ceff));
            p.circle_filled(at(12., 6.), 2., white);
            poly(&[(2., 14.), (7., 7.), (14., 14.)], rgb(0x267da8));
            poly(&[(7., 14.), (13., 9.), (16., 14.)], GREEN);
        }
        Home => {
            block(4., 7., 11., 9., white);
            border(4., 7., 11., 9., gray);
            block(8., 10., 4., 6., BLUE);
            poly(&[(0., 9.), (9., 1.), (18., 9.)], rgb(0xe0774d));
        }
        Star => {
            for i in 0..5 {
                let a = i as f32 * std::f32::consts::TAU / 5. - std::f32::consts::FRAC_PI_2;
                let v = |a: f32, l| at(9., 9.) + Vec2::angled(a) * l;
                p.add(Shape::convex_polygon(
                    vec![v(a, 9.), v(a + 1.23, 4.), v(a - 1.23, 4.)],
                    GOLD,
                    Stroke::NONE,
                ));
            }
        }
        Drive => {
            block(1., 5., 16., 10., gray);
            block(2., 6., 14., 5., rgb(0xd8dfe5));
            block(3., 12., 3., 2., rgb(0x68e890));
        }
        Copy | Move | File | Link | Rename | Info | Trash => {
            if matches!(kind, Copy | Move) {
                page(1., 1.);
                page(6., 4.)
            } else {
                page(3., 2.)
            }
            match kind {
                File => {
                    for y in [7., 9., 11.] {
                        line(5., y, 12., y, rgb(0x88a8c0), 1.)
                    }
                }
                Move | Link => {
                    p.circle_filled(at(13., 12.), 5., if kind == Move { GREEN } else { BLUE });
                    line(10., 12., 16., 12., white, 1.3);
                    line(13., 9., 16., 12., white, 1.4);
                    line(13., 15., 16., 12., white, 1.4);
                }
                Info => {
                    p.circle_filled(at(13., 13.), 5., BLUE);
                    block(12., 12., 2., 4., white);
                    block(12., 9., 2., 2., white);
                }
                Trash => {
                    p.circle_filled(at(13., 13.), 5., RED);
                    line(10.5, 10.5, 15.5, 15.5, white, 1.7);
                    line(10.5, 15.5, 15.5, 10.5, white, 1.7);
                }
                Rename => {
                    block(1., 7., 16., 7., BLUE);
                    border(2., 8., 14., 5., white);
                }
                _ => {}
            }
        }
        Details | Tiles | Tree | Split | Stack | Viewer => {
            block(0., 0., 18., 18., white);
            border(0., 0., 18., 18., gray);
            block(0., 0., 18., 4., BLUE);
            match kind {
                Details => {
                    for y in [6., 10., 14.] {
                        block(2., y, 3., 2., GREEN);
                        block(7., y, 8., 2., gray);
                    }
                }
                Tiles => {
                    block(2., 6., 6., 9., GREEN);
                    block(10., 6., 6., 9., GOLD);
                }
                Tree => {
                    block(2., 6., 5., 10., GREEN);
                    for y in [7., 11., 15.] {
                        block(9., y, 7., 1., gray);
                    }
                }
                Split => {
                    block(8., 4., 2., 14., gray);
                    block(2., 6., 5., 2., GREEN);
                    block(11., 6., 5., 2., GREEN);
                }
                Stack => {
                    block(1., 10., 16., 1., gray);
                    block(2., 6., 14., 2., GREEN);
                    block(2., 12., 14., 2., GREEN);
                }
                _ => {
                    block(2., 6., 5., 9., gray);
                    block(8., 6., 8., 9., GREEN);
                    poly(&[(9., 14.), (12., 9.), (15., 14.)], white);
                }
            }
        }
        Back | Next | Up => {
            let map = |x: f32, y: f32| match kind {
                Back => at(x, y),
                Next => at(18. - x, y),
                _ => at(y, x),
            };
            for (w, c) in [(3.3, rgb(0x596875)), (1.7, white)] {
                for (a, b) in [
                    ((2., 9.), (16., 9.)),
                    ((2., 9.), (8., 3.)),
                    ((2., 9.), (8., 15.)),
                ] {
                    p.line_segment([map(a.0, a.1), map(b.0, b.1)], Stroke::new(w, c));
                }
            }
        }
        Reload => {
            for (w, c) in [(3.4, rgb(0x596875)), (1.8, white)] {
                p.add(Shape::line(
                    (0..19)
                        .map(|i| at(9., 9.) + Vec2::angled(0.25 + i as f32 * 0.295) * 6.)
                        .collect(),
                    Stroke::new(w, c),
                ));
            }
            poly(&[(16., 1.), (16., 8.), (9., 7.)], white);
        }
        Compare => {
            line(1., 5., 16., 5., BLUE, 2.);
            line(1., 13., 16., 13., GREEN, 2.);
            poly(&[(11., 1.), (17., 5.), (11., 9.)], BLUE);
            poly(&[(7., 9.), (1., 13.), (7., 17.)], GREEN);
        }
        Find => {
            p.circle_stroke(at(7., 7.), 5., Stroke::new(2., gray));
            line(11., 11., 16., 16., gray, 2.5);
        }
        Hidden => {
            p.circle_stroke(at(9., 9.), 6., Stroke::new(1.5, gray));
            p.circle_filled(at(9., 9.), 3., BLUE);
            line(2., 16., 16., 2., gray, 1.6);
        }
        Close => {
            line(5., 5., 13., 13., ink, 1.6);
            line(5., 13., 13., 5., ink, 1.6);
        }
        Plus => {
            line(4., 9., 14., 9., ink, 1.6);
            line(9., 4., 9., 14., ink, 1.6);
        }
        Menu => tri(ui, center, false, ink),
        Terminal => {
            block(0., 2., 18., 14., rgb(0x303b45));
            border(0., 2., 18., 14., gray);
            line(3., 6., 6., 9., white, 1.4);
            line(3., 12., 6., 9., white, 1.4);
            line(8., 12., 14., 12., GREEN, 1.4);
        }
    }
}

pub fn button(
    ui: &mut Ui,
    r: Rect,
    id: impl std::hash::Hash + std::fmt::Debug,
    symbol: Icon,
    label: &str,
    active: bool,
) -> Response {
    let style = Style {
        active,
        image: symbol != Icon::None,
        ..Default::default()
    };
    styled_button(ui, r, id, label, style, |ui, at| icon(ui, at, symbol))
}
/// Bouton sans libellé du bandeau d'un volet.
pub fn band_button(ui: &mut Ui, r: Rect, id: &str, symbol: Icon) -> Response {
    let style = Style {
        image: true,
        ..Default::default()
    };
    let lit = ui.rect_contains_pointer(r);
    styled_button(ui, r, id, "", style, |ui, at| {
        if !themes::band(ui, at, symbol, lit) {
            drawn(ui, at, symbol);
        }
    })
}
#[derive(Clone, Copy, Default)]
pub struct Style {
    pub active: bool,
    /// Peut aussi être tiré.
    pub drag: bool,
    /// Garder la place d'une icône.
    pub image: bool,
    /// Côté de l'icône. Zéro : la petite taille.
    pub side: f32,
    pub color: Option<Color32>,
    pub background: Option<Color32>,
}
pub fn styled_button(
    ui: &mut Ui,
    r: Rect,
    id: impl std::hash::Hash + std::fmt::Debug,
    label: &str,
    style: Style,
    paint: impl FnOnce(&Ui, Pos2),
) -> Response {
    let sense = if style.drag {
        Sense::click_and_drag()
    } else {
        Sense::click()
    };
    let res = ui.interact(r, ui.make_persistent_id(id), sense);
    res.widget_info(|| {
        let title = label.trim_end_matches("  ▾");
        use eframe::egui::{Role, WidgetInfo};
        WidgetInfo::selected(Role::Button, ui.is_enabled(), style.active, title)
    });
    let c = Colors::new(ui.visuals().dark_mode);
    let active = style.active;
    let color = style.color.unwrap_or(c.text);
    if let Some(back) = style.background {
        fill(ui, r, back);
    }
    let lit = active || res.hovered() || res.has_focus();
    if lit {
        fill(
            ui,
            r,
            if active || res.is_pointer_button_down_on() {
                c.selected
            } else {
                c.hover
            },
        );
        outline(ui, r, BLUE.gamma_multiply(0.55));
    }
    let side = if style.side > 0. {
        style.side
    } else {
        themes::SMALL
    };
    let mut area = r;
    if style.image {
        let center = if label.is_empty() {
            r.center()
        } else {
            r.left_center() + vec2(side / 2. + 4., 0.)
        };
        paint(ui, center);
        area.min.x += side + 7.;
    }
    let label = if let Some(short) = label.strip_suffix("  ▾") {
        tri(ui, r.right_center() - vec2(8., 0.), false, color);
        area.max.x -= 13.;
        short
    } else {
        label
    };
    if !label.is_empty() {
        text(
            ui,
            area,
            label,
            color,
            if !style.image {
                Align::Center
            } else {
                Align::LEFT
            },
        )
    }
    res
}

/// Rien ne recouvre ce point.
pub fn on_top(ui: &Ui, pos: Pos2) -> bool {
    // Le fond n'est pas toujours enregistré comme calque interactif.
    ui.ctx()
        .layer_id_at(pos)
        .is_none_or(|layer| layer == ui.layer_id())
}

/// Curseur en fin de texte.
pub fn focus_end(response: &Response, content: &str) {
    response.request_focus();
    let mut state = TextEdit::load_state(&response.ctx, response.id).unwrap_or_default();
    let end = eframe::egui::text::CCursor::new(content.chars().count());
    state
        .cursor
        .set_char_range(Some(eframe::egui::text::CCursorRange::one(end)));
    TextEdit::store_state(&response.ctx, response.id, state);
}
pub fn focus_text(response: &Response, content: &str) {
    response.request_focus();
    if let Some(mut state) = TextEdit::load_state(&response.ctx, response.id) {
        state
            .cursor
            .set_char_range(Some(eframe::egui::text::CCursorRange::select_all_str(
                content,
            )));
        TextEdit::store_state(&response.ctx, response.id, state);
    }
}

pub struct Bar {
    pub x: f32,
    pub y: f32,
    pub h: f32,
    pub c: Colors,
}
impl Bar {
    pub fn new(ui: &Ui, r: Rect, c: Colors) -> Self {
        fill(ui, r, c.bar);
        fill(ui, rect(r.left(), r.bottom() - 1., r.width(), 1.), c.line);
        for i in 0..5 {
            fill(
                ui,
                rect(r.left() + 3., r.center().y - 9. + 4. * i as f32, 1., 2.),
                c.dim,
            )
        }
        Self {
            x: r.left() + 9.,
            y: r.top() + 2.,
            h: r.height() - 5.,
            c,
        }
    }
    pub fn sep(&mut self, ui: &Ui) {
        fill(
            ui,
            rect(self.x + 3., self.y + 2., 1., self.h - 4.),
            self.c.line,
        );
        self.x += 8.;
    }
    pub fn item(&mut self, ui: &mut Ui, sym: Icon, label: &str, hint: &str, on: bool) -> Response {
        let w = if label.is_empty() {
            27.
        } else {
            width(ui, label) + if sym == Icon::None { 13. } else { 31. }
        };
        let r = rect(self.x, self.y, w, self.h);
        self.x += w + 1.;
        let res = button(ui, r, ("outil", self.y as i32, hint), sym, label, on);
        if hint.is_empty() {
            res
        } else {
            res.on_hover_text(t(hint))
        }
    }
}
