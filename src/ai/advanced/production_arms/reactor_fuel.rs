//! A power plant changes fuel only when it has to, and only to a fuel whose
//! income can feed it for good.
//!
//! In four live games of 2026-12-24 (12 computer seats) 188 conversions were
//! ordered at 100 to 200 Production each, 126 of them in a city with full
//! Power, and 81 undid one made within five turns. In
//! `single-20261224T124449Z` seat 5, one plant changed fuel on 14 of the 16
//! turns from t116. Two choices did it, and both now ask here:
//!
//! - the default build takes the cheapest repeatable project, and late in the
//!   game that is a conversion (39 of 48 replayed starts);
//! - the strategic scorer paid a conversion like a new plant, read off the
//!   stockpile of its fuel. Every city read the same stockpile, so they all
//!   converted together, and back (9 of 48).

use super::*;

/// The fuel `city`'s plant burns, or will once a queued conversion is done.
fn fuel_ahead(city: &crate::game::City) -> Option<&'static str> {
    let converting = city.queue.first().and_then(|item| match item {
        Item::Project { project } => AdvancedAi::reactor_switch_target(project.as_str()),
        _ => None,
    });
    converting.or_else(|| AdvancedAi::current_power_plant(city))
}

/// The units of `fuel` a turn that meet the whole demand of `city`, as if it
/// had no other Power. More than it burns, so a promise made on it holds.
fn draw(g: &Game, city: &crate::game::City, fuel: &str) -> f64 {
    let plant = match fuel {
        "coal" => "coal_power_plant",
        "oil" => "oil_power_plant",
        _ => "nuclear_power_plant",
    };
    let per_unit = g
        .rules
        .buildings
        .get(plant)
        .and_then(|spec| spec.effects.get("power_generated").copied())
        .unwrap_or(1.0)
        .max(1.0);
    (g.city_power_demand(city) / per_unit).ceil()
}

impl AdvancedAi {
    /// The fuel a conversion project changes a plant to.
    pub(in crate::ai) fn reactor_switch_target(project: &str) -> Option<&'static str> {
        match project {
            "convert_reactor_to_coal" => Some("coal"),
            "convert_reactor_to_oil" => Some("oil"),
            "convert_reactor_to_uranium" => Some("uranium"),
            _ => None,
        }
    }

    /// Whether converting `city`'s plant to `target` would gain it nothing.
    ///
    /// A city with full Power keeps its fossil plant. Any other conversion
    /// needs an income of `target` for this city and for every city that
    /// already burns it or is converting to it, so that one city changes and
    /// the next one sees it. A conversion already paid for is finished, and a
    /// city whose plant cannot be told keeps the older rule.
    ///
    /// Deity Greece 20261204T084335Z t168 is covered too: Athens left six Coal
    /// a turn for Uranium it had none of, and went dark.
    pub(in crate::ai) fn reactor_switch_gains_nothing(
        g: &Game,
        pid: usize,
        city: &crate::game::City,
        item: &Item,
        target: &str,
    ) -> bool {
        if Self::current_power_plant(city).is_none_or(|fuel| fuel == target)
            || g.item_invested_production(city.id, item) > 0.0
        {
            return false;
        }
        if target != "uranium" && g.city_is_powered(city) {
            return true;
        }
        let promised = g
            .cities
            .values()
            .filter(|other| {
                other.owner == pid && (other.id == city.id || fuel_ahead(other) == Some(target))
            })
            .map(|other| draw(g, other, target))
            .sum::<f64>();
        g.strategic_resource_rate(pid, target) < promised.max(1.0)
    }
}

#[cfg(test)]
mod tests;
