use super::*;

fn fixture() -> (Game, u32, Pos, Pos) {
    let mut game = Game::new_full(1, 24, 16, 4797, 250, 0, false);
    for uid in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(uid);
    }
    let city = game.found_city_for(0, (6, 8), None);
    let site = (7, 8);
    let other = (6, 9);
    for pos in [site, other] {
        let tile = game.map.tiles.get_mut(&pos).unwrap();
        tile.terrain = crate::name!("grassland");
        tile.feature = Some(crate::name!("forest"));
        tile.resource = Some(crate::name!("deer"));
        tile.owner_city = Some(city);
        tile.district = None;
        tile.district_foundation = None;
        tile.wonder = None;
        tile.improvement = None;
    }
    game.players[0]
        .techs
        .extend(game.rules.techs.keys().copied());
    let builder = game.spawn_unit("builder", 0, site);
    game.units.get_mut(&builder).unwrap().moves_left = 2.0;
    (game, builder, site, other)
}

#[cfg(any())]
fn refused_harvest_cannot_spend_the_builders_turn_in_speculation() {
    let (mut game, builder, site, other) = fixture();
    assert!(game
        .builder_operations(0, site)
        .iter()
        .any(|op| op == "harvest_resource"));
    std::sync::Arc::make_mut(&mut game.blocked_improvements)
        .entry(site)
        .or_default()
        .insert(crate::name!("harvest_resource"));
    let before = (
        game.units[&builder].charges,
        game.units[&builder].moves_left,
        game.log.len(),
    );
    assert!(!game
        .builder_operations(0, site)
        .iter()
        .any(|op| op == "harvest_resource"));
    assert!(game
        .builder_operations(0, site)
        .iter()
        .any(|op| op == "chop_woods"));
    assert!(game
        .builder_operations(0, other)
        .iter()
        .any(|op| op == "harvest_resource"));
    assert!(game
        .apply(
            0,
            &Action::Improve {
                unit: builder,
                improvement: crate::name!("harvest_resource")
            }
        )
        .is_err());
    assert_eq!(
        (
            game.units[&builder].charges,
            game.units[&builder].moves_left,
            game.log.len()
        ),
        before
    );
    assert_eq!(game.map.tiles[&site].resource.as_deref(), Some("deer"));
    assert!(game
        .valid_improvements(0, site)
        .contains(&crate::name!("camp")));
}

#[cfg(any())]
fn refused_repair_blocks_only_the_refused_plot() {
    let (mut game, builder, site, other) = fixture();
    for pos in [site, other] {
        let tile = game.map.tiles.get_mut(&pos).unwrap();
        tile.feature = None;
        tile.resource = None;
        tile.improvement = Some(crate::name!("farm"));
        tile.pillaged = true;
    }
    assert_eq!(game.repairable_improvement_owner(site), Some(0));
    assert_eq!(game.repairable_improvement_owner(other), Some(0));

    std::sync::Arc::make_mut(&mut game.blocked_improvements)
        .entry(site)
        .or_default()
        .insert(Name::new("repair"));
    let before = (game.units[&builder].moves_left, game.log.len());

    assert_eq!(game.repairable_improvement_owner(site), None);
    assert_eq!(game.repairable_improvement_owner(other), Some(0));
    assert!(game
        .apply(0, &Action::RepairImprovement { unit: builder })
        .is_err());
    assert_eq!((game.units[&builder].moves_left, game.log.len()), before);
    assert!(game.map.tiles[&site].pillaged);
}

#[cfg(any())]
fn site_refusals_cover_clearing_and_releasing_them_restores_it() {
    let (mut game, builder, site, _) = fixture();
    std::sync::Arc::make_mut(&mut game.blocked_improvement_sites).insert(site);
    assert!(game.builder_operations(0, site).is_empty());
    game.blocked_improvement_sites = Default::default();
    assert!(game
        .builder_operations(0, site)
        .iter()
        .any(|op| op == "harvest_resource"));
    game.apply(
        0,
        &Action::Improve {
            unit: builder,
            improvement: crate::name!("harvest_resource"),
        },
    )
    .unwrap();
    assert!(game.map.tiles[&site].resource.is_none());
}

