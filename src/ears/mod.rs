//! What can be heard: silence, loudness, music and its beat, single sounds, pitch, and the words.

mod beat;
mod fft;
mod level;
pub mod living;
mod onset;
mod pitch;
#[cfg(test)]
mod tests;
mod tone;
mod words;

use crate::media::{self, Blocks, Result};
use crate::timeline::{Event, Sense};
use std::path::{Path, PathBuf};

#[derive(Default, Debug)]
pub struct Heard {
    pub events: Vec<Event>,
    /// Times of the beat, when there is one.
    pub beats: Vec<f64>,
    /// Times where a sound begins suddenly, for comparing with cuts and movements.
    pub hits: Vec<f64>,
}

#[derive(Default, Clone, Debug)]
pub struct Listen {
    /// A whisper.cpp model file. Without it everything is heard except the words.
    pub speech_model: Option<PathBuf>,
    /// Only this piece is heard; the times in the answer are still those of the whole film.
    pub piece: media::Piece,
}

/// The sound as a picture: time to the right, height of the tone upward.
pub struct Voiceprint {
    /// (number of the column, its rows), in order.
    columns: Vec<(usize, Vec<f32>)>,
    per_second: f64,
    from: f64,
}

const ROWS: usize = 100;

impl Voiceprint {
    /// `height` 0 is 50 Hz, 1 is 10 kHz, evenly by octaves. The answer is 0 (nothing) to 1 (loud).
    pub fn at(&self, t: f64, height: f32) -> f32 {
        let row = (height.clamp(0.0, 1.0) * (ROWS - 1) as f32) as usize;
        let column = ((t - self.from) * self.per_second).max(0.0) as usize;
        self.columns.binary_search_by_key(&column, |c| c.0).map_or(0.0, |i| self.columns[i].1[row])
    }
}

/// `times`: the moments of the film that will be asked for, in order. Only their columns are made.
/// Where they lie far apart (a long film), each takes the loudest of everything up to the next.
pub fn voiceprint(file: &Path, piece: media::Piece, times: &[f64]) -> Result<Voiceprint> {
    print_of(&mut media::Sound::open(file, RATE, 1, piece)?, piece.map_or(0.0, |p| p.0), times)
}

fn print_of(sound: &mut dyn Blocks, from: f64, times: &[f64]) -> Result<Voiceprint> {
    let spec = fft::Spectrum::new(2048);
    let per_second = RATE as f64 / HOP as f64;
    let asked: Vec<usize> = times.iter().map(|t| ((t - from) * per_second).max(0.0) as usize).collect();
    // How many columns after each asked one go into it. Over half an hour, all of them.
    let long = times.last().zip(times.first()).is_some_and(|(b, a)| b - a > 1800.0);
    let span = |k: usize| if long { asked.get(k + 1).map_or(1, |n| n - asked[k]).max(1) } else { 1 };
    let bin = |r: usize| 50.0 * 200f32.powf(r as f32 / ROWS as f32) * 2048.0 / RATE as f32;
    let mut columns: Vec<(usize, Vec<f32>)> = Vec::new();
    let (mut x, mut first, mut i, mut k) = (Vec::new(), 0usize, 0usize, 0usize);
    let mut over = false;
    while !over {
        over = !sound.block(&mut x)?;
        let end = first + x.len();
        while if over { i * HOP < end } else { i * HOP + 1024 <= end } {
            while k < asked.len() && asked[k] + span(k) <= i {
                k += 1;
            }
            if k < asked.len() && asked[k] <= i {
                let m = spec.at(&x, i * HOP - first);
                let column = (0..ROWS).map(|r| {
                    let (a, b) = (bin(r) as usize, (bin(r + 1).ceil() as usize).clamp(bin(r) as usize + 1, m.len()));
                    let top = m[a..b].iter().fold(1e-6f32, |t, v| t.max(*v));
                    ((20.0 * top.log10() + 75.0) / 65.0).clamp(0.0, 1.0)
                });
                match columns.last_mut() {
                    Some(c) if c.0 == asked[k] => c.1.iter_mut().zip(column).for_each(|(a, b)| *a = a.max(b)),
                    _ => columns.push((asked[k], column.collect())),
                }
            }
            i += 1;
        }
        let gone = (i * HOP).saturating_sub(1024).saturating_sub(first).min(x.len());
        x.drain(..gone);
        first += gone;
    }
    Ok(Voiceprint { columns, per_second, from })
}

const HOP: usize = 512;

/// Enough for the ear's purpose; nothing here needs what lies over 11 kHz.
const RATE: u32 = 22050;

/// Gives the sound of the film from its beginning, as often as it is asked.
type Open<'a> = dyn Fn() -> Result<Box<dyn Blocks + 'a>> + 'a;

