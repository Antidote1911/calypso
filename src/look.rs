//! Apparence : couleurs, police, taille du texte, densité et échelle.
use super::*;
use lang::t;
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::sync::atomic::{AtomicU8, Ordering::Relaxed};
use widgets::Colors;

type Shades = BTreeMap<String, u32>;
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    /// Clair ou sombre selon le bureau.
    pub follow: bool,
    pub light: Shades,
    pub night: Shades,
    /// Fichier de police et rang dans ce fichier. Vide : Noto Sans.
    pub font: String,
    pub face: u32,
    /// Dixièmes de point.
    pub text: u16,
    pub row: u8,
    pub scale: u16,
}
impl Default for Look {
    fn default() -> Self {
        Self {
            follow: false,
            light: Shades::new(),
            night: Shades::new(),
            font: String::new(),
            face: 0,
            text: 125,
            row: 21,
            scale: 100,
        }
    }
}
thread_local! {
    static NOW: RefCell<(Look, [Colors; 2])> =
        RefCell::new((Look::default(), [Colors::standard(false), Colors::standard(true)]));
}
pub fn colors(dark: bool) -> Colors {
    NOW.with_borrow(|n| n.1[usize::from(dark)])
}
/// Taille du texte dessiné par Calypso.
pub fn size() -> f32 {
    NOW.with_borrow(|n| f32::from(n.0.text) / 10.)
}
/// Hauteur d'une ligne de liste ou d'arbre.
pub fn row() -> f32 {
    NOW.with_borrow(|n| f32::from(n.0.row).max(f32::from(n.0.text) / 10. + 6.))
}
pub fn custom(dark: bool) -> bool {
    NOW.with_borrow(|n| !if dark { &n.0.night } else { &n.0.light }.is_empty())
}
const NAMES: [(&str, &str); 13] = [
    ("bar", "Barres"),
    ("face", "Fond des barres d’état"),
    ("text", "Texte"),
    ("line", "Séparations"),
    ("edge", "Bordures"),
    ("bg", "Fond des listes"),
    ("hover", "Survol"),
    ("selected", "Sélection"),
    ("folder", "Dossiers"),
    ("dim", "Texte secondaire"),
    ("src", "Volet actif"),
    ("dst", "Autre volet"),
    ("path", "Chemin"),
];
fn field<'a>(c: &'a mut Colors, name: &str) -> &'a mut Color32 {
    match name {
        "bar" => &mut c.bar,
        "face" => &mut c.face,
        "text" => &mut c.text,
        "line" => &mut c.line,
        "edge" => &mut c.edge,
        "bg" => &mut c.bg,
        "hover" => &mut c.hover,
        "selected" => &mut c.selected,
        "folder" => &mut c.folder,
        "dim" => &mut c.dim,
        "src" => &mut c.src,
        "dst" => &mut c.dst,
        _ => &mut c.path,
    }
}
fn blend(dark: bool, shades: &Shades) -> Colors {
    let mut c = Colors::standard(dark);
    for (name, _) in NAMES {
        if let Some(v) = shades.get(name) {
            *field(&mut c, name) = widgets::rgb(*v);
        }
    }
    c
}
impl Look {
    fn clean(&self) -> Self {
        Self {
            text: self.text.clamp(100, 180),
            row: self.row.clamp(17, 40),
            scale: self.scale.clamp(70, 250),
            ..self.clone()
        }
    }
    pub fn apply(&self, ctx: &Context) {
        let look = self.clean();
        let font = NOW.with_borrow(|n| (n.0.font.clone(), n.0.face));
        if font != (look.font.clone(), look.face) {
            widgets::font(ctx, &look.font, look.face);
        }
        ctx.set_zoom_factor(f32::from(look.scale) / 100.);
        let shades = [blend(false, &look.light), blend(true, &look.night)];
        NOW.set((look, shades));
    }
}

/// Dernière réponse du bureau : 0 inconnu, 1 clair, 2 sombre.
static DESKTOP: AtomicU8 = AtomicU8::new(0);
pub fn ask_desktop(ctx: &Context) {
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let Ok(out) = std::process::Command::new("gsettings")
            .args(["get", "org.gnome.desktop.interface", "color-scheme"])
            .output()
        else {
            return;
        };
        let text = String::from_utf8_lossy(&out.stdout);
        let v = if text.contains("dark") {
            2
        } else if out.status.success() {
            1
        } else {
            0
        };
        DESKTOP.store(v, Relaxed);
        ctx.request_repaint();
    });
}
pub fn desktop() -> Option<bool> {
    match DESKTOP.load(Relaxed) {
        0 => None,
        v => Some(v == 2),
    }
}

/// Polices installées : nom, fichier, rang.
type Fonts = Vec<(String, String, u32)>;
fn installed() -> Fonts {
    let Ok(out) = std::process::Command::new("fc-list")
        .args([
            ":style=Regular:lang=fr",
            "--format",
            "%{family[0]}\t%{file}\t%{index}\n",
        ])
        .output()
    else {
        return vec![];
    };
    let mut list: Fonts = String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|l| {
            let mut p = l.split('\t');
            let (name, file, face) = (p.next()?, p.next()?, p.next()?.parse().ok()?);
            let ext = file.rsplit('.').next()?.to_lowercase();
            // Les rangs au-delà de 65535 désignent des variantes.
            (matches!(ext.as_str(), "ttf" | "otf" | "ttc") && face < 65536)
                .then(|| (name.into(), file.into(), face))
        })
        .collect();
    list.sort();
    list.dedup_by(|a, b| a.0 == b.0);
    list
}