/// The host refuses both clearings under an improvement: 75 of 75 accepted
/// REMOVE_FEATURE orders in the 2026-11-09 Deity census stood on unimproved
/// ground, and 55 of 64 refusals on a Lumber Mill, Plantation, Camp, Mine,
/// Quarry or Farm.
#[cfg(any())]
fn an_improved_tile_offers_no_clearing_and_no_harvest() {
    let (mut game, builder, site, _) = fixture();
    let open = game.builder_operations(0, site);
    assert!(open.iter().any(|op| op == "chop_woods"));
    assert!(open.iter().any(|op| op == "harvest_resource"));

    game.map.tiles.get_mut(&site).unwrap().improvement = Some(crate::name!("camp"));
    let improved = game.builder_operations(0, site);
    assert!(!improved.iter().any(|op| op == "chop_woods"));
    assert!(!improved.iter().any(|op| op == "harvest_resource"));
    assert!(game
        .do_improve(0, builder, "chop_woods")
        .unwrap_err()
        .contains("cannot perform"));
    assert_eq!(
        game.map.tiles[&site].feature,
        Some(crate::name!("forest")),
        "the refused clearing leaves the Forest standing"
    );
    assert!(game.do_improve(0, builder, "harvest_resource").is_err());
    assert_eq!(game.map.tiles[&site].resource, Some(crate::name!("deer")));
}

#[cfg(any())]
fn a_builder_cannot_build_over_another_improvement() {
    let (mut game, _, site, _) = fixture();
    assert!(
        game.valid_improvements(0, site)
            .contains(&crate::name!("camp")),
        "fixture"
    );
    game.map.tiles.get_mut(&site).unwrap().improvement = Some(crate::name!("lumber_mill"));
    assert!(game.valid_improvements(0, site).is_empty());
}

#[cfg(any())]
fn only_a_strategic_connection_replaces_an_improvement() {
    let (mut game, _, site, _) = fixture();
    let tile = game.map.tiles.get_mut(&site).unwrap();
    tile.feature = None;
    tile.resource = Some(crate::name!("iron"));
    tile.improvement = Some(crate::name!("farm"));
    assert_eq!(
        game.valid_improvements(0, site),
        vec![crate::name!("mine")],
        "the agent removes the Farm and then builds the Mine"
    );

    game.map.tiles.get_mut(&site).unwrap().resource = Some(crate::name!("wheat"));
    assert!(
        game.valid_improvements(0, site).is_empty(),
        "a bonus resource is not worth the swap the host refuses"
    );
}

/// Measured on the host: a clearing pays its shipped base, times the game
/// speed, times `1 + 9 × the share of the farther advanced tree done`, rounded
/// down. The world era is not part of it.
#[cfg(any())]
fn a_clearing_pays_by_progress_and_game_speed_not_by_world_era() {
    let (mut game, _, site, _) = fixture();
    game.map.tiles.get_mut(&site).unwrap().resource = None;
    let forest = |game: &Game| -> f64 {
        game.builder_operation_payout(0, site, "chop_woods")
            .into_iter()
            .map(|(_, amount)| amount)
            .sum()
    };
    let speed = game.game_speed.scale(1.0);
    let all = game.rules.techs.len() as f64;

    game.players[0].techs.clear();
    game.players[0].civics.clear();
    assert_eq!(forest(&game), (20.0 * speed).floor(), "nothing learned");

    let learned: Vec<_> = game.rules.techs.keys().copied().take(7).collect();
    game.players[0].techs.extend(learned);
    assert_eq!(
        forest(&game),
        (20.0 * (speed * (1.0 + 9.0 * 7.0 / all))).floor(),
        "seven of them learned"
    );

    let before = forest(&game);
    game.world_era += 3;
    assert_eq!(forest(&game), before, "a later world era changes nothing");

    let civics: Vec<_> = game.rules.civics.keys().copied().collect();
    let techs: Vec<_> = game.rules.techs.keys().copied().collect();
    game.players[0].civics.extend(civics);
    game.players[0].techs.extend(techs);
    assert_eq!(forest(&game), (200.0 * speed).floor(), "everything learned");
}

