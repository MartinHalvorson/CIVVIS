use super::super::early_settler_floor::EARLY_SETTLER_FLOOR_STANDARD_TURN;
use super::*;

/// A founded capital and a second city four to six tiles away at
/// population 4, every unit removed, each training a half-paid Warrior: the
/// early floor's test keeps a soldier's queue, so the holdable-land claim
/// passes both over. The turn is the first one past the opening floor, in a
/// game long enough that the claim's payback window stays open.
fn two_cities_training_soldiers() -> (Game, u32, u32) {
    let mut game = Game::new_full(1, 32, 20, 936_221, 200, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")
        .expect("the player opens with a settler");
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    for uid in game.player_unit_ids(0) {
        game.remove_unit(uid);
    }
    let capital = game.player_city_ids(0)[0];
    let home = game.cities[&capital].pos;
    let sites: Vec<Pos> = game.map.tiles.keys().copied().collect();
    let mut second = None;
    for site in sites {
        if game.wdist(site, home) < 4 || game.wdist(site, home) > 6 {
            continue;
        }
        let settler = game.spawn_unit("settler", 0, site);
        if game.apply(0, &Action::FoundCity { unit: settler }).is_ok() {
            second = game
                .player_city_ids(0)
                .into_iter()
                .find(|cid| game.cities[cid].pos == site);
            break;
        }
        game.remove_unit(settler);
    }
    let second = second.expect("a legal second site");
    for cid in [capital, second] {
        set_head(&mut game, cid, warrior(), 0.5);
    }
    game.turn = game.standard_duration(EARLY_SETTLER_FLOOR_STANDARD_TURN);
    // A long game, so the claim's payback window stays open past the wait.
    game.max_turns = game.max_turns.max(500);
    (game, capital, second)
}

fn warrior() -> Item {
    Item::Unit {
        unit: crate::name!("warrior"),
    }
}

/// Put `item` alone at the head of `cid`'s queue with `share` of its cost
/// paid, at population 4.
fn set_head(game: &mut Game, cid: u32, item: Item, share: f64) {
    let cost = game.item_cost_for_city(0, cid, &item);
    let city = game.cities.get_mut(&cid).unwrap();
    city.pop = 4;
    city.queue = vec![item];
    city.production = share * cost;
}

fn holdable() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_holdable_land_keeps_settling();
    ai
}

fn armed() -> AdvancedAi {
    let mut ai = holdable();
    ai.enable_holdable_land_outwaits_the_queue();
    ai
}

fn settlers_queued(game: &Game) -> Vec<u32> {
    game.player_city_ids(0)
        .into_iter()
        .filter(|cid| {
            matches!(
                game.cities[cid].queue.first(),
                Some(Item::Unit { unit }) if *unit == "settler"
            )
        })
        .collect()
}

#[cfg(any())]
fn ships_off_and_keeps_no_clock() {
    let ai = AdvancedAi::new();
    assert!(!ai.holdable_land_outwaits_the_queue);
    let (game, _, _) = two_cities_training_soldiers();
    ai.note_holdable_land_queue_wait(&game, true);
    assert_eq!(
        ai.holdable_land_queue_wait.get(),
        None,
        "off, nothing is kept"
    );
    assert_eq!(ai.holdable_land_outwaited(&game), None);
}

#[cfg(any())]
fn the_clock_starts_on_the_first_held_turn_and_reads_five_online_turns() {
    let ai = armed();
    let (mut game, _, _) = two_cities_training_soldiers();
    let start = game.turn;
    ai.note_holdable_land_queue_wait(&game, true);
    assert_eq!(ai.holdable_land_queue_wait.get(), Some(start));
    let bar = game.standard_duration(HOLDABLE_LAND_OUTWAIT_STANDARD_TURNS);
    assert!(bar >= 1, "fixture: a positive bar");
    game.turn = start + bar - 1;
    ai.note_holdable_land_queue_wait(&game, true);
    assert_eq!(
        ai.holdable_land_queue_wait.get(),
        Some(start),
        "a later held turn keeps the first one"
    );
    assert_eq!(ai.holdable_land_outwaited(&game), None, "one turn short");
    game.turn = start + bar;
    assert_eq!(ai.holdable_land_outwaited(&game), Some(bar));
    ai.note_holdable_land_queue_wait(&game, false);
    assert_eq!(
        ai.holdable_land_queue_wait.get(),
        None,
        "anything else clears it"
    );
    assert_eq!(ai.holdable_land_outwaited(&game), None);
}

