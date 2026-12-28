//! The trigger, side, eligible unit classes, housing and tile boundaries
//! follow the private host rows and gameplay callbacks.
use super::*;

const HOME: Pos = (4, 4);

fn board(leader: &str) -> Game {
    let mut game = Game::new_with(GameOptions {
        base_ruleset: BaseRuleset::CplPractice,
        randomize_civs: true,
        civs: vec![leader.to_string(), "LEADER_TRAJAN".to_string()],
        barbarians: false,
        ..GameOptions::new(2, 36, 24, 591106, 250, 2)
    });
    assert_eq!(game.premier_leader(0).unwrap().leader.host, leader);
    for id in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(id);
    }
    game.map.clear_rivers();
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = None;
        tile.district = None;
        tile.owner_city = None;
    }
    game
}

#[test]
fn kinich_changes_at_six_and_seven_in_classical_and_heals_once_per_eureka() {
    let mut g = board("LEADER_LL_TEKINICH_II");
    g.found_city_for(0, HOME, None);
    let near = g.spawn_test_unit("warrior", 0, (10, 4));
    let far = g.spawn_test_unit("warrior", 0, (11, 4));
    let settler = g.spawn_test_unit("settler", 0, (9, 4));
    let foe = g.spawn_test_unit("warrior", 1, (12, 4));
    assert_eq!(g.leader_unit_strength(&g.units[&near]), 0.0);
    g.start_era = 1;
    assert_eq!(g.leader_unit_strength(&g.units[&near]), -2.0);
    assert_eq!(g.leader_unit_strength(&g.units[&far]), 4.0);
    assert_eq!(g.leader_unit_strength(&g.units[&settler]), 0.0);
    for (id, hp) in [(near, 90), (far, 99), (foe, 90)] {
        g.units.get_mut(&id).unwrap().hp = hp;
    }
    let initial = g.units[&near].xp;
    for _ in 0..2 {
        g.grant_eureka(0, Name::new("writing"));
    }
    assert_eq!(g.units[&near].hp, 95);
    assert_eq!(g.units[&near].xp, initial + 2);
    assert_eq!(g.units[&far].hp, 100);
    assert_eq!(g.units[&foe].hp, 90);
}

#[test]
fn kiviuq_checks_the_recon_origin_for_both_speed_and_strength() {
    let mut g = board("LEADER_LIME_THULE_DAVE");
    let scout = g.spawn_test_unit("scout", 0, HOME);
    let warrior = g.spawn_test_unit("warrior", 0, (6, 4));
    let moves = g.unit_base_max_moves_at(scout, HOME);
    assert_eq!(g.leader_unit_strength(&g.units[&scout]), 0.0);
    for terrain in ["tundra", "snow"] {
        for pos in [HOME, (6, 4)] {
            let t = g.map.tiles.get_mut(&pos).unwrap();
            t.terrain = Name::new(terrain);
            t.hills = terrain == "snow";
        }
        assert_eq!(g.unit_base_max_moves_at(scout, HOME), moves + 1.0);
        assert_eq!(g.unit_base_max_moves_at(scout, (5, 4)), moves);
        assert_eq!(g.leader_unit_strength(&g.units[&scout]), 5.0);
        assert_eq!(g.leader_unit_strength(&g.units[&warrior]), 0.0);
    }
}

#[test]
fn olympias_counts_living_city_states_for_melee_and_heavy_attacks_only() {
    let mut g = board("LEADER_JFD_OLYMPIAS");
    let melee = g.spawn_test_unit("warrior", 0, HOME);
    let horse = g.spawn_test_unit("knight", 0, (5, 4));
    let ranged = g.spawn_test_unit("archer", 0, (6, 4));
    let foe = g.spawn_test_unit("warrior", 1, (4, 5));
    let district = g.ability_against_district(&g.units[&melee]);
    for minor in [2, 3] {
        g.land_envoys(0, minor, 3);
    }
    assert_eq!(
        g.leader_strength_against_unit(&g.units[&melee], &g.units[&foe], true),
        4.0
    );
    assert_eq!(
        g.leader_strength_against_unit(&g.units[&melee], &g.units[&foe], false),
        0.0
    );
    assert_eq!(g.ability_against_district(&g.units[&melee]), district + 4.0);
    assert_eq!(g.olympias_attack(&g.units[&horse]), 4.0);
    assert_eq!(g.olympias_attack(&g.units[&ranged]), 0.0);
    g.players[2].alive = false;
    assert_eq!(g.olympias_attack(&g.units[&melee]), 2.0);
}

#[test]
fn migration_marks_each_site_once_and_never_runs_on_a_mirror_refresh() {
    let mut g = board("LEADER_MER_THEODORIC");
    let capital = g.found_city_for(0, HOME, None);
    let distant = g.found_city_for(0, (22, 4), None);
    let before = g.cities[&capital].pop;
    g.players[0].civics.insert(Name::new("early_empire"));
    g.gothic_migration(0, distant, (22, 4));
    assert_eq!(g.cities[&capital].pop, before);
    g.place_city(0, (4, 10), None);
    assert_eq!(g.cities[&capital].pop, before);
    assert!(g.city_housing_headroom(&g.cities[&capital]) > 1.0);
    let second = g.found_city_for(0, (10, 4), None);
    g.gothic_migration(0, second, (10, 4));
    assert_eq!(g.cities[&capital].pop, before + 1);
    assert_eq!(g.cities[&second].pop, 1);
    assert_eq!(g.cities[&distant].pop, 1);
}

#[test]
fn coral_construction_requires_a_coastal_city_and_a_district() {
    let mut g = board("LEADER_SUK_AL_HASAN");
    let city = g.found_city_for(0, HOME, None);
    let item = Item::District {
        district: Name::new("campus"),
        pos: (4, 5),
    };
    assert_eq!(g.leader_production_pct(0, &g.cities[&city], &item), 0.0);
    g.map.tiles.get_mut(&(5, 4)).unwrap().terrain = crate::name!("coast");
    assert_eq!(g.leader_production_pct(0, &g.cities[&city], &item), 25.0);
    let unit = Item::Unit {
        unit: Name::new("warrior"),
    };
    assert_eq!(g.leader_production_pct(0, &g.cities[&city], &unit), 0.0);
}
