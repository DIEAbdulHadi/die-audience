//! Is there a steady beat, how fast, and where does each beat fall.

use super::onset::{HOP, Hit};
use super::{Sound, ev, median};
use crate::timeline::Event;

/// Onset strength: the flux over its own local average, a little smoothed.
fn pulse(flux: &[f32]) -> Vec<f64> {
    let raw: Vec<f64> = (0..flux.len())
        .map(|i| {
            let near = &flux[i.saturating_sub(17)..(i + 18).min(flux.len())];
            (flux[i] as f64 - near.iter().map(|v| *v as f64).sum::<f64>() / near.len() as f64).max(0.0)
        })
        .collect();
    let at = |i: isize| if i < 0 { 0.0 } else { raw.get(i as usize).copied().unwrap_or(0.0) };
    (0..raw.len() as isize).map(|i| 0.25 * at(i - 2) + 0.5 * at(i - 1) + at(i) + 0.5 * at(i + 1) + 0.25 * at(i + 2)).collect()
}

/// How alike the strength is to itself `lag` frames later, -1 to 1.
fn alike(x: &[f64], lag: usize) -> f64 {
    let mean = x.iter().sum::<f64>() / x.len().max(1) as f64;
    let base: f64 = x.iter().map(|v| (v - mean).powi(2)).sum();
    if base <= 1e-9 || lag >= x.len() {
        return 0.0;
    }
    let sum: f64 = x.iter().zip(&x[lag..]).map(|(a, b)| (a - mean) * (b - mean)).sum();
    sum / base * x.len() as f64 / (x.len() - lag) as f64
}

/// The best period in frames and how sure it is, for one window of the strength.
fn period(x: &[f64], per: f64) -> Option<(f64, f64)> {
    let (low, high) = ((0.25 * per) as usize, (1.3 * per) as usize);
    let acf: Vec<f64> = (0..high * 2 + 3).map(|l| if l >= low - 1 { alike(x, l) } else { 0.0 }).collect();
    // People tap near 110 a minute, so that speed wins between equals.
    let lean = |l: usize| (-0.5 * ((60.0 * per / l as f64 / 110.0).log2() / 0.9).powi(2)).exp();
    let best = (low..=high).filter(|&l| acf[l] >= acf[l - 1] && acf[l] >= acf[l + 1]).max_by(|&a, &b| (acf[a] * lean(a)).total_cmp(&(acf[b] * lean(b))))?;
    // A real beat comes back after two periods too.
    let twice = (2 * best - 2..=2 * best + 2).max_by(|&a, &b| acf[a].total_cmp(&acf[b]))?;
    if acf[best] < 0.25 || acf[twice] < 0.15 {
        return None;
    }
    let fine = |l: usize| {
        let (a, b, c) = (acf[l - 1], acf[l], acf[l + 1]);
        let d = a - 2.0 * b + c;
        l as f64 + if d < -1e-12 { (0.5 * (a - c) / d).clamp(-0.5, 0.5) } else { 0.0 }
    };
    Some((fine(twice) / 2.0, acf[best]))
}

/// Beats by dynamic programming: each one near a strong onset and near one period after the last.
fn track(x: &[f64], period: f64) -> Vec<usize> {
    let top = x.iter().fold(1e-9f64, |m, v| m.max(*v));
    let mut score = vec![0.0; x.len()];
    let mut back = vec![usize::MAX; x.len()];
    for t in 0..x.len() {
        let from = t.saturating_sub((period * 2.0) as usize);
        let to = t.saturating_sub((period * 0.5) as usize);
        let best = (from..to).map(|p| (score[p] - 4.0 * ((t - p) as f64 / period).ln().powi(2), p)).max_by(|a, b| a.0.total_cmp(&b.0));
        score[t] = x[t] / top;
        if let Some((s, p)) = best.filter(|b| b.0 > 0.0) {
            score[t] += s;
            back[t] = p;
        }
    }
    let tail = x.len().saturating_sub(period as usize + 1);
    let Some(mut t) = (tail..x.len()).max_by(|&a, &b| score[a].total_cmp(&score[b])) else { return Vec::new() };
    let mut beats = vec![t];
    while back[t] != usize::MAX {
        t = back[t];
        beats.push(t);
    }
    beats.reverse();
    beats
}

