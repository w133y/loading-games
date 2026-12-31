//! The only pictures in the panel. Everything else is made of rectangles.
//!
//! Drawn for this mod: `#` is white, `o` and `-` are the two half transparent tones.

use crate::canvas::Canvas;
use crate::theme::{Picture, Theme};

pub const JOCKEY_W: i32 = 16;
pub const JOCKEY_H: i32 = (BODY.len() + LEGS[0].len()) as i32;
pub const GEM_W: i32 = 12;
pub const GEM_H: i32 = GEM.len() as i32;

const BODY: [&str; 18] = [
    "oo########......",
    "oo########......",
    "oo########......",
    "oo########......",
    "oo#xx##xx#......",
    "oo###oo###......",
    "oo##oooo##......",
    "oo########......",
    "...oo######.....",
    "...oo######.....",
    "...oooo.........",
    "...oooo..####...",
    "...oooo..#..#...",
    "###oooo###.o###.",
    "#....oo..#..###.",
    "#.---oo..####o..",
    "#.----...#......",
    "##########......",
];
/// The feet only go up and down.
const LEGS: [[&str; 4]; 2] = [
    [
        "..#...#.........",
        "..#...###.......",
        "..#.............",
        "..###...........",
    ],
    [
        "..#...#.........",
        "..###.#.........",
        "......#.........",
        "......###.......",
    ],
];
const GEM: [&str; 13] = [
    "....oooo....",
    "...o###oo...",
    "..o#--##-o..",
    ".o#-####--o.",
    ".o#-####--o.",
    "o#-####-oo-o",
    "o#-####-oo-o",
    "o##-##-ooo-o",
    "o#oooooooo-o",
    ".o-o----o-o.",
    ".o-o----o#o.",
    "..o-####-o..",
    "...oooooo...",
];

fn draw(canvas: &mut Canvas, theme: &Theme, rows: &[&str], x: i32, y: i32, upside_down: bool) {
    canvas.sprite(rows, x, y, upside_down, |pixel| match pixel {
        b'#' => Some(theme.foreground),
        b'o' => Some(theme.muted),
        b'-' => Some(theme.faint),
        _ => None,
    });
}

fn draw_picture(canvas: &mut Canvas, picture: &Picture, width: i32, x: i32, y: i32, upside_down: bool) {
    let height = picture.len() as i32 / width;
    for (i, pixel) in picture.iter().enumerate() {
        let (column, row) = (i as i32 % width, i as i32 / width);
        if let Some(color) = *pixel {
            let row = if upside_down { height - 1 - row } else { row };
            canvas.fill(x + column, y + row, 1, 1, color);
        }
    }
}

/// A baby zombie on a chicken. `stride` picks the foot that stands on the ground.
pub fn draw_jockey(
    canvas: &mut Canvas,
    theme: &Theme,
    x: i32,
    y: i32,
    stride: usize,
    upside_down: bool,
) {
    if let Some(frames) = &theme.jockey {
        return draw_picture(canvas, &frames[stride % 2], JOCKEY_W, x, y, upside_down);
    }
    let legs = &LEGS[stride % 2];
    let (body_y, legs_y) =
        if upside_down { (y + legs.len() as i32, y) } else { (y, y + BODY.len() as i32) };
    draw(canvas, theme, legs, x, legs_y, upside_down);
    draw(canvas, theme, &BODY, x, body_y, upside_down);
}

pub fn draw_gem(canvas: &mut Canvas, theme: &Theme, x: i32, y: i32) {
    match &theme.gem {
        Some(picture) => draw_picture(canvas, picture, GEM_W, x, y, false),
        None => draw(canvas, theme, &GEM, x, y, false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::RED;

    #[test]
    fn sprites_have_the_size_they_claim_and_stay_in_it() {
        let mut rows = BODY.iter().chain(LEGS.iter().flatten());
        assert!(rows.all(|row| row.len() == JOCKEY_W as usize));
        assert!(GEM.iter().all(|row| row.len() == GEM_W as usize));
        for (stride, upside_down) in [(0, false), (1, false), (0, true), (1, true)] {
            let mut canvas = Canvas::new(JOCKEY_W, JOCKEY_H + 2);
            draw_jockey(&mut canvas, &RED, 0, 1, stride, upside_down);
            let painted = |row: i32| {
                let start = (row * JOCKEY_W) as usize;
                canvas.pixels[start..start + JOCKEY_W as usize].iter().any(|p| *p != 0)
            };
            assert!(!painted(0) && painted(1) && painted(JOCKEY_H) && !painted(JOCKEY_H + 1));
        }
    }
}
