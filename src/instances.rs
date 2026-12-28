//! Plusieurs fenêtres : chacune est un processus, joignable par une prise dans
//! le dossier privé de la session. Les réglages communs sont fusionnés.
use super::*;
use preferences::Workspace;
use serde_json::Value;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::{DirBuilderExt, FileTypeExt, MetadataExt};
use std::os::unix::net::{UnixListener, UnixStream};

pub const NEW: &str = "--nouvelle-fenetre";
pub const VIEW: &str = "--visionneuse";
pub const LAYOUT: &str = "--disposition";
/// Une demande ne dépasse jamais cette taille.
const MOST: u64 = 4 * 1024 * 1024;

#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub enum Call {
    /// Ouvre des dossiers en onglets et montre la fenêtre.
    Open(Vec<PathBuf>),
    /// Montre des fichiers dans leur dossier.
    Reveal(Vec<PathBuf>),
    Properties(Vec<PathBuf>),
    /// Montre ce fichier dans la visionneuse.
    Show(PathBuf),
    /// Demande la disposition de la fenêtre.
    Snapshot,
}
pub struct Server {
    path: PathBuf,
}
impl Drop for Server {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
        vault::clean();
    }
}
/// `$XDG_RUNTIME_DIR/calypso`, réservé à l'utilisateur.
pub fn folder() -> Option<PathBuf> {
    let base = PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?);
    let dir = base.join("calypso");
    let _ = std::fs::DirBuilder::new().mode(0o700).create(&dir);
    let meta = dir.symlink_metadata().ok()?;
    let own = meta.is_dir()
        && meta.uid() == rustix::process::getuid().as_raw()
        && meta.mode() & 0o077 == 0;
    own.then_some(dir)
}
/// Prises des autres fenêtres. Celles d'une fenêtre disparue sont retirées.
pub fn others(dir: &Path) -> Vec<PathBuf> {
    let own = format!("{}.sock", std::process::id());
    let mut list: Vec<_> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter(|e| e.file_name() != *own && e.file_type().is_ok_and(|t| t.is_socket()))
        .map(|e| e.path())
        .filter(|p| match UnixStream::connect(p) {
            Ok(_) => true,
            Err(e) => {
                if e.kind() == std::io::ErrorKind::ConnectionRefused {
                    let _ = std::fs::remove_file(p);
                }
                false
            }
        })
        .collect();
    list.sort();
    list
}
pub fn call(socket: &Path, call: &Call) -> std::io::Result<String> {
    let mut stream = UnixStream::connect(socket)?;
    stream.set_read_timeout(Some(Duration::from_secs(3)))?;
    stream.set_write_timeout(Some(Duration::from_secs(3)))?;
    let mut text = serde_json::to_string(call)?;
    text.push('\n');
    stream.write_all(text.as_bytes())?;
    let mut answer = String::new();
    stream.take(MOST).read_to_string(&mut answer)?;
    Ok(answer)
}
fn serve(stream: UnixStream, tx: &mpsc::Sender<Event>, ctx: &Context) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    let mut line = String::new();
    BufReader::new((&stream).take(MOST)).read_line(&mut line)?;
    if line.is_empty() {
        return Ok(());
    }
    let call: Call = serde_json::from_str(&line)?;
    let (reply, answer) = mpsc::channel();
    let _ = tx.send(Event::Remote(call, reply));
    ctx.request_repaint();
    if let Ok(text) = answer.recv_timeout(Duration::from_secs(2)) {
        (&stream).write_all(text.as_bytes())?;
    }
    Ok(())
}
impl Server {
    pub fn start(tx: mpsc::Sender<Event>, ctx: Context) -> Option<Self> {
        let path = folder()?.join(format!("{}.sock", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path).ok()?;
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let (tx, ctx) = (tx.clone(), ctx.clone());
                std::thread::spawn(move || {
                    let _ = serve(stream, &tx, &ctx);
                });
            }
        });
        Some(Self { path })
    }
}
/// Le point de montage de l’AppImage disparaît à la fermeture de Calypso.
/// Les lanceurs du bureau et les autres fenêtres doivent rouvrir l’image.
pub fn executable() -> std::io::Result<PathBuf> {
    let exe = std::env::current_exe()?;
    let dir = std::env::var_os("APPDIR").map(PathBuf::from);
    let image = std::env::var_os("APPIMAGE").map(PathBuf::from);
    Ok(launcher_path(exe, dir, image))
}

