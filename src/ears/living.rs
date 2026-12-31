//! A living ear: it takes sound apart into bands, hears beginnings more than what stays, asks from which side a
//! sound comes, puts what starts together into one sound and is with one sound at a time.
//!
//! The bands are gammatone filters on the ERB scale, the level in each is compressed so faint things count, and it
//! tires: a beginning is loud and a steady tone fades. The side comes from the time between the two ears in the low
//! bands and from the level in the high ones, and only the first arrival is asked, so an echo does not move a sound.
//! It is a model made after how ears work; it was not compared with what people say they hear.

use crate::media::{Blocks, Result};
use crate::timeline::{Event, Sense};
use std::f64::consts::TAU;

const BANDS: usize = 40;
const LOWEST: f64 = 60.0;
const HIGHEST: f64 = 9000.0;
/// Under this the time between the ears says where; over it the level does.
const TIMED: f64 = 1500.0;
/// The widest time between two ears, in seconds.
const WIDEST: f64 = 0.00066;
/// The length of one step of the ear, in seconds.
const STEP: f64 = 0.002;
/// An amplitude fainter than this is not heard at all.
const FLOOR: f32 = 5e-4;
/// Beginnings this close together belong to one sound.
const TOGETHER: f64 = 0.03;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pitch {
    Low,
    Middle,
    High,
}

/// One thing that is heard, from its beginning to where it has faded.
#[derive(Clone, Copy, Debug)]
pub struct Sound {
    pub start: f64,
    pub end: f64,
    /// -1 is fully left, 0 the middle, 1 fully right.
    pub side: f32,
    /// How much it stands out, 0 to 1.
    pub stands: f32,
    pub pitch: Pitch,
    pub after_silence: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Why {
    Start,
    AfterSilence,
    New,
    StandsOut,
}

/// A time the ear stays with one sound.
#[derive(Clone, Copy, Debug)]
pub struct Stay {
    pub from: f64,
    pub to: f64,
    /// Which of `sounds`.
    pub sound: usize,
    pub why: Why,
}

#[derive(Default, Debug)]
pub struct LivingEar {
    pub sounds: Vec<Sound>,
    pub way: Vec<Stay>,
    /// Moments that pull attention, in seconds, and how strongly, 0 to 1.
    pub pulls: Vec<(f64, f32)>,
}

/// What one band heard in one step: the power in each ear and how the two waves stand to each other.
#[derive(Clone, Copy, Default)]
struct Cell {
    left: f32,
    right: f32,
    re: f32,
    im: f32,
}

impl Cell {
    fn add(&mut self, c: &Cell) {
        self.left += c.left;
        self.right += c.right;
        self.re += c.re;
        self.im += c.im;
    }

    fn power(&self) -> f32 {
        self.left + self.right
    }
}

struct Band {
    hz: f64,
    /// Seconds the filter is behind, so bands can be compared in time.
    late: f64,
    cells: Vec<Cell>,
    /// The compressed level of each step.
    level: Vec<f32>,
}

/// The place of a pitch on the ear's own scale, and back.
fn erb(hz: f64) -> f64 {
    21.4 * (1.0 + 0.00437 * hz).log10()
}

fn hz_of(e: f64) -> f64 {
    (10f64.powf(e / 21.4) - 1.0) / 0.00437
}

/// Four one-pole filters in a row, turning with the band's pitch. The size of what comes out is the envelope.
#[derive(Default)]
struct Filter {
    z: [(f32, f32); 4],
}

impl Filter {
    #[inline]
    fn push(&mut self, x: f32, turn: (f32, f32), keep: f32) -> (f32, f32) {
        let mut v = (x, 0.0);
        for z in &mut self.z {
            *z = (turn.0 * z.0 - turn.1 * z.1 + keep * v.0, turn.0 * z.1 + turn.1 * z.0 + keep * v.1);
            v = *z;
        }
        (2.0 * v.0, 2.0 * v.1)
    }

