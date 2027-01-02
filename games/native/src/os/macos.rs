//! AppKit belongs to the main thread, which is the one that loads the game and does not answer for
//! seconds. So that thread only gets the rare work: it makes the window and puts it to its place,
//! as a child of the game window, which then takes it along by itself. Pictures go to the window
//! server directly from the panel thread, and the panel thread also asks for the state of the
//! mouse and the keys itself.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use block2::RcBlock;
use dispatch2::DispatchQueue;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObjectProtocol, ProtocolObject};
use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::*;
use objc2_core_foundation::{CFData, CFRetained, CGFloat, CGPoint, CGRect, CGSize};
use objc2_core_graphics::*;
use objc2_foundation::{NSNotification, NSNotificationCenter, NSNotificationName};
use objc2_quartz_core::{CALayer, CATransaction, kCAFilterNearest};

use super::{Cycles, Event, GameState, Inputs, Key};
use crate::canvas::Canvas;
use crate::glass::{Glass, NOTHING};
use crate::panel::{HEIGHT, WIDTH};
use crate::window::Layout;

/// How often the panel thread looks at the mouse and the keys: during a run and otherwise.
const POLL: Duration = Duration::from_millis(16);
const IDLE_POLL: Duration = Duration::from_millis(33);

/// The sides of a window can be dragged from so far inside of it, in points.
const SIDE: CGFloat = 5.0;

/// How much time the main thread has for opening the panel in the middle of loading the game.
const OPENING: Duration = Duration::from_millis(100);

/// Physical keys, so WASD works with any keyboard layout.
const KEYS: [(u16, Key); 8] = [
    (13, Key::Up),
    (1, Key::Down),
    (126, Key::Up),
    (125, Key::Down),
    (49, Key::Action),
    (48, Key::Next),
    (53, Key::Close),
    (103, Key::FullScreen),
];

/// What the main thread and the Java side tell the panel thread.
struct Inbox {
    woken: bool,
    events: Vec<Event>,
    /// The search for the game window has been given to the main thread.
    searching: bool,
    found: Option<Game>,
    game: Place,
    /// The panel has the keyboard.
    has_keyboard: bool,
    /// The game window has it.
    game_has_keyboard: bool,
    /// Only used until `Input::keys_can_be_read`.
    pressed: [bool; KEYS.len()],
}

/// The inside of the game window.
#[derive(Clone, Copy, Default)]
struct Place {
    exists: bool,
    minimized: bool,
    /// In points, counted from the bottom left corner of the first screen.
    rect: CGRect,
    /// Of the first screen: the mouse is counted from its top.
    screen_height: CGFloat,
    /// Pixels in one point.
    density: CGFloat,
    /// The player can change the size with the mouse.
    resizable: bool,
}

static INBOX: Mutex<Inbox> = Mutex::new(Inbox {
    woken: false,
    events: Vec::new(),
    searching: false,
    found: None,
    game: Place {
        exists: false,
        minimized: false,
        rect: CGRect { origin: CGPoint { x: 0.0, y: 0.0 }, size: CGSize { width: 0.0, height: 0.0 } },
        screen_height: 0.0,
        density: 1.0,
        resizable: false,
    },
    has_keyboard: false,
    game_has_keyboard: false,
    pressed: [false; KEYS.len()],
});
static MAIL: Condvar = Condvar::new();

fn inbox() -> MutexGuard<'static, Inbox> {
    INBOX.lock().unwrap_or_else(PoisonError::into_inner)
}

fn push(event: Event) {
    inbox().events.push(event);
    MAIL.notify_one();
}

type Work = Box<dyn FnOnce(MainThreadMarker) + Send>;

static WORK: Mutex<VecDeque<Work>> = Mutex::new(VecDeque::new());
static NEW_WORK: Condvar = Condvar::new();

fn work() -> MutexGuard<'static, VecDeque<Work>> {
    WORK.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Runs when the main thread looks after its events the next time, or in `window_shown`.
