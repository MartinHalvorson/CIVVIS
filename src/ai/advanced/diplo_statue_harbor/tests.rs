use super::*;
use crate::rules::Yields;
use crate::setup::GameSpeed;
use std::sync::Arc;

/// Up to four cities of four citizens with Celestial Navigation in hand,
/// production 40 down to 25, idle queues, on the first fixture seed where
/// some city can build its first Harbor. Returns the game and our cities
/// ranked by production.
fn coastal_empire() -> (Game, Vec<u32>) {
    for seed in 1..60 {
        let mut game = Game::new_full(
            1,
            44,
            26,
            crate::rng::fixture_seed("STATUEHARBOR", seed),
            250,
            0,
            false,
        );
        game.players[0].civ = "Gran Colombia".to_string();
        let settler = game
            .player_unit_ids(0)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
        while game.player_city_ids(0).len() < 4 {
            let Some(pos) = game
                .map
                .tiles
                .values()
                .filter(|tile| {
                    game.rules.is_passable(tile)
                        && !game.rules.is_water(tile)
                        && tile.owner_city.is_none()
                        && tile.district.is_none()
                        && tile.wonder.is_none()
                        && game
                            .cities
                            .values()
                            .all(|city| game.wdist(city.pos, tile.pos) >= 5)
                        && game
                            .cities
                            .values()
                            .any(|city| game.wdist(city.pos, tile.pos) <= 8)
                })
                .map(|tile| tile.pos)
                .min()
            else {
                break;
            };
            game.found_city_for(0, pos, None);
        }
        for unit in game.player_unit_ids(0) {
            game.remove_unit(unit);
        }
        game.game_speed = GameSpeed::Online;
        game.turn = 110;
        for tech in [
            "pottery",
            "sailing",
            "astrology",
            "celestial_navigation",
            "mining",
            "bronze_working",
            "irrigation",
        ] {
            game.players[0].techs.insert(Name::new(tech));
        }
        let cities = game.player_city_ids(0);
        for (rank, cid) in cities.iter().enumerate() {
            let city = game.cities.get_mut(cid).unwrap();
            city.pop = 4;
            city.queue.clear();
            Arc::make_mut(&mut game.observed_city_yield_adjustments).insert(
                *cid,
                Yields {
                    production: 40.0 - 5.0 * rank as f64,
                    ..Default::default()
                },
            );
        }
        let mut ranked = cities;
        ranked.sort_by(|a, b| {
            game.city_yields(*b)
                .production
                .total_cmp(&game.city_yields(*a).production)
                .then(a.cmp(b))
        });
        if ranked
            .iter()
            .any(|cid| AdvancedAi::statue_harbor_site(&game, 0, *cid).is_some())
        {
            return (game, ranked);
        }
    }
    panic!("fixture: no seed offers a Harbor site with room for the Statue");
}

fn seat(target: VictoryTarget, gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(target);
    if gene {
        ai.enable_diplo_seat_statue_harbor_2();
    }
    ai
}

fn claim(ai: &AdvancedAi, game: &mut Game) {
    let plan = ai.assess(game, 0);
    ai.claim_statue_harbor(game, 0, &plan);
}

/// `science-seat-builds-the-statue`: a Science seat claims the Harbor from
/// t120, not before, and only under the tag.
#[cfg(any())]
fn no_harbor_or_civic_rush_for_disabled_points() {
    let (mut game, _) = coastal_empire();
    game.turn = SCIENCE_STATUE_HARBOR_TURN;
    for target in [
        VictoryTarget::Science,
        VictoryTarget::Culture,
        VictoryTarget::Religion,
        VictoryTarget::Diplomacy,
    ] {
        let mut ai = seat(target, true);
        ai.enable_science_seat_builds_the_statue();
        ai.enable_culture_and_religion_build_the_statue();
        ai.enable_diplo_seat_statue_civic_first();
        ai.enable_racer_seat_statue_civic_first();
        game.victory_conditions.diplomatic = true;
        assert!(ai.statue_harbor_seat(&game), "{target:?}");
        game.victory_conditions.diplomatic = false;
        assert!(!ai.statue_harbor_seat(&game));
        assert_eq!(ai.diplo_statue_civic_goal(&game, 0), None);
        let mut untouched = game.clone();
        claim(&ai, &mut untouched);
        for id in game.player_city_ids(0) {
            assert_eq!(untouched.cities[&id].queue, game.cities[&id].queue);
        }
    }
}

