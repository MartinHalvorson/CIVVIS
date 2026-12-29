//! Native duel move-and-fire and maneuver choices price fresh fort fire.

use super::*;

fn field_position() -> (Game, Vec<Shooter>, Vec<Target>, Vec<Candidate>) {
    let mut g = Game::new_full(2, 26, 20, 133839, 250, 0, false);
    for id in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(id);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
    }
    g.found_city_for(0, (4, 8), None);
    g.found_city_for(1, (12, 8), None);
    let fort = g.city_at((12, 8)).unwrap();
    g.cities.get_mut(&fort).unwrap().wall_hp = 100;
    std::sync::Arc::make_mut(&mut g.observed_city_ranged_strength).insert(fort, 15.0);
    g.at_war.insert((0, 1));
    g.game_speed = crate::setup::GameSpeed::Online;
    g.victory_conditions = crate::game::VictoryConditions::parse("domination,score").unwrap();
    std::sync::Arc::make_mut(&mut g.host_observed).extend([(9, 8), (10, 8), (12, 8)]);
    let shooters = [(9, 8), (9, 9)]
        .into_iter()
        .map(|pos| Shooter {
            uid: g.spawn_test_unit("archer", 0, pos),
            pos,
            hp: 100,
            cost: 60.0,
            value: 120.0,
            holds_walls: false,
        })
        .collect();
    let target = Target {
        uid: g.spawn_test_unit("swordsman", 1, (11, 8)),
        pos: (11, 8),
        hp: 33,
        strength: 35.0,
        kill_value: 280.0,
        siege: false,
        captures: true,
        ranged: false,
        wall_threat: 0.0,
        hostage: 0.0,
    };
    let candidates = vec![
        Candidate {
            shooter: 0,
            target: 0,
            from: (10, 8),
            ranged: true,
            att: 25.0,
            def_base: 35.0,
            host: Some((13.0, 0.0)),
            kill_only: false,
        },
        Candidate {
            shooter: 1,
            target: 0,
            from: (9, 9),
            ranged: true,
            att: 25.0,
            def_base: 35.0,
            host: Some((25.0, 0.0)),
            kill_only: false,
        },
    ];
    (g, shooters, vec![target], candidates)
}

fn starts(
    g: &Game,
    shooters: &[Shooter],
    targets: &[Target],
    candidates: &[Candidate],
) -> (BeamState, DangerField) {
    let mut field = DangerField::from_hostiles(g, 0, Vec::new());
    let first = BeamState::empty(targets.len())
        .extend(0, &candidates[0], shooters, targets, &mut field, false)
        .unwrap();
    (first, field)
}

#[cfg(any())]
fn a_fresh_city_shot_requires_a_kill_when_the_shooter_would_lose_the_trade() {
    let (g, shooters, targets, candidates) = field_position();
    let (first, mut field) = starts(&g, &shooters, &targets, &candidates);
    assert!(field.new_structure_reply(shooters[0].uid, (9, 8), (10, 8)) > 26.0);
    assert_eq!(
        first.terminal(&shooters, &targets, &candidates),
        f64::NEG_INFINITY
    );
    let kill = first
        .extend(1, &candidates[1], &shooters, &targets, &mut field, false)
        .unwrap();
    assert!(
        kill.terminal(&shooters, &targets, &candidates) > 0.0,
        "the joint kill is still valuable"
    );
}

#[cfg(any())]
fn the_city_trade_leaves_existing_exposure_safe_stands_and_other_lobbies_alone() {
    let (g, shooters, targets, candidates) = field_position();
    for kind in [
        "already there",
        "standing elsewhere",
        "walls down",
        "off lobby",
        "close trade",
        "home emergency",
    ] {
        let (mut g, mut shooters, mut targets, mut candidates) = (
            g.clone(),
            shooters.clone(),
            targets.clone(),
            candidates.clone(),
        );
        match kind {
            "already there" => {
                g.relocate(shooters[0].uid, (10, 8));
                shooters[0].pos = (10, 8);
            }
            "standing elsewhere" => candidates[0].from = (9, 7),
            "walls down" => {
                let cid = g.city_at((12, 8)).unwrap();
                g.cities.get_mut(&cid).unwrap().wall_hp = 0;
            }
            "off lobby" => g.victory_conditions.culture = true,
            "close trade" => candidates[0].host = Some((20.0, 0.0)),
            "home emergency" => targets[0].wall_threat = 1.0,
            _ => unreachable!(),
        }
        let (first, _) = starts(&g, &shooters, &targets, &candidates);
        assert!(
            first.terminal(&shooters, &targets, &candidates).is_finite(),
            "{kind}"
        );
    }
}

#[cfg(any())]
fn fresh_fire_distinguishes_a_new_fort_from_an_existing_threat() {
    let (mut g, _, _, _) = field_position();
    assert!(DangerField::enters_fort_fire(&g, 0, (9, 8), (10, 8)));
    assert!(!DangerField::enters_fort_fire(&g, 0, (10, 8), (10, 9)));
    assert!(!DangerField::enters_fort_fire(&g, 0, (9, 8), (9, 9)));
    let fort = g.city_at((12, 8)).unwrap();
    g.cities.get_mut(&fort).unwrap().wall_hp = 0;
    assert!(!DangerField::enters_fort_fire(&g, 0, (9, 8), (10, 8)));
}
