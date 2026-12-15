use super::*;

/// Two majors who have met, each with one founded city, our capital idle at
/// population 4, every unit removed, at turn 40 (inside the window at the
/// test board's speed is checked by the caller). Returns the game, our
/// capital and the rival's city.
fn neighbours(max_gap: i32) -> Option<(Game, u32, u32)> {
    neighbours_with_majors(max_gap, 2)
}

fn neighbours_with_majors(max_gap: i32, majors: usize) -> Option<(Game, u32, u32)> {
    let mut game = Game::new_full(majors, 32, 20, 936_221, 200, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")?;
    game.apply(0, &Action::FoundCity { unit: settler }).ok()?;
    for pid in 0..majors {
        for uid in game.player_unit_ids(pid) {
            game.remove_unit(uid);
        }
    }
    let ours = game.player_city_ids(0)[0];
    let home = game.cities[&ours].pos;
    let mut sites: Vec<Pos> = game
        .map
        .tiles
        .iter()
        .filter(|(pos, tile)| {
            (5..=max_gap).contains(&game.wdist(**pos, home)) && !game.rules.is_water(tile)
        })
        .map(|(pos, _)| *pos)
        .collect();
    sites.sort();
    let site = *sites.first()?;
    let theirs = game.place_city(1, site, None);
    game.players[0].met.insert(1);
    game.players[1].met.insert(0);
    let city = game.cities.get_mut(&ours).unwrap();
    city.pop = 4;
    city.queue.clear();
    game.turn = game.standard_duration(DETERRENCE_START_STANDARD) + 5;
    Some((game, ours, theirs))
}

fn power(game: &mut Game, pid: usize, value: f64) {
    std::sync::Arc::make_mut(&mut game.observed_military_power).insert(pid, value);
}

fn armed() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_near_rival_deterrence();
    ai
}

fn land_units_queued(game: &Game) -> usize {
    game.player_city_ids(0)
        .into_iter()
        .filter(|cid| {
            matches!(
                game.cities[cid].queue.first(),
                Some(Item::Unit { unit }) if AdvancedAi::deterrence_land_unit(game, unit)
            )
        })
        .count()
}

/// The blocked case: a neighbour at peace with twice our power gets a land
/// unit queued against it; off, nothing moves; level, nothing moves.
#[cfg(any())]
fn an_out_gunned_empire_trains_a_deterrent() {
    let Some((mut game, _ours, _theirs)) = neighbours(DETERRENCE_NEAR_TILES) else {
        panic!("fixture: two capitals within the neighbour radius");
    };
    game.players[0].techs.insert(crate::name!("bronze_working"));
    power(&mut game, 0, 100.0);
    power(&mut game, 1, 200.0);

    let stock = AdvancedAi::new();
    let mut off = game.clone();
    let plan = stock.assess(&off, 0);
    stock.claim_deterrence_unit(&mut off, 0, &plan);
    assert_eq!(land_units_queued(&off), 0, "off: no claim");

    let ai = armed();
    assert!(
        ai.deterrence_threat(&game, 0).is_some(),
        "fixture: the neighbour reads"
    );
    let mut on = game.clone();
    let plan = ai.assess(&on, 0);
    ai.claim_deterrence_unit(&mut on, 0, &plan);
    assert_eq!(
        land_units_queued(&on),
        1,
        "one land unit against the neighbour"
    );
    let cid = on.player_city_ids(0)[0];
    let head = on.cities[&cid].queue.first().cloned().unwrap();
    assert!(
        ai.deterrence_unit_holds(&on, 0, &head),
        "the deterrent is held while out-gunned"
    );

    let mut level = game.clone();
    power(&mut level, 0, 200.0);
    let plan = ai.assess(&level, 0);
    ai.claim_deterrence_unit(&mut level, 0, &plan);
    assert_eq!(land_units_queued(&level), 0, "level power: no claim");
}

