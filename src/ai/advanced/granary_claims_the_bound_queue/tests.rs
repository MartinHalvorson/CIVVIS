use super::*;
use crate::ai::advanced::near_rival_deterrence::DETERRENCE_START_STANDARD;

/// `players` majors (met when two), our capital founded at turn 40 with every
/// unit removed, Pottery known, the population at its housing, and 50
/// Production already banked on the Granary so it finishes inside the cap.
/// With two players the rival's city stands 5-10 tiles away. Returns the
/// game, our capital and the Granary item.
fn bound_capital(players: usize) -> Option<(Game, u32, Item)> {
    let mut game = Game::new_full(players, 32, 20, 936_221, 200, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")?;
    game.apply(0, &Action::FoundCity { unit: settler }).ok()?;
    for pid in 0..players {
        for uid in game.player_unit_ids(pid) {
            game.remove_unit(uid);
        }
    }
    let ours = game.player_city_ids(0)[0];
    if players > 1 {
        let home = game.cities[&ours].pos;
        let mut sites: Vec<Pos> = game
            .map
            .tiles
            .iter()
            .filter(|(pos, tile)| {
                (5..=10).contains(&game.wdist(**pos, home)) && !game.rules.is_water(tile)
            })
            .map(|(pos, _)| *pos)
            .collect();
        sites.sort();
        let site = *sites.first()?;
        game.place_city(1, site, None);
        game.players[0].met.insert(1);
        game.players[1].met.insert(0);
    }
    game.players[0].techs.insert(crate::name!("pottery"));
    game.players[0].techs.insert(crate::name!("bronze_working"));
    game.turn = game.standard_duration(DETERRENCE_START_STANDARD) + 5;
    let housing = game.city_housing(&game.cities[&ours]);
    let granary = Item::Building {
        building: crate::name!("granary"),
    };
    let city = game.cities.get_mut(&ours).unwrap();
    city.pop = (housing.ceil() as i32).max(2);
    city.queue.clear();
    city.production_progress
        .insert(Game::item_progress_key(&granary), 50.0);
    if !game.can_produce(0, ours, &granary) {
        return None;
    }
    Some((game, ours, granary))
}

fn armed() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_granary_claims_the_bound_queue();
    ai
}

fn head(game: &Game, cid: u32) -> Option<Item> {
    game.cities[&cid].queue.first().cloned()
}

fn queue(game: &mut Game, cid: u32, item: Item) {
    game.cities.get_mut(&cid).unwrap().queue = vec![item];
}

fn unit(name: &str) -> Item {
    Item::Unit {
        unit: Name::new(name),
    }
}