/// Once the Statue stands anywhere, no Harbor is claimed for it.
#[cfg(any())]
fn a_built_statue_claims_nothing() {
    let (mut game, ranked) = coastal_empire();
    let pos = game.cities[&ranked[0]].pos;
    game.cities
        .get_mut(&ranked[0])
        .unwrap()
        .wonders
        .insert(crate::name!("statue_of_liberty"), pos);
    let ai = seat(VictoryTarget::Diplomacy, true);
    let plan = ai.assess(&game, 0);
    assert!(ai.statue_harbor_item(&game, 0, &plan).is_none());
}

/// `statue-civic-beside-the-harbor`: a Diplomatic seat names Civil
/// Engineering while a city of ours can build the Statue's Harbor in time,
/// before any Harbor is queued. Off it waits for the Harbor. The rest of the
/// goal still holds (a tier-two civic, the lane not lost, a Diplomacy seat),
/// and with no Harbor buildable it names nothing.
/// `statue-civic-before-the-match-point`: at sixteen points the match
/// point's Global Warming Mitigation goal waits for Civil Engineering while
/// the Statue's goal stands, and resumes once it is adopted, the Statue is
/// built, or no Harbor serves it.
#[cfg(any())]
fn the_statues_civic_goes_ahead_of_the_match_point_with_statue_civic_before_the_match_point() {
    let (mut game, _) = coastal_empire();
    let mut ai = seat(VictoryTarget::Diplomacy, true);
    ai.enable_diplo_seat_statue_civic_first();
    ai.enable_diplo_match_point_beelines_the_points();
    game.players[0].civics.insert(crate::name!("divine_right"));
    let harborless = game.clone();
    claim(&ai, &mut game);
    game.players[0].dvp = 16;
    assert_eq!(
        ai.diplo_statue_civic_goal(&game, 0),
        Some("civil_engineering")
    );
    assert_eq!(
        ai.diplo_match_point_civic(&game, 0),
        Some("global_warming_mitigation"),
        "off: the match point takes the slot first"
    );
    let mut on = ai.clone();
    on.enable_statue_civic_before_the_match_point();
    assert!(on.statue_civic_goes_first(&game, 0));
    assert_eq!(
        on.diplo_match_point_civic(&game, 0),
        None,
        "on: it waits for Civil Engineering"
    );

    let mut adopted = game.clone();
    adopted.players[0]
        .civics
        .insert(crate::name!("civil_engineering"));
    assert_eq!(
        on.diplo_match_point_civic(&adopted, 0),
        Some("global_warming_mitigation"),
        "Civil Engineering adopted: the match point resumes"
    );

    let mut built = game.clone();
    let city = built.player_city_ids(0)[0];
    let pos = built.cities[&city].pos;
    built
        .cities
        .get_mut(&city)
        .unwrap()
        .wonders
        .insert(crate::name!("statue_of_liberty"), pos);
    assert_eq!(
        on.diplo_match_point_civic(&built, 0),
        Some("global_warming_mitigation"),
        "the Statue stands: the match point resumes"
    );

    let mut no_harbor = harborless;
    no_harbor.players[0].dvp = 16;
    assert_eq!(on.diplo_statue_civic_goal(&no_harbor, 0), None);
    assert_eq!(
        on.diplo_match_point_civic(&no_harbor, 0),
        Some("global_warming_mitigation"),
        "no Harbor serves the Statue: the match point stands"
    );

    let mut below = game.clone();
    below.players[0].dvp = 15;
    assert_eq!(
        on.diplo_match_point_civic(&below, 0),
        None,
        "below the match point"
    );
}

