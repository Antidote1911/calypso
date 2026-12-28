//! Sous-menu « Ouvrir » : application par défaut, visionneuse, autres
//! applications du même type. La recherche se fait hors de l'interface.
use super::*;
use lang::t;
use std::collections::HashMap;
use std::ffi::OsString;
use std::io::Read;
use std::process::Command;
use std::sync::{Arc, LazyLock, Mutex};

/// Les scripts shell nommés sont des documents, même avec le droit d'exécution.
fn shell_script(file: &Path) -> bool {
    file.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("sh"))
}

fn executable(file: &Path, folder: &Path) -> Option<Command> {
    // Ne jamais exécuter une copie extraite d’une archive.
    if !file.is_absolute()
        || !file.is_file()
        || rustix::fs::access(file, rustix::fs::Access::EXEC_OK).is_err()
    {
        return None;
    }
    let dir = file.parent().unwrap_or(folder);
    if file.extension().is_some_and(|ext| ext == "desktop") {
        let mut cmd = Command::new("gio");
        cmd.arg("launch").arg(file).current_dir(dir);
        return Some(cmd);
    }
    // Certains volumes donnent le droit d’exécution à tous les documents.
    let mut header = [0; 4];
    std::fs::File::open(file)
        .ok()?
        .read_exact(&mut header)
        .ok()?;
    if header == *b"\x7fELF" || header.starts_with(b"#!") {
        let mut cmd = Command::new(file);
        cmd.current_dir(dir);
        return Some(cmd);
    }
    None
}

pub fn run(file: &Path, folder: &Path) -> std::io::Result<Command> {
    executable(file, folder)
        .ok_or_else(|| std::io::Error::other("Fichier non exécutable ou interpréteur manquant"))
}

/// Double-clic ou Entrée, après les règles par type et la visionneuse.
pub fn command(file: &Path, folder: &Path) -> Command {
    if !shell_script(file)
        && let Some(cmd) = executable(file, folder)
    {
        return cmd;
    }
    by_default(file, folder)
}

/// Fichier `.desktop` d'un identifiant, même masqué des menus.
fn entry(id: &str) -> Option<PathBuf> {
    launchers::data_dirs()
        .iter()
        .map(|dir| dir.join("applications").join(id))
        .find(|path| path.is_file())
}
/// Application par défaut, avec le même type que les propriétés du fichier.
/// Sur un bureau qu'il ne connaît pas, `xdg-open` devine le type d'après le seul
/// contenu : un carnet `.nb` y devient un simple texte. Il reste en secours.
/// À appeler hors du fil de l'interface.
pub fn by_default(file: &Path, folder: &Path) -> Command {
    let file = vault::fetch(file).unwrap_or_else(|_| file.to_owned());
    let app = operations::default_app(&operations::mime_of(&file)).and_then(|id| entry(&id));
    let mut cmd = match app {
        Some(app) => {
            let mut cmd = Command::new("gio");
            cmd.arg("launch").arg(app);
            cmd
        }
        None => Command::new("xdg-open"),
    };
    cmd.arg(file).current_dir(vault::outside(folder));
    cmd
}

/// Applications proposées directement ; les autres sont dans la fenêtre.
const SHOWN: usize = 12;
/// Au-delà, le menu relit les associations tout en montrant les anciennes.
const FRESH: Duration = Duration::from_secs(10);

#[derive(Clone, Debug, PartialEq)]
pub struct App {
    pub name: String,
    pub path: PathBuf,
    pub icon: String,
}
/// Applications d'un type. La première est celle par défaut si `default`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Choices {
    pub apps: Vec<App>,
    pub default: bool,
}
#[derive(Default)]
struct Known {
    choices: Option<Arc<Choices>>,
    asked: Option<Instant>,
}
static KNOWN: LazyLock<Mutex<HashMap<String, Known>>> = LazyLock::new(Default::default);

