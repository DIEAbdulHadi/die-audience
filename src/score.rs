//! The whole film on one sheet, like the score of a piece of music: colours, movement and sound under each other.

use crate::draw::{Canvas, Rgb};
use crate::ears::{Heard, Voiceprint};
use crate::eyes::{Seen, cuts::Change, watch::FIELD};

const LEFT: i32 = 96;
const WIDE: i32 = 1500;
const PAPER: Rgb = [16, 14, 20];
const INK: Rgb = [225, 218, 235];
const FAINT: Rgb = [70, 62, 84];
const VIOLET: Rgb = [150, 120, 255];
const PINK: Rgb = [255, 110, 180];

/// Past this a mark for every single thing would turn into one solid bar, so the marks are counted instead.
const CROWDED: f64 = 1800.0;

/// The moments at which the sound picture is looked at, one for each point from left to right.
pub fn times(from: f64, to: f64) -> Vec<f64> {
    let long = (to - from).max(0.001);
    (0..WIDE).map(|i| from + i as f64 / WIDE as f64 * long).collect()
}

/// How many of the moments fall on each point, as a part of the fullest point.
fn crowd(moments: impl Iterator<Item = f64>, from: f64, long: f64) -> Vec<f64> {
    let mut count = vec![0.0f64; WIDE as usize];
    for t in moments {
        let i = ((t - from) / long * WIDE as f64).floor();
        if (0.0..WIDE as f64).contains(&i) {
            count[i as usize] += 1.0;
        }
    }
    let most = count.iter().fold(1.0f64, |m, v| m.max(*v));
    count.iter_mut().for_each(|v| *v /= most);
    count
}

/// Bars from `bottom` upwards, at least two points high where there is anything at all.
fn bars(c: &mut Canvas, crowd: &[f64], bottom: i32, high: i32, colour: Rgb) {
    for (i, v) in crowd.iter().enumerate().filter(|(_, v)| **v > 0.0) {
        let h = ((v * high as f64).round() as i32).clamp(2, high);
        c.fill(LEFT + i as i32, bottom - h, 1, h, colour);
    }
}

