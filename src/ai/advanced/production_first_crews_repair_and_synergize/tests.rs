use super::*;

fn setup_crews_game() -> (Game, u32, u32, Pos) {
    let mut g = Game::new_full(2, 20, 14, 912_303, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.cities.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
        tile.hills = false;
        tile.owner_city = None;
        tile.district = None;
        tile.improvement = None;
        tile.pillaged = false;
        tile.wonder = None;
    }
    g.turn = 40;
    g.players[0].techs.insert(crate::name!("mining"));
    g.players[0].civics.insert(crate::name!("feudalism"));
    let cid = g.found_city_for(0, (5, 5), Some("Capital".into()));
    g.cities.get_mut(&cid).unwrap().pop = 5;

    // Place a pillaged Mine at (6, 5) and a Builder standing on it.
    let pillaged_pos = (6, 5);
    let tile = g.map.tiles.get_mut(&pillaged_pos).unwrap();
    tile.hills = true;
    tile.improvement = Some(crate::name!("mine"));
    tile.pillaged = true;

    let builder = g.spawn_unit("builder", 0, pillaged_pos);
    g.units.get_mut(&builder).unwrap().charges = 3;
    (g, cid, builder, pillaged_pos)
}

#[test]
fn off_by_default_and_frozen_parity() {
    super::super::test_support::opt_in_off_in_both_controllers(
        "production-first-crews-repair-and-synergize",
        |ai| ai.production_first_crews_repair_and_synergize,
    );
    let (mut g, _, builder, pillaged_pos) = setup_crews_game();
    let mut frozen = AdvancedAi::legacy();
    frozen.victory_planning = true;
    frozen.rival_rules_frozen = true;
    frozen.enable_production_first();
    frozen.enable_production_first_crews_repair_and_synergize();
    let _ = frozen.production_first_builder_step(&mut g, 0, builder);
    // Frozen mode must not invoke the new 0-charge repair path when charges remain unchanged
    // only under the opt-in rule; specifically `job.repair` is never emitted while frozen.
    assert!(
        g.map.tiles[&pillaged_pos].pillaged || g.units[&builder].charges < 3,
        "frozen controller must not use 0-charge repair path"
    );
}

#[test]
fn repairs_pillaged_mine_without_spending_builder_charge_and_prices_synergies() {
    let (mut g, cid, builder, pillaged_pos) = setup_crews_game();
    let mut ai = AdvancedAi::new();
    ai.victory_planning = true;
    ai.enable_production_first();
    ai.enable_production_first_crews_repair_and_synergize();

    let stepped = ai.production_first_builder_step(&mut g, 0, builder);
    assert_eq!(stepped, Some(true));
    assert!(
        !g.map.tiles[&pillaged_pos].pillaged,
        "expected pillaged mine to be repaired"
    );
    assert_eq!(
        g.units[&builder].charges, 3,
        "repair must cost zero Builder charges"
    );

    // Check Industrial Zone Mine adjacency and Feudalism Farm Triangle synergy.
    let iz_pos = (4, 5);
    g.cities
        .get_mut(&cid)
        .unwrap()
        .districts
        .insert(crate::name!("industrial_zone"), iz_pos);
    g.map.tiles.get_mut(&iz_pos).unwrap().district = Some(crate::name!("industrial_zone"));
    let mine_tile = (4, 6);
    g.map.tiles.get_mut(&mine_tile).unwrap().hills = true;
    let iz_bonus = crew_synergy_bonus(&g, 0, &g.cities[&cid], mine_tile, crate::name!("mine"));
    assert!(
        iz_bonus >= 1.0,
        "expected >= 1.0 IZ mine adjacency bonus, got {iz_bonus}"
    );

    // Place two adjacent Farms at (5, 6) and (6, 6) so adding a Farm at (5, 7)
    // completes a Feudalism Farm Triangle (or adjacent Farm pair).
    let f1 = (5, 6);
    let f2 = (6, 6);
    g.map.tiles.get_mut(&f1).unwrap().improvement = Some(crate::name!("farm"));
    g.map.tiles.get_mut(&f2).unwrap().improvement = Some(crate::name!("farm"));
    let f3 = g
        .wdisk(f1, 1)
        .into_iter()
        .find(|&p| p != f1 && p != f2 && p != (5, 5) && g.wdist(p, f2) == 1)
        .unwrap();
    let tri_bonus = crew_synergy_bonus(&g, 0, &g.cities[&cid], f3, crate::name!("farm"));
    assert!(
        tri_bonus >= 1.0,
        "expected >= 1.0 Feudalism Farm Triangle synergy (2 adjacent farms hitting even count), got {tri_bonus}"
    );
}
