//! Volet Métadonnées : photos, musique et vidéos, sur un ou plusieurs fichiers.
use super::*;
use eframe::egui::TextureHandle;
use lang::t;
use lofty::config::WriteOptions;
use lofty::file::{AudioFile, TaggedFileExt};
use lofty::picture::{Picture, PictureType};
use lofty::tag::{ItemKey, Tag};
use std::fs::{File, Metadata};
use std::io::{self, Read, Seek, SeekFrom};
use std::os::unix::fs::MetadataExt;
use std::process::Command;

/// Fichiers lus au plus quand la sélection est large.
const MOST: usize = 200;
const PHOTO: [(&str, &str); 12] = [
    ("XMP-dc:Title", "Titre"),
    ("XMP-dc:Description", "Description"),
    ("XMP-dc:Subject", "Mots-clés"),
    ("XMP-xmp:Rating", "Note de 0 à 5"),
    ("EXIF:DateTimeOriginal", "Prise de vue"),
    ("EXIF:Artist", "Auteur"),
    ("EXIF:Copyright", "Droits"),
    ("EXIF:ImageDescription", "Légende"),
    ("IPTC:Headline", "Titre de presse"),
    ("IPTC:City", "Ville"),
    ("IPTC:Country-PrimaryLocationName", "Pays"),
    ("IPTC:Credit", "Crédit"),
];
const MEDIA: [(ItemKey, &str); 11] = [
    (ItemKey::TrackTitle, "Titre"),
    (ItemKey::TrackArtist, "Artiste"),
    (ItemKey::AlbumTitle, "Album"),
    (ItemKey::AlbumArtist, "Artiste de l’album"),
    (ItemKey::TrackNumber, "Piste"),
    (ItemKey::TrackTotal, "Nombre de pistes"),
    (ItemKey::DiscNumber, "Disque"),
    (ItemKey::RecordingDate, "Année ou date"),
    (ItemKey::Genre, "Genre"),
    (ItemKey::Composer, "Compositeur"),
    (ItemKey::Comment, "Commentaire"),
];
fn labels(media: bool) -> Vec<&'static str> {
    if media {
        MEDIA.iter().map(|t| t.1).collect()
    } else {
        PHOTO.iter().map(|t| t.1).collect()
    }
}
fn hint(label: &str) -> &'static str {
    match label {
        "Prise de vue" => "AAAA:MM:JJ HH:MM:SS",
        "Mots-clés" => "mer; Bretagne; voyage",
        _ => "",
    }
}
fn tool() -> Command {
    let mut c = Command::new("exiftool");
    c.args(["-config", "", "-charset", "IPTC=UTF8", "-sep", "; "]);
    c
}
fn checked(c: &mut Command) -> io::Result<Vec<u8>> {
    let out = c
        .output()
        .map_err(|e| io::Error::other(format!("ExifTool · {e}")))?;
    if !out.status.success() {
        let text = String::from_utf8_lossy(&out.stderr);
        return Err(io::Error::other(text.trim().to_owned()));
    }
    Ok(out.stdout)
}
fn is_art(path: &Path) -> bool {
    let ext = path.extension().and_then(|e| e.to_str());
    ext.is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "jpg" | "jpeg" | "png"))
}
fn is_media(path: &Path) -> bool {
    video::is_audio(path) || video::is_video(path)
}
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Cover {
    #[default]
    Keep,
    Remove,
    Set(PathBuf),
}
#[derive(Debug)]
pub struct Fields {
    stat: Metadata,
    media: bool,
    original: Vec<String>,
    form: Vec<String>,
    details: Vec<String>,
    picture: Option<Vec<u8>>,
    cover: Cover,
    /// Arguments d'ExifTool pour un décalage ou une copie.
    extra: Vec<std::ffi::OsString>,
}
fn read(path: &Path) -> io::Result<Fields> {
    let stat = path.symlink_metadata()?;
    if !stat.is_file() {
        return Err(io::Error::other("Choisissez un fichier ordinaire"));
    }
    if is_media(path) {
        return read_media(path, stat);
    }
    let mut c = tool();
    c.args(["-j", "-s", "-G", "-EXIF:all", "-IPTC:all", "-XMP:all"]);
    let data = checked(c.arg("--").arg(path))?;
    let json: serde_json::Value = serde_json::from_slice(&data)?;
    let fields = json[0]
        .as_object()
        .ok_or_else(|| io::Error::other("Lecture impossible"))?;
    let plain = |v: &serde_json::Value| v.as_str().map_or_else(|| v.to_string(), str::to_owned);
    let form: Vec<String> = PHOTO
        .iter()
        .map(|(key, _)| {
            let key = key.replace("XMP-dc:", "XMP:").replace("XMP-xmp:", "XMP:");
            fields.get(&key).map(plain).unwrap_or_default()
        })
        .collect();
    let details = fields
        .iter()
        .filter(|(k, _)| *k != "SourceFile")
        .map(|(k, v)| format!("{k}    {}", plain(v)))
        .collect();
    Ok(Fields {
        stat,
        media: false,
        original: form.clone(),
        form,
        details,
        picture: None,
        cover: Cover::Keep,
        extra: vec![],
    })
}
fn open_media(path: &Path) -> io::Result<lofty::file::TaggedFile> {
    lofty::probe::Probe::open(path)
        .map_err(io::Error::other)?
        .guess_file_type()?
        .read()
        .map_err(|e| io::Error::other(format!("Balises illisibles dans ce format · {e}")))
}
fn read_media(path: &Path, stat: Metadata) -> io::Result<Fields> {
    let file = open_media(path)?;
    let tag = file.primary_tag().or_else(|| file.first_tag());
    let get = |key: ItemKey| {
        let found = tag.and_then(|t| t.get_string(key));
        found.unwrap_or_default().to_owned()
    };
    let form: Vec<String> = MEDIA.iter().map(|(k, _)| get(*k)).collect();
    let p = file.properties();
    let mut details = vec![format!("Durée    {} s", p.duration().as_secs())];
    if let Some(rate) = p.audio_bitrate() {
        details.push(format!("Débit    {rate} kbit/s"));
    }
    if let Some(rate) = p.sample_rate() {
        details.push(format!("Échantillonnage    {rate} Hz"));
    }
    if let Some(n) = p.channels() {
        details.push(format!("Canaux    {n}"));
    }
    for t in file.tags() {
        for item in t.items() {
            let value = item.value().text().unwrap_or("(données)");
            let value: String = value.chars().take(300).collect();
            details.push(format!("{:?} · {:?}    {value}", t.tag_type(), item.key()));
        }
    }
    let picture = tag.and_then(|t| {
        t.get_picture_type(PictureType::CoverFront)
            .or_else(|| t.pictures().first())
            .map(|p| p.data().to_vec())
    });
    Ok(Fields {
        stat,
        media: true,
        original: form.clone(),
        form,
        details,
        picture,
        cover: Cover::Keep,
        extra: vec![],
    })
}
impl Fields {
    /// Décalage ou copie de balises, sans formulaire.
    pub fn with_args(path: &Path, extra: Vec<std::ffi::OsString>) -> io::Result<Self> {
        Ok(Self {
            stat: path.symlink_metadata()?,
            media: false,
            original: vec![],
            form: vec![],
            details: vec![],
            picture: None,
            cover: Cover::Keep,
            extra,
        })
    }
    fn write_media(&self, copy: &Path) -> io::Result<()> {
        let mut file = open_media(copy)?;
        if file.primary_tag().is_none() {
            let mut tag = Tag::new(file.primary_tag_type());
            if let Some(first) = file.first_tag() {
                for item in first.items() {
                    tag.push(item.clone());
                }
                for p in first.pictures() {
                    tag.push_picture(p.clone());
                }
            }
            file.insert_tag(tag);
        }
        let tag = file
            .primary_tag_mut()
            .ok_or_else(|| io::Error::other("Ce format n’accepte pas de balises"))?;
        for (i, (key, label)) in MEDIA.iter().enumerate() {
            if self.original[i] == self.form[i] {
                continue;
            }
            tag.remove_key(*key);
            if !self.form[i].is_empty() && !tag.insert_text(*key, self.form[i].clone()) {
                return Err(io::Error::other(format!(
                    "« {label} » n’existe pas dans ce format"
                )));
            }
        }
        if self.cover != Cover::Keep {
            while tag.picture_count() > 0 {
                tag.remove_picture(0);
            }
        }
        if let Cover::Set(path) = &self.cover {
            let mut data = io::Cursor::new(std::fs::read(path)?);
            let mut picture = Picture::from_reader(&mut data).map_err(io::Error::other)?;
            picture.set_pic_type(PictureType::CoverFront);
            tag.push_picture(picture);
        }
        file.save_to_path(copy, WriteOptions::default())
            .map_err(io::Error::other)
    }
    pub fn write(&self, path: &Path, p: &jobs::Progress) -> io::Result<()> {
        p.start(path)?;
        let same = || -> io::Result<()> {
            let now = path.symlink_metadata()?;
            if !now.is_file()
                || now.dev() != self.stat.dev()
                || now.ino() != self.stat.ino()
                || now.len() != self.stat.len()
                || now.modified()? != self.stat.modified()?
                || now.ctime_nsec() != self.stat.ctime_nsec()
            {
                return Err(io::Error::other(
                    "Le fichier a changé depuis son ouverture. Relisez ses métadonnées.",
                ));
            }
            Ok(())
        };
        same()?;
        let temp = tempfile::Builder::new()
            .prefix(".calypso-meta-")
            .tempdir_in(
                path.parent()
                    .ok_or_else(|| io::Error::other("Chemin invalide"))?,
            )?;
        let copy = temp.path().join(path.file_name().unwrap());
        copy_new(path, &copy, p)?;
        if self.media {
            self.write_media(&copy)?;
        } else {
            let mut c = tool();
            c.arg("-overwrite_original").args(&self.extra);
            for (i, (tag, _)) in PHOTO.iter().enumerate().take(self.form.len()) {
                if self.original[i] != self.form[i] {
                    c.arg(format!("-{tag}={}", self.form[i]));
                }
            }
            checked(c.arg("--").arg(&copy))?;
        }
        if self.extra.is_empty() {
            let test = read(&copy)?;
            for (i, label) in labels(self.media).iter().enumerate() {
                if self.form[i] != self.original[i] && test.original[i] != self.form[i] {
                    return Err(io::Error::other(format!(
                        "Écriture de « {label} » non vérifiée. Le fichier est inchangé."
                    )));
                }
            }
        }
        File::open(&copy)?.sync_all()?;
        p.check()?;
        same()?;
        jobs::with_backup(path, || rename_new(&copy, path))
    }
}

