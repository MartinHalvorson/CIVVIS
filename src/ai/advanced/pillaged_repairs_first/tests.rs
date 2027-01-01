use super::*;

/// Two majors: our founded capital at population 4 with a pillaged Campus
/// beside it and a Warrior at its head, every unit removed.
fn pillaged_capital() -> (Game, u32, Pos) {
    let mut game = Game::new_full(2, 32, 20, 936_221, 200, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")
        .expect("fixture: a settler");
    game.apply(0, &Action::FoundCity { unit: settler })
        .expect("fixture: the capital founds");
    game.players[0].techs.insert(crate::name!("writing"));
    for pid in [0, 1] {
        for uid in game.player_unit_ids(pid) {
            game.remove_unit(uid);
        }
    }
    let capital = game.player_city_ids(0)[0];
    let home = game.cities[&capital].pos;
    let site =
        game.wdisk(home, 1)
            .into_iter()
            .filter(|pos| *pos != home)
            .find(|pos| {
                game.map.tiles.get(pos).is_some_and(|tile| {
                    !game.rules.is_water(tile) && tile.owner_city == Some(capital)
                })
            })
            .expect("fixture: an owned land tile beside the capital");
    let city = game.cities.get_mut(&capital).unwrap();
    city.pop = 4;
    city.queue.clear();
    city.queue.push(Item::Unit {
        unit: crate::name!("warrior"),
    });
    city.districts.insert(crate::name!("campus"), site);
    let tile = game.map.tiles.get_mut(&site).unwrap();
    tile.district = Some(crate::name!("campus"));
    tile.pillaged = true;
    game.turn = 40;
    (game, capital, site)
}

fn seat(gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    if gene {
        ai.enable_pillaged_districts_repair_first();
    }
    ai
}

fn is_district_repair(item: Option<&Item>, at: Pos) -> bool {
    matches!(item, Some(Item::Repair { repair, pos }) if *repair == "district" && *pos == at)
}

fn quote_campus(g: &mut Game, cid: u32, site: Pos, turns: f64) {
    let district = Item::District {
        district: crate::name!("campus"),
        pos: site,
    };
    std::sync::Arc::make_mut(&mut g.host_buildable)
        .entry(cid)
        .or_default()
        .insert(
            Game::production_block_key(&district),
            crate::game::HostMenuEntry {
                cost: Some(35.0),
                turns: Some(turns),
            },
        );
}

/// The pillaged Campus is repaired ahead of the Warrior, which keeps its
/// place behind it; off, the queue is untouched.
#[test]
fn a_pillaged_district_is_repaired_first() {
    let (game, capital, site) = pillaged_capital();
    assert!(
        game.producible_items(0, capital)
            .iter()
            .any(|item| is_district_repair(Some(item), site)),
        "fixture: the engine offers the repair"
    );

    let mut on = game.clone();
    seat(true).claim_pillaged_repairs(&mut on, 0);
    assert!(
        is_district_repair(on.cities[&capital].queue.first(), site),
        "the head: {:?}",
        on.cities[&capital].queue.first()
    );

    let mut off = game.clone();
    seat(false).claim_pillaged_repairs(&mut off, 0);
    assert_eq!(off.cities[&capital].queue, game.cities[&capital].queue);
}

/// A barbarian soldier beside the site holds the repair, and a head that is
/// already a repair is left alone.
#[test]
fn a_raider_beside_the_site_holds_the_repair() {
    let (game, capital, site) = pillaged_capital();
    let ai = seat(true);

    let barbarian = game
        .players
        .iter()
        .position(|player| player.is_barbarian)
        .expect("fixture: a barbarian player");
    let mut raided = game.clone();
    let beside = raided
        .wdisk(site, 1)
        .into_iter()
        .find(|pos| {
            *pos != site
                && *pos != raided.cities[&capital].pos
                && raided
                    .map
                    .tiles
                    .get(pos)
                    .is_some_and(|tile| !raided.rules.is_water(tile))
        })
        .expect("fixture: land beside the site");
    raided.spawn_unit("warrior", barbarian, beside);
    assert!(ai.pillaged_repair_item(&raided, 0, capital).is_none());

    let mut repairing = game.clone();
    ai.claim_pillaged_repairs(&mut repairing, 0);
    let head = repairing.cities[&capital].queue.first().cloned();
    assert!(ai.pillaged_repair_item(&repairing, 0, capital).is_none());
    ai.claim_pillaged_repairs(&mut repairing, 0);
    assert_eq!(repairing.cities[&capital].queue.first().cloned(), head);
}

#[test]
fn repairs_absent_from_host_buildable_menu_do_not_stall_the_queue() {
    let (mut game, capital, site) = pillaged_capital();
    let ai = seat(true);
    // Repair a pillaged building on an intact district (e.g., worship building
    // whose city lost eligibility, or fallout-blocked repair omitted from host menu).
    game.map.tiles.get_mut(&site).unwrap().pillaged = false;
    let city = game.cities.get_mut(&capital).unwrap();
    city.buildings.push(crate::name!("library"));
    city.pillaged_buildings.insert(crate::name!("library"));
    let monument = Item::Building {
        building: crate::name!("monument"),
    };
    city.queue = vec![monument.clone()];

    // Without a host menu (simulator), the repair is legal and claims the queue.
    let repair_library = Item::Repair {
        repair: crate::name!("library"),
        pos: site,
    };
    assert!(game.can_produce(0, capital, &repair_library));

    // With a host menu that omits `building:library` (only offering Monument),
    // `can_produce` rejects the unbuildable repair and the queue keeps Monument.
    let mut menu = BTreeMap::from([(
        Game::production_block_key(&monument),
        crate::game::HostMenuEntry {
            cost: Some(60.0),
            turns: Some(3.0),
        },
    )]);
    game.replace_host_menus(
        BTreeMap::from([(capital, menu.clone())]),
        Default::default(),
        Default::default(),
    );
    assert!(
        !game.can_produce(0, capital, &repair_library),
        "building repair absent from host_buildable must not be legal"
    );
    ai.claim_pillaged_repairs(&mut game, 0);
    assert_eq!(
        game.cities[&capital].queue.first(),
        Some(&monument),
        "city keeps its Monument instead of stalling on an unbuildable repair"
    );

    // Once the host menu offers `building:library`, the repair becomes legal again.
    menu.insert(
        Game::production_block_key(&Item::Building {
            building: crate::name!("library"),
        }),
        crate::game::HostMenuEntry {
            cost: Some(25.0),
            turns: Some(1.0),
        },
    );
    game.replace_host_menus(
        BTreeMap::from([(capital, menu)]),
        Default::default(),
        Default::default(),
    );
    assert!(game.can_produce(0, capital, &repair_library));
    ai.claim_pillaged_repairs(&mut game, 0);
    assert_eq!(game.cities[&capital].queue.first(), Some(&repair_library));

    // Same gate for district repairs: omitted from host_buildable -> refused; listed -> allowed.
    game.map.tiles.get_mut(&site).unwrap().pillaged = true;
    game.cities.get_mut(&capital).unwrap().queue = vec![monument];
    let repair_district = Item::Repair {
        repair: crate::name!("district"),
        pos: site,
    };
    assert!(
        !game.can_produce(0, capital, &repair_district),
        "district repair absent from host_buildable must not be legal"
    );
    quote_campus(&mut game, capital, site, 1.0);
    assert!(game.can_produce(0, capital, &repair_district));
}

/// The capital with its center in ruins, in a war, with the enemy at the gate
/// and a soldier at the head of its queue.
fn ruined_capital_at_war() -> (Game, u32, Pos) {
    let (mut game, capital, site) = pillaged_capital();
    game.map.tiles.get_mut(&site).unwrap().pillaged = false;
    game.cities.get_mut(&capital).unwrap().center_pillaged = true;
    let center = game.cities[&capital].pos;
    game.at_war.insert((0, 1));
    game.spawn_unit("warrior", 1, site);
    (game, capital, center)
}

/// A ruined City Center does not wait for the enemy to leave, and goes ahead of
/// a soldier in a war: at no health the city falls to the first blow.
#[test]
fn a_ruined_center_goes_ahead_of_a_soldier_in_a_war() {
    let (mut game, capital, center) = ruined_capital_at_war();
    seat(true).claim_pillaged_repairs(&mut game, 0);
    assert!(
        is_district_repair(game.cities[&capital].queue.first(), center),
        "the head: {:?}",
        game.cities[&capital].queue.first()
    );
}

/// The one build that goes first is the one finishing this turn.
#[test]
fn a_build_that_lands_this_turn_goes_before_the_ruin() {
    let (mut game, capital, _) = ruined_capital_at_war();
    game.cities.get_mut(&capital).unwrap().production = 10_000.0;
    let before = game.cities[&capital].queue.clone();
    seat(true).claim_pillaged_repairs(&mut game, 0);
    assert_eq!(game.cities[&capital].queue, before);
}

/// The ruin comes before a pillaged district, which the plain governor used to
/// repair first.
#[test]
fn the_ruin_comes_before_a_pillaged_district() {
    let (mut game, capital, site) = pillaged_capital();
    game.cities.get_mut(&capital).unwrap().center_pillaged = true;
    let center = game.cities[&capital].pos;
    let picked = seat(true).pillaged_repair_item(&game, 0, capital);
    assert!(is_district_repair(picked.as_ref(), center), "{picked:?}");

    game.cities.get_mut(&capital).unwrap().center_pillaged = false;
    let picked = seat(true).pillaged_repair_item(&game, 0, capital);
    assert!(is_district_repair(picked.as_ref(), site), "{picked:?}");
}

/// A district's repair already at the head gives way to the center's.
#[test]
fn a_ruin_goes_before_a_repair_already_under_way() {
    let (mut game, capital, site) = pillaged_capital();
    let ai = seat(true);
    ai.claim_pillaged_repairs(&mut game, 0);
    assert!(is_district_repair(
        game.cities[&capital].queue.first(),
        site
    ));
    game.cities.get_mut(&capital).unwrap().center_pillaged = true;
    let center = game.cities[&capital].pos;
    ai.claim_pillaged_repairs(&mut game, 0);
    assert!(is_district_repair(
        game.cities[&capital].queue.first(),
        center
    ));
}

/// The siege pass sees the most damaged city of all and would train a defender
/// in it. The repair keeps the queue.
#[test]
fn the_siege_pass_leaves_the_ruins_repair_alone() {
    let (mut game, capital, center) = ruined_capital_at_war();
    game.cities.get_mut(&capital).unwrap().hp = 1;
    game.cities.get_mut(&capital).unwrap().last_attacked = game.turn;
    // A ruined city trains a defender in its Encampment alone.
    let site = game
        .nbrs(center)
        .into_iter()
        .find(|pos| {
            let tile = &game.map.tiles[pos];
            tile.district.is_none()
                && tile.owner_city == Some(capital)
                && !game.rules.is_water(tile)
                && game.rules.is_passable(tile)
        })
        .expect("fixture: an owned land tile for the Encampment");
    let encampment = crate::name!("encampment");
    game.map.tiles.get_mut(&site).unwrap().district = Some(encampment);
    let city = game.cities.get_mut(&capital).unwrap();
    city.districts.insert(encampment, site);
    let mut ai = seat(true);
    ai.base.garrison_under_fire = true;
    let mut unrepaired = game.clone();
    unrepaired.cities.get_mut(&capital).unwrap().queue.clear();
    assert!(
        ai.redirect_unsafe_city_queue_for_defense(&mut unrepaired, 0, Some(capital))
            .is_some(),
        "fixture: the pass answers this siege"
    );
    ai.claim_pillaged_repairs(&mut game, 0);
    ai.redirect_unsafe_city_queue_for_defense(&mut game, 0, Some(capital));
    assert!(is_district_repair(
        game.cities[&capital].queue.first(),
        center
    ));
}

/// Two writers that run after the claim: the defence chosen earlier in the
/// turn, and the strategic scorer, which prices a repair like any other.
#[test]
fn later_passes_do_not_take_the_ruins_queue_back() {
    let (mut game, capital, center) = ruined_capital_at_war();
    let ai = seat(true);
    ai.claim_pillaged_repairs(&mut game, 0);
    for defence in [
        Item::Unit {
            unit: crate::name!("warrior"),
        },
        Item::Building {
            building: crate::name!("walls"),
        },
    ] {
        ai.reapply_confirmed_defense_queue(&mut game, 0, Some(&(capital, defence)));
        assert!(is_district_repair(
            game.cities[&capital].queue.first(),
            center
        ));
    }

    let (mut game, capital, site) = pillaged_capital();
    game.cities.get_mut(&capital).unwrap().center_pillaged = true;
    let repair = |pos| Item::Repair {
        repair: crate::name!("district"),
        pos,
    };
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 1,
        assessed_turn: game.turn,
    };
    let counts = ai.counts(&game, 0);
    let items = [repair(site), repair(game.cities[&capital].pos)];
    let values = ai.production_values(&game, 0, capital, &items, &plan, counts);
    assert!(values[1] > values[0], "{values:?}");
}

