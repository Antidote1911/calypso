//! Veille facultative : icône de notification, « montrer dans le dossier » des
//! autres applications et raccourci global. Sans fenêtre.
use crate::instances::{self, Call};
use crate::linux;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;
use zbus::blocking::{Connection, Proxy, connection::Builder};
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value};

pub const ARG: &str = "--veille";
pub const NAME: &str = "io.github.calypso.Veille";
const PATH: &str = "/io/github/calypso/Veille";
const MANAGER: &str = "org.freedesktop.FileManager1";
type Dict = std::collections::HashMap<String, OwnedValue>;

/// Transmet à une fenêtre ouverte, ou en lance une.
fn deliver(call: Call) {
    let window = || {
        let dir = instances::folder()?;
        instances::others(&dir).into_iter().next()
    };
    if window().is_some_and(|w| instances::call(&w, &call).is_ok()) {
        return;
    }
    let done = match &call {
        Call::Open(paths) | Call::Reveal(paths) => {
            let args: Vec<_> = paths.iter().take(2).map(|p| p.as_os_str()).collect();
            instances::spawn(&args)
        }
        _ => instances::spawn(&[]),
    };
    if let (Ok(_), Call::Properties(_)) = (done, &call) {
        // La nouvelle fenêtre met un instant à répondre.
        for _ in 0..50 {
            std::thread::sleep(Duration::from_millis(100));
            if window().is_some_and(|w| instances::call(&w, &call).is_ok()) {
                break;
            }
        }
    }
}
fn paths(uris: &[String]) -> Vec<PathBuf> {
    uris.iter()
        .take(100)
        .filter_map(|u| linux::from_uri(u))
        .filter(|p| p.is_absolute())
        .collect()
}
struct Manager;
#[zbus::interface(name = "org.freedesktop.FileManager1")]
impl Manager {
    fn show_folders(&self, uris: Vec<String>, _startup_id: String) {
        let list = paths(&uris);
        std::thread::spawn(move || deliver(Call::Open(list)));
    }
    fn show_items(&self, uris: Vec<String>, _startup_id: String) {
        let list = paths(&uris);
        std::thread::spawn(move || deliver(Call::Reveal(list)));
    }
    fn show_item_properties(&self, uris: Vec<String>, _startup_id: String) {
        let list = paths(&uris);
        std::thread::spawn(move || deliver(Call::Properties(list)));
    }
}
struct Own(mpsc::Sender<()>);
#[zbus::interface(name = "io.github.calypso.Veille")]
impl Own {
    fn quit(&self) {
        let _ = self.0.send(());
    }
}
struct Tray(mpsc::Sender<()>);
impl ksni::Tray for Tray {
    fn id(&self) -> String {
        "calypso".into()
    }
    fn title(&self) -> String {
        "Calypso".into()
    }
    fn icon_name(&self) -> String {
        "calypso".into()
    }
    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        // Pour les bureaux où l'icône n'est pas installée.
        let icon = crate::app_icon();
        let data = icon
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|p| [p[3], p[0], p[1], p[2]])
            .collect();
        vec![ksni::Icon {
            width: icon.width as i32,
            height: icon.height as i32,
            data,
        }]
    }
    fn activate(&mut self, _x: i32, _y: i32) {
        std::thread::spawn(|| deliver(Call::Open(vec![])));
    }
    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        use ksni::menu::StandardItem;
        let go = |label: &str, path: Option<PathBuf>| {
            StandardItem {
                label: label.into(),
                enabled: path.is_some(),
                activate: Box::new(move |_: &mut Self| {
                    let list = path.clone().into_iter().collect();
                    std::thread::spawn(move || deliver(Call::Open(list)));
                }),
                ..Default::default()
            }
            .into()
        };
        vec![
            StandardItem {
                label: "Nouvelle fenêtre".into(),
                activate: Box::new(|_: &mut Self| {
                    let _ = instances::spawn(&[instances::NEW.as_ref()]);
                }),
                ..Default::default()
            }
            .into(),
            go("Dossier personnel", dirs::home_dir()),
            go("Téléchargements", dirs::download_dir()),
            ksni::MenuItem::Separator,
            StandardItem {
                label: "Quitter la veille".into(),
                activate: Box::new(|t: &mut Self| {
                    let _ = t.0.send(());
                }),
                ..Default::default()
            }
            .into(),
        ]
    }
}