#[cfg(any())]
fn a_newly_idle_native_frontier_leaves_the_raid_wall_ahead_of_its_granary() {
    let mut g = Game::new_full(2, 24, 16, 96_170, 250, 0, true);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.hills = false;
        tile.feature = None;
    }
    g.barb_camps.clear();
    g.barb_camp_guards.clear();
    g.difficulty = "deity".into();
    g.map_script = crate::setup::MapScript::Pangaea;
    g.victory_conditions = crate::game::VictoryConditions::parse("domination,score").unwrap();
    g.game_speed = crate::setup::GameSpeed::Online;
    g.turn = 81;
    g.found_city_for(0, (4, 5), None);
    let city = g.found_city_for(0, (9, 5), None);
    g.found_city_for(1, (17, 7), None);
    g.players[0].met.insert(1);
    g.players[1].met.insert(0);
    g.at_war.insert((0, 1));
    g.host_observed = std::sync::Arc::new(g.wdisk((9, 5), 6).into_iter().collect());
    std::sync::Arc::make_mut(&mut g.observed_city_max_wall_hp).insert(city, 0);
    g.players[0].techs.insert(crate::name!("pottery"));
    g.players[0].techs.insert(crate::name!("masonry"));
    let housing = g.city_housing(&g.cities[&city]);
    g.cities.get_mut(&city).unwrap().pop = housing.ceil() as i32;
    let wall = Item::Building {
        building: crate::name!("walls"),
    };
    let granary = Item::Building {
        building: crate::name!("granary"),
    };
    let wall_key = Game::production_block_key(&wall);
    std::sync::Arc::make_mut(&mut g.host_buildable).insert(
        city,
        [
            (
                wall_key.clone(),
                crate::game::HostMenuEntry {
                    cost: Some(40.0),
                    turns: Some(6.0),
                },
            ),
            (
                Game::production_block_key(&granary),
                crate::game::HostMenuEntry {
                    cost: Some(35.0),
                    turns: Some(5.0),
                },
            ),
        ]
        .into_iter()
        .collect(),
    );
    let camp = (11, 5);
    g.barb_camps.insert(camp, 0);
    g.spawn_test_unit("warrior", 0, (9, 5));
    // Leave no expansion claim on this queue. This small fixture has room
    // to expand even though Durocortorum did not need to release a Settler.
    g.spawn_test_unit("settler", 0, (4, 5));
    let ai = armed();
    let plan = ai.assess(&g, 0);
    assert!(!ai.base.settler_due(&g, 0, city, 2, 1));
    assert_eq!(
        ai.base.barbarian_defense_item(&g, 0, city),
        Some(wall.clone())
    );
    assert!(ai.bound_granary_item(&g, 0, city, &plan).is_some());
    assert!(ai.bound_granary_yields_to_raid_wall(&g, 0, city));
    let mut exposed = g.clone();
    ai.claim_bound_granaries(&mut exposed, 0, &plan);
    assert_eq!(head(&exposed, city), None);
    queue(&mut exposed, city, wall.clone());
    exposed.barb_camps.remove(&camp);
    ai.claim_bound_granaries(&mut exposed, 0, &plan);
    assert_eq!(head(&exposed, city), Some(wall));

    for control in ["no camp", "not at war", "missing quote", "wrong profile"] {
        let mut safe = g.clone();
        match control {
            "no camp" => {
                safe.barb_camps.remove(&camp);
            }
            "not at war" => {
                safe.at_war.remove(&(0, 1));
            }
            "missing quote" => {
                std::sync::Arc::make_mut(&mut safe.host_buildable)
                    .get_mut(&city)
                    .unwrap()
                    .remove(&wall_key);
            }
            "wrong profile" => safe.victory_conditions.culture = true,
            _ => unreachable!(),
        }
        if control != "not at war" {
            assert!(
                !ai.bound_granary_yields_to_raid_wall(&safe, 0, city),
                "{control}"
            );
        }
        ai.claim_bound_granaries(&mut safe, 0, &plan);
        assert_eq!(head(&safe, city), Some(granary.clone()), "{control}");
    }
}

