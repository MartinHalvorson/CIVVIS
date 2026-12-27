//! `claim-empire-multiplier-wonders`: disciplined peacetime queue claim for
//! universally S-tier permanent empire-multiplier wonders (Kilwa Kisiwani,
//! Forbidden City, Pyramids, Mausoleum at Halicarnassus, Big Ben, Ruhr Valley,
//! Oxford University, Oracle, Casa de Contratación) verified by `spec.effects`
//! and actual board synergy.
//!
//! **Why (Series 3 Games 1 & 2 live evidence + `strategic_wonders.rs` +
//! `duel_peace_takes_the_bargain_wonders.rs`).**
//! - Across all six CIVVIS seats in Series 3 Games 1 and 2, CIVVIS built
//!   `wonders = 0` through turns 160-200 while rivals captured game-defining
//!   permanent multipliers (`Kilwa Kisiwani`, `Forbidden City`, `Mausoleum at
//!   Halicarnassus`, `Ruhr Valley`, `Oxford University`, `Big Ben`).
//! - `strategic_wonders.rs` only runs inside the routine `production_value`
//!   scorer, which is preempted on ~95% of turns in strong cities by routine
//!   queue claims (Markets, Traders, Builders, Factories, districts), and
//!   hard-excludes `Expansion` (Adaptive) and peacetime `Conquest`
//!   (Domination).
//! - Furthermore, `add_kilwa_wonder_value` returns `0.0` for Kilwa's
//!   `+15%/+30%` yield multipliers whenever current Suzerainties == 0,
//!   ignoring that Kilwa itself grants +3 free Envoys on completion.
//!
//! **What the gene does (100% data-driven on `spec.effects` + board synergy,
//! 100% tournament-legal).**
//! - Adds `claim_empire_multiplier_wonder` in `hint_runs_the_claims.rs` right
//!   after `claim_duel_bargain_wonder` (yielding to all urgent defense,
//!   Settler floor, Granary, Monument, deterrent, Trader, backlog Builder,
//!   capped Aqueduct, Diplomatic-point wonder, and wall-breaker holds).
//! - Fires ONLY during peace (`!g.at_war_with_a_major(pid)`), outside
//!   `Recovery`, with `>= 3` cities, `0` wonders currently in flight, in a
//!   safe developed city (`>= 2` buildings, `>= 75%` of best empire
//!   Production), and ONLY when the wonder finishes within
//!   `g.game_speed.scale(18.0)` turns and `<= 55%` of remaining turns.
//! - Only displaces deferrable non-military/non-wall heads (via
//!   `duel_bargain_may_displace`), never displacing soldiers, walls, Space
//!   Race projects, >25%-paid Settlers, >50%-paid districts, or active
//!   wonders.
//! - Also adds `empire_multiplier_wonder_score_bonus` in `production_arms.rs`
//!   so the routine scorer agrees with the claim and never cancels the wonder
//!   on subsequent turns.
//!
//! Opt-in (`Kind::OptIn`, off by default in both `AdvancedAi::new()` and
//! `AdvancedAi::legacy()`).

use super::*;

/// Minimum cities before claiming a peacetime empire-multiplier wonder.
const EMPIRE_WONDER_MIN_CITIES: usize = 3;

/// Maximum Standard-speed turns to build a claimed empire-multiplier wonder.
const EMPIRE_WONDER_MAX_STANDARD_TURNS: f64 = 18.0;

/// Maximum share of remaining game turns a claimed wonder may consume.
const EMPIRE_WONDER_REMAINING_SHARE: f64 = 0.55;

/// Minimum share of empire best city Production required to start the wonder.
const EMPIRE_WONDER_CITY_PROD_SHARE: f64 = 0.75;