fn on_main_thread(new: impl FnOnce(MainThreadMarker) + Send + 'static) {
    work().push_back(Box::new(new));
    NEW_WORK.notify_one();
    DispatchQueue::main().exec_async(|| {
        if let Some(main) = MainThreadMarker::new() {
            do_work(main);
        }
    });
}

/// Returns false when there was nothing to do.
fn do_work(main: MainThreadMarker) -> bool {
    let mut any = false;
    loop {
        // Not in the loop condition, that would keep the lock.
        let next = work().pop_front();
        let Some(next) = next else { return any };
        next(main);
        any = true;
    }
}

/// Only under Wayland the panel is a part of the game window.
pub fn window_closes() -> bool {
    false
}

pub fn takes_keys_of_game() -> bool {
    false
}

/// The main thread is here for a moment, in the middle of loading the game. It opens the panel now
/// and not at its next look at the events, which may be many seconds away.
pub fn window_shown() {
    let Some(main) = MainThreadMarker::new() else { return };
    if game_window(main).is_none() {
        return;
    }
    let start = Instant::now();
    loop {
        let any = do_work(main);
        CATransaction::flush();
        let shown = PANEL.with(|panel| panel.shown.get());
        if start.elapsed() > OPENING || shown && !any {
            return;
        }
        // The panel thread has to answer before there is more to do.
        let work = work();
        if work.is_empty() {
            drop(NEW_WORK.wait_timeout(work, Duration::from_millis(5)));
        }
    }
}

/// Waits for the answer of `find_game`.
pub fn pause(time: Duration) {
    let inbox = inbox();
    if inbox.found.is_none() {
        drop(MAIL.wait_timeout(inbox, time));
    }
}

/// Wakes the panel thread up.
pub struct Waker;

impl Waker {
    pub fn new() -> Option<Self> {
        Some(Waker)
    }

    pub fn wake(&self) {
        inbox().woken = true;
        MAIL.notify_one();
    }
}

/// To save energy the system wakes a thread up several frames too late if it likes, whatever its
/// priority is. Only for real time threads, like those that play sound, it is always exact.
pub fn prepare_thread() {
    unsafe extern "C" {
        fn mach_thread_self() -> u32;
        fn mach_timebase_info(info: *mut [u32; 2]) -> i32;
        fn thread_policy_set(thread: u32, flavor: u32, policy: *const u32, count: u32) -> i32;
    }
    const TIME_CONSTRAINT: u32 = 2;
    let mut base = [1; 2];
    unsafe { mach_timebase_info(&mut base) };
    let units = |ms: u64| (ms * 1_000_000 * base[1] as u64 / base[0] as u64) as u32;
    // Sixty times a second it needs up to two milliseconds and has to have them within eight. More
    // important threads may interrupt it.
    let policy = [units(16), units(2), units(8), 1];
    unsafe { thread_policy_set(mach_thread_self(), TIME_CONSTRAINT, policy.as_ptr(), 4) };
}

pub fn cycles() -> Cycles {
    unsafe extern "C" {
        fn clock_gettime_nsec_np(clock: u32) -> u64;
    }
    const MONOTONIC: u32 = 6;
    const THREAD: u32 = 16;
    unsafe { Cycles { all: clock_gettime_nsec_np(MONOTONIC), thread: clock_gettime_nsec_np(THREAD) } }
}

/// The number of the game window.
pub type Game = isize;

/// The visible window of the game. Minecraft makes it with GLFW, since 26.3 with SDL.
pub fn find_game() -> Option<Game> {
    let mut inbox = inbox();
    if let Some(game) = inbox.found.take() {
        return Some(game);
    }
    if !std::mem::replace(&mut inbox.searching, true) {
        on_main_thread(|main| {
            let found = game_window(main).map(|window| {
                PANEL.with(|panel| panel.place(&window, main));
                window.windowNumber()
            });
            let mut inbox = self::inbox();
            (inbox.searching, inbox.found) = (false, found);
            MAIL.notify_one();
        });
    }
    None
}

