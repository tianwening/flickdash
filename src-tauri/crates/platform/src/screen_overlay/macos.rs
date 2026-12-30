//! AppKit implementation of the reusable screen overlay.

use std::cell::{Cell, RefCell};
use std::ptr::NonNull;
use std::sync::mpsc::{self, Sender};
use std::sync::Arc;
use std::time::Duration;

use block2::RcBlock;
use dispatch2::DispatchQueue;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::runtime::ProtocolObject;
use objc2::{define_class, msg_send, AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationOptions, NSApplicationActivationPolicy,
    NSApplicationDidResignActiveNotification, NSBackingStoreType, NSBezierPath, NSColor, NSCursor,
    NSEvent, NSEventModifierFlags, NSFont, NSFontAttributeName, NSForegroundColorAttributeName,
    NSGraphicsContext, NSImage, NSRunningApplication, NSScreen, NSStringDrawing, NSView, NSWindow,
    NSWindowCollectionBehavior, NSWindowStyleMask, NSWorkspace,
};
use objc2_core_graphics::{
    CGBitmapContextCreate, CGBitmapContextCreateImage, CGColorSpace, CGContext, CGImageAlphaInfo,
    CGLineCap,
};
use objc2_foundation::{
    NSAttributedStringKey, NSDictionary, NSNotification, NSNotificationCenter, NSOperationQueue,
    NSPoint, NSRect, NSSize, NSString,
};

use super::{
    FontWeight, Modifiers, OverlayEvent, PhysicalKey, PointerButton, Rect, Rgb, Scene, SceneItem,
    TextAlignment,
};
use crate::screen_capture::ScreenError;

const PANEL_MARGIN: f64 = 28.0;
const SHIELD_LEVEL: isize = 30;
const CARD_LEVEL: isize = 31;

static ACTIVE_SENDER: std::sync::Mutex<Option<Sender<OverlayEvent>>> = std::sync::Mutex::new(None);

thread_local! {
    static WINDOWS: RefCell<Vec<(Retained<ShieldWindow>, Retained<ShieldView>)>> = const { RefCell::new(Vec::new()) };
    static CARD: RefCell<Option<CardWindowState>> = const { RefCell::new(None) };
    static PREVIOUS_APP: RefCell<Option<Retained<NSRunningApplication>>> = const { RefCell::new(None) };
    static PREVIOUS_CURSOR: RefCell<Option<Retained<NSCursor>>> = const { RefCell::new(None) };
    static CUSTOM_CURSOR: RefCell<Option<Retained<NSCursor>>> = const { RefCell::new(None) };
    static FOCUS_OBSERVER: RefCell<Option<Retained<ProtocolObject<dyn objc2::runtime::NSObjectProtocol>>>> = const { RefCell::new(None) };
}

struct CardWindowState {
    window: Retained<CardWindow>,
    view: Retained<ShieldView>,
    visible: bool,
}

struct ShieldWindowIvars;

define_class!(
    #[unsafe(super(NSWindow))]
    #[name = "FlickdashScreenShieldWindow"]
    #[ivars = ShieldWindowIvars]
    struct ShieldWindow;

    impl ShieldWindow {
        #[unsafe(method(canBecomeKeyWindow))]
        fn can_become_key_window(&self) -> bool {
            true
        }
    }
);

struct CardWindowIvars;

define_class!(
    #[unsafe(super(NSWindow))]
    #[name = "FlickdashScreenCardWindow"]
    #[ivars = CardWindowIvars]
    struct CardWindow;

    impl CardWindow {
        #[unsafe(method(canBecomeKeyWindow))]
        fn can_become_key_window(&self) -> bool {
            false
        }

        #[unsafe(method(canBecomeMainWindow))]
        fn can_become_main_window(&self) -> bool {
            false
        }
    }
);

