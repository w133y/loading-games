//! `loadinggames/scores.json`: the best result of every game.

use std::path::Path;

pub const GAMES: usize = 3;
const KEYS: [&str; GAMES] = ["ping_pong", "runner", "bricks"];

/// A missing or damaged file means no records yet.
pub fn load(file: &Path) -> [u32; GAMES] {
    let text = std::fs::read_to_string(file).unwrap_or_default();
    KEYS.map(|key| parse(&text, key).unwrap_or(0))
}

pub fn save(file: &Path, best: &[u32; GAMES]) -> std::io::Result<()> {
    std::fs::write(file, format(best))
}

fn parse(text: &str, key: &str) -> Option<u32> {
    let (_, rest) = text.split_once(&format!("\"{key}\""))?;
    let value = rest.trim_start().strip_prefix(':')?.trim_start();
    let end = value.find(|c: char| !c.is_ascii_digit()).unwrap_or(value.len());
    value[..end].parse().ok()
}

fn format(best: &[u32; GAMES]) -> String {
    let lines: Vec<_> = KEYS.iter().zip(best).map(|(key, n)| format!("  \"{key}\": {n}")).collect();
    format!("{{\n{}\n}}\n", lines.join(",\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_written_is_read_back() {
        let text = format(&[12, 0, u32::MAX]);
        assert_eq!(KEYS.map(|key| parse(&text, key)), [Some(12), Some(0), Some(u32::MAX)]);
    }

    #[test]
    fn damaged_text_gives_no_record() {
        for text in ["", "{", "{\"runner\"}", "{\"runner\": }", "{\"runner\": -5}", "\"runner\":99999999999"] {
            assert_eq!(parse(text, "runner"), None, "{text}");
        }
    }
}