fn game_window(main: MainThreadMarker) -> Option<Retained<NSWindow>> {
    unsafe extern "C" {
        static NSApp: Option<&'static AnyObject>;
    }
    // Asking for the application would create it, and in a way that the game does not expect.
    unsafe { NSApp }?;
    let windows = NSApplication::sharedApplication(main).windows();
    windows.into_iter().find(|window| {
        let class = window.class().name().to_string_lossy();
        window.isVisible() && (class.contains("GLFW") || class.contains("SDL"))
    })
}

/// Everything that only the main thread may touch.
#[derive(Default)]
struct MainPanel {
    window: RefCell<Option<Retained<PanelWindow>>>,
    game: RefCell<Option<Retained<NSWindow>>>,
    observers: RefCell<Vec<Retained<ProtocolObject<dyn NSObjectProtocol>>>>,
    shown: Cell<bool>,
}

thread_local! {
    static PANEL: MainPanel = MainPanel::default();
}

impl MainPanel {
    /// Tells the panel thread where the game window is.
    fn place(&self, game: &NSWindow, main: MainThreadMarker) {
        let view = game.contentView().map(|view| view.frame()).unwrap_or_default();
        let screens = NSScreen::screens(main);
        let style = game.styleMask();
        inbox().game = Place {
            exists: true,
            minimized: game.isMiniaturized(),
            rect: game.convertRectToScreen(view),
            screen_height: screens.firstObject().map_or(0.0, |screen| screen.frame().size.height),
            density: game.backingScaleFactor(),
            resizable: style.contains(NSWindowStyleMask::Resizable)
                && !style.contains(NSWindowStyleMask::FullScreen),
        };
    }

    fn follow(&self, game: Game, main: MainThreadMarker) {
        self.forget();
        let Some(window) = game_window(main).filter(|window| window.windowNumber() == game) else {
            inbox().game.exists = false;
            return push(Event::GameChanged);
        };
        self.place(&window, main);
        let changes = unsafe {
            [
                NSWindowDidMoveNotification,
                NSWindowDidResizeNotification,
                NSWindowDidMiniaturizeNotification,
                NSWindowDidDeminiaturizeNotification,
                NSWindowDidChangeBackingPropertiesNotification,
                NSWindowDidEnterFullScreenNotification,
                NSWindowDidExitFullScreenNotification,
            ]
        };
        for name in changes {
            self.observe(name, &window, |main| {
                PANEL.with(|panel| {
                    if let Some(game) = &*panel.game.borrow() {
                        panel.place(game, main);
                    }
                });
                push(Event::GameChanged);
            });
        }
        self.observe(unsafe { NSWindowWillCloseNotification }, &window, |_| {
            PANEL.with(MainPanel::hide);
            inbox().game.exists = false;
            push(Event::GameChanged);
        });
        self.observe(unsafe { NSWindowDidBecomeKeyNotification }, &window, |_| {
            inbox().game_has_keyboard = true;
            push(Event::Foreground);
        });
        self.observe(unsafe { NSWindowDidResignKeyNotification }, &window, |_| {
            inbox().game_has_keyboard = false;
        });
        inbox().game_has_keyboard = window.isKeyWindow();
        *self.game.borrow_mut() = Some(window);
        push(Event::GameChanged);
    }

    fn observe(&self, name: &NSNotificationName, window: &NSWindow, then: fn(MainThreadMarker)) {
        let block = RcBlock::new(move |_: std::ptr::NonNull<NSNotification>| {
            if let Some(main) = MainThreadMarker::new() {
                then(main);
            }
        });
        let center = NSNotificationCenter::defaultCenter();
        let observer = unsafe {
            center.addObserverForName_object_queue_usingBlock(Some(name), Some(window), None, &block)
        };
        self.observers.borrow_mut().push(observer);
    }

    fn forget(&self) {
        let center = NSNotificationCenter::defaultCenter();
        for observer in self.observers.borrow_mut().drain(..) {
            unsafe { center.removeObserver(ProtocolObject::as_ref(&*observer)) };
        }
        self.hide();
        self.game.borrow_mut().take();
    }