impl AdvancedAi {
    /// Priority tier (`Some(3..=5)`) when `spec` is a genuinely S-tier
    /// permanent empire-multiplier wonder whose board synergy holds in `cid`,
    /// or `None` otherwise. 100% data-driven on `spec.effects`.
    pub(super) fn empire_multiplier_wonder_tier(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        spec: &crate::rules::WonderSpec,
    ) -> Option<u8> {
        let eff = |k: &str| spec.effects.get(k).copied().unwrap_or(0.0);
        let remaining_share = g
            .turn_limit()
            .map(|limit| limit.saturating_sub(g.turn) as f64 / limit.max(1) as f64)
            .unwrap_or(1.0)
            .clamp(0.0, 1.0);

        // Tier 5: Kilwa Kisiwani (+15%/+30% empire yields + 3 free Envoys)
        if eff("suzerain_type_empire_bonus_pct") > 0.0 {
            let met_cs = g
                .players
                .iter()
                .filter(|m| m.alive && m.is_city_state() && g.players[pid].met.contains(&m.id))
                .count();
            let suzerainties = g
                .players
                .iter()
                .filter(|m| m.alive && m.is_city_state() && g.suzerain_of(m.id) == Some(pid))
                .count();
            if suzerainties >= 1 || met_cs >= 2 {
                return Some(5);
            }
            return None;
        }

        // Tier 5: Forbidden City (+1 permanent Wildcard policy slot)
        if eff("wildcard_policy_slots") > 0.0 {
            return Some(5);
        }

        // Tier 4: Pyramids (+1 Builder charge empire-wide + free Builder)
        if eff("builder_charges") > 0.0 {
            return (remaining_share >= 0.45).then_some(4);
        }

        // Tier 4: Mausoleum at Halicarnassus (+1 Great Engineer charge + coast yields)
        if eff("great_engineer_charges") > 0.0 {
            let city = &g.cities[&cid];
            let coast_name = crate::name!("coast");
            let coast_tiles = city
                .owned_tiles
                .iter()
                .filter(|&&pos| {
                    g.wdist_capped(city.pos, pos, crate::game::CITY_WORK_RANGE)
                        <= crate::game::CITY_WORK_RANGE
                        && g.map
                            .get(pos)
                            .is_some_and(|tile| tile.terrain == coast_name)
                })
                .count();
            let has_iz = g.player_city_ids(pid).into_iter().any(|other| {
                g.cities[&other]
                    .districts
                    .keys()
                    .any(|d| g.district_family(*d) == "industrial_zone")
            });
            return (coast_tiles >= 4 || has_iz).then_some(4);
        }

        // Tier 4: Big Ben (+1 Economic slot + Treasury Gold boost)
        if eff("economic_policy_slots") > 0.0 && eff("treasury_gold_pct") > 0.0 {
            return (remaining_share >= 0.20).then_some(4);
        }

        // Tier 3: Ruhr Valley (+20% city Prod + +1 Prod per Mine/Quarry)
        if eff("city_production_pct") >= 20.0 && eff("city_mine_quarry_production") > 0.0 {
            let city = &g.cities[&cid];
            let mine = crate::name!("mine");
            let quarry = crate::name!("quarry");
            let mines = city
                .owned_tiles
                .iter()
                .filter(|&&pos| {
                    g.wdist_capped(city.pos, pos, crate::game::CITY_WORK_RANGE)
                        <= crate::game::CITY_WORK_RANGE
                        && g.map.get(pos).is_some_and(|tile| {
                            matches!(tile.improvement, Some(imp) if imp == mine || imp == quarry)
                        })
                })
                .count();
            return (mines >= 4).then_some(3);
        }

        // Tier 3: Oxford University (+20% city Science + 2 free Techs)
        if eff("city_science_pct") >= 20.0 && eff("free_random_techs") >= 2.0 {
            return (g.city_yields(cid).science >= 15.0).then_some(3);
        }

        // Tier 3: Oracle (+2 GPP per specialty district + 25% Faith patronage discount)
        if eff("city_district_gpp") >= 2.0 {
            let city = &g.cities[&cid];
            let gpp_districts = city
                .districts
                .keys()
                .filter(|d| {
                    g.rules
                        .districts
                        .get(*d)
                        .is_some_and(|spec| !spec.great_person_points.is_empty())
                })
                .count();
            let has_pingala = g.players[pid]
                .governor_roster
                .get("pingala")
                .and_then(|s| s.city)
                == Some(cid);
            return (gpp_districts >= 2 || (gpp_districts >= 1 && has_pingala)).then_some(3);
        }

        // Tier 3: Casa de Contratación (+3 Governor Titles + foreign continent boost)
        if eff("governor_titles") >= 3.0 {
            return (remaining_share >= 0.25).then_some(3);
        }

        None
    }

