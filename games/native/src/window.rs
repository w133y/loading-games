//! The panel window: finds the game window, stays on top of it, collects input, paces frames.
//!
//! The panel is a separate top-level window without a parent or an owner. Either one would make
//! Windows attach the input queues of both threads, and the panel would then freeze together
//! with the game: https://devblogs.microsoft.com/oldnewthing/20130412-00/?p=4683
//!
//! For the same reason nothing here may send a message to the game window. GetWindowText on a
//! window of the same process does exactly that, so windows are recognized by their class.

use std::cell::RefCell;
use std::ops::Range;
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};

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
use windows_sys::core::{BOOL, w};

use crate::canvas::Canvas;
use crate::glass::Glass;
use crate::panel::{HEIGHT, Panel, Settings, WIDTH};
use crate::scores::GAMES;
use crate::theme::Theme;
use crate::{Link, Log, Options, Request, scores};

const FIND_INTERVAL: Duration = Duration::from_millis(50);
/// The rules move this much at once, however often the panel is drawn.
const STEP: Duration = Duration::from_nanos(1_000_000_000 / 60);
/// After a longer gap the game continues from where it was instead of catching up.
const MAX_CATCH_UP: u32 = 6;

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

// Physical keys, so WASD works with any keyboard layout.
const SCAN_W: u32 = 0x11;
const SCAN_S: u32 = 0x1F;

enum Event {
    Paint,
    Key { scan: u32, code: VIRTUAL_KEY, down: bool },
    Mouse(i32, i32),
    MouseLeft,
    Press(i32, i32),
    Release(i32, i32),
    FocusLost,
    /// The game window moved, was resized, minimized, restored or destroyed.
    GameChanged,
    Foreground,
    Close,
}

thread_local! {
    /// Filled by the window procedure and the hooks, emptied by the main loop. Callbacks can run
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
            unsafe { ValidateRect(hwnd, null()) };
            push(Event::Paint);
        }
        WM_ERASEBKGND => return 1,
        // Bit 30 is set for repeats of a key that is being held.
        WM_KEYDOWN if lparam & 1 << 30 != 0 => {}
        WM_KEYDOWN | WM_KEYUP => push(Event::Key {
            scan: (lparam >> 16) as u32 & 0xFF,
            code: wparam as VIRTUAL_KEY,
            down: msg == WM_KEYDOWN,
        }),
        WM_MOUSEMOVE => push(Event::Mouse(x, y)),
        WM_MOUSELEAVE => push(Event::MouseLeft),
        WM_LBUTTONDOWN => push(Event::Press(x, y)),
        WM_LBUTTONUP => push(Event::Release(x, y)),
        WM_KILLFOCUS => push(Event::FocusLost),
        WM_CLOSE => push(Event::Close),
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

