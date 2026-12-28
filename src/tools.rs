//! Outils : sommes de contrôle, liste de dossier, découpe et jonction,
//! dossiers vides et gros fichiers.
use super::*;
use jobs::Progress;
use lang::t;
use std::fs::{self, File};
use std::io::{self, BufRead, Read, Write};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};

const ALGOS: [(&str, &str, usize); 4] = [
    ("SHA-256", "sha256sum", 64),
    ("SHA-1", "sha1sum", 40),
    ("SHA-512", "sha512sum", 128),
    ("MD5", "md5sum", 32),
];
fn algo_of(sum: &str) -> Option<usize> {
    ALGOS.iter().position(|a| a.2 == sum.len())
}
/// Somme d'un fichier par l'outil du système, avec suivi et arrêt.
fn digest(path: &Path, algo: usize, seen: &AtomicU64, stop: &AtomicBool) -> io::Result<String> {
    let mut file = File::open(path)?;
    let mut child = Command::new(ALGOS[algo].1)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let mut input = child.stdin.take().unwrap();
    let mut buffer = vec![0; 1024 * 1024];
    let sent = loop {
        if stop.load(Relaxed) {
            break Err(io::Error::other("Annulé"));
        }
        match file.read(&mut buffer) {
            Ok(0) => break Ok(()),
            Ok(n) => {
                if let Err(e) = input.write_all(&buffer[..n]) {
                    break Err(e);
                }
                seen.fetch_add(n as u64, Relaxed);
            }
            Err(e) => break Err(e),
        }
    };
    drop(input);
    let out = child.wait_with_output()?;
    sent?;
    let text = String::from_utf8_lossy(&out.stdout);
    let sum = text.split_whitespace().next().unwrap_or_default();
    if out.status.success() && sum.len() == ALGOS[algo].2 {
        Ok(sum.to_owned())
    } else {
        Err(io::Error::other(format!("{} a échoué", ALGOS[algo].1)))
    }
}
/// Lit un fichier SHA256SUMS : formes « somme  nom » et « SHA256 (nom) = somme ».
fn parse(text: &str) -> Vec<(String, String)> {
    let hex = |s: &str| algo_of(s).is_some() && s.bytes().all(|b| b.is_ascii_hexdigit());
    text.lines()
        .filter_map(|line| {
            let line = line.trim_end().trim_start_matches('\\');
            if let Some((sum, file)) = line.split_once([' ', '\t'])
                && hex(sum)
            {
                let file = file.strip_prefix([' ', '*']).unwrap_or(file);
                return Some((sum.to_ascii_lowercase(), file.to_owned()));
            }
            let (left, sum) = line.rsplit_once(") = ")?;
            let file = left.split_once(" (")?.1;
            hex(sum).then(|| (sum.to_ascii_lowercase(), file.to_owned()))
        })
        .collect()
}
struct Line {
    path: PathBuf,
    shown: String,
    wanted: Option<String>,
    got: Option<Result<String, String>>,
}
pub struct Sums {
    root: PathBuf,
    lines: Vec<Line>,
    algo: usize,
    checking: bool,
    rx: Option<mpsc::Receiver<(usize, Result<String, String>)>>,
    stop: Arc<AtomicBool>,
    seen: Arc<AtomicU64>,
    total: u64,
    compare: String,
}
impl Drop for Sums {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
    }
}
impl Sums {
    pub fn new(app: &Calypso) -> Result<Self, String> {
        let tab = app.panes[app.active].tab();
        let root = tab.path.clone();
        let picked = selected(tab);
        if picked.is_empty() {
            return Err("Sélectionnez des fichiers".into());
        }
        let mut lines = vec![];
        let mut checking = false;
        // Un fichier de sommes seul est vérifié ; sinon les sommes sont calculées.
        if let [one] = &picked[..]
            && one
                .metadata()
                .is_ok_and(|m| m.is_file() && m.len() < 8 << 20)
            && let Ok(text) = fs::read_to_string(one)
        {
            let label = name(one).to_lowercase();
            let list = parse(&text);
            let known = label.contains("sum")
                || ["sha256", "sha512", "sha1", "md5"]
                    .iter()
                    .any(|x| label.ends_with(x));
            if known && !list.is_empty() {
                checking = true;
                for (sum, file) in list {
                    lines.push(Line {
                        path: root.join(&file),
                        shown: file,
                        wanted: Some(sum),
                        got: None,
                    });
                }
            }
        }
        if !checking {
            for top in &picked {
                for item in walkdir::WalkDir::new(top).sort_by_file_name() {
                    let Ok(item) = item else { continue };
                    if item.file_type().is_file() {
                        let path = item.into_path();
                        let shown = path.strip_prefix(&root).unwrap_or(&path);
                        lines.push(Line {
                            shown: shown.display().to_string(),
                            path,
                            wanted: None,
                            got: None,
                        });
                    }
                    if lines.len() > 20_000 {
                        return Err("Trop de fichiers : 20 000 au plus".into());
                    }
                }
            }
        }
        if lines.is_empty() {
            return Err("Aucun fichier ordinaire dans la sélection".into());
        }
        let mut out = Self {
            root,
            lines,
            algo: 0,
            checking,
            rx: None,
            stop: Default::default(),
            seen: Default::default(),
            total: 0,
            compare: String::new(),
        };
        out.start(&app.ctx);
        Ok(out)
    }
    fn start(&mut self, ctx: &Context) {
        self.stop.store(true, Relaxed);
        self.stop = Default::default();
        self.seen = Default::default();
        let sizes = self
            .lines
            .iter()
            .map(|l| l.path.metadata().map_or(0, |m| m.len()));
        self.total = sizes.sum();
        let work: Vec<_> = self
            .lines
            .iter_mut()
            .map(|l| {
                l.got = None;
                let algo = l.wanted.as_deref().and_then(algo_of).unwrap_or(self.algo);
                (l.path.clone(), algo)
            })
            .collect();
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        let (stop, seen, ctx) = (self.stop.clone(), self.seen.clone(), ctx.clone());
        std::thread::spawn(move || {
            for (i, (path, algo)) in work.into_iter().enumerate() {
                let r = digest(&path, algo, &seen, &stop).map_err(|e| e.to_string());
                if stop.load(Relaxed) || tx.send((i, r)).is_err() {
                    return;
                }
                ctx.request_repaint();
            }
        });
    }
    fn text(&self) -> String {
        let mut out = String::new();
        for l in &self.lines {
            if let Some(Ok(sum)) = &l.got {
                out += &format!("{sum}  {}\n", l.shown);
            }
        }
        out
    }
    pub fn ui(&mut self, ui: &mut Ui, app: &mut Calypso) -> bool {
        while let Some(Ok((i, r))) = self.rx.as_ref().map(|rx| rx.try_recv()) {
            self.lines[i].got = Some(r);
        }
        let done = self.lines.iter().filter(|l| l.got.is_some()).count();
        let over = done == self.lines.len();
        ui.set_width(690.);
        ui.heading(if self.checking {
            t("Vérifier les sommes de contrôle")
        } else {
            t("Sommes de contrôle")
        });
        if self.checking {
            let good = |l: &&Line| matches!((&l.got, &l.wanted), (Some(Ok(a)), Some(b)) if a == b);
            let ok = self.lines.iter().filter(good).count();
            let bad = done - ok;
            let ink = if bad > 0 {
                widgets::RED
            } else {
                widgets::GREEN
            };
            ui.colored_label(ink, format!("{ok} conforme(s) · {bad} en défaut"));
        } else {
            let before = self.algo;
            ui.horizontal(|ui| {
                for (i, (label, ..)) in ALGOS.iter().enumerate() {
                    ui.selectable_value(&mut self.algo, i, t(label));
                }
            });
            if self.algo != before {
                self.start(ui.ctx());
            }
        }
        if !over {
            let part = self.seen.load(Relaxed) as f32 / self.total.max(1) as f32;
            ui.add(egui::ProgressBar::new(part).text(format!("{done} / {}", self.lines.len())));
            ui.ctx().request_repaint_after(Duration::from_millis(200));
        }
        let wanted = self.compare.trim().to_ascii_lowercase();
        ScrollArea::vertical().max_height(330.).show_rows(
            ui,
            38.,
            self.lines.len(),
            |ui, range| {
                for l in &self.lines[range] {
                    ui.add(Label::new(&l.shown).truncate());
                    match &l.got {
                        None => ui.weak("…"),
                        Some(Err(e)) => ui.colored_label(widgets::RED, e),
                        Some(Ok(sum)) => {
                            let expected = l
                                .wanted
                                .as_deref()
                                .or((!wanted.is_empty()).then_some(&*wanted));
                            let mut text = RichText::new(sum).monospace().size(11.);
                            if let Some(e) = expected {
                                let same = e == sum;
                                text = text.color(if same { widgets::GREEN } else { widgets::RED });
                            }
                            ui.add(Label::new(text).truncate())
                        }
                    };
                }
            },
        );
        if !self.checking {
            ui.add(
                TextEdit::singleline(&mut self.compare)
                    .hint_text(t("Coller une somme attendue pour comparer"))
                    .desired_width(f32::INFINITY),
            );
        }
        let mut close = false;
        ui.horizontal(|ui| {
            if ui.add_enabled(done > 0, Button::new(t("Copier"))).clicked() {
                let text = match &self.lines[..] {
                    [
                        Line {
                            got: Some(Ok(sum)), ..
                        },
                    ] => sum.clone(),
                    _ => self.text(),
                };
                ui.ctx().copy_text(text);
            }
            if !self.checking {
                let file = ALGOS[self.algo].1.to_uppercase().replace("SUM", "SUMS");
                let to = self.root.join(&file);
                let free = over && to.symlink_metadata().is_err();
                if ui
                    .add_enabled(free, Button::new(format!("Enregistrer {file}")))
                    .on_disabled_hover_text(t("Ce fichier existe déjà, ou le calcul continue"))
                    .clicked()
                {
                    app.enqueue(Job::Write(to, self.text().into_bytes()));
                    close = true;
                }
            }
            close |= ui.button(t("Fermer")).clicked();
        });
        close
    }
}

