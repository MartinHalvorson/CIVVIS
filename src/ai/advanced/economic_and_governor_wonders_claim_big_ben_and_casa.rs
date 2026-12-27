//! `economic-and-governor-wonders-claim-big-ben-and-casa`: claim `big_ben`
//! (+1 Economic policy slot + 50% Gold treasury), `casa_de_contratacion`
//! (+3 Governor Titles + 15% foreign-continent governed yields), and
//! `bolshoi_theatre` (2 free civics) on peaceful wide empires.
//!
//! Strictly off by default; `AdvancedAi::legacy()` and frozen rival chairs
//! remain bit-identical.

use super::*;
use crate::ai::advanced::hint_runs_the_claims::HINT_ATTACK_MEMORY;

const BIG_BEN_MAX_TURNS: f64 = 16.0;
const CASA_BOLSHOI_MAX_TURNS: f64 = 14.0;
const ECON_GOV_WONDER_MIN_CITIES: usize = 4;
const ECON_GOV_WONDER_REMAINING_SHARE: f64 = 0.45;

impl AdvancedAi {
    /// Claim Big Ben, Casa de Contratación, or Bolshoi Theatre in our fastest
    /// safe city on a peaceful wide empire. Exact no-op while off.
    pub(super) fn claim_economic_and_governor_wonders(
        &mut self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) {
        if !self.economic_and_governor_wonders_claim_big_ben_and_casa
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
        let cids = g.player_city_ids(pid);
        if cids.len() < ECON_GOV_WONDER_MIN_CITIES {
            return;
        }
        let remaining = g.max_turns.saturating_sub(g.turn) as f64;
        if remaining < 8.0 {
            return;
        }
        let unresearched_civics = g
            .rules
            .civics
            .keys()
            .filter(|c| !g.players[pid].civics.contains(*c))
            .count();

        let candidates: [(&str, f64); 3] = [
            ("big_ben", BIG_BEN_MAX_TURNS),
            ("casa_de_contratacion", CASA_BOLSHOI_MAX_TURNS),
            ("bolshoi_theatre", CASA_BOLSHOI_MAX_TURNS),
        ];

        for (wonder_name, max_turns) in candidates {
            if wonder_name == "bolshoi_theatre" && unresearched_civics < 4 {
                continue;
            }
            let wname = Name::new(wonder_name);
            let already = g.cities.values().any(|c| c.wonders.contains_key(&wname))
                || cids.iter().any(|cid| {
                    g.cities[cid]
                        .queue
                        .iter()
                        .any(|item| matches!(item, Item::Wonder { wonder, .. } if *wonder == wname))
                });
            if already {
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
                        (turns <= max_turns && turns <= remaining * ECON_GOV_WONDER_REMAINING_SHARE)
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
                        "{cname} claims {wonder_name}";
                        "economic-and-governor-wonders-claim-big-ben-and-casa: {production:.0} Prod, {turns:.1} turns"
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

    fn casa_fixture() -> (Game, u32) {
        let mut g = Game::new_with(crate::game::GameOptions::new(2, 32, 22, 232_001, 200, 0));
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
        assert!(g.player_city_ids(0).len() >= 4);

        let plaza_pos = crate::game::install_test_district(&mut g, cap, "government_plaza");
        g.players[0].techs.insert(crate::name!("cartography"));
        let wonder_pos = g
            .map
            .neighbors(plaza_pos)
            .into_iter()
            .find(|&p| p != cap_pos && g.wdist(p, cap_pos) <= 3 && g.map.tiles.contains_key(&p))
            .expect("neighbor of plaza within 3 tiles");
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
            .get_mut("casa_de_contratacion")
            .expect("casa")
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
    fn econ_gov_wonders_is_opt_in_and_off_in_legacy_and_frozen() {
        assert!(!AdvancedAi::new().economic_and_governor_wonders_claim_big_ben_and_casa);
        assert!(!AdvancedAi::legacy().economic_and_governor_wonders_claim_big_ben_and_casa);

        let (mut g, cap) = casa_fixture();
        let p = plan(GrandStrategy::Science, g.turn);
        let mut frozen = AdvancedAi::targeting(VictoryTarget::Science);
        frozen.enable_economic_and_governor_wonders_claim_big_ben_and_casa();
        frozen.set_rival_rules_frozen();
        frozen.claim_economic_and_governor_wonders(&mut g, 0, &p);
        assert!(g.cities[&cap].queue.is_empty());
    }

    #[test]
    fn claims_casa_de_contratacion_on_peaceful_wide_empire() {
        let (mut g, cap) = casa_fixture();
        let p = plan(GrandStrategy::Science, g.turn);

        let mut off = AdvancedAi::targeting(VictoryTarget::Science);
        let mut g_off = g.clone();
        off.claim_economic_and_governor_wonders(&mut g_off, 0, &p);
        assert!(g_off.cities[&cap].queue.is_empty());

        let mut on = AdvancedAi::targeting(VictoryTarget::Science);
        on.enable_economic_and_governor_wonders_claim_big_ben_and_casa();
        on.claim_economic_and_governor_wonders(&mut g, 0, &p);
        assert!(
            matches!(
                g.cities[&cap].queue.first(),
                Some(Item::Wonder { wonder, .. }) if *wonder == "casa_de_contratacion"
            ),
            "expected Casa de Contratacion queued, got {:?}",
            g.cities[&cap].queue
        );
    }
}
