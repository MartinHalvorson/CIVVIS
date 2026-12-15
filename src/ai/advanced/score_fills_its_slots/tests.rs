use super::*;

#[cfg(any())]
fn score_seat_fills_its_district_slots_is_opt_in() {
    assert!(!AdvancedAi::new().score_seat_fills_its_district_slots);
    let mut ai = AdvancedAi::targeting(VictoryTarget::Score);
    assert!(!ai.score_fills_its_slots());
    ai.enable_score_seat_fills_its_district_slots();
    assert!(ai.score_fills_its_slots());
    let mut other = AdvancedAi::targeting(VictoryTarget::Science);
    other.enable_score_seat_fills_its_district_slots();
    assert!(!other.score_fills_its_slots(), "only a Score seat");
}

/// One city of seven citizens with an empty queue, every unit removed, the
/// technologies and civics of the claim's districts known, on the claim's
/// opening turn.
fn open_city() -> (Game, u32) {
    open_city_with(1)
}

fn open_city_with(majors: usize) -> (Game, u32) {
    let mut game = Game::new_full(majors, 32, 20, 936_221, 200, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")
        .expect("the player opens with a settler");
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    for uid in game.player_unit_ids(0) {
        game.remove_unit(uid);
    }
    for tech in [
        "pottery",
        "writing",
        "bronze_working",
        "currency",
        "apprenticeship",
        "celestial_navigation",
    ] {
        game.players[0].techs.insert(Name::new(tech));
    }
    for civic in ["drama_and_poetry", "games_and_recreation"] {
        game.players[0].civics.insert(Name::new(civic));
    }
    let city = game.player_city_ids(0)[0];
    let home = game.cities.get_mut(&city).unwrap();
    home.pop = 7;
    home.queue.clear();
    game.turn = game.standard_duration(SCORE_SLOT_START_STANDARD);
    (game, city)
}

fn seat(gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Score);
    if gene {
        ai.enable_score_seat_fills_its_district_slots();
    }
    ai
}

fn head(game: &mut Game, cid: u32, item: Item) {
    let city = game.cities.get_mut(&cid).unwrap();
    city.queue.clear();
    city.production = 0.0;
    city.queue.push(item);
}

fn building(name: &str) -> Item {
    Item::Building {
        building: Name::new(name),
    }
}

fn heads_a_slot_district(game: &Game, cid: u32) -> bool {
    matches!(
        game.cities[&cid].queue.first(),
        Some(Item::District { district, .. })
            if SCORE_SLOT_FAMILIES.contains(&game.district_family(*district).as_str())
    )
}

/// An idle city with a free slot takes the cheapest district it can place;
/// off, on another target, before the opening turn and in a small city
/// nothing moves.
#[cfg(any())]
fn an_idle_city_fills_its_free_slot() {
    let (game, city) = open_city();
    let ai = seat(true);
    let plan = ai.assess(&game, 0);
    let (offer, cost) = ai
        .score_slot_item(&game, 0, city, &plan)
        .expect("fixture: the city can place a district");
    assert!(cost > 0.0);

    let stock = seat(false);
    let mut off = game.clone();
    stock.claim_score_slots(&mut off, 0, &plan);
    assert!(off.cities[&city].queue.is_empty(), "off, nothing moves");

    let mut science = AdvancedAi::targeting(VictoryTarget::Science);
    science.enable_score_seat_fills_its_district_slots();
    let mut elsewhere = game.clone();
    science.claim_score_slots(&mut elsewhere, 0, &plan);
    assert!(
        elsewhere.cities[&city].queue.is_empty(),
        "only a Score seat"
    );

    let mut early = game.clone();
    early.turn -= 1;
    ai.claim_score_slots(&mut early, 0, &plan);
    assert!(early.cities[&city].queue.is_empty(), "not before its turn");

    let mut small = game.clone();
    small.cities.get_mut(&city).unwrap().pop = SCORE_SLOT_MIN_POP - 1;
    ai.claim_score_slots(&mut small, 0, &plan);
    assert!(small.cities[&city].queue.is_empty(), "not a small city");

    let mut on = game.clone();
    ai.claim_score_slots(&mut on, 0, &plan);
    assert_eq!(on.cities[&city].queue.first(), Some(&offer));
    assert!(heads_a_slot_district(&on, city));
    // No offer is cheaper by more than the slack.
    for family in SCORE_SLOT_FAMILIES {
        if let Some(item) =
            BasicAi::first_district_item_with_budget(&game, 0, city, family, f64::INFINITY)
        {
            assert!(cost <= SCORE_SLOT_COST_SLACK * game.item_cost_for_city(0, city, &item));
        }
    }
    // A second pass queues no second district while one is in the queue.
    let before = on.cities[&city].queue.clone();
    ai.claim_score_slots(&mut on, 0, &plan);
    assert_eq!(on.cities[&city].queue, before);
}

