use super::*;
use crate::ai::advanced::GrandStrategy;

/// A capital of population 7 with Writing and State Workforce, and two
/// more cities of ours, every queue empty.
fn board() -> (Game, u32, Vec<u32>, StrategicPlan) {
    let mut g = Game::new_full(
        2,
        24,
        16,
        crate::rng::fixture_seed("CAPITALCAMPUS", 91_773),
        250,
        0,
        false,
    );
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| g.units[unit].kind == "settler")
        .unwrap();
    g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let capital = g.player_city_ids(0)[0];
    let center = g.cities[&capital].pos;
    let mut others = Vec::new();
    for (dq, dr) in [(5, 0), (-5, 0), (0, 5), (0, -5), (5, -5), (-5, 5)] {
        if others.len() == 2 {
            break;
        }
        let pos = (center.0 + dq, center.1 + dr);
        let fits = g.map.tiles.get(&pos).is_some_and(|tile| {
            tile.owner_city.is_none() && !g.rules.is_water(tile) && g.rules.is_passable(tile)
        });
        if fits {
            others.push(g.place_city(0, pos, None));
        }
    }
    assert_eq!(others.len(), 2, "the fixture needs two more cities");
    g.players[0].techs.insert(crate::name!("writing"));
    g.players[0].civics.insert(crate::name!("state_workforce"));
    g.players[0].gold = 500.0;
    g.players[0].gold_per_turn = 5.0;
    for cid in g.player_city_ids(0) {
        let city = g.cities.get_mut(&cid).unwrap();
        city.pop = 7;
        city.queue.clear();
    }
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: None,
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: g.turn,
        rush: false,
    };
    (g, capital, others, plan)
}

fn leads_with(g: &Game, cid: u32, family: &str) -> bool {
    match g.cities[&cid].queue.first() {
        Some(Item::District { district, .. }) => g.district_family(*district) == family,
        Some(Item::Building { building }) => building == family,
        _ => false,
    }
}

fn place_district(g: &mut Game, cid: u32, district: crate::name::Name) {
    let center = g.cities[&cid].pos;
    let site = g.cities[&cid]
        .owned_tiles
        .iter()
        .copied()
        .find(|position| {
            let tile = &g.map.tiles[position];
            *position != center
                && tile.district.is_none()
                && !g.rules.is_water(tile)
                && g.rules.is_passable(tile)
        })
        .unwrap();
    g.map.tiles.get_mut(&site).unwrap().district = Some(district);
    g.cities
        .get_mut(&cid)
        .unwrap()
        .districts
        .insert(district, site);
}

/// Off by default; on, the idle capital queues its first Campus, and once
/// the Campus stands, its Library.
#[cfg(any())]
fn the_idle_capital_queues_its_campus_then_its_library() {
    let (g, capital, _, plan) = board();
    let mut ai = AdvancedAi::new();
    ai.base.w.city_target = 1.0;

    let mut off = g.clone();
    ai.claim_capital_campus(&mut off, 0, &plan);
    assert!(off.cities[&capital].queue.is_empty(), "off by default");

    ai.enable_capital_campus_before_the_plaza();
    let mut on = g.clone();
    ai.claim_capital_campus(&mut on, 0, &plan);
    assert!(
        leads_with(&on, capital, "campus"),
        "queue: {:?}",
        on.cities[&capital].queue
    );

    let mut standing = g.clone();
    place_district(&mut standing, capital, crate::name!("campus"));
    ai.claim_capital_campus(&mut standing, 0, &plan);
    assert!(
        leads_with(&standing, capital, "library"),
        "queue: {:?}",
        standing.cities[&capital].queue
    );
}

