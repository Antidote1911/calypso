//! FFmpeg runs outside the UI thread, with a bounded video queue. Audio follows the transport controls.
use eframe::egui::{ColorImage, Context, TextureHandle, TextureOptions};
use std::io::{self, BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{ChildStdout, Command, Stdio};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc,
};
use std::thread;
use std::time::{Duration, Instant};

const FPS: u32 = 15;
const EDGE: usize = 800;
const INTERVAL: Duration = Duration::from_nanos(1_000_000_000 / FPS as u64);
const FORMATS: &str = concat!(
    "mov,mp4,m4a,3gp,3g2,mj2,matroska,webm,avi,mpeg,mpegts,mpegvideo,asf,flv,ogg,",
    "mp3,flac,wav,aac,mxf,dv,rm,ivf,h264,hevc,av1,m4v,mjpeg,yuv4mpegpipe,wtv,nut"
);

pub fn is_audio(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|s| {
        matches!(
            s.to_ascii_lowercase().as_str(),
            "mp3" | "flac" | "wav" | "m4a" | "aac" | "opus" | "ogg" | "oga"
        )
    })
}
pub fn is_video(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|e| e.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str(),
        "mp4"
            | "m4v"
            | "mov"
            | "mkv"
            | "webm"
            | "avi"
            | "mpeg"
            | "mpg"
            | "ts"
            | "mts"
            | "m2ts"
            | "wmv"
            | "flv"
            | "ogv"
            | "3gp"
            | "3g2"
            | "3gpp"
            | "3gpp2"
            | "qt"
            | "mj2"
            | "m4s"
            | "f4v"
            | "m2t"
            | "m2v"
            | "mpv"
            | "mpeg2"
            | "m1v"
            | "vob"
            | "mod"
            | "tod"
            | "divx"
            | "xvid"
            | "asf"
            | "mxf"
            | "dv"
            | "rm"
            | "rmvb"
            | "ivf"
            | "h264"
            | "264"
            | "avc"
            | "h265"
            | "265"
            | "hevc"
            | "av1"
            | "mjpeg"
            | "mjpg"
            | "ogm"
            | "ogg"
            | "y4m"
            | "wtv"
            | "nut"
    )
}
pub fn container_header(data: &[u8]) -> bool {
    data.get(4..8) == Some(b"ftyp")
        || data.starts_with(b"\x1a\x45\xdf\xa3")
        || data.starts_with(b"RIFF") && data.get(8..12) == Some(b"AVI ")
}

fn tool(program: &str) -> Command {
    let mut cmd = Command::new(program);
    cmd.args([
        "-v",
        "error",
        "-protocol_whitelist",
        "file,pipe",
        "-format_whitelist",
        FORMATS,
    ])
    .stdin(Stdio::null())
    .stdout(Stdio::piped())
    .stderr(Stdio::null());
    cmd
}

