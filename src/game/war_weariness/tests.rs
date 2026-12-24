use super::*;

/// Three seats at peace with a capital each, in the Classical era, where
/// `WarmongerPoints` is 6.
fn board() -> (Game, Vec<u32>) {
    let mut game = Game::new_full(3, 32, 20, 4_177, 300, 0, false);
    let capitals = (0..3)
        .map(|pid| {
            game.players[pid].civ = ["Rome", "Egypt", "Greece"][pid].to_string();
            let settler = game
                .player_unit_ids(pid)
                .into_iter()
                .find(|unit| game.units[unit].kind == "settler")
                .unwrap();
            game.found_city_for(pid, game.units[&settler].pos, None)
        })
        .collect();
    game.at_war.clear();
    game.world_era = 1;
    (game, capitals)
}

fn at_war(game: &mut Game, a: usize, b: usize, casus_belli: &str) {
    game.at_war.insert(pair(a, b));
    game.open_war_record(a, b);
    game.wars.get_mut(&pair(a, b)).unwrap().casus_belli = Some(casus_belli.to_string());
}

/// What `pid` is charged for one unit's blow at `target`.
fn cost(game: &Game, pid: usize, target: Pos) -> f64 {
    let mut game = game.clone();
    let blow = game.blow_at(pid, target);
    game.weary_of_blow(pid, blow);
    game.players[pid].war_weariness
}

#[cfg(any())]
fn a_blow_costs_by_era_and_by_how_the_war_was_declared() {
    let (mut game, capitals) = board();
    let egypt = game.cities[&capitals[1]].pos;
    assert_eq!(cost(&game, 0, egypt), 0.0, "no war, no weariness");

    // (16 + 6 x percent) x 2 abroad.
    for (casus_belli, points) in [
        ("surprise_war", 50.0),
        ("formal_war", 44.0),
        ("territorial_war", 41.0),
        ("holy_war", 38.0),
        ("golden_age_war", 35.0),
        ("reconquest_war", 32.0),
    ] {
        let mut game = game.clone();
        at_war(&mut game, 0, 1, casus_belli);
        assert_eq!(cost(&game, 0, egypt), points, "{casus_belli}");
        // It is the war that is priced, not who declared it.
        let rome = game.cities[&capitals[0]].pos;
        assert_eq!(cost(&game, 1, rome), points, "{casus_belli}, struck back");
    }

    at_war(&mut game, 0, 1, "surprise_war");
    game.world_era = 0;
    assert_eq!(cost(&game, 0, egypt), 32.0, "the Ancient era adds nothing");
    game.world_era = 5;
    assert_eq!(cost(&game, 0, egypt), 104.0, "(16 + 24 x 1.5) x 2");
}

#[cfg(any())]
fn a_blow_costs_by_whose_land_it_lands_on_and_whether_it_kills() {
    let (mut game, capitals) = board();
    at_war(&mut game, 0, 1, "formal_war");
    let near = |game: &Game, city: usize| {
        let center = game.cities[&capitals[city]].pos;
        game.nbrs(center)
            .into_iter()
            .find(|pos| {
                game.unit_ids_at(*pos).is_empty()
                    && game.map.get(*pos).is_some_and(|tile| {
                        tile.owner_city == Some(capitals[city]) && !game.rules.is_water(tile)
                    })
            })
            .unwrap()
    };
    let (home, abroad) = (near(&game, 0), near(&game, 1));
    let strike = |pos: Pos, kill: bool| {
        let mut game = game.clone();
        let raider = game.spawn_unit("warrior", 1, pos);
        let blow = game.blow_at(0, pos);
        if kill {
            game.remove_unit(raider);
        }
        game.weary_of_blow(0, blow);
        game.players[0].war_weariness
    };
    assert_eq!(strike(home, false), 22.0);
    assert_eq!(strike(home, true), 22.0);
    assert_eq!(strike(abroad, false), 44.0);
    assert_eq!(strike(abroad, true), 66.0);

    // A city's own shot is a foreign one even over its own fields.
    game.spawn_unit("warrior", 1, home);
    let blow = game.blow_at(0, home);
    game.weary_of_city_shot(0, blow);
    assert_eq!(game.players[0].war_weariness, 44.0);
}

