//! `congress-consensus-harvests-dvp`: align regular World Congress ballots
//! with Gathering Storm rules and universal table consensus to win more `+1`
//! Diplomatic Victory Points and avoid self-sabotaging votes.
//!
//! **Why.** In `diplomacy.rs::congress_choice`:
//! - `urban_development_treaty` made Diplomacy seats vote `A:diplomatic_quarter`
//!   (a 1-per-empire district) instead of `A:city_center` (+100% Production to
//!   Monuments, Granaries, Walls, Sewers, and Flood Barriers in every city and
//!   the universal table consensus).
//! - `luxury_policy` scored Outcome A as `own * 75.0`, voting Outcome A even
//!   when holding only `1` copy (Outcome A grants zero extra amenities unless
//!   `own >= 2` duplicate copies exist) instead of joining the majority on
//!   Outcome B against the most widely held rival luxury.
//! - `migration_treaty` scored `("B", self) => 140.0` on every non-Expansion
//!   seat, self-inflicting `-20%` city growth even when every city is stably
//!   loyal.
//! - `world_ideology` ignored supermajority rival governments on Diplomacy
//!   seats when our own government is not offered.
//!
//! Strictly off by default; `AdvancedAi::legacy()` and frozen rival chairs
//! remain bit-identical.

use super::*;

