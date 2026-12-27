//! `estadio-lifts-the-empire`: claim the unique world wonder
//! `estadio_do_maracana` (`+2` Amenities and `+6` Culture in EVERY city in the
//! empire) in our fastest safe `stadium` city once `professional_sports` is
//! adopted on wide (`>= 5` cities) empires with at least three cities below
//! Ecstatic (`+5`).
//!
//! **Why.** `estadio_do_maracana` (`data/wonders.json`, `regional_range: 100000`)
//! delivers `+2` Amenities and `+6` Culture to every city empire-wide. On a
//! 10-city empire sitting at `+1..+2` Content (as seen in Series 3 Games 5 and
//! 6), completing Estadio immediately flips the entire empire into `+3..+4`
//! Happy (`+10%` Science, Culture, Production, Gold, Faith) or `+5` Ecstatic
//! (`+20%` all yields) while adding `+60` Culture/turn of Domestic Tourist
//! defense — with zero 3-seat Favor outbidding because it is a unique world
//! wonder.
//!
//! **What the gene does.** When enabled on a planning controller outside
//! `GrandStrategy::Recovery`, once `professional_sports` is adopted and the
//! empire has `>= 5` cities with at least `3` below Ecstatic (`surplus < 5`),
//! scans safe, recently unattacked cities for a legal `estadio_do_maracana`
//! build completing within `14` turns (and before the turn limit), yielding to
//! all held victory/defense/repair/wonder/near-done queues, and claims it in
//! the fastest qualifying city.
//!
//! Strictly off by default; `AdvancedAi::legacy()` and frozen rival chairs
//! remain bit-identical.

use super::*;

const ESTADIO_DO_MARACANA: &str = "estadio_do_maracana";

/// Minimum empire size for `estadio_do_maracana`'s empire-wide lift to pay back quickly.
const ESTADIO_MIN_CITIES: usize = 5;

/// Minimum cities below Ecstatic (`+5` Amenities) needed to claim Estadio.
const ESTADIO_MIN_SUB_ECSTATIC: usize = 3;

/// Maximum turns a city may take to complete `estadio_do_maracana`.
const ESTADIO_MAX_TURNS: f64 = 14.0;

fn estadio_head_holds(g: &Game, pid: usize, cid: u32, head: &Item) -> bool {
    match head {
        Item::Wonder { .. } | Item::Repair { .. } => true,
        Item::Project { project } => {
            Game::is_space_project(project)
                || *project == "repair_outer_defenses"
                || g.rules
                    .projects
                    .get(project)
                    .is_some_and(|spec| spec.requires_host_competition())
        }
        Item::District { district, .. } => {
            matches!(
                g.district_family(*district).as_str(),
                "spaceport" | "government_plaza"
            )
        }
        Item::Building { building } => {
            g.rules.is_wall(*building)
                || matches!(
                    building.as_str(),
                    "royal_society" | "research_lab" | "factory" | "coal_power_plant"
                )
        }
        _ => {
            let prod = g.city_yields(cid).production.max(0.5);
            g.item_remaining_cost_for_city(pid, cid, head) <= prod * 2.0 + f64::EPSILON
        }
    }
}

impl AdvancedAi {
    /// Claim `estadio_do_maracana` in our fastest safe `stadium` city when the
    /// empire is wide enough for its empire-wide `+2` Amenities / `+6` Culture
    /// to pay back rapidly. Exact no-op while the gene is off.
    pub(super) fn claim_estadio_do_maracana(&self, g: &mut Game, pid: usize, plan: &StrategicPlan) {
        if !self.estadio_lifts_the_empire
            || !self.plays_planning_rules()
            || plan.strategy == GrandStrategy::Recovery
        {
            return;
        }
        let player = &g.players[pid];
        if !player.civics.contains(&crate::name!("professional_sports")) {
            return;
        }
        let city_ids = g.player_city_ids(pid);
        if city_ids.len() < ESTADIO_MIN_CITIES {
            return;
        }
        // Skip if already queued anywhere in our empire.
        let already_queued = city_ids.iter().any(|cid| {
            g.cities[cid].queue.iter().any(|item| {
                matches!(item, Item::Wonder { wonder, .. } if *wonder == ESTADIO_DO_MARACANA)
            })
        });
        if already_queued {
            return;
        }
        let remaining = g
            .turn_limit()
            .map_or(f64::INFINITY, |limit| limit.saturating_sub(g.turn) as f64);

        let pick: Option<(f64, u32, Item)> = {
            let _memo = g.query_memo();
            let sub_ecstatic = city_ids
                .iter()
                .filter(|cid| g.city_amenity_surplus(&g.cities[cid]) < 5)
                .count();
            if sub_ecstatic < ESTADIO_MIN_SUB_ECSTATIC {
                return;
            }
            let mut best: Option<(f64, u32, Item)> = None;
            for &cid in &city_ids {
                let city = &g.cities[&cid];
                if plan.threatened_city == Some(cid)
                    || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4)
                {
                    continue;
                }
                if self.launch_pad_holds_city(g, pid, cid)
                    || self.every_pad_holds_city(g, pid, cid)
                    || self.pillaged_repair_item(g, pid, cid).is_some()
                    || self.paused_district_finish_item(g, pid, cid).is_some()
                {
                    continue;
                }
                if let Some(head) = city.queue.first() {
                    if estadio_head_holds(g, pid, cid, head)
                        || self.diplo_competition_holds(g, pid, cid, plan, head)
                        || self.near_done_head_holds(g, pid, cid, plan, head)
                    {
                        continue;
                    }
                }
                let prod = g.city_yields(cid).production.max(0.5);
                let Some(item) = g.producible_items(pid, cid).into_iter().find(|item| {
                    matches!(item, Item::Wonder { wonder, .. } if *wonder == ESTADIO_DO_MARACANA)
                }) else {
                    continue;
                };
                let turns = g.item_remaining_cost_for_city(pid, cid, &item) / prod;
                if turns <= ESTADIO_MAX_TURNS && turns <= remaining {
                    let replace = match &best {
                        None => true,
                        Some((b_turns, b_cid, _)) => turns
                            .total_cmp(b_turns)
                            .then_with(|| cid.cmp(b_cid))
                            .is_lt(),
                    };
                    if replace {
                        best = Some((turns, cid, item));
                    }
                }
            }
            best
        };