// Keep control of the child even when a decoder is blocked on a bad file.
fn pipe<T: Send>(
    mut cmd: Command,
    stop: &AtomicBool,
    read: impl FnOnce(BufReader<ChildStdout>, mpsc::Sender<()>) -> io::Result<T> + Send,
) -> io::Result<T> {
    if stop.load(Ordering::Relaxed) {
        return Err(io::Error::other("Annulé"));
    }
    let mut child = cmd.spawn().map_err(|e| {
        if e.kind() == io::ErrorKind::NotFound {
            io::Error::other(format!(
                "{} introuvable",
                cmd.get_program().to_string_lossy()
            ))
        } else {
            e
        }
    })?;
    let out = child.stdout.take().unwrap();
    let (tx, rx) = mpsc::channel();
    thread::scope(|scope| {
        let worker = scope.spawn(move || read(BufReader::new(out), tx));
        let mut last = Instant::now();
        while !stop.load(Ordering::Relaxed) && last.elapsed() < Duration::from_secs(12) {
            match rx.recv_timeout(Duration::from_millis(80)) {
                Ok(()) => last = Instant::now(),
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
        }
        let _ = child.kill();
        let _ = child.wait();
        worker
            .join()
            .map_err(|_| io::Error::other("Erreur de décodage"))?
    })
}

#[derive(serde::Deserialize)]
pub struct VideoTrack {
    pub codec_name: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub pix_fmt: Option<String>,
}
#[derive(serde::Deserialize)]
pub struct Probe {
    pub streams: Vec<VideoTrack>,
    format: Format,
}
#[derive(serde::Deserialize)]
struct Format {
    duration: Option<String>,
}
impl Probe {
    pub fn duration(&self) -> Option<f64> {
        self.format
            .duration
            .as_deref()?
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite() && *v > 0.)
    }
}
pub fn probe(path: &Path, stop: &AtomicBool) -> Option<Probe> {
    let mut cmd = tool("ffprobe");
    cmd.args([
        "-select_streams",
        "V:0",
        "-show_entries",
        "stream=codec_name,width,height,pix_fmt:format=duration",
        "-of",
        "json",
        "-i",
    ])
    .arg(path);
    pipe(cmd, stop, |reader, _guard| {
        serde_json::from_reader(reader.take(16384)).map_err(io::Error::other)
    })
    .ok()
}
/// Champs d'un média, noms en minuscules.
#[derive(Default)]
pub struct Tags {
    pub size: Option<(u32, u32)>,
    pub seconds: Option<f64>,
    pub fields: std::collections::BTreeMap<String, String>,
}
pub fn tags(path: &Path) -> Tags {
    let mut cmd = tool("ffprobe");
    cmd.args([
        "-show_entries",
        "stream=codec_type,width,height:stream_tags:stream_disposition=attached_pic:\
         format=duration:format_tags",
        "-of",
        "json",
        "-i",
    ])
    .arg(path);
    let read = pipe(cmd, &AtomicBool::new(false), |reader, _guard| {
        serde_json::from_reader::<_, serde_json::Value>(reader.take(1 << 20))
            .map_err(io::Error::other)
    });
    let Ok(json) = read else {
        return Tags::default();
    };
    let mut out = Tags {
        seconds: json["format"]["duration"]
            .as_str()
            .and_then(|d| d.parse().ok()),
        ..Default::default()
    };
    let mut add = |tags: &serde_json::Value| {
        for (key, value) in tags.as_object().into_iter().flatten() {
            if let Some(v) = value.as_str() {
                out.fields.entry(key.to_lowercase()).or_insert(v.into());
            }
        }
    };
    add(&json["format"]["tags"]);
    for stream in json["streams"].as_array().into_iter().flatten() {
        let cover = stream["disposition"]["attached_pic"] == 1;
        if stream["codec_type"] == "video" && !cover && out.size.is_none() {
            let side = |k: &str| stream[k].as_u64().map(|v| v as u32);
            out.size = side("width").zip(side("height"));
        }
        // Ogg range les étiquettes avec la piste.
        if stream["codec_type"] == "audio" {
            for (key, value) in stream["tags"].as_object().into_iter().flatten() {
                if let Some(v) = value.as_str() {
                    out.fields.entry(key.to_lowercase()).or_insert(v.into());
                }
            }
        }
    }
    out
}
fn duration(path: &Path, stop: &AtomicBool) -> Option<f64> {
    probe(path, stop)?.duration()
}

fn decoder(path: &Path, edge: usize, at: f64, play: bool) -> Command {
    let mut cmd = tool("ffmpeg");
    cmd.args(["-nostdin", "-threads", "1", "-filter_threads", "1"]);
    if at > 0. {
        cmd.arg("-ss").arg(format!("{at:.4}"));
    }
    cmd.arg("-i")
        .arg(path)
        .args(["-map", "0:V:0", "-an", "-sn", "-dn"]);
    let mut filters =
        format!("scale={edge}:{edge}:force_original_aspect_ratio=decrease:flags=bilinear");
    if play {
        filters = format!("fps={FPS},{filters}");
    } else {
        cmd.args(["-frames:v", "1"]);
    }
    cmd.arg("-vf").arg(filters).args([
        // PPM defaults to 16 bits per component on 10/12-bit video.
        "-pix_fmt",
        "rgb24",
        "-c:v",
        "ppm",
        "-threads",
        "1",
        "-f",
        "image2pipe",
        "pipe:1",
    ]);
    cmd
}

