//! Runner: a chicken jockey runs on its own, the action flips gravity.

use crate::canvas::Canvas;
use crate::fx::{Effects, Ink};
use crate::game::*;
use crate::sprites::{GEM_H, JOCKEY_H, JOCKEY_W, draw_gem, draw_jockey};
use crate::theme::Theme;

const X: f32 = 54.0;
const W: f32 = JOCKEY_W as f32;
const H: f32 = JOCKEY_H as f32;
const CEILING: f32 = 22.0;
const FLOOR: f32 = 138.0;
const START_SPEED: f32 = 125.0;
/// A point of the pace is a passed obstacle here, about one in a second.
const TOP_PACE: std::ops::Range<f32> = 2.0..2.6;
/// How quickly the speed follows the pace, per step.
const EASING: f32 = 0.03;
const GRAVITY: f32 = 1500.0;
const WIDTHS: [f32; 3] = [10.0, 18.0, 26.0];
const HEIGHTS: [f32; 3] = [16.0, 24.0, 32.0];
const ORE_CHANCE: f32 = 0.45;
const ORE_SCORE: u32 = 10;
const ORE: f32 = GEM_H as f32;
const PIXELS_PER_POINT: f32 = 20.0;
/// A flip pressed in the air is remembered for this many steps.
const FLIP_MEMORY: u8 = 8;
/// Collisions forgive this many pixels on every side.
const FORGIVENESS: f32 = 1.0;

struct Obstacle {
    x: f32,
    w: f32,
    h: f32,
    top: bool,
    /// Distance from the obstacle and the side of the corridor.
    ore: Option<(f32, bool)>,
}

pub struct Runner {
    y: f32,
    vy: f32,
    /// Gravity points up.
    flipped: bool,
    flip_memory: u8,
    speed: f32,
    distance: f32,
    ores: u32,
    until_next: f32,
    obstacles: Vec<Obstacle>,
    steps: u32,
    rng: Rng,
    pace: Pace,
    effects: Effects,
    lost: bool,
}

impl Runner {
    pub fn new(seed: u32) -> Self {
        let mut rng = Rng::new(seed);
        Runner {
            pace: Pace::new(&mut rng, TOP_PACE),
            effects: Effects::new(seed),
            lost: false,
            y: FLOOR - H,
            vy: 0.0,
            flipped: false,
            flip_memory: 0,
            speed: START_SPEED,
            distance: 0.0,
            ores: 0,
            until_next: 0.0,
            obstacles: Vec::with_capacity(8),
            steps: 0,
            rng,
        }
    }

    fn grounded(&self) -> bool {
        self.y == if self.flipped { CEILING } else { FLOOR - H }
    }

    /// The point under the chicken when gravity points up or down.
    fn feet(&self, up: bool) -> (f32, f32) {
        (X + W / 2.0, if up { CEILING } else { FLOOR - 3.0 })
    }

    fn spawn(&mut self) {
        let rng = &mut self.rng;
        let mut pick = |from: &[f32; 3]| from[(rng.unit() * 3.0) as usize];
        let (w, h) = (pick(&WIDTHS), pick(&HEIGHTS));
        let gap = self.speed * (0.62 + 0.55 * rng.unit());
        let ore = (rng.unit() < ORE_CHANCE).then(|| (w + (gap - ORE) / 2.0, rng.unit() < 0.5));
        let top = rng.unit() < 0.5;
        self.obstacles.push(Obstacle { x: FIELD_W, w, h, top, ore });
        self.until_next += w + gap;
    }

    fn hits(&self, x: f32, y: f32, w: f32, h: f32) -> bool {
        let (left, right) = (X + FORGIVENESS, X + W - FORGIVENESS);
        let (top, bottom) = (self.y + FORGIVENESS, self.y + H - FORGIVENESS);
        left < x + w && x < right && top < y + h && y < bottom
    }

    /// `reaction` is how many seconds before an obstacle the player flips.
    fn player(&self, reaction: f32) -> Input {
        let ahead = |o: &&Obstacle| o.x + o.w > X;
        let danger = self.obstacles.iter().filter(ahead).find(|o| o.top == self.flipped);
        let near = danger.is_some_and(|o| o.x - (X + W) < self.speed * reaction);
        // Do not land on an obstacle of the other side that has not been passed yet.
        let blocked = self.obstacles.iter().filter(ahead).any(|o| {
            let arrival = (2.0 * (FLOOR - CEILING - H - o.h) / GRAVITY).sqrt();
            let landing = o.x - self.speed * arrival;
            o.top != self.flipped && landing < X + W + 2.0 && landing + o.w > X - 2.0
        });
        Input { action: self.grounded() && near && !blocked, ..Input::default() }
    }
}

