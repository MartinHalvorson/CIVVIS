use super::*;

fn board() -> (Game, AdvancedAi, u32, Pos, Pos) {
    let mut g = Game::new_full(1, 24, 16, 91_989, 250, 0, false);
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|id| g.units[id].kind == "settler")
        .unwrap();
    let city = g.found_city_for(0, g.units[&settler].pos, None);
    g.remove_unit(settler);
    g.cities.get_mut(&city).unwrap().pop = 9;
    g.players[0].techs = g.rules.techs.keys().copied().collect();
    // Neither a deposit nor a fissure takes a site away.
    for pos in g.cities[&city].owned_tiles.clone() {
        let tile = g.map.tiles.get_mut(&pos).unwrap();
        (tile.feature, tile.resource) = (None, None);
    }
    let sites: Vec<_> = g
        .producible_items(0, city)
        .into_iter()
        .filter_map(|item| match item {
            Item::District { district, pos } if district == "spaceport" => Some(pos),
            _ => None,
        })
        .collect();
    assert!(sites.len() >= 2, "fixture needs two legal Spaceport sites");
    for pos in &sites {
        g.map.tiles.get_mut(pos).unwrap().coastal_lowland = 1;
    }
    let (low, safe) = (sites[0], sites[1]);
    g.map.tiles.get_mut(&safe).unwrap().coastal_lowland = 0;
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_spaceport_above_the_sea();
    (g, ai, city, low, safe)
}

#[cfg(any())]
fn spaceport_above_sea_is_opt_in_off_in_both_controllers() {
    super::super::test_support::opt_in_off_in_both_controllers("spaceport-above-the-sea", |ai| {
        ai.spaceport_above_the_sea
    });
}

#[cfg(any())]
fn a_new_lowland_pad_uses_another_legal_site_in_the_same_city() {
    let (g, ai, cid, low, safe) = board();
    assert_eq!(
        ai.native_spaceport_above_sea_position(&g, 0, cid, low),
        Some(safe)
    );
    assert!(g.can_produce(
        0,
        cid,
        &Item::District {
            district: crate::name!("spaceport"),
            pos: safe,
        }
    ));
}

#[cfg(any())]
fn off_or_an_already_safe_proposal_stays_unchanged() {
    let (g, mut ai, cid, low, safe) = board();
    assert_eq!(
        ai.native_spaceport_above_sea_position(&g, 0, cid, safe),
        None
    );
    ai.disable_spaceport_above_the_sea();
    assert_eq!(
        ai.native_spaceport_above_sea_position(&g, 0, cid, low),
        None
    );
}

#[cfg(any())]
fn no_safe_legal_site_releases_the_override() {
    let (mut g, ai, cid, low, safe) = board();
    g.map.tiles.get_mut(&safe).unwrap().coastal_lowland = 3;
    assert_eq!(
        ai.native_spaceport_above_sea_position(&g, 0, cid, low),
        None
    );
}

#[cfg(any())]
fn a_completed_active_flood_barrier_preserves_the_original_site() {
    let (mut g, ai, cid, low, safe) = board();
    g.cities
        .get_mut(&cid)
        .unwrap()
        .buildings
        .push(crate::name!("flood_barrier"));
    assert_eq!(
        ai.native_spaceport_above_sea_position(&g, 0, cid, low),
        None
    );
    g.cities
        .get_mut(&cid)
        .unwrap()
        .pillaged_buildings
        .insert(crate::name!("flood_barrier"));
    assert_eq!(
        ai.native_spaceport_above_sea_position(&g, 0, cid, low),
        Some(safe)
    );
}

