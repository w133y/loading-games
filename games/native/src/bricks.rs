//! Bricks: an endless wall slowly moves to the paddle. Break it before it reaches the line.

use crate::canvas::Canvas;
use crate::fx::{Effects, Ink, Trail};
use crate::game::*;
use crate::sprites::{GEM_W, draw_gem};
use crate::theme::Theme;

const PADDLE_H: f32 = 34.0;
const BLOCK: f32 = 16.0;
const ROWS: usize = (FIELD_H / BLOCK) as usize;
/// Enough to cover the field from the losing line to the right edge.
const COLUMNS: usize = 18;
const START_SPEED: f32 = 180.0;
/// Less than in the other games: the wall leaves less and less room.
const TOP_PACE: std::ops::Range<f32> = 1.8..2.4;
const WALL_START: f32 = 216.0;
const WALL_SPEED: f32 = 1.1;
const WALL_ACCELERATION: f32 = 0.022;
const WALL_MAX_SPEED: f32 = 9.0;
const LINE: f32 = 64.0;
/// How long the neighbors of a block move after a hit.
const NUDGE: u8 = 6;
/// The line warns when the wall is this close.
const DANGER: f32 = 48.0;
const LEFT_HIT: f32 = PADDLE_X + PADDLE_W;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Block {
    Empty,
    Plain,
    /// Turns into a plain one after the first hit.
    Strong,
    Ore,
}

pub struct Bricks {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    paddle: f32,
    wall_x: f32,
    wall_speed: f32,
    columns: [[Block; ROWS]; COLUMNS],
    score: u32,
    rng: Rng,
    pace: Pace,
    effects: Effects,
    trail: Trail,
    kick: u8,
    /// The last block that was hit and the steps left.
    nudge: (usize, usize, u8),
    steps: u32,
    lost: bool,
}

impl Bricks {
    pub fn new(seed: u32) -> Self {
        let mut rng = Rng::new(seed);
        let columns = std::array::from_fn(|_| new_column(&mut rng));
        let (x, y) = (FIELD_W / 3.0, (FIELD_H - BALL) / 2.0);
        Bricks {
            pace: Pace::new(&mut rng, TOP_PACE),
            effects: Effects::new(seed),
            trail: Trail::new(x, y),
            kick: 0,
            nudge: (0, 0, 0),
            steps: 0,
            lost: false,
            x,
            y,
            // To the wall first, so nobody loses before looking at the field.
            vx: START_SPEED * 0.9,
            vy: START_SPEED * 0.4 * rng.signed(),
            paddle: FIELD_H / 2.0,
            wall_x: WALL_START,
            wall_speed: WALL_SPEED,
            columns,
            score: 0,
            rng,
        }
    }

    /// The block that overlaps the ball, the one closest to its center.
    fn touched(&self) -> Option<(usize, usize)> {
        let center = (self.x + BALL / 2.0, self.y + BALL / 2.0);
        let mut best = None;
        for x in [self.x, self.x + BALL - 0.01] {
            for y in [self.y, self.y + BALL - 0.01] {
                let (column, row) = (((x - self.wall_x) / BLOCK).floor(), (y / BLOCK).floor());
                if column < 0.0 || column >= COLUMNS as f32 || row < 0.0 || row >= ROWS as f32 {
                    continue;
                }
                let (c, r) = (column as usize, row as usize);
                if self.columns[c][r] == Block::Empty {
                    continue;
                }
                let dx = self.wall_x + (column + 0.5) * BLOCK - center.0;
                let dy = (row + 0.5) * BLOCK - center.1;
                let distance = dx * dx + dy * dy;
                if best.is_none_or(|(least, _)| distance < least) {
                    best = Some((distance, (c, r)));
                }
            }
        }
        best.map(|(_, block)| block)
    }