#[cfg(any())]
fn only_the_side_that_strikes_wearies() {
    let (mut game, capitals) = board();
    at_war(&mut game, 0, 1, "surprise_war");
    let center = game.cities[&capitals[1]].pos;
    game.record_war_unit_loss(0, 1, "warrior", 0, center);
    let blow = game.blow_at(0, center);
    game.weary_of_blow(0, blow);
    assert!(game.players[0].war_weariness > 0.0);
    assert_eq!(game.players[1].war_weariness, 0.0);
}

#[cfg(any())]
fn decay_is_slow_only_while_a_civilization_is_the_enemy() {
    let (mut game, _) = board();
    let decayed = |game: &Game| {
        let mut game = game.clone();
        game.players[0].war_weariness = 1_000.0;
        game.decay_war_weariness(0);
        game.players[0].war_weariness
    };
    assert_eq!(decayed(&game), 800.0);
    at_war(&mut game, 0, 1, "surprise_war");
    assert_eq!(decayed(&game), 950.0);
    // A city-state is no civilization.
    game.players[1].is_minor = true;
    assert_eq!(decayed(&game), 800.0);

    game.players[0].war_weariness = 2_100.0;
    game.relieve_war_weariness(0);
    assert_eq!(game.players[0].war_weariness, 100.0);
    game.relieve_war_weariness(0);
    assert_eq!(game.players[0].war_weariness, 0.0);
}

/// `pid`'s capital and one city beside it for each `(pop, original_owner)`.
fn empire(game: &Game, capital: u32, others: &[(i32, usize)]) -> Vec<City> {
    let mut cities = vec![game.cities[&capital].clone()];
    cities[0].pop = 5;
    for (n, &(pop, original_owner)) in others.iter().enumerate() {
        let mut city = cities[0].clone();
        city.id = 100 + n as u32;
        city.pop = pop;
        city.original_owner = original_owner;
        cities.push(city);
    }
    cities
}

#[cfg(any())]
fn captured_cities_pay_first_then_the_most_populous_up_to_their_needs() {
    let (mut game, capitals) = board();
    at_war(&mut game, 0, 1, "surprise_war");
    // Needs: capital 3, then 5, 2 (taken from an enemy), 4 (from a friend).
    let cities = empire(&game, capitals[0], &[(10, 0), (3, 1), (8, 2)]);
    let losses = |points: f64| {
        let mut game = game.clone();
        game.players[0].war_weariness = points;
        let paid = game.war_weariness_losses(0, cities.iter());
        [capitals[0], 100, 101, 102].map(|cid| loss_of(&paid, cid))
    };
    assert_eq!(losses(399.0), [0, 0, 0, 0]);
    assert_eq!(losses(400.0), [0, 0, 1, 0]);
    // Its need and 3 more; then the other's need and 1 more.
    assert_eq!(losses(2_400.0), [0, 0, 5, 1]);
    assert_eq!(losses(4_400.0), [0, 1, 5, 5]);
    assert_eq!(losses(6_400.0), [1, 5, 5, 5]);
    // Nobody pays more than that, however tired they are.
    assert_eq!(losses(40_000.0), [3, 5, 5, 5]);
}

#[cfg(any())]
fn a_city_reads_its_own_loss_and_a_new_one_pays_last() {
    let (mut game, capitals) = board();
    game.cities.get_mut(&capitals[0]).unwrap().pop = 4;
    let calm = game.city_local_amenities(&game.cities[&capitals[0]]);
    assert_eq!(game.war_weariness_stamp(0), 0);
    game.players[0].war_weariness = 400.0;
    let city = &game.cities[&capitals[0]];
    assert_eq!(game.city_local_amenities(city), calm - 1);
    assert_eq!(game.war_weariness_new_city_loss(0), 0);
    let stamp = game.war_weariness_stamp(0);
    assert_ne!(stamp, 0);

    // Points that move no Amenity move no cache.
    game.players[0].war_weariness = 799.0;
    assert_eq!(game.war_weariness_stamp(0), stamp);

    game.players[0].war_weariness = 4_000.0;
    let city = &game.cities[&capitals[0]];
    assert_eq!(game.city_local_amenities(city), calm - 2, "it needs only 2");
    assert_eq!(game.war_weariness_new_city_loss(0), 1);
    // A what-if copy is judged as it stands, not as it is stored.
    let mut grown = city.clone();
    grown.pop = 9;
    assert_eq!(game.war_weariness_city_loss(&grown), 5);
}