/// Une association vient de changer.
pub fn forget() {
    KNOWN.lock().unwrap().clear();
}
/// Type du fichier, ou son chemin quand le nom ne suffit pas.
fn kind(path: &Path, dir: bool) -> String {
    if dir {
        return "inode/directory".into();
    }
    let name = name(path);
    mime::shared()
        .of(&name, &name.to_lowercase())
        .map_or_else(|| path.to_string_lossy().into_owned(), str::to_owned)
}
/// Pas d’accès au fichier sur le fil de l’interface.
pub fn prefers_desktop(path: &Path, types: &BTreeSet<String>) -> bool {
    !types.is_empty() && types.contains(&kind(path, false))
}

/// Ne garde que ce qui ouvre tous les types choisis.
fn common(all: &[Arc<Choices>]) -> Choices {
    let Some((first, rest)) = all.split_first() else {
        return Choices::default();
    };
    let mut out = (**first).clone();
    out.default &= rest
        .iter()
        .all(|c| c.default && c.apps.first() == first.apps.first());
    out.apps
        .retain(|app| rest.iter().all(|c| c.apps.contains(app)));
    out
}
/// Applications de la sélection, ou `None` tant que la recherche est en cours.
pub fn find(ctx: &Context, picked: &[(PathBuf, bool)]) -> Option<Choices> {
    let kinds: BTreeMap<String, &Path> = picked
        .iter()
        .map(|(path, dir)| (kind(path, *dir), path.as_path()))
        .collect();
    let mut known = KNOWN.lock().unwrap();
    let mut found = vec![];
    for (kind, path) in kinds {
        let entry = known.entry(kind.clone()).or_default();
        if entry.asked.is_none_or(|t| t.elapsed() > FRESH) {
            entry.asked = Some(Instant::now());
            let (ctx, path) = (ctx.clone(), path.to_owned());
            std::thread::spawn(move || {
                let mime = if kind.contains('/') && !kind.starts_with('/') {
                    kind.clone()
                } else {
                    operations::mime_of(&path)
                };
                let (apps, default) = operations::ranked(&mime);
                let choices = Choices {
                    default: apps.first().is_some_and(|a| a.id() == default),
                    apps: apps
                        .into_iter()
                        .filter(|a| a.fits)
                        .map(|a| App {
                            name: a.name,
                            path: a.path,
                            icon: a.icon,
                        })
                        .collect(),
                };
                if let Some(entry) = KNOWN.lock().unwrap().get_mut(&kind) {
                    entry.choices = Some(Arc::new(choices));
                }
                ctx.request_repaint();
            });
        }
        found.push(entry.choices.clone());
    }
    let found: Option<Vec<_>> = found.into_iter().collect();
    found.map(|all| common(&all))
}

/// Ce que le double-clic fait déjà, pour l'indiquer dans le menu.
pub struct Usual<'a> {
    pub viewer: bool,
    pub executable: bool,
    pub key: &'a str,
}
pub fn rows(ui: &mut Ui, picked: &[(PathBuf, bool)], usual: &Usual) -> Option<Action> {
    let mut action = None;
    ui.set_min_width(230.);
    let mut put = |ui: &mut Ui, pic: menus::Pic, label: &str, right: &str, act: Action| {
        if menus::line(ui, &pic, label, |b| b.shortcut_text(right)).clicked() {
            action = Some(act);
            ui.close();
        }
    };
    let choices = find(ui.ctx(), picked);
    let one = (picked.len() == 1).then(|| &picked[0]);
    let all = |test: fn(&Path) -> bool| picked.iter().all(|(p, dir)| !dir && test(p));
    let archive = one.is_some_and(|(p, dir)| !dir && archives::suffix(p).is_some());
    if one.is_some_and(|(_, dir)| *dir) {
        let pic = menus::Pic::Drawn(widgets::Icon::Folder);
        put(ui, pic, "Dans Calypso", usual.key, Action::Open);
    }
    if archive {
        let pic = menus::Pic::command("archive-browse");
        put(ui, pic, "Parcourir l’archive", usual.key, Action::Browse);
    }
    let mut apps = choices.as_ref().map_or(&[][..], |c| &c.apps[..]);
    if choices.as_ref().is_some_and(|c| c.default)
        && let Some((app, rest)) = apps.split_first()
    {
        apps = rest;
        let pic = menus::Pic::App(app.icon.clone(), app.name.clone());
        let act = Action::OpenApp(app.path.clone());
        put(ui, pic, &app.name, "par défaut", act);
    } else {
        let pic = menus::Pic::command("open-default");
        put(ui, pic, "Application par défaut", "", Action::OpenEach);
    }
    if usual.executable && one.is_some_and(|(_, dir)| !dir) {
        let pic = menus::Pic::Drawn(widgets::Icon::Play);
        put(ui, pic, t("Exécuter"), "", Action::RunFile);
    }
    if !picked.is_empty() && all(photo::viewable) {
        let key = if usual.viewer && all(is_image) {
            usual.key
        } else {
            ""
        };
        let pic = menus::Pic::command("fullscreen");
        put(ui, pic, "Visionneuse de Calypso", key, Action::Watch);
    }
    if choices.is_none() {
        ui.separator();
        ui.weak(t("Recherche des applications…"));
    } else if !apps.is_empty() {
        ui.separator();
        for app in apps.iter().take(SHOWN) {
            let pic = menus::Pic::App(app.icon.clone(), app.name.clone());
            put(ui, pic, &app.name, "", Action::OpenApp(app.path.clone()));
        }
    }
    action
}

