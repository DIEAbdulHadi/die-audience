//! How loud, when nothing is there, and from which side.

use super::{Sound, ev, median};
use crate::timeline::Event;

/// Loudness steps per second.
pub const STEPS: usize = 100;
const BLOCK: f64 = 1.0 / STEPS as f64;

pub fn db(power: f64) -> f64 {
    10.0 * power.max(1e-12).log10()
}

/// Mean square of both sides in each 10 ms, with the largest value met in it.
/// Sides are squared before they are joined, so opposite phases do not cancel.
pub fn blocks(s: &Sound) -> Vec<(f64, f32)> {
    let step = (s.rate as usize / STEPS).max(1);
    s.left
        .chunks(step)
        .zip(s.right.chunks(step))
        .map(|(l, r)| {
            let power = l.iter().chain(r).map(|v| (*v as f64).powi(2)).sum::<f64>() / (l.len() + r.len()).max(1) as f64;
            (power, l.iter().chain(r).fold(0.0f32, |m, v| m.max(v.abs())))
        })
        .collect()
}

/// The level below which a block counts as quiet, set by how loud the loud parts are.
pub fn floor_of(blocks: &[(f64, f32)]) -> f64 {
    let mut l: Vec<f64> = blocks.iter().map(|b| db(b.0)).collect();
    l.sort_by(f64::total_cmp);
    let loud = l.get(l.len() * 95 / 100).copied().unwrap_or(-120.0);
    (loud - 35.0).clamp(-60.0, -45.0)
}

/// Stretches under the floor, as (from, to, truly digital).
pub fn silences(blocks: &[(f64, f32)], floor: f64) -> Vec<(f64, f64, bool)> {
    let mut runs: Vec<(usize, usize)> = Vec::new();
    for (i, b) in blocks.iter().enumerate() {
        if db(b.0) >= floor {
            continue;
        }
        match runs.last_mut() {
            // A breath of 30 ms barely over the floor does not end a silence, a click does.
            Some(r) if i - r.1 <= 3 && blocks[r.1..i].iter().all(|b| db(b.0) < floor + 6.0) => r.1 = i + 1,
            _ => runs.push((i, i + 1)),
        }
    }
    runs.iter()
        .filter(|r| r.1 - r.0 >= 25)
        .map(|&(a, b)| {
            let mut peaks: Vec<f32> = blocks[a..b].iter().map(|b| b.1).collect();
            peaks.sort_by(f32::total_cmp);
            // Nine blocks in ten under -80 dB: digital nothing, not a quiet room.
            (a as f64 * BLOCK, b as f64 * BLOCK, peaks[peaks.len() * 9 / 10] < 1e-4)
        })
        .collect()
}

/// The two filters of ITU BS.1770, so that the level agrees with what other meters say.
fn weighted(x: &[f32], rate: f64) -> Vec<f64> {
    use std::f64::consts::PI;
    let k = (PI * 1681.974450955533 / rate).tan();
    let q = 0.7071752369554196;
    let vh = 10f64.powf(3.999843853973347 / 20.0);
    let vb = vh.powf(0.4996667741545416);
    let a0 = 1.0 + k / q + k * k;
    let shelf = [(vh + vb * k / q + k * k) / a0, 2.0 * (k * k - vh) / a0, (vh - vb * k / q + k * k) / a0, 2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0];
    let k = (PI * 38.13547087602444 / rate).tan();
    let q = 0.5003270373238773;
    let a0 = 1.0 + k / q + k * k;
    let high = [1.0, -2.0, 1.0, 2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0];
    let mut out: Vec<f64> = x.iter().map(|v| *v as f64).collect();
    for [b0, b1, b2, a1, a2] in [shelf, high] {
        let (mut s1, mut s2) = (0.0, 0.0);
        for v in out.iter_mut() {
            let y = b0 * *v + s1;
            s1 = b1 * *v - a1 * y + s2;
            s2 = b2 * *v - a2 * y;
            *v = y;
        }
    }
    out
}

/// Weighted power of each 10 ms, both sides added.
pub fn loud_blocks(s: &Sound) -> Vec<f64> {
    let step = (s.rate as usize / STEPS).max(1);
    let (l, r) = (weighted(&s.left, s.rate as f64), weighted(&s.right, s.rate as f64));
    l.chunks(step).zip(r.chunks(step)).map(|(l, r)| (l.iter().map(|v| v * v).sum::<f64>() + r.iter().map(|v| v * v).sum::<f64>()) / l.len().max(1) as f64).collect()
}

