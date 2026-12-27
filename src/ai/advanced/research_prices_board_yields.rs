//! `research-prices-board-yields`: ruleset-driven pricing of empire-wide
//! worked-improvement yield spikes, Governor Titles, Urban Defenses,
//! Diplomatic Visibility (+3 CS), Corps/Armies, and Trade Route capacity
//! unlocked by Technologies and Civics.
//!
//! **Why (`src/ai/advanced/research.rs:tech_value` & `civic_value`).**
//! - In Civilization VI, several of the highest-ROI Technologies and Civics in
//!   the game deliver immediate, empire-wide yield explosions via `spec.effects`
//!   (`data/tree_effects.json`) and `spec.governor_title`, NOT via new building
//!   or unit unlocks:
//!   - **Apprenticeship** (`mine_production: +1`) and **Industrialization**
//!     (`mine_production: +1`) each instantly add `+1 Production/turn` to EVERY
//!     Mine in the empire (easily `+8..+18 Production/turn` on hilly boards).
//!   - **Steel** (`lumber_mill_production: +1`, `urban_defenses: 1`) instantly
//!     lifts every Lumber Mill AND places free 400-strength Urban Defenses on
//!     every city.
//!   - **Feudalism** (`farm_pair_adjacency_food: +1`, `plantation_food: +1`,
//!     `governor_title: 1`) and **Replaceable Parts** (`farm_adjacency_food: +1`,
//!     `pasture_production: +1`) unlock Farm triangle growth explosions.
//!   - **Mercantilism** (`camp_food/production: +1`), **Colonialism**
//!     (`fishing_boats_production: +1`), **Cartography** (`fishing_boats_gold: +2`),
//!     **Gunpowder / Rocketry** (`quarry_production: +1`), **Stirrups / Robotics**
//!     (`pasture_food: +1`), **Printing** (`diplomatic_visibility: +1` = `+3 CS`
//!     globally + `+100%` Writing Tourism), **Flight** (`improvement_culture_tourism`),
//!     **Nationalism / Mobilization** (`corps_fleets` / `armies_armadas`), and
//!     the **14 Governor-title Civics** (`spec.governor_title > 0`).
//! - Stock `tech_value` and `civic_value` inspect ONLY new units, buildings,
//!   districts, projects, improvements, governments, and flat policy counts —
//!   scoring **`0.0`** for every single `spec.effects` row and every
//!   `spec.governor_title`!
//!
//! **What the gene does (100% Civ VI ruleset-legal, zero hardcoded bias).**
//! - Hooks via one additive line inside `boost_research_value` (which runs at
//!   the start of both `tech_value` and `civic_value`, above the `sqrt(cost)`
//!   divisor).
//! - Reads `spec.effects` and `spec.governor_title` directly from `g.rules`
//!   and counts our own unpillaged improvements across our cities (public own
//!   board state only) to price:
//!   1. The exact immediate empire-wide per-turn yield spike (`yield_value * 6.5`,
//!      capped at `200.0`).
//!   2. Structural `spec.effects` & `spec.governor_title` unlocks (Governor
//!      titles, Urban Defenses scaled by city count, Trade Route capacity,
//!      Printing +3 CS / Writing Tourism, Corps/Armies when fielding an army,
//!      Flight / Conservation Tourism under Culture) capped cleanly at `260.0`
//!      total so it elevates transformative empire breakthroughs without
//!      overturning emergency defense or victory beelines.
//!
//! Opt-in (`Kind::OptIn`, off by default in both `AdvancedAi::new()` and
//! `AdvancedAi::legacy()`).

use super::*;
use crate::rules::Yields;

/// Scale converting immediate empire-wide per-turn yield lift into the
/// pre-`sqrt(cost)` `tech_value` / `civic_value` currency.
const BOARD_YIELD_SPIKE_SCALE: f64 = 6.5;

/// Cap on the tile-improvement yield portion alone.
const BOARD_YIELD_SPIKE_CAP: f64 = 200.0;

/// Total cap on this gene's additive term above `sqrt(cost)`.
const TOTAL_BOARD_RESEARCH_CAP: f64 = 260.0;

#[derive(Default)]
struct EmpireImprovementCounts {
    mines: usize,
    pastures: usize,
    quarries: usize,
    plantations: usize,
    camps: usize,
    fishing_boats: usize,
    lumber_mills: usize,
    oil_improvements: usize,
    /// Sum of `adj_farms / 2` across all owned unpillaged Farms (Feudalism lift).
    farm_pair_adj: usize,
    /// Sum of `adj_farms` across all owned unpillaged Farms (Replaceable Parts).
    farm_full_adj: usize,
}

