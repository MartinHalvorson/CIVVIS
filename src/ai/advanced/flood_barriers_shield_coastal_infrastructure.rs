//! `flood-barriers-shield-coastal-infrastructure`: claim `flood_barrier` early
//! in coastal cities whose lowland tiles carry districts, wonders, or
//! improvements (or `>= 2` lowland tiles once climate warming begins).
//!
//! **Why.** In Gathering Storm (`src/game/city/production.rs`), `flood_barrier`
//! scales with `1 + floor(climate_phase / 2)`: building it right after
//! `computers` costs `1x` base Production, while waiting until sea-level rise
//! doubles or triples its cost and permanently floods/submerges coastal
//! Spaceports, Campuses, Industrial Zones, Wonders, and improved tiles.
//! Previously no claim queued `flood_barrier` ahead of climate escalation.
//!
//! Strictly off by default; `AdvancedAi::legacy()` and frozen rival chairs
//! remain bit-identical.

use super::*;
use crate::ai::advanced::hint_runs_the_claims::HINT_ATTACK_MEMORY;

const BARRIER_MAX_TURNS: f64 = 14.0;
const BARRIER_REMAINING_SHARE: f64 = 0.45;

impl AdvancedAi {
    /// Claim `flood_barrier` in peaceful coastal cities whose coastal lowlands
    /// hold infrastructure (districts, wonders, improvements) or face imminent
    /// sea-level rise. Exact no-op while off.
    pub(super) fn claim_coastal_flood_barriers(
        &mut self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) {
        if !self.flood_barriers_shield_coastal_infrastructure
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
        if cids.is_empty() || remaining < 10.0 {
            return;
        }

        let barrier = crate::name!("flood_barrier");
        let item = Item::Building { building: barrier };

        // Tuple: (high_value_lowlands, total_lowlands, turns, cid)
        let mut best: Option<(usize, usize, f64, u32)> = None;
        for &cid in &cids {
            let city = &g.cities[&cid];
            if city.last_attacked > 0
                && g.turn.saturating_sub(city.last_attacked) <= HINT_ATTACK_MEMORY
            {
                continue;
            }
            if city.buildings.contains(&barrier) {
                continue;
            }
            if let Some(head) = city.queue.first() {
                if matches!(head, Item::Wonder { .. })
                    || matches!(head, Item::Project { project } if Game::is_space_project(project))
                    || matches!(head, Item::Building { building } if *building == barrier)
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
            if !g.can_produce(pid, cid, &item) {
                continue;
            }

            let mut total_lowlands = 0usize;
            let mut high_value_lowlands = 0usize;
            for pos in &city.owned_tiles {
                let Some(tile) = g.map.tiles.get(pos) else {
                    continue;
                };
                if tile.coastal_lowland == 0 || tile.submerged {
                    continue;
                }
                total_lowlands += 1;
                if tile.district.is_some()
                    || tile.wonder.is_some()
                    || tile.improvement.is_some()
                    || tile.flooded
                {
                    high_value_lowlands += 1;
                }
            }
            if high_value_lowlands == 0 && (total_lowlands < 2 || g.climate_phase < 2) {
                continue;
            }
            let production = g.city_yields(cid).production.max(0.5);
            let turns = g.item_remaining_cost_for_city(pid, cid, &item) / production;
            if turns > BARRIER_MAX_TURNS || turns > remaining * BARRIER_REMAINING_SHARE {
                continue;
            }
            let better = best
                .as_ref()
                .is_none_or(|(old_hv, old_tot, old_t, old_cid)| {
                    high_value_lowlands
                        .cmp(old_hv)
                        .reverse()
                        .then_with(|| total_lowlands.cmp(old_tot).reverse())
                        .then_with(|| turns.total_cmp(old_t))
                        .then_with(|| cid.cmp(old_cid))
                        .is_lt()
                });
            if better {
                best = Some((high_value_lowlands, total_lowlands, turns, cid));
            }
        }

        if let Some((hv, tot, turns, cid)) = best {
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
                    "{cname} claims flood_barrier";
                    "flood-barriers-shield-coastal-infrastructure: {hv}/{tot} exposed lowlands, {turns:.1} turns"
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn barrier_fixture() -> (Game, u32) {
        let mut g = Game::new_full(2, 24, 16, 242_001, 200, 0, false);
        for uid in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(uid);
        }
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("plains");
            tile.hills = false;
            tile.feature = None;
            tile.resource = None;
            tile.improvement = None;
            tile.coastal_lowland = 0;
        }
        let cap = g.found_city_for(0, (5, 5), None);
        let campus_pos = crate::game::install_test_district(&mut g, cap, "campus");
        let _iz_pos = crate::game::install_test_district(&mut g, cap, "industrial_zone");
        let t = g.map.tiles.get_mut(&campus_pos).unwrap();
        t.coastal_lowland = 1;
        t.submerged = false;
        g.game_speed = crate::setup::GameSpeed::Online;
        g.cities
            .get_mut(&cap)
            .unwrap()
            .buildings
            .extend([crate::name!("workshop"), crate::name!("factory")]);
        g.players[0].techs.insert(crate::name!("computers"));
        g.current = 0;
        g.turn = 120;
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
    fn flood_barriers_is_opt_in_and_off_in_legacy_and_frozen() {
        assert!(!AdvancedAi::new().flood_barriers_shield_coastal_infrastructure);
        assert!(!AdvancedAi::legacy().flood_barriers_shield_coastal_infrastructure);

        let (mut g, cap) = barrier_fixture();
        let p = plan(GrandStrategy::Science, g.turn);
        let mut frozen = AdvancedAi::targeting(VictoryTarget::Science);
        frozen.enable_flood_barriers_shield_coastal_infrastructure();
        frozen.set_rival_rules_frozen();
        frozen.claim_coastal_flood_barriers(&mut g, 0, &p);
        assert!(g.cities[&cap].queue.is_empty());
    }

    #[test]
    fn claims_flood_barrier_to_protect_lowland_district() {
        let (mut g, cap) = barrier_fixture();
        let p = plan(GrandStrategy::Science, g.turn);

        let mut on = AdvancedAi::targeting(VictoryTarget::Science);
        on.enable_flood_barriers_shield_coastal_infrastructure();
        on.claim_coastal_flood_barriers(&mut g, 0, &p);
        assert!(
            matches!(
                g.cities[&cap].queue.first(),
                Some(Item::Building { building }) if *building == "flood_barrier"
            ),
            "expected flood_barrier queued, got {:?}",
            g.cities[&cap].queue
        );
    }
}
