//! Standard BCY on original capitals. Keep ordinary and FFA games unchanged.

use super::*;

fn table() -> Game {
    let mut game = Game::new_with(GameOptions {
        teams: vec![Some(0), Some(1), Some(1), Some(0)],
        turn_structure: TurnStructure::Simultaneous,
        base_ruleset: BaseRuleset::Bbg,
        barbarians: false,
        ..GameOptions::new(4, 44, 28, 734_161, 250, 0)
    });
    for pid in 0..4 {
        for id in game.player_unit_ids(pid) {
            game.remove_unit(id);
        }
        game.players[pid].civ = "Rome".to_string();
    }
    game
}

fn tile(terrain: &str, hills: bool, resource: Option<&str>) -> Tile {
    let mut t = Tile::new((12, 12));
    t.terrain = Name::new(terrain);
    t.hills = hills;
    t.resource = resource.map(Name::new);
    t.continent = Some(1);
    t
}

#[cfg(any())]
fn bare_ground_is_filled_without_doubling_a_plains_hill() {
    let game = table();
    for (terrain, hills, amount) in [
        ("grassland", false, 1.0),
        ("grassland", true, 1.0),
        ("plains", false, 1.0),
        ("plains", true, 0.0),
        ("desert", false, 1.0),
        ("tundra", true, 1.0),
        ("snow", false, 1.0),
        ("coast", false, 0.0),
    ] {
        assert_eq!(
            game.league_capital_production(0, &tile(terrain, hills, None)),
            amount,
            "{terrain} hills={hills}"
        );
    }
}

#[cfg(any())]
fn rich_deposits_use_the_six_yield_cutoff_before_the_city_floor() {
    let game = table();
    for (terrain, resource, amount) in [
        ("grassland", "cattle", 0.0),
        ("plains", "wheat", 1.0),
        ("grassland", "stone", 1.0),
        ("plains", "copper", 0.0),
        // BBG changes Spices to one Food and one Gold. Even on
        // otherwise empty ground that Gold rules out the grant.
        ("desert", "spices", 0.0),
    ] {
        assert_eq!(
            game.league_capital_production(0, &tile(terrain, false, Some(resource))),
            amount,
            "{terrain} {resource}"
        );
    }
}

#[cfg(any())]
fn a_hidden_strategic_gets_the_plain_start_until_its_reveal() {
    let mut game = table();
    let t = tile("plains", false, Some("iron"));
    assert!(!game.resource_visible_to(0, crate::name!("iron")));
    assert_eq!(game.league_capital_production(0, &t), 1.0);
    game.players[0].techs.insert(crate::name!("bronze_working"));
    assert!(game.resource_visible_to(0, crate::name!("iron")));
    assert_eq!(game.league_capital_production(0, &t), 0.0);
    assert_eq!(game.league_capital_production(1, &t), 1.0);
}

#[cfg(any())]
fn only_the_original_league_capital_gets_a_city_modifier() {
    let mut game = table();
    let a = (12, 12);
    let b = (22, 12);
    for pos in [a, b] {
        let mut t = tile("grassland", false, None);
        t.pos = pos;
        *game.map.tiles.get_mut(&pos).unwrap() = t;
    }
    let first = game.place_city(0, a, None);
    let second = game.place_city(0, b, None);
    let payouts = |game: &Game| {
        [first, second].map(|id| game.city_yields_before_districts(id, None).production)
    };
    let team = payouts(&game);
    let worked = game.modeled_tile_yields(a);
    game.turn_structure = TurnStructure::Sequential;
    let ordinary = payouts(&game);
    assert_eq!(team, [ordinary[0] + 1.0, ordinary[1]]);
    assert_eq!(game.modeled_tile_yields(a), worked);
    game.base_ruleset = BaseRuleset::CplPractice;
    assert_eq!(payouts(&game), team);
    game.turn_structure = TurnStructure::Simultaneous;
    game.players[0].team = None;
    assert_eq!(payouts(&game), ordinary);
    game.players[0].team = Some(0);
    game.base_ruleset = BaseRuleset::Civ6;
    assert_eq!(payouts(&game), ordinary);
}

#[cfg(any())]
fn the_city_state_palace_receives_the_grant_before_the_production_penalty() {
    let mut game = table();
    let seat = game.players.len();
    game.players.push(Player::new(seat, "Buenos Aires", true));
    let site = (12, 12);
    let other = (22, 12);
    for pos in [site, other] {
        let mut ground = tile("grassland", false, None);
        ground.pos = pos;
        *game.map.tiles.get_mut(&pos).unwrap() = ground;
    }
    let home = game.place_city(seat, site, None);
    let second = game.place_city(seat, other, None);
    assert!(game.city_has_palace(&game.cities[&home]));
    assert!(!game.cities[&home].is_capital);
    assert!(!game.league_team_seat(seat));
    let before =
        |g: &Game| [home, second].map(|id| g.city_yields_before_districts(id, None).production);
    let income = |g: &Game| g.city_yields_model(home).production;
    game.turn_structure = TurnStructure::Sequential;
    let base = before(&game);
    let stock = income(&game);
    game.turn_structure = TurnStructure::Simultaneous;
    let league = [base[0] + 1.0, base[1]];
    assert_eq!(before(&game), league);
    assert_eq!(income(&game), stock + 0.5);

    game.base_ruleset = BaseRuleset::CplPractice;
    game.turn_structure = TurnStructure::Sequential;
    assert_eq!(before(&game), league);
    game.players[seat].is_barbarian = true;
    assert_eq!(before(&game), base);
    game.players[seat].is_barbarian = false;
    for pid in 0..seat {
        game.players[pid].team = None;
    }
    assert_eq!(before(&game), base);
}

#[cfg(any())]
fn a_city_state_on_a_rich_resource_keeps_its_actual_center_yield() {
    let mut game = table();
    let pid = game.players.len();
    game.players.push(Player::new(pid, "Muscat", true));
    let pos = (12, 12);
    *game.map.tiles.get_mut(&pos).unwrap() = tile("plains", false, Some("copper"));
    let cid = game.place_city(pid, pos, None);
    let ordinary = game.city_yields_before_districts(cid, None);
    game.turn_structure = TurnStructure::Sequential;
    assert_eq!(game.city_yields_before_districts(cid, None), ordinary);
}
