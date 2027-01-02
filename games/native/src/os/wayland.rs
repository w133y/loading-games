//! Only the game itself knows where its window is, so the panel is a part of that window: surfaces
//! on top of the one of the game, made in its connection. The panel thread has its own queue of
//! events there, and the two do not wait for each other.
//!
//! What belongs to the game may be gone at any moment for the panel thread. So its surface is only
//! used by the main thread, in `window_shown`, and the game waits for the end of the panel before
//! it closes the connection, see `window_closes`.

use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::os::fd::AsFd;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use rustix::fs::{MemfdFlags, ftruncate, memfd_create};
use rustix::mm::{MapFlags, ProtFlags, mmap, munmap};
use wayland_backend::client::{Backend, ObjectId, WaylandError};
use wayland_client::globals::{GlobalList, GlobalListContents, registry_queue_init};
use wayland_client::protocol::{
    wl_buffer, wl_compositor, wl_keyboard, wl_pointer, wl_region, wl_registry, wl_seat, wl_shm,
    wl_shm_pool, wl_subcompositor, wl_subsurface, wl_surface,
};
use wayland_client::{
    Connection, Dispatch, EventQueue, Proxy, QueueHandle, WEnum, delegate_noop,
};
use wayland_protocols::wp::cursor_shape::v1::client::{
    wp_cursor_shape_device_v1, wp_cursor_shape_manager_v1,
};
use wayland_protocols::wp::viewporter::client::{wp_viewport, wp_viewporter};

use super::{Waker, around, since, sleep_until};
use crate::canvas::Canvas;
use crate::glass::{Glass, NOTHING};
use crate::os::{Event, GameState, Inputs, Key};
use crate::panel::{HEIGHT, WIDTH};
use crate::window::Layout;

const W: usize = WIDTH as usize;
const H: usize = HEIGHT as usize;
/// The processor makes the picture bigger up to this, the compositor does the rest. It blurs the
/// edges a bit, but not by more than a quarter of a big pixel.
const MAX_FACTOR: i32 = 4;
/// Nothing tells this thread that the game window has got another size.
const SIZE_CHECK: Duration = Duration::from_millis(100);
/// A click that only brings the game to the front.
const ENTERING: Duration = Duration::from_millis(300);

/// Physical keys, so WASD works with any keyboard layout.
const KEYS: [(u32, Key); 8] = [
    (17, Key::Up),
    (31, Key::Down),
    (103, Key::Up),
    (108, Key::Down),
    (57, Key::Action),
    (15, Key::Next),
    (1, Key::Close),
    (87, Key::FullScreen),
];
const LEFT_BUTTON: u32 = 0x110;

type GetSize = unsafe extern "C" fn(*mut c_void, *mut c_int, *mut c_int) -> bool;

/// The copy of SDL that the game uses.
struct Sdl {
    video_driver: unsafe extern "C" fn() -> *const c_char,
    init: unsafe extern "C" fn(u32) -> bool,
    windows: unsafe extern "C" fn(*mut c_int) -> *mut *mut c_void,
    free: unsafe extern "C" fn(*mut c_void),
    id: unsafe extern "C" fn(*mut c_void) -> u32,
    flags: unsafe extern "C" fn(*mut c_void) -> u64,
    properties: unsafe extern "C" fn(*mut c_void) -> u32,
    pointer: unsafe extern "C" fn(u32, *const c_char, *mut c_void) -> *mut c_void,
    size: GetSize,
    size_in_pixels: GetSize,
}

static SDL: OnceLock<Sdl> = OnceLock::new();

