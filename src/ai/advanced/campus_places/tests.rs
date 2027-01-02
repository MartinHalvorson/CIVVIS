use super::*;
use crate::game::GameOptions;
use crate::setup::BaseRuleset;

/// A city of `pop` citizens on bare grassland hills with a Campus of two places, at a
/// table of six without Barbarians (or of `majors`).
fn campus_city(majors: usize, pop: i32) -> (Game, u32) {
    let mut game = Game::new_with(GameOptions {
        base_ruleset: BaseRuleset::Bbg,
        barbarians: false,
        ..GameOptions::new(majors, 76, 48, 132_941, 250, 0)
    });
    game.handicap_exempt.insert(0);
    let units = game.player_unit_ids(0);
    let settler = units
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler");
    let position = game.units[&settler.unwrap()].pos;
    game.found_city_for(0, position, None);
    let cid = game.player_city_ids(0)[0];
    let ground: Vec<Pos> = game.cities[&cid].owned_tiles.clone();
    for &pos in &ground {
        let tile = game.map.tiles.get_mut(&pos).unwrap();
        tile.terrain = crate::name!("grassland");
        tile.hills = true;
        (tile.feature, tile.resource, tile.improvement) = (None, None, None);
        (tile.district, tile.wonder) = (None, None);
    }
    let plot = ground.into_iter().find(|pos| *pos != position).unwrap();
    let campus = crate::name!("campus");
    game.map.tiles.get_mut(&plot).unwrap().district = Some(campus);
    let city = game.cities.get_mut(&cid).unwrap();
    city.districts.insert(campus, plot);
    city.buildings.push(crate::name!("library"));
    city.buildings.push(crate::name!("university"));
    city.pop = pop;
    (game, cid)
}

fn asked(ai: &AdvancedAi, game: &mut Game) -> usize {
    ai.fill_campus_places(game, 0);
    let mut seats = game.players[0].specialist_locks.values();
    seats.next().map_or(0, |held| held[CAMPUS])
}

fn scientists(game: &Game, cid: u32) -> usize {
    let plan = game.city_citizen_plan(cid);
    plan.specialists.iter().filter(|job| *job == CAMPUS).count()
}

#[test]
fn spare_food_sends_citizens_from_the_land_to_the_campus() {
    let (mut game, cid) = campus_city(6, 3);
    let ai = AdvancedAi::new();
    assert_eq!(
        scientists(&game, cid),
        0,
        "the governor works the land first"
    );
    let science = game.city_yields(cid).science;
    let seats = asked(&ai, &mut game);
    assert!((1..=2).contains(&seats), "{seats}");
    assert_eq!(scientists(&game, cid), seats);
    assert!(game.city_yields(cid).science > science);
    let eaten = 2.0 * f64::from(game.cities[&cid].pop);
    assert!(game.city_yields(cid).food >= eaten, "nobody goes hungry");
    // The next turn asks for no fewer.
    assert!(asked(&ai, &mut game) >= seats);
}

#[test]
fn a_hungry_city_gives_one_back() {
    let (mut game, cid) = campus_city(6, 3);
    let ai = AdvancedAi::new();
    let seats = asked(&ai, &mut game);
    // Plains now, which feed one citizen and not two.
    for pos in game.cities[&cid].owned_tiles.clone() {
        let tile = game.map.tiles.get_mut(&pos).unwrap();
        (tile.terrain, tile.hills) = (crate::name!("plains"), false);
    }
    game.board_written();
    assert_eq!(asked(&ai, &mut game), seats - 1);
}

#[test]
fn only_our_own_seat_at_a_large_table_and_not_for_a_religion() {
    let (mut small, _) = campus_city(4, 3);
    assert_eq!(asked(&AdvancedAi::new(), &mut small), 0);
    let (mut game, _) = campus_city(6, 3);
    let mut holy = AdvancedAi::new();
    assert!(asked(&holy, &mut game) > 0);
    holy.victory_target = Some(VictoryTarget::Religion);
    assert_eq!(asked(&holy, &mut game), 0);
    // A chair that stands for Civilization VI's own player is left to its governor.
    let (mut theirs, _) = campus_city(6, 3);
    theirs.handicap_exempt.clear();
    assert_eq!(asked(&AdvancedAi::new(), &mut theirs), 0);
}
