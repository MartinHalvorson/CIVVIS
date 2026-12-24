use super::*;
use crate::rules::Yields;
use std::sync::Arc;

/// A one-city seat whose city can build a Galley (Sailing known, on the
/// coast), `short` Era Score below a Normal Age of 8, the era closing in five
/// turns, the city producing 40 a turn.
fn coastal_board(short: i64) -> (Game, u32) {
    let mut g = Game::new_full(1, 24, 14, 9_412, 120, 0, false);
    for uid in g.player_unit_ids(0) {
        g.remove_unit(uid);
    }
    g.players[0].techs.insert(crate::name!("sailing"));
    let galley = Item::Unit {
        unit: crate::name!("galley"),
    };
    let mut tiles: Vec<Pos> = g.map.tiles.keys().copied().collect();
    tiles.sort_unstable();
    let mut city = None;
    for pos in tiles {
        let Some(tile) = g.map.get(pos) else {
            continue;
        };
        if g.rules.is_water(tile) || !g.rules.is_passable(tile) {
            continue;
        }
        let beside_water = g
            .wdisk(pos, 1)
            .into_iter()
            .any(|other| other != pos && g.map.get(other).is_some_and(|t| g.rules.is_water(t)));
        if !beside_water {
            continue;
        }
        let settler = g.spawn_test_unit("settler", 0, pos);
        if g.apply(0, &Action::FoundCity { unit: settler }).is_err() {
            g.remove_unit(settler);
            continue;
        }
        let cid = g.player_city_ids(0)[0];
        if g.can_produce(0, cid, &galley) {
            city = Some(cid);
            break;
        }
        panic!("fixture: the first founded coastal city cannot build a Galley");
    }
    let city = city.expect("fixture: a coastal city site");
    g.players[0].normal_age_threshold = 8;
    g.players[0].era_score = 8 - short;
    Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
        city,
        Yields {
            production: 40.0,
            ..Default::default()
        },
    );
    // One turn more than the build needs: inside the closers' window.
    let (_, turns) = seat(true)
        .first_ship_for(&g, 0, city)
        .expect("fixture: a ship to build");
    g.world_era_countdown_end = Some(g.turn + turns.ceil() as u32 + 1);
    (g, city)
}

fn seat(gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    if gene {
        ai.enable_first_ship_closes_the_dark_age();
    } else {
        ai.disable_first_ship_closes_the_dark_age();
    }
    ai
}

fn heads_a_ship(g: &Game, city: u32) -> bool {
    matches!(g.cities[&city].queue.first(), Some(Item::Unit { unit })
        if g.rules.units[unit].domain.as_deref() == Some("sea"))
}

#[cfg(any())]
fn the_gene_is_an_off_by_default_opt_in() {
    assert!(!AdvancedAi::new().first_ship_closes_the_dark_age);
    let mut live = AdvancedAi::new();
    live.enable_live_bridge_universe();
    assert!(!live.first_ship_closes_the_dark_age);
    let enable = crate::ai::advanced::genes::GENES
        .iter()
        .find(|gene| gene.tag == "first-ship-closes-the-dark-age")
        .expect("an opt-in row")
        .enable;
    enable(&mut live);
    assert!(live.first_ship_closes_the_dark_age);
}

#[cfg(any())]
fn two_short_with_the_era_closing_builds_the_first_ship() {
    for (gene, expected) in [(true, true), (false, false)] {
        let (mut g, city) = coastal_board(2);
        assert_eq!(seat(gene).claim_first_ship_for_the_age(&mut g, 0), expected);
        assert_eq!(heads_a_ship(&g, city), expected);
    }
}

#[cfg(any())]
fn a_gap_the_ship_cannot_close_or_no_gap_is_left_alone() {
    for short in [0, 3, 5] {
        let (mut g, city) = coastal_board(short);
        assert!(
            seat(true).first_ship_age_short(&g, 0).is_none(),
            "short {short}"
        );
        assert!(!seat(true).claim_first_ship_for_the_age(&mut g, 0));
        assert!(!heads_a_ship(&g, city));
    }
}

#[cfg(any())]
fn an_earned_moment_or_a_ship_afloat_is_left_alone() {
    // The host's award, as the mirror now books it.
    let (mut g, city) = coastal_board(1);
    g.players[0].counters.insert(
        "historic_moment_awards:MOMENT_UNIT_CREATED_FIRST_DOMAIN_SEA_IN_WORLD".into(),
        1,
    );
    assert!(!seat(true).claim_first_ship_for_the_age(&mut g, 0));
    assert!(!heads_a_ship(&g, city));

    // The engine's own first-ship guard.
    let (mut g, city) = coastal_board(1);
    g.players[0]
        .counters
        .insert("historic_moment:first_sea_unit".into(), 1);
    assert!(!seat(true).claim_first_ship_for_the_age(&mut g, 0));
    assert!(!heads_a_ship(&g, city));
}

#[cfg(any())]
fn an_era_already_closed_is_left_alone() {
    let (mut g, city) = coastal_board(2);
    g.world_era_countdown_end = Some(g.turn);
    assert!(!seat(true).claim_first_ship_for_the_age(&mut g, 0));
    assert!(!heads_a_ship(&g, city));
}

/// A ship whose last production turn is the era's last turn is booked after
/// the era closes (live Hwacha, `civvis-t6-20261122T063243Z`): with exactly
/// as many turns left as whole production turns, and no Gold to buy, it is
/// left alone; one turn more and it is built.
#[cfg(any())]
fn a_ship_finished_on_the_eras_last_turn_is_too_late() {
    for (spare, expected) in [(0, false), (1, true)] {
        let (mut g, city) = coastal_board(2);
        let (_, turns) = seat(true)
            .first_ship_for(&g, 0, city)
            .expect("a ship it can build");
        g.world_era_countdown_end = Some(g.turn + turns.ceil() as u32 + spare);
        g.players[0].gold = 0.0;
        assert_eq!(
            seat(true).claim_first_ship_for_the_age(&mut g, 0),
            expected,
            "{turns:.2} turns of work, {spare} spare"
        );
        assert_eq!(heads_a_ship(&g, city), expected);
    }
}

#[cfg(any())]
fn the_running_ship_must_itself_beat_the_countdown() {
    for (turns, switch) in [(3.0, false), (4.0, true)] {
        let (mut g, city) = coastal_board(2);
        g.players[0].techs.insert(crate::name!("shipbuilding"));
        g.players[0].gold = 0.0;
        let galley = Item::Unit {
            unit: crate::name!("galley"),
        };
        let head = Item::Unit {
            unit: crate::name!("quadrireme"),
        };
        g.apply(
            0,
            &Action::Produce {
                city,
                item: head.clone(),
            },
        )
        .unwrap();
        for (item, quote) in [(&head, turns), (&galley, 2.0)] {
            Arc::make_mut(&mut g.host_buildable)
                .entry(city)
                .or_default()
                .entry(Game::production_block_key(item))
                .or_default()
                .turns = Some(quote);
        }
        g.world_era_countdown_end = Some(g.turn + 4);
        assert_eq!(seat(true).claim_first_ship_for_the_age(&mut g, 0), switch);
        let expected = if switch { &galley } else { &head };
        assert_eq!(g.cities[&city].queue.first(), Some(expected));
    }
}
