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

/// What `pid` holds against `foe`.
fn held(game: &Game, pid: usize, foe: usize) -> f64 {
    let accounts = &game.players[pid].war_weariness_by_enemy;
    accounts.get(&foe).copied().unwrap_or(0.0)
}

/// Puts `pid`'s account of the war with `foe` at nothing, strikes `target`, and
/// tells what the side struck holds against it. `dies`: the unit there does.
fn cost_of_being_struck(game: &Game, pid: usize, target: Pos, dies: bool) -> f64 {
    let mut game = game.clone();
    let blow = game.blow_at(pid, target);
    let foe = blow.unwrap().foe;
    if dies {
        for uid in game.unit_ids_at(target).to_vec() {
            game.remove_unit(uid);
        }
    }
    game.weary_of_being_struck(pid, blow);
    held(&game, foe, pid)
}

/// What `pid` is charged, all enemies together, for a blow at `target` by a
/// unit that lives through it.
fn cost(game: &Game, pid: usize, target: Pos) -> f64 {
    let mut game = game.clone();
    let blow = game.blow_at(pid, target);
    let attacker = game.player_unit_ids(pid)[0];
    game.weary_of_blow(pid, attacker, blow);
    let accounts = &game.players[pid].war_weariness_by_enemy;
    accounts.values().sum()
}

#[cfg(any())]
fn a_blow_costs_by_era_and_by_how_the_war_was_declared() {
    let (mut game, capitals) = board();
    let egypt = game.cities[&capitals[1]].pos;
    assert_eq!(cost(&game, 0, egypt), 0.0, "no war, no weariness");

    // (16 + 6 x percent, cut to a whole number) x 2 abroad.
    for (casus_belli, points) in [
        ("surprise_war", 50.0),
        ("formal_war", 44.0),
        ("territorial_war", 40.0),
        ("holy_war", 38.0),
        ("golden_age_war", 34.0),
        ("reconquest_war", 32.0),
    ] {
        let mut game = game.clone();
        at_war(&mut game, 0, 1, casus_belli);
        assert_eq!(cost(&game, 0, egypt), points, "{casus_belli}");
        // It is the war that is priced, not who declared it.
        let rome = game.cities[&capitals[0]].pos;
        assert_eq!(cost(&game, 1, rome), points, "{casus_belli}, struck back");
    }

    // `TRAIT_FALLBABYLON_WARMONGER_MAX`: Cyrus tires of it as of a Formal War.
    let mut persia = game.clone();
    persia.players[0].civ = "Persia".to_string();
    at_war(&mut persia, 0, 1, "surprise_war");
    assert_eq!(cost(&persia, 0, egypt), 44.0);

    at_war(&mut game, 0, 1, "surprise_war");
    game.world_era = 0;
    assert_eq!(cost(&game, 0, egypt), 32.0, "the Ancient era adds nothing");
    game.world_era = 5;
    assert_eq!(cost(&game, 0, egypt), 104.0, "(16 + 24 x 1.5) x 2");
}

#[cfg(any())]
fn a_blow_costs_by_whose_land_it_lands_on_and_whether_the_attacker_dies() {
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
    let strike = |pos: Pos, defender_dies: bool, attacker_dies: bool| {
        let mut game = game.clone();
        let raider = game.spawn_unit("warrior", 1, pos);
        let attacker = game.player_unit_ids(0)[0];
        let blow = game.blow_at(0, pos);
        for (uid, dies) in [(raider, defender_dies), (attacker, attacker_dies)] {
            if dies {
                game.remove_unit(uid);
            }
        }
        game.weary_of_blow(0, attacker, blow);
        held(&game, 0, 1)
    };
    // 22 for the place: 1 at home, 2 abroad, and 3 more for the attacker lost.
    assert_eq!(strike(home, false, false), 22.0);
    assert_eq!(strike(home, true, false), 22.0);
    assert_eq!(strike(home, false, true), 88.0);
    assert_eq!(strike(abroad, false, false), 44.0);
    assert_eq!(strike(abroad, true, false), 44.0);
    assert_eq!(strike(abroad, false, true), 110.0);

    // A city's own shot is a foreign one even over its own fields.
    game.spawn_unit("warrior", 1, home);
    let blow = game.blow_at(0, home);
    game.weary_of_city_shot(0, blow);
    assert_eq!(held(&game, 0, 1), 44.0);
}

