//! The MKR `IoT` Carrier Rev2's five capacitive touch pads.
//!
//! The pads are sensed by the SAMD21's Peripheral Touch Controller ([`ptc`]) in
//! self-capacitance mode, one Y line per pad. Each pad's untouched reading is
//! recorded at start-up as its baseline; a pad counts as touched while its
//! reading moves more than [`TOUCH_DELTA`] away from that baseline.
//!
//! | Pad | Y line | MKR pin | SAMD21 |
//! |-----|--------|---------|--------|
//! | 0   | Y4     | A5      | `PA06` |
//! | 1   | Y8     | A1      | `PB02` |
//! | 2   | Y9     | A2      | `PB03` |
//! | 3   | Y2     | A3      | `PA04` |
//! | 4   | Y3     | A4      | `PA05` |

mod ptc;

use atsamd_hal::{
    clock::{ClockGenId, ClockSource, GenericClockController},
    gpio::{AlternateB, PA04, PA05, PA06, PB02, PB03, Pin, Reset},
    pac::Pm,
};

use self::ptc::{Config, Ptc};

/// Number of touch pads on the carrier.
pub const PAD_COUNT: usize = 5;

/// PTC Y line of each pad, indexed by pad number (the Arduino library's `TOUCH0`–`TOUCH4`).
const YLINES: [u8; PAD_COUNT] = [4, 8, 9, 2, 3];

/// Clock generator dedicated to the PTC, fed from the 8 MHz internal oscillator.
const PTC_GENERATOR: ClockGenId = ClockGenId::Gclk3;

/// Conversions averaged per pad to form its baseline.
const CALIBRATION_SAMPLES: u16 = 16;

/// How far a reading must move from its baseline, in counts, to count as a touch.
const TOUCH_DELTA: u16 = 30;

/// The MCU pins wired to the pads, still in their reset state.
pub struct Pins {
    /// Pad 0, Y4.
    pub pad0: Pin<PA06, Reset>,
    /// Pad 1, Y8.
    pub pad1: Pin<PB02, Reset>,
    /// Pad 2, Y9.
    pub pad2: Pin<PB03, Reset>,
    /// Pad 3, Y2.
    pub pad3: Pin<PA04, Reset>,
    /// Pad 4, Y3.
    pub pad4: Pin<PA05, Reset>,
}

/// The pads' pins muxed to the PTC; held so nothing else can reconfigure them.
type MuxedPins = (
    Pin<PA06, AlternateB>,
    Pin<PB02, AlternateB>,
    Pin<PB03, AlternateB>,
    Pin<PA04, AlternateB>,
    Pin<PA05, AlternateB>,
);

/// One pad's state from a single [`Touch::read`].
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Reading {
    /// Per-sample conversion result; higher means more capacitance. `None` if the conversion timed out.
    pub raw: Option<u16>,
    /// Untouched level captured at start-up.
    pub baseline: u16,
    /// Whether `raw` differs from the baseline by more than [`TOUCH_DELTA`].
    pub touched: bool,
}

/// The touch pads, calibrated and ready to poll.
pub struct Touch {
    /// The running touch controller.
    ptc: Ptc,
    /// Untouched reading of each pad, indexed like [`YLINES`].
    baselines: [u16; PAD_COUNT],
    /// Keeps the pads' pins muxed to the PTC for the driver's lifetime.
    _pins: MuxedPins,
}

impl Touch {
    /// Clocks and starts the PTC on the five pads, then records each pad's baseline.
    ///
    /// Keep fingers off the pads while this runs.
    ///
    /// # Panics
    ///
    /// Panics if clock generator 3 is already configured elsewhere.
    pub fn new(pins: Pins, pm: &mut Pm, clocks: &mut GenericClockController) -> Self {
        let muxed = mux_to_ptc(pins);

        clocks
            .configure_gclk_divider_and_source(PTC_GENERATOR, 1, ClockSource::Osc8m, false)
            .expect("GCLK3 is reserved for the PTC");
        pm.apbcmask().modify(|_, w| w.ptc_().set_bit());

        let ptc = Ptc::start(PTC_GENERATOR as u8, &YLINES, Config::default());
        let mut touch = Self {
            ptc,
            baselines: [0; PAD_COUNT],
            _pins: muxed,
        };
        touch.calibrate();

        touch
    }

    /// Measures every pad once.
    pub fn read(&mut self) -> [Reading; PAD_COUNT] {
        core::array::from_fn(|pad| self.read_pad(pad))
    }

    /// Measures pad `pad` and compares it against its baseline.
    fn read_pad(&mut self, pad: usize) -> Reading {
        let baseline = self.baselines[pad];
        let raw = self.ptc.measure(YLINES[pad]);

        Reading {
            raw,
            baseline,
            touched: raw.is_some_and(|value| value.abs_diff(baseline) > TOUCH_DELTA),
        }
    }

    /// Sets each pad's baseline to the mean of [`CALIBRATION_SAMPLES`] conversions.
    fn calibrate(&mut self) {
        for (baseline, &yline) in self.baselines.iter_mut().zip(&YLINES) {
            *baseline = mean_reading(&mut self.ptc, yline);
        }
    }
}

/// Averages [`CALIBRATION_SAMPLES`] conversions of `yline`, skipping timeouts; 0 if all time out.
fn mean_reading(ptc: &mut Ptc, yline: u8) -> u16 {
    let (sum, count) = (0..CALIBRATION_SAMPLES)
        .filter_map(|_| ptc.measure(yline))
        .fold((0_u32, 0_u32), |(sum, count), value| {
            (sum + u32::from(value), count + 1)
        });

    sum.checked_div(count)
        .and_then(|mean| u16::try_from(mean).ok())
        .unwrap_or(0)
}

/// Switches every pad pin to peripheral function B, which connects it to the PTC.
fn mux_to_ptc(pins: Pins) -> MuxedPins {
    (
        pins.pad0.into_alternate(),
        pins.pad1.into_alternate(),
        pins.pad2.into_alternate(),
        pins.pad3.into_alternate(),
        pins.pad4.into_alternate(),
    )
}
