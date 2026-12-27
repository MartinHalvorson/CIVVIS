//! `strategic-resource-cards-fuel-the-empire`:
//!
//! Gathering Storm's Military policy deck includes four dedicated strategic
//! resource cards that are completely absent from `policies/deck.rs` (and
//! invisible to `measured_worth`, which measures only city yields):
//!
//! 1. **`resource_management`** (`modern_strategic_resource_rate: +1` Oil and
//!    `+1` Aluminum per improved source per turn): fuels late-game Artillery,
//!    Tanks, Bombers, Oil Power Plants, and Science-Victory Lagrange Laser
//!    Stations (`30` Aluminum each).
//! 2. **`drill_manuals`** (`industrial_strategic_resource_rate: +1` Niter and
//!    `+1` Coal per improved source per turn): fuels Coal Power Plants,
//!    Ironclads/Battleships, Bombard/Musketman armies, and Railroads.
//! 3. **`equestrian_orders`** (`early_strategic_resource_rate: +1` Horses and
//!    `+1` Iron per improved source per turn): fuels early Swordsman, Knight,
//!    and Courser timings before Industrialization.
//! 4. **`retinues`** (`upgrade_resource_discount_pct: 50`): halves Iron,
//!    Horses, Niter, Coal, Oil, and Aluminum unit-upgrade costs before
//!    `force_modernization` replaces it at Urbanization.
//!
//! Because all four occupy Military slots, slotting the highest-need
//! extraction card (plus `retinues` while strategic-starved upgrades wait)
//! removes strategic bottlenecks without displacing Economic, Science, or
//! Culture multiplier cards.
//!
//! Opt-in; off by default.

use super::*;

/// Do not slot an extraction card for a resource already above this fraction
/// of the player's stockpile capacity (unless net per-turn income is non-positive).
const STOCKPILE_COMFORT_FRACTION: f64 = 0.80;

impl AdvancedAi {
    /// Count owned, unpillaged improved sources of `resource` across `pid`'s
    /// empire (the exact tiles boosted by `equestrian_orders`, `drill_manuals`,
    /// and `resource_management`).
    fn improved_strategic_sources(g: &Game, pid: usize, resource: Name) -> usize {
        let mut count = 0usize;
        for city in g.cities.values().filter(|c| c.owner == pid) {
            for &pos in &city.owned_tiles {
                let Some(tile) = g.map.tiles.get(&pos) else {
                    continue;
                };
                if tile.pillaged || tile.resource != Some(resource) {
                    continue;
                }
                let Some(imp) = tile.improvement else {
                    continue;
                };
                let Some(spec) = g.rules.improvements.get(imp.as_str()) else {
                    continue;
                };
                if spec.resources.iter().any(|r| *r == resource) {
                    count += 1;
                }
            }
        }
        count
    }

    /// True if `pid` currently wants more per-turn income of `resource`:
    /// owns at least one improved deposit AND either net income is tight
    /// (`<= 2.0/turn`) or stockpile is below `STOCKPILE_COMFORT_FRACTION` of
    /// capacity while demand is active.
    fn strategic_extraction_urgency(
        g: &Game,
        pid: usize,
        resource: &str,
        active_demand: bool,
    ) -> f64 {
        let res_name = Name::new(resource);
        let sources = Self::improved_strategic_sources(g, pid, res_name);
        if sources == 0 {
            return 0.0;
        }
        let cap = g.strategic_stockpile_capacity(pid).max(1.0);
        let stock = g.strategic_stockpile(pid, res_name);
        let rate = g.strategic_resource_rate(pid, resource);
        if stock >= cap * STOCKPILE_COMFORT_FRACTION && rate > 1.0 {
            return 0.0;
        }
        if !active_demand && stock >= cap * 0.50 && rate > 0.0 {
            return 0.0;
        }
        let deficit_weight = if rate <= 0.0 {
            3.0
        } else if stock < cap * 0.40 {
            2.0
        } else {
            1.2
        };
        sources as f64 * deficit_weight * if active_demand { 1.5 } else { 1.0 }
    }

    /// Count living military units belonging to `pid` that have a tech-unlocked
    /// upgrade costing a strategic resource whose current stockpile is tight.
    fn strategic_constrained_upgrades(g: &Game, pid: usize) -> usize {
        let mut demand_by_res: BTreeMap<Name, (usize, f64)> = BTreeMap::new();
        for unit in g.units.values().filter(|u| u.owner == pid) {
            let Some((target, _gold, res_cost)) = g.unit_upgrade_price(pid, unit.kind.as_str())
            else {
                continue;
            };
            if res_cost <= 0.0 {
                continue;
            }
            let Some(tspec) = g.rules.units.get(target.as_str()) else {
                continue;
            };
            let Some(res) = tspec.requires_resource else {
                continue;
            };
            let entry = demand_by_res.entry(res).or_insert((0, 0.0));
            entry.0 += 1;
            entry.1 += res_cost;
        }
        let mut constrained = 0usize;
        for (res, (units, total_cost)) in demand_by_res {
            let stock = g.strategic_stockpile(pid, res);
            if stock < total_cost {
                constrained += units;
            }
        }
        constrained
    }