pub fn draw(seen: Option<&Seen>, heard: &Heard, print: Option<&Voiceprint>, pulse: &[f32], from: f64, to: f64) -> Canvas {
    let mut c = Canvas::new((LEFT + WIDE + 16) as usize, 640, PAPER);
    let long = (to - from).max(0.001);
    let x = |t: f64| LEFT + ((t - from) / long * WIDE as f64) as i32;
    let crowded = long > CROWDED;
    let name = |c: &mut Canvas, y: i32, words: &str| c.text(6, y, 2, INK, words);

    // Seconds, with a number at a step that leaves room.
    let step = [0.1, 0.25, 0.5, 1.0, 2.0, 5.0, 10.0, 30.0, 60.0, 300.0, 600.0].into_iter().find(|s| long / s <= 20.0).unwrap_or(1800.0);
    let mut t = (from / step).ceil() * step;
    while t <= to {
        c.fill(x(t), 24, 1, 600, FAINT);
        let label = if step < 1.0 { format!("{t:.2}") } else { format!("{}:{:02}", t as u64 / 60, t as u64 % 60) };
        c.text(x(t) + 3, 6, 2, INK, &label);
        t += step;
    }

    if let Some(s) = seen {
        name(&mut c, 80, "PICTURE");
        name(&mut c, 200, "MOVES");
        name(&mut c, 260, "CUTS");
        let m = &s.film.moments;
        let mut last = 170;
        for i in 0..WIDE {
            let a = (i as usize * m.len() / WIDE as usize).min(m.len() - 1);
            let b = ((i as usize + 1) * m.len() / WIDE as usize).clamp(a + 1, m.len());
            for r in 0..FIELD {
                let mut sum = [0u32; 3];
                (0..FIELD).for_each(|k| (0..3).for_each(|n| sum[n] += m[a].print[r * FIELD + k][n] as u32));
                c.fill(LEFT + i, 30 + r as i32 * 10, 1, 10, sum.map(|v| (v / FIELD as u32) as u8));
            }
            // Over hours the strongest moment of each point is always a cut, so the middle of them is shown.
            let busy = if crowded { m[a..b].iter().map(|m| m.change).sum::<f32>() / (b - a) as f32 } else { m[a..b].iter().map(|m| m.change).fold(0.0, f32::max) };
            let y = 236 - (busy.min(0.7) / 0.7 * 76.0) as i32;
            c.fill(LEFT + i, y, 1, 237 - y, [70, 54, 130]);
            c.fill(LEFT + i, y.min(last), 1, (y - last).abs().max(2), VIOLET);
            last = y;
        }
        if crowded {
            let cuts = s.turns.iter().filter(|t| t.what != Change::Light).map(|t| from + t.from as f64 / s.film.fps);
            bars(&mut c, &crowd(cuts, from, long), 280, 30, INK);
        }
        for t in s.turns.iter().filter(|_| !crowded) {
            let (a, b) = (x(from + t.from as f64 / s.film.fps), x(from + t.to as f64 / s.film.fps));
            let colour = if t.what == Change::Light { FAINT } else { INK };
            c.fill(a, 250, (b - a).max(2), 30, colour);
        }
    }
    if let Some(p) = print {
        name(&mut c, 380, "SOUND");
        name(&mut c, 296, "HIGH");
        name(&mut c, 470, "LOW");
        for (i, t) in (0..WIDE).zip(times(from, to)) {
            for r in 0..200 {
                let v = p.at(t, 1.0 - r as f32 / 199.0);
                let k = |a: u8, b: u8, v: f32| (a as f32 + (b as f32 - a as f32) * v) as u8;
                let colour = if v < 0.5 { [0, 1, 2].map(|n| k(PAPER[n], [130, 50, 190][n], v * 2.0)) } else { [0, 1, 2].map(|n| k([130, 50, 190][n], [255, 214, 190][n], v * 2.0 - 1.0)) };
                c.dot(LEFT + i, 290 + r, colour);
            }
        }
        name(&mut c, 500, "HITS");
        name(&mut c, 528, "BEAT");
        if crowded {
            bars(&mut c, &crowd(heard.hits.iter().copied(), from, long), 516, 18, PINK);
            bars(&mut c, &crowd(heard.beats.iter().copied(), from, long), 540, 12, VIOLET);
        } else {
            for t in heard.hits.iter().filter(|t| (from..to).contains(*t)) {
                c.fill(x(*t), 498, 2, 18, PINK);
            }
            for t in heard.beats.iter().filter(|t| (from..to).contains(*t)) {
                c.disc(x(*t) as f32, 534.0, 3.0, VIOLET);
            }
        }
    }
    name(&mut c, 586, "FEEL");
    for i in 0..WIDE {
        let a = i as usize * pulse.len() / WIDE as usize;
        let v = if crowded {
            // Over hours one point stands for many steps: their middle.
            let b = ((i as usize + 1) * pulse.len() / WIDE as usize).clamp(a + 1, pulse.len().max(a + 1));
            pulse.get(a..b.min(pulse.len())).map_or(0.0, |p| p.iter().sum::<f32>() / p.len().max(1) as f32)
        } else {
            pulse.get(a).copied().unwrap_or(0.0)
        }
        .clamp(0.0, 1.0);
        let high = (v * 70.0) as i32;
        c.fill(LEFT + i, 622 - high, 1, high + 1, [0, 1, 2].map(|n| (VIOLET[n] as f32 + (PINK[n] as f32 - VIOLET[n] as f32) * v) as u8));
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hours_of_marks_stay_countable() {
        let c = crowd([0.0, 1.0, 2.0, 3600.0, 3601.0, 7199.0, 9000.0].into_iter(), 0.0, 7200.0);
        assert_eq!((c.len(), c[0], c[750], c[1499]), (1500, 1.0, 2.0 / 3.0, 1.0 / 3.0));
        let heard = Heard { hits: (0..7200).map(f64::from).collect(), beats: (0..14400).map(|i| i as f64 / 2.0).collect(), ..Heard::default() };
        draw(None, &heard, None, &vec![0.5; 72000], 0.0, 7200.0);
    }
}
