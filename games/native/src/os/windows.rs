//! The panel is a separate top-level window without a parent or an owner. Either one would make
//! Windows attach the input queues of both threads, and the panel would then freeze together
//! with the game: https://devblogs.microsoft.com/oldnewthing/20130412-00/?p=4683
//!
//! For the same reason nothing here may send a message to the game window. GetWindowText on a
//! window of the same process does exactly that, so windows are recognized by their class.

use std::cell::RefCell;
use std::ptr::{null, null_mut};
use std::time::Instant;

use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::*;
use windows_sys::Win32::System::SystemInformation::GetTickCount;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::System::WindowsProgramming::QueryThreadCycleTime;
use windows_sys::Win32::UI::Accessibility::*;
use windows_sys::Win32::UI::Controls::WM_MOUSELEAVE;
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::core::{BOOL, PCWSTR, w};

use super::{Cycles, Event, GameState, Inputs, Key};
use crate::canvas::Canvas;
use crate::glass::{Area, Glass};
use crate::panel::{HEIGHT, WIDTH};
use crate::window::Layout;

const CLASS: PCWSTR = w!("LoadingGamesPanel");

// Physical keys, so WASD works with any keyboard layout.
const SCAN_W: u32 = 0x11;
const SCAN_S: u32 = 0x1F;

/// Wakes the panel thread up. An auto-reset event, stored as a number because raw handles are not
/// `Sync`.
pub struct Waker(usize);

impl Waker {
    pub fn new() -> Option<Self> {
        let event = unsafe { CreateEventW(null(), 0, 0, null()) };
        (!event.is_null()).then_some(Waker(event as usize))
    }

    pub fn wake(&self) {
        unsafe { SetEvent(self.0 as HANDLE) };
    }
}

pub use std::thread::sleep as pause;

/// Only under Wayland the panel is a part of the game window.
pub fn window_closes() -> bool {
    false
}

pub fn takes_keys_of_game() -> bool {
    false
}

/// Only macOS needs the main thread.
pub fn window_shown() {}

pub fn prepare_thread() {
    unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        // Mod loading keeps every core busy. This thread needs about 1% of one core, but it needs
        // it on time, otherwise a frame waits in the queue behind the loading threads.
        SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
    }
}

/// The processor's constant-rate counter. GetThreadTimes is useless here, it counts whole timer
/// ticks and this thread wakes up on them.
pub fn cycles() -> Cycles {
    let mut thread = 0;
    unsafe { QueryThreadCycleTime(GetCurrentThread(), &mut thread) };
    Cycles { all: unsafe { std::arch::x86_64::_rdtsc() }, thread }
}

pub type Game = HWND;

/// The visible window of the game: Minecraft makes it with GLFW, since 26.3 with SDL.
pub fn find_game() -> Option<Game> {
    extern "system" fn check(hwnd: HWND, found: LPARAM) -> BOOL {
        let mut pid = 0;
        let mut class = [0u16; 16];
        unsafe {
            GetWindowThreadProcessId(hwnd, &mut pid);
            if pid != GetCurrentProcessId() || IsWindowVisible(hwnd) == 0 {
                return 1;
            }
            let length = GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32);
            let class = &class[..length as usize];
            // GLFW's hidden helper window has the class "GLFW3 Helper".
            if !["GLFW30", "SDL_app"].iter().any(|name| name.encode_utf16().eq(class.iter().copied())) {
                return 1;
            }
            *(found as *mut HWND) = hwnd;
        }
        0
    }
    let mut found: HWND = null_mut();
    unsafe { EnumWindows(Some(check), &raw mut found as LPARAM) };
    (!found.is_null()).then_some(found)
}

thread_local! {
    /// Filled by the window procedure and the hooks, emptied by `Shell::wait`. Callbacks can run
    /// in the middle of most window functions, so they only take notes.
    static EVENTS: RefCell<Vec<Event>> = RefCell::new(Vec::with_capacity(64));
}

