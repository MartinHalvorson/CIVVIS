use super::*;
use crate::ai::advanced::objective_board::TaskForce;

fn scenario() -> (Game, AdvancedAi, u32, u32, u32) {
    let mut g = Game::new_full(2, 42, 24, 7351, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.map.clear_rivers();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
    }
    let capital = g.found_city_for(0, (12, 10), None);
    g.found_city_for(1, (25, 10), None);
    g.current = 0;
    g.turn = 148;
    g.difficulty = "deity".into();
    g.map_script = crate::setup::MapScript::Pangaea;
    g.game_speed = crate::setup::GameSpeed::Online;
    g.victory_conditions = crate::game::VictoryConditions::parse("domination,score").unwrap();
    g.at_war.insert((0, 1));
    g.at_war.insert((1, 0));
    g.players[0].met.insert(1);
    g.players[1].met.insert(0);
    g.players[0].explored.extend(g.map.tiles.keys().copied());
    g.host_observed = Arc::new(g.map.tiles.keys().copied().collect());
    let city = g.cities.get_mut(&capital).unwrap();
    city.hp = 188;
    let knight = g.spawn_test_unit("knight", 0, (6, 10));
    let enemy = g.spawn_test_unit("pikeman", 1, (13, 10));
    let mut ai = AdvancedAi::new();
    ai.objective_board = true;
    ai.objective_board_state.forces.push(TaskForce {
        id: 22,
        objective_key: ObjectiveKey::Defend(capital),
        domain: ForceDomain::Land,
        units: vec![knight],
        rally: (12, 10),
        doctrine_state: ForcePosture::Engage,
        aimed_at: (12, 10),
        formed: g.turn,
    });
    (g, ai, capital, knight, enemy)
}

#[cfg(any())]
fn a_paced_native_defender_takes_a_safe_stage_instead_of_its_old_slot() {
    let (mut g, mut ai, capital, knight, _) = scenario();
    let center = g.cities[&capital].pos;
    let slot = (10, 10);
    let plan = PositionPlan {
        group: 22,
        target: (18, 10),
        contacts: 0,
        slots: Vec::new(),
        placements: vec![Placement {
            unit: knight,
            tile: slot,
            role: Some(SlotRole::Front),
            depth: 2,
        }],
        pace_floor: Some((10, 2)),
    };
    let mut field = DangerField::new(&g, 0);
    let (ordinary, held) =
        ai.position_end_tile(&g, &mut field, knight, slot, &BTreeSet::new(), &plan);
    assert!(
        held && g.wdist(ordinary, center) > 3,
        "control obeys the column's pace"
    );
    assert_eq!(ai.native_capital_relief_anchor(&g, 0, 22), Some(center));
    assert_eq!(ai.apply_position_plan(&mut g, 0, &mut field, &plan), (1, 0));
    let landed = g.units[&knight].pos;
    assert!((2..=3).contains(&g.wdist(landed, center)));
    assert!(field.danger(landed, knight) <= NO_DANGER);
    assert_eq!(g.units[&knight].hp, 100);
}

#[cfg(any())]
fn an_unassigned_or_unthreatened_capital_does_not_bypass_pace() {
    let (fixture, base_ai, capital, _, enemy) = scenario();
    let center = fixture.cities[&capital].pos;
    assert_eq!(base_ai.native_capital_relief_anchor(&fixture, 0, 25), None);
    for case in ["fresh city", "unseen", "standard speed", "no major contact"] {
        let mut g = fixture.clone();
        let mut ai = base_ai.clone();
        match case {
            "fresh city" => g.cities.get_mut(&capital).unwrap().hp = CITY_MAX_HP,
            "unseen" => {
                let at = g.units[&enemy].pos;
                Arc::make_mut(&mut g.host_observed).remove(&at);
            }
            "standard speed" => {
                g.game_speed = crate::setup::GameSpeed::Standard;
                ai.set_rival_rules_frozen();
            }
            "no major contact" => g.remove_unit(enemy),
            _ => unreachable!(),
        }
        assert_eq!(
            ai.native_capital_relief_anchor(&g, 0, 22),
            None,
            "{case}: ordinary formation pace still holds for {center:?}"
        );
    }
}

