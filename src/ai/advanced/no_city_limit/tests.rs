use super::*;

/// A founded capital and a second city four to six tiles away, both idle at
/// population 4, every unit removed, on Online turn 40 of a 200-turn game.
fn two_idle_cities() -> (Game, u32, u32) {
    let mut game = Game::new_full(1, 32, 20, 936_221, 200, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")
        .expect("the player opens with a settler");
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    for uid in game.player_unit_ids(0) {
        game.remove_unit(uid);
    }
    let capital = game.player_city_ids(0)[0];
    let home = game.cities[&capital].pos;
    let sites: Vec<Pos> = game.map.tiles.keys().copied().collect();
    let mut second = None;
    for site in sites {
        if game.wdist(site, home) < 4 || game.wdist(site, home) > 6 {
            continue;
        }
        let settler = game.spawn_unit("settler", 0, site);
        if game.apply(0, &Action::FoundCity { unit: settler }).is_ok() {
            second = game
                .player_city_ids(0)
                .into_iter()
                .find(|cid| game.cities[cid].pos == site);
            break;
        }
        game.remove_unit(settler);
    }
    let second = second.expect("a legal second site");
    for cid in [capital, second] {
        let city = game.cities.get_mut(&cid).unwrap();
        city.pop = 4;
        city.queue.clear();
    }
    game.turn = 40;
    (game, capital, second)
}

fn armed() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_no_city_limit();
    ai
}

fn settlers_queued(game: &Game) -> Vec<u32> {
    game.player_city_ids(0)
        .into_iter()
        .filter(|cid| {
            matches!(
                game.cities[cid].queue.first(),
                Some(Item::Unit { unit }) if *unit == "settler"
            )
        })
        .collect()
}

/// A soldier beside each city, so the army has a body for every city.
fn garrison(game: &mut Game) {
    for cid in game.player_city_ids(0) {
        let pos = game.cities[&cid].pos;
        game.spawn_unit("warrior", 0, pos);
    }
}

/// The pay test has no city count in it: the bar is the Settler's price
/// against the turns left. Online figures (1.5 standard turns a turn) for a
/// game expected to end at turn 195.
#[test]
fn a_city_pays_by_its_settlers_price_and_the_turns_left() {
    let floor = |turn: f64, cost: f64| AdvancedAi::settler_pay_floor(195.0 - turn, 1.5, cost);
    assert_eq!(floor(50.0, 100.0), 0.0, "the opening: any seat pays");
    assert!(
        floor(100.0, 190.0) < 40.0,
        "the eleventh Settler at turn 100 pays on any seat the gate accepts"
    );
    let eleventh = floor(115.0, 190.0);
    assert!(
        (40.0..120.0).contains(&eleventh),
        "at turn 115 the eleventh Settler needs a good seat, {eleventh:.1}"
    );
    assert!(
        floor(120.0, 190.0).is_infinite(),
        "from turn 120 no seat repays the eleventh Settler"
    );
    let sixteenth = floor(95.0, 265.0);
    assert!(
        (40.0..120.0).contains(&sixteenth),
        "at turn 95 the sixteenth Settler needs a good seat, {sixteenth:.1}"
    );
    assert!(
        floor(110.0, 265.0).is_infinite(),
        "from turn 110 no seat repays the sixteenth Settler"
    );
    assert!(
        floor(85.0, 325.0) > floor(85.0, 265.0),
        "a dearer Settler needs a better seat"
    );
    assert!(
        floor(105.0, 265.0) > sixteenth,
        "a shorter game needs a better seat"
    );
    assert!(
        floor(95.0, 265.0 / 1.5) < 40.0,
        "Colonization's Settler pays where the plain one needs a good seat"
    );
    assert!(floor(195.0, 100.0).is_infinite(), "no turns left");
    assert!(
        floor(175.0, 40.0).is_infinite(),
        "a city that would never start earning"
    );
}

/// One Settler for a lone capital or an army short of a body per city, then
/// one more for every two cities, to six.
#[test]
fn the_pipeline_widens_with_the_empire_and_its_army() {
    let width = AdvancedAi::no_city_limit_width_for;
    assert_eq!(width(1, 5), 1, "a lone capital");
    assert_eq!(width(4, 3), 1, "an army short of a soldier per city");
    assert_eq!(width(2, 2), 2);
    assert_eq!(width(4, 4), 3);
    assert_eq!(width(7, 9), 4);
    assert_eq!(width(10, 12), NO_CITY_LIMIT_MAX_WIDTH);
    assert_eq!(width(20, 30), NO_CITY_LIMIT_MAX_WIDTH, "the ceiling");
}

