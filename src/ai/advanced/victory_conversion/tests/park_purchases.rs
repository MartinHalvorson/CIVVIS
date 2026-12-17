//! Host Faith offers, route budgets and advance saving for national parks.

use super::*;
use crate::game::HostPurchaseEntry;

fn offers(g: &mut Game, cid: u32, entries: &[(&str, f64)]) {
    let menu = entries
        .iter()
        .map(|(name, price)| {
            (
                format!("unit:{name}"),
                HostPurchaseEntry {
                    gold: None,
                    faith: Some(*price),
                },
            )
        })
        .collect();
    std::sync::Arc::make_mut(&mut g.host_purchasable).insert(cid, menu);
}

fn ready_park() -> (Game, AdvancedAi, u32, u32) {
    let (mut g, mut ai, home, enemy) = board(VictoryTarget::Culture);
    g.players[0].civics.insert(crate::name!("conservation"));
    g.players[0].faith = 2000.0;
    park(&mut g, home);
    offers(&mut g, home, &[]);
    (g, ai, home, enemy)
}
