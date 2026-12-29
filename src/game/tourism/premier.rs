//! The effects of the private Premier victory settings on a live simulation.
use super::*;

fn gallery() -> (Game, u32) {
    let mut game = Game::new_with(GameOptions {
        base_ruleset: BaseRuleset::CplPractice,
        ..GameOptions::new(2, 24, 16, 91_804, 200, 0)
    });
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|id| game.units[id].kind == "settler")
        .unwrap();
    let city = game.found_city_for(0, game.units[&settler].pos, None);
    game.remove_unit(settler);
    let built = game.cities.get_mut(&city).unwrap();
    let square = built.owned_tiles[1];
    built
        .districts
        .insert(crate::name!("theater_square"), square);
    built
        .buildings
        .extend([crate::name!("amphitheater"), crate::name!("art_museum")]);
    (game, city)
}

#[cfg(any())]
fn the_premier_targets_do_not_change_an_ordinary_game() {
    let (game, _) = gallery();
    let p = &game.rules.parameters;
    assert_eq!(p.tourism_tourism_to_move_citizen, 150.0);
    assert_eq!(p.world_congress["world_leader"].from_era, Some(2));
    assert_eq!(game.rules.civics["future_civic"].cost, 5250.0);
    assert_eq!(p.tourism_base_from_wonder, 5.0);
    assert_eq!(p.moon_landing_culture_multiplier, 5.0);
    let ordinary = Rules::base(BaseRuleset::default());
    let p = &ordinary.parameters;
    assert_eq!(p.tourism_tourism_to_move_citizen, 200.0);
    assert_eq!(p.world_congress["world_leader"].from_era, Some(5));
    assert_eq!(ordinary.civics["future_civic"].cost, 3500.0);
    assert_eq!(p.great_work_art_lock_time, 10);
    assert_eq!(p.tourism_base_from_wonder, 2.0);
    assert_eq!(p.moon_landing_culture_multiplier, 10.0);
    assert!(p.great_work_rates.is_none());
}

#[cfg(any())]
fn writing_can_pay_more_culture_than_tourism_and_both_unlocked_bonuses_count() {
    let (mut game, city) = gallery();
    let before = game.city_yields(city).culture;
    game.grant_great_work(0, "writing", 3, "Rumi");
    assert!(!game.players[0].great_work_pieces[0].doubles_tourism);
    assert_eq!(game.city_yields(city).culture, before + 3.0);
    assert_eq!(game.great_work_tourism(0, "writing"), 2.0);
    assert_eq!(game.great_work_receive_value(0, "writing"), 178.0);
    game.players[0].techs.insert(crate::name!("printing"));
    assert_eq!(game.great_work_tourism(0, "writing"), 4.0);
    game.players[0].civics.insert(crate::name!("opera_ballet"));
    assert_eq!(game.great_work_tourism(0, "writing"), 6.0);
    game.players[0].techs.insert(crate::name!("computers"));
    assert_eq!(game.tree_effect(0, "tourism_pct"), 50.0);
    game.players[0]
        .civics
        .insert(crate::name!("environmentalism"));
    game.players[0]
        .civics
        .insert(crate::name!("cultural_hegemony"));
    assert_eq!(game.tree_effect(0, "tourism_pct"), 100.0);
}

#[cfg(any())]
fn steam_power_and_a_two_turn_art_lock_apply_to_all_artists() {
    let (mut game, city) = gallery();
    for _ in 0..3 {
        game.grant_great_work(0, "art", 5, "Wassily Kandinsky");
    }
    let pieces = game.players[0].great_work_pieces.clone();
    let repeated = game.great_work_extras(0, city, &pieces);
    assert_eq!(
        (repeated.culture, repeated.tourism, repeated.themed),
        (0.0, 0.0, 0)
    );
    assert!(!game.great_work_may_move(&pieces[0]));
    game.turn += 1;
    assert!(!game.great_work_may_move(&pieces[0]));
    game.turn += 1;
    assert!(game.great_work_may_move(&pieces[0]));
    assert_eq!(game.great_work_tourism(0, "art"), 4.0);
    game.players[0].techs.insert(crate::name!("steam_power"));
    for kind in ["art", "religious_art"] {
        assert_eq!(game.great_work_tourism(0, kind), 6.0);
    }
    assert_eq!(game.great_work_tourism(0, "music"), 8.0);
    assert_eq!(game.great_work_tourism(0, "artifact"), 8.0);
    assert_eq!(game.great_work_tourism(0, "relic"), 4.0);
}

#[cfg(any())]
fn a_theme_adds_one_set_of_printed_values() {
    let (mut game, city) = gallery();
    for artist in ["Donatello", "Edmonia Lewis", "Boris Orlovsky"] {
        game.grant_great_work(0, "art", 5, artist);
    }
    let art = game.great_work_extras(0, city, &game.players[0].great_work_pieces);
    assert_eq!((art.themed, art.culture, art.tourism), (1, 12.0, 12.0));
    game.cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .push(crate::name!("archaeological_museum"));
    let pieces = ["A", "B", "C"].map(|name| GreatWorkPiece::new("artifact", 3, name, 0));
    let artifacts = game.great_work_extras(0, city, &pieces);
    assert_eq!(
        (artifacts.themed, artifacts.culture, artifacts.tourism),
        (1, 18.0, 24.0)
    );
}

#[cfg(any())]
fn a_premier_wonder_pays_five_and_the_moon_pays_five_turns_of_science() {
    let (mut game, city) = gallery();
    let ring = game.nbrs(game.cities[&city].pos);
    game.cities
        .get_mut(&city)
        .unwrap()
        .wonders
        .insert(crate::name!("oracle"), ring[1]);
    assert_eq!(game.tourism_by_tile(0)[&ring[1]], 5.0);
    assert_eq!(game.tourism_per_visitor(), 300.0);
    game.cities
        .get_mut(&city)
        .unwrap()
        .districts
        .insert(crate::name!("spaceport"), ring[2]);
    let project = Item::Project {
        project: crate::name!("launch_moon_landing"),
    };
    let culture = |g: &Game| g.players[0].civic_progress + g.players[0].civic_overflow;
    let before = culture(&game);
    let science = game.city_yields(city).science;
    assert!(science > 0.0 && game.complete_item(0, city, &project));
    assert!((culture(&game) - before - 5.0 * science).abs() < 1e-9);
}