/// The guards the Plaza claim keeps: a capital due a Settler, a threatened
/// capital, an open Prophet race and an empire of fewer than three cities
/// leave the capital alone.
#[cfg(any())]
fn the_capital_keeps_its_settler_its_defence_and_the_race() {
    let (g, capital, others, plan) = board();
    let mut ai = AdvancedAi::new();
    ai.enable_capital_campus_before_the_plaza();

    // Short of its city target the capital is due a Settler.
    ai.base.w.city_target = 12.0;
    let mut due = g.clone();
    ai.claim_capital_campus(&mut due, 0, &plan);
    assert!(
        due.cities[&capital].queue.is_empty(),
        "a due Settler keeps it"
    );
    ai.base.w.city_target = 1.0;

    let mut threatened = g.clone();
    let mut held = plan.clone();
    held.threatened_city = Some(capital);
    ai.claim_capital_campus(&mut threatened, 0, &held);
    assert!(
        threatened.cities[&capital].queue.is_empty(),
        "a threatened capital defends"
    );

    ai.base.enter_prophet_race = true;
    let mut race = g.clone();
    ai.claim_capital_campus(&mut race, 0, &plan);
    assert!(
        race.cities[&capital].queue.is_empty(),
        "an open Prophet race goes first"
    );
    ai.base.enter_prophet_race = false;

    let mut small = g.clone();
    small.cities.remove(&others[1]);
    ai.claim_capital_campus(&mut small, 0, &plan);
    assert!(
        small.cities[&capital].queue.is_empty(),
        "the opening keeps its capital"
    );
}

/// With both genes on, the capital takes its Campus and the empire's first
/// Plaza goes to another idle city the same turn; with this gene off the
/// Plaza takes the capital, as before.
#[cfg(any())]
fn the_plaza_goes_to_another_city_while_the_capital_builds_its_campus() {
    let (g, capital, others, plan) = board();
    let mut ai = AdvancedAi::new();
    ai.base.w.city_target = 1.0;
    ai.enable_plaza_in_the_district_list();

    let mut before = g.clone();
    ai.claim_capital_campus(&mut before, 0, &plan);
    ai.reserve_government_plaza(&mut before, 0, &plan);
    assert!(
        leads_with(&before, capital, "government_plaza"),
        "queue: {:?}",
        before.cities[&capital].queue
    );

    ai.enable_capital_campus_before_the_plaza();
    let mut after = g.clone();
    ai.claim_capital_campus(&mut after, 0, &plan);
    ai.reserve_government_plaza(&mut after, 0, &plan);
    assert!(
        leads_with(&after, capital, "campus"),
        "capital: {:?}",
        after.cities[&capital].queue
    );
    assert!(
        others
            .iter()
            .any(|cid| leads_with(&after, *cid, "government_plaza")),
        "others: {:?}",
        others
            .iter()
            .map(|cid| after.cities[cid].queue.first().cloned())
            .collect::<Vec<_>>()
    );
}

fn banked_native_library() -> (Game, AdvancedAi, StrategicPlan, u32, Item, Item) {
    use crate::game::{HostMenuEntry, VictoryConditions};
    use crate::rules::Yields;
    use std::sync::Arc;

    let (mut g, capital, _, mut plan) = board();
    g.turn = 117;
    plan.assessed_turn = g.turn;
    g.map_script = MapScript::Pangaea;
    g.game_speed = GameSpeed::Online;
    g.difficulty = "deity".into();
    g.victory_conditions = VictoryConditions::parse("domination,score").unwrap();
    g.host_observed = Arc::new(g.map.tiles.keys().copied().collect());
    g.players[0].met.insert(1);
    g.players[1].met.insert(0);
    Arc::make_mut(&mut g.observed_yield_adjustments).insert(
        1,
        Yields {
            science: 300.0,
            ..Yields::default()
        },
    );
    let home = g.cities[&capital].pos;
    let worker = g.spawn_test_unit("builder", 0, home);
    g.units.get_mut(&worker).unwrap().charges = 3;
    place_district(&mut g, capital, crate::name!("campus"));
    let library = Item::Building {
        building: crate::name!("library"),
    };
    let builder = Item::Unit {
        unit: crate::name!("builder"),
    };
    for (item, cost, turns) in [(&library, 45.0, 1.0), (&builder, 47.0, 2.0)] {
        Arc::make_mut(&mut g.host_buildable)
            .entry(capital)
            .or_default()
            .insert(
                Game::production_block_key(item),
                HostMenuEntry {
                    cost: Some(cost),
                    turns: Some(turns),
                },
            );
    }
    Arc::make_mut(&mut g.host_saved_work)
        .entry(capital)
        .or_default()
        .insert(Game::item_progress_key(&library), 23.0);
    g.cities.get_mut(&capital).unwrap().production = 5.0;
    let mut ai = AdvancedAi::targeting(crate::ai::advanced::VictoryTarget::Domination);
    ai.enable_capital_campus_before_the_plaza();
    (g, ai, plan, capital, library, builder)
}

