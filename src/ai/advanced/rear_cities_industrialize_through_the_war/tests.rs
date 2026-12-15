use super::super::test_support::opt_in_off_in_both_controllers;
use super::*;
use crate::ai::industrial_zones::tests::producer_empire;
use crate::game::install_test_district;

fn unit(name: &str) -> Item {
    Item::Unit {
        unit: Name::new(name),
    }
}

fn building(name: &str) -> Item {
    Item::Building {
        building: Name::new(name),
    }
}

fn head(game: &Game, cid: u32) -> Option<Item> {
    game.cities[&cid].queue.first().cloned()
}

/// A plan that names no threatened city and wants no more cities.
fn calm() -> StrategicPlan {
    StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: 0,
        rush: false,
    }
}

/// Recovery holds the claims while the war lasts; `threatened` is named.
fn recovery(threatened: u32) -> StrategicPlan {
    StrategicPlan {
        strategy: GrandStrategy::Recovery,
        threatened_city: Some(threatened),
        ..calm()
    }
}

/// The Factory claim, and this gene when `rear`.
fn seat(rear: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_industrial_zone_claims_the_factory();
    if rear {
        ai.enable_rear_cities_industrialize_through_the_war();
    }
    ai
}

/// The six-city producer empire (production 40 down to 10) of a two-major
/// game, every unit removed, at war with the other major, with
/// Industrialization and an Industrial Zone and Workshop in its three most
/// productive cities: each of them can build a Factory.
fn industry_at_war(seed: u64) -> (Game, Vec<u32>) {
    let (mut game, ranked) = producer_empire("REARINDUSTRY", seed, 2);
    game.players[0]
        .techs
        .insert(crate::name!("industrialization"));
    for cid in ranked.iter().take(3) {
        install_test_district(&mut game, *cid, "industrial_zone");
        game.cities
            .get_mut(cid)
            .unwrap()
            .buildings
            .push(crate::name!("workshop"));
        assert!(
            game.can_produce(0, *cid, &building("factory")),
            "fixture: a Factory is legal in a zone city"
        );
    }
    game.record_contact(0, 1);
    game.at_war.insert((0, 1));
    game.current = 0;
    assert!(
        game.players[1].alive && game.is_at_war(0, 1),
        "fixture: at war with a living major"
    );
    (game, ranked)
}

/// Every city's queue set to `item`.
fn all_queue(game: &mut Game, cities: &[u32], item: &Item) {
    for cid in cities {
        game.cities.get_mut(cid).unwrap().queue = vec![item.clone()];
    }
}

fn factory_heads(game: &Game, cities: &[u32]) -> Vec<u32> {
    cities
        .iter()
        .copied()
        .filter(|cid| head(game, *cid) == Some(building("factory")))
        .collect()
}

#[cfg(any())]
fn rear_cities_industrialize_through_the_war_is_opt_in() {
    opt_in_off_in_both_controllers("rear-cities-industrialize-through-the-war", |ai| {
        ai.rear_cities_industrialize_through_the_war
    });
}

/// The flag a claim hands the deferral test: peace only for a rear city
/// whose build is done within the bound, and the war flag as it was in every
/// other case.
#[cfg(any())]
fn only_a_quick_build_in_a_rear_city_reads_as_peace() {
    let rear: BTreeSet<u32> = [7].into_iter().collect();
    assert!(!AdvancedAi::rear_industry_war_flag(&rear, 7, 9.5, true));
    assert!(!AdvancedAi::rear_industry_war_flag(
        &rear,
        7,
        REAR_INDUSTRY_MAX_TURNS,
        true
    ));
    assert!(
        AdvancedAi::rear_industry_war_flag(&rear, 7, REAR_INDUSTRY_MAX_TURNS + 0.5, true),
        "a slow build keeps the soldier"
    );
    assert!(
        AdvancedAi::rear_industry_war_flag(&rear, 8, 3.0, true),
        "a front city keeps the soldier"
    );
    assert!(
        AdvancedAi::rear_industry_war_flag(&BTreeSet::new(), 7, 3.0, true),
        "an empty set (the gene off) changes nothing"
    );
    assert!(!AdvancedAi::rear_industry_war_flag(&rear, 8, 30.0, false));
}

