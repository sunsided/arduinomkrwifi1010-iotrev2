//! Firmware for the Arduino MKR `WiFi` 1010 on the MKR `IoT` Carrier Rev2.
//!
//! Two touch games on the carrier's round display, picked from a menu:
//! Mastermind and Color Rush (see [`app`]). The carrier's RGB LEDs cycle
//! around the colour wheel when no round needs them, and the MKR's orange LED
//! (D6, `PA20`) blinks as a heartbeat.
//!
//! The image is linked at `0x2000` to sit behind the Arduino SAM-BA bootloader;
//! see `memory.x` and `scripts/flash.sh`.

#![no_std]
#![no_main]
// `touch::ptc` reaches the undocumented touch controller by address; everything else stays safe.
#![deny(unsafe_code)]

mod app;
mod clock;
mod display;
mod leds;
mod mastermind;
mod menu;
mod rng;
mod rush;
mod touch;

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

/// Time between touch polls, in milliseconds.
const POLL_PERIOD_MS: u32 = 20;

/// Polls per heartbeat LED toggle: 25 × 20 ms gives a 1 Hz blink.
const POLLS_PER_TOGGLE: u32 = 25;

/// Colour-wheel steps per poll: 256 × 20 ms cycles the wheel every 5.1 s.
const HUE_STEP: u8 = 1;

/// RGB LED brightness on the APA102's 0–31 scale; low, as full power is glaring.
const LED_BRIGHTNESS: u8 = 4;

/// Bytes the display driver batches per SPI write.
const DISPLAY_BUFFER_BYTES: usize = 512;

/// Brings up clocks, display, touch, RGB LEDs and the RTC, then runs the menu and games forever.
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
    let mut clock = clock::Clock::new(peripherals.rtc, &mut peripherals.pm, &mut clocks);

    let mut app = app::App::new();
    app.draw(&mut screen, app::Redraw::Everything, clock.now_ms())
        .expect("drawing to the display succeeds");

    let mut held = [false; touch::PAD_COUNT];
    let mut entropy = 0_u32;
    let mut poll = 0_u32;
    let mut hue = 0_u8;

    loop {
        let readings = touch.read();
        let now = clock.now_ms();
        entropy = stir(entropy, poll, &readings);

        let redraw = app.update(presses(&readings, &mut held), now, entropy);
        app.draw(&mut screen, redraw, now)
            .expect("drawing to the display succeeds");

        rgb.show(&app.led_colors(hue, &readings), LED_BRIGHTNESS);
        hue = hue.wrapping_add(HUE_STEP);

        if poll.is_multiple_of(POLLS_PER_TOGGLE) {
            toggle(&mut led, poll / POLLS_PER_TOGGLE);
        }

        poll = poll.wrapping_add(1);
        delay.delay_ms(POLL_PERIOD_MS);
    }
}

/// Pads that went from untouched to touched since the last poll; updates `held`.
fn presses(
    readings: &[touch::Reading; touch::PAD_COUNT],
    held: &mut [bool; touch::PAD_COUNT],
) -> [bool; touch::PAD_COUNT] {
    core::array::from_fn(|pad| {
        let pressed = readings[pad].touched && !held[pad];
        held[pad] = readings[pad].touched;

        pressed
    })
}

/// Mixes the poll counter and the touch readings' noise into `entropy`.
///
/// The chip has no random number generator; the poll count at the moment of a
/// press and the low bits of the touch readings vary enough to seed a game.
fn stir(entropy: u32, poll: u32, readings: &[touch::Reading; touch::PAD_COUNT]) -> u32 {
    readings
        .iter()
        .filter_map(|reading| reading.raw)
        .fold(entropy ^ poll, |mixed, raw| {
            mixed.rotate_left(5).wrapping_mul(0x9E37_79B9) ^ u32::from(raw)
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
