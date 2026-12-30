use super::*;
use crate::ai::commercial_hub::tests::emperor_empire;
use crate::game::install_test_district;

fn plan() -> StrategicPlan {
    StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: 70,
    }
}

/// A seat on `target` past its opening book with the city target met, the
/// gene on or off.
fn controller(target: VictoryTarget, gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(target);
    ai.base.book_pos = 4;
    ai.base.w.city_target = 6.0;
    if gene {
        ai.enable_trade_district_follows_the_campus();
    }
    ai
}

fn unit(kind: &str) -> Item {
    Item::Unit {
        unit: Name::new(kind),
    }
}

fn building(kind: &str) -> Item {
    Item::Building {
        building: Name::new(kind),
    }
}

/// The six-city shape at turn 70 Online (every city four citizens, a Campus
/// and its Library, Currency in hand), at peace, every queue holding `head`
/// with nothing invested.
fn empire(tag: &str, head: &Item) -> (Game, Vec<u32>) {
    let (mut game, ranked) = emperor_empire(tag, 96_309);
    for cid in &ranked {
        game.cities.get_mut(cid).unwrap().queue = vec![head.clone()];
    }
    (game, ranked)
}

fn heads(game: &Game, ranked: &[u32]) -> Vec<Option<Item>> {
    ranked
        .iter()
        .map(|cid| game.cities[cid].queue.first().cloned())
        .collect()
}

fn trade_districts(game: &Game, heads: &[Option<Item>]) -> Vec<usize> {
    (0..heads.len())
        .filter(|rank| {
            heads[*rank]
                .as_ref()
                .is_some_and(|item| AdvancedAi::is_trade_district(game, item))
        })
        .collect()
}

#[test]
fn trade_district_follows_the_campus_is_an_opt_in_off_in_both_controllers() {
    crate::ai::advanced::test_support::opt_in_off_in_both_controllers(
        "trade-district-follows-the-campus",
        |ai| ai.trade_district_follows_the_campus,
    );
}

#[test]
fn a_native_trade_floor_leaves_a_short_first_campus_to_an_earning_rear_city() {
    let mut g = Game::new_full(2, 34, 20, 96_301, 250, 0, false);
    for id in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(id);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.hills = true;
        tile.feature = None;
    }
    let capital = g.found_city_for(0, (5, 5), None);
    let rear = g.found_city_for(0, (10, 5), None);
    g.found_city_for(0, (15, 5), None);
    let rival = g.found_city_for(1, (25, 12), None);
    g.spawn_test_unit("settler", 0, (5, 5));
    for cid in g.player_city_ids(0) {
        let city = g.cities.get_mut(&cid).unwrap();
        city.pop = 4;
        city.buildings.push(crate::name!("granary"));
    }
    g.difficulty = "deity".into();
    g.game_speed = crate::setup::GameSpeed::Online;
    g.map_script = crate::setup::MapScript::Pangaea;
    g.victory_conditions = crate::game::VictoryConditions::parse("domination,score").unwrap();
    g.host_observed = std::sync::Arc::new(g.map.tiles.keys().copied().collect());
    g.turn = 58;
    g.players[0].met.insert(1);
    g.players[1].met.insert(0);
    g.players[0].gold_per_turn = 14.0;
    g.players[0].techs.extend([
        crate::name!("pottery"),
        crate::name!("writing"),
        crate::name!("currency"),
    ]);
    g.routes.push(crate::game::TradeRoute {
        origin: capital,
        dest: rival,
        owner: 0,
        ends: 75,
    });
    std::sync::Arc::make_mut(&mut g.observed_yield_adjustments).insert(
        1,
        crate::rules::Yields {
            science: 75.0,
            ..Default::default()
        },
    );
    for cid in g.player_city_ids(0) {
        std::sync::Arc::make_mut(&mut g.host_buildable).insert(cid, Default::default());
    }
    let center = g.cities[&rear].pos;
    for district in [crate::name!("commercial_hub"), crate::name!("campus")] {
        let item = Item::District {
            district,
            pos: center,
        };
        std::sync::Arc::make_mut(&mut g.host_buildable)
            .get_mut(&rear)
            .unwrap()
            .insert(
                Game::production_block_key(&item),
                crate::game::HostMenuEntry {
                    cost: Some(60.0),
                    turns: Some(7.0),
                },
            );
    }
    let mut ai = controller(VictoryTarget::Domination, false);
    ai.enable_trade_district_before_the_library();
    let plan = StrategicPlan {
        strategy: GrandStrategy::Expansion,
        assessed_turn: 58,
        ..plan()
    };
    let (trade, _, eta) = ai
        .trade_claim_item(&g, 0, rear, &plan)
        .expect("stock trade-floor claim");
    let campus =
        BasicAi::first_campus_item_with_budget(&g, 0, rear, 8.0).expect("host Campus offer");
    assert_eq!(
        ai.native_first_campus_ahead_of_trade_floor(&g, 0, rear, &plan, &trade, eta),
        Some((campus.clone(), 7.0))
    );
    let mut chosen = g.clone();
    ai.claim_trade_district(&mut chosen, 0, &plan);
    assert_eq!(chosen.cities[&rear].queue.first(), Some(&campus));

    let mut without_route = g.clone();
    without_route.routes.clear();
    ai.claim_trade_district(&mut without_route, 0, &plan);
    assert_eq!(without_route.cities[&rear].queue.first(), Some(&trade));
    g.players[0].gold_per_turn = -1.0;
    assert!(ai
        .native_first_campus_ahead_of_trade_floor(&g, 0, rear, &plan, &trade, eta)
        .is_none());
}