/// The lift: with the gene on the settlement target the Settler paths read
/// is every free seat that pays, past the plan's own number, and the plan's
/// number is the one the stock agent computes. Off, nothing is noted.
#[test]
fn the_settlement_target_is_every_seat_that_pays_and_the_plan_keeps_its_own() {
    let (game, _, _) = two_idle_cities();
    let stock = AdvancedAi::new();
    let stock_plan = stock.assess(&game, 0);
    assert_eq!(
        stock.settlement_target(&stock_plan),
        stock_plan.desired_cities,
        "off: the plan's target"
    );
    assert_eq!(
        stock.no_city_limit_target.get(),
        NoCityLimitTarget::default(),
        "off: nothing is noted"
    );

    let ai = armed();
    let plan = ai.assess(&game, 0);
    assert_eq!(
        plan.desired_cities, stock_plan.desired_cities,
        "the plan keeps its own number"
    );
    assert_eq!(plan.strategy, stock_plan.strategy);
    let origins: Vec<Pos> = game
        .player_city_ids(0)
        .into_iter()
        .map(|cid| game.cities[&cid].pos)
        .collect();
    let floor = ai
        .no_city_limit_pay_floor(&game, 0)
        .max(AdvancedAi::settler_site_gate_floor(2));
    let seats = ai.holdable_seats_worth(&game, 0, &origins, &[], floor);
    let free = AdvancedAi::good_land_free_seats(&game, &seats, &[], 0, 24);
    assert!(free > 0, "fixture: open land beside the two cities");
    assert_eq!(
        ai.settlement_target(&plan),
        plan.desired_cities.max(2 + free),
        "two cities plus every free seat that pays"
    );
    let noted = ai.no_city_limit_target.get();
    assert_eq!(
        (noted.turn, noted.cities),
        (game.turn, ai.settlement_target(&plan))
    );
    assert_eq!(
        ai.reported_city_target(&plan),
        plan.desired_cities.max(2 + free),
        "the published report shows the target the Settlers are trained toward"
    );
    assert_eq!(
        stock.reported_city_target(&stock_plan),
        stock_plan.desired_cities,
        "off: the report shows the plan's own target"
    );
    assert_eq!(
        ai.no_city_limit_free_seats(&game, 0, &origins, floor, 0).0,
        free,
        "the lazy count agrees with the full scan"
    );
}

/// Past the horizon no seat pays, and the target is the plan's again.
#[test]
fn no_seat_pays_once_the_game_is_nearly_over() {
    let (mut game, _, _) = two_idle_cities();
    game.turn = (f64::from(game.max_turns) * NO_CITY_LIMIT_EXPECTED_END_SHARE) as u32 - 5;
    let ai = armed();
    assert!(ai.no_city_limit_pay_floor(&game, 0).is_infinite());
    let plan = ai.assess(&game, 0);
    assert_eq!(ai.settlement_target(&plan), plan.desired_cities);
}

/// A calibrated chair keeps its curve: the lift is not asked there.
#[test]
fn a_paced_chair_is_not_lifted() {
    let (game, _, _) = two_idle_cities();
    let mut ai = armed();
    ai.seat_city_pace = true;
    let plan = ai.assess(&game, 0);
    assert_eq!(ai.settlement_target(&plan), plan.desired_cities);
}

/// Several Settlers at once: with a soldier for each of two cities both
/// train a Settler in the opening, where the stock floors queue one; an army
/// short of that queues one.
#[test]
fn two_garrisoned_cities_train_two_settlers_at_once() {
    let (mut game, _, _) = two_idle_cities();
    garrison(&mut game);
    let ai = armed();
    let plan = ai.assess(&game, 0);
    assert!(
        ai.settlement_target(&plan) >= 4,
        "fixture: two free seats that pay"
    );
    let mut on = game.clone();
    ai.claim_early_settler_floor(&mut on, 0, &plan);
    ai.claim_holdable_land_settler(&mut on, 0, &plan);
    assert_eq!(settlers_queued(&on).len(), 2, "one Settler in each city");
    for cid in settlers_queued(&on) {
        assert!(
            ai.early_settler_floor_holds(&on, 0, cid, &plan),
            "the routine claims' hold keeps each Settler"
        );
    }
    ai.claim_early_settler_floor(&mut on, 0, &plan);
    ai.claim_holdable_land_settler(&mut on, 0, &plan);
    assert_eq!(settlers_queued(&on).len(), 2, "the width is two");

    let (bare, _, _) = two_idle_cities();
    let plan = ai.assess(&bare, 0);
    let mut thin = bare.clone();
    ai.claim_early_settler_floor(&mut thin, 0, &plan);
    ai.claim_holdable_land_settler(&mut thin, 0, &plan);
    assert_eq!(
        settlers_queued(&thin).len(),
        1,
        "no soldiers: one Settler at a time"
    );
}