// The PPM header carries the actual dimensions after scaling and autorotation.
fn frame(reader: &mut impl BufRead) -> io::Result<Option<ColorImage>> {
    frame_within(reader, EDGE)
}
fn frame_within(reader: &mut impl BufRead, edge: usize) -> io::Result<Option<ColorImage>> {
    let mut line = String::new();
    if reader.read_line(&mut line)? == 0 {
        return Ok(None);
    }
    let malformed = || io::Error::other("Image vidéo invalide");
    if line.trim() != "P6" {
        return Err(malformed());
    }
    line.clear();
    reader.read_line(&mut line)?;
    let mut dimensions = line
        .split_whitespace()
        .map(|s| s.parse::<usize>().ok().filter(|n| (1..=edge).contains(n)));
    let w = dimensions.next().flatten().ok_or_else(malformed)?;
    let h = dimensions.next().flatten().ok_or_else(malformed)?;
    line.clear();
    reader.read_line(&mut line)?;
    if line.trim() != "255" {
        return Err(malformed());
    }
    let mut bytes = vec![0; w * h * 3];
    reader.read_exact(&mut bytes)?;
    Ok(Some(ColorImage::from_rgb([w, h], &bytes)))
}

pub fn pdf_page(path: &Path, edge: usize) -> io::Result<ColorImage> {
    pdf_at(path, edge, 1)
}
pub fn pdf_count(path: &Path) -> usize {
    let mut cmd = Command::new("pdfinfo");
    cmd.env("LC_ALL", "C")
        .arg(path)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .stdin(Stdio::null());
    pipe(cmd, &AtomicBool::new(false), |input, _guard| {
        for line in input.lines().take(100) {
            if let Some(n) = line?.strip_prefix("Pages: ") {
                return n.trim().parse::<usize>().map_err(io::Error::other);
            }
        }
        Ok(1)
    })
    .unwrap_or(1)
    .max(1)
}
pub fn pdf_at(path: &Path, edge: usize, page: usize) -> io::Result<ColorImage> {
    let page = page.to_string();
    let mut cmd = Command::new("pdftoppm");
    cmd.args(["-f", &page, "-l", &page, "-singlefile", "-scale-to"])
        .arg(edge.to_string())
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    pipe(cmd, &AtomicBool::new(false), |mut input, _guard| {
        frame_within(&mut input, edge)?.ok_or_else(|| io::Error::other("Aperçu PDF indisponible"))
    })
}

pub fn poster(path: &Path, edge: usize) -> io::Result<ColorImage> {
    if path.extension().is_none() {
        let mut header = [0; 12];
        std::fs::File::open(path)?.read_exact(&mut header)?;
        if !container_header(&header) {
            return Err(io::Error::other("Conteneur vidéo non reconnu"));
        }
    }
    if is_audio(path) && probe(path, &AtomicBool::default()).is_some_and(|p| p.streams.is_empty()) {
        return Err(io::Error::other("Fichier audio sans piste vidéo"));
    }
    initial_frame(path, edge, &AtomicBool::new(false), None)
}