#[test]
fn repair_site_threatened_ignores_unseen_fogged_hostiles() {
    let mut g = Game::new_full(2, 24, 16, 619_101, 250, 0, false);
    g.units.clear();
    g.barb_camps.clear();
    g.found_city_for(0, (4, 4), None);
    g.found_city_for(1, (18, 10), None);
    g.at_war.insert((0, 1));
    // Pick a site at distance 4 from our capital (beyond city vision) and place
    // an at-war enemy adjacent to it in fog.
    let site = (8, 4);
    let enemy_pos = (9, 4);
    g.spawn_unit("warrior", 1, enemy_pos);
    let visible = g.player_vision_frame(0);
    assert!(
        !g.sees(&visible, enemy_pos),
        "fixture: enemy must stand outside seat 0's current vision"
    );
    assert!(
        !AdvancedAi::repair_site_threatened(&g, 0, site),
        "fogged hostile must not be read through fog of war"
    );
    // Bring a scout to see the enemy: now it must register as a visible threat.
    g.spawn_unit("scout", 0, site);
    assert!(
        AdvancedAi::repair_site_threatened(&g, 0, site),
        "visible hostile within repair safety radius must register"
    );
}

/// Live Game 3 (Jeddah t141-143): a damaged city under fire training an
/// emergency defender ping-ponged twice per turn with a non-center district
/// repair when not at war with a major. A damaged city keeps its military
/// defender; a ruined City Center still overrides as tested above.
#[test]
fn damaged_city_under_fire_keeps_its_defender_over_non_center_repair() {
    let (mut game, capital, _site) = pillaged_capital();
    let swordsman = Item::Unit {
        unit: crate::name!("warrior"),
    };
    game.cities.get_mut(&capital).unwrap().hp = 124;
    game.cities.get_mut(&capital).unwrap().queue = vec![swordsman.clone()];
    let ai = seat(true);
    ai.claim_pillaged_repairs(&mut game, 0);
    assert_eq!(
        game.cities[&capital].queue.first(),
        Some(&swordsman),
        "damaged city must not interrupt its emergency defender for a non-center district repair"
    );
}