#[cfg(any())]
fn a_visible_barbarian_scout_does_not_trade_a_paid_archer_for_a_granary() {
    let mut g = Game::new_full(1, 24, 16, 96_170, 250, 0, true);
    let uids: Vec<_> = g.units.keys().copied().collect();
    for uid in uids {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    g.barb_camp_guards.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.hills = false;
        tile.feature = None;
    }
    g.game_speed = crate::setup::GameSpeed::Online;
    g.turn = 23;
    let city = g.found_city_for(0, (5, 5), None);
    g.players[0].techs.insert(crate::name!("pottery"));
    g.players[0].techs.insert(crate::name!("archery"));
    let house = g.city_housing(&g.cities[&city]).ceil() as i32;
    g.cities.get_mut(&city).unwrap().pop = house;
    let archer = unit("archer");
    let granary = Item::Building {
        building: crate::name!("granary"),
    };
    let host_quote = |cost, turns| crate::game::HostMenuEntry {
        cost: Some(cost),
        turns: Some(turns),
    };
    let archer_key = Game::production_block_key(&archer);
    std::sync::Arc::make_mut(&mut g.host_buildable).insert(
        city,
        [
            (archer_key.clone(), host_quote(30.0, 4.0)),
            (Game::production_block_key(&granary), host_quote(35.0, 9.0)),
        ]
        .into_iter()
        .collect(),
    );
    queue(&mut g, city, archer.clone());
    let paid = Game::item_progress_key(&archer);
    g.cities
        .get_mut(&city)
        .unwrap()
        .production_progress
        .insert(paid.clone(), 17.0);
    let ai = armed();
    let plan = ai.assess(&g, 0);
    assert!(plan.threatened_city.is_none());
    assert_eq!(g.item_cost_for_city(0, city, &archer), 30.0);
    assert_eq!(g.item_invested_production(city, &archer), 17.0);
    assert!(ai.bound_granary_item(&g, 0, city, &plan).is_some());
    let mut clear = g.clone();
    ai.claim_bound_granaries(&mut clear, 0, &plan);
    assert_eq!(head(&clear, city), Some(granary));

    let barb = g.barb_pid.unwrap();
    let scout = g.spawn_test_unit("scout", barb, (6, 5));
    assert!(g.player_can_see(0, (6, 5)));
    assert!(g.wdist((5, 5), (6, 5)) <= 2);
    ai.claim_bound_granaries(&mut g, 0, &plan);
    assert_eq!(head(&g, city), Some(archer.clone()));
    assert_eq!(g.item_invested_production(city, &archer), 17.0);

    let mut unpaid = g.clone();
    unpaid
        .cities
        .get_mut(&city)
        .unwrap()
        .production_progress
        .insert(paid, 0.0);
    assert!(AdvancedAi::bound_granary_may_defer(
        &unpaid, 0, city, &archer, false
    ));

    let mut slow = g.clone();
    std::sync::Arc::make_mut(&mut slow.host_buildable)
        .get_mut(&city)
        .unwrap()
        .get_mut(&archer_key)
        .unwrap()
        .turns = Some(5.0);
    assert!(AdvancedAi::bound_granary_may_defer(
        &slow, 0, city, &archer, false
    ));

    g.relocate(scout, (8, 5));
    assert!(g.wdist((5, 5), (8, 5)) > 2);
    assert!(AdvancedAi::bound_granary_may_defer(
        &g, 0, city, &archer, false
    ));
}

/// The blocked case: a housing-bound capital training a routine Warrior, and
/// an idle one with no Settler due, put the Granary first; off, nothing
/// moves; with the Granary built, nothing moves either.
#[cfg(any())]
fn a_bound_city_claims_its_granary_over_a_routine_unit() {
    let Some((game, capital, granary)) = bound_capital(1) else {
        panic!("fixture: a capital that can build its Granary");
    };
    let mut busy = game.clone();
    queue(&mut busy, capital, unit("warrior"));

    let stock = AdvancedAi::new();
    let mut off = busy.clone();
    let plan = stock.assess(&off, 0);
    stock.claim_bound_granaries(&mut off, 0, &plan);
    assert_eq!(head(&off, capital), Some(unit("warrior")), "off: no claim");

    let ai = armed();
    let mut on = busy.clone();
    let plan = ai.assess(&on, 0);
    ai.claim_bound_granaries(&mut on, 0, &plan);
    assert_eq!(
        head(&on, capital),
        Some(granary.clone()),
        "the Granary goes first"
    );

    // An idle queue with a Settler due is left to the Settler step; with a
    // Settler already walking, the idle queue takes the Granary.
    let mut due = game.clone();
    let plan = ai.assess(&due, 0);
    let settler_due = ai.base.settler_due(&due, 0, capital, 1, 0);
    ai.claim_bound_granaries(&mut due, 0, &plan);
    if settler_due {
        assert_eq!(
            head(&due, capital),
            None,
            "a due Settler keeps the idle queue"
        );
    }
    let mut idle = game.clone();
    let home = idle.cities[&capital].pos;
    idle.spawn_unit("settler", 0, home);
    assert!(
        !ai.base.settler_due(&idle, 0, capital, 1, 1),
        "fixture: a Settler walking"
    );
    let plan = ai.assess(&idle, 0);
    ai.claim_bound_granaries(&mut idle, 0, &plan);
    assert_eq!(
        head(&idle, capital),
        Some(granary.clone()),
        "an idle queue takes it"
    );

    let mut built = busy.clone();
    built
        .cities
        .get_mut(&capital)
        .unwrap()
        .buildings
        .push(crate::name!("granary"));
    let plan = ai.assess(&built, 0);
    ai.claim_bound_granaries(&mut built, 0, &plan);
    assert_eq!(
        head(&built, capital),
        Some(unit("warrior")),
        "a built Granary claims nothing"
    );
}