fn push(event: Event) {
    EVENTS.with_borrow_mut(|events| events.push(event));
}

extern "system" fn window_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let (x, y) = (lparam as i16 as i32, (lparam >> 16) as i16 as i32);
    match msg {
        WM_PAINT => {
            // ValidateRect alone is not enough when another program takes a picture of the hidden
            // panel: this message would then come again and again, forever.
            let mut paint = PAINTSTRUCT::default();
            unsafe {
                BeginPaint(hwnd, &mut paint);
                EndPaint(hwnd, &paint);
            }
            push(Event::Redraw);
        }
        WM_ERASEBKGND => return 1,
        // Bit 30 is set for repeats of a key that is being held.
        WM_KEYDOWN if lparam & 1 << 30 != 0 => {}
        WM_KEYDOWN | WM_KEYUP => {
            let key = match (wparam as VIRTUAL_KEY, (lparam >> 16) as u32 & 0xFF) {
                (VK_SPACE, _) => Key::Action,
                (VK_TAB, _) => Key::Next,
                (VK_ESCAPE, _) => Key::Close,
                (VK_F11, _) => Key::FullScreen,
                (VK_UP, _) | (_, SCAN_W) => Key::Up,
                (VK_DOWN, _) | (_, SCAN_S) => Key::Down,
                _ => return 0,
            };
            push(Event::Key(key, msg == WM_KEYDOWN));
        }
        WM_MOUSEMOVE => push(Event::Mouse(x, y)),
        WM_MOUSELEAVE => push(Event::MouseLeft),
        WM_LBUTTONDOWN => push(Event::Press(x, y)),
        WM_LBUTTONUP => push(Event::Release(x, y)),
        WM_KILLFOCUS => push(Event::FocusLost),
        WM_CLOSE => push(Event::Key(Key::Close, true)),
        _ => return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
    0
}

extern "system" fn hook_proc(
    _hook: HWINEVENTHOOK,
    event: u32,
    _hwnd: HWND,
    object: i32,
    _child: i32,
    _thread: u32,
    _time: u32,
) {
    if event == EVENT_SYSTEM_FOREGROUND {
        push(Event::Foreground);
    } else if object == OBJID_WINDOW {
        // Cursor moves also arrive as location changes; those have another object id.
        push(Event::GameChanged);
    }
}

fn last_error(what: &str) -> String {
    format!("{what} failed, code {}", unsafe { GetLastError() })
}

/// GLFW makes a full screen window topmost, borderless and exactly as big as the monitor. Borderless
/// window mods do not make it topmost, and their window behaves like any other.
fn is_full_screen(game: HWND) -> bool {
    unsafe {
        let mut window = RECT::default();
        let mut monitor =
            MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        GetWindowRect(game, &mut window);
        GetMonitorInfoW(MonitorFromWindow(game, MONITOR_DEFAULTTONEAREST), &mut monitor);
        let screen = monitor.rcMonitor;
        is_topmost(game)
            && GetWindowLongPtrW(game, GWL_STYLE) as u32 & WS_CAPTION != WS_CAPTION
            && (window.left, window.top) == (screen.left, screen.top)
            && (window.right, window.bottom) == (screen.right, screen.bottom)
    }
}

fn is_topmost(hwnd: HWND) -> bool {
    unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST != 0 }
}

/// Events of the game window. They exist only while the panel is open: in the world the hidden
/// panel must not wake up at all.
struct Hooks([HWINEVENTHOOK; 4]);

impl Hooks {
    fn new(game: HWND) -> Self {
        let mut pid = 0;
        let thread = unsafe { GetWindowThreadProcessId(game, &mut pid) };
        let hook = |first, last, pid, thread| unsafe {
            SetWinEventHook(
                first, last, null_mut(), Some(hook_proc), pid, thread, WINEVENT_OUTOFCONTEXT,
            )
        };
        Hooks([
            hook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, 0, 0),
            hook(EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND, pid, thread),
            hook(EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE, pid, thread),
            hook(EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE, pid, thread),
        ])
    }
}

