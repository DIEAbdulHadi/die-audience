//! The one line of time that eyes and ears both write on.

/// Which sense noticed it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sense {
    Eyes,
    Ears,
    /// Neither saw nor heard it alone: what sound, movement and cuts do together.
    Feel,
}

impl Sense {
    pub fn name(self) -> &'static str {
        ["eyes", "ears", "feel"][self as usize]
    }
}

/// Something noticed. `start == end` means a moment, otherwise it lasted.
#[derive(Clone, Debug)]
pub struct Event {
    pub start: f64,
    pub end: f64,
    pub sense: Sense,
    /// One lower case word: "cut", "move", "silence", "word", "beat" and so on.
    pub kind: &'static str,
    /// What a reader needs to know, in plain words, without the time.
    pub text: String,
    /// 0 to 1: how much it stands out. Little things can be left out of a short report.
    pub weight: f32,
}

impl Event {
    pub fn new(start: f64, end: f64, sense: Sense, kind: &'static str, weight: f32, text: impl Into<String>) -> Self {
        Self { start, end: end.max(start), sense, kind, text: text.into(), weight: weight.clamp(0.0, 1.0) }
    }

    pub fn line(&self) -> String {
        let when = if self.end - self.start < 0.0005 { stamp(self.start) } else { format!("{} to {}", stamp(self.start), stamp(self.end)) };
        let sense = ["see ", "hear", "feel"][self.sense as usize];
        format!("{when:<20} {sense}  {:<9} {}", self.kind, self.text)
    }
}

/// 75.316 becomes "1:15.32".
pub fn stamp(t: f64) -> String {
    let hundredths = (t.max(0.0) * 100.0).round() as u64;
    format!("{}:{:02}.{:02}", hundredths / 6000, hundredths / 100 % 60, hundredths % 100)
}

pub fn sort(events: &mut [Event]) {
    events.sort_by(|a, b| a.start.total_cmp(&b.start).then(b.end.total_cmp(&a.end)));
}

pub fn json(events: &[Event]) -> String {
    let rows: Vec<String> = events
        .iter()
        .map(|e| {
            format!(
                "{{\"start\":{:.3},\"end\":{:.3},\"sense\":\"{}\",\"kind\":{},\"text\":{},\"weight\":{:.2}}}",
                e.start,
                e.end,
                e.sense.name(),
                quote(e.kind),
                quote(&e.text),
                e.weight
            )
        })
        .collect();
    format!("[\n{}\n]\n", rows.join(",\n"))
}

/// A JSON string.
pub fn quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stamps_round_over_the_minute() {
        assert_eq!(stamp(75.316), "1:15.32");
        assert_eq!(stamp(59.999), "1:00.00");
        assert_eq!(stamp(-1.0), "0:00.00");
    }

    #[test]
    fn strings_stay_json() {
        assert_eq!(quote("a \"b\" \\ \n\u{1}"), "\"a \\\"b\\\" \\\\ \\n\\u0001\"");
    }
}
