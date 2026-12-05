//! Angular ("conic") colour gradient around the screen centre.
//!
//! Each pad's LED colour is pinned to the pad's angle on the screen edge, and
//! colours blend linearly in angle between neighbouring pads; the empty top
//! corner of the hexagon blends between pad 04 and pad 00.
//!
//! Computing an angle per pixel would be too slow on the Cortex-M0+, so the
//! angle is precomputed once on a coarse grid ([`CELL`]-pixel spacing). Each
//! frame colours the grid points, and pixels blend their cell's four corners.

use micromath::F32Ext;

use crate::leds::{LED_COUNT, Rgb};

/// Spacing of the grid points, in pixels; a power of two so blending uses shifts.
const CELL: u16 = 16;

/// `log2(CELL)`.
const CELL_SHIFT: u16 = 4;

/// Grid points per axis: 0, 16, …, 240 covers the 240-pixel screen.
const GRID_POINTS: usize = 240 / CELL as usize + 1;

/// Screen centre on both axes, in pixels.
const CENTER: f32 = 120.0;

/// Angle of each pad, in degrees clockwise from the top, indexed by pad number.
const PAD_DEGREES: [u16; LED_COUNT] = [60, 120, 180, 240, 300];

/// Angular span between neighbouring pads, in degrees.
const PAD_SPAN: u16 = 60;

/// Angular span of the empty top corner, from pad 04 round to pad 00, in degrees.
const GAP_SPAN: u16 = 120;

/// The angle of every grid point, fixed for the screen's geometry.
pub struct Angles {
    /// Degrees clockwise from the top (0–359), indexed `[row][column]`.
    degrees: [[u16; GRID_POINTS]; GRID_POINTS],
}

/// One frame's colours at the grid points, ready for per-pixel blending.
pub struct Colors {
    /// Colour at each grid point, indexed `[row][column]`.
    points: [[Rgb; GRID_POINTS]; GRID_POINTS],
}

impl Angles {
    /// Computes the angle of every grid point; runs once at start-up.
    pub fn new() -> Self {
        Self {
            degrees: core::array::from_fn(|row| {
                core::array::from_fn(|column| grid_degrees(column, row))
            }),
        }
    }

    /// Colours every grid point from the LED colours, indexed by pad.
    pub fn colors(&self, leds: &[Rgb; LED_COUNT]) -> Colors {
        Colors {
            points: self
                .degrees
                .map(|row| row.map(|degrees| color_at(degrees, leds))),
        }
    }
}

impl Colors {
    /// The colour at pixel (`x`, `y`), blended bilinearly from its cell's corners.
    ///
    /// `x` and `y` must be below 240.
    pub fn at(&self, x: u16, y: u16) -> Rgb {
        let (column, row) = (usize::from(x >> CELL_SHIFT), usize::from(y >> CELL_SHIFT));
        let (fx, fy) = (u32::from(x % CELL), u32::from(y % CELL));
        let corners = [
            self.points[row][column],
            self.points[row][column + 1],
            self.points[row + 1][column],
            self.points[row + 1][column + 1],
        ];
        let blend =
            |channel: fn(&Rgb) -> u8| bilinear(corners.map(|c| u32::from(channel(&c))), fx, fy);

        Rgb {
            r: blend(|c| c.r),
            g: blend(|c| c.g),
            b: blend(|c| c.b),
        }
    }
}

/// Blends four corner values (top-left, top-right, bottom-left, bottom-right)
/// at offset (`fx`, `fy`) inside a cell, each `0..CELL`.
fn bilinear([top_left, top_right, bottom_left, bottom_right]: [u32; 4], fx: u32, fy: u32) -> u8 {
    let cell = u32::from(CELL);
    let top = top_left * (cell - fx) + top_right * fx;
    let bottom = bottom_left * (cell - fx) + bottom_right * fx;
    let value = (top * (cell - fy) + bottom * fy) >> (2 * CELL_SHIFT);

    u8::try_from(value).unwrap_or(u8::MAX)
}

/// The angle of grid point (`column`, `row`), in whole degrees clockwise from the top.
fn grid_degrees(column: usize, row: usize) -> u16 {
    let to_pixels = |index: usize| f32::from(u16::try_from(index).unwrap_or(0) * CELL);
    let (dx, dy) = (to_pixels(column) - CENTER, to_pixels(row) - CENTER);
    let degrees = dx.atan2(-dy).to_degrees();
    let wrapped = if degrees < 0.0 {
        degrees + 360.0
    } else {
        degrees
    };

    // In range 0.0..360.0 by construction, so the cast cannot truncate or wrap.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "value is within 0..360"
    )]
    let whole = wrapped as u16;

    whole % 360
}

/// The gradient colour at `degrees` clockwise from the top, given the pads' LED colours.
fn color_at(degrees: u16, leds: &[Rgb; LED_COUNT]) -> Rgb {
    let first = PAD_DEGREES[0];
    let last = PAD_DEGREES[LED_COUNT - 1];

    if (first..last).contains(&degrees) {
        let pad = usize::from((degrees - first) / PAD_SPAN);
        lerp(
            leds[pad],
            leds[pad + 1],
            (degrees - first) % PAD_SPAN,
            PAD_SPAN,
        )
    } else {
        let into_gap = (degrees + 360 - last) % 360;
        lerp(leds[LED_COUNT - 1], leds[0], into_gap, GAP_SPAN)
    }
}

/// Blends from `from` towards `to` by `step / span`.
fn lerp(from: Rgb, to: Rgb, step: u16, span: u16) -> Rgb {
    let mix = |a: u8, b: u8| {
        let (a, b) = (i32::from(a), i32::from(b));
        let value = a + (b - a) * i32::from(step) / i32::from(span);

        u8::try_from(value).unwrap_or(u8::MAX)
    };

    Rgb {
        r: mix(from.r, to.r),
        g: mix(from.g, to.g),
        b: mix(from.b, to.b),
    }
}
