//! The three dice behind a spy operation.
//!
//! One roll of three six-sided dice decides how a mission ends, and a second
//! one decides an escape. Measured on 2,917 offensive missions of 342 live
//! games, each matched to the odds the menu quoted: see "Spy missions" in
//! `docs/FIDELITY.md`.

/// Outcomes at or above each roll from 3 through 18 on three six-sided
/// dice, as in CivilopediaPage_Unit.lua. Keep this out of the turn loop.
const AT_LEAST: [u32; 16] = [
    216, 215, 212, 206, 196, 181, 160, 135, 108, 81, 56, 35, 20, 10, 4, 1,
];

/// Ways, out of 216, to roll at least `roll`.
fn at_least(roll: i64) -> u32 {
    AT_LEAST[roll.clamp(3, 18) as usize - 3]
}

/// EspionageSupport.lua adds SUCCESS_UNDETECTED and SUCCESS_MUST_ESCAPE.
/// The host menus fit an undetected threshold of BaseProbability minus
/// effective level (LevelProbChange = 1), with the two rolls immediately
/// below it also succeeding. The host rounds down each outcome separately
/// to units of 1/256. Bound the estimate at the observed 11 and 231 ticks.
pub(super) fn success(base: i64, level: i64) -> f64 {
    let roll = base.saturating_sub(level).clamp(9, 18);
    let undetected = at_least(roll);
    let must_escape = at_least(roll - 2) - undetected;
    let ticks = |ways: u32| ways * 256 / 216;
    f64::from(ticks(undetected) + ticks(must_escape)) / 256.0
}

/// How a mission ends: the six results of `EspionageResultTypes`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Outcome {
    SuccessUndetected,
    SuccessMustEscape,
    FailUndetected,
    FailMustEscape,
    Captured,
    Killed,
}

/// The outcome of one roll. Below the undetected threshold come two rolls that
/// succeed and must escape, one that fails unseen, two that fail and must
/// escape, two that are captured, and death. The menu's own success and failure
/// quotes give the first three widths. However good the Spy, each worse outcome
/// keeps the roll it has at a threshold of 8: a 6 always fails and a 3 kills.
pub(super) fn outcome(base: i64, level: i64, roll: i64) -> Outcome {
    let best = base.saturating_sub(level).min(18);
    if roll >= best.max(8) {
        Outcome::SuccessUndetected
    } else if roll >= (best - 2).max(7) {
        Outcome::SuccessMustEscape
    } else if roll >= (best - 3).max(6) {
        Outcome::FailUndetected
    } else if roll >= (best - 5).max(5) {
        Outcome::FailMustEscape
    } else if roll >= (best - 7).max(4) {
        Outcome::Captured
    } else {
        Outcome::Killed
    }
}

/// How a detected Spy leaves the city.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Escape {
    Escaped,
    Captured,
    Killed,
}

/// `ESPIONAGE_ESCAPE_BASE_CHANCE`: a fresh Spy escapes on it.
const ESCAPE_BASE: i64 = 10;

/// `ESPIONAGE_ESCAPE_POLICE_CORRECT_MODIFIER`: what it costs a Spy that the police
/// wait at the way out it took.
const POLICE_AT_THE_EXIT: i64 = 4;

/// The roll a Spy needs to escape. `ESPIONAGE_ESCAPE_LEVEL_BOOST` takes one off
/// for each level gained, and Ace Driver takes its four.
fn escape_roll(levels: i64, police: bool) -> i64 {
    ESCAPE_BASE - levels + if police { POLICE_AT_THE_EXIT } else { 0 }
}

/// The escape one roll gives: the two rolls just short of it are captured, and
/// anything lower is killed.
pub(super) fn escape(levels: i64, police: bool, roll: i64) -> Escape {
    let needed = escape_roll(levels, police);
    if roll >= needed {
        Escape::Escaped
    } else if roll >= needed - 2 {
        Escape::Captured
    } else {
        Escape::Killed
    }
}

/// The odds that a detected Spy escapes. The rules roll [`escape`]; the tests
/// read the odds behind it.
#[cfg(test)]
pub(super) fn escape_chance(levels: i64, police: bool) -> f64 {
    f64::from(at_least(escape_roll(levels, police))) / 216.0
}

#[cfg(test)]
mod tests;
