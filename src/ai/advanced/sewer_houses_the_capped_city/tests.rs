use super::*;
use crate::rules::Yields;
use std::sync::Arc;

/// Our one city, founded where the opening Settler stands, Sanitation known,
/// every unit removed, `pop` citizens against `housing`, and the board's
/// Food and Production pinned the way a mirrored host board pins them.
fn board(pop: i32, housing: f64, food: f64, production: f64) -> (Game, u32) {
    let mut g = Game::new_full(1, 24, 16, 914_371_002, 250, 0, false);
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|id| g.units[id].kind == "settler")
        .unwrap();
    g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    for uid in g.player_unit_ids(0) {
        g.remove_unit(uid);
    }
    g.players[0].techs.insert(crate::name!("sanitation"));
    g.turn = g.standard_duration(200);
    let cid = g.player_city_ids(0)[0];
    {
        let city = g.cities.get_mut(&cid).unwrap();
        city.pop = pop;
        city.loyalty = 100.0;
        city.queue.clear();
    }
    set_housing(&mut g, cid, housing);
    set_yields(&mut g, cid, food, production);
    (g, cid)
}

fn set_housing(g: &mut Game, cid: u32, housing: f64) {
    Arc::make_mut(&mut g.observed_city_housing_adjustments).remove(&cid);
    let current = g.city_housing(&g.cities[&cid]);
    Arc::make_mut(&mut g.observed_city_housing_adjustments).insert(cid, housing - current);
}

fn set_yields(g: &mut Game, cid: u32, food: f64, production: f64) {
    Arc::make_mut(&mut g.observed_city_yield_adjustments).remove(&cid);
    let current = g.city_yields(cid);
    Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
        cid,
        Yields {
            food: food - current.food,
            production: production - current.production,
            ..Yields::default()
        },
    );
}

/// A city of six at its housing, eating 12 of 16 Food, 25 Production.
fn capped() -> (Game, u32) {
    board(6, 6.0, 16.0, 25.0)
}

fn armed() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_sewer_houses_the_capped_city();
    ai
}

fn head(game: &Game, cid: u32) -> Option<Item> {
    game.cities[&cid].queue.first().cloned()
}

fn warrior() -> Item {
    Item::Unit {
        unit: crate::name!("warrior"),
    }
}

fn sewer() -> Item {
    Item::Building {
        building: crate::name!("sewer"),
    }
}

#[test]
fn registered_opt_in_and_off() {
    super::super::test_support::opt_in_off_in_both_controllers(
        "sewer-houses-the-capped-city",
        |ai| ai.sewer_houses_the_capped_city,
    );
}

/// The blocked case from the live boards: a capped city with Food to spare
/// trains a routine unit while its Sewer stands in the menu. Off, nothing
/// moves; on, the Sewer goes first and the governor's rescoring leaves it.
#[test]
fn a_capped_city_with_food_claims_its_sewer_over_a_routine_unit() {
    let (game, city) = capped();
    assert!(
        game.can_produce(0, city, &sewer()),
        "fixture: the Sewer is legal"
    );
    let mut busy = game.clone();
    busy.cities.get_mut(&city).unwrap().queue = vec![warrior()];

    let stock = AdvancedAi::new();
    let mut off = busy.clone();
    let plan = stock.assess(&off, 0);
    assert!(stock.capped_sewer_item(&off, 0, city, &plan).is_none());
    stock.claim_capped_sewers(&mut off, 0, &plan);
    assert_eq!(head(&off, city), Some(warrior()), "off: no claim");

    let ai = armed();
    let mut on = busy.clone();
    let plan = ai.assess(&on, 0);
    let claim = ai
        .capped_sewer_item(&on, 0, city, &plan)
        .expect("a capped city with Food claims");
    assert_eq!(claim.item, sewer());
    assert!(!claim.campus);
    ai.claim_capped_sewers(&mut on, 0, &plan);
    assert_eq!(head(&on, city), Some(sewer()), "the Sewer goes first");
    let plan = ai.assess(&on, 0);
    assert!(ai.capped_sewer_holds(&on, 0, city, &plan, &sewer()));
    assert!(!ai.capped_sewer_holds(&on, 0, city, &plan, &warrior()));
    // Off, the hold is never read.
    assert!(!stock.capped_sewer_holds(&on, 0, city, &plan, &sewer()));
}

