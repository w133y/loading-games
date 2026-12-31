//! What the panel shows and how it reacts to input. Knows nothing about Windows.

use crate::bricks::Bricks;
use crate::canvas::{Canvas, text_width};
use crate::fx::{Effects, Ink};
use crate::game::{Game, Input, Outcome};
use crate::pong::Pong;
use crate::runner::Runner;
use crate::scores::GAMES;
use crate::theme::Theme;

pub const WIDTH: i32 = 320;
/// At double scale exactly as much as fits between the texts of the NeoForge window.
pub const HEIGHT: i32 = TOP + FIELD + BOTTOM;
const TOP: i32 = 12;
const FIELD: i32 = crate::game::FIELD_H as i32;
const BOTTOM: i32 = 12;
const FIELD_END: i32 = TOP + FIELD;
const MARGIN: i32 = 6;
/// Every pixel of the result is this big.
const RESULT: i32 = 3;

const RECORD_BLINK: u8 = 60;
/// 150 ms, for a game that slides in.
const SLIDE: u8 = 9;
/// Icons grow, the result counts up. All of it takes this many steps.
const REVEAL: u8 = 48;
const HOP: u8 = 8;

/// A longer name of a game is cut: the score needs its place, too.
const LONGEST_NAME: usize = 24;

const CROWN: [&str; 7] = [
    "....#....",
    "#..###..#",
    "##.###.##",
    "#########",
    "#########",
    ".#######.",
    ".#######.",
];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Phase {
    Ready,
    Playing,
    Paused,
    Over,
}

pub struct Settings {
    pub theme: Theme,
    /// Without it the loading screen can be seen behind the game, together with everything it says
    /// about the loading. See glass.rs.
    pub background: bool,
    /// Names of all games, the only words of the panel itself. Everything else is a number or a
    /// picture.
    pub names: [String; GAMES],
    pub best: [u32; GAMES],
    pub seed: u32,
    /// Numbers of the games in the order of the button, `first` is one of them.
    pub games: Vec<usize>,
    pub first: usize,
    pub effects: bool,
    /// This game plays itself. Only for measuring, see tools/bench.py.
    pub autoplay: Option<usize>,
}

pub struct Panel {
    pub phase: Phase,
    pub best: [u32; GAMES],
    game: Box<dyn Game>,
    kind: usize,
    games: Vec<usize>,
    seed: u32,
    effects: bool,
    autoplay: bool,
    names: [String; GAMES],
    theme: Theme,
    /// Lies behind messages and the button. Without a background it is a color that glass.rs does not remove,
    /// although nobody can tell it from the background.
    plate: u32,

    up: bool,
    down: bool,
    mouse_y: Option<f32>,
    action: bool,
    hovered: bool,
    pressed: bool,

    /// 0..1, or negative when the total is unknown. None when the panel does not report it.
    progress: Option<f32>,
    /// What the loading screen says about it, two texts.
    status: [String; 2],

    /// Steps left while the number of a new record blinks.
    blinking: u8,
    is_record: bool,
    /// The record was already beaten in the middle of this run.
    beaten: bool,
    /// Steps left until the field has slid in.
    sliding: u8,
    /// Steps since the current message appeared, up to `REVEAL`.
    revealed: u8,
    /// Steps left while the score and the speed jump, and what they were before.
    hops: [u8; 2],
    last_score: u32,
    last_pace: u32,
    /// Squares that fly over the bottom row.
    confetti: Effects,
}

impl Panel {
    pub fn new(settings: Settings) -> Self {
        let kind = settings.autoplay.unwrap_or(settings.first).min(GAMES - 1);
        let mut confetti = Effects::new(settings.seed);
        if !settings.effects {
            confetti.disable();
        }
        Panel {
            phase: Phase::Ready,
            best: settings.best,
            game: new_game(kind, settings.seed, settings.effects),
            kind,
            games: settings.games,
            seed: settings.seed,
            effects: settings.effects,
            autoplay: settings.autoplay.is_some(),
            names: settings.names.map(|name| name.chars().take(LONGEST_NAME).collect()),
            plate: settings.theme.background ^ !settings.background as u32,
            theme: settings.theme,
            up: false,
            down: false,
            mouse_y: None,
            action: false,
            hovered: false,
            pressed: false,
            progress: settings.background.then_some(-1.0),
            status: Default::default(),
            blinking: 0,
            is_record: false,
            beaten: false,
            sliding: 0,
            revealed: 0,
            hops: [0; 2],
            last_score: 0,
            last_pace: 10,
            confetti,
        }
    }