// ---- Liste de dossier --------------------------------------------------------

#[derive(Clone, Copy, PartialEq)]
enum Style {
    Text,
    Html,
    Csv,
}
pub struct Listing {
    root: PathBuf,
    entries: Vec<Entry>,
    columns: Vec<(Column, bool)>,
    style: Style,
    deep: bool,
    name: String,
    picked: bool,
}
impl Listing {
    pub fn new(app: &Calypso) -> Self {
        let tab = app.panes[app.active].tab();
        let shown: Vec<_> = app.panes[app.active].layout.iter().map(|s| s.col).collect();
        let columns = columns::ALL
            .into_iter()
            // Les valeurs longues à lire n'y figurent pas.
            .filter(|c| c.need().is_none() && *c != Column::Location && *c != Column::Group)
            .map(|c| (c, c == Column::Name || shown.contains(&c)))
            .collect();
        Self {
            root: tab.path.clone(),
            entries: tab
                .filtered
                .iter()
                .map(|&i| tab.list.rows[i].clone())
                .filter(|e| tab.selection.paths.len() < 2 || tab.selection.paths.contains(&e.path))
                .collect(),
            columns,
            style: Style::Html,
            deep: false,
            name: format!("Liste de {}", name(&tab.path)),
            picked: tab.selection.paths.len() > 1,
        }
    }
    fn suffix(&self) -> &'static str {
        match self.style {
            Style::Text => "txt",
            Style::Html => "html",
            Style::Csv => "csv",
        }
    }
    /// Entrées, sous-dossiers compris si demandé, sans suivre les liens.
    fn all(&self) -> io::Result<Vec<Entry>> {
        let mut out = vec![];
        let mut stack: Vec<Entry> = self.entries.iter().rev().cloned().collect();
        while let Some(e) = stack.pop() {
            if self.deep && e.dir && !e.link {
                let mut rows = files::scan(&e.path, false)
                    .map(|l| l.rows)
                    .unwrap_or_default();
                rows.sort_by(|a, b| (!a.dir, &a.key).cmp(&(!b.dir, &b.key)));
                for mut r in rows.into_iter().rev() {
                    r.depth = e.depth + 1;
                    stack.push(r);
                }
            }
            out.push(e);
            if out.len() > 200_000 {
                return Err(io::Error::other("Plus de 200 000 éléments"));
            }
        }
        Ok(out)
    }
    fn render(&self) -> io::Result<String> {
        let list = self.all()?;
        let cols: Vec<_> = self.columns.iter().filter(|c| c.1).map(|c| c.0).collect();
        let cell = |e: &Entry, c: Column| match c {
            Column::Name if self.style == Style::Csv => e
                .path
                .strip_prefix(&self.root)
                .unwrap_or(&e.path)
                .display()
                .to_string(),
            Column::Size if self.style == Style::Csv => e.bytes.to_string(),
            c => e.text(c),
        };
        let total: u64 = list.iter().filter(|e| !e.dir).map(|e| e.bytes).sum();
        let sum = format!("{} élément(s) · {}", list.len(), size(total));
        let title = self.root.display().to_string();
        let mut out = String::new();
        match self.style {
            Style::Csv => {
                out.push_str(&archives::csv(cols.iter().map(|c| c.label().into())));
                for e in &list {
                    out.push_str(&archives::csv(cols.iter().map(|c| cell(e, *c))));
                }
            }
            Style::Text => {
                let rows: Vec<Vec<String>> = list
                    .iter()
                    .map(|e| {
                        let pad = "  ".repeat(e.depth);
                        let value = |c: &Column| {
                            let v = cell(e, *c);
                            if *c == Column::Name {
                                format!("{pad}{v}")
                            } else {
                                v
                            }
                        };
                        cols.iter().map(value).collect()
                    })
                    .collect();
                let head: Vec<String> = cols.iter().map(|c| c.label().into()).collect();
                let wide: Vec<usize> = (0..cols.len())
                    .map(|i| {
                        let all = rows.iter().chain([&head]);
                        all.map(|r| r[i].chars().count())
                            .max()
                            .unwrap_or(0)
                            .min(100)
                    })
                    .collect();
                out += &format!("{title}\n{sum}\n\n");
                for r in [&head].into_iter().chain(&rows) {
                    let line: Vec<_> = r
                        .iter()
                        .zip(&wide)
                        .zip(&cols)
                        .map(|((v, w), c)| {
                            if c.right() {
                                format!("{v:>w$}")
                            } else {
                                format!("{v:<w$}")
                            }
                        })
                        .collect();
                    out += line.join("  ").trim_end();
                    out.push('\n');
                }
            }
            Style::Html => {
                let safe = |s: &str| {
                    s.replace('&', "&amp;")
                        .replace('<', "&lt;")
                        .replace('>', "&gt;")
                        .replace('"', "&quot;")
                };
                out += &format!(
                    "<!DOCTYPE html>\n<html lang=\"fr\"><meta charset=\"utf-8\"><title>{0}</title>\n\
                     <style>body{{font:14px sans-serif;margin:2em}}table{{border-collapse:collapse}}\
                     td,th{{padding:3px 12px;text-align:left;border-bottom:1px solid #ddd}}\
                     .d{{text-align:right}}@media print{{body{{margin:0;font-size:10px}}}}</style>\n\
                     <h1>{0}</h1><p>{1}</p>\n<table><tr>",
                    safe(&title),
                    safe(&sum)
                );
                for c in &cols {
                    out += &format!("<th>{}</th>", c.label());
                }
                out += "</tr>\n";
                for e in &list {
                    out += "<tr>";
                    for c in &cols {
                        let v = safe(&cell(e, *c));
                        out += &if *c == Column::Name {
                            format!(
                                "<td style=\"padding-left:{}px\">{v}</td>",
                                12 + e.depth * 18
                            )
                        } else if c.right() {
                            format!("<td class=\"d\">{v}</td>")
                        } else {
                            format!("<td>{v}</td>")
                        };
                    }
                    out += "</tr>\n";
                }
                out += "</table></html>\n";
            }
        }
        Ok(out)
    }
    pub fn ui(&mut self, ui: &mut Ui, app: &mut Calypso) -> bool {
        ui.set_width(520.);
        ui.heading(t("Liste de dossier"));
        ui.weak(if self.picked {
            format!("{} éléments sélectionnés", self.entries.len())
        } else {
            format!("{} éléments affichés", self.entries.len())
        });
        ui.horizontal(|ui| {
            for (s, label) in [
                (Style::Html, "Page HTML"),
                (Style::Text, "Texte"),
                (Style::Csv, "CSV"),
            ] {
                ui.selectable_value(&mut self.style, s, t(label));
            }
            ui.checkbox(&mut self.deep, t("Avec les sous-dossiers"));
        });
        ui.horizontal_wrapped(|ui| {
            for (c, on) in &mut self.columns {
                ui.add_enabled(*c != Column::Name, egui::Checkbox::new(on, c.label()));
            }
        });
        ui.horizontal(|ui| {
            ui.label(t("Nom"));
            ui.add(TextEdit::singleline(&mut self.name).desired_width(300.));
            ui.weak(format!(".{}", self.suffix()));
        });
        let to = self
            .root
            .join(format!("{}.{}", self.name.trim(), self.suffix()));
        let free = valid_name(self.name.trim()) && to.symlink_metadata().is_err();
        let mut close = false;
        ui.horizontal(|ui| {
            let save = ui
                .add_enabled(free, Button::new(t("Enregistrer ici")))
                .on_disabled_hover_text(t("Ce nom est vide, interdit ou déjà pris"))
                .clicked();
            let copy = ui.button(t("Copier")).clicked();
            // Le navigateur sait imprimer, même sans CUPS dans Calypso.
            let print = ui
                .button(t("Ouvrir pour imprimer"))
                .on_hover_text(t("La page s’ouvre dans le navigateur, qui l’imprime."))
                .clicked();
            if save || copy || print {
                if print {
                    self.style = Style::Html;
                }
                match self.render() {
                    Err(e) => app.notify(e.to_string()),
                    Ok(text) if copy => ui.ctx().copy_text(text),
                    Ok(text) if print => {
                        let file = vault::session().map(|d| d.join("liste.html"));
                        match file.and_then(|f| fs::write(&f, text).map(|()| f)) {
                            Ok(f) => app.program("xdg-open", vec![f.into()], "/".into()),
                            Err(e) => app.notify(e.to_string()),
                        }
                    }
                    Ok(text) => app.enqueue(Job::Export(text, to.clone())),
                }
                close = !copy;
            }
            close |= ui.button(t("Fermer")).clicked();
        });
        close
    }
}

