//! What all minigames share. Rules run in fixed steps and know nothing about windows.

use std::ops::Range;

use crate::canvas::Canvas;
use crate::fx::Effects;
use crate::theme::Theme;

pub const FIELD_W: f32 = 320.0;
pub const FIELD_H: f32 = 160.0;
pub const STEP: f32 = 1.0 / 60.0;

#[derive(Clone, Copy, Default)]
pub struct Input {
    pub up: bool,
    pub down: bool,
    /// Field coordinate, set only when the mouse has moved since the last step.
    pub mouse_y: Option<f32>,
    /// Click or Space, set for one step.
    pub action: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Outcome {
    Playing,
    Lost,
}

pub trait Game {
    fn step(&mut self, input: Input) -> Outcome;
    fn score(&self) -> u32;
    /// How many times faster than at the start.
    fn pace(&self) -> f32;
    fn effects(&self) -> &Effects;
    fn effects_mut(&mut self) -> &mut Effects;
    /// The canvas is already moved and clipped to the field.
    fn draw(&self, canvas: &mut Canvas, theme: &Theme);
    /// Input of a very good player: for tests and for measuring the load time.
    fn autopilot(&self) -> Input;
}

pub struct Rng(u32);

impl Rng {
    pub fn new(seed: u32) -> Self {
        Rng(seed.wrapping_mul(0x9E37_79B9) | 1)
    }

    /// Uniform in 0..1.
    pub fn unit(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 >> 8) as f32 / (1 << 24) as f32
    }

    /// Uniform in -1..1.
    pub fn signed(&mut self) -> f32 {
        self.unit() * 2.0 - 1.0
    }
}

/// The growing speed of a run. Every point adds a random bit until the top speed is reached, and
/// both the top and the way to it are different in every run.
pub struct Pace {
    factor: f32,
    top: f32,
    /// Average for one point.
    gain: f32,
}

impl Pace {
    pub fn new(rng: &mut Rng, tops: Range<f32>) -> Self {
        let top = tops.start + (tops.end - tops.start) * rng.unit();
        let points = 25.0 + 25.0 * rng.unit();
        Pace { factor: 1.0, top, gain: (top - 1.0) / points }
    }

    #[cfg(test)]
    pub fn fixed(factor: f32) -> Self {
        Pace { factor, top: factor, gain: 0.0 }
    }

    pub fn point(&mut self, rng: &mut Rng, effects: &mut Effects) {
        let before = self.factor;
        self.factor = (before + self.gain * 2.0 * rng.unit()).min(self.top);
        if (before * 2.0).floor() < (self.factor * 2.0).floor() {
            effects.rush(18);
        }
    }

    pub fn factor(&self) -> f32 {
        self.factor
    }
}

pub const BALL: f32 = 6.0;
pub const PADDLE_W: f32 = 4.0;
pub const PADDLE_X: f32 = 8.0;
const KEY_SPEED: f32 = 260.0;

/// Moves a paddle center by keys or mouse and keeps the paddle inside the field.
pub fn move_paddle(center: f32, height: f32, input: Input) -> f32 {
    let direction = input.down as i32 - input.up as i32;
    let center = input.mouse_y.unwrap_or(center) + direction as f32 * KEY_SPEED * STEP;
    center.clamp(height / 2.0, FIELD_H - height / 2.0)
}

/// Where the ball center will be after `time`, with bounces from the top and the bottom.
pub fn predict_y(y: f32, vy: f32, time: f32) -> f32 {
    let span = FIELD_H - BALL;
    let folded = (y + vy * time).rem_euclid(2.0 * span);
    (if folded > span { 2.0 * span - folded } else { folded }) + BALL / 2.0
}

/// Steps that a paddle and the ball need to recover from a hit.
pub const KICK: u8 = 9;

/// `kick` counts down from `KICK` after a hit, `away` is the direction from the field.
pub fn draw_paddle(
    canvas: &mut Canvas,
    theme: &Theme,
    x: f32,
    center: f32,
    height: f32,
    (kick, away): (u8, i32),
) {
    let (x, y) = (x as i32 + away * (kick as i32 + 2) / 4, (center - height / 2.0).round() as i32);
    let (w, h) = (PADDLE_W as i32, height.round() as i32);
    if kick > 0 {
        canvas.fill(x - 1, y - 2, w + 2, h + 4, theme.muted);
    }
    canvas.fill(x, y, w, h, theme.foreground);
}

/// A dashed line. `shift` moves every dash sideways.
pub fn draw_dashes(canvas: &mut Canvas, x: i32, color: u32, shift: impl Fn(i32) -> i32) {
    for (i, y) in (4..FIELD_H as i32).step_by(16).enumerate() {
        canvas.fill(x + shift(i as i32), y, 2, 8, color);
    }
}

/// The ball is flat for a moment after a paddle has hit it.
pub fn draw_ball(canvas: &mut Canvas, theme: &Theme, x: f32, y: f32, kick: u8) {
    let flat = (kick > KICK - 4) as i32;
    let size = BALL as i32;
    let (x, y) = (x.round() as i32 + flat, y.round() as i32 - flat);
    canvas.fill(x, y, size - 2 * flat, size + 2 * flat, theme.foreground);
}
