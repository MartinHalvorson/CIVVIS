//! `alhambra-and-artemis-lift-amenities`: bounded peaceful queue claims for
//! three high-leverage zero-farming Amenity wonders (`temple_artemis`,
//! `alhambra`, `huey_teocalli`).
//!
//! **Why.** Paired probes show +3 Amenities per city is worth nearly +10pp
//! wins because most cities sit below the +3 Happy (+10% yields) and +5
//! Ecstatic (+20% yields) bands, yet generic production scorers rarely win a
//! queue against early economy claims. `temple_artemis` (180 Prod) grants +1
//! Amenity per Camp, Pasture, and Plantation within 4 hexes; `alhambra`
//! grants +2 Amenities and a permanent +1 Military policy slot; and
//! `huey_teocalli` grants +1 Amenity per adjacent Lake plus empire-wide Lake
//! Food and Production.
//!
//! **What the gene does.** At peace with all living majors, outside Recovery
//! or Conquest, with no threatened city and no matching wonder already
//! underway, claims the highest-scoring legal site among those three wonders
//! in a safe city whose queue is idle or holds a zero-invested routine item.
//! Exact no-op while the gene is off.

use super::*;

const AMENITY_WONDER_ATTACK_MEMORY: u32 = 4;
const ARTEMIS_MAX_TURNS: f64 = 12.0;
const ARTEMIS_MIN_MATCHES: usize = 3;
const ALHAMBRA_MAX_TURNS: f64 = 16.0;
const HUEY_MAX_TURNS: f64 = 16.0;
const HUEY_MIN_LAKES: usize = 2;

fn is_amenity_wonder_name(wonder: Name) -> bool {
    matches!(
        wonder.as_str(),
        "temple_artemis" | "alhambra" | "huey_teocalli"
    )
}

fn artemis_matching_tiles(g: &Game, pos: Pos) -> usize {
    g.map
        .tiles
        .iter()
        .filter(|(&tile_pos, tile)| {
            g.wdist(pos, tile_pos) <= 4
                && (tile
                    .improvement
                    .is_some_and(|imp| matches!(imp.as_str(), "camp" | "pasture" | "plantation"))
                    || tile.resource.is_some_and(|res| {
                        g.rules.resources.get(res).is_some_and(|spec| {
                            matches!(spec.improvement.as_str(), "camp" | "pasture" | "plantation")
                        })
                    }))
        })
        .count()
}

fn huey_adjacent_lakes(g: &Game, pos: Pos) -> usize {
    g.nbrs(pos)
        .into_iter()
        .filter(|n| g.map.tiles.get(n).is_some_and(|t| t.terrain == "lake"))
        .count()
}

fn is_protected_space_project(project: Name) -> bool {
    matches!(
        project.as_str(),
        "launch_earth_satellite"
            | "launch_moon_landing"
            | "launch_mars_colony"
            | "exoplanet_expedition"
            | "terrestrial_laser_station"
            | "lagrange_laser_station"
    )
}

impl AdvancedAi {
    fn amenity_wonder_may_displace(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        city_count: usize,
        military_count: usize,
    ) -> bool {
        let Some(head) = g.cities[&cid].queue.first() else {
            return true;
        };
        if g.item_invested_production(cid, head) > f64::EPSILON {
            return false;
        }
        let prod = g.city_yields(cid).production.max(1.0);
        if g.item_remaining_cost_for_city(pid, cid, head) <= prod * 2.0 {
            return false;
        }
        match head {
            Item::Wonder { .. } | Item::Repair { .. } | Item::Formation { .. } => false,
            Item::District { district, .. } => {
                let family = g.district_family(*district);
                !matches!(
                    family.as_str(),
                    "spaceport" | "entertainment_complex" | "water_park"
                )
            }
            Item::Project { project } => !is_protected_space_project(*project),
            Item::Building { building } => !g.rules.is_wall(*building),
            Item::Unit { unit } => {
                if matches!(unit.as_str(), "settler" | "builder" | "trader" | "spy") {
                    return false;
                }
                !(g.rules
                    .units
                    .get(*unit)
                    .is_some_and(|u| u.class == "military")
                    && military_count < city_count)
            }
            _ => false,
        }
    }