    /// Changes when the picture has to be drawn again although no frames are running.
    pub fn look(&self) -> (Phase, usize, bool, bool) {
        (self.phase, self.kind, self.hovered, self.pressed)
    }

    pub fn background(&self) -> u32 {
        self.theme.background
    }

    /// Frames are needed only while this is true.
    pub fn animating(&self) -> bool {
        self.phase == Phase::Playing
            || self.revealed < REVEAL
            || self.blinking | self.sliding | self.hops[0] | self.hops[1] > 0
            || self.game.effects().active()
            || self.confetti.active()
    }

    pub fn set_progress(&mut self, value: f32, status: &[String; 2]) {
        if self.progress.is_some() {
            self.progress = Some(value);
            self.status.clone_from(status);
        }
    }

    /// The panel is opened from the title screen, there is no loading left to report.
    pub fn loading_done(&mut self) {
        self.progress = None;
        self.status = ["", "Esc"].map(String::from);
    }

    /// Click on the field or Space.
    pub fn action(&mut self) {
        match self.phase {
            Phase::Playing => self.action = true,
            Phase::Ready | Phase::Paused => self.phase = Phase::Playing,
            Phase::Over => {
                self.restart(self.kind);
                self.phase = Phase::Playing;
            }
        }
    }

    pub fn next_game(&mut self) {
        if self.games.len() < 2 {
            return;
        }
        self.settle();
        let place = self.games.iter().position(|kind| *kind == self.kind).unwrap_or(0);
        self.restart(self.games[(place + 1) % self.games.len()]);
        self.sliding = if self.effects { SLIDE } else { 0 };
    }

    fn restart(&mut self, kind: usize) {
        self.kind = kind;
        self.seed = self.seed.wrapping_add(1);
        self.game = new_game(kind, self.seed, self.effects);
        self.phase = Phase::Ready;
        self.action = false;
        self.blinking = 0;
        self.is_record = false;
        self.beaten = false;
        self.revealed = 0;
        (self.last_score, self.last_pace) = (0, 10);
    }

    /// The records to save, with the current run even if it is not finished.
    pub fn records(&self) -> [u32; GAMES] {
        let mut records = self.best;
        if !self.autoplay {
            records[self.kind] = records[self.kind].max(self.game.score());
        }
        records
    }

    /// Counts the score of the run. Returns true for a new record.
    fn settle(&mut self) -> bool {
        let records = self.records();
        std::mem::replace(&mut self.best, records) != records
    }

    pub fn hold(&mut self, up: Option<bool>, down: Option<bool>) {
        self.up = up.unwrap_or(self.up);
        self.down = down.unwrap_or(self.down);
    }

    /// Coordinates are in panel pixels.
    pub fn mouse_moved(&mut self, x: f32, y: f32) {
        self.mouse_y = Some(y - TOP as f32);
        self.hovered = self.on_button(x, y);
    }

    pub fn mouse_left(&mut self) {
        self.hovered = false;
        self.pressed = false;
    }

    pub fn mouse_down(&mut self, x: f32, y: f32) {
        self.mouse_moved(x, y);
        if self.hovered {
            self.pressed = true;
        } else {
            self.action();
        }
    }

    pub fn mouse_up(&mut self, x: f32, y: f32) {
        if std::mem::take(&mut self.pressed) && self.on_button(x, y) {
            self.next_game();
        }
    }

    pub fn focus_lost(&mut self) {
        self.up = false;
        self.down = false;
        if self.phase == Phase::Playing && !self.autoplay {
            self.show(Phase::Paused);
        }
    }

    fn show(&mut self, phase: Phase) {
        self.phase = phase;
        self.revealed = 0;
    }

