//! `settlers-price-new-luxuries-and-plains-hills`: credit settlement sites for
//! ruleset-exact high-yield City Center floors (Plains Hill `2F/2P`, Sugar/Rice
//! `3F/1P`, instant-connect Luxury center), distinct unowned first-copy Luxury
//! Resources (`+4` Empire Amenities = `+10%` non-food yields across 4 cities),
//! and missing era-relevant Strategic Resources in rings 0–2.
//!
//! **Why (general Civ VI tournament mastery + `settlement_value.rs:118-119` audit).**
//! - `SettlementRulesTable` (`src/ai/advanced/settlement_value.rs:118-119`)
//!   assigns a flat `5.0` to every Luxury Resource regardless of whether it is
//!   the empire's **first copy** (`+4` Empire Amenities) or a 5th duplicate
//!   (worth 0 extra Amenities), and a flat `4.0` to every Strategic Resource
//!   regardless of whether the empire has zero Coal/Oil/Aluminum/Iron/Horses
//!   or already has plenty.
//! - Likewise, in Civilization VI, settling on a tile whose cleared base yield
//!   reaches `>= 2` Production (e.g. Plains Hills -> permanent `2F/2P` City
//!   Center from Turn 1!) or `>= 3` Food (e.g. Floodplains/Grassland Sugar or
//!   Rice -> `3F/1P` City Center!) or directly on a first-copy Luxury (instant
//!   `+4` Amenities on Turn 1 without a Builder or tech!) provides massive
//!   compounding tempo across the entire game.
//!
//! **The rule (100% Civ VI tournament-legal, zero-alloc hot path, all lanes).**
//! - Hooks via a zero-deletion additive credit inside
//!   `settle_value_with_safety_and_scan` (never touches `SettlementAtlas` cache
//!   entries, inert when off).
//! - Evaluates:
//!   1. Cleared City Center base yield floor (`>= 2.0` Production -> `+10.0`,
//!      `>= 3.0` Food -> `+6.0`, instant-connect first-copy Luxury on center
//!      hex -> `+10.0`).
//!   2. Distinct unowned, visible first-copy Luxury Resources in rings 0–2
//!      (`+20.0` ring 0–1, `+13.0` ring 2; `1.35x` when the empire has an
//!      Amenity deficit; capped at `+42.0`).
//!   3. Distinct unowned, visible, era-relevant missing Strategic Resources in
//!      rings 0–2 (`+15.0` ring 0–1, `+9.0` ring 2; capped at `+30.0`).
//!
//! Opt-in (`Kind::OptIn`, off by default in both `AdvancedAi::new()` and
//! `AdvancedAi::legacy()`).

use super::*;

/// Bonus for settling on a tile whose cleared base yield gives a permanent
/// `2+` Production City Center (e.g. Plains Hills `2F/2P`).
const CENTER_HIGH_PRODUCTION_BONUS: f64 = 10.0;

/// Bonus for settling on a tile whose cleared base yield gives a permanent
/// `3+` Food City Center (e.g. Sugar/Rice/Bananas).
const CENTER_HIGH_FOOD_BONUS: f64 = 6.0;

/// Extra bonus for founding directly on an unowned first-copy Luxury (instant
/// `+4` Amenities on Turn 1 with zero Builder charges or tech wait).
const CENTER_INSTANT_LUXURY_BONUS: f64 = 10.0;

/// Maximum total credit from distinct first-copy Luxuries around one site.
const MAX_NEW_LUXURY_CREDIT: f64 = 42.0;

/// Maximum total credit from distinct missing Strategic deposits around one site.
const MAX_MISSING_STRATEGIC_CREDIT: f64 = 30.0;

impl AdvancedAi {
    /// Whether `resource` is an era-relevant strategic deposit the empire
    /// currently lacks (`strategic_resource_rate <= 0.0`).
    fn settler_needs_strategic(g: &Game, pid: usize, resource: &str) -> bool {
        if g.strategic_resource_rate(pid, resource) > 0.0 {
            return false;
        }
        let modern_or_later = g.players[pid]
            .techs
            .iter()
            .filter_map(|t| g.rules.techs.get(*t))
            .map(|spec| spec.era)
            .max()
            .unwrap_or(0)
            >= 5;
        match resource {
            "horses" | "iron" => !modern_or_later,
            "niter" | "coal" | "oil" | "aluminum" | "uranium" => true,
            _ => true,
        }
    }

