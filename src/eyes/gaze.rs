//! A living eye: one sharp point that rests, jumps and follows, while everything around it is only felt.
//!
//! Light is taken as contrast, like a receptor takes it. One channel answers to change, one to what stays, both compare a
//! middle with its surroundings. Places compete for the next look, a place that was looked at gets boring, the eye is
//! blind while it jumps, and a memory of the scene says when something does not fit any more.
//! It is a model made after how eyes work; it was not compared with the recorded gaze of people.

use super::place;
use crate::draw::{Canvas, Rgb};
use crate::media::{Frames, Info, Piece, Result, input, tool};
use crate::timeline::{Event, Sense};
use std::io::Write;
use std::path::Path;
use std::process::Stdio;

/// The long side of the picture, in degrees of the viewer's view.
const VIEW: f32 = 30.0;
/// A rest is never shorter than this, in seconds.
const SHORTEST: f32 = 0.13;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum State {
    Rest,
    Follow,
    Jump,
}

/// Where the eye is in one frame, 0 to 1 across and down.
#[derive(Clone, Copy, Debug)]
pub struct Look {
    pub x: f32,
    pub y: f32,
    pub state: State,
    /// How badly the picture fits what was remembered, 0 to 1.
    pub surprise: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Why {
    Begin,
    Change,
    Shape,
}

pub struct Rest {
    pub from: usize,
    pub to: usize,
    pub why: Why,
}

pub struct Gaze {
    pub fps: f64,
    pub looks: Vec<Look>,
    pub rests: Vec<Rest>,
    /// Frames where the memory of the scene had to be given up: something new begins.
    pub news: Vec<usize>,
}

fn blur(v: &[f32], w: usize, h: usize, r: usize) -> Vec<f32> {
    let pass = |v: &[f32], n: usize, lines: usize, step: usize, jump: usize| {
        let mut out = vec![0f32; v.len()];
        for l in 0..lines {
            let at = |i: isize| v[l * jump + i.clamp(0, n as isize - 1) as usize * step];
            let mut s: f32 = (-(r as isize)..=r as isize).map(at).sum();
            for i in 0..n as isize {
                out[l * jump + i as usize * step] = s / (2 * r + 1) as f32;
                s += at(i + r as isize + 1) - at(i - r as isize);
            }
        }
        out
    };
    pass(&pass(v, w, h, 1, w), h, w, w, 1)
}

/// Strong only where the neighbourhood is quiet: a moving camera or a busy pattern everywhere is not special.
fn stands_out(v: &[f32], w: usize, h: usize, floor: f32, around: usize) -> Vec<f32> {
    let near = blur(v, w, h, around);
    v.iter().zip(near).map(|(a, b)| a / (floor + 1.5 * b)).collect()
}

struct Jump {
    from: (f32, f32),
    to: (f32, f32),
    done: usize,
    frames: usize,
    why: Why,
}

pub struct LivingEye {
    w: usize,
    h: usize,
    dt: f32,
    /// Points of the small picture in one degree.
    ppd: f32,
    fast: Vec<f32>,
    mid: Vec<f32>,
    last: Vec<f32>,
    bored: Vec<f32>,
    memory: Vec<f32>,
    sure: Vec<f32>,
    at: (f32, f32),
    evidence: f32,
    rested: f32,
    since_cut: f32,
    since_news: f32,
    usual: (f32, f32),
    jump: Option<Jump>,
    pub gaze: Gaze,
}

impl LivingEye {
    pub fn new(w: usize, h: usize, fps: f64) -> Self {
        let n = w * h;
        let z = || vec![0f32; n];
        let gaze = Gaze { fps, looks: Vec::new(), rests: vec![Rest { from: 0, to: 0, why: Why::Begin }], news: Vec::new() };
        Self { w, h, dt: 1.0 / fps as f32, ppd: w.max(h) as f32 / VIEW, fast: z(), mid: z(), last: z(), bored: z(), memory: z(), sure: z(), at: (w as f32 / 2.0, h as f32 / 2.0), evidence: 0.0, rested: 0.0, since_cut: 9.0, since_news: 9.0, usual: (0.05, 0.05), jump: None, gaze }
    }