    /// One 60th of a second.
    pub fn step(&mut self) {
        let [score_hop, pace_hop] = &mut self.hops;
        for timer in [&mut self.blinking, &mut self.sliding, score_hop, pace_hop] {
            *timer = timer.saturating_sub(1);
        }
        self.revealed = (self.revealed + 1).min(REVEAL);
        self.game.effects_mut().step();
        self.confetti.step();
        if self.phase != Phase::Playing {
            return;
        }
        let input = if self.autoplay {
            self.game.autopilot()
        } else {
            Input {
                up: self.up,
                down: self.down,
                mouse_y: self.mouse_y.take(),
                action: std::mem::take(&mut self.action),
            }
        };
        match self.game.step(input) {
            Outcome::Playing => self.watch_score(),
            Outcome::Lost if self.autoplay => self.action_after_loss(),
            Outcome::Lost => {
                self.is_record = self.settle();
                self.blinking = if self.is_record { RECORD_BLINK } else { 0 };
                self.show(Phase::Over);
            }
        }
    }

    /// The bottom row reacts to every point.
    fn watch_score(&mut self) {
        let score = self.game.score();
        let hop = if self.effects { HOP } else { 0 };
        // In Runner the score never stops growing, so only the tens count.
        if score != self.last_score && (self.kind != 1 || score / 10 != self.last_score / 10) {
            self.hops[0] = hop;
        }
        self.last_score = score;
        let pace = tenths(self.game.pace());
        if pace != self.last_pace {
            (self.last_pace, self.hops[1]) = (pace, hop);
        }
        let best = self.best[self.kind];
        if !self.beaten && best > 0 && score > best {
            self.beaten = true;
            self.blinking = RECORD_BLINK;
            self.confetti.burst((60.0, HEIGHT as f32 - 8.0), 16, (30.0, -120.0), Ink::White);
            self.confetti.burst((60.0, HEIGHT as f32 - 8.0), 12, (30.0, -140.0), Ink::Muted);
        }
    }

    fn action_after_loss(&mut self) {
        self.phase = Phase::Over;
        self.action();
    }

    /// Left edge and width of the button that switches games.
    fn button(&self) -> (i32, i32) {
        let width = text_width(&self.names[self.kind]) + 24;
        (WIDTH - width, width)
    }

    fn on_button(&self, x: f32, y: f32) -> bool {
        self.games.len() > 1
            && x >= self.button().0 as f32
            && x < WIDTH as f32
            && y >= FIELD_END as f32
            && y < HEIGHT as f32
    }

    pub fn draw(&self, canvas: &mut Canvas) {
        self.draw_field(canvas);
        self.draw_status(canvas);
        self.draw_bottom(canvas);
    }

    fn draw_field(&self, canvas: &mut Canvas) {
        canvas.fill(0, TOP, WIDTH, FIELD, self.theme.background);
        canvas.clip = TOP..FIELD_END;
        let slide = self.sliding as i32 * self.sliding as i32 * WIDTH / (SLIDE as i32).pow(2);
        let effects = self.game.effects();
        canvas.origin = (slide + effects.offset(), TOP);
        self.game.draw(canvas, &self.theme);
        effects.draw(canvas, &self.theme);
        canvas.origin = (0, 0);
        self.draw_message(canvas);
        canvas.clip = 0..HEIGHT;
    }