    fn show(&self, picture: &Picture, layout: &Layout, main: MainThreadMarker) {
        let game = self.game.borrow();
        let Some(game) = &*game else { return };
        let mut window = self.window.borrow_mut();
        let window = window.get_or_insert_with(|| PanelWindow::new(picture, main));
        let Place { rect: inside, density, .. } = inbox().game;
        let points = |pixels: i32| pixels as CGFloat / density;
        // The layout counts from the top, AppKit from the bottom.
        let from_top = |outer: CGFloat, y: i32, h: i32| outer - points(y + h);
        let rect = CGRect::new(
            CGPoint::new(
                inside.origin.x + points(layout.x),
                inside.origin.y + from_top(inside.size.height, layout.y, layout.h),
            ),
            CGSize::new(points(layout.w), points(layout.h)),
        );
        let (w, h) = (WIDTH * layout.scale, HEIGHT * layout.scale);
        let bottom = from_top(rect.size.height, layout.picture_y, h);
        without_animation(|| {
            window.setFrame_display(rect, false);
            picture.layer.setFrame(CGRect::new(
                CGPoint::new(points(layout.picture_x), bottom),
                CGSize::new(points(w), points(h)),
            ));
        });
        // A full screen game is above the menu bar.
        window.setLevel(game.level());
        picture.set_colors(game.screen().and_then(|screen| screen.colorSpace()));
        if !self.shown.replace(true) {
            unsafe { game.addChildWindow_ordered(window, NSWindowOrderingMode::Above) };
        }
    }

    fn hide(&self) {
        if !self.shown.replace(false) {
            return;
        }
        if let Some(window) = &*self.window.borrow() {
            if let Some(game) = &*self.game.borrow() {
                game.removeChildWindow(window);
            }
            window.orderOut(None);
        }
    }

    /// The game window gets it.
    fn give_mouse(&self, give: bool) {
        if let Some(window) = &*self.window.borrow() {
            window.setIgnoresMouseEvents(give);
        }
    }

    fn take_keyboard(&self) {
        if let Some(window) = &*self.window.borrow()
            && self.shown.get()
        {
            window.makeKeyWindow();
        }
    }

    fn return_keyboard(&self) {
        let has_keyboard =
            self.window.borrow().as_ref().is_some_and(|window| window.isKeyWindow());
        if let Some(game) = &*self.game.borrow()
            && has_keyboard
        {
            game.makeKeyWindow();
        }
    }
}

define_class!(
    /// Windows without a frame do not get the keyboard unless they say so.
    // SAFETY: NSWindow has no requirements for its subclasses, and this one has no Drop.
    #[unsafe(super(NSWindow))]
    #[thread_kind = MainThreadOnly]
    #[ivars = ()]
    struct PanelWindow;

    impl PanelWindow {
        #[unsafe(method(canBecomeKeyWindow))]
        fn can_become_key_window(&self) -> bool {
            true
        }

        #[unsafe(method(becomeKeyWindow))]
        fn become_key_window(&self) {
            let _: () = unsafe { msg_send![super(self), becomeKeyWindow] };
            inbox().has_keyboard = true;
        }

        #[unsafe(method(resignKeyWindow))]
        fn resign_key_window(&self) {
            let _: () = unsafe { msg_send![super(self), resignKeyWindow] };
            let mut inbox = inbox();
            inbox.has_keyboard = false;
            inbox.pressed = Default::default();
            drop(inbox);
            push(Event::FocusLost);
        }

        #[unsafe(method(sendEvent:))]
        fn send_event(&self, event: &NSEvent) {
            let kind = event.r#type();
            let is_shortcut = event.modifierFlags().contains(NSEventModifierFlags::Command);
            if (kind == NSEventType::KeyDown || kind == NSEventType::KeyUp) && !is_shortcut {
                // Nobody else in this window wants a key, the system would only beep.
                let code = event.keyCode();
                if let Some(at) = KEYS.iter().position(|(key, _)| *key == code) {
                    inbox().pressed[at] = kind == NSEventType::KeyDown;
                    MAIL.notify_one();
                }
                return;
            }
            let _: () = unsafe { msg_send![super(self), sendEvent: event] };
        }
    }
);