#[cfg(any())]
fn existing_and_queued_pads_are_never_relocated() {
    let (mut g, ai, cid, low, _) = board();
    g.cities.get_mut(&cid).unwrap().queue.push(Item::District {
        district: crate::name!("spaceport"),
        pos: low,
    });
    assert_eq!(
        ai.native_spaceport_above_sea_position(&g, 0, cid, low),
        None
    );
    g.cities.get_mut(&cid).unwrap().queue.clear();
    g.cities
        .get_mut(&cid)
        .unwrap()
        .districts
        .insert(crate::name!("spaceport"), low);
    assert_eq!(
        ai.native_spaceport_above_sea_position(&g, 0, cid, low),
        None
    );
}

#[cfg(any())]
fn a_foreign_city_or_illegal_original_is_not_rewritten() {
    let (mut g, ai, cid, low, _) = board();
    assert_eq!(
        ai.native_spaceport_above_sea_position(&g, 1, cid, low),
        None
    );
    let center = g.cities[&cid].pos;
    g.map.tiles.get_mut(&center).unwrap().coastal_lowland = 1;
    assert_eq!(
        ai.native_spaceport_above_sea_position(&g, 0, cid, center),
        None
    );
}

#[cfg(any())]
fn a_placed_foundation_remains_committed_with_another_item_in_the_queue() {
    let (mut g, ai, cid, low, _) = board();
    g.map.tiles.get_mut(&low).unwrap().district_foundation =
        Some(crate::world::DistrictFoundation {
            district: crate::name!("spaceport"),
            cost: 900.0,
        });
    g.cities.get_mut(&cid).unwrap().queue.push(Item::Building {
        building: crate::name!("research_lab"),
    });
    assert_eq!(
        ai.native_spaceport_above_sea_position(&g, 0, cid, low),
        None
    );
}

#[cfg(any())]
fn modeled_planner_keeps_a_legal_dry_choice_even_outside_the_two_default_sites() {
    let (mut g, _, cid, low, _) = board();
    let pad = crate::name!("spaceport");
    let sites = g.district_sites(cid, pad);
    assert!(sites.len() > 2);
    let old_menu = g.producible_items(0, cid);
    let safe = sites
        .iter()
        .copied()
        .find(|&pos| !old_menu.contains(&Item::District { district: pad, pos }))
        .expect("fixture needs a dry site outside the two normal menu slots");
    for &pos in &sites {
        g.map.tiles.get_mut(&pos).unwrap().coastal_lowland = if pos == safe { 0 } else { 1 };
    }
    g.replace_host_menus(Default::default(), Default::default(), Default::default());
    assert!(AdvancedAi::modeled_spaceport_avoids_lowland(
        &g, 0, cid, low
    ));
    let dry = Item::District {
        district: pad,
        pos: safe,
    };
    assert!(g.can_produce(0, cid, &dry));
    assert!(g.producible_items(0, cid).contains(&dry));
    assert!(!AdvancedAi::modeled_spaceport_avoids_lowland(
        &g, 0, cid, safe
    ));
}

#[cfg(any())]
fn modeled_preference_leaves_native_paid_and_lowland_only_queues_alone() {
    let (g, _, cid, low, safe) = board();
    let mut only_lowland = g.clone();
    for pos in only_lowland.district_sites(cid, crate::name!("spaceport")) {
        only_lowland
            .map
            .tiles
            .get_mut(&pos)
            .unwrap()
            .coastal_lowland = 1;
    }
    assert!(!AdvancedAi::modeled_spaceport_avoids_lowland(
        &only_lowland,
        0,
        cid,
        low
    ));
    let mut paid = g.clone();
    paid.cities
        .get_mut(&cid)
        .unwrap()
        .queue
        .push(Item::District {
            district: crate::name!("spaceport"),
            pos: low,
        });
    assert!(!AdvancedAi::modeled_spaceport_avoids_lowland(
        &paid, 0, cid, low
    ));
    let mut native = g;
    std::sync::Arc::make_mut(&mut native.host_observed).insert(safe);
    assert!(!AdvancedAi::modeled_spaceport_avoids_lowland(
        &native, 0, cid, low
    ));
}