/// A threatened city keeps its own queue and its neighbours'; a city far
/// from it still trains. Off, the whole empire waits.
#[test]
fn only_the_cities_at_the_threatened_one_wait() {
    let (game, capital, second) = two_idle_cities();
    let mut plan = armed().assess(&game, 0);
    plan.threatened_city = None;
    assert!(AdvancedAi::no_city_limit_city_is_clear(
        &game, &plan, second
    ));
    plan.threatened_city = Some(capital);
    assert!(!AdvancedAi::no_city_limit_city_is_clear(
        &game, &plan, capital
    ));
    let apart = game.wdist(game.cities[&capital].pos, game.cities[&second].pos);
    assert_eq!(
        AdvancedAi::no_city_limit_city_is_clear(&game, &plan, second),
        apart > NO_CITY_LIMIT_FRONT_TILES,
        "a city {apart} tiles from the threatened one"
    );
}

/// A count of free seats stands for a few turns while the empire is
/// unchanged, and is taken again the turn a city is founded.
#[test]
fn the_seat_count_stands_until_the_empire_changes() {
    let (mut game, _, _) = two_idle_cities();
    let ai = armed();
    let plan = ai.assess(&game, 0);
    let first = ai.no_city_limit_target.get();
    assert_eq!(first.counted_turn, game.turn);
    game.turn += 1;
    let later = ai.assess(&game, 0);
    let second = ai.no_city_limit_target.get();
    assert_eq!(second.turn, game.turn, "noted every turn");
    assert_eq!(second.counted_turn, first.counted_turn, "counted once");
    assert_eq!(
        ai.settlement_target(&later),
        later.desired_cities.max(2 + first.free)
    );
    assert!(ai.settlement_target(&plan) >= plan.desired_cities);
    game.turn += NO_CITY_LIMIT_RECOUNT_TURNS;
    ai.assess(&game, 0);
    assert_eq!(
        ai.no_city_limit_target.get().counted_turn,
        game.turn,
        "counted again after the stride"
    );
    let walker = game.cities[&game.player_city_ids(0)[0]].pos;
    game.turn += 1;
    game.spawn_unit("settler", 0, walker);
    ai.assess(&game, 0);
    assert_eq!(
        ai.no_city_limit_target.get().counted_turn,
        game.turn,
        "counted again when a Settler appears"
    );
}

/// A raider in the home ring stops an ungarrisoned city's Settler and not a
/// garrisoned one's.
#[test]
fn a_garrisoned_city_trains_through_raiders() {
    let mut game = Game::new_full(1, 32, 20, 936_221, 200, 0, true);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")
        .expect("the player opens with a settler");
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    for uid in game.player_unit_ids(0) {
        game.remove_unit(uid);
    }
    let barbarians = game.barb_pid.expect("fixture: a barbarian seat");
    for uid in game.player_unit_ids(barbarians) {
        game.remove_unit(uid);
    }
    let home = game.cities[&game.player_city_ids(0)[0]].pos;
    assert!(
        !AdvancedAi::early_settler_raider_near(&game, 0, home),
        "fixture: no raider yet"
    );
    let fogged = game
        .map
        .tiles
        .keys()
        .copied()
        .find(|pos| {
            game.wdist(*pos, home) == 4
                && !game.rules.is_water(&game.map.tiles[pos])
                && game.rules.is_passable(&game.map.tiles[pos])
                && game.units.values().all(|unit| unit.pos != *pos)
        })
        .expect("fixture: a land tile four from the capital");
    let hidden = game.spawn_unit("warrior", barbarians, fogged);
    assert!(
        !AdvancedAi::early_settler_raider_near(&game, 0, home),
        "an unseen barbarian raider in fog must not trip early_settler_raider_near"
    );
    game.remove_unit(hidden);

    let beside = game
        .map
        .tiles
        .keys()
        .copied()
        .find(|pos| {
            game.wdist(*pos, home) == 2
                && !game.rules.is_water(&game.map.tiles[pos])
                && game.rules.is_passable(&game.map.tiles[pos])
                && game.units.values().all(|unit| unit.pos != *pos)
        })
        .expect("fixture: a land tile two from the capital");
    game.spawn_unit("warrior", barbarians, beside);
    assert!(
        AdvancedAi::early_settler_raider_near(&game, 0, home),
        "fixture: a visible raider in the ring"
    );
    assert!(AdvancedAi::no_city_limit_raider_holds(&game, 0, home));
    game.spawn_unit("warrior", 0, home);
    assert!(!AdvancedAi::no_city_limit_raider_holds(&game, 0, home));
}

