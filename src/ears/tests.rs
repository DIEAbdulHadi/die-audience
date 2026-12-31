//! Sounds made here, where the truth is known.

use super::*;
use crate::media::{Blocks, Result};
use std::f64::consts::TAU;

const R: f64 = RATE as f64;

fn make(seconds: f64, f: impl Fn(f64) -> f64) -> Vec<f32> {
    (0..(seconds * R) as usize).flat_map(|i| [f(i as f64 / R) as f32; 2]).collect()
}

/// Sound that arrives so many values at a time.
struct Fed<'a> {
    left: &'a [f32],
    size: usize,
}

impl Blocks for Fed<'_> {
    fn block(&mut self, into: &mut Vec<f32>) -> Result<bool> {
        let (now, rest) = self.left.split_at(self.size.min(self.left.len()));
        into.extend_from_slice(now);
        self.left = rest;
        Ok(!now.is_empty())
    }
}

fn hear_fed(both: &[f32], rate: u32, size: usize) -> Heard {
    super::hear(&|| Ok(Box::new(Fed { left: both, size }) as Box<dyn Blocks>), rate).unwrap()
}

/// An odd number of values at a time, so that borders fall everywhere, also between left and right.
fn hear(both: &[f32], rate: u32) -> Heard {
    hear_fed(both, rate, 9973)
}

/// The same every run: noise from the time itself.
fn noise(t: f64) -> f64 {
    let mut x = (t * R).round() as u64 ^ 0x9E3779B97F4A7C15;
    x = x.wrapping_mul(0xBF58476D1CE4E5B9);
    x ^= x >> 31;
    x = x.wrapping_mul(0x94D049BB133111EB);
    ((x >> 40) as f64 / (1u64 << 23) as f64) - 1.0
}

fn of<'a>(h: &'a Heard, kind: &str) -> Vec<&'a Event> {
    h.events.iter().filter(|e| e.kind == kind).collect()
}

fn lines(h: &Heard) -> String {
    h.events.iter().map(|e| e.line()).collect::<Vec<_>>().join("\n")
}

fn sound(h: &Heard) {
    for e in &h.events {
        assert!(e.start.is_finite() && e.end.is_finite() && e.weight.is_finite() && !e.text.contains("NaN") && !e.text.contains("inf "), "{}", e.line());
    }
    assert!(h.beats.iter().chain(&h.hits).all(|t| t.is_finite()));
}

#[test]
fn a_sine_of_440_is_a4() {
    let h = hear(&make(3.0, |t| 0.4 * (TAU * 440.0 * t).sin()), RATE);
    sound(&h);
    let m = of(&h, "melody");
    assert!(m.iter().any(|e| e.text.contains("A4") && e.text.contains("440 Hz")), "{}", lines(&h));
    assert!(of(&h, "tone").iter().any(|e| e.text.contains("A4")), "{}", lines(&h));
    assert!(h.beats.is_empty() && of(&h, "voice").is_empty(), "{}", lines(&h));
}

#[test]
fn clicks_at_120_give_the_tempo_and_the_beats() {
    let click = |t: f64| {
        let since = (t - 0.2).rem_euclid(0.5);
        if t > 0.2 && since < 0.02 { 0.8 * noise(t) * (-since * 200.0).exp() } else { 0.0 }
    };
    let h = hear(&make(16.0, click), RATE);
    sound(&h);
    let b = of(&h, "beat");
    assert_eq!(b.len(), 1, "{}", lines(&h));
    let bpm: f64 = b[0].text.split("about ").nth(1).unwrap().split(' ').next().unwrap().parse().unwrap();
    assert!((118.0..=122.0).contains(&bpm), "{}", lines(&h));
    assert!(h.beats.len() >= 28, "{:?}", h.beats);
    for t in &h.beats {
        let off = (t - 0.2 + 0.25).rem_euclid(0.5) - 0.25;
        assert!(off.abs() < 0.03, "beat at {t} is {off} off");
    }
}

#[test]
fn silence_between_two_tones() {
    for quiet in [0.0, 0.0008] {
        let h = hear(&make(5.0, |t| if (2.0..3.2).contains(&t) { quiet * noise(t) } else { 0.3 * (TAU * 300.0 * t).sin() }), RATE);
        sound(&h);
        let s = of(&h, "silence");
        assert_eq!(s.len(), 1, "{}", lines(&h));
        assert!((s[0].start - 2.0).abs() < 0.05 && (s[0].end - 3.2).abs() < 0.05, "{}", s[0].line());
        assert_eq!(s[0].text.contains("digital"), quiet == 0.0, "{}", s[0].line());
    }
}

