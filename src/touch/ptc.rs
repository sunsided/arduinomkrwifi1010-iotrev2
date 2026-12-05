//! Register-level driver for the SAMD21 Peripheral Touch Controller (PTC).
//!
//! Microchip documents the PTC only through its closed-source QTouch library, so
//! neither the PAC nor the HAL covers it. The register map and the start-up and
//! conversion sequences follow Adafruit's reverse-engineered FreeTouch library
//! (MIT, <https://github.com/adafruit/Adafruit_FreeTouch>), which in turn mirrors
//! what QTouch writes.
//!
//! The controller measures self-capacitance on one Y line at a time:
//! [`Ptc::measure`] selects the line, starts a conversion and polls until it
//! finishes.

use core::ptr;

/// Base address of the PTC register block.
const PTC_BASE: usize = 0x4200_4C00;

/// Address of `GCLK.STATUS`, whose bit 7 is set while a GCLK write synchronises.
const GCLK_STATUS: usize = 0x4000_0C01;

/// Address of the 16-bit `GCLK.CLKCTRL` register, which routes generators to peripherals.
const GCLK_CLKCTRL: usize = 0x4000_0C02;

/// `GCLK.CLKCTRL.ID` of the PTC peripheral channel.
const GCLK_ID_PTC: u16 = 34;

/// `GCLK.CLKCTRL.GEN` field position.
const GCLK_GEN_SHIFT: u16 = 8;

/// `GCLK.CLKCTRL.CLKEN` bit.
const GCLK_CLKEN: u16 = 1 << 14;

/// `GCLK.STATUS.SYNCBUSY` bit.
const GCLK_SYNCBUSY: u8 = 1 << 7;

/// Polls of `CONVCTRL.CONVERT` before a conversion is declared stuck.
///
/// A conversion takes well under a millisecond; this bound only guards against
/// a missing PTC clock hanging the firmware.
const CONVERSION_TIMEOUT_POLLS: u32 = 100_000;

/// `CTRLA.ENABLE` bit.
const CTRLA_ENABLE: u8 = 1 << 1;

/// `CTRLA.RUNINSTANDBY` bit.
const CTRLA_RUNINSTANDBY: u8 = 1 << 2;

/// `CTRLB.SYNCFLAG` bit, set while a register write synchronises.
const CTRLB_SYNCFLAG: u8 = 1 << 7;

/// `CTRLC.INIT` bit.
const CTRLC_INIT: u8 = 1 << 0;

/// End-of-conversion bit in the interrupt registers.
const INT_EOC: u8 = 1 << 0;

/// Window-comparator bit in the interrupt registers.
const INT_WCO: u8 = 1 << 1;

/// `FREQCTRL.SAMPLEDELAY` field mask.
const FREQCTRL_SAMPLEDELAY: u8 = 0x0F;

/// `FREQCTRL.FREQSPREADEN` bit.
const FREQCTRL_FREQSPREADEN: u8 = 1 << 4;

/// Undocumented `FREQCTRL` bits 5–6 that FreeTouch clears at start-up.
const FREQCTRL_UNKNOWN: u8 = 0x60;

/// Low nibble of the undocumented prescaler register, cleared at start-up.
const PRESCALER_LOW: u8 = 0x0F;

/// `CONVCTRL.ADCACCUM` field mask: log2 of the number of accumulated samples.
const CONVCTRL_ADCACCUM: u8 = 0x07;

/// `CONVCTRL.CONVERT` bit: write 1 to start, reads 0 once finished.
const CONVCTRL_CONVERT: u8 = 1 << 7;

/// Mask of the 6-bit capacitor fields (`COMPCAPH`, `INTCAP`).
const CAP_FIELD: u8 = 0x3F;

/// `SERRES.RESISTOR` field mask.
const SERRES_RESISTOR: u8 = 0x03;

/// `BURSTMODE` value QTouch and FreeTouch use for single conversions.
const BURSTMODE_DEFAULT: u8 = 0xA4;

/// Byte offsets of the PTC registers from [`PTC_BASE`].
#[derive(Clone, Copy)]
#[repr(usize)]
enum Reg {
    /// Enable and run-in-standby control.
    CtrlA = 0x00,
    /// Holds the synchronisation flag.
    CtrlB = 0x01,
    /// Undocumented; FreeTouch reads it as a prescaler and clears its low bits.
    Prescaler = 0x04,
    /// Holds the init bit.
    CtrlC = 0x05,
    /// Write 1 to disable an interrupt.
    IntDisable = 0x08,
    /// Interrupt flags, write 1 to clear.
    IntFlags = 0x0A,
    /// Sample delay and frequency spreading.
    FreqCtrl = 0x0C,
    /// Oversampling and conversion start.
    ConvCtrl = 0x0D,
    /// Y lines 0–7 measured by the next conversion.
    YSelectL = 0x10,
    /// Y lines 8–15 measured by the next conversion.
    YSelectH = 0x11,
    /// Y lines 0–7 connected to the PTC.
    YEnableL = 0x14,
    /// Y lines 8–15 connected to the PTC.
    YEnableH = 0x15,
    /// Compensation capacitor, low 8 bits.
    CompCapL = 0x18,
    /// Compensation capacitor, high 6 bits.
    CompCapH = 0x19,
    /// Integration capacitor, 6 bits.
    IntCap = 0x1A,
    /// Series resistor selection.
    SerRes = 0x1B,
    /// 16-bit conversion result.
    Result = 0x1C,
    /// Burst mode configuration.
    BurstMode = 0x20,
}

