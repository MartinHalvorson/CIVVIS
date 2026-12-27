//! `governments-price-board-and-ally-payoffs`: choose unlocked Governments by
//! evaluating their real Gathering Storm board payoffs instead of a static
//! per-lane preference list.
//!
//! **Why this matters.**
//! The baseline `government_priorities` list picks a fixed government per
//! `GrandStrategy` regardless of board state:
//! - A Culture/Diplomacy/Recovery seat takes Democracy even with zero Allies
//!   or Suzerained trade partners, giving up Communism's `+10%` empire Science
//!   and `+0.6 Production/pop` across Governor cities (often `+30–45`
//!   Production/turn!).
//! - A Science/Expansion seat takes Communism even when it runs 6+ Allied or
//!   Suzerained trade routes (where Democracy pays `+24 Food, +24 Production`
//!   plus a `-15%` Gold purchase discount).
//! - A Diplomacy or heavily walled empire ignores Monarchy's `+2` Diplomatic
//!   Favor per Renaissance Wall, `+50%` Influence, and `+1/+2/+3` Housing per
//!   wall tier.
//! - A late-game empire ignores whether Digital Democracy's `-3 Combat
//!   Strength` hurts an active war, whether Corporate Libertarianism's `-10%`
//!   Science slows a Space Race, or whether Synthetic Technocracy's `+3 Power
//!   per city` and `+30%` Project Production unlocks dark Research Labs and
//!   accelerates Space/Congress projects.
//!
//! Respects Culture intolerance matching (`culture_match`), never downgrades
//! policy-slot capacity, never triggers repeat-government Anarchy, and is
//! opt-in (`governments_price_board_and_ally_payoffs = false`) + gated on
//! `self.plays_planning_rules()` for exact legacy/frozen parity.

use super::*;

fn gov_slot_count(g: &Game, name: &str) -> i64 {
    g.rules.governments.get(name).map_or(0, |spec| {
        spec.slots.military + spec.slots.economic + spec.slots.diplomatic + spec.slots.wildcard
    })
}

fn gov_unlocked(g: &Game, pid: usize, name: &str) -> bool {
    g.rules.governments.get(name).is_some_and(|spec| {
        spec.civic
            .as_ref()
            .is_none_or(|civic| g.players[pid].civics.contains(civic))
    })
}

struct BoardGovContext {
    cities: usize,
    cities_with_district: usize,
    cities_building_district: usize,
    building_wonder: bool,
    wall_levels: usize,
    housing_capped_walled_cities: usize,
    renaissance_walls: usize,
    governor_city_pop: f64,
    governor_gold: f64,
    empire_science: f64,
    ally_suz_routes: usize,
    ally_suz_partners: usize,
    trade_capacity: usize,
    cities_needing_power: usize,
    total_districts: usize,
    amenity_short_cities: usize,
    comm_encamp_prod: f64,
    improved_strategics: usize,
    at_major_war: bool,
    in_space_race: bool,
    still_needs_space_techs: bool,
    gold_bank: f64,
    gold_per_turn: f64,
    faith_bank: f64,
    faith_per_turn: f64,
}

