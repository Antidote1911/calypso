//! Scripts, commandes à arguments et variables.
use super::*;
use lang::t;
use std::ffi::OsString;
use std::io::{self, Read};
use std::process::{Command, Stdio};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Mutex};

/// Arguments acceptés par chaque commande, avec leur sens.
pub const ARGS: [(&str, &[(&str, &str)]); 17] = [
    ("copy", &TRANSFER),
    ("move", &TRANSFER),
    ("link", &[("VERS", "dossier")]),
    ("link-relative", &[("VERS", "dossier")]),
    ("link-hard", &[("VERS", "dossier")]),
    ("rename", &[("NOM", "nouveau nom")]),
    ("new-folder", &[("NOM", "nom, a/b ou jour{01..31}")]),
    ("new-file", &[("NOM", "nom")]),
    ("trash", &[("CONFIRMER", "oui ou non")]),
    ("go", &[("CHEMIN", "dossier")]),
    ("open-tab", &[("CHEMIN", "dossier")]),
    ("filter", &[("MOTIF", "*.jpg")]),
    (
        "select-pattern",
        &[
            ("MOTIF", "*.(mp3|m4a)"),
            ("MODE", "remplacer, ajouter ou retirer"),
            ("REGEX", "oui ou non"),
            ("CASSE", "oui ou non"),
            ("DOSSIERS", "oui ou non"),
        ],
    ),
    (
        "sort",
        &[
            ("PAR", "nom d’une colonne"),
            ("ORDRE", "croissant ou décroissant"),
        ],
    ),
    (
        "group",
        &[("PAR", "type, date, étiquette, dossier ou aucun")],
    ),
    (
        "find",
        &[
            ("MOTIF", "*.jpg"),
            ("TEXTE", "contenu"),
            ("SOUS_DOSSIERS", "oui ou non"),
        ],
    ),
    (
        "duplicates",
        &[("MOTIF", "*.jpg"), ("SOUS_DOSSIERS", "oui ou non")],
    ),
];
const TRANSFER: [(&str, &str); 4] = [
    ("VERS", "dossier"),
    ("NOM", "masque, *-copie.*"),
    (
        "SI_CONFLIT",
        "demander, recent, existant, ignorer, deux ou remplacer",
    ),
    ("CONFIRMER", "oui ou non"),
];
pub fn arguments(id: &str) -> &'static [(&'static str, &'static str)] {
    ARGS.iter().find(|a| a.0 == id).map_or(&[], |a| a.1)
}

