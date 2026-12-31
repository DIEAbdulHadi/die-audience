//! A radix-2 FFT, written here so that nothing has to be borrowed.

use std::f64::consts::PI;

pub struct Fft {
    n: usize,
    cos: Vec<f32>,
    sin: Vec<f32>,
}

impl Fft {
    /// `n` must be a power of two.
    pub fn new(n: usize) -> Self {
        assert!(n.is_power_of_two() && n >= 2);
        let turn = |i: usize| -2.0 * PI * i as f64 / n as f64;
        Self { n, cos: (0..n / 2).map(|i| turn(i).cos() as f32).collect(), sin: (0..n / 2).map(|i| turn(i).sin() as f32).collect() }
    }

    pub fn forward(&self, re: &mut [f32], im: &mut [f32]) {
        let n = self.n;
        let mut j = 0;
        for i in 1..n {
            let mut bit = n >> 1;
            while j & bit != 0 {
                j ^= bit;
                bit >>= 1;
            }
            j |= bit;
            if i < j {
                re.swap(i, j);
                im.swap(i, j);
            }
        }
        let mut len = 2;
        while len <= n {
            let step = n / len;
            for at in (0..n).step_by(len) {
                for k in 0..len / 2 {
                    let (wr, wi) = (self.cos[k * step], self.sin[k * step]);
                    let (a, b) = (at + k, at + k + len / 2);
                    let (tr, ti) = (re[b] * wr - im[b] * wi, re[b] * wi + im[b] * wr);
                    re[b] = re[a] - tr;
                    im[b] = im[a] - ti;
                    re[a] += tr;
                    im[a] += ti;
                }
            }
            len <<= 1;
        }
    }

    /// The inverse, by turning the signs around the forward one.
    pub fn inverse(&self, re: &mut [f32], im: &mut [f32]) {
        im.iter_mut().for_each(|v| *v = -*v);
        self.forward(re, im);
        let k = 1.0 / self.n as f32;
        re.iter_mut().for_each(|v| *v *= k);
        im.iter_mut().for_each(|v| *v *= -k);
    }
}

/// Magnitudes of the sound around moment `centre`, scaled so a full sine reads about 1.
/// Outside the sound there is zero, so a film that starts with a bang still has a "before".
pub struct Spectrum {
    fft: Fft,
    window: Vec<f32>,
    scale: f32,
}

impl Spectrum {
    pub fn new(n: usize) -> Self {
        let window: Vec<f32> = (0..n).map(|i| (0.5 - 0.5 * (2.0 * PI * i as f64 / n as f64).cos()) as f32).collect();
        let scale = 2.0 / window.iter().sum::<f32>();
        Self { fft: Fft::new(n), window, scale }
    }

    pub fn at(&self, sound: &[f32], centre: usize) -> Vec<f32> {
        let n = self.window.len();
        let mut re: Vec<f32> = (0..n).map(|i| (centre + i).checked_sub(n / 2).and_then(|j| sound.get(j)).copied().unwrap_or(0.0) * self.window[i]).collect();
        let mut im = vec![0.0; n];
        self.fft.forward(&mut re, &mut im);
        (0..n / 2).map(|k| re[k].hypot(im[k]) * self.scale).collect()
    }
}

/// The strongest tone in an answer of `Spectrum::at`: its place in Hz, and the share (0 to 1) of all
/// the energy over 50 Hz that lies in it. None when that share is under `least`, so noise names no tone.
pub fn main_tone(m: &[f32], rate: f64, least: f64) -> Option<(f64, f64)> {
    let hz = rate / (2 * m.len()) as f64;
    let low = (50.0 / hz).ceil().max(1.0) as usize;
    let power = |k: usize| (m[k] as f64).powi(2);
    let top = (low..m.len().saturating_sub(1)).max_by(|a, b| m[*a].total_cmp(&m[*b]))?;
    let total: f64 = (low..m.len()).map(power).sum();
    // A Hann window spreads one pure tone over a few places, so its neighbours count with it.
    let share = (top.saturating_sub(3).max(low)..(top + 4).min(m.len())).map(power).sum::<f64>() / total.max(1e-30);
    if total < 1e-9 || share < least {
        return None;
    }
    // A parabola through the logarithms finds the place between two points of the spectrum.
    let l = |k: usize| (m[k] as f64).max(1e-12).ln();
    let (a, b, c) = (l(top - 1), l(top), l(top + 1));
    let bend = a - 2.0 * b + c;
    let off = if bend < -1e-12 { (0.5 * (a - c) / bend).clamp(-0.5, 0.5) } else { 0.0 };
    Some(((top as f64 + off) * hz, share))
}
