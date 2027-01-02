use super::{
    place::{AppWindow, Rect, Screen, Spot, WIDTH, may_stand},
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
/// A window that the system moved and that kept still for so long has arrived.
const SETTLED: Duration = Duration::from_millis(80);
/// How often it looks whether the person is away, and whether a preview or a screen came or went.
const LOOK: Duration = Duration::from_millis(500);

/// What the system has to do for us. Measures are in its own units.
pub trait Panel {
    /// How many units are one point of the page.
    fn scale(&self) -> f64;
    /// The main one first. On one that is filled, only windows of this app count.
    fn screens(&self, app: Option<u32>) -> Vec<Screen>;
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
    /// The screen is locked, dark or shown to others, or the system says that this is no time for messages.
    fn is_away(&self) -> bool;
    /// A button of the mouse is held down.
    fn is_pressed(&self) -> bool;
    /// A key was pressed a moment ago, and if an app is named, in that one. Which key it was nobody asks.
    fn is_typing(&self, app: Option<u32>) -> bool;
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

struct Float<P> {
    home: Home,
    panel: Rc<P>,
    page: OnceCell<WebView>,
    /// What the page wants to show. The window comes when that disturbs nobody.
    card: Cell<Option<Card>>,
    is_shown: Cell<bool>,
    is_ticking: Cell<bool>,
    was_away: Cell<bool>,
    /// The person was typing where it stands or wants to come.
    was_typing: Cell<bool>,
    looked: Cell<Option<Instant>>,
    screens: RefCell<Vec<Screen>>,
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
    /// When the system was last seen moving the window of the app, as into the Dock or to another desktop.
    moved: Cell<Option<Instant>>,
    /// Where the pointer lay when the card came. There it points at nothing until it moves.
    resting: Cell<Option<(f64, f64)>>,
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
        let float = Rc::new(Float::new(home, panel.clone()));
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

impl<P: Panel + 'static> Float<P> {
    fn new(home: Home, panel: Rc<P>) -> Float<P> {
        Float {
            spot: Cell::new(home.read(SPOT).unwrap_or_default()),
            home,
            panel,
            page: OnceCell::new(),
            card: Cell::default(),
            is_shown: Cell::default(),
            is_ticking: Cell::default(),
            was_away: Cell::default(),
            was_typing: Cell::default(),
            looked: Cell::default(),
            screens: RefCell::default(),
            preview: Cell::default(),
            app: Cell::default(),
            at: Cell::default(),
            is_dark: Cell::default(),
            grabbed: Cell::default(),
            left: Cell::default(),
            moved: Cell::default(),
            resting: Cell::default(),
            pointer: Cell::default(),
        }
    }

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
        let is_typing = self.is_typing();
        if self.was_typing.replace(is_typing) != is_typing {
            self.looked.set(None);
        }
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

    /// It comes when no key was pressed for a moment. Then only typing in the app it stands in is in its way: the box
    /// for the words grows, and it would cover them.
    fn is_typing(&self) -> bool {
        if !self.is_shown.get() {
            return self.panel.is_typing(None);
        }
        self.grabbed.get().is_none() && self.app.get().is_some_and(|app| self.panel.is_typing(Some(app.app)))
    }

    /// Comes or leaves as the person has time for it.
    fn look(self: &Rc<Self>, card: Card) {
        let app = card.process.and_then(|process| self.panel.app_of(process));
        self.screens.replace(self.panel.screens(app));
        self.preview.set(self.panel.preview());
        if !self.is_shown.get() {
            self.app.set(self.choose_app(card.process, card.height));
        }
        // Also when it is there already and its own screen was filled meanwhile.
        if self.panel.is_away() || !self.has_place(card) {
            self.was_away.set(true);
            return self.hide(0.0);
        }
        // Until the next look the windows can still be on their way back.
        let is_back = self.was_away.replace(false);
        if self.is_typing() {
            // The page fades, and its time stands still.
            self.tell("aside", "true");
            return self.hide(card.fade);
        }
        if !self.is_shown.get() && is_back {
            return;
        }
        if self.is_shown.replace(true) {
            return;
        }
        // The screen it goes to can have another scale than the one it comes from.
        for _ in 0..2 {
            self.stand(card);
        }
        self.resting.set(Some(self.panel.pointer()));
        self.set_page_visible(true);
        self.tell("aside", "false");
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
                // With its desktop it slid out at the side, and on the next one nothing of the card may be seen.
                let slid_out = !self.screens.borrow().iter().any(|screen| screen.at.spans(&app.at));
                return self.hide(if slid_out { 0.0 } else { card.fade });
            };
            self.app.set(Some(AppWindow { at, ..app }));
            // Only a person who holds it is followed.
            if at != app.at && !self.panel.is_pressed() {
                self.moved.set(Some(Instant::now()));
            }
            if let Some(last) = self.moved.get() {
                if last.elapsed() < SETTLED {
                    return;
                }
                self.moved.set(None);
                self.left.set(self.at.get().map(|from| (from, Instant::now())));
            }
        }
        if self.grabbed.get().is_none() {
            self.stand(card);
        }
    }

    /// Where it belongs: in its app, or in the corner of a screen.
    fn corner(&self, card: Card) -> Option<Rect> {
        let (scale, spot, preview) = (self.panel.scale(), self.spot.get(), self.preview.get());
        let height = card.height * scale;
        match self.app.get() {
            Some(app) => Some(spot.in_app(&app.at, height, preview, scale)),
            None => spot.on_screen(height, &self.screens.borrow(), preview, scale),
        }
    }

    fn has_place(&self, card: Card) -> bool {
        self.corner(card).is_some_and(|at| may_stand(&at, self.app.get(), &self.screens.borrow()))
    }

    fn stand(&self, card: Card) {
        let Some(to) = self.corner(card) else { return };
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
        self.moved.set(None);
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
        let (x, y) = self.panel.pointer();
        if self.resting.get() != Some((x, y)) {
            self.resting.set(None);
        }
        let at = self.at.get().filter(|_| self.is_shown.get() && self.resting.get().is_none());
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

#[cfg(test)]
mod tests {
    use super::*;

    const EDITOR: AppWindow = AppWindow { id: 1, app: 7, at: Rect { x: 100.0, y: 100.0, w: 1000.0, h: 700.0 } };
    const FIRST: Rect = Rect { x: 0.0, y: 0.0, w: 1500.0, h: 900.0 };
    /// It has no app among those it was started by.
    const BEHIND_TMUX: u32 = 9;
    const FADE: f64 = 0.16;

    type Work = Box<dyn Fn()>;

    /// A computer with one app, on which nothing happens by itself.
    #[derive(Default)]
    struct Desk {
        /// In which app somebody is typing.
        typing: Cell<Option<u32>>,
        /// Which app fills the first screen.
        filled_by: Cell<Option<u32>>,
        /// There is a second one, on the right.
        has_second: Cell<bool>,
        at: Cell<Option<Rect>>,
        is_seen: Cell<bool>,
        waiting: RefCell<Vec<Work>>,
    }

    impl Panel for Desk {
        fn scale(&self) -> f64 {
            1.0
        }
        fn screens(&self, app: Option<u32>) -> Vec<Screen> {
            let only = |by| if app == Some(by) { vec![EDITOR.id] } else { vec![] };
            let first = Screen { at: FIRST, only: self.filled_by.get().map(only) };
            let second = Screen { at: Rect { x: 1500.0, ..FIRST }, only: None };
            [first].into_iter().chain(self.has_second.get().then_some(second)).collect()
        }
        fn pointer(&self) -> (f64, f64) {
            (0.0, 0.0)
        }
        fn app_of(&self, process: u32) -> Option<u32> {
            (process != BEHIND_TMUX).then_some(process)
        }
        fn windows(&self) -> Vec<AppWindow> {
            vec![EDITOR]
        }
        fn window(&self, _: isize) -> Option<Rect> {
            Some(EDITOR.at)
        }
        fn preview(&self) -> Option<Rect> {
            None
        }
        fn is_away(&self) -> bool {
            false
        }
        fn is_pressed(&self) -> bool {
            false
        }
        fn is_typing(&self, app: Option<u32>) -> bool {
            self.typing.get().is_some_and(|typing| app.is_none_or(|app| app == typing))
        }
        fn place(&self, to: Rect, _: bool) {
            self.at.set(Some(to));
        }
        fn show(&self) {
            self.is_seen.set(true);
        }
        fn fade_shadow(self: &Rc<Self>, _: f64, _: f64) {}
        fn hide(&self) {
            self.is_seen.set(false);
        }
        fn show_in_pictures(&self, _: bool) {}
        fn after(&self, _: f64, work: impl Fn() + 'static) {
            self.waiting.borrow_mut().push(Box::new(work));
        }
    }

    impl Desk {
        /// All that waits is due, twice: what fades is gone after that.
        fn goes_on(&self) {
            for _ in 0..2 {
                self.waiting.take().iter().for_each(|work| work());
            }
        }
    }

    /// With a card about something an agent did in the editor.
    fn float(folder: &tempfile::TempDir) -> (Rc<Desk>, Rc<Float<Desk>>) {
        let desk = Rc::new(Desk::default());
        let float = Rc::new(Float::new(Home::at(folder.path().into()).unwrap(), desk.clone()));
        (desk, float)
    }

    fn card() -> Wish {
        Wish::Show { process: Some(EDITOR.app), height: 280.0, dark: true, fade: FADE }
    }

    #[test]
    fn it_steps_aside_while_somebody_types_in_its_app_and_comes_back() {
        let folder = tempfile::tempdir().unwrap();
        let (desk, float) = float(&folder);
        float.grant(card(), "");
        assert!(desk.is_seen.get());
        for _ in 0..2 {
            desk.typing.set(Some(EDITOR.app));
            desk.goes_on();
            assert!(!desk.is_seen.get());
            // What comes meanwhile waits too.
            float.grant(card(), "");
            desk.goes_on();
            assert!(!desk.is_seen.get());
            desk.typing.set(None);
            desk.goes_on();
            assert!(desk.is_seen.get());
        }
    }

    #[test]
    fn typing_in_another_app_is_not_in_its_way_once_it_is_there() {
        let folder = tempfile::tempdir().unwrap();
        let (desk, float) = float(&folder);
        desk.typing.set(Some(8));
        float.grant(card(), "");
        desk.goes_on();
        assert!(!desk.is_seen.get());
        desk.typing.set(None);
        desk.goes_on();
        assert!(desk.is_seen.get());
        desk.typing.set(Some(8));
        desk.goes_on();
        assert!(desk.is_seen.get());
    }

    #[test]
    fn it_comes_in_its_app_in_full_screen_and_not_over_another_one() {
        let folder = tempfile::tempdir().unwrap();
        let (desk, float) = float(&folder);
        desk.filled_by.set(Some(EDITOR.app));
        float.grant(card(), "");
        assert!(desk.is_seen.get());
        desk.filled_by.set(Some(8));
        float.grant(card(), "");
        desk.goes_on();
        assert!(!desk.is_seen.get());
    }

    #[test]
    fn it_leaves_a_screen_that_another_app_fills_also_when_another_one_is_free() {
        let folder = tempfile::tempdir().unwrap();
        let (desk, float) = float(&folder);
        desk.has_second.set(true);
        float.grant(card(), "");
        assert!(EDITOR.at.contains(&desk.at.get().unwrap()));
        desk.filled_by.set(Some(8));
        float.looked.set(None);
        desk.goes_on();
        assert!(!desk.is_seen.get());
        // It comes back where nothing is in its way. The first look only sees that there is such a place.
        for _ in 0..2 {
            float.looked.set(None);
            desk.goes_on();
        }
        assert!(desk.is_seen.get());
        assert!(desk.at.get().unwrap().x > FIRST.w);
    }

    #[test]
    fn behind_tmux_any_app_in_full_screen_is_in_its_way() {
        let folder = tempfile::tempdir().unwrap();
        let (desk, float) = float(&folder);
        let show = || {
            float.grant(Wish::Show { process: Some(BEHIND_TMUX), height: 280.0, dark: true, fade: FADE }, "");
            desk.goes_on();
        };
        desk.filled_by.set(Some(EDITOR.app));
        show();
        assert!(!desk.is_seen.get());
        desk.filled_by.set(None);
        show();
        show();
        assert!(desk.is_seen.get());
    }

    #[test]
    fn it_stays_in_the_hand_that_drags_it() {
        let folder = tempfile::tempdir().unwrap();
        let (desk, float) = float(&folder);
        float.grant(card(), "");
        float.grant(Wish::Grab, "");
        desk.typing.set(Some(EDITOR.app));
        desk.goes_on();
        assert!(desk.is_seen.get());
        float.grant(Wish::Drop, "");
        desk.goes_on();
        assert!(!desk.is_seen.get());
    }
}