#[cfg(any())]
fn the_banked_library_beats_a_fresh_builder_and_keeps_unassigned_overflow() {
    let (mut g, ai, plan, capital, library, builder) = banked_native_library();
    assert!(!ai.saved_work_is_seen);
    assert_eq!(g.item_invested_production(capital, &library), 0.0);
    let candidate = ai
        .native_banked_capital_library(&g, 0, &plan)
        .expect("native one-turn quote");
    g.apply(
        0,
        &Action::Produce {
            city: capital,
            item: builder.clone(),
        },
    )
    .unwrap();
    assert_eq!(g.item_invested_production(capital, &builder), 5.0);
    ai.claim_native_banked_capital_library(&mut g, 0, Some(candidate));
    assert_eq!(g.cities[&capital].queue, [library.clone()]);
    assert_eq!(g.item_invested_production(capital, &library), 28.0);
    assert_eq!(g.item_invested_production(capital, &builder), 0.0);
}

#[cfg(any())]
fn the_optional_import_does_not_count_the_same_host_receipt_twice() {
    let (mut g, mut ai, plan, capital, library, _) = banked_native_library();
    ai.enable_saved_work_is_seen();
    ai.see_host_saved_work(&mut g, 0);
    assert_eq!(g.item_invested_production(capital, &library), 23.0);
    let candidate = ai.native_banked_capital_library(&g, 0, &plan).unwrap();
    ai.claim_native_banked_capital_library(&mut g, 0, Some(candidate));
    assert_eq!(g.cities[&capital].queue, [library.clone()]);
    assert_eq!(g.item_invested_production(capital, &library), 28.0);
}

#[cfg(any())]
fn it_preserves_paid_builders_and_later_military_or_settler_choices() {
    let (mut g, ai, plan, capital, _, builder) = banked_native_library();
    let candidate = ai.native_banked_capital_library(&g, 0, &plan).unwrap();
    g.cities.get_mut(&capital).unwrap().queue = vec![builder.clone()];
    g.cities.get_mut(&capital).unwrap().production = 6.0;
    ai.claim_native_banked_capital_library(&mut g, 0, Some(candidate));
    assert_eq!(g.cities[&capital].queue, [builder]);
    for unit in [crate::name!("archer"), crate::name!("settler")] {
        let (mut g, ai, plan, capital, _, _) = banked_native_library();
        let candidate = ai.native_banked_capital_library(&g, 0, &plan).unwrap();
        g.cities.get_mut(&capital).unwrap().queue = vec![Item::Unit { unit }];
        ai.claim_native_banked_capital_library(&mut g, 0, Some(candidate));
        assert_eq!(g.cities[&capital].queue, [Item::Unit { unit }]);
    }
}

#[cfg(any())]
fn no_library_promotion_without_safety_native_quote_or_the_science_need() {
    for control in [
        "war",
        "nominal threat",
        "no host quote",
        "no host receipts",
        "paid host Builder",
        "science parity",
        "no worker",
    ] {
        let (mut g, ai, mut plan, capital, library, builder) = banked_native_library();
        match control {
            "war" => {
                g.at_war.insert((0, 1));
            }
            "nominal threat" => plan.threatened_city = Some(capital),
            "no host quote" => std::sync::Arc::make_mut(&mut g.host_buildable).clear(),
            "no host receipts" => {
                std::sync::Arc::make_mut(&mut g.host_saved_work).clear();
                g.cities
                    .get_mut(&capital)
                    .unwrap()
                    .production_progress
                    .insert(Game::item_progress_key(&library), 23.0);
            }
            "paid host Builder" => {
                std::sync::Arc::make_mut(&mut g.host_saved_work)
                    .entry(capital)
                    .or_default()
                    .insert(Game::item_progress_key(&builder), 1.0);
            }
            "science parity" => std::sync::Arc::make_mut(&mut g.observed_yield_adjustments).clear(),
            "no worker" => {
                for unit in g.units.values_mut().filter(|u| u.kind == "builder") {
                    unit.charges = 1;
                }
            }
            _ => unreachable!(),
        }
        assert!(
            ai.native_banked_capital_library(&g, 0, &plan).is_none(),
            "{control}"
        );
    }
}