// ---- Découper et joindre -----------------------------------------------------

/// Coupe en `nom.001`, `nom.002`… et note la somme de l'original.
pub fn split(path: &Path, part: u64, dest: &Path, p: &Progress) -> io::Result<()> {
    let label = path
        .file_name()
        .ok_or_else(|| io::Error::other("Nom invalide"))?;
    let total = path.metadata()?.len();
    let count = total.div_ceil(part.max(1));
    if part == 0 || !(2..=999).contains(&count) {
        return Err(io::Error::other("Il faut de 2 à 999 morceaux"));
    }
    let named = |suffix: &str| {
        let mut n = label.to_owned();
        n.push(suffix);
        dest.join(n)
    };
    let last = named(".sha256");
    let stage = archives::staging(&last)?;
    p.count.store(count as usize, Relaxed);
    p.start(path)?;
    let mut source = File::open(path)?;
    let mut made = vec![];
    for i in 1..=count {
        p.check()?;
        let to = named(&format!(".{i:03}"));
        if to.symlink_metadata().is_ok() {
            return Err(io::Error::other(format!("{} existe déjà", name(&to))));
        }
        let temp = stage.path().join(format!("{i:03}"));
        let mut out = File::create_new(&temp)?;
        pour(&mut (&mut source).take(part), &mut out, p)?;
        out.sync_all()?;
        made.push((temp, to));
        p.done.fetch_add(1, Relaxed);
    }
    let sum = utility::sha256(path)?;
    let temp = stage.path().join("somme");
    fs::write(&temp, format!("{sum}  {}\n", label.to_string_lossy()))?;
    made.push((temp, last));
    for (temp, to) in made {
        files::rename_new(&temp, &to)?;
    }
    Ok(())
}
fn pour(from: &mut impl Read, to: &mut impl Write, p: &Progress) -> io::Result<()> {
    let mut buffer = vec![0; 1024 * 1024];
    loop {
        p.check()?;
        let n = from.read(&mut buffer)?;
        if n == 0 {
            return Ok(());
        }
        to.write_all(&buffer[..n])?;
        p.bytes.fetch_add(n as u64, Relaxed);
    }
}
/// Nom d'origine d'un premier morceau `nom.001`.
pub fn first_part(path: &Path) -> Option<PathBuf> {
    (path.extension()? == "001").then(|| path.with_extension(""))
}
/// Réunit les morceaux, et vérifie la somme quand elle est là.
pub fn join(first: &Path, dest: &Path, p: &Progress) -> io::Result<()> {
    let base = first_part(first).ok_or_else(|| io::Error::other("Choisissez le morceau .001"))?;
    let out = dest.join(base.file_name().unwrap());
    let mut parts = vec![];
    for i in 1..=999 {
        let part = first.with_extension(format!("{i:03}"));
        if !part.is_file() {
            break;
        }
        parts.push(part);
    }
    // Un trou dans la suite donnerait un fichier tronqué.
    let beyond = (parts.len() + 1..parts.len() + 20)
        .any(|i| first.with_extension(format!("{i:03}")).exists());
    if beyond {
        return Err(io::Error::other(format!(
            "Il manque le morceau {:03}",
            parts.len() + 1
        )));
    }
    let stage = archives::staging(&out)?;
    let temp = stage.path().join("fichier");
    let mut to = File::create_new(&temp)?;
    p.count.store(parts.len(), Relaxed);
    for part in &parts {
        p.start(part)?;
        pour(&mut File::open(part)?, &mut to, p)?;
        p.done.fetch_add(1, Relaxed);
    }
    to.sync_all()?;
    let mut note = base.into_os_string();
    note.push(".sha256");
    if let Ok(file) = File::open(&note) {
        let line = io::BufReader::new(file).lines().next().transpose()?;
        let wanted = parse(&line.unwrap_or_default());
        if let Some((sum, _)) = wanted.first()
            && utility::sha256(&temp)? != *sum
        {
            return Err(io::Error::other(
                "Le fichier obtenu ne correspond pas à l’original",
            ));
        }
    }
    files::rename_new(&temp, &out)
}
pub struct Split {
    path: PathBuf,
    dest: PathBuf,
    bytes: u64,
    mib: u64,
}
impl Split {
    pub fn new(app: &Calypso) -> Result<Self, &'static str> {
        let tab = app.panes[app.active].tab();
        match selected(tab).as_slice() {
            [one] if one.is_file() => Ok(Self {
                bytes: one.metadata().map_or(0, |m| m.len()),
                path: one.clone(),
                dest: tab.path.clone(),
                mib: 100,
            }),
            _ => Err("Sélectionnez un seul fichier"),
        }
    }
    pub fn ui(&mut self, ui: &mut Ui, app: &mut Calypso) -> bool {
        ui.heading(t("Découper un fichier"));
        ui.label(format!("{} · {}", name(&self.path), size(self.bytes)));
        ui.horizontal(|ui| {
            ui.label(t("Taille d’un morceau"));
            ui.add(
                DragValue::new(&mut self.mib)
                    .range(1..=1_000_000)
                    .suffix(" Mio"),
            );
            for (label, n) in [("CD", 700), ("4 Go (FAT32)", 4095), ("Courriel", 20)] {
                if ui.button(t(label)).clicked() {
                    self.mib = n;
                }
            }
        });
        let part = self.mib << 20;
        let count = self.bytes.div_ceil(part);
        let fits = (2..=999).contains(&count);
        ui.weak(if fits {
            format!("{count} morceaux, et la somme de l’original pour vérifier")
        } else {
            "Il faut de 2 à 999 morceaux".into()
        });
        let mut close = false;
        ui.horizontal(|ui| {
            if ui.add_enabled(fits, Button::new(t("Découper"))).clicked() {
                app.enqueue(Job::Split(self.path.clone(), part, self.dest.clone()));
                close = true;
            }
            close |= ui.button(t("Annuler")).clicked();
        });
        close
    }
}

