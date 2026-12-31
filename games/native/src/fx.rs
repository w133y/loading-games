//! Small animations that all games share: flying squares, rising numbers, a short shake. They are
//! made of the same flat squares as everything else and never change the rules.
//!
//! Nothing here flashes a large area: that would be dangerous for people with photosensitivity.

use crate::canvas::{Canvas, text_width};
use crate::game::{BALL, FIELD_H, FIELD_W, Rng, STEP};
use crate::theme::Theme;

const MAX_BITS: usize = 64;
const MAX_LABELS: usize = 6;
const BIT_LIFE: u8 = 34;
const LABEL_LIFE: u8 = 36;
const SHAKE: u8 = 10;
const GRAVITY: f32 = 260.0;

#[derive(Clone, Copy)]
pub enum Ink {
    White,
    Muted,
}

impl Ink {
    /// White things turn pale before they disappear.
    fn color(self, theme: &Theme, old: bool) -> u32 {
        match self {
            Ink::White if !old => theme.foreground,
            Ink::White | Ink::Muted => theme.muted,
        }
    }
}

struct Bit {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    steps_left: u8,
    ink: Ink,
    /// A thin horizontal line, it does not fall.
    streak: bool,
}

struct Label {
    x: f32,
    y: f32,
    text: &'static str,
    steps_left: u8,
    ink: Ink,
}

pub struct Effects {
    bits: Vec<Bit>,
    labels: Vec<Label>,
    shaking: u8,
    /// Switched off in the settings: nothing here appears then.
    enabled: bool,
    /// Not the generator of the game: the rules must not depend on what is drawn.
    rng: Rng,
}

impl Effects {
    pub fn new(seed: u32) -> Self {
        Effects {
            bits: Vec::with_capacity(MAX_BITS),
            labels: Vec::with_capacity(MAX_LABELS),
            shaking: 0,
            enabled: true,
            rng: Rng::new(seed ^ 0x51F1),
        }
    }

    pub fn disable(&mut self) {
        self.enabled = false;
    }

    pub fn enabled(&self) -> bool {
        self.enabled
    }

    /// How many more squares there can be.
    fn room(&self) -> usize {
        if self.enabled { MAX_BITS - self.bits.len() } else { 0 }
    }

    /// Squares fly out of a point with the speed `(vx, vy)`, each a bit differently.
    pub fn burst(&mut self, (x, y): (f32, f32), count: usize, (vx, vy): (f32, f32), ink: Ink) {
        const SPREAD: f32 = 75.0;
        for _ in 0..count.min(self.room()) {
            self.bits.push(Bit {
                x,
                y,
                vx: vx + self.rng.signed() * SPREAD,
                vy: vy + self.rng.signed() * SPREAD,
                steps_left: BIT_LIFE - (self.rng.unit() * 14.0) as u8,
                ink,
                streak: false,
            });
        }
    }

    /// Lines rush through the field: the speed has grown.
    pub fn rush(&mut self, count: usize) {
        for _ in 0..count.min(self.room()) {
            self.bits.push(Bit {
                x: FIELD_W + self.rng.unit() * 90.0,
                y: self.rng.unit() * FIELD_H,
                vx: -480.0 - self.rng.unit() * 260.0,
                vy: 0.0,
                steps_left: 56,
                ink: Ink::Muted,
                streak: true,
            });
        }
    }

    /// A text that floats up from its center.
    pub fn label(&mut self, (x, y): (f32, f32), text: &'static str, ink: Ink) {
        if self.enabled && self.labels.len() < MAX_LABELS {
            let x = x - text_width(text) as f32 / 2.0;
            self.labels.push(Label { x, y: y - 6.0, text, steps_left: LABEL_LIFE, ink });
        }
    }

    pub fn shake(&mut self) {
        self.shaking = if self.enabled { SHAKE } else { 0 };
    }

    pub fn step(&mut self) {
        self.shaking = self.shaking.saturating_sub(1);
        for bit in &mut self.bits {
            bit.x += bit.vx * STEP;
            bit.y += bit.vy * STEP;
            bit.vy += if bit.streak { 0.0 } else { GRAVITY * STEP };
            bit.steps_left -= 1;
        }
        self.bits.retain(|bit| bit.steps_left > 0);
        for label in &mut self.labels {
            label.y -= 0.4;
            label.steps_left -= 1;
        }
        self.labels.retain(|label| label.steps_left > 0);
    }

    pub fn active(&self) -> bool {
        self.shaking > 0 || !self.bits.is_empty() || !self.labels.is_empty()
    }

    /// How far the shaking moves the field.
    pub fn offset(&self) -> i32 {
        let size = self.shaking.div_ceil(5) as i32;
        if self.shaking / 2 % 2 == 0 { size } else { -size }
    }

    pub fn draw(&self, canvas: &mut Canvas, theme: &Theme) {
        for bit in &self.bits {
            let (w, h) = match bit.steps_left {
                _ if bit.streak => (12, 1),
                21.. => (3, 3),
                11.. => (2, 2),
                _ => (1, 1),
            };
            let color = bit.ink.color(theme, bit.steps_left < 14);
            canvas.fill(bit.x as i32, bit.y as i32, w, h, color);
        }
        for label in &self.labels {
            let color = label.ink.color(theme, label.steps_left < 12);
            let (x, y) = (label.x as i32, label.y as i32);
            // Seen only over the blocks, where the text would be lost without it.
            canvas.fill(x - 1, y + 1, text_width(label.text) + 2, 9, theme.background);
            canvas.text(x, y, label.text, color);
        }
    }
}

/// The last positions of a ball, the newest first.
pub struct Trail([(f32, f32); 7]);

impl Trail {
    pub fn new(x: f32, y: f32) -> Self {
        Trail([(x, y); 7])
    }

    pub fn push(&mut self, x: f32, y: f32) {
        self.0.rotate_right(1);
        self.0[0] = (x, y);
    }

    /// Gets longer on its own when the ball gets faster.
    pub fn draw(&self, canvas: &mut Canvas, theme: &Theme) {
        for (age, size) in [(2, 4), (4, 3), (6, 2)] {
            let (x, y) = self.0[age];
            let inset = (BALL as i32 - size) / 2;
            canvas.fill(x.round() as i32 + inset, y.round() as i32 + inset, size, size, theme.muted);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_ends_and_the_number_of_squares_is_limited() {
        let mut effects = Effects::new(1);
        assert!(!effects.active());
        for _ in 0..100 {
            effects.burst((10.0, 10.0), 20, (0.0, 0.0), Ink::White);
            effects.rush(20);
            effects.label((10.0, 10.0), "+1", Ink::White);
            effects.shake();
        }
        assert_eq!((effects.bits.len(), effects.labels.len()), (MAX_BITS, MAX_LABELS));
        (0..60).for_each(|_| effects.step());
        assert!(!effects.active());
        assert_eq!(effects.offset(), 0);

        effects.disable();
        effects.burst((10.0, 10.0), 20, (0.0, 0.0), Ink::White);
        effects.rush(20);
        effects.label((10.0, 10.0), "+1", Ink::White);
        effects.shake();
        assert!(!effects.active());
    }
}