    fn hit(&mut self, (c, r): (usize, usize)) {
        let (left, points, ink) = match self.columns[c][r] {
            Block::Strong => (Block::Plain, 0, Ink::White),
            Block::Ore => (Block::Empty, 5, Ink::White),
            _ => (Block::Empty, 1, Ink::Muted),
        };
        self.columns[c][r] = left;
        self.score += points;
        self.nudge = (c, r, NUDGE);
        let center = (self.wall_x + (c as f32 + 0.5) * BLOCK, (r as f32 + 0.5) * BLOCK);
        let count = if points == 0 { 4 } else { 9 + points as usize };
        self.effects.burst(center, count, (-60.0, -40.0), ink);
        if points > 0 {
            self.pace.point(&mut self.rng, &mut self.effects);
            self.effects.label(center, if points == 5 { "+5" } else { "+1" }, Ink::White);
        }
        if points == 5 {
            self.effects.shake();
        }
    }

    fn lose(&mut self) -> Outcome {
        self.lost = true;
        self.effects.burst((self.x + 3.0, self.y + 3.0), 22, (40.0, -40.0), Ink::White);
        self.effects.shake();
        Outcome::Lost
    }

    fn move_wall(&mut self) {
        self.wall_speed = (self.wall_speed + WALL_ACCELERATION * STEP).min(WALL_MAX_SPEED);
        // A faster ball breaks more blocks, so the wall speeds up too, but less.
        self.wall_x -= self.wall_speed * self.pace.factor().sqrt() * STEP;
        while self.columns[0].iter().all(|block| *block == Block::Empty) {
            self.columns.rotate_left(1);
            self.columns[COLUMNS - 1] = new_column(&mut self.rng);
            self.wall_x += BLOCK;
        }
    }
}

fn new_column(rng: &mut Rng) -> [Block; ROWS] {
    std::array::from_fn(|_| match rng.unit() {
        ..0.72 => Block::Plain,
        ..0.90 => Block::Strong,
        _ => Block::Ore,
    })
}

impl Game for Bricks {
    fn step(&mut self, input: Input) -> Outcome {
        self.paddle = move_paddle(self.paddle, PADDLE_H, input);
        self.steps += 1;
        self.trail.push(self.x, self.y);
        self.kick = self.kick.saturating_sub(1);
        self.nudge.2 = self.nudge.2.saturating_sub(1);
        self.move_wall();
        if self.wall_x <= LINE {
            return self.lose();
        }

        // One axis at a time, so it is clear which side of a block was hit.
        self.x += self.vx * STEP;
        if let Some(block) = self.touched() {
            self.vx = -self.vx;
            self.x += self.vx * STEP;
            self.hit(block);
        }
        self.y += self.vy * STEP;
        if let Some(block) = self.touched() {
            self.vy = -self.vy;
            self.y += self.vy * STEP;
            self.hit(block);
        }
        if self.y < 0.0 {
            self.y = 0.0;
            self.vy = self.vy.abs();
        } else if self.y > FIELD_H - BALL {
            self.y = FIELD_H - BALL;
            self.vy = -self.vy.abs();
        }
        if self.x > FIELD_W - BALL {
            self.x = FIELD_W - BALL;
            self.vx = -self.vx.abs();
        }

        if self.vx < 0.0 && self.x <= LEFT_HIT {
            let offset = (self.y + BALL / 2.0 - self.paddle) / (PADDLE_H / 2.0 + BALL / 2.0);
            if offset.abs() > 1.0 {
                return self.lose();
            }
            let speed = START_SPEED * self.pace.factor();
            let angle = offset * 0.85 + self.rng.signed() * 0.15;
            (self.vx, self.vy) = (speed * angle.cos(), speed * angle.sin());
            self.x = LEFT_HIT;
            self.kick = KICK;
            let center = (self.x, self.y + BALL / 2.0);
            self.effects.burst(center, 6, (self.vx * 0.5, self.vy * 0.5 - 30.0), Ink::White);
        }
        Outcome::Playing
    }

