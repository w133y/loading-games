//! Ping Pong rules. No windowing or drawing here, so the balance can be tested with bots.
//!
//! The left paddle is the player, the right one is the AI. The hand of the AI is only so fast:
//! early in a run it is always in time, near triple speed it barely makes it, and a good shot into
//! a corner beats it. That is worth extra points and the run goes on.

use crate::canvas::Canvas;
use crate::fx::{Effects, Ink, Trail};
use crate::game::*;
use crate::theme::Theme;

const START_SPEED: f32 = 220.0;
const TOP_PACE: std::ops::Range<f32> = 2.0..3.0;
const START_PADDLE: f32 = 38.0;
const MIN_PADDLE: f32 = 18.0;
const PADDLE_LOSS: f32 = 0.9;
/// Of the hand of the AI, in pixels per second.
const AI_SPEED: f32 = 122.0;
const AI_CALM_SPEED: f32 = 75.0;
const AI_ACCELERATION: f32 = 1100.0;
/// The hand slows down this many seconds away from the place it goes to.
const AI_BRAKING: f32 = 0.1;
/// With less time to spare than this the AI stops playing around and runs.
const AI_SPARE: f32 = 0.12;
const GOAL: u32 = 5;
/// Steps that the ball waits in the middle before a serve.
const SERVE: u8 = 30;
/// How long the middle line swings after a hit.
const WAVE: u8 = 40;

/// Ball x (left edge) at the moment it touches a paddle.
const LEFT_HIT: f32 = PADDLE_X + PADDLE_W;
const RIGHT_HIT: f32 = FIELD_W - PADDLE_X - PADDLE_W - BALL;

pub struct Pong {
    /// Top left corner of the ball.
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    /// Center of the paddle of the player.
    left: f32,
    ai: Ai,
    /// How many times the player has returned the ball.
    returns: u32,
    goals: u32,
    serve: u8,
    rng: Rng,
    pace: Pace,
    effects: Effects,
    trail: Trail,
    /// Left and right paddle, see `KICK`.
    kicks: [u8; 2],
    wave: u8,
    lost: bool,
}

/// The right paddle. It should look like somebody is holding it: notices a shot a bit late, first
/// guesses where the ball goes, gains speed and brakes, can not stand still while waiting. All of
/// that takes only the time it has to spare, so it never costs the AI a ball.
struct Ai {
    /// Paddle center.
    y: f32,
    speed: f32,
    /// Where on its paddle it wants to catch the ball, -1..1.
    aim: f32,
    /// Steps until it notices the shot of the player.
    late: u8,
    /// How wrong the first guess is, in pixels for every second that is left.
    guess: f32,
    /// Where it walks while the ball is away, and steps until it changes its mind.
    stroll: f32,
    stroll_steps: u8,
    clock: u32,
    /// Steps left while it shakes its head over a missed ball.
    upset: u8,
}

impl Ai {
    const UPSET: u8 = 36;

    fn new() -> Self {
        Ai {
            y: FIELD_H / 2.0,
            speed: 0.0,
            aim: 0.0,
            late: 0,
            guess: 0.0,
            stroll: 0.0,
            stroll_steps: 0,
            clock: 0,
            upset: 0,
        }
    }

    /// The player has hit the ball and stands at `player`.
    fn plan(&mut self, rng: &mut Rng, player: f32, landing: f32, pace: f32) {
        self.late = ((6.0 + 10.0 * rng.unit()) / pace) as u8;
        self.guess = rng.signed() * 45.0;
        self.aim = if rng.unit() < 0.4 {
            // Away from the player: the ball flies down when it is caught below the center.
            let down = if (landing - player).abs() > 12.0 { landing > player } else { player < FIELD_H / 2.0 };
            (0.45 + 0.3 * rng.unit()) * if down { 1.0 } else { -1.0 }
        } else {
            rng.signed() * 0.7
        };
    }