#[test]
fn pillaged_repair_holds_through_advanced_production_on_safe_city() {
    let (mut game, capital, site) = pillaged_capital();
    let rep = Item::Repair {
        repair: crate::name!("district"),
        pos: site,
    };
    let mut ai = seat(true);
    ai.victory_planning = true;
    ai.claim_pillaged_repairs(&mut game, 0);
    assert_eq!(game.cities[&capital].queue.first(), Some(&rep));
    assert!(
        ai.pillaged_repair_holds(&game, 0, capital, &rep),
        "safe planning seat must hold a claimed pillaged repair"
    );

    // An under-fire city must yield a non-center repair so defense can act.
    game.cities.get_mut(&capital).unwrap().hp = 120;
    assert!(
        !ai.pillaged_repair_holds(&game, 0, capital, &rep),
        "under-fire city must not lock a non-center district repair"
    );
    game.cities.get_mut(&capital).unwrap().hp = CITY_MAX_HP;

    // Frozen/legacy rivals keep their historical behavior.
    let mut frozen = seat(true);
    frozen.victory_planning = true;
    frozen.rival_rules_frozen = true;
    assert!(!frozen.pillaged_repair_holds(&game, 0, capital, &rep));
}

/// Live Series 4 Game 5 (JackOfAllTrades, Qusqu t138-t152): a healthy,
/// unbesieged Science-endgame city with residual wall damage from an earlier
/// nuke/strike must repair its pillaged Spaceport/Campus in 1-3 turns rather
/// than looping land defenders for 14 turns; if the city takes real HP damage
/// or a hostile approaches within 2 tiles, defense takes back over.
#[test]
fn science_endgame_recovers_pillaged_spaceport_despite_residual_wall_damage() {
    let (mut game, capital, campus_site) = pillaged_capital();
    let home = game.cities[&capital].pos;
    let pad_site = game
        .wdisk(home, 1)
        .into_iter()
        .find(|pos| {
            *pos != home
                && *pos != campus_site
                && game.map.tiles.get(pos).is_some_and(|tile| {
                    !game.rules.is_water(tile) && tile.owner_city == Some(capital)
                })
        })
        .expect("fixture: second owned land tile beside capital");
    game.players[0].techs.insert(crate::name!("steel"));
    game.players[0].techs.insert(crate::name!("rocketry"));
    game.players[0].techs.insert(crate::name!("composites"));
    game.players[0]
        .science_projects
        .insert("exoplanet_expedition".to_string());
    game.at_war.insert((0, 1));
    game.turn = 142;

    let city = game.cities.get_mut(&capital).unwrap();
    city.hp = CITY_MAX_HP;
    city.wall_hp = 300; // residual 100 wall HP missing from an earlier strike
    city.last_attacked = 138;
    city.districts.insert(crate::name!("spaceport"), pad_site);
    city.queue = vec![Item::Unit {
        unit: crate::name!("modern_armor"),
    }];
    let pad_tile = game.map.tiles.get_mut(&pad_site).unwrap();
    pad_tile.district = Some(crate::name!("spaceport"));
    pad_tile.pillaged = true;

    std::sync::Arc::make_mut(&mut game.observed_city_yield_adjustments)
        .entry(capital)
        .or_default()
        .production = 120.0;
    game.board_written();

    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_pillaged_districts_repair_first();
    ai.base.garrison_under_fire = true;

    // 1. Spaceport ranks ahead of Campus and preempts the routine Modern Armor.
    ai.claim_pillaged_repairs(&mut game, 0);
    let pad_repair = Item::Repair {
        repair: crate::name!("district"),
        pos: pad_site,
    };
    assert_eq!(
        game.cities[&capital].queue.first(),
        Some(&pad_repair),
        "Science endgame prioritizes Spaceport repair over routine land defender when walls have residual damage"
    );
    assert!(
        ai.pillaged_repair_holds(&game, 0, capital, &pad_repair),
        "vital Spaceport repair holds through advanced_production"
    );
    assert!(
        ai.redirect_unsafe_city_queue_for_defense(&mut game, 0, Some(capital))
            .is_none(),
        "siege redirect must not overwrite the 1-3 turn Spaceport repair when no enemies threaten"
    );

    // 2. If city HP drops below 75%, vital repair yields back to defense.
    game.cities.get_mut(&capital).unwrap().hp = 120;
    assert!(!ai.science_endgame_vital_repair(&game, 0, capital, &pad_repair));
    assert!(!ai.pillaged_repair_holds(&game, 0, capital, &pad_repair));
    game.cities.get_mut(&capital).unwrap().hp = CITY_MAX_HP;

    // 3. If a visible enemy stands adjacent to the city, vital repair yields back to defense.
    game.spawn_unit("tank", 1, campus_site);
    assert!(!ai.science_endgame_vital_repair(&game, 0, capital, &pad_repair));
}

