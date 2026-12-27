use super::*;

fn envoy_board(seed: u64, cs_a: &str, cs_b: &str) -> (Game, usize, usize, u32) {
    let mut g = Game::new_full(2, 24, 16, seed, 200, 2, false);
    for id in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(id);
    }
    let home = g.found_city_for(0, crate::hex::offset_to_axial(5, 8), None);
    let _c2 = g.found_city_for(0, crate::hex::offset_to_axial(10, 8), None);
    let _c3 = g.found_city_for(0, crate::hex::offset_to_axial(15, 8), None);

    let minors: Vec<usize> = g
        .players
        .iter()
        .filter(|p| p.alive && p.is_city_state())
        .map(|p| p.id)
        .collect();
    assert_eq!(minors.len(), 2);
    let a = minors[0];
    let b = minors[1];
    g.players[a].civ = cs_a.to_string();
    g.players[b].civ = cs_b.to_string();
    for &m in &minors {
        g.record_contact(0, m);
    }
    g.players[0].envoys.clear();
    g.board_written();
    (g, a, b, home)
}

#[test]
fn envoys_price_suzerain_and_industrial_payoffs_is_reversible_and_off_by_default() {
    let mut ai = AdvancedAi::new();
    assert!(!ai.envoys_price_suzerain_and_industrial_payoffs);
    ai.enable_envoys_price_suzerain_and_industrial_payoffs();
    assert!(ai.envoys_price_suzerain_and_industrial_payoffs);
    ai.disable_envoys_price_suzerain_and_industrial_payoffs();
    assert!(!ai.envoys_price_suzerain_and_industrial_payoffs);
}

#[test]
fn industrial_alignment_and_johannesburg_outscore_generic_city_state() {
    let (mut g, jhb, generic, home) = envoy_board(87_001, "Johannesburg", "Preslav");
    // Improve four distinct resources inside our capital so Johannesburg pays huge Production.
    let resources = ["wheat", "iron", "wine", "stone"];
    let nbrs: Vec<Pos> = g.nbrs(g.cities[&home].pos).into_iter().take(4).collect();
    for (pos, res) in nbrs.into_iter().zip(resources) {
        if !g.cities[&home].owned_tiles.contains(&pos) {
            g.cities.get_mut(&home).unwrap().owned_tiles.push(pos);
        }
        if let Some(tile) = g.map.tiles.get_mut(&pos) {
            tile.owner_city = Some(home);
            tile.resource = Some(crate::name::Name::new(res));
            tile.improvement = Some(crate::name!("farm"));
        }
    }
    g.board_written();

    let off = AdvancedAi::new();
    assert_eq!(
        off.envoy_board_suzerain_payoff_bonus(&g, 0, jhb, GrandStrategy::Science),
        0.0
    );
    assert_eq!(
        off.envoy_industrial_and_league_alignment_bonus(
            &g,
            0,
            "industrial",
            GrandStrategy::Science,
            0
        ),
        0
    );

    let mut on = AdvancedAi::new();
    on.enable_envoys_price_suzerain_and_industrial_payoffs();
    let jhb_bonus = on.envoy_board_suzerain_payoff_bonus(&g, 0, jhb, GrandStrategy::Science);
    let gen_bonus = on.envoy_board_suzerain_payoff_bonus(&g, 0, generic, GrandStrategy::Science);
    assert!(
        jhb_bonus > gen_bonus + 100.0,
        "Johannesburg should strongly outscore generic Preslav ({jhb_bonus} vs {gen_bonus})"
    );
    assert!(
        on.envoy_industrial_and_league_alignment_bonus(
            &g,
            0,
            "industrial",
            GrandStrategy::Science,
            0
        ) > 0
    );
}

#[test]
fn advanced_envoys_sends_envoys_to_johannesburg_over_preslav_when_gene_on() {
    let (mut g, jhb, preslav, home) = envoy_board(87_002, "Johannesburg", "Preslav");
    let resources = ["wheat", "iron", "wine", "stone"];
    let nbrs: Vec<Pos> = g.nbrs(g.cities[&home].pos).into_iter().take(4).collect();
    for (pos, res) in nbrs.into_iter().zip(resources) {
        if !g.cities[&home].owned_tiles.contains(&pos) {
            g.cities.get_mut(&home).unwrap().owned_tiles.push(pos);
        }
        if let Some(tile) = g.map.tiles.get_mut(&pos) {
            tile.owner_city = Some(home);
            tile.resource = Some(crate::name::Name::new(res));
            tile.improvement = Some(crate::name!("farm"));
        }
    }
    g.players[0].envoys_free = 3;
    g.board_written();

    let mut on = AdvancedAi::new();
    on.enable_envoys_price_suzerain_and_industrial_payoffs();
    on.advanced_envoys(&mut g, 0, GrandStrategy::Science, None);

    assert_eq!(
        g.suzerain_of(jhb),
        Some(0),
        "With 3 free envoys, Science seat should take Johannesburg suzerainty over Preslav (jhb={}, preslav={})",
        g.envoys_at(0, jhb),
        g.envoys_at(0, preslav),
    );
}

#[test]
fn diplomatic_league_adds_zero_envoy_bonus_only_when_slotted() {
    let (mut g, _a, _b, _home) = envoy_board(87_003, "Bologna", "Preslav");
    let mut on = AdvancedAi::new();
    on.enable_envoys_price_suzerain_and_industrial_payoffs();

    let without_card = on.envoy_industrial_and_league_alignment_bonus(
        &g,
        0,
        "scientific",
        GrandStrategy::Science,
        0,
    );
    g.players[0]
        .policies
        .insert(crate::name!("diplomatic_league"));
    let with_card_zero = on.envoy_industrial_and_league_alignment_bonus(
        &g,
        0,
        "scientific",
        GrandStrategy::Science,
        0,
    );
    let with_card_one = on.envoy_industrial_and_league_alignment_bonus(
        &g,
        0,
        "scientific",
        GrandStrategy::Science,
        1,
    );
    assert!(with_card_zero > without_card);
    assert_eq!(with_card_one, without_card);
}
