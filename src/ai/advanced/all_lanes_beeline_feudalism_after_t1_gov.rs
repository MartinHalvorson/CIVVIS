//! `all-lanes-beeline-feudalism-after-t1-gov`: route `feudalism` ahead of
//! the Tier-2 government ladder once `political_philosophy` and at least four
//! cities are established, unlocking 5-charge `serfdom` Builders (+67%
//! Builder output) and Feudalism Farm triangles across every lane.
//!
//! **Why.** In Civ VI Gathering Storm, `divine_right` (Monarchy) does not
//! require `feudalism`, and `exploration`/`reformed_church` often prioritize
//! alternate prerequisite branches first. In Series 3 Games 5 and 6, CIVVIS
//! seats ran past turn 150-206 without ever adopting `feudalism`, forfeiting
//! `serfdom` (+2 Builder charges) and Farm-triangle Food growth.
//!
//! **What the gene does.** Inside `research/civic.rs::civic_before_the_next_government`,
//! once `political_philosophy` is owned, the empire holds `>= 4` cities, is
//! not in `Recovery`, and has cleared early opening civics (`drama_poetry` on
//! Culture, `theology` on Religion), returns `Some("feudalism")` until
//! `feudalism` is completed.
//!
//! Strictly off by default; `AdvancedAi::legacy()` and frozen rival chairs
//! remain bit-identical.

use super::*;

const FEUDALISM_MIN_CITIES: usize = 4;

impl AdvancedAi {
    /// Route `feudalism` ahead of Tier-2 governments once Tier-1 government
    /// and four cities are established. Exact `None` while the gene is off.
    pub(super) fn feudalism_after_t1_gov_goal(
        &self,
        g: &Game,
        pid: usize,
        objective: GrandStrategy,
        plan: &StrategicPlan,
    ) -> Option<&'static str> {
        if !self.all_lanes_beeline_feudalism_after_t1_gov
            || !self.plays_planning_rules()
            || plan.strategy == GrandStrategy::Recovery
        {
            return None;
        }
        let civics = &g.players[pid].civics;
        if !civics.contains(&crate::name!("political_philosophy"))
            || civics.contains(&crate::name!("feudalism"))
        {
            return None;
        }
        if g.player_city_ids(pid).len() < FEUDALISM_MIN_CITIES {
            return None;
        }
        if objective == GrandStrategy::Culture && !civics.contains(&crate::name!("drama_poetry")) {
            return None;
        }
        if objective == GrandStrategy::Religion && !civics.contains(&crate::name!("theology")) {
            return None;
        }
        Some("feudalism")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn four_city_t1_board() -> Game {
        let mut g = Game::new_with(crate::game::GameOptions::new(2, 32, 22, 221_001, 200, 0));
        let settler = g
            .player_unit_ids(0)
            .into_iter()
            .find(|uid| g.units[uid].kind == "settler")
            .unwrap();
        g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
        let cap = g.player_city_ids(0)[0];
        let mut placed = vec![g.cities[&cap].pos];
        let candidates: Vec<Pos> = g
            .map
            .tiles
            .iter()
            .filter(|(_, t)| {
                !g.rules.is_water(t)
                    && t.terrain != "mountain"
                    && t.feature.as_deref() != Some("ice")
                    && t.owner_city.is_none()
            })
            .map(|(&p, _)| p)
            .collect();
        for pos in candidates {
            if placed.len() >= 4 {
                break;
            }
            if placed.iter().all(|&other| g.wdist(pos, other) >= 4) {
                let s = g.spawn_unit("settler", 0, pos);
                if g.apply(0, &Action::FoundCity { unit: s }).is_ok() {
                    placed.push(pos);
                } else {
                    g.remove_unit(s);
                }
            }
        }
        assert!(g.player_city_ids(0).len() >= 4);
        g.players[0]
            .civics
            .insert(crate::name!("political_philosophy"));
        g.board_written();
        g
    }

    fn plan(strategy: GrandStrategy, turn: u32) -> StrategicPlan {
        StrategicPlan {
            strategy,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 6,
            assessed_turn: turn,
        }
    }

    #[test]
    fn feudalism_beeline_is_opt_in_and_off_in_legacy_and_frozen() {
        assert!(!AdvancedAi::new().all_lanes_beeline_feudalism_after_t1_gov);
        assert!(!AdvancedAi::legacy().all_lanes_beeline_feudalism_after_t1_gov);

        let g = four_city_t1_board();
        let p = plan(GrandStrategy::Diplomacy, g.turn);
        let mut frozen = AdvancedAi::targeting(VictoryTarget::Diplomacy);
        frozen.enable_all_lanes_beeline_feudalism_after_t1_gov();
        frozen.set_rival_rules_frozen();
        assert_eq!(
            frozen.feudalism_after_t1_gov_goal(&g, 0, GrandStrategy::Diplomacy, &p),
            None
        );
    }

    #[test]
    fn routes_feudalism_after_political_philosophy_and_stands_down_when_owned() {
        let mut g = four_city_t1_board();
        let p = plan(GrandStrategy::Diplomacy, g.turn);
        let off = AdvancedAi::targeting(VictoryTarget::Diplomacy);
        let mut on = AdvancedAi::targeting(VictoryTarget::Diplomacy);
        on.enable_all_lanes_beeline_feudalism_after_t1_gov();

        assert_eq!(
            off.feudalism_after_t1_gov_goal(&g, 0, GrandStrategy::Diplomacy, &p),
            None
        );
        assert_eq!(
            on.feudalism_after_t1_gov_goal(&g, 0, GrandStrategy::Diplomacy, &p),
            Some("feudalism")
        );
        assert_eq!(
            on.feudalism_after_t1_gov_goal(
                &g,
                0,
                GrandStrategy::Diplomacy,
                &plan(GrandStrategy::Recovery, g.turn)
            ),
            None
        );
        g.players[0].civics.insert(crate::name!("feudalism"));
        assert_eq!(
            on.feudalism_after_t1_gov_goal(&g, 0, GrandStrategy::Diplomacy, &p),
            None
        );
    }
}
