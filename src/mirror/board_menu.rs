//! What a city may build, as the game lists it and as our rules have it.
//!
//! The live board builds what the game's Production panel offers, so a rule of
//! ours that lists too much or too little is never seen there. Here the game's
//! answers are taken away and the engine lists the same city's work by itself.
//! `live_divergence` prints where the two lists part (`menus`).

use super::{board_numbers::without_answers, LiveMirror, StateSnapshot};
use crate::game::{Action, Game, Item};
use crate::name::Name;
use std::collections::{BTreeMap, BTreeSet};

/// One entry that a city can start, for the game, for us or for both. `key`
/// names it as the host's menu does; a district site is `site:<district>`, with
/// the plot in `at` (the game's own x and y).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct MenuEntry {
    pub city: String,
    pub key: String,
    pub at: Option<(i32, i32)>,
    pub live: bool,
    pub ours: bool,
}

/// The key the host's menu has for this work. The host lists a repair under the
/// name of what is broken.
fn menu_key(game: &Game, item: &Item) -> Option<String> {
    let Item::Repair { repair, pos } = item else {
        return Some(Game::production_block_key(item));
    };
    let broken = if *repair == "district" {
        let center = game.city_at(*pos).is_some();
        let standing = game.map.get(*pos).and_then(|tile| tile.district);
        let district = if center {
            Name::new("city_center")
        } else {
            standing?
        };
        return Some(format!("district:{district}"));
    } else {
        *repair
    };
    let kind = if game.rules.wonders.contains_key(broken) {
        "wonder"
    } else {
        "building"
    };
    Some(format!("{kind}:{broken}"))
}

/// Every entry of either list, for each city of ours whose list the game sent.
/// Work already in a queue is left out: the two sides may differ on whether it
/// can be started again, which decides nothing.
pub fn board_menu(state: &StateSnapshot, mirror: &LiveMirror) -> Vec<MenuEntry> {
    let told = &mirror.game;
    let mut game = without_answers(told);
    // A Trader on its way stands on the board and has its route there as well.
    mirror.prune_active_trade_route_traders(&mut game);
    let mut out = Vec::new();
    for held in &state.cities {
        let Some(&cid) = mirror.cid_of.get(&held.id) else {
            continue;
        };
        let Some(city) = game.cities.get(&cid).filter(|city| city.owner == 0) else {
            continue;
        };
        let Some(live) = told.host_buildable.get(&cid) else {
            continue;
        };
        let busy: BTreeSet<String> = city
            .queue
            .iter()
            .filter_map(|item| menu_key(&game, item))
            .collect();
        let ours: BTreeSet<String> = game
            .producible_items(0, cid)
            .iter()
            .filter(|item| !matches!(item, Item::Product { .. }))
            .filter_map(|item| menu_key(&game, item))
            .collect();
        let live: BTreeSet<String> = live.keys().cloned().collect();
        for key in live.union(&ours).filter(|key| !busy.contains(*key)) {
            out.push(MenuEntry {
                city: held.name.clone(),
                key: key.clone(),
                at: None,
                live: live.contains(key),
                ours: ours.contains(key),
            });
        }
        for (district, offered) in told.host_district_plots.get(&cid).into_iter().flatten() {
            if busy.contains(&format!("district:{district}"))
                || !ours.contains(&format!("district:{district}"))
            {
                continue;
            }
            let sites: BTreeSet<crate::Pos> =
                game.district_sites(cid, *district).into_iter().collect();
            for pos in offered.union(&sites) {
                out.push(MenuEntry {
                    city: held.name.clone(),
                    key: format!("site:{district}"),
                    at: Some(crate::hex::axial_to_offset(pos.0, pos.1)),
                    live: offered.contains(pos),
                    ours: sites.contains(pos),
                });
            }
        }
    }
    out
}

/// What `actions` would buy, keyed as [`board_shop`] keys it.
fn shop_key(action: &Action) -> Option<(String, Option<crate::Pos>)> {
    Some(match action {
        Action::Buy {
            unit,
            formation: 0,
            currency,
            ..
        } => (format!("buy:{currency}:unit:{unit}"), None),
        Action::BuyBuilding {
            building, currency, ..
        } => (format!("buy:{currency}:building:{building}"), None),
        Action::BuyDistrict {
            district, currency, ..
        } => (format!("buy:{currency}:district:{district}"), None),
        Action::BuyPlot { pos, .. } => ("buy:gold:plot".to_string(), Some(*pos)),
        _ => return None,
    })
}

