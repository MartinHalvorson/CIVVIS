//! Choose an opening race before the adaptive seat has progress to compare.
//!
//! Early Diplomatic points and a Prophet are both scarce. A strategy chosen
//! only after points or conversions appear misses the decisions that earn
//! them. Use the ordinary targeted player for the chosen race so its research,
//! city queues and spending all follow the same plan. When the only other
//! way to win before the tally is to take every capital, or there is none,
//! open for Score. The duel planner can still take a winning offensive.
//!
//! Which race depends on the lobby, because the roster agents that differ
//! only in the victory they are assigned win at very different rates in each
//! (`data/strategy_elo*`, and tables of the deployment genome with the victory
//! drawn per seat, 2026-12-23; `docs/ELO.md` has the setups):
//!
//! - **Diplomacy** wherever it is open. With four players a Religion opening
//!   won no more: 38 of 115 seats against 53 of 119.
//! - **Religion** where Diplomacy is closed, won 20 to 50 turns before any
//!   other race. Alone in it a seat won 83 of 100 four-player games; beside a
//!   second one, 12. So it leaves the race it opened on once a rival it has met
//!   holds to a faith of its own ([`AdvancedAi::leave_a_contested_religion`]).
//! - **Culture** next, and ahead of Religion with five or more civilizations.
//!   Both of those on level terms only: a rival with a difficulty bonus piles
//!   up the Culture that keeps its people at home.
//! - **Science** after that, from the opening, which gives the first Campuses
//!   time to pay off.
//!
//! Once assigned, leave other changes to the existing handovers.
//!
//! **A resumed game (2026-12-23).** The choice was open only in the first
//! tenth of the clock, and a decider restarted later remembers no choice. In
//! `civvis-t12-20261222T165539Z-cont1` (Emperor, dealt Religion with Religion
//! and Diplomacy off, resumed at turn 156) the seat, replayed, has no victory
//! at all to the last turn on record, so every rule that asks for a target is
//! off. A controller that first sees a game after its first turn now makes the
//! opening's choice on whatever turn it arrives.

use super::*;

/// The order of Prince, the difficulty that gives no major a bonus.
const LEVEL_TERMS_ORDER: usize = 3;
/// The most civilizations a crusade is the better opening among on level terms.
const CRUSADE_MAJORS: usize = 4;

impl AdvancedAi {
    /// Called after releasing any assignment the lobby disabled, before the
    /// first reader of the target. Also serves a controller restarted at any
    /// turn, which has lost the choice the first one made. Never redirect an
    /// enabled assignment or a counter-campaign.
    pub(super) fn choose_early_victory(&mut self, g: &Game, pid: usize) {
        if !self.adaptive_early_victory
            || !self.victory_planning
            || self.forced_target_player.is_some()
        {
            return;
        }
        if self.victory_target.is_some() {
            self.leave_a_contested_religion(g, pid);
            return;
        }
        let resumed = self.joined_after_the_opening;
        if (g.world_era > 1 && !resumed) || g.is_arena() {
            return;
        }
        // Use the game's clock. Durations such as a trade agreement scale
        // differently. Enter only during the first tenth, or on arriving in a
        // resumed game, and leave at least four fifths of a normal game on the
        // lobby's clock in total.
        let normal = g.game_speed.turn_limit();
        if (g.turn > normal / 10 && !resumed)
            || g.turn_limit().is_none_or(|end| end < 4 * normal / 5)
        {
            return;
        }
        let us = &g.players[pid];
        if !us.alive || us.is_minor || us.is_barbarian {
            return;
        }
        let Some(majors) = Self::rivals_without_teams(g, pid).map(|rivals| rivals + 1) else {
            return;
        };
        let target = if Self::religion_opens(g, pid, majors) {
            VictoryTarget::Religion
        } else if let Some(lane) = Self::opening_beside_religion(g, majors) {
            lane
        } else {
            return;
        };
        think!(self.journal(), Strategy, Strategy,
            "Opening on {}", target.as_str();
            "adaptive-early-victory: no assigned race, {} turns available for the opening plan", g.max_turns.saturating_sub(g.turn));
        self.retarget(target);
        self.chose_its_lane = true;
    }

    /// The other majors, or `None` in a game this seat has a team in. Only the
    /// public lobby size matters here, never the strength, identity or
    /// location of a civilization we have yet to meet.
    fn rivals_without_teams(g: &Game, pid: usize) -> Option<usize> {
        let mut rivals = 0;
        for player in g.players.iter().filter(|p| !p.is_minor && !p.is_barbarian) {
            if g.same_team(pid, player.id) {
                return None;
            }
            rivals += usize::from(player.id != pid);
        }
        Some(rivals)
    }

