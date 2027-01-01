//! Everything that the panel needs from the operating system: its window, the window of the game,
//! input and time. What is done with them is in window.rs, the same for all systems.

#[cfg_attr(windows, path = "os/windows.rs")]
#[cfg_attr(target_os = "linux", path = "os/linux.rs")]
#[cfg_attr(target_os = "macos", path = "os/macos.rs")]
mod system;

pub use system::{
    Game, Shell, Waker, cycles, find_game, pause, prepare_thread, takes_keys_of_game,
    window_closes, window_shown,
};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Key {
    Up,
    Down,
    Action,
    Next,
    Close,
    FullScreen,
}

/// Places are in pixels of the panel window.
#[derive(Debug)]
pub enum Event {
    /// The picture has been lost.
    #[cfg_attr(target_os = "macos", expect(dead_code, reason = "the system keeps the picture"))]
    Redraw,
    /// True when the key goes down.
    Key(Key, bool),
    Mouse(i32, i32),
    MouseLeft,
    Press(i32, i32),
    Release(i32, i32),
    FocusLost,
    /// The game window moved, was resized, minimized, restored or destroyed.
    GameChanged,
    /// The player has switched to another window.
    Foreground,
}

pub enum GameState {
    Gone,
    Minimized,
    /// Width and height of the picture inside the window.
    Open(i32, i32),
}

/// All the time that passed and how much of it the panel thread was running, in any units.
#[derive(Clone, Copy, Default)]
pub struct Cycles {
    pub all: u64,
    pub thread: u64,
}

impl Cycles {
    pub fn add_since(&mut self, start: Cycles, now: Cycles) {
        self.all += now.all - start.all;
        self.thread += now.thread - start.thread;
    }

    /// Percent of one core.
    pub fn share(&self) -> f64 {
        self.thread as f64 / self.all.max(1) as f64 * 100.0
    }
}

/// How quickly key presses and clicks have reached the panel.
#[derive(Default)]
pub struct Inputs {
    pub count: u32,
    pub slowest_ms: u32,
}

impl Inputs {
    pub fn add(&mut self, delay_ms: u32) {
        self.count += 1;
        self.slowest_ms = self.slowest_ms.max(delay_ms);
    }
}
