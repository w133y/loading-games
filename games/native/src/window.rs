//! The panel over the game window: finds its place, follows the game, reacts to input, paces frames.

use std::ops::Range;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

use crate::canvas::Canvas;
use crate::os::{self, Cycles, Event, Game, GameState, Key, Shell};
use crate::panel::{HEIGHT, Panel, Settings, WIDTH};
use crate::scores::GAMES;
use crate::theme::Theme;
use crate::{Link, Log, Options, Request, scores};

const FIND_INTERVAL: Duration = Duration::from_millis(50);
/// The rules move this much at once, however often the panel is drawn.
const STEP: Duration = Duration::from_nanos(1_000_000_000 / 60);
/// After a longer gap the game continues from where it was instead of catching up.
const MAX_CATCH_UP: u32 = 6;
/// NeoForge 26 closes its own window before Minecraft shows another one at the same place. The
/// panel stays there for so long.
const REPLACE: Duration = Duration::from_secs(2);
/// How long it may take to find the window after a click on the icon. On macOS the game itself looks
/// for it, between two frames.
const REOPEN: Duration = Duration::from_secs(2);
/// The second click of a double click on the icon does not close the panel again. With SDL on X11 the
/// game even takes a very short click for two.
const DOUBLE_CLICK: Duration = Duration::from_millis(300);
/// A new window needs a moment to get the keyboard, which then goes back to the panel.
const SETTLE: Duration = Duration::from_millis(500);

/// The loading screen below the panel, see LoadingScreen.java. The launcher describes it, so
/// nothing in this module depends on the version of the game or on its mod loader.
pub struct Screen {
    size: (f32, f32),
    free: Area,
    covered: Area,
    /// Both have the same background, so over the finished screen the panel just turns into what is
    /// below. Over a half transparent one it would be a solid box, so it has to be gone before.
    fade: Duration,
    search: Duration,
}

struct Area {
    x: Range<f32>,
    y: Range<f32>,
}

impl Screen {
    pub fn new(numbers: [i32; 12]) -> Self {
        let [fade, search] = [numbers[10], numbers[11]].map(|number| number.max(1) as u64);
        let n = numbers.map(|number| number as f32);
        Screen {
            size: (n[0].max(1.0), n[1].max(1.0)),
            free: Area { x: n[2]..n[4], y: n[3]..n[5] },
            covered: Area { x: n[6]..n[8], y: n[7]..n[9] },
            fade: Duration::from_millis(fade),
            search: Duration::from_secs(search),
        }
    }
}

const FIRST_FADE: Duration = Duration::from_millis(350);
const QUICK_FADE: Duration = Duration::from_millis(150);

/// Everything is in physical pixels.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Layout {
    /// The panel window inside the client area of the game.
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    /// The picture inside the panel window. The rest is painted as the game background.
    pub picture_x: i32,
    pub picture_y: i32,
    pub scale: i32,
}

/// `covers` tells whether the panel hides the logo and the bars or lets them be seen.
fn layout(screen: &Screen, width: i32, height: i32, covers: bool) -> Layout {
    let (w, h) = (width as f32, height as f32);
    let Screen { size, free, covered, .. } = screen;
    let fit = (w / size.0).min(h / size.1);
    let (left, top) = ((w - size.0 * fit) / 2.0, (h - size.1 * fit) / 2.0);
    let (free_w, free_h) = ((free.x.end - free.x.start) * fit, (free.y.end - free.y.start) * fit);
    let scale = (free_w / WIDTH as f32).min(free_h / HEIGHT as f32).floor().max(1.0);
    let (picture_w, picture_h) = (WIDTH as f32 * scale, HEIGHT as f32 * scale);

    // In the middle, or further to a side if there is something on the other one.
    let x = ((w - picture_w) / 2.0).max(left + free.x.start * fit);
    let x = x.min(left + free.x.end * fit - picture_w).max(0.0).floor();
    let y = top + free.y.start * fit + (free_h - picture_h) / 2.0;
    let y = y.min(h - picture_h).max(0.0).floor();
    if !covers {
        let [x, y, w, h] = [x, y, picture_w, picture_h].map(|size| size as i32);
        return Layout { x, y, w, h, picture_x: 0, picture_y: 0, scale: scale as i32 };
    }

    // The covered area may be bigger than the window.
    let x0 = x.min((left + covered.x.start * fit).floor().max(0.0));
    let y0 = y.min((top + covered.y.start * fit).floor().max(0.0));
    let x1 = (x + picture_w).max((left + covered.x.end * fit).ceil().min(w));
    let y1 = (y + picture_h).max((top + covered.y.end * fit).ceil().min(h));
    Layout {
        x: x0 as i32,
        y: y0 as i32,
        w: (x1 - x0) as i32,
        h: (y1 - y0) as i32,
        picture_x: (x - x0) as i32,
        picture_y: (y - y0) as i32,
        scale: scale as i32,
    }
}

