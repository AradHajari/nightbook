//! A panel that never becomes the key window, with the system's web view in it. A second one below it carries the
//! shadow and lets every click through.

use super::{
    place::{AppWindow, RADIUS, REACH, Rect, SHADOW_IN_THE_DARK, SHADOW_IN_THE_LIGHT},
    window::Panel,
};
use anyhow::{Context, Result};
use block2::RcBlock;
use objc2::{MainThreadMarker, MainThreadOnly, rc::Retained};
use objc2_app_kit::{
    NSAnimatablePropertyContainer, NSAnimationContext, NSApplication, NSApplicationActivationPolicy,
    NSBackingStoreType, NSColor, NSEvent, NSFloatingWindowLevel, NSPanel, NSRunningApplication, NSScreen,
    NSWindowAnimationBehavior, NSWindowCollectionBehavior, NSWindowOrderingMode, NSWindowSharingType,
    NSWindowStyleMask,
};
use objc2_core_foundation::{CFArray, CFDictionary, CFNumber, CFRetained, CFString, CFType, CGRect, CGSize};
use objc2_core_graphics::{
    CGDisplayIsAsleep, CGDisplayIsInMirrorSet, CGEventSource, CGEventSourceStateID, CGEventType, CGMainDisplayID,
    CGPath, CGRectMakeWithDictionaryRepresentation, CGSessionCopyCurrentDictionary, CGWindowLevelForKey,
    CGWindowLevelKey, CGWindowListCopyWindowInfo, CGWindowListOption, kCGNullWindowID, kCGWindowAlpha, kCGWindowBounds,
    kCGWindowIsOnscreen, kCGWindowLayer, kCGWindowName, kCGWindowNumber, kCGWindowOwnerName, kCGWindowOwnerPID,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSTimer};
use std::{ptr::NonNull, rc::Rc};
use wry::raw_window_handle::{AppKitWindowHandle, HandleError, HasWindowHandle, RawWindowHandle, WindowHandle};

/// So long after the last key somebody is still typing, in seconds.
const TYPING: f64 = 2.0;

pub struct Window {
    card: Retained<NSPanel>,
    shadow: Retained<NSPanel>,
}

/// Runs until the process ends.
pub fn run(start: impl FnOnce(Rc<Window>) -> Result<()>) -> Result<()> {
    let main = MainThreadMarker::new().context("The floating window needs the main thread")?;
    let app = NSApplication::sharedApplication(main);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    let card = panel(main);
    let shadow = panel(main);
    shadow.setIgnoresMouseEvents(true);
    shadow.setAlphaValue(0.0);
    shadow.contentView().context("The shadow has no view")?.setWantsLayer(true);
    start(Rc::new(Window { card, shadow }))?;
    app.run();
    Ok(())
}

fn panel(main: MainThreadMarker) -> Retained<NSPanel> {
    let panel = NSPanel::initWithContentRect_styleMask_backing_defer(
        NSPanel::alloc(main),
        NSRect::ZERO,
        // Without a title bar a panel cannot become the key window, so the keyboard stays where it is.
        NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
        NSBackingStoreType::Buffered,
        false,
    );
    panel.setLevel(NSFloatingWindowLevel);
    panel.setCollectionBehavior(
        NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::FullScreenAuxiliary
            | NSWindowCollectionBehavior::Stationary
            | NSWindowCollectionBehavior::IgnoresCycle,
    );
    panel.setHidesOnDeactivate(false);
    panel.setOpaque(false);
    panel.setBackgroundColor(Some(&NSColor::clearColor()));
    panel.setHasShadow(false);
    // The page fades itself in and out.
    panel.setAnimationBehavior(NSWindowAnimationBehavior::None);
    // Until the page says otherwise.
    panel.setSharingType(NSWindowSharingType::None);
    panel
}