fn launcher_path(exe: PathBuf, dir: Option<PathBuf>, image: Option<PathBuf>) -> PathBuf {
    // Une autre AppImage peut avoir transmis ses variables à Calypso.
    if let (Some(dir), Some(image)) = (dir, image)
        && exe == dir.join("usr/bin/calypso")
        && image.is_absolute()
        && image.is_file()
    {
        return image;
    }
    exe
}

/// Lance une autre fenêtre, sans attendre sa fin.
pub fn spawn(args: &[&std::ffi::OsStr]) -> std::io::Result<u32> {
    let mut child = std::process::Command::new(executable()?)
        .args(args)
        .stdin(std::process::Stdio::null())
        .spawn()?;
    let id = child.id();
    std::thread::spawn(move || child.wait());
    Ok(id)
}

/// Reprend de `ours` ce qui a changé depuis `base`, et garde le reste de
/// `theirs`, écrit entre-temps par une autre fenêtre.
pub fn merge(base: &Value, ours: &Value, theirs: &Value) -> Value {
    if ours == base {
        return theirs.clone();
    }
    let (Value::Object(b), Value::Object(o), Value::Object(t)) = (base, ours, theirs) else {
        return ours.clone();
    };
    let keys: BTreeSet<_> = b.keys().chain(o.keys()).chain(t.keys()).collect();
    let mut out = serde_json::Map::new();
    for key in keys {
        let missing = Value::Null;
        let get = |m: &serde_json::Map<String, Value>| m.get(key).cloned();
        let new = match (get(b), get(o), get(t)) {
            // Retiré ici, sauf si l'autre fenêtre vient de le modifier.
            (Some(old), None, Some(now)) => (old != now).then_some(now),
            (None, None, now) => now,
            (_, None, None) => None,
            (old, Some(new), now) => {
                if old.as_ref() == Some(&new) && now.is_none() {
                    None
                } else {
                    let old = old.unwrap_or(missing);
                    Some(merge(&old, &new, &now.unwrap_or(Value::Null)))
                }
            }
        };
        if let Some(value) = new {
            out.insert(key.clone(), value);
        }
    }
    Value::Object(out)
}

