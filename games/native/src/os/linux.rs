//! The panel is a dialog of the game window for the window manager, which therefore keeps it right
//! above the game and hides both together. It has its own connection to the X server, so it does
//! not wait for the game.
//!
//! Under Wayland this works as long as the game itself uses X11 through Xwayland.

use std::os::fd::{AsFd, OwnedFd};
use std::rc::Rc;
use std::time::Instant;

use rustix::event::{EventfdFlags, PollFd, PollFlags, Timespec, eventfd, poll};
use rustix::time::{ClockId, clock_gettime};
use x11rb::connection::{Connection, RequestConnection};
use x11rb::errors::ReplyOrIdError;
use x11rb::properties::{WmHints, WmSizeHints, WmSizeHintsSpecification};
use x11rb::protocol::Event as XEvent;
use x11rb::protocol::render::{self, ConnectionExt as _, Pictformat, Picture};
use x11rb::protocol::xkb::{self, ConnectionExt as _};
use x11rb::protocol::xproto::{ConnectionExt as _, *};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

use super::{Cycles, Event, GameState, Inputs, Key};
use crate::canvas::Canvas;
use crate::glass::{Glass, NOTHING};
use crate::panel::{HEIGHT, WIDTH};
use crate::window::Layout;

/// Physical keys, so WASD works with any keyboard layout.
const CODE_W: u8 = 25;
const CODE_S: u8 = 39;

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

pub use std::thread::sleep as pause;

/// Only macOS needs the main thread.
pub fn window_shown() {}

/// Only root may raise the priority of a thread, and Linux wakes a mostly sleeping one in time.
pub fn prepare_thread() {}

pub fn cycles() -> Cycles {
    let nanoseconds = |clock| {
        let time = clock_gettime(clock);
        time.tv_sec as u64 * 1_000_000_000 + time.tv_nsec as u64
    };
    Cycles { all: nanoseconds(ClockId::Monotonic), thread: nanoseconds(ClockId::ThreadCPUTime) }
}

x11rb::atom_manager! {
    Atoms: AtomsCookie {
        UTF8_STRING,
        WM_DELETE_WINDOW,
        WM_PROTOCOLS,
        WM_STATE,
        _MOTIF_WM_HINTS,
        _NET_ACTIVE_WINDOW,
        _NET_CLIENT_LIST,
        _NET_WM_NAME,
        _NET_WM_PID,
        _NET_WM_STATE,
        _NET_WM_STATE_SKIP_PAGER,
        _NET_WM_STATE_SKIP_TASKBAR,
        _NET_WM_WINDOW_TYPE,
        _NET_WM_WINDOW_TYPE_DIALOG,
    }
}

struct Display {
    x: RustConnection,
    root: Window,
    atoms: Atoms,
    /// Owned by the program that shows windows with transparency, if there is one.
    compositor: Atom,
}

thread_local! {
    static DISPLAY: Option<Rc<Display>> = Display::open().ok().map(Rc::new);
}

type Result<T> = std::result::Result<T, ReplyOrIdError>;

impl Display {
    fn open() -> std::result::Result<Self, Box<dyn std::error::Error>> {
        let (x, number) = x11rb::connect(None)?;
        let atoms = Atoms::new(&x)?.reply()?;
        let compositor = format!("_NET_WM_CM_S{number}");
        let compositor = x.intern_atom(false, compositor.as_bytes())?.reply()?.atom;
        let root = x.setup().roots[number].root;
        Ok(Display { x, root, atoms, compositor })
    }

    fn numbers(&self, window: Window, name: Atom) -> Vec<u32> {
        let reply = self.x.get_property(false, window, name, AtomEnum::ANY, 0, 1024);
        let reply = reply.ok().and_then(|reply| reply.reply().ok());
        reply.and_then(|reply| Some(reply.value32()?.collect())).unwrap_or_default()
    }

    fn number(&self, window: Window, name: Atom) -> Option<u32> {
        self.numbers(window, name).first().copied()
    }

    /// Hidden by nothing but possibly other windows.
    fn is_visible(&self, window: Window) -> bool {
        let reply = self.x.get_window_attributes(window).ok().and_then(|reply| reply.reply().ok());
        reply.is_some_and(|reply| reply.map_state == MapState::VIEWABLE)
    }

