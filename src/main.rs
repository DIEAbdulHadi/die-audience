//! DIE Audience (Detect, Illustrate, Explain): a film becomes one timeline that can be read.

mod draw;
mod ears;
mod eyes;
mod feel;
mod live;
mod media;
mod prompt;
mod score;
mod timeline;

use std::path::{Path, PathBuf};
use media::Blocks;
use timeline::{Event, stamp};

/// The longest stretch of a live window that is kept at once.
const LIVE_LONGEST: f64 = 1800.0;

const HELP: &str = "audience FILM [options]
audience --live TITLE [options]

Watches every frame, listens to the sound, and writes one timeline of both.

  --live TITLE   watch a window that is open now, and hear what this computer plays (Windows)
  --for S        how many seconds to watch it (default 30)
  --area X,Y,W,H only this part of the window, in its own points
  --out DIR      where the pictures and the timeline go (default: FILM-seen, beside you)
  --looks N      how many looks at most (default: by length, 12 to 60)
  --from S       begin here, in seconds
  --to S         stop here
  --words MODEL  a whisper.cpp model file, to hear the words too
  --all          print the small things too
  --eye          also watch with a living eye: one sharp point that rests, jumps and follows (eye.mp4)
  --ear          also listen with a living ear: sides, beginnings, and which sound it is with. With --eye it calls the eye
  --prompt       also write prompt.md, ready to paste into any assistant
  --fit N        keep prompt.md within N characters, leaving out the smallest things
";

struct Ask {
    film: PathBuf,
    out: Option<PathBuf>,
    looks: Option<usize>,
    from: f64,
    to: Option<f64>,
    words: Option<PathBuf>,
    all: bool,
    eye: bool,
    ear: bool,
    prompt: bool,
    fit: Option<usize>,
    live: Option<live::Seat>,
}

fn ask() -> media::Result<Ask> {
    let mut a = Ask { film: PathBuf::new(), out: None, looks: None, from: 0.0, to: None, words: None, all: false, eye: false, ear: false, prompt: false, fit: None, live: None };
    let (mut window, mut seconds, mut area) = (None, 30.0, None);
    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        let name = arg.to_string_lossy().into_owned();
        let mut value = || args.next().ok_or(format!("{name} needs a value"));
        let number = |v: std::ffi::OsString| v.to_string_lossy().parse::<f64>().ok().filter(|v| v.is_finite() && *v >= 0.0).ok_or(format!("{name} needs a number"));
        match name.as_str() {
            "--live" => window = Some(value()?.to_string_lossy().trim().to_string()).filter(|w| !w.is_empty()),
            "--for" => seconds = number(value()?)?.clamp(1.0, LIVE_LONGEST),
            "--area" => {
                let v = value()?.to_string_lossy().into_owned();
                let n: Vec<u32> = v.split(',').filter_map(|n| n.trim().parse().ok()).collect();
                area = Some(<[u32; 4]>::try_from(n).ok().filter(|a| a[2] > 15 && a[3] > 15).ok_or("--area needs left,top,width,height")?);
            }
            "--out" => a.out = Some(value()?.into()),
            "--looks" => a.looks = Some(number(value()?)?.clamp(1.0, 400.0) as usize),
            "--from" => a.from = number(value()?)?,
            "--to" => a.to = Some(number(value()?)?),
            "--words" => a.words = Some(value()?.into()),
            "--all" => a.all = true,
            "--eye" => a.eye = true,
            "--ear" => a.ear = true,
            "--prompt" => a.prompt = true,
            "--fit" => (a.prompt, a.fit) = (true, Some(number(value()?)? as usize)),
            "--help" | "-h" => return Err(HELP.into()),
            n if n.starts_with("--") => return Err(format!("{n} is not known\n\n{HELP}")),
            _ if a.film.as_os_str().is_empty() => a.film = arg.into(),
            _ => return Err(format!("one film at a time\n\n{HELP}")),
        }
    }
    if let Some(window) = window {
        if !a.film.as_os_str().is_empty() {
            return Err("a film or a window, not both".into());
        }
        a.film = "live".into();
        a.live = Some(live::Seat { window, seconds, area });
    }
    if a.film.as_os_str().is_empty() { Err(HELP.into()) } else { Ok(a) }
}