/// `civvis-t12-20261222T152134Z`: from turn 133 we were the target of a Military
/// Emergency, struck little and were struck 2 or 3 times a turn, and our cities went
/// from 0 to 6 Amenities lost by turn 155. 16 for every blow taken at home gives it.
#[cfg(any())]
fn being_struck_wearies_in_a_war_at_no_percent() {
    let (mut game, capitals) = board();
    game.world_era = 5;
    let egypt = game.cities[&capitals[1]].pos;
    let field = |game: &Game, city: usize| {
        let center = game.cities[&capitals[city]].pos;
        let free = |pos: &Pos| {
            game.unit_ids_at(*pos).is_empty()
                && game.map.get(*pos).is_some_and(|tile| {
                    tile.owner_city == Some(capitals[city]) && !game.rules.is_water(tile)
                })
        };
        game.nbrs(center).into_iter().find(free).unwrap()
    };
    let (home, abroad) = (field(&game, 1), field(&game, 0));
    for pos in [home, abroad] {
        game.spawn_unit("warrior", 1, pos);
    }
    for (casus_belli, wearies) in [
        ("surprise_war", false),
        ("golden_age_war", false),
        ("protectorate_war", true),
        ("liberation_war", true),
        ("reconquest_war", true),
        ("emergency_war", true),
    ] {
        let mut game = game.clone();
        at_war(&mut game, 0, 1, casus_belli);
        let struck = |pos: Pos, dies: bool| cost_of_being_struck(&game, 0, pos, dies);
        let points = |points: f64| if wearies { points } else { 0.0 };
        assert_eq!(struck(home, false), points(16.0), "{casus_belli}");
        assert_eq!(struck(home, true), points(64.0), "{casus_belli}");
        assert_eq!(struck(abroad, false), points(32.0), "{casus_belli}");
        assert_eq!(struck(abroad, true), points(80.0), "{casus_belli}");
        // A city is no unit, and none of its people die of it.
        assert_eq!(struck(egypt, false), points(32.0), "{casus_belli}");
        // Who strikes pays the flat 16 as well.
        if wearies {
            assert_eq!(cost(&game, 0, egypt), 32.0, "{casus_belli}");
        }
    }
}

/// Whoever a Defensive Pact brings in fights a war of its own kind, at 0 percent.
#[cfg(any())]
fn a_war_joined_by_a_pact_is_not_the_one_that_was_declared() {
    let (mut game, capitals) = board();
    let greece = game.cities[&capitals[2]].pos;
    at_war(&mut game, 0, 2, "surprise_war");
    let declared = |game: &mut Game, declarer: usize, target: usize| {
        let war = game.wars.get_mut(&pair(0, 2)).unwrap();
        (war.declarer, war.target) = (declarer, target);
    };
    declared(&mut game, 0, 2);
    assert_eq!(cost(&game, 0, greece), 50.0);
    declared(&mut game, 0, 1);
    assert_eq!(cost(&game, 0, greece), 32.0);
}

/// A Joint War is declared by both who signed it. An ally of its target is
/// brought in by the pact.
#[cfg(any())]
fn both_who_sign_a_joint_war_declared_it() {
    let (mut game, _) = board();
    at_war(&mut game, 1, 2, "joint_war");
    let war = game.wars.get_mut(&pair(1, 2)).unwrap();
    (war.declarer, war.target) = (0, 2);
    assert_eq!(war.declared_between(1, 2), None);
    war.joint_war_until = Some(30);
    assert_eq!(war.declared_between(1, 2), Some("joint_war"));
}

/// 12 for a nuclear strike: 10 (`PER_WMD_LAUNCHED`) on top of a blow abroad.
#[cfg(any())]
fn a_nuclear_strike_weighs_twelve() {
    let (mut game, capitals) = board();
    at_war(&mut game, 0, 1, "formal_war");
    let blow = game.blow_at(0, game.cities[&capitals[1]].pos);
    game.weary_of_launch(0, blow);
    assert_eq!(held(&game, 0, 1), 264.0);
}

