//! On the Science route to Monarchy, take an inspired Recorded History
//! while the standing Campuses can use Natural Philosophy.
//!
//! In civvis-t12-20261220T151253Z at turn 60, three Campuses had earned
//! the inspiration. The value comparison took Theology with no Holy Site
//! and left Recorded History to turn 65. Divine Right needs Theology and
//! Civil Service, which in turn needs Recorded History. Both are already
//! on the route (Base/Assets/Gameplay/Data/Civics.xml, lines 146 and
//! 152-153). Natural Philosophy opens at Recorded History (Policies.xml,
//! line 152).

use super::*;

impl AdvancedAi {
    /// Reorder two legal prerequisites only. Keep the first government,
    /// religion goals, military emergencies and the later Eureka check.
    pub(super) fn history_before_theology(
        &self,
        g: &Game,
        pid: usize,
        objective: GrandStrategy,
        goal: &str,
        steps: &[Name],
        pick: Option<Name>,
    ) -> Option<Name> {
        let history = crate::name!("recorded_history");
        let theology = crate::name!("theology");
        let player = &g.players[pid];
        if pick != Some(theology)
            || objective != GrandStrategy::Science
            || goal != "divine_right"
            || !steps.contains(&history)
            || !player.boosted_civics.contains(&history)
            || player.religion.is_some()
            || player.prophet_pending
            || g.culture_left(pid, history) > g.culture_left(pid, theology)
        {
            return pick;
        }
        let mut campuses = 0;
        let mut science = 0.0;
        for city in g.cities.values().filter(|c| c.owner == pid) {
            for (&district, &pos) in &city.districts {
                let family = g.district_family(district);
                if family == "holy_site" {
                    return pick;
                }
                if family == "campus" && g.map.get(pos).is_some_and(|tile| !tile.pillaged) {
                    campuses += 1;
                    science += g.district_yields(district, pos).science;
                }
            }
        }
        if campuses < 2 || science <= 0.0 {
            return pick;
        }
        think!(self.journal(), Research, Decision,
               "Adopting Recorded History before Theology";
               "beeline-orders-by-value: both lead to Divine Right, {campuses} Campuses stand for {science:.1} adjacency Science and no Holy Site stands");
        Some(history)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn board() -> (Game, AdvancedAi) {
        let mut g = Game::new_full(2, 36, 20, 95_344, 250, 0, false);
        g.units.clear();
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.resource = None;
            tile.hills = false;
        }
        g.turn = 60;
        g.current = 0;
        g.players[0].civ = "Rome".to_string();
        for x in [5, 15] {
            let cid = g.found_city_for(0, (x, 5), None);
            let pos = (x + 1, 5);
            let campus = crate::name!("campus");
            g.cities
                .get_mut(&cid)
                .unwrap()
                .districts
                .insert(campus, pos);
            let tile = g.map.tiles.get_mut(&pos).unwrap();
            tile.district = Some(campus);
            tile.owner_city = Some(cid);
            g.map.tiles.get_mut(&(x + 2, 5)).unwrap().terrain = crate::name!("mountain");
            Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
                cid,
                crate::rules::Yields {
                    culture: 10.0,
                    ..Default::default()
                },
            );
        }
        g.players[0].government = Some("classical_republic".to_string());
        g.players[0].civic = None;
        g.players[0].civics = g.rules.civic_ancestors["divine_right"]
            .iter()
            .map(|name| Name::new(name))
            .filter(|name| {
                !matches!(
                    name.as_str(),
                    "theology" | "recorded_history" | "civil_service"
                )
            })
            .collect();
        g.players[0].boosted_civics.clear();
        g.players[0]
            .boosted_civics
            .insert(crate::name!("recorded_history"));
        Arc::make_mut(&mut g.rules)
            .governments
            .retain(|name, _| matches!(name, "chiefdom" | "classical_republic" | "monarchy"));
        let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
        ai.enable_government_ladder_3();
        ai.enable_beeline_orders_by_value();
        (g, ai)
    }

    fn step(g: &Game, ai: &AdvancedAi) -> Option<Name> {
        ai.history_before_theology(
            g,
            0,
            GrandStrategy::Science,
            "divine_right",
            &g.available_civics(0),
            Some(crate::name!("theology")),
        )
    }

    #[test]
    fn two_campuses_take_the_inspired_step_on_the_same_route() {
        let (mut g, ai) = board();
        let plan = StrategicPlan {
            strategy: GrandStrategy::Science,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 6,
            assessed_turn: g.turn,
        };
        let goal = ai.government_ladder_goal(&g, 0, plan.strategy);
        assert_eq!(goal, Some("divine_right"));
        for name in ["theology", "recorded_history"] {
            assert!(g.available_civics(0).contains(&Name::new(name)));
            assert!(ai.civic_leads_to(&g, name, "divine_right"));
        }
        assert_eq!(step(&g, &ai), Some(crate::name!("recorded_history")));
        let mut old = g.clone();
        let mut off = ai.clone();
        off.disable_beeline_orders_by_value();
        off.advanced_research(&mut old, 0, &plan);
        assert_eq!(old.players[0].civic.as_deref(), Some("theology"));

        ai.advanced_research(&mut g, 0, &plan);
        assert_eq!(g.players[0].civic.as_deref(), Some("recorded_history"));
    }

    #[test]
    fn theology_keeps_its_turn_without_the_available_benefit() {
        let (mut g, ai) = board();
        let theology = Some(crate::name!("theology"));
        let history = crate::name!("recorded_history");
        assert_eq!(step(&g, &ai), Some(history));
        g.players[0].boosted_civics.remove(&history);
        assert_eq!(step(&g, &ai), theology);
        g.players[0].boosted_civics.insert(history);
        g.players[0].boosted_civics.insert(crate::name!("theology"));
        assert_eq!(step(&g, &ai), theology, "Theology now costs less");
        g.players[0]
            .boosted_civics
            .remove(&crate::name!("theology"));
        g.map.tiles.get_mut(&(6, 5)).unwrap().pillaged = true;
        assert_eq!(step(&g, &ai), theology, "one working Campus");
        g.map.tiles.get_mut(&(6, 5)).unwrap().pillaged = false;
        for x in [7, 17] {
            g.map.tiles.get_mut(&(x, 5)).unwrap().terrain = crate::name!("grassland");
        }
        assert_eq!(step(&g, &ai), theology, "zero total adjacency");
    }

    #[test]
    fn a_faith_commitment_or_different_route_keeps_the_original_pick() {
        let (mut g, ai) = board();
        let theology = Some(crate::name!("theology"));
        let steps = g.available_civics(0);
        let other = Some(crate::name!("defensive_tactics"));
        let science = GrandStrategy::Science;
        assert_eq!(
            ai.history_before_theology(&g, 0, science, "divine_right", &steps, other),
            other
        );
        assert_eq!(
            ai.history_before_theology(&g, 0, science, "theology", &steps, theology),
            theology
        );
        assert_eq!(
            ai.history_before_theology(&g, 0, science, "divine_right", &[], theology),
            theology
        );
        assert_eq!(
            ai.history_before_theology(
                &g,
                0,
                GrandStrategy::Religion,
                "divine_right",
                &steps,
                theology
            ),
            theology
        );
        g.players[0].prophet_pending = true;
        assert_eq!(step(&g, &ai), theology);
        g.players[0].prophet_pending = false;
        let cid = g.player_city_ids(0)[1];
        g.cities
            .get_mut(&cid)
            .unwrap()
            .districts
            .insert(crate::name!("holy_site"), (15, 6));
        assert_eq!(step(&g, &ai), theology);
    }
}
