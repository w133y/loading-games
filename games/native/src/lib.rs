//! Native half of Loading Games: a window of its own, on a thread of its own, so the game
//! stays smooth while Minecraft is busy loading.

mod bricks;
mod canvas;
mod font;
mod fx;
mod game;
mod glass;
mod os;
mod panel;
mod pong;
mod runner;
mod scores;
mod sprites;
mod theme;
mod window;

use std::fs::File;
use std::io::Write;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use jni::EnvUnowned;
use jni::errors::LogErrorAndDefault;
use jni::objects::{JClass, JIntArray, JObjectArray, JString};
use jni::sys::{jboolean, jfloat, jint};

/// What the title screen asks for after the loading.
pub enum Request {
    /// Open the panel, or close it if it is open.
    Toggle,
    Hide,
}

/// Everything the Java side tells the window thread.
#[derive(Default)]
pub struct Shared {
    pub progress: f32,
    /// What the loading screen says, see Progress.java.
    pub status: [String; 2],
    pub changed: bool,
    pub finish: Option<i32>,
    pub request: Option<Request>,
    /// The game is about to close its window.
    pub closing: bool,
    /// When the game has gone full screen or back because of a key in the panel.
    switched: Option<Instant>,
}

impl Shared {
    /// There is nothing to wait for.
    pub fn is_over(&self) -> bool {
        self.finish.is_some() || self.closing
    }
}

pub struct Link {
    shared: Mutex<Shared>,
    pub waker: os::Waker,
    /// The window thread is running, so the panel can be opened again.
    alive: AtomicBool,
    /// The panel can be seen.
    open: AtomicBool,
    /// The player wants the game to go full screen or back.
    full_screen: AtomicBool,
}

impl Link {
    pub fn set_open(&self, open: bool) {
        self.open.store(open, Ordering::Relaxed);
    }

    /// Twice before the game gets to it is the same as never.
    pub fn switch_full_screen(&self) {
        self.full_screen.fetch_xor(true, Ordering::Relaxed);
    }

    /// The game does it right after this has returned true.
    fn take_full_screen(&self) -> bool {
        let switches = self.full_screen.swap(false, Ordering::Relaxed);
        if switches {
            self.lock().switched = Some(Instant::now());
        }
        switches
    }

    /// The window of the game gets the keyboard from the system, not from the player.
    pub fn is_switching(&self) -> bool {
        self.lock().switched.is_some_and(|at| at.elapsed() < SWITCH)
    }

    pub fn lock(&self) -> MutexGuard<'_, Shared> {
        self.shared.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn update(&self, change: impl FnOnce(&mut Shared)) {
        change(&mut self.lock());
        self.waker.wake();
    }
}

static LINK: OnceLock<Link> = OnceLock::new();

/// How long the game waits for the end of the panel when its window closes.
const LAST_WORDS: Duration = Duration::from_secs(1);

/// How long a window may need to go full screen or back. On macOS this is an animation.
const SWITCH: Duration = Duration::from_secs(3);

/// `loadinggames/latest.log` in the game folder. Failing to write it is never an error.
pub struct Log {
    file: Option<File>,
    start: Instant,
}

impl Log {
    pub fn line(&mut self, text: &str) {
        if let Some(file) = &mut self.file {
            let _ = writeln!(file, "[{:8.3}] {text}", self.start.elapsed().as_secs_f32());
        }
    }
}

pub struct Options {
    pub data_dir: PathBuf,
    /// Pictures of a modpack author.
    pub theme_dir: PathBuf,
    pub screen: window::Screen,
    pub black_scheme: bool,
    /// See `Theme::new`.
    pub colors: [Option<u32>; 4],
    /// Without it only the game itself is drawn over the loading screen.
    pub background: bool,
    pub names: [String; scores::GAMES],
    /// Numbers of the games in the order of the button, `first_game` is one of them.
    pub games: Vec<usize>,
    pub first_game: usize,
    pub max_fps: u32,
    pub effects: bool,
    /// Wait behind the icon on the title screen after the loading.
    pub reopen: bool,
}

fn start(options: Options) {
    let Some(waker) = os::Waker::new() else { return };
    let link = Link {
        shared: Mutex::default(),
        waker,
        alive: AtomicBool::new(true),
        open: AtomicBool::new(true),
        full_screen: AtomicBool::new(false),
    };
    if LINK.set(link).is_err() {
        return; // Already started.
    }
    let Some(link) = LINK.get() else { return };
    let mut log =
        Log { file: File::create(options.data_dir.join("latest.log")).ok(), start: Instant::now() };
    let body = move || {
        // The JVM must survive any bug in here.
        let run = AssertUnwindSafe(|| window::run(link, &options, &mut log));
        let result = catch_unwind(run);
        link.set_open(false);
        link.alive.store(false, Ordering::Release);
        let problem = match result {
            Ok(Ok(())) => return,
            Ok(Err(error)) => error,
            Err(panic) => match (panic.downcast_ref::<&str>(), panic.downcast_ref::<String>()) {
                (Some(text), _) => format!("panic: {text}"),
                (_, Some(text)) => format!("panic: {text}"),
                _ => "panic".to_string(),
            },
        };
        log.line(&format!("Panel closed because of an error: {problem}"));
    };
    let _ = std::thread::Builder::new().name("loadinggames".into()).spawn(body);
}