/// At war a city with an enemy soldier inside nine tiles trains no Settler;
/// one farther away may.
#[test]
fn the_front_line_city_trains_no_settler() {
    let (game, capital, _) = two_idle_cities();
    let home = game.cities[&capital].pos;
    let near = game
        .map
        .tiles
        .keys()
        .copied()
        .find(|pos| game.wdist(*pos, home) == NO_CITY_LIMIT_WAR_CITY_TILES)
        .expect("fixture: a tile nine away");
    let far = game
        .map
        .tiles
        .keys()
        .copied()
        .find(|pos| game.wdist(*pos, home) == NO_CITY_LIMIT_WAR_CITY_TILES + 1)
        .expect("fixture: a tile ten away");
    assert!(AdvancedAi::no_city_limit_war_at_the_gates(
        &game,
        &[near],
        home
    ));
    assert!(!AdvancedAi::no_city_limit_war_at_the_gates(
        &game,
        &[far],
        home
    ));
    assert!(!AdvancedAi::no_city_limit_war_at_the_gates(
        &game,
        &[],
        home
    ));
}

/// Recovery is a war like any other: with a soldier for every city the gene
/// still trains a Settler, an army short of that does not, and off, Recovery
/// stops every claim.
#[test]
fn recovery_stops_the_settlers_only_while_the_army_is_short() {
    let (mut game, _, _) = two_idle_cities();
    // A long game, so the stock claim's window is open and a city still pays.
    game.max_turns = 500;
    game.turn = game.standard_duration(90);
    let ai = armed();
    let mut plan = ai.assess(&game, 0);
    plan.strategy = GrandStrategy::Recovery;

    let mut thin = game.clone();
    ai.claim_holdable_land_settler(&mut thin, 0, &plan);
    assert!(
        settlers_queued(&thin).is_empty(),
        "no soldiers: Recovery holds"
    );

    garrison(&mut game);
    let mut plan = ai.assess(&game, 0);
    plan.strategy = GrandStrategy::Recovery;
    let mut on = game.clone();
    ai.claim_holdable_land_settler(&mut on, 0, &plan);
    assert!(
        !settlers_queued(&on).is_empty(),
        "a soldier for every city: the Settlers keep coming"
    );

    let mut stock = AdvancedAi::new();
    stock.enable_holdable_land_keeps_settling();
    let mut plan = stock.assess(&game, 0);
    plan.strategy = GrandStrategy::Recovery;
    let mut off = game.clone();
    stock.claim_holdable_land_settler(&mut off, 0, &plan);
    assert!(settlers_queued(&off).is_empty(), "off: Recovery stops it");
}

/// A city with every seat inside the ordinary radius gone still has one
/// farther out, and the claim trains for it; off, it trains nothing.
#[test]
fn a_city_trains_for_a_seat_past_its_own_radius() {
    let (mut game, capital, second) = two_idle_cities();
    game.max_turns = 500;
    game.turn = game.standard_duration(90);
    garrison(&mut game);
    // Only the capital may train, and nothing within eleven tiles of it may
    // be settled.
    game.cities.get_mut(&second).unwrap().pop = 1;
    let home = game.cities[&capital].pos;
    let blocked: std::collections::BTreeSet<Pos> = game
        .map
        .tiles
        .keys()
        .copied()
        .filter(|pos| game.wdist(*pos, home) <= 11)
        .collect();
    game.blocked_city_sites = std::sync::Arc::new(blocked);
    let ai = armed();
    let threats = AdvancedAi::holdable_land_threats(&game, 0);
    assert!(
        ai.holdable_land_seat(&game, 0, home, 0, &threats).is_err(),
        "fixture: no seat inside the ordinary radius"
    );
    let far =
        ai.holdable_land_seat_within(&game, 0, home, 0, &threats, NO_CITY_LIMIT_FAR_SEAT_RADIUS);
    let Ok((site, _)) = far else {
        // The fixture's map has no legal land twelve to eighteen tiles out.
        return;
    };
    assert!(game.wdist(site, home) > 11);
    let plan = ai.assess(&game, 0);
    if ai.settlement_target(&plan) > 2 {
        let mut on = game.clone();
        ai.claim_holdable_land_settler(&mut on, 0, &plan);
        assert_eq!(
            settlers_queued(&on),
            vec![capital],
            "trained for the far seat"
        );
    }
    let mut stock = AdvancedAi::new();
    stock.enable_holdable_land_keeps_settling();
    let plan = stock.assess(&game, 0);
    let mut off = game.clone();
    stock.claim_holdable_land_settler(&mut off, 0, &plan);
    assert!(settlers_queued(&off).is_empty(), "off: no seat, no Settler");
}

