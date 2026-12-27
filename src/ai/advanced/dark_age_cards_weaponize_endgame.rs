//! `dark-age-cards-weaponize-endgame`: slot high-leverage late-game Dark Age
//! policies (`automated_workforce`, `flower_power`, `cyber_warfare`) when
//! offered in a Dark Age and their victory payoff outweighs their drawback.
//!
//! **Why.** In Series 3 Games 5 and 6, three of our four surviving late-game
//! seats entered back-to-back Dark Ages at turns 175-200. The rules engine
//! already implements all three Atomic/Information Dark Age powerhouses, yet
//! `policies/deck.rs` never slots them:
//! - `automated_workforce`: `+20%` Production toward ALL projects (Space Race
//!   launches, Lagrange/Terrestrial Lasers, Carbon Recapture, competitions),
//!   costing `-1` Amenity and `-5` Loyalty/turn.
//! - `flower_power`: `+50%` Rock Band concert Tourism while preserving Rock
//!   Band Faith cost, at peace on a Culture seat.
//! - `cyber_warfare`: `+10` Combat Strength vs Information/Future units during
//!   late-game major wars.
//!
//! **What the gene does.** When enabled on a planning controller during a Dark
//! Age where each card is offered (`spec.offered(&player.age, g.world_era)`):
//! - Slots `automated_workforce` while any city queues a Space Race project,
//!   `carbon_recapture`, or World Congress competition, provided every city has
//!   `loyalty >= 75.0` and fewer than two cities are Displeased (`surplus < 0`).
//! - Slots `flower_power` on a Culture seat at peace (no major war and no
//!   recently attacked city) that holds a Rock Band or `cold_war` + `>= 400`
//!   Faith.
//! - Slots `cyber_warfare` during a major war at `world_era >= 7`.
//!
//! Strictly off by default; `AdvancedAi::legacy()` and frozen rival chairs
//! remain bit-identical.

use super::*;

