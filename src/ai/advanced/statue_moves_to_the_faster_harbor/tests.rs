use super::*;
use crate::ai::advanced::tests::{strategic_wonder_fixture, wonder_plan};

/// Two of our cities the host offers the Statue in: `slow` builds it at the
/// head of its queue with 300 Production saved and `slow_turns` to go, and
/// `fast` would finish it in `fast_turns`. The finisher's stand-in (the
/// cheapest building, project or unit) is on the slow city's menu for it
/// to take instead.
struct Board {
    g: Game,
    slow: u32,
    fast: u32,
    slow_statue: Item,
    fast_statue: Item,
}

fn board(slow_turns: f64, fast_turns: f64) -> Board {
    let (mut g, slow) = strategic_wonder_fixture(6_401, STATUE_OF_LIBERTY);
    let fast = g
        .player_city_ids(0)
        .into_iter()
        .find(|cid| *cid != slow)
        .expect("fixture: a second city");
    let wonder = crate::name!("statue_of_liberty");
    let site = |g: &Game, cid: u32| {
        g.cities[&cid]
            .owned_tiles
            .iter()
            .copied()
            .filter(|p| {
                *p != g.cities[&cid].pos
                    && g.map.tiles[p].district.is_none()
                    && g.map.tiles[p].wonder.is_none()
                    && g.map.tiles[p].owner_city == Some(cid)
            })
            .min()
            .expect("fixture: an open tile")
    };
    let slow_statue = Item::Wonder {
        wonder,
        pos: site(&g, slow),
    };
    let fast_statue = Item::Wonder {
        wonder,
        pos: site(&g, fast),
    };
    let stand_in = AdvancedAi::diplo_finisher_stand_in(&g, 0, slow)
        .expect("fixture: a building, project or unit the slow city may build");
    for (cid, item, turns) in [
        (slow, &slow_statue, slow_turns),
        (fast, &fast_statue, fast_turns),
    ] {
        let Item::Wonder { pos, .. } = item else {
            unreachable!()
        };
        std::sync::Arc::make_mut(&mut g.host_wonder_sites)
            .entry(cid)
            .or_default()
            .entry(wonder)
            .or_default()
            .insert(*pos);
        std::sync::Arc::make_mut(&mut g.host_buildable)
            .entry(cid)
            .or_default()
            .insert(
                Game::production_block_key(item),
                crate::game::HostMenuEntry {
                    cost: Some(620.0),
                    turns: Some(turns),
                },
            );
    }
    std::sync::Arc::make_mut(&mut g.host_buildable)
        .entry(slow)
        .or_default()
        .insert(
            Game::production_block_key(&stand_in),
            crate::game::HostMenuEntry {
                cost: Some(60.0),
                turns: Some(5.0),
            },
        );
    g.turn = 150;
    g.players[0].dvp = 14;
    g.apply(
        0,
        &Action::Produce {
            city: slow,
            item: slow_statue.clone(),
        },
    )
    .expect("fixture: the slow city starts the Statue");
    g.cities.get_mut(&slow).unwrap().production = 300.0;
    Board {
        g,
        slow,
        fast,
        slow_statue,
        fast_statue,
    }
}

fn seat(on: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    ai.enable_diplo_seat_wonder_claim();
    if on {
        ai.enable_statue_moves_to_the_faster_harbor();
    }
    ai
}

fn heads(g: &Game, b: &Board) -> (Option<Item>, Option<Item>) {
    (
        g.cities[&b.slow].queue.first().cloned(),
        g.cities[&b.fast].queue.first().cloned(),
    )
}