/// The bounds: at war, unmet, outside the window, or with the city on its
/// Walls, nothing is claimed.
#[cfg(any())]
fn the_claim_yields_to_war_the_window_and_walls() {
    let ai = armed();
    let Some((mut game, ours, _theirs)) = neighbours(DETERRENCE_NEAR_TILES) else {
        panic!("fixture: two capitals within the neighbour radius");
    };
    power(&mut game, 0, 100.0);
    power(&mut game, 1, 200.0);

    let mut late = game.clone();
    late.turn = late.standard_duration(DETERRENCE_END_STANDARD);
    assert!(ai.deterrence_threat(&late, 0).is_none(), "past the window");

    let mut early = game.clone();
    early.turn = early.standard_duration(DETERRENCE_START_STANDARD) - 1;
    assert!(
        ai.deterrence_threat(&early, 0).is_none(),
        "before the window"
    );

    let mut unmet = game.clone();
    unmet.players[0].met.remove(&1);
    assert!(
        ai.deterrence_threat(&unmet, 0).is_none(),
        "an unmet rival is not read"
    );

    let mut war = game.clone();
    war.at_war.insert((0, 1));
    assert!(
        ai.deterrence_threat(&war, 0).is_none(),
        "a rival at war is the war's"
    );

    let mut walled = game.clone();
    walled.cities.get_mut(&ours).unwrap().queue = vec![Item::Building {
        building: crate::name!("walls"),
    }];
    let plan = ai.assess(&walled, 0);
    ai.claim_deterrence_unit(&mut walled, 0, &plan);
    assert_eq!(land_units_queued(&walled), 0, "Walls keep their queue");
}

/// The early city floor's Settler keeps its city.
#[cfg(any())]
fn the_settler_floor_keeps_its_city() {
    let Some((mut game, ours, _theirs)) = neighbours(DETERRENCE_NEAR_TILES) else {
        panic!("fixture: two capitals within the neighbour radius");
    };
    power(&mut game, 0, 100.0);
    power(&mut game, 1, 200.0);
    let mut ai = armed();
    ai.enable_early_settler_floor();
    game.cities.get_mut(&ours).unwrap().queue = vec![Item::Unit {
        unit: crate::name!("settler"),
    }];
    let plan = ai.assess(&game, 0);
    assert!(
        ai.early_settler_floor_holds(&game, 0, ours, &plan),
        "fixture: the floor holds the Settler"
    );
    ai.claim_deterrence_unit(&mut game, 0, &plan);
    assert!(
        matches!(game.cities[&ours].queue.first(), Some(Item::Unit { unit }) if *unit == "settler"),
        "the Settler stays at the head"
    );
}

/// `deterrence-spares-the-faith-defence`: off, a Shrine or an uninvested Holy
/// Site at the head of the only queue gives way to the deterrent (G222142Z's
/// 17-turn churn); on, the faith defence keeps its queue.
#[cfg(any())]
fn the_faith_defence_keeps_its_queue_with_the_gene() {
    let Some((mut game, ours, _theirs)) = neighbours(DETERRENCE_NEAR_TILES) else {
        panic!("fixture: two capitals within the neighbour radius");
    };
    game.players[0].techs.insert(crate::name!("bronze_working"));
    power(&mut game, 0, 100.0);
    power(&mut game, 1, 200.0);
    let home = game.cities[&ours].pos;
    let site = game
        .map
        .tiles
        .keys()
        .copied()
        .filter(|pos| game.wdist(*pos, home) == 1)
        .min()
        .expect("fixture: a neighbouring tile");
    for head in [
        Item::Building {
            building: crate::name!("shrine"),
        },
        Item::District {
            district: crate::name!("holy_site"),
            pos: site,
        },
    ] {
        let mut queued = game.clone();
        queued.cities.get_mut(&ours).unwrap().queue = vec![head.clone()];

        let off = armed();
        let mut displaced = queued.clone();
        let plan = off.assess(&displaced, 0);
        off.claim_deterrence_unit(&mut displaced, 0, &plan);
        assert_eq!(
            land_units_queued(&displaced),
            1,
            "off: the deterrent displaces {head:?}"
        );

        let mut on = armed();
        on.enable_deterrence_spares_the_faith_defence();
        let mut kept = queued.clone();
        let plan = on.assess(&kept, 0);
        on.claim_deterrence_unit(&mut kept, 0, &plan);
        assert_eq!(land_units_queued(&kept), 0, "on: {head:?} keeps its queue");
        assert_eq!(kept.cities[&ours].queue.first(), Some(&head));
    }
}