impl BoardGovContext {
    fn gather(g: &Game, pid: usize) -> Self {
        let city_ids = g.player_city_ids(pid);
        let gov_cities: BTreeSet<u32> = g.players[pid]
            .governor_roster
            .values()
            .filter(|gov| gov.disabled_until <= g.turn)
            .filter_map(|gov| gov.city)
            .collect();

        let mut cities_with_district = 0usize;
        let mut cities_building_district = 0usize;
        let mut building_wonder = false;
        let mut wall_levels = 0usize;
        let mut housing_capped_walled_cities = 0usize;
        let mut renaissance_walls = 0usize;
        let mut governor_city_pop = 0.0;
        let mut governor_gold = 0.0;
        let mut empire_science = 0.0;
        let mut cities_needing_power = 0usize;
        let mut total_districts = 0usize;
        let mut amenity_short_cities = 0usize;
        let mut comm_encamp_prod = 0.0;
        let mut improved_strategics = 0usize;
        let mut faith_per_turn = 0.0;

        for cid in &city_ids {
            let city = &g.cities[cid];
            let yields = g.city_yields(*cid);
            empire_science += yields.science;
            faith_per_turn += yields.faith;
            let dist_count = city.districts.len();
            total_districts += dist_count;
            if dist_count > 0 {
                cities_with_district += 1;
            }
            match city.queue.first() {
                Some(Item::District { .. }) => cities_building_district += 1,
                Some(Item::Wonder { .. }) => building_wonder = true,
                _ => {}
            }
            let mut city_walls = 0usize;
            for b in &city.buildings {
                match b.as_str() {
                    "walls" => city_walls += 1,
                    "medieval_walls" => city_walls += 1,
                    "renaissance_walls" => {
                        city_walls += 1;
                        renaissance_walls += 1;
                    }
                    _ => {}
                }
            }
            wall_levels += city_walls;
            if city_walls > 0 && city.pop as f64 + 1.0 >= g.city_housing(city) {
                housing_capped_walled_cities += 1;
            }
            if gov_cities.contains(cid) {
                governor_city_pop += city.pop as f64;
                governor_gold += yields.gold;
            }
            let demand = g.city_power_demand(city);
            if demand > 0.0
                && (g.city_power_supply(city) + 1e-9 < demand
                    || !g.players[pid].power_fuel_consumed.is_empty())
            {
                cities_needing_power += 1;
            }
            if g.city_amenities(city) < 1 {
                amenity_short_cities += 1;
            }
            let has_comm_or_enc = city.districts.keys().any(|d| {
                matches!(
                    g.district_family(*d).as_str(),
                    "commercial_hub" | "encampment"
                )
            });
            if has_comm_or_enc {
                comm_encamp_prod += yields.production;
            }
            for pos in &city.owned_tiles {
                let tile = &g.map.tiles[pos];
                if tile.pillaged || tile.improvement.is_none() {
                    continue;
                }
                if let Some(res) = &tile.resource {
                    if g.rules
                        .resources
                        .get(*res)
                        .is_some_and(|r| r.class == "strategic")
                    {
                        improved_strategics += 1;
                    }
                }
            }
        }

        let ally_suz_routes = g
            .routes
            .iter()
            .filter(|r| r.owner == pid)
            .filter(|r| {
                g.cities.get(&r.dest).is_some_and(|dest| {
                    let other = dest.owner;
                    other != pid
                        && (g.alliance_with(pid, other).is_some()
                            || g.suzerain_of(other) == Some(pid))
                })
            })
            .count();

        let ally_suz_partners = g
            .players
            .iter()
            .filter(|p| {
                p.alive
                    && p.id != pid
                    && !p.is_barbarian
                    && (g.alliance_with(pid, p.id).is_some() || g.suzerain_of(p.id) == Some(pid))
            })
            .count();

        let trade_capacity = g.trade_capacity(pid).max(0) as usize;
        let in_space_race = g.players[pid].techs.contains(&crate::name!("rocketry"))
            || city_ids
                .iter()
                .any(|cid| g.city_has_district_family(&g.cities[cid], crate::name!("spaceport")));
        let still_needs_space_techs = !g.players[pid]
            .techs
            .contains(&crate::name!("offworld_mission"));

        Self {
            cities: city_ids.len(),
            cities_with_district,
            cities_building_district,
            building_wonder,
            wall_levels,
            housing_capped_walled_cities,
            renaissance_walls,
            governor_city_pop,
            governor_gold,
            empire_science,
            ally_suz_routes,
            ally_suz_partners,
            trade_capacity,
            cities_needing_power,
            total_districts,
            amenity_short_cities,
            comm_encamp_prod,
            improved_strategics,
            at_major_war: g.at_war_with_a_major(pid),
            in_space_race,
            still_needs_space_techs,
            gold_bank: g.players[pid].gold,
            gold_per_turn: g.players[pid].gold_per_turn,
            faith_bank: g.players[pid].faith,
            faith_per_turn,
        }
    }
}

impl AdvancedAi {
    /// Score an unlocked government using live Gathering Storm board payoffs.
    #[cfg(test)]
    pub(super) fn score_board_government(
        &self,
        g: &Game,
        pid: usize,
        gov: &str,
        strategy: GrandStrategy,
        objective: GrandStrategy,
    ) -> f64 {
        let ctx = BoardGovContext::gather(g, pid);
        self.score_board_government_with_ctx(g, gov, strategy, objective, false, &ctx)
    }