/// One Commercial Hub a turn goes ahead of a soldier in training at peace,
/// the soonest done first; the claimed Hub holds, and the other cities keep
/// their soldier until their own turn.
#[test]
fn one_trade_district_a_turn_goes_ahead_of_a_soldier_at_peace() {
    let soldier = unit("crossbowman");
    let (mut game, ranked) = empire("TRADEDISTRICTFIRST", &soldier);
    let ai = controller(VictoryTarget::Science, true);
    ai.claim_trade_district(&mut game, 0, &plan());
    let after = heads(&game, &ranked);
    assert_eq!(
        trade_districts(&game, &after),
        vec![0],
        "the most productive city claims first: {after:?}"
    );
    assert!(
        ai.trade_district_claim_holds(&game, 0, ranked[0], &plan(), after[0].as_ref().unwrap()),
        "the claimed district holds"
    );
    assert!(
        !ai.trade_district_claim_holds(&game, 0, ranked[1], &plan(), &soldier),
        "a soldier is not the claim"
    );
    ai.claim_trade_district(&mut game, 0, &plan());
    let after = heads(&game, &ranked);
    assert_eq!(
        trade_districts(&game, &after),
        vec![0, 1],
        "a second turn claims the second: {after:?}"
    );
    for (rank, head) in after.iter().enumerate().skip(2) {
        assert_eq!(head.as_ref(), Some(&soldier), "rank {rank}");
    }
}

/// A standing Commercial Hub claims its Market and a standing Harbor its
/// Lighthouse, both in the same turn and ahead of a University; a city that
/// already holds a Market claims nothing more.
#[test]
fn a_standing_district_claims_its_trade_building_past_a_university() {
    let university = building("university");
    let (mut game, ranked) = empire("TRADEBUILDING", &university);
    game.players[0]
        .techs
        .insert(Name::new("celestial_navigation"));
    install_test_district(&mut game, ranked[1], "commercial_hub");
    install_test_district(&mut game, ranked[2], "harbor");
    install_test_district(&mut game, ranked[3], "commercial_hub");
    game.cities
        .get_mut(&ranked[3])
        .unwrap()
        .buildings
        .push(Name::new("market"));
    let ai = controller(VictoryTarget::Diplomacy, true);
    ai.claim_trade_district(&mut game, 0, &plan());
    let after = heads(&game, &ranked);
    assert_eq!(after[1], Some(building("market")), "{after:?}");
    assert_eq!(after[2], Some(building("lighthouse")), "{after:?}");
    assert_eq!(after[3], Some(university.clone()), "{after:?}");
    assert!(ai.trade_district_claim_holds(&game, 0, ranked[1], &plan(), &building("market")));
    // The district claim does not pass a University: only the building does.
    for rank in [0, 4, 5] {
        assert_eq!(after[rank], Some(university.clone()), "rank {rank}");
    }
}

/// The second slot is the trade district's: an Industrial Zone nothing is
/// invested in gives way to the Hub; a Settler, a Builder, a Granary and a
/// Library keep their queue.
#[test]
fn an_unstarted_industrial_zone_waits_and_the_kept_heads_keep() {
    let (mut game, ranked) = empire("TRADEPASSES", &unit("settler"));
    game.players[0].techs.insert(Name::new("apprenticeship"));
    let zone_site = game
        .district_sites(ranked[5], Name::new("industrial_zone"))
        .into_iter()
        .next()
        .expect("an Industrial Zone site");
    let zone = Item::District {
        district: Name::new("industrial_zone"),
        pos: zone_site,
    };
    game.cities.get_mut(&ranked[5]).unwrap().queue = vec![zone.clone()];
    game.cities.get_mut(&ranked[1]).unwrap().queue = vec![unit("builder")];
    game.cities.get_mut(&ranked[2]).unwrap().queue = vec![building("granary")];
    game.cities.get_mut(&ranked[3]).unwrap().queue = vec![building("library")];
    let before = heads(&game, &ranked);
    let ai = controller(VictoryTarget::Science, true);
    for _ in 0..3 {
        ai.claim_trade_district(&mut game, 0, &plan());
    }
    let after = heads(&game, &ranked);
    assert_eq!(trade_districts(&game, &after), vec![5], "{after:?}");
    assert_ne!(after[5], Some(zone), "the Industrial Zone gives way");
    assert_eq!(after[..5], before[..5], "the kept heads keep their queue");
}

