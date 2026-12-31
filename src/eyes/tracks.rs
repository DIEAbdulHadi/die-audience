//! Follows the things that move from frame to frame and says how they went.

use super::watch::{Blob, HOP, Moment};

/// One thing on its way. Places are in points of the small picture.
#[derive(Clone, Debug)]
pub struct Track {
    pub first: usize,
    /// One place for each frame, starting at `first`.
    pub path: Vec<(f32, f32)>,
    pub area: f32,
    pub rgb: [f32; 3],
}

impl Track {
    pub fn last(&self) -> usize {
        self.first + self.path.len() - 1
    }
    pub fn length(&self) -> f32 {
        self.path.windows(2).map(|p| (p[1].0 - p[0].0).hypot(p[1].1 - p[0].1)).sum()
    }
    pub fn net(&self) -> (f32, f32) {
        let (a, b) = (self.path[0], self.path[self.path.len() - 1]);
        (b.0 - a.0, b.1 - a.1)
    }
}

struct Open {
    t: Track,
    last: Blob,
    missed: usize,
}

/// `breaks`: frames where a new picture begins; nothing lives across them.
pub fn follow(m: &[Moment], breaks: &[usize], long: f32) -> Vec<Track> {
    let mut open: Vec<Open> = Vec::new();
    let mut done: Vec<Track> = Vec::new();
    for (i, now) in m.iter().enumerate() {
        if breaks.contains(&i) {
            done.extend(open.drain(..).map(|o| o.t));
            continue;
        }
        let mut free: Vec<&Blob> = now.blobs.iter().filter(|b| !b.fresh && b.area < 0.6).collect();
        // Large things choose first.
        open.sort_by(|a, b| b.last.area.total_cmp(&a.last.area));
        for o in &mut open {
            let near = |b: &Blob| {
                let k = (o.missed + 1) as f32;
                let away = (b.x - o.last.x - o.last.dx * k).hypot(b.y - o.last.y - o.last.dy * k);
                let turn = (b.dx - o.last.dx).hypot(b.dy - o.last.dy);
                let tint = (0..3).map(|c| (b.rgb[c] - o.last.rgb[c]).abs()).sum::<f32>() / 3.0;
                let size = (b.area / o.last.area).max(o.last.area / b.area);
                let room = 8.0 + 60.0 * o.last.area.sqrt();
                (away < room && turn < 2.5 + 0.7 * o.last.dx.hypot(o.last.dy) && tint < 60.0 && size < 5.0).then_some(away / room + turn / 6.0 + tint / 60.0 + size / 5.0)
            };
            let best = free.iter().enumerate().filter_map(|(k, b)| Some((k, near(b)?))).min_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((k, _)) = best {
                let b = free.swap_remove(k);
                // The movement is known better than the edge of the thing, so the path adds up movements.
                for k in 1..=o.missed + 1 {
                    let p = o.t.path[o.t.path.len() - 1];
                    // Through a gap the movement changes evenly from the last one seen to this one.
                    let s = k as f32 / (o.missed + 1) as f32;
                    o.t.path.push((p.0 + o.last.dx * (1.0 - s) + b.dx * s, p.1 + o.last.dy * (1.0 - s) + b.dy * s));
                }
                let n = o.t.path.len() as f32;
                o.t.area += (b.area - o.t.area) / n;
                (0..3).for_each(|c| o.t.rgb[c] += (b.rgb[c] - o.t.rgb[c]) / n);
                o.last = *b;
                o.missed = 0;
            } else {
                o.missed += 1;
            }
        }
        let (old, still): (Vec<Open>, Vec<Open>) = open.into_iter().partition(|o| {
            // At a turning point a thing is nearly still for a moment, so the eye stays with it longer.
            o.missed > if o.last.dx.hypot(o.last.dy) < 1.2 { 8 } else { 3 }
        });
        done.extend(old.into_iter().map(|o| o.t));
        open = still;
        for b in free {
            open.push(Open { t: Track { first: i.saturating_sub(1), path: vec![(b.x - b.dx, b.y - b.dy), (b.x, b.y)], area: b.area, rgb: b.rgb }, last: *b, missed: 0 });
        }
    }
    done.extend(open.into_iter().map(|o| o.t));
    done.retain(|t| t.path.len() >= 5 && t.length() > 0.05 * long);
    done.sort_by_key(|t| t.first);
    done
}