impl Sdl {
    /// There is none in older games, and the newer ones do not load it at once.
    fn get() -> Option<&'static Self> {
        if SDL.get().is_none() {
            let _ = SDL.set(Sdl::find()?);
        }
        SDL.get()
    }

    fn find() -> Option<Self> {
        unsafe extern "C" {
            fn dlopen(file: *const c_char, flags: c_int) -> *mut c_void;
            fn dlsym(library: *mut c_void, name: *const c_char) -> *mut c_void;
        }
        const LAZY_AND_ONLY_IF_LOADED: c_int = 1 | 4;
        let maps = std::fs::read_to_string("/proc/self/maps").ok()?;
        let line = maps.lines().find(|line| line.contains("libSDL3"))?;
        let file = line[line.find('/')?..].trim_end_matches(" (deleted)");
        let file = CString::new(file).ok()?;
        let library = unsafe { dlopen(file.as_ptr(), LAZY_AND_ONLY_IF_LOADED) };
        if library.is_null() {
            return None;
        }
        macro_rules! function {
            ($name:literal) => {{
                let address = unsafe { dlsym(library, $name.as_ptr()) };
                if address.is_null() {
                    return None;
                }
                // SAFETY: The types above are those of SDL 3.
                unsafe { std::mem::transmute(address) }
            }};
        }
        Some(Sdl {
            video_driver: function!(c"SDL_GetCurrentVideoDriver"),
            init: function!(c"SDL_InitSubSystem"),
            windows: function!(c"SDL_GetWindows"),
            free: function!(c"SDL_free"),
            id: function!(c"SDL_GetWindowID"),
            flags: function!(c"SDL_GetWindowFlags"),
            properties: function!(c"SDL_GetWindowProperties"),
            pointer: function!(c"SDL_GetPointerProperty"),
            size: function!(c"SDL_GetWindowSize"),
            size_in_pixels: function!(c"SDL_GetWindowSizeInPixels"),
        })
    }

    fn uses_wayland(&self) -> bool {
        let driver = unsafe { (self.video_driver)() };
        !driver.is_null() && unsafe { CStr::from_ptr(driver) } == c"wayland"
    }

    /// Only for the main thread.
    fn visible_window(&self) -> Option<*mut c_void> {
        const HIDDEN: u64 = 8;
        unsafe {
            let mut count = 0;
            let list = (self.windows)(&mut count);
            if list.is_null() {
                return None;
            }
            let windows = std::slice::from_raw_parts(list, count as usize);
            let window = windows.iter().copied().find(|window| (self.flags)(*window) & HIDDEN == 0);
            (self.free)(list.cast());
            window
        }
    }

    fn property(&self, window: *mut c_void, name: &CStr) -> Option<*mut c_void> {
        let value =
            unsafe { (self.pointer)((self.properties)(window), name.as_ptr(), null_mut()) };
        (!value.is_null()).then_some(value)
    }

    /// In pixels and in the units of Wayland. SDL knows which windows exist, so any thread may ask
    /// for one that is gone.
    fn sizes(&self, game: &Target) -> Option<[(i32, i32); 2]> {
        let window = game.window as *mut c_void;
        let ask = |size: GetSize| {
            let (mut w, mut h) = (0, 0);
            (unsafe { size(window, &mut w, &mut h) } && w > 0 && h > 0).then_some((w, h))
        };
        let exists = unsafe { (self.id)(window) } == game.id;
        exists.then_some([ask(self.size_in_pixels)?, ask(self.size)?])
    }
}

/// A surface on top of another one.
#[derive(Clone)]
struct Part {
    surface: wl_surface::WlSurface,
    role: wl_subsurface::WlSubsurface,
    view: wp_viewport::WpViewport,
}

impl Part {
    fn destroy(&self) {
        self.view.destroy();
        self.role.destroy();
        self.surface.destroy();
    }
}

/// The game window.
#[derive(Clone)]
struct Target {
    window: usize,
    id: u32,
    /// Only to compare it with others.
    surface: ObjectId,
    /// Holds all parts of the panel. It can not be seen itself and never moves: its place only
    /// changes when the game draws something.
    ///
    /// It is as big as the window. For the compositor the size of the window includes the panel. So
    /// one that has just got smaller would end where the panel still does, and Sway would tell the
    /// game to stay that big.
    holder: Part,
}

static TARGET: Mutex<Option<Target>> = Mutex::new(None);

fn target() -> MutexGuard<'static, Option<Target>> {
    TARGET.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The connection of the game and what the compositor offers there.
struct Shared {
    connection: Connection,
    globals: GlobalList,
    handle: QueueHandle<State>,
    /// Until the panel thread takes it.
    queue: Mutex<Option<EventQueue<State>>>,
    compositor: wl_compositor::WlCompositor,
    subcompositor: wl_subcompositor::WlSubcompositor,
    viewporter: wp_viewporter::WpViewporter,
    shm: wl_shm::WlShm,
}

static SHARED: OnceLock<Option<Shared>> = OnceLock::new();

