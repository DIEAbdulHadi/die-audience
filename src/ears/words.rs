//! The words, through ffmpeg's own whisper filter. Only this file asks for a model.

use super::ev;
use crate::media::{self, Result};
use crate::timeline::Event;
use std::path::Path;

/// The filter's argument cannot hold a Windows path without misery, so only plain names pass.
fn plain(name: &str) -> bool {
    !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
}

pub fn words(file: &Path, model: &Path, piece: media::Piece) -> Result<Vec<Event>> {
    let name = model.file_name().and_then(|n| n.to_str()).unwrap_or("");
    if !model.is_file() {
        return Err(format!("no speech model at {}", model.display()));
    }
    if !plain(name) {
        return Err(format!("rename the speech model: only letters, digits, dot, dash and underscore ({name})"));
    }
    let full = |p: &Path| std::path::absolute(p).map_err(|e| format!("{}: {e}", p.display()));
    let model = full(model)?;
    let filter = format!("whisper=model={name}:language=auto:queue=28:use_gpu=false:max_len=40:format=json:destination='pipe\\:1'");
    let mut c = media::tool("ffmpeg");
    media::input(&mut c, &full(file)?, piece);
    let out = c
        // The model is found by its bare name from inside its own folder.
        .current_dir(model.parent().ok_or("the speech model has no folder")?)
        .args(["-vn", "-sn", "-af", &filter, "-f", "null", "-"])
        .output()
        .map_err(|e| format!("ffmpeg: {e}"))?;
    if !out.status.success() {
        return Err(format!("the words cannot be read: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    Ok(parse(&String::from_utf8_lossy(&out.stdout)))
}

/// Lines like {"start":0,"end":1200,"text":" Hello there."}, times in milliseconds.
/// The filter does not escape the text, so it is taken up to the last quote of the line.
fn parse(text: &str) -> Vec<Event> {
    text.lines()
        .filter_map(|line| {
            let line = line.trim();
            let number = |key: &str| line.split_once(key)?.1.split(|c: char| !c.is_ascii_digit()).next()?.parse::<f64>().ok();
            let said = line.split_once("\"text\":\"")?.1.strip_suffix("\"}")?.replace("\\\"", "\"");
            let said = said.trim();
            // [MUSIC] and (applause) are the model's notes, not words that were said.
            if said.is_empty() || said.starts_with('[') || said.starts_with('(') {
                return None;
            }
            let (a, b) = (number("\"start\":")? / 1000.0, number("\"end\":")? / 1000.0);
            Some(ev(a, b, "word", 0.8, format!("\"{said}\"")))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_filter_prints_becomes_events() {
        let out = "{\"start\":0,\"end\":1200,\"text\":\" Hello there.\"}\n{\"start\":1200,\"end\":2000,\"text\":\"[MUSIC]\"}\n{\"start\":2000,\"end\":3500,\"text\":\" He said \"no\", twice\"}\nnoise\n{\"start\":1,\"end\":2,\"text\":\"\"}\n";
        let e = parse(out);
        assert_eq!(e.len(), 2);
        assert_eq!((e[0].start, e[0].end, e[0].text.as_str()), (0.0, 1.2, "\"Hello there.\""));
        assert_eq!(e[1].text, "\"He said \"no\", twice\"");
    }

    #[test]
    fn only_plain_model_names() {
        assert!(plain("ggml-base.en.bin"));
        assert!(!plain("my model.bin") && !plain("a:b") && !plain("x'y") && !plain(""));
    }
}