fn armed_v2() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_no_city_limit_2();
    ai
}

fn install_ancestral_hall(game: &mut Game, cid: u32) {
    crate::game::install_test_district(game, cid, "government_plaza");
    game.cities
        .get_mut(&cid)
        .unwrap()
        .buildings
        .push(crate::name!("ancestral_hall"));
    game.board_written();
}

#[test]
fn version_two_is_mutually_exclusive_with_version_one_and_shares_plays_no_city_limit() {
    let mut ai = AdvancedAi::new();
    assert!(!ai.plays_no_city_limit());
    assert!(!ai.any_no_city_limit());
    assert_eq!(
        super::gene_ledger::mutually_exclusive_family("no-city-limit"),
        Some("no-city-limit")
    );
    assert_eq!(
        super::gene_ledger::mutually_exclusive_family("no-city-limit-2"),
        Some("no-city-limit")
    );
    assert_eq!(
        super::gene_ledger::active_treatment_versions(
            vec!["no-city-limit", "no-city-limit-2"],
            &[]
        ),
        vec!["no-city-limit-2"]
    );

    ai.enable_no_city_limit();
    assert!(ai.no_city_limit && !ai.no_city_limit_2);
    assert!(ai.plays_no_city_limit());

    ai.enable_no_city_limit_2();
    assert!(!ai.no_city_limit && ai.no_city_limit_2);
    assert!(ai.plays_no_city_limit());

    ai.enable_no_city_limit();
    assert!(ai.no_city_limit && !ai.no_city_limit_2);
    assert!(ai.plays_no_city_limit());

    ai.disable_no_city_limit();
    assert!(!ai.no_city_limit && !ai.no_city_limit_2);
    assert!(!ai.plays_no_city_limit());
}

#[test]
fn v2_horizon_scales_by_table_mode_and_caps_on_met_rival_space_or_culture_closure() {
    let mut six_p = Game::new_full(6, 48, 30, 936_301, 250, 0, false);
    six_p.turn = 80;
    let v1 = armed();
    let v2 = armed_v2();
    assert_eq!(
        v1.no_city_limit_expected_end_turn(&six_p, 0),
        195.0,
        "v1 stays fixed at 0.78 * 250 = 195"
    );
    assert!(
        (v2.no_city_limit_expected_end_turn(&six_p, 0) - 157.5).abs() < 1e-9,
        "v2 Standard 6p uses 0.63 * 250 = 157.5"
    );

    let eight_p = Game::new_full(8, 60, 38, 936_302, 250, 0, false);
    assert!(
        (v2.no_city_limit_expected_end_turn(&eight_p, 0) - 135.0).abs() < 1e-9,
        "v2 8+ major table uses 0.54 * 250 = 135.0"
    );
    let mut bbg_six = six_p.clone();
    bbg_six.base_ruleset = crate::setup::BaseRuleset::Bbg;
    assert!(
        (v2.no_city_limit_expected_end_turn(&bbg_six, 0) - 135.0).abs() < 1e-9,
        "v2 BBG table uses 0.54 * 250 = 135.0"
    );

    // Unmet rival's space launches must NOT leak across fog.
    six_p.players[1]
        .science_projects
        .insert("exoplanet_expedition".to_string());
    assert!(
        !six_p.has_met(0, 1),
        "fixture: rival 1 has not been met yet"
    );
    assert!(
        (v2.no_city_limit_expected_end_turn(&six_p, 0) - 157.5).abs() < 1e-9,
        "unmet rival launches do not alter expected end turn"
    );

    // Once met, Moon Landing caps at turn + 30 std (20 Online turns -> T100),
    // and Exoplanet caps at turn + 15 std (10 Online turns -> T90), shutting
    // off Settler payback under v2 while v1 stays unchanged at T195.
    six_p.record_contact(0, 1);
    six_p.players[1].science_projects.clear();
    six_p.players[1]
        .science_projects
        .insert("launch_moon_landing".to_string());
    let moon_cap = 80.0 + f64::from(six_p.standard_duration(30));
    assert!((v2.no_city_limit_expected_end_turn(&six_p, 0) - moon_cap).abs() < 1e-9);

    let settler = six_p
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| six_p.units[uid].kind == "settler")
        .unwrap();
    six_p
        .apply(0, &Action::FoundCity { unit: settler })
        .unwrap();
    six_p.players[1]
        .science_projects
        .insert("exoplanet_expedition".to_string());
    let exo_cap = 80.0 + f64::from(six_p.standard_duration(15));
    assert!((v2.no_city_limit_expected_end_turn(&six_p, 0) - exo_cap).abs() < 1e-9);
    assert!(
        v2.no_city_limit_pay_floor(&six_p, 0).is_infinite(),
        "rival Exoplanet launch shuts off late losing Settlers under v2"
    );
    assert!(
        v1.no_city_limit_pay_floor(&six_p, 0).is_finite(),
        "v1 payback remains unchanged"
    );

    // Culture closure cap: met rival at >= 80% of tourist target caps at +24 std turns.
    six_p.players[1].science_projects.clear();
    std::sync::Arc::make_mut(&mut six_p.observed_public_empire_stats).insert(
        1,
        crate::game::ObservedPublicEmpireStats {
            culture_tourists_required: Some(50),
            foreign_tourists: Some(40),
            ..Default::default()
        },
    );
    let culture_cap = 80.0 + f64::from(six_p.standard_duration(24));
    assert!((v2.no_city_limit_expected_end_turn(&six_p, 0) - culture_cap).abs() < 1e-9);
    assert!(
        v2.no_city_limit_pay_floor(&six_p, 0).is_infinite(),
        "rival at 80% Culture closure shuts off late Settlers under v2"
    );
}

