//! Mastermind rules and state, free of any hardware.
//!
//! The player guesses a hidden code of [`PEGS`] coloured pegs, drawn from four
//! colours with repeats allowed, in at most [`MAX_GUESSES`] tries. After each
//! guess they learn how many pegs are the right colour in the right place
//! (`exact`) and how many more are the right colour in the wrong place
//! (`partial`).
//!
//! ```mermaid
//! stateDiagram-v2
//!     [*] --> Ready
//!     Ready --> Playing: any press (seeds the code)
//!     Playing --> Won: exact == PEGS
//!     Playing --> Lost: MAX_GUESSES used
//!     Won --> Playing: confirm (new code)
//!     Lost --> Playing: confirm (new code)
//! ```

use heapless::Vec;

/// Pegs in the code and in every guess.
pub const PEGS: usize = 4;

/// Guesses allowed before the code is revealed.
pub const MAX_GUESSES: usize = 10;

/// A peg colour. The discriminants index colour tallies in [`score`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Color {
    /// First colour of the left pair.
    Red = 0,
    /// Second colour of the left pair.
    Yellow = 1,
    /// First colour of the right pair.
    Blue = 2,
    /// Second colour of the right pair.
    Green = 3,
}

/// Number of distinct [`Color`]s.
const COLOR_COUNT: usize = 4;

/// Every [`Color`], indexed by discriminant.
const COLORS: [Color; COLOR_COUNT] = [Color::Red, Color::Yellow, Color::Blue, Color::Green];

/// A player input, one per touch pad.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    /// Set the selected peg to red, or toggle it between red and yellow.
    ToggleLeftPair,
    /// Set the selected peg to blue, or toggle it between blue and green.
    ToggleRightPair,
    /// Move the cursor one peg left, wrapping from the first to the last.
    CursorLeft,
    /// Move the cursor one peg right, wrapping from the last to the first.
    CursorRight,
    /// Submit the guess, or start a new game once one has ended.
    Confirm,
}

/// How close a guess came to the code.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Feedback {
    /// Pegs of the right colour in the right place.
    pub exact: u8,
    /// Further pegs of a right colour in the wrong place.
    pub partial: u8,
}

/// A submitted guess and its score.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Guess {
    /// The guessed pegs, left to right.
    pub pegs: [Color; PEGS],
    /// The guess's score against the code.
    pub feedback: Feedback,
}

/// Where the game stands.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    /// Waiting for the first press, whose timing seeds the code.
    Ready,
    /// Guessing.
    Playing,
    /// The last guess matched the code.
    Won,
    /// All guesses are used up; the code is revealed.
    Lost,
}

/// One game of Mastermind.
pub struct Game {
    /// The hidden code; meaningless while [`Phase::Ready`].
    secret: [Color; PEGS],
    /// Submitted guesses, oldest first.
    history: Vec<Guess, MAX_GUESSES>,
    /// The guess being composed; `None` for pegs not yet set.
    current: [Option<Color>; PEGS],
    /// Index of the selected peg in `current`, always below [`PEGS`].
    cursor: usize,
    /// Where the game stands.
    phase: Phase,
}

impl Game {
    /// A game waiting for its first press.
    pub fn new() -> Self {
        Self {
            secret: [Color::Red; PEGS],
            history: Vec::new(),
            current: [None; PEGS],
            cursor: 0,
            phase: Phase::Ready,
        }
    }

    /// Applies one player input; `entropy` seeds the code whenever a new one is drawn.
    ///
    /// Returns whether anything visible changed.
    pub fn apply(&mut self, action: Action, entropy: u32) -> bool {
        match self.phase {
            Phase::Ready => {
                self.restart(entropy);
                true
            }
            Phase::Won | Phase::Lost => {
                let restart = action == Action::Confirm;
                if restart {
                    self.restart(entropy);
                }

                restart
            }
            Phase::Playing => self.play(action),
        }
    }

    /// Where the game stands.
    pub fn phase(&self) -> Phase {
        self.phase
    }

    /// Submitted guesses, oldest first.
    pub fn history(&self) -> &[Guess] {
        &self.history
    }

    /// The guess being composed; `None` for pegs not yet set.
    pub fn current(&self) -> [Option<Color>; PEGS] {
        self.current
    }

    /// Index of the selected peg.
    pub fn cursor(&self) -> usize {
        self.cursor
    }

    /// The hidden code; show it only once the game is [`Phase::Lost`].
    pub fn secret(&self) -> [Color; PEGS] {
        self.secret
    }