fn run(a: &Ask) -> media::Result<()> {
    let info = media::probe(&a.film)?;
    let to = a.to.unwrap_or(info.seconds).min(info.seconds);
    if info.seconds < 0.1 && info.picture.is_some() {
        return Err("this is a still picture, nothing happens in it".into());
    }
    if a.from >= to {
        return Err(format!("there is nothing between {} and {}; the film is {:.1} seconds long", a.from, to, info.seconds));
    }
    let piece = (a.from > 0.0 || a.to.is_some()).then_some((a.from, to - a.from));
    let name = a.film.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let out = a.out.clone().unwrap_or_else(|| PathBuf::from(format!("{name}-seen")));
    std::fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;

    let seen = if info.picture.is_some() { Some(eyes::look(&a.film, &info, piece)?) } else { None };
    let heard = if info.sound { ears::listen(&a.film, &ears::Listen { speech_model: a.words.clone(), piece })? } else { ears::Heard::default() };

    let mut events: Vec<Event> = heard.events.iter().filter(|e| e.end >= a.from && e.start <= to).cloned().collect();
    let mut pictures = Vec::new();
    if let Some(s) = &seen {
        events.extend(s.events.iter().cloned().map(|mut e| {
            e.start += a.from;
            e.end += a.from;
            e
        }));
        let budget = a.looks.unwrap_or((8.0 + 1.1 * (to - a.from)).clamp(12.0, 60.0) as usize);
        pictures = eyes::looks::draw(s, &a.film, &info, piece, &eyes::looks::choose(s, budget), &out)?;
    }
    let together = seen.as_ref().and_then(|s| rhythm(s, &heard, a.from, to));
    let print = if info.sound { Some(ears::voiceprint(&a.film, piece, &score::times(a.from, to))?) } else { None };
    let pulse = {
        const RATE: u32 = 8000;
        let mut powers = None;
        if info.sound {
            let mut sound = media::Sound::open(&a.film, RATE, 1, piece)?;
            let (mut block, mut taken) = (Vec::new(), feel::Powers::new(RATE));
            while sound.block(&mut block)? {
                taken.push(&block);
                block.clear();
            }
            powers = Some(taken.close());
        }
        feel::pulse(seen.as_ref(), powers.as_deref(), to - a.from)
    };
    events.extend(pulse.events(a.from));
    let mut eye = String::new();
    // What the eye is called by: the sounds the living ear turned to, or else every sudden sound.
    let mut calls: Vec<(f64, f32)> = heard.events.iter().filter(|e| e.kind == "hit").map(|e| (e.start - a.from, e.weight)).collect();
    if a.ear && info.sound {
        const RATE: u32 = 32000;
        let ear = ears::living::live_from(&mut media::Sound::open(&a.film, RATE, 2, piece)?, RATE)?;
        eye = format!("{}\n", ear.sentence());
        events.extend(ear.events(a.from));
        calls = ear.pulls;
    }
    if a.eye && info.picture.is_some() {
        let gaze = eyes::gaze::live(&a.film, &info, piece, &calls)?;
        let film = out.join("eye.mp4");
        gaze.show(&a.film, &info, piece, &film)?;
        events.extend(gaze.events(a.from));
        eye += &format!("{}; {} shows what it saw\n", gaze.sentence(), film.display());
    }
    let sheet = out.join("score.jpg");
    score::draw(seen.as_ref(), &heard, print.as_ref(), &pulse.line, a.from, to).save(&sheet)?;
    pictures.insert(0, sheet);
    timeline::sort(&mut events);

    let size = info.picture.map_or("no picture".into(), |(w, h)| format!("{w}x{h}, {:.0} frames a second", info.fps));
    let mut text = format!("{name}: {} long, {size}, {}\n", stamp(info.seconds), if info.sound { "with sound" } else { "no sound" });
    if piece.is_some() {
        text += &format!("only the piece from {} to {}\n", stamp(a.from), stamp(to));
    }
    // A damaged file simply stops giving pictures; whoever reads this has to know.
    if let Some(end) = seen.as_ref().map(|s| s.film.moments.len() as f64 / s.film.fps).filter(|e| *e < (to - a.from) * 0.93 - 0.3) {
        text += &format!("ATTENTION: the pictures end at {}, the file may be damaged\n", stamp(a.from + end));
    }
    if let Some(t) = together {
        text += &format!("{t}\n");
    }
    if let Some(t) = pulse.sentence(a.from) {
        text += &format!("{t}\n");
    }
    text += &eye;
    let head = text.clone();
    let told: Vec<&Event> = events.iter().filter(|e| a.all || e.weight >= 0.4).collect();
    let shown = told.len();
    text += &format!("{shown} of {} things noticed{}\n\n", events.len(), if shown < events.len() { " (--all shows the small ones too, timeline.json has them)" } else { "" });
    for e in &told {
        text += &e.line();
        text.push('\n');
    }
    if !pictures.is_empty() {
        text += "\nPictures. score: the whole film on one line of time, picture above, sound below. looks: the whole picture, the line is the way something went until the next look (violet to pink, dots close together are slow), the yellow box is what close shows in full size.\n";
        for p in &pictures {
            text += &format!("  {}\n", p.display());
        }
    }
    write(&out.join("timeline.txt"), &text)?;
    write(&out.join("timeline.json"), &timeline::json(&events))?;
    say(&text);
    if a.prompt {
        let names: Vec<String> = pictures.iter().filter_map(|p| Some(p.file_name()?.to_string_lossy().into_owned())).collect();
        let to = out.join("prompt.md");
        write(&to, &prompt::prompt(&head, &told, &names, a.fit)?)?;
        say(&format!("\nTo paste into an assistant: {}\n", to.display()));
    }
    Ok(())
}

