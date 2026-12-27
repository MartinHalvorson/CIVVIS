//! `preserve-groves-harvest-breathtaking-tiles`: claim `grove` and `sanctuary`
//! in cities with a standing `preserve` surrounded by high-Appeal unimproved
//! tiles, and claim a `preserve` in peaceful cities where `>= 3` adjacent
//! unimproved tiles will reach Charming/Breathtaking Appeal.
//!
//! **Why.** A `preserve` adds `+1` Appeal to adjacent tiles and `+3` Housing;
//! its `grove` adds `+2 Food, +2 Faith, +2 Culture` to every adjacent
//! Breathtaking unimproved tile (`+1` each on Charming), and `sanctuary` adds
//! `+2 Science, +2 Gold, +2 Production`. Together they deliver `+12..+36`
//! yields/turn while raising Appeal for National Parks, yet previously no claim
//! queued `grove`, `sanctuary`, or high-Appeal `preserve` sites.
//!
//! Strictly off by default; `AdvancedAi::legacy()` and frozen rival chairs
//! remain bit-identical.

use super::*;
use crate::ai::advanced::hint_runs_the_claims::HINT_ATTACK_MEMORY;

const PRESERVE_MAX_TURNS: f64 = 12.0;
const GROVE_MAX_TURNS: f64 = 14.0;
const SANCTUARY_MAX_TURNS: f64 = 16.0;
const PRESERVE_REMAINING_SHARE: f64 = 0.45;
const MAX_EMPIRE_PRESERVES: usize = 2;