/// A Settler (which relieves the housing), the faith defence's Shrine, a
/// freshly attacked city and a city with room to grow keep their queues.
#[cfg(any())]
fn a_settler_an_attacked_city_and_an_unbound_city_keep_their_queues() {
    let Some((game, capital, _granary)) = bound_capital(1) else {
        panic!("fixture: a capital that can build its Granary");
    };
    let ai = armed();

    let mut settling = game.clone();
    queue(&mut settling, capital, unit("settler"));
    let plan = ai.assess(&settling, 0);
    ai.claim_bound_granaries(&mut settling, 0, &plan);
    assert_eq!(
        head(&settling, capital),
        Some(unit("settler")),
        "the Settler stays"
    );

    let mut shrine = game.clone();
    let faith = Item::Building {
        building: crate::name!("shrine"),
    };
    queue(&mut shrine, capital, faith.clone());
    let plan = ai.assess(&shrine, 0);
    ai.claim_bound_granaries(&mut shrine, 0, &plan);
    assert_eq!(
        head(&shrine, capital),
        Some(faith),
        "the faith defence's Shrine stays"
    );

    let mut attacked = game.clone();
    queue(&mut attacked, capital, unit("warrior"));
    let turn = attacked.turn;
    attacked.cities.get_mut(&capital).unwrap().last_attacked = turn;
    let plan = ai.assess(&attacked, 0);
    ai.claim_bound_granaries(&mut attacked, 0, &plan);
    assert_eq!(
        head(&attacked, capital),
        Some(unit("warrior")),
        "an attacked city keeps its unit"
    );

    let mut roomy = game.clone();
    queue(&mut roomy, capital, unit("warrior"));
    let housing = roomy.city_housing(&roomy.cities[&capital]);
    if housing >= 3.0 {
        roomy.cities.get_mut(&capital).unwrap().pop = (housing.floor() as i32 - 2).max(1);
        let plan = ai.assess(&roomy, 0);
        ai.claim_bound_granaries(&mut roomy, 0, &plan);
        assert_eq!(
            head(&roomy, capital),
            Some(unit("warrior")),
            "room to grow: no claim"
        );
    }
}

/// At war with a major the military unit keeps its queue; a Monument still
/// waits for the Granary.
#[cfg(any())]
fn at_war_a_unit_keeps_its_queue_but_a_monument_waits() {
    let Some((mut game, capital, granary)) = bound_capital(2) else {
        panic!("fixture: two majors and a capital that can build its Granary");
    };
    game.at_war.insert((0, 1));
    let ai = armed();

    let mut unit_head = game.clone();
    queue(&mut unit_head, capital, unit("warrior"));
    let plan = ai.assess(&unit_head, 0);
    ai.claim_bound_granaries(&mut unit_head, 0, &plan);
    assert_eq!(
        head(&unit_head, capital),
        Some(unit("warrior")),
        "a war unit stays"
    );

    let mut monument = game.clone();
    let item = Item::Building {
        building: crate::name!("monument"),
    };
    queue(&mut monument, capital, item);
    let plan = ai.assess(&monument, 0);
    if plan.threatened_city != Some(capital) {
        ai.claim_bound_granaries(&mut monument, 0, &plan);
        assert_eq!(
            head(&monument, capital),
            Some(granary),
            "the Monument waits"
        );
    }
}

/// The deterrent leaves the claimed Granary alone: with
/// `near-rival-deterrence` armed and a neighbour at peace out-gunning us, the
/// only city keeps its Granary under the gene and trains the deterrent
/// without it.
#[cfg(any())]
fn the_deterrent_leaves_a_claimed_granary_alone() {
    let Some((mut game, capital, granary)) = bound_capital(2) else {
        panic!("fixture: two majors and a capital that can build its Granary");
    };
    std::sync::Arc::make_mut(&mut game.observed_military_power).insert(0, 100.0);
    std::sync::Arc::make_mut(&mut game.observed_military_power).insert(1, 200.0);
    // The fixture's 50 banked leave the Granary more than a turn of
    // Production short, so the deterrent may displace it without the gene.
    queue(&mut game, capital, granary.clone());

    let mut deterrence_only = AdvancedAi::new();
    deterrence_only.enable_near_rival_deterrence();
    let mut off = game.clone();
    let plan = deterrence_only.assess(&off, 0);
    deterrence_only.claim_deterrence_unit(&mut off, 0, &plan);
    assert_ne!(
        head(&off, capital),
        Some(granary.clone()),
        "off: the deterrent displaces it"
    );

    let mut both = armed();
    both.enable_near_rival_deterrence();
    let mut on = game.clone();
    let plan = both.assess(&on, 0);
    assert!(
        both.bound_granary_holds(&on, 0, capital, &plan, &granary),
        "the claim holds"
    );
    both.claim_deterrence_unit(&mut on, 0, &plan);
    assert_eq!(head(&on, capital), Some(granary), "on: the Granary stays");
}