/// How smooth the games were, written to the log when the panel closes.
#[derive(Default)]
struct Stats {
    frames: u32,
    long_frames: u32,
    longest: Duration,
    /// How much later than it has to the thread gets to a frame.
    waking: Times,
    drawing: Times,
    playing: Share,
    idle: Share,
    /// Start of the current stretch of playing or idling.
    since: Option<(Instant, Cycles)>,
}

#[derive(Default)]
struct Times {
    count: u32,
    sum: Duration,
    longest: Duration,
}

impl Times {
    fn add(&mut self, time: Duration) {
        self.count += 1;
        self.sum += time;
        self.longest = self.longest.max(time);
    }

    fn describe(&self) -> String {
        let ms = |time: Duration| time.as_secs_f32() * 1000.0;
        format!("{:.1} ms (at most {:.1})", ms(self.sum / self.count.max(1)), ms(self.longest))
    }
}

#[derive(Default)]
struct Share {
    time: Duration,
    cycles: Cycles,
}

impl Share {
    /// A share of a very short stretch would mean nothing.
    fn describe(&self) -> String {
        if self.time < Duration::from_millis(300) {
            "-".into()
        } else {
            format!("{:.2}%", self.cycles.share())
        }
    }
}

impl Stats {
    /// Ends the current stretch and starts the next one.
    fn switch(&mut self, was_playing: bool) {
        let now = (Instant::now(), os::cycles());
        if let Some(start) = self.since.replace(now) {
            let share = if was_playing { &mut self.playing } else { &mut self.idle };
            share.time += now.0 - start.0;
            share.cycles.add_since(start.1, now.1);
        }
    }

    fn describe(&self, reason: &str, inputs: &os::Inputs) -> String {
        format!(
            "Closed: {reason}. {} frames, {} late, longest {:.1} ms, waking {}, drawing {}, CPU of \
             one core while playing {}, while not playing {}, {} inputs, slowest {} ms",
            self.frames,
            self.long_frames,
            self.longest.as_secs_f32() * 1000.0,
            self.waking.describe(),
            self.drawing.describe(),
            self.playing.describe(),
            self.idle.describe(),
            inputs.count,
            inputs.slowest_ms,
        )
    }
}

fn wait_for_game(link: &Link, timeout: Duration) -> Option<Game> {
    let start = Instant::now();
    while start.elapsed() < timeout && !link.lock().is_over() {
        if let Some(game) = os::find_game() {
            return Some(game);
        }
        os::pause(FIND_INTERVAL);
    }
    None
}

struct Window<'a> {
    screen: &'a Screen,
    shell: Shell,
    layout: Layout,
    canvas: Canvas,
    /// The area around the picture has to be painted again.
    repaint: bool,
    panel: Panel,
    /// Since when there is no game window, while another one is expected.
    lost: Option<Instant>,
    /// When the game has got another window.
    replaced: Option<Instant>,
}

