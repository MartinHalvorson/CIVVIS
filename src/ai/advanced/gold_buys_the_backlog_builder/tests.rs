use super::*;

/// One major at turn 60 with two populous cities working unimproved hills, a
/// bank of `gold`, Mining known, no units and no income.
fn backlog_empire(gold: f64) -> Option<(Game, u32, u32)> {
    let mut game = Game::new_full(1, 32, 20, 936_221, 200, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")?;
    game.apply(0, &Action::FoundCity { unit: settler }).ok()?;
    for uid in game.player_unit_ids(0) {
        game.remove_unit(uid);
    }
    let capital = game.player_city_ids(0)[0];
    let at = game.cities[&capital].pos;
    let second_pos = (at.0 + 5, at.1);
    {
        let tile = game.map.tiles.get_mut(&second_pos)?;
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
    }
    let second = game.place_city(0, second_pos, None);
    game.turn = 60;
    game.players[0].gold = gold;
    game.players[0].gold_per_turn = 0.0;
    game.players[0].techs.insert(crate::name!("mining"));
    for cid in [capital, second] {
        game.cities.get_mut(&cid).unwrap().pop = 5;
        let center = game.cities[&cid].pos;
        let owned: Vec<Pos> = game.cities[&cid].owned_tiles.to_vec();
        for position in owned {
            if position != center && game.map.tiles[&position].district.is_none() {
                let tile = game.map.tiles.get_mut(&position).unwrap();
                tile.terrain = crate::name!("grassland");
                tile.hills = true;
                tile.feature = None;
                tile.resource = None;
                tile.improvement = None;
            }
        }
    }
    Some((game, capital, second))
}

fn armed() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_gold_buys_the_backlog_builder();
    ai
}

fn builders(game: &Game) -> usize {
    game.player_unit_ids(0)
        .into_iter()
        .filter(|uid| game.units[uid].kind == "builder")
        .count()
}

fn fixture(gold: f64) -> (Game, u32, u32) {
    let Some(fixture) = backlog_empire(gold) else {
        panic!("fixture: a two-city empire");
    };
    let (game, capital, _) = &fixture;
    assert!(
        BasicAi::unimproved_worked_tiles(game, 0) >= 3,
        "fixture: the cities work unimproved hills ({})",
        BasicAi::unimproved_worked_tiles(game, 0)
    );
    assert!(
        game.unit_purchase_cost(0, *capital, "builder", "gold")
            .is_some(),
        "fixture: a Builder is for sale"
    );
    fixture
}

#[test]
fn off_the_backlog_buys_nothing() {
    let (game, _, _) = fixture(2_000.0);
    let stock = AdvancedAi::new();
    let mut off = game.clone();
    let plan = stock.assess(&off, 0);
    assert!(!stock.backlog_builder_purchase(&mut off, 0, &plan));
    assert_eq!(builders(&off), 0);
    assert_eq!(off.players[0].gold, game.players[0].gold);
}

#[test]
fn on_a_short_backlog_buys_one_builder_where_the_backlog_is() {
    let (game, capital, second) = fixture(2_000.0);
    let ai = armed();
    let mut on = game.clone();
    let plan = ai.assess(&on, 0);
    assert!(ai.backlog_builder_shortfall(&on, 0, &plan).is_some());
    assert!(ai.backlog_builder_purchase(&mut on, 0, &plan));
    assert_eq!(builders(&on), 1);
    assert!(on.players[0].gold < game.players[0].gold);
    let builder = on
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| on.units[uid].kind == "builder")
        .unwrap();
    let pos = on.units[&builder].pos;
    assert!(
        pos == on.cities[&capital].pos || pos == on.cities[&second].pos,
        "bought in one of our cities"
    );
    // Two cities ask for at most one Builder: the quota is met now.
    let plan = ai.assess(&on, 0);
    assert!(ai.backlog_builder_shortfall(&on, 0, &plan).is_none());
    assert!(!ai.backlog_builder_purchase(&mut on, 0, &plan));
    assert_eq!(builders(&on), 1);
}