/// Number of samples accumulated per conversion.
#[derive(Clone, Copy)]
#[repr(u8)]
pub enum Oversample {
    /// 4 samples; FreeTouch's default.
    X4 = 2,
}

/// Series resistor between pin and sensor, trading sensitivity for noise immunity.
#[derive(Clone, Copy)]
#[repr(u8)]
pub enum SeriesResistor {
    /// No resistor; FreeTouch's default.
    None = 0,
}

/// Analogue settings applied before each conversion.
#[derive(Clone, Copy)]
pub struct Config {
    /// Samples accumulated per conversion; [`Ptc::measure`] divides them back out.
    pub oversample: Oversample,
    /// Series resistor selection.
    pub resistor: SeriesResistor,
    /// Compensation capacitor code, 14 bits; a larger code offsets more pad capacitance.
    pub compcap: u16,
    /// Integration capacitor code, 6 bits.
    pub intcap: u8,
}

impl Default for Config {
    /// FreeTouch's defaults, except for the maximum compensation capacitor.
    ///
    /// The carrier's pads saturate the result (~1015 of 1023) at FreeTouch's
    /// 0x2000 (~13.5 pF); a sweep on hardware showed every pad reads best, at
    /// 550–860 untouched, with the full 0x3FFF (~31.5 pF) and intcap 0x3F.
    fn default() -> Self {
        Self {
            oversample: Oversample::X4,
            resistor: SeriesResistor::None,
            compcap: 0x3FFF,
            intcap: 0x3F,
        }
    }
}

/// The started PTC with its Y lines enabled.
///
/// Only one exists: [`super::Touch`] creates it once and owns the pins it measures.
pub struct Ptc {
    /// Settings applied before every conversion.
    config: Config,
}

impl Ptc {
    /// Routes clock generator `generator` to the PTC, then starts it with `ylines` enabled.
    ///
    /// The PTC's APB clock must already be on, the generator running at a few MHz,
    /// and each Y line's pin muxed to peripheral function B.
    pub fn start(generator: u8, ylines: &[u8], config: Config) -> Self {
        route_clock(generator);
        reset_defaults();
        enable_ylines(ylines);
        set_bits(Reg::CtrlA, CTRLA_ENABLE);

        Self { config }
    }

    /// Measures Y line `yline` once and returns the per-sample result, 0–1023.
    ///
    /// Larger values mean more capacitance, so a touch raises the reading.
    /// Returns `None` if the conversion never finishes.
    pub fn measure(&mut self, yline: u8) -> Option<u16> {
        self.prepare(yline);
        set_bits(Reg::ConvCtrl, CONVCTRL_CONVERT);

        wait_for_conversion()?;
        sync();

        Some(read_result() >> (self.config.oversample as u8))
    }

    /// Clears stale flags and loads the line selection and analogue settings.
    fn prepare(&self, yline: u8) {
        set_bits(Reg::CtrlA, CTRLA_RUNINSTANDBY | CTRLA_ENABLE);
        set_bits(Reg::IntDisable, INT_WCO);
        set_bits(Reg::IntFlags, INT_WCO);
        set_bits(Reg::IntFlags, INT_EOC);

        let (low, high) = yline_masks(yline);
        write(Reg::YSelectL, low);
        write(Reg::YSelectH, high);
        sync();

        self.load_analogue_settings();
    }

    /// Writes resistor, oversampling, capacitor and burst settings from [`Config`].
    fn load_analogue_settings(&self) {
        let [compcap_low, compcap_high] = self.config.compcap.to_le_bytes();

        write_field(Reg::SerRes, SERRES_RESISTOR, self.config.resistor as u8);
        write_field(
            Reg::ConvCtrl,
            CONVCTRL_ADCACCUM,
            self.config.oversample as u8,
        );
        clear_bits(Reg::FreqCtrl, FREQCTRL_FREQSPREADEN | FREQCTRL_SAMPLEDELAY);
        write(Reg::CompCapL, compcap_low);
        write_field(Reg::CompCapH, CAP_FIELD, compcap_high);
        write_field(Reg::IntCap, CAP_FIELD, self.config.intcap);
        write(Reg::BurstMode, BURSTMODE_DEFAULT);
    }
}