/// How it starts, how it lands, and whether it goes too far first.
pub fn manner(t: &Track) -> String {
    let v: Vec<f32> = t.path.windows(2).map(|p| (p[1].0 - p[0].0).hypot(p[1].1 - p[0].1)).collect();
    let soft: Vec<f32> = (0..v.len()).map(|i| {
        let w = &v[i.saturating_sub(1)..(i + 2).min(v.len())];
        w.iter().sum::<f32>() / w.len() as f32
    }).collect();
    let top = soft.iter().cloned().fold(0.01, f32::max);
    let net = t.net();
    let far = net.0.hypot(net.1);
    if t.length() > 2.6 * far.max(0.5) {
        // Which way it goes most, then how often it turns round on that line.
        let wide = t.path.windows(2).map(|p| (p[1].0 - p[0].0).abs()).sum::<f32>() > t.path.windows(2).map(|p| (p[1].1 - p[0].1).abs()).sum::<f32>();
        let line: Vec<f32> = t.path.iter().map(|p| if wide { p.0 } else { p.1 }).collect();
        let (mut turns, mut peak, mut up) = (0, line[0], true);
        let band = 0.12 * t.length() / 4.0 + 0.8;
        for x in &line {
            if up && *x > peak || !up && *x < peak {
                peak = *x;
            } else if (*x - peak).abs() > band {
                turns += 1;
                up = !up;
                peak = *x;
            }
        }
        return if turns >= 2 { format!("to and fro, turning {turns} times") } else { "there and back".into() };
    }
    let ends = |v: f32| v < 0.4 * top;
    let mut how = match (ends(soft[0]), ends(soft[soft.len() - 1])) {
        (true, true) => "starts softly, lands softly",
        (true, false) => "starts softly, stops hard or leaves at speed",
        (false, true) => "starts at once, slows into place",
        _ if soft.iter().cloned().fold(f32::MAX, f32::min) > 0.6 * top => "at an even speed",
        _ => "starts and stops hard",
    }
    .to_string();
    if far > 3.0 {
        let along = |p: (f32, f32)| ((p.0 - t.path[0].0) * net.0 + (p.1 - t.path[0].1) * net.1) / (far * far);
        let most = t.path.iter().map(|p| along(*p)).fold(0.0, f32::max);
        if most > 1.03 && (most - 1.0) * far > 0.8 {
            how += &format!(", goes {:.0}% too far and comes back", (most - 1.0) * 100.0);
        }
    }
    how
}

/// A stretch in which the whole picture moved in one way.
#[derive(Clone, Copy, Debug)]
pub struct Shift {
    pub from: usize,
    pub to: usize,
    pub dx: f32,
    pub dy: f32,
    pub zoom: f32,
    pub roll: f32,
}

pub fn camera(m: &[Moment], breaks: &[usize], long: f32) -> Vec<Shift> {
    let mut out: Vec<(i32, Shift)> = Vec::new();
    for i in (HOP..m.len()).step_by(HOP) {
        if breaks.iter().any(|b| *b > i - HOP && *b <= i) {
            continue;
        }
        let Some(c) = m[i].camera else { continue };
        // What a point near the edge feels of each kind of movement, so that they can be compared.
        let feels = [c.dx, c.dy, c.zoom * long * 0.4, c.roll * long * 0.4];
        let (kind, most) = feels.iter().enumerate().max_by(|a, b| a.1.abs().total_cmp(&b.1.abs())).unwrap();
        if most.abs() < 0.35 {
            continue;
        }
        let label = if *most > 0.0 { kind as i32 + 1 } else { -(kind as i32) - 1 };
        match out.last_mut() {
            Some((l, s)) if *l == label && s.to + HOP >= i - HOP && !breaks.iter().any(|b| *b > s.to && *b <= i) => {
                s.to = i;
                s.dx += c.dx;
                s.dy += c.dy;
                s.zoom *= 1.0 + c.zoom;
                s.roll += c.roll;
            }
            _ => out.push((label, Shift { from: i - HOP, to: i, dx: c.dx, dy: c.dy, zoom: 1.0 + c.zoom, roll: c.roll })),
        }
    }
    out.into_iter().map(|(_, s)| s).filter(|s| s.dx.hypot(s.dy) > 0.03 * long || (s.zoom.ln()).abs() > 0.03 || s.roll.abs() > 0.035).collect()
}

/// Something that is new on the spot, in frames and in points.
#[derive(Clone, Debug)]
pub struct Arrival {
    pub from: usize,
    pub to: usize,
    pub a: (f32, f32),
    pub b: (f32, f32),
    /// The largest share of the picture that was new in one frame.
    pub area: f32,
}

pub fn arrivals(m: &[Moment], quiet: &dyn Fn(usize) -> bool) -> Vec<Arrival> {
    let mut out: Vec<Arrival> = Vec::new();
    for (i, now) in m.iter().enumerate() {
        if quiet(i) {
            continue;
        }
        for b in now.blobs.iter().filter(|b| b.fresh && b.area > 0.008) {
            let same = out.iter_mut().rev().take(12).find(|o| i - o.to <= 4 && b.from.0 <= o.b.0 + 4.0 && b.to.0 >= o.a.0 - 4.0 && b.from.1 <= o.b.1 + 4.0 && b.to.1 >= o.a.1 - 4.0);
            if let Some(o) = same {
                o.to = i;
                o.area = o.area.max(b.area);
                o.a = (o.a.0.min(b.from.0), o.a.1.min(b.from.1));
                o.b = (o.b.0.max(b.to.0), o.b.1.max(b.to.1));
            } else {
                out.push(Arrival { from: i, to: i, a: b.from, b: b.to, area: b.area });
            }
        }
    }
    out
}

