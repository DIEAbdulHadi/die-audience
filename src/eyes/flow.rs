//! Where did each patch of the picture go since the last one, and how much of that was the camera?

/// Distance between patches, in points.
pub const STEP: usize = 8;
const HALF: i32 = 8;
const REACH: i32 = 8;

/// A picture in greys, with one of half the size for the first rough search.
#[derive(Clone, Default)]
pub struct Grey {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u8>,
    small: Vec<u8>,
}

impl Grey {
    pub fn from_rgb(rgb: &[u8], w: usize, h: usize) -> Self {
        let px: Vec<u8> = rgb.chunks_exact(3).map(|c| ((c[0] as u32 * 54 + c[1] as u32 * 183 + c[2] as u32 * 19) >> 8) as u8).collect();
        let (sw, sh) = (w / 2, h / 2);
        let mut small = Vec::with_capacity(sw * sh);
        for y in 0..sh {
            for x in 0..sw {
                let i = 2 * y * w + 2 * x;
                small.push(((px[i] as u16 + px[i + 1] as u16 + px[i + w] as u16 + px[i + w + 1] as u16 + 2) / 4) as u8);
            }
        }
        Self { w, h, px, small }
    }
}

/// One patch: where it stands, how it moved, and how far that can be believed.
#[derive(Clone, Copy, Debug, Default)]
pub struct Patch {
    pub x: f32,
    pub y: f32,
    pub dx: f32,
    pub dy: f32,
    /// Mean difference that is left at the best place, and without any movement (0 to 255).
    pub left: f32,
    pub stay: f32,
    /// There is a corner in it, so its movement can be told in both directions.
    pub sure: bool,
}

pub struct Flow {
    pub cols: usize,
    pub rows: usize,
    pub patches: Vec<Patch>,
}

/// Mean difference of two square windows, clipped at the edge of the picture.
fn differ(a: &[u8], b: &[u8], w: i32, h: i32, x: i32, y: i32, dx: i32, dy: i32, half: i32, stop: f32) -> f32 {
    let x0 = (x - half).max(0).max(-dx);
    let x1 = (x + half).min(w).min(w - dx);
    let y0 = (y - half).max(0).max(-dy);
    let y1 = (y + half).min(h).min(h - dy);
    // At least half of the window has to be inside, or a corner would match with anything.
    if x1 - x0 < half || y1 - y0 < half {
        return f32::MAX;
    }
    let count = ((x1 - x0) * (y1 - y0)) as f32;
    let limit = (stop * count) as u32;
    let mut sum = 0u32;
    for yy in y0..y1 {
        let p = (yy * w + x0) as usize;
        let q = ((yy + dy) * w + x0 + dx) as usize;
        let n = (x1 - x0) as usize;
        sum += a[p..p + n].iter().zip(&b[q..q + n]).map(|(m, n)| m.abs_diff(*n) as u32).sum::<u32>();
        if sum > limit {
            return f32::MAX;
        }
    }
    sum as f32 / count
}

pub fn between(a: &Grey, b: &Grey) -> Flow {
    let (w, h) = (a.w as i32, a.h as i32);
    let (cols, rows) = (a.w / STEP, a.h / STEP);
    let mut patches = Vec::with_capacity(cols * rows);
    for r in 0..rows {
        for c in 0..cols {
            let (x, y) = ((c * STEP + STEP / 2) as i32, (r * STEP + STEP / 2) as i32);
            let stay = differ(&a.px, &b.px, w, h, x, y, 0, 0, HALF, 255.0);
            let mut p = Patch { x: x as f32, y: y as f32, left: stay, stay, sure: corner(a, x, y), ..Default::default() };
            if stay > 1.2 {
                // Rough on the small picture, exact on the large one. Standing still gets a small head start.
                let mut best = (differ(&a.small, &b.small, w / 2, h / 2, x / 2, y / 2, 0, 0, HALF / 2 + 1, 255.0) * 0.92, 0, 0);
                for dy in -REACH..=REACH {
                    for dx in -REACH..=REACH {
                        let d = differ(&a.small, &b.small, w / 2, h / 2, x / 2, y / 2, dx, dy, HALF / 2 + 1, best.0);
                        if d < best.0 {
                            best = (d, dx, dy);
                        }
                    }
                }
                let mut fine = (stay * 0.97, 0, 0);
                for dy in best.2 * 2 - 2..=best.2 * 2 + 2 {
                    for dx in best.1 * 2 - 2..=best.1 * 2 + 2 {
                        let d = differ(&a.px, &b.px, w, h, x, y, dx, dy, HALF, fine.0);
                        if d < fine.0 {
                            fine = (d, dx, dy);
                        }
                    }
                }
                let at = |dx: i32, dy: i32| differ(&a.px, &b.px, w, h, x, y, dx, dy, HALF, 255.0);
                let here = at(fine.1, fine.2);
                p.left = here;
                p.dx = fine.1 as f32 + between_points(at(fine.1 - 1, fine.2), here, at(fine.1 + 1, fine.2));
                p.dy = fine.2 as f32 + between_points(at(fine.1, fine.2 - 1), here, at(fine.1, fine.2 + 1));
            }
            patches.push(p);
        }
    }
    Flow { cols, rows, patches }
}