type Pairs = Vec<(String, String)>;
#[derive(Clone, Debug, PartialEq)]
pub enum Call {
    /// Commande interne et ses arguments.
    Command(&'static str, Pairs),
    /// Script enregistré et ses variables.
    Script(String, Pairs),
}
/// Lit « Copier VERS=/tmp SI_CONFLIT=recent ». Le nom peut contenir des
/// espaces : les arguments commencent au premier mot de la forme CLÉ=.
pub fn call(line: &str) -> Result<Call, String> {
    let line = line.trim();
    let key = |word: &str| {
        word.split_once('=').is_some_and(|(k, _)| {
            !k.is_empty()
                && k.chars()
                    .all(|c| c.is_ascii_uppercase() || c == '_' || c.is_ascii_digit())
        })
    };
    let mut at = line.len();
    let mut start = 0;
    for word in line.split(' ') {
        if key(word) {
            at = start;
            break;
        }
        start += word.len() + 1;
    }
    let name = line[..at.min(line.len())].trim();
    let mut pairs = vec![];
    for word in shlex::split(&line[at.min(line.len())..]).ok_or("Guillemets non fermés")? {
        let (k, v) = word
            .split_once('=')
            .filter(|_| key(&word))
            .ok_or_else(|| format!("Argument mal formé · {word}"))?;
        pairs.push((k.to_owned(), v.to_owned()));
    }
    if let Some(script) = name.strip_prefix('@') {
        return Ok(Call::Script(script.to_owned(), pairs));
    }
    let command = commands::find(name).ok_or_else(|| format!("Commande inconnue · {name}"))?;
    let known = arguments(command.id);
    if let Some((k, _)) = pairs
        .iter()
        .find(|(k, _)| !known.iter().any(|(name, _)| name == k))
    {
        return Err(format!("« {} » n’accepte pas {k}", command.label));
    }
    Ok(Call::Command(command.id, pairs))
}

/// Description et icône écrites en tête d'un script.
#[derive(Default, Debug, PartialEq)]
pub struct Meta {
    pub description: String,
    pub icon: String,
}
pub fn meta(body: &str) -> Meta {
    let mut out = Meta::default();
    for line in body
        .lines()
        .take_while(|l| l.trim_start().starts_with(['#', '/']))
    {
        let line = line.trim_start_matches(['#', '/', '!', ' ']);
        if let Some((key, value)) = line.split_once(':') {
            match key.trim().to_lowercase().as_str() {
                "description" => out.description = value.trim().into(),
                "icône" | "icone" => out.icon = value.trim().into(),
                _ => {}
            }
        }
    }
    out
}

#[derive(Clone, Debug, PartialEq)]
enum Test {
    Selection,
    File,
    Folder,
    Exists(String),
    Equal(String, String),
    Contains(String, String),
    Confirm(String),
    Not(Box<Test>),
}
#[derive(Clone, Debug, PartialEq)]
enum Step {
    Do(Call),
    Filter(String),
    Go(String),
    Pane(bool),
    /// Un programme ; faux si un échec ne doit pas arrêter le script ; vrai
    /// pour un lancement par fichier.
    Run(Vec<String>, bool, bool),
    Set(String, String),
    Say(String),
    /// Continue ici si le test échoue.
    If(Test, usize),
    Jump(usize),
    Stop,
}
fn test(text: &str) -> Option<Test> {
    let text = text.trim();
    if let Some(rest) = text.strip_prefix("non ") {
        return Some(Test::Not(Box::new(test(rest)?)));
    }
    let pair = |sep: &str| {
        text.split_once(sep)
            .map(|(a, b)| (a.trim().to_owned(), b.trim().to_owned()))
    };
    Some(match text {
        "sélection" | "selection" => Test::Selection,
        "fichier" => Test::File,
        "dossier" => Test::Folder,
        _ if text.starts_with("existe ") => Test::Exists(text[7..].trim().into()),
        _ if text.starts_with("confirme ") => Test::Confirm(text[9..].trim().into()),
        _ => {
            if let Some((a, b)) = pair(" != ") {
                Test::Not(Box::new(Test::Equal(a, b)))
            } else if let Some((a, b)) = pair(" = ") {
                Test::Equal(a, b)
            } else {
                let (a, b) = pair(" contient ")?;
                Test::Contains(a, b)
            }
        }
    })
}
/// Programme prêt à suivre : les blocs deviennent des sauts.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan(Vec<Step>);
pub fn parse(body: &str) -> Result<Plan, String> {
    let mut out = vec![];
    // Ligne et place de chaque « si » ouvert, puis de son « sinon ».
    let mut open: Vec<(usize, usize, Option<usize>)> = vec![];
    for (i, line) in body.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let err = || format!("Instruction invalide à la ligne {}", i + 1);
        let at = |e: String| format!("Ligne {} · {e}", i + 1);
        let (key, args) = line
            .split_once(char::is_whitespace)
            .map(|(a, b)| (a, b.trim()))
            .unwrap_or((line, ""));
        let argv = || {
            shlex::split(args)
                .filter(|v| !v.is_empty() && !v[0].is_empty() && !v[0].starts_with('{'))
                .ok_or_else(err)
        };
        out.push(match key {
            "commande" => Step::Do(call(args).map_err(at)?),
            "filtre" => Step::Filter(args.into()),
            "aller" if !args.is_empty() => Step::Go(args.into()),
            "volet" if matches!(args, "gauche" | "droite") => Step::Pane(args == "droite"),
            "exec" => Step::Run(argv()?, true, false),
            "essayer" => Step::Run(argv()?, false, false),
            "chaque" => Step::Run(argv()?, true, true),
            "message" if !args.is_empty() => Step::Say(args.into()),
            "arrêter" | "arreter" if args.is_empty() => Step::Stop,
            "soit" => {
                let (name, value) = args.split_once(' ').unwrap_or((args, ""));
                if name.is_empty() || !name.chars().all(|c| c.is_alphanumeric() || c == '_') {
                    return Err(err());
                }
                Step::Set(name.into(), value.trim().into())
            }
            "si" => {
                open.push((i + 1, out.len(), None));
                Step::If(test(args).ok_or_else(err)?, 0)
            }
            "sinon" if args.is_empty() => {
                let top = open.last_mut().filter(|t| t.2.is_none()).ok_or_else(err)?;
                top.2 = Some(out.len());
                Step::Jump(0)
            }
            "fin" if args.is_empty() => {
                let (_, start, other) = open.pop().ok_or_else(err)?;
                let end = out.len();
                let Step::If(_, target) = &mut out[start] else {
                    unreachable!()
                };
                *target = other.map_or(end, |o| o + 1);
                if let Some(o) = other {
                    out[o] = Step::Jump(end);
                }
                continue;
            }
            _ => return Err(err()),
        });
        if out.len() > 256 {
            return Err("Maximum de 256 instructions par script".into());
        }
    }
    if let Some((line, ..)) = open.last() {
        return Err(format!("« si » sans « fin » à la ligne {line}"));
    }
    if out.is_empty() {
        return Err("Ajoutez une instruction".into());
    }
    Ok(Plan(out))
}