    fn is_game(&self, window: Window) -> bool {
        // AWT windows belong to the same process.
        let name = self.x.get_property(false, window, AtomEnum::WM_CLASS, AtomEnum::ANY, 0, 64);
        let name = name.ok().and_then(|name| name.reply().ok()).unwrap_or_default().value;
        self.number(window, self.atoms._NET_WM_PID) == Some(std::process::id())
            && !name.starts_with(b"sun-awt")
            && self.is_visible(window)
    }

    fn active_window(&self) -> Window {
        self.number(self.root, self.atoms._NET_ACTIVE_WINDOW).unwrap_or(x11rb::NONE)
    }

    fn has_compositor(&self) -> bool {
        let owner = self.x.get_selection_owner(self.compositor);
        owner.ok().and_then(|owner| owner.reply().ok()).is_some_and(|owner| owner.owner != x11rb::NONE)
    }

    fn activate(&self, window: Window) -> Result<()> {
        // 2 says that the player wants this, so a window manager does not just mark the window.
        let data = [2, x11rb::CURRENT_TIME, 0, 0, 0];
        let message = ClientMessageEvent::new(32, window, self.atoms._NET_ACTIVE_WINDOW, data);
        let mask = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
        self.x.send_event(false, self.root, mask, message)?;
        self.x.flush()?;
        Ok(())
    }
}

pub type Game = Window;

/// The visible window of the game. Both GLFW and SDL tell to which process their windows belong.
pub fn find_game() -> Option<Game> {
    DISPLAY.with(|display| {
        let display = display.as_ref()?;
        let mut windows = display.numbers(display.root, display.atoms._NET_CLIENT_LIST);
        if windows.is_empty() {
            // There is no window manager.
            windows = display.x.query_tree(display.root).ok()?.reply().ok()?.children;
        }
        windows.into_iter().find(|window| display.is_game(*window))
    })
}

/// The picture on the side of the X server, which makes it bigger and lets it fade.
struct Output {
    pixmap: Pixmap,
    gc: Gcontext,
    source: Picture,
    target: Picture,
    /// How much of the picture can be seen.
    mask: Picture,
    depth: u8,
    scale: i32,
}

/// The panel window together with the game window that it lies on.
pub struct Shell {
    display: Rc<Display>,
    window: Window,
    colormap: Colormap,
    output: Output,
    game: Game,
    /// Draws a picture with transparency when the background is switched off.
    glass: Option<Glass>,
    pixels: Vec<u32>,
    opacity: f32,
    shown: bool,
    previous_active: Window,
    keys: Vec<Option<Key>>,
    held: [bool; 256],
    pub inputs: Inputs,
}

impl Shell {
    /// The window stays hidden until it gets its place. Without `background` only the game itself
    /// will be seen.
    pub fn new(game: Game, background: bool, color: u32) -> std::result::Result<Self, String> {
        let display = DISPLAY.with(Clone::clone).ok_or("There is no X server")?;
        Self::create(display, game, background, color).map_err(|error| format!("X11: {error}"))
    }

