//! The screen: a colour gradient that follows the LEDs, with one indicator per
//! touch pad placed next to the physical pad.
//!
//! The carrier's pads sit on five corners of a hexagon whose top corner is
//! empty, as seen with the display in its current orientation:
//!
//! ```text
//!          (none)
//!     04            00
//!     03            01
//!           02
//! ```
//!
//! Each indicator is a dot, outlined while idle and filled while the pad is
//! touched, with the pad's live reading on a small dark chip just inside it.
//!
//! Every frame is streamed in a single top-to-bottom pass, each pixel computed
//! as label, dot or gradient. Nothing is cleared and then redrawn, so the
//! screen never flashes an intermediate state.

mod gradient;

use embedded_graphics::{
    framebuffer::{Framebuffer, buffer_size},
    image::GetPixel,
    mono_font::{MonoTextStyle, ascii::FONT_10X20},
    pixelcolor::{BinaryColor, Rgb565, raw::BigEndian, raw::RawU1},
    prelude::*,
    text::{Alignment, Baseline, Text, TextStyleBuilder},
};
use heapless::String;
use mipidsi::{interface::Interface, models::ST7789};

use self::gradient::{Angles, Colors};
use crate::{
    leds::{LED_COUNT, Rgb},
    touch::{PAD_COUNT, Reading},
};

/// Screen width and height, in pixels.
const SIZE: u16 = 240;

/// Centre of each pad's dot, indexed by pad number, 88 px from the screen centre.
///
/// Pad 00 sits at 60° clockwise from the top, and each next pad 60° further on.
const DOT_CENTERS: [(i32, i32); PAD_COUNT] =
    [(196, 76), (196, 164), (120, 208), (44, 164), (44, 76)];

/// Radius of the indicator dots, in pixels.
const DOT_RADIUS: i32 = 13;

/// Width of an idle dot's outline, in pixels.
const DOT_OUTLINE: i32 = 3;

/// Top-left corner of each pad's reading chip: centred on the dot's angle, 52 px from the screen centre.
const LABEL_ORIGINS: [(i32, i32); PAD_COUNT] = [
    (165 - LABEL_W / 2, 94 - LABEL_H / 2),
    (165 - LABEL_W / 2, 146 - LABEL_H / 2),
    (120 - LABEL_W / 2, 172 - LABEL_H / 2),
    (75 - LABEL_W / 2, 146 - LABEL_H / 2),
    (75 - LABEL_W / 2, 94 - LABEL_H / 2),
];

/// Reading chip width: four 10-pixel glyphs.
const LABEL_W: i32 = 40;

/// Reading chip height: one 20-pixel glyph row.
const LABEL_H: i32 = 20;

/// Bytes of one 1-bit reading chip mask.
const LABEL_BYTES: usize = buffer_size::<BinaryColor>(40, 20);

/// One reading rendered as a 1-bit glyph mask.
type LabelMask = Framebuffer<BinaryColor, RawU1, BigEndian, 40, 20, LABEL_BYTES>;

/// Colour of a touched pad's dot.
const TOUCHED: Rgb565 = Rgb565::CSS_LIME;

/// Colour of idle dot outlines and of reading digits.
const INK: Rgb565 = Rgb565::WHITE;

/// Background of the reading chips, dark so white digits read on any gradient colour.
const CHIP: Rgb565 = Rgb565::BLACK;

/// What is drawn this frame: gradient colours, reading masks and touch states.
struct Frame<'a> {
    /// Gradient colours at the grid points.
    colors: Colors,
    /// Each pad's reading as a glyph mask, indexed by pad.
    labels: [LabelMask; PAD_COUNT],
    /// Each pad's touch state, indexed by pad.
    readings: &'a [Reading; PAD_COUNT],
}

/// Long-lived screen state: the gradient geometry, computed once.
pub struct Screen {
    /// Angle of every gradient grid point.
    angles: Angles,
}

impl Screen {
    /// Precomputes the gradient geometry.
    pub fn new() -> Self {
        Self {
            angles: Angles::new(),
        }
    }

    /// Draws one complete frame: gradient from `leds`, indicators from `readings`.
    ///
    /// # Errors
    ///
    /// Returns the display interface's error if an SPI transfer fails.
    pub fn render<DI, RST>(
        &self,
        display: &mut mipidsi::Display<DI, ST7789, RST>,
        leds: &[Rgb; LED_COUNT],
        readings: &[Reading; PAD_COUNT],
    ) -> Result<(), DI::Error>
    where
        DI: Interface<Word = u8>,
        RST: atsamd_hal::ehal::digital::OutputPin,
    {
        let frame = Frame {
            colors: self.angles.colors(leds),
            labels: readings.map(|reading| label_mask(&reading)),
            readings,
        };
        let pixels = (0..SIZE)
            .flat_map(|y| (0..SIZE).map(move |x| (x, y)))
            .map(|(x, y)| frame.pixel(x, y));

        display.set_pixels(0, 0, SIZE - 1, SIZE - 1, pixels)
    }
}

impl Frame<'_> {
    /// The final colour of pixel (`x`, `y`): reading chip, then dot, then gradient.
    fn pixel(&self, x: u16, y: u16) -> Rgb565 {
        let point = (i32::from(x), i32::from(y));

        self.label_pixel(point)
            .or_else(|| self.dot_pixel(point))
            .unwrap_or_else(|| self.colors.at(x, y).into())
    }

    /// The reading chip's colour at `point`, if `point` lies on a chip.
    fn label_pixel(&self, (x, y): (i32, i32)) -> Option<Rgb565> {
        LABEL_ORIGINS
            .iter()
            .zip(&self.labels)
            .find_map(|(&(left, top), mask)| {
                let inside =
                    (left..left + LABEL_W).contains(&x) && (top..top + LABEL_H).contains(&y);
                let lit = mask.pixel(Point::new(x - left, y - top)) == Some(BinaryColor::On);

                inside.then_some(if lit { INK } else { CHIP })
            })
    }

    /// The dot's colour at `point`, if `point` lies on a dot's fill or outline.
    fn dot_pixel(&self, (x, y): (i32, i32)) -> Option<Rgb565> {
        DOT_CENTERS
            .iter()
            .zip(self.readings)
            .find_map(|(&(cx, cy), reading)| {
                let distance_sq = (x - cx).pow(2) + (y - cy).pow(2);
                let on_disc = distance_sq <= DOT_RADIUS.pow(2);
                let on_outline = on_disc && distance_sq >= (DOT_RADIUS - DOT_OUTLINE).pow(2);

                if reading.touched && on_disc {
                    Some(TOUCHED)
                } else {
                    on_outline.then_some(INK)
                }
            })
    }
}

/// Renders a reading as four right-aligned digits into a glyph mask; `---` marks a timed-out conversion.
fn label_mask(reading: &Reading) -> LabelMask {
    let mut text: String<5> = String::new();
    let mut mask = LabelMask::new();
    let style = TextStyleBuilder::new()
        .alignment(Alignment::Center)
        .baseline(Baseline::Middle)
        .build();

    // A u16 needs at most 5 bytes, so formatting cannot fail.
    let _ = match reading.raw {
        Some(raw) => core::fmt::write(&mut text, format_args!("{raw:>4}")),
        None => core::fmt::write(&mut text, format_args!(" ---")),
    };

    // Drawing into a framebuffer is infallible.
    let _ = Text::with_text_style(
        &text,
        Point::new(LABEL_W / 2, LABEL_H / 2),
        MonoTextStyle::new(&FONT_10X20, BinaryColor::On),
        style,
    )
    .draw(&mut mask);

    mask
}