/// Valeurs disponibles au moment d'une instruction.
#[derive(Default)]
pub struct Scope {
    source: PathBuf,
    destination: PathBuf,
    selection: Vec<PathBuf>,
    clipboard: String,
    /// Variables, réponses aux questions, `code` et `sortie`.
    vars: BTreeMap<String, String>,
}
impl Scope {
    fn value(&self, name: &str) -> Result<Vec<OsString>, String> {
        let one = |v: OsString| Ok(vec![v]);
        let first = || {
            self.selection
                .first()
                .ok_or_else(|| "Sélection vide".to_string())
        };
        let part = |v: Option<&std::ffi::OsStr>| v.unwrap_or_default().to_owned();
        let now = |format: &str| {
            use std::fmt::Write;
            let mut out = String::new();
            // Un format inconnu renvoie une erreur au lieu de paniquer.
            write!(out, "{}", chrono::Local::now().format(format))
                .map_err(|_| format!("Format de date inconnu · {format}"))?;
            Ok::<_, String>(out)
        };
        if let Some(v) = self.vars.get(name) {
            return one(v.into());
        }
        match name {
            "source" => one(self.source.clone().into()),
            "destination" => one(self.destination.clone().into()),
            "selection" | "sélection" => {
                first()?;
                Ok(self.selection.iter().map(Into::into).collect())
            }
            "nombre" => one(self.selection.len().to_string().into()),
            "fichier" => one(first()?.clone().into()),
            "nomcomplet" => one(part(first()?.file_name())),
            "nom" => one(part(first()?.file_stem())),
            "extension" => one(part(first()?.extension())),
            "date" => one(now("%Y-%m-%d")?.into()),
            "heure" => one(now("%H-%M-%S")?.into()),
            "presse-papiers" => one(self.clipboard.clone().into()),
            "code" | "sortie" => one(OsString::new()),
            _ => match name.split_once(':') {
                Some(("date", format)) => one(now(format)?.into()),
                _ => Err(format!("Variable inconnue · {{{name}}}")),
            },
        }
    }
    /// Remplace les variables d'un argument. Un argument réduit à
    /// `{selection}` donne un argument par fichier.
    fn args(&self, text: &str) -> Result<Vec<OsString>, String> {
        if let Some(name) = text.strip_prefix('{').and_then(|t| t.strip_suffix('}'))
            && !name.contains(['{', '}'])
        {
            return self.value(name);
        }
        let mut out = OsString::new();
        let mut rest = text;
        while let Some(a) = rest.find('{') {
            out.push(&rest[..a]);
            // Une accolade seule, ou `{}`, reste telle quelle.
            let Some(b) = rest[a..].find('}').filter(|b| *b > 1) else {
                out.push(&rest[a..]);
                return Ok(vec![out]);
            };
            let name = &rest[a + 1..a + b];
            if name.contains("..") {
                // Série de dossiers, `jour{01..31}`.
                out.push(&rest[a..=a + b]);
            } else {
                for (i, v) in self.value(name)?.into_iter().enumerate() {
                    if i > 0 {
                        out.push(" ");
                    }
                    out.push(v);
                }
            }
            rest = &rest[a + b + 1..];
        }
        out.push(rest);
        Ok(vec![out])
    }
    fn text(&self, text: &str) -> Result<String, String> {
        Ok(self
            .args(text)?
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join(" "))
    }
}
/// Questions posées par une instruction : `{saisie:Titre|défaut}`,
/// `{dossier:Titre}`.
fn questions(text: &str) -> Vec<String> {
    let mut out = vec![];
    for part in text.split('{').skip(1) {
        if let Some((name, _)) = part.split_once('}')
            && (name.starts_with("saisie:") || name.starts_with("dossier:"))
        {
            out.push(name.to_owned());
        }
    }
    out
}

