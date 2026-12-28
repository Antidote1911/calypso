//! The external decoder never chooses an output path. Members are streamed
//! individually into a new private directory and published only on success.
use super::*;
use jobs::Progress;
use lang::t;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::Ordering::Relaxed;
const MAX: u64 = 16 * 1024 * 1024 * 1024;
pub struct Member {
    pub path: PathBuf,
    pub bytes: u64,
    pub dir: bool,
    pub link: bool,
    pub modified: Option<std::time::SystemTime>,
    pub mode: Option<u32>,
    crc: Option<u32>,
}
/// Chemin sans « . » ni barre finale.
pub fn tidy(path: &Path) -> PathBuf {
    path.components()
        .filter(|c| matches!(c, std::path::Component::Normal(_)))
        .collect()
}
pub fn seven(cmd: &mut Command, pass: &str) -> io::Result<Child> {
    if pass.contains(['\r', '\n', '\0']) {
        return Err(io::Error::other("Mot de passe invalide"));
    }
    let mut child = cmd
        .env("LC_ALL", "C.UTF-8")
        .stdin(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| io::Error::other(format!("7z · {e}")))?;
    let mut input = child.stdin.take().unwrap();
    if !pass.is_empty() {
        // p7zip peut demander le secret à l’ouverture, puis deux fois à l’ajout.
        let _ = writeln!(input, "{pass}\n{pass}\n{pass}");
    }
    Ok(child)
}
fn finish(mut c: Child, res: io::Result<()>) -> io::Result<()> {
    if res.is_err() {
        let _ = c.kill();
    }
    let status = c.wait()?;
    res?;
    if !status.success() {
        return Err(io::Error::other(
            "7-Zip a échoué. Vérifiez le format, l’intégrité et le mot de passe.",
        ));
    }
    Ok(())
}
pub fn create(
    paths: &[PathBuf],
    dest: &Path,
    options: &archives::Options,
    p: &Progress,
) -> io::Result<()> {
    let pass = &options.pass;
    let base = paths
        .first()
        .and_then(|a| a.parent())
        .ok_or_else(|| io::Error::other("Aucune source"))?;
    let staging = archives::staging(dest)?;
    let tmp = staging
        .path()
        .join(if archives::suffix(dest) == Some(".zip") {
            "archive.zip"
        } else {
            "archive.7z"
        });
    let mut cmd = Command::new("7z");
    cmd.current_dir(base)
        .args(["a", "-spd", "-y", "-mmt=2", "-snl"])
        .stdout(Stdio::null());
    match archives::suffix(dest) {
        Some(".zip") => {
            if !pass.is_ascii() {
                return Err(io::Error::other(
                    "Un mot de passe ZIP ne peut pas contenir d’accents. Choisissez 7z.",
                ));
            }
            cmd.arg("-tzip");
            if !pass.is_empty() {
                cmd.arg("-mem=AES256");
            }
        }
        Some(".7z") => {
            cmd.arg("-t7z");
            if !pass.is_empty() {
                cmd.arg("-mhe=on");
            }
        }
        _ => return Err(io::Error::other("Choisissez ZIP ou 7z")),
    }
    if !pass.is_empty() {
        cmd.arg("-p");
    }
    if let Some(level) = options.level {
        cmd.arg(format!("-mx={}", level.min(9)));
    }
    if options.volume > 0 {
        cmd.arg(format!("-v{}m", options.volume));
    }
    cmd.arg("--").arg(&tmp);
    for a in paths {
        if a.parent() != Some(base)
            || staging
                .path()
                .canonicalize()?
                .starts_with(a.canonicalize()?)
        {
            return Err(io::Error::other(
                "Sélectionnez des éléments voisins, hors du dossier de sortie.",
            ));
        }
        for item in walkdir::WalkDir::new(a).follow_root_links(false) {
            let item = item?;
            p.start(item.path())?;
            if !item.file_type().is_file() && !item.file_type().is_dir() {
                return Err(io::Error::other(
                    "Lien ou fichier spécial dans la sélection",
                ));
            }
        }
        cmd.arg(a.file_name().unwrap());
    }
    attend(seven(&mut cmd, pass)?, p)?;
    if options.volume == 0 {
        File::open(&tmp)?.sync_all()?;
        return rename_new(&tmp, dest);
    }
    let mut parts: Vec<_> = fs::read_dir(staging.path())?
        .map(|e| e.map(|e| e.path()))
        .collect::<Result<_, _>>()?;
    parts.sort();
    let places: Vec<_> = parts
        .iter()
        .map(|part| {
            let mut to = dest.as_os_str().to_owned();
            to.push(".");
            to.push(part.extension().unwrap_or_default());
            PathBuf::from(to)
        })
        .collect();
    if places.iter().any(|t| t.symlink_metadata().is_ok()) {
        return Err(io::Error::other("Un volume porte déjà ce nom."));
    }
    for (part, to) in parts.iter().zip(&places) {
        File::open(part)?.sync_all()?;
        rename_new(part, to)?;
    }
    Ok(())
}
/// Attend un programme en surveillant l'arrêt demandé.
pub fn attend(mut c: Child, p: &Progress) -> io::Result<()> {
    loop {
        if let Err(e) = p.check() {
            return finish(c, Err(e));
        }
        if c.try_wait()?.is_some() {
            return finish(c, Ok(()));
        }
        std::thread::sleep(Duration::from_millis(30));
    }
}
/// RAR, seulement si le programme `rar` est installé.
pub fn rar(
    paths: &[PathBuf],
    dest: &Path,
    options: &archives::Options,
    p: &Progress,
) -> io::Result<()> {
    if !options.pass.is_empty() {
        return Err(io::Error::other(
            "Pas de mot de passe en RAR : il serait visible des autres programmes",
        ));
    }
    let base = paths.first().and_then(|a| a.parent());
    let base = base.ok_or_else(|| io::Error::other("Aucune source"))?;
    let staging = archives::staging(dest)?;
    let tmp = staging.path().join("archive.rar");
    let mut cmd = Command::new("rar");
    cmd.current_dir(base)
        .args(["a", "-r", "-ol", "-idq", "-y"])
        .arg(format!("-m{}", options.level.unwrap_or(6) * 5 / 9))
        .arg("--")
        .arg(&tmp)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    for a in paths {
        if a.parent() != Some(base) {
            return Err(io::Error::other("Sélectionnez des éléments voisins."));
        }
        cmd.arg(a.file_name().unwrap());
    }
    let child = cmd
        .spawn()
        .map_err(|e| io::Error::other(format!("rar · {e}")))?;
    attend(child, p)?;
    rename_new(&tmp, dest)
}
fn parse(input: &str) -> io::Result<Vec<Member>> {
    // p7zip 16 écrit l’invite sur la même ligne que le premier chemin.
    let input = input
        .strip_prefix("\nEnter password:\n")
        .or_else(|| input.strip_prefix("\nEnter password (will not be echoed):"))
        .unwrap_or(input);
    let mut out = vec![];
    for block in input.split("\n\n") {
        let mut lines = block.lines();
        let Some(first) = lines.next() else { continue };
        let bad = || io::Error::other("Fiche 7-Zip invalide");
        let path = first.strip_prefix("Path = ").ok_or_else(bad)?;
        let mut m = Member {
            path: path.into(),
            bytes: 0,
            dir: false,
            link: false,
            modified: None,
            mode: None,
            crc: None,
        };
        let mut bytes = None;
        for l in lines {
            let Some((field, value)) = l.split_once(" = ") else {
                continue;
            };
            match field {
                "Size" if !value.trim().is_empty() => {
                    bytes = Some(value.trim().parse::<u64>().map_err(|_| bad())?);
                }
                "Folder" => m.dir |= value == "+",
                "Attributes" => {
                    m.dir |= value.starts_with('D');
                    m.link |= value.contains(" l");
                }
                "Mode" => m.link |= value.starts_with('l'),
                "Symbolic Link" | "Hard Link" => m.link |= !value.is_empty(),
                "CRC" => m.crc = u32::from_str_radix(value, 16).ok(),
                "Modified" => {
                    let text = value.get(..19).unwrap_or("");
                    m.modified = chrono::NaiveDateTime::parse_from_str(text, "%Y-%m-%d %H:%M:%S")
                        .ok()
                        .and_then(|t| t.and_local_timezone(chrono::Local).earliest())
                        .map(Into::into);
                }
                _ => {}
            }
        }
        m.bytes = match bytes {
            Some(n) => n,
            // Certains formats ne donnent pas la taille des dossiers.
            None if m.dir => 0,
            None => return Err(bad()),
        };
        out.push(m);
    }
    Ok(out)
}
pub fn catalog(path: &Path, pass: &str) -> io::Result<Vec<Member>> {
    catalog_as(path, archives::suffix(path), pass)
}
/// Vrai si une entrée ZIP est chiffrée.
pub fn sealed(path: &Path) -> io::Result<bool> {
    let mut z = zip::ZipArchive::new(File::open(path)?)?;
    for i in 0..z.len() {
        if z.by_index_raw(i)?.encrypted() {
            return Ok(true);
        }
    }
    Ok(false)
}
/// Le format est donné à part : un fichier provisoire n'a pas son extension.
pub fn catalog_as(path: &Path, suffix: Option<&str>, pass: &str) -> io::Result<Vec<Member>> {
    let mut items = vec![];
    match suffix {
        Some(s) if s.starts_with(".t") => {
            for e in archives::tar_as(path, suffix)?.entries()? {
                let e = e?;
                let kind = e.header().entry_type();
                items.push(Member {
                    path: e.path()?.into_owned(),
                    bytes: e.size(),
                    dir: kind.is_dir(),
                    link: !kind.is_dir() && !kind.is_file(),
                    modified: e
                        .header()
                        .mtime()
                        .ok()
                        .map(|s| std::time::UNIX_EPOCH + Duration::from_secs(s)),
                    mode: e.header().mode().ok(),
                    crc: None,
                });
                if items.len() > 200_000 {
                    return Err(io::Error::other("Trop d’entrées"));
                }
            }
        }
        Some(".zip") if pass.is_empty() => {
            let mut z = zip::ZipArchive::new(File::open(path)?)?;
            for i in 0..z.len() {
                let e = z.by_index_raw(i)?;
                items.push(Member {
                    path: e.name().into(),
                    bytes: e.size(),
                    dir: e.is_dir(),
                    link: e.is_symlink(),
                    modified: archives::zip_time(e.last_modified()),
                    mode: e.unix_mode(),
                    crc: None,
                });
            }
        }
        _ => {
            let mut c = seven(
                Command::new("7z")
                    .args(["l", "-ba", "-slt", "-sccUTF-8", "--"])
                    .arg(path)
                    .stdout(Stdio::piped()),
                pass,
            )?;
            let mut buf = String::new();
            let limit = 64 * 1024 * 1024;
            let read = c
                .stdout
                .take()
                .unwrap()
                .take(limit)
                .read_to_string(&mut buf)
                .and_then(|n| {
                    if n as u64 == limit {
                        Err(io::Error::other("Catalogue trop volumineux"))
                    } else {
                        Ok(())
                    }
                });
            finish(c, read)?;
            items = parse(&buf)?;
        }
    }
    for e in &mut items {
        if e.path.to_string_lossy().contains(['\\', '\n', '\r'])
            || e.path.components().any(|c| {
                !matches!(
                    c,
                    std::path::Component::Normal(_) | std::path::Component::CurDir
                )
            })
        {
            return Err(io::Error::other("Chemin ambigu dans l’archive"));
        }
        e.path = tidy(&e.path);
        if e.path.as_os_str().is_empty() && !e.dir {
            return Err(io::Error::other("Nom vide"));
        }
    }
    Ok(items)
}
struct Checked<'a>(&'a mut File, crc32fast::Hasher);
impl Write for Checked<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = self.0.write(buf)?;
        self.1.update(&buf[..n]);
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}
/// Un seul passage de 7-Zip : les fichiers sortent bout à bout. Chaque somme
/// est vérifiée ; faux si l'ordre n'est pas celui attendu.
fn in_one_go(
    path: &Path,
    pass: &str,
    files: &[(&Member, PathBuf)],
    all: bool,
    p: &Progress,
) -> io::Result<bool> {
    let mut names = tempfile::NamedTempFile::new()?;
    for (m, _) in files {
        writeln!(names, "{}", m.path.display())?;
    }
    names.flush()?;
    let mut cmd = Command::new("7z");
    cmd.args(["x", "-so", "-spd", "-scsUTF-8", "--"])
        .arg(path)
        .stdout(Stdio::piped());
    if !all {
        let mut list = std::ffi::OsString::from("@");
        list.push(names.path());
        cmd.arg(list);
    }
    // « @liste » n'est reconnu qu'avant « -- ».
    let args: Vec<_> = cmd.get_args().map(|a| a.to_owned()).collect();
    let mut cmd = Command::new("7z");
    cmd.args(args.iter().filter(|a| *a != "--"))
        .stdout(Stdio::piped());
    let mut child = seven(&mut cmd, pass)?;
    let mut input = child.stdout.take().unwrap();
    let mut good = true;
    let result = (|| {
        for (m, target) in files {
            p.start(&m.path)?;
            let mut file = File::create(target)?;
            let mut out = Checked(&mut file, crc32fast::Hasher::new());
            p.stream(&mut (&mut input).take(m.bytes), &mut out)?;
            let sum = out.1.finalize();
            if file.metadata()?.len() != m.bytes || m.bytes > 0 && m.crc != Some(sum) {
                good = false;
                return Ok(());
            }
            p.done.fetch_add(1, Relaxed);
        }
        Ok(())
    })();
    drop(input);
    if !good {
        let _ = child.kill();
        child.wait()?;
        return Ok(false);
    }
    finish(child, result).map(|_| true)
}
/// Sort de l'archive ce que `place` accepte.
pub fn spill(path: &Path, pass: &str, place: &archives::Place, p: &Progress) -> io::Result<()> {
    match archives::suffix(path) {
        Some(".zip") if pass.is_empty() => {
            if sealed(path)? {
                return Err(io::Error::other(
                    "Archive protégée : donnez le mot de passe avec « Parcourir une archive… »",
                ));
            }
            return archives::spill_zip(path, place, p);
        }
        Some(s) if s.starts_with(".t") => return archives::spill_tar(path, place, p),
        _ => {}
    }
    let items = catalog(path, pass)?;
    let mut files = vec![];
    let mut total = 0u64;
    for m in &items {
        let Some(target) = place(&m.path) else {
            continue;
        };
        if m.link {
            return Err(io::Error::other(format!(
                "Lien dans l’archive · {}",
                m.path.display()
            )));
        }
        if m.dir {
            fs::create_dir_all(&target)?;
            continue;
        }
        total = total.saturating_add(m.bytes);
        if total > MAX {
            return Err(io::Error::other("Extraction limitée à 16 Gio"));
        }
        fs::create_dir_all(target.parent().unwrap())?;
        files.push((m, target));
    }
    p.count.store(files.len(), Relaxed);
    let summed = files.len() > 1 && files.iter().all(|(m, _)| m.bytes == 0 || m.crc.is_some());
    let whole = items.iter().filter(|m| !m.dir).count() == files.len();
    if !summed || !in_one_go(path, pass, &files, whole, p)? {
        p.done.store(0, Relaxed);
        for (m, target) in &files {
            p.start(&m.path)?;
            let mut file = File::create(target)?;
            let mut child = seven(
                Command::new("7z")
                    .args(["x", "-so", "-spd", "--"])
                    .arg(path)
                    .arg(&m.path)
                    .stdout(Stdio::piped()),
                pass,
            )?;
            let result = p.stream(
                &mut child.stdout.take().unwrap().take(m.bytes + 1),
                &mut file,
            );
            finish(child, result)?;
            if file.metadata()?.len() != m.bytes {
                return Err(io::Error::other("Taille extraite incorrecte"));
            }
            p.done.fetch_add(1, Relaxed);
        }
    }
    for (m, target) in &files {
        if let Some(t) = m.modified {
            File::options().write(true).open(target)?.set_modified(t)?;
        }
    }
    Ok(())
}
pub fn unpack(
    path: &Path,
    dest: &Path,
    pass: &str,
    prefix: Option<&Path>,
    p: &Progress,
) -> io::Result<()> {
    let staging = archives::staging(dest)?;
    let out = staging.path().join("contenu");
    fs::create_dir(&out)?;
    let place = |m: &Path| {
        prefix
            .is_none_or(|pre| m.starts_with(pre))
            .then(|| out.join(m))
    };
    spill(path, pass, &place, p)?;
    p.check()?;
    if prefix.is_some() && fs::read_dir(&out)?.next().is_none() {
        return Err(io::Error::other("Aucune entrée à extraire"));
    }
    rename_new(&out, dest)
}