/// Measured on the host: a Forest cleared into a Settler under Colonization
/// paid 27 to 30 Production where the plain rule gives 19 to 20, and exactly
/// the plain rule with no card. Food carries no such bonus.
#[cfg(any())]
fn a_clearing_is_paid_at_the_queue_items_production_bonus() {
    let (mut game, _, site, _) = fixture();
    game.map.tiles.get_mut(&site).unwrap().resource = None;
    let city = game.map.tiles[&site].owner_city.unwrap();
    let settler = Item::Unit {
        unit: crate::name!("settler"),
    };
    game.cities.get_mut(&city).unwrap().queue = vec![settler.clone()];
    let production = |game: &Game, operation: &str| -> f64 {
        game.builder_operation_payout(0, site, operation)
            .into_iter()
            .filter(|(yield_type, _)| yield_type == "production")
            .map(|(_, amount)| amount)
            .sum()
    };
    let base = game.builder_harvest_base(0, 20.0);

    game.players[0].policies.remove(&Name::new("colonization"));
    let plain = game.item_prod_mult(0, city, Some(&settler));
    assert_eq!(production(&game, "chop_woods"), (base * plain).floor());

    game.players[0].policies.insert(Name::new("colonization"));
    let carded = game.item_prod_mult(0, city, Some(&settler));
    assert!(
        (carded - plain - 0.5).abs() < 1e-9,
        "Colonization is +50% toward Settlers"
    );
    assert_eq!(production(&game, "chop_woods"), (base * carded).floor());
    assert!(production(&game, "chop_woods") > (base * plain).floor());

    // The same card does nothing for a Monument in the queue.
    let monument = Item::Building {
        building: crate::name!("monument"),
    };
    let other = game.item_prod_mult(0, city, Some(&monument));
    game.cities.get_mut(&city).unwrap().queue = vec![monument];
    assert_eq!(production(&game, "chop_woods"), (base * other).floor());

    // Food is never multiplied: a Marsh pays its plain 20, scaled.
    game.cities.get_mut(&city).unwrap().queue = vec![settler];
    game.map.tiles.get_mut(&site).unwrap().feature = Some(crate::name!("marsh"));
    let food: f64 = game
        .builder_operation_payout(0, site, "clear_marsh")
        .into_iter()
        .map(|(_, amount)| amount)
        .sum();
    assert_eq!(food, base);
}

/// A clearing grows with the farther advanced of the two trees, by whole percents.
#[cfg(any())]
fn a_clearing_is_paid_by_the_farther_tree() {
    let (mut game, ..) = fixture();
    let techs: Vec<Name> = game.rules.techs.keys().copied().collect();
    let civics: Vec<Name> = game.rules.civics.keys().copied().collect();
    for (speed, known, wanted) in [
        (GameSpeed::Online, (4, 3), 14.0),
        (GameSpeed::Online, (5, 4), 15.0),
        (GameSpeed::Online, (8, 6), 19.0),
        (GameSpeed::Standard, (20, 30), 108.0),
        (GameSpeed::Standard, (30, 0), 88.0),
    ] {
        game.game_speed = speed;
        game.players[0].techs = techs[..known.0].iter().copied().collect();
        game.players[0].civics = civics[..known.1].iter().copied().collect();
        game.board_written();
        let paid = game.builder_harvest_base(0, 20.0);
        assert_eq!(paid, wanted, "{speed:?} {known:?}");
    }
}