impl Calypso {
    pub fn remote(&mut self, call: Call, reply: &mpsc::Sender<String>) {
        let p = self.active;
        let mut answer = "ok".to_owned();
        match call {
            Call::Snapshot => {
                answer = serde_json::to_string(&self.window_now()).unwrap_or_default();
            }
            Call::Open(paths) => {
                for path in paths.into_iter().filter(|p| p.is_absolute()) {
                    let (folder, file) = if linux::remote_root(&path) || path.is_dir() {
                        (path, None)
                    } else {
                        let Some(parent) = path.parent() else {
                            continue;
                        };
                        (parent.to_owned(), Some(path))
                    };
                    self.open_or_show(p, folder);
                    self.panes[p].tab_mut().reveal_path = file;
                }
                self.present();
            }
            Call::Show(path) => {
                if let Some(parent) = path.parent() {
                    let pane = &mut self.panes[p];
                    if pane.tab().path != parent {
                        pane.tab_mut().visit(parent.to_owned());
                    }
                    pane.tab_mut().reveal_path = Some(path);
                    self.read_tab(p, true);
                }
            }
            Call::Reveal(paths) => {
                if let Some(path) = paths.into_iter().next()
                    && let Some(parent) = path.parent()
                {
                    self.open_or_show(p, parent.to_owned());
                    self.panes[p].tab_mut().reveal_path = Some(path);
                    self.read_tab(p, true);
                }
                self.present();
            }
            Call::Properties(paths) => {
                if !paths.is_empty() {
                    self.dialog = Some(Dialog::Properties(Box::new(properties::Properties::new(
                        paths,
                        self.ctx.clone(),
                    ))));
                }
                self.present();
            }
        }
        let _ = reply.send(answer);
    }
    /// Reprend l'onglet qui montre déjà ce dossier.
    fn open_or_show(&mut self, p: usize, folder: PathBuf) {
        let known = self.panes[p]
            .tabs
            .iter()
            .position(|t| t.path == folder && t.scope == search::Scope::Folder);
        match known {
            Some(i) => self.switch_tab(p, i),
            None => self.action(p, Action::OpenTab(folder)),
        }
    }
    fn present(&self) {
        self.ctx
            .send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        self.ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        // Wayland refuse souvent de donner le focus : au moins un signal.
        self.ctx
            .send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(
                egui::UserAttentionType::Informational,
            ));
    }
    pub fn new_window(&mut self, path: &Path) {
        if let Err(e) = spawn(&[NEW.as_ref(), path.as_os_str()]) {
            self.notify(format!("Nouvelle fenêtre · {e}"));
        }
    }
    /// Disposition de cette fenêtre, taille comprise.
    pub fn window_now(&self) -> Workspace {
        let size = self.ctx.input(|i| i.viewport().inner_rect);
        Workspace {
            window: size.map(|r| [r.width() as u16, r.height() as u16]),
            ..self.snapshot()
        }
    }
    /// Ajoute les autres fenêtres ouvertes à une disposition.
    pub fn all_windows(&self) -> Workspace {
        let windows = folder()
            .map(|d| others(&d))
            .unwrap_or_default()
            .iter()
            .filter_map(|s| call(s, &Call::Snapshot).ok())
            .filter_map(|t| serde_json::from_str(&t).ok())
            .collect();
        Workspace {
            windows,
            ..self.window_now()
        }
    }
    /// Rouvre les autres fenêtres d'une disposition. Le bureau les place.
    pub fn open_windows(&mut self, windows: &[Workspace]) {
        for w in windows {
            if let Err(e) = send_layout(w) {
                self.notify(format!("Nouvelle fenêtre · {e}"));
                return;
            }
        }
    }
}
fn send_layout(w: &Workspace) -> std::io::Result<()> {
    let dir = folder().ok_or_else(|| std::io::Error::other("Dossier de session absent"))?;
    let mut file = tempfile::Builder::new()
        .prefix("disposition-")
        .tempfile_in(dir)?;
    serde_json::to_writer(&mut file, w)?;
    file.flush()?;
    // La nouvelle fenêtre efface ce fichier après lecture.
    let (_, path) = file.keep().map_err(|e| e.error)?;
    spawn(&[NEW.as_ref(), LAYOUT.as_ref(), path.as_os_str()]).map(drop)
}
/// Disposition transmise par une autre fenêtre.
pub fn take_layout(path: &Path) -> Option<Workspace> {
    if path.parent() != folder().as_deref() {
        return None;
    }
    let text = std::fs::read_to_string(path).ok()?;
    let _ = std::fs::remove_file(path);
    serde_json::from_str(&text).ok()
}

