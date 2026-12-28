//! Scripts en Rhai : lecture de la sélection, formulaires, commandes et
//! colonnes. Chaque droit est accordé par l'utilisateur, pour un texte précis.
use super::*;
use lang::t;
use rhai::{Dynamic, Map};
use std::sync::{Arc, Mutex, RwLock};

/// Première ligne d'un script en Rhai.
pub const MARK: &str = "//!";
/// Fonctions offertes, pour l'aide et la complétion.
pub const API: [(&str, &str); 17] = [
    (
        "fichiers()",
        "sélection : nom, base, extension, chemin, taille, dossier, date",
    ),
    ("dossier()", "dossier du volet actif"),
    ("autre_dossier()", "dossier de l’autre volet"),
    (
        "commande(\"\")",
        "ajoute une ligne de script, lancée à la fin (droit Agir)",
    ),
    ("message(\"\")", "texte montré à la fin"),
    (
        "lis(\"\")",
        "début d’un fichier texte, 60 Ko au plus (droit Lire)",
    ),
    ("liste(\"\")", "contenu d’un dossier (droit Lire)"),
    ("cite(\"\")", "texte protégé pour une commande"),
    ("majuscules(\"\")", ""),
    ("minuscules(\"\")", ""),
    ("sans_accents(\"\")", ""),
    ("chiffres(n, 3)", "007"),
    (
        "remplace(texte, \"motif\", \"par\")",
        "expression régulière",
    ),
    (
        "fn champs() {\n    [#{nom: \"titre\", titre: \"Titre\", type: \"texte\"}]\n}\n",
        "formulaire : texte, nombre, case ou choix",
    ),
    (
        "fn executer(f) {\n    message(f.titre);\n}\n",
        "lancée avec les réponses",
    ),
    (
        "fn colonne(f) {\n    f.nom.len()\n}\n",
        "valeur d’une colonne pour un fichier",
    ),
    ("for f in fichiers() {\n    \n}\n", ""),
];
pub const EXAMPLE: &str = "//! Description : Ranger la sélection dans un sous-dossier
fn champs() {
    [#{nom: \"dossier\", titre: \"Nom du sous-dossier\", type: \"texte\", valeur: \"Tri\"}]
}
fn executer(f) {
    let vers = dossier() + \"/\" + f.dossier;
    commande(\"Déplacer VERS=\" + cite(vers));
    message(fichiers().len() + \" élément(s) vers \" + f.dossier);
}
";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Rights {
    pub read: bool,
    pub act: bool,
}
/// Droits accordés à un texte : le modifier les retire.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Grant {
    pub sum: String,
    pub rights: Rights,
}
pub fn sum(body: &str) -> String {
    blake3::hash(body.as_bytes()).to_hex()[..32].to_owned()
}
pub fn is_coded(body: &str) -> bool {
    body.trim_start().starts_with(MARK)
}
#[derive(Clone, Default)]
pub struct Input {
    pub files: Vec<Map>,
    pub here: String,
    pub there: String,
}
#[derive(Debug, Default, PartialEq)]
pub struct Done {
    pub steps: Vec<String>,
    pub messages: Vec<String>,
}
pub fn describe(e: &Entry) -> Map {
    let text = |v: &std::ffi::OsStr| v.to_string_lossy().into_owned();
    let mut m = Map::new();
    let stem = e.path.file_stem().map(text).unwrap_or_default();
    let base = if e.dir { e.name.clone() } else { stem };
    m.insert("nom".into(), e.name.clone().into());
    m.insert("base".into(), base.into());
    m.insert("extension".into(), sieve::extension(e).into());
    m.insert(
        "chemin".into(),
        e.path.to_string_lossy().into_owned().into(),
    );
    m.insert("taille".into(), (e.bytes as i64).into());
    m.insert("dossier".into(), e.dir.into());
    let date = e.modified.map(|t| {
        chrono::DateTime::<chrono::Local>::from(t)
            .format("%Y-%m-%d %H:%M:%S")
            .to_string()
    });
    m.insert("date".into(), date.unwrap_or_default().into());
    m
}
pub struct Code {
    engine: rhai::Engine,
    ast: rhai::AST,
    done: Arc<Mutex<Done>>,
}
type Res<T> = Result<T, Box<rhai::EvalAltResult>>;
impl Code {
    pub fn new(body: &str, rights: Rights, input: Input) -> Result<Self, String> {
        let mut e = engine::engine();
        e.set_max_operations(5_000_000);
        let done: Arc<Mutex<Done>> = Arc::default();
        let input = Arc::new(input);
        let i = input.clone();
        e.register_fn("fichiers", move || -> rhai::Array {
            i.files.iter().cloned().map(Dynamic::from).collect()
        });
        let i = input.clone();
        e.register_fn("dossier", move || i.here.clone());
        e.register_fn("autre_dossier", move || input.there.clone());
        let d = done.clone();
        e.register_fn("message", move |v: Dynamic| {
            let mut d = d.lock().unwrap();
            if d.messages.len() < 200 {
                d.messages.push(v.to_string());
            }
        });
        e.register_fn("cite", |s: &str| -> Res<String> {
            // Une ligne reste une ligne, et {…} n'est pas une variable.
            if s.contains(['\n', '\r', '\0', '{', '}']) {
                return Err("Ce nom ne peut pas être cité dans une commande".into());
            }
            Ok(shlex::try_quote(s).map_err(|e| e.to_string())?.into_owned())
        });
        let d = done.clone();
        e.register_fn("commande", move |line: &str| -> Res<()> {
            if !rights.act {
                return Err("Ce script n’a pas le droit d’agir".into());
            }
            let mut d = d.lock().unwrap();
            if line.contains('\n') || d.steps.len() >= 1000 {
                return Err("Une seule ligne par commande, 1000 au plus".into());
            }
            d.steps.push(line.trim().to_owned());
            Ok(())
        });
        e.register_fn("lis", move |path: &str| -> Res<String> {
            use std::io::Read;
            if !rights.read {
                return Err("Ce script n’a pas le droit de lire".into());
            }
            if !Path::new(path).is_file() {
                return Err(format!("Pas un fichier ordinaire · {path}").into());
            }
            let mut out = vec![];
            std::fs::File::open(path)
                .and_then(|f| f.take(60 * 1024).read_to_end(&mut out))
                .map_err(|e| e.to_string())?;
            Ok(String::from_utf8_lossy(&out).into_owned())
        });
        e.register_fn("liste", move |path: &str| -> Res<rhai::Array> {
            if !rights.read {
                return Err("Ce script n’a pas le droit de lire".into());
            }
            let list = files::scan(Path::new(path), true).map_err(|e| e.to_string())?;
            let rows = list.rows.iter().take(5000);
            Ok(rows.map(|e| Dynamic::from(describe(e))).collect())
        });
        let ast = e.compile(body).map_err(|e| e.to_string())?;
        Ok(Self {
            engine: e,
            ast,
            done,
        })
    }
    pub fn has(&self, name: &str) -> bool {
        self.ast.iter_functions().any(|f| f.name == name)
    }
    fn call(&self, name: &str, args: impl rhai::FuncArgs) -> Result<Dynamic, String> {
        let options = rhai::CallFnOptions::new().eval_ast(false);
        self.engine
            .call_fn_with_options(options, &mut rhai::Scope::new(), &self.ast, name, args)
            .map_err(|e| e.to_string())
    }
    pub fn fields(&self) -> Result<Vec<Field>, String> {
        if !self.has("champs") {
            return Ok(vec![]);
        }
        let list = self.call("champs", ())?;
        let list = list
            .into_array()
            .map_err(|_| "champs() doit rendre une liste")?;
        list.into_iter()
            .take(40)
            .map(|d| {
                let m = d.try_cast::<Map>().ok_or("Un champ est décrit par #{…}")?;
                let get = |k: &str| m.get(k).map(ToString::to_string).unwrap_or_default();
                let key = get("nom");
                if key.is_empty() {
                    return Err("Un champ n’a pas de nom".into());
                }
                let title = get("titre");
                let choices = m.get("choix").and_then(|c| c.clone().into_array().ok());
                let choices: Vec<_> = choices
                    .into_iter()
                    .flatten()
                    .map(|c| c.to_string())
                    .collect();
                let value = get("valeur");
                Ok(Field {
                    title: if title.is_empty() { key.clone() } else { title },
                    key,
                    value: match get("type").as_str() {
                        "nombre" => Answer::Number(value.parse().unwrap_or(0)),
                        "case" => Answer::Check(value == "true"),
                        "choix" => {
                            let at = choices.iter().position(|c| *c == value).unwrap_or(0);
                            Answer::Choice(at, choices)
                        }
                        _ => Answer::Text(value),
                    },
                })
            })
            .collect()
    }
    pub fn run(self, answers: Map) -> Result<Done, String> {
        if self.has("executer") {
            self.call("executer", (answers,)).map(drop)?;
        } else {
            let run = self.engine.run_ast(&self.ast);
            run.map_err(|e| e.to_string())?;
        }
        Ok(std::mem::take(&mut *self.done.lock().unwrap()))
    }
}
#[derive(Clone, Debug, PartialEq)]
pub enum Answer {
    Text(String),
    Number(i64),
    Check(bool),
    Choice(usize, Vec<String>),
}
#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    key: String,
    title: String,
    value: Answer,
}
pub struct Form {
    name: String,
    body: String,
    rights: Rights,
    fields: Vec<Field>,
}
impl Form {
    pub fn ui(&mut self, ui: &mut Ui, app: &mut Calypso) -> bool {
        ui.heading(&self.name);
        Grid::new("formulaire")
            .num_columns(2)
            .spacing([12., 7.])
            .show(ui, |ui| {
                for f in &mut self.fields {
                    ui.label(&f.title);
                    match &mut f.value {
                        Answer::Text(t) => {
                            ui.add_sized([300., 20.], TextEdit::singleline(t));
                        }
                        Answer::Number(n) => {
                            ui.add(DragValue::new(n));
                        }
                        Answer::Check(on) => {
                            ui.checkbox(on, "");
                        }
                        Answer::Choice(at, list) => {
                            ComboBox::from_id_salt(&f.key)
                                .selected_text(list.get(*at).map_or("", |s| s))
                                .show_ui(ui, |ui| {
                                    for (i, l) in list.iter().enumerate() {
                                        ui.selectable_value(at, i, l);
                                    }
                                });
                        }
                    }
                    ui.end_row();
                }
            });
        let mut close = false;
        ui.horizontal(|ui| {
            if ui.button(t("Continuer")).clicked() {
                let mut answers = Map::new();
                for f in &self.fields {
                    let value: Dynamic = match &f.value {
                        Answer::Text(t) => t.clone().into(),
                        Answer::Number(n) => (*n).into(),
                        Answer::Check(on) => (*on).into(),
                        Answer::Choice(at, list) => {
                            list.get(*at).cloned().unwrap_or_default().into()
                        }
                    };
                    answers.insert(f.key.as_str().into(), value);
                }
                app.finish_code(&self.name, &self.body, self.rights, answers);
                close = true;
            }
            close |= ui.button(t("Annuler")).clicked();
        });
        close
    }
}
impl Calypso {
    pub fn rights(&self, name: &str, body: &str) -> Rights {
        let grant = self.settings.personal.grants.get(name);
        grant
            .filter(|g| g.sum == sum(body))
            .map(|g| g.rights)
            .unwrap_or_default()
    }
    fn code_input(&self) -> Input {
        let tab = self.panes[self.active].tab();
        let text = |p: &Path| p.to_string_lossy().into_owned();
        let rows = tab.list.rows.iter();
        Input {
            files: rows
                .filter(|e| tab.selection.paths.contains(&e.path))
                .take(10_000)
                .map(describe)
                .collect(),
            here: text(&tab.path),
            there: text(&self.panes[1 - self.active].tab().path),
        }
    }
    pub fn run_code(&mut self, name: &str, body: &str) {
        let rights = self.rights(name, body);
        let fields = Code::new(body, rights, self.code_input()).and_then(|c| c.fields());
        match fields {
            Ok(f) if f.is_empty() => self.finish_code(name, body, rights, Map::new()),
            Ok(fields) => {
                let form = Form {
                    name: name.into(),
                    body: body.into(),
                    rights,
                    fields,
                };
                self.dialog = Some(Dialog::Window(Box::new(operations::Window::Form(form))));
            }
            Err(e) => self.notify(format!("{name} · {e}")),
        }
    }
    fn finish_code(&mut self, name: &str, body: &str, rights: Rights, answers: Map) {
        let done = Code::new(body, rights, self.code_input()).and_then(|c| c.run(answers));
        match done {
            Err(e) => self.notify(format!("{name} · {e}")),
            Ok(done) => {
                if !done.messages.is_empty() {
                    self.notify(done.messages.join("  ·  "));
                }
                if !done.steps.is_empty() {
                    self.pending = Some((self.active, Action::RunSteps(done.steps.join("\n"))));
                }
            }
        }
    }
}

