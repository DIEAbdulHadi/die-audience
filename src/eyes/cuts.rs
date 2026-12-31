//! Where one picture ends and another begins: hard cuts, flashes, dissolves, fades, and changes of light.

use super::watch::{Moment, Print};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Change {
    Cut,
    Flash,
    /// The new picture comes in within a few frames: a wipe, a slide, a very fast blend.
    Sweep,
    Dissolve,
    FadeIn,
    FadeOut,
    Light,
}

/// The first and last frame of the change, in frame numbers. A cut is the first frame of the new picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Turn {
    pub from: usize,
    pub to: usize,
    pub what: Change,
}

/// Mean difference in colour, 0 to 255.
pub fn apart(a: &Print, b: &Print) -> f32 {
    a.iter().zip(b).map(|(p, q)| (0..3).map(|c| p[c].abs_diff(q[c]) as f32).sum::<f32>() / 3.0).sum::<f32>() / a.len() as f32
}

/// Nothing in it: black, white or one plain colour.
fn plain(p: &Print) -> bool {
    let n = p.len() as f32;
    (0..3).all(|c| {
        let mean = p.iter().map(|q| q[c] as f32).sum::<f32>() / n;
        p.iter().map(|q| (q[c] as f32 - mean).abs()).sum::<f32>() / n < 4.0
    })
}

pub fn find(m: &[Moment]) -> Vec<Turn> {
    let mut turns = hard(m);
    for t in soft(m) {
        if !turns.iter().any(|c| c.to + 1 >= t.from && c.from <= t.to + 1) {
            turns.push(t);
        }
    }
    turns.sort_by_key(|t| t.from);
    turns
}

fn hard(m: &[Moment]) -> Vec<Turn> {
    let step = |i: usize| if i == 0 || i >= m.len() { 0.0 } else { apart(&m[i - 1].print, &m[i].print) };
    let jump = |i: usize| m[i].unexplained + 40.0 * m[i].colour;
    let mut cuts: Vec<usize> = Vec::new();
    for i in 1..m.len() {
        let j = jump(i);
        if j < 9.0 || m[i].unexplained < 4.0 || m[i].still > 0.6 {
            continue;
        }
        // A cut happens between two frames. Fast movement and dissolves have neighbours that are just as wild.
        let near = (i.saturating_sub(3).max(1)..(i + 4).min(m.len())).filter(|k| *k != i).map(jump);
        let mut near: Vec<f32> = near.collect();
        near.sort_by(f32::total_cmp);
        let wild = near.get(near.len().saturating_sub(2)).copied().unwrap_or(0.0);
        if j > 2.2 * wild + 3.0 {
            cuts.push(i);
        }
    }
    // Light that is switched on is not a new picture.
    let mut turns = Vec::new();
    for i in 1..m.len() {
        let near = (i.saturating_sub(3).max(1)..i).map(step).fold(0.0, f32::max);
        if !cuts.contains(&i) && m[i].relit > 0.5 && (m[i].light - m[i - 1].light).abs() > 10.0 && step(i) > 10.0 + 3.0 * near {
            turns.push(Turn { from: i, to: i, what: Change::Light });
        }
    }
    // The same picture again after a few frames: that was a flash, not two cuts.
    let mut k = 0;
    while k < cuts.len() {
        let i = cuts[k];
        match cuts.get(k + 1) {
            Some(&back) if back - i <= 5 && apart(&m[i - 1].print, &m[back].print) < 0.25 * apart(&m[i - 1].print, &m[i].print) => {
                turns.push(Turn { from: i, to: back - 1, what: Change::Flash });
                k += 2;
            }
            _ => {
                let (mut from, mut to) = (i, i);
                while from > 1 && i - from < 8 && step(from - 1) > 0.3 * step(i) {
                    from -= 1;
                }
                while to - i < 8 && step(to + 1) > 0.3 * step(i) {
                    to += 1;
                }
                let way: f32 = (from..=to).map(step).sum();
                let what = if m[i].relit > 0.6 {
                    Change::Light
                } else if to > from && step(i) < 0.6 * way {
                    Change::Sweep
                } else {
                    (from, to) = (i, i);
                    Change::Cut
                };
                turns.push(Turn { from, to, what });
                k += 1;
            }
        }
    }
    turns.sort_by_key(|t| t.from);
    // Two new pictures within a blink are one change that takes a few frames, like a circle that opens.
    let mut joined: Vec<Turn> = Vec::new();
    for t in turns {
        match joined.last_mut() {
            Some(l) if t.what != Change::Light && matches!(l.what, Change::Cut | Change::Sweep) && t.from <= l.to + 4 => (l.to, l.what) = (t.to.max(l.to), Change::Sweep),
            _ => joined.push(t),
        }
    }
    joined
}