pub struct Editor {
    dark: bool,
    fonts: Option<Fonts>,
    note: String,
}
impl Editor {
    pub fn new(dark: bool) -> Self {
        Self {
            dark,
            fonts: None,
            note: String::new(),
        }
    }
    pub fn sizes(&mut self, ui: &mut Ui, look: &mut Look) {
        let fonts = self.fonts.get_or_insert_with(installed);
        Grid::new("texte").spacing([14., 5.]).show(ui, |ui| {
            ui.label(t("Police"));
            let label = fonts
                .iter()
                .find(|f| f.1 == look.font && f.2 == look.face)
                .map_or("Noto Sans (d’origine)", |f| f.0.as_str());
            ComboBox::from_id_salt("police")
                .width(240.)
                .height(300.)
                .selected_text(t(label))
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_label(look.font.is_empty(), t("Noto Sans (d’origine)"))
                        .clicked()
                    {
                        (look.font, look.face) = (String::new(), 0);
                    }
                    for (name, file, face) in &*fonts {
                        let on = *file == look.font && *face == look.face;
                        if ui.selectable_label(on, t(name)).clicked() {
                            (look.font, look.face) = (file.clone(), *face);
                        }
                    }
                });
            ui.end_row();
            ui.label(t("Taille du texte"));
            let mut size = f32::from(look.text) / 10.;
            if ui
                .add(Slider::new(&mut size, 10.0..=18.).step_by(0.5))
                .changed()
            {
                look.text = (size * 10.).round() as u16;
            }
            ui.end_row();
            ui.label(t("Hauteur des lignes"));
            ui.add(Slider::new(&mut look.row, 17..=40).suffix(" px"));
            ui.end_row();
            ui.label(t("Échelle de l’interface"));
            ui.add(
                Slider::new(&mut look.scale, 70..=250)
                    .step_by(5.)
                    .suffix(" %"),
            );
            ui.end_row();
        });
    }
    pub fn shades(&mut self, ui: &mut Ui, look: &mut Look) {
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.dark, false, t("Thème clair"));
            ui.selectable_value(&mut self.dark, true, t("Thème sombre"));
        });
        let shades = if self.dark {
            &mut look.night
        } else {
            &mut look.light
        };
        let mut now = blend(self.dark, shades);
        Grid::new("couleurs").spacing([14., 4.]).show(ui, |ui| {
            for (i, (name, label)) in NAMES.iter().enumerate() {
                let color = field(&mut now, name);
                let mut raw = [color.r(), color.g(), color.b()];
                ui.horizontal(|ui| {
                    if ui.color_edit_button_srgb(&mut raw).changed() {
                        let [r, g, b] = raw.map(u32::from);
                        shades.insert((*name).into(), r << 16 | g << 8 | b);
                    }
                    ui.label(t(label));
                    if shades.contains_key(*name)
                        && ui.small_button("↺").on_hover_text(t("D’origine")).clicked()
                    {
                        shades.remove(*name);
                    }
                });
                if i % 2 == 1 {
                    ui.end_row();
                }
            }
        });
        ui.horizontal(|ui| {
            if ui.button(t("Couleurs d’origine")).clicked() {
                if self.dark {
                    look.night.clear();
                } else {
                    look.light.clear();
                }
            }
            if ui.button(t("Copier le thème")).clicked() {
                let text = serde_json::json!({"clair": look.light, "sombre": look.night});
                ui.ctx().copy_text(format!("{text:#}"));
                self.note = "Thème copié : collez-le dans un fichier pour le garder.".into();
            }
        });
        ui.horizontal(|ui| {
            let id = ui.scope_id().with("thème collé");
            let mut text: String = ui.data_mut(|d| d.get_temp(id)).unwrap_or_default();
            let field = ui.add(
                TextEdit::singleline(&mut text)
                    .hint_text(t("Collez ici un thème copié"))
                    .desired_width(260.),
            );
            if field.changed() && !text.trim().is_empty() {
                match read(&text) {
                    Ok([light, night]) => {
                        (look.light, look.night) = (light, night);
                        self.note = "Thème lu.".into();
                        text.clear();
                    }
                    Err(e) => self.note = e,
                }
            }
            ui.data_mut(|d| d.insert_temp(id, text));
        });
        if !self.note.is_empty() {
            ui.weak(&self.note);
        }
    }
}
fn read(text: &str) -> Result<[Shades; 2], String> {
    let mut all: BTreeMap<String, Shades> =
        serde_json::from_str(text).map_err(|_| "Ce texte n’est pas un thème Calypso")?;
    let known = |s: &Shades| {
        s.iter()
            .all(|(k, v)| NAMES.iter().any(|n| n.0 == k) && *v <= 0xffffff)
    };
    if all.is_empty()
        || !all.keys().all(|k| k == "clair" || k == "sombre")
        || !all.values().all(known)
    {
        return Err("Ce texte n’est pas un thème Calypso".into());
    }
    Ok(["clair", "sombre"].map(|k| all.remove(k).unwrap_or_default()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn themes_are_checked_before_use() {
        let [light, night] = read(r#"{"clair":{"bg":255},"sombre":{}}"#).unwrap();
        assert_eq!(light["bg"], 255);
        assert!(night.is_empty());
        for bad in [
            r#"{}"#,
            r#"{"clair":{"inconnu":1}}"#,
            r#"{"autre":{}}"#,
            "x",
        ] {
            assert!(read(bad).is_err(), "{bad}");
        }
        assert_eq!(blend(false, &light).bg, widgets::rgb(255));
        assert_eq!(blend(false, &light).text, Colors::standard(false).text);
        let odd = Look {
            text: 900,
            row: 0,
            scale: 1,
            ..Default::default()
        };
        let fixed = odd.clean();
        assert_eq!((fixed.text, fixed.row, fixed.scale), (180, 17, 70));
    }
}
