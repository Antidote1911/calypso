//! Lecture d'un texte : recherche, coloration, encodage et Markdown.
use super::*;
use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::{Color32, FontId, Rect, Stroke, TextStyle};
use encoding_rs::Encoding;
use lang::t;
use std::io::Read;
use std::sync::{Arc, OnceLock};
use widgets::{Colors, child};

/// Taille lue au plus.
const MOST: u64 = 4 * 1024 * 1024;
/// Au-delà, pas de coloration.
const COLOURED: usize = 768 * 1024;
/// Une ligne sans fin est coupée à l'affichage.
const WIDE: usize = 4000;
const ENCODINGS: [&Encoding; 7] = [
    encoding_rs::UTF_8,
    encoding_rs::WINDOWS_1252,
    encoding_rs::ISO_8859_15,
    encoding_rs::MACINTOSH,
    encoding_rs::WINDOWS_1251,
    encoding_rs::UTF_16LE,
    encoding_rs::SHIFT_JIS,
];
type Tints = Vec<Vec<(Color32, usize)>>;

/// Octets lus, avant l'affichage.
pub struct Raw {
    bytes: Vec<u8>,
    cut: bool,
    name: PathBuf,
}
/// Rien si le fichier n'est pas du texte.
pub fn load(path: &Path, name: &Path) -> std::io::Result<Option<Raw>> {
    let mut bytes = vec![];
    let file = std::fs::File::open(path)?;
    let long = file.metadata()?.len() > MOST;
    file.take(MOST).read_to_end(&mut bytes)?;
    let text = Encoding::for_bom(&bytes).is_some() || !bytes.iter().take(24576).any(|b| *b == 0);
    Ok(text.then(|| Raw {
        bytes,
        cut: long,
        name: name.to_owned(),
    }))
}
fn guess(bytes: &[u8]) -> &'static Encoding {
    if let Some((found, _)) = Encoding::for_bom(bytes) {
        return found;
    }
    match std::str::from_utf8(bytes) {
        Ok(_) => encoding_rs::UTF_8,
        // Coupé au milieu d'une lettre.
        Err(e) if e.error_len().is_none() => encoding_rs::UTF_8,
        Err(_) => encoding_rs::WINDOWS_1252,
    }
}