impl Drop for Hooks {
    fn drop(&mut self) {
        for hook in self.0 {
            unsafe { UnhookWinEvent(hook) };
        }
    }
}

/// The panel window together with the game window that it lies on.
pub struct Shell {
    hwnd: HWND,
    dc: HDC,
    timer: HANDLE,
    instance: HINSTANCE,
    game: Game,
    /// Used instead of `dc` when the background is switched off.
    glass: Option<LayeredPicture>,
    opacity: f32,
    tracking_mouse: bool,
    previous_foreground: HWND,
    /// Set while the panel is open.
    hooks: Option<Hooks>,
    armed: Option<Instant>,
    pub inputs: Inputs,
}

impl Shell {
    /// The window stays hidden until it gets its place. Without `background` only the game itself
    /// will be seen.
    pub fn new(game: Game, background: bool, color: u32) -> Result<Self, String> {
        let mut instance = null_mut();
        let hwnd = unsafe {
            let flags =
                GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT;
            GetModuleHandleExW(flags, window_proc as *const () as *const u16, &mut instance);
            RegisterClassW(&WNDCLASSW {
                style: CS_OWNDC | CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(window_proc),
                hInstance: instance,
                hCursor: LoadCursorW(null_mut(), IDC_ARROW),
                lpszClassName: CLASS,
                ..Default::default()
            });
            // A tool window has no taskbar button and is skipped by Alt+Tab.
            let style = WS_EX_TOOLWINDOW | if background { 0 } else { WS_EX_LAYERED };
            CreateWindowExW(
                style, CLASS, w!("Loading Games"), WS_POPUP, 0, 0, 1, 1,
                null_mut(), null_mut(), instance, null(),
            )
        };
        if hwnd.is_null() {
            return Err(last_error("CreateWindowExW"));
        }
        let timer = unsafe {
            let high = CreateWaitableTimerExW(
                null(), null(), CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS,
            );
            // Windows before 10 1803 has no high resolution timers.
            if high.is_null() {
                CreateWaitableTimerExW(null(), null(), 0, TIMER_ALL_ACCESS)
            } else {
                high
            }
        };
        if timer.is_null() {
            return Err(last_error("CreateWaitableTimerExW"));
        }
        let mut shell = Self::around(hwnd, game, timer, instance);
        shell.glass = (!background).then(|| LayeredPicture::new(color));
        Ok(shell)
    }

    fn around(hwnd: HWND, game: Game, timer: HANDLE, instance: HINSTANCE) -> Self {
        let dc = unsafe { GetDC(hwnd) };
        unsafe { SetStretchBltMode(dc, COLORONCOLOR) };
        Shell {
            hwnd,
            dc,
            timer,
            instance,
            game,
            glass: None,
            opacity: 0.0,
            tracking_mouse: false,
            previous_foreground: null_mut(),
            hooks: None,
            armed: None,
            inputs: Inputs::default(),
        }
    }

    /// Starts to follow the game window. It is a new one if the old one has been replaced.
    pub fn attach(&mut self, game: Game) {
        self.game = game;
        self.hooks = Some(Hooks::new(game));
        self.previous_foreground = null_mut();
    }

    /// From now on nothing of what happens to the game window wakes this thread up.
    pub fn detach(&mut self) {
        self.hooks = None;
    }

    pub fn game_state(&self) -> GameState {
        unsafe {
            if IsWindow(self.game) == 0 {
                return GameState::Gone;
            }
            let mut client = RECT::default();
            GetClientRect(self.game, &mut client);
            if IsWindowVisible(self.game) == 0 {
                GameState::Gone
            } else if IsIconic(self.game) != 0 || client.right == 0 {
                GameState::Minimized
            } else {
                GameState::Open(client.right, client.bottom)
            }
        }
    }

