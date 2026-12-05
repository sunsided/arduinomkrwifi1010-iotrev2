//! Renders the firmware's Mastermind screen to `docs/mastermind.png`.
//!
//! The game rules and the screen layout are the firmware's own `src/game.rs`
//! and `src/ui.rs`, included unchanged; only the draw target differs. A short
//! scripted game is played, the frame is drawn into an
//! `embedded-graphics-simulator` display, and everything outside the round
//! panel's visible circle is darkened.
//!
//! Run from this directory with the host target, since the repository's cargo
//! config defaults to the firmware's:
//!
//! ```sh
//! cargo run --target x86_64-unknown-linux-gnu
//! ```

#[path = "../../../src/game.rs"]
#[expect(
    dead_code,
    reason = "the firmware uses parts of the game API the screenshot does not"
)]
mod game;
#[path = "../../../src/ui.rs"]
mod ui;

use embedded_graphics::{pixelcolor::Rgb565, prelude::*};
use embedded_graphics_simulator::{OutputSettingsBuilder, SimulatorDisplay};
use game::{Action, Color, Game};

/// Panel width and height, in pixels.
const SIZE: u32 = 240;

/// Upscaling of the saved image, so the pegs read well on a web page.
const SCALE: u32 = 2;

/// Seed for the scripted game's code, fixed so the screenshot is reproducible.
const SEED: u32 = 0x5EED_0042;

/// The scripted guesses, submitted in order.
const GUESSES: [[Color; game::PEGS]; 3] = [
    [Color::Red, Color::Red, Color::Blue, Color::Blue],
    [Color::Yellow, Color::Green, Color::Red, Color::Blue],
    [Color::Green, Color::Yellow, Color::Blue, Color::Red],
];

/// Where the output image is written, relative to this crate.
const OUTPUT: &str = "../../docs/mastermind.png";

/// Plays the scripted game, renders the screen and saves it as a PNG.
///
/// # Panics
///
/// Panics if the image cannot be written.
fn main() {
    let game = scripted_game();
    let mut display = SimulatorDisplay::<Rgb565>::new(Size::new(SIZE, SIZE));

    display
        .clear(Rgb565::BLACK)
        .expect("simulator drawing is infallible");
    ui::draw(&mut display, &game).expect("simulator drawing is infallible");
    mask_round_panel(&mut display);

    let settings = OutputSettingsBuilder::new().scale(SCALE).build();
    display
        .to_rgb_output_image(&settings)
        .save_png(OUTPUT)
        .expect("docs/mastermind.png is writable");
    println!("wrote {OUTPUT}");
}

/// A game three guesses in, with the fourth guess half composed.
fn scripted_game() -> Game {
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