struct ShieldViewIvars {
    content: RefCell<Option<(Scene, NSPoint)>>,
    shift_down: Cell<bool>,
    crosshair_cursor: Cell<bool>,
}

define_class!(
    #[unsafe(super(NSView))]
    #[name = "FlickdashScreenShieldView"]
    #[ivars = ShieldViewIvars]
    struct ShieldView;

    impl ShieldView {
        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_first_responder(&self) -> bool {
            true
        }

        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _event: Option<&NSEvent>) -> bool {
            true
        }

        #[unsafe(method(resetCursorRects))]
        fn reset_cursor_rects(&self) {
            if self.ivars().crosshair_cursor.get() {
                let cursor = CUSTOM_CURSOR.with(|slot| slot.borrow().clone());
                if let Some(cursor) = cursor {
                    self.addCursorRect_cursor(self.bounds(), &cursor);
                }
            }
        }

        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _dirty: NSRect) {
            let content = self.ivars().content.borrow();
            if let Some((scene, origin)) = content.as_ref() {
                draw_scene(scene, *origin);
            }
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            send(OverlayEvent::ButtonPressed {
                button: PointerButton::Left,
                modifiers: modifiers(event),
            });
        }

        #[unsafe(method(rightMouseDown:))]
        fn right_mouse_down(&self, event: &NSEvent) {
            send(OverlayEvent::ButtonPressed {
                button: PointerButton::Right,
                modifiers: modifiers(event),
            });
        }

        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &NSEvent) {
            if let Some(key) = physical_key(event.keyCode()) {
                send(OverlayEvent::KeyPressed {
                    key,
                    modifiers: modifiers(event),
                    repeat: event.isARepeat(),
                });
            }
        }

        #[unsafe(method(flagsChanged:))]
        fn flags_changed(&self, event: &NSEvent) {
            let down = event.modifierFlags().contains(NSEventModifierFlags::Shift);
            let was_down = self.ivars().shift_down.replace(down);
            if down && !was_down {
                send(OverlayEvent::KeyPressed {
                    key: PhysicalKey::Shift,
                    modifiers: modifiers(event),
                    repeat: false,
                });
            }
        }
    }
);

fn send(event: OverlayEvent) {
    if let Ok(slot) = ACTIVE_SENDER.lock() {
        if let Some(sender) = slot.as_ref() {
            let _ = sender.send(event);
        }
    }
}

fn modifiers(event: &NSEvent) -> Modifiers {
    let flags = event.modifierFlags();
    Modifiers {
        shift: flags.contains(NSEventModifierFlags::Shift),
        control: flags.contains(NSEventModifierFlags::Control),
        alt: flags.contains(NSEventModifierFlags::Option),
        command: flags.contains(NSEventModifierFlags::Command),
    }
}

fn physical_key(code: u16) -> Option<PhysicalKey> {
    Some(match code {
        0 => PhysicalKey::A,
        1 => PhysicalKey::S,
        2 => PhysicalKey::D,
        8 => PhysicalKey::C,
        13 => PhysicalKey::W,
        18 => PhysicalKey::Digit1,
        19 => PhysicalKey::Digit2,
        20 => PhysicalKey::Digit3,
        48 => PhysicalKey::Tab,
        49 => PhysicalKey::Space,
        36 | 76 => PhysicalKey::Enter,
        53 => PhysicalKey::Escape,
        123 => PhysicalKey::ArrowLeft,
        124 => PhysicalKey::ArrowRight,
        125 => PhysicalKey::ArrowDown,
        126 => PhysicalKey::ArrowUp,
        _ => return None,
    })
}

fn appkit_rect(origin: NSPoint, scene_height: i32, rect: Rect) -> NSRect {
    NSRect::new(
        NSPoint::new(
            origin.x + f64::from(rect.x),
            origin.y + f64::from(scene_height - rect.y - rect.height),
        ),
        NSSize::new(f64::from(rect.width.max(0)), f64::from(rect.height.max(0))),
    )
}