/// Below this the strongest point is only what packing the film did to it.
const SPECK: u8 = 14;

/// Something as small as a mouse pointer moves while all else is still: from, to, first place, last place.
pub fn specks(m: &[Moment], fps: f64) -> Vec<(usize, usize, (f32, f32), (f32, f32))> {
    let mut out: Vec<(usize, usize, (f32, f32), (f32, f32))> = Vec::new();
    for (i, now) in m.iter().enumerate().filter(|(_, m)| m.speck.0 >= SPECK && m.change < 0.02) {
        let here = (now.speck.1, now.speck.2);
        match out.last_mut() {
            Some(s) if (i - s.1) as f64 / fps < 0.4 => (s.1, s.3) = (i, here),
            _ => out.push((i, i, here, here)),
        }
    }
    out
}

/// From, to: nothing at all happens.
pub fn holds(m: &[Moment], fps: f64) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut from = None;
    for i in 1..=m.len() {
        let quiet = i < m.len() && m[i].change < 0.02 && m[i].speck.0 < SPECK;
        match (quiet, from) {
            (true, None) => from = Some(i),
            (false, Some(f)) => {
                if (i - f) as f64 / fps >= 0.45 {
                    out.push((f, i - 1));
                }
                from = None;
            }
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::super::watch::Eye;
    use super::*;

    const W: usize = 96;
    const H: usize = 160;

    /// A checked card on a soft background, its middle at `at(frame)`.
    fn film(n: usize, at: impl Fn(f32) -> (f32, f32)) -> Vec<Moment> {
        let mut e = Eye::new(W, H);
        for i in 0..n {
            let (cx, cy) = at(i as f32);
            let mut rgb = Vec::new();
            for y in 0..H {
                for x in 0..W {
                    let (u, v) = (x as f32 - cx, y as f32 - cy);
                    if u.abs() < 14.0 && v.abs() < 14.0 {
                        let s = ((u * 0.5).sin() * (v * 0.45).cos() * 60.0) as i32;
                        rgb.extend([(180 + s) as u8, (70 + s / 2) as u8, (150 + s) as u8]);
                    } else {
                        let s = ((x as f32 * 0.33).sin() * (y as f32 * 0.29).sin() * 25.0) as i32;
                        rgb.extend([(40 + s) as u8; 3]);
                    }
                }
            }
            e.see(&rgb);
        }
        e.moments
    }
    fn ease(k: f32) -> f32 {
        let k = k.clamp(0.0, 1.0);
        k * k * (3.0 - 2.0 * k)
    }
    fn main_track(m: &[Moment]) -> Track {
        follow(m, &[], 160.0).into_iter().max_by(|a, b| a.length().total_cmp(&b.length())).expect("a track")
    }

    #[test]
    fn a_card_that_slides_softly() {
        let t = main_track(&film(50, |i| (24.0 + 48.0 * ease((i - 10.0) / 24.0), 60.0)));
        let net = t.net();
        assert!((net.0 - 48.0).abs() < 5.0 && net.1.abs() < 2.0, "{net:?}");
        assert!(t.first.abs_diff(10) <= 3 && t.last().abs_diff(34) <= 4, "{} {}", t.first, t.last());
        assert_eq!(manner(&t), "starts softly, lands softly");
    }

    #[test]
    fn a_card_that_goes_too_far() {
        // Out to 60 in 12 frames, then back to 50.
        let t = main_track(&film(50, |i| (48.0, 40.0 + if i < 24.0 { 60.0 * ease((i - 6.0) / 18.0) } else { 60.0 - 10.0 * ease((i - 24.0) / 12.0) })));
        assert!(manner(&t).contains("too far"), "{} net {:?}", manner(&t), t.net());
    }

    #[test]
    fn a_mouse_pointer_is_not_nothing() {
        let mut e = Eye::new(W, H);
        for i in 0..40usize {
            let mut rgb = vec![30u8; W * H * 3];
            let at = if i < 15 { 20 } else { (20 + (i - 15) * 3).min(60) };
            rgb[(50 * W + at) * 3..][..3].fill(110);
            e.see(&rgb);
        }
        let s = specks(&e.moments, 30.0);
        assert!(s.len() == 1 && s[0].0 == 16 && s[0].1 == 29, "{s:?}");
        assert_eq!(holds(&e.moments, 30.0), [(1, 15)]);
    }

    #[test]
    fn a_picture_that_stands_still() {
        let m = film(40, |_| (48.0, 80.0));
        assert!(follow(&m, &[], 160.0).is_empty() && camera(&m, &[], 160.0).is_empty());
        assert_eq!(holds(&m, 30.0), [(1, 39)]);
    }
}
