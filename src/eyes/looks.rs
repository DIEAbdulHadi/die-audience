//! An eye does not take a picture every second. It looks often while things happen and seldom while nothing does.

use super::Seen;
use super::cuts::Change;
use super::watch::FIELD;
use crate::draw::{Canvas, Rgb};
use crate::media::{Frames, Info, Result};
use crate::timeline::stamp;
use std::path::{Path, PathBuf};

const COLUMN: usize = 300;
const PAPER: Rgb = [16, 14, 20];
const INK: Rgb = [240, 236, 245];

/// The frames worth a look, at most about `budget` of them, and at least one for every shot.
pub fn choose(s: &Seen, budget: usize) -> Vec<usize> {
    let m = &s.film.moments;
    let mut shots = vec![0];
    shots.extend(s.turns.iter().filter(|t| t.what != Change::Light && t.to + 1 < m.len()).map(|t| if t.what == Change::Cut { t.to } else { t.to + 1 }));
    shots.push(m.len());
    shots.dedup();
    let rest = 0.12 / s.film.fps as f32;
    // The jump at a cut is not something that happens inside the shot.
    let busy = |i: usize, start: usize| rest + if i == start { 0.0 } else { m[i].change };
    let total: f32 = shots.windows(2).map(|p| (p[0]..p[1]).map(|i| busy(i, p[0])).sum::<f32>()).sum();
    let each = total / budget.max(1) as f32;
    let mut out = Vec::new();
    for p in shots.windows(2) {
        let sum: f32 = (p[0]..p[1]).map(|i| busy(i, p[0])).sum();
        let n = ((sum / each).round() as usize).clamp(1, (p[1] - p[0]).div_ceil(2));
        let (mut from, mut gone) = (p[0], 0f32);
        for k in 1..=n {
            let mut to = from;
            while to < p[1] && (gone < sum * k as f32 / n as f32 - 1e-6 || to == from) {
                gone += busy(to, p[0]);
                to += 1;
            }
            // The clearest and calmest frame in the second half of the stretch.
            let half = from + (to - from) / 2;
            if let Some(best) = (half..to).max_by(|a, b| {
                let clear = |i: usize| m[i].sharp / (0.2 + m[i].change);
                clear(*a).total_cmp(&clear(*b))
            }) {
                out.push(best);
            }
            from = to;
        }
    }
    out.dedup();
    out
}

/// Where the eye would rest in this frame: on what moves, otherwise on the finest detail. From 0 to 1.
fn focus(s: &Seen, i: usize) -> (f32, f32) {
    let m = &s.film.moments;
    let (mut x, mut y, mut n) = (0f32, 0f32, 0f32);
    for k in i.saturating_sub(4)..(i + 5).min(m.len()) {
        for b in m[k].blobs.iter().filter(|b| b.area < 0.3) {
            let weight = b.area.sqrt() * (1.0 + b.dx.hypot(b.dy)).min(6.0);
            x += weight * b.x / s.film.w as f32;
            y += weight * b.y / s.film.h as f32;
            n += weight;
        }
    }
    if n > 0.6 {
        return (x / n, y / n);
    }
    let p = &m[i].print;
    let detail = |c: usize, r: usize| (0..3).flat_map(|a| (0..3).map(move |b| (a, b))).map(|(a, b)| p[(r + a) * FIELD + c + b][3] as u32).sum::<u32>();
    let best = (0..FIELD - 2).flat_map(|r| (0..FIELD - 2).map(move |c| (c, r))).max_by_key(|(c, r)| detail(*c, *r)).unwrap_or((5, 5));
    ((best.0 as f32 + 1.5) / FIELD as f32, (best.1 as f32 + 1.5) / FIELD as f32)
}

/// From violet at the start of a movement to pink at its end.
fn warm(k: f32) -> Rgb {
    let (a, b) = ([120f32, 90.0, 255.0], [255f32, 90.0, 170.0]);
    [0, 1, 2].map(|c| (a[c] + (b[c] - a[c]) * k.clamp(0.0, 1.0)) as u8)
}

