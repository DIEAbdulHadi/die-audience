//! The pitch of the strongest voice or tone, its melody in words, and what sounds like a voice.

use super::fft::{Fft, Spectrum, main_tone};
use super::level::db;
use super::{ev, median};
use crate::timeline::Event;
use std::f64::consts::TAU;

pub const HOP: usize = 512;
/// The longest period looked for, 55 Hz at 22050.
const LAGS: usize = 400;
/// Over this a period is only a few samples long, and YIN answers with an octave or more below.
/// The spectrum places such a tone well, so it is asked instead when one tone rules the frame.
const HIGH: f64 = 1900.0;

#[derive(Clone, Copy, Default)]
pub struct Pitch {
    /// Hz; 0 where nothing repeats.
    pub hz: f64,
    /// 0 is perfectly periodic.
    pub doubt: f64,
    pub db: f64,
}

/// YIN, with the products done through the FFT.
/// `w` samples are compared with their later selves; `sure` is how much doubt is still a pitch.
pub struct Tracker {
    fft: Fft,
    spec: Spectrum,
    w: usize,
    sure: f64,
    rate: u32,
}

impl Tracker {
    pub fn new(rate: u32, w: usize, sure: f64) -> Self {
        Self { fft: Fft::new(2048), spec: Spectrum::new(2048), w, sure, rate }
    }

    /// The pitch of the frame that begins at `from` of the sound that is open.
    pub fn frame(&self, mono: &[f32], from: usize) -> Pitch {
        let (fft, spec, w, sure) = (&self.fft, &self.spec, self.w, self.sure);
        let x = |i: usize| mono.get(i).copied().unwrap_or(0.0);
        let (mut ar, mut ai) = (vec![0.0f32; 2048], vec![0.0f32; 2048]);
        let (mut br, mut bi) = (vec![0.0f32; 2048], vec![0.0f32; 2048]);
        (0..w).for_each(|i| ar[i] = x(from + i));
        (0..w + LAGS).for_each(|i| br[i] = x(from + i));
        fft.forward(&mut ar, &mut ai);
        fft.forward(&mut br, &mut bi);
        for k in 0..2048 {
            let (re, im) = (ar[k] * br[k] + ai[k] * bi[k], ar[k] * bi[k] - ai[k] * br[k]);
            br[k] = re;
            bi[k] = im;
        }
        fft.inverse(&mut br, &mut bi);
        let square = |i: usize| (x(i) as f64).powi(2);
        let first: f64 = (from..from + w).map(square).sum();
        let level = db(first / w as f64);
        let high = main_tone(&spec.at(mono, from + w / 2), self.rate as f64, 0.6).filter(|t| t.0 >= HIGH && level > -60.0);
        if let Some((hz, share)) = high {
            return Pitch { hz, doubt: 1.0 - share, db: level };
        }
        let mut later = first;
        let mut sum = 0.0;
        let mut d = vec![1.0f64; LAGS];
        for t in 1..LAGS {
            later += square(from + t + w - 1) - square(from + t - 1);
            let diff = (first + later - 2.0 * br[t] as f64).max(0.0);
            sum += diff;
            d[t] = if sum > 1e-9 { diff * t as f64 / sum } else { 1.0 };
        }
        let low = self.rate as usize / 2000;
        let dip = (low..LAGS - 1).find(|&t| d[t] < sure && d[t] <= d[t + 1]);
        let Some(t) = dip.filter(|_| level > -60.0) else { return Pitch { hz: 0.0, doubt: 1.0, db: level } };
        let (a, b, c) = (d[t - 1], d[t], d[t + 1]);
        let bend = a - 2.0 * b + c;
        let at = t as f64 + if bend > 1e-12 { (0.5 * (a - c) / bend).clamp(-0.5, 0.5) } else { 0.0 };
        Pitch { hz: self.rate as f64 / at, doubt: b, db: level }
    }
}

pub fn midi(hz: f64) -> f64 {
    69.0 + 12.0 * (hz / 440.0).log2()
}

pub fn note(midi: f64) -> String {
    const NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
    let n = midi.round() as i64;
    format!("{}{}", NAMES[n.rem_euclid(12) as usize], n.div_euclid(12) - 1)
}

/// A frame's time: about the middle of what was compared.
fn time(frame: usize, rate: u32) -> f64 {
    (frame * HOP + 512) as f64 / rate as f64
}

