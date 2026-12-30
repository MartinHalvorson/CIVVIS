//! `magnus-chop-and-cluster-diamonds`: coordinates `Public Works` / `Serfdom`
//! Builder-charge waves past `Civil Engineering`, seats Magnus (`+50%` chop
//! payout) in Spaceport and Victory-Wonder chop cities, funds a Chop Builder
//! when an uncrewed Spaceport or Diplomatic Victory wonder holds `>= 2`
//! clearable Woods/Stone/Rainforest tiles, and scores multi-city `Government
//! Plaza` / `Industrial Zone` / `Aqueduct` / `Dam` / `Campus` district
//! diamonds.
//!
//! ## Why
//!
//! 1. **`Civil Engineering` breaks `builder_charge_window_card`.**
//!    `competitive_economy.rs` checked only `"serfdom"`, which `Civil
//!    Engineering` obsoletes in favour of `"public_works"` (`+2` Builder
//!    charges and `+30%` Builder production) right before the Spaceport and
//!    `Royal Society` era begins.
//! 2. **Magnus ignores chop waves.** `best_governor_city` gave Magnus `+180`
//!    for a queued `Settler` and `0` for a `Spaceport`, Space Race project, or
//!    Victory Wonder sitting on 2–4 choppable Woods/Stone tiles (`+50%`
//!    `harvest_pct`).
//! 3. **Uncrewed Spaceport / Diplomatic-Wonder forests go unchopped.**
//!    `chop-feeds-the-space-race` and `first-pad-calls-the-builders` spend only
//!    existing Builders (`chop_feeds_the_long_build.rs:90`), while
//!    `royal-society-feeds-the-launch` starts only *after* both the Spaceport
//!    and `royal_society` are already complete.
//! 4. **Isolated `Government Plaza` and missed multi-city `Industrial Zone`
//!    diamonds.** `iz_support_neighbor_adjacency_nudge` ran only for
//!    `aqueduct | dam | canal`, giving `government_plaza` (`+1.5` raw
//!    adjacency to every adjacent specialty district across own cities) `0.0`
//!    retroactive cluster credit and giving `industrial_zone` `0.0` forward
//!    lookahead for adjacent legal unbuilt `aqueduct` / `dam` diamond plots.
//!
//! Off by default (`Kind::OptIn`); every entry point returns immediately before
//! reading the board while off.

use super::chop_feeds_the_long_build::SPACE_RACE_RADIUS;
use super::chop_for_expansion::CHOP_OPERATIONS;
use super::*;
use crate::game::adjacency::PlanAssumption;

const MAGNUS_CHOP_MIN_REMAINING_TURNS: f64 = 6.0;
const CHOP_BUILDER_BUY_MIN_REMAINING_TURNS: f64 = 8.0;
const CHOP_BUILDER_FAITH_RESERVE: f64 = 150.0;
const CHOP_BUILDER_GOLD_BUFFER: f64 = 120.0;
const LIANG_NEARBY_RADIUS: i32 = 4;

impl AdvancedAi {
    /// Count owned tiles of `cid` that currently offer a Production-paying
    /// clearing/harvest operation (`remove_woods`, `remove_rainforest`,
    /// `harvest`) and are not protected for National Parks / Appeal conversion.
    pub(super) fn count_city_production_chops(&self, g: &Game, pid: usize, cid: u32) -> usize {
        let Some(city) = g.cities.get(&cid) else {
            return 0;
        };
        if city.owner != pid {
            return 0;
        }
        let mut count = 0usize;
        for &pos in &city.owned_tiles {
            if self.conversion_preserves_woods(g, pos) {
                continue;
            }
            let pays_prod = g
                .builder_operations(pid, pos)
                .into_iter()
                .filter(|op| CHOP_OPERATIONS.contains(&op.as_str()))
                .any(|op| {
                    g.builder_operation_payout(pid, pos, &op)
                        .into_iter()
                        .any(|(kind, amount)| kind == "production" && amount > 0.0)
                });
            if pays_prod {
                count += 1;
            }
        }
        count
    }