impl Window<'_> {
    /// Follows the game window. Returns false when it no longer exists.
    fn follow(&mut self) -> bool {
        match self.shell.game_state() {
            GameState::Gone => return false,
            GameState::Minimized => self.shell.hide(),
            // Not even the smallest picture fits. It comes back together with the place for it.
            GameState::Open(width, height) if width < WIDTH || height < HEIGHT => {
                self.panel.focus_lost();
                self.shell.hide();
            }
            GameState::Open(width, height) => {
                let new = layout(self.screen, width, height, self.shell.has_background());
                // The system asks to paint an ordinary window again, but not one with transparency.
                self.repaint |= new.scale != self.layout.scale;
                self.layout = new;
                self.shell.place(&new);
            }
        }
        true
    }

    /// The game window is gone. Looks for a new one and returns false when there will be none.
    fn find_again(&mut self, since: Instant) -> bool {
        if let Some(game) = os::find_game() {
            self.lost = None;
            self.replaced = Some(Instant::now());
            self.repaint = true;
            return self.open(game);
        }
        if since.elapsed() > REPLACE {
            self.shell.hide();
        }
        since.elapsed() < self.screen.search
    }

    /// Nobody has chosen the new window of the game instead of the panel.
    fn settling(&self) -> bool {
        self.lost.is_some() || self.replaced.is_some_and(|at| at.elapsed() < SETTLE)
    }

    fn draw(&mut self) {
        self.panel.draw(&mut self.canvas);
        let repaint = std::mem::take(&mut self.repaint);
        self.shell.draw(&self.canvas, &self.layout, self.panel.background(), repaint);
    }

    /// Window coordinates to panel pixels.
    fn to_panel(&self, x: i32, y: i32) -> (f32, f32) {
        let Layout { picture_x, picture_y, scale, .. } = self.layout;
        ((x - picture_x) as f32 / scale as f32, (y - picture_y) as f32 / scale as f32)
    }

    fn set_opacity(&mut self, opacity: f32) {
        self.repaint |= self.shell.set_opacity(opacity);
    }

    /// Returns false when the game window no longer exists.
    fn open(&mut self, game: Game) -> bool {
        self.shell.attach(game);
        let exists = self.follow();
        self.shell.foreground_changed(true);
        exists
    }

    /// The run waits, paused, until the panel is opened again.
    fn close(&mut self) {
        self.shell.detach();
        self.panel.focus_lost();
        self.shell.return_keyboard();
        self.shell.hide();
    }
}

struct Records {
    file: PathBuf,
    saved: [u32; GAMES],
}

impl Records {
    fn save(&mut self, records: [u32; GAMES], log: &mut Log) {
        if records == self.saved {
            return;
        }
        match scores::save(&self.file, &records) {
            Ok(()) => self.saved = records,
            Err(error) => log.line(&format!("Could not save the records: {error}")),
        }
    }
}

pub fn run(link: &Link, options: &Options, log: &mut Log) -> Result<(), String> {
    os::prepare_thread();
    let Some(game) = wait_for_game(link, options.screen.search) else {
        log.line("The game window did not appear, nothing to do");
        return Ok(());
    };

    let mut theme = Theme::new(options.black_scheme, options.colors);
    let shell = Shell::new(game, options.background, theme.background)?;
    for problem in theme.load_pictures(&options.theme_dir) {
        log.line(&format!("Theme: {problem}"));
    }
    let autoplay = std::env::var("LOADINGGAMES_AUTOPLAY").ok().and_then(|game| game.parse().ok());
    let file = options.data_dir.join("scores.json");
    let mut records = Records { saved: scores::load(&file), file };
    let time = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default();
    let mut window = Window {
        screen: &options.screen,
        layout: Layout::default(),
        canvas: Canvas::new(WIDTH, HEIGHT),
        repaint: true,
        panel: Panel::new(Settings {
            theme,
            background: shell.has_background(),
            names: options.names.clone(),
            best: records.saved,
            seed: time.as_millis() as u32,
            games: options.games.clone(),
            first: options.first_game,
            effects: options.effects,
            autoplay,
        }),
        shell,
        lost: None,
        replaced: None,
    };

    window.set_opacity(0.0);
    window.open(game);
    log.line(&format!("Panel is open, scale {}", window.layout.scale));
    if autoplay.is_some() {
        window.panel.action();
    }

    let result = message_loop(link, options, &mut window, &mut records, log);
    window.close();
    records.save(window.panel.records(), log);
    result
}

/// What happens when a fade is over.
#[derive(Clone, Copy, PartialEq)]
enum Then {
    Stay,
    Hide,
    /// The window is not needed any more.
    Quit,
}

/// The panel appears or disappears.
#[derive(Clone, Copy)]
struct Fade {
    start: Instant,
    length: Duration,
    then: Then,
    reason: &'static str,
}

