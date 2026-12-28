//! File inspection and recursive size calculation run independently of the UI.
use super::*;
use lang::t;
use std::collections::HashSet;
use std::fs::Metadata;
use std::os::unix::fs::{FileTypeExt, MetadataExt};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

#[derive(Default, Clone, Copy)]
struct Totals {
    files: usize,
    folders: usize,
    links: usize,
    skipped: usize,
    bytes: u64,
    disk: u64,
}

fn measure(paths: &[PathBuf], stop: &AtomicBool, mut report: impl FnMut(Totals)) -> Totals {
    let mut totals = Totals::default();
    let mut seen = HashSet::new();
    let mut last = Instant::now();
    for path in paths {
        for entry in walkdir::WalkDir::new(path).follow_root_links(false) {
            if stop.load(Relaxed) {
                return totals;
            }
            if last.elapsed() >= Duration::from_millis(125) {
                report(totals);
                last = Instant::now();
            }
            let Ok((depth, meta)) = entry.and_then(|e| Ok((e.depth(), e.metadata()?))) else {
                totals.skipped += 1;
                continue;
            };
            if meta.is_dir() {
                if depth > 0 || paths.len() > 1 {
                    totals.folders += 1;
                }
            } else {
                if meta.is_symlink() {
                    totals.links += 1;
                } else {
                    totals.files += 1;
                }
                totals.bytes = totals.bytes.saturating_add(meta.len());
            }
            // Each name contributes to logical size. Shared blocks count only once.
            if meta.is_dir() || meta.nlink() == 1 || seen.insert((meta.dev(), meta.ino())) {
                totals.disk = totals
                    .disk
                    .saturating_add(meta.blocks().saturating_mul(512));
            }
        }
    }
    totals
}

fn account(database: &str, id: u32) -> String {
    if let Ok(out) = Command::new("getent")
        .arg(database)
        .arg(id.to_string())
        .output()
        && out.status.success()
        && let Some((name, _)) = String::from_utf8_lossy(&out.stdout).split_once(':')
    {
        return format!("{name} ({id})");
    }
    id.to_string()
}

fn kind(meta: &Metadata, path: &Path, mime: Option<&str>) -> String {
    let ty = meta.file_type();
    if let Some(mime) = mime {
        return match path.extension().and_then(|v| v.to_str()) {
            Some(ext) => format!("{} · {mime}", ext.to_uppercase()),
            None => mime.into(),
        };
    }
    if ty.is_dir() {
        "Dossier"
    } else if ty.is_symlink() {
        "Lien symbolique"
    } else if ty.is_socket() {
        "Socket Unix"
    } else if ty.is_fifo() {
        "Tube nommé"
    } else if ty.is_block_device() {
        "Périphérique bloc"
    } else {
        "Périphérique caractère"
    }
    .into()
}