/// Finds the steady stretches, tells them and returns every beat time.
pub fn beats(s: &Sound, flux: &[f32], hits: &[Hit], out: &mut Vec<Event>) -> Vec<f64> {
    let per = s.rate as f64 / HOP as f64;
    let x = pulse(flux);
    let win = (8.0 * per) as usize;
    let hop = (2.0 * per) as usize;
    let starts: Vec<usize> = if x.len() <= win { vec![0] } else { (0..).map(|i| i * hop).take_while(|a| a + win <= x.len() + hop - 1).collect() };
    // Neighbouring windows with the same period are one stretch.
    let mut spans: Vec<(usize, usize, Vec<f64>, f64)> = Vec::new();
    for a in starts {
        let b = (a + win).min(x.len());
        if (b - a) as f64 / per < 3.0 {
            continue;
        }
        let Some((p, sure)) = period(&x[a..b], per) else { continue };
        match spans.last_mut() {
            Some(sp) if a <= sp.1 && (p / median(&sp.2).unwrap_or(p) - 1.0).abs() < 0.05 => {
                sp.1 = b;
                sp.2.push(p);
                sp.3 = sp.3.max(sure);
            }
            Some(sp) if a < sp.1 => {
                // Two tempos claim the same seconds: they share the overlap.
                let cut = (a + sp.1) / 2;
                sp.1 = cut;
                spans.push((cut, b, vec![p], sure));
            }
            _ => spans.push((a, b, vec![p], sure)),
        }
    }
    let mut all = Vec::new();
    for (a, b, periods, sure) in spans {
        let p = median(&periods).unwrap_or(1.0);
        let strong: Vec<f64> = {
            let mut v = x[a..b].to_vec();
            v.sort_by(f64::total_cmp);
            v
        };
        let enough = strong.get(strong.len() * 9 / 10).copied().unwrap_or(0.0) * 0.25;
        let mut found = track(&x[a..b], p);
        let there = |t: &usize| x[a + t.saturating_sub(3)..(a + t + 4).min(b)].iter().any(|v| *v > enough);
        while found.first().is_some_and(|t| !there(t)) {
            found.remove(0);
        }
        while found.last().is_some_and(|t| !there(t)) {
            found.pop();
        }
        if found.len() < 6 {
            continue;
        }
        let times: Vec<f64> = found
            .iter()
            .map(|t| {
                let rough = (a + t) as f64 / per;
                // The exact moment comes from the hit beside it, when there is one.
                hits.iter().map(|h| h.time).filter(|h| (h - rough).abs() < 0.05).min_by(|m, n| (m - rough).abs().total_cmp(&(n - rough).abs())).unwrap_or(rough)
            })
            .collect();
        let gaps: Vec<f64> = times.windows(2).map(|w| w[1] - w[0]).collect();
        let usual = median(&gaps).unwrap_or(p / per);
        // Beats that do not keep their distance are not a beat.
        if gaps.iter().filter(|g| (*g / usual - 1.0).abs() < 0.1).count() * 10 < gaps.len() * 7 {
            continue;
        }
        let bpm = 60.0 * per / p;
        let lag = p.round() as usize;
        let other = if alike(&x[a..b], lag / 2) > 0.7 * sure && bpm <= 130.0 {
            format!(", could also be counted as {:.0}", bpm * 2.0)
        } else if alike(&x[a..b], lag * 2) > 1.15 * sure && bpm >= 100.0 {
            format!(", could also be counted as {:.0}", bpm / 2.0)
        } else {
            String::new()
        };
        let (first, last) = (times[0], times[times.len() - 1]);
        let weight = (0.45 + sure * 0.5) as f32;
        out.push(ev(first, last, "beat", weight, format!("a steady beat, about {bpm:.0} a minute ({} beats{other})", times.len())));
        all.extend(times);
    }
    all.sort_by(f64::total_cmp);
    all.dedup_by(|a, b| (*a - *b).abs() < 0.15);
    all
}
