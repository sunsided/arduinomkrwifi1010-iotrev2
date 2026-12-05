//! The MKR `IoT` Carrier's five APA102 ("DotStar") RGB LEDs.
//!
//! The LEDs form one daisy chain on two GPIOs, bit-banged here: data on D5
//! (`PB11`) and clock on D4 (`PB10`). Each frame is a 32-bit zero start frame,
//! one 32-bit word per LED (`111` + 5-bit brightness, then blue, green, red,
//! MSB first, sampled on the rising clock edge) and a 32-bit all-ones end frame.

use atsamd_hal::{
    ehal::digital::OutputPin,
    gpio::{PB10, PB11, Pin, PushPullOutput, Reset},
};
use embedded_graphics::pixelcolor::Rgb565;

/// Number of LEDs in the chain.
pub const LED_COUNT: usize = 5;

/// Marker bits that open every LED word, ahead of the 5-bit brightness.
const LED_WORD_MARKER: u8 = 0b1110_0000;

/// Mask of the 5-bit global brightness field.
const BRIGHTNESS_MASK: u8 = 0b0001_1111;

/// An 8-bit-per-channel colour.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Rgb {
    /// Red intensity.
    pub r: u8,
    /// Green intensity.
    pub g: u8,
    /// Blue intensity.
    pub b: u8,
}

impl Rgb {
    /// All channels off.
    pub const BLACK: Self = Self { r: 0, g: 0, b: 0 };

    /// All channels at full intensity.
    pub const WHITE: Self = Self {
        r: 255,
        g: 255,
        b: 255,
    };
}

impl From<Rgb> for Rgb565 {
    /// Drops the low bits of each channel to fit 5-6-5.
    fn from(color: Rgb) -> Self {
        Self::new(color.r >> 3, color.g >> 2, color.b >> 3)
    }
}

/// The LED chain's data and clock lines.
pub struct Leds {
    /// Serial data (D5).
    data: Pin<PB11, PushPullOutput>,
    /// Serial clock (D4); data is latched on its rising edge.
    clock: Pin<PB10, PushPullOutput>,
}

impl Leds {
    /// Takes the two chain pins and switches every LED off.
    pub fn new(data: Pin<PB11, Reset>, clock: Pin<PB10, Reset>) -> Self {
        let mut leds = Self {
            data: data.into_push_pull_output(),
            clock: clock.into_push_pull_output(),
        };
        leds.show(&[Rgb::BLACK; LED_COUNT], 0);

        leds
    }

    /// Sends `colors` to the chain, nearest LED first, at `brightness` (0–31).
    pub fn show(&mut self, colors: &[Rgb; LED_COUNT], brightness: u8) {
        self.write_word([0x00; 4]);

        for color in colors {
            let header = LED_WORD_MARKER | (brightness & BRIGHTNESS_MASK);
            self.write_word([header, color.b, color.g, color.r]);
        }

        self.write_word([0xFF; 4]);
    }

    /// Clocks out four bytes, MSB first.
    fn write_word(&mut self, bytes: [u8; 4]) {
        for byte in bytes {
            for bit in (0..8).rev() {
                self.write_bit(byte & (1 << bit) != 0);
            }
        }
    }

    /// Puts `bit` on the data line and pulses the clock.
    fn write_bit(&mut self, bit: bool) {
        self.data.set_state(bit.into()).ok();
        self.clock.set_high().ok();
        self.clock.set_low().ok();
    }
}

/// Maps a position on the colour wheel (0–255) to a fully saturated colour.
///
/// The wheel runs red → blue → green → red, each pair cross-fading over a
/// third of the range, so neighbouring positions always mix two primaries.
pub const fn wheel(position: u8) -> Rgb {
    let position = 255 - position;

    match position {
        0..=84 => Rgb {
            r: 255 - position * 3,
            g: 0,
            b: position * 3,
        },
        85..=169 => {
            let position = position - 85;
            Rgb {
                r: 0,
                g: position * 3,
                b: 255 - position * 3,
            }
        }
        _ => {
            let position = position - 170;
            Rgb {
                r: position * 3,
                g: 255 - position * 3,
                b: 0,
            }
        }
    }
}

// Self-check of the wheel's segment boundaries, evaluated at compile time.
const _: () = {
    let red = wheel(255);
    assert!(red.r == 255 && red.g == 0 && red.b == 0);
    let blue = wheel(170);
    assert!(blue.r == 0 && blue.g == 0 && blue.b == 255);
    let green = wheel(85);
    assert!(green.r == 0 && green.g == 255 && green.b == 0);
};
