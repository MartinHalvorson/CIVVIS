//! `gold-buys-the-production-tile`: in the opening, idle Gold buys a
//! Production tile next to a city that has a citizen on a tile without one.
//!
//! **Why (live Lv 7 Immortal Standard, Gran Colombia, 11-03/04).**
//! - At Standard speed every build costs twice the turns of Online, while Gold
//!   income per turn does not change, and the treasury sat at 100-190 Gold
//!   through t20-t45 in most games. What that bank can buy at Standard prices
//!   is little: a Warrior is 160, a Builder about 200, a Settler more.
//! - A tile is cheap: 50 Gold in ring two, 75 in ring three, before the speed
//!   scaling. The purchase phase never bought one early: a plot must leave
//!   `reserve + 200 + cost` behind, and with the reserve near one emergency
//!   defender that bar sits above 400 Gold. Twelve recent Standard games
//!   bought no tile before t80, and at most one in the whole game.
//! - Meanwhile 17 of 26 Standard capitals at t30 worked a tile with at most
//!   one Production while an unowned Hill or Forest of two or more lay on the
//!   border, buyable. In `civvis-20261104T061724Z` Bogotá sat at population
//!   five and four Production from t25 to t40 on jungle and floodplain, with
//!   two Plains Hills (2/2) two tiles away.
//!
//! **What it does.** Once a turn in the opening, at peace with every major
//! and with no city threatened, the treasury buys one border tile above the
//! purchase upkeep floor when the tile pays at least
//! [`PRODUCTION_TILE_MIN_PRODUCTION`] Production and one Food, and the owning
//! city's citizen plan works a tile at least one Production poorer that the
//! new tile would replace. Highest Production first, then Food, then the
//! cheaper tile. Called right after `gold-buys-the-opening-builder`, and with
//! that gene on the Builder it has still to buy keeps its price in the bank
//! (`opening_builder_reserve`): first refusal alone let a tile of 35-40 Gold
//! spend every bank short of the Builder's 100. Off, nothing runs.
//!
//! In an observed city the host assigns the workers. Of 191 plain 1 Food,
//! 2 Production purchases that offered no gain in combined Food and Production
//! over a lower-production job, 148 went unworked for the next ten turns
//! (Deity Science, Dec 6–12). Check this marginal purchase against the actual
//! assignments where the city has room to grow. Count the other yields
//! the citizen would leave, too. In 20261214T073309Z turn 19, the apparent
//! upgrade would replace 2 Food and 3 Gold. It went unworked for ten turns.
//! Keep richer tiles and visible resources eligible.

use super::*;

/// The window, in standard turns (live turn 100 at Online, 150 at Standard).
pub(crate) const PRODUCTION_TILE_END_STANDARD: u32 = 150;

/// The least Production a bought tile pays.
pub(crate) const PRODUCTION_TILE_MIN_PRODUCTION: f64 = 2.0;

/// A city attacked within this many turns is not where the tile is bought.
const PRODUCTION_TILE_ATTACK_MEMORY: u32 = 4;

/// One candidate: (resource tier, production, food, cheaper-first price, city, tile).
type Candidate = (u8, i64, i64, i64, u32, Pos);

/// An observed city may keep the citizen on the better Food tile. Only
/// screen the bare minimum purchase. A richer tile or a resource can pay
/// for the land even if the governor waits to assign a worker.
fn plain_tile_lacks_upgrade(g: &Game, pid: usize, cid: u32, pos: Pos) -> bool {
    let Some(worked) = g.observed_city_worked_tiles.get(&cid) else {
        return false;
    };
    let tile = g.workable_tile_yields(pos);
    if tile.food >= 2.0
        || tile.production > PRODUCTION_TILE_MIN_PRODUCTION
        || tile.gold > 0.0
        || tile.science > 0.0
        || tile.culture > 0.0
        || tile.faith > 0.0
        || g.map.tiles[&pos]
            .resource
            .as_deref()
            .is_some_and(|res| g.resource_visible_to(pid, res))
    {
        return false;
    }
    // With less than one Housing left, growth runs at a quarter rate
    // or slower. Trading Food for Production can be worth it there.
    if g.city_housing_headroom(&g.cities[&cid]) < 1.0 {
        return false;
    }
    // The gain must survive pricing the rest of that same citizen's job.
    // One point on the settlement scale is half a Food. Below that, 43
    // of 49 matched purchases sat unused for the next ten turns.
    let value = AdvancedAi::settlement_yield_value(tile);
    !worked.iter().any(|&old| {
        let prior = g.workable_tile_yields(old);
        tile.production >= prior.production + 1.0
            && tile.food + tile.production > prior.food + prior.production
            && value >= AdvancedAi::settlement_yield_value(prior) + 1.0
    })
}