/// A Harbor whose coast neighbours are all taken leaves the Statue no site:
/// the claim looks for one that does.
#[cfg(any())]
fn a_harbor_site_without_room_for_the_statue_is_passed_over() {
    let (mut game, ranked) = coastal_empire();
    let cid = *ranked
        .iter()
        .find(|cid| AdvancedAi::statue_harbor_site(&game, 0, **cid).is_some())
        .unwrap();
    let (item, _) = AdvancedAi::statue_harbor_site(&game, 0, cid).unwrap();
    let Item::District { pos, .. } = item else {
        unreachable!()
    };
    assert!(AdvancedAi::statue_room(&game, &game.cities[&cid], pos));
    let blocker = game
        .cities
        .values()
        .next()
        .and_then(|city| city.districts.iter().next().map(|(name, _)| *name))
        .unwrap_or(crate::name!("city_center"));
    for next in game.nbrs(pos) {
        if let Some(tile) = game.map.tiles.get_mut(&next) {
            if tile.terrain == "coast" {
                tile.district = Some(blocker);
            }
        }
    }
    assert!(!AdvancedAi::statue_room(&game, &game.cities[&cid], pos));
}

/// Neither a reef nor ice takes a wonder: a Harbor with nothing else beside it
/// leaves the Statue no site, and the Statue itself is offered none there.
#[cfg(any())]
fn a_reef_or_ice_is_no_site_for_the_statue() {
    let (mut game, ranked) = coastal_empire();
    let cid = *ranked
        .iter()
        .find(|cid| AdvancedAi::statue_harbor_site(&game, 0, **cid).is_some())
        .unwrap();
    let (item, _) = AdvancedAi::statue_harbor_site(&game, 0, cid).unwrap();
    let Item::District { pos, district } = item else {
        unreachable!()
    };
    game.players[0]
        .civics
        .insert(crate::name!("civil_engineering"));
    game.map.tiles.get_mut(&pos).unwrap().district = Some(district);
    let open = game.wonder_sites(cid, "statue_of_liberty");
    assert!(!open.is_empty(), "a plain coast tile beside the Harbor");
    for feature in [crate::name!("reef"), crate::name!("ice")] {
        for site in &open {
            game.map.tiles.get_mut(site).unwrap().feature = Some(feature);
        }
        assert!(game.wonder_sites(cid, "statue_of_liberty").is_empty());
        assert!(!AdvancedAi::statue_room(&game, &game.cities[&cid], pos));
    }
}

#[cfg(any())]
fn racer_seat_statue_civic_first_is_opt_in() {
    super::super::test_support::opt_in_off_in_both_controllers(
        "racer-seat-statue-civic-first",
        |ai| ai.racer_seat_statue_civic_first,
    );
}

/// `statue-civic-skips-the-tier-two-wait`: with the Statue's Harbor queued,
/// a Diplomatic seat names Civil Engineering without a tier-two government
/// civic, and the goal is the one that goes ahead of the decisive window.
/// Off, the goal waits for the tier-two civic as before.
#[cfg(any())]
fn a_diplomatic_seat_reaches_civil_engineering_without_a_tier_two_civic() {
    let (mut game, _) = coastal_empire();
    let ai = seat(VictoryTarget::Diplomacy, true);
    claim(&ai, &mut game);
    assert!(
        ["divine_right", "exploration", "reformed_church"]
            .iter()
            .all(|civic| !game.players[0].civics.contains(&Name::new(civic))),
        "fixture: no tier-two civic in hand"
    );

    let mut first = ai.clone();
    first.enable_diplo_seat_statue_civic_first();
    assert_eq!(
        first.diplo_statue_civic_goal(&game, 0),
        None,
        "off, the goal waits for a tier-two civic"
    );
    assert_eq!(
        first.statue_civic_outranks_the_window(&game, 0),
        None,
        "off"
    );

    let mut skips = ai.clone();
    skips.enable_statue_civic_skips_the_tier_two_wait();
    assert_eq!(
        skips.diplo_statue_civic_goal(&game, 0),
        Some("civil_engineering"),
        "on, the Harbor is enough"
    );
    assert_eq!(
        skips.statue_civic_outranks_the_window(&game, 0),
        Some("civil_engineering"),
        "and it goes ahead of the decisive window"
    );
    let mut both = first.clone();
    both.enable_statue_civic_skips_the_tier_two_wait();
    assert_eq!(
        both.statue_civic_outranks_the_window(&game, 0),
        Some("civil_engineering")
    );

    // The rest of the goal still holds.
    let mut adopted = game.clone();
    adopted.players[0]
        .civics
        .insert(crate::name!("civil_engineering"));
    assert_eq!(
        skips.statue_civic_outranks_the_window(&adopted, 0),
        None,
        "adopted"
    );
    let (bare, _) = coastal_empire();
    assert_eq!(
        skips.statue_civic_outranks_the_window(&bare, 0),
        None,
        "no Harbor stands or is queued"
    );
    let mut built = game.clone();
    let city = built.player_city_ids(0)[0];
    let pos = built.cities[&city].pos;
    built
        .cities
        .get_mut(&city)
        .unwrap()
        .wonders
        .insert(crate::name!("statue_of_liberty"), pos);
    assert_eq!(
        skips.statue_civic_outranks_the_window(&built, 0),
        None,
        "built"
    );
    let mut lost = skips.clone();
    lost.lane_lost = true;
    assert_eq!(lost.diplo_statue_civic_goal(&game, 0), None, "a lost lane");
    assert_eq!(lost.statue_civic_outranks_the_window(&game, 0), None);
    let mut off_diplo = game.clone();
    off_diplo.victory_conditions.diplomatic = false;
    assert_eq!(
        skips.statue_civic_outranks_the_window(&off_diplo, 0),
        None,
        "Diplomatic Victory off"
    );

    // Only a Diplomatic seat: a Science seat with the Statue's Harbor still
    // waits for its tier-two civic under the racer branch.
    let mut science = seat(VictoryTarget::Science, true);
    science.enable_statue_civic_skips_the_tier_two_wait();
    science.enable_racer_seat_statue_civic_first();
    assert_eq!(
        science.statue_civic_outranks_the_window(&game, 0),
        None,
        "a Science seat"
    );
    assert_eq!(
        science.diplo_statue_civic_goal(&game, 0),
        None,
        "no tier-two civic"
    );
}