    /// Additive settlement-site credit for City Center yield floors, distinct
    /// unowned first-copy Luxuries, and missing era-relevant Strategic
    /// deposits. Zero when the gene is off.
    pub(super) fn settler_new_resource_and_center_credit(
        &self,
        g: &Game,
        pid: usize,
        pos: Pos,
    ) -> f64 {
        if !self.settlers_price_new_luxuries_and_plains_hills
            || !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
        {
            return 0.0;
        }
        let Some(center_tile) = g.map.get(pos) else {
            return 0.0;
        };

        let mut credit = 0.0;

        // 1. Ruleset-exact cleared City Center yield floor (founding clears
        //    removable features like Woods/Rainforest/Marsh, keeps Hills and
        //    visible Resources).
        let mut cleared_center = *center_tile;
        if let Some(feat) = cleared_center.feature {
            if g.rules
                .features
                .get(feat)
                .is_some_and(|f| !f.natural_wonder && !f.impassable)
            {
                cleared_center.feature = None;
            }
        }
        if let Some(res) = cleared_center.resource {
            let visible = g.rules.resources.get(res).is_some_and(|spec| {
                spec.tech
                    .as_ref()
                    .is_none_or(|t| g.players[pid].techs.contains(t))
                    && spec
                        .civic
                        .as_ref()
                        .is_none_or(|c| g.players[pid].civics.contains(c))
            });
            if !visible {
                cleared_center.resource = None;
            }
        }
        let center_yields = g.rules.tile_yields(&cleared_center);
        if center_yields.production >= 2.0 {
            credit += CENTER_HIGH_PRODUCTION_BONUS;
        }
        if center_yields.food >= 3.0 {
            credit += CENTER_HIGH_FOOD_BONUS;
        }
        if let Some(res) = cleared_center.resource {
            if g.rules
                .resources
                .get(res)
                .is_some_and(|spec| spec.class == "luxury")
                && g.resource_access_count(pid, res.as_str()) == 0
            {
                credit += CENTER_INSTANT_LUXURY_BONUS;
            }
        }

        // 2. Scan rings 0..=2 with zero heap allocations for distinct unowned
        //    first-copy Luxuries and missing era-relevant Strategic deposits.
        let mut seen_lux: [Option<(Name, f64)>; 4] = [None; 4];
        let mut seen_lux_len = 0usize;
        let mut seen_strat: [Option<(Name, f64)>; 4] = [None; 4];
        let mut seen_strat_len = 0usize;

        for tile_pos in g.wdisk(pos, 2) {
            let Some(tile) = g.map.get(tile_pos) else {
                continue;
            };
            if tile.owner_city.is_some() {
                continue;
            }
            let Some(res) = tile.resource else {
                continue;
            };
            let Some(spec) = g.rules.resources.get(res) else {
                continue;
            };
            let visible = spec
                .tech
                .as_ref()
                .is_none_or(|t| g.players[pid].techs.contains(t))
                && spec
                    .civic
                    .as_ref()
                    .is_none_or(|c| g.players[pid].civics.contains(c));
            if !visible {
                continue;
            }
            let dist = g.wdist(pos, tile_pos);
            if spec.class == "luxury" && g.resource_access_count(pid, res.as_str()) == 0 {
                let val = if dist <= 1 { 20.0 } else { 13.0 };
                if let Some(Some((_, existing_val))) = seen_lux[..seen_lux_len]
                    .iter_mut()
                    .find(|entry| entry.is_some_and(|(existing, _)| existing == res))
                {
                    *existing_val = existing_val.max(val);
                } else if seen_lux_len < seen_lux.len() {
                    seen_lux[seen_lux_len] = Some((res, val));
                    seen_lux_len += 1;
                }
            } else if spec.class == "strategic"
                && Self::settler_needs_strategic(g, pid, res.as_str())
            {
                let val = if dist <= 1 { 15.0 } else { 9.0 };
                if let Some(Some((_, existing_val))) = seen_strat[..seen_strat_len]
                    .iter_mut()
                    .find(|entry| entry.is_some_and(|(existing, _)| existing == res))
                {
                    *existing_val = existing_val.max(val);
                } else if seen_strat_len < seen_strat.len() {
                    seen_strat[seen_strat_len] = Some((res, val));
                    seen_strat_len += 1;
                }
            }
        }

        let mut lux_total: f64 = seen_lux[..seen_lux_len]
            .iter()
            .flatten()
            .map(|(_, v)| *v)
            .sum();
        if lux_total > 0.0 && self.empire_amenity_deficit(g, pid) > 0.0 {
            lux_total *= 1.35;
        }
        credit += lux_total.min(MAX_NEW_LUXURY_CREDIT);

        let strat_total: f64 = seen_strat[..seen_strat_len]
            .iter()
            .flatten()
            .map(|(_, v)| *v)
            .sum();
        credit += strat_total.min(MAX_MISSING_STRATEGIC_CREDIT);

        credit
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn two_sites_fixture() -> (Game, Pos, Pos) {
        let mut g = Game::new_full(2, 36, 24, 96_501, 250, 0, false);
        g.units.clear();
        g.turn = 35;
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.hills = false;
            tile.resource = None;
            tile.improvement = None;
        }
        // Found a capital with an already-improved Silk on ring 1 so Silk is a
        // duplicate Luxury while Spices is an unowned first-copy Luxury.
        let cap_pos = crate::hex::offset_to_axial(6, 10);
        let cap = g.found_city_for(0, cap_pos, None);
        let cap_nbr = g
            .nbrs(cap_pos)
            .into_iter()
            .find(|&p| g.cities[&cap].owned_tiles.contains(&p))
            .unwrap();
        {
            let t = g.map.tiles.get_mut(&cap_nbr).unwrap();
            t.resource = Some(crate::name!("silk"));
            t.improvement = Some(crate::name!("plantation"));
        }
        g.players[0].techs.insert(crate::name!("irrigation"));
        g.found_city_for(1, crate::hex::offset_to_axial(30, 10), None);

        // Site A: flat Grassland beside duplicate Silk.
        let dup_site = crate::hex::offset_to_axial(16, 10);
        let dup_nbr = g.nbrs(dup_site).into_iter().next().unwrap();
        g.map.tiles.get_mut(&dup_nbr).unwrap().resource = Some(crate::name!("silk"));

        // Site B: Plains Hill (2F/2P City Center) beside unowned first-copy Spices.
        let premium_site = crate::hex::offset_to_axial(16, 18);
        {
            let t = g.map.tiles.get_mut(&premium_site).unwrap();
            t.terrain = crate::name!("plains");
            t.hills = true;
        }
        let prem_nbr = g.nbrs(premium_site).into_iter().next().unwrap();
        g.map.tiles.get_mut(&prem_nbr).unwrap().resource = Some(crate::name!("spices"));

        g.board_written();
        (g, dup_site, premium_site)
    }

