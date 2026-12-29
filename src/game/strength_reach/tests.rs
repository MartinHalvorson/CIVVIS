use super::*;

const OURS: Pos = (4, 4);
const THEIRS: Pos = (5, 4);
/// Of both sides' tiles, the one beside `THEIRS` only, and beside `OURS` only.
const PAST_THEIRS: Pos = (6, 4);
const BEHIND_OURS: Pos = (3, 4);

/// Two Romes at war on open grassland with nothing standing on it.
fn board() -> Game {
    let mut game = Game::new_full(2, 24, 16, 620_520, 250, 2, false);
    for id in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(id);
    }
    game.map.clear_rivers();
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.improvement = None;
        tile.district = None;
        tile.owner_city = None;
        tile.continent = None;
    }
    for player in game.players.iter_mut().filter(|player| player.is_major()) {
        player.civ = "Rome".into();
        player.government = None;
        player.policies.clear();
        player.techs.clear();
        player.civics.clear();
        player.religion = None;
    }
    game.handicap_exempt.extend([0, 1]);
    game.at_war.insert((0, 1));
    game
}

/// What `change` gives a `kind` of seat 0: `[it strikes, it is struck]`. A unit
/// that can shoot shoots, an aircraft flies.
fn gives(kind: &str, change: impl Fn(&mut Game)) -> [f64; 2] {
    let read = |mut game: Game| {
        let ours = game.spawn_test_unit(kind, 0, OURS);
        let theirs = game.spawn_test_unit("warrior", 1, THEIRS);
        let spec = &game.rules.units[kind];
        let shoots = spec.ranged_strength > 0.0 || spec.bombard_strength > 0.0;
        let strikes = if shoots {
            game.ranged_strike_strengths(ours, theirs, THEIRS)
        } else {
            game.melee_exchange_strengths(ours, theirs)
        };
        let struck = game.melee_exchange_strengths(theirs, ours);
        [strikes.unwrap().0, struck.unwrap().1]
    };
    let plain = read(board());
    let mut changed = board();
    change(&mut changed);
    let changed = read(changed);
    [changed[0] - plain[0], changed[1] - plain[1]]
}

fn hold(game: &mut Game, card: &str) {
    game.players[0].policies = [Name::new(card)].into_iter().collect();
}

/// Gives `tiles` to a city `owner` founds far from the fight.
fn own(game: &mut Game, owner: usize, tiles: &[Pos]) {
    let city = game.found_city_for(owner, (15, 10), None);
    for tile in tiles {
        game.map.tiles.get_mut(tile).unwrap().owner_city = Some(city);
    }
}

#[cfg(any())]
fn a_government_reaches_neither_robots_nor_monks_nor_carriers() {
    for (kind, reached) in [
        ("warrior", 1.0),
        ("machine_gun", 1.0),
        ("artillery", 1.0),
        ("destroyer", 1.0),
        ("bomber", 1.0),
        ("nihang", 1.0),
        ("war_cart", 1.0),
        ("giant_death_robot", 0.0),
        ("warrior_monk", 0.0),
        ("aircraft_carrier", 0.0),
    ] {
        let governed = |government: &str| {
            gives(kind, |game| {
                game.players[0].government = Some(government.to_string())
            })
        };
        assert_eq!(governed("fascism"), [5.0 * reached, 0.0], "{kind}");
        assert_eq!(governed("digital_democracy"), [-3.0 * reached; 2], "{kind}");
        let card = gives(kind, |game| hold(game, "gov_fascism"));
        assert_eq!(card, [5.0 * reached, 0.0], "{kind}");
    }
}

#[cfg(any())]
fn finest_hour_reaches_all_but_the_robot_at_home_and_from_beside_it() {
    for (tiles, bonus) in [
        (vec![OURS, THEIRS], [5.0, 5.0]),
        // A blow struck out of the land has nothing, one from beside it has.
        (vec![OURS], [0.0, 5.0]),
        (vec![BEHIND_OURS], [5.0, 5.0]),
        (vec![PAST_THEIRS], [0.0, 0.0]),
        (vec![], [0.0, 0.0]),
    ] {
        for kind in ["warrior", "machine_gun", "artillery", "bomber"] {
            let given = gives(kind, |game| {
                own(game, 0, &tiles);
                hold(game, "finest_hour");
            });
            assert_eq!(given, bonus, "{kind} {tiles:?}");
        }
    }
    let robot = gives("giant_death_robot", |game| {
        own(game, 0, &[OURS, THEIRS]);
        hold(game, "finest_hour");
    });
    assert_eq!(robot, [0.0; 2]);
}