    fn score(&self) -> u32 {
        self.score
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
        // Trembles when the wall comes close.
        let danger = self.wall_x < LINE + DANGER;
        let color = if danger { theme.foreground } else { theme.muted };
        draw_dashes(canvas, LINE as i32, color, |i| (danger && (self.steps as i32 / 6 + i) % 2 == 0) as i32);
        for (c, column) in self.columns.iter().enumerate() {
            let x = (self.wall_x + c as f32 * BLOCK).round() as i32;
            if x >= FIELD_W as i32 {
                break;
            }
            for (r, block) in column.iter().enumerate() {
                let (hit_c, hit_r, nudged) = self.nudge;
                let near = nudged > 0 && c.abs_diff(hit_c) <= 1 && r.abs_diff(hit_r) <= 1;
                let (x, y) = (x + 1 + 2 * near as i32, r as i32 * BLOCK as i32 + 1);
                match block {
                    Block::Empty => {}
                    Block::Plain => canvas.fill(x, y, 14, 14, theme.muted),
                    Block::Strong => canvas.fill(x, y, 14, 14, theme.foreground),
                    Block::Ore => draw_gem(canvas, theme, x + (14 - GEM_W) / 2, y),
                }
            }
        }
        draw_paddle(canvas, theme, PADDLE_X, self.paddle, PADDLE_H, (self.kick, -1));
        if !self.lost {
            self.trail.draw(canvas, theme);
            draw_ball(canvas, theme, self.x, self.y, self.kick);
        }
    }

    fn autopilot(&self) -> Input {
        let time = if self.vx < 0.0 { (LEFT_HIT - self.x) / self.vx } else { 0.0 };
        Input { mouse_y: Some(predict_y(self.y, self.vy, time)), ..Input::default() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn play(seed: u32, error: f32) -> (f32, u32) {
        let mut game = Bricks::new(seed);
        let mut rng = Rng::new(seed ^ 0x5A5A);
        let (mut miss, mut returning) = (0.0, false);
        for step in 0..600 * 60 {
            if returning != (game.vx < 0.0) {
                returning = !returning;
                miss = rng.signed() * error;
            }
            let mut input = game.autopilot();
            input.mouse_y = input.mouse_y.map(|y| y + miss);
            if game.step(input) == Outcome::Lost {
                return (step as f32 * STEP, game.score);
            }
        }
        (600.0, game.score)
    }

    #[test]
    fn a_steady_player_lasts_about_a_minute_and_a_half() {
        let runs = 200;
        let total: f32 = (0..runs).map(|seed| play(seed, 15.0).0).sum();
        let average = total / runs as f32;
        println!("bricks, steady player: {average:.1} s");
        assert!((60.0..130.0).contains(&average), "{average} s");
    }

    #[test]
    fn a_strong_block_needs_two_hits_and_ore_is_worth_five() {
        let mut game = Bricks::new(1);
        game.columns[0][0] = Block::Strong;
        game.columns[0][1] = Block::Ore;
        game.hit((0, 0));
        assert_eq!((game.columns[0][0], game.score), (Block::Plain, 0));
        game.hit((0, 0));
        assert_eq!((game.columns[0][0], game.score), (Block::Empty, 1));
        game.hit((0, 1));
        assert_eq!(game.score, 6);
    }

    #[test]
    fn the_wall_has_no_end() {
        let mut game = Bricks::new(2);
        for _ in 0..100 {
            game.columns[0] = [Block::Empty; ROWS];
            game.move_wall();
            assert!(game.wall_x + COLUMNS as f32 * BLOCK >= FIELD_W);
        }
    }

    #[test]
    fn the_wall_reaching_the_line_ends_the_run() {
        let mut game = Bricks::new(3);
        game.wall_x = LINE;
        assert_eq!(game.step(Input::default()), Outcome::Lost);
    }
}