/// Registered as a version-less opt-in, off in the stock controller.
#[cfg(any())]
fn the_gene_is_an_opt_in_off_by_default() {
    let gene = crate::ai::advanced::genes::GENES
        .iter()
        .find(|gene| gene.tag == "granary-claims-the-bound-queue")
        .expect("registered");
    assert!(matches!(gene.kind, crate::ai::advanced::genes::Kind::OptIn));
    assert!(!AdvancedAi::new().granary_claims_the_bound_queue);
}

/// Live Game 3 (Medina t138-141): `granary-claims-the-bound-queue` and
/// `plaza-serves-the-scientist-3` ping-ponged twice per turn because
/// `bound_granary_may_defer` deferred the Government Plaza while the Plaza
/// claim deferred the Granary. The Granary leaves the Government Plaza and its
/// tier buildings alone, matching `capped_aqueduct_may_defer`.
#[cfg(any())]
fn bound_granary_does_not_displace_government_plaza_or_its_buildings() {
    let Some((mut g, capital, _granary)) = bound_capital(1) else {
        panic!("fixture: bound capital");
    };
    let site = g
        .nbrs(g.cities[&capital].pos)
        .into_iter()
        .find(|pos| g.map.get(*pos).is_some_and(|t| !g.rules.is_water(t)))
        .expect("land plot");
    let plaza = Item::District {
        district: crate::name!("government_plaza"),
        pos: site,
    };
    let hall = Item::Building {
        building: crate::name!("ancestral_hall"),
    };
    assert!(!AdvancedAi::bound_granary_may_defer(
        &g, 0, capital, &plaza, false
    ));
    assert!(!AdvancedAi::bound_granary_may_defer(
        &g, 0, capital, &hall, false
    ));
    queue(&mut g, capital, plaza.clone());
    let ai = armed();
    let plan = ai.assess(&g, 0);
    ai.claim_bound_granaries(&mut g, 0, &plan);
    assert_eq!(head(&g, capital), Some(plaza));
}

/// Live Game 4 (Nicomedia t60): `claim_bound_granaries` displaced an invested
/// Archer with 2.0 turns left, only for `claim_near_done_work_finishes` to
/// immediately put the Archer back 3x on the same turn. Planning seats with
/// `near-done-work-finishes` leave near-done invested heads alone, while
/// frozen rivals stay bit-identical.
#[cfg(any())]
fn bound_granary_spares_near_done_invested_head_for_planning_seats() {
    let Some((mut g, capital, granary)) = bound_capital(1) else {
        panic!("fixture: bound capital");
    };
    let scout = Item::Unit {
        unit: crate::name!("scout"),
    };
    let cost = g.item_cost_for_city(0, capital, &scout);
    let prod = g.city_yields(capital).production.max(1.0);
    // Invest enough production that ~1.5 turns remain (> 1.0t, <= 2.0t).
    let invested = (cost - prod * 1.5).max(1.0);
    queue(&mut g, capital, scout.clone());
    g.cities.get_mut(&capital).unwrap().production = invested;

    let mut ai = armed();
    ai.enable_near_done_work_finishes();
    let plan = ai.assess(&g, 0);

    let mut live = g.clone();
    ai.claim_bound_granaries(&mut live, 0, &plan);
    assert_eq!(
        head(&live, capital),
        Some(scout.clone()),
        "planning seat spares invested 1.5-turn head instead of ping-ponging with near-done-work-finishes"
    );

    let mut frozen_ai = ai;
    frozen_ai.set_rival_rules_frozen();
    let mut frozen = g;
    frozen_ai.claim_bound_granaries(&mut frozen, 0, &plan);
    assert_eq!(
        head(&frozen, capital),
        Some(granary),
        "frozen rival keeps pre-fix behavior"
    );
}