#[cfg(any())]
fn global_coalition_is_for_our_land_and_that_of_our_city_states() {
    let given = |kind: &str, setup: &dyn Fn(&mut Game)| {
        gives(kind, |game| {
            setup(game);
            hold(game, "future_counter_domination");
        })
    };
    let state_of = |suzerain: Option<usize>| {
        move |game: &mut Game| {
            let state = game
                .players
                .iter()
                .find(|player| player.is_minor)
                .map(|player| player.id)
                .expect("the board seats city-states");
            own(game, state, &[OURS, THEIRS]);
            for pid in [0, 1] {
                game.players[pid].envoys = match suzerain {
                    Some(first) if first == pid => vec![(state, 6)],
                    _ => Vec::new(),
                };
            }
            assert_eq!(game.suzerain_of(state), suzerain);
        }
    };
    let home = |game: &mut Game| own(game, 0, &[OURS, THEIRS]);
    for kind in ["warrior", "machine_gun"] {
        assert_eq!(given(kind, &home), [7.0; 2], "{kind}");
        assert_eq!(given(kind, &state_of(Some(0))), [7.0; 2], "{kind}");
        assert_eq!(given(kind, &state_of(Some(1))), [0.0; 2], "{kind}");
        assert_eq!(given(kind, &state_of(None)), [0.0; 2], "{kind}");
        // Beside the land is outside it.
        let beside = |game: &mut Game| own(game, 0, &[BEHIND_OURS, PAST_THEIRS]);
        assert_eq!(given(kind, &beside), [0.0; 2], "{kind}");
    }
    for kind in ["giant_death_robot", "bomber"] {
        assert_eq!(given(kind, &home), [0.0; 2], "{kind}");
    }
}

#[cfg(any())]
fn cyber_warfare_is_for_neither_aircraft_nor_robots() {
    for (kind, bonus) in [
        ("warrior", 10.0),
        ("machine_gun", 10.0),
        ("bomber", 0.0),
        ("giant_death_robot", 0.0),
    ] {
        let mut game = board();
        let ours = game.spawn_test_unit(kind, 0, OURS);
        let foe = game.spawn_test_unit("modern_armor", 1, THEIRS);
        let read = |game: &Game| {
            let foe = &game.units[&foe];
            [true, false].map(|attacking| game.matchup_bonus(ours, foe, attacking))
        };
        let plain = read(&game);
        hold(&mut game, "cyber_warfare");
        let held = read(&game);
        assert_eq!(
            [held[0] - plain[0], held[1] - plain[1]],
            [bonus; 2],
            "{kind}"
        );
    }
}

#[cfg(any())]
fn taxis_reaches_those_who_shoot_and_robots_but_no_aircraft() {
    for (kind, bonus) in [
        ("warrior", 3.0),
        ("archer", 3.0),
        ("trebuchet", 3.0),
        ("warrior_monk", 3.0),
        ("giant_death_robot", 3.0),
        ("bomber", 0.0),
        ("aircraft_carrier", 0.0),
    ] {
        let given = gives(kind, |game| {
            game.players[0].civ = "Byzantium".into();
            game.players[0].religion = Some("Orthodoxy".to_string());
            let city = game.found_city_for(0, (15, 10), None);
            game.players[0].holy_city = Some(city);
            let city = game.cities.get_mut(&city).unwrap();
            city.pressure.insert("Orthodoxy".to_string(), 1_000.0);
            assert_eq!(game.taxis_holy_city_strength(0), 3.0);
        });
        assert_eq!(given, [bonus; 2], "{kind}");
    }
}