/// A city without its Library, a threatened city and a city attacked this
/// turn claim nothing; an idle queue is claimed like a soldier's.
#[test]
fn the_library_comes_first_and_a_threatened_city_keeps_its_queue() {
    let soldier = unit("crossbowman");
    let (mut game, ranked) = empire("TRADECALM", &soldier);
    let ai = controller(VictoryTarget::Science, true);
    // The cities of this board that can place a Hub in time.
    let open: Vec<usize> = (0..ranked.len())
        .filter(|rank| {
            ai.trade_claim_item(&game, 0, ranked[*rank], &plan())
                .is_some()
        })
        .collect();
    assert!(open.len() >= 5, "five cities can place a Hub: {open:?}");
    let (no_library, threatened, attacked, idle) = (open[0], open[1], open[2], open[3]);
    game.cities
        .get_mut(&ranked[no_library])
        .unwrap()
        .buildings
        .retain(|built| *built != "library");
    game.cities
        .get_mut(&ranked[attacked])
        .unwrap()
        .last_attacked = game.turn;
    game.cities.get_mut(&ranked[idle]).unwrap().queue.clear();
    let mut plan = plan();
    plan.threatened_city = Some(ranked[threatened]);
    let named = ai.trade_claim_item(&game, 0, ranked[idle], &plan);
    assert!(
        named
            .as_ref()
            .is_some_and(|(item, kind, _)| *kind == TradeClaim::District
                && AdvancedAi::is_trade_district(&game, item)),
        "the idle city names its district: {named:?}"
    );
    assert!(
        !ai.base.settler_due(&game, 0, ranked[idle], ranked.len(), 0),
        "no Settler is due at the city target"
    );
    for _ in 0..6 {
        ai.claim_trade_district(&mut game, 0, &plan);
    }
    let after = heads(&game, &ranked);
    assert_eq!(
        trade_districts(&game, &after),
        open[3..].to_vec(),
        "the calm cities with a Library claim, the idle one too: {after:?}"
    );
}

/// The gates: off, and on a Domination, Score, Culture or Religion seat,
/// nothing moves and nothing holds.
#[test]
fn the_gene_and_the_seat_gate_every_claim() {
    let soldier = unit("crossbowman");
    let (mut game, ranked) = empire("TRADEGATES", &soldier);
    install_test_district(&mut game, ranked[1], "commercial_hub");
    let before = heads(&game, &ranked);
    let market = building("market");
    let off = controller(VictoryTarget::Science, false);
    let mut board = game.clone();
    off.claim_trade_district(&mut board, 0, &plan());
    assert_eq!(heads(&board, &ranked), before, "off");
    assert!(!off.trade_district_claim_holds(&game, 0, ranked[1], &plan(), &market));
    for target in [
        VictoryTarget::Domination,
        VictoryTarget::Score,
        VictoryTarget::Culture,
        VictoryTarget::Religion,
    ] {
        let ai = controller(target, true);
        let mut board = game.clone();
        ai.claim_trade_district(&mut board, 0, &plan());
        assert_eq!(heads(&board, &ranked), before, "{target:?}");
        assert!(!ai.trade_district_claim_holds(&game, 0, ranked[1], &plan(), &market));
    }
    for target in [VictoryTarget::Science, VictoryTarget::Diplomacy] {
        let ai = controller(target, true);
        let mut board = game.clone();
        ai.claim_trade_district(&mut board, 0, &plan());
        let after = heads(&board, &ranked);
        assert_eq!(after[1], Some(market.clone()), "{target:?}: {after:?}");
        assert_eq!(trade_districts(&board, &after).len(), 1, "{target:?}");
    }
}

// ---- `culture-trade-district-follows-the-theater` ----

/// A Culture seat past its opening book, `culture-trade-district-follows-the-theater`
/// on or off (`trade-district-follows-the-campus` off).
fn culture_controller(gene: bool) -> AdvancedAi {
    let mut ai = controller(VictoryTarget::Culture, false);
    if gene {
        ai.enable_culture_trade_district_follows_the_theater();
    }
    ai
}

