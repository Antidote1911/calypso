//! Formats lus par des programmes facultatifs : AVIF, HEIC, JPEG XL, PSD, RAW
//! et documents bureautiques. Images animées.
use super::*;
use eframe::egui::ColorImage;
use std::fs;
use std::io;
use std::process::{Command, Stdio};
use std::sync::OnceLock;

fn extension(path: &Path) -> String {
    path.extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
}
const RAW: [&str; 14] = [
    "cr2", "cr3", "nef", "arw", "dng", "raf", "orf", "rw2", "pef", "srw", "raw", "nrw", "sr2",
    "3fr",
];
/// Programme capable de lire cette image, s'il est installé.
pub fn tool(path: &Path) -> Option<&'static str> {
    static FOUND: OnceLock<Vec<&'static str>> = OnceLock::new();
    let own = match extension(path).as_str() {
        "avif" => "avifdec",
        "heic" | "heif" | "hif" => "heif-convert",
        "jxl" => "djxl",
        "psd" | "psb" | "xcf" | "tga" | "dds" | "jp2" | "exr" => "magick",
        e if RAW.contains(&e) => "dcraw_emu",
        _ => return None,
    };
    let found = FOUND.get_or_init(|| {
        ["avifdec", "heif-convert", "djxl", "magick", "dcraw_emu"]
            .into_iter()
            .filter(|p| linux::installed(p))
            .collect()
    });
    [own, "magick"].into_iter().find(|p| found.contains(p))
}
/// Attend la fin d'un programme, sans dépasser ce délai.
pub fn bounded(cmd: &mut Command, seconds: u64) -> io::Result<()> {
    let label = cmd.get_program().to_string_lossy().into_owned();
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| io::Error::other(format!("{label} · {e}")))?;
    let end = Instant::now() + Duration::from_secs(seconds);
    loop {
        if let Some(status) = child.try_wait()? {
            return if status.success() {
                Ok(())
            } else {
                Err(io::Error::other(format!(
                    "{label} n’a pas pu lire ce fichier"
                )))
            };
        }
        if Instant::now() > end {
            let _ = child.kill();
            child.wait()?;
            return Err(io::Error::other(format!("{label} · trop long")));
        }
        std::thread::sleep(Duration::from_millis(15));
    }
}
/// Image lisible par Calypso, effacée avec le dossier rendu.
pub fn converted(path: &Path, small: bool) -> Option<io::Result<(tempfile::TempDir, PathBuf)>> {
    let tool = tool(path)?;
    Some((|| {
        let dir = tempfile::Builder::new()
            .prefix("calypso-image-")
            .tempdir()?;
        // Un nom choisi ici : ni tiret initial, ni motif à interpréter.
        let input = dir.path().join(format!("in.{}", extension(path)));
        std::os::unix::fs::symlink(path.canonicalize()?, &input)?;
        let mut out = dir.path().join("out.png");
        let mut cmd = Command::new(tool);
        cmd.current_dir(dir.path());
        match tool {
            "dcraw_emu" => {
                cmd.args(["-w", "-T"]);
                if small {
                    cmd.arg("-h");
                }
                cmd.arg(&input);
                out = dir.path().join(format!("in.{}.tiff", extension(path)));
            }
            "magick" => {
                let mut first = input.clone().into_os_string();
                first.push("[0]");
                cmd.args(["-limit", "memory", "1GiB"])
                    .arg(first)
                    .args(["-auto-orient", "-depth", "8"])
                    .arg(&out);
            }
            _ => {
                cmd.arg(&input).arg(&out);
            }
        }
        bounded(&mut cmd, 45)?;
        if !out.is_file() {
            // heif-convert numérote quand le fichier contient plusieurs images.
            out = fs::read_dir(dir.path())?
                .filter_map(Result::ok)
                .map(|e| e.path())
                .filter(|p| extension(p) == "png")
                .min()
                .ok_or_else(|| io::Error::other("Aucune image obtenue"))?;
        }
        Ok((dir, out))
    })())
}