    /// Scorer bonus in `production_arms.rs` so the routine scorer agrees with
    /// `claim_empire_multiplier_wonder` across all lanes (including Adaptive /
    /// Expansion and peacetime Conquest) and credits Kilwa Kisiwani even
    /// before its 3 free Envoys flip the first Suzerainty. Zero when off.
    pub(super) fn empire_multiplier_wonder_score_bonus(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        spec: &crate::rules::WonderSpec,
    ) -> f64 {
        if !self.claim_empire_multiplier_wonders || g.at_war_with_a_major(pid) {
            return 0.0;
        }
        let Some(tier) = self.empire_multiplier_wonder_tier(g, pid, cid, spec) else {
            return 0.0;
        };
        let scale = match tier {
            5 => 1.8,
            4 => 1.5,
            _ => 1.3,
        };
        (spec.cost * STRATEGIC_WONDER_VALUE_PER_COST * scale).max(STRATEGIC_WONDER_MIN_VALUE * 1.4)
    }

    /// Best qualifying peacetime empire-multiplier wonder for `cid`, with its
    /// priority tier and build turns. `None` when the gene is off or any guard
    /// fails.
    pub(super) fn empire_multiplier_wonder_item(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
    ) -> Option<(u8, f64, Item)> {
        if !self.claim_empire_multiplier_wonders
            || self.base.minor
            || self.base.barb
            || plan.strategy == GrandStrategy::Recovery
            || g.at_war_with_a_major(pid)
        {
            return None;
        }
        let _memo = g.query_memo();
        let city_ids = g.player_city_ids(pid);
        if city_ids.len() < EMPIRE_WONDER_MIN_CITIES {
            return None;
        }
        let city = g.cities.get(&cid)?;
        if city.owner != pid
            || plan.threatened_city == Some(cid)
            || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4)
            || city.buildings.len() < 2
        {
            return None;
        }
        let wonders_in_flight = city_ids
            .iter()
            .filter(|&&other| {
                other != cid && matches!(g.cities[&other].queue.first(), Some(Item::Wonder { .. }))
            })
            .count();
        if wonders_in_flight > 0 {
            return None;
        }
        let production = g.city_yields(cid).production.max(0.5);
        let max_prod = city_ids
            .iter()
            .map(|&other| g.city_yields(other).production)
            .fold(0.0_f64, f64::max);
        if max_prod <= 0.0 || production < max_prod * EMPIRE_WONDER_CITY_PROD_SHARE {
            return None;
        }
        let max_turns = g.game_speed.scale(EMPIRE_WONDER_MAX_STANDARD_TURNS);
        let remaining = g
            .turn_limit()
            .map_or(f64::INFINITY, |limit| limit.saturating_sub(g.turn) as f64);
        let refused = g.blocked_wonders.get(&cid);

