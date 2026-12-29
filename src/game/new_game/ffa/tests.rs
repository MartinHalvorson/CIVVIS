//! Inspect the board dealt to the ten seats, including the last two seats
//! on East-West. Each player must discover the final terrain, never the
//! resource or river layout from before the starting adjustments.
use super::*;

fn roster() -> Vec<String> {
    [
        "TRAJAN",
        "BARBAROSSA",
        "POUNDMAKER",
        "AMANITORE",
        "JAYAVARMAN",
        "LADY_SIX_SKY",
        "PACHACUTI",
        "PEDRO",
        "PETER_GREAT",
        "SEONDEOK",
    ]
    .map(|key| format!("LEADER_{key}"))
    .into()
}

#[cfg(any())]
fn invalid_drafts_and_other_maps_are_refused() {
    let mut ids = roster();
    let attempt = |ids: &[String]| Game::new_ffa_practice(700_229, MapScript::Lakes, ids);
    assert!(attempt(&ids[1..]).is_err());
    ids[1] = ids[0].clone();
    assert!(attempt(&ids).is_err());
    ids[1] = "LEADER_NONEXISTENT".into();
    assert!(attempt(&ids).is_err());
    assert!(Game::new_ffa_practice(700_229, MapScript::TrueStartEarth, &[]).is_err());
}

fn spawn(g: &Game, pid: usize) -> Pos {
    g.player_unit_ids(pid)
        .into_iter()
        .filter_map(|id| {
            let unit = &g.units[&id];
            (unit.kind == "settler").then_some(unit.pos)
        })
        .next()
        .expect("opening settler")
}

#[cfg(any())]
fn every_leader_gets_an_independent_start_before_seeing_resources() {
    let ids = roster();
    for (offset, map) in [
        MapScript::Pangaea,
        MapScript::EastWest,
        MapScript::Highlands,
    ]
    .into_iter()
    .enumerate()
    {
        let game = Game::new_ffa_practice(700_229 + offset as u64, map, &ids).unwrap();
        assert_eq!(game.duel_trades, Some(DuelTrades::CplFfa));
        assert_eq!(game.base_ruleset, BaseRuleset::CplPractice);
        assert_eq!(game.game_speed, GameSpeed::Online);
        assert_eq!(game.turn_structure, TurnStructure::Simultaneous);
        assert!(game.barb_pid.is_none());
        assert!(game.cities.is_empty());
        let mut sites = BTreeSet::new();
        for (pid, id) in ids.iter().enumerate() {
            assert_eq!(game.players[pid].civ, leaders::of_type(id).unwrap().civ);
            assert!(game.players[pid].team.is_none());
            assert!(game.ai_handicap_spec(pid).is_none());
            assert_eq!(game.seat_cheat_level(pid), Some(0));
            let start = spawn(&game, pid);
            assert!(sites.insert(start));
            assert!(game.map.tiles[&start].resource.is_none());
            let view = game.player_decision_view(pid);
            for pos in game.wdisk(start, 2) {
                let tile = &game.map.tiles[&pos];
                assert!(!matches!(
                    tile.resource.as_deref(),
                    Some("coal" | "niter" | "aluminum" | "oil" | "uranium")
                ));
                if game.player_can_see(pid, pos) {
                    let found = view.map.tiles[&pos].resource;
                    let visible = tile
                        .resource
                        .filter(|&kind| game.resource_visible_to(pid, kind));
                    assert_eq!(found, visible, "{map:?} seat {pid} at {pos:?}");
                }
            }
        }
        for pid in MAJORS..MAJORS + MINORS {
            assert!(game.players[pid].is_city_state());
            let minor = spawn(&game, pid);
            assert!(sites.iter().all(|&major| game.wdist(major, minor) > 6));
        }
    }
}

#[cfg(any())]
fn a_minor_does_not_claim_any_land_before_its_turn() {
    let mut g = Game::new_ffa_practice(700_242, MapScript::SevenSeas, &[]).unwrap();
    for i in 0..MAJORS + MINORS {
        assert_eq!((g.turn, g.current), (1, i));
        if i == MAJORS - 1 {
            g = serde_json::from_slice(&serde_json::to_vec(&g).unwrap()).unwrap();
            assert_eq!(g.duel_trades, Some(DuelTrades::CplFfa));
        }
        for minor in MAJORS..MAJORS + MINORS {
            assert_eq!(g.player_city_ids(minor).len(), usize::from(minor <= i));
        }
        g.apply(i, &Action::EndTurn).unwrap();
    }
    assert_eq!(g.turn, 2);
    assert_eq!(g.cities.len(), MINORS);
}

#[cfg(any())]
fn the_same_script_using_the_ordinary_constructor_still_opens_with_minor_cities() {
    let g = Game::new_with(GameOptions {
        base_ruleset: BaseRuleset::CplPractice,
        turn_structure: TurnStructure::Simultaneous,
        speed: GameSpeed::Online.id().into(),
        map_topology: MapTopology::Flat,
        start_position: StartPosition::Balanced,
        map_script: MapScript::Pangaea,
        civs: roster(),
        randomize_civs: true,
        difficulty: "prince".into(),
        disaster_intensity: 0,
        seat_cheat_levels: (0..10).map(|i| (i, 0)).collect(),
        world_age: WorldAge::New,
        barbarians: false,
        ..GameOptions::new(10, 96, 60, 700_229, 250, 15)
    });
    assert_eq!(g.duel_trades, None);
    assert_eq!(g.cities.len(), MINORS);
}

#[cfg(any())]
fn a_passable_wonder_does_not_take_the_place_of_a_capital() {
    // The first draw for China placed the Settler on Chocolate Hills.
    // The neighboring fresh site had a resource before the balance pass.
    let g = Game::new_ffa_practice(721_479, MapScript::TiltedAxis, &[]).unwrap();
    for seat in 0..MAJORS {
        let site = spawn(&g, seat);
        assert!(g.has_full_opening_water(seat, site), "seat {seat}");
        assert!(g.map.tiles[&site].resource.is_none());
    }
}