pub struct Reader {
    raw: Raw,
    encoding: &'static Encoding,
    lines: Arc<Vec<String>>,
    widest: usize,
    tints: Option<Tints>,
    waiting: Option<mpsc::Receiver<Tints>>,
    /// Couleurs demandées pour ce thème.
    dark: Option<bool>,
    seek: String,
    hits: Vec<usize>,
    at: usize,
    jump: bool,
    pub focus: bool,
    wrap: bool,
    blocks: Option<Vec<Block>>,
    formatted: bool,
}
impl Reader {
    pub fn new(raw: Raw) -> Self {
        let marked = raw
            .name
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "md" | "markdown" | "mkd"));
        let encoding = guess(&raw.bytes);
        let mut out = Self {
            raw,
            encoding,
            lines: Default::default(),
            widest: 0,
            tints: None,
            waiting: None,
            dark: None,
            seek: String::new(),
            hits: vec![],
            at: 0,
            jump: false,
            focus: false,
            wrap: false,
            blocks: marked.then(Vec::new),
            formatted: marked,
        };
        out.decode();
        out
    }
    fn decode(&mut self) {
        let (text, _, _) = self.encoding.decode(&self.raw.bytes);
        let lines: Vec<String> = text
            .lines()
            .map(|l| {
                l.chars()
                    .take(WIDE)
                    .collect::<String>()
                    .replace('\t', "    ")
            })
            .collect();
        self.widest = lines.iter().map(|l| l.chars().count()).max().unwrap_or(0);
        self.lines = Arc::new(lines);
        self.tints = None;
        self.waiting = None;
        self.dark = None;
        self.find();
    }
    fn find(&mut self) {
        let seek = clause::plain(&self.seek);
        self.hits = if seek.is_empty() {
            vec![]
        } else {
            let found = |l: &String| clause::plain(l).contains(&seek);
            let lines = self.lines.iter().enumerate();
            lines.filter(|(_, l)| found(l)).map(|(i, _)| i).collect()
        };
        self.at = 0;
        self.jump = !self.hits.is_empty();
    }
    fn step(&mut self, back: bool) {
        let n = self.hits.len();
        if n > 0 {
            self.at = (self.at + if back { n - 1 } else { 1 }) % n;
            self.jump = true;
        }
    }
    /// Prépare les couleurs à part : un long fichier prend du temps.
    fn colour(&mut self, ctx: &Context, dark: bool) {
        if let Some(rx) = &self.waiting
            && let Ok(t) = rx.try_recv()
        {
            self.tints = Some(t);
            self.waiting = None;
        }
        if self.dark == Some(dark) {
            return;
        }
        self.dark = Some(dark);
        self.tints = None;
        if self.blocks.is_some() {
            self.blocks = Some(markdown(&self.lines.join("\n"), dark));
        }
        if self.raw.bytes.len() > COLOURED {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.waiting = Some(rx);
        let (lines, name, ctx) = (self.lines.clone(), self.raw.name.clone(), ctx.clone());
        std::thread::spawn(move || {
            if let Some(t) = tint(&lines, &name, dark) {
                let _ = tx.send(t);
                ctx.request_repaint();
            }
        });
    }
    fn job(&self, i: usize, font: &FontId, c: Colors) -> LayoutJob {
        let line = &self.lines[i];
        let mut job = LayoutJob::default();
        let plain = [(c.text, line.len())];
        let spans = self.tints.as_ref().and_then(|t| t.get(i));
        let mut from = 0;
        for (color, len) in spans.map_or(&plain[..], |s| &s[..]) {
            let to = (from + len).min(line.len());
            if let Some(part) = line.get(from..to) {
                job.append(part, 0., TextFormat::simple(font.clone(), *color));
            }
            from = to;
        }
        if self.hits.binary_search(&i).is_ok() {
            // La ligne en cours est plus marquée que les autres.
            let now = self.hits.get(self.at) == Some(&i);
            let back = widgets::GOLD.gamma_multiply(if now { 0.55 } else { 0.22 });
            for s in &mut job.sections {
                s.format.background = back;
            }
        }
        job
    }
    pub fn ui(&mut self, ui: &mut Ui, body: Rect, c: Colors) {
        let dark = ui.visuals().dark_mode;
        self.colour(ui.ctx(), dark);
        let mut bar = body;
        bar.max.y = bar.min.y + 28.;
        let mut top = child(ui, bar.shrink2(vec2(5., 3.)), "outils du texte");
        top.horizontal(|ui| {
            let field = ui.add(
                TextEdit::singleline(&mut self.seek)
                    .hint_text(t("Rechercher"))
                    .desired_width((body.width() * 0.3).clamp(70., 210.)),
            );
            if std::mem::take(&mut self.focus) {
                field.request_focus();
            }
            if field.changed() {
                self.formatted = false;
                self.find();
            }
            if field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                self.step(ui.input(|i| i.modifiers.shift));
                field.request_focus();
            }
            if !self.seek.is_empty() {
                if ui.button("↑").clicked() {
                    self.step(true);
                }
                if ui.button("↓").clicked() {
                    self.step(false);
                }
                ui.weak(match self.hits.len() {
                    0 => "aucune".into(),
                    n => format!("{} / {n}", self.at + 1),
                });
            }
            if self.blocks.is_some() {
                ui.checkbox(&mut self.formatted, t("Mis en forme"));
            }
            if !self.formatted {
                ui.add_enabled(
                    self.lines.len() <= 5000,
                    egui::Checkbox::new(&mut self.wrap, t("Retour à la ligne")),
                );
                let before = self.encoding;
                ComboBox::from_id_salt("encodage")
                    .selected_text(self.encoding.name())
                    .show_ui(ui, |ui| {
                        for e in ENCODINGS {
                            ui.selectable_value(&mut self.encoding, e, e.name());
                        }
                    });
                if self.encoding != before {
                    self.decode();
                }
            }
            if self.raw.cut {
                ui.weak(t("Début du fichier"));
            }
        });
        let mut rest = body;
        rest.min.y = bar.max.y;
        let mut ui = child(ui, rest.shrink(5.), "texte");
        let ui = &mut ui;
        if self.formatted
            && let Some(blocks) = &self.blocks
        {
            ScrollArea::vertical()
                .id_salt("markdown")
                .auto_shrink(false)
                .show(ui, |ui| {
                    ui.set_max_width(ui.available_width().min(860.));
                    for b in blocks {
                        b.show(ui, c);
                    }
                });
            return;
        }
        let font = TextStyle::Monospace.resolve(ui.style());
        let row = ui.text_style_height(&TextStyle::Monospace);
        let jump = std::mem::take(&mut self.jump);
        let target = self.hits.get(self.at).copied().filter(|_| jump);
        if self.wrap && self.lines.len() <= 5000 {
            ScrollArea::vertical()
                .id_salt("retour")
                .auto_shrink(false)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.;
                    for i in 0..self.lines.len() {
                        let r = ui.add(Label::new(self.job(i, &font, c)).wrap());
                        if target == Some(i) {
                            r.scroll_to_me(Some(Align::Center));
                        }
                    }
                });
            return;
        }
        let glyph = ui.ctx().fonts_mut(|f| f.glyph_width(&font, 'm'));
        let mut area = ScrollArea::both().id_salt("lignes").auto_shrink(false);
        if let Some(n) = target {
            area = area.vertical_scroll_offset((n as f32 * row - rest.height() / 2.).max(0.));
        }
        ui.spacing_mut().item_spacing.y = 0.;
        area.show_rows(ui, row, self.lines.len(), |ui, range| {
            ui.set_min_width(self.widest as f32 * glyph + 20.);
            for i in range {
                let job = self.job(i, &font, c);
                ui.add(Label::new(job).extend());
            }
        });
    }
}

