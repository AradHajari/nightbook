//! Where the floating window stands: its look and its corner, the same on macOS and Windows.

use serde::{Deserialize, Serialize};

/// The page draws the card. These say how large it is, and how the system's shadow around it looks.
pub const WIDTH: f64 = 360.0;
pub const RADIUS: f64 = 16.0;
pub const SHADOW_IN_THE_DARK: Shadow = Shadow { down: 8.0, blur: 28.0, strength: 0.2 };
pub const SHADOW_IN_THE_LIGHT: Shadow = Shadow { down: 8.0, blur: 24.0, strength: 0.12 };
/// No shadow reaches further than this.
pub const REACH: f64 = 36.0;
/// In the window of an app: from its sides, and from its top, below its title bar.
const INSIDE: f64 = 14.0;
const TITLE: f64 = 60.0;
/// From its bottom, above the box in which the person types to the agent.
const PROMPT: f64 = 146.0;
/// A card in a narrow window is narrower, but not more than this.
const LEAST_WIDTH: f64 = 280.0;
/// From the edges of the part of the screen that is free of the Dock, the menu bar and the taskbar.
const EDGE: f64 = 20.0;
/// Between this window and the preview of Vixi, which keeps its place.
const APART: f64 = 12.0;

pub struct Shadow {
    pub down: f64,
    pub blur: f64,
    pub strength: f64,
}

/// `y` counts downward.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// A normal window that can be seen, and the process of its app.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AppWindow {
    pub id: isize,
    pub app: u32,
    pub at: Rect,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Corner {
    left: bool,
    top: bool,
}

/// Where the person dragged it: the corner of an app's window, and the corner of the screen for when there is no such
/// window. The middle of the card tells which screen.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Spot {
    app: Corner,
    screen: Corner,
    middle: (f64, f64),
}

impl Default for Spot {
    fn default() -> Spot {
        let corner = Corner { left: false, top: false };
        Spot { app: corner, screen: corner, middle: (0.0, 0.0) }
    }
}

impl Rect {
    pub fn middle(&self) -> (f64, f64) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }

    pub fn holds(&self, (x, y): (f64, f64)) -> bool {
        (self.x..self.x + self.w).contains(&x) && (self.y..self.y + self.h).contains(&y)
    }

    /// The middle of the other is above, below or in it.
    pub fn spans(&self, other: &Rect) -> bool {
        (self.x..self.x + self.w).contains(&other.middle().0)
    }

    pub fn contains(&self, other: &Rect) -> bool {
        let inside = |from: f64, long: f64, at: f64, size: f64| at >= from && at + size <= from + long;
        inside(self.x, self.w, other.x, other.w) && inside(self.y, self.h, other.y, other.h)
    }

    fn meets(&self, other: &Rect, apart: f64) -> bool {
        self.x < other.x + other.w + apart
            && other.x < self.x + self.w + apart
            && self.y < other.y + other.h + apart
            && other.y < self.y + self.h + apart
    }
}

impl Corner {
    /// The one of `room` that is nearest.
    fn nearest(room: &Rect, (x, y): (f64, f64)) -> Corner {
        Corner { left: x < room.middle().0, top: y < room.middle().1 }
    }

    /// A card of this size there, so far from the sides, the top and the bottom.
    fn of(self, room: &Rect, (w, h): (f64, f64), side: f64, top: f64, bottom: f64) -> Rect {
        let x = if self.left { room.x + side } else { room.x + room.w - side - w };
        let y = if self.top { room.y + top } else { room.y + room.h - bottom - h };
        Rect { x, y, w, h }
    }
}

impl Spot {
    /// The card was dropped here.
    pub fn drop(&mut self, card: Rect, app: Option<Rect>, screens: &[Rect]) {
        let (x, y) = card.middle();
        if let Some(app) = app {
            self.app = Corner::nearest(&app, (x, y));
            return;
        }
        let far = |screen: &Rect| (x - screen.middle().0).powi(2) + (y - screen.middle().1).powi(2);
        let nearest = || screens.iter().min_by(|a, b| far(a).total_cmp(&far(b)));
        if let Some(screen) = screens.iter().find(|screen| screen.holds((x, y))).or_else(nearest) {
            self.screen = Corner::nearest(screen, (x, y));
            self.middle = self.screen.of(screen, (card.w, card.h), EDGE, EDGE, EDGE).middle();
        }
    }

    /// The place for a card of this height in the window of an app. `scale` is the number of units in one point.
    pub fn in_app(&self, app: &Rect, h: f64, preview: Option<Rect>, scale: f64) -> Rect {
        let w = (app.w - 2.0 * INSIDE * scale).clamp(LEAST_WIDTH * scale, WIDTH * scale);
        let card = self.app.of(app, (w, h), INSIDE * scale, TITLE * scale, PROMPT * scale);
        beside(card, self.app, app, preview, scale)
    }

    /// The place on the screen. `screens` are the free parts of each, the main one first.
    pub fn on_screen(&self, h: f64, screens: &[Rect], preview: Option<Rect>, scale: f64) -> Option<Rect> {
        let screen = screens.iter().find(|screen| screen.holds(self.middle)).or(screens.first())?;
        let edge = EDGE * scale;
        let card = self.screen.of(screen, (WIDTH * scale, h), edge, edge, edge);
        Some(beside(card, self.screen, screen, preview, scale))
    }