// ---- Colonnes ----------------------------------------------------------------

struct Own {
    title: &'static str,
    body: String,
    rights: Rights,
}
static OWN: RwLock<[Option<Own>; 3]> = RwLock::new([None, None, None]);
/// Installe les scripts qui remplissent les trois colonnes libres.
pub fn set_columns(personal: &custom::Personal) {
    let list = std::array::from_fn(|i| {
        let name = &personal.columns[i];
        let body = personal.scripts.get(name)?;
        let grant = personal.grants.get(name).filter(|g| g.sum == sum(body));
        Some(Own {
            // Peu de noms, choisis à la main : ils peuvent rester en mémoire.
            title: name.clone().leak(),
            body: body.clone(),
            rights: grant
                .map(|g| Rights {
                    act: false,
                    ..g.rights
                })
                .unwrap_or_default(),
        })
    });
    *OWN.write().unwrap() = list;
}
pub fn column_title(i: usize) -> &'static str {
    let own = OWN.read().unwrap();
    own[i]
        .as_ref()
        .map_or(["Script 1", "Script 2", "Script 3"][i], |o| o.title)
}
pub fn column_value(i: usize, path: &Path) -> String {
    let own = OWN.read().unwrap();
    let Some(o) = &own[i] else {
        return String::new();
    };
    let value = Code::new(&o.body, o.rights, Input::default())
        .and_then(|c| c.call("colonne", (describe(&Entry::read(path.into())),)));
    match value {
        Ok(v) if v.is_unit() => String::new(),
        Ok(v) => v.to_string().chars().take(200).collect(),
        Err(_) => "erreur".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn run(body: &str, rights: Rights) -> Result<Done, String> {
        let input = Input {
            files: vec![describe(&Entry::read("/x/Été.txt".into()))],
            here: "/x".into(),
            there: "/y z".into(),
        };
        Code::new(body, rights, input)?.run(Map::new())
    }
    #[test]
    fn code_acts_only_with_its_rights() {
        let body = r#"//! essai
            for f in fichiers() { commande("Renommer NOM=" + cite(minuscules(f.base) + " 2")); }
            message(autre_dossier());"#;
        assert!(run(body, Rights::default()).unwrap_err().contains("droit"));
        let act = Rights {
            act: true,
            read: false,
        };
        let done = run(body, act).unwrap();
        assert_eq!(done.steps, ["Renommer NOM='été 2'"]);
        assert_eq!(done.messages, ["/y z"]);
        assert!(run(r#"lis("/etc/hostname")"#, act).is_err());
        assert!(
            run(
                r#"liste("/")"#,
                Rights {
                    act: false,
                    read: true
                }
            )
            .is_ok()
        );
        assert!(run("loop {}", act).is_err());
        assert!(run("commande(\"a\\nb\")", act).is_err());
        assert!(run(r#"cite("{selection}")"#, act).is_err());
    }
    #[test]
    fn forms_and_columns() {
        let code = Code::new(
            EXAMPLE,
            Rights {
                act: true,
                read: false,
            },
            Input::default(),
        )
        .unwrap();
        let fields = code.fields().unwrap();
        assert_eq!(fields[0].value, Answer::Text("Tri".into()));
        let mut answers = Map::new();
        answers.insert("dossier".into(), "a b".into());
        assert_eq!(code.run(answers).unwrap().steps, ["Déplacer VERS='/a b'"]);
        let mut p = custom::Personal::default();
        p.scripts.insert(
            "Longueur".into(),
            "//!\nfn colonne(f) { f.nom.len() }".into(),
        );
        p.columns[1] = "Longueur".into();
        set_columns(&p);
        assert_eq!(column_title(1), "Longueur");
        assert_eq!(column_value(1, Path::new("/x/abcd")), "4");
        set_columns(&Default::default());
        assert_eq!(column_value(1, Path::new("/x/abcd")), "");
    }
}