    fn score_board_government_with_ctx(
        &self,
        g: &Game,
        gov: &str,
        strategy: GrandStrategy,
        objective: GrandStrategy,
        armed_oligarchy: bool,
        ctx: &BoardGovContext,
    ) -> f64 {
        let diplo_lane = matches!(objective, GrandStrategy::Diplomacy)
            || self.victory_target == Some(VictoryTarget::Diplomacy);
        let culture_lane = matches!(objective, GrandStrategy::Culture)
            || self.victory_target == Some(VictoryTarget::Culture);
        let science_lane = matches!(objective, GrandStrategy::Science)
            || self.victory_target == Some(VictoryTarget::Science);
        let war_lane = matches!(objective, GrandStrategy::Conquest)
            || self.victory_target == Some(VictoryTarget::Domination);
        let religion_lane = matches!(objective, GrandStrategy::Religion)
            || self.victory_target == Some(VictoryTarget::Religion);

        let slots = gov_slot_count(g, gov) as f64;
        let base = slots * 45.0;

        match gov {
            // ── Tier 1 (4 slots) ─────────────────────────────────────────
            "classical_republic" => {
                let housing_amenity = (ctx.cities_with_district.max(1) as f64) * 20.0;
                let gpp = if science_lane || culture_lane || religion_lane || diplo_lane {
                    26.0
                } else {
                    14.0
                };
                let peace_bonus = if !ctx.at_major_war { 22.0 } else { 0.0 };
                base + housing_amenity + gpp + peace_bonus
            }
            "oligarchy" => {
                let war_bonus = if ctx.at_major_war {
                    110.0
                } else if war_lane {
                    62.0
                } else if armed_oligarchy {
                    52.0
                } else {
                    14.0
                };
                base + war_bonus
            }
            "autocracy" => {
                let wonder_bonus = if ctx.building_wonder { 65.0 } else { 10.0 };
                let early_cap = if ctx.cities <= 2 && ctx.cities_with_district == 0 {
                    40.0
                } else {
                    15.0
                };
                base + wonder_bonus + early_cap
            }

            // ── Tier 2 (6 slots) ─────────────────────────────────────────
            "merchant_republic" => {
                let dist_prod = ctx.cities_building_district as f64 * 18.0 + 38.0;
                let gov_gold = ctx.governor_gold * 0.10 * 2.5;
                let econ_slots = if science_lane || culture_lane || diplo_lane {
                    24.0
                } else {
                    14.0
                };
                base + dist_prod + gov_gold + econ_slots
            }
            "monarchy" => {
                let wall_housing =
                    ctx.wall_levels as f64 * 9.0 + ctx.housing_capped_walled_cities as f64 * 16.0;
                let favor_weight = if diplo_lane { 26.0 } else { 6.0 };
                let wall_favor = ctx.renaissance_walls as f64 * 2.0 * favor_weight;
                let influence = if diplo_lane { 36.0 } else { 16.0 };
                let war_slots = if ctx.at_major_war || war_lane {
                    26.0
                } else {
                    8.0
                };
                base + wall_housing + wall_favor + influence + war_slots
            }
            "theocracy" => {
                let rel_bonus = if religion_lane { 135.0 } else { 0.0 };
                let faith_scale = (ctx.governor_city_pop * 0.5).min(40.0)
                    * if religion_lane || culture_lane {
                        1.6
                    } else {
                        0.7
                    };
                let faith_discount = if ctx.faith_bank >= 600.0 || ctx.faith_per_turn >= 45.0 {
                    if religion_lane || culture_lane || war_lane {
                        62.0
                    } else {
                        26.0
                    }
                } else {
                    10.0
                };
                base + rel_bonus + faith_scale + faith_discount
            }

            // ── Tier 3 (8 slots) ─────────────────────────────────────────
            "communism" => {
                let gov_prod = ctx.governor_city_pop * 0.6;
                let sci_gain = ctx.empire_science * 0.10;
                let yield_score = self.yield_value(
                    Yields {
                        production: gov_prod,
                        science: sci_gain,
                        ..Yields::default()
                    },
                    strategy,
                ) * 3.5;
                let lane_bonus = if science_lane { 48.0 } else { 18.0 };
                base + yield_score + lane_bonus
            }
            "democracy" => {
                let potential = ctx
                    .ally_suz_partners
                    .min(ctx.trade_capacity)
                    .saturating_sub(ctx.ally_suz_routes);
                let effective_routes = ctx.ally_suz_routes as f64 + potential as f64 * 0.45;
                let trade_yields = Yields {
                    food: effective_routes * 4.0,
                    production: effective_routes * 4.0,
                    ..Yields::default()
                };
                let trade_score = self.yield_value(trade_yields, strategy) * 3.5;
                let gold_discount = (ctx.gold_bank / 55.0).min(45.0)
                    + (ctx.gold_per_turn.max(0.0) * 0.25).min(35.0);
                let lane_bonus = if diplo_lane || culture_lane {
                    32.0
                } else {
                    12.0
                };
                base + trade_score + gold_discount + lane_bonus
            }
            "fascism" => {
                let combat = if war_lane && ctx.at_major_war {
                    185.0
                } else if ctx.at_major_war {
                    135.0
                } else if war_lane {
                    115.0
                } else {
                    12.0
                };
                base + combat
            }

            // ── Tier 4 (10 slots) ────────────────────────────────────────
            "synthetic_technocracy" => {
                let power_val = ctx.cities_needing_power as f64 * 30.0 + ctx.cities as f64 * 6.0;
                let project_val = if science_lane || ctx.in_space_race {
                    185.0
                } else if diplo_lane {
                    70.0
                } else {
                    35.0
                };
                let tourism_penalty = if culture_lane { -140.0 } else { 0.0 };
                base + power_val + project_val + tourism_penalty
            }
            "digital_democracy" => {
                let amenities = ctx.cities as f64 * 12.0 + ctx.amenity_short_cities as f64 * 18.0;
                let culture =
                    ctx.total_districts as f64 * 2.0 * if culture_lane { 2.8 } else { 0.9 };
                let diplo_slots = if diplo_lane { 75.0 } else { 20.0 };
                let war_penalty = if ctx.at_major_war || war_lane {
                    -105.0
                } else {
                    0.0
                };
                base + amenities + culture + diplo_slots + war_penalty
            }
            "corporate_libertarianism" => {
                let prod_val = self.yield_value(
                    Yields {
                        production: ctx.comm_encamp_prod * 0.10,
                        ..Yields::default()
                    },
                    strategy,
                ) * 3.5;
                let fuel_val = ctx.improved_strategics as f64
                    * if ctx.at_major_war || war_lane {
                        22.0
                    } else {
                        10.0
                    };
                let sci_penalty = if science_lane && ctx.still_needs_space_techs {
                    -145.0
                } else if ctx.still_needs_space_techs {
                    -40.0
                } else {
                    0.0
                };
                base + prod_val + fuel_val + sci_penalty
            }

            _ => base,
        }
    }