impl AdvancedAi {
    /// Append eligible endgame Dark Age powerhouses to `timely` when offered.
    /// Exact no-op while the gene is off.
    pub(super) fn add_endgame_dark_age_cards(
        &self,
        g: &Game,
        pid: usize,
        objective: GrandStrategy,
        at_major_war: bool,
        cities: &[u32],
        timely: &mut Vec<&'static str>,
    ) {
        if !self.dark_age_cards_weaponize_endgame || !self.plays_planning_rules() {
            return;
        }
        let player = &g.players[pid];
        let offered = |card: &str| {
            g.rules
                .policies
                .get(card)
                .is_some_and(|spec| spec.offered(&player.age, g.world_era))
        };

        // 1. `automated_workforce`: +20% Production toward all projects when
        //    Space projects, Carbon Recapture, or competitions are queued and
        //    Loyalty/Amenities absorb the -5 Loyalty / -1 Amenity cost.
        if offered("automated_workforce") {
            let has_key_project = cities.iter().any(|cid| {
                g.cities[cid].queue.first().is_some_and(|head| {
                    matches!(head, Item::Project { project } if Game::is_space_project(project)
                        || *project == "carbon_recapture"
                        || g.rules
                            .projects
                            .get(project)
                            .is_some_and(|spec| spec.requires_host_competition()))
                })
            });
            if has_key_project {
                let already = player
                    .policies
                    .contains(&crate::name!("automated_workforce"));
                let loyalty_ok = cities.iter().all(|cid| g.cities[cid].loyalty >= 75.0);
                let _memo = g.query_memo();
                let short_cities = cities
                    .iter()
                    .filter(|cid| {
                        let surplus = g.city_amenity_surplus(&g.cities[cid]);
                        let after = if already { surplus } else { surplus - 1 };
                        after < 0
                    })
                    .count();
                if loyalty_ok && short_cities < 2 {
                    timely.push("automated_workforce");
                }
            }
        }

        // 2. `flower_power`: +50% Rock Band concert Tourism for peaceful
        //    Culture seats actively fielding or buying Rock Bands.
        let culture_lane = objective == GrandStrategy::Culture
            || self.active_victory_target(g) == Some(VictoryTarget::Culture);
        if offered("flower_power") && culture_lane && !at_major_war {
            let safe_cities = cities.iter().all(|cid| {
                let c = &g.cities[cid];
                c.last_attacked == 0 || g.turn.saturating_sub(c.last_attacked) > 4
            });
            let has_band = g
                .player_unit_ids(pid)
                .into_iter()
                .any(|uid| g.units[&uid].kind == "rock_band");
            let band_ready =
                player.civics.contains(&crate::name!("cold_war")) && player.faith >= 400.0;
            if safe_cities && (has_band || band_ready) {
                timely.push("flower_power");
            }
        }

        // 3. `cyber_warfare`: +10 Combat Strength vs Information/Future units
        //    during active Information/Future major wars.
        if offered("cyber_warfare") && at_major_war && g.world_era >= 7 {
            timely.push("cyber_warfare");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dark_age_board() -> (Game, Vec<u32>) {
        let mut g = Game::new_with(crate::game::GameOptions::new(2, 24, 16, 202_001, 200, 0));
        let settler = g
            .player_unit_ids(0)
            .into_iter()
            .find(|uid| g.units[uid].kind == "settler")
            .unwrap();
        g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
        let cids = g.player_city_ids(0);
        g.world_era = 7;
        g.players[0].age = "dark".to_string();
        g.cities.get_mut(&cids[0]).unwrap().loyalty = 100.0;
        let cur = g.city_amenity_surplus(&g.cities[&cids[0]]);
        std::sync::Arc::make_mut(&mut g.observed_city_amenity_adjustments).insert(cids[0], 3 - cur);
        g.board_written();
        (g, cids)
    }

    #[test]
    fn dark_age_cards_weaponize_endgame_is_opt_in_and_off_in_legacy_and_frozen() {
        assert!(!AdvancedAi::new().dark_age_cards_weaponize_endgame);
        assert!(!AdvancedAi::legacy().dark_age_cards_weaponize_endgame);

        let (g, cids) = dark_age_board();
        let mut frozen = AdvancedAi::targeting(VictoryTarget::Domination);
        frozen.enable_dark_age_cards_weaponize_endgame();
        frozen.set_rival_rules_frozen();
        let mut timely = Vec::new();
        frozen.add_endgame_dark_age_cards(&g, 0, GrandStrategy::Conquest, true, &cids, &mut timely);
        assert!(timely.is_empty());
    }

    #[test]
    fn slots_automated_workforce_flower_power_and_cyber_warfare_when_appropriate() {
        let (mut g, cids) = dark_age_board();
        let off = AdvancedAi::targeting(VictoryTarget::Science);
        let mut on = AdvancedAi::targeting(VictoryTarget::Science);
        on.enable_dark_age_cards_weaponize_endgame();

        // 1. Space project queued -> automated_workforce.
        g.cities
            .get_mut(&cids[0])
            .unwrap()
            .queue
            .push(Item::Project {
                project: crate::name!("exoplanet_expedition"),
            });
        let mut t_off = Vec::new();
        off.add_endgame_dark_age_cards(&g, 0, GrandStrategy::Science, false, &cids, &mut t_off);
        assert!(t_off.is_empty());

        let mut t_on = Vec::new();
        on.add_endgame_dark_age_cards(&g, 0, GrandStrategy::Science, false, &cids, &mut t_on);
        assert!(t_on.contains(&"automated_workforce"));

        // 2. Peaceful Culture seat with cold_war + Faith -> flower_power.
        g.players[0].civics.insert(crate::name!("cold_war"));
        g.players[0].faith = 600.0;
        let mut cul = AdvancedAi::targeting(VictoryTarget::Culture);
        cul.enable_dark_age_cards_weaponize_endgame();
        let mut t_cul = Vec::new();
        cul.add_endgame_dark_age_cards(&g, 0, GrandStrategy::Culture, false, &cids, &mut t_cul);
        assert!(t_cul.contains(&"flower_power"));

        // At war, flower_power stands down and cyber_warfare activates.
        let mut t_war = Vec::new();
        cul.add_endgame_dark_age_cards(&g, 0, GrandStrategy::Culture, true, &cids, &mut t_war);
        assert!(!t_war.contains(&"flower_power"));
        assert!(t_war.contains(&"cyber_warfare"));
    }
}