        g.producible_items(pid, cid)
            .into_iter()
            .filter_map(|item| {
                let Item::Wonder { wonder, .. } = &item else {
                    return None;
                };
                if refused.is_some_and(|blocked| blocked.contains(wonder))
                    || g.host_unavailable_wonders.contains(wonder)
                {
                    return None;
                }
                let spec = g.rules.wonders.get(wonder)?;
                let tier = self.empire_multiplier_wonder_tier(g, pid, cid, spec)?;
                let host_turns = g.host_production_turns(cid, &item);
                let turns = host_turns.unwrap_or_else(|| {
                    let mult = g.item_prod_mult(pid, cid, Some(&item)).max(0.1);
                    g.item_remaining_cost_for_city(pid, cid, &item) / (production * mult)
                });
                (turns <= max_turns && turns <= remaining * EMPIRE_WONDER_REMAINING_SHARE)
                    .then_some((tier, turns, item))
            })
            .min_by(|a, b| {
                b.0.cmp(&a.0)
                    .then_with(|| a.1.total_cmp(&b.1))
                    .then_with(|| format!("{:?}", a.2).cmp(&format!("{:?}", b.2)))
            })
    }

    /// Peacetime queue claim for one S-tier empire-multiplier wonder in the
    /// best qualifying developed city. Exact no-op when off.
    pub(super) fn claim_empire_multiplier_wonder(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) {
        if !self.claim_empire_multiplier_wonders
            || self.base.minor
            || self.base.barb
            || plan.strategy == GrandStrategy::Recovery
            || g.at_war_with_a_major(pid)
        {
            return;
        }
        let mut best: Option<(u8, f64, f64, u32, Item)> = None;
        for cid in g.player_city_ids(pid) {
            let Some((tier, turns, item)) = self.empire_multiplier_wonder_item(g, pid, cid, plan)
            else {
                continue;
            };
            if let Some(head) = g.cities[&cid].queue.first() {
                if matches!(head, Item::Wonder { .. })
                    || self.early_settler_floor_holds(g, pid, cid, plan)
                    || self.bound_granary_holds(g, pid, cid, plan, head)
                    || matches!(head, Item::Building { building } if building == "monument")
                    || self.deterrence_unit_holds(g, pid, head)
                    || self.idle_route_trader_holds(g, pid, cid, plan, head)
                    || self.backlog_builder_holds(g, pid, cid, plan, head)
                    || self.capped_aqueduct_holds(g, pid, cid, plan, head)
                    || Self::queued_wall_breaker(g, head)
                    || !Self::duel_bargain_may_displace(g, pid, cid, head)
                {
                    continue;
                }
            }
            let production = g.city_yields(cid).production;
            let better = best
                .as_ref()
                .is_none_or(|(old_tier, old_turns, old_prod, old_cid, _)| {
                    (std::cmp::Reverse(tier), turns, -production, cid)
                        < (
                            std::cmp::Reverse(*old_tier),
                            *old_turns,
                            -*old_prod,
                            *old_cid,
                        )
                });
            if better {
                best = Some((tier, turns, production, cid, item));
            }
        }
        let Some((tier, turns, _, cid, item)) = best else {
            return;
        };
        let name = g.cities[&cid].name.clone();
        let label = Self::plain_item(&item);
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
                "{name} starts the {label}";
                "claim-empire-multiplier-wonders: tier-{tier} permanent empire multiplier in \
                 {turns:.1} turns at peace"
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn peaceful_midgame_board() -> (Game, u32) {
        let mut g = Game::new_full(6, 44, 28, 81_205, 330, 0, false);
        g.units.clear();
        g.game_speed = crate::setup::GameSpeed::Quick;
        g.turn = 90;
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.hills = false;
            tile.resource = None;
            tile.improvement = None;
        }
        let cap_pos = crate::hex::offset_to_axial(10, 12);
        let c1 = g.found_city_for(0, cap_pos, None);
        let c2 = g.found_city_for(0, crate::hex::offset_to_axial(16, 12), None);
        let c3 = g.found_city_for(0, crate::hex::offset_to_axial(22, 12), None);
        g.found_city_for(1, crate::hex::offset_to_axial(36, 20), None);
        for cid in [c1, c2, c3] {
            g.cities.get_mut(&cid).unwrap().pop = 12;
            g.cities
                .get_mut(&cid)
                .unwrap()
                .buildings
                .push(crate::name!("monument"));
            g.cities
                .get_mut(&cid)
                .unwrap()
                .buildings
                .push(crate::name!("granary"));
        }
        // Give the capital strong Industrial-era Production (leaving northern
        // flat tiles open beside the City Center for Forbidden City placement).
        g.cities.get_mut(&c1).unwrap().pop = 14;
        for (dx, dy) in [
            (-2, 1),
            (-1, 1),
            (0, 1),
            (1, 1),
            (2, 1),
            (-2, 2),
            (-1, 2),
            (0, 2),
            (1, 2),
            (2, 2),
        ] {
            let pos = crate::hex::offset_to_axial(10 + dx, 12 + dy);
            if let Some(tile) = g.map.tiles.get_mut(&pos) {
                tile.terrain = crate::name!("plains");
                tile.hills = true;
                tile.improvement = Some(crate::name!("mine"));
                tile.owner_city = Some(c1);
                if !g.cities[&c1].owned_tiles.contains(&pos) {
                    g.cities.get_mut(&c1).unwrap().owned_tiles.push(pos);
                }
            }
        }
        crate::game::install_test_district(&mut g, c1, "industrial_zone");
        g.cities
            .get_mut(&c1)
            .unwrap()
            .buildings
            .push(crate::name!("workshop"));
        g.cities
            .get_mut(&c1)
            .unwrap()
            .buildings
            .push(crate::name!("factory"));
        g.cities
            .get_mut(&c1)
            .unwrap()
            .buildings
            .push(crate::name!("coal_power_plant"));
        for tech in ["mining", "apprenticeship", "industrialization", "printing"] {
            g.players[0].techs.insert(Name::new(tech));
        }
        g.board_written();
        (g, c1)
    }

    fn peaceful_plan() -> StrategicPlan {
        StrategicPlan {
            strategy: GrandStrategy::Expansion,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 6,
            assessed_turn: 90,
        }
    }

    #[test]
    fn opt_in_off_by_default_in_new_and_legacy() {
        assert!(!AdvancedAi::new().claim_empire_multiplier_wonders);
        assert!(!AdvancedAi::legacy().claim_empire_multiplier_wonders);
        let mut ai = AdvancedAi::new();
        ai.enable_claim_empire_multiplier_wonders();
        assert!(ai.claim_empire_multiplier_wonders);
        ai.disable_claim_empire_multiplier_wonders();
        assert!(!ai.claim_empire_multiplier_wonders);
    }

    #[test]
    fn claims_forbidden_city_at_peace_and_stands_down_at_war() {
        let (mut g, cap) = peaceful_midgame_board();
        let plan = peaceful_plan();

        let off = AdvancedAi::new();
        assert!(off
            .empire_multiplier_wonder_item(&g, 0, cap, &plan)
            .is_none());

        let mut on = AdvancedAi::new();
        on.enable_claim_empire_multiplier_wonders();
        let pick = on.empire_multiplier_wonder_item(&g, 0, cap, &plan);
        assert!(
            matches!(pick, Some((5, _, Item::Wonder { wonder, .. })) if wonder == "forbidden_city"),
            "on: claims Tier-5 Forbidden City in peaceful developed capital, got {pick:?}"
        );

        on.claim_empire_multiplier_wonder(&mut g, 0, &plan);
        assert!(
            matches!(g.cities[&cap].queue.first(), Some(Item::Wonder { wonder, .. }) if wonder == "forbidden_city"),
            "on: queues Forbidden City in capital"
        );

        // At war with a major, new empire-multiplier wonder claims stand down.
        g.at_war.insert((0, 1));
        assert!(
            on.empire_multiplier_wonder_item(&g, 0, cap, &plan)
                .is_none(),
            "major war blocks new empire-multiplier wonder claims"
        );
    }
}