    /// Shows the panel at its place over the game.
    pub fn place(&mut self, layout: &Layout) {
        let mut origin = POINT::default();
        let Layout { x, y, w, h, .. } = *layout;
        let flags = SWP_NOACTIVATE | SWP_NOZORDER | SWP_SHOWWINDOW;
        unsafe {
            ClientToScreen(self.game, &mut origin);
            SetWindowPos(self.hwnd, null_mut(), origin.x + x, origin.y + y, w, h, flags);
        }
    }

    pub fn hide(&mut self) {
        unsafe { ShowWindow(self.hwnd, SW_HIDE) };
    }

    /// A hidden panel does not take it.
    pub fn take_keyboard(&self) {
        unsafe {
            if IsWindowVisible(self.hwnd) != 0 {
                SetForegroundWindow(self.hwnd);
            }
        }
    }

    /// The game sees the release of the mouse button wherever it happens.
    pub fn wait_for_release(&self) {}

    /// Gives the keyboard back to the game, if the panel has it.
    pub fn return_keyboard(&self) {
        unsafe {
            if GetForegroundWindow() == self.hwnd {
                SetForegroundWindow(self.game);
            }
        }
    }

    /// The player has switched to another window.
    ///
    /// `settling` means that the game has just replaced its window or switched the full screen:
    /// nobody has chosen the window.
    pub fn foreground_changed(&mut self, settling: bool) {
        self.restack();
        unsafe {
            let foreground = GetForegroundWindow();
            let came_from_elsewhere = settling || self.previous_foreground != self.hwnd;
            self.previous_foreground = foreground;
            // Take the keyboard when the player comes to the game from another program. A click
            // from the panel to the game window is a choice, and a pressed button may be the start
            // of dragging the window.
            let dragging = GetAsyncKeyState(VK_LBUTTON as i32) < 0;
            if foreground == self.game && came_from_elsewhere && !dragging {
                self.take_keyboard();
            }
            // A full screen game would stay above the program that the player has switched to.
            // GLFW minimizes it, but LoadingGamesMod switches that off while the panel is open.
            let left = !foreground.is_null() && foreground != self.game && foreground != self.hwnd;
            if left && is_full_screen(self.game) {
                ShowWindowAsync(self.game, SW_MINIMIZE);
            }
        }
    }

    /// Above everything while the player is in the game, otherwise right above the game window
    /// and below whatever covers it.
    pub fn restack(&mut self) {
        const FLAGS: SET_WINDOW_POS_FLAGS = SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE;
        unsafe {
            let foreground = GetForegroundWindow();
            if foreground == self.hwnd || foreground == self.game {
                SetWindowPos(self.hwnd, HWND_TOPMOST, 0, 0, 0, 0, FLAGS);
                return;
            }
            let above_game = GetWindow(self.game, GW_HWNDPREV);
            if above_game == self.hwnd {
                return;
            }
            let covered = !above_game.is_null() && !is_topmost(above_game);
            let place = if covered { above_game } else { HWND_NOTOPMOST };
            SetWindowPos(self.hwnd, place, 0, 0, 0, 0, FLAGS);
        }
    }

    /// `repaint` also paints the area around the picture.
    pub fn draw(&mut self, canvas: &Canvas, layout: &Layout, background: u32, repaint: bool) {
        if let Some(glass) = &mut self.glass {
            glass.show(self.hwnd, canvas, layout.scale, self.opacity);
            return;
        }
        if repaint {
            self.fill_around(layout, background);
        }
        let info = bitmap_info(WIDTH, HEIGHT);
        let Layout { picture_x: x, picture_y: y, scale, .. } = *layout;
        let (w, h) = (WIDTH * scale, HEIGHT * scale);
        let pixels = canvas.pixels.as_ptr().cast();
        unsafe {
            StretchDIBits(
                self.dc, x, y, w, h, 0, 0, WIDTH, HEIGHT, pixels, &info, DIB_RGB_COLORS, SRCCOPY,
            );
        }
    }