    /// Whether `cid` has a high-leverage Spaceport, Space Race project, or
    /// strategic Victory Wonder at the head of its queue with at least
    /// `min_turns` of city production remaining.
    fn city_runs_chop_worthy_head(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        lane: GrandStrategy,
        min_turns: f64,
    ) -> Option<(bool, f64)> {
        let city = g.cities.get(&cid)?;
        if city.owner != pid || city.hp < CITY_MAX_HP {
            return None;
        }
        let head = city.queue.first()?;
        let is_space = match head {
            Item::District { district, .. } if district.as_str() == "spaceport" => true,
            Item::Project { project } if Game::is_space_project(project.as_str()) => true,
            Item::Wonder { wonder, .. } => {
                let diplo_pts = g.victory_conditions.diplomatic
                    && diplo_wonder_claim::diplomatic_points(g, head) > 0.0;
                let strat_val = g.rules.wonders.get(*wonder).map_or(0.0, |spec| {
                    self.strategic_wonder_value(g, pid, cid, spec, lane)
                });
                if !diplo_pts && strat_val < STRATEGIC_WONDER_MIN_VALUE {
                    return None;
                }
                false
            }
            _ => return None,
        };
        let prod = (g.city_production_for_item(cid, head) * g.item_prod_mult(pid, cid, Some(head)))
            .max(0.5);
        let rem = g.item_remaining_cost_for_city(pid, cid, head);
        let turns_left = rem / prod;
        (turns_left >= min_turns).then_some((is_space, turns_left))
    }