    fn create(display: Rc<Display>, game: Game, background: bool, color: u32) -> Result<Self> {
        let x = &display.x;
        let atoms = &display.atoms;
        // Nobody could see through the window without a compositor.
        let glass = (!background && display.has_compositor()).then(|| Glass::new(color));
        let formats = Formats::find(x)?;

        let [window, colormap] = [x.generate_id()?, x.generate_id()?];
        x.create_colormap(ColormapAlloc::NONE, colormap, display.root, formats.visual)?;
        let settings = CreateWindowAux::new()
            .background_pixel(0)
            .border_pixel(0)
            .bit_gravity(Gravity::NORTH_WEST)
            .colormap(colormap)
            .event_mask(
                EventMask::EXPOSURE
                    | EventMask::KEY_PRESS
                    | EventMask::KEY_RELEASE
                    | EventMask::BUTTON_PRESS
                    | EventMask::BUTTON_RELEASE
                    | EventMask::POINTER_MOTION
                    | EventMask::LEAVE_WINDOW
                    | EventMask::FOCUS_CHANGE,
            );
        x.create_window(
            32, window, display.root, 0, 0, 1, 1, 0, WindowClass::INPUT_OUTPUT, formats.visual,
            &settings,
        )?
        .check()?;

        let name = "Loading Games";
        let text = |property, kind, value: &str| {
            x.change_property8(PropMode::REPLACE, window, property, kind, value.as_bytes())
        };
        text(AtomEnum::WM_NAME.into(), AtomEnum::STRING.into(), name)?;
        text(atoms._NET_WM_NAME, atoms.UTF8_STRING, name)?;
        text(AtomEnum::WM_CLASS.into(), AtomEnum::STRING.into(), "loadinggames\0loadinggames\0")?;
        let list = |property, kind, values: &[u32]| {
            x.change_property32(PropMode::REPLACE, window, property, kind, values)
        };
        list(atoms.WM_PROTOCOLS, AtomEnum::ATOM.into(), &[atoms.WM_DELETE_WINDOW])?;
        list(
            atoms._NET_WM_WINDOW_TYPE,
            AtomEnum::ATOM.into(),
            &[atoms._NET_WM_WINDOW_TYPE_DIALOG],
        )?;
        // Only the second field is given: no title and no frame.
        list(atoms._MOTIF_WM_HINTS, atoms._MOTIF_WM_HINTS, &[2, 0, 0, 0, 0])?;
        WmHints { input: Some(true), ..WmHints::new() }.set(x, window)?;

        // A held key otherwise looks like one that is pressed again and again.
        if x.extension_information(xkb::X11_EXTENSION_NAME)?.is_some() {
            x.xkb_use_extension(1, 0)?.reply()?;
            let flag = xkb::PerClientFlag::DETECTABLE_AUTO_REPEAT;
            let nothing = xkb::BoolCtrl::default();
            let keyboard = xkb::ID::USE_CORE_KBD.into();
            x.xkb_per_client_flags(keyboard, flag, flag, nothing, nothing, nothing)?.reply()?;
        }

        let output = Output::new(x, window, &formats, glass.is_some())?;
        Ok(Shell {
            window,
            colormap,
            output,
            game,
            glass,
            pixels: vec![NOTHING; (WIDTH * HEIGHT) as usize],
            opacity: -1.0, // The output does not have it yet.
            shown: false,
            previous_active: x11rb::NONE,
            keys: keys(x)?,
            held: [false; 256],
            inputs: Inputs::default(),
            display,
        })
    }

    /// Starts to follow the game window. It is a new one if the old one has been replaced.
    pub fn attach(&mut self, game: Game) {
        self.game = game;
        self.previous_active = x11rb::NONE;
        let _ = self.watch(EventMask::STRUCTURE_NOTIFY, EventMask::PROPERTY_CHANGE);
        let kind = AtomEnum::WINDOW;
        let _ = self.display.x.change_property32(
            PropMode::REPLACE, self.window, AtomEnum::WM_TRANSIENT_FOR, kind, &[game],
        );
    }

    /// From now on nothing of what happens to the game window wakes this thread up.
    pub fn detach(&mut self) {
        let _ = self.watch(EventMask::NO_EVENT, EventMask::NO_EVENT);
    }

    fn watch(&self, game: EventMask, root: EventMask) -> Result<()> {
        let Display { x, root: screen, .. } = &*self.display;
        for (window, mask) in [(self.game, game), (*screen, root)] {
            x.change_window_attributes(window, &ChangeWindowAttributesAux::new().event_mask(mask))?;
        }
        x.flush()?;
        Ok(())
    }

    pub fn game_state(&self) -> GameState {
        let Display { x, atoms, .. } = &*self.display;
        let size = x.get_geometry(self.game).ok().and_then(|size| size.reply().ok());
        match size {
            Some(size) if self.display.is_visible(self.game) => {
                GameState::Open(size.width.into(), size.height.into())
            }
            // Window managers mark the windows that they have hidden themselves.
            Some(_) if self.display.number(self.game, atoms.WM_STATE).is_some_and(|state| state != 0) => {
                GameState::Minimized
            }
            _ => GameState::Gone,
        }
    }