impl AdvancedAi {
    /// See the module. True when a tile was bought. Exact no-op with the gene
    /// off.
    pub(in crate::ai::advanced) fn production_tile_purchase(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> bool {
        let Some((cost, city, pos)) = self.production_tile_choice(g, pid, plan) else {
            return false;
        };
        let before = g.players[pid].gold;
        if g.apply(pid, &Action::BuyPlot { city, pos, cost }).is_err() {
            return false;
        }
        if self.journal().wants(crate::reasoning::Level::Decision) {
            let yields = g.workable_tile_yields(pos);
            think!(self.journal(), Economy, Decision,
                "{} buys the tile at {:?}", g.cities[&city].name, pos;
                "gold-buys-the-production-tile: {:.0} Gold for a tile of {:.0} Production and {:.0} Food beside a citizen working less; {:.0} Gold left",
                before - g.players[pid].gold, yields.production, yields.food, g.players[pid].gold);
        }
        true
    }

    /// The tile the gene would buy this turn, and its price: `None` with the
    /// gene off, outside the window, at war with a major, with a city
    /// threatened, or when no tile qualifies within the budget.
    pub(in crate::ai::advanced) fn production_tile_choice(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> Option<(f64, u32, Pos)> {
        let all_turn_resources = self.gold_buys_all_turn_yield_and_resource_tiles;
        if !self.gold_buys_the_production_tile
            || self.base.minor
            || self.base.barb
            || plan.threatened_city.is_some()
            || (!all_turn_resources && g.turn >= g.standard_duration(PRODUCTION_TILE_END_STANDARD))
        {
            return None;
        }
        let at_major_war = g.at_war_with_a_major(pid);
        if at_major_war {
            return None;
        }
        // `watched-capital-keeps-its-defender-gold`: the capital's missing
        // defenders keep their price in the bank. Zero with the gene off.
        // `gold-buys-the-opening-builder`: the Builder that purchase has not
        // bought yet keeps its price too. Zero with that gene off.
        let budget = g.players[pid].gold
            - self.purchase_upkeep_floor(g, pid, 0.0)
            - self.watched_capital_defender_reserve(g, pid).max(0.0)
            - self.opening_builder_reserve(g, pid, plan);
        if budget <= 0.0 || g.least_plot_price(pid) > budget + 1e-9 {
            return None;
        }
        let owned_luxuries: BTreeSet<Name> = if all_turn_resources {
            g.cities
                .values()
                .filter(|city| city.owner == pid)
                .flat_map(|city| city.owned_tiles.iter())
                .filter_map(|pos| g.map.tiles.get(pos)?.resource)
                .filter(|res| {
                    g.rules
                        .resources
                        .get(res)
                        .is_some_and(|spec| spec.class == "luxury")
                })
                .collect()
        } else {
            BTreeSet::new()
        };
        let mut best: Option<(Candidate, f64)> = None;
        for cid in g.player_city_ids(pid) {
            let city = &g.cities[&cid];
            if city.last_attacked > 0
                && g.turn.saturating_sub(city.last_attacked) <= PRODUCTION_TILE_ATTACK_MEMORY
            {
                continue;
            }
            // The poorest Production among the tiles the city works now, once
            // a tile for sale is good enough to compare.
            let poorest = std::cell::LazyCell::new(|| {
                g.city_citizen_plan(cid)
                    .worked_tiles
                    .iter()
                    .map(|pos| g.modeled_tile_yields(*pos).production)
                    .min_by(f64::total_cmp)
            });
            for pos in g.wdisk(city.pos, 3) {
                let Some(cost) = g.plot_purchase_cost(pid, cid, pos) else {
                    continue;
                };
                if cost > budget + 1e-9 {
                    continue;
                }
                let resource_tier = if all_turn_resources {
                    g.map
                        .tiles
                        .get(&pos)
                        .and_then(|tile| tile.resource)
                        .filter(|res| g.resource_visible_to(pid, res.as_str()))
                        .and_then(|res| g.rules.resources.get(&res).map(|spec| (res, spec)))
                        .map_or(0, |(res, spec)| match spec.class.as_str() {
                            "strategic" => 2,
                            "luxury" if !owned_luxuries.contains(&res) => 1,
                            _ => 0,
                        })
                } else {
                    0
                };
                let yields = g.modeled_tile_yields(pos);
                if resource_tier == 0
                    && (yields.production < PRODUCTION_TILE_MIN_PRODUCTION
                        || yields.food < 1.0
                        || poorest.is_none_or(|poorest| yields.production < poorest + 1.0)
                        || plain_tile_lacks_upgrade(g, pid, cid, pos))
                {
                    continue;
                }
                let key: Candidate = (
                    resource_tier,
                    (yields.production * 100.0).round() as i64,
                    (yields.food * 100.0).round() as i64,
                    -((cost * 100.0).round() as i64),
                    u32::MAX - cid,
                    pos,
                );
                if best.as_ref().is_none_or(|(old, _)| key > *old) {
                    best = Some((key, cost));
                }
            }
        }
        best.map(|((_, _, _, _, inverse_city, pos), cost)| (cost, u32::MAX - inverse_city, pos))
    }
}

#[cfg(test)]
mod tests;