#[test]
fn the_launched_seat_can_restore_one_turn_science_before_other_districts() {
    let (mut game, cid, site) = pillaged_capital();
    let home = game.cities[&cid].pos;
    let other = game
        .nbrs(home)
        .into_iter()
        .find(|p| *p != site && game.map.get(*p).is_some())
        .unwrap();
    let industry = crate::name!("industrial_zone");
    let library = crate::name!("library");
    let tile = game.map.tiles.get_mut(&other).unwrap();
    tile.district = Some(industry);
    tile.owner_city = Some(cid);
    tile.pillaged = true;
    let city = game.cities.get_mut(&cid).unwrap();
    city.districts.insert(industry, other);
    city.buildings.push(library);
    city.pillaged_buildings.insert(library);
    game.map.tiles.get_mut(&site).unwrap().pillaged = false;
    for case in [
        "before launch",
        "finished",
        "long",
        "missing",
        "launched",
        "researching",
        "paid",
    ] {
        let mut g = game.clone();
        if case != "before launch" {
            g.players[0]
                .science_projects
                .insert("exoplanet_expedition".to_string());
        }
        if matches!(case, "researching" | "paid") {
            std::sync::Arc::make_mut(&mut g.host_research_quotes)
                .entry(0)
                .or_default()
                .insert(
                    crate::name!("offworld_mission"),
                    crate::game::HostResearchQuote {
                        cost: Some(1706.0),
                        progress: Some(if case == "paid" { 1706.0 } else { 633.0 }),
                    },
                );
        }
        if matches!(case, "finished" | "researching") {
            g.players[0].techs.insert(crate::name!("offworld_mission"));
        }
        let menu = std::sync::Arc::make_mut(&mut g.host_buildable)
            .entry(cid)
            .or_default();
        menu.insert(
            Game::production_block_key(&Item::District {
                district: industry,
                pos: other,
            }),
            crate::game::HostMenuEntry {
                cost: Some(30.0),
                turns: Some(1.0),
            },
        );
        if case != "missing" {
            menu.insert(
                Game::production_block_key(&Item::Building { building: library }),
                crate::game::HostMenuEntry {
                    cost: Some(45.0),
                    turns: Some(if case == "long" { 2.0 } else { 1.0 }),
                },
            );
        }
        let pick = seat(true).pillaged_repair_item(&g, 0, cid);
        if matches!(case, "launched" | "researching") {
            assert!(
                matches!(pick, Some(Item::Repair { repair, .. }) if repair == library),
                "{pick:?}"
            );
            assert!(seat(false).pillaged_repair_item(&g, 0, cid).is_none());
            g.cities.get_mut(&cid).unwrap().center_pillaged = true;
            std::sync::Arc::make_mut(&mut g.host_buildable)
                .get_mut(&cid)
                .unwrap()
                .insert(
                    Game::production_block_key(&Item::District {
                        district: crate::name!("city_center"),
                        pos: home,
                    }),
                    crate::game::HostMenuEntry {
                        cost: Some(27.0),
                        turns: Some(1.0),
                    },
                );
            assert!(is_district_repair(
                seat(true).pillaged_repair_item(&g, 0, cid).as_ref(),
                home
            ));
        } else {
            assert!(is_district_repair(pick.as_ref(), other), "{case} {pick:?}");
        }
    }
}