#[cfg(any())]
fn bound_granary_yields_when_domination_monument_would_reclaim_and_keeps_frozen_parity() {
    let Some((mut g, capital, granary)) = bound_capital(1) else {
        panic!("fixture: bound capital");
    };
    g.players[0].civ = "Gran Colombia".into();
    g.cities
        .get_mut(&capital)
        .unwrap()
        .buildings
        .retain(|b| *b != crate::name!("monument"));
    g.barb_camps.clear();
    let home = g.cities[&capital].pos;
    let second_site = g
        .map
        .tiles
        .iter()
        .filter(|(pos, tile)| (5..=8).contains(&g.wdist(**pos, home)) && !g.rules.is_water(tile))
        .map(|(pos, _)| *pos)
        .min()
        .expect("fixture: second city site");
    g.place_city(0, second_site, None);
    g.cities
        .get_mut(&capital)
        .unwrap()
        .production_progress
        .clear();
    std::sync::Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
        capital,
        crate::rules::Yields {
            production: 10.0,
            ..Default::default()
        },
    );
    g.board_written();
    let warrior = unit("warrior");
    queue(&mut g, capital, warrior.clone());

    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.enable_granary_claims_the_bound_queue();
    ai.enable_domination_seat_raises_its_culture();
    let plan = ai.assess(&g, 0);
    assert!(
        ai.bound_granary_item(&g, 0, capital, &plan).is_some(),
        "fixture: housing-bound capital is eligible for a Granary"
    );
    assert!(
        ai.domination_monument_item(&g, 0, capital, &plan).is_some(),
        "fixture: capital is eligible for domination-seat-raises-its-culture"
    );
    assert!(
        ai.domination_monument_passes(&g, 0, capital, &granary, true)
            .is_some(),
        "fixture: Domination Monument would immediately overwrite the Granary"
    );

    let mut live = g.clone();
    ai.claim_bound_granaries(&mut live, 0, &plan);
    assert_eq!(
        head(&live, capital),
        Some(warrior),
        "planning seat skips writing Granary right before domination-seat-raises-its-culture overwrites it"
    );

    let mut frozen_ai = ai;
    frozen_ai.set_rival_rules_frozen();
    let mut frozen = g;
    frozen_ai.claim_bound_granaries(&mut frozen, 0, &plan);
    assert_eq!(
        head(&frozen, capital),
        Some(granary),
        "frozen rival preserves pre-fix Granary claim"
    );
}

#[cfg(any())]
fn granary_skips_held_spaceport_and_keeps_frozen_parity() {
    let Some((mut g, capital, granary)) = bound_capital(1) else {
        return;
    };
    g.victory_conditions.science = true;
    g.max_turns = 100_000;
    g.players[0].techs.insert(crate::name!("rocketry"));
    let center = g.cities[&capital].pos;
    let pad_plot = g.cities[&capital]
        .owned_tiles
        .iter()
        .copied()
        .find(|&pos| pos != center && g.map.tiles[&pos].district.is_none())
        .expect("fixture: owned non-center plot for Spaceport");
    {
        let tile = g.map.tiles.get_mut(&pad_plot).unwrap();
        tile.terrain = crate::name!("grassland");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
        tile.wonder = None;
        tile.district_foundation = Some(crate::world::DistrictFoundation {
            district: crate::name!("spaceport"),
            cost: 900.0,
        });
    }
    let pad = Item::District {
        district: crate::name!("spaceport"),
        pos: pad_plot,
    };
    g.cities.get_mut(&capital).unwrap().queue = vec![pad.clone()];
    g.cities
        .get_mut(&capital)
        .unwrap()
        .production_progress
        .insert(Game::item_progress_key(&pad), 10.0);
    g.board_written();

    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_granary_claims_the_bound_queue();
    ai.enable_launch_pad_holds_its_queue();
    let plan = ai.assess(&g, 0);
    assert!(
        g.can_produce(0, capital, &pad),
        "fixture: capital can produce the queued Spaceport"
    );
    assert!(
        ai.launch_pad_holds_city(&g, 0, capital),
        "fixture: launch-pad-holds-its-queue holds capital's Spaceport"
    );
    assert!(
        ai.bound_granary_item(&g, 0, capital, &plan).is_some(),
        "fixture: housing-bound capital is eligible for a Granary"
    );

    let mut live = g.clone();
    ai.claim_bound_granaries(&mut live, 0, &plan);
    assert_eq!(
        head(&live, capital),
        Some(pad),
        "planning seat spares held Spaceport instead of bouncing Granary <-> Spaceport"
    );

    let mut frozen_ai = ai;
    frozen_ai.set_rival_rules_frozen();
    let mut frozen = g;
    frozen_ai.claim_bound_granaries(&mut frozen, 0, &plan);
    assert_eq!(
        head(&frozen, capital),
        Some(granary),
        "frozen rival preserves pre-fix Granary claim"
    );
}