/// Arguments du lancement.
#[derive(Default, Debug)]
pub struct Launch {
    pub new: bool,
    pub viewer: bool,
    pub layout: Option<PathBuf>,
    pub paths: Vec<PathBuf>,
}
impl Launch {
    pub fn read(args: impl Iterator<Item = std::ffi::OsString>) -> Self {
        let mut out = Self::default();
        let mut args = args;
        while let Some(a) = args.next() {
            if a == NEW {
                out.new = true;
            } else if a == VIEW {
                out.new = true;
                out.viewer = true;
            } else if a == LAYOUT {
                out.layout = args.next().map(PathBuf::from);
            } else {
                let path = a
                    .to_str()
                    .filter(|s| s.starts_with("file://"))
                    .and_then(linux::from_uri)
                    .unwrap_or_else(|| PathBuf::from(&a));
                out.paths.push(std::path::absolute(&path).unwrap_or(path));
            }
        }
        out
    }
}
/// Confie le lancement à la fenêtre déjà ouverte, si le réglage le demande.
pub fn hand_over(launch: &Launch) -> bool {
    if launch.new || launch.layout.is_some() {
        return false;
    }
    let single = preferences::path()
        .and_then(|p| Preferences::peek(&p))
        .is_some_and(|p| p.general.single);
    let Some(dir) = folder().filter(|_| single) else {
        return false;
    };
    let paths = launch.paths.clone();
    others(&dir)
        .first()
        .is_some_and(|s| call(s, &Call::Open(paths)).is_ok_and(|a| a == "ok"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_a_bundled_executable_relaunches_its_appimage() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("mount");
        let image = tmp.path().join("Calypso test.AppImage");
        std::fs::write(&image, []).unwrap();
        let resolve = |exe| launcher_path(exe, Some(dir.clone()), Some(image.clone()));
        let bundled = dir.join("usr/bin/calypso");
        let native = PathBuf::from("/usr/bin/calypso");
        assert_eq!(resolve(bundled.clone()), image);
        assert_eq!(resolve(native.clone()), native);
        std::fs::remove_file(&image).unwrap();
        assert_eq!(resolve(bundled.clone()), bundled);
    }
    #[test]
    fn settings_of_two_windows_are_merged() {
        let base = json!({"a":1,"m":{"x":1,"y":2},"l":[1],"old":1});
        let ours = json!({"a":2,"m":{"x":1,"y":3},"l":[1]});
        let theirs = json!({"a":1,"m":{"x":9,"y":2,"z":4},"l":[1,2],"old":1});
        assert_eq!(
            merge(&base, &ours, &theirs),
            json!({"a":2,"m":{"x":9,"y":3,"z":4},"l":[1,2]})
        );
        assert_eq!(merge(&base, &base, &theirs), theirs);
        assert_eq!(merge(&base, &ours, &base), ours);
        // Supprimé par l'autre fenêtre, inchangé ici.
        let gone = json!({"a":1,"m":{"x":1,"y":2},"l":[1]});
        assert!(
            merge(
                &base,
                &json!({"a":5,"m":{"x":1,"y":2},"l":[1],"old":1}),
                &gone
            )
            .get("old")
            .is_none()
        );
    }
    #[test]
    fn arguments_and_calls_are_read() {
        let l = Launch::read(
            ["--nouvelle-fenetre", "/a", "file:///b%20c"]
                .map(Into::into)
                .into_iter(),
        );
        assert!(l.new && l.paths == [PathBuf::from("/a"), "/b c".into()]);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("1.sock");
        let listener = UnixListener::bind(&path).unwrap();
        let (tx, rx) = mpsc::channel();
        let ctx = Context::default();
        let thread = std::thread::spawn(move || serve(listener.accept().unwrap().0, &tx, &ctx));
        let ask = std::thread::spawn({
            let path = path.clone();
            move || call(&path, &Call::Open(vec!["/x".into()])).unwrap()
        });
        let Event::Remote(Call::Open(paths), reply) = rx.recv().unwrap() else {
            panic!()
        };
        assert_eq!(paths, [PathBuf::from("/x")]);
        reply.send("ok".into()).unwrap();
        assert_eq!(ask.join().unwrap(), "ok");
        thread.join().unwrap().unwrap();
        // Plus personne derrière la prise : elle est retirée.
        // Un programme lancé par un autre test peut la garder un instant.
        let gone = (0..50).any(|_| {
            std::thread::sleep(Duration::from_millis(20));
            others(dir.path()).is_empty()
        });
        assert!(gone && !path.exists());
    }
}
