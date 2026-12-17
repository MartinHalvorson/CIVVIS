//! `purchases-keep-the-upkeep-reserve`: every guarded Gold buyer keeps one
//! and a half turns of the army's bill, and each is untouched while the gene
//! is off.

use super::*;
use crate::ai::advanced::{GrandStrategy, VictoryTarget};
use crate::game::HostMaintenance;
use std::sync::Arc;

/// The host's unit bill, as a live seat exports it.
fn bill(g: &mut Game, units: f64) {
    Arc::make_mut(&mut g.host_maintenance).insert(
        0,
        HostMaintenance {
            units: Some(units),
            buildings: None,
            districts: None,
        },
    );
}

fn one_city() -> (Game, u32) {
    let mut g = Game::new_full(1, 20, 14, 320, 30, 0, false);
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|id| g.units[id].kind == "settler")
        .unwrap();
    g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let cid = g.player_city_ids(0)[0];
    (g, cid)
}