/// Splits a Y line number into its `*L` and `*H` register bit masks.
fn yline_masks(yline: u8) -> (u8, u8) {
    if yline < 8 {
        (1 << yline, 0)
    } else {
        (0, 1 << (yline - 8))
    }
}

/// Disables the PTC and puts it in the state FreeTouch and QTouch start from.
fn reset_defaults() {
    clear_bits(Reg::CtrlA, CTRLA_ENABLE);
    clear_bits(Reg::Prescaler, PRESCALER_LOW);
    clear_bits(
        Reg::FreqCtrl,
        FREQCTRL_UNKNOWN | FREQCTRL_FREQSPREADEN | FREQCTRL_SAMPLEDELAY,
    );
    set_bits(Reg::CtrlC, CTRLC_INIT);
    set_bits(Reg::CtrlA, CTRLA_RUNINSTANDBY);
    set_bits(Reg::IntDisable, INT_WCO | INT_EOC);
}

/// Connects every line in `ylines` to the PTC.
fn enable_ylines(ylines: &[u8]) {
    for &yline in ylines {
        let (low, high) = yline_masks(yline);
        set_bits(Reg::YEnableL, low);
        set_bits(Reg::YEnableH, high);
    }
}

/// Polls `CONVCTRL.CONVERT` until the conversion finishes; `None` on timeout.
fn wait_for_conversion() -> Option<()> {
    (0..CONVERSION_TIMEOUT_POLLS)
        .any(|_| read(Reg::ConvCtrl) & CONVCTRL_CONVERT == 0)
        .then_some(())
}

/// Sets `bits` in `reg` and waits for the write to synchronise.
fn set_bits(reg: Reg, bits: u8) {
    write(reg, read(reg) | bits);
}

/// Clears `bits` in `reg` and waits for the write to synchronise.
fn clear_bits(reg: Reg, bits: u8) {
    write(reg, read(reg) & !bits);
}

/// Replaces the bits under `mask` in `reg` with `value`.
fn write_field(reg: Reg, mask: u8, value: u8) {
    write(reg, (read(reg) & !mask) | (value & mask));
}

/// Writes `value` to `reg` and waits for it to synchronise.
fn write(reg: Reg, value: u8) {
    write_volatile_u8(PTC_BASE + reg as usize, value);
    sync();
}

/// Reads `reg`.
fn read(reg: Reg) -> u8 {
    read_volatile_u8(PTC_BASE + reg as usize)
}

/// Waits until `CTRLB.SYNCFLAG` clears, i.e. the last write reached the PTC clock domain.
fn sync() {
    while read(Reg::CtrlB) & CTRLB_SYNCFLAG != 0 {}
}

/// Reads the 16-bit `RESULT` register.
#[expect(
    unsafe_code,
    reason = "the PTC is absent from the PAC, so its registers are reached by address"
)]
fn read_result() -> u16 {
    // SAFETY: `PTC_BASE + Result` is the 2-byte-aligned, always-mapped PTC RESULT register; reading has no side effects.
    unsafe { ptr::read_volatile((PTC_BASE + Reg::Result as usize) as *const u16) }
}

/// Points the PTC's generic clock channel at `generator` and enables it.
///
/// Writes `GCLK.CLKCTRL` directly: the HAL's clock controller has no PTC channel.
/// The write selects and configures the PTC channel in one step, so no other
/// channel's settings change.
#[expect(
    unsafe_code,
    reason = "the HAL's clock controller has no PTC channel, so GCLK.CLKCTRL is written by address"
)]
fn route_clock(generator: u8) {
    let value = GCLK_ID_PTC | (u16::from(generator) << GCLK_GEN_SHIFT) | GCLK_CLKEN;

    // SAFETY: GCLK.CLKCTRL is an always-mapped, 2-byte-aligned register; this single write only affects channel 34 (PTC).
    unsafe { ptr::write_volatile(GCLK_CLKCTRL as *mut u16, value) };

    while read_volatile_u8(GCLK_STATUS) & GCLK_SYNCBUSY != 0 {}
}

/// Volatile byte read from a fixed peripheral address.
///
/// Callers pass only the PTC and GCLK register addresses defined in this module.
#[expect(
    unsafe_code,
    reason = "peripheral registers outside the PAC are reached by address"
)]
fn read_volatile_u8(address: usize) -> u8 {
    // SAFETY: callers pass only always-mapped PTC/GCLK register addresses; byte reads of them have no side effects.
    unsafe { ptr::read_volatile(address as *const u8) }
}

/// Volatile byte write to a fixed peripheral address.
///
/// Callers pass only the PTC register addresses defined in this module, which
/// no other code in the firmware touches.
#[expect(
    unsafe_code,
    reason = "peripheral registers outside the PAC are reached by address"
)]
fn write_volatile_u8(address: usize, value: u8) {
    // SAFETY: callers pass only always-mapped PTC register addresses, owned solely by the single `Ptc`.
    unsafe { ptr::write_volatile(address as *mut u8, value) };
}
