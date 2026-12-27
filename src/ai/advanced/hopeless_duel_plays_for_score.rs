//! `hopeless-duel-plays-for-score`: a two-civilization Domination seat whose
//! offensive has read hopeless for a sustained stretch past mid-game plays
//! the Score lane until a breach comes back.
//!
//! **Why (T11 Lv 8 Deity duels, 2 players, Pangaea, Conquest and Score only,
//! 250 turns; the 14 duels since 2026-12-10T23:50Z).** 7 of the 14 were lost
//! on SCORE at t251, and 6 of those 7 read the plan's target walls
//! hopeless ("our best gun hits 7.4 a shot against
//! 90, and 6 cannot breach") for a run of 10+ turns past turn 114:
//!
//! | game | hopeless runs | score at t251 (us v rival) |
//! |---|---|---|
//! | `civvis-t11-20261210T235240Z` | t142-170 | 1147 v 1918 |
//! | `civvis-t11-20261211T021544Z` | t129-141, t183-192 | 920 v 2207 |
//! | `civvis-t11-20261211T033811Z` | t175-250 | 961 v 1889 |
//! | `civvis-t11-20261211T035839Z` | t114-150, t161-250 | 873 v 2132 |
//! | `civvis-t11-20261211T043827Z` | t122-250 | 773 v 2502 |
//! | `civvis-t11-20261211T051452Z` | t132-163, t211-250 | 1449 v 1961 |
//!
//! In every one the grand strategy never left Conquest. In 051452Z a 22-unit
//! land force still "held for the reserve" at t250 and cities started modern
//! armor and modern AT, while the religion came at t199 and culture stood at
//! 296. The `score-seat-*` genes (wonders, district slots, the bath, the
//! early religion, friends, the idle-army trim) are armed, but they key off a
//! Score target, which the conductor never deals a duel seat.
//!
//! **The reading.** Once a turn, before the turn reads its target, in a world
//! of exactly two majors with Score Victory enabled, on an assigned
//! Domination target, holding our own original capital: the plan the last
//! turn made targets a city of the one rival major that we are at war with
//! (or the plan is Conquest against it), and
//! [`AdvancedAi::walls_nothing_breaches`] reads its walls hopeless. Readings
//! no more than [`HOPELESS_DUEL_GAP`] turns apart form one run; once a run
//! spans [`HOPELESS_DUEL_RUN`] turns and the clock is at or past half the
//! game, the seat retargets to Score. The `score-seat-*` genes then apply,
//! the plan follows the Score lane (Expansion), and the Domination lane's
//! offensive army, siege and wonder claims stand down. Defence answers a
//! threatened city exactly as before: Recovery, the board's Defend rows and
//! the native duel capital genes do not read the target.
//!
//! **Release.** The city whose walls made the switch is watched: when our
//! fielded or buildable guns, a Ram or a Tower can take it after all (a new
//! siege tier, its walls down, the city ours or gone), or our original
//! capital is lost, the seat retargets to Domination and the run starts over.
//!
//! Off, nothing changes. Journal: "hopeless-duel-plays-for-score:".

use super::duel_lead_keeps_the_offensive::two_major_world;
use super::*;

/// Turns a hopeless run must span before the seat plays Score: long enough
/// that one frame's siege arithmetic, a march or a pillaged wall does not
/// flip a lane.
#[allow(non_snake_case)]
#[inline(always)]
pub(crate) fn HOPELESS_DUEL_RUN() -> u32 { crate::ai::knobs::u(842, 10) }

/// The most turns between two hopeless readings of one run. The live journal
/// skips a turn now and then (a peace turn, a frame without the plan's
/// target).
#[allow(non_snake_case)]
#[inline(always)]
pub(crate) fn HOPELESS_DUEL_GAP() -> u32 { crate::ai::knobs::u(841, 3) }

impl AdvancedAi {
    /// Whether one of our cities is our own original capital.
    pub(super) fn holds_our_capital(g: &Game, pid: usize) -> bool {
        g.player_city_ids(pid).into_iter().any(|cid| {
            let city = &g.cities[&cid];
            city.is_capital && city.original_owner == pid
        })
    }

    /// The city the last plan targets when its walls read hopeless: a city
    /// of a living rival major we are at war with, or the plan's Conquest
    /// target, that [`Self::walls_nothing_breaches`] names. `None` otherwise.
    pub(super) fn hopeless_duel_target(&self, g: &Game, pid: usize) -> Option<u32> {
        let plan = self.plan.as_ref()?;
        let city = plan.target_city.and_then(|cid| g.cities.get(&cid))?;
        let owner = g.players.get(city.owner)?;
        if city.owner == pid
            || !owner.is_major()
            || !owner.alive
            || !(g.is_at_war(pid, city.owner)
                || (plan.strategy == GrandStrategy::Conquest
                    && plan.target_player == Some(city.owner)))
        {
            return None;
        }
        Self::walls_nothing_breaches(g, pid, city.id).map(|walls| walls.city)
    }

    /// See the module. Runs once a turn, before the turn reads its target.
    /// A no-op with the gene off.
    pub(super) fn play_a_hopeless_duel_for_score(&mut self, g: &Game, pid: usize) {
        if !self.hopeless_duel_plays_for_score {
            return;
        }
        // Playing Score: release when the watched walls open or the capital
        // falls.
        if let Some(watch) = self.hopeless_duel_watch {
            if self.victory_target != Some(VictoryTarget::Score) {
                // Something else retargeted the seat; the watch is stale.
                self.hopeless_duel_watch = None;
                self.hopeless_duel_reads = None;
                return;
            }
            let capital = Self::holds_our_capital(g, pid);
            let opened = Self::walls_nothing_breaches(g, pid, watch).is_none();
            if capital && !opened {
                return;
            }
            think!(self.journal(), Strategy, Strategy,
            "Returning to the Domination lane";
            "hopeless-duel-plays-for-score: {}",
            if opened {
                "the walls that made the switch can be taken now"
            } else {
                "our capital is lost; the army is the whole answer"
            });
            self.hopeless_duel_watch = None;
            self.hopeless_duel_reads = None;
            self.retarget(VictoryTarget::Domination);
            return;
        }
        if self.victory_target != Some(VictoryTarget::Domination)
            || !g.victory_conditions.score
            || !two_major_world(g, pid)
            || !Self::holds_our_capital(g, pid)
        {
            self.hopeless_duel_reads = None;
            return;
        }
        let Some(city) = self.hopeless_duel_target(g, pid) else {
            // A turn without the reading ends the run only once the gap is
            // spent.
            if self
                .hopeless_duel_reads
                .is_some_and(|(_, last)| g.turn > last + HOPELESS_DUEL_GAP())
            {
                self.hopeless_duel_reads = None;
            }
            return;
        };
        let (first, _) = match self.hopeless_duel_reads {
            Some((first, last)) if g.turn <= last + HOPELESS_DUEL_GAP() => (first, g.turn),
            _ => (g.turn, g.turn),
        };
        self.hopeless_duel_reads = Some((first, g.turn));
        if g.turn < first + HOPELESS_DUEL_RUN() || g.turn.saturating_mul(2) < g.max_turns {
            return;
        }
        let name = g.cities[&city].name.clone();
        think!(self.journal(), Strategy, Strategy,
               "Playing the duel for Score";
               "hopeless-duel-plays-for-score: nothing we field or can build breaches {} \
                (hopeless since t{first}), and the duel is decided on Score at turn {}",
               name, g.max_turns);
        self.hopeless_duel_watch = Some(city);
        self.retarget(VictoryTarget::Score);
    }
}

#[cfg(test)]
mod tests;
