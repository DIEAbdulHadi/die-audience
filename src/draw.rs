//! A picture to draw on, small letters, and saving. Nothing here knows about films.

use crate::media::Result;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

pub type Rgb = [u8; 3];

#[derive(Clone)]
pub struct Canvas {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u8>,
}

/// Five columns for each letter, the lowest bit on top, from space to Z.
const LETTERS: [[u8; 5]; 59] = [
    [0x00, 0x00, 0x00, 0x00, 0x00], [0x00, 0x00, 0x5F, 0x00, 0x00], [0x00, 0x07, 0x00, 0x07, 0x00], [0x14, 0x7F, 0x14, 0x7F, 0x14],
    [0x24, 0x2A, 0x7F, 0x2A, 0x12], [0x23, 0x13, 0x08, 0x64, 0x62], [0x36, 0x49, 0x55, 0x22, 0x50], [0x00, 0x05, 0x03, 0x00, 0x00],
    [0x00, 0x1C, 0x22, 0x41, 0x00], [0x00, 0x41, 0x22, 0x1C, 0x00], [0x14, 0x08, 0x3E, 0x08, 0x14], [0x08, 0x08, 0x3E, 0x08, 0x08],
    [0x00, 0x50, 0x30, 0x00, 0x00], [0x08, 0x08, 0x08, 0x08, 0x08], [0x00, 0x60, 0x60, 0x00, 0x00], [0x20, 0x10, 0x08, 0x04, 0x02],
    [0x3E, 0x51, 0x49, 0x45, 0x3E], [0x00, 0x42, 0x7F, 0x40, 0x00], [0x42, 0x61, 0x51, 0x49, 0x46], [0x21, 0x41, 0x45, 0x4B, 0x31],
    [0x18, 0x14, 0x12, 0x7F, 0x10], [0x27, 0x45, 0x45, 0x45, 0x39], [0x3C, 0x4A, 0x49, 0x49, 0x30], [0x01, 0x71, 0x09, 0x05, 0x03],
    [0x36, 0x49, 0x49, 0x49, 0x36], [0x06, 0x49, 0x49, 0x29, 0x1E], [0x00, 0x36, 0x36, 0x00, 0x00], [0x00, 0x56, 0x36, 0x00, 0x00],
    [0x08, 0x14, 0x22, 0x41, 0x00], [0x14, 0x14, 0x14, 0x14, 0x14], [0x00, 0x41, 0x22, 0x14, 0x08], [0x02, 0x01, 0x51, 0x09, 0x06],
    [0x32, 0x49, 0x79, 0x41, 0x3E], [0x7E, 0x11, 0x11, 0x11, 0x7E], [0x7F, 0x49, 0x49, 0x49, 0x36], [0x3E, 0x41, 0x41, 0x41, 0x22],
    [0x7F, 0x41, 0x41, 0x22, 0x1C], [0x7F, 0x49, 0x49, 0x49, 0x41], [0x7F, 0x09, 0x09, 0x09, 0x01], [0x3E, 0x41, 0x49, 0x49, 0x7A],
    [0x7F, 0x08, 0x08, 0x08, 0x7F], [0x00, 0x41, 0x7F, 0x41, 0x00], [0x20, 0x40, 0x41, 0x3F, 0x01], [0x7F, 0x08, 0x14, 0x22, 0x41],
    [0x7F, 0x40, 0x40, 0x40, 0x40], [0x7F, 0x02, 0x0C, 0x02, 0x7F], [0x7F, 0x04, 0x08, 0x10, 0x7F], [0x3E, 0x41, 0x41, 0x41, 0x3E],
    [0x7F, 0x09, 0x09, 0x09, 0x06], [0x3E, 0x41, 0x51, 0x21, 0x5E], [0x7F, 0x09, 0x19, 0x29, 0x46], [0x46, 0x49, 0x49, 0x49, 0x31],
    [0x01, 0x01, 0x7F, 0x01, 0x01], [0x3F, 0x40, 0x40, 0x40, 0x3F], [0x1F, 0x20, 0x40, 0x20, 0x1F], [0x3F, 0x40, 0x38, 0x40, 0x3F],
    [0x63, 0x14, 0x08, 0x14, 0x63], [0x07, 0x08, 0x70, 0x08, 0x07], [0x61, 0x51, 0x49, 0x45, 0x43],
];

impl Canvas {
    pub fn new(w: usize, h: usize, c: Rgb) -> Self {
        Self { w, h, px: c.repeat(w * h) }
    }

    pub fn dot(&mut self, x: i32, y: i32, c: Rgb) {
        if x >= 0 && y >= 0 && (x as usize) < self.w && (y as usize) < self.h {
            let i = (y as usize * self.w + x as usize) * 3;
            self.px[i..i + 3].copy_from_slice(&c);
        }
    }