#[test]
fn a_burst_of_noise_is_a_hit_where_it_starts() {
    let h = hear(&make(4.0, |t| if (1.7..1.9).contains(&t) { 0.6 * noise(t) } else { 0.002 * (TAU * 100.0 * t).sin() }), RATE);
    sound(&h);
    assert!(h.hits.iter().any(|t| (t - 1.7).abs() < 0.02), "{:?}", h.hits);
    assert!(of(&h, "hit").iter().any(|e| (e.start - 1.7).abs() < 0.02), "{}", lines(&h));
}

#[test]
fn a_low_thump_is_called_low() {
    let h = hear(&make(3.0, |t| if t >= 1.0 { 0.8 * (TAU * 70.0 * (t - 1.0)).sin() * (-(t - 1.0) * 14.0).exp() } else { 0.0 }), RATE);
    assert!(of(&h, "hit").iter().any(|e| e.text.contains("low thump")), "{}", lines(&h));
}

#[test]
fn a_tone_travels_left_to_right() {
    let both: Vec<f32> = (0..(4.0 * R) as usize)
        .flat_map(|i| {
            let t = i as f64 / R;
            let p = ((t - 1.0) / 2.0).clamp(0.0, 1.0);
            let v = 0.4 * (TAU * 500.0 * t).sin();
            [(v * (1.0 - p)) as f32, (v * p) as f32]
        })
        .collect();
    let h = hear(&both, RATE);
    sound(&h);
    let s = of(&h, "side");
    assert!(s.iter().any(|e| e.text.contains("from the left to the right") && e.start > 0.7 && e.end < 3.3), "{}", lines(&h));
}

#[test]
fn white_noise_has_no_beat_no_melody_no_voice() {
    for seconds in [5.0, 30.0] {
        let h = hear(&make(seconds, |t| 0.25 * noise(t)), RATE);
        sound(&h);
        assert!(h.beats.is_empty(), "{}", lines(&h));
        for kind in ["beat", "melody", "voice", "music", "tone", "whoosh", "hit"] {
            assert!(of(&h, kind).is_empty(), "{}", lines(&h));
        }
    }
}

#[test]
fn a_sweep_goes_up() {
    // Two octaves from A3 in two seconds.
    let h = hear(&make(2.0, |t| 0.4 * (TAU * 220.0 * (2f64.powf(t) - 1.0) / std::f64::consts::LN_2).sin()), RATE);
    sound(&h);
    let m = of(&h, "melody");
    assert!(m.iter().any(|e| e.text.contains("rises from A") || e.text.contains("rises from B")), "{}", lines(&h));
}

#[test]
fn swelling_noise_is_a_whoosh() {
    let h = hear(&make(3.0, |t| if (1.0..2.0).contains(&t) { 0.4 * noise(t) * (std::f64::consts::PI * (t - 1.0)).sin().powi(2) } else { 0.0 }), RATE);
    assert!(!of(&h, "whoosh").is_empty(), "{}", lines(&h));
}

#[test]
fn a_fade_and_a_step_are_told() {
    let h = hear(&make(10.0, |t| if t < 5.0 { 0.03 } else { 0.3 } * ((10.0 - t) / 3.0).min(1.0).powi(2) * (TAU * 400.0 * t).sin()), RATE);
    let l = lines(&h);
    assert!(l.contains("gets louder suddenly") && l.contains("fades out"), "{l}");
}

#[test]
fn nothing_strange_breaks_it() {
    let empty = hear(&[], RATE);
    assert_eq!(empty.events.len(), 1);
    let zeros = hear(&vec![0.0; 2 * RATE as usize], RATE);
    assert!(zeros.events.len() == 1 && zeros.events[0].text.contains("digital"), "{}", lines(&zeros));
    for h in [
        hear(&make(0.05, |t| (TAU * 440.0 * t).sin()), RATE),
        hear(&[0.5], RATE),
        hear(&make(3.0, |t| if (TAU * 90.0 * t).sin() > 0.0 { 1.0 } else { -1.0 }), RATE),
        hear(&make(2.0, |t| if t < 1.0 { f64::NAN } else { f64::INFINITY }), RATE),
        hear(&vec![f32::MAX; 4000], RATE),
        empty,
        zeros,
    ] {
        sound(&h);
    }
}