impl AdvancedAi {
    /// Claim `grove` / `sanctuary` in standing high-Appeal Preserve cities, or
    /// claim a `preserve` where `>= 3` adjacent unimproved tiles qualify. Exact
    /// no-op while off.
    pub(super) fn claim_preserve_and_groves(
        &mut self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) {
        if !self.preserve_groves_harvest_breathtaking_tiles
            || !self.plays_planning_rules()
            || plan.strategy == GrandStrategy::Recovery
        {
            return;
        }
        let at_major_war = g
            .players
            .iter()
            .any(|p| p.alive && p.is_major() && p.id != pid && g.is_at_war(pid, p.id));
        if at_major_war {
            return;
        }
        let cids = g.player_city_ids(pid);
        let remaining = g.max_turns.saturating_sub(g.turn) as f64;
        if cids.is_empty() || remaining < 8.0 {
            return;
        }

        let preserve = crate::name!("preserve");
        let queue_held = |ai: &Self, g: &Game, cid: u32| -> bool {
            let Some(head) = g.cities[&cid].queue.first() else {
                return false;
            };
            matches!(head, Item::Wonder { .. })
                || matches!(head, Item::Project { project } if Game::is_space_project(project))
                || matches!(head, Item::District { district, .. } if g.district_family(*district) == preserve)
                || matches!(head, Item::Building { building } if *building == "grove" || *building == "sanctuary")
                || ai.early_settler_floor_holds(g, pid, cid, plan)
                || ai.bound_granary_holds(g, pid, cid, plan, head)
                || ai.deterrence_unit_holds(g, pid, head)
                || ai.idle_route_trader_holds(g, pid, cid, plan, head)
                || ai.backlog_builder_holds(g, pid, cid, plan, head)
                || ai.capped_aqueduct_holds(g, pid, cid, plan, head)
                || ai.diplo_wonder_holds(g, pid, cid, plan, head)
                || ai.diplo_competition_holds(g, pid, cid, plan, head)
                || ai.statue_harbor_holds(g, pid, cid, plan, head)
                || ai.near_done_head_holds(g, pid, cid, plan, head)
                || ai.capital_door_defender_holds(g, pid, cid, head)
                || ai.post_peace_defender_holds(g, pid, head)
                || ai.stuck_trade_slot_market_holds(g, pid, cid, plan, head)
                || ai.factory_claim_holds(g, pid, cid, plan, head)
                || ai.producer_zone_claim_holds(g, pid, cid, plan, head)
                || Self::queued_wall_breaker(g, head)
        };

        let qualifying_neighbors =
            |g: &Game, cid: u32, center: Pos, appeal_lift: i32| -> (usize, usize) {
                let city_pos = g.cities[&cid].pos;
                let mut charming_plus = 0usize;
                let mut breathtaking = 0usize;
                for nb in g.map.neighbors(center) {
                    if nb == city_pos {
                        continue;
                    }
                    let Some(tile) = g.map.tiles.get(&nb) else {
                        continue;
                    };
                    if tile.owner_city != Some(cid)
                        || tile.improvement.is_some()
                        || tile.district.is_some()
                        || tile.wonder.is_some()
                        || g.rules.is_water(tile)
                        || tile.terrain == "mountain"
                    {
                        continue;
                    }
                    let appeal = g.tile_appeal(nb) + appeal_lift;
                    if appeal >= 4 {
                        charming_plus += 1;
                        breathtaking += 1;
                    } else if appeal >= 2 {
                        charming_plus += 1;
                    }
                }
                (charming_plus, breathtaking)
            };

        // Stage 1: Standing Preserve cities claim Grove and Sanctuary.
        for &cid in &cids {
            let city = &g.cities[&cid];
            let Some(&ppos) = city
                .districts
                .iter()
                .find_map(|(d, p)| (g.district_family(*d) == preserve).then_some(p))
            else {
                continue;
            };
            if city.last_attacked > 0
                && g.turn.saturating_sub(city.last_attacked) <= HINT_ATTACK_MEMORY
            {
                continue;
            }
            if queue_held(self, g, cid) {
                continue;
            }
            let (charming_plus, _) = qualifying_neighbors(g, cid, ppos, 0);
            if charming_plus < 2 {
                continue;
            }
            let cname = city.name.clone();
            let production = g.city_yields(cid).production.max(0.5);
            for (bname, max_turns) in [
                ("grove", GROVE_MAX_TURNS),
                ("sanctuary", SANCTUARY_MAX_TURNS),
            ] {
                let target = Name::new(bname);
                if g.cities[&cid]
                    .buildings
                    .iter()
                    .any(|b| g.building_is_family(*b, target))
                {
                    continue;
                }
                let item = Item::Building { building: target };
                if !g.can_produce(pid, cid, &item) {
                    continue;
                }
                let turns = g.item_remaining_cost_for_city(pid, cid, &item) / production;
                if turns > max_turns || turns > remaining * PRESERVE_REMAINING_SHARE {
                    continue;
                }
                if g.apply(
                    pid,
                    &Action::Produce {
                        city: cid,
                        item: item.clone(),
                    },
                )
                .is_ok()
                {
                    think!(
                        self.journal(),
                        Cities,
                        Decision,
                        "{cname} claims {bname}";
                        "preserve-groves-harvest-breathtaking-tiles: {charming_plus} high-appeal tiles, {turns:.1} turns"
                    );
                    return;
                }
            }
        }

        // Stage 2: Peaceful empire with >= 3 cities claims up to 2 high-Appeal Preserves.
        if cids.len() < 3 {
            return;
        }
        let committed_preserves = cids
            .iter()
            .filter(|cid| {
                let city = &g.cities[cid];
                city.districts
                    .keys()
                    .any(|d| g.district_family(*d) == preserve)
                    || city.queue.iter().any(|item| {
                        matches!(item, Item::District { district, .. } if g.district_family(*district) == preserve)
                    })
                    || city.owned_tiles.iter().any(|pos| {
                        g.map.tiles.get(pos).is_some_and(|t| {
                            t.district_foundation
                                .as_ref()
                                .is_some_and(|f| g.district_family(f.district) == preserve)
                        })
                    })
            })
            .count();
        if committed_preserves >= MAX_EMPIRE_PRESERVES {
            return;
        }

        // Tuple: (score, turns, cid, item)
        let mut best: Option<(usize, f64, u32, Item)> = None;
        for &cid in &cids {
            let city = &g.cities[&cid];
            if city.last_attacked > 0
                && g.turn.saturating_sub(city.last_attacked) <= HINT_ATTACK_MEMORY
            {
                continue;
            }
            if queue_held(self, g, cid) {
                continue;
            }
            let production = g.city_yields(cid).production.max(0.5);
            for pos in g.district_sites(cid, preserve) {
                let item = Item::District {
                    district: preserve,
                    pos,
                };
                if !g.can_produce(pid, cid, &item) {
                    continue;
                }
                let turns = g.item_remaining_cost_for_city(pid, cid, &item) / production;
                if turns > PRESERVE_MAX_TURNS || turns > remaining * PRESERVE_REMAINING_SHARE {
                    continue;
                }
                let (charming_plus, breathtaking) = qualifying_neighbors(g, cid, pos, 1);
                if charming_plus < 3 || breathtaking < 1 {
                    continue;
                }
                let score = charming_plus * 2 + breathtaking * 3;
                let better = best.as_ref().is_none_or(|(old_s, old_t, old_cid, _)| {
                    score
                        .cmp(old_s)
                        .reverse()
                        .then_with(|| turns.total_cmp(old_t))
                        .then_with(|| cid.cmp(old_cid))
                        .is_lt()
                });
                if better {
                    best = Some((score, turns, cid, item));
                }
            }
        }

        if let Some((score, turns, cid, item)) = best {
            let cname = g.cities[&cid].name.clone();
            if g.apply(
                pid,
                &Action::Produce {
                    city: cid,
                    item: item.clone(),
                },
            )
            .is_ok()
            {
                think!(
                    self.journal(),
                    Cities,
                    Decision,
                    "{cname} claims preserve";
                    "preserve-groves-harvest-breathtaking-tiles: appeal score {score}, {turns:.1} turns"
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn preserve_fixture() -> (Game, u32) {
        let mut g = Game::new_full(2, 24, 16, 244_001, 200, 0, false);
        for uid in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(uid);
        }
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("plains");
            tile.hills = false;
            tile.feature = Some(crate::name!("forest"));
            tile.resource = None;
            tile.improvement = None;
        }
        let cap = g.found_city_for(0, (6, 6), None);
        let cap_pos = g.cities[&cap].pos;
        let ppos = (8, 6);
        for pos in g.map.neighbors(ppos) {
            if let Some(t) = g.map.tiles.get_mut(&pos) {
                t.owner_city = Some(cap);
                if !g.cities[&cap].owned_tiles.contains(&pos) {
                    g.cities.get_mut(&cap).unwrap().owned_tiles.push(pos);
                }
            }
        }
        let pt = g.map.tiles.get_mut(&ppos).unwrap();
        pt.district = Some(crate::name!("preserve"));
        pt.owner_city = Some(cap);
        pt.pillaged = false;
        if !g.cities[&cap].owned_tiles.contains(&ppos) {
            g.cities.get_mut(&cap).unwrap().owned_tiles.push(ppos);
        }
        g.cities
            .get_mut(&cap)
            .unwrap()
            .districts
            .insert(crate::name!("preserve"), ppos);
        g.cities
            .get_mut(&cap)
            .unwrap()
            .buildings
            .push(crate::name!("workshop"));
        assert_ne!(ppos, cap_pos);
        g.players[0].civics.insert(crate::name!("mysticism"));
        g.edit_rules().buildings.get_mut("grove").unwrap().cost = 20.0;
        g.current = 0;
        g.turn = 60;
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
    fn preserve_groves_is_opt_in_and_off_in_legacy_and_frozen() {
        assert!(!AdvancedAi::new().preserve_groves_harvest_breathtaking_tiles);
        assert!(!AdvancedAi::legacy().preserve_groves_harvest_breathtaking_tiles);

        let (mut g, cap) = preserve_fixture();
        let p = plan(GrandStrategy::Science, g.turn);
        let mut frozen = AdvancedAi::targeting(VictoryTarget::Science);
        frozen.enable_preserve_groves_harvest_breathtaking_tiles();
        frozen.set_rival_rules_frozen();
        frozen.claim_preserve_and_groves(&mut g, 0, &p);
        assert!(g.cities[&cap].queue.is_empty());
    }

    #[test]
    fn claims_grove_when_preserve_borders_high_appeal_tiles() {
        let (mut g, cap) = preserve_fixture();
        let p = plan(GrandStrategy::Science, g.turn);

        let mut on = AdvancedAi::targeting(VictoryTarget::Science);
        on.enable_preserve_groves_harvest_breathtaking_tiles();
        on.claim_preserve_and_groves(&mut g, 0, &p);
        assert!(
            matches!(
                g.cities[&cap].queue.first(),
                Some(Item::Building { building }) if *building == "grove"
            ),
            "expected grove queued, got {:?}",
            g.cities[&cap].queue
        );
    }
}
