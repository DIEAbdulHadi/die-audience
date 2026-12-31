//! Sounds that begin suddenly, what they are like, and noise that sweeps past.

use super::fft::{Spectrum, main_tone};
use super::level::db;
use super::pitch::{midi, note};
use super::{ev, median};
use crate::timeline::Event;

pub const HOP: usize = 256;
const N: usize = 1024;

/// How much new energy arrives in each frame, compared with two frames before.
pub struct Flux {
    spec: Spectrum,
    past: [Vec<f32>; 2],
    pub done: Vec<f32>,
}

impl Flux {
    pub fn new() -> Self {
        Self { spec: Spectrum::new(N), past: [vec![0.0; N / 2], vec![0.0; N / 2]], done: Vec::new() }
    }

    /// The next frame, centred on `centre` of the sound that is open.
    pub fn frame(&mut self, mono: &[f32], centre: usize) {
        let mag: Vec<f32> = self.spec.at(mono, centre).iter().map(|m| (1.0 + 100.0 * m).ln()).collect();
        let i = self.done.len();
        let old = &self.past[i % 2];
        // Neighbouring bins are allowed for, so a voice that wavers is not a new sound.
        let rise: f32 = (0..N / 2).map(|k| (mag[k] - old[k.saturating_sub(1)..(k + 2).min(N / 2)].iter().fold(0.0f32, |m, v| m.max(*v))).max(0.0)).sum();
        self.past[i % 2] = mag;
        self.done.push(rise);
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub time: f64,
    /// dB by which the 50 ms after are over the 50 ms before.
    pub rise: f64,
    /// How far it stands out, flux and rise together.
    pub strength: f64,
}

fn power(x: &[f32], a: usize, b: usize) -> f64 {
    let part = x.get(a.min(x.len())..b.min(x.len())).unwrap_or(&[]);
    // Missing samples are silence, so the sum is divided by the length asked for.
    part.iter().map(|v| (*v as f64).powi(2)).sum::<f64>() / b.saturating_sub(a).max(1) as f64
}

/// The sample where the sound steps up most, near a frame of the flux.
fn sharpen(x: &[f32], rate: f64, rough: usize) -> usize {
    let w = (rate * 0.005) as usize;
    let from = rough.saturating_sub((rate * 0.03) as usize);
    let to = (rough + (rate * 0.03) as usize).min(x.len());
    let step = (w / 5).max(1);
    let best = (from..to).step_by(step).map(|i| (i, power(x, i, i + w) - power(x, i.saturating_sub(w), i))).max_by(|a, b| a.1.total_cmp(&b.1));
    best.map_or(rough, |b| b.0)
}

/// Looks for hits frame by frame of the flux, which must be complete.
pub struct Hits<'a> {
    flux: &'a [f32],
    typical: f64,
    floor: f64,
    rate: f64,
    spec: Spectrum,
    long: Spectrum,
    pub found: Vec<Hit>,
    /// What each hit is like, for those that rise enough to be told.
    pub like: Vec<Option<(&'static str, String)>>,
}

impl<'a> Hits<'a> {
    pub fn new(flux: &'a [f32], floor: f64, rate: u32) -> Self {
        let typical = median(&flux.iter().map(|v| *v as f64).collect::<Vec<_>>()).unwrap_or(0.0);
        Self { flux, typical, floor, rate: rate as f64, spec: Spectrum::new(2048), long: Spectrum::new(4096), found: Vec::new(), like: Vec::new() }
    }

