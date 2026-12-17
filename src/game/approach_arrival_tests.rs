use super::*;

fn board(seed: u64) -> Game {
    let mut g = Game::new_full(2, 20, 14, seed, 80, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    g.barb_naval_camps.clear();
    g.map.clear_rivers();
    for player in g.players.iter_mut() {
        player.civ = "Rome".to_string();
        player.government = None;
        player.policies.clear();
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
        tile.district = None;
        tile.owner_city = None;
        tile.hills = false;
        tile.road = 0;
    }
    g.current = 0;
    g.record_contact(0, 1);
    g.at_war.extend([(0, 1), (1, 0)]);
    g
}

type UnitFacts = (u32, Pos, i32, u64, bool, bool, bool, bool);

fn unit_facts(g: &Game) -> Vec<UnitFacts> {
    g.units
        .values()
        .map(|unit| {
            (
                unit.id,
                unit.pos,
                unit.hp,
                unit.moves_left.to_bits(),
                unit.moved,
                unit.acted,
                unit.zoc_stopped,
                unit.started_turn_in_zoc,
            )
        })
        .collect()
}