fn initial_frame(
    path: &Path,
    edge: usize,
    stop: &AtomicBool,
    length: Option<f64>,
) -> io::Result<ColorImage> {
    let read = |at| {
        pipe(decoder(path, edge, at, false), stop, |mut out, _guard| {
            frame(&mut out)?.ok_or_else(|| io::Error::other("Aucune image décodable par FFmpeg"))
        })
    };
    let visible = |pic: &ColorImage| {
        pic.pixels()
            .iter()
            .step_by(32)
            .any(|p| p.r().max(p.g()).max(p.b()) > 24)
    };
    let started = Instant::now();
    let first = read(0.);
    if first.as_ref().is_ok_and(visible)
        || stop.load(Ordering::Relaxed)
        || started.elapsed() > Duration::from_secs(10)
    {
        return first;
    }
    // Sample later in a fade-in without losing a valid frame on short or
    // non-seekable streams. Thumbnails only need FFprobe for this fallback.
    let samples = length
        .or_else(|| duration(path, stop))
        .map_or([1., 5.], |d| [(d * 0.2).min(10.), (d * 0.6).min(60.)]);
    for at in samples {
        if stop.load(Ordering::Relaxed) || started.elapsed() > Duration::from_secs(10) {
            break;
        }
        if let Ok(pic) = read(at)
            && (first.is_err() || visible(&pic))
        {
            return Ok(pic);
        }
    }
    first
}

enum Message {
    Duration(f64),
    Image(ColorImage),
    Error(String),
}
struct Stream {
    stop: Arc<AtomicBool>,
    messages: mpsc::Receiver<Message>,
}
impl Drop for Stream {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}
impl Stream {
    fn start(
        path: PathBuf,
        ctx: Context,
        at: f64,
        playing: bool,
        probe: bool,
        audio_only: bool,
    ) -> Self {
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = cancel.clone();
        let (tx, messages) = mpsc::sync_channel(2);
        thread::spawn(move || {
            let length = if probe { duration(&path, &stop) } else { None };
            if let Some(seconds) = length {
                let _ = tx.send(Message::Duration(seconds));
            }
            if audio_only {
                drop(tx);
                ctx.request_repaint();
                return;
            }
            if !playing && at == 0. && probe {
                let image = initial_frame(&path, EDGE, &stop, length)
                    .map(Message::Image)
                    .unwrap_or_else(|e| Message::Error(e.to_string()));
                let _ = tx.send(image);
                drop(tx);
                ctx.request_repaint();
                return;
            }
            let res = pipe(
                decoder(&path, EDGE, at, playing),
                &stop,
                |mut out, pulse| {
                    let mut sent = false;
                    while !stop.load(Ordering::Relaxed) {
                        let Some(image) = frame(&mut out)? else { break };
                        if tx.send(Message::Image(image)).is_err() {
                            break;
                        }
                        sent = true;
                        let _ = pulse.send(());
                        ctx.request_repaint();
                        if !playing {
                            break;
                        }
                    }
                    if sent {
                        Ok(())
                    } else {
                        Err(io::Error::other("Lecture vidéo impossible"))
                    }
                },
            );
            if let Err(e) = res {
                let _ = tx.send(Message::Error(e.to_string()));
            }
            drop(tx);
            ctx.request_repaint();
        });
        Self {
            stop: cancel,
            messages,
        }
    }
}

