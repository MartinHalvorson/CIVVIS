//! City-state and Special Session restrictions for BBG teams and CPL practice.
//!
//! The CPL Premier League lets each player keep one conquered city-state
//! for the entire match. Extra conquests must be razed. CPL practice
//! enforces this on disposition, so the AI can attack cities it can raze.
//! Other BBG games cannot guarantee that disposition. In the dedicated
//! CPL profile, also check special sessions and priority targets when a
//! submitted order reaches the game.

use super::*;

const KEPT: &str = "city_states_kept";

impl Game {
    pub(in crate::game) fn league_team_seat(&self, pid: usize) -> bool {
        self.base_ruleset.uses_bbg()
            && (self.turn_structure == TurnStructure::Simultaneous
                || self.base_ruleset == BaseRuleset::CplPractice)
            && self.players[pid].team.is_some()
            && self.players[pid].is_major()
    }

    /// CPL Premier League bars aid and emergency missions. A vote for a
    /// proposal can enroll its voter even if another player called it.
    /// Ordinary ballots are independent of the special session.
    pub(in crate::game) fn league_skips_special_session(&self, pid: usize) -> bool {
        (self.planning_role == PlanningRole::Seat || self.base_ruleset == BaseRuleset::CplPractice)
            && self.league_team_seat(pid)
    }

    /// The league bars reviving a dead civilization. Requiring a known
    /// surviving city covers the interval before elimination is finalized.
    /// Only liberate from the opposing team, so a repeated liberation of
    /// the same city is also safe.
    pub(crate) fn league_allows_liberation(&self, pid: usize, cid: u32) -> bool {
        if !self.league_team_seat(pid) {
            return true;
        }
        let c = &self.cities[&cid];
        c.captured_from
            .is_some_and(|holder| self.players[holder].is_major() && !self.same_team(pid, holder))
            && self.has_surviving_city(c.original_owner)
    }

    fn has_surviving_city(&self, owner: usize) -> bool {
        self.players[owner].alive && !self.player_city_ids(owner).is_empty()
    }

    /// A civilization is out as soon as it loses its last city. Both
    /// Liberate and Restore name a recipient, potentially a teammate.
    pub(super) fn league_allows_city_return(&self, pid: usize, owner: usize) -> bool {
        self.base_ruleset != BaseRuleset::CplPractice
            || !self.league_team_seat(pid)
            || !self.players[owner].is_major()
            || self.has_surviving_city(owner)
    }

    /// CPL Premier League requires an immediate repair when a recipient
    /// of per-turn Gold goes into deficit. A simultaneous seat cannot
    /// guarantee another player's next budget or arrange that repair.
    /// Price trades and peace in cash and leave the option of declining.
    pub(in crate::game) fn league_trade_limits(&self, pid: usize) -> bool {
        self.planning_role == PlanningRole::Seat
            && pid < self.players.len()
            && self.league_team_seat(pid)
    }

    /// Check prohibited goods again at execution in CPL practice, including
    /// gifts, peace terms and earlier quotes. Only planners need the extra
    /// cash-only precaution. A pending deal can always be declined.
    pub(in crate::game) fn check_league_terms(
        &self,
        pid: usize,
        offer: &DealItems,
        request: &DealItems,
    ) -> Result<(), String> {
        self.check_duel_items(offer, request)?;
        let cash_only = self.league_trade_limits(pid);
        let practice = self.base_ruleset == BaseRuleset::CplPractice
            && pid < self.players.len()
            && self.league_team_seat(pid);
        if (practice || cash_only)
            && [offer, request].iter().any(|side| {
                (cash_only && side.gold_per_turn > 0.0)
                    || !side.cities.is_empty()
                    || !side.captured_spies.is_empty()
                    || (self.turn < 20 && side.great_works.contains_key("relic"))
            })
        {
            return Err("trade outside league team terms".into());
        }
        Ok(())
    }

    /// Premier League counts a conquest from another team only on the
    /// very turn that team took the city-state.
    fn league_city_state_conquest(&self, cid: u32, defeated: usize) -> bool {
        self.players[defeated].is_city_state()
            || self.players[defeated]
                .counters
                .get(&format!("city_state_kept_turn:{cid}"))
                == Some(&i64::from(self.turn))
    }

    /// A simultaneous order can arrive after someone else has taken the
    /// city. Check again at disposition and keep a legal way to finish
    /// the turn even for a protected capital that cannot be razed.
    pub(in crate::game) fn league_requires_raze(&self, pid: usize, city: &City) -> bool {
        self.base_ruleset == BaseRuleset::CplPractice
            && self.league_city_state_kept(pid)
            && city
                .captured_from
                .is_some_and(|defeated| self.league_city_state_conquest(city.id, defeated))
            && self.city_can_be_razed_by(pid, city)
    }

    /// Count the actual Keep decision. Loyalty and peaceful absorption
    /// do not spend the allowance. Losing the city never resets it.
    pub(super) fn note_league_city_state_keep(&mut self, pid: usize, cid: u32, defeated: usize) {
        if self.league_team_seat(pid) && self.league_city_state_conquest(cid, defeated) {
            bump(&mut self.players[pid], KEPT);
            self.players[pid]
                .counters
                .insert(format!("city_state_kept_turn:{cid}"), i64::from(self.turn));
        }
    }

    pub(crate) fn league_city_state_kept(&self, pid: usize) -> bool {
        self.league_team_seat(pid) && self.players[pid].counters.get(KEPT).is_some()
    }

    /// After keeping one city-state, allow a further conquest only where
    /// the game can enforce the required raze. Protected capitals can never
    /// satisfy that condition.
    pub(crate) fn league_capture_would_force_keep(&self, pid: usize, city: &City) -> bool {
        self.players[city.owner].is_city_state()
            && self.league_city_state_kept(pid)
            && !(self.base_ruleset == BaseRuleset::CplPractice
                && self.city_could_be_razed_by(pid, city))
    }

    /// Only melee units can take the city. A low damage forecast does
    /// not guarantee that a melee blow will leave it standing.
    pub(in crate::game) fn league_city_state_strike_spent(&self, uid: u32, target: Pos) -> bool {
        self.turn_structure == TurnStructure::Simultaneous
            && self.city_at(target).is_some_and(|id| {
                self.units.get(&uid).is_some_and(|u| {
                    self.league_capture_would_force_keep(u.owner, &self.cities[&id])
                        && self.rules.units[u.kind].is_melee_capable()
                })
            })
    }
}

#[cfg(test)]
mod cash_tests;

#[cfg(test)]
mod tests;
