//! A window that is never activated, with the system's web view in it. A second one below it carries the shadow and lets
//! every click through.

use super::{
    place::{AppWindow, RADIUS, REACH, Rect, SHADOW_IN_THE_DARK, SHADOW_IN_THE_LIGHT, Screen, while_busy},
    window::Panel,
};
use anyhow::{Context, Result};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    ffi::c_void,
    num::NonZeroIsize,
    rc::Rc,
    time::Instant,
};
use windows::{
    Win32::{
        Foundation::{COLORREF, CloseHandle, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM},
        Graphics::{
            Dwm::{
                DWM_BB_BLURREGION, DWM_BB_ENABLE, DWM_BLURBEHIND, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS,
                DwmEnableBlurBehindWindow, DwmGetWindowAttribute,
            },
            Gdi::{
                AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION, CreateCompatibleDC,
                CreateDIBSection, CreateRectRgn, DIB_RGB_COLORS, DeleteDC, DeleteObject, EnumDisplayMonitors,
                GetMonitorInfoW, HDC, HMONITOR, MONITORINFO, SelectObject,
            },
        },
        System::{
            Diagnostics::ToolHelp::{
                CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
            },
            LibraryLoader::GetModuleHandleW,
        },
        UI::{
            HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow, SetProcessDpiAwarenessContext},
            Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON},
            Shell::{QUNS_ACCEPTS_NOTIFICATIONS, QUNS_BUSY, SHQueryUserNotificationState},
            WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DispatchMessageW, EnumWindows, FindWindowW, GW_OWNER, GWL_EXSTYLE,
                GetCursorPos, GetForegroundWindow, GetMessageW, GetShellWindow, GetWindow, GetWindowLongW,
                GetWindowRect, GetWindowThreadProcessId, HWND_TOPMOST, IsIconic, IsWindowVisible, KillTimer,
                MA_NOACTIVATE, MONITORINFOF_PRIMARY, MSG, RegisterClassW, SW_HIDE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE,
                SetTimer, SetWindowDisplayAffinity, SetWindowPos, ShowWindow, TranslateMessage, ULW_ALPHA,
                UpdateLayeredWindow, WDA_EXCLUDEFROMCAPTURE, WDA_NONE, WINDOW_EX_STYLE, WM_MOUSEACTIVATE, WM_TIMER,
                WNDCLASSW, WS_CLIPCHILDREN, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
                WS_EX_TRANSPARENT, WS_POPUP,
            },
        },
    },
    core::{BOOL, w},
};
use wry::raw_window_handle::{HandleError, HasWindowHandle, RawWindowHandle, Win32WindowHandle, WindowHandle};

/// Between two pictures of a fade, in seconds.
const FRAME: f64 = 1.0 / 60.0;

pub struct Window {
    card: HWND,
    shadow: HWND,
    /// How visible the shadow is, and the fade that is under way.
    alpha: Cell<f64>,
    fade: Cell<usize>,
    /// Where the card was placed, to draw the shadow again.
    at: Cell<Option<(Rect, bool)>>,
}

type Work = Box<dyn Fn()>;
thread_local! {
    static WAITING: RefCell<HashMap<usize, Work>> = RefCell::default();
}

/// Runs until the process ends.
pub fn run(start: impl FnOnce(Rc<Window>) -> Result<()>) -> Result<()> {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let program = GetModuleHandleW(None)?.into();
        let class = WNDCLASSW {
            lpfnWndProc: Some(answer),
            hInstance: program,
            lpszClassName: w!("Vixi Memory"),
            ..Default::default()
        };
        RegisterClassW(&class);
        let window = |more: WINDOW_EX_STYLE| {
            let style = WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | more;
            let name = w!("Vixi Memory");
            CreateWindowExW(style, name, name, WS_POPUP | WS_CLIPCHILDREN, 0, 0, 0, 0, None, None, Some(program), None)
        };
        let shadow = window(WS_EX_LAYERED | WS_EX_TRANSPARENT).context("The shadow has no window")?;
        let card = window(WINDOW_EX_STYLE(0)).context("The card has no window")?;
        for one in [shadow, card] {
            // Until the page says otherwise. Older systems cannot do that.
            let _ = SetWindowDisplayAffinity(one, WDA_EXCLUDEFROMCAPTURE);
        }
        // An empty region to blur: what the page leaves clear is clear.
        let nothing = CreateRectRgn(0, 0, -1, -1);
        let clear = DWM_BLURBEHIND {
            dwFlags: DWM_BB_ENABLE | DWM_BB_BLURREGION,
            fEnable: true.into(),
            hRgnBlur: nothing,
            ..Default::default()
        };
        DwmEnableBlurBehindWindow(card, &clear)?;
        let _ = DeleteObject(nothing.into());

        start(Rc::new(Window { card, shadow, alpha: Cell::default(), fade: Cell::default(), at: Cell::default() }))?;
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            if message.message == WM_TIMER && message.hwnd.is_invalid() {
                let _ = KillTimer(None, message.wParam.0);
                // Taken out first: it may ask for the next one.
                let work = WAITING.with_borrow_mut(|all| all.remove(&message.wParam.0));
                if let Some(work) = work {
                    work();
                }
                continue;
            }
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    Ok(())
}

