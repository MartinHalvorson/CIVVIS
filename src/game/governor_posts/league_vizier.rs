//! The Grand Vizier in BBG and the two Ottoman leaders on the Premier roster.
use super::*;

fn table(rules: BaseRuleset) -> (Game, u32, u32) {
    let mut g = Game::new_with(GameOptions {
        base_ruleset: rules,
        barbarians: false,
        ..GameOptions::new(2, 52, 26, 86941, 250, 0)
    });
    for unit in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(unit);
    }
    for tile in g.map.tiles.values_mut() {
        *tile = crate::world::Tile::new(tile.pos);
        tile.terrain = crate::name!("grassland");
    }
    g.players[0].civ = "Ottomans".into();
    g.players[1].civ = "Rome".into();
    let home = g.place_city(0, hex::offset_to_axial(10, 12), None);
    let other = g.place_city(1, hex::offset_to_axial(26, 12), None);
    g.players[0].met.insert(1);
    g.players[0].explored.insert(g.cities[&other].pos);
    g.players[0]
        .counters
        .insert("district_governor_titles".into(), 12);
    g.turn = 50;
    g.current = 0;
    (g, home, other)
}

fn promote(g: &mut Game, name: &str) {
    g.do_promote_governor(0, "ibrahim", name).unwrap();
}

#[cfg(any())]
fn pasha_and_the_per_citizen_branch_pay_only_after_establishment() {
    for rules in [BaseRuleset::Bbg, BaseRuleset::CplPractice] {
        let (mut g, home, _) = table(rules);
        g.cities.get_mut(&home).unwrap().pop = 5;
        let production =
            |game: &Game, unit| game.item_prod_mult(0, home, Some(&Item::Unit { unit }));
        let baseline = production(&g, crate::name!("warrior"));
        let civilian = production(&g, crate::name!("builder"));
        g.do_appoint_governor(0, "ibrahim", home).unwrap();
        g.turn += 2;
        assert_eq!(production(&g, crate::name!("warrior")), baseline);
        g.turn += 1;
        assert!((production(&g, crate::name!("warrior")) - baseline - 0.25).abs() < 1e-9);
        assert_eq!(production(&g, crate::name!("builder")), civilian);
        let before = g.city_yields(home);
        promote(&mut g, "head_falconer");
        let science = g.city_yields(home);
        assert!(science.science > before.science + 3.0);
        assert_eq!(science.culture, before.culture);
        promote(&mut g, "khass_oda_bashi");
        let culture = g.city_yields(home);
        assert!(culture.culture > science.culture + 3.0);
        assert_eq!(culture.science, science.science);
        let housing = g.city_housing(&g.cities[&home]);
        let amenities = g.city_local_amenities(&g.cities[&home]);
        promote(&mut g, "grand_vizier");
        assert_eq!(g.city_housing(&g.cities[&home]), housing + 5.0);
        assert_eq!(g.city_local_amenities(&g.cities[&home]), amenities + 5);
        assert_eq!(
            g.governor_effect(0, home, "host_loyalty_pressure_ignored"),
            0.0
        );
    }
}

#[cfg(any())]
fn capou_agha_and_serasker_share_a_radius_but_only_one_requires_attacking() {
    let (mut g, home, _) = table(BaseRuleset::CplPractice);
    g.do_appoint_governor(0, "ibrahim", home).unwrap();
    promote(&mut g, "serasker");
    g.turn += 3;
    let point = |x| hex::offset_to_axial(x, 12);
    let near = g.spawn_unit("swordsman", 0, point(20));
    let far = g.spawn_unit("catapult", 0, point(21));
    let their = g.spawn_unit("warrior", 1, point(14));
    let civilian = g.spawn_unit("builder", 0, point(10));
    assert_eq!(g.serasker_strength(&g.units[&near]), 10.0);
    assert_eq!(g.serasker_strength(&g.units[&far]), 0.0);
    assert_eq!(g.serasker_strength(&g.units[&their]), 0.0);
    let moves = |game: &Game| [near, far, their, civilian].map(|id| game.unit_max_moves(id));
    let [soldier, siege, enemy, builder] = moves(&g);
    promote(&mut g, "capou_agha");
    assert_eq!(moves(&g), [soldier + 1.0, siege, enemy, builder + 1.0]);
    assert_eq!(g.governor_unit_bonus(0, point(10)), 3.0);
    assert_eq!(g.governor_unit_bonus(0, point(20)), 0.0);
    g.players[0]
        .governor_roster
        .get_mut("ibrahim")
        .unwrap()
        .disabled_until = g.turn + 1;
    assert_eq!(moves(&g), [soldier, siege, enemy, builder]);
    assert_eq!(g.governor_unit_bonus(0, point(10)), 0.0);
}

#[cfg(any())]
fn the_alliance_bonus_moves_to_the_base_appointment() {
    let (mut g, _, foreign) = table(BaseRuleset::Bbg);
    let alliance = AllianceState {
        kind: "military".into(),
        points: 0.0,
        level: 1,
        ends: g.turn + 30,
    };
    g.players[0].alliances.insert(1, alliance.clone());
    g.players[1].alliances.insert(0, alliance);
    g.do_appoint_governor(0, "ibrahim", foreign).unwrap();
    let mut normal = g.clone();
    normal.players[0].governor_roster.clear();
    for game in [&mut normal, &mut g] {
        game.turn += 3;
        game.process_diplomacy(0);
    }
    assert_eq!(
        g.players[0].alliances[&1].points,
        normal.players[0].alliances[&1].points + 0.5
    );
    promote(&mut g, "serasker");
    promote(&mut g, "capou_agha");
    assert_eq!(g.governor_unit_bonus(0, g.cities[&foreign].pos), 3.0);
    assert_eq!(g.governor_unit_bonus(1, g.cities[&foreign].pos), 0.0);
    assert_eq!(
        g.vizier_effect_on(0, 1, crate::name!("host_grievance_fade")),
        0.0
    );
}
