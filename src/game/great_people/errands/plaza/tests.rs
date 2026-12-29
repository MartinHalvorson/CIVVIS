//! Private league Great Person and Great Work grants. Ordinary rules and
//! regular recruitment must not trigger these bonuses.
use super::*;

fn map(leader: &str, rules: BaseRuleset) -> (Game, u32) {
    let mut g = Game::new_with(GameOptions {
        base_ruleset: rules,
        randomize_civs: true,
        civs: vec![leader.into(), "LEADER_TRAJAN".into()],
        turn_structure: TurnStructure::Simultaneous,
        teams: vec![Some(0), Some(1)],
        barbarians: false,
        ..GameOptions::new(2, 38, 24, 35810, 250, 2)
    });
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.cities.clear();
    for tile in g.map.tiles.values_mut() {
        *tile = crate::world::Tile::new(tile.pos);
        tile.terrain = crate::name!("grassland");
    }
    g.map.clear_rivers();
    let home = g.place_city(0, (4, 6), None);
    g.place_city(1, (13, 6), None);
    g.place_city(2, (8, 12), None);
    g.place_city(3, (16, 12), None);
    for other in [1, 2, 3] {
        g.players[other].alive = true;
        g.record_contact(0, other);
    }
    g.players[0].envoys.clear();
    g.players[0].explored.extend(g.map.tiles.keys().copied());
    g.current = 0;
    g.turn = 32;
    (g, home)
}

fn finish(g: &mut Game, cid: u32, building: &str) {
    assert!(g.complete_item(
        0,
        cid,
        &Item::Building {
            building: Name::new(building)
        }
    ));
}

fn diplomats(g: &Game) -> Vec<u32> {
    g.player_unit_ids(0)
        .into_iter()
        .filter(|id| g.units[id].kind == "great_diplomat")
        .collect()
}

#[cfg(any())]
fn both_kongo_leaders_receive_one_relic_for_each_plaza_building() {
    for leader in ["LEADER_MVEMBA", "LEADER_NZINGA_MBANDE"] {
        for rules in [
            BaseRuleset::Civ6,
            BaseRuleset::Bbg,
            BaseRuleset::CplPractice,
        ] {
            let (mut g, home) = map(leader, rules);
            assert_eq!(g.players[0].civ, "Kongo");
            for building in ["ancestral_hall", "foreign_ministry", "royal_society"] {
                finish(&mut g, home, building);
                finish(&mut g, home, building);
            }
            let expected = if rules.uses_bbg() { 3 } else { 0 };
            assert_eq!(
                g.players[0]
                    .great_work_pieces
                    .iter()
                    .filter(|piece| piece.kind == "relic")
                    .count(),
                expected
            );
            assert!(diplomats(&g).is_empty());
        }
    }
}

#[cfg(any())]
fn kongo_run_once_survives_loss_and_rebuilding() {
    let (mut g, home) = map("LEADER_MVEMBA", BaseRuleset::CplPractice);
    finish(&mut g, home, "audience_chamber");
    g.cities
        .get_mut(&home)
        .unwrap()
        .buildings
        .retain(|b| b.as_str() != "audience_chamber");
    let mut g: Game = serde_json::from_slice(&serde_json::to_vec(&g).unwrap()).unwrap();
    finish(&mut g, home, "audience_chamber");
    assert_eq!(g.players[0].counters.get("great_work:relic"), Some(&1));
}

#[cfg(any())]
fn three_tiers_do_not_multiply_or_share_a_civilian_slot() {
    let (mut g, home) = map(THERESA, BaseRuleset::CplPractice);
    let palace = g.cities[&home].pos;
    g.spawn_unit("builder", 0, palace);
    for group in [
        ["ancestral_hall", "warlords_throne", "audience_chamber"],
        [
            "intelligence_agency",
            "foreign_ministry",
            "grand_masters_chapel",
        ],
        ["war_department", "royal_society", "national_history_museum"],
    ] {
        finish(&mut g, home, group[0]);
        for alternative in group {
            g.grant_plaza_reward(0, home, Name::new(alternative));
        }
    }
    let ids = diplomats(&g);
    assert_eq!(ids.len(), 3);
    let positions: BTreeSet<_> = ids.iter().map(|id| g.units[id].pos).collect();
    assert_eq!(positions.len(), 3);
    assert!(!positions.contains(&palace));
    assert!(g.players[0].great_work_pieces.is_empty());
    assert!(g.players[0].counters.get("great_people").is_none());
    let loaded: Game = serde_json::from_slice(&serde_json::to_vec(&g).unwrap()).unwrap();
    assert_eq!(diplomats(&loaded), ids);
}