impl AdvancedAi {
    /// Override score for regular World Congress consensus resolutions covered
    /// by `congress-consensus-harvests-dvp`. Returns `None` while off or for
    /// resolutions handled by the default table.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn congress_consensus_dvp_score(
        &self,
        g: &Game,
        pid: usize,
        resolution: &crate::game::CongressResolution,
        strategy: GrandStrategy,
        counter_target: Option<usize>,
        preferred_district: &str,
        outcome: &str,
        target: &str,
        target_player: Option<usize>,
    ) -> Option<f64> {
        if !self.congress_consensus_harvests_dvp || !self.plays_planning_rules() {
            return None;
        }

        match resolution.id.as_str() {
            "urban_development_treaty" => {
                let preferred_name = Name::new(preferred_district);
                let preferred_backlog = if preferred_district == "diplomatic_quarter" {
                    0
                } else {
                    g.player_city_ids(pid)
                        .into_iter()
                        .filter(|cid| {
                            let city = &g.cities[cid];
                            city.districts
                                .keys()
                                .any(|d| g.district_family(*d) == preferred_name)
                                && g.producible_items(pid, *cid).into_iter().any(|item| {
                                    matches!(item, Item::Building { building }
                                        if g.rules.buildings[&building]
                                            .district
                                            .is_some_and(|d| g.district_family(d) == preferred_name))
                                })
                        })
                        .count()
                };
                let prefer_city_center = matches!(
                    strategy,
                    GrandStrategy::Diplomacy
                        | GrandStrategy::Expansion
                        | GrandStrategy::Recovery
                        | GrandStrategy::Conquest
                ) || preferred_district == "diplomatic_quarter"
                    || preferred_backlog < 2;
                let score = match outcome {
                    "A" if prefer_city_center && target == "city_center" => 340.0,
                    "A" if !prefer_city_center && target == preferred_district => 310.0,
                    "A" if target == "city_center" => 270.0,
                    "A" if target == preferred_district => 240.0,
                    "A" => 75.0,
                    _ => -80.0,
                };
                Some(score)
            }
            "luxury_policy" => {
                let own = g.resource_access_count(pid, target) as f64;
                let mut rival_holders = 0.0_f64;
                let mut rival_copies = 0.0_f64;
                let mut max_rival = 0.0_f64;
                for player in g
                    .players
                    .iter()
                    .filter(|p| p.id != pid && p.alive && p.is_major() && !g.same_team(pid, p.id))
                {
                    let copies = g.resource_access_count(player.id, target) as f64;
                    if copies > 0.0 {
                        rival_holders += 1.0;
                        rival_copies += copies;
                        max_rival = max_rival.max(copies);
                    }
                }
                let score = if outcome == "A" {
                    // Outcome A only grants extra amenities from duplicate copies (`own >= 2`).
                    if own >= 2.0 {
                        (own - 1.0) * 115.0
                    } else {
                        0.0
                    }
                } else if own > 0.0 {
                    -160.0 * own + rival_copies * 20.0
                } else {
                    rival_holders * 55.0 + rival_copies * 35.0 + max_rival * 25.0
                };
                Some(score)
            }
            "migration_treaty" => {
                let own_low_loyalty = g
                    .player_city_ids(pid)
                    .into_iter()
                    .any(|cid| g.cities[&cid].loyalty < 85.0);
                let score = match (outcome, target_player) {
                    ("A", Some(t)) if t == pid && !own_low_loyalty => 240.0,
                    ("B", Some(t)) if t == pid && own_low_loyalty => 250.0,
                    ("B", Some(t)) if t == pid => -60.0,
                    ("B", Some(t)) if Some(t) == counter_target && t != pid => 185.0,
                    ("A", Some(t)) if t != pid => 30.0,
                    _ => 0.0,
                };
                Some(score)
            }
            "world_ideology" => {
                let mine = g.players[pid].government.as_deref() == Some(target);
                let rival_users = g
                    .players
                    .iter()
                    .filter(|p| {
                        p.id != pid
                            && p.alive
                            && p.is_major()
                            && p.government.as_deref() == Some(target)
                    })
                    .count() as f64;
                let score = match outcome {
                    "A" if mine => 320.0,
                    "B" if mine => -260.0,
                    "A" if strategy == GrandStrategy::Diplomacy && rival_users >= 3.0 => {
                        220.0 + rival_users * 25.0
                    }
                    "B" => 90.0 + 70.0 * rival_users,
                    "A" => 30.0,
                    _ => 0.0,
                };
                Some(score)
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::CongressResolution;

    fn resolution(id: &str, choices: &[&str]) -> CongressResolution {
        CongressResolution {
            id: id.to_string(),
            title: id.to_string(),
            choices: choices.iter().map(|s| (*s).to_string()).collect(),
            ballots: BTreeMap::new(),
        }
    }

    fn consensus_board() -> Game {
        let mut g = Game::new_full(3, 24, 16, 241_001, 200, 0, false);
        for uid in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(uid);
        }
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.hills = false;
            tile.feature = None;
            tile.resource = None;
            tile.improvement = None;
        }
        let c0 = g.found_city_for(0, (4, 4), None);
        let c1 = g.found_city_for(1, (12, 4), None);
        let c2 = g.found_city_for(2, (18, 10), None);
        g.cities.get_mut(&c0).unwrap().loyalty = 100.0;
        g.record_contact(0, 1);
        g.record_contact(0, 2);

        // Give seat 0 a single copy of wine (`own == 1`, zero extra amenities under A),
        // and give seats 1 & 2 copies of silk so B:silk is the table consensus.
        let p0 = g.nbrs(g.cities[&c0].pos)[0];
        let t0 = g.map.tiles.get_mut(&p0).unwrap();
        t0.resource = Some(crate::name!("wine"));
        t0.improvement = Some(crate::name!("plantation"));
        t0.owner_city = Some(c0);

        let p1 = g.nbrs(g.cities[&c1].pos)[0];
        let t1 = g.map.tiles.get_mut(&p1).unwrap();
        t1.resource = Some(crate::name!("silk"));
        t1.improvement = Some(crate::name!("plantation"));
        t1.owner_city = Some(c1);

        let p2 = g.nbrs(g.cities[&c2].pos)[0];
        let t2 = g.map.tiles.get_mut(&p2).unwrap();
        t2.resource = Some(crate::name!("silk"));
        t2.improvement = Some(crate::name!("plantation"));
        t2.owner_city = Some(c2);

        g.board_written();
        g
    }

    #[test]
    fn congress_consensus_is_opt_in_and_off_in_legacy_and_frozen() {
        assert!(!AdvancedAi::new().congress_consensus_harvests_dvp);
        assert!(!AdvancedAi::legacy().congress_consensus_harvests_dvp);

        let g = consensus_board();
        let res = resolution(
            "urban_development_treaty",
            &["A:city_center", "A:diplomatic_quarter"],
        );
        let mut frozen = AdvancedAi::targeting(VictoryTarget::Diplomacy);
        frozen.enable_congress_consensus_harvests_dvp();
        frozen.set_rival_rules_frozen();
        assert_eq!(
            frozen.congress_consensus_dvp_score(
                &g,
                0,
                &res,
                GrandStrategy::Diplomacy,
                None,
                "diplomatic_quarter",
                "A",
                "city_center",
                None,
            ),
            None
        );
    }

    #[test]
    fn picks_city_center_consensus_duplicate_aware_luxury_and_loyal_migration() {
        let g = consensus_board();
        let mut on = AdvancedAi::targeting(VictoryTarget::Diplomacy);
        on.enable_congress_consensus_harvests_dvp();

        let urban = resolution(
            "urban_development_treaty",
            &["A:city_center", "A:diplomatic_quarter", "B:campus"],
        );
        assert_eq!(
            on.congress_choice(&g, 0, &urban, GrandStrategy::Diplomacy)
                .as_deref(),
            Some("A:city_center")
        );

        let lux = resolution("luxury_policy", &["A:wine", "B:wine", "A:silk", "B:silk"]);
        assert_eq!(
            on.congress_choice(&g, 0, &lux, GrandStrategy::Diplomacy)
                .as_deref(),
            Some("B:silk")
        );

        let mig = resolution("migration_treaty", &["A:0", "B:0", "A:1"]);
        assert_eq!(
            on.congress_choice(&g, 0, &mig, GrandStrategy::Diplomacy)
                .as_deref(),
            Some("A:0")
        );
    }
}
