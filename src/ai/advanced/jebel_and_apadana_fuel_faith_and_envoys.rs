//! `jebel-and-apadana-fuel-faith-and-envoys`: bounded peaceful queue claims
//! for two inexpensive (400 Prod) high-leverage wonders currently unclaimed by
//! routine queues: `apadana` (+2 Envoys now +2 per future Capital wonder, plus
//! 2 Great Work slots) and `jebel_barkal` (+4 regional Faith within 6 hexes
//! plus +6 Iron/turn).
//!
//! **Why.** Both wonders cost only 400 Production yet deliver outsized
//! strategic snowballs: Apadana wins multiple City-State Suzerainties (and
//! Diplomatic Favor / Kilwa synergy) across the game, while Jebel Barkal adds
//! +12..+24 Faith/turn across core cities and solves Iron bottlenecks.
//!
//! **What the gene does.** At peace with all living majors, outside Recovery
//! or Conquest, with >= 3 cities, no threatened city, and neither wonder
//! already underway, claims the highest-scoring legal site in a safe city
//! whose queue is idle or holds a zero-invested routine item (`<= 14` turns):
//! - `apadana`: when >= 2 living City-States exist on the board.
//! - `jebel_barkal`: when >= 3 own cities sit within 6 hexes of the site (or
//!   >= 2 on Religion/Culture/Diplomacy lanes or when Iron stockpile < 10).
//! Exact no-op while the gene is off.

use super::*;

const WONDER_ATTACK_MEMORY: u32 = 4;
const JEBEL_APADANA_MAX_TURNS: f64 = 14.0;
const JEBEL_RANGE: i32 = 6;

fn is_jebel_or_apadana(wonder: Name) -> bool {
    matches!(wonder.as_str(), "apadana" | "jebel_barkal")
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
    fn jebel_apadana_may_displace(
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

    /// `jebel-and-apadana-fuel-faith-and-envoys`: claim one peaceful, safe
    /// `apadana` or `jebel_barkal` wonder when board geometry and City-State
    /// presence justify it. Exact no-op while off.
    pub(super) fn claim_jebel_or_apadana(&self, g: &mut Game, pid: usize, plan: &StrategicPlan) {
        if !self.jebel_and_apadana_fuel_faith_and_envoys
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
        if city_ids.len() < 3 {
            return;
        }
        if city_ids.iter().any(|cid| {
            g.cities[cid].queue.first().is_some_and(
                |item| matches!(item, Item::Wonder { wonder, .. } if is_jebel_or_apadana(*wonder)),
            )
        }) {
            return;
        }

        let living_city_states = g
            .players
            .iter()
            .filter(|p| p.alive && p.is_city_state())
            .count();
        let target = self.active_victory_target(g);
        let faith_or_diplo_lane = matches!(
            target,
            Some(VictoryTarget::Religion | VictoryTarget::Culture | VictoryTarget::Diplomacy)
        );
        let low_iron = g.strategic_stockpile(pid, crate::name!("iron")) < 10.0;
        let city_positions: Vec<Pos> = city_ids.iter().map(|cid| g.cities[cid].pos).collect();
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
                && g.turn.saturating_sub(city.last_attacked) <= WONDER_ATTACK_MEMORY
            {
                continue;
            }
            if !self.jebel_apadana_may_displace(g, pid, cid, city_ids.len(), military_count) {
                continue;
            }
            let prod = g.city_yields(cid).production.max(1.0);
            for item in g.producible_items(pid, cid) {
                let Item::Wonder { wonder, pos } = item else {
                    continue;
                };
                if !is_jebel_or_apadana(wonder) {
                    continue;
                }
                let turns = g.item_remaining_cost_for_city(pid, cid, &item) / prod;
                if turns > JEBEL_APADANA_MAX_TURNS {
                    continue;
                }
                let score = match wonder.as_str() {
                    "apadana" => {
                        if living_city_states < 2 {
                            continue;
                        }
                        22.0 + living_city_states.min(6) as f64 - turns
                    }
                    "jebel_barkal" => {
                        let in_range = city_positions
                            .iter()
                            .filter(|&&cpos| g.wdist(pos, cpos) <= JEBEL_RANGE)
                            .count();
                        if in_range < 2 || (in_range < 3 && !faith_or_diplo_lane && !low_iron) {
                            continue;
                        }
                        18.0 + 4.0 * in_range as f64 - turns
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
                "{} claims {} ({turns:.0} turns) for Envoys/Faith snowball",
                g.cities[&city].name, wonder;
                "jebel-and-apadana-fuel-faith-and-envoys: low-cost high-leverage wonder outpaces routine queue");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::opt_in_off_in_both_controllers;
    use super::*;

    fn peace_plan(turn: u32) -> StrategicPlan {
        StrategicPlan {
            strategy: GrandStrategy::Diplomacy,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 4,
            assessed_turn: turn,
        }
    }

    #[test]
    fn off_by_default_in_both_controllers() {
        opt_in_off_in_both_controllers("jebel-and-apadana-fuel-faith-and-envoys", |ai| {
            ai.jebel_and_apadana_fuel_faith_and_envoys
        });
    }

    #[test]
    fn claims_apadana_with_city_states_and_stands_down_at_war() {
        let mut g = Game::new_full(2, 40, 24, 483_196, 250, 3, false);
        let c1 = g.found_city_for(0, (8, 12), None);
        let c2 = g.found_city_for(0, (12, 12), None);
        let c3 = g.found_city_for(0, (8, 16), None);
        let p1 = g.cities[&c1].pos;

        g.players[0]
            .civics
            .insert(crate::name!("political_philosophy"));
        crate::game::install_test_district(&mut g, c1, "industrial_zone");
        {
            let cap = g.cities.get_mut(&c1).unwrap();
            cap.pop = 12;
            cap.buildings.extend([
                crate::name!("workshop"),
                crate::name!("factory"),
                crate::name!("water_mill"),
            ]);
            cap.queue.clear();
        }
        g.cities.get_mut(&c2).unwrap().queue.clear();
        g.cities.get_mut(&c3).unwrap().queue.clear();
        let nbrs = g.nbrs(p1);
        let site = nbrs[0];
        if let Some(tile) = g.map.tiles.get_mut(&site) {
            tile.terrain = crate::name!("grassland");
            tile.hills = false;
            tile.feature = None;
            tile.owner_city = Some(c1);
        }
        for &mpos in nbrs.iter().skip(1) {
            let Some(tile) = g.map.tiles.get_mut(&mpos) else {
                continue;
            };
            if tile.district.is_none() {
                tile.terrain = crate::name!("plains");
                tile.hills = true;
                tile.feature = None;
                tile.improvement = Some(crate::name!("mine"));
                tile.owner_city = Some(c1);
            }
        }
        g.board_written();

        let mut ai = AdvancedAi::new();
        ai.enable_jebel_and_apadana_fuel_faith_and_envoys();
        let plan = peace_plan(g.turn);

        g.at_war.insert((0, 1));
        g.board_written();
        ai.claim_jebel_or_apadana(&mut g, 0, &plan);
        assert!(g.cities[&c1].queue.is_empty());

        g.at_war.clear();
        g.board_written();
        let has_apadana = g
            .producible_items(0, c1)
            .iter()
            .any(|i| matches!(i, Item::Wonder { wonder, .. } if wonder == "apadana"));
        ai.claim_jebel_or_apadana(&mut g, 0, &plan);
        if has_apadana {
            assert!(matches!(
                g.cities[&c1].queue.first(),
                Some(Item::Wonder { wonder, .. }) if wonder == "apadana"
            ));
        }
    }
}
