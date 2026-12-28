use crate::{files::rename_new, jobs::Progress};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::Relaxed;
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

fn parent(path: &Path) -> io::Result<&Path> {
    path.parent()
        .ok_or_else(|| io::Error::other("Chemin invalide"))
}
pub(super) fn staging(path: &Path) -> io::Result<tempfile::TempDir> {
    if path.symlink_metadata().is_ok() {
        return Err(io::Error::other("Ce nom est déjà utilisé."));
    }
    tempfile::Builder::new()
        .prefix(".calypso-")
        .tempdir_in(parent(path)?)
}
/// Réglages de création.
#[derive(Clone, Debug, Default)]
pub struct Options {
    pub pass: String,
    /// De 0 (sans compression) à 9.
    pub level: Option<u8>,
    /// Taille d'un volume en Mio, 0 pour un seul fichier.
    pub volume: u32,
    /// Commentaire ZIP.
    pub comment: String,
}
pub fn zip_options(meta: Option<&fs::Metadata>, level: Option<u8>) -> SimpleFileOptions {
    use std::os::unix::fs::PermissionsExt;
    let mut o = SimpleFileOptions::default()
        .large_file(meta.is_some_and(|m| m.len() >= u64::from(u32::MAX)));
    o = match level {
        Some(0) => o.compression_method(zip::CompressionMethod::Stored),
        level => o.compression_level(level.map(i64::from)),
    };
    let time = meta
        .and_then(|m| m.modified().ok())
        .unwrap_or_else(std::time::SystemTime::now);
    let local = chrono::DateTime::<chrono::Local>::from(time).naive_local();
    if let Ok(t) = zip::DateTime::try_from(local) {
        o = o.last_modified_time(t);
    }
    match meta {
        Some(m) => o.unix_permissions(m.permissions().mode() & 0o777),
        None => o,
    }
}
/// Compression d'un TAR selon le nom du fichier.
pub enum Packer {
    Plain(File),
    Gz(flate2::write::GzEncoder<File>),
    Xz(liblzma::write::XzEncoder<File>),
    Bz(bzip2::write::BzEncoder<File>),
    Zst(zstd::stream::write::Encoder<'static, File>),
}
impl Packer {
    pub fn new(file: File, suffix: Option<&str>, level: Option<u8>) -> io::Result<Self> {
        let n = u32::from(level.unwrap_or(6).min(9));
        Ok(match suffix {
            Some(".tar") => Self::Plain(file),
            Some(".tar.gz" | ".tgz") => Self::Gz(flate2::write::GzEncoder::new(
                file,
                flate2::Compression::new(n),
            )),
            Some(".tar.xz" | ".txz") => Self::Xz(liblzma::write::XzEncoder::new(file, n)),
            Some(".tar.bz2" | ".tbz2") => Self::Bz(bzip2::write::BzEncoder::new(
                file,
                bzip2::Compression::new(n.max(1)),
            )),
            Some(".tar.zst" | ".tzst") => Self::Zst(zstd::stream::write::Encoder::new(
                file,
                // Zstandard compte jusqu'à 19 ; 3 est son réglage habituel.
                level.map_or(3, |l| i32::from(l.min(9)) * 2 + 1),
            )?),
            _ => return Err(io::Error::other("Format d’archive inconnu")),
        })
    }
    pub fn finish(self) -> io::Result<File> {
        match self {
            Self::Plain(f) => Ok(f),
            Self::Gz(e) => e.finish(),
            Self::Xz(e) => e.finish(),
            Self::Bz(e) => e.finish(),
            Self::Zst(e) => e.finish(),
        }
    }
}
impl Write for Packer {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        match self {
            Self::Plain(w) => w.write(buf),
            Self::Gz(w) => w.write(buf),
            Self::Xz(w) => w.write(buf),
            Self::Bz(w) => w.write(buf),
            Self::Zst(w) => w.write(buf),
        }
    }
    fn flush(&mut self) -> io::Result<()> {
        match self {
            Self::Plain(w) => w.flush(),
            Self::Gz(w) => w.flush(),
            Self::Xz(w) => w.flush(),
            Self::Bz(w) => w.flush(),
            Self::Zst(w) => w.flush(),
        }
    }
}
pub fn create(paths: &[PathBuf], dest: &Path, options: &Options, p: &Progress) -> io::Result<()> {
    if paths.iter().any(|a| crate::vault::inside(a)) {
        return Err(io::Error::other(
            "Extrayez d’abord ces éléments de leur archive",
        ));
    }
    let kind = suffix(dest);
    if kind == Some(".rar") {
        return crate::packed::rar(paths, dest, options, p);
    }
    if kind == Some(".7z")
        || kind == Some(".zip") && (!options.pass.is_empty() || options.volume > 0)
    {
        return crate::packed::create(paths, dest, options, p);
    }
    let dir = staging(dest)?;
    let tmp = dir.path().join("archive");
    if kind != Some(".zip") {
        let output = Packer::new(File::create_new(&tmp)?, kind, options.level)?;
        pack_tar(output, paths, dir.path(), p)?
            .finish()?
            .sync_all()?;
        return rename_new(&tmp, dest);
    }
    let mut zip = ZipWriter::new(File::create_new(&tmp)?);
    if !options.comment.is_empty() {
        zip.set_comment(options.comment.clone());
    }
    let mut names = std::collections::BTreeSet::new();
    p.count.store(paths.len(), Relaxed);
    for root in paths {
        let base = parent(root)?;
        if root.symlink_metadata()?.is_dir()
            && dir.path().canonicalize()?.starts_with(root.canonicalize()?)
        {
            return Err(io::Error::other(
                "L’archive doit être créée en dehors du dossier à compresser.",
            ));
        }
        for item in walkdir::WalkDir::new(root).follow_root_links(false) {
            let item = item?;
            p.start(item.path())?;
            let relative = item
                .path()
                .strip_prefix(base)
                .map_err(io::Error::other)?
                .to_str()
                .ok_or_else(|| io::Error::other("Nom non UTF-8"))?;
            if !names.insert(relative.to_owned()) || relative.contains('\\') {
                return Err(io::Error::other("Nom ambigu ou en double dans l’archive."));
            }
            let meta = item.metadata()?;
            let look = zip_options(Some(&meta), options.level);
            if item.file_type().is_dir() {
                zip.add_directory(relative, look)?;
            } else if item.file_type().is_file() {
                zip.start_file(relative, look)?;
                p.stream(&mut File::open(item.path())?, &mut zip)?;
            } else {
                return Err(io::Error::other(
                    "Liens symboliques et fichiers spéciaux exclus du format ZIP.",
                ));
            }
        }
        p.done.fetch_add(1, Relaxed);
    }
    zip.finish()?.sync_all()?;
    rename_new(&tmp, dest)
}
/// Sort de l'archive ce que `place` accepte, au chemin qu'il indique.
pub type Place<'a> = dyn Fn(&Path) -> Option<PathBuf> + 'a;
fn settle(file: &Path, mode: Option<u32>, time: Option<std::time::SystemTime>) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    if let Some(t) = time {
        File::options().write(true).open(file)?.set_modified(t)?;
    }
    if let Some(m) = mode {
        // Jamais d'exécution sous une autre identité, et toujours lisible.
        fs::set_permissions(file, fs::Permissions::from_mode(m & 0o777 | 0o600))?;
    }
    Ok(())
}
pub fn zip_time(t: Option<zip::DateTime>) -> Option<std::time::SystemTime> {
    let naive = chrono::NaiveDateTime::try_from(t?).ok()?;
    naive
        .and_local_timezone(chrono::Local)
        .earliest()
        .map(Into::into)
}
pub fn spill_zip(path: &Path, place: &Place, p: &Progress) -> io::Result<()> {
    let mut archive = ZipArchive::new(File::open(path)?)?;
    p.count.store(archive.len(), Relaxed);
    let mut total = 0u64;
    let limit = 16u64 * 1024 * 1024 * 1024;
    for i in 0..archive.len() {
        let (relative, link) = {
            let item = archive.by_index_raw(i)?;
            let relative = item
                .enclosed_name()
                .filter(|v| {
                    v.components()
                        .all(|c| matches!(c, std::path::Component::Normal(_)))
                })
                .ok_or_else(|| io::Error::other("Chemin ZIP invalide"))?;
            (relative, item.is_symlink() || item.name().contains('\\'))
        };
        let Some(output) = place(&relative) else {
            continue;
        };
        if link {
            return Err(io::Error::other("Lien ou chemin ambigu dans l’archive"));
        }
        let mut item = archive.by_index(i)?;
        p.start(&output)?;
        total = total.saturating_add(item.size());
        if total > limit {
            return Err(io::Error::other("Extraction limitée à 16 Gio"));
        }
        if item.is_dir() {
            fs::create_dir_all(&output)?;
        } else {
            fs::create_dir_all(parent(&output)?)?;
            let mut file = File::create_new(&output)?;
            let expected = item.size();
            p.stream(&mut item.by_ref().take(expected + 1), &mut file)?;
            if file.metadata()?.len() != expected {
                return Err(io::Error::other("Taille ZIP incohérente"));
            }
            drop(file);
            settle(&output, item.unix_mode(), zip_time(item.last_modified()))?;
        }
        p.done.fetch_add(1, Relaxed);
    }
    Ok(())
}
#[cfg(test)]
pub fn extract(path: &Path, dest: &Path, p: &Progress) -> io::Result<()> {
    crate::packed::unpack(path, dest, "", None, p)
}
pub fn listing(path: &Path) -> io::Result<String> {
    let entries = crate::packed::catalog(path, "")?;
    let mut lines = format!("{} entrées\n\n", entries.len());
    for e in entries.iter().take(500) {
        lines.push_str(&format!(
            "{:>10}   {}\n",
            crate::files::size(e.bytes),
            e.path
                .to_string_lossy()
                .chars()
                .take(240)
                .collect::<String>()
        ));
    }
    if entries.len() > 500 {
        lines.push_str("…\n");
    }
    Ok(lines)
}
pub fn export(data: &str, dest: &Path) -> io::Result<()> {
    let dir = staging(dest)?;
    let tmp = dir.path().join("export");
    File::create_new(&tmp)?.write_all(data.as_bytes())?;
    rename_new(&tmp, dest)
}
pub fn csv(rows: impl Iterator<Item = String>) -> String {
    rows.map(|s| {
        let prefix = if s.starts_with(['=', '+', '-', '@', '\t', '\r', '\n']) {
            "'"
        } else {
            ""
        };
        format!("\"{prefix}{}\"", s.replace('"', "\"\""))
    })
    .collect::<Vec<_>>()
    .join(";")
        + "\r\n"
}
pub const SUFFIXES: [&str; 17] = [
    ".7z.001", ".zip.001", ".zip", ".tar.gz", ".tar.xz", ".tar.zst", ".tar.bz2", ".tar", ".tgz",
    ".txz", ".tzst", ".tbz2", ".7z", ".rar", ".iso", ".cbz", ".cbr",
];
pub fn suffix(path: &Path) -> Option<&'static str> {
    let file = path.file_name()?.as_encoded_bytes();
    let found = SUFFIXES.into_iter().find(|s| {
        file.len() > s.len() && file[file.len() - s.len()..].eq_ignore_ascii_case(s.as_bytes())
    })?;
    // Bandes dessinées : le même format sous un autre nom.
    Some(match found {
        ".cbz" => ".zip",
        ".cbr" => ".rar",
        other => other,
    })
}