    /// Numbers too small to be heard would make the processor crawl through silence.
    fn settle(&mut self) {
        for z in &mut self.z {
            if z.0.abs() + z.1.abs() < 1e-18 {
                *z = (0.0, 0.0);
            }
        }
    }
}

fn filter(left: &[f32], right: &[f32], rate: f64, hz: f64, hop: usize) -> Band {
    let width = 1.019 * 24.7 * (0.00437 * hz + 1.0);
    let r = (-TAU * width / rate).exp();
    let turn = ((r * (TAU * hz / rate).cos()) as f32, (r * (TAU * hz / rate).sin()) as f32);
    let keep = (1.0 - r) as f32;
    let n = left.len().max(right.len());
    let at = |x: &[f32], i: usize| x.get(i).copied().filter(|v| v.is_finite()).map_or(0.0, |v| v.clamp(-4.0, 4.0));
    let (mut fl, mut fr) = (Filter::default(), Filter::default());
    let cells: Vec<Cell> = (0..n.div_ceil(hop))
        .map(|f| {
            let mut c = Cell::default();
            for i in f * hop..(f + 1) * hop {
                let l = fl.push(at(left, i), turn, keep);
                let r = fr.push(at(right, i), turn, keep);
                c.left += l.0 * l.0 + l.1 * l.1;
                c.right += r.0 * r.0 + r.1 * r.1;
                c.re += l.0 * r.0 + l.1 * r.1;
                c.im += l.1 * r.0 - l.0 * r.1;
            }
            fl.settle();
            fr.settle();
            let k = 1.0 / hop as f32;
            Cell { left: c.left * k, right: c.right * k, re: c.re * k, im: c.im * k }
        })
        .collect();
    let level = cells.iter().map(|c| (c.left.max(c.right).sqrt().powf(0.3) - FLOOR.powf(0.3)).max(0.0)).collect();
    // The envelope of this filter is at its top 3 / (2 pi width) after a click; a beginning is noticed about half way.
    Band { hz, late: 1.5 / (TAU * width), cells, level }
}

/// A beginning in one band.
#[derive(Clone, Copy)]
struct Onset {
    band: usize,
    step: usize,
    time: f64,
    /// How far the level came up over what the band was used to.
    rise: f32,
}

fn onsets(band: usize, b: &Band, all: &[f32], dt: f64) -> Vec<Onset> {
    let part = |seconds: f64| (1.0 - (-dt / seconds).exp()) as f32;
    let (quick, fast, slow, long) = (part(0.004), part(0.04), part(0.3), part(0.5));
    let (mut now, mut short, mut old, mut restless) = (0f32, 0f32, 0f32, 0f32);
    let (mut ready, mut last) = (true, 0usize);
    let apart = (0.06 / dt) as usize;
    let mut found = Vec::new();
    for (i, &c) in b.level.iter().enumerate() {
        now += (c - now) * quick;
        let used_to = (short + old) / 2.0;
        let d = now - used_to;
        // A band that always flickers, as in noise, needs a bigger step to say something new.
        let needs = 0.07 + 0.2 * used_to + 2.5 * restless;
        // What is far weaker than everything else at that moment is covered by it.
        let heard = b.cells[i].left.max(b.cells[i].right) > all[i] * 3e-4;
        if ready && d > needs && heard {
            let top = b.level[i..(i + 25).min(b.level.len())].iter().fold(0f32, |m, v| m.max(*v));
            found.push(Onset { band, step: i, time: (i as f64 * dt - b.late).max(0.0), rise: top - used_to });
            (ready, last) = (false, i);
        } else if !ready && d < needs / 2.0 && i >= last + apart {
            ready = true;
        }
        restless += (d.abs().min(0.1) - restless) * long;
        short += (now - short) * fast;
        old += (now - old) * slow;
    }
    found
}

/// The window of one band that says where its beginning came from, and its sum.
fn arrival(b: &Band, o: &Onset, first: usize, dt: f64) -> Cell {
    let steps = |s: f64| (s / dt).round() as usize;
    let sum = |from: usize, to: usize| {
        let mut c = Cell::default();
        b.cells[from.min(b.cells.len())..to.min(b.cells.len())].iter().for_each(|x| c.add(x));
        c
    };
    let own = sum(o.step.saturating_sub(1), o.step + steps(0.01));
    // The first few milliseconds of the sound hold only what came straight, no echo yet.
    let early = sum(first.saturating_sub(1), (o.step + steps(0.01)).min(first + steps(0.012)));
    if early.power() > 0.01 * own.power() { early } else { own }
}

fn db(a: f32, b: f32) -> f32 {
    10.0 * ((a + 1e-10) / (b + 1e-10)).log10()
}

/// From which side, -1 left to 1 right: the time between the ears in the low bands and the level in the high ones.
fn side(parts: &[(f64, Cell)]) -> f32 {
    let mut all = Cell::default();
    let mut high = Cell::default();
    let (mut size, mut full) = (0f32, 0f32);
    let mut low = Vec::new();
    for &(hz, c) in parts {
        all.add(&c);
        if hz >= TIMED {
            high.add(&c);
        } else {
            let s = c.re.hypot(c.im);
            size += s;
            full += (c.left * c.right).sqrt();
            low.push((hz, c, s));
        }
    }
    // Films often place sounds by level alone, so without enough high sound every band is asked.
    let by = if high.power() >= 0.1 * all.power() { high } else { all };
    let level = (db(by.left, by.right) / 10.0).clamp(-1.0, 1.0);
    let mut time = 0.0;
    // The two ears must hear the same wave, else a time between them means nothing.
    if size > 0.5 * full && size > 0.01 * all.power() {
        let mut best = (f32::MIN, 0.0, 0f32);
        for k in -33..=33 {
            let lead = k as f64 * WIDEST / 33.0;
            let fit: f32 = low.iter().map(|(hz, c, _)| (c.re as f64 * (TAU * hz * lead).cos() + c.im as f64 * (TAU * hz * lead).sin()) as f32).sum();
            // One pure tone fits more than one time; the nearest to the middle is taken.
            let score = fit - 0.02 * size * (k as f32 / 33.0).abs();
            if score > best.0 {
                best = (score, (lead / WIDEST) as f32, fit);
            }
        }
        if best.2 > 0.7 * size {
            time = best.1;
        }
    }
    // Positive here means the left ear was first or louder.
    (-(level + time)).clamp(-1.0, 1.0)
}

/// Makes one sound, or two when the bands clearly point to opposite sides, out of beginnings that are together.
fn sort_out(bands: &[Band], all: &[f32], together: &[Onset], dt: f64, out: &mut Vec<Sound>) {
    let start = together.iter().fold(f64::INFINITY, |m, o| m.min(o.time));
    let first = (start / dt) as usize;
    let parts: Vec<(Onset, Cell)> = together.iter().map(|o| (*o, arrival(&bands[o.band], o, first, dt))).collect();
    let total: f32 = parts.iter().map(|p| p.1.power()).sum();
    let lean = |c: &Cell| db(c.left, c.right);
    let power = |way: f32| parts.iter().filter(|p| lean(&p.1) * way > 4.0).map(|p| p.1.power()).sum::<f32>();
    let (left, right) = (power(1.0), power(-1.0));
    let groups: Vec<Vec<&(Onset, Cell)>> = if left > 0.1 * total && right > 0.1 * total {
        // The bands that lean nowhere go with the stronger of the two.
        let main = if left >= right { 1.0 } else { -1.0 };
        vec![
            parts.iter().filter(|p| lean(&p.1) * main >= -4.0).collect(),
            parts.iter().filter(|p| lean(&p.1) * main < -4.0).collect(),
        ]
    } else {
        vec![parts.iter().collect()]
    };

    let steps = |s: f64| (s / dt).round() as usize;
    let before = &all[first.saturating_sub(steps(0.3))..first.saturating_sub(steps(0.01)).min(all.len())];
    let after_silence = before.iter().all(|p| *p < 1e-5);
    let now = all[first.min(all.len())..(first + steps(0.06)).min(all.len())].iter().fold(1e-12f32, |m, v| m.max(*v));
    for g in groups {
        let step = g.iter().map(|p| p.0.step).min().unwrap_or(first);
        let rise = g.iter().fold(0f32, |m, p| m.max(p.0.rise));
        let own = g.iter().map(|p| bands[p.0.band].cells[step..(step + steps(0.06)).min(all.len())].iter().fold(0f32, |m, c| m.max(c.left.max(c.right)))).sum::<f32>();
        let loud = (rise / 0.5).min(1.0);
        let stands = 0.55 * loud + 0.25 * (own / now).min(1.0) + if after_silence { 0.2 } else { 0.0 };
        let (mut height, mut weight) = (0f64, 1e-20f64);
        for (o, c) in &g {
            height += bands[o.band].hz.ln() * c.power() as f64;
            weight += c.power() as f64;
        }
        let centre = (height / weight).exp();
        let pitch = if centre < 400.0 {
            Pitch::Low
        } else if centre < 2000.0 {
            Pitch::Middle
        } else {
            Pitch::High
        };
        let asked: Vec<(f64, Cell)> = g.iter().map(|p| (bands[p.0.band].hz, p.1)).collect();

        // It lasts until its bands together have fallen to half of their top.
        let sum = |i: usize| g.iter().map(|p| bands[p.0.band].level[i]).sum::<f32>();
        let top = (step..(step + steps(0.06)).min(all.len())).map(sum).fold(0f32, f32::max);
        let (mut end, mut low) = (step, 0);
        for i in step..(step + steps(30.0)).min(all.len()) {
            if sum(i) < 0.5 * top {
                low += 1;
                if low > steps(0.03) {
                    break;
                }
            } else {
                (end, low) = (i, 0);
            }
        }
        let end = ((end + 1) as f64 * dt).max(start);
        out.push(Sound { start, end, side: side(&asked), stands: stands.clamp(0.0, 1.0), pitch, after_silence });
    }
}

/// How much a sound asks for the ear at a time: most when new, less the longer it has gone on.
fn interest(s: &Sound, t: f64) -> f32 {
    if t < s.start || t > s.end.max(s.start + 0.15) {
        return 0.0;
    }
    s.stands * (0.15 + 0.85 * (-(t - s.start) / 0.7).exp() as f32)
}

/// The way of the ear: one sound at a time, and it lets go of what has become dull.
fn attend(sounds: &[Sound]) -> Vec<Stay> {
    const LOOK: f64 = 0.01;
    const DULL: f32 = 0.2;
    let mut way: Vec<Stay> = Vec::new();
    let mut on: Option<usize> = None;
    let mut near: Vec<usize> = Vec::new();
    let mut next = 0;
    let end = sounds.iter().fold(0.0f64, |m, s| m.max(s.end.max(s.start + 0.15)));
    for k in 0..=(end / LOOK) as usize {
        let t = k as f64 * LOOK;
        while next < sounds.len() && sounds[next].start <= t {
            near.push(next);
            next += 1;
        }
        near.retain(|&i| interest(&sounds[i], t) >= DULL);
        if on.is_some_and(|i| !near.contains(&i)) {
            on = None;
        }
        let Some(best) = near.iter().copied().max_by(|&a, &b| interest(&sounds[a], t).total_cmp(&interest(&sounds[b], t))) else { continue };
        // Turning away costs something: the other one has to be clearly stronger, and far stronger just after a turn.
        let price = if way.last().is_some_and(|w| t - w.from < 0.2) { 2.0 } else { 1.3 };
        let turn = on.is_none_or(|i| i != best && interest(&sounds[best], t) > price * interest(&sounds[i], t));
        if turn && !way.iter().any(|w| w.sound == best) {
            let s = &sounds[best];
            let why = match () {
                _ if s.start < 0.05 => Why::Start,
                _ if s.after_silence => Why::AfterSilence,
                _ if on.is_some() => Why::StandsOut,
                _ => Why::New,
            };
            way.push(Stay { from: t, to: t + LOOK, sound: best, why });
            on = Some(best);
        }
        if let (Some(i), Some(w)) = (on, way.last_mut()) {
            if w.sound == i {
                w.to = t + LOOK;
            }
        }
    }
    way
}

/// Hears a whole piece of sound. Times are in seconds from its beginning.
#[cfg(test)]
pub fn live(left: &[f32], right: &[f32], rate: u32) -> LivingEar {
    in_pieces(left, right, rate, 120)
}

/// A long film is heard `length` seconds at a time, so the memory it needs does not grow with it. Every piece starts
/// a little early, for the bands to get used to what is there, and goes on a little, for the last sounds to end.
#[cfg(test)]
fn in_pieces(left: &[f32], right: &[f32], rate: u32, length: usize) -> LivingEar {
    let mut pieces = Pieces::new(rate, length);
    pieces.push(left, right);
    pieces.close()
}

/// The living ear fed while the sound is still arriving, both sides 32 000 times a second or any other rate.
pub fn live_from(sound: &mut dyn Blocks, rate: u32) -> Result<LivingEar> {
    let mut pieces = Pieces::new(rate, 120);
    let (mut raw, mut left, mut right) = (Vec::new(), Vec::new(), Vec::new());
    while sound.block(&mut raw)? {
        let pairs = raw.len() / 2;
        left.extend(raw[..pairs * 2].iter().step_by(2));
        right.extend(raw[..pairs * 2].iter().skip(1).step_by(2));
        raw.drain(..pairs * 2);
        pieces.push(&left, &right);
        left.clear();
        right.clear();
    }
    Ok(pieces.close())
}

const BEFORE: usize = 2;
const AFTER: usize = 10;

/// The pieces of `in_pieces`, heard as soon as enough sound for one has arrived.
struct Pieces {
    rate: u32,
    length: usize,
    left: Vec<f32>,
    right: Vec<f32>,
    /// Which sample of the whole sound the two lists begin with.
    first: usize,
    /// Where the next piece begins.
    from: usize,
    sounds: Vec<Sound>,
}

impl Pieces {
    fn new(rate: u32, length: usize) -> Self {
        Self { rate, length, left: Vec::new(), right: Vec::new(), first: 0, from: 0, sounds: Vec::new() }
    }

