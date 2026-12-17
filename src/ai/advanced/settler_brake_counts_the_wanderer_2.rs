//! `settler-brake-counts-the-wanderer-2`: version two of
//! `settler-brake-counts-the-wanderer`. Everything version one closes it
//! closes, and a Settler of ours that the exhaustion search found **stranded**
//! (no legal site reachable and none underfoot, `settler_stranded`) within the
//! last [`STRANDED_BRAKE_TURNS`] turns closes the Settler pipeline at once,
//! from [`BasicAi::SETTLER_BACKLOG_MIN_CITIES`] cities, instead of after
//! version one's `WANDERER_TURNS` of walking.
//!
//! **Why (live Immortal Sejong `civvis-t12-20261211T183425Z`, Continents,
//! six players, science lane).** Seven cities from t82. Seoul started a
//! Settler at t110; it came out at t113 and from that turn the journal read
//! "Settler is stranded | no legal site is reachable and a city cannot be
//! founded here" on every turn it was searched (384 such lines to t198), with
//! "Settler explores the frontier" and "marching to ... worth -N" between.
//! At t123 Seoul **and** Jinju each started another Settler (145 Production
//! apiece, "1 settler" and "2 settlers" out), and all three stood out until
//! the game ended at t198: 85, 71 and 71 turns, about 420 Production and three
//! citizens for no city. Version one could not see it: the empire clock
//! (`settlers_out_since`) stood at 10 turns at t123, under its 15. The same
//! day's other games carried the same tail: Jadwiga `181948Z` two Settlers out
//! 61 and 56 turns to the end, Gilgamesh `190511Z` one out 59 turns.
//!
//! The production side asks `has_practical_settle_site`, a breadth-first
//! search that, once Shipbuilding is in, reaches every coast on the map and
//! takes any `valid_settle_site`. The Settler's own search refuses sites the
//! production side does not price: a doomed site inside a rival's Loyalty
//! sphere (`exhaustion_site_hold_verdict`, `inside_rival_sphere` for a Science
//! seat), an unpriceable one, a step no guard can make safe. A board full to
//! its edges therefore reads "a practical site exists" to every city and "no
//! site reachable" to every Settler it trains. The stranded verdict is the
//! Settler search having been asked and answered, so it is the better reading
//! of whether one more Settler can found.
//!
//! **What changes.** With the gene on, `wanderer_closes_the_pipeline` (which
//! every production caller and the delegated governor read) is also true while
//! a live Settler of ours carries a stranded stamp younger than
//! [`STRANDED_BRAKE_TURNS`]. The stamp is renewed each time the exhaustion
//! search fails again (every [`STRANDED_RECHECK_TURNS`] turns on a tile the
//! Settler has not left, at once when it moves), so the brake holds exactly as
//! long as the Settler keeps finding nothing, and lifts the turn after a site
//! opens and the Settler takes it. The Settlers already out are untouched:
//! they still walk, explore the frontier and found when the board changes.
//! Below three cities nothing changes (the opening's corridor and escort
//! repairs own that case). Off, nothing changes.
//!
//! **Expected live reading** (`tools/live_status.py`, the score ratio lines
//! "our score / best rival's"): no move in wins, a small rise in the losses'
//! median, since the Production goes back into the queue; the direct check is
//! `why.log` showing no "starts settler" while a "Settler is stranded" line of
//! the last seven turns stands, and the late Settler tail (Settlers alive 40+
//! turns at the end) gone from the run's `events.jsonl`.

use super::settler_never_idles::STRANDED_RECHECK_TURNS;
use super::*;

/// How recent a stranded stamp must be to close the pipeline: one recheck
/// interval and two turns of slack, so the gap between the Settler's own
/// rechecks on a tile it holds never reopens the pipeline for a turn.
pub(super) const STRANDED_BRAKE_TURNS: u32 = STRANDED_RECHECK_TURNS + 2;

impl AdvancedAi {
    /// Whether either version of the wanderer brake is on: version two keeps
    /// everything version one does.
    pub(super) fn wanderer_brake_on(&self) -> bool {
        self.settler_brake_counts_the_wanderer || self.settler_brake_counts_the_wanderer_2
    }

    /// Our live Settlers whose last stranded stamp is younger than
    /// [`STRANDED_BRAKE_TURNS`]. 0 with the gene off.
    pub(super) fn stranded_settlers_out(&self, g: &Game, pid: usize) -> usize {
        if !self.settler_brake_counts_the_wanderer_2 {
            return 0;
        }
        self.settler_stranded_at
            .iter()
            .filter(|(uid, (_, turn))| {
                g.units
                    .get(uid)
                    .is_some_and(|unit| unit.owner == pid && unit.kind.as_str() == "settler")
                    && g.turn < turn.saturating_add(STRANDED_BRAKE_TURNS)
            })
            .count()
    }
}

#[cfg(test)]
mod tests;
