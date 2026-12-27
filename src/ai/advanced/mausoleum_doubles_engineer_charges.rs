//! `mausoleum-doubles-engineer-charges`: claim `mausoleum_at_halicarnassus`
//! (400 Prod, Classical `defensive_tactics`) in our fastest safe Harbor city
//! for `+1` permanent Great Engineer charge on every Engineer all game plus
//! `+1` Science, Culture, and Faith on every Coast tile in that city.
//!
//! Strictly off by default; `AdvancedAi::legacy()` and frozen rival chairs
//! remain bit-identical.

use super::*;
use crate::ai::advanced::hint_runs_the_claims::HINT_ATTACK_MEMORY;

const MAUSOLEUM_NAME: &str = "mausoleum_at_halicarnassus";
const MAUSOLEUM_MAX_TURNS: f64 = 12.0;
const MAUSOLEUM_REMAINING_SHARE: f64 = 0.45;

impl AdvancedAi {
    /// Claim Mausoleum at Halicarnassus in our fastest safe Harbor city
    /// (tie-broken by Coast tiles). Exact no-op while the gene is off.
    pub(super) fn claim_mausoleum_at_halicarnassus(
        &mut self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) {
        if !self.mausoleum_doubles_engineer_charges
            || !self.plays_planning_rules()
            || plan.strategy == GrandStrategy::Recovery
        {
            return;
        }
        let at_major_war = g
            .players
            .iter()
            .any(|p| p.alive && !p.is_city_state() && p.id != pid && g.is_at_war(pid, p.id));
        if at_major_war {
            return;
        }
        let remaining = g.max_turns.saturating_sub(g.turn) as f64;
        if remaining < 12.0 {
            return;
        }
        let wname = crate::name!("mausoleum_at_halicarnassus");
        let cids = g.player_city_ids(pid);
        let already = g.cities.values().any(|c| c.wonders.contains_key(&wname))
            || cids.iter().any(|cid| {
                g.cities[cid]
                    .queue
                    .iter()
                    .any(|item| matches!(item, Item::Wonder { wonder, .. } if *wonder == wname))
            });
        if already {
            return;
        }

        let mut best: Option<(usize, f64, u32, Item)> = None;
        for &cid in &cids {
            let city = &g.cities[&cid];
            if city.last_attacked > 0
                && g.turn.saturating_sub(city.last_attacked) <= HINT_ATTACK_MEMORY
            {
                continue;
            }
            if let Some(head) = city.queue.first() {
                if matches!(head, Item::Wonder { .. })
                    || matches!(head, Item::Project { project } if Game::is_space_project(project))
                    || self.early_settler_floor_holds(g, pid, cid, plan)
                    || self.bound_granary_holds(g, pid, cid, plan, head)
                    || self.deterrence_unit_holds(g, pid, head)
                    || self.idle_route_trader_holds(g, pid, cid, plan, head)
                    || self.backlog_builder_holds(g, pid, cid, plan, head)
                    || self.capped_aqueduct_holds(g, pid, cid, plan, head)
                    || self.diplo_wonder_holds(g, pid, cid, plan, head)
                    || self.diplo_competition_holds(g, pid, cid, plan, head)
                    || self.statue_harbor_holds(g, pid, cid, plan, head)
                    || self.near_done_head_holds(g, pid, cid, plan, head)
                    || self.capital_door_defender_holds(g, pid, cid, head)
                    || self.post_peace_defender_holds(g, pid, head)
                    || self.stuck_trade_slot_market_holds(g, pid, cid, plan, head)
                    || self.factory_claim_holds(g, pid, cid, plan, head)
                    || self.producer_zone_claim_holds(g, pid, cid, plan, head)
                    || Self::queued_wall_breaker(g, head)
                {
                    continue;
                }
            }
            if g.blocked_wonders
                .get(&cid)
                .is_some_and(|blocked| blocked.contains(&wname))
            {
                continue;
            }
            let production = g.city_yields(cid).production.max(0.5);
            let Some((item, turns)) = g
                .producible_items(pid, cid)
                .into_iter()
                .filter_map(|item| {
                    let Item::Wonder { wonder, .. } = &item else {
                        return None;
                    };
                    if *wonder != wname {
                        return None;
                    }
                    let turns = g.item_remaining_cost_for_city(pid, cid, &item) / production;
                    (turns <= MAUSOLEUM_MAX_TURNS && turns <= remaining * MAUSOLEUM_REMAINING_SHARE)
                        .then_some((item, turns))
                })
                .min_by(|(_, a), (_, b)| a.total_cmp(b))
            else {
                continue;
            };
            let coast_tiles = city
                .owned_tiles
                .iter()
                .filter(|&&p| {
                    g.wdist(city.pos, p) <= 3
                        && g.map.tiles.get(&p).is_some_and(|t| t.terrain == "coast")
                })
                .count();
            let better = best
                .as_ref()
                .is_none_or(|(old_coast, old_turns, old_cid, _)| {
                    turns
                        .total_cmp(old_turns)
                        .then_with(|| old_coast.cmp(&coast_tiles))
                        .then_with(|| cid.cmp(old_cid))
                        .is_lt()
                });
            if better {
                best = Some((coast_tiles, turns, cid, item));
            }
        }

        if let Some((coast_tiles, turns, cid, item)) = best {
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
                    "{cname} claims Mausoleum at Halicarnassus";
                    "mausoleum-doubles-engineer-charges: {coast_tiles} coast tile(s), {turns:.1} turns"
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mausoleum_fixture() -> (Game, u32) {
        let mut g = Game::new_with(crate::game::GameOptions::new(2, 24, 16, 233_001, 200, 0));
        let settler = g
            .player_unit_ids(0)
            .into_iter()
            .find(|uid| g.units[uid].kind == "settler")
            .unwrap();
        g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
        let cap = g.player_city_ids(0)[0];
        let cap_pos = g.cities[&cap].pos;
        let harbor_pos = crate::game::install_test_district(&mut g, cap, "harbor");
        g.players[0]
            .civics
            .insert(crate::name!("defensive_tactics"));
        let wonder_pos = g
            .map
            .neighbors(harbor_pos)
            .into_iter()
            .find(|&p| p != cap_pos && g.wdist(p, cap_pos) <= 3 && g.map.tiles.contains_key(&p))
            .expect("neighbor of harbor within 3 tiles");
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
        g.edit_rules()
            .wonders
            .get_mut(MAUSOLEUM_NAME)
            .expect("mausoleum")
            .cost = 15.0;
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
    fn mausoleum_is_opt_in_and_off_in_legacy_and_frozen() {
        assert!(!AdvancedAi::new().mausoleum_doubles_engineer_charges);
        assert!(!AdvancedAi::legacy().mausoleum_doubles_engineer_charges);

        let (mut g, cap) = mausoleum_fixture();
        let p = plan(GrandStrategy::Science, g.turn);
        let mut frozen = AdvancedAi::targeting(VictoryTarget::Science);
        frozen.enable_mausoleum_doubles_engineer_charges();
        frozen.set_rival_rules_frozen();
        frozen.claim_mausoleum_at_halicarnassus(&mut g, 0, &p);
        assert!(g.cities[&cap].queue.is_empty());
    }

    #[test]
    fn claims_mausoleum_at_peace_and_stands_down_in_recovery() {
        let (mut g, cap) = mausoleum_fixture();
        let p = plan(GrandStrategy::Science, g.turn);

        let mut off = AdvancedAi::targeting(VictoryTarget::Science);
        let mut g_off = g.clone();
        off.claim_mausoleum_at_halicarnassus(&mut g_off, 0, &p);
        assert!(g_off.cities[&cap].queue.is_empty());

        let mut on = AdvancedAi::targeting(VictoryTarget::Science);
        on.enable_mausoleum_doubles_engineer_charges();
        let mut g_rec = g.clone();
        on.claim_mausoleum_at_halicarnassus(&mut g_rec, 0, &plan(GrandStrategy::Recovery, g.turn));
        assert!(g_rec.cities[&cap].queue.is_empty());

        on.claim_mausoleum_at_halicarnassus(&mut g, 0, &p);
        assert!(
            matches!(
                g.cities[&cap].queue.first(),
                Some(Item::Wonder { wonder, .. }) if *wonder == MAUSOLEUM_NAME
            ),
            "expected Mausoleum queued, got {:?}",
            g.cities[&cap].queue
        );
    }
}