    fn end(&self) -> usize {
        self.first + self.left.len().max(self.right.len())
    }

    fn push(&mut self, left: &[f32], right: &[f32]) {
        if self.rate < 1000 {
            return;
        }
        self.left.extend_from_slice(left);
        self.right.extend_from_slice(right);
        let second = self.rate as usize;
        while self.end() >= self.from + (self.length + AFTER) * second {
            self.piece();
        }
    }

    fn piece(&mut self) {
        let (rate, second) = (self.rate, self.rate as usize);
        let (from, n) = (self.from, self.end());
        let begin = from.saturating_sub(BEFORE * second);
        let end = (from + (self.length + AFTER) * second).min(n);
        let first = self.first;
        let part = |x: &'_ [f32]| x[(begin - first).min(x.len())..(end - first).min(x.len())].to_vec();
        let (early, late) = (begin as f64 / rate as f64, (from + self.length * second) as f64 / rate as f64);
        let own = hear(&part(&self.left), &part(&self.right), rate).into_iter().map(|s| Sound { start: s.start + early, end: s.end + early, ..s });
        self.sounds.extend(own.filter(|s| s.start >= from as f64 / rate as f64 && s.start < late));
        self.from += self.length * second;
        let gone = self.from.saturating_sub(BEFORE * second).saturating_sub(first);
        self.left.drain(..gone.min(self.left.len()));
        self.right.drain(..gone.min(self.right.len()));
        self.first += gone;
    }