pub struct Player {
    pub sound: bool,
    pub audio_only: bool,
    audio: Option<std::process::Child>,
    clock: Option<(Instant, f64)>,
    path: PathBuf,
    stream: Option<Stream>,
    next: Instant,
    at_end: bool,
    first: bool,
    pub texture: Option<TextureHandle>,
    pub error: Option<String>,
    pub playing: bool,
    pub position: f64,
    pub duration: Option<f64>,
    pub scrub: Option<f64>,
}
impl Player {
    pub fn new(ctx: &Context, path: PathBuf, audio_only: bool, video_sound: bool) -> Self {
        Self {
            sound: audio_only || video_sound,
            audio: None,
            audio_only,
            clock: None,
            stream: Some(Stream::start(
                path.clone(),
                ctx.clone(),
                0.,
                false,
                true,
                audio_only,
            )),
            path,
            next: Instant::now(),
            at_end: false,
            first: true,
            texture: None,
            error: None,
            playing: false,
            position: 0.,
            duration: None,
            scrub: None,
        }
    }
    fn silence(&mut self) {
        if let Some(mut c) = self.audio.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
    pub fn toggle_sound(&mut self) {
        self.sound = !self.sound;
        self.audio_start();
    }
    fn audio_start(&mut self) {
        self.silence();
        if self.playing && self.sound {
            let mut cmd = tool("ffplay");
            cmd.args(["-nodisp", "-autoexit", "-vn", "-ss"])
                .arg(self.position.to_string())
                .arg("-i")
                .arg(&self.path)
                .stdout(Stdio::null());
            match cmd.spawn() {
                Ok(c) => self.audio = Some(c),
                Err(_) => {
                    self.sound = false;
                    if self.audio_only {
                        self.error = Some("Lecture audio impossible · ffplay requis".into());
                        self.playing = false;
                    }
                }
            }
        }
    }
    pub fn toggle(&mut self, ctx: &Context) {
        if self.playing {
            self.silence();
            self.clock = None;
            self.playing = false;
            self.stream = None
        } else {
            self.start(ctx, if self.at_end { 0. } else { self.position }, true)
        }
    }
    pub fn start(&mut self, ctx: &Context, at: f64, play: bool) {
        self.silence();
        self.clock = None;
        self.stream = None;
        self.position = at
            .max(0.)
            .min(self.duration.map_or(f64::MAX, |d| (d - 0.1).max(0.)));
        self.playing = play;
        self.first = true;
        self.at_end = false;
        self.next = Instant::now();
        self.error = None;
        if self.audio_only && play {
            self.clock = Some((Instant::now(), self.position));
            self.audio_start();
            ctx.request_repaint();
            return;
        }
        self.stream = Some(Stream::start(
            self.path.clone(),
            ctx.clone(),
            self.position,
            play,
            self.duration.is_none(),
            self.audio_only,
        ));
    }
    pub fn update(&mut self, ctx: &Context) {
        if self.audio_only && self.playing {
            if let Some((t, at)) = self.clock {
                self.position = at + t.elapsed().as_secs_f64();
            }
            if let Some(child) = &mut self.audio
                && let Ok(Some(status)) = child.try_wait()
            {
                if !status.success() {
                    self.error =
                        Some("Impossible de décoder le son ou d’ouvrir la sortie audio".into());
                }
                self.at_end = true;
                self.playing = false;
                self.silence();
            }
            ctx.request_repaint_after(Duration::from_millis(100));
            return;
        }
        let Some(stream) = &self.stream else { return };
        if self.next > Instant::now() {
            ctx.request_repaint_after(self.next.saturating_duration_since(Instant::now()));
            return;
        }
        loop {
            match stream.messages.try_recv() {
                Ok(Message::Duration(d)) => self.duration = Some(d),
                Ok(Message::Image(img)) => {
                    if let Some(texture) = &mut self.texture {
                        texture.set(img, TextureOptions::LINEAR)
                    } else {
                        self.texture = Some(ctx.load_texture("vidéo", img, TextureOptions::LINEAR))
                    }
                    if !self.first {
                        self.position += 1. / f64::from(FPS);
                    }
                    if self.first && self.playing {
                        self.clock = Some((Instant::now(), self.position));
                        self.audio_start();
                    }
                    self.first = false;
                    self.next = self
                        .clock
                        .map(|(t, at)| {
                            t + Duration::from_secs_f64((self.position - at).max(0.)) + INTERVAL
                        })
                        .unwrap_or_else(Instant::now);
                    ctx.request_repaint_after(INTERVAL);
                    return;
                }
                Ok(Message::Error(s)) => {
                    self.error = Some(s);
                    break;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.at_end = self.playing;
                    break;
                }
                Err(mpsc::TryRecvError::Empty) => return,
            }
        }
        self.playing = false;
        self.silence();
        self.stream = None;
    }
}
impl Drop for Player {
    fn drop(&mut self) {
        self.silence();
    }
}

pub fn clock(t: f64) -> String {
    let s = t.max(0.) as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{:02}:{:02}", s / 60, s % 60)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn read_consecutive_frames_and_reject_invalid_sizes() {
        let mut bytes = Vec::new();
        for color in [[255, 0, 0], [0, 255, 0]] {
            bytes.extend_from_slice(b"P6\n1 1\n255\n");
            bytes.extend_from_slice(&color);
        }
        let mut stream = bytes.as_slice();
        assert_eq!(
            frame(&mut stream).unwrap().unwrap().pixels()[0],
            eframe::egui::Color32::RED
        );
        assert_eq!(
            frame(&mut stream).unwrap().unwrap().pixels()[0],
            eframe::egui::Color32::GREEN
        );
        assert!(frame(&mut stream).unwrap().is_none());
        assert!(frame(&mut &b"P6\n999999 2\n255\n"[..]).is_err());
        assert!(frame(&mut &b"P6\n2 1\n255\nX"[..]).is_err());
    }
    #[test]
    fn ten_bit_video_with_black_intro_has_a_visible_poster_and_decodes() {
        if ["ffmpeg", "ffprobe"]
            .iter()
            .any(|tool| Command::new(tool).arg("-version").output().is_err())
        {
            return;
        }
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("Dix bits.MKV");
        assert!(Command::new("ffmpeg").args([
            "-nostdin", "-v", "error", "-f", "lavfi", "-i",
            "color=black:s=128x72:d=0.5[a];color=blue:s=128x72:d=1.5[b];[a][b]concat=n=2:v=1:a=0",
            "-threads", "1", "-c:v", "ffv1", "-pix_fmt", "yuv420p10le", "-an",
        ]).arg(&file).status().unwrap().success());
        let stop = AtomicBool::default();
        let info = probe(&file, &stop).unwrap();
        assert_eq!(info.streams[0].pix_fmt.as_deref(), Some("yuv420p10le"));
        let first = pipe(decoder(&file, 128, 0., true), &stop, |mut out, _guard| {
            frame(&mut out)
        })
        .unwrap()
        .unwrap();
        assert!(first.pixels()[0].b() < 24);
        let pic = poster(&file, 128).unwrap();
        assert_eq!(pic.resolution(), [128, 72]);
        assert!(pic.pixels()[0].b() > 200);
        let bare = tmp.path().join("sans extension");
        std::fs::rename(file, &bare).unwrap();
        assert_eq!(poster(&bare, 128).unwrap().resolution(), [128, 72]);
        assert!(matches!(
            crate::files::preview(&bare, 960),
            Ok(crate::files::Preview::Movie)
        ));
    }