impl HasWindowHandle for Window {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let view = self.card.contentView().ok_or(HandleError::Unavailable)?;
        let handle = AppKitWindowHandle::new(NonNull::from(&*view).cast());
        // The panel keeps its view as long as it lives.
        Ok(unsafe { WindowHandle::borrow_raw(RawWindowHandle::AppKit(handle)) })
    }
}

impl Panel for Window {
    fn scale(&self) -> f64 {
        1.0
    }

    fn screens(&self, app: Option<u32>) -> Vec<Rect> {
        let windows = read(CGWindowListOption::OptionOnScreenOnly, kCGNullWindowID);
        let screens = NSScreen::screens(self.card.mtm());
        let free = screens.iter().filter(|screen| is_free(&self.down(screen.frame()), &windows, app));
        free.map(|screen| self.down(screen.visibleFrame())).collect()
    }

    fn pointer(&self) -> (f64, f64) {
        let at = NSEvent::mouseLocation();
        let at = self.down(NSRect::new(at, NSSize::ZERO));
        (at.x, at.y)
    }

    fn is_away(&self, _: Option<u32>) -> bool {
        let session = CGSessionCopyCurrentDictionary();
        let session = session.map(|all| unsafe { CFRetained::cast_unchecked::<CFDictionary<CFString, CFType>>(all) });
        let is_locked =
            session.is_none_or(|all| all.get(&CFString::from_static_str("CGSSessionScreenIsLocked")).is_some());
        let screen = CGMainDisplayID();
        // The same picture on two screens is how most people show something to others.
        is_locked || CGDisplayIsAsleep(screen) || CGDisplayIsInMirrorSet(screen)
    }

    fn is_pressed(&self) -> bool {
        NSEvent::pressedMouseButtons() != 0
    }

    fn is_typing(&self, app: Option<u32>) -> bool {
        let source = CGEventSourceStateID::CombinedSessionState;
        CGEventSource::seconds_since_last_event_type(source, CGEventType::KeyDown) < TYPING
            && app.is_none_or(is_in_front)
    }

    fn place(&self, to: Rect, dark: bool) {
        let frame = self.up(to);
        self.card.setFrame_display(frame, true);
        let room = NSRect::new(
            NSPoint::new(frame.origin.x - REACH, frame.origin.y - REACH),
            NSSize::new(to.w + REACH * 2.0, to.h + REACH * 2.0),
        );
        self.shadow.setFrame_display(room, true);
        let Some(layer) = self.shadow.contentView().and_then(|view| view.layer()) else { return };
        let look = if dark { SHADOW_IN_THE_DARK } else { SHADOW_IN_THE_LIGHT };
        let shape = CGRect::new(NSPoint::new(REACH, REACH), frame.size);
        let path = unsafe { CGPath::with_rounded_rect(shape, RADIUS, RADIUS, std::ptr::null()) };
        layer.setShadowPath(Some(&path));
        layer.setShadowOffset(CGSize::new(0.0, -look.down));
        layer.setShadowRadius(look.blur / 2.0);
        layer.setShadowOpacity(look.strength as f32);
    }

    fn show(&self) {
        // Or else the system gives the focus to the first button.
        self.card.setInitialFirstResponder(self.card.contentView().as_deref());
        self.card.orderFrontRegardless();
        unsafe { self.card.addChildWindow_ordered(&self.shadow, NSWindowOrderingMode::Below) };
    }

    fn fade_shadow(self: &Rc<Self>, to: f64, seconds: f64) {
        NSAnimationContext::beginGrouping();
        NSAnimationContext::currentContext().setDuration(seconds);
        self.shadow.animator().setAlphaValue(to);
        NSAnimationContext::endGrouping();
    }

    fn hide(&self) {
        self.card.removeChildWindow(&self.shadow);
        self.shadow.orderOut(None);
        self.card.orderOut(None);
    }