/// Whoever reads the answer may stop early (`audience film.mp4 | head`). That is no error: the files are written.
fn say(text: &str) {
    use std::io::Write;
    let mut out = std::io::stdout();
    let _ = out.write_all(text.as_bytes()).and_then(|()| out.flush());
}

/// Do the cuts fall on the sound? Only worth saying next to what pure chance would do.
fn rhythm(s: &eyes::Seen, h: &ears::Heard, from: f64, to: f64) -> Option<String> {
    const NEAR: f64 = 0.06;
    let cuts: Vec<f64> = s.turns.iter().filter(|t| matches!(t.what, eyes::cuts::Change::Cut | eyes::cuts::Change::Sweep)).map(|t| from + t.from as f64 / s.film.fps).collect();
    if cuts.len() < 4 || h.hits.is_empty() {
        return None;
    }
    let on = |marks: &[f64], t: f64| marks.iter().any(|m| (m - t).abs() <= NEAR);
    let count = |marks: &[f64]| cuts.iter().filter(|t| on(marks, **t)).count();
    // Moments tried all through the film: how many would be near a sound anyway?
    let chance = |marks: &[f64]| (0..2000).filter(|i| on(marks, from + (to - from) * (*i as f64 + 0.5) / 2000.0)).count() as f64 / 2000.0 * cuts.len() as f64;
    let mut parts = vec![format!("{} of {} cuts fall on the start of a sound (chance alone: {:.0})", count(&h.hits), cuts.len(), chance(&h.hits))];
    if h.beats.len() > 5 {
        parts.push(format!("{} on the beat (chance alone: {:.0})", count(&h.beats), chance(&h.beats)));
    }
    Some(format!("sight and sound together: {}", parts.join(", ")))
}

fn write(to: &Path, text: &str) -> media::Result<()> {
    std::fs::write(to, text).map_err(|e| format!("{}: {e}", to.display()))
}

/// A window is watched first and becomes a film; from there on both ways are one.
fn sit_down(mut a: Ask) -> media::Result<()> {
    let recording = a.live.take().map(|seat| live::watch(&seat)).transpose()?;
    if let Some(r) = &recording {
        a.film = r.film.clone();
    }
    run(&a)
}

fn main() {
    if let Err(e) = ask().and_then(sit_down) {
        let help = e == HELP;
        eprintln!("{e}");
        std::process::exit(if help { 0 } else { 1 });
    }
}
