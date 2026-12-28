use super::*;
use lang::t;
use std::os::unix::fs::PermissionsExt;

#[derive(Default)]
pub struct Clipboard {
    desktop: Option<arboard::Clipboard>,
    pub local: Option<(Vec<PathBuf>, bool)>,
    published: bool,
    /// Publié avec l'indication copier ou couper.
    marked: bool,
}
impl Clipboard {
    fn desktop(&mut self) -> Option<&mut arboard::Clipboard> {
        if self.desktop.is_none() {
            self.desktop = arboard::Clipboard::new().ok();
        }
        self.desktop.as_mut()
    }
    pub fn text_event(&mut self, key: Key) -> Option<egui::Event> {
        match key {
            Key::C => Some(egui::Event::Copy),
            Key::X => Some(egui::Event::Cut),
            Key::V => self.desktop()?.get_text().ok().map(egui::Event::Paste),
            _ => None,
        }
    }
    pub fn put(&mut self, paths: Vec<PathBuf>, cut: bool) {
        self.marked = publish(&paths, cut);
        self.published = self.marked
            || self
                .desktop()
                .is_some_and(|c| c.set().file_list(&paths).is_ok());
        self.local = Some((paths, cut));
    }
    pub fn text(&mut self) -> String {
        self.desktop()
            .and_then(|c| c.get_text().ok())
            .unwrap_or_default()
    }
    /// Texte ou image, quand il n'y a pas de fichier.
    pub fn content(&mut self) -> Option<operations::Pasted> {
        let desktop = self.desktop()?;
        if let Ok(pic) = desktop.get_image() {
            return Some(operations::Pasted::Image(
                pic.width,
                pic.height,
                pic.bytes.into_owned(),
            ));
        }
        desktop
            .get_text()
            .ok()
            .filter(|t| !t.is_empty())
            .map(operations::Pasted::Text)
    }
    /// Après un déplacement, « couper » n'a plus de sens.
    pub fn spent(&mut self) {
        self.local = None;
        if self.marked && marked_files().is_some_and(|(_, cut)| cut) {
            let _ = wl_clipboard_rs::copy::clear(
                wl_clipboard_rs::copy::ClipboardType::Regular,
                wl_clipboard_rs::copy::Seat::All,
            );
        }
        self.marked = false;
    }
    pub fn read(&mut self) -> Option<(Vec<PathBuf>, bool)> {
        if !self.published && self.local.is_some() {
            return self.local.clone();
        }
        if let Some((paths, cut)) = marked_files() {
            return Some((paths, cut));
        }
        if let Some(paths) = self.desktop().and_then(|c| c.get().file_list().ok()) {
            let paths: Vec<_> = paths
                .into_iter()
                .filter(|p| p.is_absolute() && p.file_name().is_some())
                .collect();
            let cut = self
                .local
                .as_ref()
                .is_some_and(|(own, cut)| *cut && *own == paths);
            return (!paths.is_empty()).then_some((paths, cut));
        }
        None
    }
}