/// Images d'une animation et leur durée. Rien pour une image fixe.
pub fn frames(path: &Path) -> Option<Vec<(ColorImage, Duration)>> {
    use image::AnimationDecoder;
    use image::codecs::{gif::GifDecoder, png::PngDecoder, webp::WebPDecoder};
    const PIXELS: usize = 64 * 1024 * 1024;
    let open = || fs::File::open(path).ok().map(io::BufReader::new);
    let list = match extension(path).as_str() {
        "gif" => GifDecoder::new(open()?).ok()?.into_frames(),
        "webp" => {
            let d = WebPDecoder::new(open()?).ok()?;
            if !d.has_animation() {
                return None;
            }
            d.into_frames()
        }
        "png" => {
            let d = PngDecoder::new(open()?).ok()?;
            if !d.is_apng().ok()? {
                return None;
            }
            d.apng().ok()?.into_frames()
        }
        _ => return None,
    };
    let mut out = vec![];
    let mut total = 0;
    for frame in list.take(1000) {
        let Ok(frame) = frame else { break };
        let (n, d) = frame.delay().numer_denom_ms();
        // Les navigateurs ralentissent aussi les durées presque nulles.
        let ms = n / d.max(1);
        let delay = Duration::from_millis(if ms < 20 { 100 } else { ms.into() });
        let pic = frame.into_buffer();
        total += pic.width() as usize * pic.height() as usize;
        if total > PIXELS {
            break;
        }
        let size = [pic.width() as usize, pic.height() as usize];
        out.push((
            ColorImage::from_rgba_unmultiplied(size, pic.as_raw()),
            delay,
        ));
    }
    (out.len() > 1).then_some(out)
}

pub fn is_office(path: &Path) -> bool {
    static FOUND: OnceLock<bool> = OnceLock::new();
    matches!(
        extension(path).as_str(),
        "doc"
            | "docx"
            | "odt"
            | "ott"
            | "rtf"
            | "xls"
            | "xlsx"
            | "ods"
            | "ppt"
            | "pptx"
            | "odp"
            | "odg"
            | "wps"
    ) && *FOUND.get_or_init(|| linux::installed("soffice"))
}
/// Document converti en PDF par LibreOffice, gardé pour la session.
pub fn office(path: &Path) -> io::Result<PathBuf> {
    let meta = path.metadata()?;
    let mark = blake3::hash(format!("{path:?}{}{:?}", meta.len(), meta.modified()).as_bytes());
    let done = vault::session()?.join(format!("{}.pdf", &mark.to_hex()[..24]));
    if done.exists() {
        return Ok(done);
    }
    let dir = tempfile::tempdir_in(vault::session()?)?;
    let input = dir.path().join(format!("document.{}", extension(path)));
    fs::copy(path, &input)?;
    // Un profil à part : LibreOffice peut déjà être ouvert.
    let profile = linux::uri_list(&[dir.path().join("profil")]);
    let mut cmd = Command::new("soffice");
    cmd.arg(format!("-env:UserInstallation={}", profile.trim()))
        .args([
            "--headless",
            "--norestore",
            "--convert-to",
            "pdf",
            "--outdir",
        ])
        .arg(dir.path())
        .arg(&input);
    bounded(&mut cmd, 60)?;
    fs::rename(dir.path().join("document.pdf"), &done)
        .map_err(|_| io::Error::other("LibreOffice n’a pas pu convertir ce document"))?;
    Ok(done)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn animations_and_foreign_images_are_read() {
        let dir = tempfile::tempdir().unwrap();
        let gif = dir.path().join("a.gif");
        {
            let file = fs::File::create(&gif).unwrap();
            let mut out = image::codecs::gif::GifEncoder::new(file);
            for i in 0..3 {
                let pic = image::RgbaImage::from_pixel(4, 3, image::Rgba([i * 80, 0, 0, 255]));
                let delay = image::Delay::from_numer_denom_ms(50, 1);
                out.encode_frame(image::Frame::from_parts(pic, 0, 0, delay))
                    .unwrap();
            }
        }
        let list = frames(&gif).unwrap();
        assert_eq!((list.len(), list[1].1), (3, Duration::from_millis(50)));
        let png = dir.path().join("-b.png");
        image::RgbaImage::from_pixel(20, 10, image::Rgba([9, 200, 9, 255]))
            .save(&png)
            .unwrap();
        assert!(frames(&png).is_none());
        for (maker, ext) in [("avifenc", "avif"), ("cjxl", "jxl"), ("magick", "psd")] {
            if !linux::installed(maker) {
                continue;
            }
            let to = dir.path().join(format!("x y.{ext}"));
            bounded(
                Command::new(maker)
                    .arg(dir.path().join("./-b.png"))
                    .arg(&to),
                20,
            )
            .unwrap();
            if tool(&to).is_some() {
                let pic = decode(&to, 100).unwrap();
                assert_eq!((pic.width(), pic.height()), (20, 10), "{ext}");
            }
        }
    }
}