impl Fade {
    fn new(length: Duration, then: Then, reason: &'static str) -> Option<Self> {
        Some(Fade { start: Instant::now(), length, then, reason })
    }

    fn quick(then: Then, reason: &'static str) -> Option<Self> {
        Self::new(QUICK_FADE, then, reason)
    }

    /// 0..1, slow at both ends.
    fn done(&self, now: Instant) -> f32 {
        let passed = now.saturating_duration_since(self.start);
        let part = (passed.as_secs_f32() / self.length.as_secs_f32()).min(1.0);
        part * part * (3.0 - 2.0 * part)
    }

    /// A disappearing panel stands still, so nothing is lost while it can not be seen well.
    fn freezes(&self) -> bool {
        self.then != Then::Stay
    }
}

/// Returns when the panel can not be opened any more.
fn message_loop(
    link: &Link,
    options: &Options,
    window: &mut Window,
    records: &mut Records,
    log: &mut Log,
) -> Result<(), String> {
    let mut events = Vec::with_capacity(64);
    // Frames and steps sit on fixed grids, `grid + n * frame`, so timer delays do not add up.
    let frame = STEP.max(Duration::from_secs(1) / options.max_fps.max(1));
    let mut grid = Instant::now();
    let mut next_frame = grid;
    let mut steps = 0u32;
    let mut last_frame = grid;
    let mut was_animating = false;
    let mut visible = true;
    let mut opened = grid;
    let mut loading = true;
    let mut fade = Fade::new(FIRST_FADE, Then::Stay, "");
    let mut stats = Stats::default();
    stats.switch(false);

    loop {
        let animating = visible && (window.panel.animating() || fade.is_some());
        if animating != was_animating {
            stats.switch(was_animating);
            if animating {
                grid = Instant::now();
                (last_frame, steps, next_frame) = (grid, 0, grid + frame);
            }
            was_animating = animating;
        }

        let search = window.lost.map(|_| Instant::now() + FIND_INTERVAL);
        let deadline = match (animating.then_some(next_frame), search) {
            (Some(frame), Some(search)) => Some(frame.min(search)),
            (frame, search) => frame.or(search),
        };
        window.shell.wait(&link.waker, deadline, &mut events)?;

        let mut redraw = false;
        let mut request = None;
        {
            let mut shared = link.lock();
            if shared.closing {
                return Ok(());
            }
            if shared.changed {
                shared.changed = false;
                window.panel.set_progress(shared.progress, &shared.status);
                redraw = true;
            }
            let finish = shared.finish.take();
            loading &= finish.is_none();
            match finish {
                Some(0) if visible => {
                    let then = if options.reopen { Then::Hide } else { Then::Quit };
                    fade = Fade::new(options.screen.fade, then, "loading finished");
                }
                Some(0) if options.reopen => {}
                None => {}
                Some(_) if visible => fade = Fade::quick(Then::Quit, "loading failed"),
                Some(_) => return Ok(()),
            }
            std::mem::swap(&mut request, &mut shared.request);
        }
        let closing = fade.is_some_and(|fade| fade.then != Then::Stay);
        match request {
            Some(Request::Toggle) if !visible => {
                window.panel.loading_done();
                // There are buttons below the panel, a game between them could not be played.
                window.shell.bring_background();
                window.set_opacity(0.0);
                window.shell.wait_for_release();
                // The game may have replaced its window while the panel was hidden.
                let game = wait_for_game(link, REOPEN);
                if !game.is_some_and(|game| window.open(game)) {
                    log.line("The game window is not there any more");
                    return Ok(());
                }
                window.shell.take_keyboard();
                window.shell.inputs = Default::default();
                stats = Stats::default();
                stats.switch(false);
                visible = true;
                opened = Instant::now();
                link.set_open(true);
                log.line("Opened from the title screen");
                fade = Fade::quick(Then::Stay, "");
                redraw = true;
            }
            Some(Request::Toggle) if opened.elapsed() < DOUBLE_CLICK => {}
            Some(_) if visible && !closing => {
                fade = Fade::quick(Then::Hide, "closed from the title screen");
            }
            _ => {}
        }

        let (mut game_changed, mut foreground) = (false, false);
        let before = window.panel.look();
        for event in events.drain(..) {
            match event {
                Event::Redraw => (redraw, window.repaint) = (true, true),
                Event::GameChanged => game_changed = true,
                Event::Foreground => foreground = true,
                Event::FocusLost if window.settling() => {}
                Event::FocusLost => window.panel.focus_lost(),
                Event::MouseLeft => window.panel.mouse_left(),
                // Not a key of the panel, but the game does not get it while the panel has the keyboard.
                Event::Key(Key::FullScreen, true) => link.switch_full_screen(),
                _ if fade.is_some_and(|fade| fade.freezes()) => {}
                Event::Mouse(x, y) => {
                    let (x, y) = window.to_panel(x, y);
                    window.panel.mouse_moved(x, y);
                }
                Event::Press(x, y) => {
                    let (x, y) = window.to_panel(x, y);
                    window.panel.mouse_down(x, y);
                }
                Event::Release(x, y) => {
                    let (x, y) = window.to_panel(x, y);
                    window.panel.mouse_up(x, y);
                }
                Event::Key(Key::Close, true) => {
                    fade = Fade::quick(Then::Hide, "closed by the player");
                }
                Event::Key(Key::Up, down) => window.panel.hold(Some(down), None),
                Event::Key(Key::Down, down) => window.panel.hold(None, Some(down)),
                Event::Key(Key::Action, true) => window.panel.action(),
                Event::Key(Key::Next, true) => window.panel.next_game(),
                Event::Key(..) => {}
            }
        }
        if !visible {
            continue;
        }
        let exists = if let Some(since) = window.lost {
            let open = window.find_again(since);
            if window.lost.is_none() {
                log.line(&format!("The game has another window, {:.1} s later", since.elapsed().as_secs_f32()));
            }
            open
        } else if game_changed && !window.follow() {
            window.lost = loading.then(Instant::now);
            loading
        } else {
            true
        };
        if !exists {
            log.line(&stats.describe("the game window is gone", &window.shell.inputs));
            return Ok(());
        }
        redraw |= window.repaint || window.panel.look() != before;
        if foreground {
            window.shell.foreground_changed(window.settling() || link.is_switching());
        } else if game_changed {
            // A game that goes full screen puts itself above the panel.
            window.shell.restack();
        }

        let now = Instant::now();
        if animating && now >= next_frame {
            stats.waking.add(now - next_frame);
            let due = ((now - grid).as_nanos() / STEP.as_nanos()) as u32;
            let behind = due.saturating_sub(steps);
            if !fade.is_some_and(|fade| fade.freezes()) {
                for _ in 0..behind.min(MAX_CATCH_UP) {
                    window.panel.step();
                }
            }
            steps = due;
            if behind > 0 {
                let gap = now - last_frame;
                last_frame = now;
                stats.frames += 1;
                stats.long_frames += (gap > 2 * frame) as u32;
                stats.longest = stats.longest.max(gap);
                redraw = true;
            }
            if let Some(current) = fade {
                let Fade { then, reason, .. } = current;
                let done = current.done(now);
                window.set_opacity(if then == Then::Stay { done } else { 1.0 - done });
                redraw = true;
                if done >= 1.0 {
                    fade = None;
                    if then != Then::Stay {
                        visible = false;
                        link.set_open(false);
                        window.close();
                        records.save(window.panel.records(), log);
                        stats.switch(true);
                        log.line(&stats.describe(reason, &window.shell.inputs));
                    }
                    if then == Then::Quit {
                        return Ok(());
                    }
                }
            }
            let frames = ((now - grid).as_nanos() / frame.as_nanos()) as u32;
            next_frame = grid + frame * (frames + 1);
        }
        if redraw && visible {
            let start = Instant::now();
            window.draw();
            stats.drawing.add(start.elapsed());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Width, height, free and covered areas. The first one is the loading screen of NeoForge; the
    /// others have their free place in the middle, at the left and at the right, and the last one
    /// has nothing to cover.
    const SCREENS: [[i32; 12]; 4] = [
        [854, 480, 8, 55, 690, 424, 170, 95, 685, 348, 900, 10],
        [640, 360, 0, 40, 640, 360, 200, 100, 440, 300, 500, 60],
        [1000, 500, 300, 20, 1000, 480, 400, 60, 900, 400, 900, 10],
        [480, 270, 0, 0, 480, 270, 240, 135, 240, 135, 1, 1],
    ];
    const SIZES: [(i32, i32); 9] = [
        (854, 480), (1280, 720), (1920, 1017), (2560, 1377), (3840, 2097), (1200, 650), (800, 1200),
        (3440, 1377), (1000, 600),
    ];

    /// An area of the loading screen in the pixels of the window: left, top, right, bottom.
    fn place(screen: &Screen, (w, h): (i32, i32), area: &Area) -> [f32; 4] {
        let (w, h) = (w as f32, h as f32);
        let fit = (w / screen.size.0).min(h / screen.size.1);
        let (left, top) = ((w - screen.size.0 * fit) / 2.0, (h - screen.size.1 * fit) / 2.0);
        let (x, y) = (&area.x, &area.y);
        [left + x.start * fit, top + y.start * fit, left + x.end * fit, top + y.end * fit]
    }

    #[test]
    fn default_window_gets_double_scale() {
        let screen = Screen::new(SCREENS[0]);
        let expected =
            Layout { x: 50, y: 55, w: 640, h: 368, picture_x: 0, picture_y: 0, scale: 2 };
        assert_eq!(layout(&screen, 854, 480, true), expected);
        // Without the background the window is just the picture.
        let [whole, bare] = [true, false].map(|covers| layout(&screen, 3440, 1377, covers));
        assert_eq!((bare.x, bare.y), (whole.x + whole.picture_x, whole.y + whole.picture_y));
        assert_eq!((bare.w, bare.h), (WIDTH * whole.scale, HEIGHT * whole.scale));
    }

    /// Fabric has nothing in its loading screen that could stay visible.
    #[test]
    fn a_covered_area_without_limits_is_the_whole_window() {
        let screen = Screen::new([854, 480, 8, 8, 846, 472, -5000, -5000, 5000, 5000, 900, 10]);
        for (width, height) in SIZES {
            let p = layout(&screen, width, height, true);
            assert_eq!((p.x, p.y, p.w, p.h), (0, 0, width, height));
            assert_eq!(p.picture_x, (width - WIDTH * p.scale) / 2);
            assert!((p.picture_y - (height - HEIGHT * p.scale) / 2).abs() <= 1, "{p:?}");
        }
    }

    #[test]
    fn everything_outside_of_the_free_area_stays_visible() {
        for numbers in SCREENS {
            let screen = Screen::new(numbers);
            for size in SIZES {
                let p = layout(&screen, size.0, size.1, true);
                let [left, top, right, bottom] = place(&screen, size, &screen.free);
                if p.scale == 1 && (right - left < WIDTH as f32 || bottom - top < HEIGHT as f32) {
                    continue; // Does not fit at all.
                }
                // One pixel for rounding.
                assert!(p.x as f32 >= left - 1.0 && p.y as f32 >= top - 1.0, "{size:?} {p:?}");
                assert!((p.x + p.w) as f32 <= right + 1.0, "{numbers:?} {size:?} {p:?}");
                assert!((p.y + p.h) as f32 <= bottom + 1.0, "{numbers:?} {size:?} {p:?}");
            }
        }
    }

    #[test]
    fn the_covered_area_is_covered_and_the_picture_is_inside() {
        for numbers in SCREENS {
            let screen = Screen::new(numbers);
            for size in SIZES {
                let p = layout(&screen, size.0, size.1, true);
                let [left, top, right, bottom] = place(&screen, size, &screen.covered);
                assert!(p.x as f32 <= left && p.y as f32 <= top, "{numbers:?} {size:?} {p:?}");
                assert!((p.x + p.w) as f32 >= right, "{numbers:?} {size:?} {p:?}");
                assert!((p.y + p.h) as f32 >= bottom, "{numbers:?} {size:?} {p:?}");
                assert!(p.picture_x >= 0 && p.picture_y >= 0, "{numbers:?} {size:?} {p:?}");
                assert!(p.picture_x + WIDTH * p.scale <= p.w, "{numbers:?} {size:?} {p:?}");
                assert!(p.picture_y + HEIGHT * p.scale <= p.h, "{numbers:?} {size:?} {p:?}");
            }
        }
    }
}