// `_1` is how JNI spells the underscore in the package name com.w1z4r_d.loadinggames.games.

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_w1z4r_1d_loadinggames_games_Native_start<'a>(
    mut env: EnvUnowned<'a>,
    _class: JClass<'a>,
    data_dir: JString<'a>,
    theme_dir: JString<'a>,
    screen: JIntArray<'a>,
    color_scheme: jint,
    colors: JIntArray<'a>,
    background: jboolean,
    names: JObjectArray<'a, JString<'a>>,
    games: JIntArray<'a>,
    first_game: jint,
    max_fps: jint,
    effects: jboolean,
    reopen: jboolean,
) {
    env.with_env(|env| -> jni::errors::Result<()> {
        let data_dir = PathBuf::from(data_dir.try_to_string(env)?);
        let theme_dir = PathBuf::from(theme_dir.try_to_string(env)?);
        let mut place = [0; 12];
        screen.get_region(env, 0, &mut place)?;
        let mut given = [-1; 4];
        colors.get_region(env, 0, &mut given)?;
        let mut numbers = vec![0; games.len(env)?];
        games.get_region(env, 0, &mut numbers)?;
        start(Options {
            data_dir,
            theme_dir,
            screen: window::Screen::new(place),
            black_scheme: color_scheme == 1,
            colors: given.map(|color| u32::try_from(color).ok()),
            background,
            names: [names.get_element(env, 0)?, names.get_element(env, 1)?, names.get_element(env, 2)?]
                .map(|name| name.try_to_string(env).unwrap_or_default()),
            games: numbers.into_iter().map(|number| number as usize).collect(),
            first_game: first_game as usize,
            max_fps: max_fps as u32,
            effects,
            reopen,
        });
        Ok(())
    })
    .resolve::<LogErrorAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_w1z4r_1d_loadinggames_games_Native_progress<'a>(
    mut env: EnvUnowned<'a>,
    _class: JClass<'a>,
    value: jfloat,
    main: JString<'a>,
    detail: JString<'a>,
) {
    env.with_env(|env| -> jni::errors::Result<()> {
        let status = [main.try_to_string(env)?, detail.try_to_string(env)?];
        if let Some(link) = LINK.get() {
            link.update(|shared| {
                shared.progress = value;
                shared.status = status;
                shared.changed = true;
            });
        }
        Ok(())
    })
    .resolve::<LogErrorAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_w1z4r_1d_loadinggames_games_Native_finish<'a>(
    mut env: EnvUnowned<'a>,
    _class: JClass<'a>,
    reason: jint,
) {
    env.with_env(|_| -> jni::errors::Result<()> {
        if let Some(link) = LINK.get() {
            link.update(|shared| shared.finish = Some(reason));
        }
        Ok(())
    })
    .resolve::<LogErrorAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_w1z4r_1d_loadinggames_games_Native_toggle<'a>(
    env: EnvUnowned<'a>,
    _class: JClass<'a>,
) {
    // Right away, so that isOpen never says "closed" to somebody who has just asked to open it.
    if let Some(link) = LINK.get() {
        link.set_open(true);
    }
    request(env, Request::Toggle);
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_w1z4r_1d_loadinggames_games_Native_hide<'a>(
    env: EnvUnowned<'a>,
    _class: JClass<'a>,
) {
    request(env, Request::Hide);
}

fn request(mut env: EnvUnowned, request: Request) {
    env.with_env(|_| -> jni::errors::Result<()> {
        if let Some(link) = LINK.get() {
            link.update(|shared| shared.request = Some(request));
        }
        Ok(())
    })
    .resolve::<LogErrorAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_w1z4r_1d_loadinggames_games_Native_windowShown<'a>(
    mut env: EnvUnowned<'a>,
    _class: JClass<'a>,
) {
    env.with_env(|_| -> jni::errors::Result<()> {
        os::window_shown();
        Ok(())
    })
    .resolve::<LogErrorAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_w1z4r_1d_loadinggames_games_Native_windowCloses<'a>(
    mut env: EnvUnowned<'a>,
    _class: JClass<'a>,
) {
    env.with_env(|_| -> jni::errors::Result<()> {
        if os::window_closes() && let Some(link) = LINK.get() {
            link.update(|shared| shared.closing = true);
            let start = Instant::now();
            while link.alive.load(Ordering::Acquire) && start.elapsed() < LAST_WORDS {
                std::thread::sleep(Duration::from_millis(1));
            }
        }
        Ok(())
    })
    .resolve::<LogErrorAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_w1z4r_1d_loadinggames_games_Native_takesKeysOfGame<'a>(
    _env: EnvUnowned<'a>,
    _class: JClass<'a>,
) -> jboolean {
    os::takes_keys_of_game()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_w1z4r_1d_loadinggames_games_Native_switchesFullScreen<'a>(
    _env: EnvUnowned<'a>,
    _class: JClass<'a>,
) -> jboolean {
    LINK.get().is_some_and(Link::take_full_screen)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_w1z4r_1d_loadinggames_games_Native_isAlive<'a>(
    _env: EnvUnowned<'a>,
    _class: JClass<'a>,
) -> jboolean {
    LINK.get().is_some_and(|link| link.alive.load(Ordering::Relaxed))
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_w1z4r_1d_loadinggames_games_Native_isOpen<'a>(
    _env: EnvUnowned<'a>,
    _class: JClass<'a>,
) -> jboolean {
    LINK.get().is_some_and(|link| link.open.load(Ordering::Relaxed))
}