/// Writes the sheets: whole pictures with the paths on them, and next to them the places looked at closely.
pub fn draw(s: &Seen, file: &Path, info: &Info, piece: Option<(f64, f64)>, frames: &[usize], out: &Path) -> Result<Vec<PathBuf>> {
    let (fw, fh) = info.picture.ok_or("there is no picture in this file")?;
    let start = piece.map_or(0.0, |p| p.0);
    let cell_w = if fw > fh { COLUMN * 3 / 2 } else { COLUMN };
    let cell_h = cell_w * fh / fw;
    let columns = 1800 / (cell_w + 8);
    let rows = (1500 / (cell_h + 8)).max(1);
    let mut film = Frames::pick(file, fw, fh, s.film.fps, piece, frames)?;
    let (mut whole, mut close) = (Vec::new(), Vec::new());
    let mut rgb = Vec::new();
    for (n, &i) in frames.iter().enumerate() {
        if !film.next(&mut rgb) {
            break;
        }
        let full = Canvas { w: fw, h: fh, px: std::mem::take(&mut rgb) };
        let label = format!("{} {}", n + 1, stamp(start + i as f64 / s.film.fps));
        let mut cell = full.sized(cell_w, cell_h);
        let k = cell_w as f32 / s.film.w as f32;
        let next = frames.get(n + 1).copied().unwrap_or(s.film.moments.len());
        for t in s.tracks.iter().filter(|t| t.first < next && t.last() > i) {
            let spot = |p: (f32, f32)| (p.0 * k, p.1 * k);
            let last = t.path.len() - 1;
            for j in i.max(t.first) - t.first..(next.min(t.last())) - t.first {
                let c = warm(j as f32 / last as f32);
                cell.line(spot(t.path[j]), spot(t.path[j + 1]), 1.0, c);
                // A dot every second frame: close together is slow, far apart is fast.
                if j % 2 == 0 {
                    cell.disc(spot(t.path[j]).0, spot(t.path[j]).1, 2.6, c);
                }
            }
        }
        let side = (fw.min(fh) * 2 / 5).max(cell_w.min(fw)).min(fh);
        let (x, y) = focus(s, i);
        let (cx, cy) = (((x * fw as f32) as usize).saturating_sub(side / 2).min(fw - side.min(fw)), ((y * fh as f32) as usize).saturating_sub(side / 2).min(fh - side));
        let mut near = full.cut(cx, cy, side, side).sized(cell_w, cell_w);
        let z = cell_w as f32 / fw as f32;
        cell.frame((cx as f32 * z) as i32, (cy as f32 * z) as i32, (side as f32 * z) as i32, (side as f32 * z) as i32, [255, 214, 120]);
        for c in [&mut cell, &mut near] {
            c.fill(0, 0, label.len() as i32 * 12 + 8, 20, PAPER);
            c.text(5, 3, 2, INK, &label);
        }
        whole.push(cell);
        close.push(near);
    }
    let mut files = sheets(&whole, columns, rows, out, "looks")?;
    files.extend(sheets(&close, columns, (1500 / (cell_w + 8)).max(1), out, "close")?);
    Ok(files)
}

fn sheets(cells: &[Canvas], columns: usize, rows: usize, out: &Path, name: &str) -> Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    for (n, page) in cells.chunks(columns * rows).enumerate() {
        let (w, h) = (page[0].w + 8, page[0].h + 8);
        let mut sheet = Canvas::new(w * page.len().min(columns) + 8, h * page.len().div_ceil(columns) + 8, PAPER);
        for (i, c) in page.iter().enumerate() {
            sheet.paste(c, 8 + i % columns * w, 8 + i / columns * h);
        }
        let file = out.join(format!("{name}-{}.jpg", n + 1));
        sheet.save(&file)?;
        files.push(file);
    }
    Ok(files)
}