/// Percentages of both sides are added up and not multiplied, and Defense of the
/// Motherland works on an ally's land too.
#[cfg(any())]
fn percentages_are_added_up() {
    let (mut game, capitals) = board();
    at_war(&mut game, 0, 1, "formal_war");
    let egypt = game.cities[&capitals[1]].pos;
    game.players[1].civ = "India".to_string();
    assert_eq!(cost(&game, 0, egypt), 88.0);
    game.players[0].policies.insert(crate::name!("propaganda"));
    let share = game.war_weariness_multiplier(0, false);
    assert!(share < 1.0);
    assert_eq!(cost(&game, 0, egypt), (44.0 * (1.0 + share)).floor());

    // Alexander's 100 less is a part of the sum: 0 against others, 1 x against Gandhi.
    game.players[0].policies.clear();
    game.players[0].civ = "Macedon".to_string();
    assert_eq!(cost(&game, 0, egypt), 44.0);
    game.players[1].civ = "Egypt".to_string();
    assert_eq!(cost(&game, 0, egypt), 0.0);
}

#[cfg(any())]
fn only_the_side_that_strikes_wearies_and_only_of_a_civilization() {
    let (mut game, capitals) = board();
    at_war(&mut game, 0, 1, "surprise_war");
    let center = game.cities[&capitals[1]].pos;
    game.record_war_unit_loss(0, 1, "warrior", 0, center);
    assert!(cost(&game, 0, center) > 0.0);
    let blow = game.blow_at(0, center);
    let attacker = game.player_unit_ids(0)[0];
    game.weary_of_blow(0, attacker, blow);
    assert!(game.players[1].war_weariness_by_enemy.is_empty());

    // Nobody tires of a city-state, nor of the Free Cities.
    for free in [false, true] {
        let mut game = game.clone();
        game.players[0].war_weariness_by_enemy = CowMap::new();
        game.players[1].is_minor = !free;
        game.players[1].is_free_city = free;
        assert!(game.blow_at(0, center).is_some());
        assert_eq!(cost(&game, 0, center), 0.0, "Free Cities: {free}");
    }
}

#[cfg(any())]
fn each_enemy_decays_and_is_forgiven_on_its_own_account() {
    let (mut game, _) = board();
    at_war(&mut game, 0, 1, "surprise_war");
    for foe in [1, 2] {
        game.add_war_weariness(0, foe, 2_100.0);
    }
    // At war with the first alone, the second fades four times as fast.
    game.decay_war_weariness(0);
    assert_eq!([held(&game, 0, 1), held(&game, 0, 2)], [2_050.0, 1_900.0]);

    // A treaty with the first leaves the second as it was.
    game.relieve_war_weariness(0, 1);
    assert_eq!([held(&game, 0, 1), held(&game, 0, 2)], [50.0, 1_900.0]);
    game.at_war.clear();
    game.decay_war_weariness(0);
    assert_eq!([held(&game, 0, 1), held(&game, 0, 2)], [0.0, 1_700.0]);
    assert_eq!(game.players[0].war_weariness_by_enemy.len(), 1);
}

#[cfg(any())]
fn peace_between_two_leaves_a_third_enemy_unforgiven() {
    let (mut game, _) = board();
    for foe in [1, 2] {
        at_war(&mut game, 0, foe, "surprise_war");
        game.add_war_weariness(0, foe, 2_400.0);
        game.add_war_weariness(foe, 0, 2_400.0);
    }
    game.conclude_peace(0, 1, Vec::new());
    assert_eq!([held(&game, 0, 1), held(&game, 1, 0)], [400.0, 400.0]);
    assert_eq!([held(&game, 0, 2), held(&game, 2, 0)], [2_400.0, 2_400.0]);
}

