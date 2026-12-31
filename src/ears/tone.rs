//! Stretches that hold steady pitches: a single tone, or music.

use super::fft::Spectrum;
use super::level::db;
use super::pitch::{self, Pitch};
use super::ev;
use crate::timeline::Event;
use std::collections::VecDeque;

const N: usize = 4096;
pub const HOP: usize = 1024;
/// Frames four apart share no samples, so chance peaks of noise do not repeat.
const APART: usize = 4;

struct Frame {
    peaks: Vec<usize>,
    p: Vec<f64>,
    level: f64,
}

/// For each frame, the share of its energy in peaks that are still there a fifth of a second away.
/// Only the frames that are still needed for a comparison are kept.
pub struct Steadiness {
    spec: Spectrum,
    a: usize,
    b: usize,
    near: VecDeque<Frame>,
    /// Number of the first frame in `near`.
    first: usize,
    /// (share, level in dB) of each finished frame.
    done: Vec<(f64, f64)>,
}

impl Steadiness {
    pub fn new(rate: u32) -> Self {
        let hz = rate as f64 / N as f64;
        Self { spec: Spectrum::new(N), a: (60.0 / hz) as usize, b: (5000.0 / hz) as usize, near: VecDeque::new(), first: 0, done: Vec::new() }
    }

    /// The next frame, centred on `centre` of the sound that is open.
    pub fn frame(&mut self, mono: &[f32], centre: usize) {
        let (a, b) = (self.a, self.b);
        let p: Vec<f64> = self.spec.at(mono, centre)[..b + 3].iter().map(|m| (*m as f64).powi(2)).collect();
        let peaks = (a..b)
            .filter(|&k| {
                let near = &p[k.saturating_sub(12)..(k + 13).min(p.len())];
                p[k] > p[k - 1] && p[k] >= p[k + 1] && p[k] > 6.0 * near.iter().sum::<f64>() / near.len() as f64
            })
            .collect();
        let level = p[a..b].iter().sum::<f64>();
        self.near.push_back(Frame { peaks, p, level: db(level / 2.0) });
        if self.near.len() + self.first > self.done.len() + APART {
            self.settle();
        }
    }

    fn settle(&mut self) {
        let i = self.done.len();
        let get = |j: usize| j.checked_sub(self.first).and_then(|j| self.near.get(j));
        let Some(f) = get(i) else { return };
        let again = |k: usize, j: Option<usize>| j.and_then(get).is_some_and(|f| f.peaks.iter().any(|&o| o.abs_diff(k) <= 1));
        let kept: f64 = f.peaks.iter().filter(|&&k| again(k, i.checked_sub(APART)) || again(k, Some(i + APART))).map(|&k| f.p[k - 2..k + 3].iter().sum::<f64>()).sum();
        let settled = ((kept / (f.p[self.a..self.b].iter().sum::<f64>() + 1e-12)).min(1.0), f.level);
        self.done.push(settled);
        while self.first + APART < self.done.len() {
            self.near.pop_front();
            self.first += 1;
        }
    }

    /// The shares of all frames, nothing where the frame is too quiet to be heard.
    pub fn close(mut self, floor: f64) -> Vec<f64> {
        while self.done.len() < self.first + self.near.len() {
            self.settle();
        }
        self.done.iter().map(|&(share, level)| if level > floor { share } else { 0.0 }).collect()
    }
}

/// Returns the stretches so that the caller can say whether they had a beat.
pub fn music(share: &[f64], rate: u32, p: &[Pitch], beats: &[f64], out: &mut Vec<Event>) {
    let per = rate as f64 / HOP as f64;
    let mut runs: Vec<(usize, usize)> = Vec::new();
    for i in 0..share.len() {
        let near = &share[i.saturating_sub(5)..(i + 6).min(share.len())];
        if near.iter().sum::<f64>() / (near.len() as f64) < 0.38 {
            continue;
        }
        match runs.last_mut() {
            Some(r) if (i - r.1) as f64 / per < 2.5 => r.1 = i,
            _ => runs.push((i, i)),
        }
    }
    for (a, b) in runs {
        let (from, to) = (a as f64 / per, (b + 1) as f64 / per);
        if to - from < 1.5 {
            continue;
        }
        let beat = beats.iter().filter(|t| (from..to).contains(*t)).count() >= 4;
        let weight = (0.45 + (to - from) / 60.0).min(0.7) as f32;
        match pitch::level_of(p, rate, from, to) {
            Some(n) if !beat => out.push(ev(from, to, "tone", weight, format!("one steady tone, {n}"))),
            _ => {
                let pulse = if beat { "with a beat" } else { "no clear beat" };
                out.push(ev(from, to, "music", weight, format!("music-like sound, steady notes held, {pulse}")));
            }
        }
    }
}