/// Live Game 4 (Utrecht t93-94): `claim_statue_harbor` runs before
/// `claim_pillaged_repairs`, so claiming a Harbor in a city with a ready
/// pillaged repair caused repeated `harbor <-> repair` ping-pong across
/// re-think frames. Planning seats yield to the pillaged repair, while
/// frozen rivals keep legacy behavior.
#[cfg(any())]
fn statue_harbor_yields_to_ready_pillaged_repair_for_planning_seats() {
    let (mut g, _) = coastal_empire();
    g.players[0].techs.insert(crate::name!("currency"));
    let mut ai = seat(VictoryTarget::Diplomacy, true);
    ai.enable_pillaged_districts_repair_first();
    let plan = ai.assess(&g, 0);
    let Some((cid, _, _)) = ai.statue_harbor_item(&g, 0, &plan) else {
        panic!("fixture: coastal empire has a Statue Harbor candidate");
    };
    // Put a pillaged Commercial Hub in that city so `pillaged_repair_item` is ready.
    let hub_pos = g
        .nbrs(g.cities[&cid].pos)
        .into_iter()
        .find(|pos| g.map.get(*pos).is_some_and(|t| !g.rules.is_water(t)))
        .expect("land plot");
    g.map.tiles.get_mut(&hub_pos).unwrap().owner_city = Some(cid);
    g.map.tiles.get_mut(&hub_pos).unwrap().district = Some(crate::name!("commercial_hub"));
    g.map.tiles.get_mut(&hub_pos).unwrap().pillaged = true;
    let city = g.cities.get_mut(&cid).unwrap();
    if !city.owned_tiles.contains(&hub_pos) {
        city.owned_tiles.push(hub_pos);
    }
    city.districts
        .insert(crate::name!("commercial_hub"), hub_pos);
    g.board_written();
    assert!(
        ai.pillaged_repair_item(&g, 0, cid).is_some(),
        "fixture: city has a ready pillaged district repair"
    );

    let mut live = g.clone();
    ai.claim_statue_harbor(&mut live, 0, &plan);
    assert!(
        live.cities[&cid].queue.is_empty(),
        "planning seat leaves queue for pillaged-districts-repair-first instead of ping-ponging"
    );

    let mut frozen_ai = ai.clone();
    frozen_ai.set_rival_rules_frozen();
    let mut frozen = g;
    frozen_ai.claim_statue_harbor(&mut frozen, 0, &plan);
    assert!(
        matches!(
            frozen.cities[&cid].queue.first(),
            Some(Item::District { district, .. }) if frozen.district_family(*district) == "harbor"
        ),
        "frozen rival keeps pre-fix behavior"
    );
}