    /// Shows the panel at its place over the game.
    pub fn place(&mut self, layout: &Layout) {
        let _ = self.try_place(layout);
    }

    fn try_place(&mut self, layout: &Layout) -> Result<()> {
        let Display { x, root, atoms, .. } = &*self.display;
        let Layout { w, h, .. } = *layout;
        let origin = x.translate_coordinates(self.game, *root, 0, 0)?.reply()?;
        let (left, top) = (origin.dst_x as i32 + layout.x, origin.dst_y as i32 + layout.y);
        // A window that can not be resized also stays out of the grid of a tiling window manager.
        let hints = WmSizeHints {
            position: Some((WmSizeHintsSpecification::UserSpecified, left, top)),
            size: Some((WmSizeHintsSpecification::UserSpecified, w, h)),
            min_size: Some((w, h)),
            max_size: Some((w, h)),
            win_gravity: Some(Gravity::STATIC),
            ..WmSizeHints::new()
        };
        hints.set_normal_hints(x, self.window)?;
        let place = ConfigureWindowAux::new().x(left).y(top).width(w as u32).height(h as u32);
        x.configure_window(self.window, &place)?;
        if !self.shown {
            // Window managers remove these when a window is hidden.
            let state = [atoms._NET_WM_STATE_SKIP_TASKBAR, atoms._NET_WM_STATE_SKIP_PAGER];
            let (property, kind) = (atoms._NET_WM_STATE, AtomEnum::ATOM);
            x.change_property32(PropMode::REPLACE, self.window, property, kind, &state)?;
            x.map_window(self.window)?;
            self.shown = true;
        }
        x.flush()?;
        Ok(())
    }

    pub fn hide(&mut self) {
        if !std::mem::take(&mut self.shown) {
            return;
        }
        self.held = [false; 256];
        let Display { x, root, .. } = &*self.display;
        let _ = x.unmap_window(self.window);
        // Tells the window manager that the window is hidden for good, not minimized.
        let event = UnmapNotifyEvent {
            response_type: UNMAP_NOTIFY_EVENT,
            sequence: 0,
            event: *root,
            window: self.window,
            from_configure: false,
        };
        let mask = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
        let _ = x.send_event(false, *root, mask, event);
        let _ = x.flush();
    }

    pub fn take_keyboard(&self) {
        let _ = self.display.activate(self.window);
    }

    /// Gives the keyboard back to the game, if the panel has it.
    pub fn return_keyboard(&self) {
        if self.display.active_window() == self.window {
            let _ = self.display.activate(self.game);
        }
    }

    /// The player has switched to another window.
    ///
    /// `settling` means that the game has just replaced its window: nobody has chosen the new one.
    pub fn foreground_changed(&mut self, settling: bool) {
        let active = self.display.active_window();
        let came_from_elsewhere = settling || self.previous_active != self.window;
        self.previous_active = active;
        // Take the keyboard when the player comes to the game from another program. A click from
        // the panel to the game window is a choice, and a pressed button may be the start of
        // dragging the window.
        if active == self.game && came_from_elsewhere && !self.is_dragging() {
            self.take_keyboard();
        }
    }

    fn is_dragging(&self) -> bool {
        let pointer = self.display.x.query_pointer(self.display.root);
        let pointer = pointer.ok().and_then(|pointer| pointer.reply().ok());
        pointer.is_some_and(|pointer| pointer.mask.contains(KeyButMask::BUTTON1))
    }

    /// The window manager does this itself.
    pub fn restack(&mut self) {}

    /// `repaint` also paints the area around the picture.
    pub fn draw(&mut self, canvas: &Canvas, layout: &Layout, background: u32, repaint: bool) {
        let _ = self.try_draw(canvas, layout, background, repaint);
    }

