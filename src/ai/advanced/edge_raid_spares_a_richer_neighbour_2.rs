//! `edge-raid-spares-a-richer-neighbour-2` (opt-in): the edge raid
//! (`army-edge-raids-the-neighbour`) is not opened on a neighbour that makes
//! more Production a turn than we do.
//!
//! Version 1 (`edge-raid-spares-a-richer-neighbour`) read the gap on score:
//! a neighbour over 4/3 of our score out-builds the army that raids it. The
//! mechanism it names is Production. A rival that out-produces us retrains
//! its army within a few turns of the surprise war, our edge in power is
//! gone before the raid's peace is accepted, and the neighbour then refuses
//! that peace. Score is a loose proxy for it.
//!
//! **Why (live, this host, T11/T12 runs of 12-10 to 12-12).** Every edge
//! raid ("army-edge-raids-the-neighbour: N times their steady" on a
//! surprise declaration line), with our public Production against the
//! target's on the declaration turn:
//!
//! | Our Production at the declaration | Raids | In games won | In games lost |
//! | --- | ---: | ---: | ---: |
//! | at least the target's | 19 | 19 | 0 |
//! | under the target's | 13 | 4 | 7 (2 unfinished) |
//!
//! The difficulty rung is not the whole of it: the lost duels were King and
//! Emperor games, the won Domination raids Prince ones, yet within each
//! rung the line still falls the same way:
//!
//! | Rung | At least the target's Production | Under it |
//! | --- | --- | --- |
//! | Prince | 16 won | 1 won, 1 lost |
//! | King | 1 won | 1 won, 3 lost, 2 unfinished |
//! | Emperor | 2 won | 1 lost |
//! | Immortal | none | 2 won, 2 lost |
//!
//! Version 1's score line (0.75) on the same 32 raids kept 19 in won games
//! and 1 in a lost game, and spared 3 in won games. The kept raid in a lost
//! game is the duel that shows the mechanism plainest:
//!
//! - King `civvis-t12-20261212T191501Z` (Domination duel): raided the
//!   Ottomans at t43 for "4 tiles to pillage" (the edge raid's minimum
//!   prize of 60) at 1.8 times their power, 0.88 times their score and 0.68
//!   times their Production. Their power went from 79 to 217 in 17 turns;
//!   the war ran 138 turns, took no city and refused 14 peace offers. Lost
//!   on score at t251.
//! - The other three duel raids from under the target's Production
//!   (`000330Z` t48, `032623Z` t96, `144847Z` t128, at 0.59 to 0.77) were
//!   all lost; the duel raided from 3.5 times England's Production
//!   (`223316Z` t97) went on to a Conquest victory.
//! - On the Domination lane, where the edge raid is armed, the line spares
//!   5 raids, all in lost games, and keeps all 12 raids in won games (at
//!   1.15 to 6.69 times the target's Production). Version 1 would spare one
//!   of those (`080510Z` t74, at 0.74 times the score) and keep `191501Z`.
//!
//! **The gene.** `raid_edge_over` also asks that the target makes no more
//! Production a turn than we do: ours from `seat_production_per_turn`, the
//! target's from `rival_production_reading` (the host's public figure on
//! the live mirror), the same readings `declaration-needs-the-edge-2`
//! weighs. A board that cannot read the target's Production spares
//! nothing. Without the edge the raid reads exactly as before: a neighbour
//! ahead of us on score needs an unescorted Settler in reach, and a
//! Science seat does not raid at all. Version 1 may be on beside it; each
//! spares on its own reading. Off, nothing changes.
//!
//! Journal: "edge-raid-spares-a-richer-neighbour-2:".

use super::AdvancedAi;
use crate::game::Game;

impl AdvancedAi {
    /// Whether `edge-raid-spares-a-richer-neighbour-2` spares `target`: the
    /// gene is on, the board reads the target's Production, and it is over
    /// ours. `false` with the gene off or without a reading.
    pub(super) fn edge_raid_spares_the_richer_producer(
        &self,
        g: &Game,
        pid: usize,
        target: usize,
    ) -> bool {
        if !self.edge_raid_spares_a_richer_neighbour_2 {
            return false;
        }
        let Some(theirs) = Self::rival_production_reading(g, target) else {
            return false;
        };
        let ours = crate::ai::BasicAi::seat_production_per_turn(g, pid);
        let spared = theirs > ours;
        if spared {
            crate::think!(self.journal(), Military, Detail,
                   "No edge raid on {}", g.players[target].civ;
                   "edge-raid-spares-a-richer-neighbour-2: our Production {ours:.0} a turn is \
                    under its {theirs:.0}; a neighbour that out-produces us retrains the army \
                    the raid beats");
        }
        spared
    }
}

#[cfg(test)]
mod tests;