/// Each gate alone keeps the queue: room to grow, too little Food, too few
/// citizens, no Sanitation, a Sewer already built, a fresh attack, a slow
/// city, and a treasury in recovery.
#[test]
fn room_hunger_size_tech_attack_or_a_short_treasury_keep_the_queue() {
    let ai = armed();
    let claims = |game: &Game, city: u32| {
        let plan = ai.assess(game, 0);
        ai.capped_sewer_item(game, 0, city, &plan).is_some()
    };
    let (game, city) = capped();
    assert!(claims(&game, city), "control: the fixture claims");

    let (roomy, city) = board(6, 8.0, 16.0, 25.0);
    assert!(
        !claims(&roomy, city),
        "two housing to spare grows at full rate"
    );
    let (one_short, city) = board(6, 7.0, 16.0, 25.0);
    assert!(claims(&one_short, city), "one short grows at half rate");

    let (hungry, city) = board(6, 6.0, 13.0, 25.0);
    assert!(
        !claims(&hungry, city),
        "a surplus of one cannot use the housing"
    );
    let (fed, city) = board(6, 6.0, 14.0, 25.0);
    assert!(claims(&fed, city), "a surplus of two can");

    let (small, city) = board(CAPPED_SEWER_MIN_POP - 1, 3.0, 12.0, 25.0);
    assert!(
        !claims(&small, city),
        "a small city grows on its improvements"
    );

    let (mut early, city) = capped();
    early.players[0].techs.retain(|tech| *tech != "sanitation");
    assert!(!claims(&early, city), "no Sewer before Sanitation");

    let (mut built, city) = capped();
    built
        .cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .push(crate::name!("sewer"));
    set_housing(&mut built, city, 6.0);
    assert!(!claims(&built, city), "one Sewer a city");

    let (mut attacked, city) = capped();
    let turn = attacked.turn;
    attacked.cities.get_mut(&city).unwrap().last_attacked = turn;
    assert!(
        !claims(&attacked, city),
        "a freshly attacked city keeps its queue"
    );

    let (slow, city) = board(6, 6.0, 16.0, 1.0);
    assert!(!claims(&slow, city), "past the standard-turn cap");

    let (mut broke, city) = capped();
    broke.cities.get_mut(&city).unwrap().queue = vec![warrior()];
    broke.players[0].gold = 0.0;
    broke.players[0].gold_per_turn = -3.0;
    let plan = ai.assess(&broke, 0);
    ai.claim_capped_sewers(&mut broke, 0, &plan);
    assert_eq!(
        head(&broke, city),
        Some(warrior()),
        "a treasury in recovery takes no new upkeep"
    );
}

/// A head the Aqueduct claim's deferral test keeps (a Library), any other
/// Campus building (a Research Lab) and a power plant stay; a Market, which
/// the Aqueduct claim also defers, gives way.
#[test]
fn a_science_head_keeps_its_queue() {
    let ai = armed();
    for (name, kept) in [
        ("library", true),
        ("research_lab", true),
        ("coal_power_plant", true),
        ("market", false),
    ] {
        let (mut game, city) = capped();
        let item = Item::Building {
            building: Name::new(name),
        };
        game.cities.get_mut(&city).unwrap().queue = vec![item.clone()];
        let plan = ai.assess(&game, 0);
        assert!(ai.capped_sewer_item(&game, 0, city, &plan).is_some());
        ai.claim_capped_sewers(&mut game, 0, &plan);
        let expected = if kept { item } else { sewer() };
        assert_eq!(head(&game, city), Some(expected), "head {name}");
    }
}
