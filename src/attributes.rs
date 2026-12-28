//! Droits, propriétaire et dates d'un lot, sous-dossiers compris au besoin.
use super::*;
use std::io;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::sync::atomic::Ordering::Relaxed;
use std::time::SystemTime;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Change {
    pub paths: Vec<PathBuf>,
    pub recursive: bool,
    /// Bits à poser et bits à retirer ; les autres ne changent pas.
    pub set: u32,
    pub clear: u32,
    /// Exécution posée seulement sur les dossiers et les fichiers déjà exécutables.
    pub smart: bool,
    pub uid: Option<u32>,
    pub gid: Option<u32>,
    pub modified: Option<SystemTime>,
    pub accessed: Option<SystemTime>,
    /// Passer par polkit, pour cette seule opération.
    pub admin: bool,
}
impl Change {
    pub fn mode(&self, old: u32, dir: bool) -> u32 {
        let mut set = self.set;
        if self.smart && !dir && old & 0o111 == 0 {
            set &= !0o111;
        }
        (old & !self.clear) | set
    }
    fn one(&self, path: &Path) -> io::Result<()> {
        let meta = path.symlink_metadata()?;
        if self.uid.is_some() || self.gid.is_some() {
            std::os::unix::fs::lchown(path, self.uid, self.gid)?;
        }
        // Les droits et les dates d'un lien seraient ceux de sa cible.
        if !(meta.is_file() || meta.is_dir()) {
            return Ok(());
        }
        if self.modified.is_some() || self.accessed.is_some() {
            let mut times = std::fs::FileTimes::new();
            if let Some(t) = self.modified {
                times = times.set_modified(t);
            }
            if let Some(t) = self.accessed {
                times = times.set_accessed(t);
            }
            std::fs::File::open(path)?.set_times(times)?;
        }
        let old = meta.mode() & 0o7777;
        let new = self.mode(old, meta.is_dir());
        if new != old {
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(new))?;
        }
        Ok(())
    }
    /// Droits en notation symbolique, comprise par `chmod`.
    fn symbolic(&self) -> String {
        let mut out = vec![];
        for (sign, bits) in [('-', self.clear), ('+', self.set)] {
            for (shift, who) in [(6, 'u'), (3, 'g'), (0, 'o')] {
                let part = bits >> shift & 7;
                if part != 0 {
                    let mut text = format!("{who}{sign}");
                    for (bit, c) in [(4, 'r'), (2, 'w'), (1, 'x')] {
                        if part & bit != 0 {
                            let smart = c == 'x' && sign == '+' && self.smart;
                            text.push(if smart { 'X' } else { c });
                        }
                    }
                    out.push(text);
                }
            }
        }
        out.join(",")
    }
    fn elevated(&self) -> io::Result<()> {
        let mut commands = vec![];
        if self.uid.is_some() || self.gid.is_some() {
            let id = |v: Option<u32>| v.map_or(String::new(), |v| v.to_string());
            commands.push(("chown", format!("{}:{}", id(self.uid), id(self.gid))));
        }
        if self.set | self.clear != 0 {
            commands.push(("chmod", self.symbolic()));
        }
        for (program, value) in commands {
            let mut cmd = std::process::Command::new("pkexec");
            cmd.arg(program);
            if self.recursive {
                cmd.arg("-R");
            }
            if program == "chown" {
                cmd.arg("-h");
            }
            let out = cmd.args([&value, "--"]).args(&self.paths).output()?;
            if !out.status.success() {
                let text = String::from_utf8_lossy(&out.stderr);
                return Err(io::Error::other(format!("{program} : {}", text.trim())));
            }
        }
        Ok(())
    }
    pub fn apply(&self, p: &jobs::Progress) -> io::Result<()> {
        if self.admin {
            self.elevated()?;
            if self.modified.is_none() && self.accessed.is_none() {
                return Ok(());
            }
            let dates = Self {
                set: 0,
                clear: 0,
                uid: None,
                gid: None,
                admin: false,
                ..self.clone()
            };
            return dates.apply(p);
        }
        let mut all = vec![];
        for path in &self.paths {
            if self.recursive {
                // Le contenu d'abord : un dossier fermé ne se parcourt plus.
                for item in walkdir::WalkDir::new(path)
                    .follow_root_links(false)
                    .contents_first(true)
                {
                    p.check()?;
                    all.push(item?.into_path());
                }
            } else {
                all.push(path.clone());
            }
        }
        p.count.store(all.len(), Relaxed);
        for path in all {
            p.start(&path)?;
            self.one(&path)?;
            p.done.fetch_add(1, Relaxed);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn smart_execution_only_reaches_folders_and_programs() {
        let c = Change {
            set: 0o111,
            clear: 0o022,
            smart: true,
            ..Default::default()
        };
        assert_eq!(c.mode(0o666, false), 0o644);
        assert_eq!(c.mode(0o766, false), 0o755);
        assert_eq!(c.mode(0o666, true), 0o755);
        assert_eq!(c.symbolic(), "g-w,o-w,u+X,g+X,o+X");
    }
    #[test]
    fn recursive_change_sets_rights_and_date() {
        let dir = tempfile::tempdir().unwrap();
        let sub = dir.path().join("a");
        std::fs::create_dir(&sub).unwrap();
        let file = sub.join("f");
        std::fs::write(&file, "x").unwrap();
        let date = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000);
        Change {
            paths: vec![sub.clone()],
            recursive: true,
            clear: 0o077,
            modified: Some(date),
            ..Default::default()
        }
        .apply(&jobs::Progress::default())
        .unwrap();
        let meta = file.metadata().unwrap();
        assert_eq!(meta.mode() & 0o077, 0);
        assert_eq!(meta.modified().unwrap(), date);
        assert_eq!(sub.metadata().unwrap().mode() & 0o077, 0);
    }
}