    fn close(mut self) -> LivingEar {
        if self.rate >= 1000 {
            while self.from < self.end() {
                self.piece();
            }
        }
        let way = attend(&self.sounds);
        let pulls = way.iter().map(|w| (w.from, self.sounds[w.sound].stands)).collect();
        LivingEar { sounds: self.sounds, way, pulls }
    }
}

/// Every sound that begins in one piece, in the order they begin.
fn hear(left: &[f32], right: &[f32], rate: u32) -> Vec<Sound> {
    let n = left.len().max(right.len());
    let rate = rate as f64;
    let hop = (rate * STEP).round() as usize;
    let dt = hop as f64 / rate;
    let (low, high) = (erb(LOWEST), erb(HIGHEST));
    let bands: Vec<Band> = (0..BANDS)
        .map(|i| hz_of(low + (high - low) * i as f64 / (BANDS - 1) as f64))
        .filter(|hz| *hz < 0.45 * rate)
        .map(|hz| filter(left, right, rate, hz, hop))
        .collect();
    let all: Vec<f32> = (0..n.div_ceil(hop)).map(|i| bands.iter().map(|b| b.cells[i].left.max(b.cells[i].right)).sum()).collect();

    let mut begun: Vec<Onset> = bands.iter().enumerate().flat_map(|(i, b)| onsets(i, b, &all, dt)).collect();
    begun.sort_by(|a, b| a.time.total_cmp(&b.time));
    let mut sounds = Vec::new();
    let mut i = 0;
    while i < begun.len() {
        let mut j = i + 1;
        while j < begun.len() && begun[j].time - begun[i].time <= TOGETHER {
            j += 1;
        }
        // One band alone with a small step is a flicker, not a sound.
        if j - i > 2 || begun[i..j].iter().any(|o| o.rise > 0.25) {
            sort_out(&bands, &all, &begun[i..j], dt, &mut sounds);
        }
        i = j;
    }
    sounds.sort_by(|a, b| a.start.total_cmp(&b.start));
    sounds
}

fn whereabouts(side: f32) -> &'static str {
    if side < -0.2 {
        "on the left"
    } else if side > 0.2 {
        "on the right"
    } else {
        "in the middle"
    }
}

