//! `eiffel-cristo-and-biosphere-claim-tourism`: claim `eiffel_tower`,
//! `cristo_redentor`, and `biosphere` in our fastest safe city on peaceful
//! Culture planning seats.
//!
//! **Why.** In Civ VI Gathering Storm, `eiffel_tower` (+2 Appeal on every
//! tile empire-wide, unlocking Breathtaking National Parks and Seaside
//! Resorts), `cristo_redentor` (+100% Seaside Resort Tourism and immunity to
//! the Enlightenment -50% Religious Tourism penalty), and `biosphere` (+200%
//! Renewable Power and Tourism equal to Power) are the core late-game
//! Tourism multipliers. Previously none had a dedicated queue claim in
//! `hint_runs_the_claims.rs`, so Culture cities stayed on routine filler.
//!
//! **What the gene does.** On a peaceful Culture planning seat (not in
//! `Recovery`, not at war with any major) with at least 4 cities, claims the
//! highest-priority available Tourism wonder in the fastest safe city that
//! finishes within `14` turns and `45%` of remaining turns, respecting all
//! standard defensive, wonder, and near-done queue holds.
//!
//! Strictly off by default; `AdvancedAi::legacy()` and frozen rival chairs
//! remain bit-identical.

use super::*;
use crate::ai::advanced::hint_runs_the_claims::HINT_ATTACK_MEMORY;

const TOURISM_WONDERS: [&str; 3] = ["eiffel_tower", "cristo_redentor", "biosphere"];
const TOURISM_WONDER_MAX_TURNS: f64 = 14.0;
const TOURISM_WONDER_REMAINING_SHARE: f64 = 0.45;
const TOURISM_WONDER_MIN_CITIES: usize = 4;

