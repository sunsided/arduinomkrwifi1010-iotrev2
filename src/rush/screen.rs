//! The Color Rush screen on the round display.
//!
//! ```text
//!            Score 12            status line
//!            best 30
//!          ( target )            big disc in the colour to find
//!        ▓▓▓▓▓▓▓▓░░░░░           time bar, full at 10 s
//!            7.4 s
//! ```
//!
//! While a round runs, [`draw_round`] repaints the disc and score over
//! themselves without clearing first, and [`draw_clock`] repaints only the time
//! bar and seconds, so the display never flashes. After the round, the disc
//! area shows the result instead.

use core::fmt::Write;

use embedded_graphics::{
    mono_font::{
        MonoTextStyle, MonoTextStyleBuilder,
        ascii::{FONT_6X10, FONT_10X20},
    },
    pixelcolor::Rgb565,
    prelude::*,
    primitives::{Circle, PrimitiveStyle, Rectangle},
    text::{Alignment, Text},
};
use heapless::String;

use super::{Game, Phase, ROUND_MS, Shade};

/// Baseline of the score line, in pixels from the top.
const SCORE_BASELINE: i32 = 40;

/// Baseline of the best-score line, in pixels from the top.
const BEST_BASELINE: i32 = 56;

/// Centre of the target disc.
const DISC_CENTER: Point = Point::new(120, 118);

/// Diameter of the target disc, in pixels.
const DISC_DIAMETER: u32 = 100;

/// Left end of the time bar, in pixels.
const BAR_X: i32 = 60;

/// Top of the time bar, in pixels.
const BAR_Y: i32 = 182;

/// Length of the full time bar, in pixels.
const BAR_WIDTH: u32 = 120;

/// Thickness of the time bar, in pixels.
const BAR_HEIGHT: u32 = 8;

/// Baseline of the seconds readout, in pixels from the top.
const SECONDS_BASELINE: i32 = 214;

/// Screen background.
const BACKGROUND: Rgb565 = Rgb565::BLACK;

/// Text and full time bar colour.
const INK: Rgb565 = Rgb565::WHITE;

/// Empty part of the time bar and secondary text.
const MUTED: Rgb565 = Rgb565::CSS_DIM_GRAY;

/// Draws everything that changes when the score, target or phase changes.
///
/// The caller clears the screen first when switching to this game.
///
/// # Errors
///
/// Returns the display's error if any SPI transfer fails.
pub fn draw_round<D: DrawTarget<Color = Rgb565>>(
    target: &mut D,
    game: &Game,
    now: u32,
) -> Result<(), D::Error> {
    draw_scores(target, game)?;

    match game.phase() {
        Phase::Playing => draw_disc(target, game.target())?,
        Phase::Ready | Phase::Over => draw_result(target, game)?,
    }

    draw_clock(target, game, now)
}

/// Draws the time bar and the seconds readout.
///
/// # Errors
///
/// Returns the display's error if any SPI transfer fails.
pub fn draw_clock<D: DrawTarget<Color = Rgb565>>(
    target: &mut D,
    game: &Game,
    now: u32,
) -> Result<(), D::Error> {
    let remaining = game.remaining_ms(now);
    let filled = BAR_WIDTH * remaining / ROUND_MS;
    let mut seconds: String<8> = String::new();

    // Fixed width ("10.0 s", " 7.4 s") so each readout covers the last; fits the 8-byte buffer.
    let _ = write!(
        seconds,
        "{:>2}.{} s",
        remaining / 1000,
        remaining % 1000 / 100
    );

    target.fill_solid(
        &Rectangle::new(Point::new(BAR_X, BAR_Y), Size::new(filled, BAR_HEIGHT)),
        INK,
    )?;
    target.fill_solid(
        &Rectangle::new(
            Point::new(BAR_X + i32::try_from(filled).unwrap_or(0), BAR_Y),
            Size::new(BAR_WIDTH - filled, BAR_HEIGHT),
        ),
        MUTED,
    )?;
    centered_text(target, &seconds, SECONDS_BASELINE, padded(&FONT_10X20, INK))?;

    Ok(())
}

/// Draws the score and best-score lines.
fn draw_scores<D: DrawTarget<Color = Rgb565>>(target: &mut D, game: &Game) -> Result<(), D::Error> {
    let mut score: String<16> = String::new();
    let mut best: String<16> = String::new();

    // Both lines fit 16 bytes for any u32 score.
    let _ = write!(score, " Score {} ", game.score());
    let _ = write!(best, "  best {}  ", game.best());

    centered_text(target, &score, SCORE_BASELINE, padded(&FONT_10X20, INK))?;
    centered_text(target, &best, BEST_BASELINE, padded(&FONT_6X10, MUTED))?;

    Ok(())
}

/// Fills the target disc with `shade`; it covers itself, so no blanking is needed.
fn draw_disc<D: DrawTarget<Color = Rgb565>>(target: &mut D, shade: Shade) -> Result<(), D::Error> {
    Circle::with_center(DISC_CENTER, DISC_DIAMETER)
        .into_styled(PrimitiveStyle::with_fill(shade_color(shade)))
        .draw(target)
}

/// Replaces the disc with the round's result and the controls for what comes next.
fn draw_result<D: DrawTarget<Color = Rgb565>>(target: &mut D, game: &Game) -> Result<(), D::Error> {
    let headline = if game.score() > 0 && game.score() == game.best() {
        "New best!"
    } else {
        "Time!"
    };

    Circle::with_center(DISC_CENTER, DISC_DIAMETER)
        .into_styled(PrimitiveStyle::with_fill(BACKGROUND))
        .draw(target)?;
    centered_text(
        target,
        headline,
        DISC_CENTER.y - 6,
        MonoTextStyle::new(&FONT_10X20, INK),
    )?;
    centered_text(
        target,
        "bottom: again",
        DISC_CENTER.y + 18,
        MonoTextStyle::new(&FONT_6X10, MUTED),
    )?;
    centered_text(
        target,
        "top: menu",
        DISC_CENTER.y + 32,
        MonoTextStyle::new(&FONT_6X10, MUTED),
    )?;

    Ok(())
}

/// Draws `text` centred horizontally on the screen, on `baseline`.
fn centered_text<D: DrawTarget<Color = Rgb565>>(
    target: &mut D,
    text: &str,
    baseline: i32,
    style: MonoTextStyle<'_, Rgb565>,
) -> Result<(), D::Error> {
    Text::with_alignment(text, Point::new(120, baseline), style, Alignment::Center)
        .draw(target)
        .map(|_| ())
}

/// `font` in `color` on the background, so redrawn text covers the previous text.
///
/// Callers pad their strings with spaces so a shorter value also covers a longer one.
fn padded<'a>(
    font: &'a embedded_graphics::mono_font::MonoFont<'a>,
    color: Rgb565,
) -> MonoTextStyle<'a, Rgb565> {
    MonoTextStyleBuilder::new()
        .font(font)
        .text_color(color)
        .background_color(BACKGROUND)
        .build()
}

/// The screen colour of a shade, matched to how the LEDs show it.
pub fn shade_color(shade: Shade) -> Rgb565 {
    match shade {
        Shade::Red => Rgb565::CSS_RED,
        Shade::Green => Rgb565::CSS_LIME,
        Shade::Blue => Rgb565::CSS_BLUE,
        Shade::Yellow => Rgb565::CSS_YELLOW,
        Shade::Magenta => Rgb565::CSS_MAGENTA,
    }
}