    fn show_in_pictures(&self, shows: bool) {
        let how = if shows { NSWindowSharingType::ReadOnly } else { NSWindowSharingType::None };
        self.card.setSharingType(how);
        self.shadow.setSharingType(how);
    }

    fn after(&self, seconds: f64, work: impl Fn() + 'static) {
        let work = RcBlock::new(move |_| work());
        unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(seconds, false, &work) };
    }

    fn app_of(&self, process: u32) -> Option<u32> {
        let mut process = process as i32;
        // The first process of all started itself.
        while process > 1 {
            let app = NSRunningApplication::runningApplicationWithProcessIdentifier(process);
            if app.is_some_and(|app| app.activationPolicy() == NSApplicationActivationPolicy::Regular) {
                return Some(process as u32);
            }
            process = parent(process)?;
        }
        None
    }

    fn windows(&self) -> Vec<AppWindow> {
        let normal = |window: &OnScreen| window.layer == 0 && window.alpha > 0.0;
        let all = on_screen().into_iter().filter(normal).map(|window| window.window);
        all.filter(|window| self.app_of(window.app) == Some(window.app)).collect()
    }

    fn window(&self, id: isize) -> Option<Rect> {
        read(CGWindowListOption::OptionIncludingWindow, id as u32).pop().map(|window| window.window.at)
    }

    fn preview(&self) -> Option<Rect> {
        let is_preview = |window: &OnScreen| {
            window.owner == "vixi-overlay"
                && window.layer == NSFloatingWindowLevel as i64
                // Without the permission to record the screen, the system does not tell the name.
                && window.name.as_ref().is_none_or(|name| name == "Vixi Preview")
        };
        on_screen().into_iter().find(is_preview).map(|window| window.window.at)
    }
}

/// What the system tells everybody about a window that can be seen.
struct OnScreen {
    window: AppWindow,
    owner: String,
    name: Option<String>,
    layer: i64,
    alpha: f64,
}

/// Nothing fills the screen, or only this app. A window in full screen has a backdrop of the system right above the
/// wallpaper, which does not say whose it is, but then only windows in full screen can be seen there. A presentation or
/// a game covers the menu bar too.
fn is_free(screen: &Rect, windows: &[OnScreen], app: Option<u32>) -> bool {
    let above_wallpaper = i64::from(CGWindowLevelForKey(CGWindowLevelKey::DesktopWindowLevelKey) + 1);
    let is_ours = |window: &OnScreen| Some(window.window.app) == app;
    let is_there =
        |window: &OnScreen| window.layer == 0 && window.alpha > 0.0 && screen.holds(window.window.at.middle());
    !windows.iter().filter(|window| window.window.at.contains(screen)).any(|window| {
        let is_backdrop = window.layer == above_wallpaper && ["WindowManager", "Dock"].contains(&&*window.owner);
        let is_normal = window.layer >= 0 && window.alpha > 0.0;
        is_backdrop && !windows.iter().any(|window| is_ours(window) && is_there(window))
            || is_normal && !is_ours(window) && is_in_front(window.window.app)
    })
}

/// It has the keyboard.
fn is_in_front(app: u32) -> bool {
    NSRunningApplication::runningApplicationWithProcessIdentifier(app as i32).is_some_and(|app| app.isActive())
}

fn on_screen() -> Vec<OnScreen> {
    let seen = CGWindowListOption::OptionOnScreenOnly | CGWindowListOption::ExcludeDesktopElements;
    read(seen, kCGNullWindowID)
}

