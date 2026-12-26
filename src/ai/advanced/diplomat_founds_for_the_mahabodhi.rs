//! `diplomat-founds-for-the-mahabodhi`: a seat assigned Diplomacy plays the
//! Religion lane's opening until the Mahabodhi Temple is settled, then plays
//! Diplomacy for the rest of the game.
//!
//! **Why.** The Mahabodhi Temple is two of the twenty Diplomatic Victory
//! points and only the founder of a religion may build it. The Religion
//! lane's opening founds one; the Diplomatic lane's does not, although
//! `diplo-seat-wonder-claim` lets it into the Prophet race
//! (`AdvancedAi::diplomat_needs_a_religion`): the race admits only the best
//! contenders, and a Deity rival is always further along.
//!
//! **What it does.** At Deity, in a lobby Diplomacy settles
//! (`BasicAi::diplomacy_settles_the_game`) with the Religious victory open,
//! the seat takes the Religion target on its first turn and keeps it while
//! all of these hold:
//!
//! - a religion can still be ours (`AdvancedAi::religion_race_lost` is false);
//! - nobody has built the Mahabodhi Temple;
//! - the turn is at most [`LOAN_LAST_TURN`].
//!
//! When one fails it takes Diplomacy back, for good. The test reads only the
//! board, so a seat rebuilt every turn (the live game's) decides the same way
//! as one that remembers.
//!
//! **Measured** (2026-12-26): whole Deity games against the live RHAI field
//! (`rhai-5-live-whole`), the Diplomatic lane with its live rule list, paired
//! on the same maps. Seeds 961000000..095: 32 of 96 won without, 54 with (32
//! gained, 10 lost, z 3.6). Seeds 962000000..095, played after the first: 40
//! and 51 (16 gained, 5 lost, z 2.5). The seat founded in 93 of 100 games and
//! took points from a wonder in 62. Its wins come at the Congress of turn 152 (40 of 54
//! in the first set, 17 of 32 without); a seat that misses that session is
//! mostly conquered on turns 160 to 200.
//!
//! **Live** (86 finished six-player Deity games with the Diplomatic victory
//! on, 2026-12-08..26): a seat that built a Diplomatic-point wonder won 17 of
//! 18, a seat that built none 17 of 68. The Diplomatic lane founded a religion
//! in none of its 16 games; the Religious lane in 13 of 14, at a median turn
//! 29.
//!
//! Deity only, because only Deity is measured: the lane file that arms the
//! rule also reaches the Hot Seat table's Diplomatic seat, which shares its
//! table with two more of our seats, one of them often the Religion seat.
//!
//! Off, below Deity, on any other target, or in a lobby without both
//! victories, nothing changes.

use super::diplo_wonder_claim::MAHABODHI_TEMPLE;
use super::*;

/// The last turn the seat keeps the Religion target. In live Deity games of
/// 2026-12-08..26 a seat finished the Mahabodhi Temple on turns 68 to 122,
/// eleven of thirteen by turn 101.
pub(super) const LOAN_LAST_TURN: u32 = 110;

impl AdvancedAi {
    /// Whether a seat assigned Diplomacy should hold the Religion target
    /// this turn. See the module.
    fn founding_still_pays(g: &Game, pid: usize) -> bool {
        g.difficulty == "deity"
            && BasicAi::diplomacy_settles_the_game(g)
            && g.victory_conditions.religious
            && g.turn <= LOAN_LAST_TURN
            && !Self::religion_race_lost(g, pid)
            && !g.wonder_built(MAHABODHI_TEMPLE)
    }

    /// See the module. Runs once a turn, before the turn reads its target and
    /// before `religion-lane-hands-over`, which would give a lost race to
    /// Science.
    pub(super) fn diplomat_founds_first(&mut self, g: &Game, pid: usize) {
        if !self.diplomat_founds_for_the_mahabodhi {
            return;
        }
        let pays = Self::founding_still_pays(g, pid);
        if self.diplomat_founding {
            if self.victory_target != Some(VictoryTarget::Religion) {
                // Another rule moved the seat. The loan is over.
                self.diplomat_founding = false;
            } else if !pays {
                self.diplomat_founding = false;
                think!(self.journal(), Strategy, Strategy,
                       "Taking the Diplomatic lane back";
                       "diplomat-founds-for-the-mahabodhi: turn {}, religion ours={}, {} of {} founded, Mahabodhi Temple built={}",
                       g.turn, g.players[pid].religion.is_some(), g.religions_founded(),
                       g.max_religions(), g.wonder_built(MAHABODHI_TEMPLE));
                self.retarget(VictoryTarget::Diplomacy);
            }
            return;
        }
        if pays && self.victory_target == Some(VictoryTarget::Diplomacy) && !self.lane_lost {
            self.diplomat_founding = true;
            think!(self.journal(), Strategy, Strategy,
                   "Playing the Religion opening for the Mahabodhi Temple";
                   "diplomat-founds-for-the-mahabodhi: turn {}; two of the twenty points, and only a founder may build it",
                   g.turn);
            self.retarget(VictoryTarget::Religion);
        }
    }
}

#[cfg(test)]
mod tests;
