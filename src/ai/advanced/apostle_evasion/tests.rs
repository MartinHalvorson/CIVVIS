use super::*;
use std::collections::HashSet;

mod safety;

/// A cleared two-player board with a rival Orthodox Apostle on a land tile
/// and our Buddhist Missionary on a land tile its strike envelope reaches,
/// chosen so a single step leaves the envelope. Returns the game, our unit,
/// the rival and the envelope (every tile the rival can strike).
fn chased() -> Option<(Game, u32, u32, HashSet<Pos>)> {
    let mut game = Game::new_full(2, 32, 20, 4_242, 200, 0, false);
    for pid in [0, 1] {
        for uid in game.player_unit_ids(pid) {
            game.remove_unit(uid);
        }
    }
    let mut land: Vec<Pos> = game
        .map
        .tiles
        .iter()
        .filter(|(_, tile)| game.rules.is_passable(tile) && !game.rules.is_water(tile))
        .map(|(pos, _)| *pos)
        .collect();
    land.sort();
    for rival_at in land.iter().copied() {
        let mut probe = game.clone();
        let rival = probe.spawn_unit("apostle", 1, rival_at);
        probe.units.get_mut(&rival)?.religion = Some("orthodoxy".into());
        let mut stands: HashSet<Pos> = probe.threat_reach(rival).into_iter().collect();
        stands.insert(rival_at);
        let envelope: HashSet<Pos> = land
            .iter()
            .copied()
            .filter(|pos| {
                stands
                    .iter()
                    .any(|from| *from != *pos && probe.wdist(*from, *pos) <= 1)
            })
            .collect();
        let edge = land.iter().copied().find(|pos| {
            envelope.contains(pos)
                && !stands.contains(pos)
                && probe
                    .nbrs(*pos)
                    .into_iter()
                    .any(|next| land.contains(&next) && !envelope.contains(&next))
        });
        if let Some(ours_at) = edge {
            let mine = probe.spawn_unit("missionary", 0, ours_at);
            probe.units.get_mut(&mine)?.religion = Some("buddhism".into());
            return Some((probe, mine, rival, envelope));
        }
    }
    None
}

fn armed() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_spreader_steps_out_of_the_apostle();
    ai
}

/// Off, nothing is read; on, the rival that would win the fight is a threat.
#[cfg(any())]
fn a_winning_rival_apostle_is_read_only_with_the_gene() {
    let Some((game, mine, _rival, _)) = chased() else {
        panic!("fixture: a land tile at the edge of the Apostle's reach");
    };
    assert!(AdvancedAi::new()
        .theological_threats(&game, 0, mine)
        .is_empty());
    assert_eq!(armed().theological_threats(&game, 0, mine).len(), 1);
}

/// On, the threatened Missionary steps out of the envelope; off, the flee
/// reads nothing and the caller goes on with its turn.
#[cfg(any())]
fn the_missionary_steps_out_of_the_apostles_reach() {
    let Some((game, mine, _rival, envelope)) = chased() else {
        panic!("fixture: a land tile at the edge of the Apostle's reach");
    };
    let mut off = game.clone();
    assert_eq!(
        AdvancedAi::new().religious_unit_evades_apostles(&mut off, 0, mine),
        None
    );

    let mut on = game.clone();
    let acted = armed().religious_unit_evades_apostles(&mut on, 0, mine);
    assert_eq!(acted, Some(true), "on: the flee acts");
    let after = on.units[&mine].pos;
    assert!(
        !envelope.contains(&after),
        "on: the new tile is out of reach ({after:?})"
    );
}