    /// `ball` is the height of the ball now, `coming` is where and in how many seconds it arrives.
    fn step(&mut self, rng: &mut Rng, half: f32, ball: f32, coming: Option<(f32, f32)>) {
        self.clock += 1;
        self.upset = self.upset.saturating_sub(1);
        self.stroll_steps = self.stroll_steps.saturating_sub(1);
        if self.stroll_steps == 0 {
            self.stroll = rng.signed() * 13.0;
            self.stroll_steps = 14 + (rng.unit() * 30.0) as u8;
        }
        let bob = (self.clock as f32 * 0.22).sin() * 3.5;
        // Between shots it stays near the middle and watches the ball.
        let middle = FIELD_H / 2.0;
        let mut target = middle + (ball - middle) * 0.2 + self.stroll + bob;
        let mut limit = AI_CALM_SPEED;
        if let Some((landing, time)) = coming {
            self.late = self.late.saturating_sub(1);
            if (landing - self.y).abs() > AI_SPEED * (time - AI_SPARE) {
                (target, limit) = (landing, AI_SPEED);
            } else if self.late == 0 {
                // The guess gets better on the way and the hand calmer.
                let aimed = landing - self.aim * (half + BALL / 2.0);
                // There is still room to move at the edge.
                let guess = (aimed + self.guess * time).clamp(half + 3.0, FIELD_H - half - 3.0);
                (target, limit) = (guess + bob * (3.0 * time).min(1.0), AI_SPEED);
            }
        }
        let wanted = ((target - self.y) / AI_BRAKING).clamp(-limit, limit);
        let most = AI_ACCELERATION * STEP;
        self.speed += (wanted - self.speed).clamp(-most, most);
        self.y = (self.y + self.speed * STEP).clamp(half, FIELD_H - half);
    }

    fn draw(&self, canvas: &mut Canvas, theme: &Theme, height: f32, kick: u8) {
        let x = FIELD_W - PADDLE_X - PADDLE_W;
        // Shakes its head, faster at first.
        let shake = (self.upset as f32).powi(2) * 0.03;
        let y = self.y + shake.sin() * 4.0 * self.upset as f32 / Self::UPSET as f32;
        // A quick hand leaves a trail like the ball does.
        let trail = (self.speed.abs() / 28.0) as i32;
        if trail > 1 {
            let (top, bottom) = ((y - height / 2.0).round() as i32, (y + height / 2.0).round() as i32);
            let from = if self.speed > 0.0 { top - trail } else { bottom };
            canvas.fill(x as i32 + 1, from, PADDLE_W as i32 - 2, trail, theme.muted);
        }
        draw_paddle(canvas, theme, x, y, height, (kick, 1));
    }
}

impl Pong {
    pub fn new(seed: u32) -> Self {
        let mut rng = Rng::new(seed);
        let mut game = Pong {
            x: 0.0,
            y: 0.0,
            vx: 0.0,
            vy: 0.0,
            left: FIELD_H / 2.0,
            ai: Ai::new(),
            returns: 0,
            goals: 0,
            serve: 0,
            pace: Pace::new(&mut rng, TOP_PACE),
            rng,
            effects: Effects::new(seed),
            trail: Trail::new(0.0, 0.0),
            kicks: [0; 2],
            wave: 0,
            lost: false,
        };
        game.start_serve();
        game
    }

    /// The ball always goes to the player first.
    fn start_serve(&mut self) {
        (self.x, self.y) = ((FIELD_W - BALL) / 2.0, (FIELD_H - BALL) / 2.0);
        self.vx = -self.speed();
        self.vy = self.rng.signed() * self.speed() * 0.4;
        self.trail = Trail::new(self.x, self.y);
        self.serve = SERVE;
    }

    fn speed(&self) -> f32 {
        START_SPEED * self.pace.factor()
    }

    fn paddle_height(&self) -> f32 {
        (START_PADDLE - PADDLE_LOSS * self.returns as f32).max(MIN_PADDLE)
    }

    /// Ball center when it reaches the paddle it is flying to, and the seconds left until then.
    fn landing(&self) -> (f32, f32) {
        let goal = if self.vx < 0.0 { LEFT_HIT } else { RIGHT_HIT };
        let time = ((goal - self.x) / self.vx).max(0.0);
        (predict_y(self.y, self.vy, time), time)
    }

    /// Where a flawless player keeps the left paddle.
    fn best_position(&self) -> f32 {
        if self.vx < 0.0 { self.landing().0 } else { FIELD_H / 2.0 }
    }

    fn fly(&mut self) {
        self.x += self.vx * STEP;
        self.y += self.vy * STEP;
        if self.y < 0.0 {
            self.y = -self.y;
            self.vy = self.vy.abs();
            self.effects.burst((self.x + 3.0, 0.0), 3, (self.vx * 0.3, 40.0), Ink::Muted);
        } else if self.y > FIELD_H - BALL {
            self.y = 2.0 * (FIELD_H - BALL) - self.y;
            self.vy = -self.vy.abs();
            self.effects.burst((self.x + 3.0, FIELD_H - 2.0), 3, (self.vx * 0.3, -90.0), Ink::Muted);
        }
    }

    fn score_goal(&mut self) {
        self.goals += 1;
        self.pace.point(&mut self.rng, &mut self.effects);
        let center = (self.x, self.y + BALL / 2.0);
        self.effects.burst(center, 26, (-60.0, -50.0), Ink::White);
        self.effects.label((self.x - 24.0, self.y), "+5", Ink::White);
        self.effects.shake();
        if self.effects.enabled() {
            (self.wave, self.ai.upset) = (WAVE, Ai::UPSET);
        }
        self.start_serve();
    }
}