    fn fill_around(&self, layout: &Layout, background: u32) {
        let Layout { w, h, picture_x: x, picture_y: y, scale, .. } = *layout;
        let (right, bottom) = (x + WIDTH * scale, y + HEIGHT * scale);
        let [_, red, green, blue] = background.to_be_bytes();
        unsafe {
            let brush = CreateSolidBrush(u32::from_le_bytes([red, green, blue, 0]));
            for (left, top, right, bottom) in
                [(0, 0, w, y), (0, bottom, w, h), (0, y, x, bottom), (right, y, w, bottom)]
            {
                FillRect(self.dc, &RECT { left, top, right, bottom }, brush);
            }
            DeleteObject(brush);
        }
    }

    /// Layered windows are drawn by the processor, so the window is one only during a fade.
    /// Returns true when everything has to be painted again.
    pub fn set_opacity(&mut self, opacity: f32) -> bool {
        self.opacity = opacity;
        if self.glass.is_some() {
            return false; // Shown together with the next frame.
        }
        unsafe {
            let style = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE);
            let layered = WS_EX_LAYERED as isize;
            let wanted = if opacity < 1.0 { style | layered } else { style & !layered };
            if wanted != style {
                SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, wanted);
            }
            if opacity < 1.0 {
                SetLayeredWindowAttributes(self.hwnd, 0, (opacity * 255.0) as u8, LWA_ALPHA);
            }
            wanted != style
        }
    }

    pub fn has_background(&self) -> bool {
        self.glass.is_none()
    }

    /// Turns into a usual window.
    pub fn bring_background(&mut self) {
        if self.glass.take().is_some() {
            // Has to be switched off once, or set_opacity would have no effect.
            unsafe {
                let style = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE);
                SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, style & !(WS_EX_LAYERED as isize));
            }
        }
    }

    /// Sleeps until the deadline, the waker or something that happens to one of the windows.
    pub fn wait(
        &mut self,
        waker: &Waker,
        deadline: Option<Instant>,
        events: &mut Vec<Event>,
    ) -> Result<(), String> {
        if let Some(deadline) = deadline
            && self.armed != Some(deadline)
        {
            // Negative means relative, in units of 100 ns.
            let delay = deadline.saturating_duration_since(Instant::now());
            let due = -((delay.as_nanos() / 100) as i64).max(1);
            unsafe { SetWaitableTimer(self.timer, &due, 0, None, null(), 0) };
            self.armed = Some(deadline);
        }
        let handles = [waker.0 as HANDLE, self.timer];
        let signal = unsafe {
            let count = if deadline.is_some() { 2 } else { 1 };
            MsgWaitForMultipleObjectsEx(
                count, handles.as_ptr(), INFINITE, QS_ALLINPUT, MWMO_INPUTAVAILABLE,
            )
        };
        if signal == WAIT_FAILED {
            return Err(last_error("MsgWaitForMultipleObjectsEx"));
        }
        if signal == WAIT_OBJECT_0 + 1 {
            self.armed = None;
        }

        let mut msg = MSG::default();
        while unsafe { PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) } != 0 {
            if matches!(msg.message, WM_KEYDOWN | WM_LBUTTONDOWN) {
                let delay = unsafe { GetTickCount() }.wrapping_sub(msg.time);
                self.inputs.add(delay);
            }
            unsafe { DispatchMessageW(&msg) };
        }
        EVENTS.with_borrow_mut(|queue| events.append(queue));
        for event in events {
            match event {
                Event::Mouse(..) if !self.tracking_mouse => self.track_mouse(),
                Event::MouseLeft => self.tracking_mouse = false,
                _ => {}
            }
        }
        Ok(())
    }

    /// Asks for one WM_MOUSELEAVE.
    fn track_mouse(&mut self) {
        let mut request = TRACKMOUSEEVENT {
            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
            dwFlags: TME_LEAVE,
            hwndTrack: self.hwnd,
            dwHoverTime: 0,
        };
        self.tracking_mouse = unsafe { TrackMouseEvent(&mut request) } != 0;
    }
}