/// `empire` grown to seven citizens (three district slots, housing to
/// spare), with Drama and Poetry and Humanism known, a Theater Square in the
/// cities ranked `theaters` and its Amphitheater in those ranked
/// `amphitheaters`.
fn culture_empire(
    tag: &str,
    head: &Item,
    theaters: &[usize],
    amphitheaters: &[usize],
) -> (Game, Vec<u32>) {
    let (mut game, ranked) = empire(tag, head);
    for cid in &ranked {
        game.cities.get_mut(cid).unwrap().pop = 7;
        let adjustments = std::sync::Arc::make_mut(&mut game.observed_city_housing_adjustments);
        adjustments.remove(cid);
        let housing = game.city_housing(&game.cities[cid]);
        std::sync::Arc::make_mut(&mut game.observed_city_housing_adjustments)
            .insert(*cid, 12.0 - housing);
    }
    for civic in ["drama_poetry", "humanism"] {
        game.players[0].civics.insert(Name::new(civic));
    }
    for rank in theaters {
        install_test_district(&mut game, ranked[*rank], "theater_square");
    }
    for rank in amphitheaters {
        game.cities
            .get_mut(&ranked[*rank])
            .unwrap()
            .buildings
            .push(Name::new("amphitheater"));
    }
    (game, ranked)
}

#[test]
fn culture_trade_district_follows_the_theater_is_an_opt_in_off_in_both_controllers() {
    crate::ai::advanced::test_support::opt_in_off_in_both_controllers(
        "culture-trade-district-follows-the-theater",
        |ai| ai.culture_trade_district_follows_the_theater,
    );
}

/// On a Culture seat the Theater Square and its Amphitheater open the
/// district claim: a city with a Theater Square but no Amphitheater, and a
/// city with a Campus and its Library but no Theater Square, claim nothing.
#[test]
fn a_culture_seat_claims_its_trade_district_after_the_amphitheater() {
    let soldier = unit("crossbowman");
    let (mut game, ranked) =
        culture_empire("CULTURETRADEDISTRICT", &soldier, &[0, 1, 2, 3], &[0, 1, 2]);
    let ai = culture_controller(true);
    let open: Vec<usize> = (0..ranked.len())
        .filter(|rank| {
            ai.trade_claim_item(&game, 0, ranked[*rank], &plan())
                .is_some()
        })
        .collect();
    assert!(
        open.len() >= 2,
        "Amphitheater cities can place a Hub: {open:?}"
    );
    assert!(
        open.iter().all(|rank| *rank <= 2),
        "only the Amphitheater cities name a district: {open:?}"
    );
    for _ in 0..6 {
        ai.claim_trade_district(&mut game, 0, &plan());
    }
    let after = heads(&game, &ranked);
    assert_eq!(trade_districts(&game, &after), open, "{after:?}");
    for (rank, head) in after.iter().enumerate().skip(3) {
        assert_eq!(head.as_ref(), Some(&soldier), "rank {rank}");
    }
}

/// A Culture seat's Market passes a University but never a Theater
/// building or an unstarted Theater Square, nor a Builder; the Science
/// seat's gene, on the same board, passes all three Theater heads as
/// before.
#[test]
fn a_culture_seats_market_never_passes_a_theater_head() {
    let (mut game, ranked) =
        culture_empire("CULTURETRADEMARKET", &building("university"), &[1, 2], &[2]);
    // A Theater Square head nothing is invested in (its plot does not
    // matter to the queue rules).
    let theater = Item::District {
        district: Name::new("theater_square"),
        pos: game.cities[&ranked[3]].pos,
    };
    for cid in &ranked[..5] {
        install_test_district(&mut game, *cid, "commercial_hub");
    }
    game.cities.get_mut(&ranked[1]).unwrap().queue = vec![building("amphitheater")];
    game.cities.get_mut(&ranked[2]).unwrap().queue = vec![building("art_museum")];
    game.cities.get_mut(&ranked[3]).unwrap().queue = vec![theater.clone()];
    game.cities.get_mut(&ranked[4]).unwrap().queue = vec![unit("builder")];
    // Exercise the Culture veto independently of the one-turn protection
    // shared by both lanes. Even a discounted Theater must take two turns.
    std::sync::Arc::make_mut(&mut game.observed_city_yield_adjustments).remove(&ranked[3]);
    let cost = game.item_cost_for_city(0, ranked[3], &theater);
    assert!(cost > game.city_yields(ranked[3]).production);
    let before = heads(&game, &ranked);

    let mut board = game.clone();
    culture_controller(true).claim_trade_district(&mut board, 0, &plan());
    let after = heads(&board, &ranked);
    assert_eq!(after[0], Some(building("market")), "{after:?}");
    assert_eq!(
        after[1..5],
        before[1..5],
        "Theater heads and the Builder keep"
    );

    let mut board = game.clone();
    controller(VictoryTarget::Science, true).claim_trade_district(&mut board, 0, &plan());
    let after = heads(&board, &ranked);
    for (rank, head) in after.iter().enumerate().take(4) {
        assert_eq!(
            *head,
            Some(building("market")),
            "Science rank {rank}: {after:?}"
        );
    }
    assert_eq!(after[4], before[4], "the Builder keeps");

    let bonus = cost - game.city_yields(ranked[3]).production + 1.0;
    std::sync::Arc::make_mut(&mut game.observed_city_yield_adjustments)
        .entry(ranked[3])
        .or_default()
        .production = bonus;
    assert!(cost <= game.city_yields(ranked[3]).production);
    controller(VictoryTarget::Science, true).claim_trade_district(&mut game, 0, &plan());
    assert_eq!(heads(&game, &ranked)[3], Some(theater));
}