impl Game for Pong {
    fn step(&mut self, input: Input) -> Outcome {
        let height = self.paddle_height();
        let half = height / 2.0;
        self.left = move_paddle(self.left, height, input);
        let coming = (self.vx > 0.0).then(|| self.landing());
        self.ai.step(&mut self.rng, half, self.y + BALL / 2.0, coming);
        self.kicks = self.kicks.map(|kick| kick.saturating_sub(1));
        self.wave = self.wave.saturating_sub(1);
        if self.serve > 0 {
            self.serve -= 1;
            return Outcome::Playing;
        }
        self.trail.push(self.x, self.y);
        let to_left = self.vx < 0.0;
        let (goal, paddle) = if to_left { (LEFT_HIT, self.left) } else { (RIGHT_HIT, self.ai.y) };
        // Exact, because a fast ball moves half a paddle in one step.
        let (landing, time) = self.landing();
        if time > STEP {
            self.fly();
            return Outcome::Playing;
        }
        (self.x, self.y) = (goal, landing - BALL / 2.0);

        let offset = (self.y + BALL / 2.0 - paddle) / (half + BALL / 2.0);
        let center = (self.x + BALL / 2.0, self.y + BALL / 2.0);
        if offset.abs() > 1.0 && !to_left {
            self.score_goal();
            return Outcome::Playing;
        }
        if offset.abs() > 1.0 {
            self.effects.burst(center, 22, (-self.vx * 0.4, -40.0), Ink::White);
            self.effects.shake();
            // The AI is happy.
            self.effects.burst((RIGHT_HIT, self.ai.y), 10, (-30.0, -80.0), Ink::Muted);
            self.lost = true;
            return Outcome::Lost;
        }
        if to_left {
            self.returns += 1;
            self.pace.point(&mut self.rng, &mut self.effects);
            // Away from the path of the ball.
            let above = if self.vy > 0.0 { -10.0 } else { 14.0 };
            self.effects.label((self.x + 14.0, self.y + above), "+1", Ink::White);
        }
        let speed = self.speed();
        self.vx = if to_left { speed } else { -speed };
        // The hit point sets the angle; the random part keeps centered hits from looping forever.
        self.vy = speed * (offset * 0.6 + self.rng.signed() * 0.3);
        if to_left {
            let (landing, _) = self.landing();
            self.ai.plan(&mut self.rng, self.left, landing, self.pace.factor());
        }
        self.kicks[!to_left as usize] = KICK;
        self.wave = if self.effects.enabled() { WAVE } else { 0 };
        self.effects.burst(center, 7, (self.vx * 0.5, self.vy * 0.5 - 30.0), Ink::White);
        Outcome::Playing
    }

    fn score(&self) -> u32 {
        self.returns + self.goals * GOAL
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
        let strength = self.wave as f32 / WAVE as f32 * 4.0;
        draw_dashes(canvas, FIELD_W as i32 / 2 - 1, theme.muted, |i| {
            ((i as f32 * 0.9 + self.wave as f32 * 0.35).sin() * strength).round() as i32
        });
        let height = self.paddle_height();
        draw_paddle(canvas, theme, PADDLE_X, self.left, height, (self.kicks[0], -1));
        self.ai.draw(canvas, theme, height, self.kicks[1]);
        if !self.lost {
            self.trail.draw(canvas, theme);
            draw_ball(canvas, theme, self.x, self.y, self.kicks[0].max(self.kicks[1]));
        }
    }