#[derive(Default)]
struct Outcome {
    code: Option<i32>,
    text: String,
}
pub struct Program {
    /// Lancements successifs.
    runs: Vec<Vec<OsString>>,
    src: PathBuf,
    dst: PathBuf,
    /// Un échec arrête le script.
    strict: bool,
    outcome: Arc<Mutex<Outcome>>,
}
const OUTPUT: u64 = 256 * 1024;
fn drain(pipe: Option<impl Read + Send + 'static>) -> std::thread::JoinHandle<String> {
    std::thread::spawn(move || {
        let mut data = vec![];
        if let Some(mut pipe) = pipe {
            let _ = (&mut pipe).take(OUTPUT).read_to_end(&mut data);
            // Continuer à lire, sinon le programme se bloquerait.
            let _ = io::copy(&mut pipe, &mut io::sink());
        }
        String::from_utf8_lossy(&data).trim_end().to_owned()
    })
}
impl Program {
    pub fn run(self, p: &jobs::Progress) -> io::Result<String> {
        let mut log = String::new();
        p.count.store(self.runs.len(), Relaxed);
        for args in &self.runs {
            p.start(Path::new(&args[0]))?;
            let mut child = Command::new(&args[0])
                .args(&args[1..])
                .current_dir(&self.src)
                .env("CALYPSO_SOURCE", &self.src)
                .env("CALYPSO_DESTINATION", &self.dst)
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .map_err(|e| io::Error::other(format!("{} · {e}", args[0].display())))?;
            let out = drain(child.stdout.take());
            let err = drain(child.stderr.take());
            let status = loop {
                if p.stop.load(Relaxed) {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(io::Error::other("Script arrêté"));
                }
                if let Some(status) = child.try_wait()? {
                    break status;
                }
                std::thread::sleep(Duration::from_millis(30));
            };
            // Un petit-fils resté en arrière-plan peut garder la sortie ouverte.
            let deadline = Instant::now() + Duration::from_millis(500);
            while !(out.is_finished() && err.is_finished()) && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(10));
            }
            let read = |t: std::thread::JoinHandle<String>| {
                if t.is_finished() {
                    t.join().unwrap_or_default()
                } else {
                    String::new()
                }
            };
            let (out, err) = (read(out), read(err));
            for text in [&out, &err] {
                if !text.is_empty() {
                    log.push('\n');
                    log.push_str(text);
                }
            }
            *self.outcome.lock().unwrap() = Outcome {
                code: status.code(),
                text: out,
            };
            if !status.success() {
                let message = format!("{} · {status}", args[0].display());
                if self.strict {
                    return Err(io::Error::other(format!("{message}{log}")));
                }
                log = format!("\n{message}{log}");
            }
            p.done.fetch_add(1, Relaxed);
        }
        // Le journal n'est pas un terminal.
        if let Some((i, _)) = log.char_indices().nth(4000) {
            log.truncate(i);
            log.push('…');
        }
        Ok(log)
    }
}

/// Script en cours.
pub struct Run {
    plan: Plan,
    at: usize,
    vars: BTreeMap<String, String>,
    outcome: Option<Arc<Mutex<Outcome>>>,
}
pub struct Ask {
    key: String,
    title: String,
    value: String,
    folder: bool,
    /// Question fermée, sans saisie.
    yes: bool,
    first: bool,
}
impl Ask {
    fn new(key: &str) -> Self {
        let (kind, rest) = key.split_once(':').unwrap_or(("", key));
        let (title, value) = rest.split_once('|').unwrap_or((rest, ""));
        Self {
            key: key.into(),
            title: title.into(),
            value: value.into(),
            folder: kind == "dossier",
            yes: kind == "confirme",
            first: true,
        }
    }
    pub fn ui(&mut self, ui: &mut Ui, app: &mut Calypso) -> bool {
        ui.heading(&self.title);
        let mut enter = false;
        if !self.yes {
            let field = ui.add(TextEdit::singleline(&mut self.value).desired_width(f32::INFINITY));
            if self.first {
                widgets::focus_text(&field, &self.value);
                self.first = false;
            }
            enter = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        }
        if self.folder {
            ui.horizontal(|ui| {
                for (p, label) in [
                    (app.active, "Dossier actif"),
                    (1 - app.active, "Autre volet"),
                ] {
                    if ui.button(t(label)).clicked() {
                        self.value = app.panes[p].tab().path.display().to_string();
                    }
                }
            });
        }
        let valid = !self.folder || app.typed_path(&self.value).is_dir();
        let mut close = false;
        ui.horizontal(|ui| {
            let label = if self.yes { "Oui" } else { "Continuer" };
            if ui.add_enabled(valid, Button::new(t(label))).clicked() || enter && valid {
                let value = if self.yes {
                    "oui".into()
                } else {
                    self.value.clone()
                };
                app.answer(&self.key, value);
                close = true;
            }
            if self.yes && ui.button(t("Non")).clicked() {
                app.answer(&self.key, "non".into());
                close = true;
            }
            if ui.button(t("Arrêter le script")).clicked() {
                app.stop_script();
                close = true;
            }
        });
        close
    }
}