fn height(p: Pitch) -> &'static str {
    match p {
        Pitch::Low => "a low sound",
        Pitch::Middle => "a sound",
        Pitch::High => "a high sound",
    }
}

impl LivingEar {
    /// The way of the ear as lines of the timeline. `from`: where the piece begins in the film.
    pub fn events(&self, from: f64) -> Vec<Event> {
        let mut out: Vec<(String, Event)> = Vec::new();
        for w in &self.way {
            let s = &self.sounds[w.sound];
            let what = format!("{} {}", height(s.pitch), whereabouts(s.side));
            let (a, b) = (from + w.from, from + w.to);
            // Sounds alike that follow closely are told once.
            if let Some((last, e)) = out.last_mut() {
                if *last == what && a - e.end < 0.6 {
                    e.end = b;
                    if e.end - e.start >= 0.5 {
                        e.weight = 0.45;
                    }
                    continue;
                }
            }
            let why = match w.why {
                Why::Start => "it is there from the start",
                Why::AfterSilence => "it begins suddenly after silence",
                Why::New => "it is new",
                Why::StandsOut => "it stands out over what goes on",
            };
            let weight = if w.to - w.from >= 0.5 || s.stands >= 0.6 { 0.45 } else { 0.2 };
            out.push((what.clone(), Event::new(a, b, Sense::Ears, "listen", weight, format!("the ear turns to {what}: {why}"))));
        }
        out.into_iter().map(|o| o.1).collect()
    }

