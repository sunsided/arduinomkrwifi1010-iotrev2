//! The MKR `IoT` Carrier Rev2's round 240×240 ST7789 display.
//!
//! The panel hangs off the MKR's main SPI bus (SERCOM1) with its own chip select
//! and data/command line; it has no reset line, and its backlight is switched by D3.
//!
//! | Signal    | MKR pin | SAMD21 |
//! |-----------|---------|--------|
//! | MOSI      | D8      | `PA16` |
//! | SCK       | D9      | `PA17` |
//! | MISO      | D10     | `PA19` |
//! | CS        | D13     | `PB23` |
//! | DC        | D14     | `PB22` |
//! | Backlight | D3      | `PA11` |

use atsamd_hal::{
    clock::GenericClockController,
    ehal::{delay::DelayNs, digital::OutputPin},
    fugit::RateExtU32,
    gpio::{PA11, PA16, PA17, PA19, PB22, PB23, Pin, PushPullOutput, Reset},
    pac::{Pm, Sercom1},
    sercom::spi,
};
use embedded_hal_bus::spi::{ExclusiveDevice, NoDelay};
use mipidsi::{
    Builder, NoResetPin,
    interface::SpiInterface,
    models::ST7789,
    options::{ColorInversion, Orientation, Rotation},
};

/// SPI clock for the panel in Hz: SERCOM's maximum of half the 48 MHz core clock.
const SPI_CLOCK_HZ: u32 = 24_000_000;

/// Visible panel width and height in pixels; the controller's frame buffer is 240×320.
const SIZE_PX: u16 = 240;

/// SERCOM1 pads wired to the panel: MISO, MOSI and SCK.
type SpiPads = spi::PadsFromIds<Sercom1, PA19, PA16, PA17>;

/// SERCOM1 as a full-duplex SPI master with 8-bit words.
type SpiBus = spi::Spi<spi::Config<SpiPads>, spi::Duplex>;

/// The SPI bus owned by the panel alone, with its chip select on `PB23`.
type SpiDevice = ExclusiveDevice<SpiBus, Pin<PB23, PushPullOutput>, NoDelay>;

/// The command/data transport, with data/command select on `PB22`.
type Interface<'buf> = SpiInterface<'buf, SpiDevice, Pin<PB22, PushPullOutput>>;

/// The initialised panel, ready for `embedded-graphics` drawing in `Rgb565`.
///
/// `'buf` is the lifetime of the pixel batching buffer passed to [`init`].
pub type Display<'buf> = mipidsi::Display<Interface<'buf>, ST7789, NoResetPin>;

/// The MCU pins that the carrier wires to the display, still in their reset state.
pub struct Pins {
    /// SPI data out to the panel (D8).
    pub mosi: Pin<PA16, Reset>,
    /// SPI clock (D9).
    pub sck: Pin<PA17, Reset>,
    /// SPI data in (D10); the panel never drives it, but SERCOM1 is set up full-duplex.
    pub miso: Pin<PA19, Reset>,
    /// Panel chip select, active low (D13).
    pub cs: Pin<PB23, Reset>,
    /// Data/command select: low for commands, high for pixel data (D14).
    pub dc: Pin<PB22, Reset>,
    /// Backlight enable, active high (D3).
    pub backlight: Pin<PA11, Reset>,
}

/// Brings up SERCOM1 as SPI, initialises the ST7789 and switches the backlight on.
///
/// `buffer` batches pixels into larger SPI writes; 512 bytes is plenty.
///
/// # Panics
///
/// Panics if the SERCOM1 clock is already taken or the panel fails to initialise.
pub fn init<'buf>(
    pins: Pins,
    sercom: Sercom1,
    pm: &mut Pm,
    clocks: &mut GenericClockController,
    buffer: &'buf mut [u8],
    delay: &mut impl DelayNs,
) -> Display<'buf> {
    let bus = spi_bus(pins.mosi, pins.sck, pins.miso, sercom, pm, clocks);
    let device = ExclusiveDevice::new_no_delay(bus, pins.cs.into_push_pull_output())
        .expect("chip select is infallible");
    let interface = SpiInterface::new(device, pins.dc.into_push_pull_output(), buffer);

    let display = Builder::new(ST7789, interface)
        .display_size(SIZE_PX, SIZE_PX)
        .invert_colors(ColorInversion::Inverted)
        .orientation(Orientation::new().rotate(Rotation::Deg0))
        .init(delay)
        .expect("ST7789 initialises");

    // The pin keeps driving high after the handle is dropped; nothing switches it off again.
    pins.backlight.into_push_pull_output().set_high().ok();

    display
}

/// Configures SERCOM1 as an SPI master in mode 0 at [`SPI_CLOCK_HZ`].
///
/// # Panics
///
/// Panics if the SERCOM1 core clock was already configured elsewhere.
fn spi_bus(
    mosi: Pin<PA16, Reset>,
    sck: Pin<PA17, Reset>,
    miso: Pin<PA19, Reset>,
    sercom: Sercom1,
    pm: &mut Pm,
    clocks: &mut GenericClockController,
) -> SpiBus {
    let gclk0 = clocks.gclk0();
    let core_clock = clocks
        .sercom1_core(&gclk0)
        .expect("SERCOM1 clock is unused");
    let pads = spi::Pads::default().data_in(miso).data_out(mosi).sclk(sck);

    spi::Config::new(pm, sercom, pads, core_clock.freq())
        .baud(SPI_CLOCK_HZ.Hz())
        .spi_mode(spi::MODE_0)
        .enable()
}