unsafe extern "system" fn answer(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match message {
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        _ => unsafe { DefWindowProcW(window, message, w, l) },
    }
}

impl HasWindowHandle for Window {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let window = NonZeroIsize::new(self.card.0 as isize).ok_or(HandleError::Unavailable)?;
        // It lives as long as the process.
        Ok(unsafe { WindowHandle::borrow_raw(RawWindowHandle::Win32(Win32WindowHandle::new(window))) })
    }
}

impl Panel for Window {
    fn scale(&self) -> f64 {
        f64::from(unsafe { GetDpiForWindow(self.card) }.max(96)) / 96.0
    }

    fn screens(&self, app: Option<u32>) -> Vec<Screen> {
        unsafe extern "system" fn add(monitor: HMONITOR, _: HDC, _: *mut RECT, all: LPARAM) -> BOOL {
            let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            if unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool() {
                let all = unsafe { &mut *(all.0 as *mut Vec<MONITORINFO>) };
                all.push(info);
            }
            true.into()
        }
        let mut all: Vec<MONITORINFO> = vec![];
        let _ = unsafe { EnumDisplayMonitors(None, None, Some(add), LPARAM(&raw mut all as isize)) };
        all.sort_by_key(|screen| screen.dwFlags & MONITORINFOF_PRIMARY == 0);
        if unsafe { SHQueryUserNotificationState() }.is_ok_and(|state| state == QUNS_BUSY) {
            let whole: Vec<Rect> = all.iter().map(|screen| rect(screen.rcMonitor)).collect();
            let front = unsafe { GetForegroundWindow() };
            return while_busy(&whole, front.0 as isize, &self.windows(), app);
        }
        all.iter().map(|screen| Screen { at: rect(screen.rcWork), only: None }).collect()
    }

    fn pointer(&self) -> (f64, f64) {
        let mut at = POINT::default();
        let _ = unsafe { GetCursorPos(&mut at) };
        (at.x.into(), at.y.into())
    }

    fn app_of(&self, process: u32) -> Option<u32> {
        // The desktop starts programs, but nobody works in it.
        let mut desktop = 0;
        unsafe { GetWindowThreadProcessId(GetShellWindow(), Some(&mut desktop)) };
        let (parents, apps) = (parents().ok()?, all_windows(|window| is_normal(window).then(|| owner(window))));
        let line = std::iter::successors(Some(process), |process| parents.get(process).copied());
        // A number can be used again, so the line can be a circle.
        line.take(50).find(|process| *process != desktop && apps.contains(process))
    }

    fn windows(&self) -> Vec<AppWindow> {
        all_windows(|window| {
            let at = is_normal(window).then(|| frame(window)).flatten()?;
            Some(AppWindow { id: window.0 as isize, app: owner(window), at })
        })
    }

    fn window(&self, id: isize) -> Option<Rect> {
        frame(HWND(id as *mut c_void))
    }

    fn preview(&self) -> Option<Rect> {
        unsafe {
            let window = FindWindowW(w!("VixiPreview"), None).ok()?;
            let mut at = RECT::default();
            GetWindowRect(window, &mut at).ok()?;
            IsWindowVisible(window).as_bool().then(|| rect(at))
        }
    }

