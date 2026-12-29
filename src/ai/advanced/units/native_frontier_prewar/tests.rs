use super::*;
use std::sync::Arc;

const CAPITAL: Pos = (7, 10);
const FRONTIER: Pos = (13, 10);
const STAGING: Pos = (12, 8);
const OUTSIDERS: [Pos; 3] = [(15, 10), (14, 10), (15, 11)];

fn board() -> (Game, AdvancedAi, u32, u32, u32, [u32; 3]) {
    setup(3)
}

fn setup(seats: usize) -> (Game, AdvancedAi, u32, u32, u32, [u32; 3]) {
    let mut g = Game::new_full(seats, 40, 24, 61_079, 250, 0, false);
    g.units.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
        tile.hills = false;
        tile.river_edges = [false; 6];
        tile.owner_city = None;
    }
    g.difficulty = "deity".into();
    g.current = 0;
    // The seat we mirror takes no AI difficulty bonus.
    g.human_seats.insert(0);
    g.map_script = MapScript::Pangaea;
    g.game_speed = GameSpeed::Online;
    g.victory_conditions = crate::game::VictoryConditions::parse("domination,score").unwrap();
    g.turn = 27;
    let cap = g.place_city(0, CAPITAL, None);
    let city = g.place_city(0, FRONTIER, None);
    g.place_city(1, (22, 10), None);
    if seats == 3 {
        g.place_city(2, (9, 19), None);
    }
    g.host_observed = Arc::new(g.wdisk(FRONTIER, 10).into_iter().collect());
    g.players[0].met.extend(1..seats);
    Arc::make_mut(&mut g.observed_military_power).extend([(0, 60.0), (1, 300.0)]);
    let defender = g.spawn_test_unit("warrior", 0, STAGING);
    g.spawn_test_unit("archer", 0, CAPITAL);
    let party = OUTSIDERS.map(|pos| g.spawn_test_unit("warrior", 1, pos));
    for p in OUTSIDERS {
        g.players[0].explored.insert(p);
    }
    (
        g,
        AdvancedAi::targeting(VictoryTarget::Domination),
        cap,
        city,
        defender,
        party,
    )
}

fn duel() -> (Game, AdvancedAi, u32, u32, [u32; 3]) {
    let (mut g, ai, _, city, defender, mut party) = setup(2);
    g.turn = 68;
    g.difficulty = "emperor".into();
    g.map_script = MapScript::Continents;
    g.players[1]
        .observed_diplomatic_state
        .insert(0, "UNFRIENDLY".into());
    Arc::make_mut(&mut g.observed_city_strength).insert(city, 20.0);
    g.remove_unit(party[2]);
    party[2] = g.spawn_test_unit("archer", 1, OUTSIDERS[2]);
    (g, ai, city, defender, party)
}

#[cfg(any())]
fn a_duel_mixed_column_can_threaten_after_the_opening() {
    let (mut g, ai, city, defender, _) = duel();
    let (cid, uid, _) = ai.native_frontier_prewar_route(&g, 0, &[]).unwrap();
    assert_eq!((cid, uid), (city, defender));
    assert!(ai
        .native_frontier_prewar_route(&g, 0, &[(uid, 2.0, 1)])
        .is_none());
    g.players[1]
        .observed_diplomatic_state
        .insert(0, "DENOUNCED".into());
    let score = AdvancedAi::targeting(VictoryTarget::Score);
    assert_eq!(
        score.stage_native_frontier_prewar(&mut g, 0, &[]),
        Some(uid)
    );
    assert!(!g.is_at_war(0, 1));
}

#[cfg(any())]
fn the_duel_needs_hostile_intent_and_two_visible_takers_that_can_match_the_city() {
    let (g, base_ai, city, _, party) = duel();
    for reason in [
        "unknown",
        "neutral",
        "weak troops",
        "archers",
        "unobserved",
        "other victories",
        "walls",
    ] {
        let mut g = g.clone();
        let mut ai = base_ai.clone();
        match reason {
            "unknown" => g.players[1].observed_diplomatic_state.clear(),
            "neutral" => {
                g.players[1]
                    .observed_diplomatic_state
                    .insert(0, "NEUTRAL".into());
            }
            "weak troops" => {
                Arc::make_mut(&mut g.observed_city_strength).insert(city, 21.0);
            }
            "archers" => {
                g.remove_unit(party[0]);
                g.spawn_test_unit("archer", 1, OUTSIDERS[0]);
            }
            "unobserved" => {
                Arc::make_mut(&mut g.host_observed).remove(&OUTSIDERS[2]);
            }
            "other victories" => {
                g.victory_conditions.science = true;
                ai.set_rival_rules_frozen();
            }
            "walls" => {
                Arc::make_mut(&mut g.observed_city_max_wall_hp).insert(city, 100);
            }
            _ => unreachable!(),
        }
        assert!(
            ai.native_frontier_prewar_route(&g, 0, &[]).is_none(),
            "{reason}"
        );
    }
}