    fn try_draw(
        &mut self,
        canvas: &Canvas,
        layout: &Layout,
        background: u32,
        repaint: bool,
    ) -> Result<()> {
        let x = &self.display.x;
        let Layout { picture_x: left, picture_y: top, scale, .. } = *layout;
        let pixels = match &mut self.glass {
            Some(glass) => {
                glass.render(canvas, 1, &mut self.pixels, true);
                &self.pixels
            }
            None => &canvas.pixels,
        };
        self.output.upload(x, pixels)?;
        self.output.set_scale(x, scale)?;
        if repaint && self.glass.is_none() {
            fill_around(x, self.output.target, layout, background, self.opacity)?;
        }
        let mask = if self.opacity < 1.0 { self.output.mask } else { x11rb::NONE };
        let (w, h) = ((WIDTH * scale) as u16, (HEIGHT * scale) as u16);
        let Output { source, target, .. } = self.output;
        x.render_composite(
            render::PictOp::SRC, source, mask, target, 0, 0, 0, 0, left as i16, top as i16, w, h,
        )?;
        x.flush()?;
        Ok(())
    }

    /// Returns true when everything has to be painted again.
    pub fn set_opacity(&mut self, opacity: f32) -> bool {
        // A window without a compositor is never transparent, so it would get darker instead.
        let opacity = if opacity < 1.0 && !self.display.has_compositor() { 1.0 } else { opacity };
        let changed = std::mem::replace(&mut self.opacity, opacity) != opacity;
        if changed {
            let color = color(0, opacity);
            let everything = [Rectangle { x: 0, y: 0, width: 1, height: 1 }];
            let op = render::PictOp::SRC;
            let _ = self.display.x.render_fill_rectangles(op, self.output.mask, color, &everything);
        }
        changed
    }

    pub fn has_background(&self) -> bool {
        self.glass.is_none()
    }

    /// Turns into a usual window.
    pub fn bring_background(&mut self) {
        if self.glass.take().is_some() {
            let x = &self.display.x;
            if let Ok(output) =
                Formats::find(x).and_then(|formats| Output::new(x, self.window, &formats, false))
            {
                std::mem::replace(&mut self.output, output).free(x);
            }
            self.opacity = -1.0; // The new output does not have it yet.
        }
    }

    /// Sleeps until the deadline, the waker or something that happens to one of the windows.
    pub fn wait(
        &mut self,
        waker: &Waker,
        deadline: Option<Instant>,
        events: &mut Vec<Event>,
    ) -> std::result::Result<(), String> {
        let display = self.display.clone();
        let failed = |error| format!("X11: {error}");
        display.x.flush().map_err(failed)?;
        // Events may have arrived together with the reply to something else.
        let mut any = false;
        while let Some(event) = display.x.poll_for_event().map_err(failed)? {
            self.translate(event, events);
            any = true;
        }
        let left = deadline.map(|deadline| deadline.saturating_duration_since(Instant::now()));
        let left = if any { Some(Default::default()) } else { left };
        let left = left.map(|left| Timespec {
            tv_sec: left.as_secs() as _,
            tv_nsec: left.subsec_nanos() as _,
        });
        let mut sources = [display.x.stream().as_fd(), waker.0.as_fd()]
            .map(|source| PollFd::from_borrowed_fd(source, PollFlags::IN));
        match poll(&mut sources, left.as_ref()) {
            Ok(_) | Err(rustix::io::Errno::INTR) => {}
            Err(error) => return Err(format!("poll: {error}")),
        }
        let _ = rustix::io::read(&waker.0, &mut [0u8; 8]);
        while let Some(event) = display.x.poll_for_event().map_err(failed)? {
            self.translate(event, events);
        }
        Ok(())
    }

