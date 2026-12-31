//! The only door to the outside: ffmpeg opens the file and hands over raw pictures and raw sound.
//! Everything that is noticed afterwards is noticed in this program.

use std::io::{BufReader, Read};
use std::path::Path;
use std::process::{Child, ChildStdout, Command, Stdio};
use std::thread::JoinHandle;

pub type Result<T> = std::result::Result<T, String>;

#[derive(Clone, Debug)]
pub struct Info {
    pub seconds: f64,
    /// Size as it is shown, after a phone's rotation. None: no picture.
    pub picture: Option<(usize, usize)>,
    pub fps: f64,
    pub sound: bool,
}

/// A piece of the film: where it begins and how long it is, in seconds.
pub type Piece = Option<(f64, f64)>;

/// Local files only, and never a playlist that opens an address on the network.
pub fn input(cmd: &mut Command, file: &Path, piece: Piece) {
    if let Some((from, seconds)) = piece {
        cmd.args(["-ss", &format!("{from:.4}"), "-t", &format!("{seconds:.4}")]);
    }
    let full = std::path::absolute(file).unwrap_or_else(|_| file.to_path_buf());
    cmd.args(["-protocol_whitelist", "file,pipe", "-i"]).arg(full);
}

pub fn tool(name: &str) -> Command {
    let mut c = Command::new(name);
    c.stdin(Stdio::null()).args(["-v", "error"]);
    c
}

fn missing(name: &str, e: std::io::Error) -> String {
    if e.kind() == std::io::ErrorKind::NotFound { format!("{name} was not found. Install ffmpeg and put it on the PATH.") } else { format!("{name}: {e}") }
}

