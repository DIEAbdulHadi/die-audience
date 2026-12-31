//! What can be seen: cuts, the camera, things that move and the way they go, holds, and when to look closely.

pub mod cuts;
pub mod flow;
pub mod gaze;
pub mod looks;
pub mod tracks;
pub mod watch;

use crate::media::{Info, Result};
use crate::timeline::{Event, Sense};
use cuts::{Change, Turn};
use std::path::Path;
use tracks::Track;
use watch::{FIELD, Watched};

pub struct Seen {
    pub film: Watched,
    pub turns: Vec<Turn>,
    pub tracks: Vec<Track>,
    pub events: Vec<Event>,
}

/// Times start at the beginning of the piece.
pub fn look(file: &Path, info: &Info, piece: Option<(f64, f64)>) -> Result<Seen> {
    Ok(understand(watch::watch(file, info, piece)?))
}

fn understand(film: Watched) -> Seen {
    let m = &film.moments;
    let (w, h, long) = (film.w as f32, film.h as f32, film.w.max(film.h) as f32);
    let turns = cuts::find(m);
    let breaks: Vec<usize> = turns.iter().filter(|t| t.what != Change::Light).flat_map(|t| t.from..=t.to).collect();
    let at = |i: usize| i as f64 / film.fps;
    let mut events = Vec::new();
    let mut add = |from: usize, to: usize, kind, weight: f32, text: String| events.push(Event::new(at(from), at(to), Sense::Eyes, kind, weight, text));

    for t in &turns {
        let before = &m[t.from.saturating_sub(1)];
        let after = &m[t.to];
        let (share, x0, y0, x1, y1) = changed(&before.print, &after.print);
        let area = (x1 - x0) * (y1 - y0);
        let only = if area < 0.6 { format!(", but only in one part: {}, {:.0}% of the picture", place((x0 + x1) / 2.0, (y0 + y1) / 2.0), area * 100.0) } else { String::new() };
        let lighter = after.light - before.light;
        let light = match lighter {
            l if l > 6.0 => "it gets brighter",
            l if l < -6.0 => "it gets darker",
            _ => "the light changes its colour",
        };
        match t.what {
            Change::Cut => add(t.from, t.to, "cut", if share < 0.12 { 0.6 } else { 0.9 }, format!("a new picture at once{only}")),
            Change::Sweep => add(t.from, t.to, "sweep", 0.85, format!("a new picture comes in very fast, within {} frames{only}", t.to - t.from + 1)),
            Change::Dissolve => add(t.from, t.to, "dissolve", 0.8, format!("one picture melts into the next{only}")),
            Change::Flash => add(t.from, t.to, "flash", 0.7, format!("{} frames of another picture, then back", t.to - t.from + 1)),
            Change::FadeIn => add(t.from, t.to, "fade", 0.75, "the picture comes up out of a plain colour".into()),
            Change::FadeOut => add(t.from, t.to, "fade", 0.75, "the picture goes down into a plain colour".into()),
            Change::Light => add(t.from, t.to, "light", 0.6, format!("{light}{only}")),
        }
    }

    for s in tracks::camera(m, &breaks, long) {
        let mut parts = Vec::new();
        if s.zoom > 1.03 {
            parts.push(format!("pushes in to {:.2} times the size", s.zoom));
        } else if s.zoom < 0.97 {
            parts.push(format!("pulls back to {:.2} of the size", s.zoom));
        }
        // The picture goes left when the camera looks to the right.
        if s.dx.abs() > 0.03 * w {
            parts.push(format!("the view goes {} by {:.0}% of the width", if s.dx < 0.0 { "right" } else { "left" }, s.dx.abs() / w * 100.0));
        }
        if s.dy.abs() > 0.03 * h {
            parts.push(format!("the view goes {} by {:.0}% of the height", if s.dy < 0.0 { "down" } else { "up" }, s.dy.abs() / h * 100.0));
        }
        if s.roll.abs() > 0.035 {
            parts.push(format!("rolls {:.0} degrees", s.roll.to_degrees().abs()));
        }
        let size = (s.zoom.ln().abs() * 1.2).max(s.dx.hypot(s.dy) / long);
        if !parts.is_empty() {
            add(s.from, s.to, "camera", 0.4 + 0.5 * size, parts.join(", "));
        }
    }

    let all = tracks::follow(m, &breaks, long);
    for t in &all {
        let (a, b) = (t.path[0], t.path[t.path.len() - 1]);
        let net = t.net();
        let far = net.0.hypot(net.1) / long;
        let outside = |p: (f32, f32)| p.0 < -0.15 * w || p.0 > 1.15 * w || p.1 < -0.15 * h || p.1 > 1.15 * h;
        if outside(a) || outside(b) {
            // No single thing goes that far: others come after it and the eye goes on with them.
            let seconds = (t.path.len() - 1) as f32 / film.fps as f32;
            let text = format!("things {} keep streaming {} past {}, {:.0}% of the long side in a second; {}", colour(t.rgb), toward(net), place(a.0 / w, a.1 / h), far / seconds * 100.0, tracks::manner(t));
            add(t.first, t.last(), "move", 0.6, text);
            continue;
        }
        let route = if far < 0.04 { format!("stays around {}", place(a.0 / w, a.1 / h)) } else { format!("{} to {}, {} by {:.0}% of the long side", place(a.0 / w, a.1 / h), place(b.0 / w, b.1 / h), toward(net), far * 100.0) };
        let text = format!("something {} ({:.0}% of the picture): {route}; {}", colour(t.rgb), (t.area * 100.0).max(1.0), tracks::manner(t));
        add(t.first, t.last(), "move", 0.15 + 0.7 * (t.length() / long).min(0.7) + 1.2 * t.area.min(0.3), text);
    }

    let near_turn = |i: usize| turns.iter().any(|t| i + 1 >= t.from && i <= t.to + 1);
    for a in tracks::arrivals(m, &near_turn) {
        let (before, after) = (&m[a.from.saturating_sub(2)].print, &m[(a.to + 2).min(m.len() - 1)].print);
        let (x0, y0, x1, y1) = (a.a.0 / w, a.a.1 / h, a.b.0 / w, a.b.1 / h);
        let (mut detail, mut paint, mut n) = ((0f32, 0f32), 0f32, 0f32);
        for i in 0..before.len() {
            let (x, y) = (((i % FIELD) as f32 + 0.5) / FIELD as f32, ((i / FIELD) as f32 + 0.5) / FIELD as f32);
            if x > x0 - 0.06 && x < x1 + 0.06 && y > y0 - 0.04 && y < y1 + 0.04 {
                detail.0 += before[i][3] as f32;
                detail.1 += after[i][3] as f32;
                paint += (0..3).map(|c| before[i][c].abs_diff(after[i][c]) as f32).sum::<f32>() / 3.0;
                n += 1.0;
            }
        }
        let (what, base) = if n == 0.0 || paint / n < 3.0 && (detail.0 - detail.1).abs() / n.max(1.0) < 6.0 {
            continue;
        } else if detail.1 > detail.0 * 1.35 {
            ("something appears", 0.36)
        } else if detail.0 > detail.1 * 1.35 {
            ("something goes away", 0.36)
        } else {
            ("something changes on the spot", 0.16)
        };
        add(a.from, a.to, "change", base + 1.2 * a.area.min(0.4), format!("{what}: {}, {:.0}% wide and {:.0}% high", place((x0 + x1) / 2.0, (y0 + y1) / 2.0), (x1 - x0) * 100.0, (y1 - y0) * 100.0));
    }

    for (a, b) in tracks::holds(m, film.fps) {
        let t = (b - a) as f64 / film.fps;
        add(a, b, "hold", 0.35 + 0.25 * t.min(2.0) as f32, format!("nothing moves for {t:.1} seconds"));
    }
    for (a, b, p, q) in tracks::specks(m, film.fps) {
        let (from, to) = (place(p.0 / w, p.1 / h), place(q.0 / w, q.1 / h));
        let far = (q.0 - p.0).hypot(q.1 - p.1) > 0.05 * long;
        let text = if far { format!("only something tiny or faint moves: {from} to {to}") } else { format!("only something tiny or faint changes: {from}, {:.0}% across and {:.0}% down", p.0 / w * 100.0, p.1 / h * 100.0) };
        add(a, b, "tiny", if far { 0.55 } else { 0.3 }, text);
    }
    thin(&mut events, film.moments.len() as f64 / film.fps);
    Seen { turns, tracks: all, events, film }
}