    /// `sound`: how suddenly something is heard in this frame, 0 to 1. A sudden sound makes the eye go sooner.
    pub fn see(&mut self, rgb: &[u8], sound: f32) {
        let (w, h, n) = (self.w, self.h, self.w * self.h);
        let (mut light, mut rg, mut by) = (Vec::with_capacity(n), Vec::with_capacity(n), Vec::with_capacity(n));
        for c in rgb.chunks_exact(3) {
            let (r, g, b) = (c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0);
            let l = 0.3 * r + 0.59 * g + 0.11 * b;
            light.push((l + 0.05).ln());
            rg.push((r - g) / (l + 0.2));
            by.push((b - (r + g) / 2.0) / (l + 0.2));
        }
        let first = self.gaze.looks.is_empty();
        let other = light.iter().zip(&self.last).filter(|(a, b)| (*a - *b).abs() > 0.3).count() as f32 / n as f32;
        let cut = !first && other > 0.45;
        if first || cut {
            // Behind a cut nothing can be compared: the old picture is masked by the new one.
            self.fast.clone_from(&light);
            self.mid.clone_from(&light);
            self.memory.clone_from(&light);
            self.sure.fill(0.0);
            self.bored.iter_mut().for_each(|b| *b *= 0.2);
            self.since_cut = 0.0;
            self.evidence = 0.5;
        }
        self.since_cut += self.dt;
        self.since_news += self.dt;
        let (kf, km) = (1.0 - (-self.dt / 0.03).exp(), 1.0 - (-self.dt / 0.15).exp());
        for i in 0..n {
            self.fast[i] += (light[i] - self.fast[i]) * kf;
            self.mid[i] += (light[i] - self.mid[i]) * km;
        }

        let deg = self.ppd.round().max(1.0) as usize;
        let change: Vec<f32> = self.fast.iter().zip(&self.mid).map(|(a, b)| (a - b).abs()).collect();
        let change = blur(&stands_out(&blur(&change, w, h, 1), w, h, 0.05, deg * 5), w, h, deg / 2);
        let mut shape = vec![0f32; n];
        for (v, k) in [(&light, 1.0), (&rg, 0.7), (&by, 0.7)] {
            let (a, b) = (blur(v, w, h, 1), blur(v, w, h, deg));
            shape.iter_mut().zip(a.iter().zip(b)).for_each(|(s, (a, b))| *s += k * (a - b).abs());
        }
        let shape = blur(&stands_out(&shape, w, h, 0.12, deg * 5), w, h, deg / 2);

        if self.jump.is_none() {
            let speed = self.follow(&light);
            self.choose(&change, &shape, sound);
            let state = if speed > 1.5 { State::Follow } else { State::Rest };
            let surprise = self.remember(&light);
            self.news(surprise, cut);
            self.note(if self.jump.is_some() { State::Jump } else { state }, surprise);
        } else {
            self.fly();
            let still = self.gaze.looks.last().map_or(0.0, |l| l.surprise);
            self.news(0.0, cut);
            self.note(State::Jump, still * 0.8);
        }
        self.last = light;
    }

    fn away(&self, i: usize) -> f32 {
        ((i % self.w) as f32 - self.at.0).hypot((i / self.w) as f32 - self.at.1) / self.ppd
    }

    /// Places compete. The best one wins when enough speaks for leaving; that takes time, like in a real eye.
    fn choose(&mut self, change: &[f32], shape: &[f32], sound: f32) {
        self.rested += self.dt;
        let middle = (self.w as f32 / 2.0, self.h as f32 / 2.0);
        // Right after a cut people look at the middle first.
        let pull = if self.since_cut < 0.35 { 7.0 } else { 16.0 };
        let (mut best, mut here, mut count) = ((0f32, 0usize, Why::Shape), 0f32, 0f32);
        for i in 0..change.len() {
            let e = self.away(i);
            let off = ((i % self.w) as f32 - middle.0).hypot((i / self.w) as f32 - middle.1) / self.ppd;
            let (c, s) = (1.6 * change[i] / (1.0 + e / 14.0), 0.6 * shape[i] / (1.0 + e / 6.0));
            let p = (c + s) * (1.0 - self.bored[i]) * (0.45 + 0.55 * (-(off / pull).powi(2)).exp());
            if e < 1.2 {
                here += p;
                count += 1.0;
            } else if e > 2.0 && p > best.0 {
                best = (p, i, if c > s { Why::Change } else { Why::Shape });
            }
        }
        for i in 0..self.bored.len() {
            let e = self.away(i);
            let b = &mut self.bored[i];
            *b += self.dt * (1.8 * (1.0 - *b) * (-(e / 2.2).powi(2)).exp() - *b / 1.6);
        }
        let better = (best.0 - here / count.max(1.0)).max(0.0);
        self.evidence += self.dt * (0.7 + 3.2 * better.min(1.2)) + 0.35 * sound.min(1.0);
        if self.evidence < 1.0 || self.rested < SHORTEST || best.0 <= 0.0 {
            return;
        }
        let to = ((best.1 % self.w) as f32, (best.1 / self.w) as f32);
        let far = (to.0 - self.at.0).hypot(to.1 - self.at.1) / self.ppd;
        // The wider the jump, the longer it takes: about 21 ms and 2.2 ms for every degree.
        let frames = (((0.021 + 0.0022 * far) / self.dt).round() as usize).max(1);
        self.jump = Some(Jump { from: self.at, to, done: 0, frames, why: best.2 });
        self.fly();
    }