    fn translate(&mut self, event: XEvent, events: &mut Vec<Event>) {
        let place = |x: i16, y: i16| (x.into(), y.into());
        events.push(match event {
            XEvent::Expose(event) if event.count == 0 => Event::Redraw,
            XEvent::KeyPress(event) => {
                let held = std::mem::replace(&mut self.held[event.detail as usize], true);
                let Some(key) = self.key(event.detail).filter(|_| !held) else { return };
                self.note_delay(event.time);
                Event::Key(key, true)
            }
            XEvent::KeyRelease(event) => {
                self.held[event.detail as usize] = false;
                let Some(key) = self.key(event.detail) else { return };
                Event::Key(key, false)
            }
            XEvent::MotionNotify(event) => {
                let (x, y) = place(event.event_x, event.event_y);
                Event::Mouse(x, y)
            }
            XEvent::LeaveNotify(event) if event.mode == NotifyMode::NORMAL => Event::MouseLeft,
            XEvent::ButtonPress(event) if event.detail == 1 => {
                self.note_delay(event.time);
                let (x, y) = place(event.event_x, event.event_y);
                Event::Press(x, y)
            }
            XEvent::ButtonRelease(event) if event.detail == 1 => {
                let (x, y) = place(event.event_x, event.event_y);
                Event::Release(x, y)
            }
            // Shortcuts of the desktop only borrow the keyboard.
            XEvent::FocusOut(event)
                if matches!(event.mode, NotifyMode::NORMAL | NotifyMode::WHILE_GRABBED)
                    && event.detail != NotifyDetail::POINTER =>
            {
                self.held = [false; 256];
                Event::FocusLost
            }
            XEvent::ClientMessage(event)
                if event.data.as_data32()[0] == self.display.atoms.WM_DELETE_WINDOW =>
            {
                Event::Key(Key::Close, true)
            }
            XEvent::ConfigureNotify(event) if event.window == self.game => Event::GameChanged,
            XEvent::MapNotify(event) if event.window == self.game => Event::GameChanged,
            XEvent::UnmapNotify(event) if event.window == self.game => Event::GameChanged,
            XEvent::ReparentNotify(event) if event.window == self.game => Event::GameChanged,
            XEvent::DestroyNotify(event) if event.window == self.game => Event::GameChanged,
            XEvent::PropertyNotify(event) if event.atom == self.display.atoms._NET_ACTIVE_WINDOW => {
                Event::Foreground
            }
            _ => return,
        });
    }

    fn key(&self, code: u8) -> Option<Key> {
        self.keys[code as usize]
    }

    fn note_delay(&mut self, time: Timestamp) {
        // The clock of a server on this computer.
        let now = clock_gettime(ClockId::Monotonic);
        let now = (now.tv_sec as u64 * 1000 + now.tv_nsec as u64 / 1_000_000) as u32;
        self.inputs.add(now.wrapping_sub(time));
    }
}

impl Drop for Shell {
    fn drop(&mut self) {
        let x = &self.display.x;
        self.output.free(x);
        let _ = x.destroy_window(self.window);
        let _ = x.free_colormap(self.colormap);
        let _ = x.flush();
    }
}

/// How the X server keeps pictures with transparency and without it.
struct Formats {
    visual: Visualid,
    with_alpha: Pictformat,
    without_alpha: Pictformat,
}

impl Formats {
    fn find(x: &RustConnection) -> Result<Self> {
        let formats = x.render_query_pict_formats()?.reply()?;
        let has = |id: Pictformat, depth: u8, alpha: u16| {
            formats.formats.iter().any(|format| {
                let color = format.direct;
                format.id == id
                    && (format.depth, color.alpha_mask) == (depth, alpha)
                    && (color.red_shift, color.green_shift, color.blue_shift) == (16, 8, 0)
            })
        };
        let find = |depth, alpha| {
            let mut ids = formats.formats.iter().map(|format| format.id);
            ids.find(|id| has(*id, depth, alpha))
        };
        let mut visuals = formats.screens.iter().flat_map(|screen| {
            screen.depths.iter().flat_map(|depth| depth.visuals.iter())
        });
        let visual = visuals.find(|visual| has(visual.format, 32, 0xFF));
        match (visual, find(24, 0)) {
            (Some(visual), Some(without_alpha)) => {
                Ok(Formats { visual: visual.visual, with_alpha: visual.format, without_alpha })
            }
            _ => Err(ReplyOrIdError::IdsExhausted),
        }
    }
}

