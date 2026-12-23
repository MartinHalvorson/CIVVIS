use super::super::diplo_statue_harbor::tests::coastal_empire;
use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use crate::rules::Yields;

/// Our four coastal cities one civic short of Civil Engineering, with the
/// Statue's Harbor standing in the returned city.
fn board() -> (Game, u32) {
    let (mut game, ranked) = coastal_empire();
    let civic = crate::name!("civil_engineering");
    for name in game.rules.civic_ancestors["civil_engineering"].clone() {
        game.players[0].civics.insert(Name::new(&name));
    }
    let (cid, harbor, pos) = ranked
        .iter()
        .find_map(
            |cid| match AdvancedAi::statue_harbor_site(&game, 0, *cid)? {
                (Item::District { district, pos }, _) => Some((*cid, district, pos)),
                _ => None,
            },
        )
        .expect("fixture: a city can build the Statue's Harbor");
    game.map.tiles.get_mut(&pos).unwrap().district = Some(harbor);
    game.cities
        .get_mut(&cid)
        .unwrap()
        .districts
        .insert(harbor, pos);
    // All of the civic but one point is paid.
    game.players[0].civic = Some(civic.as_str().to_string());
    game.players[0].civic_progress = game.civic_cost("civil_engineering") - 1.0;
    (game, cid)
}

fn seat(early: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    ai.enable_diplo_seat_wonder_claim();
    ai.enable_statue_city_starts_the_routes();
    if early {
        ai.enable_statue_routes_start_early();
    }
    ai
}

#[test]
fn statue_routes_start_early_is_opt_in() {
    opt_in_off_in_both_controllers("statue-routes-start-early", |ai| {
        ai.statue_routes_start_early
    });
}

#[test]
fn the_harbor_city_calls_the_traders_before_the_build() {
    let (game, cid) = board();
    assert_eq!(seat(false).points_wonder_at_head(&game, 0, cid), None);
    let ai = seat(true);
    let item = ai.points_wonder_at_head(&game, 0, cid);
    assert!(
        matches!(&item, Some(Item::Wonder { wonder, .. }) if *wonder == "statue_of_liberty"),
        "{item:?}"
    );
    for other in game.player_city_ids(0) {
        assert_eq!(
            ai.points_wonder_at_head(&game, 0, other).is_some(),
            other == cid,
            "only the Statue's city"
        );
    }
    let route = Yields {
        production: 4.0,
        ..Default::default()
    };
    assert!(ai.points_wonder_route_premium(&game, 0, Some(cid), route) > 0.0);
    assert_eq!(
        seat(false).points_wonder_route_premium(&game, 0, Some(cid), route),
        0.0
    );
}

#[test]
fn it_waits_for_the_civic_to_be_near_and_stops_once_it_is_adopted() {
    let ai = seat(true);
    let (mut game, cid) = board();
    assert_eq!(
        ai.statue_city_to_be(&game, 0).map(|(city, _)| city),
        Some(cid)
    );

    // A civic far past what our Culture pays in twenty turns.
    let mut far = game.clone();
    far.players[0].civic_progress = 0.0;
    let culture: f64 = far
        .player_city_ids(0)
        .iter()
        .map(|cid| far.city_yields(*cid).culture)
        .sum();
    let window = f64::from(far.standard_duration(EARLY_ROUTES_STANDARD_TURNS));
    assert!(
        far.civic_cost("civil_engineering") > culture * window,
        "fixture: the civic is far"
    );
    assert_eq!(ai.statue_city_to_be(&far, 0), None);

    game.players[0]
        .civics
        .insert(crate::name!("civil_engineering"));
    assert_eq!(ai.statue_city_to_be(&game, 0), None);
}

#[test]
fn no_routes_move_for_a_statue_out_of_reach() {
    let ai = seat(true);
    let (game, cid) = board();

    let mut disabled = game.clone();
    disabled.victory_conditions.diplomatic = false;
    assert_eq!(ai.points_wonder_at_head(&disabled, 0, cid), None);

    let mut built = game.clone();
    let pos = built.cities[&cid].pos;
    built
        .cities
        .get_mut(&cid)
        .unwrap()
        .wonders
        .insert(crate::name!("statue_of_liberty"), pos);
    assert_eq!(ai.statue_city_to_be(&built, 0), None);

    let mut inland = game;
    inland
        .cities
        .get_mut(&cid)
        .unwrap()
        .districts
        .remove(&crate::name!("harbor"));
    assert_eq!(ai.statue_city_to_be(&inland, 0), None);
}