    fn draw_message(&self, canvas: &mut Canvas) {
        if self.phase == Phase::Playing {
            return;
        }
        // Nobody sees this rectangle, but no part of the game is left behind the message. It cuts
        // whole dashes and blocks, and leaves the tallest obstacles alone.
        let (left, right, height) = match self.kind {
            0 => (90, WIDTH - 90, 64),
            1 => (90, WIDTH - 90, 52),
            _ => (16, WIDTH, 64),
        };
        let (center, middle) = (WIDTH / 2, TOP + FIELD / 2);
        canvas.fill(left, middle - height / 2, right - left, height, self.theme.background);
        let plate = |canvas: &mut Canvas, width: i32, height: i32| {
            canvas.fill(center - width / 2, middle - height / 2, width, height, self.plate);
        };
        match self.phase {
            Phase::Playing => {}
            Phase::Ready => {
                plate(canvas, 32, 32);
                draw_play(canvas, self.theme.foreground, center, middle, self.revealed as i32 + 1);
            }
            Phase::Paused => {
                let height = (4 + 4 * self.revealed as i32).min(24);
                plate(canvas, 32, height + 12);
                canvas.fill(center - 10, middle - height / 2, 7, height, self.theme.foreground);
                canvas.fill(center + 3, middle - height / 2, 7, height, self.theme.foreground);
            }
            Phase::Over => {
                let mut digits = [0; 10];
                // Counts up to the result.
                let shown = self.game.score() * self.revealed.min(30) as u32 / 30;
                let result = number(shown, &mut digits);
                plate(canvas, text_width(result) * RESULT + 20, 62);
                // A new record blinks for a second and then stays.
                if self.blinking / 10 % 2 == 0 {
                    let x = center - text_width(result) * RESULT / 2;
                    canvas.big_text(x, middle - 17 - 2 * RESULT, result, RESULT, self.theme.foreground);
                }
                if self.is_record {
                    draw_crown(canvas, center - 5, middle - 26, self.theme.foreground);
                }
                draw_play(canvas, self.theme.foreground, center, middle + 17, self.revealed as i32 / 2 - 14);
            }
        }
    }

    /// Everything the loading screen says about the loading: both texts and the total below.
    fn draw_status(&self, canvas: &mut Canvas) {
        canvas.fill(0, 0, WIDTH, TOP, self.theme.background);
        let [main, detail] = &self.status;
        let fits = (WIDTH - 2 * MARGIN) / 6;
        let detail_length = (detail.chars().count() as i32).min(fits / 2);
        let main_space = if detail_length > 0 { fits - detail_length - 2 } else { fits };
        draw_cut(canvas, self.theme.foreground, MARGIN, main, main_space);
        draw_cut(canvas, self.theme.foreground, WIDTH - MARGIN - detail_length * 6 + 1, detail, detail_length);

        if let Some(progress) = self.progress {
            canvas.fill(0, TOP - 2, WIDTH, 2, self.theme.muted);
            let done = (progress.clamp(0.0, 1.0) * WIDTH as f32) as i32;
            canvas.fill(0, TOP - 2, done, 2, self.theme.foreground);
        }
    }

    fn draw_bottom(&self, canvas: &mut Canvas) {
        canvas.fill(0, FIELD_END, WIDTH, BOTTOM, self.theme.background);
        // Digits come from a stack buffer: this runs every frame and must not allocate.
        let mut digits = [0; 10];
        let score = self.game.score();
        let text = number(score, &mut digits);
        let [score_hop, pace_hop] = self.hops.map(|hop| hop.min(HOP - hop) as i32 / 2);
        canvas.text(MARGIN, FIELD_END - score_hop, text, self.theme.foreground);
        let mut x = MARGIN + text_width(text) + 14;
        draw_crown(canvas, x, FIELD_END + 2, self.theme.foreground);
        x += CROWN[0].len() as i32 + 5;
        let best = if self.autoplay { score } else { self.best[self.kind].max(score) };
        let best = number(best, &mut digits);
        if self.phase != Phase::Playing || self.blinking / 10 % 2 == 0 {
            canvas.text(x, FIELD_END, best, self.theme.foreground);
        }
        x += text_width(best) + 14;
        if self.last_pace > 10 {
            let [whole, part] = [self.last_pace / 10, self.last_pace % 10].map(|n| b'0' + n as u8);
            let pace = [b'x', whole, b'.', part];
            canvas.text(x, FIELD_END - pace_hop, std::str::from_utf8(&pace).unwrap_or(""), self.theme.foreground);
        }

        // The button is a line of text like everything else, it fills up under the mouse.
        let (left, width) = self.button();
        let (back, ink) = if self.hovered {
            (self.theme.foreground, self.theme.background)
        } else {
            (self.plate, self.theme.foreground)
        };
        let y = FIELD_END + (self.pressed && self.hovered) as i32;
        canvas.fill(left, y, width, BOTTOM, back);
        canvas.text(left + MARGIN, y, &self.names[self.kind], ink);
        if self.games.len() > 1 {
            canvas.text(WIDTH - 12, y, ">", ink);
        }
        self.confetti.draw(canvas, &self.theme);
    }
}

