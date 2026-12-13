//! Success estimates for spy operations on the Civilization VI mission menu.

/// Outcomes at or above each roll from 7 through 18 on three six-sided
/// dice, as in CivilopediaPage_Unit.lua. Keep this out of the turn loop.
const AT_LEAST: [u32; 12] = [196, 181, 160, 135, 108, 81, 56, 35, 20, 10, 4, 1];

/// EspionageSupport.lua adds SUCCESS_UNDETECTED and SUCCESS_MUST_ESCAPE.
/// The host menus fit an undetected threshold of BaseProbability minus
/// effective level (LevelProbChange = 1), with the two rolls immediately
/// below it also succeeding. The host rounds down each outcome separately
/// to units of 1/256. Bound the estimate at the observed 11 and 231 ticks.
pub(super) fn success(base: i64, level: i64) -> f64 {
    let roll = base.saturating_sub(level).clamp(9, 18) as usize;
    let undetected = AT_LEAST[roll - 7];
    let must_escape = AT_LEAST[roll - 2 - 7] - undetected;
    let ticks = |ways: u32| ways * 256 / 216;
    f64::from(ticks(undetected) + ticks(must_escape)) / 256.0
}

#[cfg(test)]
mod tests;
