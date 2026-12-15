use super::*;
use crate::rules::Yields;
use crate::setup::GameSpeed;
use std::sync::Arc;

/// Up to four cities of four citizens with Celestial Navigation in hand,
/// production 40 down to 25, idle queues, Online, on the first fixture seed
/// where some city can build its first Harbor with room for the Statue. The
/// same fixture as `diplo_statue_harbor`'s tests. Returns the game and the
/// city that would claim the Harbor.
fn coastal_empire() -> (Game, u32) {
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
        game.turn = game.standard_duration(EVERY_LANE_STATUE_FROM_STANDARD);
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
        if let Some(harbor_city) = ranked
            .iter()
            .copied()
            .find(|cid| AdvancedAi::statue_harbor_site(&game, 0, *cid).is_some())
        {
            return (game, harbor_city);
        }
    }
    panic!("fixture: no seed offers a Harbor site with room for the Statue");
}

fn seat(target: VictoryTarget, v2: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(target);
    if v2 {
        ai.enable_diplo_seat_statue_harbor_2();
    }
    ai
}

fn is_harbor(game: &Game, item: Option<&Item>) -> bool {
    matches!(item, Some(Item::District { district, .. })
        if game.district_family(*district) == "harbor")
}

/// Runs the Harbor claim and reports whether `cid`'s queue now leads with a
/// Harbor.
fn claims_the_harbor(ai: &AdvancedAi, game: &Game, cid: u32) -> bool {
    let mut game = game.clone();
    let plan = ai.assess(&game, 0);
    ai.claim_statue_harbor(&mut game, 0, &plan);
    let head = game.cities[&cid].queue.first().cloned();
    is_harbor(&game, head.as_ref())
}

const RACING_LANES: [VictoryTarget; 3] = [
    VictoryTarget::Science,
    VictoryTarget::Culture,
    VictoryTarget::Religion,
];

#[cfg(any())]
fn diplo_seat_statue_harbor_2_is_opt_in() {
    super::super::test_support::opt_in_off_in_both_controllers(
        "diplo-seat-statue-harbor-2",
        |ai| ai.diplo_seat_statue_harbor_2,
    );
}

/// A Science, Culture or Religious seat claims the Statue's Harbor from the
/// gene's turn (90 on Online), not a turn before, and only with the gene on.
#[cfg(any())]
fn every_racing_lane_claims_the_statues_harbor_from_its_turn() {
    let (game, harbor_city) = coastal_empire();
    assert_eq!(game.turn, 90, "135 standard turns are 90 on Online");
    let mut early = game.clone();
    early.turn -= 1;
    for target in RACING_LANES {
        let on = seat(target, true);
        assert!(on.every_lane_reaches_for_the_statue(&game), "{target:?}");
        assert!(on.statue_harbor_seat(&game), "{target:?}");
        assert!(
            claims_the_harbor(&on, &game, harbor_city),
            "{target:?}: on time"
        );
        assert!(
            !claims_the_harbor(&on, &early, harbor_city),
            "{target:?}: a turn early"
        );
        let off = seat(target, false);
        assert!(!off.every_lane_reaches_for_the_statue(&game), "{target:?}");
        assert!(
            !claims_the_harbor(&off, &game, harbor_city),
            "{target:?}: off"
        );
    }
}

/// With Diplomatic Victory off the Statue's points count for nothing: no
/// racing lane reaches for it, and the Statue claim stays closed.
#[cfg(any())]
fn diplomatic_victory_off_adds_nothing() {
    let (mut game, harbor_city) = coastal_empire();
    game.victory_conditions.diplomatic = false;
    for target in RACING_LANES {
        let mut ai = seat(target, true);
        ai.enable_diplo_seat_wonder_claim();
        assert!(!ai.every_lane_reaches_for_the_statue(&game), "{target:?}");
        assert!(!ai.statue_harbor_seat(&game), "{target:?}");
        assert!(!claims_the_harbor(&ai, &game, harbor_city), "{target:?}");
        assert!(!ai.diplo_wonder_claim_on(&game), "{target:?}");
    }
}

/// Version two keeps version one: a Diplomacy seat claims the Harbor at any
/// turn with version two alone, as with version one alone. Domination and
/// Score seats are never Statue seats.
#[cfg(any())]
fn version_two_keeps_version_one() {
    let (mut game, harbor_city) = coastal_empire();
    game.turn = 60;
    let mut v1 = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    v1.enable_diplo_seat_statue_harbor();
    assert!(claims_the_harbor(&v1, &game, harbor_city), "version one");
    let v2 = seat(VictoryTarget::Diplomacy, true);
    assert!(
        claims_the_harbor(&v2, &game, harbor_city),
        "version two, before the racing lanes' turn"
    );
    assert!(!seat(VictoryTarget::Diplomacy, false).statue_harbor_on());

    let (game, harbor_city) = coastal_empire();
    for target in [VictoryTarget::Domination, VictoryTarget::Score] {
        let ai = seat(target, true);
        assert!(!ai.every_lane_reaches_for_the_statue(&game), "{target:?}");
        assert!(!claims_the_harbor(&ai, &game, harbor_city), "{target:?}");
    }
}