const GNOME: &str = "x-special/gnome-copied-files";
const KDE: &str = "application/x-kde-cutselection";
fn uri(path: &Path) -> String {
    use std::os::unix::ffi::OsStrExt;
    let mut out = String::from("file://");
    for &b in path.as_os_str().as_bytes() {
        if b.is_ascii_alphanumeric() || b"/-._~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}
pub fn from_uri(text: &str) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStringExt;
    let rest = text.trim().strip_prefix("file://")?;
    let raw = &rest.as_bytes()[rest.find('/')?..];
    let mut out = vec![];
    let mut i = 0;
    while i < raw.len() {
        let hex = (raw[i] == b'%')
            .then(|| raw.get(i + 1..i + 3))
            .flatten()
            .and_then(|h| std::str::from_utf8(h).ok())
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        out.push(hex.unwrap_or(raw[i]));
        i += if hex.is_some() { 3 } else { 1 };
    }
    Some(std::ffi::OsString::from_vec(out).into())
}
fn wayland() -> bool {
    !cfg!(test) && std::env::var_os("WAYLAND_DISPLAY").is_some()
}
/// Liste d'adresses lue par les autres gestionnaires de fichiers.
pub fn uri_list(paths: &[PathBuf]) -> String {
    paths.iter().map(|p| uri(p) + "\r\n").collect()
}
/// Publie les fichiers sous Wayland, avec copier ou couper pour GNOME et KDE.
fn publish(paths: &[PathBuf], cut: bool) -> bool {
    use wl_clipboard_rs::copy::{MimeSource, MimeType, Options, Source};
    if !wayland() {
        return false;
    }
    let uris: Vec<_> = paths.iter().map(|p| uri(p)).collect();
    let plain: Vec<_> = paths.iter().map(|p| p.display().to_string()).collect();
    let verb = if cut { "cut" } else { "copy" };
    let sources = [
        (GNOME, format!("{verb}\n{}", uris.join("\n"))),
        (KDE, if cut { "1" } else { "0" }.into()),
        ("text/uri-list", uri_list(paths)),
        ("text/plain;charset=utf-8", plain.join("\n")),
    ]
    .map(|(mime, text)| MimeSource {
        source: Source::Bytes(text.into_bytes().into()),
        mime_type: MimeType::Specific(mime.into()),
    });
    Options::new().copy_multi(sources.into()).is_ok()
}
/// Fichiers du presse-papiers Wayland, avec leur marque copier ou couper.
fn marked_files() -> Option<(Vec<PathBuf>, bool)> {
    use std::io::Read;
    use wl_clipboard_rs::paste::{ClipboardType, MimeType, Seat, get_contents};
    if !wayland() {
        return None;
    }
    let read = |mime| {
        let kind = MimeType::Specific(mime);
        let (pipe, _) = get_contents(ClipboardType::Regular, Seat::Unspecified, kind).ok()?;
        let mut text = String::new();
        pipe.take(16 << 20).read_to_string(&mut text).ok()?;
        Some(text)
    };
    let (list, cut) = match read(GNOME) {
        Some(text) => {
            let (verb, rest) = text.split_once('\n')?;
            (rest.to_owned(), verb.trim() == "cut")
        }
        None => (
            read("text/uri-list")?,
            read(KDE).is_some_and(|t| t.trim() == "1"),
        ),
    };
    let paths: Vec<_> = list
        .lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(from_uri)
        .filter(|p| p.is_absolute() && p.file_name().is_some())
        .collect();
    (!paths.is_empty()).then_some((paths, cut))
}
pub fn mounts() -> Vec<PathBuf> {
    let Ok(data) = std::fs::read_to_string("/proc/self/mountinfo") else {
        return vec![];
    };
    data.lines()
        .filter_map(|line| {
            let raw = line.split_ascii_whitespace().nth(4)?;
            let path = PathBuf::from(
                raw.replace("\\040", " ")
                    .replace("\\011", "\t")
                    .replace("\\134", "\\"),
            );
            (path.starts_with("/run/media")
                || path.starts_with("/media")
                || path.starts_with("/mnt")
                || line.contains(" - nfs")
                || line.contains(" - cifs ")
                || line.contains(" - fuse.sshfs "))
            .then_some(path)
        })
        .chain(
            crate::network::root()
                .and_then(|r| std::fs::read_dir(r).ok())
                .into_iter()
                .flatten()
                .flatten()
                .map(|d| d.path()),
        )
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}
pub struct Bin {
    pub items: Vec<trash::TrashItem>,
    pub checked: BTreeSet<usize>,
    pub filter: String,
    pub loading: bool,
}
impl Calypso {
    pub fn bin(&mut self) {
        self.dialog = Some(Dialog::Bin(Bin {
            items: vec![],
            checked: BTreeSet::new(),
            filter: String::new(),
            loading: true,
        }));
        self.spawn(|| Event::Bin(trash::os_limited::list().map_err(|e| e.to_string())));
    }
    pub fn bin_ui(&mut self, ui: &mut Ui, bin: &mut Bin) -> bool {
        ui.set_width((ui.ctx().content_rect().width() - 60.).clamp(480., 750.));
        ui.heading(t("Corbeille"));
        ui.horizontal(|ui| {
            ui.add(TextEdit::singleline(&mut bin.filter).hint_text(t("Filtrer par chemin")));
            ui.label(format!("{} élément(s)", bin.items.len()));
            if bin.loading {
                ui.spinner();
            }
        });
        ui.separator();
        let needle = bin.filter.to_lowercase();
        let filtered: Vec<_> = bin
            .items
            .iter()
            .enumerate()
            .filter(|(_, item)| {
                item.original_path()
                    .display()
                    .to_string()
                    .to_lowercase()
                    .contains(&needle)
            })
            .collect();
        ScrollArea::vertical()
            .max_height((ui.ctx().content_rect().height() - 255.).clamp(70., 390.))
            .show_rows(ui, 22., filtered.len(), |ui, range| {
                for n in range {
                    let (i, item) = filtered[n];
                    ui.horizontal(|ui| {
                        let mut selected = bin.checked.contains(&i);
                        if ui.checkbox(&mut selected, "").changed() {
                            if selected {
                                bin.checked.insert(i);
                            } else {
                                bin.checked.remove(&i);
                            }
                        }
                        if let Some(time) = chrono::DateTime::from_timestamp(item.time_deleted, 0)
                            && item.time_deleted > 0
                        {
                            ui.weak(
                                time.with_timezone(&chrono::Local)
                                    .format("%d/%m/%y  %H:%M")
                                    .to_string(),
                            );
                        }
                        let name = item.original_path().display().to_string();
                        ui.add(Label::new(&name).truncate()).on_hover_text(name);
                    });
                }
            });
        ui.separator();
        ui.label(t(
            "Restaurer à l’emplacement d’origine. Un nom déjà utilisé bloque la restauration.",
        ));
        let mut close = false;
        ui.horizontal(|ui| {
            if ui
                .add_enabled(
                    !bin.checked.is_empty(),
                    Button::new(format!("Restaurer {} élément(s)", bin.checked.len())),
                )
                .clicked()
            {
                self.enqueue(Job::Restore(
                    bin.checked.iter().map(|&i| bin.items[i].clone()).collect(),
                ));
                close = true;
            }
            if ui.button(t("Fermer")).clicked() {
                close = true;
            }
        });
        close
    }
}

pub fn permission_grid(ui: &mut Ui, mode: &mut u32) {
    Grid::new("chmod").show(ui, |ui| {
        ui.label("");
        ui.label(t("Lecture"));
        ui.label(t("Écriture"));
        ui.label(t("Exécution"));
        ui.end_row();
        for (shift, who) in [(6, "Propriétaire"), (3, "Groupe"), (0, "Autres")] {
            ui.label(who);
            for mask in [4, 2, 1] {
                let bit = mask << shift;
                let mut value = *mode & bit != 0;
                if ui.checkbox(&mut value, "").changed() {
                    *mode ^= bit;
                }
            }
            ui.end_row();
        }
    });
    ui.label(format!("Mode {mode:03o} · cet élément uniquement"));
}

pub fn chmod(path: &Path, mode: u32) -> std::io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    let file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags((rustix::fs::OFlags::NOFOLLOW | rustix::fs::OFlags::NONBLOCK).bits() as i32)
        .open(path)?;
    let meta = file.metadata()?;
    if !(meta.is_file() || meta.is_dir()) {
        return Err(std::io::Error::other("Fichier spécial"));
    }
    file.set_permissions(std::fs::Permissions::from_mode(
        (meta.permissions().mode() & 0o7000) | (mode & 0o777),
    ))
}

/// Vrai si ce programme est dans le PATH.
pub fn installed(program: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|path| {
        std::env::split_paths(&path)
            .any(|dir| rustix::fs::access(dir.join(program), rustix::fs::Access::EXEC_OK).is_ok())
    })
}
#[cfg(test)]
mod uri_tests {
    use super::*;
    #[test]
    fn addresses_survive_spaces_accents_and_percent() {
        for name in ["/a b/é%20#.txt", "/simple"] {
            assert_eq!(from_uri(&uri(Path::new(name))), Some(name.into()));
        }
        assert_eq!(from_uri("file://hote/x"), Some("/x".into()));
        assert_eq!(from_uri("http://a/b"), None);
    }
}