/// "No yield from removing second-growth", and the tile remembers for good.
/// The hover of a Builder's button says what the job does to the tile and what
/// it pays at once. Doing the job does just that.
#[cfg(any())]
fn a_builders_job_does_what_its_button_says() {
    for job in ["chop_woods", "harvest_resource", "camp"] {
        let (mut game, builder, site, _) = fixture();
        let job = crate::name::Name::new(job);
        let city = game.map.tiles[&site].owner_city.unwrap();
        let banked = |game: &Game| (game.cities[&city].production, game.players[0].gold);
        let (said, once) = game.builder_job_change(0, site, job);
        let (before, bank) = (game.modeled_tile_yields(site), banked(&game));
        game.do_improve(0, builder, &job).expect("it is on offer");
        let mut change = game.modeled_tile_yields(site);
        change.add_scaled(before, -1.0);
        assert_eq!(change, said, "{job}");
        assert_eq!(once.is_empty(), job == "camp", "{job}");
        for (kind, amount) in once {
            let after = banked(&game);
            match kind.as_str() {
                "production" => assert_eq!(after.0 - bank.0, amount, "{job}"),
                "gold" => assert_eq!(after.1 - bank.1, amount, "{job}"),
                _ => {}
            }
        }
    }
}

#[cfg(any())]
fn planted_woods_pay_nothing_when_they_are_cleared() {
    let (mut game, builder, site, _) = fixture();
    game.map.tiles.get_mut(&site).unwrap().resource = None;
    let civics: Vec<Name> = game.rules.civics.keys().copied().collect();
    game.players[0].civics.extend(civics);
    assert!(!game.map.tiles[&site].second_growth);
    assert!(!game
        .builder_operation_payout(0, site, "chop_woods")
        .is_empty());
    let old = game.clone().tile_appeal(site);
    let work = |game: &mut Game, operation: &str| {
        let unit = game.units.get_mut(&builder).unwrap();
        (unit.moves_left, unit.charges) = (2.0, 3);
        game.do_builder_operation(0, builder, operation).unwrap();
    };
    work(&mut game, "chop_woods");
    assert_eq!(game.clone().tile_appeal(site), old - 1);
    work(&mut game, "plant_woods");
    let tile = game.map.tiles[&site];
    assert_eq!(tile.feature, Some(crate::name!("forest")));
    assert!(tile.second_growth);
    assert_eq!(game.clone().tile_appeal(site), old - 1);
    assert_eq!(
        game.builder_operation_payout(0, site, "chop_woods"),
        Vec::new()
    );
    let city = tile.owner_city.unwrap();
    let banked = game.cities[&city].production;
    work(&mut game, "chop_woods");
    assert_eq!(game.map.tiles[&site].feature, None);
    assert_eq!(game.cities[&city].production, banked);
    assert!(game.map.tiles[&site].second_growth);
}

/// `Features.AddCivic`: Woods nobody planted gain 1 on their own tile once their owner
/// could plant some, and the tiles beside them nothing.
#[cfg(any())]
fn old_woods_gain_appeal_from_conservation() {
    let (mut game, _, site, other) = fixture();
    let bare = game
        .nbrs(site)
        .into_iter()
        .find(|pos| *pos != other && game.city_at(*pos).is_none())
        .unwrap();
    let owner_city = game.map.tiles[&site].owner_city;
    let tile = game.map.tiles.get_mut(&bare).unwrap();
    tile.terrain = crate::name!("grassland");
    (tile.feature, tile.owner_city) = (None, owner_city);
    let read = |game: &Game| {
        let board = game.clone();
        [site, other, bare].map(|pos| board.tile_appeal(pos))
    };
    let [woods, more, open] = read(&game);
    game.players[0]
        .civics
        .insert(crate::name!("medieval_faires"));
    assert_eq!(read(&game), [woods, more, open]);
    game.players[0].civ = "Vietnam".to_string();
    assert_eq!(read(&game), [woods + 1, more + 1, open]);
    game.players[0].civ = "Rome".to_string();
    game.players[0].civics.insert(crate::name!("conservation"));
    assert_eq!(read(&game), [woods + 1, more + 1, open]);
    game.map.tiles.get_mut(&site).unwrap().owner_city = None;
    assert_eq!(read(&game)[0], woods);
}