/// The march never steps into the envelope toward a target beyond it.
#[cfg(any())]
fn the_march_does_not_walk_into_the_reach() {
    let Some((mut game, mine, rival, envelope)) = chased() else {
        panic!("fixture: a land tile at the edge of the Apostle's reach");
    };
    // Walk ours one step out first, then aim it at the rival's own tile.
    let ai = armed();
    assert_eq!(
        ai.religious_unit_evades_apostles(&mut game, 0, mine),
        Some(true)
    );
    game.units.get_mut(&mine).unwrap().moves_left = 4.0;
    let target = game.units[&rival].pos;
    let before = game.units[&mine].pos;
    let _ = ai.religious_step_toward_range(&mut game, 0, mine, target, 1);
    let after = game.units[&mine].pos;
    assert!(
        after == before || !envelope.contains(&after),
        "on: the step stays out of reach ({before:?} -> {after:?})"
    );
}

/// The probe reads the shipped preview on the unit's own tile, and a tile of
/// ours beside our own unit of the faith reads it stronger, never weaker.
#[cfg(any())]
fn the_probe_preview_matches_the_shipped_one_in_place() {
    let Some((game, mine, rival, _)) = chased() else {
        panic!("fixture: a land tile at the edge of the Apostle's reach");
    };
    let here = game.units[&mine].pos;
    assert_eq!(
        game.theological_exchange_preview_with_defender_at(rival, mine, here),
        game.theological_exchange_preview(rival, here),
    );
    // Off its tile the unit does not count itself as a neighbour of its faith.
    let beside = game
        .nbrs(here)
        .into_iter()
        .find(|pos| game.units_at(*pos).is_empty())
        .unwrap();
    let mut alone = game.clone();
    alone.remove_unit(mine);
    let ghost = alone.spawn_unit("missionary", 0, beside);
    alone.units.get_mut(&ghost).unwrap().religion = Some("buddhism".into());
    assert_eq!(
        game.theological_exchange_preview_with_defender_at(rival, mine, beside),
        alone.theological_exchange_preview(rival, beside),
    );
}

const DETOUR_START: Pos = (5, 5);
const DETOUR_SIDE: Pos = (5, 6);
const DETOUR_CENTER: Pos = (6, 6);
const DETOUR_SPREAD: Pos = (7, 6);
const DETOUR_CITY: Pos = (8, 5);

fn detour_board() -> (Game, AdvancedAi, u32) {
    detour_board_with_barbarians(false)
}

fn detour_board_with_barbarians(barbarians: bool) -> (Game, AdvancedAi, u32) {
    let mut game = Game::new_full(2, 24, 16, 335, 200, 0, barbarians);
    for pid in [0, 1] {
        for id in game.player_unit_ids(pid) {
            game.remove_unit(id);
        }
    }
    let positions: Vec<_> = game.map.tiles.keys().copied().collect();
    for pos in positions {
        let tile = game.map.tiles.get_mut(&pos).unwrap();
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
    }
    game.found_city_for(1, DETOUR_CITY, None);
    game.record_contact(0, 1);
    game.players[0].religion = Some("buddhism".into());
    let unit = game.spawn_unit("missionary", 0, DETOUR_START);
    let spreader = game.units.get_mut(&unit).unwrap();
    spreader.religion = Some("buddhism".into());
    spreader.charges = 3;
    spreader.moves_left = 4.0;
    game.host_observed = std::sync::Arc::new(
        [
            DETOUR_START,
            DETOUR_SIDE,
            DETOUR_CENTER,
            DETOUR_SPREAD,
            DETOUR_CITY,
        ]
        .into_iter()
        .collect(),
    );
    let mut ai = AdvancedAi::targeting(VictoryTarget::Religion);
    ai.enable_spreader_steps_out_of_the_apostle();
    (game, ai, unit)
}

#[cfg(any())]
fn the_native_detour_can_start_sideways_and_reach_the_right_city() {
    let (game, ai, unit) = detour_board();
    assert_eq!(
        game.wdist(DETOUR_START, DETOUR_CITY),
        game.wdist(DETOUR_SIDE, DETOUR_CITY),
        "the legacy short-step fallback cannot choose the side"
    );
    assert_eq!(game.wdist(DETOUR_SPREAD, DETOUR_CITY), 1);
    assert_eq!(
        ai.native_spreader_detour(&game, 0, unit, DETOUR_CITY, 1, |_| true),
        Some(DETOUR_SIDE),
    );
}

