//! Tiny software canvas. Windows scales the finished picture, so everything here works in
//! logical pixels.

use crate::font;

pub struct Canvas {
    width: i32,
    /// 0x00RRGGBB, top row first.
    pub pixels: Vec<u32>,
    /// Added to all coordinates.
    pub origin: (i32, i32),
    /// Rows that can be painted, in canvas coordinates.
    pub clip: std::ops::Range<i32>,
}

const GLYPH_ADVANCE: i32 = 6;

impl Canvas {
    pub fn new(width: i32, height: i32) -> Self {
        let pixels = vec![0; (width * height) as usize];
        Canvas { width, pixels, origin: (0, 0), clip: 0..height }
    }

    pub fn fill(&mut self, x: i32, y: i32, w: i32, h: i32, color: u32) {
        let (x, y) = (x + self.origin.0, y + self.origin.1);
        let (x0, x1) = (x.max(0), (x + w).min(self.width));
        if x0 >= x1 {
            return;
        }
        for row in y.max(self.clip.start)..(y + h).min(self.clip.end) {
            let start = (row * self.width) as usize;
            self.pixels[start + x0 as usize..start + x1 as usize].fill(color);
        }
    }

    /// Every character of `rows` is a pixel, `color` tells which one. None is transparent.
    pub fn sprite(
        &mut self,
        rows: &[&str],
        x: i32,
        y: i32,
        upside_down: bool,
        color: impl Fn(u8) -> Option<u32>,
    ) {
        for (i, row) in rows.iter().enumerate() {
            let line = if upside_down { rows.len() - 1 - i } else { i } as i32;
            for (column, pixel) in row.bytes().enumerate() {
                if let Some(color) = color(pixel) {
                    self.fill(x + column as i32, y + line, 1, 1, color);
                }
            }
        }
    }

    /// Capitals take the rows 2..9 below `y`, letters like "g" go down to the row 11.
    pub fn text(&mut self, x: i32, y: i32, text: &str, color: u32) {
        self.big_text(x, y, text, 1, color);
    }

    /// Every pixel of the font is a square with the side `size`.
    pub fn big_text(&mut self, x: i32, y: i32, text: &str, size: i32, color: u32) {
        for (i, char) in text.chars().enumerate() {
            let left = x + i as i32 * GLYPH_ADVANCE * size;
            if char == ' ' {
                continue;
            }
            let Ok(index) = font::GLYPHS.binary_search_by_key(&char, |(c, _)| *c) else {
                self.fill(left, y + 2 * size, 5 * size, 7 * size, color);
                continue;
            };
            for (row, bits) in font::GLYPHS[index].1.iter().enumerate() {
                for column in 0..8 {
                    if bits & (0x80 >> column) != 0 {
                        self.fill(left + column * size, y + row as i32 * size, size, size, color);
                    }
                }
            }
        }
    }
}

pub fn text_width(text: &str) -> i32 {
    (text.chars().count() as i32 * GLYPH_ADVANCE - 1).max(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glyphs_are_sorted_and_cover_both_languages() {
        assert!(font::GLYPHS.is_sorted_by_key(|(c, _)| *c));
        let has = |c: char| font::GLYPHS.binary_search_by_key(&c, |(g, _)| *g).is_ok();
        assert!(('!'..='~').all(has));
        assert!("ҐЄІЇЩґєіїщьюя’…ÄÉßñőžЫъ".chars().all(has));
    }

    #[test]
    fn drawing_outside_the_canvas_is_clipped() {
        let mut canvas = Canvas::new(8, 8);
        canvas.text(-3, 5, "W\u{416}\u{4E00}", 4);
        canvas.fill(-5, -5, 7, 7, 1);
        canvas.fill(6, 6, 50, 50, 2);
        canvas.fill(20, 0, 5, 5, 3);
        assert_eq!(canvas.pixels[0], 1);
        assert_eq!(canvas.pixels[8 * 7 + 7], 2);
        assert!(!canvas.pixels.contains(&3));
    }

    #[test]
    fn origin_and_clip_keep_a_game_inside_its_field() {
        let mut canvas = Canvas::new(4, 6);
        canvas.origin = (0, 2);
        canvas.clip = 2..5;
        canvas.fill(0, -9, 4, 99, 7);
        let painted: Vec<_> = canvas.pixels.iter().map(|p| *p == 7).collect();
        assert_eq!(painted, (0..24).map(|i| (8..20).contains(&i)).collect::<Vec<_>>());
    }
}
