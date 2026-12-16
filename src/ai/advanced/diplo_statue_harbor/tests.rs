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
        ai.enable_diplo_seat_statue_harbor();
    }
    ai
}

fn is_harbor(game: &Game, item: Option<&Item>) -> bool {
    matches!(item, Some(Item::District { district, .. })
        if game.district_family(*district) == "harbor")
}

fn claim(ai: &AdvancedAi, game: &mut Game) {
    let plan = ai.assess(game, 0);
    ai.claim_statue_harbor(game, 0, &plan);
}

/// The strongest city that can build a Harbor claims it, once, and the
/// claim holds; off, or for a Culture seat, nothing moves.
#[test]
fn the_strongest_coastal_city_claims_the_statues_harbor() {
    let (game, ranked) = coastal_empire();
    let harbor_city = *ranked
        .iter()
        .find(|cid| AdvancedAi::statue_harbor_site(&game, 0, **cid).is_some())
        .unwrap();

    for (ai, why) in [
        (seat(VictoryTarget::Diplomacy, false), "off"),
        (seat(VictoryTarget::Culture, true), "a Culture seat"),
    ] {
        let mut kept = game.clone();
        claim(&ai, &mut kept);
        for cid in &ranked {
            assert!(kept.cities[cid].queue.is_empty(), "{why}: no claim");
        }
    }

    let ai = seat(VictoryTarget::Diplomacy, true);
    let mut on = game.clone();
    claim(&ai, &mut on);
    let head = on.cities[&harbor_city].queue.first().cloned();
    assert!(is_harbor(&on, head.as_ref()), "the Harbor goes first");
    let plan = ai.assess(&on, 0);
    assert!(ai.statue_harbor_holds(&on, 0, harbor_city, &plan, head.as_ref().unwrap()));
    for cid in ranked.iter().filter(|cid| **cid != harbor_city) {
        assert!(on.cities[cid].queue.is_empty(), "one Harbor is claimed");
    }
    assert!(
        ai.statue_harbor_item(&on, 0, &plan).is_none(),
        "a queued Harbor in the strongest city serves the Statue"
    );
}

/// `science-seat-builds-the-statue`: a Science seat claims the Harbor from
/// t120, not before, and only under the tag.
#[test]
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

#[test]
fn a_science_seat_waits_for_the_statues_harbor() {
    let (mut game, ranked) = coastal_empire();
    let harbor_city = *ranked
        .iter()
        .find(|cid| AdvancedAi::statue_harbor_site(&game, 0, **cid).is_some())
        .unwrap();
    let mut on = seat(VictoryTarget::Science, true);
    on.enable_science_seat_builds_the_statue();
    let off = seat(VictoryTarget::Science, true);

    game.turn = SCIENCE_STATUE_HARBOR_TURN - 1;
    let mut early = game.clone();
    claim(&on, &mut early);
    assert!(
        early.cities[&harbor_city].queue.is_empty(),
        "before the turn the first Campus keeps the city"
    );

    game.turn = SCIENCE_STATUE_HARBOR_TURN;
    let mut untagged = game.clone();
    claim(&off, &mut untagged);
    assert!(
        untagged.cities[&harbor_city].queue.is_empty(),
        "without the tag a Science seat claims nothing"
    );
    let mut tagged = game.clone();
    claim(&on, &mut tagged);
    let head = tagged.cities[&harbor_city].queue.first().cloned();
    assert!(is_harbor(&tagged, head.as_ref()), "the Harbor goes first");
}

/// The tag reaches only a Science seat: a Culture seat claims nothing.
#[test]
fn the_tag_leaves_a_culture_seat_alone() {
    let (mut game, ranked) = coastal_empire();
    game.turn = SCIENCE_STATUE_HARBOR_TURN;
    let mut ai = seat(VictoryTarget::Culture, true);
    ai.enable_science_seat_builds_the_statue();
    claim(&ai, &mut game);
    for cid in &ranked {
        assert!(game.cities[cid].queue.is_empty());
    }
}

/// Once the Statue stands anywhere, no Harbor is claimed for it.
#[test]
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