impl AdvancedAi {
    /// Claim Eiffel Tower, Cristo Redentor, or Biosphère in the fastest safe
    /// city on a peaceful Culture seat. Exact no-op while the gene is off.
    pub(super) fn claim_tourism_multiplier_wonders(
        &mut self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) {
        if !self.eiffel_cristo_and_biosphere_claim_tourism
            || !self.plays_planning_rules()
            || plan.strategy == GrandStrategy::Recovery
        {
            return;
        }
        let culture_lane = plan.strategy == GrandStrategy::Culture
            || self.active_victory_target(g) == Some(VictoryTarget::Culture);
        if !culture_lane {
            return;
        }
        let at_major_war = g
            .players
            .iter()
            .any(|p| p.alive && !p.is_city_state() && p.id != pid && g.is_at_war(pid, p.id));
        if at_major_war {
            return;
        }
        let cids = g.player_city_ids(pid);
        if cids.len() < TOURISM_WONDER_MIN_CITIES {
            return;
        }
        let remaining = g.max_turns.saturating_sub(g.turn) as f64;
        if remaining < 8.0 {
            return;
        }

        let has_seaside_resort = g.map.tiles.values().any(|t| {
            !t.pillaged
                && t.improvement.as_deref() == Some("seaside_resort")
                && t.owner_city
                    .and_then(|cid| g.cities.get(&cid))
                    .is_some_and(|c| c.owner == pid)
        });
        let cristo_pays = has_seaside_resort
            || g.players[pid].religion.is_some()
            || g.tourism_per_turn(pid) >= 15.0;

        for &wonder_name in &TOURISM_WONDERS {
            if wonder_name == "cristo_redentor" && !cristo_pays {
                continue;
            }
            let wname = Name::new(wonder_name);
            let already_built_or_queued = g.cities.values().any(|c| c.wonders.contains_key(&wname))
                || cids.iter().any(|cid| {
                    g.cities[cid]
                        .queue
                        .iter()
                        .any(|item| matches!(item, Item::Wonder { wonder, .. } if *wonder == wname))
                });
            if already_built_or_queued {
                continue;
            }

            let mut best: Option<(f64, f64, u32, Item)> = None;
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
                        (turns <= TOURISM_WONDER_MAX_TURNS
                            && turns <= remaining * TOURISM_WONDER_REMAINING_SHARE)
                            .then_some((item, turns))
                    })
                    .min_by(|(_, a), (_, b)| a.total_cmp(b))
                else {
                    continue;
                };
                let better = best
                    .as_ref()
                    .is_none_or(|(old_turns, old_prod, old_cid, _)| {
                        turns
                            .total_cmp(old_turns)
                            .then_with(|| old_prod.total_cmp(&production))
                            .then_with(|| cid.cmp(old_cid))
                            .is_lt()
                    });
                if better {
                    best = Some((turns, production, cid, item));
                }
            }

            if let Some((turns, production, cid, item)) = best {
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
                        "{cname} claims {wonder_name} for Tourism multiplier";
                        "eiffel-cristo-and-biosphere-claim-tourism: {production:.0} Prod, {turns:.1} turns"
                    );
                    return;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn eiffel_fixture() -> (Game, u32) {
        let mut g = Game::new_with(crate::game::GameOptions::new(2, 32, 22, 212_001, 200, 0));
        let settler = g
            .player_unit_ids(0)
            .into_iter()
            .find(|uid| g.units[uid].kind == "settler")
            .unwrap();
        g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
        let cap = g.player_city_ids(0)[0];
        let cap_pos = g.cities[&cap].pos;

        let mut placed = vec![cap_pos];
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
        assert!(g.player_city_ids(0).len() >= 4, "fixture founded 4 cities");

        g.players[0].techs.insert(crate::name!("steel"));
        let wonder_pos = g
            .map
            .neighbors(cap_pos)
            .into_iter()
            .find(|&p| g.map.tiles.contains_key(&p))
            .expect("neighbor of capital");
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
            .get_mut("eiffel_tower")
            .expect("eiffel_tower in rules")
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
    fn eiffel_cristo_and_biosphere_is_opt_in_and_off_in_legacy_and_frozen() {
        assert!(!AdvancedAi::new().eiffel_cristo_and_biosphere_claim_tourism);
        assert!(!AdvancedAi::legacy().eiffel_cristo_and_biosphere_claim_tourism);

        let (mut g, cap) = eiffel_fixture();
        let p = plan(GrandStrategy::Culture, g.turn);
        let mut frozen = AdvancedAi::targeting(VictoryTarget::Culture);
        frozen.enable_eiffel_cristo_and_biosphere_claim_tourism();
        frozen.set_rival_rules_frozen();
        frozen.claim_tourism_multiplier_wonders(&mut g, 0, &p);
        assert!(g.cities[&cap].queue.is_empty());
    }

    #[test]
    fn claims_eiffel_tower_on_peaceful_culture_seat_and_skips_recovery() {
        let (mut g, cap) = eiffel_fixture();
        let p = plan(GrandStrategy::Culture, g.turn);

        let mut off = AdvancedAi::targeting(VictoryTarget::Culture);
        let mut g_off = g.clone();
        off.claim_tourism_multiplier_wonders(&mut g_off, 0, &p);
        assert!(g_off.cities[&cap].queue.is_empty());

        let mut on = AdvancedAi::targeting(VictoryTarget::Culture);
        on.enable_eiffel_cristo_and_biosphere_claim_tourism();
        let mut g_rec = g.clone();
        on.claim_tourism_multiplier_wonders(&mut g_rec, 0, &plan(GrandStrategy::Recovery, g.turn));
        assert!(g_rec.cities[&cap].queue.is_empty());

        on.claim_tourism_multiplier_wonders(&mut g, 0, &p);
        assert!(
            matches!(
                g.cities[&cap].queue.first(),
                Some(Item::Wonder { wonder, .. }) if *wonder == "eiffel_tower"
            ),
            "expected Eiffel Tower queued, got {:?}",
            g.cities[&cap].queue
        );
    }
}