#[test]
fn v2_isolates_per_city_settler_multiplier_and_blocks_mediocre_production_value_sites() {
    let (mut game, capital, second) = two_idle_cities();
    game.game_speed = crate::setup::GameSpeed::Online;
    game.max_turns = 250;
    game.turn = 78;
    // Raise past Settler count so base Settler cost reflects mid-game expansion (~190 Online).
    game.players[0]
        .counters
        .insert("trained:settler".to_string(), 10);
    game.players[0]
        .explored
        .extend(game.map.tiles.keys().copied());
    install_ancestral_hall(&mut game, capital);
    garrison(&mut game);

    let v2 = armed_v2();
    let hall_floor = v2.no_city_limit_city_pay_floor(&game, 0, capital);
    let plain_floor = v2.no_city_limit_city_pay_floor(&game, 0, second);
    assert!(
        hall_floor.is_finite() && hall_floor < 105.0,
        "Ancestral Hall city still pays on good mid-game land: {hall_floor:.1}"
    );
    assert!(
        plain_floor > hall_floor + 25.0,
        "unboosted city faces a strictly steeper or infinite floor ({plain_floor:.1} vs {hall_floor:.1})"
    );

    // Under v1, `no_city_limit_city_pay_floor` leaks the cheapest city's floor to all cities.
    let v1 = armed();
    assert_eq!(
        v1.no_city_limit_city_pay_floor(&game, 0, capital),
        v1.no_city_limit_city_pay_floor(&game, 0, second)
    );

    // `production_value` past `plan.desired_cities`: even when a distant worth-110 site
    // near the Ancestral Hall city lifted `settlement_target`, an unboosted peripheral
    // city looking at a local mediocre site below its own pay floor scores -10_000.0.
    let mut plan = v2.assess(&game, 0);
    plan.desired_cities = 2;
    v2.no_city_limit_target.set(NoCityLimitTarget {
        turn: plan.assessed_turn,
        cities: 4,
        ..NoCityLimitTarget::default()
    });
    assert_eq!(v2.settlement_target(&plan), 4);
    let local_worth = v2
        .best_settle_site(&game, 0, game.cities[&second].pos, 11)
        .map(|(_, w)| w)
        .unwrap_or(0.0);
    // Advance turn if needed so `plain_floor > local_worth` while `hall_floor` stays finite.
    while v2.no_city_limit_city_pay_floor(&game, 0, second) <= local_worth {
        game.turn += 1;
        plan.assessed_turn = game.turn;
        v2.no_city_limit_target.set(NoCityLimitTarget {
            turn: game.turn,
            cities: 4,
            ..NoCityLimitTarget::default()
        });
    }
    let counts = v2.counts(&game, 0);
    let unboosted_score = v2.production_value(
        &game,
        0,
        second,
        &AdvancedAi::early_settler_item(),
        &plan,
        &counts,
    );
    assert_eq!(
        unboosted_score, -10_000.0,
        "unboosted city rejects local site worth {local_worth:.1} below its own pay floor"
    );
}