pub fn probe(file: &Path) -> Result<Info> {
    if !file.is_file() {
        return Err(format!("no such file: {}", file.display()));
    }
    let mut c = tool("ffprobe");
    c.args(["-show_entries", "format=duration:stream=codec_type,width,height,avg_frame_rate,r_frame_rate,duration:stream_disposition=attached_pic:stream_side_data=rotation", "-of", "default=nw=0"]);
    input(&mut c, file, None);
    let out = c.output().map_err(|e| missing("ffprobe", e))?;
    if !out.status.success() {
        return Err(format!("this file cannot be read: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    let info = read_probe(&String::from_utf8_lossy(&out.stdout));
    if info.picture.is_none() && !info.sound {
        return Err("there is no picture and no sound in this file".into());
    }
    Ok(info)
}

fn read_probe(text: &str) -> Info {
    let mut info = Info { seconds: 0.0, picture: None, fps: 0.0, sound: false };
    for block in text.split("[/STREAM]") {
        let get = |key: &str| block.lines().find_map(|l| l.trim().strip_prefix(key)?.strip_prefix('=')).unwrap_or("");
        let num = |key: &str| get(key).parse::<f64>().unwrap_or(0.0);
        info.seconds = info.seconds.max(num("duration"));
        match get("codec_type") {
            "audio" => info.sound = true,
            // The cover of a song is a picture too, but nothing happens in it.
            "video" if info.picture.is_none() && get("DISPOSITION:attached_pic") != "1" => {
                let (w, h) = (num("width") as usize, num("height") as usize);
                let turned = (num("rotation") / 90.0).round() as i64 % 2 != 0;
                info.picture = (w > 0 && h > 0).then_some(if turned { (h, w) } else { (w, h) });
                let rate = |s: &str| s.split_once('/').and_then(|(a, b)| Some(a.parse::<f64>().ok()? / b.parse::<f64>().ok()?)).filter(|r| r.is_finite() && *r > 0.0);
                info.fps = rate(get("avg_frame_rate")).or_else(|| rate(get("r_frame_rate"))).unwrap_or(25.0);
            }
            _ => {}
        }
    }
    info
}

/// Pictures one after the other, three bytes for each point, at an even pace from zero.
pub struct Frames {
    child: Child,
    pipe: BufReader<ChildStdout>,
    pub w: usize,
    pub h: usize,
}

impl Frames {
    /// `from` and `seconds` cut a piece out; None is the whole film.
    pub fn open(file: &Path, w: usize, h: usize, fps: f64, piece: Piece) -> Result<Self> {
        Self::run(file, w, h, piece, &format!("fps={fps:.5}:start_time=0,scale={w}:{h}:flags=area"))
    }

    fn run(file: &Path, w: usize, h: usize, piece: Piece, filter: &str) -> Result<Self> {
        let mut c = tool("ffmpeg");
        input(&mut c, file, piece);
        c.args(["-an", "-sn", "-vf", filter, "-fps_mode", "passthrough", "-f", "rawvideo", "-pix_fmt", "rgb24", "-"]);
        let mut child = c.stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|e| missing("ffmpeg", e))?;
        let pipe = BufReader::with_capacity(w * h * 3, child.stdout.take().ok_or("ffmpeg gave no pictures")?);
        Ok(Self { child, pipe, w, h })
    }

    /// Only the frames with these numbers, counted at the same even pace.
    pub fn pick(file: &Path, w: usize, h: usize, fps: f64, piece: Piece, frames: &[usize]) -> Result<Self> {
        let which: Vec<String> = frames.iter().map(|n| format!("eq(n\\,{n})")).collect();
        Self::run(file, w, h, piece, &format!("fps={fps:.5}:start_time=0,select={},scale={w}:{h}:flags=area", which.join("+")))
    }

    /// Fills `into` with the next picture; false when the film is over.
    pub fn next(&mut self, into: &mut Vec<u8>) -> bool {
        into.resize(self.w * self.h * 3, 0);
        self.pipe.read_exact(into).is_ok()
    }
}

impl Drop for Frames {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Sound handed over a block at a time, so that a long film is never held whole.
pub trait Blocks {
    /// Puts the next values into `into`; false when the sound is over.
    fn block(&mut self, into: &mut Vec<f32>) -> Result<bool>;
}

/// The sound, from -1 to 1, `channels` values for each moment, starting at the film's zero.
pub struct Sound {
    child: Child,
    pipe: ChildStdout,
    /// What ffmpeg had to say, read on the side so that it can never stand still waiting to be heard.
    said: Option<JoinHandle<String>>,
    raw: Vec<u8>,
    /// Bytes of a value that has only half arrived.
    held: usize,
}

impl Sound {
    pub fn open(file: &Path, rate: u32, channels: u32, piece: Piece) -> Result<Self> {
        let mut c = tool("ffmpeg");
        input(&mut c, file, piece);
        c.args(["-vn", "-sn", "-af", "aresample=async=1:first_pts=0", "-ar", &rate.to_string(), "-ac", &channels.to_string(), "-f", "f32le", "-"]);
        let mut child = c.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| missing("ffmpeg", e))?;
        let pipe = child.stdout.take().ok_or("ffmpeg gave no sound")?;
        let mut err = child.stderr.take().ok_or("ffmpeg gave no sound")?;
        let said = std::thread::spawn(move || {
            let (mut last, mut part) = (Vec::new(), [0u8; 4096]);
            while let Ok(n @ 1..) = err.read(&mut part) {
                last.extend_from_slice(&part[..n]);
                let over = last.len().saturating_sub(4096);
                last.drain(..over);
            }
            String::from_utf8_lossy(&last).trim().to_string()
        });
        Ok(Self { child, pipe, said: Some(said), raw: vec![0; 1 << 18], held: 0 })
    }
}

impl Blocks for Sound {
    fn block(&mut self, into: &mut Vec<f32>) -> Result<bool> {
        let got = self.pipe.read(&mut self.raw[self.held..]).map_err(|e| format!("the sound cannot be read: {e}"))?;
        if got == 0 {
            let ok = self.child.wait().map_err(|e| format!("ffmpeg: {e}"))?.success();
            let said = self.said.take().and_then(|t| t.join().ok()).unwrap_or_default();
            return if ok { Ok(false) } else { Err(format!("the sound cannot be read: {said}")) };
        }
        let have = self.held + got;
        let whole = have / 4 * 4;
        into.extend(self.raw[..whole].chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).map(|v| if v.is_finite() { v } else { 0.0 }));
        self.raw.copy_within(whole..have, 0);
        self.held = have - whole;
        Ok(true)
    }
}

impl Drop for Sound {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_turned_phone_film_and_a_cover_picture() {
        let t = "[STREAM]\ncodec_type=video\nwidth=600\nheight=600\navg_frame_rate=0/0\nDISPOSITION:attached_pic=1\n[/STREAM]\n[STREAM]\ncodec_type=video\nwidth=1920\nheight=1080\navg_frame_rate=30000/1001\nDISPOSITION:attached_pic=0\nrotation=-90\n[/STREAM]\n[STREAM]\ncodec_type=audio\n[/STREAM]\n[FORMAT]\nduration=12.5\n[/FORMAT]";
        let i = read_probe(t);
        assert_eq!(i.picture, Some((1080, 1920)));
        assert!((i.fps - 29.97).abs() < 0.01 && i.sound && i.seconds == 12.5);
    }
}
