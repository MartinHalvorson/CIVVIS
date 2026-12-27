//! `harbors-claim-shipyard-and-seaport`: claim `shipyard` in peaceful Harbor
//! cities with a standing `lighthouse` (converting Harbor adjacency into
//! permanent city Production + `+1` Production on unimproved Coast) and
//! `seaport` in standing `shipyard` cities with `>= 3` water tiles or a
//! Spaceport (`+2` Gold per Coast tile, `+2` Production, `+1` Housing, and
//! enables `integrated_space_cell`).
//!
//! **Why.** `shipyard` turns a `+3..+6` Harbor (doubled to `+6..+12` under
//! `naval_infrastructure`) into permanent compounding Production in every
//! coastal city, yet previously no claim queued `shipyard` or `seaport` ahead
//! of routine filler builds.
//!
//! Strictly off by default; `AdvancedAi::legacy()` and frozen rival chairs
//! remain bit-identical.

use super::*;
use crate::ai::advanced::hint_runs_the_claims::HINT_ATTACK_MEMORY;

const SHIPYARD_MAX_TURNS: f64 = 14.0;
const SEAPORT_MAX_TURNS: f64 = 15.0;
const HARBOR_REMAINING_SHARE: f64 = 0.45;
const SEAPORT_MIN_WATER_TILES: usize = 3;

