//! Renders the firmware's game screens to `docs/mastermind.png` and `docs/color-rush.png`.
//!
//! The game rules and screen layouts are the firmware's own `src/mastermind.rs`,
//! `src/rush.rs` and their `screen` modules, included unchanged; only the draw
//! target differs. Short scripted games are played, each frame is drawn into an
//! `embedded-graphics-simulator` display, and everything outside the round
//! panel's visible circle is darkened.
//!
//! Run from this directory with the host target, since the repository's cargo
//! config defaults to the firmware's:
//!
//! ```sh
//! cargo run --target x86_64-unknown-linux-gnu
//! ```

/// The firmware's game modules, loaded from its `src/` directory.
///
/// An inline module with a directory path keeps the firmware's file layout, so
/// `mastermind.rs` finds its child at `mastermind/screen.rs`.
#[path = "../../../src"]
#[expect(
    dead_code,
    reason = "the firmware uses parts of the game API the screenshots do not"
)]
mod firmware {
    pub mod mastermind;
    pub mod rng;
    pub mod rush;
}

// The game modules name the generator as `crate::rng`, as in the firmware.
use firmware::rng;

use embedded_graphics::{pixelcolor::Rgb565, prelude::*};
use embedded_graphics_simulator::{OutputSettingsBuilder, SimulatorDisplay};
use firmware::{
    mastermind::{self, Action, Color, Game},
    rush,
};

/// Panel width and height, in pixels.
const SIZE: u32 = 240;

/// Upscaling of the saved image, so the pegs read well on a web page.
const SCALE: u32 = 2;

/// Seed for the scripted game's code, fixed so the screenshot is reproducible.
const SEED: u32 = 0x5EED_0042;

/// The scripted guesses, submitted in order.
const GUESSES: [[Color; mastermind::PEGS]; 3] = [
    [Color::Red, Color::Red, Color::Blue, Color::Blue],
    [Color::Yellow, Color::Green, Color::Red, Color::Blue],
    [Color::Green, Color::Yellow, Color::Blue, Color::Red],
];

/// Where the Mastermind image is written, relative to this crate.
const MASTERMIND_OUTPUT: &str = "../../docs/mastermind.png";

/// Where the Color Rush image is written, relative to this crate.
const RUSH_OUTPUT: &str = "../../docs/color-rush.png";

/// Correct presses in the scripted Color Rush round.
const RUSH_POINTS: u32 = 7;

/// Clock reading of the Color Rush frame, in milliseconds since the round began.
const RUSH_FRAME_MS: u32 = 6_000;

/// Plays the scripted games, renders their screens and saves them as PNGs.
///
/// # Panics
///
/// Panics if an image cannot be written.
fn main() {
    let mastermind = scripted_mastermind();
    save(MASTERMIND_OUTPUT, |display| {
        mastermind::screen::draw(display, &mastermind)
    });

    let rush = scripted_rush();
    save(RUSH_OUTPUT, |display| {
        rush::screen::draw_round(display, &rush, RUSH_FRAME_MS)
    });
}

/// Draws a frame with `draw` on a cleared panel, masks it round and saves it to `path`.
fn save(
    path: &str,
    draw: impl FnOnce(&mut SimulatorDisplay<Rgb565>) -> Result<(), core::convert::Infallible>,
) {
    let mut display = SimulatorDisplay::<Rgb565>::new(Size::new(SIZE, SIZE));

    display
        .clear(Rgb565::BLACK)
        .expect("simulator drawing is infallible");
    draw(&mut display).expect("simulator drawing is infallible");
    mask_round_panel(&mut display);

    let settings = OutputSettingsBuilder::new().scale(SCALE).build();
    display
        .to_rgb_output_image(&settings)
        .save_png(path)
        .expect("docs/ is writable");
    println!("wrote {path}");
}

/// A Color Rush round a few points in, playing perfectly from clock reading 0.
fn scripted_rush() -> rush::Game {
    let mut game = rush::Game::new();
    game.start(0, SEED);

    for point in 0..RUSH_POINTS {
        let pad = game
            .assignment()
            .iter()
            .position(|&shade| shade == game.target())
            .expect("the target is always on some pad");
        game.press(pad, (point + 1) * 600);
    }

    game
}

/// A Mastermind game three guesses in, with the fourth guess half composed.
fn scripted_mastermind() -> Game {
    let mut game = Game::new();
    game.apply(Action::Confirm, SEED);

    for guess in GUESSES {
        enter(&mut game, &guess);
        game.apply(Action::Confirm, SEED);
    }

    enter(&mut game, &[Color::Blue, Color::Yellow]);

    game
}

/// Sets consecutive pegs from the cursor onwards, as a player would with the pads.
fn enter(game: &mut Game, pegs: &[Color]) {
    for &color in pegs {
        for action in presses_for(color) {
            game.apply(*action, SEED);
        }

        game.apply(Action::CursorRight, SEED);
    }
}

/// The colour-pad presses that turn an empty peg into `color`.
fn presses_for(color: Color) -> &'static [Action] {
    match color {
        Color::Red => &[Action::ToggleLeftPair],
        Color::Yellow => &[Action::ToggleLeftPair, Action::ToggleLeftPair],
        Color::Blue => &[Action::ToggleRightPair],
        Color::Green => &[Action::ToggleRightPair, Action::ToggleRightPair],
    }
}

/// Darkens every pixel outside the panel's visible circle.
fn mask_round_panel(display: &mut SimulatorDisplay<Rgb565>) {
    let radius = i32::try_from(SIZE / 2).expect("panel size fits i32");
    let outside = (0..radius * 2)
        .flat_map(|y| (0..radius * 2).map(move |x| Point::new(x, y)))
        .filter(|point| {
            (point.x - radius + 1).pow(2) + (point.y - radius + 1).pow(2) > radius.pow(2)
        })
        .map(|point| Pixel(point, Rgb565::CSS_DARK_SLATE_GRAY));

    display
        .draw_iter(outside)
        .expect("simulator drawing is infallible");
}