fn color(rgb: Rgb) -> Retained<NSColor> {
    NSColor::colorWithSRGBRed_green_blue_alpha(
        f64::from(rgb.0) / 255.0,
        f64::from(rgb.1) / 255.0,
        f64::from(rgb.2) / 255.0,
        1.0,
    )
}

fn draw_hotspot_crosshair(
    cg: &CGContext,
    origin: NSPoint,
    scene_height: i32,
    rect: Rect,
    cell: i32,
    column: usize,
    row: usize,
) {
    let center_x = rect.x + column as i32 * cell + cell / 2;
    let center_y = rect.y + row as i32 * cell + cell / 2;
    let gap = cell / 2 + 2;
    let extent = (cell * 5).max(gap + 6);
    let left = (center_x - extent).max(rect.x + 2);
    let right = (center_x + extent).min(rect.x + rect.width - 2);
    let top = (center_y - extent).max(rect.y + 2);
    let bottom = (center_y + extent).min(rect.y + rect.height - 2);
    for (thickness, color) in [(3, Rgb(18, 20, 24)), (1, Rgb(255, 255, 255))] {
        CGContext::set_rgb_fill_color(
            Some(cg),
            f64::from(color.0) / 255.0,
            f64::from(color.1) / 255.0,
            f64::from(color.2) / 255.0,
            1.0,
        );
        let fill = |line: Rect| {
            CGContext::fill_rect(Some(cg), appkit_rect(origin, scene_height, line));
        };
        if center_x - gap > left {
            fill(Rect::new(
                left,
                center_y - thickness / 2,
                center_x - gap - left,
                thickness,
            ));
        }
        if right > center_x + gap {
            fill(Rect::new(
                center_x + gap,
                center_y - thickness / 2,
                right - center_x - gap,
                thickness,
            ));
        }
        if center_y - gap > top {
            fill(Rect::new(
                center_x - thickness / 2,
                top,
                thickness,
                center_y - gap - top,
            ));
        }
        if bottom > center_y + gap {
            fill(Rect::new(
                center_x - thickness / 2,
                center_y + gap,
                thickness,
                bottom - center_y - gap,
            ));
        }
    }
}

fn crosshair_cursor() -> Option<Retained<NSCursor>> {
    const SIZE: usize = 56;
    let color_space = CGColorSpace::new_device_rgb()?;
    let context = unsafe {
        CGBitmapContextCreate(
            std::ptr::null_mut(),
            SIZE,
            SIZE,
            8,
            SIZE * 4,
            Some(&color_space),
            CGImageAlphaInfo::PremultipliedLast.0,
        )
    }?;
    let center = SIZE as f64 / 2.0;
    let gap = 7.5;
    let extent = 20.0;
    let arms = [
        (center - extent, center, center - gap, center),
        (center + gap, center, center + extent, center),
        (center, center - extent, center, center - gap),
        (center, center + gap, center, center + extent),
    ];
    for (line_width, red, green, blue) in [(5.0, 0.06, 0.07, 0.09), (1.75, 1.0, 1.0, 1.0)] {
        CGContext::begin_path(Some(&context));
        for (x1, y1, x2, y2) in arms {
            CGContext::move_to_point(Some(&context), x1, y1);
            CGContext::add_line_to_point(Some(&context), x2, y2);
        }
        CGContext::set_rgb_stroke_color(Some(&context), red, green, blue, 1.0);
        CGContext::set_line_width(Some(&context), line_width);
        CGContext::set_line_cap(Some(&context), CGLineCap::Round);
        CGContext::stroke_path(Some(&context));
    }
    let image = CGBitmapContextCreateImage(Some(&context))?;
    let image = NSImage::initWithCGImage_size(
        NSImage::alloc(),
        &image,
        NSSize::new(SIZE as f64 / 2.0, SIZE as f64 / 2.0),
    );
    Some(NSCursor::initWithImage_hotSpot(
        NSCursor::alloc(),
        &image,
        NSPoint::new(center / 2.0, center / 2.0),
    ))
}

