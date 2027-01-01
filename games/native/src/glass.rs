//! The panel without its background: only the game itself over the loading screen.
//!
//! The windows of all systems get a picture with transparency for this, and only the part of it that
//! has changed: the processor has to copy these pixels.

use std::ops::Range;

use crate::canvas::Canvas;
use crate::panel::{HEIGHT, WIDTH};

const W: usize = WIDTH as usize;
const H: usize = HEIGHT as usize;
/// The copy of the picture has a border of one pixel, so every pixel has all its neighbors.
const STRIDE: usize = W + 2;
const OPAQUE: u32 = 0xFF000000;
/// Can not be seen, but the window still gets the clicks. They fall through where alpha is 0.
pub const NOTHING: u32 = 0x01000000;

/// A part of the picture.
#[derive(Debug, PartialEq)]
pub struct Area {
    pub x: Range<usize>,
    pub y: Range<usize>,
}

pub struct Glass {
    background: u32,
    /// What was drawn last time.
    picture: Vec<u32>,
}

impl Glass {
    pub fn new(background: u32) -> Self {
        Glass { background, picture: vec![background; STRIDE * (H + 2)] }
    }

    /// Draws into a picture that is `scale` times as big as the panel, 0xAARRGGBB with the colors
    /// multiplied by alpha. An unknown picture is drawn whole. Returns what has changed in it.
    pub fn render(
        &mut self,
        canvas: &Canvas,
        scale: usize,
        pixels: &mut [u32],
        known: bool,
    ) -> Option<Area> {
        let changed = self.take(canvas);
        let area = if known { changed? } else { Area { x: 0..W, y: 0..H } };
        let columns = area.x.start * scale..area.x.end * scale;
        let lines = pixels.chunks_exact_mut(W * scale * scale);
        for (y, lines) in lines.enumerate().take(area.y.end).skip(area.y.start) {
            // Rows of the copy are shifted by its border, so these are the one above, this one and
            // the one below.
            let rows = [y, y + 1, y + 2]
                .map(|row| &self.picture[row * STRIDE + area.x.start..row * STRIDE + area.x.end + 2]);
            let (first, others) = lines.split_at_mut(W * scale);
            for (i, output) in first[columns.clone()].chunks_exact_mut(scale).enumerate() {
                let is_ink = |pixel: &u32| *pixel != self.background;
                let pixel = rows[1][i + 1];
                output.fill(if is_ink(&pixel) {
                    pixel | OPAQUE
                } else if rows.iter().any(|row| row[i..i + 3].iter().any(is_ink)) {
                    // An outline: without it white on the white logo would disappear.
                    self.background | OPAQUE
                } else {
                    NOTHING
                });
            }
            for other in others.chunks_exact_mut(W * scale) {
                other[columns.clone()].copy_from_slice(&first[columns.clone()]);
            }
        }
        Some(Area { x: columns, y: area.y.start * scale..area.y.end * scale })
    }

    /// Copies the new picture. Returns the changed part together with the outline around it.
    fn take(&mut self, canvas: &Canvas) -> Option<Area> {
        let mut area: Option<Area> = None;
        let rows = self.picture[STRIDE..].chunks_exact_mut(STRIDE);
        for (y, (new, old)) in canvas.pixels.chunks_exact(W).zip(rows).enumerate() {
            let old = &mut old[1..=W];
            let mut pairs = new.iter().zip(&*old);
            let Some(first) = pairs.position(|(new, old)| new != old) else { continue };
            let mut pairs = new.iter().zip(&*old);
            let last = pairs.rposition(|(new, old)| new != old).unwrap_or(first);
            let x = first.saturating_sub(1)..(last + 2).min(W);
            let end = (y + 2).min(H);
            area = Some(match area {
                None => Area { x, y: y.saturating_sub(1)..end },
                Some(area) => Area {
                    x: area.x.start.min(x.start)..area.x.end.max(x.end),
                    y: area.y.start..end,
                },
            });
            old.copy_from_slice(new);
        }
        area
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::RED;

    #[test]
    fn shapes_have_an_outline_and_the_rest_is_nothing() {
        let mut canvas = Canvas::new(WIDTH, HEIGHT);
        canvas.fill(0, 0, WIDTH, HEIGHT, RED.background);
        canvas.fill(10, 20, 2, 1, RED.foreground);
        canvas.fill(0, 0, 1, 1, RED.muted);
        let mut glass = Glass::new(RED.background);
        let mut pixels = vec![0; W * H * 4];
        assert!(glass.render(&canvas, 2, &mut pixels, false).is_some());
        let at = |x: usize, y: usize| pixels[y * 2 * W + x];
        for (x, y) in [(20, 40), (21, 41), (23, 40)] {
            assert_eq!(at(x, y), 0xFFFFFFFF, "{x} {y}");
        }
        for (x, y) in [(18, 38), (19, 40), (24, 40), (25, 43), (2, 0), (3, 3)] {
            assert_eq!(at(x, y), OPAQUE | RED.background, "{x} {y}");
        }
        for (x, y) in [(17, 40), (26, 40), (20, 37), (20, 44), (4, 0)] {
            assert_eq!(at(x, y), NOTHING, "{x} {y}");
        }
        assert_eq!(glass.render(&canvas, 2, &mut pixels, true), None, "the same picture needs no work");
    }

    #[test]
    fn drawing_only_the_changes_gives_the_same_picture() {
        for game in 0..3 {
            let mut panel = crate::panel::tests::autoplaying(game);
            let mut canvas = Canvas::new(WIDTH, HEIGHT);
            let mut glass = Glass::new(RED.background);
            let [mut pixels, mut expected] = [(); 2].map(|_| vec![0; W * H * 9]);
            panel.action();
            for step in 0..600 {
                panel.step();
                panel.draw(&mut canvas);
                glass.render(&canvas, 3, &mut pixels, step > 0);
                if step % 20 == 0 {
                    Glass::new(RED.background).render(&canvas, 3, &mut expected, false);
                    assert!(pixels == expected, "game {game}, step {step}");
                }
            }
        }
    }
}