/// An idle Culture city that can build its Museum leaves its queue to the
/// routine pick; one whose next Theater building is out of reach claims
/// its Market.
#[test]
fn an_idle_culture_city_leaves_its_museum_first() {
    let soldier = unit("crossbowman");
    let (mut game, ranked) = culture_empire("CULTURETRADEIDLE", &soldier, &[0, 1], &[0, 1]);
    for cid in &ranked[..2] {
        install_test_district(&mut game, *cid, "commercial_hub");
        game.cities.get_mut(cid).unwrap().queue.clear();
    }
    game.cities
        .get_mut(&ranked[1])
        .unwrap()
        .buildings
        .push(Name::new("art_museum"));
    let ai = culture_controller(true);
    assert!(ai
        .culture_theater_building_next(&game, 0, ranked[0])
        .is_some());
    assert!(ai
        .culture_theater_building_next(&game, 0, ranked[1])
        .is_none());
    ai.claim_trade_district(&mut game, 0, &plan());
    let after = heads(&game, &ranked);
    assert_eq!(after[0], None, "the Museum city stays idle: {after:?}");
    assert_eq!(after[1], Some(building("market")), "{after:?}");
}

/// The Culture gene opens the Culture seat alone: off, nothing moves; on a
/// Science, Diplomatic or other seat it claims nothing, and with both genes
/// on a Science seat plays exactly as with the Science gene alone.
#[test]
fn the_culture_gene_gates_its_own_seat() {
    let soldier = unit("crossbowman");
    let (mut game, ranked) = culture_empire("CULTURETRADEGATES", &soldier, &[0, 1], &[0, 1]);
    install_test_district(&mut game, ranked[2], "commercial_hub");
    let before = heads(&game, &ranked);
    let market = building("market");
    let mut board = game.clone();
    let off = culture_controller(false);
    off.claim_trade_district(&mut board, 0, &plan());
    assert_eq!(heads(&board, &ranked), before, "off");
    assert!(!off.trade_district_claim_holds(&game, 0, ranked[2], &plan(), &market));
    for target in [
        VictoryTarget::Science,
        VictoryTarget::Diplomacy,
        VictoryTarget::Domination,
        VictoryTarget::Score,
        VictoryTarget::Religion,
    ] {
        let mut ai = controller(target, false);
        ai.enable_culture_trade_district_follows_the_theater();
        let mut board = game.clone();
        ai.claim_trade_district(&mut board, 0, &plan());
        assert_eq!(heads(&board, &ranked), before, "{target:?}");
    }
    let on = culture_controller(true);
    let mut board = game.clone();
    on.claim_trade_district(&mut board, 0, &plan());
    assert_eq!(heads(&board, &ranked)[2], Some(market.clone()));
    assert!(on.trade_district_claim_holds(&board, 0, ranked[2], &plan(), &market));
    for target in [VictoryTarget::Science, VictoryTarget::Diplomacy] {
        let science = controller(target, true);
        let mut both = controller(target, true);
        both.enable_culture_trade_district_follows_the_theater();
        let (mut alone, mut together) = (game.clone(), game.clone());
        for _ in 0..3 {
            science.claim_trade_district(&mut alone, 0, &plan());
            both.claim_trade_district(&mut together, 0, &plan());
        }
        assert_eq!(
            heads(&together, &ranked),
            heads(&alone, &ranked),
            "{target:?}"
        );
    }
}

// ---- `trade-district-before-the-library` ----

/// A seat on `target` with `trade-district-before-the-library` alone.
fn floor_controller(target: VictoryTarget) -> AdvancedAi {
    let mut ai = controller(target, false);
    ai.enable_trade_district_before_the_library();
    ai
}

#[test]
fn trade_district_before_the_library_is_an_opt_in_off_in_both_controllers() {
    crate::ai::advanced::test_support::opt_in_off_in_both_controllers(
        "trade-district-before-the-library",
        |ai| ai.trade_district_before_the_library,
    );
}