    pub fn sentence(&self) -> String {
        if self.sounds.is_empty() {
            return "the living ear noticed no sound beginning".into();
        }
        let count = |way: &str| self.sounds.iter().filter(|s| whereabouts(s.side) == way).count();
        format!(
            "the living ear noticed {} sounds begin ({} on the left, {} on the right, {} in the middle) and turned to {} of them",
            self.sounds.len(),
            count("on the left"),
            count("on the right"),
            count("in the middle"),
            self.way.len()
        )
    }
}

/// Sounds made here, where the truth is known.
#[cfg(test)]
mod tests {
    use super::*;

    const R: f64 = 22050.0;
    const RATE: u32 = 22050;

    fn make(seconds: f64, f: impl Fn(f64) -> f64) -> Vec<f32> {
        (0..(seconds * R) as usize).map(|i| f(i as f64 / R) as f32).collect()
    }

    /// The same every run: noise from the time itself.
    fn noise(t: f64) -> f64 {
        let mut x = (t * R).round() as u64 ^ 0x9E3779B97F4A7C15;
        x = x.wrapping_mul(0xBF58476D1CE4E5B9);
        x ^= x >> 31;
        x = x.wrapping_mul(0x94D049BB133111EB);
        ((x >> 40) as f64 / (1u64 << 23) as f64) - 1.0
    }

    /// A click of noise, 10 ms long.
    fn click(t: f64, at: f64) -> f64 {
        let s = t - at;
        if (0.0..0.01).contains(&s) { 0.8 * noise(s + 7.0) * (-s * 400.0).exp() } else { 0.0 }
    }

    /// A tone from `at` to `to` with soft ends, so that stopping it makes no click.
    fn tone(t: f64, hz: f64, at: f64, to: f64) -> f64 {
        if t < at || t > to { 0.0 } else { (TAU * hz * t).sin() * ((t - at) / 0.005).min(1.0) * ((to - t) / 0.02).min(1.0) }
    }

    fn told(e: &LivingEar) -> String {
        format!("{:?}\n{}", e.sounds, e.events(0.0).iter().map(|e| e.line()).collect::<Vec<_>>().join("\n"))
    }

    #[test]
    fn a_click_on_the_left_is_told_left() {
        let e = live(&make(2.0, |t| click(t, 1.0)), &make(2.0, |_| 0.0), RATE);
        assert_eq!(e.sounds.len(), 1, "{}", told(&e));
        let s = e.sounds[0];
        assert!(s.side < -0.5 && (s.start - 1.0).abs() < 0.01 && s.after_silence, "{}", told(&e));
        let lines = e.events(10.0);
        assert!(lines.len() == 1 && lines[0].kind == "listen" && lines[0].text.ends_with("on the left: it begins suddenly after silence"), "{}", told(&e));
        assert!((lines[0].start - 11.0).abs() < 0.03 && e.pulls.len() == 1 && (e.pulls[0].0 - 1.0).abs() < 0.03, "{}", told(&e));
    }

    #[test]
    fn the_ear_that_hears_first_gives_the_side() {
        let (early, late) = (make(2.0, |t| click(t, 1.0)), make(2.0, |t| click(t, 1.0004)));
        let e = live(&early, &late, RATE);
        assert!(e.sounds.len() == 1 && e.sounds[0].side < -0.2, "{}", told(&e));
        let e = live(&late, &early, RATE);
        assert!(e.sounds.len() == 1 && e.sounds[0].side > 0.2, "{}", told(&e));
        let e = live(&early, &early, RATE);
        assert!(e.sounds.len() == 1 && e.sounds[0].side.abs() < 0.05, "{}", told(&e));
    }

