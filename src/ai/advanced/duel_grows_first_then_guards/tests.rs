use super::*;
use crate::name;

fn at(col: i32, row: i32) -> Pos {
    crate::hex::offset_to_axial(col, row)
}

fn plan(turn: u32) -> StrategicPlan {
    StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: turn,
    }
}

/// `majors` majors at peace on plains with a row of mined hills between every
/// two, no unit standing: three strong cities of ours close together, one of
/// each rival's far away.
fn board(majors: usize, turn: u32) -> (Game, Vec<u32>) {
    let mut g = Game::new_full(majors, 48, 28, 109_120_801, 300, 0, false);
    for id in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(id);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = name!("plains");
        tile.feature = None;
        tile.hills = tile.pos.1 % 2 == 0;
        tile.improvement = tile.hills.then_some(name!("mine"));
        tile.resource = None;
    }
    let ours: Vec<u32> = [(6, 8), (10, 8), (8, 12)]
        .into_iter()
        .map(|(col, row)| g.found_city_for(0, at(col, row), None))
        .collect();
    for (other, spot) in (1..majors).zip([(34, 12), (34, 22)]) {
        g.found_city_for(other, at(spot.0, spot.1), None);
        g.record_contact(0, other);
    }
    g.current = 0;
    g.game_speed = crate::setup::GameSpeed::Online;
    g.turn = turn;
    for tech in ["mining", "masonry", "bronze_working", "construction"] {
        g.players[0].techs.insert(Name::new(tech));
    }
    g.players[0].civics.insert(name!("games_recreation"));
    g.players[0].gold = 600.0;
    for cid in &ours {
        // Two rings of ground each, or six citizens' work is all there is.
        for pos in g.wdisk(g.cities[cid].pos, 2) {
            let tile = g.map.tiles.get_mut(&pos).unwrap();
            if tile.owner_city.is_none() {
                tile.owner_city = Some(*cid);
                g.cities.get_mut(cid).unwrap().owned_tiles.push(pos);
            }
        }
        let city = g.cities.get_mut(cid).unwrap();
        city.pop = 10;
        city.queue.clear();
    }
    (g, ours)
}

fn on() -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.enable_duel_grows_first_then_guards();
    ai
}

fn walls() -> Item {
    Item::Building {
        building: name!("walls"),
    }
}

fn soldiers_queued(g: &Game, cities: &[u32]) -> usize {
    cities
        .iter()
        .filter(|cid| {
            matches!(g.cities[cid].queue.first(), Some(Item::Unit { unit })
                if g.rules.units[*unit].class == "military")
        })
        .count()
}

#[cfg(any())]
fn duel_grows_first_then_guards_is_a_native_opt_in_off_in_both_controllers() {
    super::super::test_support::opt_in_off_in_both_controllers(
        "duel-grows-first-then-guards",
        |ai| ai.duel_grows_first_then_guards,
    );
}

/// To turn 60 no city may start Walls during our turn,
/// and what the host had refused is back, unchanged, once the turn is over.
#[cfg(any())]
fn early_walls_are_held_for_the_turn_and_the_hosts_refusals_come_back() {
    let (mut g, ours) = board(2, 60);
    let refused = BTreeMap::from([(ours[0], BTreeSet::from(["building:monument".to_string()]))]);
    g.replace_blocked_production(refused.clone());
    assert!(g.can_produce(0, ours[1], &walls()));

    let held = on().hold_the_early_walls(&mut g, 0);
    assert!(held.is_some());
    assert!(ours.iter().all(|cid| !g.can_produce(0, *cid, &walls())));
    assert!(g.blocked_production[&ours[0]].contains("building:monument"));
    assert!(g.blocked_purchases[&ours[2]].contains("building:walls"));

    AdvancedAi::release_the_early_walls(&mut g, held);
    assert_eq!(*g.blocked_production, refused);
    assert!(g.blocked_purchases.is_empty());
    assert!(g.can_produce(0, ours[1], &walls()));
}

#[cfg(any())]
fn walls_are_free_after_the_opening_with_more_rivals_and_with_the_gene_off() {
    let (mut late, _) = board(2, 61);
    assert!(on().hold_the_early_walls(&mut late, 0).is_none());
    let (mut three, _) = board(3, 50);
    assert!(on().hold_the_early_walls(&mut three, 0).is_none());
    let (mut g, _) = board(2, 50);
    let off = AdvancedAi::targeting(VictoryTarget::Domination);
    assert!(off.hold_the_early_walls(&mut g, 0).is_none());
}