/// In a busy film hundreds of things move. The strongest are told, the others step back under the line of the short report.
fn thin(events: &mut [Event], seconds: f64) {
    for (kind, each_second) in [("move", 0.7), ("change", 0.6), ("camera", 0.4)] {
        let mut mine: Vec<&mut Event> = events.iter_mut().filter(|e| e.kind == kind).collect();
        mine.sort_by(|a, b| b.weight.total_cmp(&a.weight));
        let room = ((seconds * each_second) as usize).max(6);
        mine.into_iter().skip(room).for_each(|e| e.weight = e.weight.min(0.39));
    }
}

/// Share of the fields that are different, and the box around them from 0 to 1.
fn changed(a: &watch::Print, b: &watch::Print) -> (f32, f32, f32, f32, f32) {
    let k = FIELD as f32;
    let (mut n, mut x0, mut y0, mut x1, mut y1) = (0f32, 1f32, 1f32, 0f32, 0f32);
    for i in 0..a.len() {
        if (0..4).any(|c| a[i][c].abs_diff(b[i][c]) > 8) {
            let (x, y) = ((i % FIELD) as f32, (i / FIELD) as f32);
            n += 1.0;
            (x0, y0, x1, y1) = (x0.min(x / k), y0.min(y / k), x1.max((x + 1.0) / k), y1.max((y + 1.0) / k));
        }
    }
    if n == 0.0 { (0.0, 0.0, 0.0, 1.0, 1.0) } else { (n / a.len() as f32, x0, y0, x1, y1) }
}

pub fn place(x: f32, y: f32) -> &'static str {
    let third = |v: f32| if v < 0.36 { 0 } else if v > 0.64 { 2 } else { 1 };
    [["upper left", "top", "upper right"], ["left", "middle", "right"], ["lower left", "bottom", "lower right"]][third(y)][third(x)]
}

fn toward((x, y): (f32, f32)) -> &'static str {
    let k = (y.atan2(x).to_degrees() / 45.0).round() as i32;
    match k {
        0 => "right",
        1 => "down and right",
        2 => "down",
        3 => "down and left",
        -1 => "up and right",
        -2 => "up",
        -3 => "up and left",
        _ => "left",
    }
}

fn colour([r, g, b]: [f32; 3]) -> &'static str {
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    if max < 45.0 {
        return "dark";
    }
    if max - min < 0.18 * max {
        return if max > 200.0 { "white" } else { "grey" };
    }
    let span = max - min;
    let hue = 60.0 * if max == r { ((g - b) / span).rem_euclid(6.0) } else if max == g { (b - r) / span + 2.0 } else { (r - g) / span + 4.0 };
    match hue as i32 {
        15..=44 if max < 150.0 => "brown",
        15..=40 => "orange",
        41..=68 => "yellow",
        69..=165 => "green",
        166..=195 => "cyan",
        196..=250 => "blue",
        251..=290 => "violet",
        291..=345 => "pink",
        _ => "red",
    }
}