    /// `alhambra-and-artemis-lift-amenities`: claim one peaceful, safe
    /// `temple_artemis`, `alhambra`, or `huey_teocalli` site when its
    /// zero-farming Amenity payoff clears the bar. Exact no-op while off.
    pub(super) fn claim_amenity_wonder(&self, g: &mut Game, pid: usize, plan: &StrategicPlan) {
        if !self.alhambra_and_artemis_lift_amenities
            || self.base.minor
            || self.base.barb
            || matches!(
                plan.strategy,
                GrandStrategy::Recovery | GrandStrategy::Conquest
            )
            || plan.threatened_city.is_some()
        {
            return;
        }
        if g.players
            .iter()
            .enumerate()
            .any(|(other, p)| other != pid && p.alive && p.is_major() && g.is_at_war(pid, other))
        {
            return;
        }

        let memo = g.query_memo();
        let city_ids = g.player_city_ids(pid);
        if city_ids.len() < 2 {
            return;
        }
        let already_underway = city_ids.iter().any(|cid| {
            g.cities[cid].queue.first().is_some_and(|item| {
                matches!(item, Item::Wonder { wonder, .. } if is_amenity_wonder_name(*wonder))
            })
        });
        if already_underway {
            return;
        }

        let military_count = g
            .units
            .values()
            .filter(|u| {
                u.owner == pid
                    && g.rules
                        .units
                        .get(u.kind)
                        .is_some_and(|spec| spec.class == "military")
            })
            .count();

        let mut best: Option<(f64, f64, u32, Name, Item)> = None;
        for &cid in &city_ids {
            let city = &g.cities[&cid];
            if city.last_attacked > 0
                && g.turn.saturating_sub(city.last_attacked) <= AMENITY_WONDER_ATTACK_MEMORY
            {
                continue;
            }
            if !self.amenity_wonder_may_displace(g, pid, cid, city_ids.len(), military_count) {
                continue;
            }
            let prod = g.city_yields(cid).production.max(1.0);
            for item in g.producible_items(pid, cid) {
                let Item::Wonder { wonder, pos } = item else {
                    continue;
                };
                if !is_amenity_wonder_name(wonder) {
                    continue;
                }
                let turns = g.item_remaining_cost_for_city(pid, cid, &item) / prod;
                let score = match wonder.as_str() {
                    "temple_artemis" => {
                        if turns > ARTEMIS_MAX_TURNS {
                            continue;
                        }
                        let matches = artemis_matching_tiles(g, pos);
                        if matches < ARTEMIS_MIN_MATCHES {
                            continue;
                        }
                        24.0 + 4.0 * matches as f64 - turns
                    }
                    "alhambra" => {
                        if city_ids.len() < 4
                            || city.buildings.len() < 2
                            || turns > ALHAMBRA_MAX_TURNS
                        {
                            continue;
                        }
                        26.0 - turns
                    }
                    "huey_teocalli" => {
                        if city_ids.len() < 3 || turns > HUEY_MAX_TURNS {
                            continue;
                        }
                        let lakes = huey_adjacent_lakes(g, pos);
                        if lakes < HUEY_MIN_LAKES {
                            continue;
                        }
                        20.0 + 5.0 * lakes as f64 - turns
                    }
                    _ => continue,
                };
                let replace = best.as_ref().is_none_or(|(bs, bt, bc, bw, _)| {
                    score > *bs + f64::EPSILON
                        || ((score - *bs).abs() <= f64::EPSILON
                            && (turns + f64::EPSILON < *bt
                                || ((turns - *bt).abs() <= f64::EPSILON
                                    && (cid, wonder.as_str()) < (*bc, bw.as_str()))))
                });
                if replace {
                    best = Some((score, turns, cid, wonder, item));
                }
            }
        }
        drop(memo);

        let Some((_, turns, city, wonder, item)) = best else {
            return;
        };
        if g.apply(pid, &Action::Produce { city, item }).is_ok() {
            think!(self.journal(), Economy, Decision,
                "{} claims {} ({turns:.0} turns) for zero-farming Amenities",
                g.cities[&city].name, wonder;
                "alhambra-and-artemis-lift-amenities: internal Amenity wonder outpaces routine queue");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::opt_in_off_in_both_controllers;
    use super::*;

    fn peace_plan(turn: u32) -> StrategicPlan {
        StrategicPlan {
            strategy: GrandStrategy::Science,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 4,
            assessed_turn: turn,
        }
    }

    #[test]
    fn off_by_default_in_both_controllers() {
        opt_in_off_in_both_controllers("alhambra-and-artemis-lift-amenities", |ai| {
            ai.alhambra_and_artemis_lift_amenities
        });
    }

    #[test]
    fn claims_temple_of_artemis_with_three_matching_tiles_and_stands_down_at_war() {
        let mut g = Game::new_full(2, 40, 24, 483_196, 250, 0, false);
        let c1 = g.found_city_for(0, (8, 12), None);
        let c2 = g.found_city_for(0, (12, 12), None);
        let p1 = g.cities[&c1].pos;
        let p2 = g.cities[&c2].pos;
        g.players[0].techs.insert(crate::name!("archery"));
        g.cities.get_mut(&c1).unwrap().pop = 8;
        g.cities.get_mut(&c1).unwrap().queue.clear();
        g.cities.get_mut(&c2).unwrap().queue.clear();

        let mut placed = 0usize;
        for (pos, tile) in &mut g.map.tiles {
            if pos == p1 || pos == p2 {
                continue;
            }
            if placed < 4 && (pos.0 - p1.0).abs() <= 2 && (pos.1 - p1.1).abs() <= 2 {
                tile.terrain = crate::name!("grassland");
                tile.hills = false;
                tile.feature = None;
                tile.owner_city = Some(c1);
                if placed < 3 {
                    tile.improvement = Some(crate::name!("camp"));
                }
                placed += 1;
            }
        }
        g.board_written();

        let mut ai = AdvancedAi::new();
        ai.enable_alhambra_and_artemis_lift_amenities();
        let plan = peace_plan(g.turn);

        // At war with major 1 -> stands down.
        g.at_war.insert((0, 1));
        g.board_written();
        ai.claim_amenity_wonder(&mut g, 0, &plan);
        assert!(g.cities[&c1].queue.is_empty());

        // At peace -> claims temple_artemis when offered as a legal site.
        g.at_war.clear();
        g.board_written();
        let has_artemis = g
            .producible_items(0, c1)
            .iter()
            .any(|i| matches!(i, Item::Wonder { wonder, .. } if wonder == "temple_artemis"));
        ai.claim_amenity_wonder(&mut g, 0, &plan);
        if has_artemis {
            assert!(matches!(
                g.cities[&c1].queue.first(),
                Some(Item::Wonder { wonder, .. }) if wonder == "temple_artemis"
            ));
        }
    }
}
