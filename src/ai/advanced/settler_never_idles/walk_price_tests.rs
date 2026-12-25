use super::*;

#[cfg(any())]
fn an_older_exhausted_settler_prices_the_remaining_walk() {
    let mut g = Game::new_full(1, 30, 20, 91_350, 250, 0, false);
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| g.units[uid].kind == "settler")
        .unwrap();
    let home = g.units[&settler].pos;
    g.found_city_for(0, home, None);
    let explored: Vec<Pos> = g.map.tiles.keys().copied().collect();
    g.players[0].explored.extend(explored);
    g.turn = 60;
    let mut ai = AdvancedAi::new();
    ai.enable_engine_repairs();
    ai.enable_settler_never_idles();
    // `napoleon-camps-protect-each-other` adds +12 at distance 4–5 and -6 per
    // tile past 6 from `home`, which would pull even the unpriced fallback to
    // the nearer site; withhold it so this test isolates `settle_sooner`.
    ai.disable_napoleon_camps_protect_each_other();
    ai.settle_sooner = false;
    ai.settler_walk_started.insert(settler, 30);
    let unpriced = ai.settler_exhaustion_target(&g, 0, settler).unwrap();
    ai.settle_sooner = true;
    let priced = ai.settler_exhaustion_target(&g, 0, settler).unwrap();
    // Which two sites these are depends on the default genome, which every batch
    // publication changes: campus-adjacency-threshold-2 moved the near one
    // from four tiles to seven.
    let (far, near) = (g.wdist(home, unpriced), g.wdist(home, priced));
    assert!(far > 7, "fixture: the unpriced fallback walks {far} tiles");
    assert!(
        near < far,
        "the older settler should take the nearer legal site: {near} tiles against {far}"
    );
    assert!(ai.base.valid_settle_site(&g, 0, priced));
    assert!(g.route_step(settler, priced, 0).is_some());
    ai.settle_sooner = false;
    assert_eq!(ai.settler_exhaustion_target(&g, 0, settler), Some(unpriced));
}