    /// Pick the highest-value unlocked Government on the current board within
    /// the top unlocked slot tier, respecting Culture intolerance matching and
    /// Anarchy prevention. Returns `None` when the gene is off or inactive.
    pub(super) fn board_government_choice(
        &self,
        g: &Game,
        pid: usize,
        strategy: GrandStrategy,
        objective: GrandStrategy,
        culture_match_active: bool,
        armed_oligarchy: bool,
    ) -> Option<String> {
        if !self.governments_price_board_and_ally_payoffs
            || !self.plays_planning_rules()
            || culture_match_active
        {
            return None;
        }
        // Religion lane intentionally retains Theocracy for +5 theological CS
        // and -15% Apostle/Missionary Faith discount while actively converting.
        if matches!(objective, GrandStrategy::Religion)
            && gov_unlocked(g, pid, "theocracy")
            && g.players[pid].government.as_deref() == Some("theocracy")
        {
            return None;
        }

        let current_gov = g.players[pid].government.as_deref();
        let current_cap = current_gov.map_or(0, |name| gov_slot_count(g, name));
        let unlocked_govs: Vec<String> = g
            .rules
            .governments
            .keys()
            .map(|k| k.to_string())
            .filter(|name| gov_unlocked(g, pid, name))
            .collect();
        let max_cap = unlocked_govs
            .iter()
            .map(|name| gov_slot_count(g, name))
            .max()
            .unwrap_or(0);
        if max_cap == 0 || max_cap < current_cap {
            return None;
        }

        let ctx = BoardGovContext::gather(g, pid);
        let current_score = current_gov.map(|name| {
            self.score_board_government_with_ctx(
                g,
                name,
                strategy,
                objective,
                armed_oligarchy,
                &ctx,
            )
        });

        let mut best: Option<(f64, String)> = None;
        for name in unlocked_govs {
            let cap = gov_slot_count(g, &name);
            if cap != max_cap {
                continue;
            }
            let returning = g.players[pid].past_governments.contains(&name);
            if current_gov != Some(name.as_str()) && returning && cap == current_cap {
                continue;
            }
            let score = self.score_board_government_with_ctx(
                g,
                &name,
                strategy,
                objective,
                armed_oligarchy,
                &ctx,
            );
            if best.as_ref().is_none_or(|(best_score, best_name)| {
                score > *best_score || (score == *best_score && name < *best_name)
            }) {
                best = Some((score, name));
            }
        }

        let (best_score, best_name) = best?;
        // Avoid lateral same-tier churn unless the new government clearly wins.
        if let (Some(cur), Some(cur_score)) = (current_gov, current_score) {
            if cur != best_name.as_str() && max_cap == current_cap && best_score < cur_score + 18.0
            {
                return Some(cur.to_string());
            }
        }
        Some(best_name)
    }
}

#[cfg(test)]
mod tests;