#[cfg(any())]
fn a_leaders_trait_leaves_the_robot_out() {
    let montezuma = |game: &mut Game| {
        game.players[0].civ = "Aztec".into();
        let city = game.found_city_for(0, (15, 10), None);
        let silk = game.nbrs((15, 10))[0];
        let tile = game.map.tiles.get_mut(&silk).unwrap();
        tile.owner_city = Some(city);
        tile.resource = Some(crate::name!("silk"));
        tile.improvement = Some(crate::name!("plantation"));
        assert_eq!(game.empire_luxuries(0), 1);
    };
    let six_sky = |game: &mut Game| {
        game.players[0].civ = "Maya".into();
        game.found_city_for(0, (9, 4), None);
    };
    let philip = |game: &mut Game| {
        game.players[0].civ = "Spain".into();
        for (pid, faith) in [(0, "Catholicism"), (1, "Islam")] {
            game.players[pid].religion = Some(faith.to_string());
        }
    };
    let gorgo = |game: &mut Game| {
        game.players[0].civ = "Greece".into();
        Arc::make_mut(&mut game.observed_leader_types).insert(0, "LEADER_GORGO".to_string());
        hold(game, "raid");
    };
    let barbarossa = |game: &mut Game| {
        game.players[0].civ = "Germany".into();
        game.players[1].is_minor = true;
    };
    type Setup<'a> = &'a dyn Fn(&mut Game);
    type Kinds = &'static [&'static str];
    let rows: [(&str, Setup, [f64; 2], Kinds, Kinds); 5] = [
        (
            "Frederick Barbarossa",
            &barbarossa,
            [7.0, 7.0],
            &["warrior", "archer", "bomber"],
            &["giant_death_robot", "warrior_monk"],
        ),
        (
            "Montezuma",
            &montezuma,
            [1.0, 0.0],
            &["warrior", "archer", "bomber", "aircraft_carrier"],
            &["giant_death_robot", "warrior_monk", "war_cart", "keshig"],
        ),
        (
            "Lady Six Sky",
            &six_sky,
            [5.0, 5.0],
            &["warrior", "bomber", "giant_death_robot"],
            &["warrior_monk", "aircraft_carrier"],
        ),
        (
            "Philip II",
            &philip,
            [5.0, 5.0],
            &["warrior", "bomber"],
            &["giant_death_robot", "warrior_monk", "keshig"],
        ),
        (
            "Gorgo",
            &gorgo,
            [1.0, 1.0],
            &["warrior", "bomber", "keshig"],
            &["giant_death_robot", "warrior_monk", "war_cart"],
        ),
    ];
    for (leader, setup, bonus, reached, left_out) in rows {
        for kind in reached {
            assert_eq!(gives(kind, setup), bonus, "{leader}: {kind}");
        }
        for kind in left_out {
            assert_eq!(gives(kind, setup), [0.0; 2], "{leader}: {kind}");
        }
    }
}

/// `[the aircraft, its target]` when a Bomber of seat 0 strikes a `kind`.
fn air_strike(game: &Game, kind: &str) -> [f64; 2] {
    let mut game = game.clone();
    let bomber = game.spawn_test_unit("bomber", 0, OURS);
    let target = game.spawn_test_unit(kind, 1, THEIRS);
    let (attack, defense) = game
        .ranged_strike_strengths(bomber, target, THEIRS)
        .unwrap();
    [attack, defense]
}

#[cfg(any())]
fn an_air_strike_counts_what_any_other_fight_does() {
    let game = board();
    let printed = |kind: &str| game.rules.units[kind].strength;
    let plain = air_strike(&game, "infantry");
    assert_eq!(plain, [110.0 - 17.0, printed("infantry")]);
    assert_eq!(air_strike(&game, "ironclad"), [110.0, printed("ironclad")]);

    // Terrain and Fortify, for the target.
    let mut hills = game.clone();
    hills.map.tiles.get_mut(&THEIRS).unwrap().hills = true;
    let struck = air_strike(&hills, "infantry");
    assert_eq!([struck[0] - plain[0], struck[1] - plain[1]], [0.0, 3.0]);

    // Wars of Religion, for either.
    let mut faiths = game.clone();
    for (pid, faith) in [(0, "Catholicism"), (1, "Islam")] {
        faiths.players[pid].religion = Some(faith.to_string());
    }
    for (holder, bonus) in [(0, [4.0, 0.0]), (1, [0.0, 4.0])] {
        let mut game = faiths.clone();
        game.players[holder].policies = [crate::name!("wars_of_religion")].into_iter().collect();
        let struck = air_strike(&game, "infantry");
        assert_eq!([struck[0] - plain[0], struck[1] - plain[1]], bonus);
    }
}

#[cfg(any())]
fn a_shield_against_archers_is_none_against_siege_guns() {
    for (kind, promotion, worth) in [
        ("swordsman", "tortoise", 10.0),
        ("knight", "barding", 7.0),
        ("caravel", "reinforced_hull", 10.0),
        ("kongo_shield_bearer", "", 10.0),
    ] {
        for (shooter, holds) in [
            ("archer", 1.0),
            ("frigate", 1.0),
            ("catapult", 0.0),
            ("bomber", 0.0),
        ] {
            let mut game = board();
            let theirs = game.spawn_test_unit(shooter, 1, THEIRS);
            let ours = game.spawn_test_unit(kind, 0, OURS);
            if !promotion.is_empty() {
                let unit = game.units.get_mut(&ours).unwrap();
                unit.promotions.insert(Name::new(promotion));
            }
            let printed = game.rules.units[kind].strength;
            let (_, defense) = game.ranged_strike_strengths(theirs, ours, OURS).unwrap();
            assert_eq!(defense, printed + worth * holds, "{kind} under a {shooter}");
            if shooter != "bomber" {
                let (_, base) = game.ranged_pair_bases(theirs, ours).unwrap();
                assert_eq!(base, defense, "{kind} under a {shooter}, planned");
            }
        }
    }
}