/// `diplo-seat-statue-civic-first`: a Diplomatic seat that holds a tier-two
/// government civic and whose Statue Harbor is queued names Civil Engineering
/// as its civic goal until it is adopted; off, without the civic, without
/// the Harbor, with the Statue gone, on a lost lane or another target it
/// names nothing.
#[test]
fn a_diplomatic_seat_with_the_statues_harbor_goes_for_civil_engineering() {
    let (mut game, _) = coastal_empire();
    let mut ai = seat(VictoryTarget::Diplomacy, true);
    ai.enable_diplo_seat_statue_civic_first();
    game.players[0].civics.insert(crate::name!("divine_right"));
    assert_eq!(
        ai.diplo_statue_civic_goal(&game, 0),
        None,
        "no Harbor for the Statue stands or is queued yet"
    );
    claim(&ai, &mut game);
    assert_eq!(
        ai.diplo_statue_civic_goal(&game, 0),
        Some("civil_engineering"),
        "the Harbor is queued and Divine Right is in hand"
    );

    let off = seat(VictoryTarget::Diplomacy, true);
    assert_eq!(off.diplo_statue_civic_goal(&game, 0), None, "off");

    // The ladder's first rung comes first: any tier-two government civic.
    let mut early = game.clone();
    early.players[0]
        .civics
        .remove(&crate::name!("divine_right"));
    assert_eq!(ai.diplo_statue_civic_goal(&early, 0), None);
    for civic in ["exploration", "reformed_church"] {
        let mut other = early.clone();
        other.players[0].civics.insert(Name::new(civic));
        assert_eq!(
            ai.diplo_statue_civic_goal(&other, 0),
            Some("civil_engineering"),
            "{civic}"
        );
    }

    // Adopted, the goal is done.
    let mut adopted = game.clone();
    adopted.players[0]
        .civics
        .insert(crate::name!("civil_engineering"));
    assert_eq!(ai.diplo_statue_civic_goal(&adopted, 0), None);

    // The Statue standing anywhere, or ruled out by the host, ends it.
    let mut built = game.clone();
    let city = built.player_city_ids(0)[0];
    let pos = built.cities[&city].pos;
    built
        .cities
        .get_mut(&city)
        .unwrap()
        .wonders
        .insert(crate::name!("statue_of_liberty"), pos);
    assert_eq!(ai.diplo_statue_civic_goal(&built, 0), None);

    // A lost lane and another target never.
    let mut lost = ai.clone();
    lost.lane_lost = true;
    assert_eq!(lost.diplo_statue_civic_goal(&game, 0), None);
    let mut science = seat(VictoryTarget::Science, true);
    science.enable_diplo_seat_statue_civic_first();
    assert_eq!(science.diplo_statue_civic_goal(&game, 0), None);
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
#[test]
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

#[test]
fn the_statues_civic_runs_beside_its_harbor() {
    let (mut game, _) = coastal_empire();
    game.players[0].civics.insert(crate::name!("divine_right"));
    let mut waits = seat(VictoryTarget::Diplomacy, false);
    waits.enable_diplo_seat_statue_civic_first();
    assert_eq!(
        waits.diplo_statue_civic_goal(&game, 0),
        None,
        "off, the goal waits for a Harbor that stands or is queued"
    );

    let mut beside = seat(VictoryTarget::Diplomacy, false);
    beside.enable_statue_civic_beside_the_harbor();
    assert_eq!(
        beside.diplo_statue_civic_goal(&game, 0),
        Some("civil_engineering"),
        "a Harbor buildable in time is enough"
    );
    let mut both = waits.clone();
    both.enable_statue_civic_beside_the_harbor();
    assert_eq!(
        both.diplo_statue_civic_goal(&game, 0),
        Some("civil_engineering")
    );

    let mut early = game.clone();
    early.players[0]
        .civics
        .remove(&crate::name!("divine_right"));
    assert_eq!(
        beside.diplo_statue_civic_goal(&early, 0),
        None,
        "no tier-two civic"
    );
    let mut lost = beside.clone();
    lost.lane_lost = true;
    assert_eq!(lost.diplo_statue_civic_goal(&game, 0), None, "a lost lane");
    let mut science = seat(VictoryTarget::Science, false);
    science.enable_statue_civic_beside_the_harbor();
    assert_eq!(
        science.diplo_statue_civic_goal(&game, 0),
        None,
        "a Science seat"
    );

    let mut landlocked = game.clone();
    landlocked.players[0]
        .techs
        .remove(&crate::name!("celestial_navigation"));
    assert_eq!(
        beside.diplo_statue_civic_goal(&landlocked, 0),
        None,
        "no Harbor can be built"
    );
}

/// A Harbor whose coast neighbours are all taken leaves the Statue no site:
/// the claim looks for one that does.
#[test]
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

/// A reef takes no wonder: a Harbor with nothing but reefs beside it leaves
/// the Statue no site, and the Statue itself is offered none there.
#[test]
fn a_reef_is_no_site_for_the_statue() {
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
    for site in open {
        game.map.tiles.get_mut(&site).unwrap().feature = Some(crate::name!("reef"));
    }
    assert!(game.wonder_sites(cid, "statue_of_liberty").is_empty());
    assert!(!AdvancedAi::statue_room(&game, &game.cities[&cid], pos));
}

#[test]
fn racer_seat_statue_civic_first_is_opt_in() {
    super::super::test_support::opt_in_off_in_both_controllers(
        "racer-seat-statue-civic-first",
        |ai| ai.racer_seat_statue_civic_first,
    );
}

/// `racer-seat-statue-civic-first`: a Science seat that builds the Statue
/// takes Civil Engineering as its civic goal from turn 120 once the Harbor
/// stands or is queued; without the tag, before turn 120 or without
/// `science-seat-builds-the-statue` it names nothing, and a Diplomatic seat
/// still answers only to `diplo-seat-statue-civic-first`.
#[test]
fn a_racing_seat_with_the_statues_harbor_goes_for_civil_engineering() {
    let (mut game, _) = coastal_empire();
    game.players[0].civics.insert(crate::name!("divine_right"));
    let mut builder = seat(VictoryTarget::Diplomacy, true);
    builder.enable_diplo_seat_statue_civic_first();
    claim(&builder, &mut game);
    game.turn = 130;

    let mut science = seat(VictoryTarget::Science, true);
    science.enable_science_seat_builds_the_statue();
    assert_eq!(
        science.diplo_statue_civic_goal(&game, 0),
        None,
        "off without the tag"
    );
    science.enable_racer_seat_statue_civic_first();
    assert_eq!(
        science.diplo_statue_civic_goal(&game, 0),
        Some("civil_engineering"),
        "a Science seat building the Statue, its Harbor queued"
    );
    let mut early = game.clone();
    early.turn = 110;
    assert_eq!(
        science.diplo_statue_civic_goal(&early, 0),
        None,
        "before turn 120"
    );

    let mut no_statue = seat(VictoryTarget::Science, true);
    no_statue.enable_racer_seat_statue_civic_first();
    assert_eq!(
        no_statue.diplo_statue_civic_goal(&game, 0),
        None,
        "a Science seat not building the Statue"
    );

    let mut diplomat = seat(VictoryTarget::Diplomacy, true);
    diplomat.enable_racer_seat_statue_civic_first();
    assert_eq!(
        diplomat.diplo_statue_civic_goal(&game, 0),
        None,
        "a Diplomatic seat keeps its own gene"
    );
}

/// `statue-civic-before-the-spy-civics`: a Diplomatic seat with a Harbor
/// site for the Statue holds the Spy civics back until Civil Engineering;
/// off, for another target, with the Diplomatic victory off, once the civic
/// is adopted or the Statue stands, they do not wait.
#[test]
fn the_spy_civics_wait_for_the_statues_civic_on_a_diplomatic_seat() {
    let (game, _) = coastal_empire();
    let mut on = seat(VictoryTarget::Diplomacy, false);
    assert!(
        !on.spy_civics_wait_for_the_statue(&game, 0),
        "off: nothing waits"
    );
    on.enable_statue_civic_before_the_spy_civics();
    assert!(
        on.spy_civics_wait_for_the_statue(&game, 0),
        "a Harbor site with room for the Statue, Civil Engineering ahead"
    );

    let mut science = seat(VictoryTarget::Science, false);
    science.enable_statue_civic_before_the_spy_civics();
    assert!(
        !science.spy_civics_wait_for_the_statue(&game, 0),
        "Science seat"
    );

    let mut diplo_off = game.clone();
    diplo_off.victory_conditions.diplomatic = false;
    assert!(
        !on.spy_civics_wait_for_the_statue(&diplo_off, 0),
        "no Diplomatic victory"
    );

    let mut adopted = game.clone();
    adopted.players[0]
        .civics
        .insert(crate::name!("civil_engineering"));
    assert!(
        !on.spy_civics_wait_for_the_statue(&adopted, 0),
        "Civil Engineering adopted"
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
    assert!(
        !on.spy_civics_wait_for_the_statue(&built, 0),
        "the Statue stands"
    );
}

/// `statue-claims-run-behind-the-front`: under the threatened war's hold
/// the Harbor claim runs, among the rear cities only; off, or without the
/// hold, it claims nothing.
#[test]
fn the_statues_harbor_is_claimed_behind_the_front_under_the_war_hold() {
    let (game, ranked) = coastal_empire();
    let harbor_city = *ranked
        .iter()
        .find(|cid| AdvancedAi::statue_harbor_site(&game, 0, **cid).is_some())
        .unwrap();
    let mut ai = seat(VictoryTarget::Diplomacy, true);
    let plan = ai.assess(&game, 0);

    let mut off = game.clone();
    ai.claim_statue_harbor_behind_the_front(&mut off, 0, &plan, true);
    for cid in &ranked {
        assert!(off.cities[cid].queue.is_empty(), "off: no claim");
    }

    ai.enable_statue_claims_run_behind_the_front();
    let mut calm = game.clone();
    ai.claim_statue_harbor_behind_the_front(&mut calm, 0, &plan, false);
    for cid in &ranked {
        assert!(
            calm.cities[cid].queue.is_empty(),
            "no hold: the ordinary claim's turn"
        );
    }

    let mut held = game.clone();
    ai.claim_statue_harbor_behind_the_front(&mut held, 0, &plan, true);
    let head = held.cities[&harbor_city].queue.first().cloned();
    assert!(
        is_harbor(&held, head.as_ref()),
        "every city is in the rear: the strongest coastal city claims it"
    );

    // The rear filter: a city outside it is passed over.
    let none = BTreeSet::new();
    assert!(ai
        .statue_harbor_item_in(&game, 0, &plan, Some(&none))
        .is_none());
    let only: BTreeSet<u32> = [harbor_city].into_iter().collect();
    assert_eq!(
        ai.statue_harbor_item_in(&game, 0, &plan, Some(&only))
            .map(|(cid, _, _)| cid),
        Some(harbor_city)
    );
    let without: BTreeSet<u32> = ranked
        .iter()
        .copied()
        .filter(|cid| *cid != harbor_city)
        .collect();
    assert_ne!(
        ai.statue_harbor_item_in(&game, 0, &plan, Some(&without))
            .map(|(cid, _, _)| cid),
        Some(harbor_city)
    );

    // A Statue Harbor at the front serves the Statue, but not the rear.
    assert!(ai.statue_harbor_item_in(&held, 0, &plan, None).is_none());
    assert_eq!(
        ai.statue_harbor_item_in(&held, 0, &plan, Some(&without)),
        ai.statue_harbor_item_in(&game, 0, &plan, Some(&without))
    );

    // The Statue's own claim under the hold.
    assert!(ai.statue_runs_behind_the_front(&game));
    let mut diplo_off = game.clone();
    diplo_off.victory_conditions.diplomatic = false;
    assert!(!ai.statue_runs_behind_the_front(&diplo_off));
    assert!(!seat(VictoryTarget::Diplomacy, true).statue_runs_behind_the_front(&game));
}

/// `statue-civic-skips-the-tier-two-wait`: with the Statue's Harbor queued,
/// a Diplomatic seat names Civil Engineering without a tier-two government
/// civic, and the goal is the one that goes ahead of the decisive window.
/// Off, the goal waits for the tier-two civic as before.
#[test]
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