    fn fly(&mut self) {
        let Some(j) = self.jump.as_mut() else { return };
        j.done += 1;
        let k = (j.done as f32 / j.frames as f32).min(1.0);
        let k = k * k * (3.0 - 2.0 * k);
        self.at = (j.from.0 + (j.to.0 - j.from.0) * k, j.from.1 + (j.to.1 - j.from.1) * k);
        if j.done >= j.frames {
            let from = self.gaze.looks.len() + 1;
            let why = j.why;
            if let Some(r) = self.gaze.rests.last_mut() {
                r.to = from.saturating_sub(j.frames + 1).max(r.from);
            }
            self.gaze.rests.push(Rest { from, to: from, why });
            self.jump = None;
            (self.evidence, self.rested) = (0.0, 0.0);
        }
    }

    /// What lies under the sharp point is held there while it moves. Returns degrees a second.
    fn follow(&mut self, light: &[f32]) -> f32 {
        const REACH: i32 = 5;
        let r = (1.6 * self.ppd) as i32;
        let (cx, cy) = (self.at.0.round() as i32, self.at.1.round() as i32);
        let get = |v: &[f32], x: i32, y: i32| v[y.clamp(0, self.h as i32 - 1) as usize * self.w + x.clamp(0, self.w as i32 - 1) as usize];
        let cost = |dx: i32, dy: i32| {
            let mut s = 0f32;
            for y in -r..=r {
                for x in -r..=r {
                    s += (get(light, cx + x + dx, cy + y + dy) - get(&self.last, cx + x, cy + y)).abs();
                }
            }
            s / ((2 * r + 1) * (2 * r + 1)) as f32
        };
        let stay = cost(0, 0);
        if stay < 0.012 || self.since_cut <= self.dt {
            return 0.0;
        }
        let mut best = (stay, 0, 0);
        for dy in -REACH..=REACH {
            for dx in -REACH..=REACH {
                let c = cost(dx, dy);
                if c < best.0 {
                    best = (c, dx, dy);
                }
            }
        }
        if best.0 > stay * 0.6 {
            return 0.0;
        }
        self.at = ((self.at.0 + best.1 as f32).clamp(0.0, self.w as f32 - 1.0), (self.at.1 + best.2 as f32).clamp(0.0, self.h as f32 - 1.0));
        (best.1 as f32).hypot(best.2 as f32) / self.ppd / self.dt
    }

    /// Compares the picture with the memory of it, then corrects the memory where the eye is near enough to see.
    fn remember(&mut self, light: &[f32]) -> f32 {
        let (mut wrong, mut all) = (0f32, 1e-6f32);
        for (i, l) in light.iter().enumerate() {
            let near = 1.0 / (1.0 + self.away(i) / 2.5);
            let k = near * self.sure[i];
            wrong += k * (l - self.memory[i]).abs().min(1.0);
            all += k;
            self.memory[i] += (l - self.memory[i]) * (6.0 * self.dt * near).min(1.0);
            self.sure[i] += self.dt * (5.0 * near * (1.0 - self.sure[i]) - self.sure[i] / 8.0);
        }
        if all < 1.0 { 0.0 } else { wrong / all }
    }

    fn news(&mut self, surprise: f32, cut: bool) {
        let (mean, spread) = self.usual;
        let new = cut || surprise > mean + 3.0 * spread + 0.06;
        let k = self.dt / 2.0;
        self.usual = (mean + (surprise - mean) * k, spread + ((surprise - mean).abs() - spread) * k);
        if new && self.since_news > 0.6 {
            self.since_news = 0.0;
            self.gaze.news.push(self.gaze.looks.len());
        }
    }

