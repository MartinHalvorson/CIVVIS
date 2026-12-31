//! What belongs on a simulated FFA board at two observation depths.

use crate::game::{Action, ActionFamilies, DuelTrades, Game, GameOptions};
use crate::setup::{BaseRuleset, GameSpeed, TurnStructure};
use crate::Pos;
use std::sync::Arc;

fn table() -> Game {
    let mut game = Game::new_with(GameOptions {
        base_ruleset: BaseRuleset::CplPractice,
        turn_structure: TurnStructure::Simultaneous,
        speed: GameSpeed::Online.id().to_owned(),
        disaster_intensity: 0,
        barbarians: false,
        seat_cheat_levels: (0..3).map(|seat| (seat, 0)).collect(),
        ..GameOptions::new(3, 40, 24, 774_261, 120, 0)
    });
    game.duel_trades = Some(DuelTrades::CplFfa);
    game.set_fog_memory(true);
    game.turn = 95;
    for tile in game.map.tiles.values_mut() {
        *tile = crate::world::Tile::new(tile.pos);
        tile.terrain = crate::name!("grassland");
    }
    game.record_contact(0, 1);
    game.board_written();
    game
}

fn views(game: &Game, pid: usize) -> [Game; 2] {
    let first = game.player_decision_view(pid);
    let second = first.player_decision_view(pid);
    [first, second]
}

fn controls(game: &Game, at: Pos) -> [Game; 2] {
    let mut practice = game.clone();
    practice.duel_trades = None;
    let mut mirror = game.clone();
    Arc::make_mut(&mut mirror.host_observed).insert(at);
    [practice, mirror]
}

#[test]
fn a_patrol_is_seen_at_the_station_without_giving_away_its_base() {
    let mut game = table();
    let base = (10, 13);
    game.place_city(1, base, None);
    game.spawn_unit("scout", 0, (9, 13));
    game.spawn_unit("scout", 2, (3, 13));
    let id = game.spawn_unit("fighter", 1, base);
    game.current = 1;
    game.board_written();
    assert!(game.player_can_see(0, base) && !game.player_can_see(2, base));
    assert!(game.player_decision_view(0).units.contains_key(&id));
    for to in [(4, 13), (4, 14)] {
        let mut g = game.clone();
        g.apply(1, &Action::AirPatrol { unit: id, to }).unwrap();
        assert!(!g.player_can_see(0, to) && g.player_can_see(2, to));
        for view in views(&g, 0) {
            assert!(!view.units.contains_key(&id));
            assert!(!view.units_at(base).contains(&id));
        }
        for view in views(&g, 2) {
            let seen = &view.units[&id];
            assert_eq!((seen.pos, seen.air_patrol_pos), (to, Some(to)));
            assert!(view.units_at(to).contains(&id));
            assert!(!view.units_at(base).contains(&id));
        }
        for owner in views(&g, 1) {
            assert!(owner.units[&id] == g.units[&id]);
        }
        for control in controls(&g, base) {
            let v = control.player_decision_view(0);
            assert_eq!(
                (v.units[&id].pos, v.units[&id].air_patrol_pos),
                (base, Some(to))
            );
        }
        assert_eq!(
            (g.units[&id].pos, g.units[&id].air_patrol_pos),
            (base, Some(to))
        );
        assert!(g.units_at(base).contains(&id));
    }
}

#[test]
fn a_visible_station_is_a_fighter_target_on_the_plan_and_in_play() {
    let mut g = table();
    let base = (10, 13);
    let target = (4, 13);
    g.place_city(1, base, None);
    let guard = g.spawn_unit("fighter", 1, base);
    g.current = 1;
    g.apply(
        1,
        &Action::AirPatrol {
            unit: guard,
            to: target,
        },
    )
    .unwrap();
    g.current = 2;
    g.record_contact(1, 2);
    g.at_war.insert((1, 2));
    let fighter = g.spawn_unit("fighter", 2, (2, 13));
    let bomber = g.spawn_unit("bomber", 2, (2, 13));
    g.board_written();
    assert!(g.player_can_see(2, target) && !g.player_can_see(2, base));
    for mut board in views(&g, 2).into_iter().chain([g.clone()]) {
        let menu = board.legal_actions_within(2, ActionFamilies::UNITS);
        let bombard = Action::AirStrike {
            unit: bomber,
            target,
        };
        let strike = Action::AirStrike {
            unit: fighter,
            target,
        };
        assert!(!menu.contains(&bombard));
        assert!(board.apply(2, &bombard).is_err());
        assert!(menu.contains(&strike));
        board.apply(2, &strike).unwrap();
        assert!(board.units[&guard].hp < 100);
    }
}