#[test]
fn a_minute_is_heard_in_seconds() {
    let both = make(60.0, |t| 0.2 * (TAU * 220.0 * t).sin() + 0.1 * noise(t) * (-(t % 0.5) * 30.0).exp());
    let clock = std::time::Instant::now();
    let h = hear(&both, RATE);
    let took = clock.elapsed().as_secs_f64();
    println!("one minute heard in {took:.2} s");
    assert!(took < 20.0);
    assert!(h.events.iter().filter(|e| e.weight >= 0.5).count() <= 50, "{}", lines(&h));
}

#[test]
fn a_played_tune_is_not_a_voice() {
    // Four even notes a second, each with its own soft start, as on a keyboard.
    let h = hear(
        &make(8.0, |t| {
            let hz = [262.0, 330.0, 392.0, 330.0][(t * 4.0) as usize % 4];
            let since = (t * 4.0).fract() / 4.0;
            0.3 * (TAU * hz * t).sin() * (since * 100.0).min(1.0) * (-since * 8.0).exp()
        }),
        RATE,
    );
    sound(&h);
    assert!(of(&h, "voice").is_empty(), "{}", lines(&h));
}

#[test]
fn a_sliding_hum_in_syllables_sounds_like_a_voice() {
    // Buzz with harmonics, pitch always moving, five bursts a second.
    let h = hear(
        &make(8.0, |t| {
            let phase = TAU * (140.0 * t - 25.0 / (TAU * 1.3) * (TAU * 1.3 * t).cos());
            let burst = (std::f64::consts::PI * 5.0 * t).sin().powi(2);
            (1..12).map(|k| (phase * k as f64).sin() / k as f64).sum::<f64>() * 0.2 * burst
        }),
        RATE,
    );
    sound(&h);
    assert!(!of(&h, "voice").is_empty(), "{}", lines(&h));
}

/// The number before " Hz" that follows `before`.
fn hz_after(text: &str, before: &str) -> f64 {
    text.split(before).nth(1).unwrap().split(" Hz").next().unwrap().parse().unwrap()
}

#[test]
fn a_tone_above_2000_hz_is_not_told_an_octave_low() {
    for (f, name) in [(2500.0, "D#7"), (3520.0, "A7"), (5000.0, "D#8")] {
        let h = hear(&make(3.0, |t| 0.4 * (TAU * f * t).sin()), RATE);
        sound(&h);
        let m = of(&h, "melody");
        assert!(m.len() == 1 && m[0].text.contains(name) && (hz_after(&m[0].text, "(") - f).abs() <= 2.0, "{f}: {}", lines(&h));
        // Steady tones are looked for up to 5 kHz only, so the last one has no "tone" line.
        assert!(of(&h, "tone").iter().all(|e| e.text.contains(name)) && (f >= 5000.0 || of(&h, "tone").len() == 1), "{f}: {}", lines(&h));
    }
}

#[test]
fn a_ringing_hit_has_its_main_tone() {
    for (f, name) in [(220.0, "A3"), (440.0, "A4"), (1046.5, "C6"), (3520.0, "A7")] {
        let ring = |t: f64| if t >= 1.0 { 0.7 * (TAU * f * (t - 1.0)).sin() * (-(t - 1.0) * 6.0).exp() } else { 0.0 };
        let h = hear(&make(3.0, ring), RATE);
        let hit = of(&h, "hit");
        assert_eq!(hit.len(), 1, "{f}: {}", lines(&h));
        assert!(hit[0].text.contains(&format!("({name})")) && (hz_after(&hit[0].text, "main tone ") - f).abs() <= 2.0, "{f}: {}", hit[0].line());
    }
}

#[test]
fn a_burst_of_noise_has_no_main_tone() {
    let h = hear(&make(4.0, |t| if (1.7..1.9).contains(&t) { 0.6 * noise(t) } else { 0.0 }), RATE);
    assert!(!of(&h, "hit").is_empty() && of(&h, "hit").iter().all(|e| !e.text.contains("main tone")), "{}", lines(&h));
}

/// Noise with only its low end left has tall places in its spectrum by chance. They are no tone.
#[test]
fn low_rumbling_noise_has_no_main_tone() {
    for cut in [120.0, 300.0, 800.0] {
        rumble(cut);
    }
}

fn rumble(cut: f64) {
    let mut low = [0.0; 4];
    let k = 1.0 - (-TAU * cut / R).exp();
    let sound: Vec<f32> = (0..(24.0 * R) as usize)
        .flat_map(|i| {
            let t = i as f64 / R;
            let mut v = noise(t);
            for l in &mut low {
                *l += k * (v - *l);
                v = *l;
            }
            [(if (t % 1.5) > 0.5 && (t % 1.5) < 0.7 { 4.0 * v } else { 0.0 }) as f32; 2]
        })
        .collect();
    let h = hear(&sound, RATE);
    assert!(of(&h, "hit").len() >= 5, "{}", lines(&h));
    let named: Vec<String> = of(&h, "hit").iter().filter(|e| e.text.contains("main tone")).map(|e| e.line()).collect();
    assert!(named.is_empty(), "{cut}: {named:?}");
}