/// Moments où un script peut partir seul.
pub const EVENTS: [(&str, &str); 4] = [
    ("demarrage", "Au démarrage de Calypso"),
    ("dossier", "À l’ouverture d’un dossier"),
    ("transfert", "À la fin d’une copie ou d’un déplacement"),
    ("onglet", "À l’ouverture d’un onglet"),
];

impl Calypso {
    fn begin(&mut self, plan: Plan, vars: Pairs) {
        self.script = Some(Run {
            plan,
            at: 0,
            vars: vars.into_iter().collect(),
            outcome: None,
        });
        self.ctx.request_repaint();
    }
    pub fn run_script(&mut self, name: &str) {
        self.run_named(name, vec![]);
    }
    fn run_named(&mut self, name: &str, vars: Pairs) {
        if let Some(body) = self.settings.personal.scripts.get(name).cloned()
            && coded::is_coded(&body)
        {
            self.run_code(name, &body);
            return;
        }
        let plan = self
            .settings
            .personal
            .scripts
            .get(name)
            .ok_or_else(|| format!("Script inconnu · {name}"))
            .and_then(|s| parse(s));
        match plan {
            Ok(plan) => self.begin(plan, vars),
            Err(e) => self.notify(e),
        }
    }
    pub fn run_steps(&mut self, body: &str) {
        match parse(body) {
            Ok(plan) => self.begin(plan, vec![]),
            Err(e) => self.notify(e),
        }
    }
    pub fn stop_script(&mut self) {
        self.script = None;
    }
    /// Lance le script associé à un événement, si l'utilisateur l'a permis et
    /// si aucun autre ne tourne.
    pub fn event_script(&mut self, event: &str) {
        let personal = &self.settings.personal;
        if personal.events_on
            && self.script.is_none()
            && let Some(name) = personal
                .events
                .get(event)
                .filter(|n| !n.is_empty())
                .cloned()
        {
            self.run_script(&name);
        }
    }
    fn answer(&mut self, key: &str, value: String) {
        if let Some(run) = &mut self.script {
            run.vars.insert(key.into(), value);
        }
    }
    fn scope(&mut self, vars: BTreeMap<String, String>) -> Scope {
        let p = self.active;
        Scope {
            source: self.panes[p].tab().path.clone(),
            destination: self.panes[1 - p].tab().path.clone(),
            selection: selected(self.panes[p].tab()),
            clipboard: self.clipboard.text(),
            vars,
        }
    }
    pub fn tick_script(&mut self) {
        let Some(run) = &mut self.script else { return };
        if self.dialog.is_some()
            || self.pending.is_some()
            || !self.queue.running.is_empty()
            || self.panes[self.active].tab().busy
        {
            return;
        }
        if let Some(outcome) = run.outcome.take() {
            let o = outcome.lock().unwrap();
            let code = o.code.map_or("signal".into(), |c| c.to_string());
            run.vars.insert("code".into(), code);
            run.vars.insert("sortie".into(), o.text.clone());
        }
        let Some(step) = run.plan.0.get(run.at).cloned() else {
            self.script = None;
            return;
        };
        if self.panes[self.active].tab().error.is_some() {
            self.stop_script();
            self.notify("Script arrêté · dossier inaccessible");
            return;
        }
        // Les questions sans réponse passent d'abord.
        let mut asked = questions(&format!("{step:?}"));
        if let Step::If(t, _) = &step {
            let mut t = t;
            while let Test::Not(inner) = t {
                t = inner;
            }
            if let Test::Confirm(text) = t {
                asked.push(format!("confirme:{text}"));
            }
        }
        if let Some(key) = asked.iter().find(|q| !run.vars.contains_key(*q)) {
            self.dialog = Some(Dialog::Window(Box::new(operations::Window::Ask(Ask::new(
                key,
            )))));
            return;
        }
        run.at += 1;
        let vars = run.vars.clone();
        let scope = self.scope(vars);
        if let Err(e) = self.step(step, &scope) {
            self.stop_script();
            self.notify(format!("Script arrêté · {e}"));
        }
        self.ctx.request_repaint();
    }
    fn step(&mut self, step: Step, scope: &Scope) -> Result<(), String> {
        let p = self.active;
        match step {
            Step::Do(call) => return self.call(&call, scope),
            Step::Filter(mask) => {
                let mask = scope.text(&mask)?;
                let tab = self.panes[p].tab_mut();
                tab.filter = mask;
                tab.refilter();
            }
            Step::Go(path) => {
                let path = self.folder(&scope.text(&path)?);
                self.action(p, Action::Go(path));
            }
            Step::Pane(right) => self.active = usize::from(right),
            Step::Set(name, value) => {
                let value = scope.text(&value)?;
                self.answer(&name, value);
            }
            Step::Say(text) => {
                let text = scope.text(&text)?;
                self.notify(text);
            }
            Step::Stop => self.stop_script(),
            Step::Jump(at) => {
                if let Some(run) = &mut self.script {
                    run.at = at;
                }
            }
            Step::If(test, other) => {
                if !self.check(&test, scope)?
                    && let Some(run) = &mut self.script
                {
                    run.at = other;
                }
            }
            Step::Run(args, strict, each) => {
                let one = |scope: &Scope| {
                    let mut out = vec![];
                    for a in &args {
                        out.extend(scope.args(a)?);
                    }
                    Ok::<_, String>(out)
                };
                let runs = if each {
                    if scope.selection.is_empty() {
                        return Err("Sélection vide".into());
                    }
                    scope
                        .selection
                        .iter()
                        .map(|f| {
                            one(&Scope {
                                selection: vec![f.clone()],
                                source: scope.source.clone(),
                                destination: scope.destination.clone(),
                                clipboard: scope.clipboard.clone(),
                                vars: scope.vars.clone(),
                            })
                        })
                        .collect::<Result<_, _>>()?
                } else {
                    vec![one(scope)?]
                };
                let outcome = Arc::default();
                if let Some(run) = &mut self.script {
                    run.outcome = Some(Arc::clone(&outcome));
                }
                self.enqueue(Job::Program(Program {
                    runs,
                    src: scope.source.clone(),
                    dst: scope.destination.clone(),
                    strict,
                    outcome,
                }));
            }
        }
        Ok(())
    }
    fn check(&self, test: &Test, scope: &Scope) -> Result<bool, String> {
        let first = scope.selection.first();
        Ok(match test {
            Test::Selection => first.is_some(),
            Test::File => first.is_some_and(|p| p.is_file()),
            Test::Folder => first.is_some_and(|p| p.is_dir()),
            Test::Exists(path) => self.folder(&scope.text(path)?).symlink_metadata().is_ok(),
            Test::Equal(a, b) => scope.text(a)? == scope.text(b)?,
            Test::Contains(a, b) => scope.text(a)?.contains(&scope.text(b)?),
            Test::Confirm(text) => {
                scope
                    .vars
                    .get(&format!("confirme:{text}"))
                    .map(String::as_str)
                    == Some("oui")
            }
            Test::Not(inner) => !self.check(inner, scope)?,
        })
    }
    /// Chemin saisi, relatif au dossier actif.
    fn folder(&self, text: &str) -> PathBuf {
        self.typed_path(text)
    }
    fn call(&mut self, call: &Call, scope: &Scope) -> Result<(), String> {
        let p = self.active;
        let (id, pairs) = match call {
            Call::Script(name, pairs) => {
                let mut vars = vec![];
                for (k, v) in pairs {
                    vars.push((k.clone(), scope.text(v)?));
                }
                self.run_named(name, vars);
                return Ok(());
            }
            Call::Command(id, pairs) => (*id, pairs),
        };
        if pairs.is_empty() {
            let action = commands::find(id).unwrap().action.clone();
            self.action(p, action);
            return Ok(());
        }
        let mut args = BTreeMap::new();
        for (k, v) in pairs {
            args.insert(k.as_str(), scope.text(v)?);
        }
        let get = |k: &str| args.get(k).cloned();
        let on = |k: &str, default: bool| match args.get(k).map(|v| v.to_lowercase()) {
            None => Ok(default),
            Some(v) if matches!(v.as_str(), "oui" | "1") => Ok(true),
            Some(v) if matches!(v.as_str(), "non" | "0") => Ok(false),
            Some(v) => Err(format!("{k} attend oui ou non, pas {v}")),
        };
        let files = |op| Request {
            op,
            sources: scope.selection.clone(),
            dest: scope.source.clone(),
            ..Default::default()
        };
        let filled = |req: &Request| {
            if req.sources.is_empty() {
                Err("Sélection vide".to_string())
            } else {
                Ok(())
            }
        };
        match id {
            "copy" | "move" => {
                let mut req = files(if id == "copy" {
                    Operation::Copy
                } else {
                    Operation::Move
                });
                filled(&req)?;
                req.dest = match get("VERS") {
                    Some(d) => self.folder(&d),
                    None => scope.destination.clone(),
                };
                if !req.dest.is_dir() {
                    return Err(format!("Dossier absent · {}", req.dest.display()));
                }
                req.input = get("NOM").unwrap_or_default();
                req.mode = match get("SI_CONFLIT").as_deref() {
                    None | Some("demander") => Mode::Ask,
                    Some("recent" | "récent") => Mode::Newer,
                    Some("existant") => Mode::Existing,
                    Some("ignorer") => Mode::Skip,
                    Some("deux") => Mode::Both,
                    Some("remplacer") => Mode::Replace,
                    Some(v) => return Err(format!("SI_CONFLIT inconnu · {v}")),
                };
                if on("CONFIRMER", self.settings.general.confirm_transfers)? {
                    self.dialog = Some(Dialog::Confirm(req, true));
                } else {
                    self.submit_files(req);
                }
            }
            "link" | "link-relative" | "link-hard" => {
                let mut req = files(match id {
                    "link" => Operation::Symlink,
                    "link-relative" => Operation::RelativeLink,
                    _ => Operation::HardLink,
                });
                filled(&req)?;
                req.dest = self.folder(&get("VERS").unwrap_or_default());
                self.submit_files(req);
            }
            "rename" => {
                let mut req = files(Operation::Rename);
                filled(&req)?;
                req.input = get("NOM").unwrap_or_default();
                self.submit_files(req);
            }
            "new-folder" | "new-file" => {
                let mut req = files(if id == "new-file" {
                    Operation::Touch
                } else {
                    Operation::Mkdir
                });
                req.sources.clear();
                req.input = get("NOM").unwrap_or_default();
                self.submit_files(req);
            }
            "trash" => {
                let req = files(Operation::Trash);
                filled(&req)?;
                if on("CONFIRMER", true)? {
                    self.request_files(req);
                } else {
                    self.submit_files(req);
                }
            }
            "go" | "open-tab" => {
                let path = self.folder(&get("CHEMIN").unwrap_or_default());
                self.action(
                    p,
                    if id == "go" {
                        Action::Go(path)
                    } else {
                        Action::OpenTab(path)
                    },
                );
            }
            "filter" => {
                let tab = self.panes[p].tab_mut();
                tab.filter = get("MOTIF").unwrap_or_default();
                tab.refilter();
            }
            "select-pattern" => {
                let pattern = pattern::Pattern::new(
                    &get("MOTIF").unwrap_or_default(),
                    on("REGEX", false)?,
                    on("CASSE", false)?,
                )?;
                let folders = on("DOSSIERS", true)?;
                let how = get("MODE").unwrap_or_else(|| "remplacer".into());
                if !matches!(how.as_str(), "remplacer" | "ajouter" | "retirer") {
                    return Err(format!("MODE inconnu · {how}"));
                }
                let tab = self.panes[p].tab_mut();
                let before = tab.selection.paths.clone();
                tab.choose(|e| {
                    let hit = (folders || !e.dir) && pattern.matches(&e.name);
                    let had = before.contains(&e.path);
                    match how.as_str() {
                        "ajouter" => had || hit,
                        "retirer" => had && !hit,
                        _ => hit,
                    }
                });
            }
            "sort" => {
                let name = get("PAR").unwrap_or_else(|| "nom".into()).to_lowercase();
                let col = columns::ALL
                    .into_iter()
                    .chain([Column::Name])
                    .find(|c| c.label().to_lowercase() == name)
                    .ok_or_else(|| format!("Colonne inconnue · {name}"))?;
                let tab = self.panes[p].tab_mut();
                tab.sort = col;
                tab.reverse = match get("ORDRE").as_deref() {
                    None | Some("croissant") => false,
                    Some("décroissant" | "decroissant") => true,
                    Some(v) => return Err(format!("ORDRE inconnu · {v}")),
                };
                tab.sort_rows();
            }
            "group" => {
                let by = match get("PAR").unwrap_or_default().to_lowercase().as_str() {
                    "aucun" | "" => GroupBy::None,
                    "type" => GroupBy::Kind,
                    "date" => GroupBy::Date,
                    "étiquette" | "etiquette" => GroupBy::Label,
                    "dossier" => GroupBy::Folder,
                    v => {
                        GroupBy::choices()
                            .into_iter()
                            .find(|c| c.1.to_lowercase() == v)
                            .ok_or_else(|| format!("Groupe inconnu · {v}"))?
                            .0
                    }
                };
                self.action(p, Action::Group(by));
            }
            "find" | "duplicates" => {
                let query = search::Query {
                    pattern: get("MOTIF").unwrap_or_default(),
                    text: get("TEXTE").unwrap_or_default(),
                    recursive: on("SOUS_DOSSIERS", true)?,
                    ..Default::default()
                };
                self.action(
                    p,
                    Action::Results(if id == "find" {
                        Scope_::Find(query)
                    } else {
                        Scope_::Duplicates(query)
                    }),
                );
            }
            _ => return Err(format!("« {id} » n’accepte pas d’argument")),
        }
        Ok(())
    }
}
use search::Scope as Scope_;