    /// Frame `i` of the flux. `mono` is the sound that is open, which begins at value `first` of the whole.
    pub fn frame(&mut self, i: usize, mono: &[f32], first: usize) {
        let (flux, floor, rate) = (self.flux, self.floor, self.rate);
        let f = flux[i] as f64;
        if f < 4.0 || flux[i.saturating_sub(3)..(i + 4).min(flux.len())].iter().any(|v| *v > flux[i]) {
            return;
        }
        let around: Vec<f64> = flux[i.saturating_sub(22)..(i + 23).min(flux.len())].iter().map(|v| *v as f64).collect();
        let base = median(&around).unwrap_or(0.0);
        if f < base * 1.5 + 4.0 {
            return;
        }
        let at = sharpen(mono, rate, i * HOP - first);
        let w = (rate * 0.05) as usize;
        let after = db(power(mono, at, at + w));
        let rise = (after - db(power(mono, at.saturating_sub(w), at)).max(floor)).min(60.0);
        // Loud enough to be heard, and either a step in level or clearly new notes.
        if after < floor + 3.0 || (rise < 3.0 && f < 2.5 * base.max(self.typical) + 8.0) {
            return;
        }
        let time = (at + first) as f64 / rate;
        // Sound already there at the first instant did not begin suddenly: there is no before.
        if time < 0.05 {
            return;
        }
        if self.found.last().is_some_and(|h: &Hit| time - h.time < 0.05) {
            return;
        }
        let strength = rise.max(0.0) + 12.0 * (f / (base + self.typical + 4.0)).min(3.0);
        let hit = Hit { time, rise, strength };
        self.like.push((rise >= 7.0).then(|| character(mono, first, rate, &self.spec, &self.long, hit)));
        self.found.push(hit);
    }
}

/// What a hit is like. Only the characters that the numbers show are named.
fn character(mono: &[f32], first: usize, rate: f64, spec: &Spectrum, long: &Spectrum, h: Hit) -> (&'static str, String) {
    let at = (h.time * rate) as usize - first;
    let w = (rate * 0.01) as usize;
    let env: Vec<f64> = (0..150).map(|k| power(mono, at + k * w, at + (k + 1) * w)).collect();
    let peak = env[..6].iter().fold(0.0f64, |m, v| m.max(*v));
    // Seconds until it is 20 dB under its top.
    let dies = env.iter().skip(1).position(|v| *v < peak * 0.01).map_or(1.5, |k| (k + 1) as f64 * 0.01);
    let mag = spec.at(mono, at + 1024);
    let p: Vec<f64> = mag.iter().map(|m| (*m as f64).powi(2) + 1e-14).collect();
    let hz = rate / 2048.0;
    let total: f64 = p.iter().sum();
    let low = p[..(220.0 / hz) as usize].iter().sum::<f64>() / total;
    let top = (8000.0 / hz) as usize;
    let band = &p[(200.0 / hz) as usize..top];
    let flat = (band.iter().map(|v| v.ln()).sum::<f64>() / band.len() as f64).exp() / (band.iter().sum::<f64>() / band.len() as f64);
    let centre = p.iter().enumerate().map(|(k, v)| k as f64 * hz * v).sum::<f64>() / total;
    let numbers = format!("rises {:.0} dB, dies in {dies:.2} s", h.rise.max(0.0));
    // A click or noise has no tone of its own. For the rest, one is named only when it holds half
    // of everything, and only from 200 Hz: under that a short rumble of noise looks the same as a
    // tone. The finer spectrum is taken just after the start.
    let tone = |numbers: String| match main_tone(&long.at(mono, at + w + 2048), rate, 0.5).filter(|t| t.0 >= 200.0) {
        Some((f, _)) => format!("{numbers}, main tone {f:.0} Hz ({})", note(midi(f))),
        None => numbers,
    };
    if low > 0.6 && dies < 0.6 {
        ("low thump", tone(format!("{numbers}, {:.0}% of it under 220 Hz", low * 100.0)))
    } else if dies <= 0.04 {
        ("sharp click", format!("{numbers}, centre {centre:.0} Hz"))
    } else if (0.35..1.45).contains(&dies) && flat < 0.05 && env[30] < peak * 0.4 {
        ("ringing sound", tone(numbers))
    } else if flat > 0.3 {
        (if dies < 0.4 { "short burst of noise" } else { "crash of noise" }, numbers)
    } else if dies >= 1.45 {
        // It never fell 20 dB while we listened, so nothing is said about how it dies.
        ("sound that comes in and stays", tone(format!("rises {:.0} dB, centre {centre:.0} Hz", h.rise)))
    } else {
        ("sudden sound", tone(format!("{numbers}, centre {centre:.0} Hz")))
    }
}

/// Every hit is kept for the caller; only the ones that stand out are told.
pub fn tell(seconds: f64, hits: &[Hit], like: &[Option<(&'static str, String)>], out: &mut Vec<Event>) {
    let room = ((seconds / 30.0 * 8.0).ceil() as usize).max(4);
    let mut best: Vec<(Hit, &(&str, String))> = hits.iter().zip(like).filter_map(|(h, l)| Some((*h, l.as_ref()?))).collect();
    best.sort_by(|a, b| b.0.strength.total_cmp(&a.0.strength));
    let mut told: Vec<f64> = Vec::new();
    for (h, (what, numbers)) in best {
        if told.len() >= room || told.iter().any(|t| (t - h.time).abs() < 0.8) {
            continue;
        }
        told.push(h.time);
        // The step in level decides most of it, the newness of the sound the rest.
        let weight = (0.1 + h.rise / 30.0 + (h.strength - h.rise) / 360.0).min(0.95) as f32;
        out.push(ev(h.time, h.time, "hit", weight, format!("a {what} ({numbers})")));
    }
}

pub const STEP: usize = 512;

/// Whether each short frame is noise, how loud it is and where its middle lies.
pub struct Noise {
    spec: Spectrum,
    a: usize,
    b: usize,
    hz: f64,
    /// (flatness, level in dB, centre in Hz)
    pub done: Vec<(f64, f64, f64)>,
}

impl Noise {
    pub fn new(rate: u32) -> Self {
        let hz = rate as f64 / N as f64;
        Self { spec: Spectrum::new(N), a: (200.0 / hz) as usize, b: (8000.0 / hz) as usize, hz, done: Vec::new() }
    }

    /// The next frame, which begins at `from` of the sound that is open.
    pub fn frame(&mut self, mono: &[f32], from: usize) {
        let p: Vec<f64> = self.spec.at(mono, from)[self.a..self.b].iter().map(|m| (*m as f64).powi(2) + 1e-14).collect();
        let mean = p.iter().sum::<f64>() / p.len() as f64;
        let flat = (p.iter().map(|v| v.ln()).sum::<f64>() / p.len() as f64).exp() / mean;
        let centre = p.iter().enumerate().map(|(k, v)| (k + self.a) as f64 * self.hz * v).sum::<f64>() / (mean * p.len() as f64);
        self.done.push((flat, db(power(mono, from, from + N)), centre));
    }
}

/// Noise that comes up, passes and goes, with its direction when the middle pitch moves.
pub fn whooshes(done: &[(f64, f64, f64)], rate: u32, floor: f64, out: &mut Vec<Event>) {
    // (noise like, level in dB, centre in Hz)
    let frames: Vec<(bool, f64, f64)> = done.iter().map(|&(flat, level, centre)| (flat > 0.25 && level > floor + 6.0, level, centre)).collect();
    let per = rate as f64 / STEP as f64;
    let mut i = 0;
    while i < frames.len() {
        if !frames[i].0 {
            i += 1;
            continue;
        }
        let mut j = i;
        while j < frames.len() && (frames[j].0 || frames.get(j + 1).is_some_and(|f| f.0)) {
            j += 1;
        }
        let run = &frames[i..j];
        let seconds = run.len() as f64 / per;
        let top = (0..run.len()).max_by(|x, y| run[*x].1.total_cmp(&run[*y].1)).unwrap_or(0);
        let edge = (0.15 * per) as usize;
        let lowest = |x: &[(bool, f64, f64)]| x.iter().fold(f64::INFINITY, |m, f| m.min(f.1));
        let before = lowest(&frames[i.saturating_sub(edge)..i + 1]);
        let after = lowest(&frames[j - 1..(j + edge).min(frames.len())]);
        // It must swell to its top and leave again; a bang jumps there at once.
        if (0.2..=2.5).contains(&seconds) && top as f64 / per >= 0.08 && run[top].1 - before >= 9.0 && run[top].1 - after >= 9.0 {
            let third = (run.len() / 3).max(1);
            let mid = |x: &[(bool, f64, f64)]| median(&x.iter().map(|f| f.2).collect::<Vec<_>>()).unwrap_or(1.0);
            let (first, last) = (mid(&run[..third]), mid(&run[run.len() - third..]));
            let way = if last > first * 1.4 { " sweeping up" } else if first > last * 1.4 { " sweeping down" } else { "" };
            let start = i as f64 / per;
            out.push(ev(start, start + seconds, "whoosh", 0.6, format!("a whoosh{way} (noise that swells and passes, centre {first:.0} to {last:.0} Hz)")));
        }
        i = j.max(i + 1);
    }
}