/// The true lowest place lies between the points: for sums of differences the sides are two straight lines.
fn between_points(before: f32, here: f32, after: f32) -> f32 {
    if before > 255.0 || after > 255.0 {
        return 0.0;
    }
    let slope = before.max(after) - here;
    if slope <= 0.01 { 0.0 } else { ((before - after) / (2.0 * slope)).clamp(-0.5, 0.5) }
}

/// Is there detail in two directions? A plain wall or a single edge cannot say where it went.
fn corner(g: &Grey, x: i32, y: i32) -> bool {
    let (w, h) = (g.w as i32, g.h as i32);
    let (mut xx, mut yy, mut xy, mut n) = (0f32, 0f32, 0f32, 0f32);
    for j in (y - HALF).max(1)..(y + HALF).min(h - 1) {
        for i in (x - HALF).max(1)..(x + HALF).min(w - 1) {
            let k = (j * w + i) as usize;
            let gx = g.px[k + 1] as f32 - g.px[k - 1] as f32;
            let gy = g.px[k + g.w] as f32 - g.px[k - g.w] as f32;
            xx += gx * gx;
            yy += gy * gy;
            xy += gx * gy;
            n += 1.0;
        }
    }
    let (xx, yy, xy) = (xx / n, yy / n, xy / n);
    (xx + yy) / 2.0 - (((xx - yy) / 2.0).powi(2) + xy * xy).sqrt() > 12.0
}

/// Of the places that are different now: how many still show the same shapes, only in another light? 0 to 1.
pub fn relit(a: &Grey, b: &Grey, f: &Flow) -> f32 {
    let (mut changed, mut same) = (0f32, 0f32);
    for p in f.patches.iter().filter(|p| p.stay > 4.0) {
        let (x, y) = (p.x as usize, p.y as usize);
        let (mut n, mut sa, mut sb, mut aa, mut bb, mut ab) = (0f32, 0f32, 0f32, 0f32, 0f32, 0f32);
        for j in y.saturating_sub(8)..(y + 8).min(a.h) {
            for i in x.saturating_sub(8)..(x + 8).min(a.w) {
                let (u, v) = (a.px[j * a.w + i] as f32, b.px[j * a.w + i] as f32);
                n += 1.0;
                sa += u;
                sb += v;
                aa += u * u;
                bb += v * v;
                ab += u * v;
            }
        }
        let (va, vb) = (aa / n - (sa / n).powi(2), bb / n - (sb / n).powi(2));
        // A plain place shows no shape, so it cannot be asked.
        if va.max(vb) < 9.0 {
            continue;
        }
        changed += 1.0;
        if (ab / n - sa * sb / n / n) / (va * vb).sqrt().max(1.0) > 0.75 {
            same += 1.0;
        }
    }
    if changed < 3.0 { 0.0 } else { same / changed }
}

/// How the whole picture moved: along x and y in points, larger by `zoom` (0.01 is one percent), turned by `roll`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Camera {
    pub dx: f32,
    pub dy: f32,
    pub zoom: f32,
    pub roll: f32,
}

impl Camera {
    pub fn at(&self, x: f32, y: f32, w: usize, h: usize) -> (f32, f32) {
        let (x, y) = (x - w as f32 / 2.0, y - h as f32 / 2.0);
        (self.dx + self.zoom * x - self.roll * y, self.dy + self.roll * x + self.zoom * y)
    }
}

fn median(v: &mut [f32]) -> f32 {
    if v.is_empty() {
        return 0.0;
    }
    let m = v.len() / 2;
    *v.select_nth_unstable_by(m, f32::total_cmp).1
}