/// At war, every city training a Knight: without the gene the soldiers keep
/// their queues; with it a rear zone city whose Factory is done within the
/// bound takes it ahead of its Knight, one claim a turn.
#[cfg(any())]
fn at_war_a_rear_city_takes_its_factory_ahead_of_its_soldier() {
    let (mut game, ranked) = industry_at_war(94_301);
    all_queue(&mut game, &ranked, &unit("knight"));
    let plan = calm();

    let stock = seat(false);
    let mut off = game.clone();
    stock.claim_factory(&mut off, 0, &plan);
    assert!(
        factory_heads(&off, &ranked).is_empty(),
        "off: at war every soldier keeps its queue"
    );

    let ai = seat(true);
    let rear = ai.rear_industry_cities(&game, 0, &plan, true);
    assert_eq!(
        rear.len(),
        ranked.len(),
        "fixture: no hostile presses any city"
    );
    let quick: Vec<u32> = ranked
        .iter()
        .copied()
        .filter(|cid| {
            ai.factory_claim_item(&game, 0, *cid, &plan)
                .is_some_and(|(_, _, turns)| turns <= REAR_INDUSTRY_MAX_TURNS)
        })
        .collect();
    assert!(
        !quick.is_empty(),
        "fixture: some zone city builds its Factory within the bound"
    );
    let mut on = game.clone();
    ai.claim_factory(&mut on, 0, &plan);
    let claimed = factory_heads(&on, &ranked);
    assert_eq!(claimed.len(), 1, "one claim a turn");
    assert!(quick.contains(&claimed[0]), "a quick build only");
}

/// A hostile two tiles from every zone city: they are all front, so even
/// with the gene each keeps its soldier.
#[cfg(any())]
fn a_front_city_keeps_its_soldier() {
    let (mut game, ranked) = industry_at_war(94_302);
    all_queue(&mut game, &ranked, &unit("knight"));
    for cid in ranked.iter().take(3) {
        let home = game.cities[cid].pos;
        let near = game
            .map
            .tiles
            .values()
            .filter(|tile| {
                !game.rules.is_water(tile)
                    && game.rules.is_passable(tile)
                    && game.city_at(tile.pos).is_none()
                    && game.units.values().all(|unit| unit.pos != tile.pos)
                    && game.wdist(home, tile.pos) == 2
            })
            .map(|tile| tile.pos)
            .min()
            .expect("fixture: a land tile two out");
        game.spawn_test_unit("warrior", 1, near);
    }
    let plan = calm();
    let ai = seat(true);
    let rear = ai.rear_industry_cities(&game, 0, &plan, true);
    assert!(
        ranked.iter().take(3).all(|cid| !rear.contains(cid)),
        "fixture: every zone city is pressed"
    );
    let mut on = game.clone();
    ai.claim_factory(&mut on, 0, &plan);
    assert!(
        factory_heads(&on, &ranked).is_empty(),
        "front cities keep their soldiers"
    );
}

/// At peace the gene reads no city and the claim behaves as it always has:
/// the same Factory over a routine Knight either way.
#[cfg(any())]
fn at_peace_the_claim_is_unchanged() {
    let (mut game, ranked) = industry_at_war(94_303);
    game.at_war.clear();
    all_queue(&mut game, &ranked, &unit("knight"));
    let plan = calm();
    let ai = seat(true);
    assert!(ai.rear_industry_cities(&game, 0, &plan, false).is_empty());
    let mut on = game.clone();
    ai.claim_factory(&mut on, 0, &plan);
    let mut off = game.clone();
    seat(false).claim_factory(&mut off, 0, &plan);
    assert_eq!(
        factory_heads(&on, &ranked),
        factory_heads(&off, &ranked),
        "at peace: the same claim"
    );
    assert_eq!(factory_heads(&on, &ranked).len(), 1);
}

/// Under the war hold (Recovery, the weakest city named threatened) every
/// city's queue a routine Bank: without the gene the hold claims no Factory;
/// with it a rear zone city claims one and the threatened city keeps its
/// Bank.
#[cfg(any())]
fn under_the_war_hold_a_rear_city_still_claims_its_factory() {
    let (mut game, ranked) = industry_at_war(94_304);
    all_queue(&mut game, &ranked, &building("bank"));
    let threatened = ranked[5];
    let plan = recovery(threatened);
    let held = |rear: bool| {
        let mut ai = seat(rear);
        ai.enable_threatened_war_holds_the_claims();
        ai
    };

    let mut off = game.clone();
    let mut ai = held(false);
    assert!(
        ai.threatened_war_holds_the_claims_holds(&off, 0, &plan),
        "fixture: the war holds the claims"
    );
    ai.run_idle_queue_claims(&mut off, 0, &plan);
    assert!(
        factory_heads(&off, &ranked).is_empty(),
        "off: the hold claims no Factory"
    );

    let mut on = game.clone();
    let mut ai = held(true);
    ai.run_idle_queue_claims(&mut on, 0, &plan);
    let claimed = factory_heads(&on, &ranked);
    assert_eq!(claimed.len(), 1, "one claim a turn, in a rear city");
    assert_ne!(claimed[0], threatened);
    assert_eq!(head(&on, threatened), Some(building("bank")));
    assert!(
        ai.rear_industry_open_under_the_hold.is_none(),
        "the pass closes its set"
    );
}