impl Shared {
    /// # Safety
    /// `display` has to be a wl_display.
    unsafe fn new(display: *mut c_void) -> Option<Self> {
        let backend = unsafe { Backend::from_foreign_display(display.cast()) };
        let connection = Connection::from_backend(backend);
        let (globals, queue) = registry_queue_init::<State>(&connection).ok()?;
        let handle = queue.handle();
        Some(Shared {
            compositor: globals.bind(&handle, 4..=6, ()).ok()?,
            subcompositor: globals.bind(&handle, 1..=1, ()).ok()?,
            viewporter: globals.bind(&handle, 1..=1, ()).ok()?,
            shm: globals.bind(&handle, 1..=1, ()).ok()?,
            connection,
            globals,
            handle,
            queue: Mutex::new(Some(queue)),
        })
    }

    fn part(&self, below: &wl_surface::WlSurface) -> Part {
        let surface = self.compositor.create_surface(&self.handle, ());
        let role = self.subcompositor.get_subsurface(&surface, below, &self.handle, ());
        let view = self.viewporter.get_viewport(&surface, &self.handle, ());
        Part { surface, role, view }
    }
}

/// The main thread has shown the game window.
pub fn window_shown() {
    let Some(sdl) = Sdl::get() else { return };
    if !sdl.uses_wayland() {
        return;
    }
    let Some(window) = sdl.visible_window() else { return };
    let id = unsafe { (sdl.id)(window) };
    if target().as_ref().is_some_and(|target| target.id == id) {
        return;
    }
    let [display, surface] =
        [c"SDL.window.wayland.display", c"SDL.window.wayland.surface"].map(|name| sdl.property(window, name));
    let (Some(display), Some(surface)) = (display, surface) else { return };
    let shared = SHARED.get_or_init(|| {
        const VIDEO: u32 = 0x20;
        // NeoForge closes the connection together with its early window, unless somebody else still
        // needs it.
        unsafe { (sdl.init)(VIDEO) };
        unsafe { Shared::new(display) }
    });
    let Some(shared) = shared else { return };
    // SAFETY: The game window exists, and nobody but this thread could close it.
    let surface =
        unsafe { ObjectId::from_ptr(wl_surface::WlSurface::interface(), surface.cast()) };
    let Ok(surface) = surface else { return };
    let Ok(game) = wl_surface::WlSurface::from_id(&shared.connection, surface.clone()) else { return };
    let holder = shared.part(&game);
    holder.role.set_desync();
    let nowhere = shared.compositor.create_region(&shared.handle, ());
    holder.surface.set_input_region(Some(&nowhere));
    nowhere.destroy();
    let _ = shared.connection.flush();
    *target() = Some(Target { window: window as usize, id, surface, holder });
}

/// The game is about to close its window and the connection. Returns true when it has to wait until
/// the panel thread is done.
pub fn window_closes() -> bool {
    SHARED.get().is_some_and(Option::is_some)
}

/// The panel has the keyboard. Wayland gives it to the whole window, so the game gets the same keys.
pub fn takes_keys_of_game() -> bool {
    TAKES_KEYS.load(Ordering::Relaxed)
}

static TAKES_KEYS: AtomicBool = AtomicBool::new(false);

/// The number that SDL gives to the window.
pub type Game = u32;

pub fn find_game() -> Option<Game> {
    let sdl = SDL.get()?;
    let target = target();
    target.as_ref().filter(|target| sdl.sizes(target).is_some()).map(|target| target.id)
}

/// Pictures of one size in the memory that the compositor can see too.
struct Buffers {
    memory: *mut u32,
    /// Of one picture, in pixels.
    size: usize,
    all: Vec<(wl_buffer::WlBuffer, Arc<AtomicBool>)>,
}

impl Buffers {
    fn new(shared: &Shared, width: usize, height: usize, count: usize) -> rustix::io::Result<Self> {
        let size = width * height;
        let bytes = size * 4 * count;
        let file = memfd_create("loadinggames", MemfdFlags::CLOEXEC)?;
        ftruncate(&file, bytes as u64)?;
        let access = ProtFlags::READ | ProtFlags::WRITE;
        // SAFETY: A new mapping at any free place.
        let memory = unsafe { mmap(null_mut(), bytes, access, MapFlags::SHARED, &file, 0)? };
        let pool = shared.shm.create_pool(file.as_fd(), bytes as i32, &shared.handle, ());
        let all = (0..count)
            .map(|number| {
                let used = Arc::new(AtomicBool::new(false));
                let buffer = pool.create_buffer(
                    (number * size * 4) as i32, width as i32, height as i32, width as i32 * 4,
                    wl_shm::Format::Argb8888, &shared.handle, used.clone(),
                );
                (buffer, used)
            })
            .collect();
        pool.destroy(); // The buffers keep it.
        Ok(Buffers { memory: memory.cast(), size, all })
    }

