//! Screen layout for the touch test: a title and one status row per touch pad.
//!
//! Each row shows a dot that fills while the pad is touched, followed by the
//! pad's live reading and its baseline (`T0  412/ 398`). Rows are redrawn only
//! when their reading changes, and text is drawn over a black background so
//! old digits never need a separate erase.

use core::fmt::Write;

use embedded_graphics::{
    mono_font::{MonoTextStyle, MonoTextStyleBuilder, ascii::FONT_10X20},
    pixelcolor::Rgb565,
    prelude::*,
    primitives::{Circle, PrimitiveStyle},
    text::{Alignment, Baseline, Text},
};
use heapless::String;

use crate::touch::{PAD_COUNT, Reading};

/// Vertical position of the first pad row's top edge, in pixels.
const FIRST_ROW_Y: i32 = 64;

/// Vertical distance between pad rows, in pixels.
const ROW_PITCH: i32 = 26;

/// Horizontal position of the touch indicator dots' left edge, in pixels.
const DOT_X: i32 = 34;

/// Diameter of the touch indicator dots, in pixels.
const DOT_DIAMETER: u32 = 16;

/// Horizontal position of the row text's left edge, in pixels.
const TEXT_X: i32 = 56;

/// Colour of a touched pad's dot.
const TOUCHED: Rgb565 = Rgb565::CSS_LIME;

/// Colour of the outer ring and the untouched dots' outlines.
const ACCENT: Rgb565 = Rgb565::CSS_TEAL;

/// Clears the screen and draws the parts that never change: ring and title.
///
/// # Errors
///
/// Returns the display's error if any SPI transfer fails.
pub fn draw_frame<D: DrawTarget<Color = Rgb565>>(target: &mut D) -> Result<(), D::Error> {
    let center = target.bounding_box().center();

    target.clear(Rgb565::BLACK)?;
    Circle::with_center(center, 230)
        .into_styled(PrimitiveStyle::with_stroke(ACCENT, 4))
        .draw(target)?;
    Text::with_alignment(
        "Touch test",
        Point::new(center.x, 44),
        MonoTextStyle::new(&FONT_10X20, Rgb565::WHITE),
        Alignment::Center,
    )
    .draw(target)?;

    Ok(())
}

/// Redraws the rows whose reading differs from `previous`.
///
/// Pass `None` as `previous` to draw every row.
///
/// # Errors
///
/// Returns the display's error if any SPI transfer fails.
pub fn draw_pads<D: DrawTarget<Color = Rgb565>>(
    target: &mut D,
    readings: &[Reading; PAD_COUNT],
    previous: Option<&[Reading; PAD_COUNT]>,
) -> Result<(), D::Error> {
    for (pad, reading) in readings.iter().enumerate() {
        if previous.is_some_and(|old| old[pad] == *reading) {
            continue;
        }

        draw_row(target, pad, reading)?;
    }

    Ok(())
}

/// Draws pad `pad`'s indicator dot and its `raw/baseline` text.
fn draw_row<D: DrawTarget<Color = Rgb565>>(
    target: &mut D,
    pad: usize,
    reading: &Reading,
) -> Result<(), D::Error> {
    let top = FIRST_ROW_Y + ROW_PITCH * i32::try_from(pad).unwrap_or(0);
    let dot_style = if reading.touched {
        PrimitiveStyle::with_fill(TOUCHED)
    } else {
        PrimitiveStyle::with_stroke(ACCENT, 2)
    };

    // Blank the dot first: an outline drawn over a filled dot would leave the fill behind.
    Circle::new(Point::new(DOT_X, top + 2), DOT_DIAMETER)
        .into_styled(PrimitiveStyle::with_fill(Rgb565::BLACK))
        .draw(target)?;
    Circle::new(Point::new(DOT_X, top + 2), DOT_DIAMETER)
        .into_styled(dot_style)
        .draw(target)?;
    Text::with_baseline(
        &row_text(pad, reading),
        Point::new(TEXT_X, top),
        row_text_style(),
        Baseline::Top,
    )
    .draw(target)?;

    Ok(())
}

/// Formats a row as `T<pad> <raw>/<baseline>` with fixed-width numbers; `---` marks a timed-out conversion.
fn row_text(pad: usize, reading: &Reading) -> String<16> {
    let mut text = String::new();

    // 16 bytes fit the longest row, `T4 65535/65535`, so formatting cannot fail.
    let _ = match reading.raw {
        Some(raw) => write!(text, "T{pad} {raw:>5}/{:>5}", reading.baseline),
        None => write!(text, "T{pad}   ---/{:>5}", reading.baseline),
    };

    text
}

/// White text on black, so each redraw overwrites the previous digits.
fn row_text_style() -> MonoTextStyle<'static, Rgb565> {
    MonoTextStyleBuilder::new()
        .font(&FONT_10X20)
        .text_color(Rgb565::WHITE)
        .background_color(Rgb565::BLACK)
        .build()
}