fn read(which: CGWindowListOption, id: u32) -> Vec<OnScreen> {
    let Some(all) = CGWindowListCopyWindowInfo(which, id) else { return vec![] };
    let all: CFRetained<CFArray<CFDictionary<CFString, CFType>>> = unsafe { CFRetained::cast_unchecked(all) };
    let read = |window: CFRetained<CFDictionary<CFString, CFType>>| {
        let text = |key| Some(window.get(key)?.downcast::<CFString>().ok()?.to_string());
        let number = |key| window.get(key)?.downcast::<CFNumber>().ok();
        let bounds = window.get(unsafe { kCGWindowBounds })?.downcast::<CFDictionary>().ok()?;
        let mut at = CGRect::ZERO;
        // One that is not on the screen is only in the list when it was asked for.
        window.get(unsafe { kCGWindowIsOnscreen })?;
        unsafe { CGRectMakeWithDictionaryRepresentation(Some(&bounds), &mut at) }.then_some(())?;
        let at = Rect { x: at.origin.x, y: at.origin.y, w: at.size.width, h: at.size.height };
        Some(OnScreen {
            window: AppWindow {
                id: number(unsafe { kCGWindowNumber })?.as_isize()?,
                app: number(unsafe { kCGWindowOwnerPID })?.as_i64()? as u32,
                at,
            },
            owner: text(unsafe { kCGWindowOwnerName }).unwrap_or_default(),
            name: text(unsafe { kCGWindowName }),
            layer: number(unsafe { kCGWindowLayer })?.as_i64()?,
            alpha: number(unsafe { kCGWindowAlpha })?.as_f64()?,
        })
    };
    all.iter().filter_map(read).collect()
}

/// Also of a process of somebody else: in the Terminal, the system's `login` is in between.
fn parent(process: i32) -> Option<i32> {
    let size = size_of::<libc::proc_bsdshortinfo>() as i32;
    let mut info: libc::proc_bsdshortinfo = unsafe { std::mem::zeroed() };
    let read = unsafe { libc::proc_pidinfo(process, libc::PROC_PIDT_SHORTBSDINFO, 0, (&raw mut info).cast(), size) };
    (read == size).then_some(info.pbsi_ppid as i32)
}

impl Window {
    /// The system counts upward from the bottom of the main screen, we count downward from its top.
    fn down(&self, at: NSRect) -> Rect {
        Rect { x: at.origin.x, y: self.height() - at.origin.y - at.size.height, w: at.size.width, h: at.size.height }
    }

    fn up(&self, at: Rect) -> NSRect {
        NSRect::new(NSPoint::new(at.x, self.height() - at.y - at.h), NSSize::new(at.w, at.h))
    }

    fn height(&self) -> f64 {
        NSScreen::screens(self.card.mtm()).firstObject().map_or(0.0, |main| main.frame().size.height)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Rect = Rect { x: 0.0, y: 0.0, w: 1470.0, h: 956.0 };
    const EDITOR: u32 = 4_000_001;

    fn window(app: u32, owner: &str, layer: i64, at: Rect) -> OnScreen {
        OnScreen { window: AppWindow { id: 1, app, at }, owner: owner.into(), name: None, layer, alpha: 1.0 }
    }

    #[test]
    fn an_app_in_full_screen_is_in_the_way_of_the_others_only() {
        let above_wallpaper = CGWindowLevelForKey(CGWindowLevelKey::DesktopWindowLevelKey) + 1;
        let backdrop = window(4_000_002, "WindowManager", above_wallpaper.into(), SCREEN);
        // Below the camera.
        let editor = window(EDITOR, "Editor", 0, Rect { y: 33.0, h: 923.0, ..SCREEN });
        let elsewhere = window(EDITOR, "Editor", 0, Rect { x: 1470.0, ..SCREEN });
        assert!(is_free(&SCREEN, &[], None));
        assert!(is_free(&SCREEN, std::slice::from_ref(&editor), None));
        let all = [editor, backdrop];
        assert!(is_free(&SCREEN, &all, Some(EDITOR)));
        assert!(!is_free(&SCREEN, &all, Some(EDITOR + 5)));
        assert!(!is_free(&SCREEN, &all, None));
        let [_, backdrop] = all;
        assert!(!is_free(&SCREEN, &[elsewhere, backdrop], Some(EDITOR)));
    }
}