/// The one movement most patches agree on. None when they do not, or when only one corner of the picture moves.
pub fn camera(f: &Flow, w: usize, h: usize) -> Option<Camera> {
    let sure: Vec<&Patch> = f.patches.iter().filter(|p| p.sure && p.left < 14.0).collect();
    if sure.len() < 10 || sure.len() * 8 < f.patches.len() {
        return None;
    }
    let mut cam = Camera { dx: median(&mut sure.iter().map(|p| p.dx).collect::<Vec<_>>()), dy: median(&mut sure.iter().map(|p| p.dy).collect::<Vec<_>>()), ..Default::default() };
    for round in 0..12 {
        // The circle of trust shrinks, so that things with a movement of their own fall out.
        let trust = if round < 4 { 1.5 } else { 0.5 };
        let (mut n, mut sx, mut sy, mut sq, mut su, mut sv, mut sz, mut sr) = (0f32, 0f32, 0f32, 0f32, 0f32, 0f32, 0f32, 0f32);
        for p in &sure {
            let (u, v) = cam.at(p.x, p.y, w, h);
            let k = 1.0 / (1.0 + ((p.dx - u).powi(2) + (p.dy - v).powi(2)) / (trust * trust));
            let k = k * k;
            let (x, y) = (p.x - w as f32 / 2.0, p.y - h as f32 / 2.0);
            n += k;
            sx += k * x;
            sy += k * y;
            sq += k * (x * x + y * y);
            su += k * p.dx;
            sv += k * p.dy;
            sz += k * (x * p.dx + y * p.dy);
            sr += k * (x * p.dy - y * p.dx);
        }
        let det = sq - (sx * sx + sy * sy) / n;
        if det < 1.0 {
            return None;
        }
        cam.zoom = (sz - (sx * su + sy * sv) / n) / det;
        cam.roll = (sr - (sx * sv - sy * su) / n) / det;
        cam.dx = (su - cam.zoom * sx + cam.roll * sy) / n;
        cam.dy = (sv - cam.zoom * sy - cam.roll * sx) / n;
    }
    let (mut agree, mut quarter) = (0, [0; 4]);
    for p in &sure {
        let (u, v) = cam.at(p.x, p.y, w, h);
        if (p.dx - u).hypot(p.dy - v) < 0.6 + 0.08 * u.hypot(v) {
            agree += 1;
            quarter[(p.x > w as f32 / 2.0) as usize + 2 * (p.y > h as f32 / 2.0) as usize] += 1;
        }
    }
    (agree * 2 > sure.len() && quarter.iter().filter(|q| **q * 12 > agree).count() >= 3).then_some(cam)
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A picture with soft detail everywhere, looked at through a camera.
    pub fn world(w: usize, h: usize, cam: Camera) -> Vec<u8> {
        let mut rgb = Vec::with_capacity(w * h * 3);
        for y in 0..h {
            for x in 0..w {
                let (cx, cy) = (x as f32 - w as f32 / 2.0 - cam.dx, y as f32 - h as f32 / 2.0 - cam.dy);
                let k = 1.0 / ((1.0 + cam.zoom).powi(2) + cam.roll.powi(2));
                let (u, v) = (k * ((1.0 + cam.zoom) * cx + cam.roll * cy), k * ((1.0 + cam.zoom) * cy - cam.roll * cx));
                let s = (u * 0.31).sin() * (v * 0.27).cos() + (u * 0.11 + v * 0.17).sin() + 0.6 * (u * 0.07 - v * 0.23).cos();
                let g = (128.0 + 40.0 * s) as u8;
                rgb.extend([g, g, g]);
            }
        }
        rgb
    }

    fn seen(cam: Camera) -> Camera {
        let (a, b) = (world(96, 160, Camera::default()), world(96, 160, cam));
        camera(&between(&Grey::from_rgb(&a, 96, 160), &Grey::from_rgb(&b, 96, 160)), 96, 160).expect("a camera")
    }

    #[test]
    fn finds_the_camera_again() {
        for cam in [
            Camera::default(),
            Camera { dx: 3.4, dy: -1.7, ..Default::default() },
            Camera { dx: -13.0, dy: 9.0, ..Default::default() },
            Camera { zoom: 0.03, ..Default::default() },
            Camera { dx: 1.0, dy: 2.0, zoom: -0.02, roll: 0.025 },
        ] {
            let got = seen(cam);
            assert!((got.dx - cam.dx).abs() < 0.25 && (got.dy - cam.dy).abs() < 0.25 && (got.zoom - cam.zoom).abs() < 0.004 && (got.roll - cam.roll).abs() < 0.004, "{cam:?} was seen as {got:?}");
        }
    }

    #[test]
    fn a_plain_wall_says_nothing() {
        let g = Grey::from_rgb(&vec![90; 96 * 160 * 3], 96, 160);
        assert_eq!(camera(&between(&g, &g), 96, 160), None);
    }
}