#[cfg(any())]
fn a_full_city_keeps_the_grant_until_room_is_available() {
    let (mut g, home) = map(THERESA, BaseRuleset::CplPractice);
    let plots = g.cities[&home].owned_tiles.clone();
    for &at in &plots {
        g.spawn_unit("builder", 0, at);
    }
    finish(&mut g, home, "ancestral_hall");
    assert_eq!(g.players[0].counters.get(WAITING), Some(&1));
    assert!(diplomats(&g).is_empty());
    let uid = g.player_unit_ids(0)[0];
    g.remove_unit(uid);
    g.send_waiting_great_people(0);
    g.send_waiting_great_people(0);
    assert_eq!(diplomats(&g).len(), 1);
    assert!(g.players[0].counters.get(WAITING).is_none());
}

#[cfg(any())]
fn the_diplomat_must_reach_the_selected_city_state_and_still_be_suzerain() {
    let (mut g, _) = map(THERESA, BaseRuleset::CplPractice);
    let target = g.player_city_ids(2)[0];
    let other = g.player_city_ids(3)[0];
    g.cities.get_mut(&other).unwrap().pop = 15;
    let at = g.cities[&target]
        .owned_tiles
        .iter()
        .copied()
        .find(|&p| p != g.cities[&target].pos)
        .unwrap();
    let uid = g.spawn_unit("great_diplomat", 0, at);
    g.set_envoys(0, 3, 3);
    assert!(!g.can_retire_commander(0, uid));
    assert!(g.do_retire_great_person(0, uid).is_err());
    g.set_envoys(0, 2, 3);
    assert!(g.commander_places(0, uid).contains(&at));
    assert!(g.can_retire_commander(0, uid));
    g.set_envoys(1, 2, 3);
    assert!(g.do_retire_great_person(0, uid).is_err());
    g.set_envoys(1, 2, 0);
    g.units.get_mut(&uid).unwrap().moves_left = 0.0;
    assert!(g.do_retire_great_person(0, uid).is_err());
    g.units.get_mut(&uid).unwrap().moves_left = 1.0;
    g.do_retire_great_person(0, uid).unwrap();
    assert!(!g.units.contains_key(&uid));
    assert_eq!(g.cities[&target].owner, 0);
    assert_eq!(g.cities[&other].owner, 3);
    assert_eq!(g.cities[&target].keepsakes.loyalty, 10);
    assert_eq!(g.cities[&target].captured_from, None);
    assert!(!g.league_city_state_kept(0));
}

#[cfg(any())]
fn favor_requires_a_palace_and_does_not_stack() {
    let (mut g, _) = map(THERESA, BaseRuleset::CplPractice);
    let from = g.favor_per_turn(0);
    g.spawn_unit("great_diplomat", 0, (4, 5));
    g.spawn_unit("great_diplomat", 0, (8, 11));
    assert_eq!(g.favor_per_turn(0), from);
    g.spawn_unit("great_diplomat", 0, (13, 5));
    g.spawn_unit("great_diplomat", 0, (14, 6));
    assert_eq!(g.favor_per_turn(0), from + 1.0);
}

#[cfg(any())]
fn a_diplomat_retreats_intact_when_an_enemy_enters() {
    let (mut g, home) = map(THERESA, BaseRuleset::CplPractice);
    g.do_declare_war(0, 1).unwrap();
    let at = (9, 6);
    let uid = g.spawn_unit("great_diplomat", 0, at);
    let attacker = g.spawn_unit("warrior", 1, at);
    g.resolve_entered_units(attacker, at);
    assert_eq!(g.units[&uid].owner, 0);
    assert_eq!(g.units[&uid].pos, g.cities[&home].pos);
    assert_eq!(g.units[&uid].moves_left, 0.0);
}
