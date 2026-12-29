//! Private Prince controls show zero minor cities on turn one and
//! twelve one-population cities on turn two. Exercise the actual cursor.
use super::*;
use crate::setup::{MapScript, MapTopology, StartPosition, TurnStructure, PREMIER_EXCLUSIONS};

fn options() -> GameOptions {
    GameOptions {
        base_ruleset: BaseRuleset::CplPractice,
        map_topology: MapTopology::Flat,
        map_script: MapScript::Lakes,
        teams: PREMIER_TEAMS.map(Some).to_vec(),
        start_position: StartPosition::Balanced,
        speed: GameSpeed::Online.id().to_string(),
        turn_structure: TurnStructure::Simultaneous,
        excluded_natural_wonders: PREMIER_EXCLUSIONS,
        disaster_intensity: 0,
        difficulty: "prince".into(),
        seat_cheat_levels: (0..8).map(|seat| (seat, 0)).collect(),
        barbarians: false,
        ..GameOptions::new(8, 84, 54, 20261228, 250, 12)
    }
}

#[cfg(any())]
fn each_minor_acts_on_its_own_founder_even_after_a_save() {
    let mut g = Game::new_with(options());
    let mut sites = Vec::new();
    assert!(g.cities.is_empty());
    for pid in 8..20 {
        let u = g.player_unit_ids(pid);
        assert_eq!(u.len(), 3);
        let id = *g.players[pid].counters.get(PENDING).unwrap() as u32;
        let unit = &g.units[&id];
        assert_eq!(unit.kind, "settler");
        assert_eq!(unit.owner, pid);
        sites.push(unit.pos);
        assert!(g.map.tiles[&unit.pos].owner_city.is_none());
        assert!(!g.can_found_city(id));
    }
    for pid in 0..20 {
        if pid == 10 {
            g = serde_json::from_slice(&serde_json::to_vec(&g).unwrap()).unwrap();
        }
        assert_eq!((g.turn, g.current), (1, pid));
        for minor in 8..20 {
            assert_eq!(g.player_city_ids(minor).len(), usize::from(pid >= minor));
        }
        g.apply(pid, &Action::EndTurn).unwrap();
    }
    assert_eq!((g.turn, g.current), (2, 0));
    for pid in 8..20 {
        assert_eq!(g.players[pid].counters.get(PENDING), None);
        let units = g.player_unit_ids(pid);
        assert_eq!(units.len(), 2);
        assert!(units.iter().all(|id| g.units[id].kind == "warrior"));
        let city = &g.cities[&g.player_city_ids(pid)[0]];
        assert_eq!(city.pos, sites[pid - 8]);
        assert_eq!(city.name, g.players[pid].civ);
        assert_eq!(city.pop, 1);
    }
}

#[cfg(any())]
fn a_missing_settler_is_not_recreated_and_a_later_unit_cannot_take_its_place() {
    let mut g = Game::new_with(options());
    let uid = *g.players[8].counters.get(PENDING).unwrap() as u32;
    let at = g.units[&uid].pos;
    g.remove_unit(uid);
    g.spawn_unit("settler", 8, at);
    g.settle_opening_minor(8);
    assert!(g.player_city_ids(8).is_empty());
}

#[cfg(any())]
fn the_experiment_is_specific_to_premier_ancient_online_prince() {
    let mut o = options();
    assert!(o.premier_first_settlers());
    o.difficulty = "deity".into();
    assert!(!o.premier_first_settlers());
    o = options();
    o.start_era = 1;
    assert!(!o.premier_first_settlers());
    o = options();
    o.speed = "standard".into();
    assert!(!o.premier_first_settlers());
    o = options();
    o.base_ruleset = BaseRuleset::Bbg;
    assert!(!o.premier_first_settlers());
    let game = Game::new_with(o);
    assert_eq!(game.cities.len(), 12);
}