/// The blocked case: two cities training soldiers keep the claim's Settler
/// out turn after turn. With the gene, the claim starts its clock on the
/// first refusal and, once the wait reaches the bar, queues one Settler in
/// a soldier's place; without it the queues hold for good.
#[cfg(any())]
fn a_claim_held_by_soldiers_takes_a_queue_after_the_wait() {
    let (game, _capital, _second) = two_cities_training_soldiers();
    let bar = game.standard_duration(HOLDABLE_LAND_OUTWAIT_STANDARD_TURNS);

    let base = holdable();
    let mut off = game.clone();
    let plan = base.assess(&off, 0);
    assert!(
        base.settlement_target(&plan) > 2,
        "fixture: the plan wants more cities than the two it holds"
    );
    base.claim_holdable_land_settler(&mut off, 0, &plan);
    assert!(
        settlers_queued(&off).is_empty(),
        "fixture: the soldiers hold"
    );
    off.turn += bar;
    base.claim_holdable_land_settler(&mut off, 0, &plan);
    assert!(
        settlers_queued(&off).is_empty(),
        "off, the queues hold however long the claim waits"
    );

    let ai = armed();
    let mut on = game.clone();
    let plan = ai.assess(&on, 0);
    ai.claim_holdable_land_settler(&mut on, 0, &plan);
    assert!(
        settlers_queued(&on).is_empty(),
        "the first refusal only starts the clock"
    );
    assert_eq!(ai.holdable_land_queue_wait.get(), Some(game.turn));
    on.turn += bar - 1;
    ai.claim_holdable_land_settler(&mut on, 0, &plan);
    assert!(settlers_queued(&on).is_empty(), "one turn short of the bar");
    on.turn += 1;
    ai.claim_holdable_land_settler(&mut on, 0, &plan);
    let queued = settlers_queued(&on);
    assert_eq!(queued.len(), 1, "one Settler takes a soldier's place");
    assert_eq!(
        ai.holdable_land_queue_wait.get(),
        None,
        "the queued Settler clears the clock"
    );
    assert!(
        ai.early_settler_floor_holds(&on, 0, queued[0], &plan),
        "the claims' shared hold keeps it"
    );
}

/// In Recovery (a war the plan is losing) the claim keeps its old reading
/// and the clock clears, so the peace after it does not inherit the wait.
#[cfg(any())]
fn recovery_clears_the_wait_and_the_queues_hold() {
    let (mut game, _capital, _second) = two_cities_training_soldiers();
    let bar = game.standard_duration(HOLDABLE_LAND_OUTWAIT_STANDARD_TURNS);
    let ai = armed();
    ai.holdable_land_queue_wait.set(Some(game.turn));
    game.turn += bar;
    let mut plan = ai.assess(&game, 0);
    plan.strategy = GrandStrategy::Recovery;
    ai.claim_holdable_land_settler(&mut game, 0, &plan);
    assert!(settlers_queued(&game).is_empty(), "no Settler in Recovery");
    assert_eq!(
        ai.holdable_land_queue_wait.get(),
        None,
        "Recovery clears the wait"
    );
}

/// Once outwaited, only the short list keeps its place: a build finishing
/// this turn, Walls, the first Campus while none stands and a religious
/// unit. A soldier, a Builder, an ordinary building
/// or district and an empty queue give way.
#[cfg(any())]
fn the_heads_that_still_hold_once_outwaited() {
    let (mut game, capital, _second) = two_cities_training_soldiers();
    let ai = armed();
    let home = game.cities[&capital].pos;
    let near = game
        .map
        .tiles
        .keys()
        .copied()
        .find(|pos| game.wdist(*pos, home) == 1)
        .expect("a neighbouring tile");

    let gives_way = [
        (warrior(), "a soldier"),
        (
            Item::Unit {
                unit: crate::name!("builder"),
            },
            "a Builder",
        ),
        (
            Item::Building {
                building: crate::name!("monument"),
            },
            "an ordinary building",
        ),
        (
            Item::District {
                district: crate::name!("commercial_hub"),
                pos: near,
            },
            "an ordinary district, half paid",
        ),
    ];
    for (item, what) in gives_way {
        set_head(&mut game, capital, item, 0.5);
        assert!(
            !ai.holdable_land_outwait_holds(&game, 0, capital),
            "{what} gives way"
        );
    }

    let holds = [
        (
            Item::Building {
                building: crate::name!("walls"),
            },
            "Walls",
        ),
        (
            Item::District {
                district: crate::name!("campus"),
                pos: near,
            },
            "the empire's first Campus",
        ),
        (
            Item::Unit {
                unit: crate::name!("missionary"),
            },
            "a religious unit",
        ),
    ];
    for (item, what) in holds {
        set_head(&mut game, capital, item, 0.1);
        assert!(
            ai.holdable_land_outwait_holds(&game, 0, capital),
            "{what} keeps its queue"
        );
    }

    set_head(&mut game, capital, warrior(), 0.999);
    assert!(
        ai.holdable_land_outwait_holds(&game, 0, capital),
        "a build finishing this turn keeps its queue"
    );

    game.cities.get_mut(&capital).unwrap().queue.clear();
    assert!(
        !ai.holdable_land_outwait_holds(&game, 0, capital),
        "an empty queue gives way"
    );
}