impl Calypso {
    /// Ouvre toute la sélection avec une application du bureau.
    pub fn open_app(&mut self, p: usize, desktop: PathBuf) {
        let tab = self.panes[p].tab();
        let mut args: Vec<OsString> = vec!["launch".into(), desktop.into()];
        args.extend(selected(tab).into_iter().map(OsString::from));
        self.program("gio", args, tab.path.clone());
    }
    /// Chaque fichier dans son application par défaut.
    pub fn open_each(&mut self, p: usize) {
        const MOST: usize = 20;
        let tab = self.panes[p].tab();
        let (files, folder) = (selected(tab), tab.path.clone());
        if files.len() > MOST {
            self.notify(format!("Pas plus de {MOST} fichiers à la fois"));
            return;
        }
        for file in files {
            let folder = folder.clone();
            self.external(move || Ok(by_default(&file, &folder)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::{PermissionsExt, symlink};

    /// Confié à une application du bureau, donc jamais exécuté.
    fn opened(cmd: &Command, file: &Path) -> bool {
        (cmd.get_program() == "gio" || cmd.get_program() == "xdg-open")
            && cmd.get_args().last() == Some(file.as_os_str())
    }

    #[test]
    fn the_chosen_application_wins_over_the_content() {
        // Isoler XDG et le faux xdg-mime des autres tests et du vrai bureau.
        if std::env::var_os("CALYPSO_TEST_OPEN").is_none() {
            let tmp = tempfile::tempdir().unwrap();
            let data = tmp.path().join("data");
            fs::create_dir_all(data.join("mime")).unwrap();
            fs::create_dir_all(data.join("applications")).unwrap();
            fs::write(data.join("mime/globs2"), "50:application/x-carnet:*.nb\n").unwrap();
            fs::write(
                data.join("applications/carnet.desktop"),
                "[Desktop Entry]\nType=Application\nName=Carnet\nExec=true %F\nNoDisplay=true\n",
            )
            .unwrap();
            // Comme `file` : tout est du texte.
            let tool = tmp.path().join("xdg-mime");
            fs::write(
                &tool,
                r#"#!/bin/sh
case "$2 $3" in
    "default application/x-carnet") echo carnet.desktop ;;
    "default text/plain") echo absent.desktop ;;
    filetype*) echo text/plain ;;
esac
"#,
            )
            .unwrap();
            fs::set_permissions(&tool, fs::Permissions::from_mode(0o755)).unwrap();
            let status = Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "opener::tests::the_chosen_application_wins_over_the_content",
                ])
                .env("CALYPSO_TEST_OPEN", tmp.path())
                .env("HOME", tmp.path())
                .env("XDG_DATA_HOME", &data)
                .env("XDG_DATA_DIRS", &data)
                .env("PATH", tmp.path())
                .status()
                .unwrap();
            assert!(status.success());
            return;
        }
        let dir = PathBuf::from(std::env::var_os("CALYPSO_TEST_OPEN").unwrap());
        let file = dir.join("essai.nb");
        fs::write(&file, "(* texte *)").unwrap();
        let cmd = command(&file, &dir);
        assert_eq!(cmd.get_program(), "gio");
        assert_eq!(
            cmd.get_args().collect::<Vec<_>>(),
            [
                "launch".as_ref(),
                dir.join("data/applications/carnet.desktop").as_os_str(),
                file.as_os_str()
            ]
        );
        // Application introuvable : le bureau décide.
        let other = dir.join("inconnu");
        fs::write(&other, "texte").unwrap();
        assert_eq!(command(&other, &dir).get_program(), "xdg-open");
    }

    #[test]
    fn opening_a_program_runs_it_in_its_own_folder() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("essai $1 ; programme");
        fs::write(&file, "#!/bin/sh\nprintf '%s' \"$#\" > resultat\n").unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
        let mut cmd = command(&file, Path::new("/"));
        assert_eq!(cmd.get_program(), file);
        assert!(cmd.status().unwrap().success());
        assert_eq!(
            fs::read_to_string(dir.path().join("resultat")).unwrap(),
            "0"
        );

        let binary = dir.path().join("Calypso.AppImage");
        symlink(std::env::current_exe().unwrap(), &binary).unwrap();
        assert_eq!(command(&binary, dir.path()).get_program(), binary);
    }

    #[test]
    fn shell_scripts_open_in_the_desktop_editor_unless_execution_is_explicit() {
        let dir = tempfile::tempdir().unwrap();
        for ext in ["sh", "SH"] {
            let file = dir.path().join(format!("script d'essai $1.{ext}"));
            fs::write(&file, "#!/bin/sh\nexit 0\n").unwrap();
            fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
            let open = command(&file, dir.path());
            assert!(opened(&open, &file));
            let exec = run(&file, Path::new("/")).unwrap();
            assert_eq!(exec.get_program(), file);
            assert_eq!(exec.get_current_dir(), Some(dir.path()));
            fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).unwrap();
            assert!(run(&file, dir.path()).is_err());
            assert!(opened(&command(&file, dir.path()), &file));
        }
    }

    #[test]
    fn execution_requires_permission_and_a_recognized_format() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("test");
        fs::write(&file, "#!/bin/sh\nexit 0\n").unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).unwrap();
        assert!(opened(&command(&file, dir.path()), &file));
        fs::write(&file, "Un document ordinaire").unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(opened(&command(&file, dir.path()), &file));
        let desktop = dir.path().join("app.desktop");
        fs::write(
            &desktop,
            "[Desktop Entry]\nType=Application\nName=Test\nExec=true\n",
        )
        .unwrap();
        fs::set_permissions(&desktop, fs::Permissions::from_mode(0o755)).unwrap();
        let cmd = command(&desktop, dir.path());
        assert_eq!(cmd.get_program(), "gio");
        assert_eq!(
            cmd.get_args().collect::<Vec<_>>(),
            ["launch".as_ref(), desktop.as_os_str()]
        );
    }

    fn choices(names: &[&str], default: bool) -> Arc<Choices> {
        let apps = names.iter().map(|n| App {
            name: n.to_string(),
            path: format!("/{n}.desktop").into(),
            icon: String::new(),
        });
        Arc::new(Choices {
            apps: apps.collect(),
            default,
        })
    }
    #[test]
    fn a_mixed_selection_only_offers_shared_applications() {
        let (a, b) = (
            choices(&["gimp", "web", "vue"], true),
            choices(&["texte", "web"], true),
        );
        let both = common(&[a.clone(), b]);
        assert_eq!(both.apps.len(), 1);
        assert_eq!(both.apps[0].name, "web");
        assert!(!both.default);
        // Même application par défaut : elle reste en tête.
        let same = common(&[a.clone(), choices(&["gimp", "vue"], true)]);
        assert!(same.default);
        assert_eq!(same.apps[0].name, "gimp");
        assert_eq!(common(std::slice::from_ref(&a)), *a);
    }
    #[test]
    fn the_type_comes_from_the_name_or_the_path() {
        assert_eq!(kind(Path::new("/x/a"), true), "inode/directory");
        assert_eq!(
            kind(Path::new("/x/sans-extension"), false),
            "/x/sans-extension"
        );
    }
}
