//! The active screen (menu or a game) and how presses, LEDs and drawing route to it.
//!
//! ```mermaid
//! stateDiagram-v2
//!     [*] --> Menu
//!     Menu --> Mastermind: pad 04
//!     Menu --> ColorRush: pad 00
//!     Mastermind --> Menu: pad 04 or 00, once won or lost
//!     ColorRush --> Menu: pad 04 or 00, once the round is over
//! ```
//!
//! Pads are numbered as on the carrier: 00 upper right, 01 lower right,
//! 02 bottom, 03 lower left, 04 upper left.

use embedded_graphics::{pixelcolor::Rgb565, prelude::*};

use crate::{
    leds::{self, LED_COUNT, Rgb},
    mastermind::{self, Action},
    menu,
    rush::{self, Shade},
    touch::{PAD_COUNT, Reading},
};

/// Upper-right pad.
const PAD_UPPER_RIGHT: usize = 0;

/// Bottom pad.
const PAD_BOTTOM: usize = 2;

/// Upper-left pad.
const PAD_UPPER_LEFT: usize = 4;

/// Mastermind's action for each pad, indexed by pad number.
///
/// The upper pads pick colours, the lower ones move the cursor, and the
/// bottom one confirms.
const MASTERMIND_ACTIONS: [Action; PAD_COUNT] = [
    Action::ToggleRightPair,
    Action::CursorRight,
    Action::Confirm,
    Action::CursorLeft,
    Action::ToggleLeftPair,
];

/// Colour-wheel distance between neighbouring LEDs in the idle animation: a fifth of the wheel each.
const HUE_OFFSETS: [u8; LED_COUNT] = [0, 51, 102, 153, 204];

/// Which screen is showing.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Active {
    /// Choosing a game.
    Menu,
    /// Playing Mastermind.
    Mastermind,
    /// Playing Color Rush.
    Rush,
}

/// How much of the screen an update needs redrawn, from least to most.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Redraw {
    /// Nothing changed.
    None,
    /// Only the Color Rush clock moved.
    Clock,
    /// The active screen's content changed.
    Content,
    /// The active screen changed: clear and draw it from scratch.
    Everything,
}

/// The menu, both games, and which of them is showing.
pub struct App {
    /// Which screen is showing.
    active: Active,
    /// Mastermind state; replaced with a fresh game whenever it is started.
    mastermind: mastermind::Game,
    /// Color Rush state, kept across rounds so the best score survives.
    rush: rush::Game,
    /// Color Rush clock reading on screen, in tenths of a second.
    shown_tenths: u32,
}

impl App {
    /// Starts at the menu.
    pub fn new() -> Self {
        Self {
            active: Active::Menu,
            mastermind: mastermind::Game::new(),
            rush: rush::Game::new(),
            shown_tenths: 0,
        }
    }

    /// Applies this poll's new presses at clock reading `now`; `entropy` seeds new games.
    pub fn update(&mut self, presses: [bool; PAD_COUNT], now: u32, entropy: u32) -> Redraw {
        match self.active {
            Active::Menu => self.update_menu(presses, now, entropy),
            Active::Mastermind => self.update_mastermind(presses, entropy),
            Active::Rush => self.update_rush(presses, now, entropy),
        }
    }

    /// Draws what `redraw` asks for at clock reading `now`.
    ///
    /// # Errors
    ///
    /// Returns the display's error if any SPI transfer fails.
    pub fn draw<D: DrawTarget<Color = Rgb565>>(
        &mut self,
        target: &mut D,
        redraw: Redraw,
        now: u32,
    ) -> Result<(), D::Error> {
        if redraw == Redraw::Everything {
            target.clear(Rgb565::BLACK)?;
        }

        match (self.active, redraw) {
            (_, Redraw::None) => Ok(()),
            (Active::Menu, _) => menu::draw(target),
            (Active::Mastermind, _) => mastermind::screen::draw(target, &self.mastermind),
            (Active::Rush, Redraw::Clock) => {
                self.shown_tenths = self.rush.remaining_ms(now) / 100;
                rush::screen::draw_clock(target, &self.rush, now)
            }
            (Active::Rush, _) => {
                self.shown_tenths = self.rush.remaining_ms(now) / 100;
                rush::screen::draw_round(target, &self.rush, now)
            }
        }
    }

