//! Wall-clock milliseconds from the RTC, which counts the 32.768 kHz crystal.

use atsamd_hal::{clock::GenericClockController, pac, rtc::Rtc};

/// RTC input frequency in Hz: the external crystal via clock generator 1.
const RTC_HZ: u32 = 32_768;

/// A millisecond clock that wraps after about 49 days.
///
/// Readings are only ever compared by difference with `wrapping_sub`, so the
/// wrap is harmless; the RTC's own 36-hour wrap is absorbed by counting tick
/// deltas.
pub struct Clock {
    /// The RTC in free-running 32-bit counter mode.
    rtc: Rtc<atsamd_hal::rtc::Count32Mode>,
    /// RTC count at the previous reading.
    last_count: u32,
    /// Crystal ticks elapsed since start, never wrapping in practice.
    ticks: u64,
}

impl Clock {
    /// Routes the 32 kHz clock generator to the RTC and starts counting from zero.
    ///
    /// # Panics
    ///
    /// Panics if the RTC clock is already configured elsewhere.
    pub fn new(rtc: pac::Rtc, pm: &mut pac::Pm, clocks: &mut GenericClockController) -> Self {
        let gclk1 = clocks.gclk1();
        let rtc_clock = clocks.rtc(&gclk1).expect("RTC clock is unused");

        Self {
            rtc: Rtc::count32_mode(rtc, rtc_clock.freq(), pm),
            last_count: 0,
            ticks: 0,
        }
    }

    /// Milliseconds since [`Clock::new`], wrapping at 2³².
    pub fn now_ms(&mut self) -> u32 {
        let count = self.rtc.count32();

        self.ticks += u64::from(count.wrapping_sub(self.last_count));
        self.last_count = count;

        // Truncation to u32 is the documented wrap.
        #[expect(
            clippy::cast_possible_truncation,
            reason = "milliseconds wrap at 2^32 by design"
        )]
        let millis = (self.ticks * 1000 / u64::from(RTC_HZ)) as u32;

        millis
    }
}
