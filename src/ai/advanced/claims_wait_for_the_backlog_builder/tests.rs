//! `claims-wait-for-the-backlog-builder`: the capital Monument and the bound
//! Granary claims leave a held backlog Builder at its city's head.

use super::*;
use crate::ai::advanced::StrategicPlan;

fn unit(name: &str) -> Item {
    Item::Unit {
        unit: Name::new(name),
    }
}

/// `backlog-builder-takes-the-queue`'s backlogged empire: a capital and a
/// second city on bare grassland hills (a Mine apiece with Mining), no
/// Builder, no Monument (Gran Colombia, not Rome), turn 30. The capital, at
/// population 7 (at its housing) with 50 Production banked on its Monument,
/// holds `head` at the head of its queue; the second city trains a Warrior.
fn backlogged(head: Item) -> (Game, u32) {
    let mut game = Game::new_full(1, 24, 16, 936_221, 200, 0, false);
    // Rome's Trajan's Column founds every city with a Monument.
    game.players[0].civ = "Gran Colombia".to_string();
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")
        .unwrap();
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    for uid in game.player_unit_ids(0) {
        game.remove_unit(uid);
    }
    let capital = game.player_city_ids(0)[0];
    let home = game.cities[&capital].pos;
    let sites: Vec<Pos> = game.map.tiles.keys().copied().collect();
    let mut second = None;
    for site in sites {
        if game.wdist(site, home) < 4 {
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
    game.players[0].techs.insert(crate::name!("mining"));
    game.players[0].techs.insert(crate::name!("pottery"));
    for cid in [capital, second] {
        let center = game.cities[&cid].pos;
        let owned: Vec<Pos> = game.cities[&cid].owned_tiles.to_vec();
        for position in owned {
            if position == center || game.map.tiles[&position].district.is_some() {
                continue;
            }
            let tile = game.map.tiles.get_mut(&position).unwrap();
            tile.terrain = crate::name!("grassland");
            tile.hills = true;
            tile.feature = None;
            tile.resource = None;
            tile.improvement = None;
        }
        let city = game.cities.get_mut(&cid).unwrap();
        city.pop = 4;
        city.queue = vec![unit("warrior")];
    }
    game.turn = 30;
    let city = game.cities.get_mut(&capital).unwrap();
    city.pop = 7;
    city.queue = vec![head];
    // 50 Production banked on the Monument, so it finishes inside the
    // claim's cap, as in `capital_monument`'s own fixture.
    let monument = Item::Building {
        building: crate::name!("monument"),
    };
    city.production_progress
        .insert(Game::item_progress_key(&monument), 50.0);
    assert!(
        game.can_produce(0, capital, &monument),
        "fixture: the capital can build its Monument"
    );
    (game, capital)
}

fn plan() -> StrategicPlan {
    StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: 0,
        rush: false,
    }
}

/// The live seat's backlog Builder claim and the two claims; `waits` turns
/// this gene on.
fn seat(waits: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_builders_cover_the_worked_backlog();
    ai.enable_backlog_builder_takes_the_queue();
    ai.enable_capital_monument_after_the_second_city();
    ai.enable_granary_claims_the_bound_queue();
    if waits {
        ai.enable_claims_wait_for_the_backlog_builder();
    }
    ai
}

fn head(g: &Game, city: u32) -> Option<String> {
    match g.cities[&city].queue.first() {
        Some(Item::Building { building }) => Some(building.to_string()),
        Some(Item::Unit { unit }) => Some(unit.to_string()),
        _ => None,
    }
}

fn wait_lines(journal: &crate::reasoning::Journal) -> Vec<String> {
    journal
        .since(0)
        .thoughts
        .iter()
        .filter(|thought| {
            thought
                .detail
                .starts_with("claims-wait-for-the-backlog-builder:")
        })
        .map(|thought| format!("{} | {}", thought.headline, thought.detail))
        .collect()
}

#[test]
fn claims_wait_for_the_backlog_builder_is_opt_in() {
    assert!(!AdvancedAi::new().claims_wait_for_the_backlog_builder);
}

/// Live Nidaros t40: the Monument claim went over the backlog's Builder.
/// On, the Builder keeps the head and the journal says why.
#[test]
fn the_monument_waits_for_the_backlog_builder() {
    let (mut off, capital) = backlogged(unit("builder"));
    let ai = seat(false);
    assert!(
        ai.backlog_builder_holds(&off, 0, capital, &plan(), &unit("builder")),
        "fixture: the backlog holds the Builder"
    );
    ai.claim_capital_monument(&mut off, 0, &plan());
    assert_eq!(head(&off, capital).as_deref(), Some("monument"));

    let (mut on, capital) = backlogged(unit("builder"));
    let mut ai = seat(true);
    let journal = crate::reasoning::Journal::recording();
    ai.attach_journal(journal.handle());
    ai.claim_capital_monument(&mut on, 0, &plan());
    assert_eq!(head(&on, capital).as_deref(), Some("builder"));
    let lines = wait_lines(&journal);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].contains("before the Monument"), "{lines:?}");
}

/// The bound Granary claim waits too.
#[test]
fn the_granary_waits_for_the_backlog_builder() {
    let (mut off, capital) = backlogged(unit("builder"));
    let ai = seat(false);
    ai.claim_bound_granaries(&mut off, 0, &plan());
    assert_eq!(head(&off, capital).as_deref(), Some("granary"));

    let (mut on, capital) = backlogged(unit("builder"));
    seat(true).claim_bound_granaries(&mut on, 0, &plan());
    assert_eq!(head(&on, capital).as_deref(), Some("builder"));
}

/// Any other head is the claims' as before, and so is a Builder the backlog
/// no longer needs.
#[test]
fn only_the_held_builder_keeps_the_head() {
    let (mut game, capital) = backlogged(unit("warrior"));
    seat(true).claim_capital_monument(&mut game, 0, &plan());
    assert_eq!(head(&game, capital).as_deref(), Some("monument"));

    let (mut game, capital) = backlogged(unit("builder"));
    let home = game.cities[&capital].pos;
    for _ in 0..4 {
        game.spawn_unit("builder", 0, home);
    }
    let ai = seat(true);
    assert!(
        !ai.backlog_builder_holds(&game, 0, capital, &plan(), &unit("builder")),
        "fixture: four Builders afield cover the backlog"
    );
    ai.claim_capital_monument(&mut game, 0, &plan());
    assert_eq!(head(&game, capital).as_deref(), Some("monument"));
}