/// Texte coloré pour un éditeur.
pub fn highlight(ui: &Ui, text: &str, name: &Path) -> LayoutJob {
    let font = TextStyle::Monospace.resolve(ui.style());
    let lines: Vec<String> = text.split('\n').map(str::to_owned).collect();
    let tints = tint(&lines, name, ui.visuals().dark_mode);
    let mut job = LayoutJob::default();
    for (i, line) in lines.iter().enumerate() {
        if i > 0 {
            job.append(
                "\n",
                0.,
                TextFormat::simple(font.clone(), ui.visuals().text_color()),
            );
        }
        let plain = vec![(ui.visuals().text_color(), line.len())];
        let mut from = 0;
        for (color, len) in tints.as_ref().map_or(&plain, |t| &t[i]) {
            let to = (from + len).min(line.len());
            job.append(
                &line[from..to],
                0.,
                TextFormat::simple(font.clone(), *color),
            );
            from = to;
        }
    }
    job
}
fn tint(lines: &[String], name: &Path, dark: bool) -> Option<Tints> {
    use syntect::easy::HighlightLines;
    use syntect::highlighting::ThemeSet;
    use syntect::parsing::SyntaxSet;
    static SETS: OnceLock<(SyntaxSet, ThemeSet)> = OnceLock::new();
    let (syntaxes, themes) = SETS.get_or_init(|| {
        (
            SyntaxSet::load_defaults_newlines(),
            ThemeSet::load_defaults(),
        )
    });
    let file = crate::files::name(name);
    let ext = name.extension().and_then(|e| e.to_str()).unwrap_or(&file);
    // Langages absents du jeu d'origine, rendus par un voisin.
    let ext = match ext {
        "ts" | "tsx" | "jsx" | "mjs" => "js",
        "toml" | "ini" | "conf" | "desktop" | "service" => "properties",
        "zsh" | "fish" | "PKGBUILD" => "sh",
        "svg" => "xml",
        other => other,
    };
    let syntax = syntaxes
        .find_syntax_by_extension(ext)
        .or_else(|| syntaxes.find_syntax_by_extension(&file))
        .or_else(|| syntaxes.find_syntax_by_first_line(lines.first()?))?;
    if syntax.name == "Plain Text" {
        return None;
    }
    let theme = &themes.themes[if dark {
        "base16-ocean.dark"
    } else {
        "InspiredGitHub"
    }];
    let mut state = HighlightLines::new(syntax, theme);
    let mut out = Vec::with_capacity(lines.len());
    for line in lines {
        let full = format!("{line}\n");
        let spans = state.highlight_line(&full, syntaxes).ok()?;
        out.push(
            spans
                .into_iter()
                .map(|(s, t)| {
                    let f = s.foreground;
                    (Color32::from_rgb(f.r, f.g, f.b), t.len())
                })
                .collect(),
        );
    }
    Some(out)
}

// ---- Markdown ----------------------------------------------------------------