/// Stretches with one unbroken pitch line, told as a held note, a glide or a tune.
/// `samples`: how long the whole sound is.
pub fn melody(samples: usize, rate: u32, p: &[Pitch], floor: f64, out: &mut Vec<Event>) {
    let clear = |f: &Pitch| (f.hz > 0.0 && f.db > floor).then(|| midi(f.hz));
    let line: Vec<Option<f64>> = (0..p.len())
        .map(|i| {
            let near: Vec<f64> = p[i.saturating_sub(2)..(i + 3).min(p.len())].iter().filter_map(clear).collect();
            clear(&p[i]).and(median(&near))
        })
        .collect();
    let mut runs: Vec<(usize, usize)> = Vec::new();
    for i in 0..line.len() {
        let Some(m) = line[i] else { continue };
        match runs.last_mut() {
            // A gap of a few frames is a consonant or a drum over the tune.
            Some(r) if i - r.1 <= 3 && line[r.1].is_some_and(|last| (m - last).abs() < 7.0) => r.1 = i,
            _ => runs.push((i, i)),
        }
    }
    let per = rate as f64 / HOP as f64;
    let mut told: Vec<(f64, Event)> = Vec::new();
    for (a, b) in runs {
        let v: Vec<f64> = line[a..=b].iter().flatten().copied().collect();
        let seconds = (b - a + 1) as f64 / per;
        if seconds < 0.45 || v.len() * 10 < (b - a + 1) * 8 {
            continue;
        }
        // Notes: stretches of at least 80 ms that stay within half a semitone.
        let mut notes: Vec<(f64, usize)> = Vec::new();
        let (mut from, mut sum) = (0, 0.0);
        for i in 0..=v.len() {
            let n = (i - from).max(1) as f64;
            if i == v.len() || (i > from && (v[i] - sum / n).abs() > 0.6) {
                if i - from >= 4 {
                    let m = (sum / n).round();
                    match notes.last_mut() {
                        Some(last) if last.0 == m => last.1 += i - from,
                        _ => notes.push((m, i - from)),
                    }
                }
                from = i;
                sum = 0.0;
            }
            if i < v.len() {
                sum += v[i];
            }
        }
        let ends = |part: &[f64]| median(part).unwrap_or(0.0);
        let edge = (v.len() / 8).max(1);
        let (head, tail) = (ends(&v[..edge]), ends(&v[v.len() - edge..]));
        let way = (tail - head).signum();
        let onward = v.windows(2).filter(|w| (w[1] - w[0]) * way >= -0.15).count();
        let hz = |m: f64| 440.0 * 2f64.powf((m - 69.0) / 12.0);
        let text = if (tail - head).abs() >= 2.5 && onward * 10 >= (v.len() - 1) * 9 {
            let verb = if way > 0.0 { "rises" } else { "falls" };
            format!("the pitch {verb} from {} to {} over {seconds:.1} s", note(head), note(tail))
        } else if notes.len() == 1 && notes[0].1 * 10 >= v.len() * 7 {
            format!("a held note, {} for {seconds:.1} s ({:.0} Hz)", note(notes[0].0), hz(ends(&v)))
        } else if (2..=12).contains(&notes.len()) && notes.iter().map(|n| n.1).sum::<usize>() * 10 >= v.len() * 6 {
            let names: Vec<String> = notes.iter().take(7).map(|n| note(n.0)).collect();
            let more = if notes.len() > 7 { " and on" } else { "" };
            format!("a tune goes {}{more} over {seconds:.1} s", names.join(", "))
        } else {
            continue;
        };
        let doubt = p[a..=b].iter().map(|f| f.doubt).sum::<f64>() / (b - a + 1) as f64;
        let score = seconds.min(4.0) * (1.0 - doubt.min(0.5));
        let start = time(a, rate);
        told.push((score, ev(start, start + seconds, "melody", (0.4 + score / 10.0) as f32, text)));
    }
    told.sort_by(|a, b| b.0.total_cmp(&a.0));
    let room = ((samples as f64 / rate as f64 / 30.0 * 6.0).ceil() as usize).max(3);
    out.extend(told.into_iter().take(room).map(|t| t.1));
}

/// Share of an envelope's movement that happens 3 to 8 times a second, the pace of syllables.
fn syllables(env: &[f64], per: f64) -> f64 {
    let mean = env.iter().sum::<f64>() / env.len() as f64;
    let n = env.len();
    let (mut inside, mut all) = (0.0, 1e-12);
    for k in 1..n / 2 {
        let hz = k as f64 * per / n as f64;
        if hz > 30.0 {
            break;
        }
        let (mut re, mut im) = (0.0, 0.0);
        for (i, v) in env.iter().enumerate() {
            let a = TAU * (k * i) as f64 / n as f64;
            re += (v - mean) * a.cos();
            im += (v - mean) * a.sin();
        }
        let e = re * re + im * im;
        all += e;
        if (3.0..=8.0).contains(&hz) {
            inside += e;
        }
    }
    inside / all
}

