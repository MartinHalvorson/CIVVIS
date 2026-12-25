//! What a city may build, as the game lists it and as our rules have it.
//!
//! The live board builds what the game's Production panel offers, so a rule of
//! ours that lists too much or too little is never seen there. Here the game's
//! answers are taken away and the engine lists the same city's work by itself.
//! `live_divergence` prints where the two lists part (`menus`).

use super::{board_numbers::without_answers, LiveMirror, StateSnapshot};
use crate::game::{Game, Item};
use crate::name::Name;
use std::collections::BTreeSet;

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
    let kind = if game.rules.wonders.contains_key(&broken) {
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

#[cfg(test)]
mod tests;