    #[test]
    fn what_starts_together_is_one_sound() {
        let two = |second: f64| make(2.0, |t| 0.3 * tone(t, 500.0, 0.5, 1.5) + 0.3 * tone(t, 2200.0, second, 1.5));
        let x = two(0.5);
        let e = live(&x, &x, RATE);
        assert_eq!(e.sounds.len(), 1, "{}", told(&e));
        let x = two(0.7);
        let e = live(&x, &x, RATE);
        assert_eq!(e.sounds.len(), 2, "{}", told(&e));
        assert!((e.sounds[1].start - 0.7).abs() < 0.02, "{}", told(&e));
    }

    #[test]
    fn opposite_sides_at_once_are_two_sounds() {
        let e = live(&make(2.0, |t| 0.3 * tone(t, 500.0, 0.5, 1.5)), &make(2.0, |t| 0.3 * tone(t, 2200.0, 0.5, 1.5)), RATE);
        assert_eq!(e.sounds.len(), 2, "{}", told(&e));
        assert!(e.sounds.iter().any(|s| s.side < -0.5) && e.sounds.iter().any(|s| s.side > 0.5), "{}", told(&e));
    }

    #[test]
    fn a_steady_tone_loses_the_ear_to_a_new_quiet_sound() {
        let x = make(6.0, |t| 0.4 * tone(t, 300.0, 0.5, 6.0) + 0.04 * tone(t, 2500.0, 4.0, 4.5));
        let e = live(&x, &x, RATE);
        assert_eq!(e.sounds.len(), 2, "{}", told(&e));
        assert!(e.sounds[0].end > 5.9, "the tone goes on: {}", told(&e));
        assert_eq!(e.way.len(), 2, "{}", told(&e));
        assert!(e.way[0].sound == 0 && e.way[0].to < 3.0, "the tone gets dull: {}", told(&e));
        assert!(e.way[1].sound == 1 && (e.way[1].from - 4.0).abs() < 0.05, "{}", told(&e));
    }

    #[test]
    fn an_echo_does_not_move_the_sound() {
        let l = make(2.0, |t| click(t, 1.0));
        let r = make(2.0, |t| click(t, 1.015));
        let e = live(&l, &r, RATE);
        assert!(e.sounds.len() == 1 && e.sounds[0].side < -0.5, "{}", told(&e));
        let e = live(&r, &l, RATE);
        assert!(e.sounds.len() == 1 && e.sounds[0].side > 0.5, "{}", told(&e));
    }

    #[test]
    fn what_stays_tires_the_band_so_a_step_up_is_heard_again() {
        // One band alone, with a level that stays and then steps up.
        let level: Vec<f32> = (0..1500).map(|i| if i < 750 { 0.3 } else { 0.7 }).collect();
        let cells = vec![Cell { left: 1.0, ..Cell::default() }; level.len()];
        let b = Band { hz: 500.0, late: 0.0, cells, level };
        let found = onsets(0, &b, &vec![1.0; 1500], STEP);
        assert_eq!(found.iter().map(|o| o.step / 100).collect::<Vec<_>>(), [0, 7]);
    }

    #[test]
    fn a_band_that_notices_late_still_asks_the_first_arrival() {
        // Faint from the left at once, strong from the right 12 ms later; the band only speaks up after that.
        let mut cells = vec![Cell::default(); 40];
        cells[10..16].fill(Cell { left: 0.1, ..Cell::default() });
        cells[16..22].fill(Cell { right: 1.0, ..Cell::default() });
        let b = Band { hz: 500.0, late: 0.0, level: vec![0.0; 40], cells };
        let c = arrival(&b, &Onset { band: 0, step: 15, time: 0.03, rise: 0.5 }, 10, STEP);
        assert!(c.left > 0.0 && c.right == 0.0, "{} {}", c.left, c.right);
    }

    #[test]
    fn a_louder_echo_still_does_not_move_the_sound() {
        for after in [0.012, 0.015, 0.025] {
            let e = live(&make(2.0, |t| 0.3 * click(t, 1.0)), &make(2.0, |t| click(t, 1.0 + after)), RATE);
            assert!(e.sounds.len() == 1 && e.sounds[0].side < -0.2, "{after}: {}", told(&e));
        }
    }

