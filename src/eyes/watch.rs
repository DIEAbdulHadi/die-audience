//! Looks at every single frame of the film once, small, and keeps a few numbers about each.

use super::flow::{self, Camera, Flow, Grey, STEP};
use crate::media::{Frames, Info, Result};
use std::collections::VecDeque;
use std::path::Path;

/// The long side of the small picture that is watched.
const LONG: usize = 160;
/// Slow movements are read over this many frames, because one frame moves less than can be measured.
pub const HOP: usize = 6;
/// The picture in 12 by 12 fields, four numbers each: red, green, blue, detail.
pub const FIELD: usize = 12;
pub type Print = [[u8; 4]; FIELD * FIELD];

/// A connected group of patches that moved in their own way, or changed on the spot.
#[derive(Clone, Copy, Debug, Default)]
pub struct Blob {
    pub x: f32,
    pub y: f32,
    pub dx: f32,
    pub dy: f32,
    /// Share of the picture, and the box around it in points.
    pub area: f32,
    pub from: (f32, f32),
    pub to: (f32, f32),
    pub rgb: [f32; 3],
    /// Nothing in the last picture fits: it is new here, it did not come from anywhere.
    pub fresh: bool,
}

pub struct Moment {
    pub print: Print,
    /// Mean light, 0 to 255.
    pub light: f32,
    /// Fine detail: falls when the picture is blurred.
    pub sharp: f32,
    /// How much is different from the last frame, 0 to 1, where small places count too.
    pub change: f32,
    /// What is left when all movement is taken out, 0 to 255.
    pub unexplained: f32,
    /// Share of the colours that are different, 0 to 1.
    pub colour: f32,
    /// The strongest difference in a single point, 0 to 255, and where: a mouse pointer is hardly larger than that.
    pub speck: (u8, f32, f32),
    /// Of what is different from the last frame: the share that is only lit in another way.
    pub relit: f32,
    pub blobs: Vec<Blob>,
    /// Movement of the whole picture over the last HOP frames, known at every HOP-th frame.
    pub camera: Option<Camera>,
    /// Share of the patches that stand perfectly still.
    pub still: f32,
}

pub struct Watched {
    pub w: usize,
    pub h: usize,
    pub fps: f64,
    pub moments: Vec<Moment>,
}

pub fn small_size((w, h): (usize, usize)) -> (usize, usize) {
    let k = LONG as f64 / w.max(h) as f64;
    // Never larger than the film, and even numbers of at least four patches.
    let side = |v: usize| (((v as f64 * k.min(1.0)) / 2.0).round() as usize * 2).max(STEP * 4);
    (side(w), side(h))
}

pub fn watch(file: &Path, info: &Info, piece: Option<(f64, f64)>) -> Result<Watched> {
    let (w, h) = small_size(info.picture.ok_or("there is no picture in this file")?);
    let fps = info.fps.clamp(1.0, 30.0);
    let mut film = Frames::open(file, w, h, fps, piece)?;
    let mut rgb = Vec::new();
    let mut eye = Eye::new(w, h);
    while film.next(&mut rgb) {
        eye.see(&rgb);
    }
    if eye.moments.is_empty() {
        return Err("no picture could be read from this file".into());
    }
    Ok(Watched { w, h, fps, moments: eye.moments })
}

pub struct Eye {
    w: usize,
    h: usize,
    last: VecDeque<Grey>,
    colours: [f32; 64],
    pub moments: Vec<Moment>,
}

impl Eye {
    pub fn new(w: usize, h: usize) -> Self {
        Self { w, h, last: VecDeque::new(), colours: [0.0; 64], moments: Vec::new() }
    }

    pub fn see(&mut self, rgb: &[u8]) {
        let (w, h) = (self.w, self.h);
        let now = Grey::from_rgb(rgb, w, h);
        let n = (w * h) as f32;
        let mut colours = [0f32; 64];
        for c in rgb.chunks_exact(3) {
            colours[(c[0] >> 6) as usize * 16 + (c[1] >> 6) as usize * 4 + (c[2] >> 6) as usize] += 1.0 / n;
        }
        let mut m = Moment {
            print: print(rgb, &now),
            light: now.px.iter().map(|v| *v as f32).sum::<f32>() / n,
            sharp: detail(&now),
            change: 0.0,
            unexplained: 0.0,
            colour: 0.0,
            relit: 0.0,
            speck: (0, 0.0, 0.0),
            blobs: Vec::new(),
            camera: None,
            still: 1.0,
        };
        if let Some(before) = self.last.back() {
            let f = flow::between(before, &now);
            let k = f.patches.len() as f32;
            m.change = f.patches.iter().map(|p| ((p.stay - 1.5).max(0.0) / 40.0).min(1.0).sqrt()).sum::<f32>() / k;
            m.unexplained = f.patches.iter().map(|p| p.left).sum::<f32>() / k;
            m.colour = colours.iter().zip(&self.colours).map(|(a, b)| (a - b).abs()).sum::<f32>() / 2.0;
            if m.unexplained > 3.0 {
                m.relit = flow::relit(before, &now, &f);
            }
            if let Some((i, d)) = before.px.iter().zip(&now.px).map(|(a, b)| a.abs_diff(*b)).enumerate().max_by_key(|(_, d)| *d) {
                m.speck = (d, (i % w) as f32, (i / w) as f32);
            }
            m.still = f.patches.iter().filter(|p| p.stay < 2.0).count() as f32 / k;
            m.blobs = blobs(&f, flow::camera(&f, w, h).unwrap_or_default(), rgb, w, h);
        }
        let i = self.moments.len();
        if i % HOP == 0 && self.last.len() == HOP {
            m.camera = flow::camera(&flow::between(&self.last[0], &now), w, h);
        }
        self.colours = colours;
        self.last.push_back(now);
        if self.last.len() > HOP {
            self.last.pop_front();
        }
        self.moments.push(m);
    }
}

