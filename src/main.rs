//! Firmware for the Arduino MKR `WiFi` 1010 on the MKR `IoT` Carrier Rev2.
//!
//! Shows the five capacitive touch pads' live state on the carrier's round
//! display, cycles the carrier's five RGB LEDs around the colour wheel, and
//! blinks the MKR's orange LED (D6, `PA20`) as a heartbeat.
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

/// Time between touch polls, in milliseconds.
const POLL_PERIOD_MS: u32 = 50;

/// Polls per heartbeat LED toggle: 10 × 50 ms gives a 1 Hz blink.
const POLLS_PER_TOGGLE: u32 = 10;

/// Colour-wheel distance between neighbouring RGB LEDs: a fifth of the wheel each.
const HUE_OFFSETS: [u8; leds::LED_COUNT] = [0, 51, 102, 153, 204];

/// Colour-wheel steps per poll: 256 / 2 × 50 ms cycles the wheel every 6.4 s.
const HUE_STEP: u8 = 2;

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
    ui::draw_frame(&mut screen).expect("drawing to the display succeeds");

    let touch_pins = touch::Pins {
        pad0: pins.pa06,
        pad1: pins.pb02,
        pad2: pins.pb03,
        pad3: pins.pa04,
        pad4: pins.pa05,
    };
    let mut touch = touch::Touch::new(touch_pins, &mut peripherals.pm, &mut clocks);
    let mut rgb = leds::Leds::new(pins.pb11, pins.pb10);
    let mut previous = None;
    let mut poll = 0_u32;
    let mut hue = 0_u8;

    loop {
        let readings = touch.read();
        ui::draw_pads(&mut screen, &readings, previous.as_ref())
            .expect("drawing to the display succeeds");
        previous = Some(readings);

        rgb.show(
            &HUE_OFFSETS.map(|offset| leds::wheel(hue.wrapping_add(offset))),
            LED_BRIGHTNESS,
        );
        hue = hue.wrapping_add(HUE_STEP);

        if poll.is_multiple_of(POLLS_PER_TOGGLE) {
            toggle(&mut led, poll / POLLS_PER_TOGGLE);
        }

        poll = poll.wrapping_add(1);
        delay.delay_ms(POLL_PERIOD_MS);
    }
}

/// Drives `led` high on even `step`s and low on odd ones.
fn toggle(led: &mut impl OutputPin, step: u32) {
    if step.is_multiple_of(2) {
        led.set_high().ok();
    } else {
        led.set_low().ok();
    }
}