#[test]
fn v2_amenity_strain_taxes_zero_luxury_sites_and_waives_drag_for_new_unique_luxury() {
    let mut game = Game::new_full(2, 44, 28, 936_305, 250, 0, false);
    game.game_speed = crate::setup::GameSpeed::Online;
    let opener = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")
        .unwrap();
    game.apply(0, &Action::FoundCity { unit: opener }).unwrap();
    for uid in game.player_unit_ids(0) {
        game.remove_unit(uid);
    }
    game.players[0]
        .explored
        .extend(game.map.tiles.keys().copied());

    // Found 5 more cities (6 total) spaced apart and grow them to pop 7 with no
    // luxuries so the empire's Amenity margin is strained.
    let all_tiles: Vec<Pos> = game.map.tiles.keys().copied().collect();
    for &pos in &all_tiles {
        if game.player_city_ids(0).len() >= 6 {
            break;
        }
        if game.rules.is_water(&game.map.tiles[&pos])
            || !game.rules.is_passable(&game.map.tiles[&pos])
            || game
                .cities
                .values()
                .any(|city| game.wdist(city.pos, pos) < 4)
        {
            continue;
        }
        let uid = game.spawn_unit("settler", 0, pos);
        if game.apply(0, &Action::FoundCity { unit: uid }).is_err() {
            game.remove_unit(uid);
        }
    }
    assert_eq!(game.player_city_ids(0).len(), 6, "fixture: 6 owned cities");
    // Strip map luxuries first so cities have negative Amenity surplus.
    for pos in all_tiles.iter().copied() {
        let is_lux = game.map.tiles[&pos].resource.is_some_and(|res| {
            game.rules
                .resources
                .get_interned(res)
                .is_some_and(|spec| spec.class == "luxury")
        });
        if is_lux {
            game.map.tiles.get_mut(&pos).unwrap().resource = None;
        }
    }
    for cid in game.player_city_ids(0) {
        let city = game.cities.get_mut(&cid).unwrap();
        city.pop = 8;
        city.queue.clear();
    }
    game.board_written();
    assert!(
        AdvancedAi::no_city_limit_amenity_strained(&game, 0),
        "fixture: 6 large luxury-starved cities strain empire Amenities"
    );

    let capital = game.player_city_ids(0)[0];
    install_ancestral_hall(&mut game, capital);
    game.turn = 90;
    game.players[0]
        .counters
        .insert("trained:settler".to_string(), 6);

    let candidate = all_tiles
        .iter()
        .copied()
        .find(|pos| {
            !game.rules.is_water(&game.map.tiles[pos])
                && game.rules.is_passable(&game.map.tiles[pos])
                && game
                    .cities
                    .values()
                    .all(|city| game.wdist(city.pos, *pos) >= 5)
        })
        .expect("fixture: an open land site");

    let v2 = armed_v2();
    assert!(!AdvancedAi::no_city_limit_site_connects_new_luxury(
        &game, 0, candidate
    ));
    let zero_lux_floor = v2.no_city_limit_site_pay_floor_for_city(&game, 0, capital, candidate);
    let base_floor = v2.no_city_limit_city_pay_floor(&game, 0, capital);
    assert!(
        zero_lux_floor > base_floor + 15.0,
        "strained Amenity drag lifts required worth on 0-luxury site ({zero_lux_floor:.1} vs {base_floor:.1})"
    );

    // Place an unowned visible luxury (`silk`) inside the 2-tile ring of `candidate`:
    // the Amenity drag is waived and the floor drops back to `base_floor`.
    let ring_tile = game
        .wdisk(candidate, 2)
        .into_iter()
        .find(|pos| {
            !game.rules.is_water(&game.map.tiles[pos])
                && !game
                    .cities
                    .values()
                    .any(|city| city.owned_tiles.contains(pos))
        })
        .unwrap();
    game.map.tiles.get_mut(&ring_tile).unwrap().resource = Some(crate::name!("silk"));
    game.board_written();
    assert_eq!(game.resource_access_count(0, "silk"), 0);
    assert!(AdvancedAi::no_city_limit_site_connects_new_luxury(
        &game, 0, candidate
    ));
    let new_lux_floor = v2.no_city_limit_site_pay_floor_for_city(&game, 0, capital, candidate);
    assert!(
        (new_lux_floor - base_floor).abs() < 1e-9,
        "connecting a new unique luxury waives the Amenity drag ({new_lux_floor:.1} vs {base_floor:.1})"
    );
}