    fn note(&mut self, state: State, surprise: f32) {
        self.gaze.looks.push(Look { x: self.at.0 / self.w as f32, y: self.at.1 / self.h as f32, state, surprise });
    }

    pub fn close(mut self) -> Gaze {
        let end = self.gaze.looks.len().saturating_sub(1);
        if let Some(r) = self.gaze.rests.last_mut() {
            r.to = end.max(r.from);
        }
        self.gaze.rests.retain(|r| r.from <= end);
        self.gaze
    }
}

/// `sounds`: moments in seconds from the beginning of the piece where something is suddenly heard, and how strong.
pub fn live(file: &Path, info: &Info, piece: Piece, sounds: &[(f64, f32)]) -> Result<Gaze> {
    let (w, h) = super::watch::small_size(info.picture.ok_or("there is no picture in this file")?);
    let fps = info.fps.clamp(1.0, 30.0);
    let mut film = Frames::open(file, w, h, fps, piece)?;
    let mut eye = LivingEye::new(w, h, fps);
    let mut heard = vec![0f32; 0];
    for (t, s) in sounds {
        let i = (t.max(0.0) * fps) as usize;
        if heard.len() <= i {
            heard.resize(i + 1, 0.0);
        }
        heard[i] = heard[i].max(*s);
    }
    let mut rgb = Vec::new();
    while film.next(&mut rgb) {
        let i = eye.gaze.looks.len();
        eye.see(&rgb, heard.get(i).copied().unwrap_or(0.0));
    }
    if eye.gaze.looks.is_empty() { Err("no picture could be read from this file".into()) } else { Ok(eye.close()) }
}

fn times(n: usize) -> String {
    if n == 1 { "once".into() } else { format!("{n} times") }
}

impl Gaze {
    /// The way of the eye as lines of the timeline. `from`: where the piece begins in the film.
    pub fn events(&self, from: f64) -> Vec<Event> {
        let at = |i: usize| from + i as f64 / self.fps;
        let mut out: Vec<(usize, usize, &str, Event)> = Vec::new();
        for r in &self.rests {
            let end = r.to.min(self.looks.len() - 1);
            let (a, b) = (self.looks[r.from.min(end)], self.looks[end]);
            let (first, last) = (place(a.x, a.y), place(b.x, b.y));
            let seconds = (end + 1 - r.from.min(end)) as f64 / self.fps;
            let why = match r.why {
                Why::Begin => "it begins there",
                Why::Change => "something changed or moved there",
                Why::Shape => "it stands out there",
            };
            // Looks that stay in one part of the picture are told once.
            if let Some((_, stop, spot, e)) = out.last_mut() {
                if *spot == first && first == last {
                    *stop = end;
                    e.end = at(end + 1);
                    e.weight = if e.end - e.start >= 0.8 { 0.45 } else { 0.2 };
                    continue;
                }
            }
            let text = if first == last { format!("the eye looks {first}: {why}") } else { format!("the eye follows something from {first} to {last}") };
            let weight = if first != last || seconds >= 0.8 { 0.45 } else { 0.2 };
            out.push((r.from, end, last, Event::new(at(r.from.min(end)), at(end + 1), Sense::Eyes, "look", weight, text)));
        }
        let mut events: Vec<Event> = out.into_iter().map(|o| o.3).collect();
        events.extend(self.news.iter().map(|i| Event::new(at(*i), at(*i), Sense::Eyes, "new", 0.3, "the picture no longer fits what the eye remembered: something new begins")));
        events
    }

    pub fn sentence(&self) -> String {
        let seconds = self.looks.len() as f64 / self.fps;
        let share = |s: State| self.looks.iter().filter(|l| l.state == s).count() as f64 / self.looks.len().max(1) as f64 * 100.0;
        let by_change = self.rests.iter().filter(|r| r.why == Why::Change).count();
        format!(
            "the living eye rested {} ({:.1} a second), {} because something moved or changed there; it followed something for {:.0}% of the time; something new began {}",
            times(self.rests.len()),
            self.rests.len() as f64 / seconds.max(0.1),
            times(by_change),
            share(State::Follow),
            times(self.news.len())
        )
    }

