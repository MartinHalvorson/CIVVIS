//! `high-value-plot-purchases-join-gold-pass`: let `advanced_gold_spending`
//! claim at most one ultra-high-ROI ring-2/3 plot per turn above the normal
//! Gold reserve (without the extra `+200` surplus tax or waiting for every
//! unit/building purchase to fail) when the plot yields an unowned first-copy
//! Luxury Resource (+4 Empire Amenities), a Natural Wonder tile, an unowned
//! unlocked Strategic Resource, or a `+4+` Specialty District adjacency site.
//!
//! **Why (general Civ VI tournament mastery + `advanced.rs:16055-16230` audit).**
//! - Outside `district-planning`, `Action::BuyPlot` in `advanced_gold_spending`
//!   is locked behind BOTH `bank >= reserve + 200.0 + cost` AND
//!   `candidates.is_empty()` — so as long as any building or unit clears the
//!   purchase score floor, the AI never evaluates spending 50–85 Gold on a
//!   ring-2 Luxury (+4 Amenities = +10% non-food yields across 4 cities!), a
//!   Natural Wonder tile, or a missing Coal/Oil/Aluminum/Iron/Horse deposit.
//! - Moreover, stock `raw_plot_options` assigns the exact same flat `+260` to
//!   a 5th duplicate Luxury as to a first-copy Luxury, and the same flat `+230`
//!   to redundant Iron as to the empire's first Oil or Aluminum.
//!
//! **The rule (100% Civ VI tournament-legal, all lanes).**
//! - Hooks via a zero-deletion call inside `advanced_gold_spending` right
//!   after `bought_a_first_asset`.
//! - Never spends below `reserve`, never runs under negative Gold income, and
//!   never spends while a city is under siege (`plan.threatened_city.is_some()`).
//! - Scores each affordable legal `Action::BuyPlot` (`cost <= 180.0`) on:
//!   1. **First-copy Luxury Resource** (`resource_access_count == 0`): `+340`
//!      (or `+440` when empire has an Amenity deficit).
//!   2. **Natural Wonder tile**: `+380`.
//!   3. **Missing unlocked Strategic Resource** (`strategic_resource_rate <= 0`):
//!      `+300` for era-relevant strategics (Coal/Oil/Aluminum/Uranium/Niter,
//!      plus Iron/Horses before Modern Era).
//!   4. **Powerhouse `+4+` Specialty District site** (`campus`, `holy_site`,
//!      `industrial_zone`, `theater_square`, `commercial_hub`, `harbor`) in a
//!      city lacking that district with a legal unlocked placement: `+240 + 28 * adj`.
//! - Subtracts `cost * 1.1` so cheap 50–90 Gold grabs win first, requires net
//!   score `>= 150.0`, and buys at most one plot per turn.
//!
//! Opt-in (`Kind::OptIn`, off by default in both `AdvancedAi::new()` and
//! `AdvancedAi::legacy()`).

use super::*;

/// Maximum Gold price for a proactive high-value plot purchase.
const MAX_PROACTIVE_PLOT_COST: f64 = 180.0;

/// Minimum net score (after subtracting `cost * 1.1`) required to buy a plot
/// ahead of routine unit/building shopping.
const MIN_PROACTIVE_PLOT_SCORE: f64 = 150.0;