#[test]
fn the_statue_moves_to_a_city_that_finishes_it_much_sooner() {
    let b = board(62.0, 12.0);
    let plan = wonder_plan(GrandStrategy::Diplomacy, b.g.turn);
    let ai = seat(true);
    assert_eq!(
        ai.statue_move_target(&b.g, 0, b.slow, &plan)
            .map(|t| (t.0, t.1)),
        Some((b.fast, b.fast_statue.clone()))
    );
    let mut g = b.g.clone();
    ai.claim_diplo_wonder(&mut g, 0, &plan);
    let (slow_head, fast_head) = heads(&g, &b);
    assert_eq!(
        fast_head,
        Some(b.fast_statue.clone()),
        "the fast city takes it"
    );
    assert!(
        slow_head.is_some() && !matches!(slow_head, Some(Item::Wonder { .. })),
        "the slow city builds something else: {slow_head:?}"
    );
    assert_eq!(
        g.cities[&b.slow]
            .production_progress
            .get(&Game::item_progress_key(&b.slow_statue))
            .copied(),
        Some(300.0),
        "and keeps its 300 Production of saved work"
    );
    // Once moved, it stays: the slow city is no faster than the new one.
    let before = g.clone();
    ai.claim_diplo_wonder(&mut g, 0, &plan);
    assert_eq!(heads(&g, &b), heads(&before, &b));
}

#[test]
fn statue_moves_to_the_faster_harbor_is_opt_in() {
    let b = board(62.0, 12.0);
    let plan = wonder_plan(GrandStrategy::Diplomacy, b.g.turn);
    let ai = seat(false);
    assert!(ai.statue_move_target(&b.g, 0, b.slow, &plan).is_none());
    let mut g = b.g.clone();
    ai.claim_diplo_wonder(&mut g, 0, &plan);
    assert_eq!(heads(&g, &b), heads(&b.g, &b), "off: nothing moves");
    assert!(AdvancedAi::default()
        .statue_move_target(&b.g, 0, b.slow, &plan)
        .is_none());
}

#[test]
fn the_statue_stays_unless_the_move_saves_enough_safely() {
    let ai = seat(true);
    let stays = |b: &Board, plan: &StrategicPlan, why: &str| {
        assert!(
            ai.statue_move_target(&b.g, 0, b.slow, plan).is_none(),
            "{why}"
        );
        let mut g = b.g.clone();
        ai.claim_diplo_wonder(&mut g, 0, plan);
        assert_eq!(heads(&g, b), heads(&b.g, b), "{why}");
    };
    // Not much faster: 30 x 1.5 = 45 is over the 44 the slow city needs.
    let b = board(44.0, 30.0);
    stays(
        &b,
        &wonder_plan(GrandStrategy::Diplomacy, b.g.turn),
        "the slack",
    );
    // Much faster, but saves under ten standard turns.
    let b = board(14.0, 6.0);
    let short =
        b.g.standard_duration(STATUE_MOVE_MIN_SAVED_STANDARD_TURNS as u32) as f64;
    assert!(14.0 - 6.0 < short && 6.0 * STATUE_MOVE_SLACK <= 14.0);
    stays(
        &b,
        &wonder_plan(GrandStrategy::Diplomacy, b.g.turn),
        "the minimum saving",
    );
    // The fast city is threatened, or was struck within four turns.
    let b = board(62.0, 12.0);
    let threatened = StrategicPlan {
        threatened_city: Some(b.fast),
        ..wonder_plan(GrandStrategy::Diplomacy, b.g.turn)
    };
    stays(&b, &threatened, "a threatened city");
    let mut struck = board(62.0, 12.0);
    struck.g.cities.get_mut(&struck.fast).unwrap().last_attacked = struck.g.turn - 2;
    stays(
        &struck,
        &wonder_plan(GrandStrategy::Diplomacy, struck.g.turn),
        "a struck city",
    );
    // Past the turn limit in the fast city too.
    let mut late = board(62.0, 12.0);
    if let Some(limit) = late.g.turn_limit() {
        late.g.turn = limit - 5;
        stays(
            &late,
            &wonder_plan(GrandStrategy::Diplomacy, late.g.turn),
            "the turn limit",
        );
    }
}