#[cfg(test)]
mod tests {
    use super::*;
    fn scope() -> Scope {
        Scope {
            source: "/s".into(),
            destination: "/d".into(),
            selection: vec!["/s/a $b 'c'.tar".into(), "/s/x".into()],
            clipboard: "collé".into(),
            vars: BTreeMap::from([("lieu".into(), "Brest".into())]),
        }
    }
    #[test]
    fn old_scripts_still_read() {
        let plan = parse("# Images\nfiltre *.jpg\ncommande Tout sélectionner\nexec /bin/echo 'test avec espaces' {selection}").unwrap();
        assert_eq!(plan.0.len(), 3);
        assert!(parse("commande Inconnue").is_err());
        assert!(parse("exec 'faux").is_err());
        assert!(parse("si sélection\nmessage x").is_err());
        assert!(parse("sinon").is_err() && parse("fin").is_err());
    }
    #[test]
    fn calls_accept_spaces_quotes_and_ids() {
        let expect = Call::Command(
            "copy",
            vec![
                ("VERS".into(), "/a b".into()),
                ("SI_CONFLIT".into(), "recent".into()),
            ],
        );
        for name in ["Copier", "copy"] {
            assert_eq!(
                call(&format!("{name} VERS='/a b' SI_CONFLIT=recent")),
                Ok(expect.clone())
            );
        }
        assert_eq!(
            call("Tout sélectionner"),
            Ok(Call::Command("select-all", vec![]))
        );
        assert!(call("Copier AILLEURS=x").is_err());
        assert_eq!(
            call("@Mon script A=1"),
            Ok(Call::Script(
                "Mon script".into(),
                vec![("A".into(), "1".into())]
            ))
        );
        for (id, _) in ARGS {
            assert!(commands::find(id).is_some_and(|c| c.id == id), "{id}");
        }
    }
    #[test]
    fn variables_stay_in_their_argument() {
        let s = scope();
        assert_eq!(s.args("{selection}").unwrap().len(), 2);
        assert_eq!(s.args("{fichier}").unwrap(), ["/s/a $b 'c'.tar"]);
        assert_eq!(s.text("{nom}-{lieu}.png").unwrap(), "a $b 'c'-Brest.png");
        assert_eq!(s.text("{extension} {nombre} {}").unwrap(), "tar 2 {}");
        assert_eq!(s.text("jour{01..31}").unwrap(), "jour{01..31}");
        assert_eq!(s.text("{date:%Y}").unwrap().len(), 4);
        assert!(s.text("{date:%Q}").is_err() && s.text("{rien}").is_err());
        assert_eq!(questions("a {saisie:Nom|x} {source}"), ["saisie:Nom|x"]);
    }
    #[test]
    fn blocks_become_jumps() {
        let plan = parse("si {code} = 0\nmessage a\nsinon\nmessage b\nfin\nmessage c").unwrap();
        assert!(matches!(plan.0[0], Step::If(_, 3)));
        assert_eq!(plan.0[2], Step::Jump(4));
        assert_eq!(plan.0[4], Step::Say("c".into()));
        let plan = parse("si non existe /a\nmessage a\nfin").unwrap();
        assert!(matches!(plan.0[0], Step::If(Test::Not(_), 2)));
    }
    #[test]
    fn output_and_exit_code_are_kept() {
        let run = |body: &str, strict| {
            let outcome = Arc::<Mutex<Outcome>>::default();
            let program = Program {
                runs: vec![["sh", "-c", body].map(OsString::from).into()],
                src: "/".into(),
                dst: "/".into(),
                strict,
                outcome: outcome.clone(),
            };
            let result = program.run(&jobs::Progress::default());
            let o = outcome.lock().unwrap();
            (result.is_ok(), o.code, o.text.clone())
        };
        assert_eq!(run("echo oui", true), (true, Some(0), "oui".into()));
        assert_eq!(run("echo a; exit 3", false), (true, Some(3), "a".into()));
        assert!(!run("exit 3", true).0);
    }
    #[test]
    fn header_describes_the_script() {
        let m = meta("# Description : Trier\n# Icône: folder\n\nfiltre x");
        assert_eq!(
            (m.description.as_str(), m.icon.as_str()),
            ("Trier", "folder")
        );
    }
}
