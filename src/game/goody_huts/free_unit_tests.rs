//! Where a tribal village's free unit stands.
use super::*;

#[cfg(any())]
fn a_village_unit_never_shares_the_finders_layer() {
    for (kind, beside) in [("scout", true), ("builder", false), ("settler", false)] {
        let mut game = Game::new_full(2, 24, 16, 6_106, 250, 0, false);
        let finder = game
            .player_unit_ids(0)
            .into_iter()
            .find(|id| game.units[id].kind == "warrior")
            .expect("an opening Warrior");
        // Alone on open ground, clear of the opening Settler.
        let pos = game
            .map
            .tiles
            .keys()
            .copied()
            .find(|pos| {
                std::iter::once(*pos).chain(game.nbrs(*pos)).all(|at| {
                    game.unit_ids_at(at).is_empty()
                        && game.map.get(at).is_some_and(|tile| {
                            game.rules.is_passable(tile) && !game.rules.is_water(tile)
                        })
                })
            })
            .expect("open ground");
        game.relocate(finder, pos);
        let before = game.player_unit_ids(0);
        let reward = BTreeMap::from([(format!("unit:{kind}"), 1.0)]);
        game.grant_goody_reward(0, Some(finder), pos, &reward);
        let arrived: Vec<u32> = game
            .player_unit_ids(0)
            .into_iter()
            .filter(|id| !before.contains(id))
            .collect();
        assert_eq!(arrived.len(), 1, "{kind}: one unit arrives");
        let at = game.units[&arrived[0]].pos;
        assert_eq!(game.wdist(pos, at), i32::from(beside), "{kind} at {at:?}");
        assert!(!game.units_share_stacking_layer(finder, arrived[0]) || at != pos);
    }
}
