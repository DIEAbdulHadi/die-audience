//! How a film feels while it runs: where it is calm, where it builds and where it peaks.
//! Not which emotion somebody has. Loud sound, much movement and quick cuts wake a viewer up; quiet and stillness let go.

use crate::eyes::{Seen, cuts::Change};
use crate::timeline::{Event, Sense, stamp};

const STEP: f64 = 0.1;

pub struct Pulse {
    /// 0 (still and silent) to 1, ten times a second.
    pub line: Vec<f32>,
    /// Sound, movement, cuts: what the line is made of.
    parts: [Vec<f32>; 3],
}

/// Every value becomes the average of its neighbourhood, near ones count more. `width` is in seconds.
fn soften(v: &[f32], width: f64) -> Vec<f32> {
    let s = (width / STEP) as f32;
    let far = (s * 3.0) as usize;
    (0..v.len())
        .map(|i| {
            let (a, b) = (i.saturating_sub(far), (i + far + 1).min(v.len()));
            let (mut sum, mut all) = (0.0, 0.0);
            for (k, x) in v[a..b].iter().enumerate() {
                let w = (-0.5 * ((a + k) as f32 - i as f32).powi(2) / (s * s)).exp();
                sum += x * w;
                all += w;
            }
            sum / all
        })
        .collect()
}

/// The power of the sound in each step of the line, taken while the sound goes past.
pub struct Powers {
    long: usize,
    sum: f32,
    count: usize,
    done: Vec<f32>,
}

impl Powers {
    /// The sound is one channel with `rate` values a second.
    pub fn new(rate: u32) -> Self {
        Self { long: ((rate as f64 * STEP) as usize).max(1), sum: 0.0, count: 0, done: Vec::new() }
    }

    pub fn push(&mut self, sound: &[f32]) {
        for v in sound {
            self.sum += v * v;
            self.count += 1;
            if self.count == self.long {
                self.step();
            }
        }
    }

    fn step(&mut self) {
        self.done.push(self.sum / self.count as f32);
        (self.sum, self.count) = (0.0, 0);
    }

    pub fn close(mut self) -> Vec<f32> {
        if self.count > 0 {
            self.step();
        }
        self.done
    }
}

/// `sound` is what `Powers` took from it.
pub fn pulse(seen: Option<&Seen>, sound: Option<&[f32]>, seconds: f64) -> Pulse {
    let n = (seconds / STEP).ceil().max(1.0) as usize;
    let mut parts = [vec![0f32; n], vec![0f32; n], vec![0f32; n]];
    if let Some(powers) = sound {
        for (to, power) in parts[0].iter_mut().zip(powers) {
            // From a whisper far away (-50 dB) to as loud as films get (-10 dB).
            *to = ((10.0 * (power + 1e-9).log10() + 50.0) / 40.0).clamp(0.0, 1.0);
        }
    }
    if let Some(s) = seen {
        let cut: Vec<(usize, usize)> = s.turns.iter().filter(|t| t.what != Change::Light).map(|t| (t.from, t.to)).collect();
        let mut count = vec![0f32; n];
        for (i, m) in s.film.moments.iter().enumerate() {
            let at = ((i as f64 / s.film.fps / STEP) as usize).min(n - 1);
            // The jump of a cut is not movement; cuts are counted for themselves.
            if !cut.iter().any(|(a, b)| (*a..=b + 1).contains(&i)) {
                parts[1][at] += (m.change / 0.25).clamp(0.0, 1.0).sqrt();
                count[at] += 1.0;
            }
        }
        parts[1].iter_mut().zip(&count).for_each(|(v, c)| *v /= c.max(1.0));
        for (a, _) in &cut {
            parts[2][((*a as f64 / s.film.fps / STEP) as usize).min(n - 1)] += 1.0;
        }
    }
    // One cut a second is as fast as it needs to be for the full value.
    let mut quick = soften(&parts[2], 1.5);
    quick.iter_mut().for_each(|v| *v = (*v / STEP as f32).min(1.0));
    parts = [soften(&parts[0], 0.8), soften(&parts[1], 0.8), quick];
    let have = [if sound.is_some() { 0.45 } else { 0.0 }, if seen.is_some() { 0.35 } else { 0.0 }, if seen.is_some() { 0.2 } else { 0.0 }];
    let all: f32 = have.iter().sum::<f32>().max(1e-6);
    let line = (0..n).map(|i| (0..3).map(|k| parts[k][i] * have[k]).sum::<f32>() / all).collect();
    for (p, h) in parts.iter_mut().zip(have) {
        p.iter_mut().for_each(|v| *v *= h / all);
    }
    Pulse { line, parts }
}