fn draw_scene(scene: &Scene, origin: NSPoint) {
    let Some(context) = NSGraphicsContext::currentContext() else {
        return;
    };
    let cg = context.CGContext();
    for item in &scene.items {
        match item {
            SceneItem::Fill {
                rect,
                radius,
                color: fill_color,
            } => {
                let frame = appkit_rect(origin, scene.height, *rect);
                if *radius > 0 {
                    color(*fill_color).setFill();
                    NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(
                        frame,
                        f64::from(*radius),
                        f64::from(*radius),
                    )
                    .fill();
                } else {
                    CGContext::set_rgb_fill_color(
                        Some(&cg),
                        f64::from(fill_color.0) / 255.0,
                        f64::from(fill_color.1) / 255.0,
                        f64::from(fill_color.2) / 255.0,
                        1.0,
                    );
                    CGContext::fill_rect(Some(&cg), frame);
                }
            }
            SceneItem::Pixels {
                rect,
                columns,
                rows,
                cell,
                pixels,
                hotspot,
            } => {
                for (index, pixel) in pixels
                    .iter()
                    .enumerate()
                    .take((*columns * *rows).min(pixels.len()))
                {
                    let column = index % (*columns).max(1);
                    let row = index / (*columns).max(1);
                    let cell_rect = Rect::new(
                        rect.x + column as i32 * *cell,
                        rect.y + row as i32 * *cell,
                        *cell,
                        *cell,
                    );
                    CGContext::set_rgb_fill_color(
                        Some(&cg),
                        f64::from(pixel.0) / 255.0,
                        f64::from(pixel.1) / 255.0,
                        f64::from(pixel.2) / 255.0,
                        1.0,
                    );
                    CGContext::fill_rect(Some(&cg), appkit_rect(origin, scene.height, cell_rect));
                }
                if let Some((column, row)) = hotspot {
                    if *column < *columns && *row < *rows {
                        draw_hotspot_crosshair(
                            &cg,
                            origin,
                            scene.height,
                            *rect,
                            *cell,
                            *column,
                            *row,
                        );
                    }
                }
            }
            SceneItem::Text {
                rect,
                text,
                size,
                weight,
                color: text_color,
                monospaced,
                alignment,
            } => {
                let string = NSString::from_str(text);
                let font = if *monospaced {
                    let font_weight = match weight {
                        FontWeight::Regular => 0.0,
                        FontWeight::Medium => 0.3,
                        FontWeight::Strong => 0.6,
                    };
                    NSFont::monospacedSystemFontOfSize_weight(f64::from(*size), font_weight)
                } else {
                    NSFont::systemFontOfSize_weight(
                        f64::from(*size),
                        match weight {
                            FontWeight::Regular => 0.0,
                            FontWeight::Medium => 0.3,
                            FontWeight::Strong => 0.6,
                        },
                    )
                };
                let text_color = color(*text_color);
                let font: Retained<AnyObject> = unsafe { Retained::cast_unchecked(font) };
                let text_color: Retained<AnyObject> =
                    unsafe { Retained::cast_unchecked(text_color) };
                let attributes: Retained<NSDictionary<NSAttributedStringKey, AnyObject>> = unsafe {
                    NSDictionary::from_slices(
                        &[NSFontAttributeName, NSForegroundColorAttributeName],
                        &[&*font, &*text_color],
                    )
                };
                let measured = unsafe { string.sizeWithAttributes(Some(&attributes)) };
                let available = f64::from(rect.width.max(0));
                let offset = match alignment {
                    TextAlignment::Left => 0.0,
                    TextAlignment::Center => ((available - measured.width) / 2.0).max(0.0),
                    TextAlignment::Right => (available - measured.width).max(0.0),
                };
                let point = NSPoint::new(
                    origin.x + f64::from(rect.x) + offset,
                    origin.y
                        + f64::from(scene.height - rect.y - rect.height)
                        + ((f64::from(rect.height) - measured.height) / 2.0).max(0.0),
                );
                unsafe {
                    string.drawAtPoint_withAttributes(point, Some(&attributes));
                }
            }
        }
    }
}