#[test]
fn trade_floor_counts_each_city_once_and_rereads_queues_and_foundations() {
    let (mut game, ranked) = empire("TRADEFLOORQUEUES", &unit("crossbowman"));
    let ai = floor_controller(VictoryTarget::Religion);
    let sites = [ranked[0], ranked[1]].map(|cid| {
        let city = &game.cities[&cid];
        city.owned_tiles
            .iter()
            .copied()
            .find(|pos| *pos != city.pos && game.map.get(*pos).unwrap().district.is_none())
            .unwrap()
    });
    let hub = crate::name!("commercial_hub");
    game.cities
        .get_mut(&ranked[0])
        .unwrap()
        .queue
        .push(Item::District {
            district: hub,
            pos: sites[0],
        });
    let set_foundation = |game: &mut Game, index: usize, district: Option<Name>| {
        let tile = game.map.tiles.get_mut(&sites[index]).unwrap();
        tile.district_foundation = district.map(|district| crate::world::DistrictFoundation {
            district,
            cost: 100.0,
        });
    };
    set_foundation(&mut game, 0, Some(hub));
    assert!(ai.trade_floor_open(&game, 0), "one city in both sources");
    set_foundation(&mut game, 1, Some(crate::name!("harbor")));
    assert!(!ai.trade_floor_open(&game, 0), "a second city has a Harbor");
    set_foundation(&mut game, 0, None);
    assert!(
        !ai.trade_floor_open(&game, 0),
        "Hub behind the unit still counts"
    );
    game.cities.get_mut(&ranked[0]).unwrap().queue.pop();
    assert!(ai.trade_floor_open(&game, 0), "queued Hub removed");
    set_foundation(&mut game, 0, Some(hub));
    assert!(
        !ai.trade_floor_open(&game, 0),
        "Hub foundation alone counts"
    );
    set_foundation(&mut game, 1, Some(crate::name!("encampment")));
    assert!(ai.trade_floor_open(&game, 0), "unrelated foundation");
}

/// No city holds its Library. Off, and with the Science gene alone, nothing
/// moves. With the gene a Religion seat claims one Hub or Harbor a turn up
/// to the floor (two for six cities) and then stops, and the claimed
/// districts hold once the floor has closed.
#[test]
fn the_trade_floor_claims_before_the_library_on_any_seat() {
    let soldier = unit("crossbowman");
    let (mut game, ranked) = empire("TRADEFLOOR", &soldier);
    for cid in &ranked {
        game.cities
            .get_mut(cid)
            .unwrap()
            .buildings
            .retain(|built| *built != "library");
    }
    let before = heads(&game, &ranked);
    for (label, ai) in [
        ("off", controller(VictoryTarget::Religion, false)),
        ("science gene", controller(VictoryTarget::Science, true)),
    ] {
        let mut board = game.clone();
        for _ in 0..3 {
            ai.claim_trade_district(&mut board, 0, &plan());
        }
        assert_eq!(heads(&board, &ranked), before, "{label}");
        assert!(!ai.trade_floor_open(&game, 0), "{label}");
    }
    let ai = floor_controller(VictoryTarget::Religion);
    assert!(ai.trade_floor_open(&game, 0));
    ai.claim_trade_district(&mut game, 0, &plan());
    assert_eq!(
        trade_districts(&game, &heads(&game, &ranked)).len(),
        1,
        "one district a turn"
    );
    for _ in 0..3 {
        ai.claim_trade_district(&mut game, 0, &plan());
    }
    let after = heads(&game, &ranked);
    let claimed = trade_districts(&game, &after);
    assert_eq!(
        claimed.len(),
        ranked.len() / TRADE_FLOOR_CITIES_PER_DISTRICT,
        "the floor's districts and no more: {after:?}"
    );
    assert!(!ai.trade_floor_open(&game, 0));
    for rank in &claimed {
        assert!(
            ai.trade_district_claim_holds(
                &game,
                0,
                ranked[*rank],
                &plan(),
                after[*rank].as_ref().unwrap()
            ),
            "rank {rank}: the claimed district holds once the floor closes"
        );
    }
    for rank in (0..ranked.len()).filter(|rank| !claimed.contains(rank)) {
        assert_eq!(after[rank].as_ref(), Some(&soldier), "rank {rank}");
    }
}

/// With the floor met, a Religion seat's standing Hubs claim their Markets
/// and no further district is claimed.
#[test]
fn a_religion_seats_standing_hub_claims_its_market_above_the_floor() {
    let soldier = unit("crossbowman");
    let (mut game, ranked) = empire("TRADEFLOORMARKET", &soldier);
    install_test_district(&mut game, ranked[1], "commercial_hub");
    install_test_district(&mut game, ranked[2], "commercial_hub");
    let ai = floor_controller(VictoryTarget::Religion);
    assert!(!ai.trade_floor_open(&game, 0));
    ai.claim_trade_district(&mut game, 0, &plan());
    let after = heads(&game, &ranked);
    assert_eq!(after[1], Some(building("market")), "{after:?}");
    assert_eq!(after[2], Some(building("market")), "{after:?}");
    for rank in [0, 3, 4, 5] {
        assert_eq!(
            after[rank].as_ref(),
            Some(&soldier),
            "rank {rank}: {after:?}"
        );
    }
}