/// How much sound stays open behind the place that is being looked at.
const BACK: usize = 4096;
/// The stretch of the sound that is open now: both sides and their middle. A film of any length
/// passes through it, and everything before `first` has been let go.
struct Reel<'a> {
    from: Box<dyn Blocks + 'a>,
    /// Which value of the whole sound the three lists begin with.
    first: usize,
    left: Vec<f32>,
    right: Vec<f32>,
    mono: Vec<f32>,
    raw: Vec<f32>,
    over: bool,
}

impl<'a> Reel<'a> {
    fn new(open: &Open<'a>) -> Result<Self> {
        Ok(Self { from: open()?, first: 0, left: Vec::new(), right: Vec::new(), mono: Vec::new(), raw: Vec::new(), over: false })
    }

    /// How much of the whole sound has arrived.
    fn end(&self) -> usize {
        self.first + self.mono.len()
    }

    /// Lets go of what lies more than `BACK` before `keep`, then takes in the next block.
    fn more(&mut self, keep: usize) -> Result<()> {
        let gone = keep.saturating_sub(BACK).saturating_sub(self.first);
        // Only now and then, so that the rest is not moved for every block.
        if gone >= 1 << 16 {
            let gone = gone.min(self.mono.len());
            self.left.drain(..gone);
            self.right.drain(..gone);
            self.mono.drain(..gone);
            self.first += gone;
        }
        self.over = !self.from.block(&mut self.raw)?;
        let clean = |v: f32| if v.is_finite() { v.clamp(-4.0, 4.0) } else { 0.0 };
        let pairs = self.raw.len() / 2;
        for p in self.raw[..pairs * 2].chunks_exact(2) {
            let (l, r) = (clean(p[0]), clean(p[1]));
            self.left.push(l);
            self.right.push(r);
            self.mono.push((l + r) / 2.0);
        }
        self.raw.drain(..pairs * 2);
        Ok(())
    }
}

/// The frames of one kind: every `hop` values, `count` of them in all once the sound is over.
struct Pace {
    hop: usize,
    next: usize,
}

impl Pace {
    fn every(hop: usize) -> Self {
        Self { hop, next: 0 }
    }

    /// The next frame that can be worked on: its number, and where it begins in the open sound.
    /// `ahead` values after its beginning must have arrived, or the whole sound.
    fn take(&mut self, reel: &Reel, ahead: usize, count: usize) -> Option<(usize, usize)> {
        let at = self.next * self.hop;
        let ready = if reel.over { self.next < count } else { at + ahead <= reel.end() };
        ready.then(|| {
            self.next += 1;
            (self.next - 1, at.saturating_sub(reel.first))
        })
    }

    fn at(&self) -> usize {
        self.next * self.hop
    }
}

fn ev(start: f64, end: f64, kind: &'static str, weight: f32, text: impl Into<String>) -> Event {
    Event::new(start, end, Sense::Ears, kind, weight, text)
}

fn median(v: &[f64]) -> Option<f64> {
    let mut v = v.to_vec();
    v.sort_by(f64::total_cmp);
    v.get(v.len() / 2).copied()
}

pub fn listen(file: &Path, how: &Listen) -> Result<Heard> {
    let info = media::probe(file)?;
    if !info.sound {
        let none = ev(0.0, info.seconds, "silence", 0.8, "the film has no sound at all");
        return Ok(Heard { events: vec![none], ..Heard::default() });
    }
    let open = || media::Sound::open(file, RATE, 2, how.piece).map(|s| Box::new(s) as Box<dyn Blocks>);
    let mut heard = hear(&open, RATE)?;
    if let Some(model) = &how.speech_model {
        heard.events.extend(words::words(file, model, how.piece)?);
        crate::timeline::sort(&mut heard.events);
    }
    if let Some((from, _)) = how.piece {
        heard.events.iter_mut().for_each(|e| (e.start, e.end) = (e.start + from, e.end + from));
        heard.beats.iter_mut().chain(&mut heard.hits).for_each(|t| *t += from);
    }
    Ok(heard)
}