impl ShieldView {
    fn new(thread: MainThreadMarker, frame: NSRect, crosshair_cursor: bool) -> Retained<Self> {
        let view = Self::alloc(thread).set_ivars(ShieldViewIvars {
            content: RefCell::new(None),
            shift_down: Cell::new(false),
            crosshair_cursor: Cell::new(crosshair_cursor),
        });
        unsafe { msg_send![super(view), initWithFrame: frame] }
    }

    fn set_content(&self, content: Option<(Scene, NSPoint)>) {
        *self.ivars().content.borrow_mut() = content;
        self.setNeedsDisplay(true);
    }
}

pub struct Overlay {
    pending: Arc<std::sync::Mutex<PendingOverlay>>,
}

struct PendingOverlay {
    scheduled: bool,
    scene: Option<Scene>,
    clear: bool,
}

pub fn prepare_helper() -> Result<(), ScreenError> {
    let Some(thread) = MainThreadMarker::new() else {
        return Err(ScreenError::Unsupported);
    };
    let app = NSApplication::sharedApplication(thread);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    app.finishLaunching();
    Ok(())
}

pub fn run_helper_loop() {
    let Some(thread) = MainThreadMarker::new() else {
        return;
    };
    NSApplication::sharedApplication(thread).run();
}

pub fn finish_helper() {
    DispatchQueue::main().exec_async(|| {
        if let Some(thread) = MainThreadMarker::new() {
            NSApplication::sharedApplication(thread).terminate(None);
        }
    });
}

pub fn allow_helper_foreground(_process_id: u32) {}

fn activate_shield() {
    let Some(thread) = MainThreadMarker::new() else {
        return;
    };
    let app = NSApplication::sharedApplication(thread);
    #[allow(deprecated)]
    app.activateIgnoringOtherApps(true);
}

fn restore_previous_app() {
    let workspace = NSWorkspace::sharedWorkspace();
    let helper_is_frontmost = workspace
        .frontmostApplication()
        .is_some_and(|application| application.processIdentifier() == std::process::id() as i32);
    if !helper_is_frontmost {
        PREVIOUS_APP.with(|slot| {
            slot.borrow_mut().take();
        });
        return;
    }
    let previous = PREVIOUS_APP.with(|slot| slot.borrow_mut().take());
    let Some(previous) = previous else {
        return;
    };
    if !previous.isTerminated() {
        let _ = previous.activateWithOptions(NSApplicationActivationOptions::ActivateAllWindows);
    }
}

fn install_focus_observer() {
    FOCUS_OBSERVER.with(|slot| {
        if slot.borrow().is_some() {
            return;
        }
        let block = RcBlock::new(|_notification: NonNull<NSNotification>| {
            send(OverlayEvent::FocusLost);
        });
        let center = NSNotificationCenter::defaultCenter();
        let queue = NSOperationQueue::mainQueue();
        let token = unsafe {
            center.addObserverForName_object_queue_usingBlock(
                Some(NSApplicationDidResignActiveNotification),
                None,
                Some(&queue),
                &block,
            )
        };
        *slot.borrow_mut() = Some(token);
    });
}

impl Overlay {
    pub fn show(sender: Sender<OverlayEvent>) -> Result<Self, ScreenError> {
        if MainThreadMarker::new().is_some() {
            return Self::show_on_main(sender);
        }
        let (result_sender, result_receiver) = mpsc::channel();
        DispatchQueue::main().exec_async(move || {
            let _ = result_sender.send(Self::show_on_main(sender));
        });
        result_receiver
            .recv_timeout(Duration::from_secs(10))
            .map_err(|_| ScreenError::CaptureFailed)?
    }