#[test]
fn a_queued_builder_counts_and_an_empty_treasury_waits() {
    let (game, capital, _) = fixture(2_000.0);
    let ai = armed();
    let mut queued = game.clone();
    queued
        .apply(
            0,
            &Action::Produce {
                city: capital,
                item: Item::Unit {
                    unit: crate::name!("builder"),
                },
            },
        )
        .unwrap();
    let plan = ai.assess(&queued, 0);
    assert!(ai.backlog_builder_shortfall(&queued, 0, &plan).is_none());
    assert!(!ai.backlog_builder_purchase(&mut queued, 0, &plan));

    let (poor, _, _) = fixture(0.0);
    let mut poor = poor;
    let plan = ai.assess(&poor, 0);
    assert!(!ai.backlog_builder_purchase(&mut poor, 0, &plan));
    assert_eq!(builders(&poor), 0);
}

#[test]
fn the_window_closes_at_standard_turn_225() {
    let (mut game, _, _) = fixture(2_000.0);
    game.turn = game.standard_duration(BACKLOG_BUILDER_END_STANDARD);
    let ai = armed();
    let plan = ai.assess(&game, 0);
    assert!(ai.backlog_builder_shortfall(&game, 0, &plan).is_none());
}

fn enable_monumentality(game: &mut Game, faith: f64) {
    game.players[0].age = "golden".to_string();
    game.players[0]
        .dedications
        .insert("monumentality".to_string());
    game.players[0].faith = faith;
    game.players[0].civics.insert(crate::name!("foreign_trade"));
}

fn count_unit(game: &Game, kind: &str) -> usize {
    game.player_unit_ids(0)
        .into_iter()
        .filter(|uid| game.units[uid].kind == kind)
        .count()
}

#[test]
fn monumentality_buys_idle_trader_with_faith_before_gold_builder() {
    let (mut game, _, _) = fixture(2_000.0);
    enable_monumentality(&mut game, 500.0);
    assert!(
        game.trade_capacity(0) >= 1,
        "fixture: Foreign Trade opens a route"
    );
    let ai = armed();
    let plan = ai.assess(&game, 0);
    let gold_before = game.players[0].gold;
    let faith_before = game.players[0].faith;
    assert!(ai.monumentality_faith_purchase(&mut game, 0, &plan));
    assert_eq!(count_unit(&game, "trader"), 1);
    assert_eq!(game.players[0].gold, gold_before, "Gold stays untouched");
    assert!(game.players[0].faith < faith_before, "paid with Faith");
}

#[test]
fn monumentality_prefers_magnus_provision_city_for_faith_settler() {
    let (mut game, capital, second) = fixture(0.0);
    enable_monumentality(&mut game, 600.0);
    // Fill the single trade route slot with an existing Trader so Settler is next.
    let cap_pos = game.cities[&capital].pos;
    game.spawn_unit("trader", 0, cap_pos);
    // Give the capital more pop, but establish Magnus with Provision in `second`.
    game.cities.get_mut(&capital).unwrap().pop = 7;
    game.cities.get_mut(&second).unwrap().pop = 4;
    game.players[0].governor_roster.insert(
        "magnus".to_string(),
        crate::game::GovernorState {
            city: Some(second),
            assigned_turn: 0,
            disabled_until: 0,
            promotions: BTreeSet::from(["provision".to_string()]),
        },
    );
    game.players[0].governors.push(second);
    assert!(
        !game.settler_consumes_population(0, second),
        "fixture: Magnus Provision removes Settler population loss"
    );
    assert!(
        game.settler_consumes_population(0, capital),
        "fixture: capital without Provision would lose population"
    );

    let ai = armed();
    let mut plan = ai.assess(&game, 0);
    plan.desired_cities = 6;
    assert!(ai.monumentality_faith_purchase(&mut game, 0, &plan));
    assert_eq!(count_unit(&game, "settler"), 1);
    assert_eq!(
        game.cities[&second].pop, 4,
        "Magnus Provision city bought the Settler with zero population loss"
    );
    assert_eq!(game.cities[&capital].pop, 7);
}