impl AdvancedAi {
    /// Claim `shipyard` and `seaport` in safe peaceful Harbor cities. Exact
    /// no-op while off.
    pub(super) fn claim_harbor_shipyard_and_seaport(
        &mut self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) {
        if !self.harbors_claim_shipyard_and_seaport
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

        let harbor = crate::name!("harbor");
        let lighthouse = crate::name!("lighthouse");
        let shipyard = crate::name!("shipyard");
        let seaport = crate::name!("seaport");
        let spaceport = crate::name!("spaceport");

        // Tuple: (is_seaport, neg_score, turns, cid, item)
        let mut best: Option<(bool, f64, f64, u32, Item)> = None;
        for &cid in &cids {
            let city = &g.cities[&cid];
            if city.last_attacked > 0
                && g.turn.saturating_sub(city.last_attacked) <= HINT_ATTACK_MEMORY
            {
                continue;
            }
            let Some((&hdist, &hpos)) = city
                .districts
                .iter()
                .find(|(d, _)| g.district_family(**d) == harbor)
            else {
                continue;
            };
            if g.map.tiles.get(&hpos).is_some_and(|t| t.pillaged) {
                continue;
            }
            if let Some(head) = city.queue.first() {
                if matches!(head, Item::Wonder { .. })
                    || matches!(head, Item::Project { project } if Game::is_space_project(project))
                    || matches!(head, Item::Building { building } if *building == shipyard || *building == seaport)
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

            let has_lighthouse = city
                .buildings
                .iter()
                .any(|b| g.building_is_family(*b, lighthouse));
            let has_shipyard = city
                .buildings
                .iter()
                .any(|b| g.building_is_family(*b, shipyard));
            let has_seaport = city
                .buildings
                .iter()
                .any(|b| g.building_is_family(*b, seaport));
            let production = g.city_yields(cid).production.max(0.5);

            if has_lighthouse && !has_shipyard {
                let item = Item::Building { building: shipyard };
                if g.can_produce(pid, cid, &item) {
                    let turns = g.item_remaining_cost_for_city(pid, cid, &item) / production;
                    if turns <= SHIPYARD_MAX_TURNS && turns <= remaining * HARBOR_REMAINING_SHARE {
                        let harbor_adj = g.district_yields(hdist, hpos).gold;
                        let key_score = -harbor_adj;
                        let better =
                            best.as_ref()
                                .is_none_or(|(old_sp, old_ns, old_t, old_cid, _)| {
                                    false
                                        .cmp(old_sp)
                                        .then_with(|| key_score.total_cmp(old_ns))
                                        .then_with(|| turns.total_cmp(old_t))
                                        .then_with(|| cid.cmp(old_cid))
                                        .is_lt()
                                });
                        if better {
                            best = Some((false, key_score, turns, cid, item));
                        }
                    }
                }
            } else if has_shipyard && !has_seaport {
                let water_tiles = city
                    .owned_tiles
                    .iter()
                    .filter(|pos| g.map.tiles.get(pos).is_some_and(|t| g.rules.is_water(t)))
                    .count();
                let has_spaceport = city
                    .districts
                    .keys()
                    .any(|d| g.district_family(*d) == spaceport)
                    || city.queue.iter().any(|it| {
                        matches!(it, Item::District { district, .. } if g.district_family(*district) == spaceport)
                    });
                if water_tiles >= SEAPORT_MIN_WATER_TILES || has_spaceport {
                    let item = Item::Building { building: seaport };
                    if g.can_produce(pid, cid, &item) {
                        let turns = g.item_remaining_cost_for_city(pid, cid, &item) / production;
                        if turns <= SEAPORT_MAX_TURNS && turns <= remaining * HARBOR_REMAINING_SHARE
                        {
                            let key_score =
                                -(water_tiles as f64 + if has_spaceport { 10.0 } else { 0.0 });
                            let better =
                                best.as_ref()
                                    .is_none_or(|(old_sp, old_ns, old_t, old_cid, _)| {
                                        true.cmp(old_sp)
                                            .then_with(|| key_score.total_cmp(old_ns))
                                            .then_with(|| turns.total_cmp(old_t))
                                            .then_with(|| cid.cmp(old_cid))
                                            .is_lt()
                                    });
                            if better {
                                best = Some((true, key_score, turns, cid, item));
                            }
                        }
                    }
                }
            }
        }

        if let Some((is_seaport, _, turns, cid, item)) = best {
            let cname = g.cities[&cid].name.clone();
            let label = if is_seaport { "seaport" } else { "shipyard" };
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
                    "{cname} claims {label}";
                    "harbors-claim-shipyard-and-seaport: {turns:.1} turns"
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn harbor_fixture() -> (Game, u32) {
        let mut g = Game::new_full(2, 24, 16, 252_001, 200, 0, false);
        for uid in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(uid);
        }
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("plains");
            tile.hills = false;
            tile.feature = None;
            tile.resource = None;
            tile.improvement = None;
        }
        let cap = g.found_city_for(0, (5, 5), None);
        let hpos = g.nbrs(g.cities[&cap].pos)[0];
        let ht = g.map.tiles.get_mut(&hpos).unwrap();
        ht.terrain = crate::name!("coast");
        ht.district = Some(crate::name!("harbor"));
        ht.owner_city = Some(cap);
        ht.pillaged = false;
        g.cities
            .get_mut(&cap)
            .unwrap()
            .districts
            .insert(crate::name!("harbor"), hpos);
        g.cities
            .get_mut(&cap)
            .unwrap()
            .buildings
            .extend([crate::name!("lighthouse"), crate::name!("workshop")]);
        g.players[0].techs.insert(crate::name!("mass_production"));
        g.edit_rules().buildings.get_mut("shipyard").unwrap().cost = 20.0;
        g.current = 0;
        g.turn = 80;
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
    fn harbors_shipyard_is_opt_in_and_off_in_legacy_and_frozen() {
        assert!(!AdvancedAi::new().harbors_claim_shipyard_and_seaport);
        assert!(!AdvancedAi::legacy().harbors_claim_shipyard_and_seaport);

        let (mut g, cap) = harbor_fixture();
        let t = g.turn;
        let p = plan(GrandStrategy::Science, t);
        let mut frozen = AdvancedAi::targeting(VictoryTarget::Science);
        frozen.enable_harbors_claim_shipyard_and_seaport();
        frozen.set_rival_rules_frozen();
        frozen.claim_harbor_shipyard_and_seaport(&mut g, 0, &p);
        assert!(g.cities[&cap].queue.is_empty());
    }

    #[test]
    fn claims_shipyard_in_lighthouse_harbor_city() {
        let (mut g, cap) = harbor_fixture();
        let t = g.turn;
        let p = plan(GrandStrategy::Science, t);

        let mut on = AdvancedAi::targeting(VictoryTarget::Science);
        on.enable_harbors_claim_shipyard_and_seaport();
        on.claim_harbor_shipyard_and_seaport(&mut g, 0, &p);
        assert!(
            matches!(
                g.cities[&cap].queue.first(),
                Some(Item::Building { building }) if *building == "shipyard"
            ),
            "expected shipyard queued, got {:?}",
            g.cities[&cap].queue
        );
    }
}