/// The visible GLFW window of this process.
fn find_game() -> Option<HWND> {
    extern "system" fn check(hwnd: HWND, found: LPARAM) -> BOOL {
        let mut pid = 0;
        let mut class = [0u16; 16];
        unsafe {
            GetWindowThreadProcessId(hwnd, &mut pid);
            if pid != GetCurrentProcessId() || IsWindowVisible(hwnd) == 0 {
                return 1;
            }
            let length = GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32);
            // GLFW's hidden helper window has the class "GLFW3 Helper".
            if !class[..length as usize].iter().copied().eq("GLFW30".encode_utf16()) {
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

fn wait_for_game(link: &Link, timeout: Duration) -> Option<HWND> {
    let start = Instant::now();
    while start.elapsed() < timeout && link.lock().finish.is_none() {
        if let Some(game) = find_game() {
            return Some(game);
        }
        std::thread::sleep(FIND_INTERVAL);
    }
    None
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

/// Everything is in physical pixels.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
struct Layout {
    /// The panel window inside the client area of the game.
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    /// The picture inside the panel window. The rest is painted as the game background.
    picture_x: i32,
    picture_y: i32,
    scale: i32,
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

    let x0 = x.min((left + covered.x.start * fit).floor());
    let y0 = y.min((top + covered.y.start * fit).floor());
    let x1 = (x + picture_w).max((left + covered.x.end * fit).ceil());
    let y1 = (y + picture_h).max((top + covered.y.end * fit).ceil());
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
    playing: Cycles,
    idle: Cycles,
    slowest_input_ms: u32,
    inputs: u32,
    /// Start of the current stretch of playing or idling.
    since: Option<Cycles>,
}

/// The processor's constant-rate counter: all that passed and those this thread was running for.
/// GetThreadTimes is useless here, it counts whole timer ticks and this thread wakes up on them.
#[derive(Clone, Copy, Default)]
struct Cycles {
    all: u64,
    thread: u64,
}

impl Cycles {
    fn now() -> Self {
        let mut thread = 0;
        unsafe { QueryThreadCycleTime(GetCurrentThread(), &mut thread) };
        Cycles { all: unsafe { std::arch::x86_64::_rdtsc() }, thread }
    }

    fn add_since(&mut self, start: Cycles, now: Cycles) {
        self.all += now.all - start.all;
        self.thread += now.thread - start.thread;
    }

    /// Percent of one core.
    fn share(&self) -> f64 {
        self.thread as f64 / self.all.max(1) as f64 * 100.0
    }

    /// For the log: a share of a very short stretch would mean nothing.
    fn describe(&self) -> String {
        if self.all < 1_000_000_000 { "-".into() } else { format!("{:.2}%", self.share()) }
    }
}

impl Stats {
    /// Ends the current stretch and starts the next one.
    fn switch(&mut self, was_playing: bool) {
        let now = Cycles::now();
        if let Some(start) = self.since.replace(now) {
            if was_playing { &mut self.playing } else { &mut self.idle }.add_since(start, now);
        }
    }

    fn describe(&self, reason: &str) -> String {
        format!(
            "Closed: {reason}. {} frames, {} late, longest {:.1} ms, CPU of one core while \
             playing {}, while not playing {}, {} inputs, slowest {} ms",
            self.frames,
            self.long_frames,
            self.longest.as_secs_f32() * 1000.0,
            self.playing.describe(),
            self.idle.describe(),
            self.inputs,
            self.slowest_input_ms,
        )
    }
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

struct Window<'a> {
    screen: &'a Screen,
    hwnd: HWND,
    dc: HDC,
    game: HWND,
    layout: Layout,
    canvas: Canvas,
    /// Used instead of `dc` when the background is switched off.
    glass: Option<Glass>,
    opacity: f32,
    /// The area around the picture has to be painted again.
    repaint: bool,
    tracking_mouse: bool,
    panel: Panel,
    previous_foreground: HWND,
    /// Set while the panel is open.
    hooks: Option<Hooks>,
}

impl Window<'_> {
    /// Follows the game window. Returns false when it no longer exists.
    fn follow(&mut self) -> bool {
        unsafe {
            if IsWindow(self.game) == 0 {
                return false;
            }
            let mut client = RECT::default();
            let mut origin = POINT::default();
            GetClientRect(self.game, &mut client);
            ClientToScreen(self.game, &mut origin);
            if IsIconic(self.game) != 0 || IsWindowVisible(self.game) == 0 || client.right == 0 {
                ShowWindow(self.hwnd, SW_HIDE);
                return true;
            }
            let new = layout(self.screen, client.right, client.bottom, self.glass.is_none());
            // Windows asks to paint an ordinary window again, but not one with transparency.
            self.repaint |= new.scale != self.layout.scale;
            self.layout = new;
            let Layout { x, y, w, h, .. } = new;
            let flags = SWP_NOACTIVATE | SWP_NOZORDER | SWP_SHOWWINDOW;
            SetWindowPos(self.hwnd, null_mut(), origin.x + x, origin.y + y, w, h, flags);
        }
        true
    }

    /// The player has switched to another window.
    fn foreground_changed(&mut self) {
        self.restack();
        unsafe {
            let foreground = GetForegroundWindow();
            let came_from_elsewhere = self.previous_foreground != self.hwnd;
            self.previous_foreground = foreground;
            // Take the keyboard when the player comes to the game from another program. A click
            // from the panel to the game window is a choice, and a pressed button may be the start
            // of dragging the window.
            let dragging = GetAsyncKeyState(VK_LBUTTON as i32) < 0;
            if foreground == self.game && came_from_elsewhere && !dragging {
                SetForegroundWindow(self.hwnd);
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
    fn restack(&mut self) {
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

    fn draw(&mut self) {
        self.panel.draw(&mut self.canvas);
        let repaint = std::mem::take(&mut self.repaint);
        if let Some(glass) = &mut self.glass {
            glass.show(self.hwnd, &self.canvas, self.layout.scale, self.opacity);
            return;
        }
        if repaint {
            self.fill_around();
        }
        let info = bitmap_info(WIDTH, HEIGHT);
        let Layout { picture_x: x, picture_y: y, scale, .. } = self.layout;
        let (w, h) = (WIDTH * scale, HEIGHT * scale);
        let pixels = self.canvas.pixels.as_ptr().cast();
        unsafe {
            StretchDIBits(
                self.dc, x, y, w, h, 0, 0, WIDTH, HEIGHT, pixels, &info, DIB_RGB_COLORS, SRCCOPY,
            );
        }
    }

    fn fill_around(&self) {
        let Layout { w, h, picture_x: x, picture_y: y, scale, .. } = self.layout;
        let (right, bottom) = (x + WIDTH * scale, y + HEIGHT * scale);
        let [_, red, green, blue] = self.panel.background().to_be_bytes();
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

    /// Window coordinates to panel pixels.
    fn to_panel(&self, x: i32, y: i32) -> (f32, f32) {
        let Layout { picture_x, picture_y, scale, .. } = self.layout;
        ((x - picture_x) as f32 / scale as f32, (y - picture_y) as f32 / scale as f32)
    }

    fn mouse_moved(&mut self, x: i32, y: i32) {
        if !self.tracking_mouse {
            // Asks for one WM_MOUSELEAVE.
            let mut request = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: self.hwnd,
                dwHoverTime: 0,
            };
            self.tracking_mouse = unsafe { TrackMouseEvent(&mut request) } != 0;
        }
        let (x, y) = self.to_panel(x, y);
        self.panel.mouse_moved(x, y);
    }

    /// Layered windows are drawn by the processor, so the window is one only during a fade.
    fn set_opacity(&mut self, opacity: f32) {
        self.opacity = opacity;
        if self.glass.is_some() {
            return; // Shown together with the next frame.
        }
        unsafe {
            let style = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE);
            let layered = WS_EX_LAYERED as isize;
            let wanted = if opacity < 1.0 { style | layered } else { style & !layered };
            if wanted != style {
                SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, wanted);
                self.repaint = true;
            }
            if opacity < 1.0 {
                SetLayeredWindowAttributes(self.hwnd, 0, (opacity * 255.0) as u8, LWA_ALPHA);
            }
        }
    }

    /// Turns into a usual window. On the title screen there are buttons below the panel, a game
    /// between them could not be played.
    fn bring_background(&mut self) {
        if self.glass.take().is_some() {
            // Has to be switched off once, or set_opacity would have no effect.
            unsafe {
                let style = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE);
                SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, style & !(WS_EX_LAYERED as isize));
            }
        }
    }

    /// Returns false when the game window no longer exists.
    fn open(&mut self) -> bool {
        self.hooks = Some(Hooks::new(self.game));
        self.previous_foreground = null_mut();
        let exists = self.follow();
        self.foreground_changed();
        exists
    }

    /// The run waits, paused, until the panel is opened again.
    fn close(&mut self) {
        self.hooks = None;
        self.panel.focus_lost();
        unsafe {
            if GetForegroundWindow() == self.hwnd {
                SetForegroundWindow(self.game);
            }
            ShowWindow(self.hwnd, SW_HIDE);
        }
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

/// 0xAARRGGBB, top row first.
pub fn bitmap_info(width: i32, height: i32) -> BITMAPINFO {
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

pub fn run(link: &Link, options: &Options, log: &mut Log) -> Result<(), String> {
    unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        // Mod loading keeps every core busy. This thread needs about 1% of one core, but it needs
        // it on time, otherwise a frame waits in the queue behind the loading threads.
        SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
    }
    let Some(game) = wait_for_game(link, options.screen.search) else {
        log.line("The game window did not appear, nothing to do");
        return Ok(());
    };

    let mut instance = null_mut();
    let class = w!("LoadingGamesPanel");
    let hwnd = unsafe {
        let flags =
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT;
        GetModuleHandleExW(flags, window_proc as *const () as *const u16, &mut instance);
        RegisterClassW(&WNDCLASSW {
            style: CS_OWNDC | CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            lpszClassName: class,
            ..Default::default()
        });
        // A tool window has no taskbar button and is skipped by Alt+Tab.
        let style = WS_EX_TOOLWINDOW | if options.background { 0 } else { WS_EX_LAYERED };
        CreateWindowExW(
            style, class, w!("Loading Games"), WS_POPUP, 0, 0, 1, 1,
            null_mut(), null_mut(), instance, null(),
        )
    };
    if hwnd.is_null() {
        return Err(last_error("CreateWindowExW"));
    }

    let mut theme = Theme::new(options.black_scheme, options.colors);
    for problem in theme.load_pictures(&options.theme_dir) {
        log.line(&format!("Theme: {problem}"));
    }
    let autoplay = std::env::var("LOADINGGAMES_AUTOPLAY").ok().and_then(|game| game.parse().ok());
    let file = options.data_dir.join("scores.json");
    let mut records = Records { saved: scores::load(&file), file };
    let mut window = Window {
        screen: &options.screen,
        hwnd,
        dc: unsafe { GetDC(hwnd) },
        game,
        layout: Layout::default(),
        canvas: Canvas::new(WIDTH, HEIGHT),
        glass: (!options.background).then(|| Glass::new(theme.background)),
        opacity: 0.0,
        repaint: true,
        tracking_mouse: false,
        panel: Panel::new(Settings {
            theme,
            background: options.background,
            names: options.names.clone(),
            best: records.saved,
            seed: unsafe { GetTickCount() },
            games: options.games.clone(),
            first: options.first_game,
            effects: options.effects,
            autoplay,
        }),
        previous_foreground: null_mut(),
        hooks: None,
    };
    unsafe { SetStretchBltMode(window.dc, COLORONCOLOR) };

    let timer = unsafe {
        let high = CreateWaitableTimerExW(
            null(), null(), CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS,
        );
        // Windows before 10 1803 has no high resolution timers.
        if high.is_null() { CreateWaitableTimerExW(null(), null(), 0, TIMER_ALL_ACCESS) } else { high }
    };

    window.set_opacity(0.0);
    window.open();
    log.line(&format!("Panel is open, scale {}", window.layout.scale));
    if autoplay.is_some() {
        window.panel.action();
    }

    let result = if timer.is_null() {
        Err(last_error("CreateWaitableTimerExW"))
    } else {
        message_loop(link, options, &mut window, timer, &mut records, log)
    };
    window.close();
    records.save(window.panel.records(), log);
    unsafe {
        ReleaseDC(hwnd, window.dc);
        DestroyWindow(hwnd);
        UnregisterClassW(class, instance);
        CloseHandle(timer);
    }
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
    timer: HANDLE,
    records: &mut Records,
    log: &mut Log,
) -> Result<(), String> {
    let handles = [link.wake_event(), timer];
    let mut events = Vec::with_capacity(64);
    // Frames and steps sit on fixed grids, `grid + n * frame`, so timer delays do not add up.
    let frame = STEP.max(Duration::from_secs(1) / options.max_fps.max(1));
    let mut grid = Instant::now();
    let mut steps = 0u32;
    let mut last_frame = grid;
    let mut was_animating = false;
    let mut visible = true;
    let mut fade = Fade::new(FIRST_FADE, Then::Stay, "");
    let mut stats = Stats::default();
    stats.switch(false);

    loop {
        let animating = visible && (window.panel.animating() || fade.is_some());
        if animating != was_animating {
            stats.switch(was_animating);
            if animating {
                grid = Instant::now();
                (last_frame, steps) = (grid, 0);
                arm(timer, frame);
            }
            was_animating = animating;
        }

        let signal = unsafe {
            let count = if animating { 2 } else { 1 };
            MsgWaitForMultipleObjectsEx(
                count, handles.as_ptr(), INFINITE, QS_ALLINPUT, MWMO_INPUTAVAILABLE,
            )
        };
        if signal == WAIT_FAILED {
            return Err(last_error("MsgWaitForMultipleObjectsEx"));
        }

        let mut msg = MSG::default();
        while unsafe { PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) } != 0 {
            if matches!(msg.message, WM_KEYDOWN | WM_LBUTTONDOWN) {
                let delay = unsafe { GetTickCount() }.wrapping_sub(msg.time);
                stats.slowest_input_ms = stats.slowest_input_ms.max(delay);
                stats.inputs += 1;
            }
            unsafe { DispatchMessageW(&msg) };
        }

        let mut redraw = false;
        let mut request = None;
        {
            let mut shared = link.lock();
            if shared.changed {
                shared.changed = false;
                window.panel.set_progress(shared.progress, &shared.status);
                redraw = true;
            }
            match shared.finish.take() {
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
                window.bring_background();
                window.set_opacity(0.0);
                if !window.open() {
                    return Ok(());
                }
                unsafe { SetForegroundWindow(window.hwnd) };
                stats = Stats::default();
                stats.switch(false);
                visible = true;
                link.set_open(true);
                fade = Fade::quick(Then::Stay, "");
                redraw = true;
            }
            Some(_) if visible && !closing => {
                fade = Fade::quick(Then::Hide, "closed from the title screen");
            }
            _ => {}
        }

        EVENTS.with_borrow_mut(|queue| std::mem::swap(queue, &mut events));
        let (mut game_changed, mut foreground) = (false, false);
        let before = window.panel.look();
        for event in events.drain(..) {
            match event {
                Event::Paint => (redraw, window.repaint) = (true, true),
                Event::GameChanged => game_changed = true,
                Event::Foreground => foreground = true,
                Event::FocusLost => window.panel.focus_lost(),
                Event::MouseLeft => {
                    window.tracking_mouse = false;
                    window.panel.mouse_left();
                }
                _ if fade.is_some_and(|fade| fade.freezes()) => {}
                Event::Mouse(x, y) => window.mouse_moved(x, y),
                Event::Press(x, y) => {
                    let (x, y) = window.to_panel(x, y);
                    window.panel.mouse_down(x, y);
                }
                Event::Release(x, y) => {
                    let (x, y) = window.to_panel(x, y);
                    window.panel.mouse_up(x, y);
                }
                Event::Close | Event::Key { code: VK_ESCAPE, down: true, .. } => {
                    fade = Fade::quick(Then::Hide, "closed by the player");
                }
                Event::Key { scan, code, down } => match (code, scan) {
                    (VK_SPACE, _) if down => window.panel.action(),
                    (VK_TAB, _) if down => window.panel.next_game(),
                    (VK_UP, _) | (_, SCAN_W) => window.panel.hold(Some(down), None),
                    (VK_DOWN, _) | (_, SCAN_S) => window.panel.hold(None, Some(down)),
                    _ => {}
                },
            }
        }
        if !visible {
            continue;
        }
        if game_changed && !window.follow() {
            log.line(&stats.describe("the game window is gone"));
            return Ok(());
        }
        redraw |= window.repaint || window.panel.look() != before;
        if foreground {
            window.foreground_changed();
        } else if game_changed {
            // A game that goes full screen puts itself above the panel.
            window.restack();
        }

        if animating && signal == WAIT_OBJECT_0 + 1 {
            let now = Instant::now();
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
                        log.line(&stats.describe(reason));
                    }
                    if then == Then::Quit {
                        return Ok(());
                    }
                }
            }
            let frames = ((now - grid).as_nanos() / frame.as_nanos()) as u32;
            arm(timer, (grid + frame * (frames + 1)).saturating_duration_since(Instant::now()));
        }
        if redraw && visible {
            window.draw();
        }
    }
}

fn arm(timer: HANDLE, delay: Duration) {
    // Negative means relative, in units of 100 ns.
    let due = -((delay.as_nanos() / 100) as i64).max(1);
    unsafe { SetWaitableTimer(timer, &due, 0, None, null(), 0) };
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

/// `cargo test --release cost -- --ignored --nocapture` prints the price of one frame.
#[cfg(test)]
mod cost {
    use super::*;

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
            let mut glass = Glass::new(0);
            let screen = GetDC(null_mut());
            // Both points lie inside of the two windows above.
            let mut look = |opacity| {
                glass.show(hwnd, &canvas, 1, opacity);
                std::thread::sleep(Duration::from_millis(100));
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
            let style = WS_POPUP | WS_VISIBLE;
            let hwnd = unsafe {
                CreateWindowExW(
                    WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | if background { 0 } else { WS_EX_LAYERED },
                    w!("STATIC"), null(), style, 0, 0, w, h,
                    null_mut(), null_mut(), null_mut(), null(),
                )
            };
            let screen = Screen::new([1; 12]);
            let mut window = Window {
                screen: &screen,
                hwnd,
                dc: unsafe { GetDC(hwnd) },
                game: null_mut(),
                layout: Layout { w, h, scale, ..Layout::default() },
                canvas: Canvas::new(WIDTH, HEIGHT),
                glass: (!background).then(|| Glass::new(crate::theme::RED.background)),
                opacity: 1.0,
                repaint: true,
                tracking_mouse: false,
                panel: crate::panel::tests::autoplaying(game),
                previous_foreground: null_mut(),
                hooks: None,
            };
            unsafe { SetStretchBltMode(window.dc, COLORONCOLOR) };
            window.panel.action();
            let mut run = |present: bool| {
                let (clock, start) = (Instant::now(), Cycles::now());
                for _ in 0..FRAMES {
                    window.panel.step();
                    if present { window.draw() } else { window.panel.draw(&mut window.canvas) }
                }
                let mut used = Cycles::default();
                used.add_since(start, Cycles::now());
                used.share() / 100.0 * clock.elapsed().as_secs_f64() * 1e6 / FRAMES as f64
            };
            println!("x{scale}, game {game}, background {background}: picture {:.0} us, with output {:.0} us", run(false), run(true));
            unsafe { DestroyWindow(hwnd) };
        }
    }
}