impl Output {
    fn new(x: &RustConnection, window: Window, formats: &Formats, alpha: bool) -> Result<Self> {
        let (depth, format) =
            if alpha { (32, formats.with_alpha) } else { (24, formats.without_alpha) };
        let settings = render::CreatePictureAux::new();
        let [pixmap, source, target] = [x.generate_id()?, x.generate_id()?, x.generate_id()?];
        x.create_pixmap(depth, pixmap, window, WIDTH as u16, HEIGHT as u16)?;
        x.render_create_picture(source, pixmap, format, &settings)?;
        x.render_set_picture_filter(source, b"nearest", &[])?;
        x.render_create_picture(target, window, formats.with_alpha, &settings)?;

        let gc = x.generate_id()?;
        x.create_gc(gc, pixmap, &CreateGCAux::new())?;

        let [dot, mask] = [x.generate_id()?, x.generate_id()?];
        x.create_pixmap(32, dot, window, 1, 1)?;
        let settings = settings.repeat(render::Repeat::NORMAL);
        x.render_create_picture(mask, dot, formats.with_alpha, &settings)?;
        x.free_pixmap(dot)?; // The picture keeps it.
        Ok(Output { pixmap, gc, source, target, mask, depth, scale: 0 })
    }

    fn upload(&self, x: &RustConnection, pixels: &[u32]) -> Result<()> {
        // Pixels of Render are numbers in the byte order of the server, which is this computer.
        let bytes = unsafe { std::slice::from_raw_parts(pixels.as_ptr().cast(), pixels.len() * 4) };
        let (w, h) = (WIDTH as u16, HEIGHT as u16);
        x.put_image(ImageFormat::Z_PIXMAP, self.pixmap, self.gc, w, h, 0, 0, 0, self.depth, bytes)?;
        Ok(())
    }

    fn set_scale(&mut self, x: &RustConnection, scale: i32) -> Result<()> {
        if self.scale != scale {
            // From a pixel of the window to one of the picture, 16.16 fixed point.
            let step = 0x10000 / scale;
            let transform = render::Transform {
                matrix11: step,
                matrix22: step,
                matrix33: 0x10000,
                ..Default::default()
            };
            x.render_set_picture_transform(self.source, transform)?;
            self.scale = scale;
        }
        Ok(())
    }

    fn free(&self, x: &RustConnection) {
        for picture in [self.source, self.target, self.mask] {
            let _ = x.render_free_picture(picture);
        }
        let _ = x.free_gc(self.gc);
        let _ = x.free_pixmap(self.pixmap);
    }
}

fn fill_around(
    x: &RustConnection,
    target: Picture,
    layout: &Layout,
    background: u32,
    opacity: f32,
) -> Result<()> {
    let Layout { w, h, picture_x: left, picture_y: top, scale, .. } = *layout;
    let (right, bottom) = (left + WIDTH * scale, top + HEIGHT * scale);
    let parts = [(0, 0, w, top), (0, bottom, w, h), (0, top, left, bottom), (right, top, w, bottom)];
    let parts = parts.map(|(left, top, right, bottom)| Rectangle {
        x: left as i16,
        y: top as i16,
        width: (right - left).max(0) as u16,
        height: (bottom - top).max(0) as u16,
    });
    x.render_fill_rectangles(render::PictOp::SRC, target, color(background, opacity), &parts)?;
    Ok(())
}

/// Render wants to have the colors multiplied by alpha.
fn color(rgb: u32, opacity: f32) -> render::Color {
    let part = |shift: u32| ((rgb >> shift & 0xFF) as f32 * 257.0 * opacity) as u16;
    render::Color {
        red: part(16),
        green: part(8),
        blue: part(0),
        alpha: (65535.0 * opacity) as u16,
    }
}

/// What the keys mean, by their codes.
fn keys(x: &RustConnection) -> Result<Vec<Option<Key>>> {
    let (first, last) = (x.setup().min_keycode, x.setup().max_keycode);
    let mapping = x.get_keyboard_mapping(first, last - first + 1)?.reply()?;
    let mut keys = vec![None; 256];
    let symbols = mapping.keysyms.chunks(mapping.keysyms_per_keycode.max(1) as usize);
    for (code, symbols) in (first as usize..).zip(symbols) {
        keys[code] = match symbols.first() {
            Some(0x0020) => Some(Key::Action),
            Some(0xFF09) => Some(Key::Next),
            Some(0xFF1B) => Some(Key::Close),
            Some(0xFF52) => Some(Key::Up),
            Some(0xFF54) => Some(Key::Down),
            _ => None,
        };
    }
    keys[CODE_W as usize] = Some(Key::Up);
    keys[CODE_S as usize] = Some(Key::Down);
    Ok(keys)
}