impl PanelWindow {
    fn new(picture: &Picture, main: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(main).set_ivars(());
        let rect = CGRect::new(CGPoint::ZERO, CGSize::new(1.0, 1.0));
        let (style, buffer) = (NSWindowStyleMask::Borderless, NSBackingStoreType::Buffered);
        let window: Retained<Self> = unsafe {
            msg_send![
                super(this), initWithContentRect: rect, styleMask: style, backing: buffer,
                defer: false
            ]
        };
        unsafe { window.setReleasedWhenClosed(false) };
        window.setOpaque(false);
        window.setBackgroundColor(Some(&NSColor::clearColor()));
        window.setHasShadow(false);
        window.setAnimationBehavior(NSWindowAnimationBehavior::None);
        window.setCollectionBehavior(
            NSWindowCollectionBehavior::FullScreenAuxiliary
                | NSWindowCollectionBehavior::IgnoresCycle,
        );
        let view = NSView::new(main);
        // In this order the view shows the given layer instead of making its own one.
        view.setLayer(Some(&picture.root));
        view.setWantsLayer(true);
        window.setContentView(Some(&view));
        window
    }
}

fn without_animation(change: impl FnOnce()) {
    CATransaction::begin();
    CATransaction::setDisableActions(true);
    change();
    CATransaction::commit();
}

/// What the window shows. Core Animation accepts changes from any thread.
struct Picture {
    /// The whole window.
    root: Retained<CALayer>,
    /// The panel inside of it, made bigger by the window server.
    layer: Retained<CALayer>,
    /// The colors of the screen. The numbers in them then mean the same as in the game, which does
    /// not tell the system what its colors are.
    colors: Mutex<Option<CFRetained<CGColorSpace>>>,
}

// SAFETY: See above. The fields themselves never change.
unsafe impl Send for Picture {}
unsafe impl Sync for Picture {}

impl Picture {
    fn new() -> Self {
        let [root, layer] = [CALayer::layer(), CALayer::layer()];
        root.setOpacity(0.0);
        root.addSublayer(&layer);
        layer.setMagnificationFilter(unsafe { kCAFilterNearest });
        Picture { root, layer, colors: Mutex::new(CGColorSpace::new_device_rgb()) }
    }

    fn set_colors(&self, colors: Option<Retained<NSColorSpace>>) {
        if let Some(colors) = colors.and_then(|colors| colors.CGColorSpace()) {
            *self.colors.lock().unwrap_or_else(PoisonError::into_inner) = Some(colors.into());
        }
    }