/// Réponse d'une demande au portail.
fn ask(
    bus: &Connection,
    portal: &Proxy,
    method: &str,
    token: &str,
    body: &(impl serde::Serialize + zbus::zvariant::DynamicType),
) -> zbus::Result<Dict> {
    let own = bus
        .unique_name()
        .map(|n| n.trim_start_matches(':').replace('.', "_"));
    let path = format!(
        "/org/freedesktop/portal/desktop/request/{}/{token}",
        own.unwrap_or_default()
    );
    let request = Proxy::new(
        bus,
        "org.freedesktop.portal.Desktop",
        path,
        "org.freedesktop.portal.Request",
    )?;
    // S'abonner avant d'appeler, pour ne pas manquer la réponse.
    let mut signals = request.receive_signal("Response")?;
    portal.call_method(method, body)?;
    let message = signals
        .next()
        .ok_or_else(|| zbus::Error::Failure("Portail fermé".into()))?;
    let (code, results): (u32, Dict) = message.body().deserialize()?;
    if code == 0 {
        Ok(results)
    } else {
        Err(zbus::Error::Failure("Demande refusée".into()))
    }
}
fn portal(bus: &Connection) -> zbus::Result<Proxy<'_>> {
    Proxy::new(
        bus,
        "org.freedesktop.portal.Desktop",
        "/org/freedesktop/portal/desktop",
        "org.freedesktop.portal.GlobalShortcuts",
    )
}
/// Le bureau sait-il enregistrer un raccourci global ?
pub fn shortcuts_known() -> bool {
    Connection::session()
        .and_then(|bus| portal(&bus)?.get_property::<u32>("version"))
        .is_ok()
}
/// Le bureau demande lui-même quelle touche associer.
fn shortcut() -> zbus::Result<()> {
    let bus = Connection::session()?;
    let portal = portal(&bus)?;
    portal.get_property::<u32>("version")?;
    let options = |token: &'static str| {
        std::collections::HashMap::from([("handle_token", Value::from(token))])
    };
    let mut first = options("calypso1");
    first.insert("session_handle_token", Value::from("calypso"));
    let answer = ask(&bus, &portal, "CreateSession", "calypso1", &(first,))?;
    let session: String = answer
        .get("session_handle")
        .and_then(|v| v.try_clone().ok())
        .and_then(|v| String::try_from(v).ok())
        .ok_or_else(|| zbus::Error::Failure("Session absente".into()))?;
    let session = ObjectPath::try_from(session)?;
    let wanted = std::collections::HashMap::from([
        ("description", Value::from("Ouvrir Calypso")),
        ("preferred_trigger", Value::from("LOGO+e")),
    ]);
    let active = portal.receive_signal("Activated")?;
    ask(
        &bus,
        &portal,
        "BindShortcuts",
        "calypso2",
        &(&session, vec![("ouvrir", wanted)], "", options("calypso2")),
    )?;
    for message in active {
        let body = message.body();
        let read: zbus::Result<(OwnedObjectPath, String, u64, Dict)> = body.deserialize();
        if read.is_ok_and(|r| r.1 == "ouvrir") {
            deliver(Call::Open(vec![]));
        }
    }
    Ok(())
}
/// Tourne jusqu'à « Quitter ». Une seule veille par session.
pub fn run() -> zbus::Result<()> {
    use ksni::blocking::TrayMethods;
    let (tx, rx) = mpsc::channel();
    let _own = Builder::session()?
        .serve_at(PATH, Own(tx.clone()))?
        .name(NAME)?
        // Sinon la seconde veille prendrait la place de la première.
        .allow_name_replacements(false)
        .replace_existing_names(false)
        .build()?;
    // Un autre gestionnaire peut déjà répondre à ce nom : on s'en passe alors.
    let manager = Builder::session()
        .and_then(|b| b.serve_at("/org/freedesktop/FileManager1", Manager))
        .and_then(|b| b.name(MANAGER))
        .and_then(|b| {
            b.allow_name_replacements(false)
                .replace_existing_names(false)
                .build()
        });
    if let Err(e) = &manager {
        eprintln!("Calypso · {MANAGER} · {e}");
    }
    // Au début de la session, la barre du bureau n'est pas toujours prête.
    let tray = Tray(tx).assume_sni_available(true).spawn();
    if let Err(e) = &tray {
        eprintln!("Calypso · icône de notification · {e}");
    }
    std::thread::spawn(|| {
        let _ = shortcut();
    });
    let _ = rx.recv();
    Ok(())
}
pub fn running() -> bool {
    let known = || -> zbus::Result<bool> {
        let bus = Connection::session()?;
        let proxy = zbus::blocking::fdo::DBusProxy::new(&bus)?;
        Ok(proxy.name_has_owner(NAME.try_into()?)?)
    };
    known().unwrap_or(false)
}
pub fn quit() {
    if let Ok(bus) = Connection::session() {
        let _ = bus.call_method(Some(NAME), PATH, Some(NAME), "Quit", &());
    }
}