    /// Hook in `src/ai/advanced/policies/deck.rs`: append the highest-need
    /// strategic extraction card (`resource_management`, `drill_manuals`, or
    /// `equestrian_orders`) and, when strategic-starved upgrades wait before
    /// `force_modernization`, `retinues`.
    pub(super) fn apply_strategic_resource_cards(
        &self,
        g: &Game,
        pid: usize,
        objective: GrandStrategy,
        at_major_war: bool,
        for_domination: bool,
        timely: &mut Vec<&'static str>,
    ) {
        if !self.strategic_resource_cards_fuel_the_empire || !self.plays_planning_rules() {
            return;
        }
        let available = g.available_policies(pid);
        let offered = |card: &str| available.contains(&Name::new(card));
        let martial = at_major_war || for_domination || objective == GrandStrategy::Conquest;

        let has_spaceport = g.cities.values().any(|c| {
            c.owner == pid
                && c.districts
                    .keys()
                    .any(|d| g.district_family(*d) == crate::name!("spaceport"))
        });
        let has_rocketry = g.players[pid].techs.contains(&crate::name!("rocketry"));
        let has_coal_plant = g
            .cities
            .values()
            .any(|c| c.owner == pid && c.buildings.contains(&crate::name!("coal_power_plant")));
        let has_oil_plant = g
            .cities
            .values()
            .any(|c| c.owner == pid && c.buildings.contains(&crate::name!("oil_power_plant")));

        let modern_demand_oil = martial || has_oil_plant;
        let modern_demand_aluminum =
            martial || has_spaceport || has_rocketry || objective == GrandStrategy::Science;
        let industrial_demand_coal = martial || has_coal_plant || g.turn >= 110;
        let industrial_demand_niter = martial || g.turn <= 185;
        let early_demand =
            (martial || g.turn <= 125) && !g.players[pid].techs.contains(&crate::name!("rifling"));

        let mut best_extraction: Option<(&'static str, f64)> = None;
        let mut consider = |card: &'static str, score: f64| {
            if score > 0.0 && offered(card) && best_extraction.is_none_or(|(_, best)| score > best)
            {
                best_extraction = Some((card, score));
            }
        };

        // Tier 1 (Modern): Oil & Aluminum (+1 each per improved source).
        let modern_score = Self::strategic_extraction_urgency(g, pid, "oil", modern_demand_oil)
            + Self::strategic_extraction_urgency(g, pid, "aluminum", modern_demand_aluminum);
        consider("resource_management", modern_score * 1.35);

        // Tier 2 (Industrial): Coal & Niter (+1 each per improved source).
        let industrial_score =
            Self::strategic_extraction_urgency(g, pid, "coal", industrial_demand_coal)
                + Self::strategic_extraction_urgency(g, pid, "niter", industrial_demand_niter);
        consider("drill_manuals", industrial_score * 1.10);

        // Tier 3 (Early): Iron & Horses (+1 each per improved source).
        let early_score = Self::strategic_extraction_urgency(g, pid, "iron", early_demand)
            + Self::strategic_extraction_urgency(g, pid, "horses", early_demand);
        consider("equestrian_orders", early_score);

        if let Some((card, _)) = best_extraction {
            if !timely.contains(&card) {
                timely.push(card);
            }
        }

        // Halve strategic upgrade cost when >= 2 units are waiting on tight
        // strategics and `force_modernization` has not replaced `retinues`.
        if offered("retinues")
            && !offered("force_modernization")
            && Self::strategic_constrained_upgrades(g, pid) >= 2
            && !timely.contains(&"retinues")
        {
            timely.push("retinues");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strategic_fixture() -> (Game, u32, Pos) {
        let mut g = Game::new_full(2, 24, 16, 42_988, 240, 0, false);
        for id in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(id);
        }
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("plains");
            tile.hills = false;
            tile.feature = None;
            tile.resource = None;
            tile.improvement = None;
            tile.district = None;
            tile.pillaged = false;
        }
        let cap_pos = crate::hex::offset_to_axial(8, 8);
        let cap = g.found_city_for(0, cap_pos, None);
        g.found_city_for(1, crate::hex::offset_to_axial(20, 8), None);
        let ring: Vec<Pos> = g.nbrs(cap_pos).into_iter().collect();
        let res_pos = ring[0];
        if let Some(tile) = g.map.tiles.get_mut(&res_pos) {
            tile.owner_city = Some(cap);
        }
        if !g.cities[&cap].owned_tiles.contains(&res_pos) {
            g.cities.get_mut(&cap).unwrap().owned_tiles.push(res_pos);
        }
        g.board_written();
        (g, cap, res_pos)
    }

