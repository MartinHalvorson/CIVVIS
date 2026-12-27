use super::*;

fn fixture(target: VictoryTarget) -> (Game, AdvancedAi, u32, Pos, Pos) {
    let mut g = Game::new_full(2, 24, 16, 91_515, 150, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    g.barb_naval_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
        tile.hills = false;
        tile.river_edges = [false; 6];
    }
    let city = g.found_city_for(0, (5, 5), None);
    let wood = (6, 5);
    let start = (5, 6);
    assert!(g.cities[&city].owned_tiles.contains(&wood));
    assert!(g.cities[&city].owned_tiles.contains(&start));
    g.map.tiles.get_mut(&wood).unwrap().feature = Some(crate::name!("forest"));
    g.map.tiles.get_mut(&start).unwrap().hills = true;
    g.players[0].techs.insert(crate::name!("mining"));
    let c = g.cities.get_mut(&city).unwrap();
    c.pop = 2;
    c.production = 0.0;
    c.queue = vec![Item::Unit {
        unit: crate::name!("settler"),
    }];
    let builder = g.spawn_test_unit("builder", 0, start);
    let ai = AdvancedAi::targeting(target);
    (g, ai, builder, start, wood)
}

#[cfg(any())]
fn the_mask_restores_existing_exclusions_after_a_builders_last_charge() {
    let (mut g, mut ai, builder, start, _) = fixture(VictoryTarget::Culture);
    g.units.get_mut(&builder).unwrap().charges = 1;
    Arc::make_mut(&mut g.blocked_improvements)
        .entry((4, 5))
        .or_default()
        .insert(crate::name!("farm"));
    let original = Arc::clone(&g.blocked_improvements);
    ai.set_refused_builder_operations(BTreeMap::from([(
        builder,
        BTreeMap::from([(None, BTreeSet::from([crate::name!("chop_woods")]))]),
    )]));
    assert!(ai.advanced_builder_step(&mut g, 0, builder, GrandStrategy::Expansion));
    assert_eq!(g.map.tiles[&start].improvement.as_deref(), Some("mine"));
    assert!(!g.units.contains_key(&builder));
    assert_eq!(g.blocked_improvements, original);
}

#[cfg(any())]
fn a_refused_repair_sends_this_builder_to_other_work_without_freezing() {
    let (mut g, mut ai, builder, start, other_tile) = fixture(VictoryTarget::Domination);
    {
        let tile = g.map.tiles.get_mut(&start).unwrap();
        tile.hills = false;
        tile.improvement = Some(crate::name!("farm"));
        tile.pillaged = true;
    }
    {
        let tile = g.map.tiles.get_mut(&other_tile).unwrap();
        tile.feature = None;
        tile.hills = true;
    }
    let mut control = g.clone();
    assert!(ai
        .clone()
        .advanced_builder_step(&mut control, 0, builder, GrandStrategy::Expansion));
    assert!(
        !control.map.tiles[&start].pillaged,
        "unblocked Builder repairs the pillaged Farm under it"
    );
    assert_eq!(control.units[&builder].pos, start);

    let original = Arc::clone(&g.blocked_improvements);
    ai.set_refused_builder_operations(BTreeMap::from([(
        builder,
        BTreeMap::from([(Some(start), BTreeSet::from([Name::new("repair")]))]),
    )]));
    assert!(ai.advanced_builder_step(&mut g, 0, builder, GrandStrategy::Expansion));
    assert!(
        g.map.tiles[&start].pillaged,
        "refused repair is skipped before planning spends the Builder's turn"
    );
    assert_ne!(
        g.units[&builder].pos, start,
        "the Builder moves off the refused plot for other work instead of freezing"
    );
    assert_eq!(g.blocked_improvements, original);

    let other_builder = g.spawn_test_unit("builder", 0, start);
    assert!(ai.advanced_builder_step(&mut g, 0, other_builder, GrandStrategy::Expansion));
    assert!(
        !g.map.tiles[&start].pillaged,
        "another Builder can still repair the plot"
    );
}
