//! How the percentages on Great Person points combine
//! (`docs/FIDELITY.md`, "Great Person bonuses add up").

use super::*;

fn seat(civ: &str) -> (Game, u32, Vec<Pos>) {
    let mut game = Game::new_full(1, 24, 16, 774_255, 120, 0, false);
    game.players[0].civ = civ.to_string();
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    let city = game.found_city_for(0, game.units[&settler].pos, None);
    let center = game.cities[&city].pos;
    let sites = game.cities[&city]
        .owned_tiles
        .iter()
        .copied()
        .filter(|position| *position != center)
        .collect();
    (game, city, sites)
}

fn district(game: &mut Game, city: u32, at: Pos, name: &str) {
    game.map.tiles.get_mut(&at).unwrap().district = Some(Name::new(name));
    let city = game.cities.get_mut(&city).unwrap();
    city.districts.insert(Name::new(name), at);
}

fn patronage(game: &mut Game, outcome: &str, kind: &str) {
    let expires = game.turn + 30;
    game.active_congress_effects
        .push(crate::game::CongressEffect {
            resolution: "patronage".to_string(),
            outcome: outcome.to_string(),
            target: kind.to_string(),
            expires,
        });
}

fn earns(game: &Game, kind: &str) -> f64 {
    let points = game.great_person_points_per_turn(0);
    points.get(kind).copied().unwrap_or(0.0)
}

/// 249 of 249 logged readings under both were 2.15 times the points, none 2.3.
#[cfg(any())]
fn a_patronage_resolution_adds_to_classical_republic() {
    let (mut game, city, sites) = seat("Rome");
    district(&mut game, city, sites[0], "campus");
    let plain = earns(&game, "scientist");
    assert!(plain > 0.0);
    game.players[0].government = Some("classical_republic".to_string());
    assert!((earns(&game, "scientist") - 1.15 * plain).abs() < 1e-9);
    patronage(&mut game, "A", "scientist");
    assert!((earns(&game, "scientist") - 2.15 * plain).abs() < 1e-9);
    game.players[0].government = None;
    assert_eq!(earns(&game, "scientist"), 2.0 * plain);

    game.active_congress_effects.clear();
    patronage(&mut game, "B", "scientist");
    assert_eq!(earns(&game, "scientist"), 0.0);
}

/// Kongo's +50% was 2.5 times the points with the resolution, not 3.
#[cfg(any())]
fn a_patronage_resolution_adds_to_a_leaders_own_percentage() {
    let (mut game, city, sites) = seat("Kongo");
    district(&mut game, city, sites[0], "commercial_hub");
    let own = earns(&game, "merchant");
    assert!(own > 0.0);
    patronage(&mut game, "A", "merchant");
    assert!((earns(&game, "merchant") - own / 1.5 * 2.5).abs() < 1e-9);
}

/// Collectivism halves what the cities earn, not what the empire's cards add.
#[cfg(any())]
fn collectivism_is_a_percentage_of_each_citys_own_points() {
    let (mut game, city, sites) = seat("Rome");
    district(&mut game, city, sites[0], "campus");
    let own = earns(&game, "scientist");
    game.players[0].policies = [crate::name!("inspiration")].into_iter().collect();
    let card = earns(&game, "scientist") - own;
    assert!(card > 0.0);
    game.players[0]
        .policies
        .insert(crate::name!("collectivism"));
    assert_eq!(earns(&game, "scientist"), 0.5 * own + card);
}
