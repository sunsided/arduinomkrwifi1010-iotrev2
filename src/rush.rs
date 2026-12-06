//! Color Rush: press the pad whose LED shows the colour on screen, against the clock.
//!
//! Every pad's LED shows one of five colours and the display shows a target
//! colour. A correct press scores a point and buys back some time, a wrong
//! press costs time, and every [`SWAP_EVERY`] correct presses the colours
//! move to different pads. The round ends when the clock reaches zero; the
//! best score is kept until reset.
//!
//! Time is passed in by the caller as a wrapping millisecond count, so the
//! rules stay free of hardware.
//!
//! ```mermaid
//! stateDiagram-v2
//!     [*] --> Ready
//!     Ready --> Playing: start
//!     Playing --> Playing: press (score or penalty)
//!     Playing --> Over: clock reaches zero
//!     Over --> Playing: start, after the lockout
//! ```

pub mod screen;

use crate::rng::XorShift;

/// Number of pads, each showing one colour.
pub const PADS: usize = 5;

/// Time on the clock at the start of a round, and its ceiling, in milliseconds.
pub const ROUND_MS: u32 = 10_000;

/// Time a wrong press costs, in milliseconds.
const PENALTY_MS: u32 = 1_000;

/// Bonus for the first correct press, in milliseconds.
const BONUS_START_MS: u32 = 1_500;

/// How much the bonus shrinks per point scored, in milliseconds.
const BONUS_DECAY_MS: u32 = 25;

/// Smallest bonus a correct press ever earns, in milliseconds.
const BONUS_FLOOR_MS: u32 = 400;

/// Correct presses between colour shuffles.
const SWAP_EVERY: u32 = 3;

/// Time after a round ends during which presses cannot start the next one, in milliseconds.
const RESTART_LOCKOUT_MS: u32 = 1_000;

/// A colour shown on a pad's LED and as the target on screen.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shade {
    /// Red.
    Red,
    /// Green.
    Green,
    /// Blue.
    Blue,
    /// Yellow.
    Yellow,
    /// Magenta.
    Magenta,
}

/// The five colours, one per pad.
const SHADES: [Shade; PADS] = [
    Shade::Red,
    Shade::Green,
    Shade::Blue,
    Shade::Yellow,
    Shade::Magenta,
];

/// Where the round stands.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    /// No round has been played yet.
    Ready,
    /// The clock is running.
    Playing,
    /// The clock ran out.
    Over,
}

/// One Color Rush session: the current round plus the best score so far.
pub struct Game {
    /// Where the round stands.
    phase: Phase,
    /// The colour on each pad's LED, indexed by pad number.
    assignment: [Shade; PADS],
    /// The colour on screen the player must find.
    target: Shade,
    /// Correct presses this round.
    score: u32,
    /// Highest score of any finished round since reset.
    best: u32,
    /// Clock reading at which the round ends; moved by bonuses and penalties.
    deadline: u32,
    /// Clock reading at which the last round ended.
    ended_at: u32,
    /// Source of shuffles and targets.
    rng: XorShift,
}

impl Game {
    /// A session waiting for its first round.
    pub fn new() -> Self {
        Self {
            phase: Phase::Ready,
            assignment: SHADES,
            target: Shade::Red,
            score: 0,
            best: 0,
            deadline: 0,
            ended_at: 0,
            rng: XorShift::new(1),
        }
    }

    /// Starts a round at clock reading `now`, with colours drawn from `entropy`.
    pub fn start(&mut self, now: u32, entropy: u32) {
        self.rng = XorShift::new(entropy);
        self.rng.shuffle(&mut self.assignment);
        self.target = self.assignment[self.rng.below(PADS)];
        self.score = 0;
        self.deadline = now.wrapping_add(ROUND_MS);
        self.phase = Phase::Playing;
    }

    /// Handles a press on pad `pad` at clock reading `now`. Returns whether anything changed.
    pub fn press(&mut self, pad: usize, now: u32) -> bool {
        if self.phase != Phase::Playing {
            return false;
        }

        if self.assignment[pad] == self.target {
            self.score_point(now);
        } else {
            self.deadline = now.wrapping_add(self.remaining_ms(now).saturating_sub(PENALTY_MS));
        }

        true
    }

    /// Ends the round once the clock has run out. Returns whether it just ended.
    pub fn tick(&mut self, now: u32) -> bool {
        let expired = self.phase == Phase::Playing && self.remaining_ms(now) == 0;

        if expired {
            self.phase = Phase::Over;
            self.ended_at = now;
            self.best = self.best.max(self.score);
        }

        expired
    }

    /// Whether a finished round's lockout has passed, so a press may start the next one.
    pub fn can_restart(&self, now: u32) -> bool {
        self.phase == Phase::Over && now.wrapping_sub(self.ended_at) >= RESTART_LOCKOUT_MS
    }

    /// Milliseconds left on the clock at `now`; 0 once it has run out.
    pub fn remaining_ms(&self, now: u32) -> u32 {
        let left = self.deadline.wrapping_sub(now);

        // Readings past the deadline wrap to huge values; anything beyond a full round means "expired".
        if left > ROUND_MS { 0 } else { left }
    }

    /// Where the round stands.
    pub fn phase(&self) -> Phase {
        self.phase
    }

    /// The colour on each pad's LED, indexed by pad number.
    pub fn assignment(&self) -> [Shade; PADS] {
        self.assignment
    }

    /// The colour the player must find.
    pub fn target(&self) -> Shade {
        self.target
    }

    /// Correct presses this round.
    pub fn score(&self) -> u32 {
        self.score
    }

    /// Best score since reset.
    pub fn best(&self) -> u32 {
        self.best
    }

    /// Counts a correct press: adds the bonus, shuffles every [`SWAP_EVERY`]
    /// points, and picks a new target different from the last.
    fn score_point(&mut self, now: u32) {
        let bonus = bonus_ms(self.score);

        self.score += 1;
        self.deadline = now.wrapping_add((self.remaining_ms(now) + bonus).min(ROUND_MS));

        if self.score.is_multiple_of(SWAP_EVERY) {
            self.rng.shuffle(&mut self.assignment);
        }

        let previous = self.target;
        while self.target == previous {
            self.target = SHADES[self.rng.below(PADS)];
        }
    }
}

/// The time a correct press earns when `score` points are already on the board.
const fn bonus_ms(score: u32) -> u32 {
    let shrunk = BONUS_START_MS.saturating_sub(score.saturating_mul(BONUS_DECAY_MS));

    if shrunk > BONUS_FLOOR_MS {
        shrunk
    } else {
        BONUS_FLOOR_MS
    }
}

// Self-check of the bonus curve, evaluated at compile time.
const _: () = {
    assert!(bonus_ms(0) == 1_500);
    assert!(bonus_ms(20) == 1_000);
    assert!(bonus_ms(44) == 400);
    assert!(bonus_ms(1_000) == 400);
};