/// Append a living major rival and open war with seat 0 on the 1-major fixture.
fn add_wartime_major(game: &mut Game) -> usize {
    let rival = game.players.len();
    let mut player = game.players[0].clone();
    player.id = rival;
    player.alive = true;
    player.is_minor = false;
    player.is_barbarian = false;
    player.met.clear();
    player.met.insert(0);
    game.players.push(player);
    game.players[0].met.insert(rival);
    game.at_war.insert((0, rival));
    game.at_war.insert((rival, 0));
    assert!(game.at_war_with_a_major(0));
    rival
}

/// During a major war, a calm rear city with a standing Commercial Hub claims
/// its Market on an idle queue, while a front city with a visible enemy within
/// six tiles, a city training a soldier, or a city building a Workshop keeps
/// its queue.
#[test]
fn safe_rear_city_claims_market_and_trade_floor_at_war_while_front_and_soldiers_hold() {
    let soldier = unit("crossbowman");
    let (mut game, ranked) = empire("TRADEWAR", &soldier);
    let rival = add_wartime_major(&mut game);

    let front_idx = 0;
    let front_pos = game.cities[&ranked[front_idx]].pos;
    let enemy_pos = game
        .nbrs(front_pos)
        .into_iter()
        .find(|pos| !game.rules.is_water(&game.map.tiles[pos]))
        .expect("land tile beside front city");
    game.spawn_test_unit("knight", rival, enemy_pos);

    let rear_indices: Vec<usize> = (1..ranked.len())
        .filter(|&idx| game.wdist(enemy_pos, game.cities[&ranked[idx]].pos) > 6)
        .collect();
    assert!(
        rear_indices.len() >= 3,
        "fixture: at least three cities beyond 6 tiles of the front enemy"
    );
    let (rear_idle, rear_soldier, rear_workshop) =
        (rear_indices[0], rear_indices[1], rear_indices[2]);

    for idx in [front_idx, rear_idle, rear_soldier, rear_workshop] {
        install_test_district(&mut game, ranked[idx], "commercial_hub");
    }
    install_test_district(&mut game, ranked[rear_workshop], "industrial_zone");
    game.players[0].techs.insert(Name::new("apprenticeship"));

    game.cities
        .get_mut(&ranked[front_idx])
        .unwrap()
        .queue
        .clear();
    game.cities
        .get_mut(&ranked[rear_idle])
        .unwrap()
        .queue
        .clear();
    game.cities.get_mut(&ranked[rear_soldier]).unwrap().queue = vec![soldier.clone()];
    game.cities.get_mut(&ranked[rear_workshop]).unwrap().queue = vec![building("workshop")];

    let ai = floor_controller(VictoryTarget::Science);
    ai.claim_trade_district(&mut game, 0, &plan());
    let after = heads(&game, &ranked);
    assert_eq!(
        after[front_idx], None,
        "front city with visible enemy does not claim"
    );
    assert_eq!(
        after[rear_idle],
        Some(building("market")),
        "safe rear idle city claims its Market at war"
    );
    assert!(
        ai.trade_district_claim_holds(&game, 0, ranked[rear_idle], &plan(), &building("market")),
        "claimed wartime Market holds against governor rescoring"
    );
    assert_eq!(
        after[rear_soldier],
        Some(soldier.clone()),
        "military unit training keeps its queue during war"
    );
    assert_eq!(
        after[rear_workshop],
        Some(building("workshop")),
        "Workshop keeps its queue during war"
    );
}

/// During a major war with `trade-district-before-the-library` below the trade
/// floor, an idle safe rear city claims a Commercial Hub when no city is
/// threatened, and stands down once any city is threatened.
#[test]
fn wartime_trade_floor_district_requires_unthreatened_empire_and_safe_rear() {
    let soldier = unit("crossbowman");
    let (mut game, ranked) = empire("TRADEWARFLOOR", &soldier);
    let _rival = add_wartime_major(&mut game);

    let ai = floor_controller(VictoryTarget::Religion);
    assert!(ai.trade_floor_open(&game, 0));
    let rear_idx = (1..ranked.len())
        .find(|&idx| {
            ai.trade_claim_item(&game, 0, ranked[idx], &plan())
                .is_some()
        })
        .expect("at least one rear city can place a trade district within 20 turns");
    game.cities
        .get_mut(&ranked[rear_idx])
        .unwrap()
        .queue
        .clear();

    // When a frontier city is threatened, no new wartime trade district starts.
    let mut threatened_plan = plan();
    threatened_plan.threatened_city = Some(ranked[0]);
    let mut blocked = game.clone();
    ai.claim_trade_district(&mut blocked, 0, &threatened_plan);
    assert_eq!(
        heads(&blocked, &ranked)[rear_idx],
        None,
        "threatened empire holds new wartime trade district claims"
    );

    // With no threatened city, the safe rear idle city claims the floor Hub.
    ai.claim_trade_district(&mut game, 0, &plan());
    assert!(
        heads(&game, &ranked)[rear_idx]
            .as_ref()
            .is_some_and(|item| AdvancedAi::is_trade_district(&game, item)),
        "unthreatened empire's safe rear city starts its trade-floor Hub at war"
    );
}