#[cfg(any())]
fn granary_skips_first_campus_reclaim_and_keeps_frozen_parity() {
    let Some((mut g, capital, granary)) = bound_capital(1) else {
        return;
    };
    g.players[0].techs.insert(crate::name!("writing"));
    g.cities.get_mut(&capital).unwrap().pop = g.cities[&capital].pop.max(4);
    g.cities
        .get_mut(&capital)
        .unwrap()
        .production_progress
        .clear();
    std::sync::Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
        capital,
        crate::rules::Yields {
            production: 10.0,
            ..Default::default()
        },
    );
    g.board_written();
    let warrior = unit("warrior");
    queue(&mut g, capital, warrior.clone());

    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_granary_claims_the_bound_queue();
    ai.enable_science_campus_and_library_pass_the_claims();
    let plan = ai.assess(&g, 0);
    assert!(
        ai.bound_granary_item(&g, 0, capital, &plan).is_some(),
        "fixture: housing-bound capital is eligible for a Granary"
    );
    assert!(
        ai.campus_and_library_will_reclaim(&g, 0, capital, &plan, &granary),
        "fixture: first Campus will immediately overwrite the Granary"
    );

    let mut live = g.clone();
    ai.claim_bound_granaries(&mut live, 0, &plan);
    assert_eq!(
        head(&live, capital),
        Some(warrior),
        "planning seat skips writing Granary right before campus-and-library-before-the-claims overwrites it"
    );

    let mut frozen_ai = ai;
    frozen_ai.set_rival_rules_frozen();
    let mut frozen = g;
    frozen_ai.claim_bound_granaries(&mut frozen, 0, &plan);
    assert_eq!(
        head(&frozen, capital),
        Some(granary),
        "frozen rival preserves pre-fix Granary claim"
    );
}

