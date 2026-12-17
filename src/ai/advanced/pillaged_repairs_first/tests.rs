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

#[test]
fn only_a_healthy_rear_city_gets_a_short_quoted_district_repair_during_the_hold() {
    let (mut game, capital, site) = pillaged_capital();
    game.cities.get_mut(&capital).unwrap().queue.clear();
    let mut ai = seat(true);
    ai.rear_cities_open_under_the_hold = Some([capital].into_iter().collect());
    assert!(ai.idle_rear_repairs(&game, 0).is_empty());
    for turns in [-1.0, 0.0, 3.0, f64::NAN] {
        quote_campus(&mut game, capital, site, turns);
        assert!(ai.idle_rear_repairs(&game, 0).is_empty());
    }
    quote_campus(&mut game, capital, site, 2.0);
    game.cities.get_mut(&capital).unwrap().hp -= 1;
    assert!(ai.idle_rear_repairs(&game, 0).is_empty());
    game.cities.get_mut(&capital).unwrap().hp += 1;
    ai.rear_cities_open_under_the_hold = Some(BTreeSet::new());
    assert!(ai.idle_rear_repairs(&game, 0).is_empty());
    ai.rear_cities_open_under_the_hold = Some([capital].into_iter().collect());
    let repairs = ai.idle_rear_repairs(&game, 0);
    assert_eq!(repairs.len(), 1);
    ai.close_rear_cities_under_the_war_hold();
    ai.claim_rear_repairs(&mut game, 0, repairs);
    assert!(is_district_repair(
        game.cities[&capital].queue.first(),
        site
    ));
}

#[test]
fn a_rear_repair_checks_the_governors_choice_and_leaves_existing_work_alone() {
    let (mut game, capital, site) = pillaged_capital();
    let mut ai = seat(true);
    ai.rear_cities_open_under_the_hold = Some([capital].into_iter().collect());
    quote_campus(&mut game, capital, site, 1.0);
    assert!(ai.idle_rear_repairs(&game, 0).is_empty());
    game.cities.get_mut(&capital).unwrap().queue.clear();
    let repairs = ai.idle_rear_repairs(&game, 0);
    assert_eq!(repairs.len(), 1);
    for head in [
        Item::Unit {
            unit: crate::name!("warrior"),
        },
        Item::Unit {
            unit: crate::name!("settler"),
        },
        Item::Building {
            building: crate::name!("walls"),
        },
        Item::Building {
            building: crate::name!("university"),
        },
        Item::Project {
            project: crate::name!("launch_moon_landing"),
        },
    ] {
        game.cities.get_mut(&capital).unwrap().queue = vec![head.clone()];
        ai.claim_rear_repairs(&mut game, 0, repairs.clone());
        assert_eq!(game.cities[&capital].queue.first(), Some(&head));
    }
    game.cities.get_mut(&capital).unwrap().queue = vec![Item::Unit {
        unit: crate::name!("trader"),
    }];
    ai.claim_rear_repairs(&mut game, 0, repairs);
    assert!(is_district_repair(
        game.cities[&capital].queue.first(),
        site
    ));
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

/// `stuck-repair-yields-the-queue`: the host refuses the repair every turn
/// (the head is back to the Warrior after each claim, as on the live Qin board),
/// so after a run of asks the repair stands aside for ten turns and the claim
/// leaves the queue to the city; with the gene off it asks every turn.
#[test]
fn a_repair_the_host_never_starts_gives_the_queue_back() {
    for stuck_gene in [true, false] {
        let (mut game, capital, site) = pillaged_capital();
        let mut ai = seat(true);
        if stuck_gene {
            ai.enable_stuck_repair_yields_the_queue();
        }
        let warrior = Item::Unit {
            unit: crate::name!("warrior"),
        };
        let mut asked = Vec::new();
        for _ in 0..30 {
            ai.claim_pillaged_repairs(&mut game, 0);
            let took = is_district_repair(game.cities[&capital].queue.first(), site);
            asked.push(took);
            // The host refused: the board shows the old head again.
            let city = game.cities.get_mut(&capital).unwrap();
            city.queue.clear();
            city.queue.push(warrior.clone());
            game.turn += 1;
        }
        if stuck_gene {
            let first_gap = asked
                .iter()
                .position(|took| !took)
                .expect("the repair yields");
            assert!(
                first_gap >= STUCK_REPAIR_TURNS as usize - 1,
                "asked {first_gap} turns"
            );
            let gap = asked[first_gap..].iter().take_while(|took| !**took).count();
            assert!(
                gap >= STUCK_REPAIR_YIELD_TURNS as usize,
                "stands aside {gap} turns: {asked:?}"
            );
            assert!(
                asked[first_gap + gap..].iter().any(|took| *took),
                "then asks again"
            );
        } else {
            assert!(
                asked.iter().all(|took| *took),
                "off, the claim asks every turn"
            );
        }
    }
}

/// `stuck-repair-yields-the-queue`: a repair the host is producing reads back
/// as the pillaged district at its plot (live Kangaba, `DISTRICT_CAMPUS` over
/// its pillaged Campus). That head is a repair under way, so the claim keeps
/// asking as it does with the gene off and nothing is withheld; the same holds
/// for a pillaged building read back as the building.
#[test]
fn a_repair_the_host_is_producing_is_never_set_aside() {
    let (mut game, capital, site) = pillaged_capital();
    let mut ai = seat(true);
    ai.enable_stuck_repair_yields_the_queue();
    let running = Item::District {
        district: crate::name!("campus"),
        pos: site,
    };
    let repair = Item::Repair {
        repair: crate::name!("district"),
        pos: site,
    };
    for turn in 0..20 {
        // The board as the mirror rebuilds it: the host's head, the repair
        // under way, read as the Campus at its plot.
        let city = game.cities.get_mut(&capital).unwrap();
        city.queue.clear();
        city.queue.push(running.clone());
        assert!(
            !ai.stuck_repair_withheld(&game, capital, &repair),
            "withheld on turn {turn}"
        );
        ai.claim_pillaged_repairs(&mut game, 0);
        assert!(
            is_district_repair(game.cities[&capital].queue.first(), site),
            "the claim still asks on turn {turn}"
        );
        game.turn += 1;
    }
    assert!(ai.stuck_repairs.borrow().is_empty(), "no run was counted");

    let library = Item::Repair {
        repair: crate::name!("library"),
        pos: site,
    };
    game.cities.get_mut(&capital).unwrap().queue = vec![Item::Building {
        building: crate::name!("library"),
    }];
    assert!(AdvancedAi::host_is_repairing(&game, capital, &library));
    assert!(!AdvancedAi::host_is_repairing(&game, capital, &repair));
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