fn lufs(power: f64) -> f64 {
    db(power) - 0.691
}

fn mean(v: &[f64]) -> f64 {
    v.iter().sum::<f64>() / v.len().max(1) as f64
}

/// Gated loudness of the whole film in LUFS; None when nothing passes the gate.
pub fn integrated(p: &[f64]) -> Option<f64> {
    let blocks: Vec<f64> = (0..p.len().saturating_sub(39)).step_by(10).map(|i| mean(&p[i..i + 40])).collect();
    let blocks = if blocks.is_empty() && !p.is_empty() { vec![mean(p)] } else { blocks };
    let gated: Vec<f64> = blocks.into_iter().filter(|b| lufs(*b) > -70.0).collect();
    if gated.is_empty() {
        return None;
    }
    let gate = lufs(mean(&gated)) - 10.0;
    let kept: Vec<f64> = gated.into_iter().filter(|b| lufs(*b) > gate).collect();
    (!kept.is_empty()).then(|| lufs(mean(&kept)))
}

fn word(level: f64) -> &'static str {
    match level {
        l if l > -12.0 => "very loud",
        l if l > -18.0 => "loud",
        l if l > -26.0 => "medium",
        l if l > -36.0 => "soft",
        _ => "very quiet",
    }
}

/// The overall level once, then only real changes and how the sound ends.
pub fn loudness(p: &[f64], quiet: &[(f64, f64, bool)], out: &mut Vec<Event>) {
    let total = p.len() as f64 * BLOCK;
    let Some(all) = integrated(p) else { return };
    out.push(ev(0.0, total, "loudness", 0.55, format!("the sound is {} overall ({all:.1} LUFS)", word(all))));

    // Sums so that the mean of any stretch is one subtraction.
    let mut sum = vec![0.0; p.len() + 1];
    p.iter().enumerate().for_each(|(i, v)| sum[i + 1] = sum[i] + v);
    let level = |a: usize, b: usize| lufs((sum[b] - sum[a]) / (b - a).max(1) as f64).max(-60.0);
    let hushed = |a: usize, b: usize| quiet.iter().any(|q| q.0 < b as f64 * BLOCK - 0.05 && q.1 > a as f64 * BLOCK + 0.05);

    // Two seconds before against two seconds after, every tenth of a second.
    let half = 2 * STEPS;
    let mut steps: Vec<(f64, usize)> = Vec::new();
    let mut i = half;
    while i + half <= p.len() {
        let d = level(i, i + half) - level(i - half, i);
        if d.abs() >= 6.0 && !hushed(i - half, i + half) {
            steps.push((d, i));
        }
        i += 10;
    }
    steps.sort_by(|a, b| b.0.abs().total_cmp(&a.0.abs()));
    let mut taken: Vec<usize> = Vec::new();
    for (d, at) in steps {
        if taken.len() >= 6 || taken.iter().any(|t| t.abs_diff(at) < 2 * half) {
            continue;
        }
        taken.push(at);
        // How long the half second level takes to cross the middle of the change.
        let (before, after) = (level(at - half, at), level(at, at + half));
        let part = |i: usize| (level(i.saturating_sub(25), (i + 25).min(p.len())) - before) / (after - before);
        let early = (at - half..at + half).rev().find(|&i| part(i) < 0.2).unwrap_or(at - half);
        let late = (early..at + half).find(|&i| part(i) > 0.8).unwrap_or(at + half);
        let slow = late.saturating_sub(early) > 120;
        let verb = match (d > 0.0, slow) {
            (true, false) => "gets louder suddenly",
            (true, true) => "swells",
            (false, false) => "drops suddenly",
            (false, true) => "gets gradually quieter",
        };
        let (a, b) = if slow { (early, late) } else { (at, at) };
        out.push(ev(a as f64 * BLOCK, b as f64 * BLOCK, "loudness", (d.abs() / 16.0) as f32 + 0.15, format!("the sound {verb} ({d:+.0} dB, from {before:.0} to {after:.0} LUFS)")));
    }
    ending(p, all, &level, out);
}