    #[test]
    fn off_is_silent() {
        let (mut g, _cap, res_pos) = strategic_fixture();
        g.players[0].civics.insert(crate::name!("conservation"));
        g.players[0].techs.insert(crate::name!("radio"));
        if let Some(t) = g.map.tiles.get_mut(&res_pos) {
            t.resource = Some(crate::name!("aluminum"));
            t.improvement = Some(crate::name!("mine"));
        }
        g.board_written();
        let ai = AdvancedAi::new();
        assert!(!ai.strategic_resource_cards_fuel_the_empire);
        assert!(!AdvancedAi::legacy().strategic_resource_cards_fuel_the_empire);
        let mut timely = Vec::new();
        ai.apply_strategic_resource_cards(&g, 0, GrandStrategy::Science, false, false, &mut timely);
        assert!(timely.is_empty());
    }

    #[test]
    fn science_empire_with_aluminum_mine_slots_resource_management() {
        let (mut g, _cap, res_pos) = strategic_fixture();
        g.turn = 175;
        g.players[0].civics.insert(crate::name!("conservation"));
        g.players[0].techs.insert(crate::name!("radio"));
        g.players[0].techs.insert(crate::name!("rocketry"));
        if let Some(t) = g.map.tiles.get_mut(&res_pos) {
            t.resource = Some(crate::name!("aluminum"));
            t.improvement = Some(crate::name!("mine"));
        }
        g.players[0]
            .strategic_resources
            .insert(crate::name!("aluminum"), 5.0);
        g.board_written();

        let mut ai = AdvancedAi::new();
        ai.enable_strategic_resource_cards_fuel_the_empire();
        let mut timely = Vec::new();
        ai.apply_strategic_resource_cards(&g, 0, GrandStrategy::Science, false, false, &mut timely);
        assert!(
            timely.contains(&"resource_management"),
            "Science empire short on Aluminum with an improved mine should slot resource_management, got {timely:?}"
        );
    }

    #[test]
    fn skips_extraction_card_when_stockpile_is_already_near_cap() {
        let (mut g, _cap, res_pos) = strategic_fixture();
        g.turn = 175;
        g.players[0].civics.insert(crate::name!("conservation"));
        g.players[0].techs.insert(crate::name!("radio"));
        g.players[0].techs.insert(crate::name!("rocketry"));
        if let Some(t) = g.map.tiles.get_mut(&res_pos) {
            t.resource = Some(crate::name!("aluminum"));
            t.improvement = Some(crate::name!("mine"));
        }
        let cap = g.strategic_stockpile_capacity(0);
        g.players[0]
            .strategic_resources
            .insert(crate::name!("aluminum"), cap);
        g.board_written();

        let mut ai = AdvancedAi::new();
        ai.enable_strategic_resource_cards_fuel_the_empire();
        let mut timely = Vec::new();
        ai.apply_strategic_resource_cards(&g, 0, GrandStrategy::Science, false, false, &mut timely);
        assert!(
            !timely.contains(&"resource_management"),
            "Full Aluminum stockpile with positive income must not waste a slot on resource_management, got {timely:?}"
        );
    }

    #[test]
    fn retinues_slots_when_multiple_units_wait_on_scarce_strategics() {
        let (mut g, _cap, res_pos) = strategic_fixture();
        g.turn = 140;
        g.players[0].civics.insert(crate::name!("mercenaries"));
        g.players[0].techs.insert(crate::name!("gunpowder"));
        g.players[0]
            .strategic_resources
            .insert(crate::name!("niter"), 5.0);
        let cap_pos = g.cities[&g.player_city_ids(0)[0]].pos;
        g.spawn_test_unit("man_at_arms", 0, cap_pos);
        g.spawn_test_unit("man_at_arms", 0, res_pos);
        g.board_written();

        let mut ai = AdvancedAi::new();
        ai.enable_strategic_resource_cards_fuel_the_empire();
        let mut timely = Vec::new();
        ai.apply_strategic_resource_cards(&g, 0, GrandStrategy::Conquest, true, true, &mut timely);
        assert!(
            timely.contains(&"retinues"),
            "Two Man-at-Arms short on Niter for Musketman upgrade should slot retinues, got {timely:?}"
        );
    }
}
