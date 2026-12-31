//! Colors and pictures of the panel. Authors of modpacks can replace them with files in
//! `config/loadinggames/theme`: `theme.json` (read by ThemeColors.java), `runner_1.png`,
//! `runner_2.png` and `diamond.png`.

use std::fs::File;
use std::io::{BufReader, ErrorKind};
use std::path::Path;

use crate::sprites::{GEM_H, GEM_W, JOCKEY_H, JOCKEY_W};

/// None is a transparent pixel. The top row is the first one.
pub type Picture = Vec<Option<u32>>;

/// Without changes the panel looks like a part of the loading window: its background, white, and
/// two tones between them.
pub struct Theme {
    pub background: u32,
    pub foreground: u32,
    /// For shapes only, it is too pale for text.
    pub muted: u32,
    /// Paler still, only for sprites.
    pub faint: u32,
    /// Both frames of the run.
    pub jockey: Option<[Picture; 2]>,
    pub gem: Option<Picture>,
}

pub const RED: Theme = plain(0xEF323D, 0xF58A90, 0xF25A62);
pub const BLACK: Theme = plain(0x000000, 0x8C8C8C, 0x3F3F3F);

const fn plain(background: u32, muted: u32, faint: u32) -> Theme {
    Theme { background, foreground: 0xFFFFFF, muted, faint, jockey: None, gem: None }
}

impl Theme {
    /// `colors` are the background, the foreground, muted and faint. The tones follow the other
    /// two if they are not given.
    pub fn new(black: bool, colors: [Option<u32>; 4]) -> Self {
        let mut theme = if black { BLACK } else { RED };
        let [background, foreground, muted, faint] = colors;
        if background.or(foreground).is_some() {
            theme.background = background.unwrap_or(theme.background);
            theme.foreground = foreground.unwrap_or(theme.foreground);
            theme.muted = mix(theme.background, theme.foreground, 0.45);
            theme.faint = mix(theme.background, theme.foreground, 0.2);
        }
        theme.muted = muted.unwrap_or(theme.muted);
        theme.faint = faint.unwrap_or(theme.faint);
        theme
    }

    /// Takes the pictures that exist. Returns what is wrong with the others.
    pub fn load_pictures(&mut self, dir: &Path) -> Vec<String> {
        let mut problems = Vec::new();
        let mut load = |name: &str, width: i32, height: i32| {
            load_picture(&dir.join(name), width as u32, height as u32).unwrap_or_else(|problem| {
                problems.push(format!("{name} is not used: {problem}"));
                None
            })
        };
        let first = load("runner_1.png", JOCKEY_W, JOCKEY_H);
        let second = load("runner_2.png", JOCKEY_W, JOCKEY_H);
        self.jockey = match (first, second) {
            (Some(first), Some(second)) => Some([first, second]),
            // One frame is enough for something that does not have legs.
            (Some(only), None) | (None, Some(only)) => Some([only.clone(), only]),
            (None, None) => None,
        };
        self.gem = load("diamond.png", GEM_W, GEM_H);
        problems
    }
}

fn mix(from: u32, to: u32, part: f32) -> u32 {
    let channel = |shift: u32| {
        let [a, b] = [from, to].map(|color| (color >> shift & 0xFF) as f32);
        ((a + (b - a) * part).round() as u32) << shift
    };
    channel(16) | channel(8) | channel(0)
}

/// None if there is no such file.
fn load_picture(file: &Path, width: u32, height: u32) -> Result<Option<Picture>, String> {
    let file = match File::open(file) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        file => file.map_err(|error| error.to_string())?,
    };
    let mut decoder = png::Decoder::new(BufReader::new(file));
    decoder.set_transformations(png::Transformations::ALPHA | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().map_err(|error| error.to_string())?;
    let size = reader.info().size();
    if size != (width, height) {
        return Err(format!("it has to be {width}x{height}, not {}x{}", size.0, size.1));
    }
    // At most four bytes for a pixel after the transformations above.
    let mut bytes = vec![0; (width * height * 4) as usize];
    let frame = reader.next_frame(&mut bytes).map_err(|error| error.to_string())?;
    let color = |red, green, blue, alpha| {
        (alpha >= 128).then(|| u32::from_be_bytes([0, red, green, blue]))
    };
    let pixels = bytes[..frame.buffer_size()].chunks_exact(frame.color_type.samples());
    Ok(Some(pixels.map(|pixel| match *pixel {
        [gray, alpha] => color(gray, gray, gray, alpha),
        [red, green, blue, alpha] => color(red, green, blue, alpha),
        _ => None,
    }).collect()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tones_follow_the_colors_that_are_given() {
        let same = Theme::new(false, [None; 4]);
        assert_eq!((same.background, same.muted, same.faint), (RED.background, RED.muted, RED.faint));
        let blue = Theme::new(true, [Some(0x000064), None, None, Some(0x123456)]);
        assert_eq!((blue.background, blue.foreground), (0x000064, 0xFFFFFF));
        assert_eq!((blue.muted, blue.faint), (0x7373AA, 0x123456));
    }

    fn write(file: &Path, width: u32, height: u32, color: png::ColorType, pixel: &[u8]) {
        let mut encoder = png::Encoder::new(File::create(file).unwrap(), width, height);
        encoder.set_color(color);
        let bytes = pixel.repeat((width * height) as usize);
        encoder.write_header().unwrap().write_image_data(&bytes).unwrap();
    }

    #[test]
    fn good_pictures_are_used_and_bad_ones_are_reported() {
        let dir = std::env::temp_dir().join(format!("loadinggames-theme-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut theme = RED;
        assert_eq!(theme.load_pictures(&dir), Vec::<String>::new());
        assert!(theme.jockey.is_none() && theme.gem.is_none());

        let (w, h) = (JOCKEY_W as u32, JOCKEY_H as u32);
        write(&dir.join("runner_1.png"), w, h, png::ColorType::Rgba, &[1, 2, 3, 255]);
        write(&dir.join("diamond.png"), 12, 13, png::ColorType::GrayscaleAlpha, &[9, 0]);
        assert_eq!(theme.load_pictures(&dir), Vec::<String>::new());
        let [first, second] = theme.jockey.as_ref().unwrap();
        assert!(first == second && *first == vec![Some(0x010203); (w * h) as usize]);
        assert_eq!(theme.gem, Some(vec![None; 12 * 13]));

        write(&dir.join("runner_1.png"), w, h, png::ColorType::Rgb, &[7, 8, 9]);
        write(&dir.join("runner_2.png"), 64, 64, png::ColorType::Rgb, &[0, 0, 0]);
        std::fs::write(dir.join("diamond.png"), "not a picture").unwrap();
        let problems = theme.load_pictures(&dir);
        assert_eq!(problems.len(), 2, "{problems:?}");
        assert!(problems[0].contains("16x22"), "{problems:?}");
        assert_eq!(theme.jockey.as_ref().unwrap()[1][0], Some(0x070809));
        assert!(theme.gem.is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