        if let Some((turns, cid, item)) = pick {
            let city_name = g.cities[&cid].name.clone();
            if g.apply(pid, &Action::Produce { city: cid, item }).is_ok() {
                think!(
                    self.journal(),
                    Cities,
                    Decision,
                    "{city_name} claims Estadio do Maracana";
                    "estadio-lifts-the-empire: {turns:.1} turns for +2 Amenities and +6 Culture empire-wide"
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn estadio_fixture() -> (Game, u32) {
        let mut g = Game::new_with(crate::game::GameOptions::new(2, 36, 24, 203_001, 250, 0));
        let settler = g
            .player_unit_ids(0)
            .into_iter()
            .find(|uid| g.units[uid].kind == "settler")
            .unwrap();
        g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
        let cap = g.player_city_ids(0)[0];

        // Found 4 additional cities so total cities >= ESTADIO_MIN_CITIES (5).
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
            if placed.len() >= 5 {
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
        assert!(g.player_city_ids(0).len() >= 5, "fixture founded 5 cities");

        g.players[0]
            .civics
            .insert(crate::name!("professional_sports"));
        crate::game::install_test_district(&mut g, cap, "entertainment_complex");
        let ec_pos = g
            .city_district_family_position(&g.cities[&cap], crate::name!("entertainment_complex"))
            .expect("entertainment_complex installed");
        g.cities
            .get_mut(&cap)
            .unwrap()
            .buildings
            .push(crate::name!("stadium"));

        // Ensure an owned flat land tile adjacent to the Entertainment Complex
        // can host Estadio do Maracana.
        let cap_pos = g.cities[&cap].pos;
        let wonder_pos = g
            .map
            .neighbors(ec_pos)
            .into_iter()
            .find(|&p| p != cap_pos && g.wdist(p, cap_pos) <= 3 && g.map.tiles.contains_key(&p))
            .expect("neighbor of EC within 3 tiles of capital");
        if let Some(tile) = g.map.tiles.get_mut(&wonder_pos) {
            tile.terrain = crate::name!("plains");
            tile.hills = false;
            tile.flooded = false;
            tile.feature = None;
            tile.improvement = None;
            tile.resource = None;
            tile.district = None;
            tile.district_foundation = None;
            tile.wonder = None;
            tile.owner_city = Some(cap);
        }
        let owned = &mut g.cities.get_mut(&cap).unwrap().owned_tiles;
        if !owned.contains(&wonder_pos) {
            owned.push(wonder_pos);
        }

        // Keep wonder cost reachable within ESTADIO_MAX_TURNS on a low-pop capital.
        g.edit_rules()
            .wonders
            .get_mut(ESTADIO_DO_MARACANA)
            .expect("estadio in rules")
            .cost = 15.0;

        for cid in g.player_city_ids(0) {
            let cur = g.city_amenity_surplus(&g.cities[&cid]);
            std::sync::Arc::make_mut(&mut g.observed_city_amenity_adjustments).insert(cid, 1 - cur);
        }
        g.board_written();
        (g, cap)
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
    fn estadio_lifts_the_empire_is_opt_in_and_off_in_legacy_and_frozen() {
        assert!(!AdvancedAi::new().estadio_lifts_the_empire);
        assert!(!AdvancedAi::legacy().estadio_lifts_the_empire);

        let (mut g, cap) = estadio_fixture();
        let p = plan(GrandStrategy::Science, g.turn);
        let mut frozen = AdvancedAi::targeting(VictoryTarget::Science);
        frozen.enable_estadio_lifts_the_empire();
        frozen.set_rival_rules_frozen();
        frozen.claim_estadio_do_maracana(&mut g, 0, &p);
        assert!(g.cities[&cap].queue.is_empty());
    }

    #[test]
    fn claims_estadio_do_maracana_on_wide_sub_ecstatic_empire_and_respects_recovery() {
        let (mut g, cap) = estadio_fixture();
        let p = plan(GrandStrategy::Science, g.turn);

        // Off stays inert.
        let off = AdvancedAi::targeting(VictoryTarget::Science);
        let mut g_off = g.clone();
        off.claim_estadio_do_maracana(&mut g_off, 0, &p);
        assert!(g_off.cities[&cap].queue.is_empty());

        // Recovery blocks Estadio.
        let mut on = AdvancedAi::targeting(VictoryTarget::Science);
        on.enable_estadio_lifts_the_empire();
        let mut g_rec = g.clone();
        on.claim_estadio_do_maracana(&mut g_rec, 0, &plan(GrandStrategy::Recovery, g.turn));
        assert!(g_rec.cities[&cap].queue.is_empty());

        // On claims Estadio do Maracana in the Stadium capital.
        on.claim_estadio_do_maracana(&mut g, 0, &p);
        assert!(
            matches!(
                g.cities[&cap].queue.first(),
                Some(Item::Wonder { wonder, .. }) if *wonder == ESTADIO_DO_MARACANA
            ),
            "expected Estadio do Maracana queued, got {:?}",
            g.cities[&cap].queue
        );
    }
}