type Loaded = Vec<(PathBuf, io::Result<Fields>)>;
#[derive(Default)]
pub struct Panel {
    paths: Vec<PathBuf>,
    /// Date de la sélection, pour relire après une écriture.
    stamp: Vec<Option<std::time::SystemTime>>,
    rx: Option<mpsc::Receiver<Loaded>>,
    files: Vec<(PathBuf, Fields)>,
    failed: Vec<String>,
    /// Une valeur par balise ; rien quand les fichiers diffèrent.
    form: Vec<Option<String>>,
    touched: Vec<bool>,
    cover: Cover,
    art: Option<TextureHandle>,
    details: bool,
    filter: String,
    minutes: i32,
    /// Fichier dont on copiera les balises.
    model: Option<PathBuf>,
}
impl Panel {
    fn modified(&self) -> bool {
        self.touched.iter().any(|t| *t) || self.cover != Cover::Keep
    }
    fn follow(&mut self, tab: &Tab, ctx: &Context) {
        let wanted: Vec<_> = tab
            .list
            .rows
            .iter()
            .filter(|e| !e.dir && !e.link && tab.selection.paths.contains(&e.path))
            .filter(|e| is_media(&e.path) || is_image(&e.path) || is_pdf(&e.path))
            .take(MOST)
            .map(|e| (e.path.clone(), e.modified))
            .collect();
        // Une saisie en cours n'est pas perdue : elle attend d'être écrite ou annulée.
        if self.modified()
            || wanted.iter().map(|w| &w.0).eq(&self.paths)
                && wanted.iter().map(|w| &w.1).eq(&self.stamp)
        {
            return;
        }
        let model = self.model.take();
        let details = self.details;
        *self = Self {
            model,
            details,
            ..Default::default()
        };
        (self.paths, self.stamp) = wanted.into_iter().unzip();
        if self.paths.is_empty() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        let (paths, ctx) = (self.paths.clone(), ctx.clone());
        std::thread::spawn(move || {
            // Laisse passer une navigation rapide au clavier.
            std::thread::sleep(Duration::from_millis(120));
            let mut out = vec![];
            for path in paths {
                let fields = vault::fetch(&path).and_then(|p| read(&p));
                out.push((path, fields));
            }
            let _ = tx.send(out);
            ctx.request_repaint();
        });
    }
    fn receive(&mut self, ctx: &Context) {
        let Some(list) = self.rx.as_ref().and_then(|rx| rx.try_recv().ok()) else {
            return;
        };
        self.rx = None;
        for (path, r) in list {
            match r {
                Ok(f) => self.files.push((path, f)),
                Err(e) => self.failed.push(format!("{} · {e}", name(&path))),
            }
        }
        let Some((_, first)) = self.files.first() else {
            return;
        };
        let media = first.media;
        // Photos et musique n'ont pas les mêmes balises.
        let before = self.files.len();
        self.files.retain(|(_, f)| f.media == media);
        if self.files.len() < before {
            self.failed
                .push("Photos et musique mêlées : seul le premier type est modifiable".into());
        }
        let n = labels(media).len();
        self.touched = vec![false; n];
        self.form = (0..n)
            .map(|i| {
                let v = &self.files[0].1.form[i];
                let all = self.files.iter().all(|(_, f)| f.form[i] == *v);
                all.then(|| v.clone())
            })
            .collect();
        self.art = self.files[0].1.picture.as_ref().and_then(|data| {
            let pic = image::load_from_memory(data).ok()?.thumbnail(220, 220);
            Some(ctx.load_texture("pochette", files::pixels(pic), Default::default()))
        });
    }
}
impl Calypso {
    pub fn meta_panel(&mut self, ui: &mut Ui) {
        let mut panel = std::mem::take(&mut self.meta);
        panel.follow(self.panes[self.active].tab(), ui.ctx());
        panel.receive(ui.ctx());
        self.meta_body(ui, &mut panel);
        self.meta = panel;
    }
    fn meta_body(&mut self, ui: &mut Ui, m: &mut Panel) {
        if m.paths.is_empty() {
            ui.weak(t("Sélectionnez des photos, des vidéos ou de la musique."));
            return;
        }
        if m.rx.is_some() {
            ui.spinner();
            return;
        }
        let media = m.files.first().is_some_and(|(_, f)| f.media);
        let mut write = false;
        ui.horizontal(|ui| {
            match &m.paths[..] {
                [one] => ui.strong(name(one)),
                many => ui.strong(format!("{} fichiers", many.len())),
            };
            ui.selectable_value(&mut m.details, false, t("Modifier"));
            ui.selectable_value(&mut m.details, true, t("Toutes les balises"));
            if m.details {
                ui.add(
                    TextEdit::singleline(&mut m.filter)
                        .hint_text(t("Filtrer…"))
                        .desired_width(130.),
                );
            }
            let ready = m.modified() && !m.files.is_empty();
            write = ui
                .add_enabled(ready, Button::new(t("Écrire et vérifier")))
                .on_hover_text(t("Une copie « avant Calypso » garde chaque original."))
                .clicked();
            if ui.add_enabled(ready, Button::new(t("Annuler"))).clicked() {
                *m = Panel::default();
            }
            if !media && !m.files.is_empty() {
                ui.menu_button(t("Autres actions"), |ui| self.meta_more(ui, m));
            }
        });
        for line in m.failed.iter().take(3) {
            ui.colored_label(widgets::RED, line);
        }
        let Some((_, first)) = m.files.first() else {
            return;
        };
        ScrollArea::vertical().id_salt("balises").show(ui, |ui| {
            if m.details {
                let filter = clause::plain(&m.filter);
                let found = |l: &&String| clause::plain(l).contains(&filter);
                for line in first.details.iter().filter(found) {
                    ui.label(line);
                }
                return;
            }
            let width = ui.available_width();
            ui.horizontal_top(|ui| {
                if media {
                    ui.vertical(|ui| {
                        if let Some(t) = &m.art {
                            ui.add(egui::Image::new(t).max_size(vec2(90., 90.)));
                        } else {
                            ui.weak(t("Sans pochette"));
                        }
                        ui.menu_button(t("Pochette"), |ui| {
                            // Images voisines, et celles choisies dans l'autre volet.
                            ui.weak(t("Image de ce dossier ou choisie en face"));
                            let near = self.panes[self.active].tab();
                            let rows = near.list.rows.iter().map(|e| &e.path);
                            let other = &self.panes[1 - self.active].tab().selection.paths;
                            let mut picked = None;
                            for path in other.iter().chain(rows).filter(|p| is_art(p)).take(16) {
                                if ui.button(name(path)).clicked() {
                                    picked = Some(path.clone());
                                }
                            }
                            if let Some(path) = picked {
                                m.art = files::decode(&path, 220).ok().map(|p| {
                                    let pic = files::pixels(p);
                                    ui.ctx().load_texture("pochette", pic, Default::default())
                                });
                                m.cover = Cover::Set(path);
                            }
                            if ui.button(t("Retirer")).clicked() {
                                m.cover = Cover::Remove;
                                m.art = None;
                            }
                        });
                    });
                }
                let columns = ((width - 120.) / 330.).floor().max(1.) as usize;
                Grid::new("champs").spacing([10., 4.]).show(ui, |ui| {
                    for (i, label) in labels(media).into_iter().enumerate() {
                        ui.label(t(label));
                        let mut text = m.form[i].clone().unwrap_or_default();
                        let hint = if m.form[i].is_none() {
                            "(valeurs différentes)"
                        } else {
                            hint(label)
                        };
                        // Dans une grille, une largeur souhaitée ne suffit pas.
                        let field = TextEdit::singleline(&mut text).hint_text(hint);
                        if ui.add_sized([200., 20.], field).changed() {
                            m.form[i] = Some(text);
                            m.touched[i] = true;
                        }
                        if (i + 1) % columns == 0 {
                            ui.end_row();
                        }
                    }
                });
            });
        });
        if write {
            let mut n = 0;
            for (path, mut fields) in std::mem::take(&mut m.files) {
                for (i, value) in m.form.iter().enumerate() {
                    if m.touched[i] {
                        fields.form[i] = value.clone().unwrap_or_default();
                    }
                }
                fields.cover = m.cover.clone();
                if fields.form != fields.original || fields.cover != Cover::Keep {
                    n += 1;
                    self.enqueue(Job::Metadata(path, Box::new(fields)));
                }
            }
            self.notify(format!("Métadonnées · {n} fichier(s) à écrire"));
            let model = m.model.take();
            *m = Panel {
                model,
                ..Default::default()
            };
        }
    }
    /// Décalage des dates et copie des balises d'une photo vers d'autres.
    fn meta_more(&mut self, ui: &mut Ui, m: &mut Panel) {
        ui.strong(t("Décaler les dates de prise de vue"));
        let (mut hours, mut rest) = (m.minutes / 60, m.minutes % 60);
        ui.horizontal(|ui| {
            ui.add(DragValue::new(&mut hours).range(-8760..=8760).suffix(" h"));
            ui.add(DragValue::new(&mut rest).range(-59..=59).suffix(" min"));
        });
        m.minutes = hours * 60 + rest;
        if let Some((_, f)) = m.files.first()
            && let Ok(old) =
                chrono::NaiveDateTime::parse_from_str(&f.original[4], "%Y:%m:%d %H:%M:%S")
        {
            let new = old + chrono::Duration::minutes(m.minutes.into());
            ui.weak(format!(
                "{} → {}",
                old.format("%d/%m/%Y %H:%M"),
                new.format("%d/%m/%Y %H:%M")
            ));
        }
        let mut args = None;
        if ui
            .add_enabled(m.minutes != 0, Button::new(t("Décaler")))
            .clicked()
        {
            let n = m.minutes.abs();
            let sign = if m.minutes < 0 { '-' } else { '+' };
            args = Some(vec![
                format!("-AllDates{sign}=0:0:0 {}:{}:0", n / 60, n % 60).into(),
            ]);
        }
        ui.separator();
        if let Some(model) = &m.model {
            ui.weak(format!("Modèle : {}", name(model)));
            if ui.button(t("Copier ses balises ici")).clicked() {
                // L'orientation et la miniature appartiennent à chaque image.
                args = Some(vec![
                    "-TagsFromFile".into(),
                    model.into(),
                    "-all:all".into(),
                    "--Orientation".into(),
                    "--ThumbnailImage".into(),
                    "--ImageSize".into(),
                ]);
            }
        }
        if m.files.len() == 1 && ui.button(t("Prendre ce fichier comme modèle")).clicked() {
            m.model = Some(m.files[0].0.clone());
        }
        if let Some(args) = args {
            for (path, _) in &m.files {
                match Fields::with_args(path, args.clone()) {
                    Ok(f) => self.enqueue(Job::Metadata(path.clone(), Box::new(f))),
                    Err(e) => self.notify(format!("{} · {e}", name(path))),
                }
            }
            m.minutes = 0;
            ui.close();
        }
    }
}
const PAGE: u64 = 4096;
fn hex_page(path: &Path, page: u64) -> io::Result<(u64, String)> {
    use std::fmt::Write;
    let mut file = File::open(path)?;
    let meta = file.metadata()?;
    if !meta.is_file() {
        return Err(io::Error::other("Fichier ordinaire requis"));
    }
    let offset = page.saturating_mul(PAGE);
    file.seek(SeekFrom::Start(offset))?;
    let mut bytes = Vec::new();
    file.take(PAGE).read_to_end(&mut bytes)?;
    let mut result = String::new();
    for (i, row) in bytes.chunks(16).enumerate() {
        let _ = write!(result, "{:010X}   ", offset + 16 * i as u64);
        for b in row {
            let _ = write!(result, "{b:02X} ");
        }
        result.push_str(&"   ".repeat(16 - row.len()));
        result.push_str("  ");
        for b in row {
            result.push(if b.is_ascii_graphic() || *b == 32 {
                *b as char
            } else {
                '.'
            });
        }
        result.push('\n');
    }
    Ok((meta.len(), result))
}
pub struct Hex {
    path: PathBuf,
    page: u64,
    len: u64,
    text: String,
    rx: mpsc::Receiver<io::Result<(u64, String)>>,
}
impl Hex {
    pub fn new(path: PathBuf, page: u64, ctx: Context) -> Self {
        let (tx, rx) = mpsc::channel();
        let file = path.clone();
        std::thread::spawn(move || {
            let _ = tx.send(hex_page(&file, page));
            ctx.request_repaint();
        });
        Self {
            path,
            page,
            rx,
            len: 0,
            text: String::new(),
        }
    }
    pub fn ui(&mut self, ui: &mut Ui) -> bool {
        if let Ok(result) = self.rx.try_recv() {
            match result {
                Ok((len, s)) => {
                    self.len = len;
                    self.text = s;
                }
                Err(e) => self.text = e.to_string(),
            }
        }
        ui.set_width((ui.ctx().content_rect().width() - 86.).min(815.));
        ui.heading(format!("Hexadécimal · {}", name(&self.path)));
        let last = self.len.saturating_sub(1) / PAGE;
        let mut page = self.page + 1;
        ui.horizontal(|ui| {
            if ui
                .add_enabled(self.page > 0, Button::new(t("Précédent")))
                .clicked()
            {
                page -= 1;
            }
            ui.add(
                DragValue::new(&mut page)
                    .range(1..=last + 1)
                    .prefix("Bloc "),
            );
            ui.label(format!("/ {}   ·   {}", last + 1, size(self.len)));
            if ui
                .add_enabled(self.page < last, Button::new(t("Suivant")))
                .clicked()
            {
                page += 1;
            }
        });
        if page != self.page + 1 {
            let len = self.len;
            *self = Self::new(self.path.clone(), page - 1, ui.ctx().clone());
            self.len = len;
        }
        ScrollArea::both()
            .id_salt(self.page)
            .max_height((ui.ctx().content_rect().height() - 210.).clamp(100., 495.))
            .show(ui, |ui| {
                ui.monospace(&self.text);
            });
        ui.button(t("Fermer")).clicked()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn silence(path: &Path) {
        // Un WAV d'une seconde.
        let mut out = b"RIFF".to_vec();
        out.extend(8036u32.to_le_bytes());
        out.extend(b"WAVEfmt ");
        out.extend(16u32.to_le_bytes());
        out.extend([1, 0, 1, 0]);
        out.extend(8000u32.to_le_bytes());
        out.extend(8000u32.to_le_bytes());
        out.extend([1, 0, 8, 0]);
        out.extend(b"data");
        out.extend(8000u32.to_le_bytes());
        out.extend([128; 8000]);
        std::fs::write(path, out).unwrap();
    }
    #[test]
    fn edit_photo() {
        if Command::new("exiftool").arg("-ver").output().is_err() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("photo.jpg");
        image::RgbImage::new(12, 12).save(&path).unwrap();
        let mut data = read(&path).unwrap();
        for (i, value) in [
            (0, "Été"),
            (2, "mer; voilier"),
            (3, "4"),
            (4, "2026:07:14 23:30:00"),
            (5, "Camille"),
            (9, "Brest"),
        ] {
            data.form[i] = value.into();
        }
        data.write(&path, &Default::default()).unwrap();
        assert_eq!(read(&path).unwrap().original, data.form);
        assert!(dir.path().join("photo (avant Calypso 1).jpg").is_file());
        assert!(data.write(&path, &Default::default()).is_err());
        // Décalage, puis copie vers une autre image.
        let shift = vec!["-AllDates+=0:0:0 1:0:0".into()];
        let f = Fields::with_args(&path, shift).unwrap();
        f.write(&path, &Default::default()).unwrap();
        assert_eq!(read(&path).unwrap().original[4], "2026:07:15 00:30:00");
        let other = dir.path().join("b.jpg");
        image::RgbImage::new(20, 10).save(&other).unwrap();
        let copy = vec![
            "-TagsFromFile".into(),
            path.clone().into(),
            "-all:all".into(),
        ];
        let f = Fields::with_args(&other, copy).unwrap();
        f.write(&other, &Default::default()).unwrap();
        assert_eq!(read(&other).unwrap().original[5], "Camille");
    }
    #[test]
    fn edit_music_and_cover() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.wav");
        silence(&path);
        let art = dir.path().join("p.png");
        image::RgbImage::new(8, 8).save(&art).unwrap();
        let mut data = read(&path).unwrap();
        assert!(data.media && data.picture.is_none());
        data.form[0] = "Été".into();
        data.form[1] = "Camille".into();
        data.form[4] = "3".into();
        data.cover = Cover::Set(art);
        data.write(&path, &Default::default()).unwrap();
        let mut now = read(&path).unwrap();
        assert_eq!(now.original, data.form);
        assert!(now.picture.is_some());
        now.form[1].clear();
        now.cover = Cover::Remove;
        now.write(&path, &Default::default()).unwrap();
        let last = read(&path).unwrap();
        assert!(last.original[1].is_empty() && last.picture.is_none());
        assert_eq!(last.original[0], "Été");
    }
    #[test]
    fn hex_offset() {
        let mut f = tempfile::NamedTempFile::new().unwrap();
        use std::io::Write;
        f.write_all(&vec![0; 4096]).unwrap();
        f.write_all(b"ABC").unwrap();
        assert!(
            hex_page(f.path(), 1)
                .unwrap()
                .1
                .starts_with("0000001000   41 42 43 ")
        );
    }
}