    /// The system knows when it is a bad moment: a presentation, a game, or a locked screen. When it is busy, `screens`
    /// says what is left.
    fn is_away(&self) -> bool {
        unsafe { SHQueryUserNotificationState() }
            .is_ok_and(|state| state != QUNS_ACCEPTS_NOTIFICATIONS && state != QUNS_BUSY)
    }

    fn is_pressed(&self) -> bool {
        [VK_LBUTTON, VK_RBUTTON].iter().any(|button| unsafe { GetAsyncKeyState(button.0.into()) } < 0)
    }

    /// Windows tells when the last input was, but not whether it was a key or the mouse. Only a program that listens to
    /// every key could tell.
    fn is_typing(&self, _: Option<u32>) -> bool {
        false
    }

    fn place(&self, to: Rect, dark: bool) {
        let (x, y, w, h) = (to.x.round() as i32, to.y.round() as i32, to.w.round() as i32, to.h.round() as i32);
        let _ = unsafe { SetWindowPos(self.card, Some(HWND_TOPMOST), x, y, w, h, SWP_NOACTIVATE) };
        self.at.set(Some((to, dark)));
        self.draw_shadow();
    }

    fn show(&self) {
        unsafe {
            let _ = ShowWindow(self.shadow, SW_SHOWNOACTIVATE);
            let _ = ShowWindow(self.card, SW_SHOWNOACTIVATE);
        }
    }

    fn fade_shadow(self: &Rc<Self>, to: f64, seconds: f64) {
        let fade = self.fade.get() + 1;
        self.fade.set(fade);
        self.step(fade, self.alpha.get(), to, Instant::now(), seconds);
    }

    fn hide(&self) {
        unsafe {
            let _ = ShowWindow(self.card, SW_HIDE);
            let _ = ShowWindow(self.shadow, SW_HIDE);
        }
    }

    fn show_in_pictures(&self, shows: bool) {
        let how = if shows { WDA_NONE } else { WDA_EXCLUDEFROMCAPTURE };
        for one in [self.shadow, self.card] {
            let _ = unsafe { SetWindowDisplayAffinity(one, how) };
        }
    }

    fn after(&self, seconds: f64, work: impl Fn() + 'static) {
        let timer = unsafe { SetTimer(None, 0, (seconds * 1000.0) as u32, None) };
        WAITING.with_borrow_mut(|all| all.insert(timer, Box::new(work)));
    }
}

impl Window {
    /// One picture of a fade, unless another has begun meanwhile.
    fn step(self: &Rc<Self>, fade: usize, from: f64, to: f64, start: Instant, seconds: f64) {
        if self.fade.get() != fade {
            return;
        }
        let part = if seconds > 0.0 { (start.elapsed().as_secs_f64() / seconds).min(1.0) } else { 1.0 };
        self.alpha.set(from + (to - from) * part);
        self.draw_shadow();
        if part < 1.0 {
            let window = self.clone();
            self.after(FRAME, move || window.step(fade, from, to, start, seconds));
        }
    }

    fn draw_shadow(&self) {
        let Some((card, dark)) = self.at.get() else { return };
        let scale = self.scale();
        let reach = (REACH * scale).round();
        let size = SIZE { cx: (card.w + reach * 2.0).round() as i32, cy: (card.h + reach * 2.0).round() as i32 };
        let at = POINT { x: (card.x - reach).round() as i32, y: (card.y - reach).round() as i32 };
        let header = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: size.cx,
            // From the top.
            biHeight: -size.cy,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        };
        let info = BITMAPINFO { bmiHeader: header, ..Default::default() };
        unsafe {
            let mut pixels: *mut c_void = std::ptr::null_mut();
            let Ok(picture) = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut pixels, None, 0) else { return };
            let pixels = std::slice::from_raw_parts_mut(pixels.cast::<u32>(), (size.cx * size.cy) as usize);
            let shade = shade(card, dark, scale);
            for (row, line) in pixels.chunks_exact_mut(size.cx as usize).enumerate() {
                for (column, pixel) in line.iter_mut().enumerate() {
                    // Black, so only its strength is left to say.
                    *pixel = u32::from(shade(column as f64 + 0.5 - reach, row as f64 + 0.5 - reach)) << 24;
                }
            }
            let canvas = CreateCompatibleDC(None);
            let before = SelectObject(canvas, picture.into());
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                SourceConstantAlpha: (self.alpha.get() * 255.0).round() as u8,
                AlphaFormat: AC_SRC_ALPHA as u8,
                ..Default::default()
            };
            let (from, none) = (POINT::default(), COLORREF(0));
            let _ = UpdateLayeredWindow(
                self.shadow,
                None,
                Some(&at),
                Some(&size),
                Some(canvas),
                Some(&from),
                none,
                Some(&blend),
                ULW_ALPHA,
            );
            SelectObject(canvas, before);
            let _ = DeleteDC(canvas);
            let _ = DeleteObject(picture.into());
        }
    }
}