#[cfg(any())]
fn the_native_detour_does_not_send_a_spreader_down_an_unproved_corridor() {
    let (mut game, ai, unit) = detour_board();
    assert_eq!(
        ai.native_spreader_detour(&game, 0, unit, DETOUR_CITY, 1, |pos| pos != DETOUR_CENTER),
        None,
        "a safe start is not enough with danger deeper in the route"
    );
    std::sync::Arc::make_mut(&mut game.host_observed).remove(&DETOUR_CENTER);
    assert_eq!(
        ai.native_spreader_detour(&game, 0, unit, DETOUR_CITY, 1, |_| true),
        None,
        "unobserved terrain cannot complete the route"
    );
}

#[cfg(any())]
fn the_native_detour_does_not_route_an_out_of_scope_or_spent_spreader() {
    let (mut game, ai, unit) = detour_board();
    let science = AdvancedAi::targeting(VictoryTarget::Science);
    assert_eq!(
        science.native_spreader_detour(&game, 0, unit, DETOUR_CITY, 1, |_| true),
        None,
    );
    game.units.get_mut(&unit).unwrap().charges = 0;
    assert_eq!(
        ai.native_spreader_detour(&game, 0, unit, DETOUR_CITY, 1, |_| true),
        None,
    );
}

#[cfg(any())]
fn an_embarked_spreader_can_sail_around_a_raider_on_the_direct_approach() {
    let (mut game, mut ai, unit) = detour_board_with_barbarians(true);
    ai.enable_missionary_evades_raiders();
    game.players[0].techs.insert(crate::name!("shipbuilding"));
    game.players[0].explored.insert(DETOUR_CITY);
    game.map.tiles.get_mut(&DETOUR_START).unwrap().terrain = crate::name!("coast");
    let raider = game.spawn_unit("warrior", game.barb_pid.unwrap(), (6, 3));
    game.current = 0;
    let ctx = ai.religious_march_context(&game, 0, unit);
    assert!(game.is_embarked(&game.units[&unit]));
    assert!(ctx.field_active && !ctx.apostle.active);
    assert!(game.threat_reach(raider).contains(&(6, 5)));
    assert!(!game.threat_reach(raider).contains(&DETOUR_SIDE));
    assert_eq!(game.route_step(unit, DETOUR_CITY, 1), Some((6, 5)));
    assert_eq!(
        AdvancedAi::pick_religious_field_step(&game, unit, DETOUR_CITY, 1, &ctx),
        None
    );
    let mut uncharted = game.clone();
    std::sync::Arc::make_mut(&mut uncharted.host_observed).remove(&DETOUR_CENTER);
    uncharted.players[0].explored.remove(&DETOUR_CENTER);
    assert!(!ai.advanced_missionary_step(&mut uncharted, 0, unit, true));
    assert_eq!(uncharted.units[&unit].pos, DETOUR_START);
    // The first step needs current sight, but a distant leg can cross
    // charted terrain that is no longer in a unit's sight radius.
    uncharted.players[0].explored.insert(DETOUR_CENTER);
    assert!(ai.advanced_missionary_step(&mut uncharted, 0, unit, true));
    assert_eq!(uncharted.units[&unit].pos, DETOUR_SIDE);
    let mut unseen = game.clone();
    std::sync::Arc::make_mut(&mut unseen.host_observed).remove(&DETOUR_SIDE);
    unseen.players[0].explored.insert(DETOUR_SIDE);
    assert!(!ai.advanced_missionary_step(&mut unseen, 0, unit, true));

    let mut off = AdvancedAi::targeting(VictoryTarget::Religion);
    off.enable_missionary_evades_raiders();
    off.disable_spreader_steps_out_of_the_apostle();
    assert!(!off.advanced_missionary_step(&mut game.clone(), 0, unit, true));

    assert!(ai.advanced_missionary_step(&mut game, 0, unit, true));
    assert_eq!(game.units[&unit].pos, DETOUR_SIDE);
    assert_eq!(game.units[&unit].charges, 3);
}
