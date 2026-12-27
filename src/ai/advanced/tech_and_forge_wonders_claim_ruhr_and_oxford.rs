//! `tech-and-forge-wonders-claim-ruhr-and-oxford`: claim `amundsen_scott_research_station`,
//! `oxford_university`, and `ruhr_valley` in high-synergy peaceful cities.
//!
//! **Why.** `amundsen_scott_research_station` (+20%..+40% Science and
//! +10%..+20% Production empire-wide), `oxford_university` (+20% city Science
//! + 2 free technologies), and `ruhr_valley` (+20% city Production + +1 Prod
//! per Mine/Quarry, supercharging Spaceport/industrial hubs) are unmatched
//! late-game Science and Production snowballs yet had no dedicated queue
//! claim in `hint_runs_the_claims.rs`.
//!
//! **What the gene does.** On peaceful planning seats (not in `Recovery`, not
//! at major war), claims the highest-priority qualifying wonder in the
//! fastest safe city (`<= 16` turns for Amundsen-Scott on `>= 5` cities;
//! `<= 14` turns for Oxford when `>= 4` techs remain; `<= 14` turns for Ruhr
//! Valley in a city with `>= 3` Mines/Quarries), respecting all standard
//! queue holds and never interrupting Space projects or Wonders.
//!
//! Strictly off by default; `AdvancedAi::legacy()` and frozen rival chairs
//! remain bit-identical.

use super::*;
use crate::ai::advanced::hint_runs_the_claims::HINT_ATTACK_MEMORY;

const AMUNDSEN_MAX_TURNS: f64 = 16.0;
const OXFORD_RUHR_MAX_TURNS: f64 = 14.0;
const TECH_FORGE_REMAINING_SHARE: f64 = 0.45;
const RUHR_MIN_MINES_QUARRIES: usize = 3;

impl AdvancedAi {
    /// Claim Amundsen-Scott, Oxford University, or Ruhr Valley in a fast,
    /// high-synergy peaceful city. Exact no-op while the gene is off.
    pub(super) fn claim_tech_and_forge_wonders(
        &mut self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) {
        if !self.tech_and_forge_wonders_claim_ruhr_and_oxford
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
        let remaining = g.max_turns.saturating_sub(g.turn) as f64;
        if remaining < 8.0 {
            return;
        }
        let unresearched_techs = g
            .rules
            .techs
            .keys()
            .filter(|t| !g.players[pid].techs.contains(*t))
            .count();

        let candidates: [(&str, f64); 3] = [
            ("amundsen_scott_research_station", AMUNDSEN_MAX_TURNS),
            ("oxford_university", OXFORD_RUHR_MAX_TURNS),
            ("ruhr_valley", OXFORD_RUHR_MAX_TURNS),
        ];

        for (wonder_name, max_turns) in candidates {
            if wonder_name == "amundsen_scott_research_station" && cids.len() < 5 {
                continue;
            }
            if wonder_name == "oxford_university" && unresearched_techs < 4 {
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
                if wonder_name == "ruhr_valley" {
                    let mines_quarries = city
                        .owned_tiles
                        .iter()
                        .filter(|pos| {
                            g.map.tiles.get(pos).is_some_and(|t| {
                                !t.pillaged
                                    && matches!(t.improvement.as_deref(), Some("mine" | "quarry"))
                            })
                        })
                        .count();
                    if mines_quarries < RUHR_MIN_MINES_QUARRIES {
                        continue;
                    }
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
                        (turns <= max_turns && turns <= remaining * TECH_FORGE_REMAINING_SHARE)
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
                        "tech-and-forge-wonders-claim-ruhr-and-oxford: {production:.0} Prod, {turns:.1} turns"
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

    fn oxford_fixture() -> (Game, u32) {
        let mut g = Game::new_with(crate::game::GameOptions::new(2, 24, 16, 224_001, 200, 0));
        let settler = g
            .player_unit_ids(0)
            .into_iter()
            .find(|uid| g.units[uid].kind == "settler")
            .unwrap();
        g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
        let cap = g.player_city_ids(0)[0];
        let cap_pos = g.cities[&cap].pos;
        let campus_pos = crate::game::install_test_district(&mut g, cap, "campus");
        g.cities
            .get_mut(&cap)
            .unwrap()
            .buildings
            .push(crate::name!("university"));
        g.players[0].techs.insert(crate::name!("scientific_theory"));

        let wonder_pos = g
            .map
            .neighbors(campus_pos)
            .into_iter()
            .find(|&p| p != cap_pos && g.wdist(p, cap_pos) <= 3 && g.map.tiles.contains_key(&p))
            .expect("neighbor of campus within 3 tiles");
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
            .get_mut("oxford_university")
            .expect("oxford")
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
    fn tech_and_forge_wonders_is_opt_in_and_off_in_legacy_and_frozen() {
        assert!(!AdvancedAi::new().tech_and_forge_wonders_claim_ruhr_and_oxford);
        assert!(!AdvancedAi::legacy().tech_and_forge_wonders_claim_ruhr_and_oxford);

        let (mut g, cap) = oxford_fixture();
        let p = plan(GrandStrategy::Science, g.turn);
        let mut frozen = AdvancedAi::targeting(VictoryTarget::Science);
        frozen.enable_tech_and_forge_wonders_claim_ruhr_and_oxford();
        frozen.set_rival_rules_frozen();
        frozen.claim_tech_and_forge_wonders(&mut g, 0, &p);
        assert!(g.cities[&cap].queue.is_empty());
    }

    #[test]
    fn claims_oxford_university_and_never_interrupts_space_project() {
        let (mut g, cap) = oxford_fixture();
        let p = plan(GrandStrategy::Science, g.turn);

        let mut off = AdvancedAi::targeting(VictoryTarget::Science);
        let mut g_off = g.clone();
        off.claim_tech_and_forge_wonders(&mut g_off, 0, &p);
        assert!(g_off.cities[&cap].queue.is_empty());

        let mut on = AdvancedAi::targeting(VictoryTarget::Science);
        on.enable_tech_and_forge_wonders_claim_ruhr_and_oxford();
        let mut g_space = g.clone();
        g_space
            .cities
            .get_mut(&cap)
            .unwrap()
            .queue
            .push(Item::Project {
                project: crate::name!("exoplanet_expedition"),
            });
        on.claim_tech_and_forge_wonders(&mut g_space, 0, &p);
        assert!(matches!(
            g_space.cities[&cap].queue.first(),
            Some(Item::Project { project }) if *project == "exoplanet_expedition"
        ));

        on.claim_tech_and_forge_wonders(&mut g, 0, &p);
        assert!(
            matches!(
                g.cities[&cap].queue.first(),
                Some(Item::Wonder { wonder, .. }) if *wonder == "oxford_university"
            ),
            "expected Oxford University queued, got {:?}",
            g.cities[&cap].queue
        );
    }
}