    fn show_on_main(sender: Sender<OverlayEvent>) -> Result<Self, ScreenError> {
        let Some(thread) = MainThreadMarker::new() else {
            return Err(ScreenError::Unsupported);
        };
        let workspace = NSWorkspace::sharedWorkspace();
        let previous = previous_application(&workspace);
        PREVIOUS_APP.with(|slot| {
            *slot.borrow_mut() = previous;
        });
        if let Ok(mut slot) = ACTIVE_SENDER.lock() {
            *slot = Some(sender);
        }
        install_focus_observer();
        let screens = NSScreen::screens(thread);
        let cursor = crosshair_cursor().unwrap_or_else(NSCursor::crosshairCursor);
        CUSTOM_CURSOR.with(|slot| {
            *slot.borrow_mut() = Some(cursor);
        });
        let mut windows = Vec::new();
        for screen in screens.iter() {
            let frame = screen.frame();
            let allocated = ShieldWindow::alloc(thread).set_ivars(ShieldWindowIvars);
            let window: Retained<ShieldWindow> = unsafe {
                msg_send![
                    super(allocated),
                    initWithContentRect: frame,
                    styleMask: NSWindowStyleMask::Borderless,
                    backing: NSBackingStoreType::Buffered,
                    defer: false
                ]
            };
            window.setOpaque(false);
            window.setBackgroundColor(Some(&NSColor::clearColor()));
            window.setHasShadow(false);
            window.setIgnoresMouseEvents(false);
            unsafe {
                window.setReleasedWhenClosed(false);
            }
            window.setCollectionBehavior(
                NSWindowCollectionBehavior::CanJoinAllSpaces
                    | NSWindowCollectionBehavior::FullScreenAuxiliary
                    | NSWindowCollectionBehavior::Stationary
                    | NSWindowCollectionBehavior::IgnoresCycle,
            );
            window.setLevel(SHIELD_LEVEL);
            // The full-screen window is input-only. Keeping the visual card in
            // a separate small window prevents each pointer update from
            // invalidating a display-sized Retina backing store.
            let view = ShieldView::new(thread, frame, true);
            window.setContentView(Some(&view));
            window.invalidateCursorRectsForView(&view);
            window.setInitialFirstResponder(Some(&view));
            window.orderFrontRegardless();
            windows.push((window, view));
        }
        if windows.is_empty() {
            CUSTOM_CURSOR.with(|slot| {
                slot.borrow_mut().take();
            });
            return Err(ScreenError::CaptureFailed);
        }
        PREVIOUS_CURSOR.with(|slot| {
            if slot.borrow().is_none() {
                *slot.borrow_mut() = Some(NSCursor::currentCursor());
            }
        });
        if let Some(cursor) = CUSTOM_CURSOR.with(|slot| slot.borrow().clone()) {
            cursor.set();
        }
        WINDOWS.with(|slot| *slot.borrow_mut() = windows);
        let card_frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(1.0, 1.0));
        let allocated = CardWindow::alloc(thread).set_ivars(CardWindowIvars);
        let card: Retained<CardWindow> = unsafe {
            msg_send![
                super(allocated),
                initWithContentRect: card_frame,
                styleMask: NSWindowStyleMask::Borderless,
                backing: NSBackingStoreType::Buffered,
                defer: false
            ]
        };
        card.setOpaque(false);
        card.setBackgroundColor(Some(&NSColor::clearColor()));
        card.setHasShadow(false);
        card.setIgnoresMouseEvents(true);
        unsafe {
            card.setReleasedWhenClosed(false);
        }
        card.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::FullScreenAuxiliary
                | NSWindowCollectionBehavior::Stationary
                | NSWindowCollectionBehavior::IgnoresCycle,
        );
        card.setLevel(CARD_LEVEL);
        let card_view = ShieldView::new(thread, card_frame, false);
        card.setContentView(Some(&card_view));
        card.orderOut(None);
        CARD.with(|slot| {
            *slot.borrow_mut() = Some(CardWindowState {
                window: card,
                view: card_view,
                visible: false,
            });
        });
        activate_shield();
        WINDOWS.with(|slot| {
            if let Some((window, view)) = slot.borrow().first() {
                window.makeKeyAndOrderFront(None);
                let _: bool = unsafe { msg_send![&**window, makeFirstResponder: &**view] };
            }
        });
        Ok(Self {
            pending: Arc::new(std::sync::Mutex::new(PendingOverlay {
                scheduled: false,
                scene: None,
                clear: false,
            })),
        })
    }

    pub fn update(&self, scene: Scene) {
        self.schedule(|pending| {
            pending.clear = false;
            pending.scene = Some(scene);
        });
    }

    pub fn hide(&self) {
        DispatchQueue::main().exec_async(|| {
            WINDOWS.with(|slot| {
                for (window, _) in slot.borrow().iter() {
                    window.orderOut(None);
                }
                slot.borrow_mut().clear();
            });
            CARD.with(|slot| {
                if let Some(card) = slot.borrow_mut().as_mut() {
                    card.window.orderOut(None);
                    card.visible = false;
                    card.view.set_content(None);
                }
            });
            PREVIOUS_CURSOR.with(|slot| {
                if let Some(cursor) = slot.borrow_mut().take() {
                    cursor.set();
                }
            });
            CUSTOM_CURSOR.with(|slot| {
                slot.borrow_mut().take();
            });
            restore_previous_app();
        });
        if let Ok(mut slot) = ACTIVE_SENDER.lock() {
            *slot = None;
        }
    }

    pub fn poll(&self) {
        // Focus loss arrives through NSApplicationDidResignActiveNotification.
        // Polling from the worker used to synchronously block on the main
        // thread every 16 ms and amplified any drawing backpressure.
    }

    pub fn clear(&self) {
        self.schedule(|pending| {
            pending.scene = None;
            pending.clear = true;
        });
    }

    fn schedule(&self, change: impl FnOnce(&mut PendingOverlay)) {
        let Ok(mut pending) = self.pending.lock() else {
            return;
        };
        change(&mut pending);
        if pending.scheduled {
            return;
        }
        pending.scheduled = true;
        drop(pending);
        let pending = Arc::clone(&self.pending);
        DispatchQueue::main().exec_async(move || loop {
            let action = match pending.lock() {
                Ok(mut state) => {
                    if state.clear {
                        state.clear = false;
                        Some(None)
                    } else if let Some(scene) = state.scene.take() {
                        Some(Some(scene))
                    } else {
                        state.scheduled = false;
                        None
                    }
                }
                Err(_) => None,
            };
            match action {
                Some(Some(scene)) => draw_scene_card(scene),
                Some(None) => clear_scene_card(),
                None => return,
            }
        });
    }
}