/// A building gives way only when it is not Walls or a wonder, at most a
/// quarter paid, and costs at least as much as the district.
#[cfg(any())]
fn what_waits_for_the_district() {
    let (mut game, city) = open_city();
    let university = building("university");
    let granary = building("granary");
    let dear = game.item_cost_for_city(0, city, &university);
    let cheap = game.item_cost_for_city(0, city, &granary);
    assert!(
        cheap < dear,
        "fixture: a Granary costs less than a University"
    );
    let between = 0.5 * (cheap + dear);

    head(&mut game, city, university.clone());
    assert!(AdvancedAi::score_slot_may_defer(
        &game,
        0,
        city,
        &university,
        between
    ));
    game.cities.get_mut(&city).unwrap().production = 0.5 * dear;
    assert!(
        !AdvancedAi::score_slot_may_defer(&game, 0, city, &university, between),
        "a building half paid finishes"
    );

    head(&mut game, city, granary.clone());
    assert!(
        !AdvancedAi::score_slot_may_defer(&game, 0, city, &granary, between),
        "a cheaper building keeps its queue"
    );
    let walls = building("walls");
    head(&mut game, city, walls.clone());
    assert!(!AdvancedAi::score_slot_may_defer(
        &game, 0, city, &walls, 1.0
    ));
    for unit in ["settler", "builder", "warrior"] {
        let item = Item::Unit {
            unit: Name::new(unit),
        };
        head(&mut game, city, item.clone());
        assert!(
            !AdvancedAi::score_slot_may_defer(&game, 0, city, &item, 1.0),
            "{unit} keeps its queue"
        );
    }
}

/// The claim takes a University's queue and leaves a struck city and a city
/// that already queues a district alone.
#[cfg(any())]
fn the_claim_reads_the_head_and_the_city() {
    let (game, city) = open_city();
    let ai = seat(true);
    let plan = ai.assess(&game, 0);
    let (offer, cost) = ai.score_slot_item(&game, 0, city, &plan).unwrap();

    let university = building("university");
    let mut taken = game.clone();
    head(&mut taken, city, university.clone());
    let displaced = game.item_cost_for_city(0, city, &university) >= cost;
    ai.claim_score_slots(&mut taken, 0, &plan);
    assert_eq!(
        heads_a_slot_district(&taken, city),
        displaced,
        "a University gives way exactly when it costs at least the district"
    );

    let mut struck = game.clone();
    struck.cities.get_mut(&city).unwrap().last_attacked = struck.turn - 1;
    assert!(ai.score_slot_item(&struck, 0, city, &plan).is_none());

    let mut queued = game.clone();
    let behind = queued.cities.get_mut(&city).unwrap();
    behind.queue.push(building("granary"));
    behind.queue.push(offer);
    assert!(
        ai.score_slot_item(&queued, 0, city, &plan).is_none(),
        "one district in the queue at a time"
    );
}

fn duel() -> (Game, u32, AdvancedAi, StrategicPlan) {
    let (mut g, city) = open_city_with(2);
    g.victory_conditions = crate::game::VictoryConditions::parse("domination,score").unwrap();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.enable_score_seat_fills_its_district_slots();
    let mut plan = ai.assess(&g, 0);
    plan.strategy = GrandStrategy::Conquest;
    plan.threatened_city = None;
    plan.rush = false;
    (g, city, ai, plan)
}