#[test]
fn monumentality_prefers_liang_city_for_faith_builder() {
    let (mut game, capital, second) = fixture(0.0);
    enable_monumentality(&mut game, 500.0);
    let cap_pos = game.cities[&capital].pos;
    game.spawn_unit("trader", 0, cap_pos);
    game.players[0].governor_roster.insert(
        "liang".to_string(),
        crate::game::GovernorState {
            city: Some(second),
            assigned_turn: 0,
            disabled_until: 0,
            promotions: BTreeSet::new(),
        },
    );
    game.players[0].governors.push(second);
    assert!(
        game.governor_effect(0, second, crate::name!("builder_charges")) > 0.0,
        "fixture: Liang grants extra Builder charges"
    );

    let ai = armed();
    let mut plan = ai.assess(&game, 0);
    // City target already satisfied -> skips Settler and buys Builder.
    plan.desired_cities = 2;
    let base_charges = game.builder_charges(0);
    assert!(ai.monumentality_faith_purchase(&mut game, 0, &plan));
    assert_eq!(count_unit(&game, "builder"), 1);
    let builder = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "builder")
        .unwrap();
    assert!(
        game.units[&builder].charges > base_charges,
        "Builder bought in Liang's city receives extra charge"
    );
}

#[test]
fn monumentality_respects_normal_age_religion_reserve_and_legacy() {
    // 1. Normal age with Monumentality does not unlock Faith purchases.
    let (mut normal, _, _) = fixture(0.0);
    enable_monumentality(&mut normal, 600.0);
    normal.players[0].age = "normal".to_string();
    let ai = armed();
    let plan = ai.assess(&normal, 0);
    assert!(!ai.monumentality_faith_purchase(&mut normal, 0, &plan));

    // 2. Founded Religion seat preserves its 300-Faith reserve.
    let (mut founded, _, _) = fixture(0.0);
    enable_monumentality(&mut founded, 250.0);
    founded.players[0].religion = Some("Own Faith".to_string());
    let mut rel_ai = AdvancedAi::targeting(VictoryTarget::Religion);
    rel_ai.enable_gold_buys_the_backlog_builder();
    let rel_plan = rel_ai.assess(&founded, 0);
    assert!(
        !rel_ai.monumentality_faith_purchase(&mut founded, 0, &rel_plan),
        "founded Religion seat keeps its Faith reserve"
    );

    // 3. AdvancedAi::legacy() stays completely untouched.
    let (mut leg_game, _, _) = fixture(0.0);
    enable_monumentality(&mut leg_game, 600.0);
    let legacy = AdvancedAi::legacy();
    let leg_plan = legacy.assess(&leg_game, 0);
    assert!(!legacy.monumentality_faith_purchase(&mut leg_game, 0, &leg_plan));
}

#[test]
fn gold_buys_late_and_charged_builders_lifts_cutoff_policy_block_and_prefers_liang() {
    let (mut game, _, second) = fixture(2_000.0);
    // Past standard turn 225, with Public Works slotted (+30% prod, +2 charges)
    // and Liang established in `second`.
    game.turn = game.standard_duration(BACKLOG_BUILDER_END_STANDARD) + 5;
    game.players[0]
        .policies
        .insert(crate::name!("public_works"));
    game.players[0].governor_roster.insert(
        "liang".to_string(),
        crate::game::GovernorState {
            city: Some(second),
            assigned_turn: 0,
            disabled_until: 0,
            promotions: BTreeSet::new(),
        },
    );
    game.players[0].governors.push(second);
    let base_charges = game.builder_charges(0);

    let off = armed();
    assert!(!off.gold_buys_late_and_charged_builders);
    let mut off_g = game.clone();
    let plan = off.assess(&off_g, 0);
    assert!(off.backlog_builder_shortfall(&off_g, 0, &plan).is_none());
    assert!(!off.backlog_builder_purchase(&mut off_g, 0, &plan));
    assert_eq!(builders(&off_g), 0);

    let mut on = armed();
    on.enable_gold_buys_late_and_charged_builders();
    let mut on_g = game.clone();
    let plan = on.assess(&on_g, 0);
    assert!(on.backlog_builder_shortfall(&on_g, 0, &plan).is_some());
    assert!(on.backlog_builder_purchase(&mut on_g, 0, &plan));
    assert_eq!(builders(&on_g), 1);
    let uid = on_g
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| on_g.units[uid].kind == "builder")
        .unwrap();
    assert_eq!(
        on_g.units[&uid].pos, on_g.cities[&second].pos,
        "gene on buys the late Gold Builder in Liang's city even under Public Works"
    );
    assert!(on_g.units[&uid].charges > base_charges);

    assert!(!AdvancedAi::legacy().gold_buys_late_and_charged_builders);
}