enum Block {
    Text(LayoutJob, f32, Option<String>),
    Code(String),
    Quote(LayoutJob),
    Rule,
    Table(Vec<Vec<LayoutJob>>),
}
impl Block {
    fn show(&self, ui: &mut Ui, c: Colors) {
        match self {
            Self::Text(job, indent, bullet) => {
                ui.horizontal_top(|ui| {
                    ui.add_space(*indent);
                    if let Some(b) = bullet {
                        ui.label(b);
                    }
                    ui.add(Label::new(job.clone()).wrap());
                });
                ui.add_space(5.);
            }
            Self::Code(text) => {
                egui::Frame::new()
                    .fill(c.face)
                    .inner_margin(8.)
                    .corner_radius(4.)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.monospace(text);
                    });
                ui.add_space(6.);
            }
            Self::Quote(job) => {
                let r = ui.horizontal_top(|ui| {
                    ui.add_space(14.);
                    ui.add(Label::new(job.clone()).wrap());
                });
                let r = r.response.rect;
                ui.painter()
                    .vline(r.left() + 4., r.y_range(), Stroke::new(3., c.edge));
                ui.add_space(5.);
            }
            Self::Rule => {
                ui.separator();
            }
            Self::Table(rows) => {
                let id = ui.next_auto_id();
                Grid::new(id)
                    .striped(true)
                    .spacing([18., 5.])
                    .show(ui, |ui| {
                        for row in rows {
                            for cell in row {
                                ui.label(cell.clone());
                            }
                            ui.end_row();
                        }
                    });
                ui.add_space(6.);
            }
        }
    }
}
fn markdown(text: &str, dark: bool) -> Vec<Block> {
    use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag, TagEnd};
    let ink = if dark {
        Color32::from_gray(225)
    } else {
        Color32::from_gray(35)
    };
    let options = Options::ENABLE_TABLES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_FOOTNOTES;
    let mut out = vec![];
    let mut job = LayoutJob::default();
    let mut size = 14.5;
    let (mut bold, mut italic, mut strike, mut link) = (0, 0, 0, 0);
    let mut lists: Vec<Option<u64>> = vec![];
    let mut bullet = None;
    let mut quote = 0;
    let mut code: Option<String> = None;
    let mut table: Vec<Vec<LayoutJob>> = vec![];
    // Déjà coloré par du HTML ? Il est montré tel quel, sans être interprété.
    for event in Parser::new_ext(text, options) {
        let look = |mono: bool| TextFormat {
            font_id: if mono {
                FontId::monospace(size - 1.)
            } else {
                FontId::proportional(size)
            },
            color: if link > 0 {
                widgets::BLUE
            } else if bold > 0 && dark {
                Color32::WHITE
            } else if bold > 0 {
                Color32::BLACK
            } else {
                ink
            },
            italics: italic > 0,
            strikethrough: Stroke::new(if strike > 0 { 1. } else { 0. }, ink),
            // La police n'a pas de graisse : le gras est souligné d'un trait fin.
            underline: Stroke::new(
                if link > 0 || bold > 0 && size < 15. {
                    0.6
                } else {
                    0.
                },
                ink,
            ),
            background: if mono {
                ink.gamma_multiply(0.1)
            } else {
                Color32::TRANSPARENT
            },
            ..Default::default()
        };
        let indent =
            lists.len().saturating_sub(1) as f32 * 20. + if lists.is_empty() { 0. } else { 8. };
        let mut flush = |job: &mut LayoutJob, bullet: &mut Option<String>| {
            let done = std::mem::take(job);
            if !done.text.is_empty() {
                out.push(if quote > 0 {
                    Block::Quote(done)
                } else {
                    Block::Text(done, indent, bullet.take())
                });
            }
        };
        match event {
            Event::Start(Tag::Heading { level, .. }) => {
                size = [25., 21., 18., 16., 15.2, 15.][level as usize - 1];
                bold += 1;
            }
            Event::End(TagEnd::Heading(_)) => {
                flush(&mut job, &mut bullet);
                size = 14.5;
                bold -= 1;
            }
            Event::End(TagEnd::Paragraph) => flush(&mut job, &mut bullet),
            Event::Start(Tag::Strong) => bold += 1,
            Event::End(TagEnd::Strong) => bold -= 1,
            Event::Start(Tag::Emphasis) => italic += 1,
            Event::End(TagEnd::Emphasis) => italic -= 1,
            Event::Start(Tag::Strikethrough) => strike += 1,
            Event::End(TagEnd::Strikethrough) => strike -= 1,
            Event::Start(Tag::Link { .. }) => link += 1,
            Event::End(TagEnd::Link) => link -= 1,
            Event::Start(Tag::Image { .. }) => job.append("[image] ", 0., look(false)),
            Event::Start(Tag::List(first)) => {
                flush(&mut job, &mut bullet);
                lists.push(first);
            }
            Event::End(TagEnd::List(_)) => {
                lists.pop();
            }
            Event::Start(Tag::Item) => {
                bullet = Some(match lists.last_mut() {
                    Some(Some(n)) => {
                        *n += 1;
                        format!("{}.", *n - 1)
                    }
                    _ => "•".into(),
                });
            }
            Event::End(TagEnd::Item) => flush(&mut job, &mut bullet),
            Event::TaskListMarker(done) => {
                bullet = Some(if done { "☑" } else { "☐" }.into());
            }
            Event::Start(Tag::BlockQuote(_)) => quote += 1,
            Event::End(TagEnd::BlockQuote(_)) => quote -= 1,
            Event::Start(Tag::CodeBlock(kind)) => {
                flush(&mut job, &mut bullet);
                let _: CodeBlockKind = kind;
                code = Some(String::new());
            }
            Event::End(TagEnd::CodeBlock) => {
                if let Some(t) = code.take() {
                    out.push(Block::Code(t.trim_end().to_owned()));
                }
            }
            Event::Start(Tag::TableHead | Tag::TableRow) => {
                bold += i32::from(matches!(event, Event::Start(Tag::TableHead)));
                table.push(vec![]);
            }
            Event::End(TagEnd::TableHead) => bold -= 1,
            Event::End(TagEnd::TableCell) => {
                if let Some(row) = table.last_mut() {
                    row.push(std::mem::take(&mut job));
                }
            }
            Event::End(TagEnd::Table) => out.push(Block::Table(std::mem::take(&mut table))),
            Event::Rule => out.push(Block::Rule),
            Event::Text(t) | Event::Html(t) | Event::InlineHtml(t) => match &mut code {
                Some(c) => c.push_str(&t),
                None => job.append(&t, 0., look(false)),
            },
            Event::Code(t) => job.append(&t, 0., look(true)),
            Event::SoftBreak => job.append(" ", 0., look(false)),
            Event::HardBreak => job.append("\n", 0., look(false)),
            _ => {}
        }
    }
    if !job.text.is_empty() {
        out.push(Block::Text(job, 0., None));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn raw(name: &str, bytes: &[u8]) -> Raw {
        Raw {
            bytes: bytes.to_vec(),
            cut: false,
            name: name.into(),
        }
    }
    #[test]
    fn encodings_are_guessed_and_searches_ignore_accents() {
        assert_eq!(guess("été".as_bytes()), encoding_rs::UTF_8);
        assert_eq!(guess(b"\xe9t\xe9"), encoding_rs::WINDOWS_1252);
        assert_eq!(guess(b"\xff\xfea\0"), encoding_rs::UTF_16LE);
        let mut r = Reader::new(raw("a.txt", b"un\n\xc9t\xe9\n\tdeux\n\xe9t\xe9"));
        assert_eq!(r.lines[1], "Été");
        r.seek = "ete".into();
        r.find();
        assert_eq!(r.hits, [1, 3]);
        r.step(true);
        assert_eq!(r.at, 1);
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("b");
        std::fs::write(&file, b"a\0b").unwrap();
        assert!(load(&file, &file).unwrap().is_none());
    }
    #[test]
    fn code_is_coloured_and_markdown_is_laid_out() {
        let lines = ["fn main() {".to_owned(), "    let été = \"a\";".into()];
        let t = tint(&lines, Path::new("a.rs"), true).unwrap();
        assert!(t[1].len() > 2);
        assert_eq!(t[1].iter().map(|s| s.1).sum::<usize>(), lines[1].len() + 1);
        assert!(tint(&lines, Path::new("a.txt"), true).is_none());
        let text = "# Titre\n\nUn **mot**\n\n- a\n- [x] b\n  1. c\n\n> cité\n\n```\ncode\n```\n---\n|x|y|\n|-|-|\n|1|2|\n";
        let blocks = markdown(text, false);
        let kinds: String = blocks
            .iter()
            .map(|b| match b {
                Block::Text(_, _, None) => 't',
                Block::Text(..) => 'l',
                Block::Code(_) => 'c',
                Block::Quote(_) => 'q',
                Block::Rule => 'r',
                Block::Table(rows) => {
                    assert_eq!((rows.len(), rows[1].len()), (2, 2));
                    'T'
                }
            })
            .collect();
        assert_eq!(kinds, "ttlllqcrT");
    }
}