/// How dark the shadow is at a place on the card, from 0 to 255: a blurred rectangle with round corners.
fn shade(card: Rect, dark: bool, scale: f64) -> impl Fn(f64, f64) -> u8 {
    let look = if dark { SHADOW_IN_THE_DARK } else { SHADOW_IN_THE_LIGHT };
    let (radius, down, softness) = (RADIUS * scale, look.down * scale, look.blur * scale / 2.0);
    let (half_w, half_h) = (card.w / 2.0, card.h / 2.0);
    move |x, y| {
        let side = (x - half_w).abs() - half_w + radius;
        let above = (y - down - half_h).abs() - half_h + radius;
        let outside = side.max(0.0).hypot(above.max(0.0)) + side.max(above).min(0.0) - radius;
        // Very close to the integral of the bell curve.
        let part = 1.0 / (1.0 + (1.702 * outside / softness).exp());
        (part * look.strength * 255.0).round() as u8
    }
}

/// From the front to the back.
fn all_windows<T>(read: impl Fn(HWND) -> Option<T>) -> Vec<T> {
    unsafe extern "system" fn add(window: HWND, all: LPARAM) -> BOOL {
        unsafe { &mut *(all.0 as *mut Vec<HWND>) }.push(window);
        true.into()
    }
    let mut all: Vec<HWND> = vec![];
    let _ = unsafe { EnumWindows(Some(add), LPARAM(&raw mut all as isize)) };
    all.into_iter().filter_map(read).collect()
}

/// One that has a place in the taskbar, also when it is minimised.
fn is_normal(window: HWND) -> bool {
    unsafe {
        let style = WINDOW_EX_STYLE(GetWindowLongW(window, GWL_EXSTYLE) as u32);
        IsWindowVisible(window).as_bool()
            && GetWindow(window, GW_OWNER).is_err()
            && !style.contains(WS_EX_TOOLWINDOW)
            && !style.contains(WS_EX_NOACTIVATE)
    }
}

/// Where a window can be seen: without the invisible border around it that is there to resize it. `None` when it is
/// closed, minimised, or on another desktop.
fn frame(window: HWND) -> Option<Rect> {
    let (mut at, mut cloaked) = (RECT::default(), 0u32);
    unsafe {
        let read = (&raw mut cloaked).cast();
        let _ = DwmGetWindowAttribute(window, DWMWA_CLOAKED, read, size_of::<u32>() as u32);
        if !IsWindowVisible(window).as_bool() || IsIconic(window).as_bool() || cloaked != 0 {
            return None;
        }
        let read = (&raw mut at).cast();
        DwmGetWindowAttribute(window, DWMWA_EXTENDED_FRAME_BOUNDS, read, size_of::<RECT>() as u32).ok()?;
    }
    Some(rect(at))
}

fn owner(window: HWND) -> u32 {
    let mut process = 0;
    unsafe { GetWindowThreadProcessId(window, Some(&mut process)) };
    process
}

/// Which process started which.
fn parents() -> Result<HashMap<u32, u32>> {
    let mut all = HashMap::new();
    unsafe {
        let list = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)?;
        let mut one = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut next = Process32FirstW(list, &mut one);
        while next.is_ok() {
            all.insert(one.th32ProcessID, one.th32ParentProcessID);
            next = Process32NextW(list, &mut one);
        }
        CloseHandle(list)?;
    }
    Ok(all)
}

fn rect(at: RECT) -> Rect {
    Rect { x: at.left.into(), y: at.top.into(), w: (at.right - at.left).into(), h: (at.bottom - at.top).into() }
}
