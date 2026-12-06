//! The game menu: each game's name sits next to the pad that starts it.
//!
//! ```text
//!     Mastermind     Color Rush      pads 04 and 00
//!            Pick a game
//! ```

use embedded_graphics::{
    mono_font::{
        MonoTextStyle,
        ascii::{FONT_8X13, FONT_10X20},
    },
    pixelcolor::Rgb565,
    prelude::*,
    text::{Alignment, Text},
};

/// Baseline of the game names, level with the upper pads.
const NAMES_BASELINE: i32 = 84;

/// Horizontal centre of the name next to the upper-left pad (04).
const LEFT_X: i32 = 70;

/// Horizontal centre of the name next to the upper-right pad (00).
const RIGHT_X: i32 = 170;

/// Baseline of the prompt in the middle of the screen.
const PROMPT_BASELINE: i32 = 140;

/// Draws the menu; the caller clears the screen first.
///
/// # Errors
///
/// Returns the display's error if any SPI transfer fails.
pub fn draw<D: DrawTarget<Color = Rgb565>>(target: &mut D) -> Result<(), D::Error> {
    let name = MonoTextStyle::new(&FONT_8X13, Rgb565::WHITE);

    Text::with_alignment(
        "Mastermind",
        Point::new(LEFT_X, NAMES_BASELINE),
        name,
        Alignment::Center,
    )
    .draw(target)?;
    Text::with_alignment(
        "Color Rush",
        Point::new(RIGHT_X, NAMES_BASELINE),
        name,
        Alignment::Center,
    )
    .draw(target)?;
    Text::with_alignment(
        "Pick a game",
        Point::new(120, PROMPT_BASELINE),
        MonoTextStyle::new(&FONT_10X20, Rgb565::CSS_DIM_GRAY),
        Alignment::Center,
    )
    .draw(target)?;

    Ok(())
}