/// In a dissolve every place walks in a straight line from the old colour to the new one, all at the same pace.
/// Movement does not do that.
fn soft(m: &[Moment]) -> Vec<Turn> {
    let mut found: Vec<(f32, Turn)> = Vec::new();
    for length in [6usize, 10, 16, 24, 36, 50] {
        for a in (0..m.len().saturating_sub(length)).step_by(2) {
            let b = a + length;
            let whole = apart(&m[a].print, &m[b].print);
            if whole < 14.0 {
                continue;
            }
            let (p, q) = (&m[a].print, &m[b].print);
            let touched = p.iter().zip(q).filter(|(x, y)| (0..3).any(|c| x[c].abs_diff(y[c]) > 8)).count();
            if touched * 10 < p.len() * 6 {
                continue;
            }
            let mut off = 0.0;
            let mut last = -0.05f32;
            let mut onward = true;
            for part in 1..8 {
                let mid = &m[a + length * part / 8].print;
                // How far along is this frame on the way from a to b, and how far from the straight line?
                let (mut along, mut size) = (0f32, 0f32);
                for i in 0..p.len() {
                    for c in 0..3 {
                        let way = q[i][c] as f32 - p[i][c] as f32;
                        along += way * (mid[i][c] as f32 - p[i][c] as f32);
                        size += way * way;
                    }
                }
                let s = along / size;
                onward &= s > last - 0.03 && s < 1.05;
                last = s;
                let mut d = 0.0;
                for i in 0..p.len() {
                    for c in 0..3 {
                        d += (mid[i][c] as f32 - (p[i][c] as f32 + s * (q[i][c] as f32 - p[i][c] as f32))).abs();
                    }
                }
                off += d / (p.len() * 3) as f32 / 7.0;
            }
            // Both ends have to be in motion, otherwise the window is longer than the change.
            let first = apart(&m[a].print, &m[a + length / 6 + 1].print);
            let end = apart(&m[b - length / 6 - 1].print, &m[b].print);
            if !onward || off > 0.085 * whole || first < 0.04 * whole || end < 0.04 * whole {
                continue;
            }
            let what = if plain(p) && !plain(q) {
                Change::FadeIn
            } else if plain(q) && !plain(p) {
                Change::FadeOut
            } else if same_shapes(p, q) {
                Change::Light
            } else {
                Change::Dissolve
            };
            found.push((whole * (1.0 - off / whole), Turn { from: a, to: b, what }));
        }
    }
    // The strongest first; whatever overlaps it is the same change seen through another window.
    found.sort_by(|x, y| y.0.total_cmp(&x.0));
    let mut out: Vec<Turn> = Vec::new();
    for (_, t) in found {
        if !out.iter().any(|o| t.from <= o.to && o.from <= t.to) {
            out.push(t);
        }
    }
    out
}

/// The same picture, only lighter, darker or in another tint.
fn same_shapes(p: &Print, q: &Print) -> bool {
    let grey = |x: &[u8; 4]| x[0] as f32 + x[1] as f32 + x[2] as f32;
    let n = p.len() as f32;
    let (mp, mq) = (p.iter().map(grey).sum::<f32>() / n, q.iter().map(grey).sum::<f32>() / n);
    let (mut pq, mut pp, mut qq) = (0f32, 0f32, 0f32);
    for (a, b) in p.iter().zip(q) {
        let (a, b) = (grey(a) - mp, grey(b) - mq);
        pq += a * b;
        pp += a * a;
        qq += b * b;
    }
    pq / (pp * qq).sqrt().max(1.0) > 0.93
}

