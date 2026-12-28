use super::{
    place::{AppWindow, Rect, Spot, WIDTH},
    system,
};
use crate::home::Home;
use anyhow::{Context, Result};
use serde::Deserialize;
use std::{
    cell::{Cell, OnceCell, RefCell},
    io::BufRead,
    rc::Rc,
    time::{Duration, Instant},
};
use wry::{BackgroundThrottlingPolicy, NewWindowResponse, WebContext, WebView, WebViewBuilder, http::Request};

/// Where it was dragged to.
const SPOT: &str = "float.json";
/// How often it follows the window of the app and the pointer while there is a card, in seconds.
const TICK: f64 = 1.0 / 60.0;
/// To its corner from where it was dropped, in seconds.
const GLIDE: f64 = 0.18;
/// A window that kept still for so long after the system resized it has arrived.
const SETTLED: Duration = Duration::from_millis(80);
/// How often it looks whether the person is away, and whether a preview or a screen came or went.
const LOOK: Duration = Duration::from_millis(500);

/// What the system has to do for us. Measures are in its own units.
pub trait Panel {
    /// How many units are one point of the page.
    fn scale(&self) -> f64;
    /// The part of each screen that is free of the Dock, the menu bar and the taskbar, the main one first.
    fn screens(&self) -> Vec<Rect>;
    fn pointer(&self) -> (f64, f64);
    /// The app that a process runs in: the first of those it was started by that has windows of its own.
    fn app_of(&self, process: u32) -> Option<u32>;
    /// The normal windows that can be seen, from the front to the back.
    fn windows(&self) -> Vec<AppWindow>;
    /// Where one of them is now. `None` when it was closed, hidden or minimised.
    fn window(&self, id: isize) -> Option<Rect>;
    /// The window of Vixi that shows what an agent does in a browser or on the screen. It keeps its place, and ours
    /// stands beside it.
    fn preview(&self) -> Option<Rect>;
    /// Something fills the screen, or it is locked.
    fn is_away(&self) -> bool;
    /// A button of the mouse is held down.
    fn is_pressed(&self) -> bool;
    /// A key was pressed a moment ago.
    fn is_typing(&self) -> bool;
    /// `dark` decides how the shadow looks.
    fn place(&self, to: Rect, dark: bool);
    /// Never takes the focus. The page fades itself, and the system only its shadow.
    fn show(&self);
    fn fade_shadow(self: &Rc<Self>, to: f64, seconds: f64);
    fn hide(&self);
    /// Whether screenshots show it, and those who are shown the screen see it.
    fn show_in_pictures(&self, shows: bool);
    fn after(&self, seconds: f64, work: impl Fn() + 'static);
}

/// What the page asks for. `fade` is in seconds.
#[derive(Deserialize)]
#[serde(tag = "do", rename_all = "lowercase")]
enum Wish {
    Show {
        /// Of the agent that this is about.
        process: Option<u32>,
        height: f64,
        dark: bool,
        fade: f64,
    },
    Hide {
        fade: f64,
    },
    Grab,
    Drag,
    Drop,
    Pictures {
        show: bool,
    },
    /// Opens the big window in the browser.
    Open {
        url: String,
    },
    /// Nothing was shown for a while.
    End,
}

#[derive(Clone, Copy)]
struct Card {
    process: Option<u32>,
    height: f64,
    dark: bool,
    fade: f64,
}

struct Float {
    home: Home,
    panel: Rc<system::Window>,
    page: OnceCell<WebView>,
    /// What the page wants to show. The window comes when that disturbs nobody.
    card: Cell<Option<Card>>,
    is_shown: Cell<bool>,
    is_ticking: Cell<bool>,
    looked: Cell<Option<Instant>>,
    screens: RefCell<Vec<Rect>>,
    preview: Cell<Option<Rect>>,
    /// The window of the app it stands in, or `None` for the corner of the screen.
    app: Cell<Option<AppWindow>>,
    at: Cell<Option<Rect>>,
    is_dark: Cell<bool>,
    spot: Cell<Spot>,
    /// Where the window and the pointer were when the drag began.
    grabbed: Cell<Option<(Rect, (f64, f64))>>,
    /// Where it left for its corner, and when.
    left: Cell<Option<(Rect, Instant)>>,
    /// When the system was last seen resizing the window of the app, as on its way into the Dock.
    resized: Cell<Option<Instant>>,
    /// Where on the card the page was told the pointer is.
    pointer: Cell<Option<(i32, i32)>>,
}

/// Reads the address of the page from the background process, and ends with it.
pub fn run(home: Home) -> Result<()> {
    let mut url = String::new();
    std::io::stdin().lock().read_line(&mut url).context("Only the background process starts the floating window")?;
    let url = url.trim().to_string();
    let page = url.split('#').next().unwrap_or_default().to_string();
    let program = page.strip_suffix("float.html").context("This is not the page of the floating window")?.to_string();
    std::thread::spawn(|| {
        let _ = std::io::copy(&mut std::io::stdin(), &mut std::io::sink());
        std::process::exit(0);
    });

    let mut context = WebContext::new(Some(home.path("webview")));
    system::run(|panel| {
        let float = Rc::new(Float {
            spot: Cell::new(home.read(SPOT).unwrap_or_default()),
            home,
            panel: panel.clone(),
            page: OnceCell::new(),
            card: Cell::default(),
            is_shown: Cell::default(),
            is_ticking: Cell::default(),
            looked: Cell::default(),
            screens: RefCell::default(),
            preview: Cell::default(),
            app: Cell::default(),
            at: Cell::default(),
            is_dark: Cell::default(),
            grabbed: Cell::default(),
            left: Cell::default(),
            resized: Cell::default(),
            pointer: Cell::default(),
        });
        // The page needs its width before it is seen.
        let scale = panel.scale();
        panel.place(Rect { x: 0.0, y: 0.0, w: WIDTH * scale, h: WIDTH * scale }, false);
        let granting = float.clone();
        let view = WebViewBuilder::new_with_web_context(&mut context)
            .with_url(&url)
            .with_transparent(true)
            .with_focused(false)
            .with_visible(false)
            .with_accept_first_mouse(true)
            // Nothing stays on the disk.
            .with_incognito(true)
            // It listens while nobody sees it.
            .with_background_throttling(BackgroundThrottlingPolicy::Disabled)
            .with_navigation_handler(move |to| to.split('#').next() == Some(&page))
            .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
            .with_download_started_handler(|_, _| false)
            .with_ipc_handler(move |wish: Request<String>| match serde_json::from_str(wish.body()) {
                Ok(wish) => granting.grant(wish, &program),
                Err(error) => eprintln!("The floating window asked for something unknown: {error}"),
            })
            .build(&*panel)?;
        let _ = float.page.set(view);
        Ok(())
    })
}

impl Float {
    fn grant(self: &Rc<Self>, wish: Wish, program: &str) {
        match wish {
            Wish::Show { process, height, dark, fade } => {
                let before = self.card.replace(Some(Card { process, height, dark, fade }));
                if before.is_some_and(|before| before.process != process) {
                    self.app.set(self.choose_app(process, height));
                }
                self.looked.set(None);
                if !self.is_ticking.replace(true) {
                    self.tick();
                }
            }
            Wish::Hide { fade } => {
                self.card.set(None);
                self.hide(fade);
            }
            Wish::Pictures { show } => self.panel.show_in_pictures(show),
            Wish::Grab => self.grabbed.set(self.at.get().map(|at| (at, self.panel.pointer()))),
            Wish::Drag => {
                if let Some((from, start)) = self.grabbed.get() {
                    let now = self.panel.pointer();
                    let to = Rect { x: from.x + now.0 - start.0, y: from.y + now.1 - start.1, ..from };
                    self.move_to(to, self.is_dark.get());
                }
            }
            Wish::Drop => {
                if let Some(at) = self.grabbed.take().and(self.at.get()) {
                    let mut spot = self.spot.get();
                    spot.drop(at, self.app.get().map(|app| app.at), &self.screens.borrow());
                    self.spot.set(spot);
                    self.left.set(Some((at, Instant::now())));
                    if let Err(error) = self.home.write(SPOT, &spot) {
                        eprintln!("Remembering where the floating window stands: {error:#}");
                    }
                }
            }
            Wish::Open { url } => {
                if url.starts_with(program) {
                    let _ = crate::browser::open(&url);
                }
            }
            Wish::End => std::process::exit(0),
        }
    }