/// A triangle around the point `(x, middle)` that means "play", `columns` of it are visible yet.
fn draw_play(canvas: &mut Canvas, color: u32, x: i32, middle: i32, columns: i32) {
    for i in 0..columns.min(9) {
        canvas.fill(x - 8 + 2 * i, middle - 9 + i, 2, 18 - 2 * i, color);
    }
}

fn draw_crown(canvas: &mut Canvas, x: i32, y: i32, color: u32) {
    canvas.sprite(&CROWN, x, y, false, |pixel| (pixel == b'#').then_some(color));
}

/// Speed for the bottom row: 14 is "x1.4".
fn tenths(pace: f32) -> u32 {
    ((pace * 10.0) as u32).clamp(10, 99)
}

fn new_game(kind: usize, seed: u32, effects: bool) -> Box<dyn Game> {
    let mut game: Box<dyn Game> = match kind {
        0 => Box::new(Pong::new(seed)),
        1 => Box::new(Runner::new(seed)),
        _ => Box::new(Bricks::new(seed)),
    };
    if !effects {
        game.effects_mut().disable();
    }
    game
}

/// Text that is too long ends with "…" instead of being cut in the middle of a letter.
fn draw_cut(canvas: &mut Canvas, color: u32, x: i32, text: &str, max_chars: i32) {
    let max = max_chars.max(0) as usize;
    match text.char_indices().nth(max) {
        None => canvas.text(x, -1, text, color),
        Some(_) if max == 0 => {}
        Some(_) => {
            let end = text.char_indices().nth(max - 1).map_or(0, |(i, _)| i);
            canvas.text(x, -1, &text[..end], color);
            canvas.text(x + (max as i32 - 1) * 6, -1, "…", color);
        }
    }
}