    pub fn fill(&mut self, x: i32, y: i32, w: i32, h: i32, c: Rgb) {
        for j in y.max(0)..(y + h).min(self.h as i32) {
            for i in x.max(0)..(x + w).min(self.w as i32) {
                self.dot(i, j, c);
            }
        }
    }

    pub fn frame(&mut self, x: i32, y: i32, w: i32, h: i32, c: Rgb) {
        self.fill(x, y, w, 1, c);
        self.fill(x, y + h - 1, w, 1, c);
        self.fill(x, y, 1, h, c);
        self.fill(x + w - 1, y, 1, h, c);
    }

    pub fn disc(&mut self, x: f32, y: f32, r: f32, c: Rgb) {
        let k = r.ceil() as i32;
        for j in -k..=k {
            for i in -k..=k {
                if ((i * i + j * j) as f32) <= r * r {
                    self.dot(x.round() as i32 + i, y.round() as i32 + j, c);
                }
            }
        }
    }

    pub fn line(&mut self, a: (f32, f32), b: (f32, f32), r: f32, c: Rgb) {
        let n = (b.0 - a.0).abs().max((b.1 - a.1).abs()).ceil().max(1.0) as usize;
        for i in 0..=n {
            let k = i as f32 / n as f32;
            self.disc(a.0 + (b.0 - a.0) * k, a.1 + (b.1 - a.1) * k, r, c);
        }
    }

    /// Letters of 5 by 7 points, `size` times larger. Returns where the next word may begin.
    pub fn text(&mut self, x: i32, y: i32, size: i32, c: Rgb, words: &str) -> i32 {
        let mut x = x;
        for ch in words.to_ascii_uppercase().bytes() {
            let columns = LETTERS.get((ch as usize).wrapping_sub(32)).unwrap_or(&LETTERS[13]);
            for (i, col) in columns.iter().enumerate() {
                for j in 0..7 {
                    if col >> j & 1 == 1 {
                        self.fill(x + i as i32 * size, y + j * size, size, size, c);
                    }
                }
            }
            x += 6 * size;
        }
        x
    }

    pub fn paste(&mut self, from: &Canvas, x: usize, y: usize) {
        for j in 0..from.h.min(self.h.saturating_sub(y)) {
            let n = from.w.min(self.w.saturating_sub(x)) * 3;
            let (a, b) = ((y + j) * self.w * 3 + x * 3, j * from.w * 3);
            self.px[a..a + n].copy_from_slice(&from.px[b..b + n]);
        }
    }

    /// A piece of the picture; it is moved inside when it would stick out.
    pub fn cut(&self, x: usize, y: usize, w: usize, h: usize) -> Canvas {
        let (w, h) = (w.min(self.w), h.min(self.h));
        let (x, y) = (x.min(self.w - w), y.min(self.h - h));
        let mut out = Canvas::new(w, h, [0; 3]);
        for j in 0..h {
            let (a, b) = (j * w * 3, ((y + j) * self.w + x) * 3);
            out.px[a..a + w * 3].copy_from_slice(&self.px[b..b + w * 3]);
        }
        out
    }

    /// Smaller: every new point is the mean of all the points it covers. Larger: the nearest point.
    pub fn sized(&self, w: usize, h: usize) -> Canvas {
        let mut out = Canvas::new(w, h, [0; 3]);
        for y in 0..h {
            let (y0, y1) = (y * self.h / h, ((y + 1) * self.h / h).max(y * self.h / h + 1));
            for x in 0..w {
                let (x0, x1) = (x * self.w / w, ((x + 1) * self.w / w).max(x * self.w / w + 1));
                let mut s = [0u32; 3];
                for j in y0..y1 {
                    for i in x0..x1 {
                        let k = (j * self.w + i) * 3;
                        (0..3).for_each(|c| s[c] += self.px[k + c] as u32);
                    }
                }
                let n = ((x1 - x0) * (y1 - y0)) as u32;
                (0..3).for_each(|c| out.px[(y * w + x) * 3 + c] = (s[c] / n) as u8);
            }
        }
        out
    }

    /// The ending of the name decides what kind of picture it is; ffmpeg writes it.
    pub fn save(&self, to: &Path) -> Result<()> {
        let size = format!("{}x{}", self.w, self.h);
        let mut child = Command::new("ffmpeg")
            .args(["-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", &size, "-i", "-", "-frames:v", "1", "-q:v", "3", "-update", "1"])
            .arg(std::path::absolute(to).unwrap_or_else(|_| to.to_path_buf()))
            .stdin(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("ffmpeg: {e}"))?;
        child.stdin.take().ok_or("ffmpeg takes no picture")?.write_all(&self.px).map_err(|e| format!("{}: {e}", to.display()))?;
        if child.wait().map_err(|e| e.to_string())?.success() { Ok(()) } else { Err(format!("{} could not be written", to.display())) }
    }
}