pub struct Browser {
    path: PathBuf,
    base: PathBuf,
    dir: PathBuf,
    pass: String,
    output: String,
    selected: Option<PathBuf>,
    entries: Vec<Member>,
    rows: Vec<(PathBuf, bool, u64)>,
    error: String,
    pending: Option<mpsc::Receiver<io::Result<Vec<Member>>>>,
}
impl Browser {
    pub fn new(path: PathBuf, base: PathBuf, ctx: &Context) -> Self {
        let mut b = Self {
            output: format!("{} - extrait", name(&path)),
            path,
            base,
            dir: PathBuf::new(),
            pass: String::new(),
            selected: None,
            entries: vec![],
            rows: vec![],
            error: String::new(),
            pending: None,
        };
        b.load(ctx);
        b
    }
    fn load(&mut self, ctx: &Context) {
        let (tx, rx) = mpsc::channel();
        let (path, pass, ctx) = (self.path.clone(), self.pass.clone(), ctx.clone());
        self.pending = Some(rx);
        self.error.clear();
        self.entries.clear();
        self.rows.clear();
        self.dir.clear();
        self.selected = None;
        std::thread::spawn(move || {
            let _ = tx.send(catalog(&path, &pass));
            ctx.request_repaint();
        });
    }
    fn refresh(&mut self) {
        self.selected = None;
        let mut rows = BTreeMap::new();
        for e in &self.entries {
            if let Ok(rel) = e.path.strip_prefix(&self.dir)
                && let Some(f) = rel.iter().next()
            {
                let folder = e.dir || rel.iter().nth(1).is_some();
                rows.insert(
                    (!folder, self.dir.join(f)),
                    if folder { 0 } else { e.bytes },
                );
            }
        }
        self.rows = rows
            .into_iter()
            .map(|((file, path), len)| (path, !file, len))
            .collect();
    }
    pub fn show(&mut self, ui: &mut Ui, app: &mut Calypso) -> bool {
        if let Some(rx) = &self.pending
            && let Ok(r) = rx.try_recv()
        {
            self.pending = None;
            match r {
                Ok(items) => {
                    self.entries = items;
                    self.refresh()
                }
                Err(e) => self.error = e.to_string(),
            }
        }
        ui.set_width(580.);
        ui.heading(format!("Archive · {}", name(&self.path)));
        ui.horizontal(|ui| {
            if ui
                .add_enabled(!self.dir.as_os_str().is_empty(), Button::new(t("Parent")))
                .clicked()
            {
                self.dir.pop();
                self.refresh();
            }
            ui.label(format!("/{}", self.dir.display()));
            if self.pending.is_some() {
                ui.spinner();
            }
        });
        if !self.error.is_empty() {
            ui.colored_label(widgets::RED, &self.error);
        }
        let mut go = None;
        ScrollArea::vertical()
            .max_height((ui.ctx().content_rect().height() - 300.).clamp(90., 310.))
            .auto_shrink([false, false])
            .show_rows(ui, 22., self.rows.len(), |ui, range| {
                for i in range {
                    let (path, dir, len) = &self.rows[i];
                    let label = if *dir {
                        format!("+  {}/", name(path))
                    } else {
                        format!("{}    ·    {}", name(path), size(*len))
                    };
                    let r = ui.selectable_label(self.selected.as_ref() == Some(path), label);
                    if r.clicked() {
                        self.selected = Some(path.clone());
                    }
                    if *dir && r.double_clicked() {
                        go = Some(path.clone())
                    }
                }
            });
        if let Some(d) = go {
            self.dir = d;
            self.refresh();
        }
        ui.horizontal(|ui| {
            ui.add(
                TextEdit::singleline(&mut self.pass)
                    .password(true)
                    .hint_text(t("Mot de passe facultatif")),
            );
            if ui
                .add_enabled(self.pending.is_none(), Button::new(t("Relire")))
                .clicked()
            {
                self.load(ui.ctx());
            }
        });
        ui.horizontal(|ui| {
            ui.label(t("Nouveau dossier"));
            ui.text_edit_singleline(&mut self.output);
        });
        let mut close = false;
        ui.horizontal(|ui| {
            let ok = !self.entries.is_empty() && valid_name(&self.output);
            let one = ui
                .add_enabled(
                    ok && self.selected.is_some(),
                    Button::new(t("Extraire la sélection")),
                )
                .clicked();
            if one
                || ui
                    .add_enabled(ok, Button::new(t("Tout extraire")))
                    .clicked()
            {
                app.enqueue(Job::Unpack(
                    self.path.clone(),
                    self.base.join(&self.output),
                    std::mem::take(&mut self.pass),
                    if one { self.selected.take() } else { None },
                ));
                close = true;
            }
            if ui
                .add_enabled(
                    !self.entries.is_empty(),
                    Button::new(t("Ouvrir dans le volet")),
                )
                .on_hover_text(t(
                    "Le mot de passe est gardé en mémoire jusqu’à la fermeture.",
                ))
                .clicked()
            {
                vault::remember(&self.path, &self.pass);
                app.pending = Some((app.active, Action::Go(self.path.join(&self.dir))));
                close = true;
            }
            close |= ui.button(t("Fermer")).clicked();
        });
        close
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn password_prompts_leave_the_first_member_intact() {
        for prompt in [
            "",
            "\nEnter password:\n",
            "\nEnter password (will not be echoed):",
        ] {
            let items = parse(&format!("{prompt}Path = été.txt\nSize = 5\n\n")).unwrap();
            assert_eq!(items[0].path, Path::new("été.txt"));
            assert_eq!(items[0].bytes, 5);
        }
    }

    #[test]
    fn rar_fields() {
        assert_eq!(
            parse("Path = note\nSize = 10\nSymbolic Link = \nHard Link = \n")
                .unwrap()
                .len(),
            1
        );
        assert!(parse("Path = lien\nSize = 0\nSymbolic Link = ../cible\n").unwrap()[0].link);
        assert!(parse("Path = a\nSize = x\n").is_err());
    }
    #[test]
    fn encrypted_roundtrip() {
        if Command::new("7z").output().is_err() {
            return;
        }
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("dossier à tester");
        fs::create_dir(&root).unwrap();
        fs::write(root.join("a *"), b"essai").unwrap();
        fs::write(root.join("b"), b"autre").unwrap();
        for ext in ["7z", "zip"] {
            let target = d.path().join(format!("test.{ext}"));
            let progress = Progress::default();
            let options = archives::Options {
                pass: "essai".into(),
                ..Default::default()
            };
            create(std::slice::from_ref(&root), &target, &options, &progress).unwrap();
            let dest = d.path().join(ext);
            assert!(unpack(&target, &dest, "incorrect", None, &progress).is_err());
            assert!(!dest.exists());
            let member = Path::new("dossier à tester/a *");
            unpack(&target, &dest, "essai", Some(member), &progress).unwrap();
            assert_eq!(fs::read(dest.join(member)).unwrap(), b"essai");
            assert!(!dest.join("dossier à tester/b").exists());
        }
    }
}
