//! The panel without its background: only the game itself over the loading screen.
//!
//! LWA_COLORKEY could leave out one color, but clicks on that color would go to the window below.
//! So this kind of panel gives Windows a picture with transparency, and only the part of it that
//! has changed: the processor has to copy these pixels.

use std::ops::Range;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::canvas::Canvas;
use crate::panel::{HEIGHT, WIDTH};

const W: usize = WIDTH as usize;
const H: usize = HEIGHT as usize;
/// The copy of the picture has a border of one pixel, so every pixel has all its neighbors.
const STRIDE: usize = W + 2;
const OPAQUE: u32 = 0xFF000000;
/// Can not be seen, but the window still gets the clicks. They fall through where alpha is 0.
const NOTHING: u32 = 0x01000000;

/// A part of the picture in panel pixels.
struct Area {
    x: Range<usize>,
    y: Range<usize>,
}

pub struct Glass {
    background: u32,
    /// What was drawn last time.
    picture: Vec<u32>,
    surface: Option<Surface>,
    opacity: u8,
}

impl Glass {
    pub fn new(background: u32) -> Self {
        Glass { background, picture: vec![background; STRIDE * (H + 2)], surface: None, opacity: 0 }
    }

    pub fn show(&mut self, hwnd: HWND, canvas: &Canvas, scale: i32, opacity: f32) {
        let changed = self.render(canvas, scale);
        let opacity = (opacity * 255.0) as u8;
        let faded = std::mem::replace(&mut self.opacity, opacity) != opacity;
        let Some(surface) = &self.surface else { return };
        if changed.is_none() && !faded {
            return;
        }
        let size = SIZE { cx: WIDTH * scale, cy: HEIGHT * scale };
        let origin = POINT::default();
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: opacity,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let info = UPDATELAYEREDWINDOWINFO {
            cbSize: size_of::<UPDATELAYEREDWINDOWINFO>() as u32,
            hdcDst: null_mut(),
            pptDst: null(),
            psize: &size,
            hdcSrc: surface.dc,
            pptSrc: &origin,
            crKey: 0,
            pblend: &blend,
            dwFlags: ULW_ALPHA,
            prcDirty: match &changed {
                Some(part) if !faded => part,
                _ => null(),
            },
        };
        unsafe { UpdateLayeredWindowIndirect(hwnd, &info) };
    }

    /// Returns the part of the window that has changed.
    fn render(&mut self, canvas: &Canvas, scale: i32) -> Option<RECT> {
        let mut area = self.take(canvas);
        if self.surface.as_ref().is_none_or(|surface| surface.scale != scale) {
            self.surface = None; // The old one is freed first.
            self.surface = Surface::new(scale);
            area = Some(Area { x: 0..W, y: 0..H });
        }
        let (Some(area), Some(surface)) = (area, &mut self.surface) else { return None };

        let size = scale as usize;
        let columns = area.x.start * size..area.x.end * size;
        let lines = surface.pixels().chunks_exact_mut(W * size * size);
        for (y, lines) in lines.enumerate().take(area.y.end).skip(area.y.start) {
            // Rows of the copy are shifted by its border, so these are the one above, this one and
            // the one below.
            let rows = [y, y + 1, y + 2]
                .map(|row| &self.picture[row * STRIDE + area.x.start..row * STRIDE + area.x.end + 2]);
            let (first, others) = lines.split_at_mut(W * size);
            for (i, output) in first[columns.clone()].chunks_exact_mut(size).enumerate() {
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
            for other in others.chunks_exact_mut(W * size) {
                other[columns.clone()].copy_from_slice(&first[columns.clone()]);
            }
        }
        Some(RECT {
            left: columns.start as i32,
            top: area.y.start as i32 * scale,
            right: columns.end as i32,
            bottom: area.y.end as i32 * scale,
        })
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

/// The scaled picture in memory that Windows can read.
struct Surface {
    dc: HDC,
    bitmap: HBITMAP,
    pixels: *mut u32,
    scale: i32,
}

impl Surface {
    fn new(scale: i32) -> Option<Self> {
        if scale < 1 {
            return None;
        }
        let info = crate::window::bitmap_info(WIDTH * scale, HEIGHT * scale);
        let mut pixels = null_mut();
        unsafe {
            let bitmap =
                CreateDIBSection(null_mut(), &info, DIB_RGB_COLORS, &mut pixels, null_mut(), 0);
            if bitmap.is_null() {
                return None;
            }
            let dc = CreateCompatibleDC(null_mut());
            SelectObject(dc, bitmap);
            Some(Surface { dc, bitmap, pixels: pixels.cast(), scale })
        }
    }

    fn pixels(&mut self) -> &mut [u32] {
        let length = W * H * (self.scale * self.scale) as usize;
        unsafe { std::slice::from_raw_parts_mut(self.pixels, length) }
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        // The bitmap can not be deleted while the DC holds it.
        unsafe {
            DeleteDC(self.dc);
            DeleteObject(self.bitmap);
        }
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
        assert!(glass.render(&canvas, 2).is_some());
        let mut at = |x: usize, y: usize| glass.surface.as_mut().unwrap().pixels()[y * 2 * W + x];
        for (x, y) in [(20, 40), (21, 41), (23, 40)] {
            assert_eq!(at(x, y), 0xFFFFFFFF, "{x} {y}");
        }
        for (x, y) in [(18, 38), (19, 40), (24, 40), (25, 43), (2, 0), (3, 3)] {
            assert_eq!(at(x, y), OPAQUE | RED.background, "{x} {y}");
        }
        for (x, y) in [(17, 40), (26, 40), (20, 37), (20, 44), (4, 0)] {
            assert_eq!(at(x, y), NOTHING, "{x} {y}");
        }
        assert!(glass.render(&canvas, 2).is_none(), "the same picture needs no work");
    }

    #[test]
    fn drawing_only_the_changes_gives_the_same_picture() {
        for game in 0..3 {
            let mut panel = crate::panel::tests::autoplaying(game);
            let mut canvas = Canvas::new(WIDTH, HEIGHT);
            let mut glass = Glass::new(RED.background);
            panel.action();
            for step in 0..600 {
                panel.step();
                panel.draw(&mut canvas);
                glass.render(&canvas, 3);
                if step % 20 == 0 {
                    let mut whole = Glass::new(RED.background);
                    whole.render(&canvas, 3);
                    let [new, old] =
                        [&mut whole, &mut glass].map(|glass| glass.surface.as_mut().unwrap().pixels());
                    assert!(new == old, "game {game}, step {step}");
                }
            }
        }
    }
}
