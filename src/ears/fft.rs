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