#[test]
fn trade_district_claim_spares_near_done_head_and_keeps_frozen_parity() {
    let soldier = unit("crossbowman");
    let (mut game, ranked) = empire("TRADENEARDONE", &soldier);
    game.players[0].civ = "Gran Colombia".into();
    game.players[0].techs.insert(Name::new("machinery"));
    let city = ranked[1];
    install_test_district(&mut game, city, "commercial_hub");
    game.board_written();
    assert!(
        game.can_produce(0, city, &soldier),
        "fixture: Crossbowman is producible"
    );
    let cost = game.item_cost_for_city(0, city, &soldier);
    let prod = game.city_yields(city).production.max(1.0);
    // ~1.5 turns left: > 1 turn (so trade_claim_may_pass passes), <= 2 turns
    // (so near-done-work-finishes restores it).
    game.cities.get_mut(&city).unwrap().production = (cost - 1.5 * prod).max(1.0);

    let mut ai = floor_controller(VictoryTarget::Science);
    ai.enable_near_done_work_finishes();
    let p = plan();
    assert!(
        ai.near_done_head_holds(&game, 0, city, &p, &soldier),
        "fixture: near-done Crossbowman is held by near-done-work-finishes"
    );

    let mut live = game.clone();
    ai.claim_trade_district(&mut live, 0, &p);
    assert_eq!(
        heads(&live, &ranked)[1],
        Some(soldier),
        "trade district claim spares near-done invested head for planning seats"
    );

    let mut frozen = ai;
    frozen.set_rival_rules_frozen();
    frozen.claim_trade_district(&mut game, 0, &p);
    assert_eq!(
        heads(&game, &ranked)[1],
        Some(building("market")),
        "frozen rival chair preserves pre-fix Market claim"
    );
}

#[test]
fn large_nobarb_opens_adaptive_trade_anchor_and_half_city_trade_floor() {
    let soldier = unit("crossbowman");
    let (mut game, ranked) = empire("TRADELARGENOBARB", &soldier);
    while game
        .players
        .iter()
        .filter(|p| p.alive && p.is_major())
        .count()
        < 6
    {
        let id = game.players.len();
        let mut rival = game.players[0].clone();
        rival.id = id;
        rival.alive = true;
        rival.is_minor = false;
        rival.is_barbarian = false;
        rival.met.clear();
        game.players.push(rival);
    }
    game.barb_pid = None;
    game.map.width = 74;

    // 1. Adaptive (`civvis`, victory_target == None) seat gets SCIENCE_TRADE_ANCHOR
    //    on large No-Barbarians boards while Barbarian and frozen rivals keep None.
    let mut adaptive = AdvancedAi::new();
    adaptive.enable_trade_district_follows_the_campus();
    assert_eq!(
        adaptive.trade_claim_anchor(&game),
        Some(SCIENCE_TRADE_ANCHOR)
    );
    let mut barb_game = game.clone();
    barb_game.barb_pid = Some(99);
    assert_eq!(adaptive.trade_claim_anchor(&barb_game), None);
    let mut frozen = adaptive.clone();
    frozen.set_rival_rules_frozen();
    assert_eq!(frozen.trade_claim_anchor(&game), None);

    // 2. With 6 cities and 2 standing Commercial Hubs, the legacy cities/3 floor
    //    is closed (2/2), while large No-Barbarians lifts the floor to cities/2 (3).
    install_test_district(&mut game, ranked[0], "commercial_hub");
    install_test_district(&mut game, ranked[1], "commercial_hub");
    let floor_ai = floor_controller(VictoryTarget::Religion);
    assert!(
        floor_ai.trade_floor_open(&game, 0),
        "6 cities with 2 Hubs still opens the 3-Hub large No-Barbarians trade floor"
    );
    let mut barb_floor = game.clone();
    barb_floor.barb_pid = Some(99);
    assert!(
        !floor_ai.trade_floor_open(&barb_floor, 0),
        "Barbarian board keeps legacy cities/3 trade floor"
    );
    let mut frozen_floor = floor_ai.clone();
    frozen_floor.set_rival_rules_frozen();
    assert!(
        !frozen_floor.trade_floor_open(&game, 0),
        "frozen rival keeps legacy cities/3 trade floor"
    );
    install_test_district(&mut game, ranked[2], "commercial_hub");
    assert!(
        !floor_ai.trade_floor_open(&game, 0),
        "floor closes cleanly at 3/6 Hubs"
    );
}