// ---- Fichiers du bureau ------------------------------------------------------

fn entry(exe: &Path, arg: &str) -> String {
    // Guillemets : le chemin peut contenir des espaces.
    let exe = exe.display().to_string();
    let exe = exe
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('$', "\\$")
        .replace('%', "%%");
    format!("\"{exe}\" {arg}")
}
pub struct Files {
    pub autostart: PathBuf,
    pub service: PathBuf,
    pub launcher: PathBuf,
}
impl Files {
    pub fn new(config: &Path, data: &Path) -> Self {
        Self {
            autostart: config.join("autostart/calypso-veille.desktop"),
            service: data.join(format!("dbus-1/services/{MANAGER}.service")),
            launcher: data.join("applications/calypso.desktop"),
        }
    }
    pub fn here() -> Option<Self> {
        Some(Self::new(&dirs::config_dir()?, &dirs::data_dir()?))
    }
}
/// N'écrase jamais un fichier écrit par une autre application.
pub fn install(path: &Path, text: &str) -> std::io::Result<()> {
    if path.exists() && !ours(path) {
        return Err(std::io::Error::other(format!(
            "{} appartient à une autre application",
            path.display()
        )));
    }
    std::fs::create_dir_all(path.parent().unwrap())?;
    std::fs::write(path, text)
}
pub fn ours(path: &Path) -> bool {
    std::fs::read_to_string(path).is_ok_and(|t| t.to_lowercase().contains("calypso"))
}
pub fn remove(path: &Path) -> std::io::Result<()> {
    if ours(path) {
        std::fs::remove_file(path)
    } else {
        Ok(())
    }
}
pub fn autostart(exe: &Path) -> String {
    format!(
        "[Desktop Entry]\nType=Application\nName=Calypso (veille)\nExec={}\nIcon=calypso\nX-GNOME-Autostart-enabled=true\n",
        entry(exe, ARG)
    )
}
pub fn service(exe: &Path) -> String {
    format!(
        "[D-BUS Service]\nName={MANAGER}\nExec={}\n",
        entry(exe, ARG).replace("%%", "%")
    )
}
pub fn launcher(exe: &Path) -> String {
    include_str!("../packaging/calypso.desktop")
        .lines()
        .map(|l| {
            if l.starts_with("Exec=") {
                format!("Exec={}\n", entry(exe, "%U"))
            } else {
                format!("{l}\n")
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn desktop_files_are_ours_only() {
        let dir = tempfile::tempdir().unwrap();
        let f = Files::new(&dir.path().join("c"), &dir.path().join("d"));
        let exe = Path::new("/a b/100%/calypso");
        install(&f.autostart, &autostart(exe)).unwrap();
        let text = std::fs::read_to_string(&f.autostart).unwrap();
        assert!(text.contains("Exec=\"/a b/100%%/calypso\" --veille\n"));
        install(&f.autostart, &autostart(exe)).unwrap();
        assert!(launcher(exe).contains("Exec=\"/a b/100%%/calypso\" %U\n"));
        assert!(launcher(exe).contains("inode/directory"));
        install(&f.service, &service(exe)).unwrap();
        remove(&f.service).unwrap();
        assert!(!f.service.exists());
        std::fs::write(&f.service, "Exec=/usr/bin/nautilus").unwrap();
        assert!(install(&f.service, &service(exe)).is_err());
        remove(&f.service).unwrap();
        assert!(f.service.exists());
    }
}