impl Drop for Shell {
    fn drop(&mut self) {
        unsafe {
            ReleaseDC(self.hwnd, self.dc);
            DestroyWindow(self.hwnd);
            UnregisterClassW(CLASS, self.instance);
            CloseHandle(self.timer);
        }
    }
}

/// 0xAARRGGBB, top row first.
fn bitmap_info(width: i32, height: i32) -> BITMAPINFO {
    BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..Default::default()
        },
        ..Default::default()
    }
}

/// A picture with transparency for a layered window. LWA_COLORKEY could leave out one color, but
/// clicks on that color would go to the window below.
struct LayeredPicture {
    glass: Glass,
    surface: Option<Surface>,
    opacity: u8,
}

impl LayeredPicture {
    fn new(background: u32) -> Self {
        LayeredPicture { glass: Glass::new(background), surface: None, opacity: 0 }
    }

    fn show(&mut self, hwnd: HWND, canvas: &Canvas, scale: i32, opacity: f32) {
        let known = self.surface.as_ref().is_some_and(|surface| surface.scale == scale);
        if !known {
            self.surface = None; // The old one is freed first.
            self.surface = Surface::new(scale);
        }
        let Some(surface) = &mut self.surface else { return };
        let changed = self.glass.render(canvas, scale as usize, surface.pixels(), known);
        let changed = changed.map(|Area { x, y }| RECT {
            left: x.start as i32,
            top: y.start as i32,
            right: x.end as i32,
            bottom: y.end as i32,
        });
        let opacity = (opacity * 255.0) as u8;
        let faded = std::mem::replace(&mut self.opacity, opacity) != opacity;
        if changed.is_none() && !faded {
            return;
        }
        let size = SIZE { cx: WIDTH * scale, cy: HEIGHT * scale };
        let origin = POINT::default();
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: opacity,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let info = UPDATELAYEREDWINDOWINFO {
            cbSize: size_of::<UPDATELAYEREDWINDOWINFO>() as u32,
            hdcDst: null_mut(),
            pptDst: null(),
            psize: &size,
            hdcSrc: surface.dc,
            pptSrc: &origin,
            crKey: 0,
            pblend: &blend,
            dwFlags: ULW_ALPHA,
            prcDirty: match &changed {
                Some(part) if !faded => part,
                _ => null(),
            },
        };
        unsafe { UpdateLayeredWindowIndirect(hwnd, &info) };
    }
}

/// The scaled picture in memory that Windows can read.
struct Surface {
    dc: HDC,
    bitmap: HBITMAP,
    pixels: *mut u32,
    scale: i32,
}

impl Surface {
    fn new(scale: i32) -> Option<Self> {
        if scale < 1 {
            return None;
        }
        let info = bitmap_info(WIDTH * scale, HEIGHT * scale);
        let mut pixels = null_mut();
        unsafe {
            let bitmap =
                CreateDIBSection(null_mut(), &info, DIB_RGB_COLORS, &mut pixels, null_mut(), 0);
            if bitmap.is_null() {
                return None;
            }
            let dc = CreateCompatibleDC(null_mut());
            SelectObject(dc, bitmap);
            Some(Surface { dc, bitmap, pixels: pixels.cast(), scale })
        }
    }

    fn pixels(&mut self) -> &mut [u32] {
        let length = (WIDTH * HEIGHT * self.scale * self.scale) as usize;
        unsafe { std::slice::from_raw_parts_mut(self.pixels, length) }
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        // The bitmap can not be deleted while the DC holds it.
        unsafe {
            DeleteDC(self.dc);
            DeleteObject(self.bitmap);
        }
    }
}

/// `cargo test --release cost -- --ignored --nocapture` prints the price of one frame.
#[cfg(test)]
mod cost {
    use super::*;
    use crate::theme::RED;

