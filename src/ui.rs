//! The Mastermind screen on the round display.
//!
//! ```text
//!          Guess 3/10           status line
//!      ● ● ● ●   ∙∙            last five guesses, with feedback:
//!      ● ● ● ●   ∙∙            white = exact, grey = partial
//!      ────────────
//!      ○ ● ○ ○                  guess being composed
//!        ▔                      cursor under the selected peg
//! ```
//!
//! The screen is redrawn only after an input changes the game. Each region is
//! blanked and redrawn in turn, so a redraw costs a few tens of milliseconds.

use core::fmt::Write;

use embedded_graphics::{
    mono_font::{MonoTextStyle, ascii::FONT_10X20},
    pixelcolor::Rgb565,
    prelude::*,
    primitives::{Circle, Line, PrimitiveStyle, Rectangle},
    text::{Alignment, Text},
};
use heapless::String;

use crate::game::{Color, Feedback, Game, MAX_GUESSES, PEGS, Phase};

/// Guesses shown at once; older ones scroll off the top.
const VISIBLE_GUESSES: usize = 5;

/// Baseline of the status line, in pixels from the top.
const STATUS_BASELINE: i32 = 38;

/// Centre of the first history row, in pixels from the top.
const FIRST_ROW_Y: i32 = 58;

/// Vertical distance between history rows, in pixels.
const ROW_PITCH: i32 = 22;

/// Height of the divider between history and the current guess, in pixels from the top.
const DIVIDER_Y: i32 = 168;

/// Centre of the current-guess row, in pixels from the top.
const CURRENT_Y: i32 = 186;

/// Centre of the first peg column, in pixels from the left.
const FIRST_PEG_X: i32 = 66;

/// Horizontal distance between peg columns, in pixels.
const PEG_PITCH: i32 = 24;

/// Peg diameter, in pixels.
const PEG_DIAMETER: u32 = 18;

/// Left edge of the feedback dots' 2×2 block, in pixels.
const FEEDBACK_X: i32 = 166;

/// Spacing of the feedback dots within their block, in pixels.
const FEEDBACK_PITCH: i32 = 9;

/// Feedback dot diameter, in pixels.
const FEEDBACK_DIAMETER: u32 = 7;

/// Screen background.
const BACKGROUND: Rgb565 = Rgb565::BLACK;

/// Text, cursor and exact-match feedback colour.
const INK: Rgb565 = Rgb565::WHITE;

/// Unset pegs, the divider and empty feedback dots.
const MUTED: Rgb565 = Rgb565::CSS_DIM_GRAY;

/// Partial-match feedback colour.
const PARTIAL: Rgb565 = Rgb565::CSS_SILVER;

/// Redraws the whole screen from `game`.
///
/// # Errors
///
/// Returns the display's error if any SPI transfer fails.
pub fn draw<D: DrawTarget<Color = Rgb565>>(target: &mut D, game: &Game) -> Result<(), D::Error> {
    draw_status(target, game)?;
    draw_history(target, game)?;
    Line::new(
        Point::new(FIRST_PEG_X - 16, DIVIDER_Y),
        Point::new(FEEDBACK_X + 20, DIVIDER_Y),
    )
    .into_styled(PrimitiveStyle::with_stroke(MUTED, 1))
    .draw(target)?;
    draw_current(target, game)?;

    Ok(())
}

/// Draws the status line: a prompt, the guess count, or the result.
fn draw_status<D: DrawTarget<Color = Rgb565>>(target: &mut D, game: &Game) -> Result<(), D::Error> {
    let mut text: String<16> = String::new();
    let guesses = game.history().len();

    // Every message fits the 16-byte buffer, so formatting cannot fail.
    let _ = match game.phase() {
        Phase::Ready => write!(text, "Touch to start"),
        Phase::Playing => write!(text, "Guess {}/{MAX_GUESSES}", guesses + 1),
        Phase::Won => write!(text, "Solved in {guesses}!"),
        Phase::Lost => write!(text, "Code was:"),
    };

    blank(
        target,
        Rectangle::new(Point::new(40, STATUS_BASELINE - 16), Size::new(160, 22)),
    )?;
    Text::with_alignment(
        &text,
        Point::new(120, STATUS_BASELINE),
        MonoTextStyle::new(&FONT_10X20, INK),
        Alignment::Center,
    )
    .draw(target)?;

    Ok(())
}