/// Once the Harbor is queued and a tier-two government civic is in hand, a
/// racing lane names Civil Engineering as its civic goal under version two
/// alone (the `racer-seat-statue-civic-first` branch); before the Harbor,
/// before the gene's turn or with the gene off it names nothing.
#[cfg(any())]
fn a_racing_lane_with_the_harbor_goes_for_civil_engineering() {
    let (mut game, _) = coastal_empire();
    game.players[0].civics.insert(crate::name!("divine_right"));
    for target in RACING_LANES {
        let ai = seat(target, true);
        assert_eq!(
            ai.diplo_statue_civic_goal(&game, 0),
            None,
            "{target:?}: no Harbor yet"
        );
        let mut queued = game.clone();
        let plan = ai.assess(&queued, 0);
        ai.claim_statue_harbor(&mut queued, 0, &plan);
        assert_eq!(
            ai.diplo_statue_civic_goal(&queued, 0),
            Some("civil_engineering"),
            "{target:?}: the Harbor is queued"
        );
        assert_eq!(
            seat(target, false).diplo_statue_civic_goal(&queued, 0),
            None,
            "{target:?}: off"
        );
        let mut early = queued.clone();
        early.turn -= 1;
        assert_eq!(
            ai.diplo_statue_civic_goal(&early, 0),
            None,
            "{target:?}: a turn early"
        );
    }
}

/// `diplo-seat-wonder-claim` opens for a racing lane under version two, from
/// the gene's turn; it stays shut with version two off.
#[cfg(any())]
fn the_statue_claim_opens_for_every_racing_lane() {
    let (game, _) = coastal_empire();
    let mut early = game.clone();
    early.turn -= 1;
    for target in [VictoryTarget::Science, VictoryTarget::Culture] {
        let mut on = seat(target, true);
        on.enable_diplo_seat_wonder_claim();
        assert!(on.diplo_wonder_claim_on(&game), "{target:?}");
        assert!(!on.diplo_wonder_claim_on(&early), "{target:?}: early");
        let mut off = seat(target, false);
        off.enable_diplo_seat_wonder_claim();
        assert!(!off.diplo_wonder_claim_on(&game), "{target:?}: off");
    }
}

/// The armed `statue-road-takes-celestial-navigation` credit reads a racing
/// lane as a Statue seat under version two; with no Harbor gene on it adds
/// nothing.
#[cfg(any())]
fn the_celestial_navigation_credit_reads_version_two() {
    let (mut game, _) = coastal_empire();
    game.players[0]
        .techs
        .remove(&crate::name!("celestial_navigation"));
    let mut on = seat(VictoryTarget::Science, true);
    on.enable_statue_road_takes_celestial_navigation();
    assert!(on.statue_road_research_value(&game, 0, "celestial_navigation") > 0.0);
    let mut off = seat(VictoryTarget::Science, false);
    off.enable_statue_road_takes_celestial_navigation();
    assert_eq!(
        off.statue_road_research_value(&game, 0, "celestial_navigation"),
        0.0
    );
}

/// Live Deity 050856Z (Mapuche, Science) at t115: Wente Mapu's one free
/// district slot went to the claims that run ahead of the Statue's Harbor
/// claim, and the Harbor never came. Here the harbor city holds one slot
/// (three citizens) and the free-slot Campus claim wants it. Under version
/// one's Science arm the Campus takes the slot first and the Harbor claim
/// finds no site; version two claims the Harbor ahead of the slot claims,
/// and the Campus claim then passes the city by.
#[cfg(any())]
fn the_harbor_goes_ahead_of_the_slot_claims() {
    let (mut game, cid) = coastal_empire();
    game.turn = crate::ai::advanced::diplo_statue_harbor::SCIENCE_STATUE_HARBOR_TURN;
    game.players[0].techs.insert(Name::new("writing"));
    game.cities.get_mut(&cid).unwrap().pop = 3;
    assert!(
        AdvancedAi::statue_harbor_site(&game, 0, cid).is_some(),
        "fixture: the three-citizen city still offers the Statue's Harbor"
    );
    let run = |ai: &AdvancedAi| {
        let mut ai = ai.clone();
        let mut board = game.clone();
        let plan = ai.assess(&board, 0);
        ai.run_idle_queue_claims(&mut board, 0, &plan);
        board.cities[&cid].queue.first().cloned()
    };
    let mut v1 = seat(VictoryTarget::Science, false);
    v1.enable_diplo_seat_statue_harbor();
    v1.enable_science_seat_builds_the_statue();
    v1.enable_campus_claims_the_free_slot_2();
    let mut v2 = seat(VictoryTarget::Science, true);
    v2.enable_campus_claims_the_free_slot_2();

    let before = run(&v1);
    assert!(
        matches!(&before, Some(Item::District { district, .. })
            if game.district_family(*district) == "campus"),
        "version one: the Campus claim takes the last slot first, got {before:?}"
    );
    let after = run(&v2);
    assert!(
        is_harbor(&game, after.as_ref()),
        "version two: the Harbor claim goes first, got {after:?}"
    );
}

/// The live hint runs without the claim chain (`hint-runs-the-claims` off).
/// Live 050856Z t115 answered Wente Mapu's finished University with an
/// Industrial Zone. Version two puts the Statue's Harbor on the hint's board
/// itself: the harbor city's hint is the Harbor, and with the gene off it
/// is not.
#[cfg(any())]
fn the_live_hint_takes_the_harbor() {
    let (game, cid) = coastal_empire();
    let hint = |v2: bool| {
        let mut ai = seat(VictoryTarget::Science, v2);
        assert!(
            !ai.hint_runs_the_claims,
            "the live hint runs no claim chain"
        );
        ai.base.book_pos = 4;
        ai.plan = Some(ai.assess(&game, 0));
        ai.preview_live_production(&game, 0, cid)
    };
    let off = hint(false);
    assert!(
        !is_harbor(&game, off.as_ref()),
        "with the gene off the hint is the governor's, got {off:?}"
    );
    let on = hint(true);
    assert!(
        is_harbor(&game, on.as_ref()),
        "version two: the hint is the Statue's Harbor, got {on:?}"
    );
}