// ---- Ménage ------------------------------------------------------------------

/// Dossiers sans aucun fichier. Un dossier vide n'y figure pas si son parent y est.
fn empties(root: &Path, stop: &AtomicBool) -> Vec<PathBuf> {
    fn visit(dir: &Path, root: bool, out: &mut Vec<PathBuf>, stop: &AtomicBool) -> bool {
        if stop.load(Relaxed) {
            return false;
        }
        let Ok(list) = fs::read_dir(dir) else {
            return false;
        };
        let before = out.len();
        let mut empty = true;
        for item in list {
            // Un élément illisible n'est jamais compté comme vide.
            let folder = item
                .as_ref()
                .is_ok_and(|i| i.file_type().is_ok_and(|t| t.is_dir()));
            empty &= folder && visit(&item.unwrap().path(), false, out, stop);
        }
        if empty && !root {
            out.truncate(before);
            out.push(dir.to_owned());
        }
        empty
    }
    let mut out = vec![];
    visit(root, true, &mut out, stop);
    out.sort();
    out
}
fn largest(root: &Path, count: usize, stop: &AtomicBool) -> Vec<PathBuf> {
    use std::cmp::Reverse;
    use std::os::unix::fs::MetadataExt;
    let mut top = std::collections::BinaryHeap::new();
    let device = root.metadata().map_or(0, |m| m.dev());
    let walk = walkdir::WalkDir::new(root).into_iter();
    // Reste sur le même disque.
    let here = |e: &walkdir::DirEntry| {
        !e.file_type().is_dir() || e.metadata().is_ok_and(|m| m.dev() == device)
    };
    for item in walk.filter_entry(here).filter_map(Result::ok) {
        if stop.load(Relaxed) {
            break;
        }
        if item.file_type().is_file()
            && let Ok(m) = item.metadata()
        {
            top.push(Reverse((m.len(), item.into_path())));
            if top.len() > count {
                top.pop();
            }
        }
    }
    top.into_sorted_vec().into_iter().map(|r| r.0.1).collect()
}
pub struct Sweep {
    root: PathBuf,
    count: usize,
    rx: Option<(bool, mpsc::Receiver<Vec<PathBuf>>)>,
    stop: Arc<AtomicBool>,
    none: bool,
}
impl Drop for Sweep {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
    }
}
impl Sweep {
    pub fn new(root: PathBuf) -> Self {
        Self {
            root,
            count: 100,
            rx: None,
            stop: Default::default(),
            none: false,
        }
    }
    pub fn ui(&mut self, ui: &mut Ui, app: &mut Calypso) -> bool {
        ui.heading(t("Dossiers vides et gros fichiers"));
        ui.label(format!("Dans {}", self.root.display()));
        if let Some((big, rx)) = &self.rx {
            if let Ok(list) = rx.try_recv() {
                let title = if *big {
                    "Plus gros fichiers"
                } else {
                    "Dossiers vides"
                };
                self.rx = None;
                if list.is_empty() {
                    self.none = true;
                } else {
                    let scope = Scope::Collection(title.into(), list);
                    app.pending = Some((app.active, Action::Results(scope)));
                    return true;
                }
            } else {
                ui.spinner();
                return ui.button(t("Annuler")).clicked();
            }
        }
        if self.none {
            ui.label(t("Rien trouvé."));
        }
        ui.weak(t(
            "Le résultat s’affiche dans le volet. Rien n’est supprimé.",
        ));
        let mut start = None;
        if ui.button(t("Chercher les dossiers vides")).clicked() {
            start = Some(false);
        }
        ui.horizontal(|ui| {
            if ui.button(t("Chercher les plus gros fichiers")).clicked() {
                start = Some(true);
            }
            ui.add(DragValue::new(&mut self.count).range(1..=5000));
        });
        if let Some(big) = start {
            let (tx, rx) = mpsc::channel();
            self.rx = Some((big, rx));
            self.none = false;
            let (root, count) = (self.root.clone(), self.count);
            let (stop, ctx) = (self.stop.clone(), ui.ctx().clone());
            std::thread::spawn(move || {
                let _ = tx.send(if big {
                    largest(&root, count, &stop)
                } else {
                    empties(&root, &stop)
                });
                ctx.request_repaint();
            });
        }
        ui.button(t("Fermer")).clicked()
    }
}
impl Calypso {
    pub fn join_parts(&mut self) {
        let tab = self.panes[self.active].tab();
        let first = selected(tab).into_iter().find(|p| first_part(p).is_some());
        match first {
            Some(path) => {
                let dest = tab.path.clone();
                self.enqueue(Job::Join(path, dest));
            }
            None => self.notify("Sélectionnez le premier morceau, qui finit par .001"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sums_are_parsed_and_computed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a b");
        fs::write(&path, "abc").unwrap();
        let (seen, stop) = (AtomicU64::new(0), AtomicBool::new(false));
        let md5 = digest(&path, 3, &seen, &stop).unwrap();
        assert_eq!(md5, "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(seen.load(Relaxed), 3);
        let text = format!("{md5}  a b\n{md5} *c\nMD5 (d e) = {md5}\n# non\nzz  x\n");
        let names: Vec<_> = parse(&text).into_iter().map(|l| l.1).collect();
        assert_eq!(names, ["a b", "c", "d e"]);
    }
    #[test]
    fn split_and_join_are_checked() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("film.bin");
        let data: Vec<u8> = (0..2500u32).map(|i| i as u8).collect();
        fs::write(&path, &data).unwrap();
        let p = Progress::default();
        split(&path, 1000, dir.path(), &p).unwrap();
        assert_eq!(
            fs::read(dir.path().join("film.bin.003")).unwrap().len(),
            500
        );
        let first = dir.path().join("film.bin.001");
        // L'original est encore là.
        assert!(join(&first, dir.path(), &p).is_err());
        fs::remove_file(&path).unwrap();
        join(&first, dir.path(), &p).unwrap();
        assert_eq!(fs::read(&path).unwrap(), data);
        fs::remove_file(&path).unwrap();
        fs::write(dir.path().join("film.bin.002"), "x").unwrap();
        assert!(join(&first, dir.path(), &p).is_err() && !path.exists());
        fs::remove_file(dir.path().join("film.bin.002")).unwrap();
        assert!(join(&first, dir.path(), &p).is_err() && !path.exists());
    }
    #[test]
    fn empty_folders_and_large_files() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        fs::create_dir_all(d.join("vide/dans/fond")).unwrap();
        fs::create_dir_all(d.join("plein/vide")).unwrap();
        fs::write(d.join("plein/a"), "aaa").unwrap();
        fs::write(d.join("b"), "b").unwrap();
        let stop = AtomicBool::new(false);
        assert_eq!(empties(d, &stop), [d.join("plein/vide"), d.join("vide")]);
        assert_eq!(largest(d, 1, &stop), [d.join("plein/a")]);
        assert_eq!(largest(d, 5, &stop), [d.join("plein/a"), d.join("b")]);
    }
    #[test]
    fn listings_escape_names() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("d")).unwrap();
        fs::write(dir.path().join("d/<b>&"), "abc").unwrap();
        let mut l = Listing {
            root: dir.path().into(),
            entries: vec![Entry::read(dir.path().join("d"))],
            columns: vec![(Column::Name, true), (Column::Size, true)],
            style: Style::Html,
            deep: true,
            name: String::new(),
            picked: false,
        };
        assert!(l.render().unwrap().contains(">&lt;b&gt;&amp;</td>"));
        l.style = Style::Csv;
        assert!(l.render().unwrap().contains("\"d/<b>&\";\"3\""));
        l.style = Style::Text;
        assert!(l.render().unwrap().contains("\n  <b>&"));
    }
}
