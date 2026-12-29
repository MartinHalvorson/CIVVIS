//! The Cardinal's titles in both league stacks, compared with stock effects.
use super::*;

fn post(rules: BaseRuleset) -> (Game, u32) {
    let mut g = Game::new_with(GameOptions {
        base_ruleset: rules,
        barbarians: false,
        ..GameOptions::new(2, 40, 24, 91782, 200, 0)
    });
    g.players[0].civ = "Rome".into();
    let id = found_capital(&mut g, 0);
    g.players[0]
        .counters
        .insert("district_governor_titles".into(), 10);
    g.turn = 20;
    g.do_appoint_governor(0, "moksha", id).unwrap();
    g.turn += 3;
    assert!(!g.governor_established(0, "moksha"));
    g.turn += 1;
    assert_eq!(g.governor_established(0, "moksha"), rules.uses_bbg());
    g.turn += 1;
    (g, id)
}

fn promote(g: &mut Game, title: &str) {
    g.do_promote_governor(0, "moksha", title).unwrap();
}

#[cfg(any())]
fn connoisseur_guards_against_pressure_and_divine_architect_discounts_the_district() {
    for rules in [
        BaseRuleset::Civ6,
        BaseRuleset::Bbg,
        BaseRuleset::CplPractice,
    ] {
        let (mut g, id) = post(rules);
        assert_eq!(
            g.governor_effect(0, id, "culture_pct"),
            if rules.uses_bbg() { 15.0 } else { 0.0 }
        );
        assert!(g
            .do_promote_governor(0, "moksha", "divine_architect")
            .is_err());
        if !rules.uses_bbg() {
            assert!(g.do_promote_governor(0, "moksha", "connoisseur").is_err());
            continue;
        }
        let before = g.city_yields(id);
        promote(&mut g, "connoisseur");
        assert!(g.citadel_of_god(&g.cities[&id]));
        assert!(g.city_yields(id).culture > before.culture);
        assert!(g.do_promote_governor(0, "moksha", "patron_saint").is_err());
        let domestic = g.route_yields(id, true);
        let foreign = g.route_yields(id, false);
        promote(&mut g, "divine_architect");
        let incoming = g.route_yields(id, true);
        assert_eq!(incoming.culture - domestic.culture, 2.0);
        assert_eq!(incoming.food - domestic.food, 1.0);
        assert_eq!(g.route_yields(id, false), foreign);
        promote(&mut g, "curator");
        g.players[0].techs = g.rules.techs.keys().copied().collect();
        g.players[0].civics = g.rules.civics.keys().copied().collect();
        g.players[0].faith = 5000.0;
        g.cities.get_mut(&id).unwrap().pop = 4;
        let district = crate::name!("industrial_zone");
        let pos = g.district_sites(id, district)[0];
        let cost = g.item_cost_for_city(0, id, &Item::District { district, pos }) * 2.0;
        let discounted = Game::round_purchase_cost(cost * 0.9);
        assert!(discounted < Game::round_purchase_cost(cost));
        g.do_buy_district(0, id, "industrial_zone", pos, "faith")
            .unwrap();
        assert_eq!(g.players[0].faith, 5000.0 - discounted);
    }
}

#[cfg(any())]
fn the_citadel_pays_prophet_points_here_and_faith_through_six_tiles() {
    let (mut game, _) = post(BaseRuleset::Bbg);
    game.cities.clear();
    for tile in game.map.tiles.values_mut() {
        *tile = crate::world::Tile::new(tile.pos);
        tile.terrain = crate::name!("grassland");
    }
    let mut place = |owner, col, row| game.place_city(owner, hex::offset_to_axial(col, row), None);
    let id = place(0, 10, 10);
    let near = place(0, 16, 10);
    let far = place(0, 3, 10);
    let rival = place(1, 10, 15);
    appoint_established(&mut game, 0, "moksha", id, &[]);
    let prophets = |g: &Game| {
        g.great_person_points_per_turn(0)
            .get("prophet")
            .copied()
            .unwrap_or_default()
    };
    let mut promoted = game.clone();
    promote(&mut promoted, "citadel_of_god");
    assert_eq!(prophets(&promoted), prophets(&game));
    for cid in [id, near, far, rival] {
        assert_eq!(promoted.city_yields(cid).faith, game.city_yields(cid).faith);
        let pos = game.nbrs(game.cities[&cid].pos)[0];
        for g in [&mut game, &mut promoted] {
            set_district(g, cid, pos, "holy_site");
        }
    }
    assert!(!promoted.citadel_of_god(&promoted.cities[&id]));
    assert_eq!(prophets(&promoted) - prophets(&game), 2.0);
    for cid in [id, near, far, rival] {
        let delta = promoted.city_yields(cid).faith - game.city_yields(cid).faith;
        let rate = promoted.amenity_yield_mult(&promoted.cities[&cid]);
        let expected = if cid == id || cid == near {
            2.0 * rate
        } else {
            0.0
        };
        assert!(
            (delta - expected).abs() < 1e-8,
            "{cid} {delta} != {expected}"
        );
    }
}

#[cfg(any())]
fn patron_saint_reads_finished_faith_and_opens_curator() {
    let (mut g, id) = post(BaseRuleset::CplPractice);
    install_test_district(&mut g, id, "holy_site");
    promote(&mut g, "citadel_of_god");
    let before = g.city_yields(id);
    assert!(before.faith > 0.0);
    promote(&mut g, "patron_saint");
    let after = g.city_yields(id);
    let share = 0.2 * before.faith;
    let rate = g.amenity_yield_mult(&g.cities[&id]);
    assert_eq!(before.faith, after.faith);
    assert!((after.science - before.science - share * rate).abs() < 1e-8);
    assert!((after.culture - before.culture - share * (rate + 0.15)).abs() < 1e-8);
    assert_eq!(g.governor_effect(0, id, "apostle_extra_promotion"), 0.0);
    g.players[0].counters.insert("great_work:writing".into(), 1);
    let tourism = g.tourism_per_turn(0);
    promote(&mut g, "curator");
    assert!(g.tourism_per_turn(0) > tourism);
}