    /// The film as this eye had it: sharp at one point, softer and paler around it, with the way it went.
    pub fn show(&self, file: &Path, info: &Info, piece: Piece, to: &Path) -> Result<()> {
        const TRAIL: usize = 24;
        const LIT: Rgb = [255, 120, 190];
        let (pw, ph) = info.picture.ok_or("there is no picture in this file")?;
        let k = (960.0 / pw.max(ph) as f64).min(1.0);
        let even = |v: usize| (((v as f64 * k) / 2.0).round() as usize * 2).max(16);
        let (w, h) = (even(pw), even(ph));
        let ppd = w.max(h) as f32 / VIEW;
        let mut film = Frames::open(file, w, h, self.fps, piece)?;
        let mut c = tool("ffmpeg");
        c.args(["-y", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", &format!("{w}x{h}"), "-r", &format!("{:.5}", self.fps), "-i", "-"]);
        input(&mut c, file, piece);
        c.args(["-map", "0:v", "-map", "1:a?", "-c:v", "libx264", "-crf", "20", "-pix_fmt", "yuv420p", "-c:a", "aac", "-shortest", "-movflags", "+faststart"]).arg(std::path::absolute(to).unwrap_or_else(|_| to.to_path_buf()));
        let mut child = c.stdin(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|e| format!("ffmpeg: {e}"))?;
        let mut pipe = child.stdin.take().ok_or("ffmpeg takes no picture")?;
        let mut rgb = Vec::new();
        for (i, look) in self.looks.iter().enumerate() {
            if !film.next(&mut rgb) {
                break;
            }
            let sharp = Canvas { w, h, px: std::mem::take(&mut rgb) };
            // Two softer copies, made small and read back smoothly.
            let (soft, faint) = (sharp.sized(w / 5, h / 5), sharp.sized(w / 16, h / 16));
            let read = |c: &Canvas, x: usize, y: usize, ch: usize| {
                let (u, v) = (((x as f32 + 0.5) / w as f32 * c.w as f32 - 0.5).max(0.0), ((y as f32 + 0.5) / h as f32 * c.h as f32 - 0.5).max(0.0));
                let (a, b) = (u as usize, v as usize);
                let (a2, b2, fu, fv) = ((a + 1).min(c.w - 1), (b + 1).min(c.h - 1), u.fract(), v.fract());
                let p = |x: usize, y: usize| c.px[(y * c.w + x) * 3 + ch] as f32;
                (p(a, b) * (1.0 - fu) + p(a2, b) * fu) * (1.0 - fv) + (p(a, b2) * (1.0 - fu) + p(a2, b2) * fu) * fv
            };
            let (gx, gy) = (look.x * w as f32, look.y * h as f32);
            let blind = if look.state == State::Jump { 1.0 } else { 0.0 };
            let mut out = Canvas { w, h, px: vec![0; w * h * 3] };
            for y in 0..h {
                for x in 0..w {
                    let e = (x as f32 - gx).hypot(y as f32 - gy) / ppd;
                    let a = ((e - 2.2) / 3.5).clamp(0.0, 1.0).max(blind * 0.8);
                    let b = ((e - 6.0) / 9.0).clamp(0.0, 1.0);
                    let j = (y * w + x) * 3;
                    let mut p = [0f32; 3];
                    for (ch, p) in p.iter_mut().enumerate() {
                        let s = sharp.px[j + ch] as f32;
                        let m = if a > 0.0 { s + (read(&soft, x, y, ch) - s) * a } else { s };
                        *p = if b > 0.0 { m + (read(&faint, x, y, ch) - m) * b } else { m };
                    }
                    let grey = 0.3 * p[0] + 0.59 * p[1] + 0.11 * p[2];
                    let pale = 0.45 * b;
                    (0..3).for_each(|ch| out.px[j + ch] = ((p[ch] + (grey - p[ch]) * pale) * (1.0 - 0.18 * b)) as u8);
                }
            }
            let back = &self.looks[i.saturating_sub(TRAIL)..=i];
            for pair in back.windows(2) {
                out.line((pair[0].x * w as f32, pair[0].y * h as f32), (pair[1].x * w as f32, pair[1].y * h as f32), 1.0, [150, 110, 255]);
            }
            let r = 2.2 * ppd;
            let steps = (r * 7.0) as usize;
            for s in 0..steps {
                let a = s as f32 / steps as f32 * std::f32::consts::TAU;
                out.disc(gx + a.cos() * r, gy + a.sin() * r, if look.state == State::Follow { 2.0 } else { 1.0 }, LIT);
            }
            out.fill(0, h as i32 - 5, (look.surprise * 3.0).min(1.0).mul_add(w as f32, 0.0) as i32, 5, LIT);
            if pipe.write_all(&out.px).is_err() {
                break;
            }
            rgb = sharp.px;
        }
        drop(pipe);
        if child.wait().map_err(|e| e.to_string())?.success() { Ok(()) } else { Err(format!("{} could not be written", to.display())) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: usize = 160;
    const H: usize = 90;

    fn picture(spots: &[(f32, f32, f32)]) -> Vec<u8> {
        let mut c = Canvas::new(W, H, [90, 92, 96]);
        spots.iter().for_each(|s| c.disc(s.0, s.1, s.2, [240, 220, 120]));
        c.px
    }

    fn off(g: &Look, x: f32, y: f32) -> f32 {
        (g.x * W as f32 - x).hypot(g.y * H as f32 - y) / (W as f32 / VIEW)
    }

    #[test]
    fn it_goes_to_what_appears() {
        let mut eye = LivingEye::new(W, H, 30.0);
        (0..45).for_each(|_| eye.see(&picture(&[(80.0, 45.0, 5.0)]), 0.0));
        (0..20).for_each(|_| eye.see(&picture(&[(80.0, 45.0, 5.0), (135.0, 20.0, 5.0)]), 0.0));
        let g = eye.close();
        assert!(g.looks[45..].iter().any(|l| off(l, 135.0, 20.0) < 2.5), "it never looked there");
    }

    #[test]
    fn it_follows_what_moves() {
        let mut eye = LivingEye::new(W, H, 30.0);
        (0..75).for_each(|i| eye.see(&picture(&[(20.0 + 1.5 * i as f32, 45.0, 5.0)]), 0.0));
        let g = eye.close();
        let near = g.looks[30..].iter().enumerate().filter(|(i, l)| off(l, 20.0 + 1.5 * (i + 30) as f32, 45.0) < 3.0).count();
        assert!(near > 25, "near it in only {near} of 45 frames");
        assert!(g.looks.iter().filter(|l| l.state == State::Follow).count() > 20);
    }

    #[test]
    fn it_rests_and_jumps_at_a_living_pace() {
        let spots: Vec<_> = (0..14).map(|i| ((i * 47 % 150) as f32 + 5.0, (i * 31 % 80) as f32 + 5.0, 3.0)).collect();
        let still = picture(&spots);
        let mut eye = LivingEye::new(W, H, 30.0);
        (0..300).for_each(|_| eye.see(&still, 0.0));
        let g = eye.close();
        let pace = g.rests.len() as f32 / 10.0;
        assert!((1.2..4.5).contains(&pace), "{pace} rests a second");
        assert!(g.looks.iter().all(|l| (0.0..=1.0).contains(&l.x) && (0.0..=1.0).contains(&l.y)));
    }

    #[test]
    fn its_way_is_told_in_the_timeline() {
        let mut eye = LivingEye::new(W, H, 30.0);
        (0..90).for_each(|i| eye.see(&picture(&[(15.0 + 1.5 * i as f32, 45.0, 5.0)]), 0.0));
        let told = eye.close().events(10.0);
        assert!(told.iter().any(|e| e.text.contains("follows something from") && e.text.ends_with("right")), "{:?}", told.iter().map(|e| &e.text).collect::<Vec<_>>());
        assert!(told.iter().all(|e| e.start >= 10.0 && e.end <= 13.01 && e.end >= e.start));
    }

    #[test]
    fn a_sudden_sound_makes_it_go_sooner_and_a_cut_is_news() {
        let still = picture(&[(40.0, 30.0, 4.0), (120.0, 60.0, 4.0), (80.0, 45.0, 4.0)]);
        let first_after = |sound: bool| {
            let mut eye = LivingEye::new(W, H, 30.0);
            (0..60).for_each(|i| eye.see(&still, if sound && (20..23).contains(&i) { 1.0 } else { 0.0 }));
            let g = eye.close();
            g.rests.iter().map(|r| r.from).find(|f| *f > 20).unwrap_or(999)
        };
        assert!(first_after(true) < first_after(false));
        let mut eye = LivingEye::new(W, H, 30.0);
        (0..60).for_each(|i| eye.see(&if i < 30 { vec![30; W * H * 3] } else { vec![220; W * H * 3] }, 0.0));
        assert_eq!(eye.close().news, vec![30]);
    }
}