#[cfg(any())]
fn an_anti_air_unit_has_its_players_bonuses_and_none_of_its_ground() {
    let game = board();
    let guns = |kind: &str| game.rules.units[kind].anti_air_strength;
    for kind in ["battleship", "destroyer", "giant_death_robot"] {
        assert_eq!(air_strike(&game, kind)[1], guns(kind), "{kind}");
    }
    let mut hills = game.clone();
    hills.map.tiles.get_mut(&THEIRS).unwrap().hills = true;
    let robot = air_strike(&hills, "giant_death_robot");
    assert_eq!(robot[1], guns("giant_death_robot"));

    // Its armor is not for this, and Digital Democracy leaves it out.
    let mut armored = game.clone();
    armored.players[1]
        .techs
        .insert(crate::name!("smart_materials"));
    armored.players[1].government = Some("digital_democracy".to_string());
    let robot = air_strike(&armored, "giant_death_robot");
    assert_eq!(robot[1], guns("giant_death_robot"));
    let ship = air_strike(&armored, "battleship");
    assert_eq!(ship[1], guns("battleship") - 3.0);
}

#[cfg(any())]
fn a_strike_from_the_air_is_the_one_the_forecast_reads() {
    let mut game = board();
    game.map.tiles.get_mut(&THEIRS).unwrap().hills = true;
    let base = game.found_city_for(0, OURS, None);
    game.cities.get_mut(&base).unwrap().pop = 1;
    let bomber = game.spawn_test_unit("bomber", 0, OURS);
    let target = game.spawn_test_unit("modern_armor", 1, THEIRS);
    game.current = 0;
    let (attack, defense) = game
        .ranged_strike_strengths(bomber, target, THEIRS)
        .unwrap();
    assert_eq!(defense, game.rules.units["modern_armor"].strength + 3.0);
    let scale = blow_scale(attack, defense);
    game.do_air_strike(0, bomber, THEIRS).unwrap();
    let dealt = f64::from(100 - game.units[&target].hp);
    assert!(
        (BLOW_LOW * scale - 1.0..=BLOW_HIGH * scale + 1.0).contains(&dealt),
        "{dealt} at {attack} to {defense}"
    );
}

/// (`docs/FIDELITY.md`, "A unit at sea keeps every bonus") What its era gives it
/// stands in for its kind's Strength, and the rest is as on land.
#[cfg(any())]
fn an_embarked_unit_swaps_its_own_strength_for_its_eras_and_keeps_the_rest() {
    let struck = |water: bool, by: &str, short: bool, hp: i32| {
        let mut game = board();
        if water {
            game.map.tiles.get_mut(&OURS).unwrap().terrain = crate::name!("coast");
        }
        game.players[0].government = Some("oligarchy".into());
        game.players[0]
            .civics
            .insert(crate::name!("military_tradition"));
        if short {
            game.players[0]
                .strategic_resource_shortages
                .insert(crate::name!("oil"), 7);
        }
        let soldier = game.spawn_test_unit("infantry", 0, OURS);
        game.spawn_test_unit("warrior", 0, BEHIND_OURS);
        let unit = game.units.get_mut(&soldier).unwrap();
        unit.formation = 1;
        unit.hp = hp;
        unit.promotions.insert(crate::name!("tortoise"));
        assert_eq!(game.is_embarked(&game.units[&soldier]), water);
        let enemy = game.spawn_test_unit(by, 1, THEIRS);
        if game.unit_ranged_attack_strength(&game.units[&enemy]) > 0.0 {
            game.ranged_strike_strengths(enemy, soldier, OURS)
        } else {
            game.melee_exchange_strengths(enemy, soldier)
        }
        .unwrap()
        .1
    };
    let own = board().rules.units["infantry"].strength;
    for by in ["warrior", "archer", "catapult", "bomber"] {
        for (short, hp) in [(false, 100), (true, 100), (false, 50), (true, 50)] {
            let (land, sea) = (struck(false, by, short, hp), struck(true, by, short, hp));
            assert!(
                (land - own - (sea - 10.0)).abs() < 1e-9,
                "{by}, short of oil {short}, {hp} hit points: {land} on land, {sea} at sea"
            );
        }
    }
    // Tortoise and the Corps, on top of the Ancient era's 10.
    assert!(struck(true, "archer", false, 100) >= 10.0 + 10.0 + 10.0);
}

