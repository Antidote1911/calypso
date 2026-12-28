//! GVFS provides authenticated mounts. Only its local FUSE path enters the file panes.
use super::*;
use lang::t;
use serde::{Deserialize, Serialize};
use std::io::{self, Read, Write};
use std::process::{Command, Stdio};
use std::sync::Mutex;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Proto {
    #[default]
    Sftp,
    Ftp,
    Ftps,
    Smb,
    Dav,
    Davs,
}
/// Nom montré, préfixe d'adresse, chiffré ou non.
const PROTOS: [(Proto, &str, &str, bool); 6] = [
    (Proto::Sftp, "SFTP", "sftp", true),
    (Proto::Ftps, "FTPS", "ftps", true),
    (Proto::Ftp, "FTP", "ftp", false),
    (Proto::Smb, "Windows (SMB)", "smb", true),
    (Proto::Davs, "WebDAV (HTTPS)", "davs", true),
    (Proto::Dav, "WebDAV (HTTP)", "dav", false),
];
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Site {
    /// Réglage 0.3, repris par `proto`.
    #[serde(skip_serializing)]
    ftp: bool,
    proto: Proto,
    host: String,
    port: u16,
    user: String,
    folder: String,
    /// Dossier du carnet.
    group: String,
    /// Clé SSH à charger dans l'agent.
    key: String,
    /// Mot de passe gardé dans le trousseau du bureau.
    keep: bool,
}
fn escape(part: &str) -> String {
    let mut result = String::new();
    for byte in part.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            result.push(byte as char)
        } else {
            result.push_str(&format!("%{byte:02X}"))
        }
    }
    result
}
impl Site {
    fn proto(&self) -> Proto {
        if self.ftp { Proto::Ftp } else { self.proto }
    }
    fn face(&self) -> &'static (Proto, &'static str, &'static str, bool) {
        let p = self.proto();
        PROTOS.iter().find(|x| x.0 == p).unwrap()
    }
    fn anonymous(&self) -> bool {
        self.user.is_empty() && self.proto() != Proto::Sftp
    }
    fn uri(&self) -> io::Result<String> {
        let host = self.host.trim();
        if host.is_empty()
            || !host
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b".-_".contains(&c))
            || self.user.contains([':', '\n', '\r'])
            || (self.proto() == Proto::Sftp && self.user.trim().is_empty())
        {
            return Err(io::Error::other(
                "Indiquez un hôte DNS ou IPv4 et un utilisateur pour SFTP.",
            ));
        }
        let scheme = self.face().2;
        let user = if self.user.is_empty() {
            String::new()
        } else {
            format!("{}@", escape(&self.user))
        };
        let port = if self.port == 0 {
            String::new()
        } else {
            format!(":{}", self.port)
        };
        let path = self
            .folder
            .trim_start_matches('/')
            .split('/')
            .map(escape)
            .collect::<Vec<_>>()
            .join("/");
        Ok(format!("{scheme}://{user}{host}{port}/{path}"))
    }
}
pub fn root() -> Option<PathBuf> {
    dirs::runtime_dir().map(|p| p.join("gvfs"))
}
pub fn is_gvfs(path: &Path) -> bool {
    root().is_some_and(|r| path.starts_with(r))
}
pub fn is_remote(path: &Path) -> bool {
    is_gvfs(path) || linux::remote(path)
}

/// Une lecture NFS peut rester dans le noyau après l'abandon de l'onglet.
/// Garder son numéro jusqu'au retour du fil pour borner les essais simultanés.
#[derive(Default)]
pub struct Reads(BTreeMap<u64, (PathBuf, Instant)>);

impl Reads {
    pub fn start(&mut self, tab: &mut Tab) -> bool {
        if self.0.values().filter(|(p, _)| *p == tab.path).count() >= 2 {
            tab.read_failed(t("Deux lectures de ce dossier sont déjà en attente.").into());
            return false;
        }
        self.0
            .insert(tab.generation, (tab.path.clone(), Instant::now()));
        true
    }

