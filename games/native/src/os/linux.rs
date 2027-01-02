//! Up to 1.21.11 Minecraft always uses X11. Newer versions use Wayland where it is good enough.

mod wayland;
mod x11;

use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::time::Instant;

use rustix::event::{EventfdFlags, PollFd, PollFlags, Timespec, eventfd, poll};
use rustix::time::{ClockId, clock_gettime};

use super::{Cycles, Event, GameState, Inputs};
use crate::canvas::Canvas;
use crate::panel::{HEIGHT, WIDTH};
use crate::window::Layout;

pub use std::thread::sleep as pause;
pub use wayland::{takes_keys_of_game, window_closes, window_shown};

/// Wakes the panel thread up.
pub struct Waker(OwnedFd);

impl Waker {
    pub fn new() -> Option<Self> {
        eventfd(0, EventfdFlags::CLOEXEC | EventfdFlags::NONBLOCK).ok().map(Waker)
    }

    pub fn wake(&self) {
        let _ = rustix::io::write(&self.0, &1u64.to_ne_bytes());
    }
}

/// Only root may raise the priority of a thread, and Linux wakes a mostly sleeping one in time.
pub fn prepare_thread() {}

pub fn cycles() -> Cycles {
    let nanoseconds = |clock| {
        let time = clock_gettime(clock);
        time.tv_sec as u64 * 1_000_000_000 + time.tv_nsec as u64
    };
    Cycles { all: nanoseconds(ClockId::Monotonic), thread: nanoseconds(ClockId::ThreadCPUTime) }
}

/// Sleeps until the deadline, the waker or something from `source`. Returns true for the last one.
fn sleep_until(
    deadline: Option<Instant>,
    waker: &Waker,
    source: Option<BorrowedFd>,
) -> Result<bool, String> {
    let left = deadline.map(|deadline| deadline.saturating_duration_since(Instant::now()));
    let left = left.map(|left| Timespec {
        tv_sec: left.as_secs() as _,
        tv_nsec: left.subsec_nanos() as _,
    });
    let waker = waker.0.as_fd();
    let mut sources = [waker, source.unwrap_or(waker)]
        .map(|source| PollFd::from_borrowed_fd(source, PollFlags::IN));
    match poll(&mut sources, left.as_ref()) {
        Ok(_) | Err(rustix::io::Errno::INTR) => {}
        Err(error) => return Err(format!("poll: {error}")),
    }
    let _ = rustix::io::read(waker, &mut [0u8; 8]);
    Ok(source.is_some() && !sources[1].revents().is_empty())
}

/// The parts of the panel window around the picture: left, top, right, bottom.
fn around(layout: &Layout) -> [[i32; 4]; 4] {
    let Layout { w, h, picture_x: left, picture_y: top, scale, .. } = *layout;
    let (right, bottom) = (left + WIDTH * scale, top + HEIGHT * scale);
    [[0, 0, w, top], [0, bottom, w, h], [0, top, left, bottom], [right, top, w, bottom]]
}

#[derive(Clone, Copy)]
pub enum Game {
    X11(x11::Game),
    Wayland(wayland::Game),
}

/// The visible window of the game.
pub fn find_game() -> Option<Game> {
    wayland::find_game().map(Game::Wayland).or_else(|| x11::find_game().map(Game::X11))
}

enum System {
    X11(x11::Shell),
    Wayland(wayland::Shell),
}

/// The panel together with the game window that it lies on.
pub struct Shell {
    system: System,
    pub inputs: Inputs,
}

macro_rules! with {
    ($system:expr, $shell:ident => $call:expr) => {
        match $system {
            System::X11($shell) => $call,
            System::Wayland($shell) => $call,
        }
    };
}

impl Shell {
    /// The panel stays hidden until it gets its place. Without `background` only the game itself
    /// will be seen.
    pub fn new(game: Game, background: bool, color: u32) -> Result<Self, String> {
        let system = match game {
            Game::X11(game) => System::X11(x11::Shell::new(game, background, color)?),
            Game::Wayland(_) => System::Wayland(wayland::Shell::new(background, color)?),
        };
        Ok(Shell { system, inputs: Inputs::default() })
    }

    /// Starts to follow the game window. It is a new one if the old one has been replaced.
    pub fn attach(&mut self, game: Game) {
        match (&mut self.system, game) {
            (System::X11(shell), Game::X11(game)) => shell.attach(game),
            (System::Wayland(shell), Game::Wayland(game)) => shell.attach(game),
            _ => {} // A game does not change the system.
        }
    }

    /// From now on nothing of what happens to the game window wakes this thread up.
    pub fn detach(&mut self) {
        with!(&mut self.system, shell => shell.detach())
    }

    pub fn game_state(&self) -> GameState {
        with!(&self.system, shell => shell.game_state())
    }

    /// Shows the panel at its place over the game.
    pub fn place(&mut self, layout: &Layout) {
        with!(&mut self.system, shell => shell.place(layout))
    }

    pub fn hide(&mut self) {
        with!(&mut self.system, shell => shell.hide())
    }

    pub fn take_keyboard(&mut self) {
        with!(&mut self.system, shell => shell.take_keyboard())
    }

    /// Before the panel opens after a click.
    pub fn wait_for_release(&self) {
        // Wayland sends the release to where the press was.
        if let System::X11(shell) = &self.system {
            shell.wait_for_release();
        }
    }

    /// Gives the keyboard back to the game, if the panel has it.
    pub fn return_keyboard(&mut self) {
        with!(&mut self.system, shell => shell.return_keyboard())
    }

    /// The player has switched to another window.
    ///
    /// `settling` means that the game has just replaced its window or switched the full screen:
    /// nobody has chosen the window.
    pub fn foreground_changed(&mut self, settling: bool) {
        with!(&mut self.system, shell => shell.foreground_changed(settling))
    }

    /// The panel stays above the game by itself.
    pub fn restack(&mut self) {}

    /// `repaint` also paints the area around the picture.
    pub fn draw(&mut self, canvas: &Canvas, layout: &Layout, background: u32, repaint: bool) {
        with!(&mut self.system, shell => shell.draw(canvas, layout, background, repaint))
    }

    /// Returns true when everything has to be painted again.
    pub fn set_opacity(&mut self, opacity: f32) -> bool {
        with!(&mut self.system, shell => shell.set_opacity(opacity))
    }

    pub fn has_background(&self) -> bool {
        with!(&self.system, shell => shell.has_background())
    }

    /// Turns into a usual panel.
    pub fn bring_background(&mut self) {
        with!(&mut self.system, shell => shell.bring_background())
    }

    /// Sleeps until the deadline, the waker or something that happens to one of the windows.
    pub fn wait(
        &mut self,
        waker: &Waker,
        deadline: Option<Instant>,
        events: &mut Vec<Event>,
    ) -> Result<(), String> {
        with!(&mut self.system, shell => shell.wait(waker, deadline, events, &mut self.inputs))
    }
}

/// How many milliseconds ago something has happened. The time of both X11 and Wayland is the one
/// of a clock of this computer.
fn since(time: u32) -> u32 {
    let now = clock_gettime(ClockId::Monotonic);
    let now = (now.tv_sec as u64 * 1000 + now.tv_nsec as u64 / 1_000_000) as u32;
    now.wrapping_sub(time)
}