    /// `magnus-chop-and-cluster-diamonds`: upgrades `builder_charge_window_card`
    /// to prefer `"public_works"` (post-`Civil Engineering`) before
    /// `"serfdom"` during legal policy-change windows without evicting
    /// non-production economic cards on 6-player ladders.
    pub(super) fn magnus_builder_charge_card(&self, g: &Game, pid: usize) -> Option<&'static str> {
        if !self.magnus_chop_and_cluster_diamonds || g.host_policy_change_blocked(pid) {
            return None;
        }
        let available = g.available_policies(pid);
        let card = ["public_works", "serfdom"]
            .into_iter()
            .find(|&c| g.has_policy(pid, c) || available.contains(&Name::new(c)))?;
        let full_window = self.builder_charge_window || self.large_no_barbarians_planning_game(g);
        let window_turns = g.game_speed.scale(3.0).max(1.5);
        let due_builder = g.player_city_ids(pid).into_iter().any(|cid| {
            let Some(item @ Item::Unit { unit }) = g.cities[&cid].queue.first() else {
                return false;
            };
            if unit != "builder" {
                return false;
            }
            if !full_window {
                let horizon = g.game_speed.scale(4.0).max(1.0);
                if g.host_buildable.contains_key(&cid) || g.host_policy_change_window(pid).is_some()
                {
                    return g.host_policy_change_window(pid) == Some(true)
                        && g.host_production_turns(cid, item)
                            .is_some_and(|turns| turns >= 1.0 && turns <= horizon);
                }
                let rate =
                    g.city_production_for_item(cid, item) * g.item_prod_mult(pid, cid, Some(item));
                return rate > 0.0
                    && g.item_remaining_cost_for_city(pid, cid, item) <= horizon * rate;
            }
            let rate =
                g.city_production_for_item(cid, item) * g.item_prod_mult(pid, cid, Some(item));
            rate > 0.0 && g.item_remaining_cost_for_city(pid, cid, item) / rate <= window_turns
        });
        due_builder.then_some(card)
    }

    /// `magnus-chop-and-cluster-diamonds`: placement bonus for Magnus (`+50%`
    /// `harvest_pct`) in `best_governor_city` when `city_id` is building a
    /// Spaceport, Space Race project, or Victory Wonder with clearable tiles.
    pub(super) fn magnus_chop_governor_bonus(
        &self,
        g: &Game,
        pid: usize,
        city_id: u32,
        governor: &str,
        plan: &StrategicPlan,
    ) -> f64 {
        if !self.magnus_chop_and_cluster_diamonds
            || governor != "magnus"
            || plan.threatened_city == Some(city_id)
        {
            return 0.0;
        }
        let Some((is_space, _)) = self.city_runs_chop_worthy_head(
            g,
            pid,
            city_id,
            plan.strategy,
            MAGNUS_CHOP_MIN_REMAINING_TURNS,
        ) else {
            return 0.0;
        };
        let chops = self.count_city_production_chops(g, pid, city_id);
        let min_chops = if is_space { 1 } else { 2 };
        if chops < min_chops {
            return 0.0;
        }
        160.0 + (chops.min(4) as f64) * 95.0
    }

    /// `magnus-chop-and-cluster-diamonds`: purchase one Chop Builder (with
    /// Monumentality Faith first, else surplus Gold) when an unthreatened
    /// Spaceport, Space Race project, or Diplomatic Victory wonder city holds
    /// `>= 2` Production-choppable tiles and has no Builder with charges within
    /// [`SPACE_RACE_RADIUS`] nor a nearby city already training one.
    pub(super) fn buy_magnus_chop_builder(
        &mut self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> bool {
        if !self.magnus_chop_and_cluster_diamonds
            || g.players[pid].is_barbarian
            || !g.players[pid].is_major()
            || plan.threatened_city.is_some()
        {
            return false;
        }
        // Find the highest-priority uncrewed chop city.
        let mut target_city: Option<(bool, usize, u32, Pos)> = None;
        for cid in g.player_city_ids(pid) {
            let Some((is_space, _)) = self.city_runs_chop_worthy_head(
                g,
                pid,
                cid,
                plan.strategy,
                CHOP_BUILDER_BUY_MIN_REMAINING_TURNS,
            ) else {
                continue;
            };
            // Only buy for Space Race / Spaceport or Diplomatic Victory wonders.
            if !is_space {
                let head = g.cities[&cid].queue.first();
                let is_diplo = g.victory_conditions.diplomatic
                    && head
                        .is_some_and(|item| diplo_wonder_claim::diplomatic_points(g, item) > 0.0);
                if !is_diplo {
                    continue;
                }
            }
            let chops = self.count_city_production_chops(g, pid, cid);
            if chops < 2 {
                continue;
            }
            let city_pos = g.cities[&cid].pos;
            let crew_nearby = g.player_unit_ids(pid).into_iter().any(|uid| {
                let u = &g.units[&uid];
                u.kind == "builder"
                    && u.charges > 0
                    && g.wdist(u.pos, city_pos) <= SPACE_RACE_RADIUS
            });
            if crew_nearby {
                continue;
            }
            let training_nearby = g.player_city_ids(pid).into_iter().any(|other| {
                g.wdist(g.cities[&other].pos, city_pos) <= LIANG_NEARBY_RADIUS
                    && matches!(
                        g.cities[&other].queue.first(),
                        Some(Item::Unit { unit }) if unit == "builder"
                    )
            });
            if training_nearby {
                continue;
            }
            let cand = (is_space, chops, cid, city_pos);
            if target_city
                .as_ref()
                .is_none_or(|prev| (cand.0, cand.1) > (prev.0, prev.1))
            {
                target_city = Some(cand);
            }
        }
        let Some((_, chops, chop_cid, chop_pos)) = target_city else {
            return false;
        };

        // Prefer Liang's established city if within LIANG_NEARBY_RADIUS (+1 charge), else chop_cid.
        let liang = crate::name!("liang");
        let liang_cid = g.players[pid]
            .governor_roster
            .get_interned(liang)
            .and_then(|st| {
                let c = st.city?;
                let est = g.rules.governors.get_interned(liang)?.establish_turns;
                (g.turn >= st.disabled_until
                    && g.turn.saturating_sub(st.assigned_turn) >= est
                    && g.cities.get(&c).is_some_and(|city| city.owner == pid)
                    && g.wdist(g.cities[&c].pos, chop_pos) <= LIANG_NEARBY_RADIUS)
                    .then_some(c)
            });
        let buy_candidates: [u32; 2] = [liang_cid.unwrap_or(chop_cid), chop_cid];
        let builder_name = crate::name!("builder");
        let builder_item = Item::Unit { unit: builder_name };

        // 1. Try Monumentality Faith purchase above reserve.
        for &buy_cid in &buy_candidates {
            if g.purchase_is_blocked(buy_cid, &builder_item) {
                continue;
            }
            if let Some(faith_cost) = g.unit_purchase_cost(pid, buy_cid, "builder", "faith") {
                if g.players[pid].faith + f64::EPSILON >= faith_cost + CHOP_BUILDER_FAITH_RESERVE {
                    let act = Action::Buy {
                        city: buy_cid,
                        unit: builder_name,
                        formation: 0,
                        currency: "faith".to_string(),
                    };
                    if g.apply(pid, &act).is_ok() {
                        think!(self.journal(), Economy, Decision,
                            "Buying a Faith Chop Builder in {} for {} ({chops} clearable tiles)",
                            g.cities[&buy_cid].name, g.cities[&chop_cid].name;
                            "magnus-chop-and-cluster-diamonds: {faith_cost:.0} Faith supplies an uncrewed Spaceport/wonder chop wave");
                        return true;
                    }
                }
            }
        }

        // 2. Try surplus Gold purchase above working + upkeep reserve + buffer.
        let base_reserve = self.working_treasury_reserve(g, pid, 150.0);
        let reserve = self.purchase_upkeep_floor(g, pid, base_reserve)
            + g.game_speed.scale(CHOP_BUILDER_GOLD_BUFFER);
        for &buy_cid in &buy_candidates {
            if g.purchase_is_blocked(buy_cid, &builder_item) {
                continue;
            }
            if let Some(gold_cost) = g.unit_purchase_cost(pid, buy_cid, "builder", "gold") {
                if g.players[pid].gold + f64::EPSILON >= reserve + gold_cost {
                    let act = Action::Buy {
                        city: buy_cid,
                        unit: builder_name,
                        formation: 0,
                        currency: "gold".to_string(),
                    };
                    if g.apply(pid, &act).is_ok() {
                        think!(self.journal(), Economy, Decision,
                            "Buying a Gold Chop Builder in {} for {} ({chops} clearable tiles)",
                            g.cities[&buy_cid].name, g.cities[&chop_cid].name;
                            "magnus-chop-and-cluster-diamonds: {gold_cost:.0} Gold above {reserve:.0} reserve supplies an uncrewed Spaceport/wonder chop wave");
                        return true;
                    }
                }
            }
        }
        false
    }

    /// `magnus-chop-and-cluster-diamonds`: multi-city retroactive neighbor
    /// adjacency (`Government Plaza`, `Diplomatic Quarter`, and specialty
    /// triangles, including cross-lane Rationalism `+4` Campus lifts on
    /// foundations) plus 1-step forward `Industrial Zone` diamond lookahead for
    /// adjacent legal unbuilt `Aqueduct` / `Dam` plots across own cities.
    pub(super) fn district_cluster_diamond_bonus(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        district: Name,
        pos: Pos,
        lane: GrandStrategy,
    ) -> f64 {
        if !self.magnus_chop_and_cluster_diamonds {
            return 0.0;
        }
        let Some(tile) = g.map.get(pos) else {
            return 0.0;
        };
        if tile.district.is_some() || tile.district_foundation.is_some() {
            return 0.0;
        }
        let family = g.district_family(district);
        let mut total_bonus = 0.0_f64;

        // 1. Retroactive multi-city neighbor adjacency for districts NOT already
        //    credited by `iz_support_neighbor_adjacency_nudge` (`government_plaza`,
        //    `diplomatic_quarter`, and specialty districts).
        let already_nudged = matches!(family.as_str(), "aqueduct" | "dam" | "canal")
            || (self.plays_planning_rules()
                && g.base_ruleset.uses_bbg()
                && family == "neighborhood");
        if !already_nudged {
            let mut placed = *tile;
            placed.district = Some(district);
            placed.improvement = None;
            placed.pillaged = false;
            if g.players[pid].civ != "Vietnam" || !g.rules.districts[district].specialty {
                placed.feature = None;
            }
            let plan = PlanAssumption {
                city_center: None,
                foundations: true,
            };
            let seowon = crate::name!("seowon");
            let iz_name = crate::name!("industrial_zone");
            let campus_name = crate::name!("campus");
            let coal_plant = crate::name!("coal_power_plant");
            let guilds = crate::name!("guilds");
            let has_craftsmen = g.players[pid].civics.contains(&guilds);
            let high_adj_bar = g.rules.abilities.requires_campus_has_high_adjacency;

            let mut neighbor_gain = 0.0_f64;
            let mut threshold_crossings = 0usize;
            for at in g.nbrs(pos) {
                let Some(nb) = g.map.get(at) else {
                    continue;
                };
                if nb.pillaged {
                    continue;
                }
                let Some(adj_dist) = nb
                    .district
                    .or_else(|| nb.district_foundation.as_ref().map(|f| f.district))
                else {
                    continue;
                };
                if adj_dist == seowon || g.rules.districts[adj_dist].adjacency.is_empty() {
                    continue;
                }
                let Some(adj_city) = nb
                    .owner_city
                    .and_then(|c| g.cities.get(&c))
                    .filter(|c| c.owner == pid)
                else {
                    continue;
                };
                let adj_family = g.district_family(adj_dist);
                let before = g.district_adjacency_assuming(adj_dist, at, Some(&plan), None);
                let mut delta = g.district_adjacency_beside(adj_dist, at, plan, None, &placed);
                delta.add_scaled(before, -1.0);

                // Check if this placement pushes a standing or foundation Campus across +4 (Rationalism),
                // avoiding double-counting when `rationalism_triangle_bonus` already fired on assigned Science + standing Campus.
                if adj_family == campus_name && delta.science > 0.0 {
                    let already_counted = self.victory_target == Some(VictoryTarget::Science)
                        && nb.district.is_some();
                    if !already_counted
                        && before.science < high_adj_bar
                        && before.science + delta.science >= high_adj_bar
                    {
                        threshold_crossings += 1;
                    }
                }

                // Scale IZ adjacency by Craftsmen / Coal Power Plant multipliers.
                if adj_family == iz_name && delta.production > 0.0 {
                    let mult = if adj_city.buildings.contains(&coal_plant) {
                        2.5
                    } else if has_craftsmen {
                        1.5
                    } else {
                        1.25
                    };
                    delta.production *= mult;
                }
                neighbor_gain += self.yield_value(delta, lane).max(0.0);
            }
            let cap = if family == "government_plaza" {
                110.0
            } else {
                36.0
            };
            total_bonus += (neighbor_gain * 14.0).min(cap);
            total_bonus += (threshold_crossings.min(2) as f64) * 65.0;
        }

        // 2. 1-step forward Industrial Zone diamond lookahead: reward IZ plots
        //    adjacent to legal unbuilt Aqueduct / Dam plots of `cid` or a
        //    neighboring own city (forming a +5 to +8 multi-city IZ diamond).
        if family == "industrial_zone" {
            let aqueduct = crate::name!("aqueduct");
            let dam = crate::name!("dam");
            let mut potential_major_supports = 0usize;
            for at in g.nbrs(pos) {
                let Some(nb) = g.map.get(at) else {
                    continue;
                };
                if nb.district.is_some()
                    || nb.district_foundation.is_some()
                    || nb.wonder.is_some()
                    || g.city_at(at).is_some()
                    || g.rules.is_water(nb)
                    || !g.rules.is_passable(nb)
                {
                    continue;
                }
                // Check `cid` and any neighboring own city within 3 tiles of `at`.
                let candidate_owner = nb
                    .owner_city
                    .filter(|c| g.cities.get(c).is_some_and(|city| city.owner == pid))
                    .or(Some(cid));
                let Some(support_cid) = candidate_owner else {
                    continue;
                };
                let support_city = &g.cities[&support_cid];
                let can_host_aqueduct =
                    !Self::city_holds_district_family(g, support_city, "aqueduct")
                        && Self::plot_satisfies_aqueduct_geometry(g, support_city.pos, at);
                let can_host_dam = !Self::city_holds_district_family(g, support_city, "dam")
                    && g.rules.districts.contains_key(dam)
                    && g.district_sites(support_cid, dam).contains(&at);
                let _ = aqueduct;
                if can_host_aqueduct || can_host_dam {
                    potential_major_supports += 1;
                }
            }
            total_bonus += match potential_major_supports {
                0 => 0.0,
                1 => 22.0,
                _ => 50.0,
            };
        }

        total_bonus
    }

    /// Fast exact geometric check for an unbuilt Aqueduct plot `at` serving
    /// `city_pos`: adjacent to `city_pos` (`wdist == 1`) and touching fresh
    /// water (a river edge not exclusively shared with `city_pos`, a lake, an
    /// oasis, or a mountain). Verified via `g.district_sites` when Engineering
    /// is already unlocked, and checked directly from tile rules before
    /// Engineering so Ancient/Classical/early-Medieval IZ placement reserves/aligns
    /// with the diamond!
    fn plot_satisfies_aqueduct_geometry(g: &Game, city_pos: Pos, at: Pos) -> bool {
        if g.wdist(city_pos, at) != 1 {
            return false;
        }
        let Some(tile) = g.map.get(at) else {
            return false;
        };
        if tile.feature == Some(crate::name!("oasis")) {
            return true;
        }
        // Adjacent mountain or lake (different from city_pos) or river edge on `at` other than the `at <-> city_pos` edge.
        for nb_pos in g.nbrs(at) {
            if nb_pos != city_pos && g.battle_crosses_river(at, nb_pos) {
                return true;
            }
            if nb_pos == city_pos {
                continue;
            }
            let Some(nb_tile) = g.map.get(nb_pos) else {
                continue;
            };
            if nb_tile.terrain.as_str().ends_with("mountain")
                || nb_tile.terrain == "mountain"
                || nb_tile.terrain == "lake"
            {
                return true;
            }
        }
        false
    }
}

#[cfg(test)]
mod tests;