/// Clicks around the places where the sound that lies behind is let go (every 65 536 moments)
/// and around the borders between two blocks.
fn borders() -> (Vec<f64>, Vec<f32>) {
    let mut at = Vec::new();
    for (k, off) in [(1, 0), (2, -1), (3, 1), (4, -600), (5, 600), (6, 0)] {
        at.push((k as f64 * 65536.0 + off as f64) / R);
    }
    let x = make(20.0, |t| {
        let click = at.iter().map(|a| if (*a..a + 0.02).contains(&t) { 0.7 * noise(t) * (-(t - a) * 200.0).exp() } else { 0.0 }).sum::<f64>();
        click + 0.003 * (TAU * 200.0 * t).sin()
    });
    (at, x)
}

#[test]
fn a_hit_on_or_beside_a_border_is_told_once() {
    let (at, x) = borders();
    for size in [2 * 65536, 4096, 2 * 65536 + 1] {
        let h = hear_fed(&x, RATE, size);
        for a in &at {
            assert_eq!(h.hits.iter().filter(|t| (*t - a).abs() < 0.04).count(), 1, "at {a}, blocks of {size}: {:?}", h.hits);
        }
        assert_eq!(h.hits.len(), at.len(), "{:?}", h.hits);
    }
}

#[test]
fn heard_in_small_blocks_is_the_same_as_heard_whole() {
    let tune = make(40.0, |t| {
        let note = [330.0, 392.0, 440.0, 523.0][(t / 0.5) as usize % 4];
        let beat = (-(t % 0.5) * 30.0).exp();
        match t {
            t if t < 15.0 => 0.25 * (TAU * note * t).sin() + 0.3 * noise(t) * beat,
            t if t < 17.0 => 0.0,
            t if t < 25.0 => 0.3 * noise(t) * (std::f64::consts::PI * (t - 17.0) / 8.0).sin().powi(2),
            t => 0.3 * (TAU * (200.0 + 80.0 * (7.0 * t).sin()) * t).sin() * (13.0 * t).sin().abs(),
        }
    });
    let whole = hear_fed(&tune, RATE, tune.len());
    for size in [1001, 65536, 300_000] {
        let h = hear_fed(&tune, RATE, size);
        assert_eq!(lines(&h), lines(&whole), "blocks of {size}");
        assert!(h.hits == whole.hits && h.beats == whole.beats, "blocks of {size}");
    }
}

#[test]
fn the_sound_picture_of_a_long_film_keeps_only_what_is_asked_for() {
    let x: Vec<f32> = (0..12 * RATE as usize).map(|i| if i > 6 * RATE as usize { (0.5 * (TAU * 1000.0 * i as f64 / R).sin()) as f32 } else { 0.0 }).collect();
    let times: Vec<f64> = (0..120).map(|i| i as f64 * 0.1).collect();
    let (whole, parts) = (print_of(&mut Fed { left: &x, size: x.len() }, 0.0, &times).unwrap(), print_of(&mut Fed { left: &x, size: 777 }, 0.0, &times).unwrap());
    let loud = |p: &Voiceprint, t: f64| (0..100).map(|r| p.at(t, r as f32 / 99.0)).fold(0.0, f32::max);
    for &t in &times {
        assert!((0..100).all(|r| whole.at(t, r as f32 / 99.0) == parts.at(t, r as f32 / 99.0)), "{t}");
    }
    assert!(loud(&parts, 3.0) == 0.0 && loud(&parts, 9.0) > 0.5);
    // Moments far apart: the sound between two of them is not lost.
    let blip: Vec<f32> = (0..3000 * RATE as usize / 10).map(|_| 0.0).collect();
    let mut blip = blip;
    let at = 101 * RATE as usize;
    for (i, v) in blip[at..at + 2000].iter_mut().enumerate() {
        *v = (0.5 * (TAU * 1000.0 * i as f64 / R).sin()) as f32;
    }
    let far = [0.0, 100.0, 200.0, 2000.0];
    let p = print_of(&mut Fed { left: &blip, size: 8192 }, 0.0, &far).unwrap();
    assert!(loud(&p, 100.0) > 0.5 && loud(&p, 0.0) == 0.0 && loud(&p, 200.0) == 0.0);
}