fn detail(g: &Grey) -> f32 {
    let mut s = 0u64;
    for y in 0..g.h - 1 {
        for x in 0..g.w - 1 {
            let i = y * g.w + x;
            s += (g.px[i].abs_diff(g.px[i + 1]) as u64) + g.px[i].abs_diff(g.px[i + g.w]) as u64;
        }
    }
    s as f32 / (g.w * g.h) as f32
}

fn print(rgb: &[u8], g: &Grey) -> Print {
    let mut out = [[0; 4]; FIELD * FIELD];
    for (i, cell) in out.iter_mut().enumerate() {
        let (cx, cy) = (i % FIELD, i / FIELD);
        let (x0, x1, y0, y1) = (cx * g.w / FIELD, (cx + 1) * g.w / FIELD, cy * g.h / FIELD, (cy + 1) * g.h / FIELD);
        let (mut s, mut d, mut n) = ([0u32; 3], 0u32, 0u32);
        for y in y0..y1 {
            for x in x0..x1 {
                let k = y * g.w + x;
                for c in 0..3 {
                    s[c] += rgb[k * 3 + c] as u32;
                }
                if x + 1 < g.w {
                    d += g.px[k].abs_diff(g.px[k + 1]) as u32;
                }
                n += 1;
            }
        }
        *cell = [(s[0] / n) as u8, (s[1] / n) as u8, (s[2] / n) as u8, (d * 4 / n).min(255) as u8];
    }
    out
}

/// Neighbouring patches that do the same thing belong together.
fn blobs(f: &Flow, cam: Camera, rgb: &[u8], w: usize, h: usize) -> Vec<Blob> {
    // 0: nothing, 1: moves in its own way, 2: new on the spot
    let kind: Vec<u8> = f
        .patches
        .iter()
        .map(|p| {
            let (u, v) = cam.at(p.x, p.y, w, h);
            if p.stay < 2.5 {
                0
            } else if p.left > 9.0 && p.left > p.stay * 0.55 {
                2
            } else if p.sure && (p.dx - u).hypot(p.dy - v) > 0.45 + 0.1 * u.hypot(v) {
                1
            } else {
                0
            }
        })
        .collect();
    let mut taken = vec![false; kind.len()];
    let mut out = Vec::new();
    for s in 0..kind.len() {
        if taken[s] || kind[s] == 0 {
            continue;
        }
        let (mut stack, mut group) = (vec![s], Vec::new());
        taken[s] = true;
        while let Some(i) = stack.pop() {
            group.push(i);
            let (c, r) = ((i % f.cols) as i32, (i / f.cols) as i32);
            for (dc, dr) in [(-1, 0), (1, 0), (0, -1), (0, 1), (-1, -1), (1, 1), (1, -1), (-1, 1)] {
                let (c, r) = (c + dc, r + dr);
                if c < 0 || r < 0 || c >= f.cols as i32 || r >= f.rows as i32 {
                    continue;
                }
                let j = r as usize * f.cols + c as usize;
                let (p, q) = (&f.patches[i], &f.patches[j]);
                let alike = kind[i] == kind[j] && (kind[i] == 2 || (p.dx - q.dx).hypot(p.dy - q.dy) < 1.0 + 0.25 * p.dx.hypot(p.dy));
                if !taken[j] && alike {
                    taken[j] = true;
                    stack.push(j);
                }
            }
        }
        if group.len() < 2 {
            continue;
        }
        let n = group.len() as f32;
        let mut b = Blob { from: (f32::MAX, f32::MAX), fresh: kind[s] == 2, area: n / f.patches.len() as f32, ..Default::default() };
        for i in group {
            let p = &f.patches[i];
            b.x += p.x / n;
            b.y += p.y / n;
            b.dx += p.dx / n;
            b.dy += p.dy / n;
            b.from = (b.from.0.min(p.x), b.from.1.min(p.y));
            b.to = (b.to.0.max(p.x), b.to.1.max(p.y));
            let k = (p.y as usize * w + p.x as usize) * 3;
            for c in 0..3 {
                b.rgb[c] += rgb[k + c] as f32 / n;
            }
        }
        out.push(b);
    }
    out
}