#[test]
fn a_rivals_spent_turn_is_unknown_but_its_visible_combat_effects_remain() {
    let mut g = table();
    let own = g.spawn_unit("scout", 0, (9, 13));
    let id = g.spawn_unit("warrior", 1, (10, 13));
    for uid in [own, id] {
        let u = g.units.get_mut(&uid).unwrap();
        u.moves_left = 0.;
        u.attacks_left = 0;
        u.acted = true;
        u.moved = true;
        u.zoc_stopped = true;
        u.escorted_zoc = true;
        u.started_turn_in_zoc = true;
        u.xp = 23;
    }
    let u = g.units.get_mut(&id).unwrap();
    u.hp = 61;
    u.fortified = true;
    u.fortify_turns = 2;
    u.bonus_moves = 1.;
    u.promotions.insert(crate::name!("elite_guard"));
    g.board_written();
    let original = g.units.snapshot();
    let mut fresh = g.clone();
    let rival = fresh.units.get_mut(&id).unwrap();
    rival.xp = 5;
    rival.moves_left = 1.5;
    rival.attacks_left = 1;
    rival.acted = false;
    rival.moved = false;
    rival.zoc_stopped = false;
    rival.escorted_zoc = false;
    rival.started_turn_in_zoc = false;
    fresh.board_written();
    let other = fresh.player_decision_view(0);
    for mut view in views(&g, 0) {
        let rival = &view.units[&id];
        assert!(*rival == other.units[&id]);
        assert_eq!(rival.moves_left, view.unit_max_moves(id));
        assert!(rival.moves_left >= 3.);
        assert_eq!(rival.attacks_left, view.unit_max_attacks(id));
        assert_eq!(rival.xp, 0);
        assert!(!rival.acted && !rival.moved && !rival.zoc_stopped && !rival.escorted_zoc);
        assert!(!rival.started_turn_in_zoc);
        assert_eq!(
            (rival.hp, rival.fortified, rival.fortify_turns),
            (61, true, 2)
        );
        assert_eq!(rival.promotions, g.units[&id].promotions);
        assert!(view.units[&own] == g.units[&own]);
        assert_eq!(view.units.delta_since(&original).len(), 0);
        view.units.get_mut(&id).unwrap().hp -= 1;
        assert_eq!(view.units.delta_since(&original).len(), 1);
    }
    for control in controls(&g, (10, 13)) {
        let v = control.player_decision_view(0);
        let u = &v.units[&id];
        assert_eq!((u.moves_left, u.attacks_left, u.xp), (0., 0, 23));
        assert!(u.acted && u.moved && u.started_turn_in_zoc);
    }
    assert!(g.units[&id] == *original.get(&id).unwrap());
}

/// Two scouts see the two ends of a river with a gap in the middle.
/// A tributary touches the first bank. It can take a separate Dam.
fn river(joined: bool) -> (Game, Pos, Pos, Pos, Pos) {
    let mut g = table();
    let line = (3..=11).map(|x| (x, 3)).collect::<Vec<_>>();
    let (site, same, far) = (line[0], line[1], line[8]);
    let ring = g.nbrs(site);
    let side = ring.iter().position(|&p| p == same).unwrap();
    let other = ring[(side + 1) % 6];
    for &pos in line.iter().chain([&other]) {
        g.map.tiles.get_mut(&pos).unwrap().feature = Some(crate::name!("grassland_floodplains"));
    }
    assert!(g.map.set_river_edge(site, same, true));
    assert!(g.map.set_river_edge(site, other, true));
    if joined {
        g.map.set_floodplains(vec![line, vec![other]]);
    } else {
        g.map.tiles.get_mut(&line[4]).unwrap().feature = None;
        g.map
            .set_floodplains(vec![vec![other], line[5..].to_vec(), line[..4].to_vec()]);
    }
    g.forest_at_start = if joined { 176 } else { 197 };
    g.map.polar_thaw = Arc::new(vec![vec![if joined { (24, 1) } else { (25, 1) }]]);
    g.map.polar_land = Arc::new(vec![(24, 1)]);
    g.spawn_unit("scout", 0, site);
    g.spawn_unit("scout", 0, far);
    g.board_written();
    (g, site, same, other, far)
}

#[test]
fn a_hidden_connection_does_not_join_two_explored_banks() {
    let (mut g, site, same, other, far) = river(true);
    let split = river(false).0.player_decision_view(0);
    let dam = Some(crate::name!("dam"));
    g.map.tiles.get_mut(&far).unwrap().district = dam;
    g.board_written();
    assert!(!g.dam_has_available_river(site));
    for mut v in views(&g, 0) {
        let known = v.map.floodplains();
        assert_eq!(known, split.map.floodplains());
        assert_eq!(known.len(), 3);
        assert!(known
            .iter()
            .flatten()
            .all(|p| v.map.tiles[p].terrain != "unknown"));
        assert!(v.map.floodplains_at((7, 3)).is_empty());
        assert!(v.map.polar_thaw.is_empty() && v.map.polar_land.is_empty());
        assert_eq!(v.forest_at_start, 0);
        assert_eq!(v.map.tiles[&far].district, dam);
        assert!(v.dam_has_available_river(site));
        v.map.tiles.get_mut(&other).unwrap().district = dam;
        assert!(v.dam_has_available_river(site));
        v.map.tiles.get_mut(&same).unwrap().district = dam;
        assert!(!v.dam_has_available_river(site));
    }
    for board in controls(&g, site) {
        let v = board.player_decision_view(0);
        assert_eq!(v.map.floodplains(), g.map.floodplains());
        assert_eq!(v.map.polar_thaw, g.map.polar_thaw);
        // No board an agent is handed says what is under the ice.
        assert!(v.map.polar_land.is_empty());
        assert_eq!(v.forest_at_start, 176);
    }
    assert_eq!(g.map.floodplains()[0].len(), 9);
    assert_eq!(g.forest_at_start, 176);
    assert_eq!(g.map.polar_thaw[0], [(24, 1)]);
}