#[cfg(any())]
fn one_spare_warrior_stages_when_three_capturers_mass() {
    let (mut g, ai, cap, city, defender, _) = board();
    let before = g.units[&defender].pos;
    let capital_roster = g.unit_ids_at(g.cities[&cap].pos).to_vec();
    let (chosen, unit, plan) = ai
        .native_frontier_prewar_route(&g, 0, &[])
        .expect("observed forward route");
    assert_eq!((chosen, unit), (city, defender));
    assert!(!plan.is_empty());
    assert_eq!(
        ai.stage_native_frontier_prewar(&mut g, 0, &[]),
        Some(defender)
    );
    assert!(g.wdist(g.units[&defender].pos, FRONTIER) < g.wdist(before, FRONTIER));
    assert_eq!(g.unit_ids_at(CAPITAL), capital_roster);
    assert!(!g.is_at_war(0, 1));
}

#[cfg(any())]
fn a_scout_a_ranged_unit_or_fog_cannot_supply_the_third_taker() {
    let (g, ai, _, _, _, party) = board();
    for replacement in ["scout", "archer", "battering_ram"] {
        let mut g = g.clone();
        g.remove_unit(party[2]);
        g.spawn_test_unit(replacement, 1, OUTSIDERS[2]);
        assert!(ai.native_frontier_prewar_route(&g, 0, &[]).is_none());
    }
    let mut unseen = g.clone();
    Arc::make_mut(&mut unseen.host_observed).remove(&OUTSIDERS[2]);
    assert!(ai.native_frontier_prewar_route(&unseen, 0, &[]).is_none());
}

#[cfg(any())]
fn cannot_override_a_treaty_or_existing_war_or_other_protected_setup() {
    let (g, base_ai, _, _, _, _) = board();
    for setting in [
        "friend",
        "weak",
        "already at war",
        "wide lobby",
        "late",
        "modeled",
    ] {
        let mut g = g.clone();
        let mut ai = base_ai.clone();
        match setting {
            "friend" => {
                g.players[0].friends_until.insert(1, g.turn + 8);
            }
            "weak" => {
                Arc::make_mut(&mut g.observed_military_power).insert(1, 65.0);
            }
            "already at war" => {
                assert!(g.apply(0, &Action::DeclareWar { player: 1 }).is_ok());
            }
            "wide lobby" => {
                g.victory_conditions.science = true;
                ai.set_rival_rules_frozen();
            }
            "late" => g.turn = 45,
            "modeled" => g.host_observed = Arc::new(Default::default()),
            _ => unreachable!(),
        }
        assert!(
            ai.native_frontier_prewar_route(&g, 0, &[]).is_none(),
            "{setting}"
        );
    }
}

#[cfg(any())]
fn the_existing_capital_garrison_or_claimed_or_wounded_body_isnt_a_reserve() {
    let (g, ai, _, _, defender, _) = board();
    assert!(ai
        .native_frontier_prewar_route(&g, 0, &[(defender, 2.0, 1)])
        .is_none());
    for reason in ["wounded", "out of moves", "settler"] {
        let mut g = g.clone();
        match reason {
            "wounded" => g.units.get_mut(&defender).unwrap().hp = 71,
            "out of moves" => g.units.get_mut(&defender).unwrap().moves_left = 0.0,
            "settler" => {
                g.spawn_test_unit("settler", 0, STAGING);
            }
            _ => unreachable!(),
        }
        assert!(
            ai.native_frontier_prewar_route(&g, 0, &[]).is_none(),
            "{reason}"
        );
    }
}

#[cfg(any())]
fn a_safe_center_or_a_capital_with_its_own_threat_gets_no_dispatch() {
    let (g, ai, _, city, _, _) = board();
    for reason in [
        "covered",
        "walled",
        "capital threatened",
        "frontier damaged",
    ] {
        let mut g = g.clone();
        match reason {
            "covered" => {
                g.spawn_test_unit("warrior", 0, FRONTIER);
            }
            "walled" => {
                Arc::make_mut(&mut g.observed_city_max_wall_hp).insert(city, 100);
            }
            "capital threatened" => {
                g.spawn_test_unit("warrior", 1, (8, 10));
            }
            "frontier damaged" => {
                g.cities.get_mut(&city).unwrap().hp = CITY_MAX_HP - 1;
            }
            _ => unreachable!(),
        }
        assert!(
            ai.native_frontier_prewar_route(&g, 0, &[]).is_none(),
            "{reason}"
        );
    }
}

#[cfg(any())]
fn planning_rules_stages_frontier_defender_on_six_player_continents_all_victories() {
    let (mut g, mut ai, _, city, defender, _) = setup(6);
    g.difficulty = "emperor".into();
    g.map_script = MapScript::Continents;
    g.game_speed = GameSpeed::Standard;
    g.victory_conditions = crate::game::VictoryConditions::default();
    ai.victory_target = Some(VictoryTarget::Science);
    let mut frozen = ai.clone();
    frozen.set_rival_rules_frozen();
    assert!(frozen.native_frontier_prewar_route(&g, 0, &[]).is_none());
    let (cid, uid, _) = ai.native_frontier_prewar_route(&g, 0, &[]).unwrap();
    assert_eq!((cid, uid), (city, defender));
}