#[cfg(any())]
fn amenities_are_lost_enemy_by_enemy() {
    let (mut game, _) = board();
    // 798 points in all, but no 400 against either.
    for foe in [1, 2] {
        game.add_war_weariness(0, foe, 399.0);
    }
    assert_eq!(game.war_weariness_amenity_loss(0), 0);
    game.add_war_weariness(0, 1, 1.0);
    assert_eq!(game.war_weariness_amenity_loss(0), 1);
    game.add_war_weariness(0, 2, 401.0);
    assert_eq!(game.war_weariness_amenity_loss(0), 3);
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
        game.add_war_weariness(0, 1, points);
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

/// Amenities lost to weariness went from 16 to 0, 14 to 0 and 13 to 4 on the turns
/// the last city of an enemy civilization fell, in 12 of 12 logged cases.
#[cfg(any())]
fn an_enemy_that_is_gone_wearies_nobody() {
    let (mut game, capitals) = board();
    at_war(&mut game, 0, 1, "surprise_war");
    at_war(&mut game, 0, 2, "surprise_war");
    game.add_war_weariness(0, 1, 2_400.0);
    game.add_war_weariness(0, 2, 2_800.0);
    assert_eq!(game.war_weariness_amenity_loss(0), 13);
    game.players[1].alive = false;
    assert_eq!(game.war_weariness_amenity_loss(0), 7);
    // Mohenjo-Daro lost one more than it needed, not three, though we had been at
    // war with whoever founded it when it fell.
    let cities = empire(&game, capitals[0], &[(11, 1)]);
    let paid = game.war_weariness_losses(0, cities.iter());
    assert_eq!(paid, [(100, 7)]);
    game.add_war_weariness(0, 2, 400.0);
    let paid = game.war_weariness_losses(0, cities.iter());
    assert_eq!(paid, [(100, 7), (capitals[0], 1)]);
}

/// Adigrat, taken from an enemy, needed 8 Amenities and lost 3 while cities of our
/// own lost the rest: the other war was with somebody else.
#[cfg(any())]
fn a_captured_city_pays_first_for_the_war_with_its_first_owner() {
    let (mut game, capitals) = board();
    at_war(&mut game, 0, 1, "surprise_war");
    at_war(&mut game, 0, 2, "surprise_war");
    game.add_war_weariness(0, 1, 1_200.0);
    game.add_war_weariness(0, 2, 2_800.0);
    let cities = empire(&game, capitals[0], &[(10, 0), (16, 1)]);
    let paid = game.war_weariness_losses(0, cities.iter());
    assert_eq!(paid, [(101, 3), (100, 5), (capitals[0], 2)]);
}

#[cfg(any())]
fn a_live_games_report_is_paid_by_the_cities_it_names() {
    let (mut game, capitals) = board();
    at_war(&mut game, 0, 1, "surprise_war");
    let city = capitals[0];
    game.observe_war_weariness(0, &[(city, 2)]);
    assert_eq!(held(&game, 0, 1), 1_000.0);
    game.cities.get_mut(&city).unwrap().original_owner = 2;
    game.observe_war_weariness(0, &[(city, 2)]);
    assert_eq!([held(&game, 0, 1), held(&game, 0, 2)], [0.0, 1_000.0]);
    assert_eq!(game.war_weariness_city_loss(&game.cities[&city]), 2);
    game.observe_war_weariness(0, &[]);
    assert_eq!(game.war_weariness_amenity_loss(0), 0);
}

#[cfg(any())]
fn a_city_reads_its_own_loss_and_a_new_one_pays_last() {
    let (mut game, capitals) = board();
    game.cities.get_mut(&capitals[0]).unwrap().pop = 4;
    let calm = game.city_local_amenities(&game.cities[&capitals[0]]);
    assert_eq!(game.war_weariness_stamp(0), 0);
    game.add_war_weariness(0, 1, 400.0);
    let city = &game.cities[&capitals[0]];
    assert_eq!(game.city_local_amenities(city), calm - 1);
    assert_eq!(game.war_weariness_new_city_loss(0), 0);
    let stamp = game.war_weariness_stamp(0);
    assert_ne!(stamp, 0);

    // Points that move no Amenity move no cache.
    game.add_war_weariness(0, 1, 399.0);
    assert_eq!(game.war_weariness_stamp(0), stamp);

    game.add_war_weariness(0, 1, 3_201.0);
    let city = &game.cities[&capitals[0]];
    assert_eq!(game.city_local_amenities(city), calm - 2, "it needs only 2");
    assert_eq!(game.war_weariness_new_city_loss(0), 1);
    // A what-if copy is judged as it stands, not as it is stored.
    let mut grown = city.clone();
    grown.pop = 9;
    assert_eq!(game.war_weariness_city_loss(&grown), 5);
}
