//! Firmware for the Arduino MKR `WiFi` 1010 on the MKR `IoT` Carrier Rev2.
//!
//! Cycles the carrier's five RGB LEDs around the colour wheel, turning a pad's
//! LED white while that pad is touched. The round display shows a gradient of
//! the LED colours, each edge matching the LED next to it, with every pad's
//! live state drawn beside it; the MKR's orange LED (D6, `PA20`) blinks as a
//! heartbeat.
//!
//! The image is linked at `0x2000` to sit behind the Arduino SAM-BA bootloader;
//! see `memory.x` and `scripts/flash.sh`.

#![no_std]
#![no_main]
// `touch::ptc` reaches the undocumented touch controller by address; everything else stays safe.
#![deny(unsafe_code)]

mod display;
mod leds;
mod touch;
mod ui;

use atsamd_hal::{
    clock::GenericClockController,
    delay::Delay,
    ehal::{delay::DelayNs, digital::OutputPin},
    gpio::Pins,
    pac::{CorePeripherals, Peripherals},
};
use cortex_m as _; // Links the single-core `critical-section` implementation the HAL needs.
use cortex_m_rt::entry;
use panic_halt as _;

/// Pause after each frame, in milliseconds; streaming the frame itself takes far longer.
const POLL_PERIOD_MS: u32 = 5;

/// Frames per heartbeat LED toggle; the blink rate follows the frame rate.
const POLLS_PER_TOGGLE: u32 = 4;

/// Colour-wheel distance between neighbouring RGB LEDs: a fifth of the wheel each.
const HUE_OFFSETS: [u8; leds::LED_COUNT] = [0, 51, 102, 153, 204];

/// Colour-wheel steps per frame: one full cycle every 64 frames.
const HUE_STEP: u8 = 4;

/// RGB LED brightness on the APA102's 0–31 scale; low, as full power is glaring.
const LED_BRIGHTNESS: u8 = 4;

/// Bytes the display driver batches per SPI write.
const DISPLAY_BUFFER_BYTES: usize = 512;

/// Brings up clocks, display, touch and RGB LEDs, then polls and animates forever.
///
/// `SysTick` is used as a polled delay, so its interrupt must be off.
///
/// # Panics
///
/// Panics if the peripherals were already taken, which cannot happen at reset,
/// or if the display fails to initialise or draw.
#[entry]
fn main() -> ! {
    let mut peripherals = Peripherals::take().expect("peripherals are taken once at reset");
    let mut core = CorePeripherals::take().expect("core peripherals are taken once at reset");

    // The bootloader leaves the SysTick interrupt on; with no handler it would trap in `DefaultHandler`.
    core.SYST.disable_interrupt();

    let mut clocks = GenericClockController::with_external_32kosc(
        peripherals.gclk,
        &mut peripherals.pm,
        &mut peripherals.sysctrl,
        &mut peripherals.nvmctrl,
    );
    let mut delay = Delay::new(core.SYST, &mut clocks);
    let pins = Pins::new(peripherals.port);
    let mut led = pins.pa20.into_push_pull_output();

    let display_pins = display::Pins {
        mosi: pins.pa16,
        sck: pins.pa17,
        miso: pins.pa19,
        cs: pins.pb23,
        dc: pins.pb22,
        backlight: pins.pa11,
    };
    let mut buffer = [0_u8; DISPLAY_BUFFER_BYTES];
    let mut screen = display::init(
        display_pins,
        peripherals.sercom1,
        &mut peripherals.pm,
        &mut clocks,
        &mut buffer,
        &mut delay,
    );

    let touch_pins = touch::Pins {
        pad0: pins.pa06,
        pad1: pins.pb02,
        pad2: pins.pb03,
        pad3: pins.pa04,
        pad4: pins.pa05,
    };
    let mut touch = touch::Touch::new(touch_pins, &mut peripherals.pm, &mut clocks);
    let mut rgb = leds::Leds::new(pins.pb11, pins.pb10);
    let screen_layout = ui::Screen::new();
    let mut poll = 0_u32;
    let mut hue = 0_u8;

    loop {
        let readings = touch.read();
        let colors = led_colors(hue, &readings);
        rgb.show(&colors, LED_BRIGHTNESS);
        hue = hue.wrapping_add(HUE_STEP);

        screen_layout
            .render(&mut screen, &colors, &readings)
            .expect("drawing to the display succeeds");

        if poll.is_multiple_of(POLLS_PER_TOGGLE) {
            toggle(&mut led, poll / POLLS_PER_TOGGLE);
        }

        poll = poll.wrapping_add(1);
        delay.delay_ms(POLL_PERIOD_MS);
    }
}

/// The colour of each RGB LED at wheel position `hue`: white while the pad with
/// the same index is touched, otherwise its own point on the wheel.
fn led_colors(
    hue: u8,
    readings: &[touch::Reading; touch::PAD_COUNT],
) -> [leds::Rgb; leds::LED_COUNT] {
    core::array::from_fn(|led| {
        if readings[led].touched {
            leds::Rgb::WHITE
        } else {
            leds::wheel(hue.wrapping_add(HUE_OFFSETS[led]))
        }
    })
}

/// Drives `led` high on even `step`s and low on odd ones.
fn toggle(led: &mut impl OutputPin, step: u32) {
    if step.is_multiple_of(2) {
        led.set_high().ok();
    } else {
        led.set_low().ok();
    }
}