#[test]
fn v2_caps_parallel_width_pauses_in_recovery_and_protects_quarter_built_districts() {
    // 1. Width cap: <= 2 in peace without Ancestral Hall, 3 with Ancestral Hall,
    // 1 at war or below 4 cities or short of 1 soldier/city (never 6).
    let w = AdvancedAi::no_city_limit_2_width_for;
    assert_eq!(w(3, 6, false, true), 1, "below 4 cities stays 1-wide");
    assert_eq!(
        w(6, 5, false, true),
        1,
        "short of 1 soldier/city stays 1-wide"
    );
    assert_eq!(w(10, 15, true, true), 1, "active major war stays 1-wide");
    assert_eq!(
        w(10, 15, false, false),
        2,
        "peaceful without Hall caps at 2"
    );
    assert_eq!(w(16, 24, false, false), 2, "never widens to 6");
    assert_eq!(
        w(10, 15, false, true),
        3,
        "peaceful with Ancestral Hall caps at 3"
    );

    // 2. Recovery pause: unlike v1, v2 does not lift target or queue Settlers in Recovery.
    let (mut game, capital, second) = two_idle_cities();
    game.max_turns = 250;
    game.turn = 65;
    garrison(&mut game);
    let v2 = armed_v2();
    let mut recovery_plan = v2.assess(&game, 0);
    recovery_plan.strategy = GrandStrategy::Recovery;
    assert_eq!(
        v2.settlement_target(&recovery_plan),
        recovery_plan.desired_cities,
        "Recovery suppresses any v2 settlement_target lift"
    );
    let mut in_recovery = game.clone();
    v2.claim_holdable_land_settler(&mut in_recovery, 0, &recovery_plan);
    assert!(
        settlers_queued(&in_recovery).is_empty(),
        "v2 queues no Settlers during Recovery even with 1 soldier per city"
    );

    // 3. Queue protection: a city >25% through a District (e.g. 30% Campus,
    // which v1's 50% threshold and `holdable-land-outwaits-the-queue` would
    // displace) keeps its queue under v2, sending the claim to the idle city.
    let mut v2_outwait = armed_v2();
    v2_outwait.enable_holdable_land_outwaits_the_queue();
    v2_outwait.holdable_land_queue_wait.set(Some(1));
    let campus_pos = game
        .wdisk(game.cities[&capital].pos, 2)
        .into_iter()
        .find(|pos| {
            *pos != game.cities[&capital].pos
                && !game.rules.is_water(&game.map.tiles[pos])
                && game.rules.is_passable(&game.map.tiles[pos])
        })
        .unwrap();
    let campus_item = Item::District {
        district: crate::name!("campus"),
        pos: campus_pos,
    };
    // Give `second` a completed Campus so `capital`'s queued Campus is NOT protected
    // by the "first Campus" exemption in `holdable_land_may_displace` / `outwait`.
    crate::game::install_test_district(&mut game, second, "campus");
    let campus_cost = game.item_cost_for_city(0, capital, &campus_item);
    game.cities
        .get_mut(&capital)
        .unwrap()
        .queue
        .push(campus_item.clone());
    game.cities.get_mut(&capital).unwrap().production = 0.30 * campus_cost;
    assert!(
        AdvancedAi::no_city_limit_2_queue_protected(&game, 0, capital),
        "30%-built District is protected (> 25%)"
    );

    // Make `second` pop 1 so ONLY `capital` could train: v1 displaces the 30% Campus,
    // while v2 protects it!
    game.cities.get_mut(&second).unwrap().pop = 1;
    let peace_plan = v2_outwait.assess(&game, 0);
    let mut v2_board = game.clone();
    v2_outwait.claim_holdable_land_settler(&mut v2_board, 0, &peace_plan);
    assert_eq!(
        v2_board.cities[&capital].queue.first(),
        Some(&campus_item),
        "v2 refuses to interrupt a 30%-built District even after outwait"
    );

    let mut v1_outwait = armed();
    v1_outwait.enable_holdable_land_outwaits_the_queue();
    v1_outwait.holdable_land_queue_wait.set(Some(1));
    let v1_plan = v1_outwait.assess(&game, 0);
    let mut v1_board = game.clone();
    v1_outwait.claim_holdable_land_settler(&mut v1_board, 0, &v1_plan);
    assert_eq!(
        v1_board.cities[&capital].queue.first(),
        Some(&AdvancedAi::early_settler_item()),
        "control: v1 displaces the 30%-built District"
    );
}