#[test]
fn a_quick_campus_repair_reads_the_host_district_quote() {
    let (mut game, cid, site) = pillaged_capital();
    let repair = Item::Repair {
        repair: crate::name!("district"),
        pos: site,
    };
    assert!(!AdvancedAi::quick_campus_repair(&game, cid, &repair));
    for turns in [2.0, 1.0] {
        quote_campus(&mut game, cid, site, turns);
        assert_eq!(
            AdvancedAi::quick_campus_repair(&game, cid, &repair),
            turns == 1.0
        );
    }
}

/// Live Series 5 Game 12 (`rhai5-ffa-20261231T135110Z-p5`, Rome t172):
/// on Online speed with a mirrored board (`district_prices` unset, host menu
/// quoting 2 turns for `DISTRICT_SPACEPORT`), `science_endgame_vital_repair`
/// must honor the host turn quote instead of comparing unscaled base repair
/// cost against Online-speed production, so Rome repairs its Spaceport and
/// holds against `repair_outer_defenses`.
#[test]
fn online_mirrored_spaceport_repair_honors_host_turn_quote() {
    let (mut game, capital, campus_site) = pillaged_capital();
    game.game_speed = crate::setup::GameSpeed::Online;
    game.map.tiles.get_mut(&campus_site).unwrap().pillaged = false;
    let home = game.cities[&capital].pos;
    let pad_site = game
        .wdisk(home, 1)
        .into_iter()
        .find(|pos| {
            *pos != home
                && *pos != campus_site
                && game.map.tiles.get(pos).is_some_and(|tile| {
                    !game.rules.is_water(tile) && tile.owner_city == Some(capital)
                })
        })
        .expect("fixture: owned land tile beside capital");
    game.players[0].techs.insert(crate::name!("steel"));
    game.players[0].techs.insert(crate::name!("rocketry"));
    game.players[0].techs.insert(crate::name!("robotics"));
    game.players[0]
        .science_projects
        .insert("exoplanet_expedition".to_string());
    game.at_war.insert((0, 1));
    game.turn = 172;

    let gdr = Item::Unit {
        unit: crate::name!("giant_death_robot"),
    };
    let city = game.cities.get_mut(&capital).unwrap();
    city.hp = CITY_MAX_HP;
    city.wall_hp = 33;
    city.last_attacked = 165;
    city.districts.insert(crate::name!("spaceport"), pad_site);
    city.district_prices.clear();
    city.queue = vec![gdr.clone()];
    city.production_progress
        .insert(Game::item_progress_key(&gdr), 463.0);
    let pad_tile = game.map.tiles.get_mut(&pad_site).unwrap();
    pad_tile.district = Some(crate::name!("spaceport"));
    pad_tile.pillaged = true;

    std::sync::Arc::make_mut(&mut game.observed_city_yield_adjustments)
        .entry(capital)
        .or_default()
        .production = 55.0;
    let pad_offer = Item::District {
        district: crate::name!("spaceport"),
        pos: pad_site,
    };
    let repair_walls = Item::Project {
        project: crate::name!("repair_outer_defenses"),
    };
    game.replace_host_menus(
        BTreeMap::from([(
            capital,
            BTreeMap::from([
                (
                    Game::production_block_key(&pad_offer),
                    crate::game::HostMenuEntry {
                        cost: Some(900.0),
                        turns: Some(2.0),
                    },
                ),
                (
                    Game::production_block_key(&gdr),
                    crate::game::HostMenuEntry {
                        cost: Some(750.0),
                        turns: Some(4.0),
                    },
                ),
                (
                    Game::production_block_key(&repair_walls),
                    crate::game::HostMenuEntry {
                        cost: Some(13.0),
                        turns: Some(1.0),
                    },
                ),
            ]),
        )]),
        Default::default(),
        Default::default(),
    );
    game.board_written();

    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_pillaged_districts_repair_first();
    ai.base.garrison_under_fire = true;

    let pad_repair = Item::Repair {
        repair: crate::name!("district"),
        pos: pad_site,
    };
    assert!(
        ai.science_endgame_vital_repair(&game, 0, capital, &pad_repair),
        "2-turn host-quoted Online Spaceport repair qualifies as vital"
    );
    ai.claim_pillaged_repairs(&mut game, 0);
    assert_eq!(
        game.cities[&capital].queue.first(),
        Some(&pad_repair),
        "Spaceport repair claims the queue ahead of the 4-turn Giant Death Robot"
    );
    assert!(ai.pillaged_repair_holds(&game, 0, capital, &pad_repair));
    assert!(
        ai.redirect_unsafe_city_queue_for_defense(&mut game, 0, Some(capital))
            .is_none(),
        "vital Spaceport repair holds against residual wall-damage defense redirect"
    );

    // A 4-turn host quote exceeds Online's 3-turn vital ceiling and yields.
    std::sync::Arc::make_mut(&mut game.host_buildable)
        .get_mut(&capital)
        .unwrap()
        .get_mut(&Game::production_block_key(&pad_offer))
        .unwrap()
        .turns = Some(4.0);
    assert!(
        !ai.science_endgame_vital_repair(&game, 0, capital, &pad_repair),
        "4-turn host quote exceeds Online 3-turn vital repair ceiling"
    );
}