    pub fn progress(&mut self, id: u64) {
        if let Some((_, last)) = self.0.get_mut(&id) {
            *last = Instant::now();
        }
    }

    pub fn finish(&mut self, id: u64) {
        self.0.remove(&id);
    }

    pub fn expire(&self, tab: &mut Tab, now: Instant) {
        if tab.busy
            && let Some((_, last)) = self.0.get(&tab.generation)
            && now.duration_since(*last) >= Duration::from_secs(5)
        {
            tab.cancel = search::Cancel::default();
            tab.read_failed(t("Le partage ne répond pas. Ctrl+R pour réessayer.").into());
        }
    }
}

fn gio(args: &[&str]) -> io::Result<String> {
    talk(args, &Answers::default())
}
#[derive(Default)]
struct Answers<'a> {
    user: &'a str,
    secret: &'a str,
    /// Accepter la clé d'un hôte encore inconnu.
    trust: bool,
}
/// Lance GIO et répond à ses questions, une par une.
fn talk(args: &[&str], answers: &Answers) -> io::Result<String> {
    if answers.secret.contains(['\n', '\r', '\0']) {
        return Err(io::Error::other("Mot de passe invalide"));
    }
    let mut child = Command::new("timeout")
        .args(["60", "gio"])
        .args(args)
        .env("LC_ALL", "C")
        .stdin(Stdio::piped())
        .stderr(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let mut input = child.stdin.take();
    let mut errors = child.stderr.take().unwrap();
    let reader = std::thread::spawn(move || {
        let mut text = String::new();
        let _ = errors.read_to_string(&mut text);
        text
    });
    let mut out = child.stdout.take().unwrap();
    let mut seen = vec![];
    let mut start = 0;
    let mut byte = [0];
    let mut asked = 0;
    let mut unknown = false;
    while out.read(&mut byte)? == 1 {
        seen.push(byte[0]);
        if byte[0] == b'\n' {
            start = seen.len();
            continue;
        }
        let line = String::from_utf8_lossy(&seen[start..]);
        let Some(question) = line.strip_suffix(": ") else {
            continue;
        };
        let reply = if question.starts_with("Password") {
            // Un mot de passe refusé serait redemandé sans fin.
            asked += 1;
            (asked == 1 && !answers.secret.is_empty()).then_some(answers.secret)
        } else if question.starts_with("User") {
            Some(answers.user)
        } else if question.starts_with("Domain") {
            Some("")
        } else if question.starts_with("Choice") {
            unknown = !answers.trust;
            answers.trust.then_some("1")
        } else {
            continue;
        };
        start = seen.len();
        match (reply, &mut input) {
            (Some(text), Some(i)) => {
                let _ = writeln!(i, "{text}");
            }
            // Fermer l'entrée met fin à la demande.
            _ => input = None,
        }
    }
    drop(input);
    let status = child.wait()?;
    let errors = reader.join().unwrap_or_default();
    let out = String::from_utf8_lossy(&seen).into_owned();
    if status.success() {
        return Ok(out);
    }
    let reason = errors.trim();
    if reason.contains("already mounted") {
        return Ok(String::new());
    }
    Err(io::Error::other(if unknown {
        let about: String = out.chars().take(500).collect();
        format!("{UNKNOWN}\n{}", about.trim())
    } else if asked > 0 && answers.secret.is_empty() {
        "Ce serveur demande un mot de passe.".into()
    } else if asked > 1 {
        "Mot de passe refusé.".into()
    } else if reason.is_empty() {
        "Connexion interrompue ou délai dépassé. Vérifiez GIO, GVFS et FUSE.".into()
    } else {
        reason.chars().take(400).collect::<String>()
    }))
}
const UNKNOWN: &str =
    "La clé de ce serveur est inconnue. Comparez son empreinte avant de l’accepter.";

// ---- Journal, trousseau et reprise ---------------------------------------------

static LOG: Mutex<Vec<String>> = Mutex::new(vec![]);
/// Montages faits par Calypso, pour les refaire après une coupure.
static LINKS: Mutex<BTreeMap<PathBuf, (Site, Option<Instant>)>> = Mutex::new(BTreeMap::new());
fn note(text: &str) {
    let mut log = LOG.lock().unwrap();
    let now = chrono::Local::now().format("%H:%M:%S");
    log.push(format!("{now}  {text}"));
    let extra = log.len().saturating_sub(300);
    log.drain(..extra);
}
fn secret_tool(verb: &str, uri: &str) -> Command {
    let mut c = Command::new("secret-tool");
    c.arg(verb);
    if verb == "store" {
        c.args(["--label", &format!("Calypso · {uri}")]);
    }
    c.args(["service", "calypso", "uri", uri]);
    c
}
/// Mot de passe rangé par le bureau, jamais dans les réglages de Calypso.
fn recall(uri: &str) -> String {
    let out = secret_tool("lookup", uri).stdin(Stdio::null()).output();
    out.ok()
        .filter(|o| o.status.success())
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .unwrap_or_default()
}
fn store(uri: &str, secret: &str) -> io::Result<()> {
    let mut child = secret_tool("store", uri).stdin(Stdio::piped()).spawn()?;
    child.stdin.take().unwrap().write_all(secret.as_bytes())?;
    if child.wait()?.success() {
        Ok(())
    } else {
        Err(io::Error::other(
            "Le trousseau du bureau a refusé le mot de passe",
        ))
    }
}
/// Répond à ssh-add à la place d'un terminal. Voir `load_key`.
pub fn askpass() -> bool {
    let Some(secret) = std::env::var_os("CALYPSO_CLE") else {
        return false;
    };
    println!("{}", secret.to_string_lossy());
    true
}
fn load_key(key: &str, secret: &str) -> io::Result<()> {
    if std::env::var_os("SSH_AUTH_SOCK").is_none() {
        return Err(io::Error::other(
            "Aucun agent SSH ne tourne dans cette session",
        ));
    }
    let path = match key.strip_prefix("~/") {
        Some(rest) => dirs::home_dir().unwrap_or_default().join(rest),
        None => key.into(),
    };
    let out = Command::new("timeout")
        .args(["20", "ssh-add", "--"])
        .arg(&path)
        .env("SSH_ASKPASS", std::env::current_exe()?)
        .env("SSH_ASKPASS_REQUIRE", "force")
        .env("CALYPSO_CLE", secret)
        .stdin(Stdio::null())
        .output()?;
    if out.status.success() {
        note(&format!("Clé chargée · {}", path.display()));
        return Ok(());
    }
    let text = String::from_utf8_lossy(&out.stderr);
    Err(io::Error::other(format!("Clé SSH · {}", text.trim())))
}
fn mount(uri: &str, answers: &Answers, anonymous: bool) -> io::Result<PathBuf> {
    if anonymous {
        talk(&["mount", "-a", uri], answers)?;
    } else {
        talk(&["mount", uri], answers)?;
    }
    let info = gio(&["info", "-a", "standard::name", uri])?;
    info.lines()
        .find_map(|s| s.strip_prefix("local path: "))
        .map(PathBuf::from)
        .filter(|p| is_gvfs(p) && p.is_dir())
        .ok_or_else(|| {
            io::Error::other("Montage indisponible. Vérifiez gvfsd-fuse et le dossier distant.")
        })
}
/// Racine d'un montage : premier dossier sous celui de GVFS.
fn top(path: &Path) -> Option<PathBuf> {
    let root = root()?;
    let first = path.strip_prefix(&root).ok()?.components().next()?;
    Some(root.join(first))
}
fn connect(site: &Site, secret: &str, trust: bool) -> io::Result<PathBuf> {
    let uri = site.uri()?;
    note(&format!("Connexion · {uri}"));
    let kept = if secret.is_empty() && site.keep {
        recall(&uri)
    } else {
        String::new()
    };
    let secret = if secret.is_empty() { &kept } else { secret };
    let work = || {
        let mut password = secret;
        if site.proto() == Proto::Sftp && !site.key.trim().is_empty() {
            load_key(site.key.trim(), secret)?;
            // C'était la phrase de la clé, pas le mot de passe du compte.
            password = "";
        }
        let answers = Answers {
            user: &site.user,
            secret: password,
            trust,
        };
        mount(&uri, &answers, site.anonymous() && password.is_empty())
    };
    match work() {
        Ok(path) => {
            note(&format!("Connecté · {}", path.display()));
            if site.keep
                && kept.is_empty()
                && !secret.is_empty()
                && let Err(e) = store(&uri, secret)
            {
                note(&e.to_string());
            }
            if let Some(top) = top(&path) {
                LINKS.lock().unwrap().insert(top, (site.clone(), None));
            }
            Ok(path)
        }
        Err(e) => {
            note(&format!("Échec · {e}"));
            Err(e)
        }
    }
}
impl Calypso {
    /// Refait un montage perdu, une fois par demi-minute au plus.
    pub fn relink(&mut self, path: &Path) {
        let Some(top) = top(path) else { return };
        let site = {
            let mut links = LINKS.lock().unwrap();
            let Some((site, last)) = links.get_mut(&top) else {
                return;
            };
            if last.is_some_and(|t| t.elapsed() < Duration::from_secs(30)) || top.is_dir() {
                return;
            }
            *last = Some(Instant::now());
            site.clone()
        };
        self.notify("Connexion perdue · nouvel essai…");
        let path = path.to_owned();
        self.spawn(move || {
            note("Connexion perdue");
            Event::Linked(
                path,
                connect(&site, "", false)
                    .map(drop)
                    .map_err(|e| e.to_string()),
            )
        });
    }
}

/// Téléphones et appareils photo vus par GVFS : nom et adresse.
fn devices(text: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = vec![];
    let mut label = String::new();
    for line in text.lines().map(str::trim) {
        if let Some((head, name)) = line.split_once(": ")
            && (head.starts_with("Volume(") || head.starts_with("Mount("))
        {
            label = name.split(" -> ").next().unwrap_or(name).to_owned();
        }
        let uri = line
            .strip_prefix("activation_root=")
            .or_else(|| line.split_once(" -> ").map(|p| p.1));
        if let Some(uri) = uri
            && ["mtp://", "gphoto2://", "afc://"]
                .iter()
                .any(|s| uri.starts_with(s))
            && !out.iter().any(|d| d.1 == uri)
        {
            out.push((label.clone(), uri.to_owned()));
        }
    }
    out
}
#[derive(Default)]
pub struct Network {
    site: Site,
    secret: String,
    alias: String,
    device: String,
    task: Option<mpsc::Receiver<io::Result<Option<PathBuf>>>>,
    status: String,
    trust: bool,
    phones: Option<mpsc::Receiver<Vec<(String, String)>>>,
    found: Vec<(String, String)>,
    asked: bool,
}
impl Network {
    fn seek(&mut self, ctx: &Context) {
        let (tx, rx) = mpsc::channel();
        self.phones = Some(rx);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(devices(&gio(&["mount", "-li"]).unwrap_or_default()));
            ctx.request_repaint();
        });
    }
    fn run(
        &mut self,
        ctx: &Context,
        f: impl FnOnce() -> io::Result<Option<PathBuf>> + Send + 'static,
    ) {
        let (tx, rx) = mpsc::channel();
        self.task = Some(rx);
        self.status.clear();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(f());
            ctx.request_repaint();
        });
    }
    pub fn ui(&mut self, ui: &mut Ui, app: &mut Calypso) -> bool {
        ui.set_width(570.);
        ui.heading(t("Réseau et volumes"));
        if !std::mem::replace(&mut self.asked, true) {
            self.seek(ui.ctx());
        }
        if let Some(list) = self.phones.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.found = list;
            self.phones = None;
        }
        if let Some(rx) = &self.task
            && let Ok(r) = rx.try_recv()
        {
            self.task = None;
            app.mounts = linux::mounts();
            match r {
                Ok(Some(path)) => {
                    app.pending = Some((app.active, Action::Go(path)));
                    return true;
                }
                Ok(None) => {
                    self.status = "Opération terminée".into();
                    app.refresh_all();
                }
                Err(e) => self.status = e.to_string(),
            }
        }
        if self.task.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(t("Connexion à GIO…"));
            });
        }
        if !self.status.is_empty() {
            ui.label(&self.status);
            if self.status.starts_with(UNKNOWN) {
                ui.checkbox(&mut self.trust, t("L’empreinte est la bonne, l’accepter"));
            }
        }
        let mut close = false;
        ScrollArea::vertical()
            .max_height((ui.ctx().content_rect().height() - 122.).max(210.))
            .show(ui, |ui| {
                ui.add_enabled_ui(self.task.is_none(), |ui| {
                    ui.horizontal(|ui| {
                        let mut proto = self.site.proto();
                        ComboBox::from_id_salt("protocole")
                            .selected_text(self.site.face().1)
                            .show_ui(ui, |ui| {
                                for (p, label, ..) in PROTOS {
                                    ui.selectable_value(&mut proto, p, t(label));
                                }
                            });
                        self.site.proto = proto;
                        self.site.ftp = false;
                        ui.separator();
                        ui.menu_button(t("Carnet de sites"), |ui| {
                            let mut groups: BTreeMap<&str, Vec<_>> = BTreeMap::new();
                            for (label, s) in &app.settings.sites {
                                groups.entry(s.group.trim()).or_default().push((label, s));
                            }
                            if groups.is_empty() {
                                ui.weak(t("Aucun site enregistré"));
                            }
                            let mut pick = None;
                            for (group, list) in groups {
                                let show = |ui: &mut Ui| {
                                    for (label, s) in list {
                                        if ui.button(t(label)).on_hover_text(s.uri().unwrap_or_default()).clicked() {
                                            pick = Some((label.clone(), s.clone()));
                                            ui.close();
                                        }
                                    }
                                };
                                if group.is_empty() {
                                    show(ui);
                                } else {
                                    ui.menu_button(group, show);
                                }
                            }
                            if let Some((label, site)) = pick {
                                self.site = site;
                                self.alias = label;
                                self.secret.clear();
                                self.trust = false;
                            }
                        });
                    });
                    let proto = self.site.proto();
                    Grid::new("network")
                        .num_columns(2)
                        .spacing([10., 7.])
                        .show(ui, |ui| {
                            ui.label(t("Serveur"));
                            ui.horizontal(|ui| {
                                ui.add(
                                    TextEdit::singleline(&mut self.site.host)
                                        .hint_text(t("serveur.exemple.fr"))
                                        .desired_width(220.),
                                );
                                ui.label(t("Port"));
                                ui.add(DragValue::new(&mut self.site.port));
                                ui.weak(t("0 = défaut"));
                            });
                            ui.end_row();
                            ui.label(t("Utilisateur"));
                            ui.add(TextEdit::singleline(&mut self.site.user).hint_text(
                                if proto != Proto::Sftp {
                                    t("Vide pour un accès anonyme")
                                } else {
                                    t("Nom distant")
                                },
                            ));
                            ui.end_row();
                            if self.site.proto() == Proto::Sftp {
                                ui.label(t("Clé SSH"));
                                ui.add(
                                    TextEdit::singleline(&mut self.site.key)
                                        .hint_text(t("Facultatif, par exemple ~/.ssh/id_ed25519")),
                                );
                                ui.end_row();
                            }
                            ui.label(if self.site.key.trim().is_empty() {
                                t("Mot de passe")
                            } else {
                                t("Phrase de la clé")
                            });
                            ui.horizontal(|ui| {
                                ui.add(
                                    TextEdit::singleline(&mut self.secret)
                                        .password(true)
                                        .hint_text(t("Facultatif avec un agent SSH")),
                                );
                                ui.add_enabled(
                                    linux::installed("secret-tool"),
                                    egui::Checkbox::new(&mut self.site.keep, t("Garder dans le trousseau")),
                                )
                                .on_hover_text(t("Le bureau le range chiffré ; Calypso ne l’écrit pas."))
                                .on_disabled_hover_text(t("Demande secret-tool (libsecret)"));
                            });
                            ui.end_row();
                            ui.label(t("Dossier"));
                            ui.add(TextEdit::singleline(&mut self.site.folder).hint_text(
                                if proto == Proto::Smb { t("partage/dossier") } else { "/" },
                            ));
                            ui.end_row();
                            ui.label(t("Rangé dans"));
                            ui.add(TextEdit::singleline(&mut self.site.group).hint_text(t("Dossier du carnet, facultatif")));
                            ui.end_row();
                            ui.label(t("Nom du site"));
                            ui.horizontal(|ui| {
                                ui.add(TextEdit::singleline(&mut self.alias).desired_width(155.));
                                let key = self.alias.trim();
                                if ui
                                    .add_enabled(
                                        !key.is_empty() && self.site.uri().is_ok(),
                                        Button::new(t("Enregistrer")),
                                    )
                                    .clicked()
                                {
                                    app.settings.sites.insert(key.into(), self.site.clone());
                                    app.dirty = true;
                                }
                                if ui
                                    .add_enabled(
                                        app.settings.sites.contains_key(key),
                                        Button::new(t("Retirer")),
                                    )
                                    .clicked()
                                {
                                    app.settings.sites.remove(key);
                                    app.dirty = true;
                                }
                            });
                            ui.end_row();
                        });
                    if !self.site.face().3 {
                        ui.colored_label(
                            widgets::GOLD,
                            format!("{} transmet les identifiants et les données en clair.", self.site.face().1),
                        );
                    }
                    ui.horizontal(|ui| {
                        if ui.button(t("Se connecter")).clicked() {
                            let site = self.site.clone();
                            let secret = std::mem::take(&mut self.secret);
                            let trust = std::mem::take(&mut self.trust);
                            self.run(ui.ctx(), move || connect(&site, &secret, trust).map(Some));
                        }
                        ui.weak(t("Le mot de passe n’est pas enregistré dans Calypso."));
                    });
                    ui.collapsing(t("Journal de connexion"), |ui| {
                        let log = LOG.lock().unwrap().join("\n");
                        if log.is_empty() {
                            ui.weak(t("Aucune connexion depuis l’ouverture"));
                        } else {
                            if ui.button(t("Copier")).clicked() {
                                ui.ctx().copy_text(log.clone());
                            }
                            ui.monospace(log);
                        }
                    });
                    ui.separator();
                    ui.strong(t("Téléphones et appareils photo"));
                    if self.phones.is_some() {
                        ui.spinner();
                    } else if self.found.is_empty() {
                        ui.weak(t("Aucun. Déverrouillez l’appareil et autorisez le transfert de fichiers."));
                    }
                    for (label, uri) in self.found.clone() {
                        ui.horizontal(|ui| {
                            if ui.button(t("Ouvrir")).clicked() {
                                let uri = uri.clone();
                                self.run(ui.ctx(), move || {
                                    mount(&uri, &Answers::default(), false).map(Some)
                                });
                            }
                            ui.label(label);
                        });
                    }
                    ui.separator();
                    ui.strong(t("Volumes montés"));
                    for path in &app.mounts {
                        ui.horizontal(|ui| {
                            if ui.button(t("Ouvrir")).clicked() {
                                app.pending = Some((app.active, Action::Go(path.clone())));
                                close = true;
                            }
                            for (action, flag) in [("Démonter", "-u"), ("Éjecter", "-e")] {
                                if ui.button(action).clicked() {
                                    let p = path.display().to_string();
                                    self.run(ui.ctx(), move || {
                                        gio(&["mount", flag, &p]).map(|_| None)
                                    });
                                }
                            }
                            ui.label(path.display().to_string());
                        });
                    }
                    ui.horizontal(|ui| {
                        ui.add(TextEdit::singleline(&mut self.device).hint_text(t("/dev/sdb1")));
                        if ui
                            .add_enabled(self.device.starts_with("/dev/"), Button::new(t("Monter")))
                            .clicked()
                        {
                            let dev = self.device.clone();
                            self.run(ui.ctx(), move || {
                                gio(&["mount", "-d", &dev]).map(|_| None)
                            });
                        }
                        if ui.button(t("Actualiser")).clicked() {
                            app.mounts = linux::mounts();
                            self.seek(ui.ctx());
                        }
                    });
                });
            });
        close || ui.button(t("Fermer")).clicked()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pending_reads_are_bounded_until_the_worker_returns() {
        let mut reads = Reads::default();
        let mut tab = Tab::new("/mnt/partage".into());
        tab.generation = 1;
        assert!(reads.start(&mut tab));
        tab.generation = 2;
        assert!(reads.start(&mut tab));
        tab.generation = 3;
        assert!(!reads.start(&mut tab));
        assert!(!tab.busy && tab.error.is_some());
        reads.finish(1);
        assert!(reads.start(&mut tab));
    }

    #[test]
    fn no_credentials_in_uri() {
        let mut site = Site {
            host: "exemple.net".into(),
            user: "A@B".into(),
            folder: "/été/300 %".into(),
            ..Default::default()
        };
        assert_eq!(
            site.uri().unwrap(),
            "sftp://A%40B@exemple.net/%C3%A9t%C3%A9/300%20%25"
        );
        site.host = "ftp://test@x".into();
        assert!(site.uri().is_err());
    }
    #[test]
    fn old_sites_protocols_and_phones() {
        let old = r#"{"ftp":true,"host":"h","port":0,"user":"","folder":""}"#;
        let site: Site = serde_json::from_str(old).unwrap();
        assert_eq!(
            (site.proto(), site.uri().unwrap()),
            (Proto::Ftp, "ftp://h/".into())
        );
        let site = Site {
            proto: Proto::Smb,
            host: "nas".into(),
            user: "camille".into(),
            folder: "photos/été".into(),
            ..Default::default()
        };
        assert_eq!(
            site.uri().unwrap(),
            "smb://camille@nas/photos/%C3%A9t%C3%A9"
        );
        let list = "Volume(0): Pixel 8\n  Type: GProxyVolume\n  activation_root=mtp://Google_1/\n\
                    Mount(0): Pixel 8 -> mtp://Google_1/\nVolume(1): Clé\n  activation_root=file:///x\n";
        assert_eq!(
            devices(list),
            [("Pixel 8".into(), "mtp://Google_1/".into())]
        );
    }
    #[test]
    #[ignore = "Serveur de test local et session D-Bus isolée"]
    fn loopback() {
        let ftp = std::env::var_os("CALYPSO_TEST_SFTP").is_none();
        let port = std::env::var("CALYPSO_TEST_PORT")
            .expect("Utiliser make check-network")
            .parse()
            .unwrap();
        let site = Site {
            ftp,
            host: "127.0.0.1".into(),
            port,
            user: "camille".into(),
            folder: "/dossier".into(),
            ..Default::default()
        };
        let start = Instant::now();
        let p = connect(&site, "demo", false).unwrap();
        let mut first_batch = None;
        let entries = scan_progress(&p, true, |rows| {
            if rows.len() == 256 {
                first_batch = Some(start.elapsed());
            }
            Ok(())
        })
        .unwrap();
        eprintln!("Premières 256 entrées {first_batch:?}");
        eprintln!(
            "{} entrées, montage et scan {:?}",
            entries.rows.len(),
            start.elapsed()
        );
        let target = tempfile::tempdir().unwrap();
        let local = target.path().join("document.txt");
        copy_new(&p.join("document.txt"), &local, &Default::default()).unwrap();
        assert_eq!(std::fs::read(&local).unwrap(), b"exemple Calypso\n");
        if ftp {
            let upload = p.join("transmis.txt");
            copy_new(&local, &upload, &Default::default()).unwrap();
            assert_eq!(std::fs::read(&upload).unwrap(), b"exemple Calypso\n");
        }
        gio(&["mount", "-u", p.parent().unwrap().to_str().unwrap()]).unwrap();
    }
}