/// What each city of ours could buy this turn, for the game, for us or for
/// both. The game lists only what its owner can pay for, and the price is
/// measured elsewhere, so our side shops with a full purse: an entry of the
/// game's that we lack is a rule and never a price. What we alone would sell
/// counts only when the owner could pay a tenth more than our price. A unit that
/// costs more with every copy is priced from the game's own cost, for a board
/// does not know how many its seat has trained.
pub fn board_shop(state: &StateSnapshot, mirror: &LiveMirror) -> Vec<MenuEntry> {
    let told = &mirror.game;
    let mut game = without_answers(told);
    mirror.prune_active_trade_route_traders(&mut game);
    game.current = 0;
    let (gold, faith) = (told.players[0].gold, told.players[0].faith);
    game.players[0].gold = FULL_PURSE;
    game.players[0].faith = FULL_PURSE;
    let mut out = Vec::new();
    for held in &state.cities {
        let Some(&cid) = mirror.cid_of.get(&held.id) else {
            continue;
        };
        if game.cities.get(&cid).is_none_or(|city| city.owner != 0) {
            continue;
        }
        let sold = told.host_purchasable.get(&cid);
        let plots = told.host_plot_purchases.get(&cid);
        let mut live = BTreeSet::new();
        for (key, price) in sold.into_iter().flatten() {
            for (currency, price) in [("gold", price.gold), ("faith", price.faith)] {
                if price.is_some() {
                    live.insert((format!("buy:{currency}:{key}"), None));
                }
            }
        }
        for plot in plots.into_iter().flatten() {
            live.insert(("buy:gold:plot".to_string(), Some(plot.pos)));
        }
        let (stock, empire) = game.legal_purchase_actions_for_city(0, cid);
        let mut ours = BTreeMap::new();
        for action in stock.iter().chain(&empire) {
            let Some(entry) = shop_key(action) else {
                continue;
            };
            // The game prices every plot it would sell, whatever is in the bank.
            let price = match action {
                Action::BuyPlot { .. } => 0.0,
                _ => shelf_price(told, &game, cid, action),
            };
            let bank = if entry.0.starts_with("buy:gold:") {
                gold
            } else {
                faith
            };
            ours.insert(entry, price * 1.1 <= bank);
        }
        let entries: BTreeSet<_> = live.iter().chain(ours.keys()).cloned().collect();
        for entry in entries {
            let read = if entry.1.is_some() {
                plots.is_some()
            } else {
                sold.is_some()
            };
            let (listed, held_by_us) = (live.contains(&entry), ours.get(&entry));
            if !read || (!listed && held_by_us != Some(&true)) {
                continue;
            }
            let (key, pos) = entry;
            out.push(MenuEntry {
                city: held.name.clone(),
                key,
                at: pos.map(|pos| crate::hex::axial_to_offset(pos.0, pos.1)),
                live: listed,
                ours: held_by_us.is_some(),
            });
        }
    }
    out
}

/// More than anything costs.
const FULL_PURSE: f64 = 1e9;

/// Our price for `action`, with the game's own cost where ours counts copies
/// that a board cannot see. No such cost: no price, and nothing to compare.
fn shelf_price(told: &Game, game: &Game, cid: u32, action: &Action) -> f64 {
    let price = game.purchase_quote(0, action).unwrap_or(f64::INFINITY);
    let Action::Buy { unit, .. } = action else {
        return price;
    };
    let by_copies = |spec: &crate::rules::UnitSpec| spec.cost_per_copy > 0.0;
    if !game.rules.units.get(unit).is_some_and(by_copies) {
        return price;
    }
    let item = Item::Unit {
        unit: Name::new(unit),
    };
    let live = told
        .host_buildable
        .get(&cid)
        .and_then(|menu| menu.get(&Game::production_block_key(&item)))
        .and_then(|row| row.cost);
    match (live, game.item_cost_for_city(0, cid, &item)) {
        (Some(live), ours) if ours > 0.0 => price * live / ours,
        _ => f64::INFINITY,
    }
}

#[cfg(test)]
mod tests;