#[cfg(any())]
fn recovery_siege_yields_peacetime_claims_and_keeps_frozen_parity() {
    let Some((mut g, capital, granary)) = bound_capital(2) else {
        panic!("fixture: two majors and a capital that can build its Granary");
    };
    g.at_war.insert((0, 1));
    g.board_written();

    let make_ai = || {
        let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
        ai.enable_granary_claims_the_bound_queue();
        ai.enable_aqueduct_claims_the_capped_queue();
        ai.enable_campus_building_claims_the_queue();
        ai.enable_trader_fills_the_idle_route();
        ai.enable_besieged_capital_holds_the_chest();
        ai
    };
    let ai = make_ai();

    // Another city is threatened during a losing defensive war: even though
    // `capital` is not `plan.threatened_city`, peacetime claims yield so the
    // Recovery governor can train defenders there instead of a Granary.
    let mut plan = ai.assess(&g, 0);
    plan.strategy = GrandStrategy::Recovery;
    plan.threatened_city = Some(capital + 1);
    assert!(ai.recovery_siege_holds_peacetime_claims(&g, 0, &plan));
    assert!(ai.bound_granary_item(&g, 0, capital, &plan).is_none());
    assert!(!ai.bound_granary_holds(&g, 0, capital, &plan, &granary));
    assert!(ai.capped_aqueduct_item(&g, 0, capital, &plan).is_none());
    assert!(ai
        .campus_building_claim_item(&g, 0, capital, &plan)
        .is_none());
    assert!(!ai.idle_route_trader_holds(
        &g,
        0,
        capital,
        &plan,
        &Item::Unit {
            unit: crate::name!("trader"),
        },
    ));

    let builder = unit("builder");
    queue(&mut g, capital, builder.clone());

    let mut live = g.clone();
    ai.claim_bound_granaries(&mut live, 0, &plan);
    assert_eq!(
        head(&live, capital),
        Some(builder),
        "planning seat does not claim Granary during besieged Recovery"
    );

    // A frozen rival chair preserves the pre-fix Granary claim.
    let mut frozen_ai = make_ai();
    frozen_ai.set_rival_rules_frozen();
    assert!(!frozen_ai.recovery_siege_holds_peacetime_claims(&g, 0, &plan));
    let mut frozen = g.clone();
    frozen_ai.claim_bound_granaries(&mut frozen, 0, &plan);
    assert_eq!(
        head(&frozen, capital),
        Some(granary.clone()),
        "frozen rival preserves pre-fix Granary claim"
    );

    // Without an active Recovery siege (Expansion at war), the Granary stays.
    plan.strategy = GrandStrategy::Expansion;
    assert!(!ai.recovery_siege_holds_peacetime_claims(&g, 0, &plan));
    assert!(ai.bound_granary_item(&g, 0, capital, &plan).is_some());

    // A damaged original capital under major war triggers the same hold even
    // when `plan.threatened_city` is unset.
    plan.strategy = GrandStrategy::Recovery;
    plan.threatened_city = None;
    assert!(!ai.recovery_siege_holds_peacetime_claims(&g, 0, &plan));
    g.cities.get_mut(&capital).unwrap().hp = 120;
    assert!(ai.recovery_siege_holds_peacetime_claims(&g, 0, &plan));
    assert!(ai.bound_granary_item(&g, 0, capital, &plan).is_none());
    assert_eq!(head(&frozen, capital), Some(granary));
}

#[cfg(any())]
fn planning_bound_granary_spares_core_specialty_districts_and_buildings_with_frozen_parity() {
    let Some((mut g, capital, granary)) = bound_capital(2) else {
        panic!("fixture: two majors and a capital that can build its Granary");
    };
    g.players[0].techs.insert(crate::name!("writing"));
    let campus = crate::ai::BasicAi::first_campus_item(&g, 0, capital)
        .expect("fixture: capital can place a Campus");
    queue(&mut g, capital, campus.clone());

    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_granary_claims_the_bound_queue();
    let plan = ai.assess(&g, 0);

    let mut live = g.clone();
    ai.claim_bound_granaries(&mut live, 0, &plan);
    assert_eq!(
        head(&live, capital),
        Some(campus.clone()),
        "planning seat does not let a bound Granary displace a Campus in progress"
    );

    let mut frozen_ai = ai.clone();
    frozen_ai.set_rival_rules_frozen();
    let mut frozen = g.clone();
    frozen_ai.claim_bound_granaries(&mut frozen, 0, &plan);
    assert_eq!(
        head(&frozen, capital),
        Some(granary.clone()),
        "frozen rival preserves legacy Granary preemption over Campus"
    );

    // Same protection for a Library in progress.
    let library = Item::Building {
        building: crate::name!("library"),
    };
    let cap_pos = g.cities[&capital].pos;
    g.cities
        .get_mut(&capital)
        .unwrap()
        .districts
        .insert(crate::name!("campus"), cap_pos);
    queue(&mut g, capital, library.clone());
    let mut live_lib = g.clone();
    ai.claim_bound_granaries(&mut live_lib, 0, &plan);
    assert_eq!(
        head(&live_lib, capital),
        Some(library),
        "planning seat does not let a bound Granary displace a Library in progress"
    );
    let mut frozen_lib = g;
    frozen_ai.claim_bound_granaries(&mut frozen_lib, 0, &plan);
    assert_eq!(
        head(&frozen_lib, capital),
        Some(granary),
        "frozen rival preserves legacy Granary preemption over Library"
    );
}