#[cfg(any())]
fn reservations_fog_and_wounds_leave_the_ordinary_pace_alone() {
    let (fixture, _, capital, knight, _) = scenario();
    let center = fixture.cities[&capital].pos;
    let ordinary = (8, 10);
    let mut field = DangerField::new(&fixture, 0);
    let option = AdvancedAi::native_capital_relief_step(
        &fixture,
        &mut field,
        knight,
        center,
        ordinary,
        &BTreeSet::new(),
    );
    assert!(option.is_some());
    let reserved: BTreeSet<_> = fixture.wdisk(center, 3).into_iter().collect();
    assert!(AdvancedAi::native_capital_relief_step(
        &fixture, &mut field, knight, center, ordinary, &reserved,
    )
    .is_none());
    let mut unobserved = fixture.clone();
    for tile in &reserved {
        Arc::make_mut(&mut unobserved.host_observed).remove(tile);
    }
    let mut field = DangerField::new(&unobserved, 0);
    assert!(AdvancedAi::native_capital_relief_step(
        &unobserved,
        &mut field,
        knight,
        center,
        ordinary,
        &BTreeSet::new(),
    )
    .is_none());

    let mut wounded = fixture.clone();
    wounded.units.get_mut(&knight).unwrap().hp = NATIVE_RELIEF_MIN_HP - 1;
    let mut field = DangerField::new(&wounded, 0);
    assert!(AdvancedAi::native_capital_relief_step(
        &wounded,
        &mut field,
        knight,
        center,
        ordinary,
        &BTreeSet::new(),
    )
    .is_none());
}

#[cfg(any())]
fn a_reachable_but_exposed_stage_is_not_taken() {
    let (mut g, _, capital, knight, _) = scenario();
    let center = g.cities[&capital].pos;
    let ordinary = (8, 10);
    let mut field = DangerField::new(&g, 0);
    let stage = AdvancedAi::native_capital_relief_step(
        &g,
        &mut field,
        knight,
        center,
        ordinary,
        &BTreeSet::new(),
    )
    .expect("a dry stage without attackers");
    let stand = g
        .wring(stage, 2)
        .into_iter()
        .filter(|pos| g.city_at(*pos).is_none() && g.unit_ids_at(*pos).is_empty())
        .min_by_key(|pos| g.wdist(*pos, center))
        .expect("archer firing position");
    g.spawn_test_unit("archer", 1, stand);
    assert!(
        g.reachable(knight).contains(&stage),
        "it is still reachable"
    );
    let mut field = DangerField::new(&g, 0);
    assert!(field.danger(stage, knight) > NO_DANGER);
    let reserved: BTreeSet<_> = g
        .wdisk(center, 3)
        .into_iter()
        .filter(|pos| *pos != stage)
        .collect();
    assert!(AdvancedAi::native_capital_relief_step(
        &g, &mut field, knight, center, ordinary, &reserved,
    )
    .is_none());
}

#[cfg(any())]
fn planning_rules_relieves_threatened_capital_on_any_map_speed_and_rival() {
    let (mut g, ai, capital, _, enemy) = scenario();
    let center = g.cities[&capital].pos;
    g.difficulty = "emperor".into();
    g.map_script = crate::setup::MapScript::Continents;
    g.game_speed = crate::setup::GameSpeed::Standard;
    g.victory_conditions = crate::game::VictoryConditions::default();
    let rival = g.players.len();
    let mut extra = g.players[1].clone();
    extra.id = rival;
    g.players.push(extra);
    g.at_war.clear();
    g.at_war.insert((0, rival));
    g.at_war.insert((rival, 0));
    g.players[0].met.insert(rival);
    g.units.get_mut(&enemy).unwrap().owner = rival;

    let mut frozen = ai.clone();
    frozen.set_rival_rules_frozen();
    assert_eq!(frozen.native_capital_relief_anchor(&g, 0, 22), None);
    assert_eq!(ai.native_capital_relief_anchor(&g, 0, 22), Some(center));
}