    fn colors(&self) -> Option<CFRetained<CGColorSpace>> {
        self.colors.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    fn image(&self, pixels: &[u32], alpha: bool) -> Option<CFRetained<CGImage>> {
        // SAFETY: Any four bytes are fine as numbers.
        let bytes = unsafe { std::slice::from_raw_parts(pixels.as_ptr().cast(), pixels.len() * 4) };
        let data = CFData::from_bytes(bytes);
        let provider = CGDataProvider::with_cf_data(Some(&data))?;
        let alpha = if alpha { CGImageAlphaInfo::PremultipliedFirst } else { CGImageAlphaInfo::NoneSkipFirst };
        let format = CGBitmapInfo(alpha.0 | CGImageByteOrderInfo::Order32Little.0);
        let (w, h) = (WIDTH as usize, HEIGHT as usize);
        unsafe {
            CGImage::new(
                w, h, 8, 32, w * 4, self.colors().as_deref(), format, Some(&provider),
                std::ptr::null(), false, CGColorRenderingIntent::RenderingIntentDefault,
            )
        }
    }

    fn color(&self, rgb: u32) -> Option<CFRetained<CGColor>> {
        let part = |shift: u32| (rgb >> shift & 0xFF) as CGFloat / 255.0;
        let parts = [part(16), part(8), part(0), 1.0];
        unsafe { CGColor::new(self.colors().as_deref(), parts.as_ptr()) }
    }
}

/// The mouse and the keys as they were at the last look.
#[derive(Default)]
struct Input {
    keys: [bool; KEYS.len()],
    /// The system may hide the keys from programs that have no permission to watch them. Then they
    /// come through the main thread, later.
    keys_can_be_read: bool,
    mouse: Option<(i32, i32)>,
    /// The panel covers a side of the game window, and the mouse is there.
    at_side: bool,
    button: bool,
    /// Grows with every click, also with those that are too short to be seen.
    clicks: u32,
}

const STATE: CGEventSourceStateID = CGEventSourceStateID::CombinedSessionState;

impl Input {
    fn count_clicks() -> u32 {
        CGEventSource::counter_for_event_type(STATE, CGEventType::LeftMouseDown)
    }

    fn look(&mut self, place: &Place, layout: &Layout, events: &mut Vec<Event>) {
        let (has_keyboard, is_active, pressed) = {
            let inbox = inbox();
            let active = inbox.has_keyboard || inbox.game_has_keyboard;
            (inbox.has_keyboard, active, inbox.pressed)
        };
        let real = KEYS.map(|(code, _)| has_keyboard && CGEventSource::key_state(STATE, code));
        self.keys_can_be_read |= real.contains(&true);
        let keys = if self.keys_can_be_read { real } else { pressed };
        for ((now, before), (_, key)) in keys.into_iter().zip(&mut self.keys).zip(KEYS) {
            if std::mem::replace(before, now) != now {
                events.push(Event::Key(key, now));
            }
        }

        let clicks = Self::count_clicks();
        let clicked = std::mem::replace(&mut self.clicks, clicks) != clicks;
        let position = Self::position(place, layout);
        let at_side = position.is_some_and(|(_, at_side)| at_side);
        if std::mem::replace(&mut self.at_side, at_side) != at_side {
            on_main_thread(move |_| PANEL.with(|panel| panel.give_mouse(at_side)));
        }
        // Like in any other program, the first click only brings the game to the front.
        let mouse = position.filter(|_| is_active && !at_side).map(|(mouse, _)| mouse);
        if mouse != self.mouse {
            events.push(mouse.map_or(Event::MouseLeft, |(x, y)| Event::Mouse(x, y)));
            self.mouse = mouse;
        }
        let button = CGEventSource::button_state(STATE, CGMouseButton::Left);
        if let Some((x, y)) = mouse
            && clicked
        {
            events.push(Event::Press(x, y));
            self.button = true;
        }
        if self.button && !button {
            self.button = false;
            let (x, y) = mouse.unwrap_or((-1, -1));
            events.push(Event::Release(x, y));
        }
    }

    /// In pixels of the panel window, if the mouse is over it, and whether that is a side of the
    /// game window.
    fn position(place: &Place, layout: &Layout) -> Option<((i32, i32), bool)> {
        let event = CGEvent::new(None)?;
        let CGPoint { x, y } = CGEvent::location(Some(&event));
        let CGRect { origin, size } = place.rect;
        let (left, top) = (x - origin.x, y - (place.screen_height - origin.y - size.height));
        let x = (left * place.density) as i32 - layout.x;
        let y = (top * place.density) as i32 - layout.y;
        let to_side = left.min(size.width - left).min(size.height - top);
        ((0..layout.w).contains(&x) && (0..layout.h).contains(&y))
            .then_some(((x, y), place.resizable && to_side < SIDE))
    }
}

/// The panel window together with the game window that it lies on.
pub struct Shell {
    picture: Arc<Picture>,
    game: Game,
    layout: Layout,
    /// Draws a picture with transparency when the background is switched off.
    glass: Option<Glass>,
    pixels: Vec<u32>,
    background: Option<u32>,
    input: Input,
    shown: bool,
    /// The game window got the keyboard from the panel.
    had_keyboard: bool,
    last_look: Instant,
    pub inputs: Inputs,
}

impl Shell {
    /// The window stays hidden until it gets its place. Without `background` only the game itself
    /// will be seen.
    pub fn new(game: Game, background: bool, color: u32) -> Result<Self, String> {
        Ok(Shell {
            picture: Arc::new(Picture::new()),
            game,
            layout: Layout::default(),
            glass: (!background).then(|| Glass::new(color)),
            pixels: vec![NOTHING; (WIDTH * HEIGHT) as usize],
            background: None,
            input: Input::default(),
            shown: false,
            had_keyboard: false,
            last_look: Instant::now(),
            inputs: Inputs::default(),
        })
    }