fn ending(p: &[f64], all: f64, level: &impl Fn(usize, usize) -> f64, out: &mut Vec<Event>) {
    let n = p.len();
    if n < 3 * STEPS {
        return;
    }
    let total = n as f64 * BLOCK;
    // Encoders often leave a few empty milliseconds at the end; step over them.
    let mut end = n;
    while end > n - 15 && lufs(p[end - 1]) < -60.0 {
        end -= 1;
    }
    if level(end - 10, end) > all - 8.0 {
        out.push(ev(total, total, "loudness", 0.45, "the sound is cut off at the very end, still loud"));
        return;
    }
    // Half second steps backwards for as long as the level keeps falling.
    let (mut at, mut last) = (end, level(end - 50, end));
    while at >= 100 && end - at < 6 * STEPS {
        let earlier = level(at - 100, at - 50);
        if earlier < last + 0.5 {
            break;
        }
        last = earlier;
        at -= 50;
    }
    let drop = last - level(end - 50, end);
    if drop >= 15.0 && end - at >= STEPS {
        let from = at.saturating_sub(50) as f64 * BLOCK;
        out.push(ev(from, total, "loudness", 0.6, format!("the sound fades out to the end ({drop:.0} dB over {:.1} s)", total - from)));
    }
}

/// Times where the sound really travels between left and right, or sits on one side.
pub fn sides(s: &Sound, floor: f64, out: &mut Vec<Event>) {
    let step = (s.rate as usize / 20).max(1);
    let power = |x: &[f32]| x.iter().map(|v| (*v as f64).powi(2)).sum::<f64>() / x.len().max(1) as f64;
    // -1 is fully left, 1 fully right; None where it is too quiet to say.
    let pan: Vec<Option<f64>> = s
        .left
        .chunks(step)
        .zip(s.right.chunks(step))
        .map(|(l, r)| {
            let (a, b) = (power(l), power(r));
            (db((a + b) / 2.0) > floor).then(|| (b.sqrt() - a.sqrt()) / (a.sqrt() + b.sqrt()))
        })
        .collect();
    let smooth: Vec<Option<f64>> = (0..pan.len())
        .map(|i| {
            let near: Vec<f64> = pan[i.saturating_sub(5)..(i + 6).min(pan.len())].iter().flatten().copied().collect();
            pan[i].and(median(&near))
        })
        .collect();
    let side = |v: f64| if v < -0.15 { "the left" } else if v > 0.15 { "the right" } else { "the middle" };
    let mut moves = Vec::new();
    for run in smooth.split(|p| p.is_none()).scan(0usize, |at, run| {
        let from = *at;
        *at += run.len() + 1;
        Some((from, run))
    }) {
        let (start, v): (usize, Vec<f64>) = (run.0, run.1.iter().flatten().copied().collect());
        // Turning points: a new leg begins when the pan goes back by more than 0.15.
        let (mut from, mut tip, mut dir) = (0, 0, 0.0);
        for i in 1..=v.len() {
            let done = i == v.len();
            if !done && dir == 0.0 {
                if (v[i] - v[from]).abs() > 0.15 {
                    dir = (v[i] - v[from]).signum();
                    tip = i;
                }
                continue;
            }
            if !done && (v[i] - v[tip]) * dir > 0.0 {
                tip = i;
            } else if dir != 0.0 && (done || (v[tip] - v[i]) * dir > 0.15) {
                // Trim the still parts at both ends, they are not the movement.
                let travel = v[tip] - v[from];
                let a = (from..tip).rev().find(|&k| (v[k] - v[from]).abs() <= 0.1 * travel.abs()).unwrap_or(from);
                let b = (a..=tip).find(|&k| (v[k] - v[from]).abs() >= 0.9 * travel.abs()).unwrap_or(tip);
                if travel.abs() >= 0.4 && (6..=120).contains(&(b - a)) {
                    moves.push((travel.abs(), (start + a) as f64 / 20.0, (start + b) as f64 / 20.0, side(v[a]), side(v[b])));
                }
                from = tip;
                tip = i.min(v.len() - 1);
                dir = -dir;
            }
        }
    }
    moves.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (travel, a, b, from, to) in moves.into_iter().take(5) {
        if from != to {
            out.push(ev(a, b, "side", 0.25 + travel as f32 * 0.4, format!("the sound moves from {from} to {to}")));
        }
    }
    let known: Vec<f64> = smooth.iter().flatten().copied().collect();
    if let Some(m) = median(&known).filter(|m| m.abs() > 0.4) {
        out.push(ev(0.0, pan.len() as f64 / 20.0, "side", 0.45, format!("most of the sound comes from {}", side(m))));
    }
}