    /// The LED colours for this poll: Color Rush's pad colours while a round
    /// runs, otherwise the colour wheel at `hue` with touched pads lit white.
    pub fn led_colors(&self, hue: u8, readings: &[Reading; PAD_COUNT]) -> [Rgb; LED_COUNT] {
        if self.active == Active::Rush && self.rush.phase() == rush::Phase::Playing {
            return self.rush.assignment().map(shade_rgb);
        }

        core::array::from_fn(|led| {
            if readings[led].touched {
                Rgb::WHITE
            } else {
                leds::wheel(hue.wrapping_add(HUE_OFFSETS[led]))
            }
        })
    }

    /// Starts the game whose pad was pressed.
    fn update_menu(&mut self, presses: [bool; PAD_COUNT], now: u32, entropy: u32) -> Redraw {
        if presses[PAD_UPPER_LEFT] {
            self.mastermind = mastermind::Game::new();
            self.mastermind.apply(Action::Confirm, entropy);
            self.active = Active::Mastermind;
            Redraw::Everything
        } else if presses[PAD_UPPER_RIGHT] {
            self.rush.start(now, entropy);
            self.active = Active::Rush;
            Redraw::Everything
        } else {
            Redraw::None
        }
    }

    /// Feeds presses to Mastermind, or returns to the menu once it is over.
    fn update_mastermind(&mut self, presses: [bool; PAD_COUNT], entropy: u32) -> Redraw {
        let over = matches!(
            self.mastermind.phase(),
            mastermind::Phase::Won | mastermind::Phase::Lost
        );

        if over && wants_menu(presses) {
            self.active = Active::Menu;
            return Redraw::Everything;
        }

        let changed = (0..PAD_COUNT)
            .filter(|&pad| presses[pad])
            .fold(false, |changed, pad| {
                self.mastermind.apply(MASTERMIND_ACTIONS[pad], entropy) | changed
            });

        if changed {
            Redraw::Content
        } else {
            Redraw::None
        }
    }

    /// Advances Color Rush's clock and feeds it presses; after a round, starts
    /// the next one or returns to the menu.
    fn update_rush(&mut self, presses: [bool; PAD_COUNT], now: u32, entropy: u32) -> Redraw {
        if self.rush.tick(now) {
            return Redraw::Content;
        }

        match self.rush.phase() {
            rush::Phase::Playing => self.rush_presses(presses, now),
            rush::Phase::Ready | rush::Phase::Over if self.rush.can_restart(now) => {
                self.after_round(presses, now, entropy)
            }
            rush::Phase::Ready | rush::Phase::Over => Redraw::None,
        }
    }

    /// Scores this poll's presses in a running Color Rush round.
    fn rush_presses(&mut self, presses: [bool; PAD_COUNT], now: u32) -> Redraw {
        let scored = (0..PAD_COUNT)
            .filter(|&pad| presses[pad])
            .fold(false, |changed, pad| self.rush.press(pad, now) | changed);

        if scored {
            Redraw::Content
        } else if self.rush.remaining_ms(now) / 100 == self.shown_tenths {
            Redraw::None
        } else {
            Redraw::Clock
        }
    }

    /// Handles presses on the Color Rush result screen: bottom plays again, top goes to the menu.
    fn after_round(&mut self, presses: [bool; PAD_COUNT], now: u32, entropy: u32) -> Redraw {
        if presses[PAD_BOTTOM] {
            self.rush.start(now, entropy);
            Redraw::Everything
        } else if wants_menu(presses) {
            self.active = Active::Menu;
            Redraw::Everything
        } else {
            Redraw::None
        }
    }
}

/// Whether either upper pad was pressed, the "back to menu" gesture.
fn wants_menu(presses: [bool; PAD_COUNT]) -> bool {
    presses[PAD_UPPER_LEFT] || presses[PAD_UPPER_RIGHT]
}

/// How an LED shows a Color Rush shade.
fn shade_rgb(shade: Shade) -> Rgb {
    let (r, g, b) = match shade {
        Shade::Red => (255, 0, 0),
        Shade::Green => (0, 255, 0),
        Shade::Blue => (0, 0, 255),
        Shade::Yellow => (255, 160, 0),
        Shade::Magenta => (255, 0, 255),
    };

    Rgb { r, g, b }
}