/// One city starts the Entertainment Complex, and only that city.
#[cfg(any())]
fn one_city_starts_toward_the_colosseum_at_mid_game() {
    let starts = |g: &Game, cities: &[u32]| {
        cities
            .iter()
            .filter(|cid| {
                matches!(g.cities[cid].queue.first(), Some(Item::District { district, .. })
                    if *district == "entertainment_complex")
            })
            .count()
    };
    let (mut early, ours) = board(2, 84);
    on().claim_the_colosseum(&mut early, 0);
    assert_eq!(starts(&early, &ours), 0, "not before turn 85");

    let (mut g, ours) = board(2, 85);
    let ai = on();
    let (_, item) = ai
        .next_colosseum_build(&g, 0)
        .expect("a city can make all three in time");
    assert!(matches!(item, Item::District { .. }));
    ai.claim_the_colosseum(&mut g, 0);
    assert_eq!(starts(&g, &ours), 1);
    ai.claim_the_colosseum(&mut g, 0);
    assert_eq!(starts(&g, &ours), 1, "the city that began goes on");

    let far = at(40, 4);
    g.map.tiles.get_mut(&far).unwrap().wonder = Some(name!("colosseum"));
    for cid in &ours {
        g.cities.get_mut(cid).unwrap().queue.clear();
    }
    ai.claim_the_colosseum(&mut g, 0);
    assert_eq!(starts(&g, &ours), 0, "nothing once the wonder stands");
}

/// The rival fields twelve Warriors to our none: idle cities train. A rival
/// without an army, or a turn too early, leaves them alone.
#[cfg(any())]
fn idle_cities_train_only_while_the_rivals_army_is_ahead() {
    let (mut g, ours) = board(2, 110);
    on().match_the_rivals_army(&mut g, 0, &plan(110));
    assert_eq!(soldiers_queued(&g, &ours), 0, "no army to match");

    for col in 30..36 {
        g.spawn_unit("warrior", 1, at(col, 14));
        g.spawn_unit("warrior", 1, at(col, 16));
    }
    let mut early = g.clone();
    early.turn = 109;
    on().match_the_rivals_army(&mut early, 0, &plan(109));
    assert_eq!(soldiers_queued(&early, &ours), 0, "not before turn 110");

    let mut threatened = plan(110);
    threatened.threatened_city = Some(ours[0]);
    on().match_the_rivals_army(&mut g, 0, &threatened);
    assert!(soldiers_queued(&g, &ours[1..]) > 0);
    assert!(
        g.cities[&ours[0]].queue.is_empty(),
        "the threatened city keeps its queue for its own defense"
    );
}

/// A Standard game has twice an Online game's turns; its deals run only half
/// as long again (`Game::standard_duration`), so that table is not the clock.
#[cfg(any())]
fn the_clock_doubles_at_standard_speed() {
    let (mut g, _) = board(2, 120);
    assert!(on().hold_the_early_walls(&mut g, 0).is_none());
    g.game_speed = crate::setup::GameSpeed::Standard;
    let held = on().hold_the_early_walls(&mut g, 0);
    assert!(held.is_some());
    AdvancedAi::release_the_early_walls(&mut g, held);
    g.turn = 121;
    assert!(on().hold_the_early_walls(&mut g, 0).is_none());
}

/// The live production hint is made on its own board, after the turn has given
/// the host's refusals back: it must hold the Walls again.
#[cfg(any())]
fn a_production_hint_names_no_early_walls() {
    for turn in [60, 61] {
        let (mut g, cities) = board(2, turn);
        g.at_war.insert((0, 1));
        let near = at(12, 8);
        for pos in g.map.neighbors(near).into_iter().take(3) {
            g.spawn_test_unit("swordsman", 1, pos);
        }
        // The host refuses every unit here, so the Walls are what is left.
        let units = g.rules.units.keys().map(|unit| {
            Game::production_block_key(&Item::Unit {
                unit: Name::new(unit),
            })
        });
        let refused = BTreeMap::from([(cities[1], units.collect())]);
        g.replace_blocked_production(refused);
        g.cities.get_mut(&cities[1]).unwrap().last_attacked = turn;
        let hint = |mut ai: AdvancedAi| {
            ai.base.book_pos = 4;
            ai.plan = Some(StrategicPlan {
                threatened_city: Some(cities[1]),
                ..plan(turn)
            });
            ai.preview_live_production(&g, 0, cities[1])
        };
        let off = AdvancedAi::targeting(VictoryTarget::Domination);
        assert_eq!(hint(off), Some(walls()), "turn {turn}");
        assert_eq!(hint(on()) == Some(walls()), turn == 61, "turn {turn}");
    }
}