    /// Starts to follow the game window. It is a new one if the old one has been replaced.
    pub fn attach(&mut self, game: Game) {
        self.game = game;
        self.shown = false;
        self.had_keyboard = false;
        let at_side = self.input.at_side;
        self.input = Input { clicks: Input::count_clicks(), at_side, ..Input::default() };
        on_main_thread(move |main| PANEL.with(|panel| panel.follow(game, main)));
    }

    /// From now on nothing of what happens to the game window wakes this thread up.
    pub fn detach(&mut self) {
        on_main_thread(|_| {
            PANEL.with(|panel| {
                panel.return_keyboard();
                panel.forget();
            });
        });
        self.shown = false;
    }

    pub fn game_state(&self) -> GameState {
        let Place { exists, minimized, rect, density, .. } = inbox().game;
        let pixels = |points: CGFloat| (points * density).round() as i32;
        let (w, h) = (pixels(rect.size.width), pixels(rect.size.height));
        match (exists, minimized || w == 0 || h == 0) {
            (false, _) => GameState::Gone,
            (true, true) => GameState::Minimized,
            (true, false) => GameState::Open(w, h),
        }
    }

    /// Shows the panel at its place over the game.
    pub fn place(&mut self, layout: &Layout) {
        // The window moves together with the game by itself.
        self.layout = *layout;
        self.shown = true;
        let (picture, layout) = (self.picture.clone(), *layout);
        on_main_thread(move |main| PANEL.with(|panel| panel.show(&picture, &layout, main)));
    }

    pub fn hide(&mut self) {
        if std::mem::take(&mut self.shown) {
            on_main_thread(|_| PANEL.with(MainPanel::hide));
        }
    }

    pub fn take_keyboard(&self) {
        on_main_thread(|_| PANEL.with(MainPanel::take_keyboard));
    }

    /// The game sees the release of the mouse button wherever it happens.
    pub fn wait_for_release(&self) {}

    /// Gives the keyboard back to the game, if the panel has it.
    pub fn return_keyboard(&self) {
        on_main_thread(|_| PANEL.with(MainPanel::return_keyboard));
    }

    /// The game window has got the keyboard.
    ///
    /// `settling` means that the game has just replaced its window or switched the full screen:
    /// nobody has chosen the window.
    pub fn foreground_changed(&mut self, settling: bool) {
        // Take it when the player comes to the game from another program. A click from the panel to
        // the game window is a choice, and a pressed button may be the start of dragging it.
        let dragging = CGEventSource::button_state(STATE, CGMouseButton::Left);
        let from_panel = std::mem::take(&mut self.had_keyboard);
        if (settling || !from_panel) && !dragging {
            self.take_keyboard();
        }
    }

    /// Child windows stay above their parent.
    pub fn restack(&mut self) {}

