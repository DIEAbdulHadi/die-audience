//! Stretches that hold steady pitches: a single tone, or music.

use super::fft::Spectrum;
use super::level::db;
use super::pitch::{self, Pitch};
use super::{Sound, ev};
use crate::timeline::Event;

const N: usize = 4096;
const HOP: usize = 1024;

/// For each frame, the share of its energy in peaks that are still there a fifth of a second away.
fn steadiness(s: &Sound, floor: f64) -> Vec<f64> {
    let spec = Spectrum::new(N);
    let hz = s.rate as f64 / N as f64;
    let (a, b) = ((60.0 / hz) as usize, (5000.0 / hz) as usize);
    let frames: Vec<(Vec<usize>, Vec<f64>, bool)> = (0..s.mono.len() / HOP)
        .map(|i| {
            let p: Vec<f64> = spec.at(&s.mono, i * HOP)[..b + 3].iter().map(|m| (*m as f64).powi(2)).collect();
            let peaks = (a..b)
                .filter(|&k| {
                    let near = &p[k.saturating_sub(12)..(k + 13).min(p.len())];
                    p[k] > p[k - 1] && p[k] >= p[k + 1] && p[k] > 6.0 * near.iter().sum::<f64>() / near.len() as f64
                })
                .collect();
            let level = p[a..b].iter().sum::<f64>();
            (peaks, p, db(level / 2.0) > floor)
        })
        .collect();
    // Frames four apart share no samples, so chance peaks of noise do not repeat.
    const APART: usize = 4;
    (0..frames.len())
        .map(|i| {
            let (peaks, p, heard) = &frames[i];
            if !heard {
                return 0.0;
            }
            let again = |k: usize, j: Option<usize>| j.and_then(|j| frames.get(j)).is_some_and(|f| f.0.iter().any(|&o| o.abs_diff(k) <= 1));
            let kept: f64 = peaks.iter().filter(|&&k| again(k, i.checked_sub(APART)) || again(k, Some(i + APART))).map(|&k| p[k - 2..k + 3].iter().sum::<f64>()).sum();
            (kept / (p[a..b].iter().sum::<f64>() + 1e-12)).min(1.0)
        })
        .collect()
}

/// Returns the stretches so that the caller can say whether they had a beat.
pub fn music(s: &Sound, p: &[Pitch], beats: &[f64], floor: f64, out: &mut Vec<Event>) {
    let share = steadiness(s, floor);
    let per = s.rate as f64 / HOP as f64;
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
        match pitch::level_of(p, s.rate, from, to) {
            Some(n) if !beat => out.push(ev(from, to, "tone", weight, format!("one steady tone, {n}"))),
            _ => {
                let pulse = if beat { "with a beat" } else { "no clear beat" };
                out.push(ev(from, to, "music", weight, format!("music-like sound, steady notes held, {pulse}")));
            }
        }
    }
}
