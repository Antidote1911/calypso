//! Miniatures partagées avec les autres applications, selon la norme
//! freedesktop : `~/.cache/thumbnails/{normal,large}/<md5 de l'adresse>.png`.
use super::*;
use eframe::egui::ColorImage;
use std::io::{BufReader, BufWriter};
use std::os::unix::fs::{DirBuilderExt, MetadataExt};

pub fn md5(data: &[u8]) -> String {
    const S: [[u32; 4]; 4] = [
        [7, 12, 17, 22],
        [5, 9, 14, 20],
        [4, 11, 16, 23],
        [6, 10, 15, 21],
    ];
    let mut state = [0x67452301u32, 0xefcdab89, 0x98badcfe, 0x10325476];
    let mut data = data.to_vec();
    let bits = (data.len() as u64).wrapping_mul(8);
    data.push(0x80);
    while data.len() % 64 != 56 {
        data.push(0);
    }
    data.extend(bits.to_le_bytes());
    for chunk in data.as_chunks::<64>().0 {
        let word = |g: usize| u32::from_le_bytes(chunk[g * 4..g * 4 + 4].try_into().unwrap());
        let [mut a, mut b, mut c, mut d] = state;
        for i in 0..64 {
            let (f, g) = match i / 16 {
                0 => ((b & c) | (!b & d), i),
                1 => ((d & b) | (!d & c), (5 * i + 1) % 16),
                2 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | !d), (7 * i) % 16),
            };
            let k = ((i as f64 + 1.).sin().abs() * 4_294_967_296.) as u32;
            let sum = a.wrapping_add(f).wrapping_add(k).wrapping_add(word(g));
            (a, d, c) = (d, c, b);
            b = b.wrapping_add(sum.rotate_left(S[i / 16][i % 4]));
        }
        for (s, v) in state.iter_mut().zip([a, b, c, d]) {
            *s = s.wrapping_add(v);
        }
    }
    state
        .iter()
        .flat_map(|s| s.to_le_bytes())
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Classe de la norme : dossier et plus grand côté.
fn class(edge: usize) -> (&'static str, usize) {
    if edge <= 128 {
        ("normal", 128)
    } else {
        ("large", 256)
    }
}
struct Slot {
    file: PathBuf,
    uri: String,
    time: String,
}
/// Adresse écrite comme le font GLib et les autres gestionnaires de fichiers :
/// l'empreinte en dépend.
fn address(path: &Path) -> String {
    use std::os::unix::ffi::OsStrExt;
    let mut out = String::from("file://");
    for &b in path.as_os_str().as_bytes() {
        if b.is_ascii_alphanumeric() || b"/-._~!$&'()*+,:=@".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}
fn slot(root: &Path, path: &Path, edge: usize) -> Option<Slot> {
    // Une miniature n'a pas de miniature.
    if !path.is_absolute() || path.starts_with(root) {
        return None;
    }
    let time = path.metadata().ok()?.mtime().to_string();
    let uri = address(path);
    let file = root
        .join(class(edge).0)
        .join(format!("{}.png", md5(uri.as_bytes())));
    Some(Slot { file, uri, time })
}
fn read(root: &Path, path: &Path, edge: usize) -> Option<ColorImage> {
    let slot = slot(root, path, edge)?;
    let file = std::fs::File::open(&slot.file).ok()?;
    let mut decoder = png::Decoder::new(BufReader::new(file));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().ok()?;
    let info = reader.info();
    if info.width > 1024 || info.height > 1024 {
        return None;
    }
    let field = |key: &str| {
        info.uncompressed_latin1_text
            .iter()
            .find(|t| t.keyword == key)
            .map(|t| t.text.as_str())
    };
    // Le fichier a changé depuis, ou deux adresses ont la même empreinte.
    if field("Thumb::MTime") != Some(slot.time.as_str())
        || field("Thumb::URI").is_some_and(|u| u != slot.uri)
    {
        return None;
    }
    let mut raw = vec![0; reader.output_buffer_size()?];
    let frame = reader.next_frame(&mut raw).ok()?;
    let raw = &raw[..frame.buffer_size()];
    let size = [frame.width as usize, frame.height as usize];
    Some(match frame.color_type {
        png::ColorType::Rgba => ColorImage::from_rgba_unmultiplied(size, raw),
        png::ColorType::Rgb => ColorImage::from_rgb(size, raw),
        png::ColorType::Grayscale => ColorImage::from_gray(size, raw),
        _ => return None,
    })
}
fn write(root: &Path, path: &Path, edge: usize, pic: &ColorImage) -> Option<()> {
    let slot = slot(root, path, edge)?;
    let folder = slot.file.parent()?;
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(folder)
        .ok()?;
    // `NamedTempFile` crée le fichier en 0600, comme le demande la norme.
    let mut tmp = tempfile::NamedTempFile::new_in(folder).ok()?;
    let [w, h] = pic.resolution();
    {
        let mut encoder = png::Encoder::new(BufWriter::new(tmp.as_file_mut()), w as u32, h as u32);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.add_text_chunk("Thumb::URI".into(), slot.uri).ok()?;
        encoder
            .add_text_chunk("Thumb::MTime".into(), slot.time)
            .ok()?;
        encoder
            .add_text_chunk("Software".into(), "Calypso".into())
            .ok()?;
        let raw: Vec<u8> = pic
            .pixels()
            .iter()
            .flat_map(|p| p.to_srgba_unmultiplied())
            .collect();
        let mut writer = encoder.write_header().ok()?;
        writer.write_image_data(&raw).ok()?;
        writer.finish().ok()?;
    }
    tmp.persist(&slot.file).ok()?;
    Some(())
}
fn produce(path: &Path, edge: usize) -> Option<ColorImage> {
    if is_pdf(path) {
        video::pdf_page(path, edge).ok()
    } else if video::is_video(path) || path.extension().is_none() {
        video::poster(path, edge).ok()
    } else {
        picture(path, edge as u32).ok()
    }
}
/// Miniature d'un fichier, tirée du cache quand elle est à jour.
pub fn load(path: &Path, edge: usize, shared: bool) -> Option<ColorImage> {
    let root = dirs::cache_dir()
        .filter(|_| shared)
        .map(|d| d.join("thumbnails"));
    load_in(root.as_deref(), path, edge)
}
fn load_in(root: Option<&Path>, path: &Path, edge: usize) -> Option<ColorImage> {
    if !path.is_file() {
        return None;
    }
    let edge = class(edge).1;
    if let Some(root) = root
        && let Some(pic) = read(root, path, edge)
    {
        return Some(pic);
    }
    let pic = produce(path, edge)?;
    // Une petite image se relit aussi vite que sa miniature.
    if let Some(root) = root
        && pic.resolution().into_iter().max() == Some(edge)
    {
        write(root, path, edge, &pic);
    }
    Some(pic)
}

/// Aperçu d'un dossier : sa pochette, ou ses quatre premières images.
pub fn folder(path: &Path, edge: usize, shared: bool) -> Option<ColorImage> {
    let mut images: Vec<(bool, String, PathBuf)> = std::fs::read_dir(path)
        .ok()?
        .flatten()
        .take(4000)
        .map(|e| e.path())
        .filter(|p| is_image(p))
        .map(|p| {
            let stem = p.file_stem().unwrap_or_default().to_string_lossy();
            let stem = stem.to_lowercase();
            let cover = ["cover", "folder", ".folder", "front", "pochette"].contains(&&*stem);
            (cover, name(&p).to_lowercase(), p)
        })
        .collect();
    images.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| columns::natural(&a.1, &b.1)));
    let count = if images.first()?.0 { 1 } else { 4 };
    let pics: Vec<_> = images
        .iter()
        .take(12)
        .filter_map(|(_, _, p)| load(p, 128, shared))
        .take(count)
        .collect();
    compose(&pics, edge)
}
/// Assemble une, deux ou quatre images dans un cadre 4:3.
fn compose(pics: &[ColorImage], edge: usize) -> Option<ColorImage> {
    if pics.is_empty() {
        return None;
    }
    let (w, h) = (edge, edge * 3 / 4);
    let mut out = vec![Color32::TRANSPARENT; w * h];
    let (across, down) = match pics.len() {
        1 => (1, 1),
        2 => (2, 1),
        _ => (2, 2),
    };
    let gap = 2;
    let (cw, ch) = (
        (w - gap * (across - 1)) / across,
        (h - gap * (down - 1)) / down,
    );
    for (n, pic) in pics.iter().take(across * down).enumerate() {
        let (left, top) = ((n % across) * (cw + gap), (n / across) * (ch + gap));
        let [pw, ph] = pic.resolution();
        // Remplit la case en rognant ce qui dépasse.
        let scale = (pw as f32 / cw as f32).min(ph as f32 / ch as f32);
        let (dx, dy) = (
            (pw as f32 - cw as f32 * scale) / 2.,
            (ph as f32 - ch as f32 * scale) / 2.,
        );
        for y in 0..ch {
            for x in 0..cw {
                let sx = ((x as f32 + 0.5) * scale + dx) as usize;
                let sy = ((y as f32 + 0.5) * scale + dy) as usize;
                out[(top + y) * w + left + x] = pic.pixels()[sy.min(ph - 1) * pw + sx.min(pw - 1)];
            }
        }
    }
    Some(ColorImage::new([w, h], out))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn md5_matches_the_reference_values() {
        assert_eq!(md5(b""), "d41d8cd98f00b204e9800998ecf8427e");
        assert_eq!(md5(b"abc"), "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(
            md5(
                b"12345678901234567890123456789012345678901234567890123456789012345678901234567890"
            ),
            "57edf4a22be3c955ac49da2e2107b67a"
        );
        // Exemple donné par la norme.
        assert_eq!(
            md5(b"file:///home/jens/photos/me.png"),
            "c6ee772d9e49320e97ec29a7eb5b1697"
        );
    }
    #[test]
    fn stale_or_small_pictures_are_not_reused() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("cache");
        let path = dir.path().join("été 1.png");
        image::RgbaImage::from_pixel(600, 300, image::Rgba([10, 200, 30, 255]))
            .save(&path)
            .unwrap();
        let pic = load_in(Some(&root), &path, 100).unwrap();
        assert_eq!(pic.resolution(), [128, 64]);
        let slot = slot(&root, &path, 100).unwrap();
        assert!(slot.uri.ends_with("%C3%A9t%C3%A9%201.png"), "{}", slot.uri);
        assert!(slot.file.starts_with(root.join("normal")));
        assert_eq!(slot.file.metadata().unwrap().mode() & 0o777, 0o600);
        let again = read(&root, &path, 128).unwrap();
        assert_eq!(again.pixels()[70], pic.pixels()[70]);
        assert!(read(&root, &path, 256).is_none());
        // Le contenu change de date : la miniature ne vaut plus rien.
        let file = std::fs::File::options().write(true).open(&path).unwrap();
        file.set_modified(std::time::SystemTime::UNIX_EPOCH)
            .unwrap();
        assert!(read(&root, &path, 128).is_none());
        // Relevé avec `gio info`.
        let odd = "/a!\"#$%&'()*+,;:=@[]{}|^`~_é <>?\\z";
        assert_eq!(
            address(Path::new(odd)),
            "file:///a!%22%23$%25&'()*+,%3B:=@%5B%5D%7B%7D%7C%5E%60~_%C3%A9%20%3C%3E%3F%5Cz"
        );
        let small = dir.path().join("petite.png");
        image::RgbImage::new(20, 20).save(&small).unwrap();
        assert!(load_in(Some(&root), &small, 128).is_some());
        assert!(!super::slot(&root, &small, 128).unwrap().file.exists());
        assert!(super::slot(&root, &slot.file, 128).is_none());
    }
    #[test]
    fn folder_previews_use_the_cover_or_several_pictures() {
        let dir = tempfile::tempdir().unwrap();
        assert!(folder(dir.path(), 128, false).is_none());
        for (n, color) in [("b.png", [255, 0, 0]), ("a.png", [0, 255, 0])] {
            image::RgbImage::from_pixel(40, 20, image::Rgb(color))
                .save(dir.path().join(n))
                .unwrap();
        }
        let pic = folder(dir.path(), 128, false).unwrap();
        assert_eq!(pic.resolution(), [128, 96]);
        assert_eq!(pic.pixels()[0], Color32::from_rgb(0, 255, 0));
        assert_eq!(pic.pixels()[127], Color32::from_rgb(255, 0, 0));
        image::RgbImage::from_pixel(9, 9, image::Rgb([0, 0, 255]))
            .save(dir.path().join("Cover.png"))
            .unwrap();
        let pic = folder(dir.path(), 128, false).unwrap();
        assert!(
            pic.pixels()
                .iter()
                .all(|p| *p == Color32::from_rgb(0, 0, 255))
        );
    }
}