    pub fn draw(&mut self, canvas: &Canvas, _layout: &Layout, background: u32, repaint: bool) {
        let image = match &mut self.glass {
            Some(glass) => {
                glass.render(canvas, 1, &mut self.pixels, true);
                self.picture.image(&self.pixels, true)
            }
            None => self.picture.image(&canvas.pixels, false),
        };
        let new_background = repaint && self.glass.is_none() || self.background != Some(background);
        let Picture { root, layer, .. } = &*self.picture;
        without_animation(|| {
            if self.glass.is_none() && new_background {
                root.setBackgroundColor(self.picture.color(background).as_deref());
                self.background = Some(background);
            }
            if let Some(image) = image {
                unsafe { layer.setContents(Some(image.as_ref())) };
            }
        });
        // There is no event loop on this thread that would send the changes.
        CATransaction::flush();
    }

    /// Returns true when everything has to be painted again.
    pub fn set_opacity(&mut self, opacity: f32) -> bool {
        without_animation(|| self.picture.root.setOpacity(opacity));
        CATransaction::flush();
        false
    }

    pub fn has_background(&self) -> bool {
        self.glass.is_none()
    }

    /// Turns into a usual window.
    pub fn bring_background(&mut self) {
        self.glass = None;
    }

    /// Sleeps until the deadline, the waker or something that happens to one of the windows.
    pub fn wait(
        &mut self,
        _waker: &Waker,
        deadline: Option<Instant>,
        events: &mut Vec<Event>,
    ) -> Result<(), String> {
        loop {
            let (woken, place) = {
                let mut inbox = inbox();
                events.append(&mut inbox.events);
                (std::mem::take(&mut inbox.woken), inbox.game)
            };
            if self.shown {
                self.input.look(&place, &self.layout, events);
                let last_look = std::mem::replace(&mut self.last_look, Instant::now());
                for event in &*events {
                    if matches!(event, Event::Key(_, true) | Event::Press(..)) {
                        // At most: it has happened some time after the last look.
                        self.inputs.add(last_look.elapsed().as_millis() as u32);
                    }
                }
            }
            if events.iter().any(|event| matches!(event, Event::FocusLost)) {
                self.had_keyboard = true;
            }
            let now = Instant::now();
            if woken || !events.is_empty() || deadline.is_some_and(|deadline| now >= deadline) {
                return Ok(());
            }
            let left = deadline.map(|deadline| deadline - now);
            let sleep = match left {
                Some(left) if self.shown => Some(left.min(POLL)),
                None if self.shown => Some(IDLE_POLL),
                left => left,
            };
            let inbox = inbox();
            if inbox.woken || !inbox.events.is_empty() {
                continue;
            }
            match sleep {
                Some(sleep) => drop(MAIL.wait_timeout(inbox, sleep)),
                None => drop(MAIL.wait(inbox)),
            }
        }
    }
}

impl Drop for Shell {
    fn drop(&mut self) {
        on_main_thread(|_| {
            PANEL.with(|panel| {
                panel.forget();
                if let Some(window) = panel.window.take() {
                    window.close();
                }
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The panel thread looks at the mouse and the keys up to sixty times a second.
    #[test]
    fn a_look_at_the_input_takes_no_time() {
        let mut input = Input::default();
        let (place, layout) = (Place { density: 1.0, ..Place::default() }, Layout::default());
        {
            let mut inbox = inbox();
            (inbox.has_keyboard, inbox.game_has_keyboard) = (true, true);
        }
        input.look(&place, &layout, &mut Vec::new());
        let start = Instant::now();
        for _ in 0..100 {
            input.look(&place, &layout, &mut Vec::new());
        }
        let time = start.elapsed() / 100;
        println!("One look takes {time:?}");
        assert!(time < Duration::from_millis(2), "{time:?}");
    }

    #[test]
    fn the_thread_wakes_up_on_time() {
        prepare_thread();
        let (mutex, condvar) = (Mutex::new(()), Condvar::new());
        let start = Instant::now();
        for _ in 0..60 {
            drop(condvar.wait_timeout(mutex.lock().unwrap(), POLL));
        }
        let late = start.elapsed().saturating_sub(60 * POLL) / 60;
        println!("{late:?} too late");
        assert!(late < Duration::from_millis(4), "{late:?}");
    }
}