    fn autopilot(&self) -> Input {
        Input { mouse_y: Some(self.best_position()), ..Input::default() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A player with a limited hand speed, a reaction time and an aiming error.
    fn play(seed: u32, speed: f32, reaction: usize, error: f32, max_seconds: usize) -> (f32, Pong) {
        let mut game = Pong::new(seed);
        let mut rng = Rng::new(seed ^ 0xABCD);
        let mut seen = [FIELD_H / 2.0; 32];
        let (mut hand, mut miss, mut returns) = (FIELD_H / 2.0, 0.0, 0);
        for step in 0..max_seconds * 60 {
            if game.returns != returns {
                returns = game.returns;
                miss = rng.signed() * error;
            }
            seen[step % 32] = game.best_position() + miss;
            let target = seen[(step + 32 - reaction) % 32];
            hand += (target - hand).clamp(-speed * STEP, speed * STEP);
            let input = Input { mouse_y: Some(hand), ..Input::default() };
            if game.step(input) == Outcome::Lost {
                return (step as f32 * STEP, game);
            }
        }
        (max_seconds as f32, game)
    }

    #[test]
    fn flawless_player_is_never_forced_to_lose() {
        for seed in 0..40 {
            let (seconds, game) = play(seed, 1e6, 0, 0.0, 180);
            assert_eq!(seconds, 180.0, "seed {seed} lost after {} returns", game.returns);
        }
    }

    #[test]
    fn average_player_lasts_about_a_minute() {
        let runs = 400;
        let (mut seconds, mut goals, mut pace) = (0.0, 0, 0.0);
        for seed in 0..runs {
            let (lasted, game) = play(seed, 420.0, 12, 13.0, 600);
            seconds += lasted / runs as f32;
            pace += game.pace() / runs as f32;
            goals += game.goals;
        }
        println!("average player: {seconds:.1} s, x{pace:.2} at the end, {goals} goals in {runs} runs");
        assert!((40.0..75.0).contains(&seconds), "{seconds} s");
    }

    /// How many of 100 well aimed shots beat the AI at this speed.
    fn beaten(pace: f32) -> u32 {
        let (mut shots, mut goals) = (0, 0);
        for seed in 0..60 {
            let mut game = Pong::new(seed);
            game.pace = Pace::fixed(pace);
            game.returns = 40;
            game.start_serve();
            for _ in 0..60 * 60 {
                // Catches the ball with the edge of the paddle and sends it to a corner.
                let edge = 0.85 * (game.paddle_height() + BALL) / 2.0;
                let y = game.best_position();
                let y = if y > FIELD_H / 2.0 { y - edge } else { y + edge };
                game.returns = 40;
                assert_eq!(game.step(Input { mouse_y: Some(y), ..Input::default() }), Outcome::Playing);
                shots += (game.kicks[0] == KICK) as u32;
            }
            goals += game.goals;
        }
        goals * 100 / shots
    }

    #[test]
    fn the_ai_can_be_beaten_only_at_high_speed() {
        let share = [1.0, 1.5, 2.0, 2.5, 3.0].map(beaten);
        println!("goals of 100 aimed shots at x1, x1.5, x2, x2.5, x3: {share:?}");
        assert_eq!(share[..2], [0, 0]);
        assert!(share[2] <= 3);
        assert!((20..35).contains(&share[4]));
    }

    /// Somebody who is waiting for a ball moves all the time, but does not tremble.
    #[test]
    fn the_ai_never_freezes_and_never_jumps() {
        for pace in [1.0, 2.0, 3.0] {
            let mut game = Pong::new(5);
            game.pace = Pace::fixed(pace);
            let (mut still, mut longest, mut turns) = (0, 0, 0);
            for _ in 0..60 * 60 {
                let (before, speed) = (game.ai.y, game.ai.speed);
                let input = Input { mouse_y: Some(game.best_position()), ..Input::default() };
                assert_eq!(game.step(input), Outcome::Playing);
                assert!((game.ai.y - before).abs() <= AI_SPEED * STEP + 0.01);
                still = if before.round() == game.ai.y.round() { still + 1 } else { 0 };
                longest = longest.max(still);
                turns += (speed * game.ai.speed < 0.0) as u32;
            }
            println!("x{pace}: stood still for {longest} steps at most, {turns} turns in a minute");
            assert!(longest < 30, "{longest} steps at x{pace}");
            assert!((60..400).contains(&turns), "{turns} turns at x{pace}");
        }
    }

    #[test]
    fn idle_player_loses_quickly() {
        for seed in 0..40 {
            let mut game = Pong::new(seed);
            let lost = (0..60 * 60).any(|_| game.step(Input::default()) == Outcome::Lost);
            assert!(lost, "seed {seed} survived a minute without input");
        }
    }

    #[test]
    fn speed_and_paddle_size_stop_at_their_limits() {
        let mut game = Pong::new(3);
        while game.returns < 80 {
            let input = Input { mouse_y: Some(game.best_position()), ..Input::default() };
            assert_eq!(game.step(input), Outcome::Playing);
        }
        assert!((START_SPEED * 2.0..=START_SPEED * 3.0).contains(&game.vx.abs()));
        assert_eq!(game.paddle_height(), MIN_PADDLE);
    }

    #[test]
    fn keys_move_the_paddle_and_the_field_edge_stops_it() {
        let mut game = Pong::new(1);
        game.step(Input { up: true, ..Input::default() });
        assert!(game.left < FIELD_H / 2.0);
        for _ in 0..60 {
            game.step(Input { up: true, ..Input::default() });
        }
        assert!(game.left >= MIN_PADDLE / 2.0 && game.left <= START_PADDLE / 2.0);
    }
}