    #[test]
    fn recognizes_other_common_video_extensions() {
        for file in [
            "A.VOB", "B.MXF", "c.3g2", "d.hevc", "e.M2V", "f.asf", "g.m2t",
        ] {
            assert!(is_video(Path::new(file)));
        }
        assert!(!is_video(Path::new("video.txt")));
    }

    #[test]
    fn local_video_poster_and_seek() {
        for tool in ["ffmpeg", "ffprobe"] {
            if Command::new(tool).arg("-version").output().is_err() {
                eprintln!("Test multimédia ignoré, {tool} absent");
                return;
            }
        }
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("Vidéo locale.mp4");
        let exit = Command::new("ffmpeg")
            .args([
                "-nostdin",
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "testsrc2=s=160x90:d=2",
                "-c:v",
                "mpeg4",
                "-threads",
                "1",
                "-an",
            ])
            .arg(&file)
            .status()
            .unwrap();
        assert!(exit.success());
        assert!(is_video(&file));
        assert!(matches!(
            crate::files::preview(&file, 960),
            Ok(crate::files::Preview::Movie)
        ));
        let poster = poster(&file, 96).unwrap();
        assert_eq!(poster.resolution(), [96, 54]);
        let stop = AtomicBool::new(false);
        assert_eq!(duration(&file, &stop), Some(2.));
        let next = pipe(decoder(&file, 96, 1., true), &stop, |mut reader, _guard| {
            frame(&mut reader)
        })
        .unwrap()
        .unwrap();
        assert_ne!(poster.pixels(), next.pixels());
        assert_eq!(clock(65.), "01:05");
        assert_eq!(clock(3619.), "1:00:19");
    }
}