/// 639 of 640 logged melee attacks on our embarked units cost the attacker
/// nothing. The last was on a Giant Death Robot, which fights there as on land.
#[cfg(any())]
fn only_a_robot_strikes_back_at_sea() {
    for (kind, strikes) in [("warrior", false), ("giant_death_robot", true)] {
        let mut game = board();
        for at in [OURS, THEIRS] {
            game.map.tiles.get_mut(&at).unwrap().terrain = crate::name!("coast");
        }
        let soldier = game.spawn_test_unit(kind, 0, OURS);
        let ship = game.spawn_test_unit("destroyer", 1, THEIRS);
        game.current = 1;
        let forecast = game.combat_forecast(1, ship, OURS, false).unwrap();
        assert_eq!(forecast.damage_taken > 0.0, strikes, "{kind}");
        game.do_attack(1, ship, OURS).unwrap();
        let hurt = game.units.get(&ship).is_none_or(|unit| unit.hp < 100);
        assert_eq!(hurt, strikes, "{kind}");
        assert!(game.units.get(&soldier).is_none_or(|unit| unit.hp < 100));
    }
}

/// (`docs/FIDELITY.md`, "A wounded aircraft pays for its wounds twice")
#[cfg(any())]
fn only_an_aircraft_pays_for_its_wounds_twice() {
    let wounds = crate::game::wounded_penalty(85);
    for (kind, times) in [("bomber", 2.0), ("fighter", 2.0), ("archer", 1.0)] {
        let mut game = board();
        let shooter = game.spawn_test_unit(kind, 0, OURS);
        let foe = game.spawn_test_unit("warrior", 1, THEIRS);
        let city = game.found_city_for(1, (15, 10), None);
        let read = |game: &Game| {
            let unit = game.ranged_strike_strengths(shooter, foe, THEIRS).unwrap();
            [unit.0, game.ranged_city_strengths(shooter, city).unwrap().0]
        };
        let whole = read(&game);
        game.units.get_mut(&shooter).unwrap().hp = 85;
        let wounded = read(&game);
        assert_eq!(
            [whole[0] - wounded[0], whole[1] - wounded[1]],
            [times * wounds; 2],
            "{kind}"
        );
    }
}

/// The strike itself, on a city and on a unit, is struck with that.
#[cfg(any())]
fn a_wounded_bomber_strikes_as_it_is_forecast() {
    let mut game = board();
    let bomber = game.spawn_test_unit("bomber", 0, OURS);
    game.spawn_test_unit("warrior", 0, PAST_THEIRS);
    let foe = game.spawn_test_unit("modern_armor", 1, THEIRS);
    let city = game.found_city_for(1, (9, 4), None);
    game.spawn_test_unit("warrior", 0, (8, 4));
    game.units.get_mut(&bomber).unwrap().hp = 40;

    let (attack, defense) = game.ranged_strike_strengths(bomber, foe, THEIRS).unwrap();
    let mut struck = game.clone();
    let blow = damage(attack, defense, &game.rules.parameters, &mut struck.rng);
    let mut struck = game.clone();
    struck.do_air_strike(0, bomber, THEIRS).unwrap();
    assert!((1..100).contains(&blow));
    assert_eq!(struck.units[&foe].hp, 100 - blow);

    let (attack, defense) = game.ranged_city_strengths(bomber, city).unwrap();
    let mut struck = game.clone();
    let blow = damage_to_city(attack, defense, &game.rules.parameters, &mut struck.rng);
    let mut struck = game.clone();
    struck.do_air_strike(0, bomber, (9, 4)).unwrap();
    assert_eq!(struck.cities[&city].hp, (200 - blow).max(1));
}

/// `URBAN_RAIDER_REQUIREMENTS` and `URBAN_WARFARE_REQUIREMENTS`: the tile
/// attacked has a district, whoever answers for it.
#[cfg(any())]
fn marauding_and_urban_warfare_count_against_a_city_itself() {
    for (kind, promotion, bonus) in [
        ("knight", "marauding", 7.0),
        ("swordsman", "urban_warfare", 10.0),
        ("knight", "rout", 0.0),
    ] {
        let mut game = board();
        let ours = game.spawn_test_unit(kind, 0, (14, 10));
        let city = game.found_city_for(1, (15, 10), None);
        let read = |game: &Game| game.city_melee_exchange_strengths(ours, city).unwrap().0;
        let plain = read(&game);
        let unit = game.units.get_mut(&ours).unwrap();
        unit.promotions.insert(Name::new(promotion));
        assert_eq!(read(&game) - plain, bonus, "{promotion}");
    }
}