    /// The window to stand in: of `app`, or else the one in front, as far as the card fits into it, is all on a screen
    /// and has nothing in front of it. `windows` are from the front to the back.
    pub fn window(
        &self,
        windows: &[AppWindow],
        app: Option<u32>,
        h: f64,
        screens: &[Rect],
        scale: f64,
    ) -> Option<AppWindow> {
        let ours = |place: usize| app.map_or(place == 0, |app| windows[place].app == app);
        let found = (0..windows.len()).filter(|place| ours(*place)).find(|place| {
            let at = windows[*place].at;
            let card = self.in_app(&at, h, None, scale);
            at.contains(&card)
                && screens.iter().any(|screen| screen.contains(&card))
                && !windows[..*place].iter().any(|other| other.at.meets(&card, 0.0))
        });
        found.map(|place| windows[place])
    }
}

/// The preview that is there already keeps its place.
fn beside(mut card: Rect, corner: Corner, room: &Rect, preview: Option<Rect>, scale: f64) -> Rect {
    if let Some(preview) = preview.filter(|preview| card.meets(preview, APART * scale)) {
        card.y = if corner.top { preview.y + preview.h + APART * scale } else { preview.y - APART * scale - card.h };
        card.y = card.y.clamp(room.y, (room.y + room.h - card.h).max(room.y));
    }
    card
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAIN: Rect = Rect { x: 0.0, y: 33.0, w: 1500.0, h: 900.0 };
    const SIDE: Rect = Rect { x: -1000.0, y: 0.0, w: 1000.0, h: 800.0 };
    const APP: Rect = Rect { x: 100.0, y: 100.0, w: 1000.0, h: 700.0 };

    fn at(x: f64, y: f64) -> Rect {
        Rect { x, y, w: 360.0, h: 240.0 }
    }

    fn on_screen(spot: Spot, h: f64, screens: &[Rect], preview: Option<Rect>) -> (f64, f64) {
        let card = spot.on_screen(h, screens, preview, 1.0).unwrap();
        (card.x, card.y)
    }

    #[test]
    fn in_an_app_it_stands_above_the_prompt_until_it_is_dragged() {
        let mut spot = Spot::default();
        assert_eq!(spot.in_app(&APP, 240.0, None, 1.0), at(726.0, 414.0));
        spot.drop(at(150.0, 120.0), Some(APP), &[MAIN]);
        assert_eq!(spot.in_app(&APP, 240.0, None, 1.0), at(114.0, 160.0));
        // The corner of the screen is another matter.
        assert_eq!(on_screen(spot, 240.0, &[MAIN], None), (1120.0, 673.0));
    }

    #[test]
    fn in_a_narrow_app_it_is_narrower() {
        let narrow = Rect { w: 340.0, ..APP };
        let card = Spot::default().in_app(&narrow, 240.0, None, 1.0);
        assert_eq!((card.x, card.w), (114.0, 312.0));
    }

    #[test]
    fn it_stands_in_the_app_of_the_agent_or_in_the_one_in_front() {
        let window = |id: isize, app: u32, at: Rect| AppWindow { id, app, at };
        let small = Rect { w: 300.0, h: 200.0, ..APP };
        let left = Rect { x: 0.0, y: 40.0, w: 600.0, h: 800.0 };
        let all = [window(1, 7, small), window(2, 8, left), window(3, 7, APP)];
        let choose = |windows: &[AppWindow], app: Option<u32>| {
            Spot::default().window(windows, app, 240.0, &[MAIN], 1.0).map(|window| window.id)
        };
        assert_eq!(choose(&all, Some(7)), Some(3), "the first of the app is too small");
        assert_eq!(choose(&all, Some(9)), None, "that app is hidden or minimised");
        assert_eq!(choose(&all[1..], None), Some(2));
        assert_eq!(choose(&all, None), None, "nobody looks for one behind the first");
        let over = window(4, 8, Rect { x: 1000.0, ..left });
        assert_eq!(choose(&[over, all[2]], Some(7)), None, "something is in front of it");
        let outside = window(5, 7, Rect { x: 900.0, ..APP });
        assert_eq!(choose(&[outside], Some(7)), None, "it ends outside of the screen");
    }

    #[test]
    fn on_the_screen_it_stands_at_the_bottom_right_until_it_is_dragged() {
        assert_eq!(on_screen(Spot::default(), 240.0, &[MAIN, SIDE], None), (1120.0, 673.0));
        assert_eq!(Spot::default().on_screen(240.0, &[], None, 1.0), None);
    }

    #[test]
    fn it_goes_to_the_nearest_corner_and_stays_on_that_screen() {
        let mut spot = Spot::default();
        spot.drop(at(-900.0, 100.0), None, &[MAIN, SIDE]);
        // Also when the next card is lower.
        assert_eq!(on_screen(spot, 200.0, &[MAIN, SIDE], None), (-980.0, 20.0));
        // That screen is gone: the same corner of the main one.
        assert_eq!(on_screen(spot, 200.0, &[MAIN], None), (20.0, 53.0));
        spot.drop(at(1600.0, 2000.0), None, &[MAIN, SIDE]);
        assert_eq!(on_screen(spot, 240.0, &[MAIN, SIDE], None), (1120.0, 673.0));
    }

    #[test]
    fn it_makes_room_for_the_preview_only_where_that_stands() {
        let preview = Rect { h: 213.0, ..at(1120.0, 700.0) };
        assert_eq!(on_screen(Spot::default(), 240.0, &[MAIN], Some(preview)), (1120.0, 448.0));
        let elsewhere = Rect { x: 20.0, ..preview };
        assert_eq!(on_screen(Spot::default(), 240.0, &[MAIN], Some(elsewhere)), (1120.0, 673.0));
        let below = Rect { h: 200.0, ..at(700.0, 500.0) };
        assert_eq!(Spot::default().in_app(&APP, 240.0, Some(below), 1.0).y, 248.0);
    }
}