/// Everything but the words. The sound goes past twice: first for all that needs only what is near,
/// then, with the loudness floor and the usual newness of the whole film known, for the hits.
fn hear<'a>(open: &Open<'a>, rate: u32) -> Result<Heard> {
    let mut reel = Reel::new(open)?;
    let (step, fifth) = ((rate as usize / level::STEPS).max(1), (rate as usize / 20).max(1));
    let (mut blocks, mut loud, mut pans) = (Vec::new(), Vec::new(), Vec::new());
    let mut weighted = (level::Weighted::new(rate as f64), level::Weighted::new(rate as f64));
    let mut flux = onset::Flux::new();
    let mut noise = onset::Noise::new(rate);
    let mut steady = tone::Steadiness::new(rate);
    // A tune holds its notes; a speaking voice moves, so it is followed with a shorter look.
    let (long, short) = (pitch::Tracker::new(rate, 1024, 0.15), pitch::Tracker::new(rate, 512, 0.3));
    let (mut p, mut spoken) = (Vec::new(), Vec::new());
    let mut band = pitch::Band::new(rate);
    let mut paces = [Pace::every(step), Pace::every(fifth), Pace::every(onset::HOP), Pace::every(onset::STEP), Pace::every(tone::HOP), Pace::every(pitch::HOP)];
    let [small, side, new, hiss, held, tune] = &mut paces;
    loop {
        let keep = [small.at(), side.at(), new.at(), hiss.at(), held.at(), tune.at()].into_iter().min().unwrap_or(0);
        reel.more(keep)?;
        let n = reel.end();
        while let Some((_, a)) = small.take(&reel, step, n.div_ceil(step)) {
            let b = (a + step).min(reel.mono.len());
            let (l, r) = (&reel.left[a..b], &reel.right[a..b]);
            blocks.push(level::block(l, r));
            loud.push((weighted.0.energy(l) + weighted.1.energy(r)) / (b - a).max(1) as f64);
        }
        while let Some((_, a)) = side.take(&reel, fifth, n.div_ceil(fifth)) {
            let b = (a + fifth).min(reel.mono.len());
            pans.push(level::pan_power(&reel.left[a..b], &reel.right[a..b]));
        }
        while let Some((_, at)) = new.take(&reel, BACK, n.div_ceil(onset::HOP)) {
            flux.frame(&reel.mono, at);
        }
        while let Some((_, at)) = hiss.take(&reel, BACK, n / onset::STEP) {
            noise.frame(&reel.mono, at);
        }
        while let Some((_, at)) = held.take(&reel, BACK, n / tone::HOP) {
            steady.frame(&reel.mono, at);
        }
        while let Some((_, at)) = tune.take(&reel, BACK, n / pitch::HOP) {
            p.push(long.frame(&reel.mono, at));
            spoken.push(short.frame(&reel.mono, at));
            band.frame(&reel.mono, at);
        }
        if reel.over {
            break;
        }
    }
    let samples = reel.end();
    drop(reel);

    let mut heard = Heard::default();
    let out = &mut heard.events;
    let total = samples as f64 / rate as f64;
    if samples == 0 {
        out.push(ev(0.0, 0.0, "silence", 0.8, "the sound track is empty"));
        return Ok(heard);
    }
    let floor = level::floor_of(&blocks);
    let quiet = level::silences(&blocks, floor);
    if blocks.iter().all(|b| level::db(b.0) < floor) {
        let digital = blocks.iter().all(|b| b.1 < 1e-4);
        let what = if digital { "complete digital silence, the track is empty" } else { "near silence all through, only faint noise" };
        out.push(ev(0.0, total, "silence", 0.8, what));
        return Ok(heard);
    }
    for &(a, b, digital) in &quiet {
        let what = if digital { "complete silence (digital zero)" } else { "near silence (only faint noise)" };
        let weight = (0.35 + (b - a) / 3.0).min(0.85) as f32;
        out.push(ev(a, b, "silence", weight, format!("{what} for {:.1} s", b - a)));
    }
    level::loudness(&loud, &quiet, out);
    level::sides(&pans, floor, out);

    let flux = flux.done;
    let mut hits = onset::Hits::new(&flux, floor, rate);
    // A hit is listened to for a second and a half after it begins.
    let ahead = 2 * rate as usize + BACK;
    let mut reel = Reel::new(open)?;
    let mut new = Pace::every(onset::HOP);
    loop {
        reel.more(new.at())?;
        while let Some((i, _)) = new.take(&reel, ahead, flux.len()) {
            hits.frame(i, &reel.mono, reel.first);
        }
        if reel.over {
            break;
        }
    }
    drop(reel);
    onset::tell(total, &hits.found, &hits.like, out);
    onset::whooshes(&noise.done, rate, floor, out);
    heard.beats = beat::beats(rate, &flux, &hits.found, out);
    heard.hits = hits.found.iter().map(|h| h.time).collect();

    tone::music(&steady.close(floor), rate, &p, &heard.beats, out);
    pitch::melody(samples, rate, &p, floor, out);
    pitch::voice(rate, &spoken, &band.done, floor, out);

    thin(out, total);
    crate::timeline::sort(out);
    Ok(heard)
}

/// A short report must stay short: past about 25 in half a minute the weakest step back.
fn thin(events: &mut [Event], seconds: f64) {
    let room = ((seconds / 30.0 * 24.0) as usize).max(10);
    let mut loud: Vec<usize> = (0..events.len()).filter(|&i| events[i].weight >= 0.5).collect();
    loud.sort_by(|&a, &b| events[b].weight.total_cmp(&events[a].weight));
    for &i in loud.iter().skip(room) {
        events[i].weight = 0.49;
    }
}
