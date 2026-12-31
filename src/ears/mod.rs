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

use crate::media::{self, Result};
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
    columns: Vec<Vec<f32>>,
    per_second: f64,
    from: f64,
}

const ROWS: usize = 100;

impl Voiceprint {
    /// `height` 0 is 50 Hz, 1 is 10 kHz, evenly by octaves. The answer is 0 (nothing) to 1 (loud).
    pub fn at(&self, t: f64, height: f32) -> f32 {
        let row = (height.clamp(0.0, 1.0) * (ROWS - 1) as f32) as usize;
        self.columns.get(((t - self.from) * self.per_second).max(0.0) as usize).map_or(0.0, |c| c[row])
    }
}

pub fn voiceprint(file: &Path, piece: media::Piece) -> Result<Voiceprint> {
    let x = media::sound(file, RATE, 1, piece)?;
    let hop = 512;
    let spec = fft::Spectrum::new(2048);
    let columns = (0..x.len().div_ceil(hop))
        .map(|i| {
            let m = spec.at(&x, i * hop);
            let bin = |r: usize| 50.0 * 200f32.powf(r as f32 / ROWS as f32) * 2048.0 / RATE as f32;
            (0..ROWS)
                .map(|r| {
                    let (a, b) = (bin(r) as usize, (bin(r + 1).ceil() as usize).clamp(bin(r) as usize + 1, m.len()));
                    let top = m[a..b].iter().fold(1e-6f32, |t, v| t.max(*v));
                    ((20.0 * top.log10() + 75.0) / 65.0).clamp(0.0, 1.0)
                })
                .collect()
        })
        .collect();
    Ok(Voiceprint { columns, per_second: RATE as f64 / hop as f64, from: piece.map_or(0.0, |p| p.0) })
}

/// Enough for the ear's purpose; nothing here needs what lies over 11 kHz.
const RATE: u32 = 22050;

/// The decoded film, both sides and their middle.
struct Sound {
    rate: u32,
    left: Vec<f32>,
    right: Vec<f32>,
    mono: Vec<f32>,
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
    let both = media::sound(file, RATE, 2, how.piece)?;
    let mut heard = hear(&both, RATE);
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

/// Everything but the words, from sound that is already open: left and right in turn.
fn hear(both: &[f32], rate: u32) -> Heard {
    let clean = |v: &f32| if v.is_finite() { v.clamp(-4.0, 4.0) } else { 0.0 };
    let left: Vec<f32> = both.iter().step_by(2).map(clean).collect();
    let right: Vec<f32> = both.iter().skip(1).step_by(2).map(clean).collect();
    let mono: Vec<f32> = left.iter().zip(&right).map(|(l, r)| (l + r) / 2.0).collect();
    let s = Sound { rate, left, right, mono };
    let mut heard = Heard::default();
    let out = &mut heard.events;
    let total = s.mono.len() as f64 / rate as f64;
    if s.mono.is_empty() {
        out.push(ev(0.0, 0.0, "silence", 0.8, "the sound track is empty"));
        return heard;
    }

    let blocks = level::blocks(&s);
    let floor = level::floor_of(&blocks);
    let quiet = level::silences(&blocks, floor);
    if blocks.iter().all(|b| level::db(b.0) < floor) {
        let digital = blocks.iter().all(|b| b.1 < 1e-4);
        let what = if digital { "complete digital silence, the track is empty" } else { "near silence all through, only faint noise" };
        out.push(ev(0.0, total, "silence", 0.8, what));
        return heard;
    }
    for &(a, b, digital) in &quiet {
        let what = if digital { "complete silence (digital zero)" } else { "near silence (only faint noise)" };
        let weight = (0.35 + (b - a) / 3.0).min(0.85) as f32;
        out.push(ev(a, b, "silence", weight, format!("{what} for {:.1} s", b - a)));
    }
    level::loudness(&level::loud_blocks(&s), &quiet, out);
    level::sides(&s, floor, out);

    let flux = onset::flux(&s);
    let hits = onset::hits(&s, &flux, floor);
    onset::tell(&s, &hits, out);
    onset::whooshes(&s, floor, out);
    heard.beats = beat::beats(&s, &flux, &hits, out);
    heard.hits = hits.iter().map(|h| h.time).collect();

    // A tune holds its notes; a speaking voice moves, so it is followed with a shorter look.
    let p = pitch::track(&s, 1024, 0.15);
    tone::music(&s, &p, &heard.beats, floor, out);
    pitch::melody(&s, &p, floor, out);
    pitch::voice(&s, &pitch::track(&s, 512, 0.3), floor, out);

    thin(out, total);
    crate::timeline::sort(out);
    heard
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