/// A Catapult out-ranges an Archer in `best_military`'s ranged pick but is a
/// poor deterrent: with both trainable and the army due a ranged unit, the
/// claim trains the Archer; with the army due a melee unit, the pick is
/// unchanged. No siege unit qualifies as a deterrent.
#[cfg(any())]
fn the_ranged_deterrent_is_never_a_siege_unit() {
    let Some((mut game, ours, _theirs)) = neighbours(DETERRENCE_NEAR_TILES) else {
        panic!("fixture: two capitals within the neighbour radius");
    };
    for tech in ["bronze_working", "archery", "engineering"] {
        game.players[0].techs.insert(Name::new(tech));
    }
    power(&mut game, 0, 100.0);
    power(&mut game, 1, 200.0);
    let home = game.cities[&ours].pos;
    let ai = armed();
    assert!(
        !AdvancedAi::deterrence_land_unit(&game, &crate::name!("catapult")),
        "a siege unit is no deterrent"
    );

    // One Warrior: melee 1 > ranged 0, so the ranged role is due.
    let mut ranged_due = game.clone();
    ranged_due.spawn_unit("warrior", 0, home);
    assert_eq!(
        ai.base
            .combined_arms_unit(&ranged_due, 0, ours, 1, 0)
            .as_deref(),
        Some("catapult"),
        "fixture: the ranged role picks the Catapult"
    );
    let plan = ai.assess(&ranged_due, 0);
    ai.claim_deterrence_unit(&mut ranged_due, 0, &plan);
    assert_eq!(
        ranged_due.cities[&ours].queue.first(),
        Some(&Item::Unit {
            unit: crate::name!("archer")
        }),
        "the ranged deterrent is the Archer, not the Catapult"
    );

    // One Archer: the melee role is due and its pick stands.
    let mut melee_due = game.clone();
    melee_due.spawn_unit("archer", 0, home);
    let melee = ai
        .base
        .combined_arms_unit(&melee_due, 0, ours, 0, 1)
        .expect("fixture: a melee pick");
    assert!(
        melee_due
            .rules
            .units
            .get(&Name::new(&melee))
            .is_some_and(|spec| spec.is_melee_capable()),
        "fixture: {melee} is melee"
    );
    let plan = ai.assess(&melee_due, 0);
    ai.claim_deterrence_unit(&mut melee_due, 0, &plan);
    assert_eq!(
        melee_due.cities[&ours].queue.first(),
        Some(&Item::Unit {
            unit: Name::new(&melee)
        }),
        "the melee deterrent is unchanged"
    );
}

fn defended_native_temple() -> (Game, AdvancedAi, u32, Item, [u32; 2]) {
    use std::sync::Arc;
    let (mut g, cid, _) = neighbours_with_majors(DETERRENCE_NEAR_TILES, 6).unwrap();
    let home = g.cities[&cid].pos;
    g.turn = 61;
    g.difficulty = "deity".into();
    g.game_speed = crate::setup::GameSpeed::Online;
    g.map_script = crate::setup::MapScript::Continents;
    g.victory_conditions.religious = true;
    g.players[0].religion = Some("Buddhism".into());
    let temple = Item::Building {
        building: crate::name!("temple"),
    };
    let city = g.cities.get_mut(&cid).unwrap();
    city.atheist_pressure = 0.0;
    city.pressure.insert("Buddhism".into(), 100.0);
    city.queue = vec![temple.clone()];
    city.production = 9.0;
    city.wall_hp = 95;
    Arc::make_mut(&mut g.observed_city_max_wall_hp).insert(cid, 100);
    g.host_observed = Arc::new(g.wdisk(home, 7).into_iter().collect());
    Arc::make_mut(&mut g.host_buildable)
        .entry(cid)
        .or_default()
        .insert(
            Game::production_block_key(&temple),
            crate::game::HostMenuEntry {
                cost: Some(60.0),
                turns: Some(6.0),
            },
        );
    let near = g
        .wdisk(home, 1)
        .into_iter()
        .find(|p| *p != home && g.map.get(*p).is_some_and(|t| !g.rules.is_water(t)))
        .unwrap();
    let first = g.spawn_test_unit("archer", 0, home);
    let second = g.spawn_test_unit("archer", 0, near);
    let mut ai = AdvancedAi::targeting(VictoryTarget::Religion);
    ai.enable_near_rival_deterrence();
    ai.enable_religion_seat_fields_apostles();
    (g, ai, cid, temple, [first, second])
}