    /// Whether this seat opens on the Prophet race.
    fn religion_opens(g: &Game, pid: usize, majors: usize) -> bool {
        let rules = &g.victory_conditions;
        let us = &g.players[pid];
        if !rules.religious || rules.diplomatic || majors < 2 {
            return false;
        }
        // More rivals to convert, and more of them with a faith to defend.
        if majors > CRUSADE_MAJORS && rules.culture && Self::on_level_terms(g) {
            return false;
        }
        if us.religion.is_some() || us.prophet_pending {
            return true;
        }
        // Only risk a contested founding when we can switch out if the last
        // Prophet goes elsewhere. The model has a civilization but no separate
        // leader identity for Kongo, so do not presume its leader can found
        // without evidence of our own Prophet.
        Self::race_after_religion(g, majors).is_some()
            && us.civ != "Kongo"
            && !Self::religion_race_lost(g, pid)
    }

    /// No major plays with a difficulty bonus.
    fn on_level_terms(g: &Game) -> bool {
        g.difficulty_spec().order <= LEVEL_TERMS_ORDER
    }

    /// The race this lobby favours with Religion left out of it.
    fn opening_beside_religion(g: &Game, majors: usize) -> Option<VictoryTarget> {
        let rules = &g.victory_conditions;
        if majors < 2 {
            None
        } else if rules.diplomatic {
            Some(VictoryTarget::Diplomacy)
        } else if rules.culture && (Self::on_level_terms(g) || !rules.science) {
            Some(VictoryTarget::Culture)
        } else if rules.science {
            (majors >= 4 && rules.score).then_some(VictoryTarget::Science)
        } else {
            // A points economy needs time to grow. More capitals to capture
            // make that plan at least as relevant as it is in a duel.
            (rules.score && !rules.religious).then_some(VictoryTarget::Score)
        }
    }

    /// Where a seat goes when the race it opened on is lost or contested.
    fn race_after_religion(g: &Game, majors: usize) -> Option<VictoryTarget> {
        Self::opening_beside_religion(g, majors).or_else(|| Self::religion_handover_lane(g))
    }

    /// A seat that chose Religion for itself leaves it when no religion of its
    /// own can be founded any more, or when a rival it has met holds to a
    /// faith of its own while nobody has taken ours. Read from a fifth of the
    /// speed's clock (turn 50 Online), when a rival set on the same race has
    /// founded, to two fifths, after which there is no time to change plans.
    ///
    /// In 4-player games with Diplomacy closed a Religion seat that met no
    /// such rival by turn 60 went on to win 18 of 29, one that did 1 of 13.
    fn leave_a_contested_religion(&mut self, g: &Game, pid: usize) {
        if !self.chose_its_lane || self.victory_target != Some(VictoryTarget::Religion) {
            return;
        }
        let normal = g.game_speed.turn_limit();
        let Some(majors) = Self::rivals_without_teams(g, pid).map(|rivals| rivals + 1) else {
            return;
        };
        // The host can report the last Prophet gone for one frame as our own
        // arrives, so a lost race has to read lost on a later turn too. A
        // contested one is only left for a victory worth opening on.
        let lane = if Self::religion_race_lost(g, pid) {
            if *self.religion_race_lost_since.get_or_insert(g.turn) == g.turn {
                return;
            }
            Self::race_after_religion(g, majors)
        } else {
            self.religion_race_lost_since = None;
            if !(normal / 5..=2 * normal / 5).contains(&g.turn)
                || !Self::religion_is_contested(g, pid)
            {
                return;
            }
            Self::opening_beside_religion(g, majors)
        };
        let Some(lane) = lane else {
            return;
        };
        think!(self.journal(), Strategy, Strategy,
            "Leaving the Religion race for {}", lane.as_str();
            "adaptive-early-victory: {} of {} religions founded, and a rival holds to its own", g.religions_founded(), g.max_religions());
        self.retarget(lane);
    }

    /// Whether a rival major follows the religion it founded while no rival
    /// follows ours.
    fn religion_is_contested(g: &Game, pid: usize) -> bool {
        let follows = |id: usize, faith: &Option<String>| {
            faith
                .as_deref()
                .is_some_and(|faith| g.civ_follows_religion(id, faith))
        };
        let ours = &g.players[pid].religion;
        let mut held = false;
        for rival in g
            .players
            .iter()
            .filter(|p| p.id != pid && p.alive && !p.is_minor && !p.is_barbarian)
        {
            if follows(rival.id, ours) {
                return false;
            }
            held |= follows(rival.id, &rival.religion);
        }
        held
    }
}

#[cfg(test)]
mod tests;