impl AdvancedAi {
    fn research_pricing_strategy(&self) -> GrandStrategy {
        if let Some(plan) = self.plan.as_ref() {
            return plan.strategy;
        }
        match self.victory_target {
            Some(VictoryTarget::Science) => GrandStrategy::Science,
            Some(VictoryTarget::Culture) => GrandStrategy::Culture,
            Some(VictoryTarget::Domination) => GrandStrategy::Conquest,
            Some(VictoryTarget::Religion) => GrandStrategy::Religion,
            Some(VictoryTarget::Diplomacy) => GrandStrategy::Diplomacy,
            _ => GrandStrategy::Expansion,
        }
    }

    fn count_empire_improvements(g: &Game, pid: usize) -> EmpireImprovementCounts {
        let mut counts = EmpireImprovementCounts::default();
        let farm_name = crate::name!("farm");
        for city in g.cities.values().filter(|c| c.owner == pid) {
            for &pos in &city.owned_tiles {
                let Some(tile) = g.map.get(pos) else {
                    continue;
                };
                if tile.pillaged {
                    continue;
                }
                let Some(imp) = tile.improvement else {
                    continue;
                };
                match imp.as_str() {
                    "mine" => counts.mines += 1,
                    "pasture" => counts.pastures += 1,
                    "quarry" => counts.quarries += 1,
                    "plantation" => counts.plantations += 1,
                    "camp" => counts.camps += 1,
                    "fishing_boats" => counts.fishing_boats += 1,
                    "lumber_mill" => counts.lumber_mills += 1,
                    "oil_well" | "offshore_oil_rig" => counts.oil_improvements += 1,
                    "farm" => {
                        let adj_farms = g
                            .nbrs(pos)
                            .into_iter()
                            .filter(|&nbr| {
                                g.map.get(nbr).is_some_and(|t| {
                                    !t.pillaged && t.improvement == Some(farm_name)
                                })
                            })
                            .count();
                        counts.farm_pair_adj += adj_farms / 2;
                        counts.farm_full_adj += adj_farms;
                    }
                    _ => {}
                }
            }
        }
        counts
    }