fn number(mut value: u32, buffer: &mut [u8; 10]) -> &str {
    let mut start = buffer.len();
    loop {
        start -= 1;
        buffer[start] = b'0' + (value % 10) as u8;
        value /= 10;
        if value == 0 {
            break;
        }
    }
    std::str::from_utf8(&buffer[start..]).unwrap_or("")
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::theme::RED;

    fn names() -> [String; GAMES] {
        ["Ping Pong", "Runner", "Bricks"].map(String::from)
    }

    pub fn panel(kind: usize) -> Panel {
        let mut panel = Panel::new(Settings {
            theme: RED,
            background: true,
            names: names(),
            best: [0; GAMES],
            seed: 1,
            games: vec![0, 1, 2],
            first: 0,
            effects: true,
            autoplay: None,
        });
        (0..kind).for_each(|_| panel.next_game());
        run(&mut panel, 90);
        panel
    }

    pub fn autoplaying(kind: usize) -> Panel {
        Panel::new(Settings {
            theme: RED,
            background: true,
            names: names(),
            best: [0; GAMES],
            seed: 1,
            games: vec![0, 1, 2],
            first: 0,
            effects: true,
            autoplay: Some(kind),
        })
    }

    fn run(panel: &mut Panel, steps: usize) {
        (0..steps).for_each(|_| panel.step());
    }

    fn picture(panel: &Panel) -> Vec<u32> {
        let mut canvas = Canvas::new(WIDTH, HEIGHT);
        panel.draw(&mut canvas);
        canvas.pixels
    }

    #[test]
    fn losing_focus_pauses_and_action_resumes_the_same_run() {
        for kind in 0..GAMES {
            let mut panel = panel(kind);
            assert!(!panel.animating());
            panel.action();
            run(&mut panel, 30);
            panel.focus_lost();
            assert_eq!(panel.phase, Phase::Paused);
            run(&mut panel, 90);
            assert!(!panel.animating(), "a paused game needs no frames");
            let still = picture(&panel);
            run(&mut panel, 20);
            assert!(picture(&panel) == still);
            panel.action();
            assert!(panel.animating());
        }
    }

    #[test]
    fn a_lost_run_is_counted_once_and_restarts_from_zero() {
        for kind in 0..GAMES {
            let mut panel = panel(kind);
            panel.best[kind] = 0;
            panel.action();
            run(&mut panel, 60 * 120);
            assert_eq!(panel.phase, Phase::Over, "game {kind}");
            assert!(!panel.animating());
            assert_eq!(panel.best[kind], panel.game.score());
            panel.action();
            assert_eq!((panel.phase, panel.game.score()), (Phase::Playing, 0));
        }
    }

    #[test]
    fn the_button_switches_games_and_the_field_does_not() {
        let mut panel = panel(0);
        let y = FIELD_END as f32 + 5.0;
        for expected in [1, 2, 0] {
            panel.mouse_down(310.0, y);
            panel.mouse_up(310.0, y);
            assert_eq!((panel.kind, panel.phase), (expected, Phase::Ready));
        }
        // Released outside of the button: a change of mind.
        panel.mouse_down(310.0, y);
        panel.mouse_up(100.0, 50.0);
        assert_eq!((panel.kind, panel.phase), (0, Phase::Ready));
        panel.mouse_down(100.0, 50.0);
        assert_eq!((panel.kind, panel.phase), (0, Phase::Playing));
    }

    #[test]
    fn only_the_chosen_games_are_shown_and_effects_can_be_off() {
        let new = |games: Vec<usize>, first| {
            Panel::new(Settings {
                theme: RED,
                background: true,
                names: names(),
                best: [1; GAMES],
                seed: 1,
                games,
                first,
                effects: false,
                autoplay: None,
            })
        };
        let mut two = new(vec![2, 0], 0);
        let shown = [0; 3].map(|_| {
            two.next_game();
            two.kind
        });
        assert_eq!(shown, [2, 0, 2]);

        let mut one = new(vec![1], 1);
        one.mouse_down(310.0, FIELD_END as f32 + 5.0);
        assert_eq!((one.kind, one.phase), (1, Phase::Playing));
        one.next_game();
        assert_eq!((one.kind, one.phase), (1, Phase::Playing));
        while one.phase == Phase::Playing {
            one.step();
            assert!(!one.game.effects().active() && !one.confetti.active());
            assert_eq!(one.hops, [0; 2]);
        }
    }

    #[test]
    fn switching_games_keeps_the_record_of_the_interrupted_run() {
        let mut panel = panel(1);
        panel.action();
        run(&mut panel, 30);
        let score = panel.game.score();
        assert!(score > 0);
        panel.next_game();
        assert_eq!(panel.best, [0, score, 0]);
    }

    #[test]
    fn an_unfinished_run_is_saved_and_can_still_end_with_a_record() {
        let mut panel = panel(1);
        panel.action();
        run(&mut panel, 30);
        let saved = panel.records();
        assert_eq!(saved, [0, panel.game.score(), 0]);
        run(&mut panel, 60 * 120);
        assert_eq!(panel.phase, Phase::Over);
        assert!(panel.is_record);
    }

    #[test]
    fn any_status_text_can_be_drawn() {
        let mut panel = panel(0);
        let long = "Завантаження модів ".repeat(9);
        for status in [["", ""], ["a", "b"], ["", &long], [&long, ""], [&long, &long]] {
            for progress in [-1.0, 0.0, 0.5, 7.0, f32::NAN] {
                panel.set_progress(progress, &status.map(String::from));
                picture(&panel);
            }
        }
    }

    #[test]
    fn numbers_and_button_fit_the_panel() {
        let mut panel = panel(0);
        for name in ["Ping Pong", "Пінг-понг", &"Щ".repeat(90)] {
            panel.names[0] = name.chars().take(LONGEST_NAME).collect();
            // Two five-digit numbers, the crown and the speed have to fit next to the button.
            let left = MARGIN + 29 + 14 + 9 + 5 + 29 + 14 + 23;
            assert!(left < panel.button().0, "{name}");
        }
    }

    #[test]
    fn numbers_are_formatted() {
        let mut buffer = [0; 10];
        assert_eq!(number(0, &mut buffer), "0");
        assert_eq!(number(1204, &mut buffer), "1204");
        assert_eq!(number(u32::MAX, &mut buffer), "4294967295");
    }
}