#[cfg(any())]
fn a_peaceful_duel_prefers_industry_then_a_campus_in_an_idle_city() {
    let (mut g, city, ai, plan) = duel();
    let choice = |g: &Game| {
        let (Item::District { district, .. }, _) = ai.score_slot_item(g, 0, city, &plan)? else {
            return None;
        };
        Some(g.district_family(district))
    };
    assert_eq!(choice(&g), Some(Name::new("industrial_zone")));
    g.players[0].techs.remove(&Name::new("apprenticeship"));
    assert_eq!(choice(&g), Some(Name::new("campus")));
    ai.claim_score_slots(&mut g, 0, &plan);
    assert!(heads_a_slot_district(&g, city));
    assert_eq!(ai.victory_target, Some(VictoryTarget::Domination));
    let university = building("university");
    head(&mut g, city, university.clone());
    assert_eq!(choice(&g), None);
    ai.claim_score_slots(&mut g, 0, &plan);
    assert_eq!(g.cities[&city].queue, [university]);
    g.cities.get_mut(&city).unwrap().queue.clear();
    g.players[0].techs.remove(&Name::new("writing"));
    assert_eq!(choice(&g), None, "leave the slot for the campaign");
}

#[cfg(any())]
fn the_duel_claim_needs_the_gene_the_two_victories_and_one_opponent() {
    let (mut g, _, mut ai, plan) = duel();
    assert!(ai.can_fill_slots(&g, 0, &plan));
    let mut larger = open_city_with(3).0;
    larger.victory_conditions = g.victory_conditions;
    larger.players[2].alive = false;
    assert!(!ai.can_fill_slots(&larger, 0, &plan));
    let rules = g.victory_conditions;
    for mask in [
        "score",
        "domination",
        "domination,score,science",
        "domination,score,culture",
        "domination,score,religious",
        "domination,score,diplomatic",
    ] {
        g.victory_conditions = crate::game::VictoryConditions::parse(mask).unwrap();
        assert!(!ai.can_fill_slots(&g, 0, &plan), "{mask}");
    }
    g.victory_conditions = rules;
    ai.disable_score_seat_fills_its_district_slots();
    assert!(!ai.can_fill_slots(&g, 0, &plan));
}

#[cfg(any())]
fn the_duel_economy_yields_to_the_campaign_and_recovery() {
    let (mut game, city, mut ai, mut plan) = duel();
    assert!(ai.can_fill_slots(&game, 0, &plan));
    plan.rush = true;
    assert!(!ai.can_fill_slots(&game, 0, &plan));
    plan.rush = false;
    plan.strategy = GrandStrategy::Recovery;
    assert!(!ai.can_fill_slots(&game, 0, &plan));
    plan.strategy = GrandStrategy::Conquest;
    plan.threatened_city = Some(city);
    assert!(ai.score_slot_item(&game, 0, city, &plan).is_none());
    plan.threatened_city = None;
    ai.forced_target_player = Some(1);
    assert!(!ai.can_fill_slots(&game, 0, &plan));
    ai.forced_target_player = None;
    ai.war_plan = Some(WarPlan {
        target_player: 1,
        objective_city: 1,
        breakthrough_tech: Name::new("engineering"),
        assault_unit: Name::new("catapult"),
        predecessor: None,
        breach_unit: None,
        estimated_research_turns: 4,
        estimated_production_turns: 3,
        estimated_upgrade_gold: 0.0,
        estimated_march_turns: 2,
        phase: WarPhase::Research,
        appointed_turn: game.turn,
        tech_turn: None,
        declared_turn: None,
        last_reviewed_turn: game.turn,
        recovery_assessments: 0,
    });
    assert!(ai.can_fill_slots(&game, 0, &plan));
    ai.war_plan.as_mut().unwrap().phase = WarPhase::Mobilize;
    assert!(!ai.can_fill_slots(&game, 0, &plan));
    ai.war_plan = None;
    game.at_war.insert((0, 1));
    assert!(!ai.can_fill_slots(&game, 0, &plan));
}