    /// One that the compositor does not read right now.
    fn take(&mut self) -> Option<(&wl_buffer::WlBuffer, &mut [u32])> {
        let number = self.all.iter().position(|(_, used)| !used.load(Ordering::Acquire))?;
        let (buffer, used) = &self.all[number];
        used.store(true, Ordering::Relaxed);
        // SAFETY: The memory has this many pixels for every buffer.
        let pixels = unsafe {
            std::slice::from_raw_parts_mut(self.memory.add(number * self.size), self.size)
        };
        Some((buffer, pixels))
    }
}

impl Drop for Buffers {
    fn drop(&mut self) {
        for (buffer, _) in &self.all {
            buffer.destroy();
        }
        // SAFETY: Nobody has the pixels any more. The compositor has its own mapping.
        let _ = unsafe { munmap(self.memory.cast(), self.size * 4 * self.all.len()) };
    }
}

/// What lies under the mouse.
#[derive(Clone, Copy, PartialEq)]
enum Under {
    Nothing,
    Game,
    Panel,
}

/// What the events change.
struct State {
    seat: Option<wl_seat::WlSeat>,
    cursors: Option<wp_cursor_shape_manager_v1::WpCursorShapeManagerV1>,
    has_pointer: bool,
    has_keyboard: bool,
    pointer: Option<wl_pointer::WlPointer>,
    cursor: Option<wp_cursor_shape_device_v1::WpCursorShapeDeviceV1>,
    keyboard: Option<wl_keyboard::WlKeyboard>,
    game: Option<ObjectId>,
    picture: Option<ObjectId>,
    under: Under,
    /// In pixels of the panel window.
    mouse: (i32, i32),
    /// Pixels in one unit of Wayland.
    density: f64,
    /// Of the picture, in the panel window.
    corner: (i32, i32),
    /// Since when the game window has the keyboard.
    focused: Option<Instant>,
    /// The panel uses it then.
    wants_keys: bool,
    held: [bool; KEYS.len()],
    shown: bool,
    events: Vec<Event>,
    /// When the keys and clicks in `events` have happened.
    times: Vec<u32>,
}

impl State {
    /// Listens to the mouse and the keyboard while there is a game window to follow.
    fn listen(&mut self, handle: &QueueHandle<Self>) {
        let Some(seat) = self.seat.as_ref().filter(|_| self.game.is_some()) else { return };
        if self.has_pointer && self.pointer.is_none() {
            let pointer = seat.get_pointer(handle, ());
            self.cursor = self.cursors.as_ref().map(|all| all.get_pointer(&pointer, handle, ()));
            self.pointer = Some(pointer);
        }
        if self.has_keyboard && self.keyboard.is_none() {
            self.keyboard = Some(seat.get_keyboard(handle, ()));
        }
    }

    fn ignore(&mut self) {
        if let Some(cursor) = self.cursor.take() {
            cursor.destroy();
        }
        if let Some(pointer) = self.pointer.take() {
            pointer.release();
        }
        if let Some(keyboard) = self.keyboard.take() {
            keyboard.release();
        }
        (self.under, self.focused, self.held) = (Under::Nothing, None, Default::default());
    }

    fn set_wants_keys(&mut self, wants: bool) {
        if std::mem::replace(&mut self.wants_keys, wants) && !wants {
            self.held = Default::default();
            self.events.push(Event::FocusLost);
        }
        self.tell_game();
    }

    fn tell_game(&self) {
        TAKES_KEYS.store(self.shown && self.wants_keys, Ordering::Relaxed);
    }

    fn move_mouse(&mut self, x: f64, y: f64) {
        let pixels = |units: f64| (units * self.density) as i32;
        self.mouse = (pixels(x) + self.corner.0, pixels(y) + self.corner.1);
        self.events.push(Event::Mouse(self.mouse.0, self.mouse.1));
    }
}

impl Dispatch<wl_seat::WlSeat, ()> for State {
    fn event(
        state: &mut Self, _: &wl_seat::WlSeat, event: wl_seat::Event, _: &(), _: &Connection,
        handle: &QueueHandle<Self>,
    ) {
        if let wl_seat::Event::Capabilities { capabilities: WEnum::Value(all) } = event {
            state.has_pointer = all.contains(wl_seat::Capability::Pointer);
            state.has_keyboard = all.contains(wl_seat::Capability::Keyboard);
            state.listen(handle);
        }
    }
}

