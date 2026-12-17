use super::*;

/// Two majors at war, one founded city each, our seat on the Domination lane
/// with a Conquest plan on the rival's city. That city stands behind
/// Renaissance Walls (300, no Ram or Tower works on them) at a strength of
/// `defense`; we know Engineering (the Catapult) and Masonry, and field no
/// unit. Returns the game, the seat, its plan, our city and the target.
fn walled_war(defense: f64) -> (Game, AdvancedAi, StrategicPlan, u32, u32) {
    let mut g = Game::new_full(2, 40, 26, 79_301, 500, 0, false);
    g.current = 0;
    let settlers: Vec<_> = g
        .units
        .values()
        .filter(|u| u.kind == "settler")
        .map(|u| (u.owner, u.pos))
        .collect();
    for (owner, pos) in settlers {
        g.found_city_for(owner, pos, None);
    }
    let home = g.player_city_ids(0)[0];
    let target = g.player_city_ids(1)[0];
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.players[0]
        .techs
        .extend(["archery", "masonry", "engineering"].map(Name::new));
    g.players[0].gold = 500.0;
    g.players[0].gold_per_turn = 30.0;
    {
        let city = g.cities.get_mut(&target).unwrap();
        city.buildings
            .extend(["walls", "medieval_walls", "renaissance_walls"].map(Name::new));
        city.wall_hp = 300;
    }
    std::sync::Arc::make_mut(&mut g.observed_city_strength).insert(target, defense);
    g.turn = 125;
    g.at_war.insert((0, 1));
    let ai = AdvancedAi::targeting(VictoryTarget::Domination);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: Some(target),
        threatened_city: None,
        desired_cities: 1,
        assessed_turn: g.turn,
        rush: false,
    };
    (g, ai, plan, home, target)
}

fn armed(mut ai: AdvancedAi) -> AdvancedAi {
    ai
}

fn head_is_siege(g: &Game, cid: u32) -> bool {
    matches!(
        g.cities[&cid].queue.first(),
        Some(Item::Unit { unit }) if g.rules.units[unit].siege
    )
}

/// The reading: a Catapult (35) against a city of 70 strikes ~7.4 a shot,
/// and six take ~16 turns to breach 300 walls and take the city, so the
/// walls are hopeless; against 50 (~16.5 a shot) four finish in ~10, and
/// with Military Engineering's Trebuchet (45, ~11.0) five finish in ~12, so
/// neither is; breached walls never are; with no gun at all they are.
#[test]
fn the_reading_names_only_walls_nothing_we_can_field_opens() {
    let (g, _, _, _, target) = walled_war(70.0);
    let read = AdvancedAi::walls_nothing_breaches(&g, 0, target).expect("catapults cannot");
    assert_eq!((read.walls, read.city), (300, target));
    let hit = read.hit.expect("a buildable catapult");
    assert!(
        (hit - 30.0 * (-35.0_f64 / 25.0).exp()).abs() < 1e-9,
        "{hit}"
    );

    let (g, _, _, _, target) = walled_war(50.0);
    assert_eq!(AdvancedAi::walls_nothing_breaches(&g, 0, target), None);

    let (mut g, _, _, _, target) = walled_war(70.0);
    g.players[0]
        .techs
        .insert(crate::name!("military_engineering"));
    assert_eq!(
        AdvancedAi::walls_nothing_breaches(&g, 0, target),
        None,
        "the right-tier gun makes the siege viable"
    );

    let (mut g, _, _, _, target) = walled_war(70.0);
    g.cities.get_mut(&target).unwrap().wall_hp = 0;
    assert_eq!(AdvancedAi::walls_nothing_breaches(&g, 0, target), None);

    let (mut g, _, _, _, target) = walled_war(50.0);
    g.players[0].techs.remove(&crate::name!("engineering"));
    let read = AdvancedAi::walls_nothing_breaches(&g, 0, target).expect("no gun at all");
    assert_eq!(read.hit, None);
}

#[test]
fn fielded_bomber_and_siege_army_open_walls_that_raw_bombards_cannot() {
    let (mut g, _, _, home, target) = walled_war(90.0);
    g.players[0].techs.insert(crate::name!("metal_casting"));
    g.players[0]
        .strategic_resources
        .insert(crate::name!("niter"), 20.0);
    // Raw Bombard (55 CS) hits 7.4 against 90 CS walls: hopeless.
    assert!(AdvancedAi::walls_nothing_breaches(&g, 0, target).is_some());

    // A fielded Bombard Army (+17 CS = 72 CS) hits ~14.6 and opens the walls.
    let mut army_game = g.clone();
    let uid = army_game.spawn_test_unit("bombard", 0, army_game.cities[&home].pos);
    army_game.units.get_mut(&uid).unwrap().formation = 3;
    assert_eq!(
        AdvancedAi::walls_nothing_breaches(&army_game, 0, target),
        None,
        "a fielded Bombard Army should breach 90 CS walls"
    );

    // A fielded Bomber (110 bombard CS) also opens 90 CS walls.
    let mut bomber_game = g.clone();
    bomber_game.spawn_test_unit("bomber", 0, bomber_game.cities[&home].pos);
    assert_eq!(
        AdvancedAi::walls_nothing_breaches(&bomber_game, 0, target),
        None,
        "a fielded Bomber should breach 90 CS walls"
    );
}

/// A displaced gun's queue: off, it is taken back from the Monument; on, the
/// Monument keeps it while the walls are hopeless.
#[test]
fn hopeless_walls_take_no_queue_back() {
    let catapult = Item::Unit {
        unit: crate::name!("catapult"),
    };
    let monument = Item::Building {
        building: crate::name!("monument"),
    };
    for gene in [false, true] {
        let (mut g, ai, plan, home, _) = walled_war(70.0);
        let ai = if gene { armed(ai) } else { ai };
        g.cities.get_mut(&home).unwrap().queue = vec![monument.clone()];
        ai.restore_wall_breaker_queues(&mut g, 0, &plan, &[(home, catapult.clone())], None);
        let expected = if gene { &monument } else { &catapult };
        assert_eq!(g.cities[&home].queue.first(), Some(expected), "gene {gene}");
    }
}

/// `domination-target-gets-its-breaker` lays no breaker down for walls
/// nothing we field opens.
#[test]
fn hopeless_walls_claim_no_breaker() {
    for gene in [false, true] {
        let (mut g, mut ai, plan, home, _) = walled_war(70.0);
        ai.enable_domination_target_gets_its_breaker();
        let ai = if gene { armed(ai) } else { ai };
        let claim = ai.claim_domination_breaker(&mut g, 0, &plan);
        assert_eq!(claim.is_some(), !gene, "gene {gene}");
        assert_eq!(head_is_siege(&g, home), !gene, "gene {gene}");
    }
}