    /// Ruleset-driven board-yield & structural unlock value for `node`
    /// (`techs = true` for `tech_value`, `false` for `civic_value`).
    /// Returns exact `0.0` when the gene is off.
    pub(super) fn research_board_yields_bonus(
        &self,
        g: &Game,
        pid: usize,
        node: &str,
        techs: bool,
    ) -> f64 {
        if !self.research_prices_board_yields
            || !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
        {
            return 0.0;
        }
        let spec = if techs {
            g.rules.techs.get(node)
        } else {
            g.rules.civics.get(node)
        };
        let Some(spec) = spec else {
            return 0.0;
        };
        if spec.effects.is_empty() && spec.governor_title == 0 {
            return 0.0;
        }

        let strategy = self.research_pricing_strategy();
        let culture_focused = strategy == GrandStrategy::Culture
            || self.victory_target == Some(VictoryTarget::Culture);
        let eff = |key: &str| spec.effects.get(key).copied().unwrap_or(0.0);

        // 1. Immediate empire-wide tile-improvement yield lift from `spec.effects`.
        let has_imp_effect = [
            "mine_production",
            "pasture_food",
            "pasture_production",
            "quarry_production",
            "plantation_food",
            "plantation_gold",
            "camp_food",
            "camp_production",
            "camp_gold",
            "fishing_boats_food",
            "fishing_boats_production",
            "fishing_boats_gold",
            "lumber_mill_production",
            "oil_improvement_production",
            "farm_pair_adjacency_food",
            "farm_adjacency_food",
        ]
        .iter()
        .any(|k| eff(k) > 0.0);

        let mut yield_bonus = 0.0;
        if has_imp_effect {
            let imp = Self::count_empire_improvements(g, pid);
            let mut delta = Yields::default();
            delta.production += eff("mine_production") * imp.mines as f64;
            delta.food += eff("pasture_food") * imp.pastures as f64;
            delta.production += eff("pasture_production") * imp.pastures as f64;
            delta.production += eff("quarry_production") * imp.quarries as f64;
            delta.food += eff("plantation_food") * imp.plantations as f64;
            delta.gold += eff("plantation_gold") * imp.plantations as f64;
            delta.food += eff("camp_food") * imp.camps as f64;
            delta.production += eff("camp_production") * imp.camps as f64;
            delta.gold += eff("camp_gold") * imp.camps as f64;
            delta.food += eff("fishing_boats_food") * imp.fishing_boats as f64;
            delta.production += eff("fishing_boats_production") * imp.fishing_boats as f64;
            delta.gold += eff("fishing_boats_gold") * imp.fishing_boats as f64;
            delta.production += eff("lumber_mill_production") * imp.lumber_mills as f64;
            delta.production += eff("oil_improvement_production") * imp.oil_improvements as f64;

            let feudalism_known = g.players[pid].civics.contains(&crate::name!("feudalism"));
            if eff("farm_pair_adjacency_food") > 0.0 && !feudalism_known {
                delta.food += eff("farm_pair_adjacency_food") * imp.farm_pair_adj as f64;
            }
            if eff("farm_adjacency_food") > 0.0 {
                // Replaceable Parts upgrades Feudalism's 1-per-2-adjacent Farms
                // into 1-per-1-adjacent Farm (marginal gain is full - pair).
                let net_adj = if feudalism_known {
                    imp.farm_full_adj.saturating_sub(imp.farm_pair_adj)
                } else {
                    imp.farm_full_adj
                };
                delta.food += eff("farm_adjacency_food") * net_adj as f64;
            }
            yield_bonus = (self.yield_value(delta, strategy) * BOARD_YIELD_SPIKE_SCALE)
                .min(BOARD_YIELD_SPIKE_CAP);
        }

        // 2. Structural empire-wide unlocks carried on `spec.governor_title`
        //    and `spec.effects` that stock `tech_value`/`civic_value` ignore.
        let mut structural = 0.0;
        if spec.governor_title > 0 {
            structural += (spec.governor_title as f64 * 48.0).min(96.0);
        }
        let trade_cap = eff("trade_route_capacity");
        if trade_cap > 0.0 {
            structural += (trade_cap * 42.0).min(84.0);
        }
        if eff("urban_defenses") > 0.0 {
            let n_cities = g.player_city_ids(pid).len() as f64;
            structural += (n_cities * 16.0).min(110.0);
        }
        if eff("diplomatic_visibility") > 0.0 {
            // +1 Diplomatic Visibility grants +3 Combat Strength globally.
            structural += 45.0;
        }
        let war_or_conquest = strategy == GrandStrategy::Conquest
            || self.victory_target == Some(VictoryTarget::Domination)
            || g.players.iter().any(|other| {
                other.id != pid && other.alive && other.is_major() && g.is_at_war(pid, other.id)
            });
        if eff("corps_fleets") > 0.0 || eff("armies_armadas") > 0.0 {
            let military_units = g
                .units
                .values()
                .filter(|u| u.owner == pid && g.rules.units[u.kind].class == "military")
                .count();
            if military_units >= 3 {
                let mult = if eff("armies_armadas") > 0.0 {
                    1.15
                } else {
                    1.0
                };
                structural += if war_or_conquest { 58.0 } else { 36.0 } * mult;
            }
        }
        if culture_focused {
            if eff("improvement_culture_tourism") > 0.0 {
                structural += 65.0;
            }
            if eff("writing_tourism_pct") > 0.0 {
                structural += 35.0;
            }
            if eff("national_parks") > 0.0 {
                structural += 40.0;
            }
        }
        if eff("project_production_pct_per_completion") > 0.0
            && (strategy == GrandStrategy::Science
                || self.victory_target == Some(VictoryTarget::Science))
        {
            structural += 35.0;
        }

        (yield_bonus + structural).min(TOTAL_BOARD_RESEARCH_CAP)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn board_fixture() -> (Game, u32) {
        let mut g = Game::new_full(2, 36, 24, 943_101, 250, 0, false);
        let settler = g
            .player_unit_ids(0)
            .into_iter()
            .find(|uid| g.units[uid].kind == "settler")
            .unwrap();
        g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
        let cap = g.player_city_ids(0)[0];
        g.board_written();
        (g, cap)
    }

    #[test]
    fn off_by_default_adds_zero() {
        let (mut g, cap) = board_fixture();
        let cap_pos = g.cities[&cap].pos;
        for nbr in g.nbrs(cap_pos) {
            if let Some(tile) = g.map.tiles.get_mut(&nbr) {
                tile.owner_city = Some(cap);
                tile.hills = true;
                tile.improvement = Some(crate::name!("mine"));
                if !g.cities[&cap].owned_tiles.contains(&nbr) {
                    g.cities.get_mut(&cap).unwrap().owned_tiles.push(nbr);
                }
            }
        }
        let ai = AdvancedAi::new();
        assert_eq!(
            ai.research_board_yields_bonus(&g, 0, "apprenticeship", true),
            0.0
        );
        assert_eq!(
            ai.research_board_yields_bonus(&g, 0, "feudalism", false),
            0.0
        );
    }

    #[test]
    fn mines_strongly_lift_apprenticeship_and_industrialization() {
        let (mut g, cap) = board_fixture();
        let mut ai = AdvancedAi::new();
        ai.enable_research_prices_board_yields();

        let bare_app = ai.tech_value(&g, 0, "apprenticeship", GrandStrategy::Expansion);
        let bare_ind = ai.tech_value(&g, 0, "industrialization", GrandStrategy::Expansion);

        // Place 6 Mines around the capital.
        let cap_pos = g.cities[&cap].pos;
        for nbr in g.nbrs(cap_pos) {
            if let Some(tile) = g.map.tiles.get_mut(&nbr) {
                tile.owner_city = Some(cap);
                tile.hills = true;
                tile.improvement = Some(crate::name!("mine"));
                if !g.cities[&cap].owned_tiles.contains(&nbr) {
                    g.cities.get_mut(&cap).unwrap().owned_tiles.push(nbr);
                }
            }
        }
        let mine_app = ai.tech_value(&g, 0, "apprenticeship", GrandStrategy::Expansion);
        let mine_ind = ai.tech_value(&g, 0, "industrialization", GrandStrategy::Expansion);

        assert!(
            mine_app > bare_app + 4.0,
            "6 Mines should materially lift Apprenticeship score: bare={bare_app:.2}, mines={mine_app:.2}"
        );
        assert!(
            mine_ind > bare_ind + 2.0,
            "6 Mines should materially lift Industrialization score: bare={bare_ind:.2}, mines={mine_ind:.2}"
        );
    }

    #[test]
    fn farms_and_governor_title_lift_feudalism_and_replaceable_parts() {
        let (mut g, cap) = board_fixture();
        let cap_pos = g.cities[&cap].pos;
        // Build a 6-Farm ring around the capital (every Farm touches 2 others).
        for nbr in g.nbrs(cap_pos) {
            if let Some(tile) = g.map.tiles.get_mut(&nbr) {
                tile.owner_city = Some(cap);
                tile.hills = false;
                tile.terrain = crate::name!("grassland");
                tile.feature = None;
                tile.improvement = Some(crate::name!("farm"));
                if !g.cities[&cap].owned_tiles.contains(&nbr) {
                    g.cities.get_mut(&cap).unwrap().owned_tiles.push(nbr);
                }
            }
        }
        let off = AdvancedAi::new();
        let mut on = AdvancedAi::new();
        on.enable_research_prices_board_yields();

        let off_feud = off.civic_value(&g, 0, "feudalism", GrandStrategy::Expansion);
        let on_feud = on.civic_value(&g, 0, "feudalism", GrandStrategy::Expansion);
        assert!(
            on_feud > off_feud + 4.0,
            "Feudalism (6-Farm triangle + Governor title) should lift sharply: off={off_feud:.2}, on={on_feud:.2}"
        );

        g.players[0].civics.insert(crate::name!("feudalism"));
        let off_rp = off.tech_value(&g, 0, "replaceable_parts", GrandStrategy::Expansion);
        let on_rp = on.tech_value(&g, 0, "replaceable_parts", GrandStrategy::Expansion);
        assert!(
            on_rp > off_rp + 1.5,
            "Replaceable Parts (6-Farm full-adjacency upgrade) should lift cleanly: off={off_rp:.2}, on={on_rp:.2}"
        );
    }

    #[test]
    fn steel_prices_lumber_mills_and_urban_defenses() {
        let (mut g, cap) = board_fixture();
        let cap_pos = g.cities[&cap].pos;
        for nbr in g.nbrs(cap_pos) {
            if let Some(tile) = g.map.tiles.get_mut(&nbr) {
                tile.owner_city = Some(cap);
                tile.feature = Some(crate::name!("woods"));
                tile.improvement = Some(crate::name!("lumber_mill"));
                if !g.cities[&cap].owned_tiles.contains(&nbr) {
                    g.cities.get_mut(&cap).unwrap().owned_tiles.push(nbr);
                }
            }
        }
        let off = AdvancedAi::new();
        let mut on = AdvancedAi::new();
        on.enable_research_prices_board_yields();

        let off_steel = off.tech_value(&g, 0, "steel", GrandStrategy::Expansion);
        let on_steel = on.tech_value(&g, 0, "steel", GrandStrategy::Expansion);
        assert!(
            on_steel > off_steel + 2.5,
            "Steel (6 Lumber Mills + Urban Defenses) should lift cleanly: off={off_steel:.2}, on={on_steel:.2}"
        );
    }
}
