//! `first-granary-reserve-2`: reserve housing for growth it can deliver soon.
//!
//! V1 only checks population against housing. V2 compares the next citizen's
//! arrival with and without the housing lift, using the engine's growth rule
//! and the actual build bill. Normal production can still choose a Granary
//! outside this window; this gene decides when it deserves a reservation.

use super::AdvancedAi;

/// The forced investment must deliver a citizen within thirty Standard turns.
/// Longer investments retain their ordinary production bid.
const GRANARY_GROWTH_WINDOW: f64 = 30.0;
/// A reservation must advance growth by at least two Standard turns.
const GRANARY_MIN_GROWTH_SAVING: f64 = 2.0;

/// Current-yield forecast, stopping at the first citizen. If the city would
/// grow during construction its population and yields change, so leave that
/// near-term growth alone and reassess after it happens.
pub(super) fn growth_arrivals(
    need: f64,
    current: f64,
    improved: f64,
    build: f64,
) -> Option<(f64, f64)> {
    if !need.is_finite()
        || !current.is_finite()
        || !improved.is_finite()
        || !build.is_finite()
        || need <= 0.0
        || current < 0.0
        || improved <= current
        || build < 0.0
    {
        return None;
    }
    let without = if current > 0.0 {
        (need / current).ceil()
    } else {
        f64::INFINITY
    };
    if without <= build {
        return None;
    }
    // Growth precedes production completion in process_city, so the build's
    // final turn still accrues the old rate. The new rate begins next turn.
    let with = build + ((need - build * current) / improved).ceil().max(1.0);
    Some((without, with))
}

impl AdvancedAi {}

#[cfg(test)]
mod tests;
