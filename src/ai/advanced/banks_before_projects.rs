//! `banks-before-projects`: in a league game a city builds its Stock Exchange, Bank or Water
//! Mill before it runs a district project that can be repeated, and the Gold a building brings
//! to Trade Routes counts in its price.
//!
//! In 95 seats of nineteen filmed ten-player games a Stock Exchange added 34 Gold a turn for
//! 165 Production, a Bank 11 Gold for 145 and a Water Mill 1 Food and 1 Production for 40. Of
//! our Commercial Hubs only 13% held a Stock Exchange and 50% a Bank on turn 125, and 45% of
//! our cities had no Water Mill on turn 95. Where one of them was on offer, a fifth to a third
//! of the city's Production went into Campus Research Grants, Commercial Hub Investment and
//! their like, which pay back 15% to 30% of it once, and points for a Great Person.
//!
//! The price of a building read its printed yields and its Power. The league also pays 2 Gold
//! (Bank) and 4 Gold (Stock Exchange) for each Trade Route that leaves the city, and half of
//! that for each that arrives, which nothing counted.
//!
//! Festivals, Prayers and Bread and Circuses stay: they serve Culture, Religion and Amenities.

use super::*;

/// What a point of Gold is worth beside a point of any other yield.
const GOLD: f64 = 0.5;
/// What a project pays back for each Production, its Great Person points included.
const PROJECT_PAYS: f64 = 0.3;
/// The share of the longest possible game after which such games are decided: turn 140 of 250.
const DECIDED_AT: f64 = 0.56;

impl AdvancedAi {
    /// The Gold that Trade Routes of ours bring through a building of `spec` in `cid`.
    pub(super) fn gold_of_our_routes(
        g: &Game,
        pid: usize,
        cid: u32,
        spec: &crate::rules::BuildingSpec,
    ) -> f64 {
        let effect = |key: &str| spec.effects.get(key).copied().unwrap_or(0.0);
        let (leaves, arrives) = (
            effect("origin_route_gold"),
            effect("destination_route_gold"),
        );
        if leaves == 0.0 && arrives == 0.0 {
            return 0.0;
        }
        (g.routes.iter())
            .filter(|route| route.owner == pid)
            .map(|route| {
                f64::from(u8::from(route.origin == cid)) * leaves
                    + f64::from(u8::from(route.dest == cid)) * arrives
            })
            .sum()
    }

    /// The same with the gene on, for the price of a building.
    pub(super) fn counted_route_gold(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        spec: &crate::rules::BuildingSpec,
    ) -> f64 {
        if self.banks_before_projects && g.base_ruleset.uses_bbg() {
            Self::gold_of_our_routes(g, pid, cid, spec)
        } else {
            0.0
        }
    }

    /// Whether the head of `cid`'s queue is a project that may wait for a building.
    fn runs_a_project_that_can_wait(g: &Game, cid: u32) -> bool {
        let Some(item @ Item::Project { project }) = g.cities[&cid].queue.first() else {
            return false;
        };
        let Some(spec) = g.rules.projects.get(project) else {
            return false;
        };
        let trades = spec.district.is_some_and(|district| {
            matches!(
                g.district_family(district).as_str(),
                "campus" | "commercial_hub" | "harbor" | "industrial_zone" | "encampment"
            )
        });
        spec.repeatable
            && !spec.completion_gpp.is_empty()
            && trades
            && !(project == "industrial_zone_logistics" && g.laser_power_shortfall(cid))
            && g.item_invested_production(cid, item) * 2.0
                < g.item_cost_for_city(g.cities[&cid].owner, cid, item)
    }

    /// The building on offer in `cid` that pays most for its cost, if it pays more than a
    /// project would before the game is decided.
    fn building_worth_more_than_a_project(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
    ) -> Option<(Item, f64)> {
        let city = &g.cities[&cid];
        let production = g.city_yields(cid).production.max(1.0);
        let left = f64::from(g.max_turns) * DECIDED_AT - f64::from(g.turn);
        ["stock_exchange", "bank", "water_mill"]
            .into_iter()
            .filter_map(|family| {
                let item = BasicAi::civ_building(g, pid, cid, family)?;
                let Item::Building { building } = &item else {
                    return None;
                };
                let spec = &g.rules.buildings[building];
                let paid = Self::powered_yields_if_powered(g, city, spec);
                let gold =
                    spec.yields.gold + paid.gold + Self::gold_of_our_routes(g, pid, cid, spec);
                let worth = gold * GOLD
                    + spec.yields.food
                    + spec.yields.production
                    + spec.yields.science
                    + spec.yields.culture;
                let cost = g.item_cost_for_city(pid, cid, &item).max(1.0);
                let owed = (cost - g.item_invested_production(cid, &item)).max(0.0);
                let stands = left - (owed / production).ceil();
                (worth * stands > cost * PROJECT_PAYS).then_some((item, worth / cost))
            })
            .max_by(|(_, one), (_, other)| one.total_cmp(other))
    }

    /// Puts such a building in front of the projects. Runs after every other claim, before the
    /// defense takes the queues it needs.
    pub(super) fn build_before_the_projects(&self, g: &mut Game, pid: usize, plan: &StrategicPlan) {
        if !self.banks_before_projects || !g.base_ruleset.uses_bbg() {
            return;
        }
        for cid in g.player_city_ids(pid) {
            let attacked = g.cities[&cid].last_attacked;
            if plan.threatened_city == Some(cid)
                || (attacked > 0 && g.turn.saturating_sub(attacked) <= 4)
                || !Self::runs_a_project_that_can_wait(g, cid)
            {
                continue;
            }
            let Some((item, _)) = self.building_worth_more_than_a_project(g, pid, cid) else {
                continue;
            };
            let project = g.cities[&cid].queue.first().cloned();
            let produce = Action::Produce {
                city: cid,
                item: item.clone(),
            };
            if g.apply(pid, &produce).is_err() {
                continue;
            }
            think!(self.journal(), Cities, Decision,
                   "{} builds its {}", g.cities[&cid].name, Self::plain_item(&item);
                   "it pays every turn; {} can wait",
                   project.as_ref().map_or_else(String::new, Self::plain_item));
        }
    }
}

#[cfg(test)]
mod tests;