    #[test]
    fn opt_in_off_by_default_in_new_and_legacy() {
        assert!(!AdvancedAi::new().settlers_price_new_luxuries_and_plains_hills);
        assert!(!AdvancedAi::legacy().settlers_price_new_luxuries_and_plains_hills);
        let mut ai = AdvancedAi::new();
        ai.enable_settlers_price_new_luxuries_and_plains_hills();
        assert!(ai.settlers_price_new_luxuries_and_plains_hills);
        ai.disable_settlers_price_new_luxuries_and_plains_hills();
        assert!(!ai.settlers_price_new_luxuries_and_plains_hills);
    }

    #[test]
    fn on_strongly_prefers_plains_hill_and_first_copy_luxury_over_duplicate_site() {
        let (g, dup_site, premium_site) = two_sites_fixture();
        let off = AdvancedAi::new();
        assert_eq!(
            off.settler_new_resource_and_center_credit(&g, 0, dup_site),
            0.0
        );
        assert_eq!(
            off.settler_new_resource_and_center_credit(&g, 0, premium_site),
            0.0
        );
        let off_diff = off.settle_value_unthreatened(&g, 0, premium_site)
            - off.settle_value_unthreatened(&g, 0, dup_site);

        let mut on = AdvancedAi::new();
        on.enable_settlers_price_new_luxuries_and_plains_hills();
        let dup_credit = on.settler_new_resource_and_center_credit(&g, 0, dup_site);
        let prem_credit = on.settler_new_resource_and_center_credit(&g, 0, premium_site);
        assert_eq!(
            dup_credit, 0.0,
            "duplicate luxury flat grassland gets 0 credit"
        );
        assert!(
            prem_credit >= 29.0,
            "Plains Hill (+10) + first-copy ring-1 Luxury (+20) should score >= 29, got {prem_credit:.1}"
        );
        let on_diff = on.settle_value_unthreatened(&g, 0, premium_site)
            - on.settle_value_unthreatened(&g, 0, dup_site);
        assert!(
            on_diff >= off_diff + 25.0,
            "on lifts premium site over duplicate site by >= 25 (off diff {off_diff:.1}, on diff {on_diff:.1})"
        );
    }
}