fn card_origin(pointer: NSPoint, frame: NSRect, scene_width: f64, scene_height: f64) -> NSPoint {
    let mut x = pointer.x + PANEL_MARGIN;
    let mut y = pointer.y - PANEL_MARGIN - scene_height;
    if x + scene_width > frame.origin.x + frame.size.width {
        x = pointer.x - PANEL_MARGIN - scene_width;
    }
    if y < frame.origin.y {
        y = pointer.y + PANEL_MARGIN;
    }
    let max_x = (frame.origin.x + frame.size.width - scene_width).max(frame.origin.x);
    let max_y = (frame.origin.y + frame.size.height - scene_height).max(frame.origin.y);
    x = x.clamp(frame.origin.x, max_x);
    y = y.clamp(frame.origin.y, max_y);
    NSPoint::new(x, y)
}

fn draw_scene_card(scene: Scene) {
    let Some(thread) = MainThreadMarker::new() else {
        return;
    };
    let pointer = NSEvent::mouseLocation();
    let screens = NSScreen::screens(thread);
    let Some(frame) = screens
        .iter()
        .find(|screen| {
            let frame = screen.frame();
            pointer.x >= frame.origin.x
                && pointer.x < frame.origin.x + frame.size.width
                && pointer.y >= frame.origin.y
                && pointer.y < frame.origin.y + frame.size.height
        })
        .or_else(|| screens.iter().next())
        .map(|screen| screen.frame())
    else {
        return;
    };
    let scene_width = f64::from(scene.width);
    let scene_height = f64::from(scene.height);
    let origin = card_origin(pointer, frame, scene_width, scene_height);
    let card_frame = NSRect::new(origin, NSSize::new(scene_width, scene_height));
    CARD.with(|slot| {
        let mut slot = slot.borrow_mut();
        let Some(card) = slot.as_mut() else {
            return;
        };
        card.view.set_content(Some((scene, NSPoint::new(0.0, 0.0))));
        if card.window.frame() != card_frame {
            card.window.setFrame_display(card_frame, false);
        }
        if !card.visible {
            card.window.orderFrontRegardless();
            card.visible = true;
        }
        card.window.displayIfNeeded();
    });
}