#[cfg(any())]
fn peaceful_native_deterrence_leaves_the_first_paid_defended_temple() {
    let (mut g, ai, cid, _temple, _) = defended_native_temple();
    power(&mut g, 0, 289.0);
    power(&mut g, 1, 396.0);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Religion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 5,
        assessed_turn: g.turn,
        rush: false,
    };
    assert!(
        ai.deterrence_threat(&g, 0).is_some(),
        "fixture: the peacetime claim would run"
    );
    assert!(ai.native_deterrence_spares_the_first_temple(&g, 0, cid));
    assert!(ai.deterrence_spares_the_city(&g, 0, cid, &plan));
}

#[cfg(any())]
fn native_temple_hold_cannot_hide_a_threat_or_an_unknown_build() {
    use std::sync::Arc;
    let (g, ai, cid, temple, [_, shooter]) = defended_native_temple();
    for keep in [
        "weak screen",
        "breach",
        "ongoing front",
        "new build",
        "unquoted",
        "another temple",
        "close enemy",
    ] {
        let mut other = g.clone();
        match keep {
            "weak screen" => other.units.get_mut(&shooter).unwrap().hp = 59,
            "breach" => other.cities.get_mut(&cid).unwrap().wall_hp = 70,
            "ongoing front" => {
                other.at_war.insert((0, 1));
            }
            "new build" => other.cities.get_mut(&cid).unwrap().production = 0.0,
            "unquoted" => {
                Arc::make_mut(&mut other.host_buildable)
                    .get_mut(&cid)
                    .unwrap()
                    .get_mut(&Game::production_block_key(&temple))
                    .unwrap()
                    .turns = None;
            }
            "another temple" => {
                other
                    .cities
                    .get_mut(&cid)
                    .unwrap()
                    .buildings
                    .push(crate::name!("temple"));
            }
            "close enemy" => {
                let home = other.cities[&cid].pos;
                let spot = other
                    .wdisk(home, 2)
                    .into_iter()
                    .find(|p| {
                        other.wdist(home, *p) == 2
                            && other.map.get(*p).is_some_and(|t| !other.rules.is_water(t))
                    })
                    .unwrap();
                let foe = other.spawn_test_unit("man_at_arms", 1, spot);
                assert!(other.unit_visible_to(foe, 0));
            }
            _ => unreachable!(),
        }
        assert!(
            !ai.native_deterrence_spares_the_first_temple(&other, 0, cid),
            "{keep}"
        );
    }
}

#[cfg(any())]
fn unfortified_first_temple_needs_a_close_screen_and_enough_power() {
    use std::sync::Arc;
    let (mut g, ai, cid, temple, [_, shooter]) = defended_native_temple();
    let home = g.cities[&cid].pos;
    let city = g.cities.get_mut(&cid).unwrap();
    city.production = 0.0;
    city.wall_hp = 0;
    Arc::make_mut(&mut g.observed_city_max_wall_hp).insert(cid, 0);
    let quote = Arc::make_mut(&mut g.host_buildable)
        .get_mut(&cid)
        .unwrap()
        .get_mut(&Game::production_block_key(&temple))
        .unwrap();
    quote.turns = Some(4.0);
    power(&mut g, 0, 460.0);
    power(&mut g, 1, 575.0);
    assert!(!ai.native_deterrence_spares_the_first_temple(&g, 0, cid));
    g.spawn_test_unit("warrior", 0, home);
    assert!(ai.native_deterrence_spares_the_first_temple(&g, 0, cid));
    for (our_power, damaged, attacker) in [
        (400.0, false, false),
        (460.0, true, false),
        (460.0, false, true),
    ] {
        let mut state = g.clone();
        power(&mut state, 0, our_power);
        if damaged {
            state.units.get_mut(&shooter).unwrap().hp = 59;
        }
        if attacker {
            state.spawn_test_unit("man_at_arms", 1, home);
        }
        assert!(!ai.native_deterrence_spares_the_first_temple(&state, 0, cid));
    }
}