struct TarSource<'a>(File, &'a Progress);
impl Read for TarSource<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.1.check()?;
        let n = self.0.read(buf)?;
        self.1.bytes.fetch_add(n as u64, Relaxed);
        Ok(n)
    }
}
fn pack_tar<W: Write>(output: W, paths: &[PathBuf], stage: &Path, p: &Progress) -> io::Result<W> {
    let mut tar = tar::Builder::new(output);
    tar.follow_symlinks(false);
    let mut names = std::collections::BTreeSet::new();
    p.count.store(paths.len(), Relaxed);
    for root in paths {
        let base = parent(root)?;
        if root.symlink_metadata()?.is_dir()
            && stage.canonicalize()?.starts_with(root.canonicalize()?)
        {
            return Err(io::Error::other(
                "L’archive doit rester hors du dossier à compresser.",
            ));
        }
        for item in walkdir::WalkDir::new(root).follow_root_links(false) {
            let item = item?;
            let src = item.path();
            p.start(src)?;
            let relative = src.strip_prefix(base).map_err(io::Error::other)?;
            if !names.insert(relative.to_owned()) {
                return Err(io::Error::other("Nom en double dans l’archive."));
            }
            if item.file_type().is_dir() {
                tar.append_dir(relative, src)?;
            } else if item.file_type().is_file() {
                tar_file(&mut tar, src, relative, p)?;
            } else {
                return Err(io::Error::other(
                    "Lien ou fichier spécial dans la sélection.",
                ));
            }
        }
        p.done.fetch_add(1, Relaxed);
    }
    tar.into_inner()
}
pub fn tar_file<W: Write>(
    tar: &mut tar::Builder<W>,
    src: &Path,
    at: &Path,
    p: &Progress,
) -> io::Result<()> {
    let file = File::open(src)?;
    let mut header = tar::Header::new_gnu();
    let meta = file.metadata()?;
    header.set_metadata(&meta);
    header.set_cksum();
    tar.append_data(&mut header, at, TarSource(file, p).take(meta.len()))?;
    if src.metadata()?.modified()? != meta.modified()? {
        return Err(io::Error::other("Source modifiée pendant la compression"));
    }
    Ok(())
}
pub(super) fn tar_input(path: &Path) -> io::Result<tar::Archive<Box<dyn Read>>> {
    tar_as(path, suffix(path))
}
pub(super) fn tar_as(path: &Path, suffix: Option<&str>) -> io::Result<tar::Archive<Box<dyn Read>>> {
    let file = File::open(path)?;
    let input: Box<dyn Read> = match suffix {
        Some(".tar.gz" | ".tgz") => Box::new(flate2::read::GzDecoder::new(file)),
        Some(".tar.xz" | ".txz") => Box::new(liblzma::read::XzDecoder::new(file)),
        Some(".tar.bz2" | ".tbz2") => Box::new(bzip2::read::BzDecoder::new(file)),
        Some(".tar.zst" | ".tzst") => Box::new(zstd::stream::read::Decoder::new(file)?),
        _ => Box::new(file),
    };
    Ok(tar::Archive::new(input))
}
pub fn spill_tar(path: &Path, place: &Place, p: &Progress) -> io::Result<()> {
    let mut tar = tar_input(path)?;
    let mut total = 0u64;
    for entry in tar.entries()? {
        let mut entry = entry?;
        let relative = entry.path()?;
        if relative.components().any(|c| {
            !matches!(
                c,
                std::path::Component::Normal(_) | std::path::Component::CurDir
            )
        }) {
            return Err(io::Error::other("Chemin TAR invalide"));
        }
        let Some(output) = place(&crate::packed::tidy(&relative)) else {
            continue;
        };
        p.start(&output)?;
        let kind = entry.header().entry_type();
        let size = entry.size();
        total = total.saturating_add(size);
        if total > 16 * 1024 * 1024 * 1024 {
            return Err(io::Error::other("Extraction limitée à 16 Gio"));
        }
        if kind.is_dir() {
            fs::create_dir_all(&output)?;
        } else if kind.is_file() {
            fs::create_dir_all(parent(&output)?)?;
            let mut file = File::create_new(&output)?;
            p.stream(&mut entry, &mut file)?;
            if file.metadata()?.len() != size {
                return Err(io::Error::other("Archive TAR incomplète"));
            }
            drop(file);
            let time = entry
                .header()
                .mtime()
                .ok()
                .map(|s| std::time::UNIX_EPOCH + std::time::Duration::from_secs(s));
            settle(&output, entry.header().mode().ok(), time)?;
        } else {
            return Err(io::Error::other("Lien ou fichier spécial dans l’archive."));
        }
        p.done.fetch_add(1, Relaxed);
    }
    // Drain the gzip footer so its integrity check is completed before publishing.
    let mut input = tar.into_inner();
    let mut remaining = 0u64;
    let mut buffer = [0; 8192];
    loop {
        p.check()?;
        let n = input.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        remaining += n as u64;
        if remaining > 16 * 1024 * 1024 || buffer[..n].iter().any(|&v| v != 0) {
            return Err(io::Error::other("Données inattendues après la fin du TAR"));
        }
    }
    Ok(())
}