impl Pulse {
    /// The places where the line turns, leaving out turns smaller than `least`.
    fn corners(&self, least: f32) -> Vec<usize> {
        let v = &self.line;
        let (mut low, mut high, mut way, mut out) = (0, 0, 0, vec![0]);
        for i in 0..v.len() {
            if v[i] > v[high] {
                high = i;
            }
            if v[i] < v[low] {
                low = i;
            }
            if way >= 0 && v[high] - v[i] > least {
                if way == 0 && high > 0 || way > 0 {
                    out.push(high);
                }
                (way, low) = (-1, i);
            } else if way <= 0 && v[i] - v[low] > least {
                if way == 0 && low > 0 || way < 0 {
                    out.push(low);
                }
                (way, high) = (1, i);
            }
        }
        out.push(match way {
            1 => high,
            -1 => low,
            _ => v.len() - 1,
        });
        if out[out.len() - 1] + 10 < v.len() {
            out.push(v.len() - 1);
        }
        out.dedup();
        out
    }

    pub fn events(&self, from: f64) -> Vec<Event> {
        let v = &self.line;
        if v.len() < 20 {
            return Vec::new();
        }
        let time = |i: usize| from + i as f64 * STEP;
        let (low, high) = v.iter().fold((1f32, 0f32), |(a, b), x| (a.min(*x), b.max(*x)));
        let word = |x: f32| if x < 0.25 { "calm" } else if x < 0.5 { "awake" } else if x < 0.72 { "tense" } else { "full force" };
        let of = |x: f32| (x * 100.0).round() as u32;
        if high - low < 0.12 {
            let mid = v.iter().sum::<f32>() / v.len() as f32;
            return vec![Event::new(from, time(v.len()), Sense::Feel, "pulse", 0.6, format!("it stays the same all through: {} ({} of 100)", word(mid), of(mid)))];
        }
        let mut out = Vec::new();
        for p in self.corners((high - low) * 0.22).windows(2) {
            let (a, b) = (p[0], p[1]);
            let step = v[b] - v[a];
            let mut why: Vec<(f32, &str)> = (0..3)
                .map(|k| ((self.parts[k][b] - self.parts[k][a]) * step.signum(), [["quieter", "louder"], ["less movement", "more movement"], ["slower cuts", "quicker cuts"]][k][(step > 0.0) as usize]))
                .filter(|(d, _)| *d > step.abs() * 0.2)
                .collect();
            why.sort_by(|x, y| y.0.total_cmp(&x.0));
            let why: Vec<&str> = why.into_iter().map(|(_, w)| w).collect();
            let how = if step.abs() < (high - low) * 0.2 { format!("it stays {}", word(v[a])) } else { format!("it {} from {} to {}", if step > 0.0 { "builds" } else { "lets go" }, word(v[a]), word(v[b])) };
            let because = if why.is_empty() || step.abs() < (high - low) * 0.2 { String::new() } else { format!(": {}", why.join(", ")) };
            out.push(Event::new(time(a), time(b), Sense::Feel, "pulse", 0.6, format!("{how} ({} to {} of 100){because}", of(v[a]), of(v[b]))));
        }
        out
    }

    /// The strongest and the calmest moment, for the top of the report.
    pub fn sentence(&self, from: f64) -> Option<String> {
        let inner = 5..self.line.len().checked_sub(5)?;
        let most = inner.clone().max_by(|a, b| self.line[*a].total_cmp(&self.line[*b]))?;
        let least = inner.min_by(|a, b| self.line[*a].total_cmp(&self.line[*b]))?;
        (self.line[most] - self.line[least] >= 0.12).then(|| format!("feel: strongest around {}, calmest around {}", stamp(from + most as f64 * STEP), stamp(from + least as f64 * STEP)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(levels: &[(f64, f32)]) -> Vec<f32> {
        levels.iter().flat_map(|(s, a)| (0..(s * 8000.0) as usize).map(move |i| a * (i as f32 * 0.3).sin())).collect()
    }

    fn powers(sound: &[f32]) -> Vec<f32> {
        let mut p = Powers::new(8000);
        sound.chunks(333).for_each(|part| p.push(part));
        p.close()
    }

    #[test]
    fn quiet_then_loud_then_quiet_builds_and_lets_go() {
        let s = tone(&[(6.0, 0.005), (4.0, 0.5), (6.0, 0.005)]);
        let p = pulse(None, Some(&powers(&s)), 16.0);
        let e = p.events(0.0);
        assert!(e.iter().any(|e| e.text.contains("builds") && e.text.contains("louder") && (5.0..9.5).contains(&e.end)), "{e:?}");
        assert!(e.iter().any(|e| e.text.contains("lets go") && e.text.contains("quieter")), "{e:?}");
        assert!(p.sentence(0.0).is_some());
    }

    #[test]
    fn an_even_sound_has_one_line() {
        let s = tone(&[(10.0, 0.1)]);
        let e = pulse(None, Some(&powers(&s)), 10.0).events(2.0);
        assert_eq!(e.len(), 1);
        assert!(e[0].text.contains("the same all through") && e[0].start == 2.0);
    }

    #[test]
    fn nothing_and_very_short_films_do_no_harm() {
        assert!(pulse(None, None, 0.0).events(0.0).is_empty());
        assert!(pulse(None, None, 0.3).sentence(0.0).is_none());
        assert_eq!(pulse(None, None, 5.0).events(0.0).len(), 1);
    }
}