    /// Without the background most of the window can not be seen, but it has to catch the clicks.
    #[test]
    #[ignore = "opens windows above all others"]
    fn a_window_without_background_catches_clicks_and_fades() {
        const SIDE: i32 = 60;
        let mut canvas = Canvas::new(WIDTH, HEIGHT);
        canvas.fill(0, 0, SIDE, SIDE, 0xFFFFFF);
        let open = |style| unsafe {
            CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | style, w!("STATIC"), null(),
                // 0x100 is SS_NOTIFY: other static controls let the clicks through.
                WS_POPUP | WS_VISIBLE | 0x100, 0, 0, WIDTH, HEIGHT, null_mut(), null_mut(),
                null_mut(), null(),
            )
        };
        unsafe {
            let below = open(0);
            let dc = GetDC(below);
            let all = RECT { left: 0, top: 0, right: WIDTH, bottom: HEIGHT };
            FillRect(dc, &all, GetStockObject(BLACK_BRUSH));
            ReleaseDC(below, dc);
            let hwnd = open(WS_EX_LAYERED);
            let mut glass = LayeredPicture::new(0);
            let screen = GetDC(null_mut());
            // Both points lie inside of the two windows above.
            let mut look = |opacity| {
                glass.show(hwnd, &canvas, 1, opacity);
                std::thread::sleep(std::time::Duration::from_millis(100));
                [(SIDE / 2, SIDE / 2), (WIDTH / 2, HEIGHT / 2)]
                    .map(|(x, y)| GetPixel(screen, x, y) & 0xFF)
            };
            let seen = [1.0, 0.5, 0.0, 1.0].map(&mut look);
            let found = [(5, 5), (WIDTH / 2, HEIGHT / 2), (WIDTH - 1, HEIGHT - 1)]
                .map(|(x, y)| WindowFromPoint(POINT { x, y }) == hwnd);
            ReleaseDC(null_mut(), screen);
            DestroyWindow(hwnd);
            DestroyWindow(below);
            assert_eq!(found, [true; 3]);
            assert_eq!([seen[0], seen[2], seen[3]], [[255, 0], [0, 0], [255, 0]]);
            assert!((120..=135).contains(&seen[1][0]) && seen[1][1] == 0, "{seen:?}");
        }
    }

    #[test]
    #[ignore = "opens a window, prints numbers"]
    fn cost_of_a_frame() {
        const FRAMES: u32 = 3000;
        for (scale, game, background) in [
            (2, 0, true), (4, 0, true), (2, 1, true), (2, 2, true),
            (2, 0, false), (4, 0, false), (2, 1, false), (4, 1, false), (2, 2, false),
        ] {
            let (w, h) = (WIDTH * scale, HEIGHT * scale);
            let hwnd = unsafe {
                CreateWindowExW(
                    WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | if background { 0 } else { WS_EX_LAYERED },
                    w!("STATIC"), null(), WS_POPUP | WS_VISIBLE, 0, 0, w, h,
                    null_mut(), null_mut(), null_mut(), null(),
                )
            };
            let mut shell = Shell::around(hwnd, null_mut(), null_mut(), null_mut());
            shell.glass = (!background).then(|| LayeredPicture::new(RED.background));
            shell.opacity = 1.0;
            let layout = Layout { w, h, scale, ..Layout::default() };
            let mut canvas = Canvas::new(WIDTH, HEIGHT);
            let mut panel = crate::panel::tests::autoplaying(game);
            panel.action();
            let mut run = |present: bool| {
                let (clock, start) = (Instant::now(), cycles());
                for _ in 0..FRAMES {
                    panel.step();
                    panel.draw(&mut canvas);
                    if present {
                        shell.draw(&canvas, &layout, RED.background, false);
                    }
                }
                let mut used = Cycles::default();
                used.add_since(start, cycles());
                used.share() / 100.0 * clock.elapsed().as_secs_f64() * 1e6 / FRAMES as f64
            };
            println!("x{scale}, game {game}, background {background}: picture {:.0} us, with output {:.0} us", run(false), run(true));
        }
    }
}