impl Dispatch<wl_pointer::WlPointer, ()> for State {
    fn event(
        state: &mut Self, _: &wl_pointer::WlPointer, event: wl_pointer::Event, _: &(),
        _: &Connection, _: &QueueHandle<Self>,
    ) {
        match event {
            wl_pointer::Event::Enter { serial, surface, surface_x, surface_y } => {
                let surface = Some(surface.id());
                state.under = if surface == state.picture {
                    Under::Panel
                } else if surface == state.game {
                    Under::Game
                } else {
                    Under::Nothing
                };
                if state.under == Under::Panel {
                    if let Some(cursor) = &state.cursor {
                        cursor.set_shape(serial, wp_cursor_shape_device_v1::Shape::Default);
                    }
                    state.move_mouse(surface_x, surface_y);
                }
            }
            wl_pointer::Event::Leave { .. } => {
                if std::mem::replace(&mut state.under, Under::Nothing) == Under::Panel {
                    state.events.push(Event::MouseLeft);
                }
            }
            wl_pointer::Event::Motion { surface_x, surface_y, .. } if state.under == Under::Panel => {
                state.move_mouse(surface_x, surface_y);
            }
            wl_pointer::Event::Button { time, button: LEFT_BUTTON, state: button, .. } => {
                let pressed = button == WEnum::Value(wl_pointer::ButtonState::Pressed);
                let (x, y) = state.mouse;
                match (state.under, pressed) {
                    (Under::Panel, true) => {
                        state.set_wants_keys(true);
                        state.times.push(time);
                        state.events.push(Event::Press(x, y));
                    }
                    (Under::Panel, false) => state.events.push(Event::Release(x, y)),
                    // The player has chosen the game, unless this is how they came back to it.
                    (Under::Game, true)
                        if state.focused.is_some_and(|since| since.elapsed() > ENTERING) =>
                    {
                        state.set_wants_keys(false);
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_keyboard::WlKeyboard, ()> for State {
    fn event(
        state: &mut Self, _: &wl_keyboard::WlKeyboard, event: wl_keyboard::Event, _: &(),
        _: &Connection, _: &QueueHandle<Self>,
    ) {
        match event {
            wl_keyboard::Event::Enter { surface, .. } if Some(surface.id()) == state.game => {
                state.focused = Some(Instant::now());
                state.events.push(Event::Foreground);
            }
            wl_keyboard::Event::Leave { .. } if state.focused.take().is_some() => {
                state.held = Default::default();
                state.events.push(Event::FocusLost);
            }
            wl_keyboard::Event::Key { time, key, state: key_state, .. } => {
                let Some(at) = KEYS.iter().position(|(code, _)| *code == key) else { return };
                let down = match key_state {
                    WEnum::Value(wl_keyboard::KeyState::Pressed) => true,
                    WEnum::Value(wl_keyboard::KeyState::Released) => false,
                    _ => return, // It is still held.
                };
                let wanted = state.focused.is_some() && state.wants_keys;
                // A key that is already down belongs to whoever had the keyboard then.
                if std::mem::replace(&mut state.held[at], down && wanted) != (down && wanted) {
                    if down {
                        state.times.push(time);
                    }
                    state.events.push(Event::Key(KEYS[at].1, down));
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_buffer::WlBuffer, Arc<AtomicBool>> for State {
    fn event(
        _: &mut Self, _: &wl_buffer::WlBuffer, event: wl_buffer::Event, used: &Arc<AtomicBool>,
        _: &Connection, _: &QueueHandle<Self>,
    ) {
        if let wl_buffer::Event::Release = event {
            used.store(false, Ordering::Release);
        }
    }
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for State {
    fn event(
        _: &mut Self, _: &wl_registry::WlRegistry, _: wl_registry::Event, _: &GlobalListContents,
        _: &Connection, _: &QueueHandle<Self>,
    ) {
    }
}

delegate_noop!(State: wl_compositor::WlCompositor);
delegate_noop!(State: wl_region::WlRegion);
delegate_noop!(State: ignore wl_shm::WlShm);
delegate_noop!(State: wl_shm_pool::WlShmPool);
delegate_noop!(State: wl_subcompositor::WlSubcompositor);
delegate_noop!(State: wl_subsurface::WlSubsurface);
delegate_noop!(State: ignore wl_surface::WlSurface);
delegate_noop!(State: wp_cursor_shape_device_v1::WpCursorShapeDeviceV1);
delegate_noop!(State: wp_cursor_shape_manager_v1::WpCursorShapeManagerV1);
delegate_noop!(State: wp_viewport::WpViewport);
delegate_noop!(State: wp_viewporter::WpViewporter);

/// The surfaces of the panel over one game window.
struct Panel {
    target: Target,
    picture: Part,
    /// Around the picture, see `around`.
    sides: [Part; 4],
}

impl Panel {
    fn new(shared: &Shared, target: Target) -> Self {
        // All parts wait for the holder, so every change can be seen at once.
        let below = &target.holder.surface;
        let sides = [(); 4].map(|_| shared.part(below));
        let picture = shared.part(below);
        Panel { picture, sides, target }
    }

    fn all(&self) -> impl Iterator<Item = &Part> {
        self.sides.iter().chain([&self.picture, &self.target.holder])
    }
}

impl Drop for Panel {
    fn drop(&mut self) {
        self.all().for_each(Part::destroy);
    }
}

pub struct Shell {
    sdl: &'static Sdl,
    shared: &'static Shared,
    /// Never dropped: that would be too late after the game has closed the connection.
    queue: std::mem::ManuallyDrop<EventQueue<State>>,
    state: State,
    panel: Option<Panel>,
    pictures: Option<(usize, Buffers)>,
    /// Single pixels, they get bigger on the side of the compositor.
    colors: Buffers,
    glass: Option<Glass>,
    glass_pixels: Vec<u32>,
    opacity: f32,
    sizes: Option<[(i32, i32); 2]>,
    /// The sizes that the place of the panel belongs to.
    placed: Option<[(i32, i32); 2]>,
    size_check: Instant,
    layout: Layout,
    /// The sides have to be painted again.
    repaint: bool,
}

impl Shell {
    pub fn new(background: bool, color: u32) -> Result<Self, String> {
        let sdl = SDL.get().ok_or("There is no SDL")?;
        let shared = SHARED.get().and_then(Option::as_ref).ok_or("There is no Wayland")?;
        let queue = shared.queue.lock().unwrap_or_else(PoisonError::into_inner).take();
        let queue = queue.ok_or("The panel exists already")?;
        let colors = Buffers::new(shared, 1, 1, 32).map_err(|error| format!("Memory: {error}"))?;
        let state = State {
            seat: shared.globals.bind(&shared.handle, 5..=8, ()).ok(),
            cursors: shared.globals.bind(&shared.handle, 1..=1, ()).ok(),
            has_pointer: false,
            has_keyboard: false,
            pointer: None,
            cursor: None,
            keyboard: None,
            game: None,
            picture: None,
            under: Under::Nothing,
            mouse: (-1, -1),
            density: 1.0,
            corner: (0, 0),
            focused: None,
            wants_keys: false,
            held: Default::default(),
            shown: false,
            events: Vec::new(),
            times: Vec::new(),
        };
        Ok(Shell {
            sdl,
            shared,
            queue: std::mem::ManuallyDrop::new(queue),
            state,
            panel: None,
            pictures: None,
            colors,
            glass: (!background).then(|| Glass::new(color)),
            glass_pixels: vec![NOTHING; W * H],
            opacity: 0.0,
            sizes: None,
            placed: None,
            size_check: Instant::now(),
            layout: Layout::default(),
            repaint: true,
        })
    }

    pub fn attach(&mut self, game: Game) {
        let target = target().clone().filter(|target| target.id == game);
        let Some(target) = target else {
            self.sizes = None;
            return;
        };
        if self.panel.as_ref().is_none_or(|panel| panel.target.id != game) {
            self.state.ignore();
            self.panel = Some(Panel::new(self.shared, target));
            self.repaint = true;
        }
        if let Some(panel) = &self.panel {
            self.state.game = Some(panel.target.surface.clone());
            self.state.picture = Some(panel.picture.surface.id());
            self.sizes = self.sdl.sizes(&panel.target);
        }
        self.state.listen(&self.shared.handle);
    }

    pub fn detach(&mut self) {
        self.state.ignore();
        self.state.game = None;
    }

    pub fn game_state(&self) -> GameState {
        match self.sizes {
            Some([(w, h), _]) => GameState::Open(w, h),
            None => GameState::Gone,
        }
    }

    pub fn place(&mut self, layout: &Layout) {
        if !self.state.shown || *layout != self.layout || self.placed != self.sizes {
            (self.layout, self.placed) = (*layout, self.sizes);
            self.state.density =
                self.sizes.map_or(1.0, |[pixels, units]| pixels.0 as f64 / units.0 as f64);
            self.state.corner = (layout.picture_x, layout.picture_y);
            self.state.events.push(Event::Redraw);
        }
        self.state.shown = true;
        self.state.tell_game();
    }

    pub fn hide(&mut self) {
        if !std::mem::take(&mut self.state.shown) {
            return;
        }
        self.state.tell_game();
        self.repaint = true;
        if let Some(panel) = &self.panel {
            for part in panel.all() {
                part.surface.attach(None, 0, 0);
                part.surface.commit();
            }
            let _ = self.shared.connection.flush();
        }
    }

    pub fn take_keyboard(&mut self) {
        self.state.set_wants_keys(true);
    }

    pub fn return_keyboard(&mut self) {
        self.state.set_wants_keys(false);
    }

    /// The game window has got the keyboard.
    pub fn foreground_changed(&mut self, _settling: bool) {
        self.take_keyboard();
    }

    pub fn draw(&mut self, canvas: &Canvas, layout: &Layout, background: u32, repaint: bool) {
        self.repaint |= repaint;
        let Some(panel) = self.panel.as_ref().filter(|_| self.state.shown) else { return };
        let pixels = match &mut self.glass {
            Some(glass) => {
                glass.render(canvas, 1, &mut self.glass_pixels, true);
                &self.glass_pixels
            }
            None => &canvas.pixels,
        };
        let factor = layout.scale.min(MAX_FACTOR) as usize;
        if self.pictures.as_ref().is_none_or(|(old, _)| *old != factor) {
            self.pictures = Buffers::new(self.shared, W * factor, H * factor, 3)
                .ok()
                .map(|buffers| (factor, buffers));
        }
        let Some((_, pictures)) = &mut self.pictures else { return };

        let (density, Layout { x, y, .. }) = (self.state.density, *layout);
        let units = |pixels: i32| (pixels as f64 / density).round() as i32;
        // Nothing when there is no room for the part.
        let in_units = |[left, top, right, bottom]: [i32; 4]| {
            let [left, right] = [left, right].map(|pixels| units(x + pixels));
            let [top, bottom] = [top, bottom].map(|pixels| units(y + pixels));
            (left < right && top < bottom).then_some([left, top, right, bottom])
        };
        let (left, top) = (layout.picture_x, layout.picture_y);
        let (right, bottom) = (left + WIDTH * layout.scale, top + HEIGHT * layout.scale);
        let Some(place) = in_units([left, top, right, bottom]) else { return };
        // The compositor is slower than the panel. It gets the next picture.
        let Some((buffer, target)) = pictures.take() else { return };
        let strength = (self.opacity * 256.0) as u32;
        let opaque = if self.glass.is_none() { 0xFF000000 } else { 0 };
        enlarge(pixels, target, factor, |pixel| fade(pixel | opaque, strength));

        let show = |part: &Part, buffer: &wl_buffer::WlBuffer, place: [i32; 4]| {
            let [left, top, right, bottom] = place;
            part.role.set_position(left, top);
            part.view.set_destination(right - left, bottom - top);
            part.surface.attach(Some(buffer), 0, 0);
            part.surface.damage_buffer(0, 0, i32::MAX, i32::MAX);
            part.surface.commit();
        };
        show(&panel.picture, buffer, place);

        if std::mem::take(&mut self.repaint) {
            let color = if self.glass.is_none() { fade(background | opaque, strength) } else { 0 };
            for (part, place) in panel.sides.iter().zip(around(layout)) {
                let Some(place) = in_units(place) else {
                    part.surface.attach(None, 0, 0);
                    part.surface.commit();
                    continue;
                };
                // The compositor only gives back what it has got, so nothing is taken in vain.
                match self.colors.take() {
                    Some((buffer, pixel)) => {
                        pixel[0] = color;
                        show(part, buffer, place);
                    }
                    None => self.repaint = true,
                }
            }
            // It can not be seen, but the other parts need something to lie on.
            match self.colors.take() {
                Some((buffer, pixel)) => {
                    pixel[0] = 0;
                    let Part { surface, view, .. } = &panel.target.holder;
                    surface.attach(Some(buffer), 0, 0);
                    if let Some([_, (w, h)]) = self.placed {
                        view.set_destination(w, h);
                    }
                }
                None => self.repaint = true,
            }
        }
        panel.target.holder.surface.commit();
        let _ = self.shared.connection.flush();
    }

    pub fn set_opacity(&mut self, opacity: f32) -> bool {
        std::mem::replace(&mut self.opacity, opacity) != opacity
    }

    pub fn has_background(&self) -> bool {
        self.glass.is_none()
    }

    pub fn bring_background(&mut self) {
        self.glass = None;
    }

    pub fn wait(
        &mut self,
        waker: &Waker,
        deadline: Option<Instant>,
        events: &mut Vec<Event>,
        inputs: &mut Inputs,
    ) -> Result<(), String> {
        let failed = |error: &dyn std::fmt::Display| format!("Wayland: {error}");
        if !self.state.shown && self.state.events.is_empty() {
            // The events of the game itself would wake this thread up all the time.
            sleep_until(deadline, waker, None)?;
            return Ok(());
        }
        self.queue.dispatch_pending(&mut self.state).map_err(|error| failed(&error))?;
        self.queue.flush().map_err(|error| failed(&error))?;
        if let Some(guard) = self.queue.prepare_read() {
            let check = self.size_check;
            let deadline = match deadline {
                _ if !self.state.events.is_empty() => Instant::now(),
                Some(deadline) => deadline.min(check),
                None => check,
            };
            // The game may be waiting for the same events, so this thread only reads when there is
            // something. Otherwise it would wait for the game.
            if sleep_until(Some(deadline), waker, Some(guard.connection_fd()))? {
                match guard.read() {
                    Err(WaylandError::Io(error)) if error.kind() == std::io::ErrorKind::WouldBlock => {}
                    Err(error) => return Err(failed(&error)),
                    Ok(_) => {}
                }
            }
        }
        self.queue.dispatch_pending(&mut self.state).map_err(|error| failed(&error))?;

        if Instant::now() >= self.size_check {
            self.size_check = Instant::now() + SIZE_CHECK;
            let sizes = self.panel.as_ref().and_then(|panel| self.sdl.sizes(&panel.target));
            if sizes != self.sizes {
                self.sizes = sizes;
                self.state.events.push(Event::GameChanged);
            }
        }
        for time in self.state.times.drain(..) {
            inputs.add(since(time));
        }
        events.append(&mut self.state.events);
        Ok(())
    }
}

impl Drop for Shell {
    fn drop(&mut self) {
        self.state.ignore();
        TAKES_KEYS.store(false, Ordering::Relaxed);
        if let Some(panel) = self.panel.take() {
            drop(panel);
            *target() = None;
        }
        if let Some(seat) = self.state.seat.take() {
            seat.release();
        }
        let _ = self.shared.connection.flush();
    }
}

/// `factor` times bigger in both directions.
fn enlarge(source: &[u32], target: &mut [u32], factor: usize, color: impl Fn(u32) -> u32) {
    let width = W * factor;
    for (line, lines) in source.chunks_exact(W).zip(target.chunks_exact_mut(width * factor)) {
        let (first, others) = lines.split_at_mut(width);
        for (pixel, output) in line.iter().zip(first.chunks_exact_mut(factor)) {
            output.fill(color(*pixel));
        }
        for other in others.chunks_exact_mut(width) {
            other.copy_from_slice(first);
        }
    }
}

/// All four parts of a color, multiplied by `strength` / 256.
fn fade(pixel: u32, strength: u32) -> u32 {
    let (even, odd) = (pixel & 0x00FF00FF, pixel >> 8 & 0x00FF00FF);
    (even * strength >> 8 & 0x00FF00FF) | (odd * strength & 0xFF00FF00)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_fade_all_at_once() {
        assert_eq!(fade(0xFFEF323D, 256), 0xFFEF323D);
        assert_eq!(fade(0xFFEF323D, 128), 0x7F77191E);
        assert_eq!(fade(0xFFFFFFFF, 0), 0);
    }

    #[test]
    fn every_pixel_gets_bigger() {
        let source: Vec<u32> = (0..(W * H) as u32).collect();
        let mut target = vec![0; W * H * 9];
        enlarge(&source, &mut target, 3, |pixel| pixel + 1);
        for (x, y) in [(0, 0), (1, 1), (W - 1, 0), (17, 90), (W - 1, H - 1)] {
            for (dx, dy) in [(0, 0), (2, 1), (1, 2)] {
                let at = (y * 3 + dy) * W * 3 + x * 3 + dx;
                assert_eq!(target[at], source[y * W + x] + 1, "{x} {y}");
            }
        }
    }
}