fn clear_scene_card() {
    CARD.with(|slot| {
        if let Some(card) = slot.borrow_mut().as_mut() {
            card.window.orderOut(None);
            card.visible = false;
            card.view.set_content(None);
        }
    });
}

fn previous_application(workspace: &NSWorkspace) -> Option<Retained<NSRunningApplication>> {
    let current = NSRunningApplication::currentApplication();
    let current_bundle = current.bundleIdentifier().map(|value| value.to_string());
    workspace.frontmostApplication().filter(|application| {
        if application.processIdentifier() == current.processIdentifier() {
            return false;
        }
        let bundle = application
            .bundleIdentifier()
            .map(|value| value.to_string());
        !(current_bundle.is_some() && bundle == current_bundle)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(x: f64, y: f64, width: f64, height: f64) -> NSRect {
        NSRect::new(NSPoint::new(x, y), NSSize::new(width, height))
    }

    #[test]
    fn card_follows_the_pointer_and_flips_before_the_screen_edges() {
        let frame = screen(0.0, 0.0, 1512.0, 982.0);
        assert_eq!(
            card_origin(NSPoint::new(300.0, 600.0), frame, 372.0, 499.0),
            NSPoint::new(328.0, 73.0)
        );
        assert_eq!(
            card_origin(NSPoint::new(1400.0, 600.0), frame, 372.0, 499.0),
            NSPoint::new(1000.0, 73.0)
        );
        assert_eq!(
            card_origin(NSPoint::new(300.0, 100.0), frame, 372.0, 499.0),
            NSPoint::new(328.0, 128.0)
        );
    }

    #[test]
    fn card_origin_handles_negative_screens_and_oversized_scenes() {
        let external = screen(-1512.0, 0.0, 1512.0, 982.0);
        assert_eq!(
            card_origin(NSPoint::new(-100.0, 600.0), external, 372.0, 499.0),
            NSPoint::new(-500.0, 73.0)
        );
        let frame = screen(0.0, 0.0, 1512.0, 982.0);
        assert_eq!(
            card_origin(NSPoint::new(700.0, 500.0), frame, 2000.0, 1200.0),
            NSPoint::new(0.0, 0.0)
        );
    }

    #[test]
    fn custom_crosshair_cursor_has_a_centered_hotspot() {
        let cursor = crosshair_cursor().expect("custom crosshair cursor");
        let hotspot = cursor.hotSpot();
        assert_eq!((hotspot.x, hotspot.y), (14.0, 14.0));
        let size = cursor.image().size();
        assert_eq!((size.width, size.height), (28.0, 28.0));
    }
}
