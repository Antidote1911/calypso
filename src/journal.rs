use super::*;
use lang::t;
use std::collections::VecDeque;
use std::io;
use std::sync::atomic::Ordering::Relaxed;
/// Un chemin Linux n'est pas toujours du texte : il s'écrit alors en hexadécimal,
/// après un caractère nul qu'aucun chemin ne peut contenir.
fn encode(path: &Path) -> String {
    use std::os::unix::ffi::OsStrExt;
    match path.to_str() {
        Some(text) => text.to_owned(),
        None => {
            let bytes = path.as_os_str().as_bytes();
            let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
            format!("\0{hex}")
        }
    }
}
fn decode(text: String) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStringExt;
    let Some(hex) = text.strip_prefix('\0') else {
        return Some(text.into());
    };
    if hex.len() % 2 != 0 || !hex.is_ascii() {
        return None;
    }
    let bytes: Option<Vec<u8>> = (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).ok())
        .collect();
    Some(std::ffi::OsString::from_vec(bytes?).into())
}
pub mod path {
    use super::*;
    use serde::{Deserialize, Deserializer, Serializer, de::Error};
    pub fn serialize<S: Serializer>(p: &Path, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&encode(p))
    }
    pub fn deserialize<'d, D: Deserializer<'d>>(d: D) -> Result<PathBuf, D::Error> {
        decode(String::deserialize(d)?).ok_or_else(|| D::Error::custom("chemin illisible"))
    }
}
pub mod paths {
    use super::*;
    use serde::{Deserialize, Deserializer, Serializer, de::Error};
    pub fn serialize<S: Serializer>(list: &[PathBuf], s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(list.iter().map(|p| encode(p)))
    }
    pub fn deserialize<'d, D: Deserializer<'d>>(d: D) -> Result<Vec<PathBuf>, D::Error> {
        let list = Vec::<String>::deserialize(d)?;
        let list: Option<Vec<_>> = list.into_iter().map(decode).collect();
        list.ok_or_else(|| D::Error::custom("chemin illisible"))
    }
}
#[derive(serde::Serialize, serde::Deserialize)]
struct Journal {
    log: VecDeque<(String, bool)>,
    pending: Vec<Request>,
}
pub fn request(job: &Job) -> Option<&Request> {
    if let Job::Files(req) = job
        && matches!(req.op, Operation::Copy | Operation::Move)
    {
        Some(req)
    } else {
        None
    }
}
pub fn remaining(running: &jobs::Running) -> Option<Request> {
    let req = running.resume.as_ref()?;
    let pending = req.sources.get(running.progress.cursor.load(Relaxed)..)?;
    if pending.is_empty() {
        return None;
    }
    Some(Request {
        sources: pending.to_vec(),
        ..req.clone()
    })
}
impl Journal {
    fn write(&self, path: &Path) -> io::Result<()> {
        let dir = path.parent().unwrap();
        std::fs::create_dir_all(dir)?;
        let mut f = tempfile::NamedTempFile::new_in(dir)?;
        serde_json::to_writer(f.as_file_mut(), self)?;
        f.as_file().sync_all()?;
        f.persist(path).map_err(|e| e.error)?;
        Ok(())
    }
}
impl Calypso {
    pub fn restore_journal(&mut self) {
        if let Some(path) = &self.config
            && let Ok(data) = std::fs::read(path.with_file_name("transferts.json"))
            && let Ok(j) = serde_json::from_slice::<Journal>(&data)
        {
            self.queue.log = j.log;
            self.queue.recovery = j
                .pending
                .into_iter()
                .filter(|r| {
                    matches!(r.op, Operation::Copy | Operation::Move)
                        && !r.sources.is_empty()
                        && r.dest.is_absolute()
                        && r.sources.iter().all(|p| p.is_absolute())
                })
                .collect();
            if !self.queue.recovery.is_empty() {
                self.show_tool(Tool::Queue);
            }
        }
    }
    pub fn save_journal(&mut self) {
        let Some(path) = &self.config else { return };
        self.queue.saved_cursor = self.queue.cursors();
        let mut pending = self.queue.recovery.clone();
        pending.extend(self.queue.running.iter().filter_map(remaining));
        pending.extend(self.queue.waiting.iter().filter_map(request).cloned());
        let j = Journal {
            pending,
            log: self.queue.log.clone(),
        };
        if let Err(e) = j.write(&path.with_file_name("transferts.json")) {
            self.notify(format!("Journal indisponible · {e}"))
        }
    }
    pub fn recovery_ui(&mut self, ui: &mut Ui) {
        if self.queue.recovery.is_empty() {
            return;
        }
        let mut remove = None;
        ComboBox::from_id_salt("reprise")
            .selected_text(format!(
                "{} lot(s) interrompu(s) · Reprendre…",
                self.queue.recovery.len()
            ))
            .show_ui(ui, |ui| {
                for (i, r) in self.queue.recovery.iter().enumerate() {
                    ui.horizontal(|ui| {
                        if ui.button(t("Reprendre…")).clicked() {
                            self.dialog = Some(Dialog::Confirm(r.clone(), true));
                            self.queue.resuming = Some(i);
                            ui.close();
                        }
                        if ui.button(t("Oublier")).clicked() {
                            remove = Some(i);
                            ui.close();
                        }
                        ui.label(format!(
                            "{} · {} élément(s) vers {}",
                            r.op.label(),
                            r.sources.len(),
                            r.dest.display()
                        ));
                    });
                }
            });
        if let Some(i) = remove {
            self.queue.recovery.remove(i);
            self.save_journal();
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn any_linux_name_is_kept() {
        use std::os::unix::ffi::OsStringExt;
        let odd: PathBuf = std::ffi::OsString::from_vec(b"/x/\xff\xe9 1".to_vec()).into();
        let r = Request {
            sources: vec![odd.clone(), "/été".into()],
            dest: odd.clone(),
            ..Default::default()
        };
        let back: Request = serde_json::from_str(&serde_json::to_string(&r).unwrap()).unwrap();
        assert_eq!((back.sources, back.dest), (r.sources, odd));
        assert!(decode("\0zz".into()).is_none());
    }
    #[test]
    fn unfinished_only() {
        let d = tempfile::tempdir().unwrap();
        let file = d.path().join("journal.json");
        let r = jobs::Running {
            id: 0,
            disks: None,
            sampled: (Instant::now(), 0),
            undo: false,
            label: String::new(),
            started: Instant::now(),
            progress: Default::default(),
            resume: Some(Request {
                op: Operation::Copy,
                sources: vec!["/premier".into(), "/dernier".into()],
                dest: "/ailleurs".into(),
                input: String::new(),
                ..Default::default()
            }),
        };
        r.progress.cursor.store(1, Relaxed);
        Journal {
            log: Default::default(),
            pending: vec![remaining(&r).unwrap()],
        }
        .write(&file)
        .unwrap();
        let j: Journal = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
        assert_eq!(j.pending[0].sources, vec![PathBuf::from("/dernier")]);
    }
}
