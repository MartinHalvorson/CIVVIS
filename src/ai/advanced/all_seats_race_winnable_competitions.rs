//! `all-seats-race-winnable-competitions`: extend the trailing-only,
//! multi-city-shared competition claim (`Some(true)` in
//! `diplo_competition_claim.rs`) to assigned Diplomatic seats
//! (`VictoryTarget::Diplomacy`) and adaptive seats (`None`) whenever
//! Diplomatic Victory is enabled.
//!
//! **Why.** In `diplo_competition_claim.rs::competition_claim_races`,
//! `racer-seat-claims-the-competition` is on in production only for Science,
//! Culture, and Religion seats, while `diplo-seat-claims-the-competition`
//! (which spammed projects unconditionally even when already in first place)
//! remains off. As a result, assigned Diplomatic seats and adaptive seats
//! return `None` and never claim `train_athletes` (World Games `+1` DVP),
//! `train_astronauts` (International Space Station `+1` DVP + `+40%` Space
//! Race Production), or `send_aid` (`+2` DVP) even when trailing by a single
//! finishable project. Using the surgical trailing-only rule (`Some(true)`)
//! claims only while behind and stops the moment the seat takes first place.
//!
//! Strictly off by default; `AdvancedAi::legacy()` and frozen rival chairs
//! remain bit-identical.

use super::*;

impl AdvancedAi {
    /// Return `Some(true)` (the surgical trailing-only competition claim) for
    /// assigned Diplomatic seats and adaptive seats when
    /// `all-seats-race-winnable-competitions` is on and Diplomatic Victory is
    /// enabled. Returns `None` while off or for other lanes.
    pub(super) fn all_seats_competition_races(&self, g: &Game) -> Option<bool> {
        if !self.all_seats_race_winnable_competitions
            || !self.plays_planning_rules()
            || !g.victory_conditions.diplomatic
        {
            return None;
        }
        match self.active_victory_target(g) {
            Some(VictoryTarget::Diplomacy) | None => Some(true),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn diplo_game() -> Game {
        let mut g = Game::new_full(2, 24, 16, 251_001, 200, 0, false);
        g.victory_conditions.diplomatic = true;
        g
    }

    #[test]
    fn all_seats_competitions_is_opt_in_and_off_in_legacy_and_frozen() {
        assert!(!AdvancedAi::new().all_seats_race_winnable_competitions);
        assert!(!AdvancedAi::legacy().all_seats_race_winnable_competitions);

        let g = diplo_game();
        let mut frozen = AdvancedAi::targeting(VictoryTarget::Diplomacy);
        frozen.enable_all_seats_race_winnable_competitions();
        frozen.set_rival_rules_frozen();
        assert_eq!(frozen.all_seats_competition_races(&g), None);
    }

    #[test]
    fn enables_trailing_race_for_diplomacy_and_adaptive_and_spares_domination() {
        let g = diplo_game();

        let mut diplo = AdvancedAi::targeting(VictoryTarget::Diplomacy);
        assert_eq!(diplo.all_seats_competition_races(&g), None);
        diplo.enable_all_seats_race_winnable_competitions();
        assert_eq!(diplo.all_seats_competition_races(&g), Some(true));

        let mut adaptive = AdvancedAi::new();
        adaptive.enable_all_seats_race_winnable_competitions();
        assert_eq!(adaptive.all_seats_competition_races(&g), Some(true));

        let mut dom = AdvancedAi::targeting(VictoryTarget::Domination);
        dom.enable_all_seats_race_winnable_competitions();
        assert_eq!(dom.all_seats_competition_races(&g), None);
    }
}