/// Draws the most recent [`VISIBLE_GUESSES`] guesses with their feedback.
fn draw_history<D: DrawTarget<Color = Rgb565>>(
    target: &mut D,
    game: &Game,
) -> Result<(), D::Error> {
    let history = game.history();
    let shown = &history[history.len().saturating_sub(VISIBLE_GUESSES)..];

    blank(
        target,
        Rectangle::new(Point::new(40, FIRST_ROW_Y - 12), Size::new(160, 112)),
    )?;

    for (row, guess) in (0..).zip(shown) {
        let y = FIRST_ROW_Y + ROW_PITCH * row;

        draw_pegs(target, y, guess.pegs.map(Some))?;
        draw_feedback(target, y, guess.feedback)?;
    }

    Ok(())
}

/// Draws the guess being composed with its cursor, or the code once the game is lost.
fn draw_current<D: DrawTarget<Color = Rgb565>>(
    target: &mut D,
    game: &Game,
) -> Result<(), D::Error> {
    blank(
        target,
        Rectangle::new(Point::new(40, CURRENT_Y - 12), Size::new(160, 30)),
    )?;

    match game.phase() {
        Phase::Playing => {
            draw_pegs(target, CURRENT_Y, game.current())?;
            draw_cursor(target, game.cursor())
        }
        Phase::Lost => draw_pegs(target, CURRENT_Y, game.secret().map(Some)),
        Phase::Ready | Phase::Won => Ok(()),
    }
}

/// Draws a row of pegs centred on `y`; unset pegs are grey outlines.
fn draw_pegs<D: DrawTarget<Color = Rgb565>>(
    target: &mut D,
    y: i32,
    pegs: [Option<Color>; PEGS],
) -> Result<(), D::Error> {
    for (column, peg) in (0..).zip(pegs) {
        let style = match peg {
            Some(color) => PrimitiveStyle::with_fill(peg_color(color)),
            None => PrimitiveStyle::with_stroke(MUTED, 2),
        };

        Circle::with_center(
            Point::new(FIRST_PEG_X + PEG_PITCH * column, y),
            PEG_DIAMETER,
        )
        .into_styled(style)
        .draw(target)?;
    }

    Ok(())
}

/// Draws a 2×2 block of feedback dots centred on `y`: exact first, then partial, then empty.
fn draw_feedback<D: DrawTarget<Color = Rgb565>>(
    target: &mut D,
    y: i32,
    feedback: Feedback,
) -> Result<(), D::Error> {
    let exact = usize::from(feedback.exact);
    let partial = usize::from(feedback.partial);

    for (dot, offset) in [(0, 0), (1, 0), (0, 1), (1, 1)].into_iter().enumerate() {
        let style = if dot < exact {
            PrimitiveStyle::with_fill(INK)
        } else if dot < exact + partial {
            PrimitiveStyle::with_fill(PARTIAL)
        } else {
            PrimitiveStyle::with_stroke(MUTED, 1)
        };
        let center = Point::new(
            FEEDBACK_X + FEEDBACK_PITCH * offset.0,
            y - FEEDBACK_PITCH / 2 + FEEDBACK_PITCH * offset.1,
        );

        Circle::with_center(center, FEEDBACK_DIAMETER)
            .into_styled(style)
            .draw(target)?;
    }

    Ok(())
}

/// Underlines the peg at index `cursor` in the current-guess row.
fn draw_cursor<D: DrawTarget<Color = Rgb565>>(
    target: &mut D,
    cursor: usize,
) -> Result<(), D::Error> {
    let x = FIRST_PEG_X + PEG_PITCH * i32::try_from(cursor).unwrap_or(0);
    let y = CURRENT_Y + 14;

    Line::new(Point::new(x - 8, y), Point::new(x + 8, y))
        .into_styled(PrimitiveStyle::with_stroke(INK, 3))
        .draw(target)
}

/// Fills `area` with the background colour.
fn blank<D: DrawTarget<Color = Rgb565>>(target: &mut D, area: Rectangle) -> Result<(), D::Error> {
    target.fill_solid(&area, BACKGROUND)
}

/// The screen colour of a peg.
fn peg_color(color: Color) -> Rgb565 {
    match color {
        Color::Red => Rgb565::CSS_RED,
        Color::Yellow => Rgb565::CSS_YELLOW,
        Color::Blue => Rgb565::CSS_DODGER_BLUE,
        Color::Green => Rgb565::CSS_LIME,
    }
}