    /// Runs while there is a card.
    fn tick(self: &Rc<Self>) {
        let Some(card) = self.card.get() else { return self.is_ticking.set(false) };
        if self.looked.get().is_none_or(|last| last.elapsed() > LOOK) {
            self.looked.set(Some(Instant::now()));
            self.look(card);
        }
        if self.is_shown.get() {
            self.follow(card);
        }
        self.tell_pointer();
        let float = self.clone();
        self.panel.after(TICK, move || float.tick());
    }

    /// Comes or leaves as the person has time for it.
    fn look(self: &Rc<Self>, card: Card) {
        if self.panel.is_away() {
            return self.hide(0.0);
        }
        if !self.is_shown.get() && self.panel.is_typing() {
            return;
        }
        self.screens.replace(self.panel.screens());
        self.preview.set(self.panel.preview());
        if self.is_shown.replace(true) {
            return;
        }
        self.app.set(self.choose_app(card.process, card.height));
        // The screen it goes to can have another scale than the one it comes from.
        for _ in 0..2 {
            self.stand(card);
        }
        self.set_page_visible(true);
        self.panel.show();
        self.panel.fade_shadow(1.0, card.fade);
    }

    fn choose_app(&self, process: Option<u32>, height: f64) -> Option<AppWindow> {
        let app = process.and_then(|process| self.panel.app_of(process));
        let scale = self.panel.scale();
        self.spot.get().window(&self.panel.windows(), app, height * scale, &self.screens.borrow(), scale)
    }