    /// Handles an input while guessing. Returns whether anything changed.
    fn play(&mut self, action: Action) -> bool {
        match action {
            Action::ToggleLeftPair => self.toggle(Color::Red, Color::Yellow),
            Action::ToggleRightPair => self.toggle(Color::Blue, Color::Green),
            Action::CursorLeft => self.cursor = (self.cursor + PEGS - 1) % PEGS,
            Action::CursorRight => self.cursor = (self.cursor + 1) % PEGS,
            Action::Confirm => return self.submit(),
        }

        true
    }

    /// Sets the selected peg to `first`, or to `second` if it already is `first`.
    fn toggle(&mut self, first: Color, second: Color) {
        let peg = &mut self.current[self.cursor];
        *peg = Some(if *peg == Some(first) { second } else { first });
    }

    /// Scores the current guess if every peg is set, and ends the game on a
    /// win or on the last guess. Returns whether the guess was accepted.
    fn submit(&mut self) -> bool {
        let Some(pegs) = complete(self.current) else {
            return false;
        };
        let feedback = score(self.secret, pegs);

        // `history` holds MAX_GUESSES and the game ends when it is full, so this push always fits.
        let _ = self.history.push(Guess { pegs, feedback });
        self.current = [None; PEGS];
        self.cursor = 0;
        self.phase = if usize::from(feedback.exact) == PEGS {
            Phase::Won
        } else if self.history.is_full() {
            Phase::Lost
        } else {
            Phase::Playing
        };

        true
    }

    /// Clears the board and draws a new code from `entropy`.
    fn restart(&mut self, entropy: u32) {
        let mut rng = XorShift::new(entropy);

        self.secret = core::array::from_fn(|_| COLORS[rng.below(COLOR_COUNT)]);
        self.history.clear();
        self.current = [None; PEGS];
        self.cursor = 0;
        self.phase = Phase::Playing;
    }
}

/// The guess as plain colours, or `None` while any peg is unset.
fn complete(current: [Option<Color>; PEGS]) -> Option<[Color; PEGS]> {
    let mut pegs = [Color::Red; PEGS];

    for (peg, slot) in pegs.iter_mut().zip(current) {
        *peg = slot?;
    }

    Some(pegs)
}

/// Scores `guess` against `secret` by the standard Mastermind rules.
///
/// Exact matches are counted first; the remaining pegs of each colour then
/// pair up between code and guess as partial matches.
pub const fn score(secret: [Color; PEGS], guess: [Color; PEGS]) -> Feedback {
    let mut exact = 0;
    let mut secret_left = [0_u8; COLOR_COUNT];
    let mut guess_left = [0_u8; COLOR_COUNT];
    let mut peg = 0;

    while peg < PEGS {
        if secret[peg] as u8 == guess[peg] as u8 {
            exact += 1;
        } else {
            secret_left[secret[peg] as usize] += 1;
            guess_left[guess[peg] as usize] += 1;
        }

        peg += 1;
    }

    let mut partial = 0;
    let mut color = 0;

    while color < COLOR_COUNT {
        partial += if secret_left[color] < guess_left[color] {
            secret_left[color]
        } else {
            guess_left[color]
        };
        color += 1;
    }

    Feedback { exact, partial }
}

// Self-check of the scoring rules, evaluated at compile time.
const _: () = {
    use Color::{Blue as B, Green as G, Red as R, Yellow as Y};

    let all_exact = score([R, R, B, B], [R, R, B, B]);
    assert!(all_exact.exact == 4 && all_exact.partial == 0);
    let all_partial = score([R, Y, B, G], [G, B, Y, R]);
    assert!(all_partial.exact == 0 && all_partial.partial == 4);
    let mixed = score([R, R, Y, Y], [R, Y, R, Y]);
    assert!(mixed.exact == 2 && mixed.partial == 2);
    let repeats_count_once = score([R, R, R, R], [R, Y, Y, Y]);
    assert!(repeats_count_once.exact == 1 && repeats_count_once.partial == 0);
    let extra_guess_repeat = score([R, Y, B, B], [B, B, B, R]);
    assert!(extra_guess_repeat.exact == 1 && extra_guess_repeat.partial == 2);
};

/// Xorshift32 pseudo-random generator; plenty for drawing a game code.
struct XorShift(u32);

impl XorShift {
    /// Seeds the generator; a zero seed, which would stick at zero, is replaced.
    fn new(seed: u32) -> Self {
        Self(if seed == 0 { 0x9E37_79B9 } else { seed })
    }

    /// A value below `bound`, which must be non-zero and well below 2³².
    fn below(&mut self, bound: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;

        // u32 always fits usize on this 32-bit target.
        usize::try_from(self.0).unwrap_or(0) % bound
    }
}