impl AdvancedAi {
    /// Whether `resource` is an era-relevant strategic deposit the empire is
    /// currently missing (`strategic_resource_rate <= 0.0`).
    fn is_needed_strategic_deposit(g: &Game, pid: usize, resource: &str) -> bool {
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

    /// Best adjacency total (`>= 4.0`) that an unlocked core specialty district
    /// not yet built in `cid` would earn on `pos`.
    fn plot_powerhouse_district_adjacency(g: &Game, pid: usize, cid: u32, pos: Pos) -> f64 {
        let Some(city) = g.cities.get(&cid) else {
            return 0.0;
        };
        let Some(tile) = g.map.tiles.get(&pos) else {
            return 0.0;
        };
        if tile.district.is_some()
            || tile.wonder.is_some()
            || tile.terrain == crate::name!("mountain")
        {
            return 0.0;
        }
        let families = [
            "campus",
            "industrial_zone",
            "holy_site",
            "theater_square",
            "commercial_hub",
            "harbor",
        ];
        let mut best = 0.0_f64;
        for fam in families {
            let fam_name = Name::new(fam);
            if g.city_has_district_family(city, fam_name) {
                continue;
            }
            let dist = BasicAi::civ_district(g, pid, fam);
            let Some(spec) = g.rules.districts.get(dist) else {
                continue;
            };
            let unlocked = spec.buildable
                && spec
                    .tech
                    .as_ref()
                    .is_none_or(|tech| g.players[pid].techs.contains(tech))
                && spec
                    .civic
                    .as_ref()
                    .is_none_or(|civic| g.players[pid].civics.contains(civic));
            if !unlocked {
                continue;
            }
            let water_tile = g.rules.terrains[tile.terrain].water;
            let wants_water = fam == "harbor";
            if water_tile != wants_water {
                continue;
            }
            let adj = g.district_yields(dist, pos).total();
            if adj >= 4.0 {
                best = best.max(adj);
            }
        }
        best
    }

    /// Score a candidate `Action::BuyPlot { city, pos, cost }` for proactive
    /// high-value acquisition. Returns `None` if it does not qualify as an
    /// ultra-high-ROI plot.
    pub(super) fn proactive_high_value_plot_score(
        &self,
        g: &Game,
        pid: usize,
        city: u32,
        pos: Pos,
        cost: f64,
        has_amenity_deficit: bool,
    ) -> Option<f64> {
        if cost > MAX_PROACTIVE_PLOT_COST {
            return None;
        }
        let tile = g.map.tiles.get(&pos)?;
        let mut value = 0.0;

        // 1. Natural Wonder tile.
        if tile
            .feature
            .and_then(|name| g.rules.features.get(name))
            .is_some_and(|feature| feature.natural_wonder)
        {
            value += 380.0;
        }

        // 2. Visible first-copy Luxury or missing era-relevant Strategic deposit.
        if let Some(res_name) = tile.resource {
            if let Some(spec) = g.rules.resources.get(res_name) {
                let visible = spec
                    .tech
                    .as_ref()
                    .is_none_or(|tech| g.players[pid].techs.contains(tech))
                    && spec
                        .civic
                        .as_ref()
                        .is_none_or(|civic| g.players[pid].civics.contains(civic));
                if visible {
                    if spec.class == "luxury"
                        && g.resource_access_count(pid, res_name.as_str()) == 0
                    {
                        value += if has_amenity_deficit { 440.0 } else { 340.0 };
                    } else if spec.class == "strategic"
                        && Self::is_needed_strategic_deposit(g, pid, res_name.as_str())
                    {
                        value += 300.0;
                    }
                }
            }
        }

        // 3. Powerhouse +4+ adjacency site for an unlocked specialty district
        //    the city does not yet hold.
        let best_adj = Self::plot_powerhouse_district_adjacency(g, pid, city, pos);
        if best_adj >= 4.0 {
            value += 240.0 + best_adj * 28.0;
        }

        if value <= 0.0 {
            return None;
        }
        let net = value - cost * 1.1;
        (net >= MIN_PROACTIVE_PLOT_SCORE).then_some(net)
    }

    /// Buy at most one ultra-high-ROI plot above `reserve` when the treasury is
    /// solvent and no city is under siege. Exact no-op when the gene is off.
    pub(super) fn buy_high_value_plot_above_reserve(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
        reserve: f64,
    ) -> bool {
        if !self.high_value_plot_purchases_join_gold_pass
            || !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
            || plan.threatened_city.is_some()
            || g.players[pid].gold_per_turn < 0.0
        {
            return false;
        }
        let bank = g.players[pid].gold;
        if bank + f64::EPSILON < reserve {
            return false;
        }
        let has_amenity_deficit = self.empire_amenity_deficit(g, pid) > 0.0;
        let _memo = g.query_memo();
        let mut best: Option<(f64, String, Action)> = None;
        for action in self.legal_purchase_actions(g, pid) {
            let Action::BuyPlot { city, pos, cost } = action else {
                continue;
            };
            if bank + f64::EPSILON < reserve + cost {
                continue;
            }
            let Some(score) =
                self.proactive_high_value_plot_score(g, pid, city, pos, cost, has_amenity_deficit)
            else {
                continue;
            };
            let key = format!("{action:?}");
            if best.as_ref().is_none_or(|(best_score, best_key, _)| {
                score > *best_score || (score == *best_score && key < *best_key)
            }) {
                best = Some((score, key, action));
            }
        }
        drop(_memo);
        let Some((_, _, action)) = best else {
            return false;
        };
        g.apply(pid, &action).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ring2_luxury_fixture() -> (Game, u32, Pos) {
        let mut g = Game::new_full(2, 32, 22, 96_401, 250, 0, false);
        g.units.clear();
        g.turn = 45;
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.hills = false;
            tile.resource = None;
            tile.improvement = None;
        }
        let center = crate::hex::offset_to_axial(10, 10);
        let cap = g.found_city_for(0, center, None);
        g.found_city_for(1, crate::hex::offset_to_axial(24, 10), None);
        g.cities.get_mut(&cap).unwrap().pop = 4;

        // Place an unowned first-copy Luxury Resource (Silk) on a ring-2 tile
        // just outside initial ring-1 borders.
        let ring2 = g
            .wdisk(center, 2)
            .into_iter()
            .find(|&p| g.wdist(center, p) == 2 && !g.cities[&cap].owned_tiles.contains(&p))
            .expect("unowned ring-2 tile");
        g.map.tiles.get_mut(&ring2).unwrap().resource = Some(crate::name!("silk"));
        g.players[0].gold = 260.0;
        g.players[0].gold_per_turn = 25.0;
        g.board_written();
        (g, cap, ring2)
    }

    #[test]
    fn opt_in_off_by_default_in_new_and_legacy() {
        assert!(!AdvancedAi::new().high_value_plot_purchases_join_gold_pass);
        assert!(!AdvancedAi::legacy().high_value_plot_purchases_join_gold_pass);
        let mut ai = AdvancedAi::new();
        ai.enable_high_value_plot_purchases_join_gold_pass();
        assert!(ai.high_value_plot_purchases_join_gold_pass);
        ai.disable_high_value_plot_purchases_join_gold_pass();
        assert!(!ai.high_value_plot_purchases_join_gold_pass);
    }

    #[test]
    fn on_buys_first_copy_ring2_luxury_above_reserve_without_200_gold_tax() {
        let (mut g_off, cap, ring2) = ring2_luxury_fixture();
        let mut g_on = g_off.clone();

        // Reserve = 150, Bank = 260, Plot cost ~50 -> affordable above reserve
        // (150 + 50 = 200 <= 260) even though below stock's reserve + 200 + cost.
        let off = AdvancedAi::new();
        let plan_off = off.assess(&g_off, 0);
        assert!(!off.buy_high_value_plot_above_reserve(&mut g_off, 0, &plan_off, 150.0));
        assert!(!g_off.cities[&cap].owned_tiles.contains(&ring2));

        let mut on = AdvancedAi::new();
        on.enable_high_value_plot_purchases_join_gold_pass();
        let plan_on = on.assess(&g_on, 0);
        assert!(
            on.buy_high_value_plot_above_reserve(&mut g_on, 0, &plan_on, 150.0),
            "on: buys unowned first-copy Luxury on ring 2 above reserve"
        );
        assert!(
            g_on.cities[&cap].owned_tiles.contains(&ring2),
            "on: ring-2 Luxury plot {ring2:?} is now owned by capital"
        );
    }

    #[test]
    fn skips_duplicate_luxury_when_empire_already_owns_copy() {
        let (mut g, cap, ring2) = ring2_luxury_fixture();
        // Give seat 0 an already-improved Silk on a ring-1 tile so `ring2` is a
        // duplicate copy worth 0 extra Amenities.
        let ring1 = g
            .nbrs(g.cities[&cap].pos)
            .into_iter()
            .find(|&p| g.cities[&cap].owned_tiles.contains(&p))
            .expect("ring-1 tile");
        {
            let tile = g.map.tiles.get_mut(&ring1).unwrap();
            tile.resource = Some(crate::name!("silk"));
            tile.improvement = Some(crate::name!("plantation"));
        }
        g.players[0].techs.insert(crate::name!("irrigation"));
        g.board_written();

        let mut on = AdvancedAi::new();
        on.enable_high_value_plot_purchases_join_gold_pass();
        assert!(
            on.proactive_high_value_plot_score(&g, 0, cap, ring2, 50.0, true)
                .is_none(),
            "duplicate luxury should not trigger proactive high-value plot buy"
        );
    }
}