    /// Stays in its corner while the window of the app moves, and goes with it.
    fn follow(self: &Rc<Self>, card: Card) {
        if let Some(app) = self.app.get() {
            let Some(at) = self.panel.window(app.id) else {
                self.card.set(None);
                self.app.set(None);
                self.tell("gone", "");
                return self.hide(card.fade);
            };
            self.app.set(Some(AppWindow { at, ..app }));
            let has_new_size = (at.w, at.h) != (app.at.w, app.at.h);
            if has_new_size && !self.panel.is_pressed() || self.resized.get().is_some() && at != app.at {
                self.resized.set(Some(Instant::now()));
            }
            if let Some(last) = self.resized.get() {
                if last.elapsed() < SETTLED {
                    return;
                }
                self.resized.set(None);
                self.left.set(self.at.get().map(|from| (from, Instant::now())));
            }
        }
        if self.grabbed.get().is_none() {
            self.stand(card);
        }
    }

    fn stand(&self, card: Card) {
        let (scale, spot, preview) = (self.panel.scale(), self.spot.get(), self.preview.get());
        let height = card.height * scale;
        let to = match self.app.get() {
            Some(app) => Some(spot.in_app(&app.at, height, preview, scale)),
            None => spot.on_screen(height, &self.screens.borrow(), preview, scale),
        };
        let Some(to) = to else { return };
        // Without motion there is no fade either.
        let glide = self.left.get().filter(|_| card.fade > 0.0);
        let to = glide.map_or(to, |(from, since)| {
            let rest = (1.0 - since.elapsed().as_secs_f64() / GLIDE).max(0.0).powi(3);
            if rest == 0.0 {
                self.left.set(None);
            }
            Rect { x: to.x + (from.x - to.x) * rest, y: to.y + (from.y - to.y) * rest, ..to }
        });
        self.move_to(to, card.dark);
    }

    fn hide(self: &Rc<Self>, fade: f64) {
        if !self.is_shown.replace(false) {
            return;
        }
        self.resized.set(None);
        self.panel.fade_shadow(0.0, fade);
        let float = self.clone();
        self.panel.after(fade, move || {
            if !float.is_shown.get() {
                float.panel.hide();
                float.set_page_visible(false);
            }
        });
    }

    /// The page counts time only while it is visible, and not every system tells it.
    fn set_page_visible(&self, is_visible: bool) {
        if let Some(page) = self.page.get() {
            let _ = page.set_visible(is_visible);
        }
    }

    fn move_to(&self, to: Rect, dark: bool) {
        if self.at.replace(Some(to)) != Some(to) || self.is_dark.replace(dark) != dark {
            self.panel.place(to, dark);
        }
    }

    /// A web page in a window without the focus does not hear of the pointer until a button is pressed.
    fn tell_pointer(&self) {
        let at = self.at.get().filter(|_| self.is_shown.get());
        let (x, y) = self.panel.pointer();
        let on_card = at.filter(|at| at.holds((x, y))).map(|at| {
            let scale = self.panel.scale();
            (((x - at.x) / scale) as i32, ((y - at.y) / scale) as i32)
        });
        if self.pointer.replace(on_card) == on_card {
            return;
        }
        let place = on_card.map(|(x, y)| format!("{x}, {y}")).unwrap_or_default();
        self.tell("pointer", &place);
    }

    fn tell(&self, what: &str, with: &str) {
        if let Some(page) = self.page.get() {
            let _ = page.evaluate_script(&format!("window.{what}?.({with})"));
        }
    }
}