    #[test]
    fn steady_noise_is_not_one_beginning_after_another() {
        let x = make(20.0, |t| 0.25 * noise(t));
        let e = live(&x, &x, RATE);
        assert!(!e.sounds.is_empty() && e.sounds[0].start < 0.05 && e.sounds.len() <= 8, "{} sounds", e.sounds.len());
    }

    #[test]
    fn a_long_film_heard_in_pieces_is_the_same() {
        // clicks on changing sides, one just before and one just after a border between two pieces
        let at = [0.4, 1.3, 2.7, 3.97, 4.02, 5.5, 7.98, 9.1];
        let one = |way: usize| make(10.0, |t| at.iter().enumerate().map(|(i, a)| click(t, *a) * if i % 2 == way { 0.8 } else { 0.1 }).sum::<f64>() + 0.002 * noise(t));
        let (l, r) = (one(0), one(1));
        let (whole, pieces) = (in_pieces(&l, &r, RATE, 120), in_pieces(&l, &r, RATE, 4));
        let line = |e: &LivingEar| e.sounds.iter().filter(|s| s.stands > 0.4).map(|s| ((s.start * 50.0).round() as i32, whereabouts(s.side))).collect::<Vec<_>>();
        assert!(line(&whole).len() >= 7, "{:?}", line(&whole));
        assert_eq!(line(&whole), line(&pieces));
    }

    #[test]
    fn a_click_on_or_beside_a_border_is_told_once() {
        let at = [3.99, 8.0, 12.01];
        let x = make(15.0, |t| at.iter().map(|a| click(t, *a)).sum());
        let e = in_pieces(&x, &x, RATE, 4);
        assert_eq!(e.sounds.len(), at.len(), "{}", told(&e));
        assert!(e.sounds.iter().zip(at).all(|(s, a)| (s.start - a).abs() < 0.02), "{}", told(&e));
    }

    #[test]
    fn fed_little_by_little_it_hears_the_same() {
        let x = make(300.0, |t| click(t, (t / 7.3).floor() * 7.3 + 1.0) + 0.002 * noise(t));
        let mut pieces = Pieces::new(RATE, 120);
        x.chunks(5000).for_each(|part| pieces.push(part, part));
        assert_eq!(told(&pieces.close()), told(&live(&x, &x, RATE)));
    }

    #[test]
    fn silence_gives_nothing() {
        let x = vec![0.0; 3 * RATE as usize];
        let e = live(&x, &x, RATE);
        assert!(e.sounds.is_empty() && e.way.is_empty() && e.pulls.is_empty() && e.events(0.0).is_empty(), "{}", told(&e));
        assert!(e.sentence().contains("no sound"));
    }

    #[test]
    fn nothing_strange_breaks_it() {
        let nan = vec![f32::NAN; 4000];
        let inf = vec![f32::INFINITY; 4000];
        let big = vec![f32::MAX; 4000];
        let tone = make(1.0, |t| 0.5 * (TAU * 440.0 * t).sin());
        for (l, r, rate) in [
            (&[][..], &[][..], RATE),
            (&[0.5][..], &[0.5][..], RATE),
            (&tone[..], &[][..], RATE),
            (&tone[..], &tone[..], RATE),
            (&tone[..], &tone[..], 0),
            (&tone[..], &tone[..], 1000),
            (&tone[..], &tone[..], u32::MAX),
            (&nan[..], &inf[..], RATE),
            (&big[..], &big[..], RATE),
        ] {
            let e = live(l, r, rate);
            assert!(e.sounds.iter().all(|s| s.start.is_finite() && s.end >= s.start && s.side.is_finite() && s.stands.is_finite()));
            assert!(e.pulls.iter().all(|p| p.0.is_finite() && (0.0..=1.0).contains(&p.1)));
            e.events(0.0);
            e.sentence();
        }
    }

    #[test]
    #[ignore = "timing, run with --release --ignored"]
    fn a_minute_of_two_sides_is_heard_fast() {
        let l = make(60.0, |t| 0.2 * (TAU * 220.0 * t).sin() + 0.3 * noise(t) * (-(t % 0.5) * 30.0).exp());
        let r = make(60.0, |t| 0.2 * (TAU * 330.0 * t).sin() + 0.3 * noise(t + 100.0) * (-((t + 0.25) % 0.7) * 30.0).exp());
        let clock = std::time::Instant::now();
        let e = live(&l, &r, RATE);
        let took = clock.elapsed().as_secs_f64();
        println!("one minute of stereo heard by the living ear in {took:.2} s, {} sounds", e.sounds.len());
        assert!(took < 3.0);
    }
}