impl Game for Runner {
    fn step(&mut self, input: Input) -> Outcome {
        self.steps += 1;
        self.speed += (START_SPEED * self.pace.factor() - self.speed) * EASING;
        let moved = self.speed * STEP;
        self.distance += moved;
        for o in &mut self.obstacles {
            o.x -= moved;
            if o.x + o.w < X && o.x + o.w + moved >= X {
                self.pace.point(&mut self.rng, &mut self.effects);
            }
        }
        self.obstacles.retain(|o| o.x + o.w + o.ore.map_or(0.0, |(at, _)| at + ORE) > 0.0);
        self.until_next -= moved;
        if self.until_next <= 0.0 {
            self.spawn();
        }

        self.flip_memory = if input.action { FLIP_MEMORY } else { self.flip_memory.saturating_sub(1) };
        if self.flip_memory > 0 && self.grounded() {
            self.flipped = !self.flipped;
            self.flip_memory = 0;
            // Feathers.
            let up = if self.flipped { 60.0 } else { -60.0 };
            self.effects.burst(self.feet(!self.flipped), 6, (-self.speed * 0.5, up), Ink::White);
        }
        let flying = !self.grounded();
        self.vy += if self.flipped { -GRAVITY } else { GRAVITY } * STEP;
        self.y += self.vy * STEP;
        if self.y <= CEILING || self.y >= FLOOR - H {
            self.y = self.y.clamp(CEILING, FLOOR - H);
            self.vy = 0.0;
            if flying && self.grounded() {
                self.effects.burst(self.feet(self.flipped), 6, (-self.speed * 0.4, 0.0), Ink::Muted);
            }
        }
        // The faster the run, the more lines in the air.
        if self.steps % 40 < ((self.pace.factor() - 1.2) * 10.0) as u32 && self.steps % 3 == 0 {
            self.effects.rush(1);
        }

        for i in 0..self.obstacles.len() {
            let o = &self.obstacles[i];
            let y = if o.top { CEILING } else { FLOOR - o.h };
            if self.hits(o.x, y, o.w, o.h) {
                self.lost = true;
                let center = (X + W / 2.0, self.y + H / 2.0);
                self.effects.burst(center, 18, (-30.0, -50.0), Ink::White);
                self.effects.burst(center, 12, (-30.0, -50.0), Ink::Muted);
                self.effects.shake();
                return Outcome::Lost;
            }
            if let Some((at, top)) = o.ore
                && self.hits(o.x + at, ore_y(top) - 2.0, ORE, ORE + 4.0)
            {
                self.ores += 1;
                let at = (o.x + at + ORE / 2.0, ore_y(top));
                self.effects.burst(at, 12, (40.0, -40.0), Ink::White);
                self.effects.label((at.0 + 10.0, at.1), "+10", Ink::White);
                self.obstacles[i].ore = None;
            }
        }
        Outcome::Playing
    }

    fn score(&self) -> u32 {
        (self.distance / PIXELS_PER_POINT) as u32 + self.ores * ORE_SCORE
    }

    fn pace(&self) -> f32 {
        self.pace.factor()
    }

    fn effects(&self) -> &Effects {
        &self.effects
    }

    fn effects_mut(&mut self) -> &mut Effects {
        &mut self.effects
    }

    fn draw(&self, canvas: &mut Canvas, theme: &Theme) {
        canvas.fill(0, CEILING as i32 - 2, FIELD_W as i32, 2, theme.muted);
        canvas.fill(0, FLOOR as i32, FIELD_W as i32, 2, theme.muted);
        for o in &self.obstacles {
            let y = if o.top { CEILING } else { FLOOR - o.h };
            canvas.fill(o.x.round() as i32, y as i32, o.w as i32, o.h as i32, theme.foreground);
            if let Some((at, top)) = o.ore {
                // Bobs like a dropped item.
                let bob = [0, 1, 2, 1][self.steps as usize / 9 % 4] - 1;
                draw_gem(canvas, theme, (o.x + at).round() as i32, ore_y(top) as i32 + bob);
            }
        }

        // Only feathers are left after a crash.
        if self.lost {
            return;
        }
        // In the air the legs move faster.
        let stride = self.steps / if self.grounded() { 6 } else { 3 } % 2;
        let y = self.y.round() as i32;
        draw_jockey(canvas, theme, X as i32, y, stride as usize, self.flipped);
    }

    fn autopilot(&self) -> Input {
        self.player(0.4)
    }
}

fn ore_y(top: bool) -> f32 {
    if top { CEILING + 4.0 } else { FLOOR - ORE - 4.0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_obstacle_is_impassable() {
        for reaction in [0.28, 0.4, 0.55] {
            for seed in 0..40 {
                let mut game = Runner::new(seed);
                for step in 0..180 * 60 {
                    let input = game.player(reaction);
                    let time = step as f32 * STEP;
                    assert_ne!(
                        game.step(input),
                        Outcome::Lost,
                        "seed {seed}, reaction {reaction}, {time:.1} s"
                    );
                }
                assert!(game.speed > START_SPEED * 1.95, "{}", game.speed);
            }
        }
    }

    #[test]
    fn idle_player_runs_into_something() {
        for seed in 0..40 {
            let mut game = Runner::new(seed);
            let lost = (0..60 * 60).any(|_| game.step(Input::default()) == Outcome::Lost);
            assert!(lost, "seed {seed}");
        }
    }

    #[test]
    fn a_flip_reaches_the_other_side_and_an_early_press_is_remembered() {
        let mut game = Runner::new(1);
        game.until_next = 1e9;
        let press = Input { action: true, ..Input::default() };
        game.step(press);
        (0..18).for_each(|_| assert_eq!(game.step(Input::default()), Outcome::Playing));
        assert!(game.flipped && !game.grounded());
        game.step(press);
        assert!(game.flipped);
        (0..60).for_each(|_| assert_eq!(game.step(Input::default()), Outcome::Playing));
        assert!(!game.flipped && game.grounded());
    }
}
