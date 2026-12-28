//! Renommage en série : modèle, règles enchaînées, script et correction à la
//! main dans l'aperçu.
use super::*;
use columns::Info;
use lang::t;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write;
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
enum Step {
    Lower,
    Upper,
    /// Une capitale à chaque mot.
    Words,
    /// Une capitale au début seulement.
    Sentence,
    Accents,
    Spaces,
    Insert {
        text: String,
        at: u32,
        end: bool,
    },
    Remove {
        at: u32,
        count: u32,
        end: bool,
    },
    Swap {
        find: String,
        with: String,
        regex: bool,
    },
    Script(String),
}
const EXAMPLE: &str = r#"nom + " - " + chiffres(n, 3)"#;
impl Step {
    fn kinds() -> [(&'static str, Self); 10] {
        let text = String::new;
        [
            ("minuscules", Self::Lower),
            ("MAJUSCULES", Self::Upper),
            ("Capitale à chaque mot", Self::Words),
            ("Capitale au début", Self::Sentence),
            ("Retirer les accents", Self::Accents),
            ("Resserrer les espaces", Self::Spaces),
            (
                "Insérer un texte",
                Self::Insert {
                    text: text(),
                    at: 0,
                    end: false,
                },
            ),
            (
                "Supprimer des caractères",
                Self::Remove {
                    at: 0,
                    count: 1,
                    end: false,
                },
            ),
            (
                "Remplacer",
                Self::Swap {
                    find: text(),
                    with: text(),
                    regex: false,
                },
            ),
            ("Script", Self::Script(EXAMPLE.into())),
        ]
    }
    fn label(&self) -> &'static str {
        Self::kinds()
            .into_iter()
            .find(|k| std::mem::discriminant(&k.1) == std::mem::discriminant(self))
            .map_or("", |k| k.0)
    }
    fn ui(&mut self, ui: &mut Ui) -> bool {
        let field = |ui: &mut Ui, text: &mut String, hint: &str, wide: f32| {
            ui.add(
                TextEdit::singleline(text)
                    .hint_text(hint)
                    .desired_width(wide),
            )
            .changed()
        };
        let place = |ui: &mut Ui, at: &mut u32, end: &mut bool| {
            ui.label(t("à la position"));
            let a = ui.add(DragValue::new(at).range(0..=255)).changed();
            a | ui.checkbox(end, t("depuis la fin")).changed()
        };
        match self {
            Self::Insert { text, at, end } => {
                let a = field(ui, text, "Texte", 150.);
                a | place(ui, at, end)
            }
            Self::Remove { at, count, end } => {
                let a = ui.add(DragValue::new(count).range(1..=255)).changed();
                a | place(ui, at, end)
            }
            Self::Swap { find, with, regex } => {
                let a = field(ui, find, "Chercher", 130.);
                let b = field(ui, with, "Remplacer par", 130.);
                a | b | ui.checkbox(regex, t("Expression")).changed()
            }
            Self::Script(source) => ui
                .add(
                    TextEdit::multiline(source)
                        .code_editor()
                        .desired_rows(2)
                        .desired_width(430.),
                )
                .on_hover_text(t("Langage Rhai. Variables : nom, ext, n, dossier.\n\
                     Fonctions : majuscules, minuscules, sans_accents, chiffres(n, 3),\n\
                     remplace(texte, expression, par).\n\
                     La dernière valeur devient le nom."))
                .changed(),
            _ => false,
        }
    }
}
/// Étape prête, expressions compilées une seule fois.
enum Ready<'a> {
    Plain(&'a Step),
    Regex(regex::Regex, &'a str),
    Program(Box<engine::Program>),
}
fn words(text: &str) -> String {
    let mut fresh = true;
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        if fresh && ch.is_alphabetic() {
            out.extend(ch.to_uppercase());
        } else {
            out.extend(ch.to_lowercase());
        }
        fresh = !ch.is_alphanumeric() && !matches!(ch, '\'' | '’');
    }
    out
}
fn sentence(text: &str) -> String {
    let mut fresh = true;
    text.chars()
        .flat_map(|ch| {
            let up = fresh && ch.is_alphabetic();
            fresh &= !ch.is_alphabetic();
            if up {
                ch.to_uppercase().collect::<Vec<_>>()
            } else {
                ch.to_lowercase().collect()
            }
        })
        .collect()
}
impl Ready<'_> {
    fn apply(&self, text: &str, vars: &[(&str, rhai::Dynamic)]) -> Result<String, String> {
        let spot = |at: u32, end: bool, len: usize| {
            let at = (at as usize).min(len);
            if end { len - at } else { at }
        };
        Ok(match self {
            Self::Regex(re, with) => re.replace_all(text, *with).into_owned(),
            Self::Program(program) => {
                let mut vars = vars.to_vec();
                vars.push(("nom", text.to_owned().into()));
                program.text(&vars)?
            }
            Self::Plain(step) => match step {
                Step::Lower => text.to_lowercase(),
                Step::Upper => text.to_uppercase(),
                Step::Words => words(text),
                Step::Sentence => sentence(text),
                Step::Accents => clause::strip(text),
                Step::Spaces => text.split_whitespace().collect::<Vec<_>>().join(" "),
                Step::Insert { text: new, at, end } => {
                    let mut chars: Vec<char> = text.chars().collect();
                    let at = spot(*at, *end, chars.len());
                    chars.splice(at..at, new.chars());
                    chars.into_iter().collect()
                }
                Step::Remove { at, count, end } => {
                    let chars: Vec<char> = text.chars().collect();
                    let at = spot(*at, *end, chars.len());
                    // Depuis la fin, on efface vers le début.
                    let (from, to) = if *end {
                        (at.saturating_sub(*count as usize), at)
                    } else {
                        (at, (at + *count as usize).min(chars.len()))
                    };
                    chars[..from].iter().chain(&chars[to..]).collect()
                }
                Step::Swap { find, with, .. } if !find.is_empty() => text.replace(find, with),
                _ => text.to_owned(),
            },
        })
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Batch {
    #[serde(skip)]
    paths: Vec<PathBuf>,
    /// Éléments choisis, avant l'ajout des sous-dossiers.
    #[serde(skip)]
    chosen: Vec<PathBuf>,
    #[serde(skip)]
    enabled: Vec<bool>,
    /// Noms corrigés à la main dans l'aperçu.
    #[serde(skip)]
    manual: BTreeMap<PathBuf, String>,
    #[serde(skip)]
    editing: Option<usize>,
    #[serde(skip)]
    infos: HashMap<PathBuf, Arc<Info>>,
    #[serde(skip)]
    reading: Option<mpsc::Receiver<(PathBuf, Info)>>,
    template: String,
    find: String,
    replacement: String,
    regex: bool,
    case: usize,
    start: u32,
    pad: usize,
    step: u32,
    extension: bool,
    steps: Vec<Step>,
    /// Ajouter « (2) » aux noms déjà pris.
    resolve: bool,
    deep: bool,
    #[serde(skip)]
    preview: Vec<(String, Option<String>)>,
    #[serde(skip)]
    first: bool,
    #[serde(skip)]
    stale: bool,
}
impl Default for Batch {
    fn default() -> Self {
        Self::new(vec![])
    }
}
/// Variables qui demandent d'ouvrir le fichier.
const MEDIA: [&str; 8] = [
    "{prise",
    "{largeur}",
    "{hauteur}",
    "{titre}",
    "{artiste}",
    "{album}",
    "{piste}",
    "{année}",
];
const VARIABLES: [(&str, &str); 14] = [
    ("Nom", "{nom}"),
    ("Numéro", "{n}"),
    ("Extension", "{ext}"),
    ("Dossier parent", "{parent}"),
    ("Date de modification", "{date:%Y-%m-%d}"),
    ("Heure de modification", "{date:%Hh%M}"),
    ("Date de prise de vue", "{prise:%Y-%m-%d}"),
    ("Largeur de l’image", "{largeur}"),
    ("Hauteur de l’image", "{hauteur}"),
    ("Titre", "{titre}"),
    ("Artiste", "{artiste}"),
    ("Album", "{album}"),
    ("Piste", "{piste}"),
    ("Année", "{année}"),
];
fn stamp(time: chrono::NaiveDateTime, format: &str) -> Result<String, String> {
    let mut out = String::new();
    write!(out, "{}", time.format(format)).map_err(|_| "Format de date invalide".to_owned())?;
    Ok(out)
}
impl Batch {
    pub fn new(paths: Vec<PathBuf>) -> Self {
        Self {
            enabled: vec![true; paths.len()],
            chosen: paths.clone(),
            paths,
            manual: BTreeMap::new(),
            editing: None,
            infos: HashMap::new(),
            reading: None,
            template: "{nom}".into(),
            find: String::new(),
            replacement: String::new(),
            regex: false,
            case: 0,
            start: 1,
            pad: 3,
            step: 1,
            extension: true,
            steps: vec![],
            resolve: false,
            deep: false,
            preview: vec![],
            first: true,
            stale: true,
        }
    }
    pub fn apply(&mut self, mut template: Self) {
        template.paths = std::mem::take(&mut self.paths);
        template.chosen = std::mem::take(&mut self.chosen);
        template.enabled = std::mem::take(&mut self.enabled);
        template.infos = std::mem::take(&mut self.infos);
        template.reading = self.reading.take();
        template.first = true;
        template.stale = true;
        template.pad = template.pad.min(12);
        let deep = template.deep != self.deep;
        *self = template;
        if deep {
            self.gather();
        }
    }
    /// Avec les sous-dossiers, seuls des fichiers sont renommés : un dossier
    /// renommé changerait le chemin des suivants.
    fn gather(&mut self) {
        self.manual.clear();
        self.paths = if self.deep {
            let mut seen = BTreeSet::new();
            self.chosen
                .iter()
                .flat_map(|p| {
                    walkdir::WalkDir::new(p)
                        .follow_root_links(false)
                        .sort_by_file_name()
                })
                .filter_map(Result::ok)
                .filter(|e| !e.file_type().is_dir())
                .map(walkdir::DirEntry::into_path)
                .filter(|p| seen.insert(p.clone()))
                .take(50_000)
                .collect()
        } else {
            self.chosen.clone()
        };
        self.enabled = vec![true; self.paths.len()];
        self.stale = true;
    }
    fn needs_media(&self) -> bool {
        MEDIA.iter().any(|m| self.template.contains(m))
    }
    /// Lit les médias en arrière-plan, une seule fois par fichier.
    fn load(&mut self, ctx: &Context) {
        if let Some(rx) = &self.reading {
            loop {
                match rx.try_recv() {
                    Ok((path, info)) => {
                        self.infos.insert(path, Arc::new(info));
                        self.stale = true;
                    }
                    Err(mpsc::TryRecvError::Empty) => return,
                    Err(mpsc::TryRecvError::Disconnected) => break,
                }
            }
            self.reading = None;
        }
        if !self.needs_media() {
            return;
        }
        let missing: Vec<_> = self
            .paths
            .iter()
            .filter(|p| !self.infos.contains_key(*p))
            .cloned()
            .collect();
        if missing.is_empty() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.reading = Some(rx);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            for path in missing {
                let info = columns::media(&path);
                if tx.send((path, info)).is_err() {
                    return;
                }
                ctx.request_repaint();
            }
            drop(tx);
            ctx.request_repaint();
        });
    }
    /// Remplace les variables du modèle. Une variable inconnue reste visible.
    fn fill(&self, path: &Path, stem: &str, ext: &str, number: u64) -> Result<String, String> {
        let mut out = String::new();
        let mut rest = self.template.as_str();
        let empty = Info::default();
        let info = self.infos.get(path).map_or(&empty, |i| i);
        let date = |name: &str, format: Option<&str>| -> Result<String, String> {
            let format = format.unwrap_or("%Y-%m-%d");
            let time = if name == "prise" {
                chrono::NaiveDateTime::parse_from_str(&info.taken, "%Y:%m:%d %H:%M:%S").ok()
            } else {
                path.symlink_metadata()
                    .and_then(|m| m.modified())
                    .ok()
                    .map(|t| chrono::DateTime::<chrono::Local>::from(t).naive_local())
            };
            time.map_or(Err("Date inconnue".into()), |t| stamp(t, format))
        };
        let known = |text: &str, label: &str| {
            if text.is_empty() {
                Err(format!("{label} inconnu"))
            } else {
                Ok(text.replace('/', "-"))
            }
        };
        while let Some(at) = rest.find('{') {
            out.push_str(&rest[..at]);
            let tail = &rest[at..];
            let Some(end) = tail.find('}') else {
                rest = tail;
                break;
            };
            let (key, format) = match tail[1..end].split_once(':') {
                Some((k, f)) => (k, Some(f)),
                None => (&tail[1..end], None),
            };
            let value = match key {
                "nom" => stem.to_owned(),
                "n" => format!("{number:0w$}", w = self.pad.min(12)),
                "ext" => ext.to_owned(),
                "parent" => path.parent().map(name).unwrap_or_default(),
                "date" | "prise" => date(key, format)?,
                "largeur" | "hauteur" => {
                    let size = info.size.ok_or("Dimensions inconnues")?;
                    if key == "largeur" { size.0 } else { size.1 }.to_string()
                }
                "titre" => known(&info.title, "Titre")?,
                "artiste" => known(&info.artist, "Artiste")?,
                "album" => known(&info.album, "Album")?,
                "piste" => {
                    let n = info.track.split('/').next().unwrap_or_default();
                    known(n, "Numéro de piste")?
                        .parse::<u32>()
                        .map_or_else(|_| n.to_owned(), |n| format!("{n:02}"))
                }
                "année" => known(info.year.get(..4).unwrap_or(&info.year), "Année")?,
                _ => tail[..=end].to_owned(),
            };
            out.push_str(&value);
            rest = &tail[end + 1..];
        }
        out.push_str(rest);
        Ok(out)
    }
    fn build(&mut self) {
        self.stale = false;
        let mut broken = None;
        let mut bad = |e: String| broken = Some(e);
        let expression = (self.regex && !self.find.is_empty())
            .then(|| regex::Regex::new(&self.find))
            .and_then(|r| r.map_err(|_| bad("Expression invalide".into())).ok());
        let mut steps = vec![];
        for step in &self.steps {
            steps.push(match step {
                Step::Swap { find, with, regex } if *regex && !find.is_empty() => {
                    match regex::Regex::new(find) {
                        Ok(re) => Ready::Regex(re, with),
                        Err(_) => {
                            bad("Expression invalide".into());
                            break;
                        }
                    }
                }
                Step::Script(source) => match engine::Program::new(source) {
                    Ok(p) => Ready::Program(Box::new(p)),
                    Err(e) => {
                        bad(e);
                        break;
                    }
                },
                other => Ready::Plain(other),
            });
        }
        let mut number = u64::from(self.start);
        let mut names = vec![];
        for (i, p) in self.paths.iter().enumerate() {
            let original = name(p);
            let ext = p
                .extension()
                .map(|e| e.to_string_lossy().into_owned())
                .unwrap_or_default();
            let keep_ext = self.extension && !ext.is_empty() && !p.is_dir();
            let base = if keep_ext {
                p.file_stem().and_then(|v| v.to_str()).unwrap_or(&original)
            } else {
                &original
            };
            let make = || -> Result<String, String> {
                if let Some(e) = &broken {
                    return Err(e.clone());
                }
                let stem = match &expression {
                    Some(re) => re.replace_all(base, self.replacement.as_str()).into_owned(),
                    None if !self.find.is_empty() => base.replace(&self.find, &self.replacement),
                    None => base.to_owned(),
                };
                let mut value = self.fill(p, &stem, &ext, number)?;
                match self.case {
                    1 => value = value.to_lowercase(),
                    2 => value = value.to_uppercase(),
                    _ => {}
                }
                let vars = [
                    ("ext", ext.clone().into()),
                    ("n", (number as i64).into()),
                    ("dossier", p.parent().map(name).unwrap_or_default().into()),
                ];
                for step in &steps {
                    value = step.apply(&value, &vars)?;
                }
                if keep_ext {
                    value.push('.');
                    value.push_str(&ext);
                }
                Ok(value)
            };
            let result = match self.manual.get(p) {
                Some(text) => Ok(text.clone()),
                None => make(),
            };
            if self.enabled[i] {
                number = number.saturating_add(u64::from(self.step));
            }
            names.push(match result {
                Ok(v) => (v, None),
                Err(e) => (original, Some(e)),
            });
        }
        self.preview = names;
        self.settle();
    }
    /// Cherche les noms en double ou déjà pris. Un nom qui va se libérer dans
    /// le même lot est accepté : deux fichiers peuvent échanger leurs noms.
    fn settle(&mut self) {
        let leaving: BTreeSet<&PathBuf> = self
            .paths
            .iter()
            .zip(&self.preview)
            .zip(&self.enabled)
            .filter(|((p, (new, issue)), on)| **on && issue.is_none() && name(p) != *new)
            .map(|((p, _), _)| p)
            .collect();
        let taken =
            |dest: &Path| dest.symlink_metadata().is_ok() && !leaving.contains(&dest.to_path_buf());
        let mut used = BTreeMap::<PathBuf, usize>::new();
        // Les noms gardés tels quels passent avant les autres.
        let mut order: Vec<usize> = (0..self.paths.len()).collect();
        order.sort_by_key(|&i| name(&self.paths[i]) != self.preview[i].0);
        for i in order {
            let p = &self.paths[i];
            if !self.enabled[i] || self.preview[i].1.is_some() {
                continue;
            }
            let value = self.preview[i].0.clone();
            if p.file_name().and_then(|s| s.to_str()).is_none()
                || !valid_name(&value)
                || value.len() > 255
            {
                self.preview[i].1 = Some("Nom invalide".into());
                continue;
            }
            let mut dest = p.with_file_name(&value);
            let same = value == name(p);
            let busy = |d: &PathBuf| used.contains_key(d) || !same && taken(d);
            if busy(&dest) && self.resolve && !same {
                let mut n = 2;
                while busy(&dest) && n < 100_000 {
                    let file = Path::new(&value);
                    let stem = file.file_stem().unwrap_or_default().to_string_lossy();
                    let ext = file
                        .extension()
                        .map(|e| format!(".{}", e.to_string_lossy()))
                        .unwrap_or_default();
                    dest = p.with_file_name(format!("{stem} ({n}){ext}"));
                    n += 1;
                }
                self.preview[i].0 = name(&dest);
            }
            if !same && taken(&dest) {
                self.preview[i].1 = Some("Déjà utilisé".into());
            }
            if let Some(first) = used.insert(dest, i) {
                self.preview[first].1 = Some("En double".into());
                self.preview[i].1 = Some("En double".into());
            }
        }
    }
    fn steps_ui(&mut self, ui: &mut Ui) -> bool {
        let mut changed = false;
        ui.horizontal(|ui| {
            ui.menu_button(t("+ Règle"), |ui| {
                for (label, step) in Step::kinds() {
                    if ui.button(t(label)).clicked() {
                        self.steps.push(step);
                        changed = true;
                        ui.close();
                    }
                }
            });
            if self.steps.is_empty() {
                ui.weak(t(
                    "Les règles s’appliquent l’une après l’autre, après le modèle.",
                ));
            }
            changed |= ui
                .checkbox(&mut self.resolve, t("Numéroter les doublons"))
                .on_hover_text(t("Ajoute « (2) » quand le nom est déjà pris"))
                .changed();
            if ui
                .checkbox(&mut self.deep, t("Fichiers des sous-dossiers"))
                .changed()
            {
                self.gather();
                changed = true;
            }
        });
        let mut gone = None;
        let mut swap = None;
        let count = self.steps.len();
        ScrollArea::vertical()
            .id_salt("steps")
            .max_height(110.)
            .show(ui, |ui| {
                for (i, step) in self.steps.iter_mut().enumerate() {
                    ui.push_id(i, |ui| {
                        ui.horizontal(|ui| {
                            if ui.small_button("×").on_hover_text(t("Retirer")).clicked() {
                                gone = Some(i);
                            }
                            if ui.add_enabled(i > 0, Button::new("↑").small()).clicked() {
                                swap = Some(i - 1);
                            }
                            if ui
                                .add_enabled(i + 1 < count, Button::new("↓").small())
                                .clicked()
                            {
                                swap = Some(i);
                            }
                            ui.label(step.label());
                            changed |= step.ui(ui);
                        });
                    });
                }
            });
        if let Some(i) = gone {
            self.steps.remove(i);
        }
        if let Some(i) = swap {
            self.steps.swap(i, i + 1);
        }
        changed | gone.is_some() | swap.is_some()
    }
    pub fn ui(&mut self, ui: &mut Ui) -> (bool, Option<jobs::Job>) {
        ui.set_width((ui.ctx().content_rect().width() - 70.).clamp(420., 720.));
        ui.heading(t("Renommer en série"));
        ui.separator();
        let mut changed = self.first;
        ui.horizontal(|ui| {
            ui.label(t("Modèle"));
            let field = ui.add(TextEdit::singleline(&mut self.template).desired_width(330.));
            if self.first {
                widgets::focus_text(&field, &self.template);
                self.first = false;
            }
            changed |= field.changed();
            ui.menu_button(t("+ Variable"), |ui| {
                for (label, code) in VARIABLES {
                    if ui.button(t(label)).on_hover_text(code).clicked() {
                        self.template.push_str(code);
                        changed = true;
                        ui.close();
                    }
                }
            });
            changed |= ui
                .checkbox(&mut self.extension, t("Garder l’extension"))
                .changed();
        });
        ui.horizontal(|ui| {
            ui.label(t("Chercher"));
            changed |= ui
                .add(TextEdit::singleline(&mut self.find).desired_width(175.))
                .changed();
            ui.label(t("Remplacer par"));
            changed |= ui
                .add(TextEdit::singleline(&mut self.replacement).desired_width(175.))
                .changed();
            changed |= ui
                .checkbox(&mut self.regex, t("Expression régulière"))
                .changed();
        });
        ui.horizontal(|ui| {
            for (i, text) in ["Casse d’origine", "minuscules", "MAJUSCULES"]
                .into_iter()
                .enumerate()
            {
                changed |= ui.selectable_value(&mut self.case, i, t(text)).changed();
            }
            ui.separator();
            ui.label(t("Début"));
            changed |= ui.add(DragValue::new(&mut self.start)).changed();
            ui.label(t("Pas"));
            changed |= ui
                .add(DragValue::new(&mut self.step).range(1..=9999))
                .changed();
            ui.label(t("Chiffres"));
            changed |= ui
                .add(DragValue::new(&mut self.pad).range(1..=10))
                .changed();
        });
        changed |= self.steps_ui(ui);
        self.load(ui.ctx());
        if changed || self.stale {
            self.build();
        }
        ui.separator();
        ui.horizontal(|ui| {
            ui.strong(t("Nom actuel"));
            ui.add_space(215.);
            ui.strong(t("Nouveau nom"));
            ui.weak(t("cliquer pour corriger"));
            if self.reading.is_some() {
                ui.spinner();
                ui.weak(t("Lecture des fichiers…"));
            }
        });
        let mut recalc = false;
        ScrollArea::vertical()
            .max_height((ui.ctx().content_rect().height() - 400.).clamp(64., 330.))
            .show_rows(ui, 22., self.paths.len(), |ui, range| {
                for i in range {
                    ui.horizontal(|ui| recalc |= self.row(ui, i));
                }
            });
        if recalc {
            self.build();
        }
        ui.separator();
        self.finish(ui)
    }
    fn row(&mut self, ui: &mut Ui, i: usize) -> bool {
        let mut recalc = ui.checkbox(&mut self.enabled[i], "").changed();
        ui.add_sized(
            [275., 21.],
            Label::new(name(&self.paths[i]))
                .truncate()
                .halign(Align::LEFT),
        )
        .on_hover_text(self.paths[i].display().to_string());
        ui.label("→");
        let (value, issue) = &mut self.preview[i];
        if self.editing == Some(i) {
            let field = ui.add(TextEdit::singleline(value).desired_width(240.));
            if field.changed() {
                self.manual.insert(self.paths[i].clone(), value.clone());
            }
            if field.lost_focus() {
                self.editing = None;
                recalc = true;
            } else if !field.has_focus() {
                field.request_focus();
            }
            return recalc;
        }
        let touched = self.manual.contains_key(&self.paths[i]);
        let color = if !self.enabled[i] {
            ui.visuals().weak_text_color()
        } else if issue.is_some() {
            widgets::RED
        } else if touched {
            widgets::GOLD
        } else {
            widgets::GREEN
        };
        let label = Label::new(RichText::new(value.as_str()).color(color))
            .truncate()
            .halign(Align::LEFT)
            .sense(Sense::click());
        if ui
            .add_sized([246., 21.], label)
            .on_hover_text(value.as_str())
            .clicked()
        {
            self.editing = Some(i);
        }
        if touched
            && ui
                .small_button("↺")
                .on_hover_text(t("Reprendre le nom calculé"))
                .clicked()
        {
            self.manual.remove(&self.paths[i]);
            recalc = true;
        }
        if let Some(error) = issue {
            ui.colored_label(widgets::RED, error.as_str());
        }
        recalc
    }
    fn pairs(&self) -> Vec<(PathBuf, PathBuf)> {
        self.paths
            .iter()
            .zip(&self.preview)
            .zip(&self.enabled)
            .filter(|((p, (s, _)), on)| **on && name(p) != *s)
            .map(|((p, (s, _)), _)| (p.clone(), p.with_file_name(s)))
            .collect()
    }
    fn finish(&mut self, ui: &mut Ui) -> (bool, Option<jobs::Job>) {
        let valid = self
            .preview
            .iter()
            .zip(&self.enabled)
            .all(|((_, err), on)| !on || err.is_none());
        let pairs = self.pairs();
        let mut result = (false, None);
        ui.horizontal(|ui| {
            if ui
                .add_enabled(
                    valid && !pairs.is_empty() && self.reading.is_none(),
                    Button::new(format!("Renommer {} élément(s)", pairs.len())),
                )
                .clicked()
            {
                result = (true, Some(jobs::Job::Rename(pairs)));
            }
            if ui.button(t("Annuler")).clicked() {
                result.0 = true;
            }
            ui.label(t("Exemple  Photo-{n}   →   Photo-001.jpg"));
        });
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn names(b: &mut Batch) -> Vec<String> {
        b.build();
        b.preview.iter().map(|p| p.0.clone()).collect()
    }
    #[test]
    fn preview_numbers_checks_names_and_conflicts() {
        let dir = tempfile::tempdir().unwrap();
        let mut batch = Batch::new(vec![
            dir.path().join("photo.jpg"),
            dir.path().join("photo2.jpg"),
        ]);
        batch.template = "Mer-{n}".into();
        batch.build();
        assert_eq!(batch.preview[1].0, "Mer-002.jpg");
        batch.template = "fixe".into();
        batch.build();
        assert!(batch.preview.iter().all(|i| i.1.is_some()));
        batch.resolve = true;
        assert_eq!(names(&mut batch), ["fixe.jpg", "fixe (2).jpg"]);
        assert!(batch.preview.iter().all(|i| i.1.is_none()));
        batch.template = "../{nom}".into();
        batch.build();
        assert!(batch.preview[0].1.is_some());
        batch.template = "{nom}".into();
        batch.find = "photo(.*)".into();
        batch.replacement = "plage$1".into();
        batch.regex = true;
        batch.build();
        assert_eq!(batch.preview[1].0, "plage2.jpg");
    }
    #[test]
    fn steps_follow_each_other() {
        let mut b = Batch::new(vec!["/x/Été  à l'ÎLE.TXT".into()]);
        b.steps = vec![Step::Accents, Step::Spaces, Step::Words];
        assert_eq!(names(&mut b), ["Ete A L'ile.TXT"]);
        b.steps = vec![
            Step::Sentence,
            Step::Remove {
                at: 0,
                count: 3,
                end: true,
            },
            Step::Insert {
                text: "é!".into(),
                at: 1,
                end: false,
            },
        ];
        assert_eq!(names(&mut b), ["Éé!té  à l'.TXT"]);
        b.steps = vec![Step::Script(
            r#"dossier + "-" + minuscules(ext) + n"#.into(),
        )];
        assert_eq!(names(&mut b), ["x-txt1.TXT"]);
        b.steps = vec![Step::Script("nom +".into())];
        b.build();
        assert!(b.preview[0].1.is_some());
        // Un modèle enregistré par une version antérieure.
        let old: Batch = serde_json::from_str(r#"{"template":"a{n}","pad":2}"#).unwrap();
        assert!(old.extension && old.steps.is_empty());
    }
    #[test]
    fn variables_read_dates_and_media() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.jpg");
        std::fs::write(&file, "x").unwrap();
        let mut b = Batch::new(vec![file.clone()]);
        b.template = "{prise:%Y}-{largeur}-{piste}{inconnu}".into();
        assert!(b.needs_media());
        b.build();
        assert_eq!(b.preview[0].1.as_deref(), Some("Date inconnue"));
        let info = Info {
            taken: "2024:07:14 18:30:05".into(),
            size: Some((640, 480)),
            track: "3/12".into(),
            ..Default::default()
        };
        b.infos.insert(file, Arc::new(info));
        assert_eq!(names(&mut b), ["2024-640-03{inconnu}.jpg"]);
        b.template = "{date:%Q}".into();
        b.build();
        assert!(b.preview[0].1.is_some());
    }
    #[test]
    fn names_are_swapped_and_restored() {
        let dir = tempfile::tempdir().unwrap();
        let [a, b, c] = ["a", "b", "c"].map(|n| dir.path().join(n));
        for (p, v) in [(&a, "A"), (&b, "B"), (&c, "C")] {
            std::fs::write(p, v).unwrap();
        }
        let mut batch = Batch::new(vec![a.clone(), b.clone()]);
        batch.manual = [(a.clone(), "b".into()), (b.clone(), "a".into())].into();
        batch.build();
        assert!(batch.preview.iter().all(|p| p.1.is_none()));
        let read = || [&a, &b, &c].map(|p| std::fs::read_to_string(p).unwrap_or_default());
        let p = jobs::Progress::default();
        let report = jobs::Job::Rename(batch.pairs()).run(&p).unwrap();
        assert_eq!(read(), ["B", "A", "C"]);
        let p = jobs::Progress::default();
        jobs::Job::Undo(report.undo).run(&p).unwrap();
        assert_eq!(read(), ["A", "B", "C"]);
        // Un nom occupé hors du lot arrête tout, sans rien changer.
        let bad = vec![(a.clone(), b.clone()), (b.clone(), c.clone())];
        let p = jobs::Progress::default();
        assert!(jobs::Job::Rename(bad).run(&p).is_err());
        assert_eq!(read(), ["A", "B", "C"]);
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 3);
    }
}