/// The voice band of each frame: its envelope and its share of all energy.
pub struct Band {
    spec: Spectrum,
    a: usize,
    b: usize,
    pub done: Vec<(f64, f64)>,
}

impl Band {
    pub fn new(rate: u32) -> Self {
        let hz = rate as f64 / 1024.0;
        Self { spec: Spectrum::new(1024), a: (300.0 / hz) as usize, b: (3400.0 / hz) as usize, done: Vec::new() }
    }

    /// The next frame, which begins at `from` of the sound that is open.
    pub fn frame(&mut self, mono: &[f32], from: usize) {
        let m = self.spec.at(mono, from + 256);
        let e = |r: &[f32]| r.iter().map(|v| (*v as f64).powi(2)).sum::<f64>();
        let inside = e(&m[self.a..self.b]);
        self.done.push((inside.sqrt(), inside / (e(&m) + 1e-12)));
    }
}

/// Voice: harmonic pitch in the speaking range that keeps sliding, loudness that moves like syllables.
pub fn voice(rate: u32, p: &[Pitch], band: &[(f64, f64)], floor: f64, out: &mut Vec<Event>) {
    let per = rate as f64 / HOP as f64;
    let (win, step) = ((2.0 * per) as usize, (0.5 * per) as usize);
    let mut spans: Vec<(usize, usize)> = Vec::new();
    let mut i = 0;
    while i + win <= p.len() {
        let w = &p[i..i + win];
        let voiced = |f: &Pitch| f.hz >= 70.0 && f.hz <= 450.0 && f.doubt < 0.3 && f.db > floor;
        let count = w.iter().filter(|f| voiced(f)).count();
        let sliding = w.windows(2).filter(|x| voiced(&x[0]) && voiced(&x[1]) && (0.08..2.0).contains(&(midi(x[1].hz) - midi(x[0].hz)).abs())).count();
        let env: Vec<f64> = band[i..i + win].iter().map(|b| b.0).collect();
        let mean = env.iter().sum::<f64>() / win as f64;
        let depth = (env.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / win as f64).sqrt() / (mean + 1e-9);
        let share = band[i..i + win].iter().map(|b| b.1).sum::<f64>() / win as f64;
        // Speech has gaps between syllables, so it is never voiced all the way through.
        if count * 100 >= win * 18 && count * 100 <= win * 92 && sliding * 10 >= count * 4 && depth > 0.45 && share > 0.2 && syllables(&env, per) > 0.25 {
            match spans.last_mut() {
                Some(sp) if i <= sp.1 + step * 3 => sp.1 = i + win,
                _ => spans.push((i, i + win)),
            }
        }
        i += step;
    }
    for (a, b) in spans {
        let (start, end) = (time(a, rate), time(b, rate));
        let f: Vec<f64> = p[a..b].iter().filter(|f| f.doubt < 0.15 && (70.0..450.0).contains(&f.hz)).map(|f| f.hz).collect();
        let mid = median(&f).unwrap_or(0.0);
        let height = if mid < 165.0 { "low" } else if mid < 255.0 { "middle" } else { "high" };
        out.push(ev(start, end, "voice", 0.65, format!("it sounds like a voice, {height} pitched (around {mid:.0} Hz)")));
    }
}

/// True when the loudest thing in this second or more is one pure tone or a note with little else.
pub fn level_of(p: &[Pitch], rate: u32, from: f64, to: f64) -> Option<String> {
    let v: Vec<f64> = p.iter().enumerate().filter(|(i, f)| f.hz > 0.0 && f.doubt < 0.03 && (from..to).contains(&time(*i, rate))).map(|(_, f)| midi(f.hz)).collect();
    let mid = median(&v)?;
    let steady = v.iter().filter(|m| (*m - mid).abs() < 0.4).count() as f64 >= (to - from) * rate as f64 / HOP as f64 * 0.85;
    let db_ok = p.iter().any(|f| f.db > -60.0);
    (steady && db_ok).then(|| format!("{} ({:.0} Hz)", note(mid), 440.0 * 2f64.powf((mid - 69.0) / 12.0)))
}
