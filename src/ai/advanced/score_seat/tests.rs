use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;

/// A Score seat, with or without the gene.
fn score_seat(gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Score);
    if gene {}
    ai
}

/// A Score seat with both genes on (`trim`) or with the wonder gene alone.
fn trimming_seat(trim: bool) -> AdvancedAi {
    let mut ai = score_seat(true);
    if trim {}
    ai
}

/// Sets a player's reported military.
fn set_power(g: &mut Game, pid: usize, power: f64) {
    std::sync::Arc::make_mut(&mut g.observed_military_power).insert(pid, power);
}

/// [`one_city_with_a_warrior`] at Online speed grown to four cities of ours,
/// each with a Warrior on its tile, a city of the met rival eight tiles from
/// our capital, and our military at 300 against the rival's `rival_power`.
/// Returns the game, our cities (capital first) and the rival's near city.
fn four_cities(turn: u32, rival_power: f64) -> (Game, Vec<u32>, u32) {
    let (mut g, home) = one_city_with_a_warrior(turn);
    g.game_speed = crate::setup::GameSpeed::Online;
    let centre = g.cities[&home].pos;
    let mut ours = vec![centre];
    let mut land: Vec<Pos> = g
        .map
        .tiles
        .iter()
        .filter(|(_, tile)| !g.rules.is_water(tile))
        .map(|(pos, _)| *pos)
        .collect();
    land.sort();
    let occupied: Vec<Pos> = g.cities.values().map(|city| city.pos).collect();
    for pos in &land {
        if ours.len() == 4 {
            break;
        }
        let from_home = g.wdist(*pos, centre);
        if (4..=6).contains(&from_home)
            && ours.iter().all(|other| g.wdist(*pos, *other) >= 4)
            && occupied.iter().all(|other| g.wdist(*pos, *other) >= 4)
        {
            ours.push(*pos);
        }
    }
    assert_eq!(ours.len(), 4, "room for four cities");
    let rival_site = *land
        .iter()
        .find(|pos| {
            g.wdist(**pos, centre) == 8
                && ours.iter().all(|other| g.wdist(**pos, *other) >= 4)
                && occupied.iter().all(|other| g.wdist(**pos, *other) >= 4)
        })
        .expect("a rival site eight tiles out");
    for pos in &ours[1..] {
        g.place_city(0, *pos, None);
        g.spawn_unit("warrior", 0, *pos);
    }
    let rival = g.place_city(1, rival_site, None);
    g.players[0].met.insert(1);
    g.players[1].met.insert(0);
    set_power(&mut g, 0, 300.0);
    set_power(&mut g, 1, rival_power);
    let mut cities = g.player_city_ids(0);
    cities.sort_by_key(|cid| *cid != home);
    (g, cities, rival)
}

fn expansion_plan(turn: u32) -> StrategicPlan {
    StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: turn,
        rush: false,
    }
}

/// Two majors with one founded city each, every unit removed, one Warrior
/// standing in our city, turn `turn` of a 170-turn game. Returns the game and
/// our city.
fn one_city_with_a_warrior(turn: u32) -> (Game, u32) {
    let mut g = Game::new_full(2, 40, 26, 170_112, 170, 0, false);
    g.current = 0;
    let settlers: Vec<_> = g
        .units
        .values()
        .filter(|u| u.kind == "settler")
        .map(|u| (u.owner, u.pos))
        .collect();
    for (owner, pos) in settlers {
        g.found_city_for(owner, pos, None);
    }
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    let home = g.player_city_ids(0)[0];
    let pos = g.cities[&home].pos;
    g.spawn_unit("warrior", 0, pos);
    g.players[0].gold = 300.0;
    g.players[0].gold_per_turn = 10.0;
    g.max_turns = 170;
    g.turn = turn;
    (g, home)
}

/// The trimmed target: one body a city with four at least, never above the
/// stock target; untrimmed it is the stock target.
#[test]
fn the_trimmed_target_is_one_a_city_with_four_at_least() {
    let on = trimming_seat(true);
    assert_eq!(on.score_seat_army_target(10, true, 17), 10);
    assert_eq!(on.score_seat_army_target(2, true, 6), 4, "four at least");
    assert_eq!(on.score_seat_army_target(10, true, 6), 6, "never raised");
    assert_eq!(on.score_seat_army_target(10, false, 17), 17);
}
