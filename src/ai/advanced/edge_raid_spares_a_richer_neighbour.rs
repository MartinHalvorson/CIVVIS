//! `edge-raid-spares-a-richer-neighbour` (opt-in): the edge raid
//! (`army-edge-raids-the-neighbour`) is not opened on a neighbour whose score
//! exceeds ours by more than 4 to 3, read as ours under
//! [`EDGE_RAID_SCORE_SHARE`] times its own.
//!
//! The edge raid waives the ordinary raid's score test on purpose ("the
//! neighbour ahead of us is the one to slow"). Live, the neighbour ahead of
//! us out-builds the army we raided it with. Its cities switch to soldiers
//! the turn the surprise war lands, and our edge in power is gone before
//! the raid's peace is accepted.
//!
//! **Why (live, this host, T11/T12 runs of 12-10 to 12-12).** The edge raid
//! ("army-edge-raids-the-neighbour: N times their steady" on the declaration
//! line) opened its first war in 17 games:
//!
//! | Our score at the declaration | Games | Won |
//! | --- | ---: | ---: |
//! | under 0.75 times the target's | 9 | 2 |
//! | 0.75 times or more | 8 | 8 |
//!
//! Inside the war (declaration to peace) our military against the target's
//! fell in 8 of the 10 surprise raids opened under 0.75 times its score, and
//! in 3 of the 24 opened at 0.75 or more. The duels show it
//! plainest:
//! - King `civvis-t12-20261212T000330Z`: raided the Maya at t48 at 2.1 times
//!   their power and 0.73 times their score. The war ran 44 turns, took no
//!   city and lost 32 units to all causes; our power fell to 0.27 times theirs. The Maya
//!   declared again at t142 and the game ended in our elimination at t158.
//! - King `civvis-t12-20261212T144847Z`: raided Australia at t128 at 3.3
//!   times its power and 0.54 times its score; 0.95 times at the peace. Lost
//!   on score at t250, 910 to 2,215.
//! - The three Prince duels that raided at 1.05 to 1.67 times the target's
//!   score all went on to a Conquest victory.
//!
//! **The gene.** `raid_edge_over` also asks that our score is at least
//! [`EDGE_RAID_SCORE_SHARE`] times the target's. Without the edge the raid
//! reads exactly as before: a neighbour ahead of us on score needs an
//! unescorted Settler in reach (`raid_prizes_can_challenge_score_leader`),
//! and a Science seat does not raid at all. Off, nothing changes.
//!
//! **Screen (unarmed).** The 36-seat probe on Domination seats
//! (`docs/gene_screens/fires/edge-raid-spares-a-richer-neighbour.json`) read
//! `~`: 2 wins of 23 seats on against 4 of 13 off (z -1.29). The simulator
//! opened 5 raid wars in all 36 seats (4 with the gene on), so the gene had
//! almost nothing to spare and the gap is not its effect. Its rivals are
//! our own controller without a difficulty bonus, not the richer Firaxis
//! neighbour of the live rows. Arming waits for a live or simulated reading
//! where it fires.

use super::AdvancedAi;
use crate::game::Game;

/// Our score, as a share of the target's, under which the edge raid spares
/// it. The line falls between the King duel raided at 0.73 (our elimination)
/// and the King game won after a raid at 0.76; one Prince game won after a
/// raid at 0.74 is the price of it.
pub(crate) const EDGE_RAID_SCORE_SHARE: f64 = 0.75;

impl AdvancedAi {
    /// Whether `edge-raid-spares-a-richer-neighbour` spares `target`: the
    /// gene is on and our score is under [`EDGE_RAID_SCORE_SHARE`] times the
    /// target's. `false` with the gene off.
    pub(super) fn edge_raid_spares_the_richer(&self, g: &Game, pid: usize, target: usize) -> bool {
        if !self.edge_raid_spares_a_richer_neighbour {
            return false;
        }
        let ours = g.score(pid) as f64;
        let theirs = g.score(target) as f64;
        let spared = theirs > 0.0 && ours < EDGE_RAID_SCORE_SHARE * theirs;
        if spared {
            crate::think!(self.journal(), Military, Detail,
                   "No edge raid on {}", g.players[target].civ;
                   "edge-raid-spares-a-richer-neighbour: our score {ours:.0} is under \
                    {EDGE_RAID_SCORE_SHARE} times its {theirs:.0}; a richer neighbour out-builds \
                    the army that raids it");
        }
        spared
    }
}

#[cfg(test)]
mod tests;