struct Info {
    meta: Metadata,
    kind: String,
    mime: Option<String>,
    link: Option<String>,
    owner: String,
    group: String,
    volume: Option<(u64, u64)>,
    attrs: Vec<String>,
    media: Vec<(&'static str, String)>,
}
impl Info {
    fn read(path: &Path, stop: &AtomicBool) -> std::io::Result<Self> {
        let meta = path.symlink_metadata()?;
        let link = if meta.is_symlink() {
            Some(std::fs::read_link(path)?.display().to_string())
        } else {
            None
        };
        let mut media = vec![];
        if meta.is_file() {
            if is_image(path)
                && let Ok((w, h)) = image::image_dimensions(path)
            {
                media.push(("Dimensions", format!("{w} × {h} px")));
            } else if (video::is_video(path) || video::is_audio(path))
                && let Some(info) = video::probe(path, stop)
            {
                if let Some(duration) = info.duration() {
                    media.push(("Durée", video::clock(duration)));
                }
                if let Some(track) = info.streams.into_iter().next() {
                    if let (Some(w), Some(h)) = (track.width, track.height) {
                        media.push(("Dimensions", format!("{w} × {h} px")));
                    }
                    if let Some(codec) = track.codec_name {
                        media.push(("Codec vidéo", codec));
                    }
                    if let Some(format) = track.pix_fmt {
                        media.push(("Format de pixels", format));
                    }
                }
            }
        }
        let mime = meta.is_file().then(|| operations::mime_of(path));
        Ok(Self {
            kind: kind(&meta, path, mime.as_deref()),
            mime,
            owner: account("passwd", meta.uid()),
            group: account("group", meta.gid()),
            attrs: xattr::list(path)
                .into_iter()
                .flatten()
                .map(|key| key.to_string_lossy().into_owned())
                .collect(),
            volume: space(if meta.is_symlink() {
                path.parent().unwrap_or(path)
            } else {
                path
            }),
            link,
            meta,
            media,
        })
    }
}

enum Update {
    Info(std::io::Result<Box<Info>>),
    Size(Totals, bool),
    Apps(operations::AppList),
}
#[derive(PartialEq, Eq)]
enum Page {
    General,
    Access,
    Details,
    Selection,
}

pub struct Properties {
    paths: Vec<PathBuf>,
    location: String,
    page: Page,
    info: Option<Info>,
    apps: Option<operations::AppList>,
    choosing: bool,
    saving: bool,
    association_error: Option<String>,
    error: Option<String>,
    mode: u32,
    totals: Totals,
    complete: bool,
    _cancel: search::Cancel,
    rx: mpsc::Receiver<Update>,
}

fn row(ui: &mut Ui, key: &str, value: impl Into<String>) {
    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(vec2(140., 18.), Layout::left_to_right(Align::Min), |ui| {
            ui.set_width(140.);
            ui.weak(key);
        });
        ui.add(Label::new(value.into()).selectable(true).wrap());
    });
}
fn exact(n: u64) -> String {
    if n < 1024 {
        size(n)
    } else {
        format!("{}  ({n} octets)", size(n))
    }
}
fn date(time: std::io::Result<std::time::SystemTime>) -> String {
    time.map(|t| {
        chrono::DateTime::<chrono::Local>::from(t)
            .format("%d/%m/%Y à %H:%M:%S")
            .to_string()
    })
    .unwrap_or_else(|_| "Indisponible".into())
}

impl Properties {
    pub fn new(paths: Vec<PathBuf>, ctx: Context) -> Self {
        let (tx, rx) = mpsc::channel();
        let parent = paths[0].parent();
        let location = parent
            .filter(|_| paths.iter().all(|p| p.parent() == parent))
            .map_or_else(|| "Plusieurs dossiers".into(), |p| p.display().to_string());
        let cancel = search::Cancel::default();
        let stop = cancel.0.clone();
        let roots = paths.clone();
        std::thread::spawn(move || {
            let publish = |update| {
                if tx.send(update).is_ok() {
                    ctx.request_repaint();
                }
            };
            let mut mime = None;
            if let [path] = roots.as_slice() {
                let info = Info::read(path, &stop);
                mime = info.as_ref().ok().and_then(|i| i.mime.clone());
                publish(Update::Info(info.map(Box::new)));
            }
            let totals = measure(&roots, &stop, |t| publish(Update::Size(t, false)));
            publish(Update::Size(totals, true));
            if let Some(mime) = mime
                && !stop.load(Relaxed)
            {
                publish(Update::Apps(operations::AppList::new(mime)));
            }
        });
        Self {
            paths,
            location,
            page: Page::General,
            info: None,
            apps: None,
            choosing: false,
            saving: false,
            association_error: None,
            error: None,
            mode: 0,
            complete: false,
            totals: Totals::default(),
            _cancel: cancel,
            rx,
        }
    }