#[cfg(test)]
mod tests {
    use super::super::flow::{Camera, tests::world};
    use super::super::watch::Eye;
    use super::*;

    const W: usize = 96;
    const H: usize = 160;

    fn other() -> Vec<u8> {
        (0..W * H).flat_map(|i| if (i % W / 12 + i / W / 20) % 2 == 0 { [200, 60, 90] } else { [20, 30, 120] }).collect()
    }
    fn blend(a: &[u8], b: &[u8], k: f32) -> Vec<u8> {
        a.iter().zip(b).map(|(a, b)| (*a as f32 * (1.0 - k) + *b as f32 * k) as u8).collect()
    }
    fn turns(film: impl Fn(usize) -> Vec<u8>, n: usize) -> Vec<Turn> {
        let mut e = Eye::new(W, H);
        (0..n).for_each(|i| e.see(&film(i)));
        find(&e.moments)
    }
    fn moving(i: usize) -> Vec<u8> {
        world(W, H, Camera { dx: i as f32 * 1.3, ..Default::default() })
    }

    #[test]
    fn a_cut_is_one_frame() {
        assert_eq!(turns(|i| if i < 20 { moving(i) } else { other() }, 40), [Turn { from: 20, to: 20, what: Change::Cut }]);
    }

    #[test]
    fn a_flash_is_not_two_cuts() {
        assert_eq!(turns(|i| if (20..22).contains(&i) { vec![255; W * H * 3] } else { moving(i) }, 40), [Turn { from: 20, to: 21, what: Change::Flash }]);
    }

    #[test]
    fn a_dissolve_is_found_where_it_is() {
        let t = turns(|i| blend(&world(W, H, Camera::default()), &other(), ((i as f32 - 20.0) / 16.0).clamp(0.0, 1.0)), 60);
        assert!(t.len() == 1 && t[0].what == Change::Dissolve && t[0].from.abs_diff(20) <= 4 && t[0].to.abs_diff(36) <= 4, "{t:?}");
    }

    #[test]
    fn a_fade_to_black() {
        let t = turns(|i| blend(&moving(0), &vec![0; W * H * 3], ((i as f32 - 10.0) / 20.0).clamp(0.0, 1.0)), 50);
        assert!(t.len() == 1 && t[0].what == Change::FadeOut, "{t:?}");
    }

    #[test]
    fn a_lamp_is_no_cut_but_a_new_page_in_the_same_frame_is() {
        let lamp = turns(|i| if i < 20 { moving(0) } else { moving(0).iter().map(|v| (*v as f32 * 0.55) as u8).collect() }, 40);
        assert_eq!(lamp, [Turn { from: 20, to: 20, what: Change::Light }]);
        // The same bright card on the same ground, only what is written on it is new.
        let page = |second: bool| {
            let mut p = vec![15u8; W * H * 3];
            for y in 30..130 {
                for x in 15..80 {
                    let ink = if second { (x / 5 + y / 9) % 2 == 0 } else { (x / 11 + y / 4) % 2 == 0 };
                    p[(y * W + x) * 3..][..3].fill(if ink { 120 } else { 235 });
                }
            }
            p
        };
        assert_eq!(turns(|i| page(i >= 20), 40), [Turn { from: 20, to: 20, what: Change::Cut }]);
    }

    #[test]
    fn a_circle_that_opens_is_one_change() {
        let t = turns(|i| {
            let (a, b, r) = (moving(0), other(), (i as f32 - 19.0).max(0.0) * 32.0);
            (0..W * H * 3).map(|k| if ((k / 3 % W) as f32 - 48.0).hypot((k / 3 / W) as f32 - 80.0) < r { b[k] } else { a[k] }).collect()
        }, 40);
        assert!(t.len() == 1 && t[0].what == Change::Sweep, "{t:?}");
    }

    #[test]
    fn a_moving_camera_is_no_cut() {
        assert_eq!(turns(|i| world(W, H, Camera { dx: (i as f32 * 0.3).sin() * 30.0, zoom: i as f32 * 0.01, ..Default::default() }), 60), []);
    }
}