    pub fn association_done(&mut self, mime: &str, id: &str, result: &Result<(), String>) {
        if let Some(apps) = &mut self.apps
            && apps.mime == mime
        {
            self.saving = false;
            match result {
                Ok(()) => apps.default = id.into(),
                Err(err) => self.association_error = Some(err.clone()),
            }
        }
    }

    fn general(&mut self, ui: &mut Ui, app: &mut Calypso) {
        if let Some(info) = &self.info {
            row(ui, "Type", &info.kind);
            if info.meta.is_file() {
                ui.horizontal(|ui| {
                    ui.allocate_ui_with_layout(
                        vec2(140., 22.),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            ui.set_width(140.);
                            ui.weak(t("Ouvrir avec"));
                        },
                    );
                    if let Some(choices) = &self.apps {
                        let path = &self.paths[0];
                        let internal = if app.settings.desktop_open.contains(&choices.mime) {
                            None
                        } else if is_image(path) && app.settings.general.viewer {
                            Some(t("Visionneuse de Calypso"))
                        } else if archives::suffix(path).is_some() {
                            Some(t("Parcourir l’archive"))
                        } else {
                            None
                        };
                        if let Some(label) = internal {
                            ui.label(label);
                        } else if let Some(current) = choices.current() {
                            let (area, _) = ui.allocate_exact_size(vec2(22., 22.), Sense::hover());
                            launchers::paint(ui, area.center(), &current.icon, &current.name, 20.);
                            ui.allocate_ui_with_layout(
                                vec2(215., 22.),
                                Layout::left_to_right(Align::Center),
                                |ui| {
                                    ui.add(Label::new(&current.name).truncate())
                                        .on_hover_text(&choices.default);
                                },
                            );
                        } else if choices.default.is_empty() {
                            ui.weak(t("Aucune application par défaut"));
                        } else {
                            ui.label(&choices.default);
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if self.saving {
                                ui.spinner();
                            } else if ui.button(t("Modifier…")).clicked() {
                                self.choosing = true;
                                self.association_error = None;
                            }
                        });
                    } else {
                        ui.spinner();
                    }
                });
                if let Some(err) = &self.association_error {
                    ui.colored_label(widgets::RED, err);
                }
            }
            row(ui, "Chemin", self.paths[0].display().to_string());
            if let Some(target) = &info.link {
                row(ui, "Cible du lien", target);
            }
        } else if self.paths.len() > 1 {
            row(ui, "Emplacement", &self.location);
        }
        if !self.complete {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(t("Calcul en cours…"));
            });
        }
        if self.complete || self.totals.files + self.totals.folders > 0 {
            let t = self.totals;
            if self.paths.len() > 1 || self.info.as_ref().is_some_and(|i| i.meta.is_dir()) {
                row(
                    ui,
                    "Contenu",
                    format!(
                        "{} fichier(s) · {} dossier(s) · {} lien(s)",
                        t.files, t.folders, t.links
                    ),
                );
            }
            row(ui, "Taille", exact(t.bytes));
            row(ui, "Sur le disque", exact(t.disk));
            if t.skipped > 0 {
                ui.colored_label(
                    widgets::RED,
                    format!("Total partiel · {} entrée(s) inaccessible(s)", t.skipped),
                );
            }
        }
        if let Some(info) = &self.info {
            for (key, value) in &info.media {
                row(ui, key, value);
            }
            ui.separator();
            row(ui, "Création", date(info.meta.created()));
            row(ui, "Modification", date(info.meta.modified()));
            row(ui, "Dernier accès", date(info.meta.accessed()));
        }
    }

    fn content(&mut self, ui: &mut Ui, app: &mut Calypso) {
        ui.spacing_mut().item_spacing.y = 6.;
        if let Some(error) = &self.error {
            ui.colored_label(widgets::RED, error);
            return;
        }
        match self.page {
            Page::General => self.general(ui, app),
            Page::Selection => unreachable!("The selection uses a virtual list"),
            Page::Details | Page::Access => {
                let Some(info) = &self.info else {
                    ui.spinner();
                    return;
                };
                let meta = &info.meta;
                row(ui, "Propriétaire", &info.owner);
                row(ui, "Groupe", &info.group);
                row(
                    ui,
                    "Mode Unix",
                    format!(
                        "{:04o} · {}",
                        meta.mode() & 0o7777,
                        permission_text(meta.mode())
                    ),
                );
                ui.separator();
                if self.page == Page::Access {
                    if meta.is_file() || meta.is_dir() {
                        linux::permission_grid(ui, &mut self.mode);
                    } else {
                        ui.weak(t(
                            "Les droits de ce type d’élément ne peuvent pas être modifiés ici.",
                        ));
                    }
                } else {
                    row(ui, "Numéro d’inode", meta.ino().to_string());
                    row(ui, "Périphérique", meta.dev().to_string());
                    row(ui, "Liens physiques", meta.nlink().to_string());
                    if let Some(time) =
                        chrono::DateTime::from_timestamp(meta.ctime(), meta.ctime_nsec() as u32)
                    {
                        row(
                            ui,
                            "Changement d’état",
                            time.with_timezone(&chrono::Local)
                                .format("%d/%m/%Y à %H:%M:%S")
                                .to_string(),
                        );
                    }
                    if let Some((free, total)) = info.volume {
                        row(
                            ui,
                            "Volume",
                            format!("{} disponibles sur {}", size(free), size(total)),
                        );
                    }
                    if !info.attrs.is_empty() {
                        row(ui, "Attributs étendus", info.attrs.join(", "));
                    }
                }
            }
        }
    }

    pub fn ui(&mut self, ui: &mut Ui, app: &mut Calypso) -> bool {
        while let Ok(update) = self.rx.try_recv() {
            match update {
                Update::Info(Ok(info)) => {
                    self.mode = info.meta.mode() & 0o777;
                    self.info = Some(*info);
                }
                Update::Info(Err(e)) => self.error = Some(e.to_string()),
                Update::Apps(apps) => self.apps = Some(apps),
                Update::Size(totals, complete) => {
                    self.totals = totals;
                    self.complete = complete;
                }
            }
        }
        let single = self.paths.len() == 1;
        ui.set_width(570.);
        let title = if single {
            name(&self.paths[0])
        } else {
            format!("{} éléments sélectionnés", self.paths.len())
        };
        ui.add(Label::new(RichText::new(format!("Propriétés · {title}")).heading()).truncate())
            .on_hover_text(title);
        if self.choosing
            && let Some(choices) = &mut self.apps
        {
            ui.label(format!(
                "{} · {}",
                t("Application par défaut pour ce type de fichier"),
                choices.mime
            ));
            ui.separator();
            if let Some(chosen) = choices.pick(ui) {
                let id = chosen.id();
                let mime = choices.mime.clone();
                self.choosing = false;
                self.saving = true;
                app.spawn(move || {
                    let result = operations::set_default(&mime, &id);
                    Event::Association(mime, id, result)
                });
            }
            ui.separator();
            let path = &self.paths[0];
            if (is_image(path) && app.settings.general.viewer || archives::suffix(path).is_some())
                && app.settings.desktop_open.contains(&choices.mime)
                && ui.button(t("Ouvrir ce type dans Calypso")).clicked()
            {
                app.settings.desktop_open.remove(&choices.mime);
                app.dirty = true;
                self.choosing = false;
            }
            if ui.button(t("Annuler")).clicked() {
                self.choosing = false;
            }
            return false;
        }
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.page, Page::General, t("Général"));
            if single {
                ui.selectable_value(&mut self.page, Page::Access, t("Droits d’accès"));
                ui.selectable_value(&mut self.page, Page::Details, t("Détails"));
            } else {
                ui.selectable_value(&mut self.page, Page::Selection, t("Sélection"));
            }
        });
        ui.separator();
        let scroll = ScrollArea::vertical()
            .id_salt("propriétés")
            .max_height(
                (ui.ctx().content_rect().height() - 210.)
                    .clamp(170., if single { 340. } else { 200. }),
            )
            .auto_shrink([false, false]);
        if self.page == Page::Selection {
            scroll.show_rows(ui, 18., self.paths.len(), |ui, range| {
                for path in &self.paths[range] {
                    let label = path.display().to_string();
                    ui.add(Label::new(&label).truncate()).on_hover_text(label);
                }
            });
        } else {
            scroll.show(ui, |ui| self.content(ui, app));
        }
        ui.separator();
        let mut close = false;
        ui.horizontal(|ui| {
            if ui
                .button(if single {
                    t("Copier le chemin")
                } else {
                    t("Copier les chemins")
                })
                .clicked()
            {
                ui.ctx().copy_text(
                    self.paths
                        .iter()
                        .map(|p| p.display().to_string())
                        .collect::<Vec<_>>()
                        .join("\n"),
                );
            }
            if let Some(info) = &self.info {
                if self.page == Page::Access
                    && self.mode != info.meta.mode() & 0o777
                    && ui.button(t("Appliquer les droits")).clicked()
                {
                    app.enqueue(Job::Permissions(self.paths[0].clone(), self.mode));
                    close = true;
                }
                if self.page == Page::General
                    && info.meta.is_file()
                    && is_image(&self.paths[0])
                    && ui.button(t("Métadonnées…")).clicked()
                {
                    app.show_tool(Tool::Metadata);
                    close = true;
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                close |= ui.button(t("Fermer")).clicked();
            });
        });
        close
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::symlink;

    #[test]
    fn totals_include_hidden_names_without_following_links_or_duplicating_blocks() {
        let d = tempfile::tempdir().unwrap();
        let folder = d.path().join("dossier");
        let nested = folder.join(".caché");
        fs::create_dir_all(&nested).unwrap();
        let file = nested.join("texte");
        fs::write(&file, b"abc").unwrap();
        fs::hard_link(&file, folder.join("autre")).unwrap();
        let link = nested.join("retour");
        symlink("..", &link).unwrap();
        let stop = AtomicBool::default();
        let counts = measure(std::slice::from_ref(&folder), &stop, |_| {});
        assert_eq!(
            (counts.files, counts.folders, counts.links, counts.skipped),
            (2, 1, 1, 0)
        );
        assert_eq!(counts.bytes, 8);
        let blocks: u64 = [&folder, &nested, &file, &link]
            .iter()
            .map(|p| p.symlink_metadata().unwrap().blocks())
            .sum();
        assert_eq!(counts.disk, blocks * 512);
        let selection = measure(&[link, file, d.path().join("absent")], &stop, |_| {});
        assert_eq!(
            (
                selection.files,
                selection.folders,
                selection.links,
                selection.skipped
            ),
            (1, 0, 1, 1)
        );
        assert_eq!(selection.bytes, 5);
        stop.store(true, Relaxed);
        assert_eq!(measure(&[folder], &stop, |_| {}).bytes, 0);
    }

    #[test]
    fn details_of_broken_links_and_images() {
        let d = tempfile::tempdir().unwrap();
        let link = d.path().join("raccourci");
        symlink("cible", &link).unwrap();
        let info = Info::read(&link, &AtomicBool::default()).unwrap();
        assert_eq!(info.link.as_deref(), Some("cible"));
        assert_eq!(info.kind, "Lien symbolique");
        let file = d.path().join("photo.png");
        image::RgbImage::new(36, 24).save(&file).unwrap();
        let info = Info::read(&file, &AtomicBool::default()).unwrap();
        assert!(info.media.contains(&("Dimensions", "36 × 24 px".into())));
        assert_eq!(permission_text(0o4754), "rwsr-xr--");
        assert_eq!(permission_text(0o1700), "rwx-----T");
    }
}
