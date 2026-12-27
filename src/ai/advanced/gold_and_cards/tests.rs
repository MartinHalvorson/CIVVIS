use super::*;
use crate::game::{Action, Game};

fn board() -> (Game, u32) {
    let mut g = Game::new(2, 24, 16, 72, 250, 0);
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| g.units[uid].kind == "settler")
        .unwrap();
    g.current = 0;
    g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let city = g.player_city_ids(0)[0];
    (g, city)
}

fn settler() -> Item {
    Item::Unit {
        unit: crate::name!("settler"),
    }
}

fn monument() -> Item {
    Item::Building {
        building: crate::name!("monument"),
    }
}

#[test]
fn the_governor_leans_toward_the_boosted_item_and_only_upward() {
    let (mut g, city) = board();
    g.players[0].policies.insert(crate::name!("colonization"));
    let off = AdvancedAi::new();
    assert_eq!(
        off.card_boosted_value(&g, 0, city, &settler(), 100.0),
        100.0
    );
    let mut on = AdvancedAi::new();
    on.enable_build_what_cards_boost();
    assert!(
        (on.card_boosted_value(&g, 0, city, &settler(), 100.0) - 125.0).abs() < 1e-9,
        "half of a +50% card"
    );
    assert_eq!(
        on.card_boosted_value(&g, 0, city, &monument(), 100.0),
        100.0
    );
    assert_eq!(
        on.card_boosted_value(&g, 0, city, &settler(), -100.0),
        -100.0
    );
    assert_eq!(on.card_boosted_value(&g, 0, city, &settler(), 0.0), 0.0);
}

#[test]
fn native_emergency_v2_accepts_a_same_frame_host_hit_or_visible_legal_attacker() {
    let (mut g, city) = board();
    g.turn = 30;
    let city_pos = g.cities[&city].pos;
    {
        let state = g.cities.get_mut(&city).unwrap();
        state.buildings.push(crate::name!("walls"));
        state.wall_hp = 100;
        state.hp = 120;
        state.last_attacked = 29;
    }

    let mut on = AdvancedAi::new();
    on.enable_native_emergency_purchase_2();
    assert!(on.native_emergency_purchase_on());
    assert!(
        !on.native_city_emergency_2(&g, 0, city),
        "a recent scar without a current attacker is not an emergency"
    );
    assert!(on.native_emergency_item(&g, 0, city).is_none());

    g.cities.get_mut(&city).unwrap().last_attacked = g.turn;
    assert!(
        on.native_city_emergency_2(&g, 0, city),
        "a host-confirmed same-frame hit remains an emergency after the attacker leaves sight"
    );
    assert!(
        on.native_emergency_item(&g, 0, city).is_some(),
        "the direct host signal reaches the existing walls-or-defender choice"
    );
    g.cities.get_mut(&city).unwrap().last_attacked = 29;
    for unit in g.player_unit_ids(0) {
        g.remove_unit(unit);
    }

    let attack_tile = g
        .nbrs(city_pos)
        .into_iter()
        .find(|position| {
            g.city_at(*position).is_none()
                && g.unit_ids_at(*position).is_empty()
                && g.map
                    .get(*position)
                    .is_some_and(|tile| g.rules.is_passable(tile) && !g.rules.is_water(tile))
        })
        .expect("the city needs an accessible attack tile");
    g.at_war.insert((0, 1));
    let attacker = g.spawn_test_unit("warrior", 1, attack_tile);
    assert!(g.player_can_see(0, attack_tile), "the attacker is observed");
    assert!(
        g.attack_reach(attacker).contains(&city_pos),
        "the attacker can legally strike the City Center"
    );
    assert!(on.native_city_emergency_2(&g, 0, city));
    assert!(
        on.native_emergency_item(&g, 0, city).is_some(),
        "the corroborated signal reaches the existing walls-or-defender choice"
    );
    let plan = StrategicPlan {
        strategy: super::super::GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: Some(city),
        desired_cities: 1,
        assessed_turn: g.turn,
    };
    let mut purchase = g.clone();
    purchase.players[0].gold = 1_000.0;
    let before_purchase = purchase.players[0].gold;
    assert!(
        on.emergency_city_defense_purchase(&mut purchase, 0, &plan),
        "version two opens the existing emergency purchase path"
    );
    assert!(
        purchase.players[0].gold < before_purchase,
        "the corroborated emergency spends Gold on its local answer"
    );

    g.remove_unit(attacker);
    assert!(
        !on.native_city_emergency_2(&g, 0, city),
        "a departing attacker clears version two immediately"
    );

    let attacker = g.spawn_test_unit("warrior", 1, attack_tile);
    g.cities.get_mut(&city).unwrap().last_attacked = 28;
    assert!(
        !on.native_city_emergency_2(&g, 0, city),
        "even a current attacker cannot revive a two-turn-old scar"
    );
    assert!(g.attack_reach(attacker).contains(&city_pos));
}

#[test]
fn the_treasury_gene_ships_off_and_toggles() {
    let ai = AdvancedAi::new();
    assert!(!ai.treasury_at_work_2, "an opt-in ships off");
    assert!(!AdvancedAi::legacy().treasury_at_work_2);
    let mut ai = AdvancedAi::new();
    ai.enable_treasury_at_work_2();
    assert!(ai.treasury_at_work_2);
    ai.disable_treasury_at_work_2();
    assert!(!ai.treasury_at_work_2);
}

#[test]
fn the_working_reserve_is_a_defender_plus_ten_turns_of_deficit() {
    // Solvent: the defender alone, whatever the surplus.
    assert_eq!(working_treasury_reserve_from(120.0, 7.0), 120.0);
    assert_eq!(working_treasury_reserve_from(120.0, 0.0), 120.0);
    // Insolvent: ten turns of the deficit on top.
    assert_eq!(working_treasury_reserve_from(120.0, -8.0), 200.0);
}

#[test]
fn a_unit_purchase_must_keep_the_recurring_budget_at_or_above_zero() {
    assert!(unit_purchase_keeps_solvent(7.0, 1.0));
    assert!(unit_purchase_keeps_solvent(1.0, 1.0));
    assert!(!unit_purchase_keeps_solvent(0.0, 1.0));
    assert!(!unit_purchase_keeps_solvent(-3.0, 1.0));
    // Free upkeep is always solvent, however deep the deficit.
    assert!(unit_purchase_keeps_solvent(-30.0, 0.0));

    let (mut g, _city) = board();
    let archer = Item::Unit {
        unit: crate::name!("archer"),
    };
    let upkeep = g.rules.units["archer"].maintenance;
    assert!(upkeep > 0.0, "an Archer costs upkeep in the shipped rules");
    let monument = Item::Building {
        building: crate::name!("monument"),
    };
    // Off: never consulted.
    g.players[0].gold_per_turn = -30.0;
    assert!(AdvancedAi::new().treasury_purchase_stays_solvent(&g, 0, &archer));
    // On: the unit is declined at a deficit and allowed with the income
    // to carry it; a building is never a unit.
    let mut ai = AdvancedAi::new();
    ai.enable_treasury_at_work_2();
    assert!(!ai.treasury_purchase_stays_solvent(&g, 0, &archer));
    assert!(ai.treasury_purchase_stays_solvent(&g, 0, &monument));
    g.players[0].gold_per_turn = upkeep;
    assert!(ai.treasury_purchase_stays_solvent(&g, 0, &archer));
    g.players[0].gold_per_turn = upkeep - 0.5;
    assert!(!ai.treasury_purchase_stays_solvent(&g, 0, &archer));
}

#[test]
fn off_the_reserve_is_the_stock_value_and_on_it_is_a_defender() {
    let (g, _city) = board();
    let ai = AdvancedAi::new();
    assert_eq!(
        ai.working_treasury_reserve(&g, 0, 325.0),
        325.0,
        "off: untouched"
    );

    let mut ai = AdvancedAi::new();
    ai.enable_treasury_at_work_2();
    let reserve = ai.working_treasury_reserve(&g, 0, 325.0);
    // A fresh capital can build a Slinger, the ancient ranged unit, and
    // the reserve is exactly its Gold price: no city count anywhere.
    let slinger = Item::Unit {
        unit: crate::name!("slinger"),
    };
    assert!(g.can_produce(0, g.player_city_ids(0)[0], &slinger));
    let expected = g.item_cost_for(0, &slinger) * GOLD_PER_PRODUCTION;
    assert!(expected > 0.0);
    assert_eq!(
        reserve, expected,
        "one ranged defender, {reserve} vs {expected}"
    );
    assert!(reserve < 325.0, "far below the plan's 250 + 75 per city");
}

/// The price is searched among the units the empire has unlocked. It has to
/// be the one a search through every land unit in the rules finds.
#[test]
fn the_defender_price_is_the_one_a_search_of_every_unit_finds() {
    let (mut g, city) = board();
    let ai = AdvancedAi::new();
    let unfiltered = |g: &Game| {
        let mut defenders: Vec<(bool, f64, Item)> = g
            .rules
            .units
            .iter()
            .filter(|(_, spec)| {
                spec.class == "military" && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
            })
            .map(|(name, spec)| {
                let item = Item::Unit { unit: *name };
                let price = g.item_cost_for(0, &item) * GOLD_PER_PRODUCTION;
                (spec.has_ranged_attack(), price, item)
            })
            .collect();
        defenders.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.total_cmp(&a.1)));
        defenders
            .into_iter()
            .find(|(_, _, item)| g.can_produce(0, city, item))
            .map(|(_, price, _)| price)
    };
    let mut prices = std::collections::BTreeSet::new();
    let mut check = |g: &Game, after: Name| {
        let price = ai.emergency_defender_price(g, 0);
        assert_eq!(price, unfiltered(g), "after {after}");
        prices.insert(price.map(f64::to_bits));
    };
    let techs: Vec<Name> = g.rules.techs.keys().copied().collect();
    let civics: Vec<Name> = g.rules.civics.keys().copied().collect();
    for tech in techs {
        g.players[0].techs.insert(tech);
        check(&g, tech);
    }
    for civic in civics {
        g.players[0].civics.insert(civic);
        check(&g, civic);
    }
    assert!(
        prices.len() >= 3,
        "fixture: the dearest defender changes with what is known"
    );
}

#[test]
fn a_deficit_raises_the_working_reserve_by_ten_turns_of_it() {
    let (mut g, _city) = board();
    let mut ai = AdvancedAi::new();
    ai.enable_treasury_at_work_2();
    let solvent = ai.working_treasury_reserve(&g, 0, 325.0);
    g.players[0].gold_per_turn = -6.0;
    let insolvent = ai.working_treasury_reserve(&g, 0, 325.0);
    assert_eq!(insolvent, solvent + DEFICIT_COVER_TURNS * 6.0);
}

#[test]
fn without_a_city_the_reserve_is_the_scaled_fallback_defender() {
    let g = Game::new(2, 24, 16, 71, 250, 0);
    assert!(g.player_city_ids(0).is_empty());
    let mut ai = AdvancedAi::new();
    ai.enable_treasury_at_work_2();
    assert_eq!(
        ai.working_treasury_reserve(&g, 0, 325.0),
        g.game_speed.scale(FALLBACK_DEFENDER_PRICE)
    );
}

#[test]
fn version_two_buys_the_first_builder_then_a_monument_and_never_the_reserve() {
    let (mut g, city) = board();
    let mut ai = AdvancedAi::new();
    ai.enable_treasury_at_work_2();
    let builder = Item::Unit {
        unit: crate::name!("builder"),
    };
    // A building already in the queue is not for sale, and the fresh
    // capital is seeded with its Monument: clear both so the fixture
    // has one to want.
    let capital = g.cities.get_mut(&city).unwrap();
    capital.queue.clear();
    capital.buildings.retain(|building| building != "monument");
    let builder_price = g
        .unit_purchase_cost(0, city, "builder", "gold")
        .expect("a builder is buyable");
    let monument_price = g
        .building_purchase_cost(0, city, "monument", "gold")
        .expect("a monument is buyable");
    let reserve = 100.0;

    // Short of the reserve by one Gold: nothing is bought.
    g.players[0].gold = reserve + builder_price - 1.0;
    assert!(!ai.young_empire_purchase(&mut g, 0, reserve));
    assert_eq!(g.players[0].gold, reserve + builder_price - 1.0);

    // At the reserve: the empire's first Builder, one purchase a turn.
    g.players[0].gold = reserve + builder_price + monument_price;
    assert!(ai.young_empire_purchase(&mut g, 0, reserve));
    let builders = g
        .player_unit_ids(0)
        .into_iter()
        .filter(|uid| g.units[uid].kind == "builder")
        .count();
    assert_eq!(builders, 1, "one Builder bought");
    assert!(g.players[0].gold >= reserve, "the reserve is never spent");
    assert!(
        !g.cities[&city].buildings.iter().any(|b| b == "monument"),
        "one a turn"
    );

    // Next turn, with a Builder on the map, the Monument.
    assert!(ai.young_empire_purchase(&mut g, 0, reserve));
    assert!(g.cities[&city].buildings.iter().any(|b| b == "monument"));
    assert!(g.players[0].gold >= reserve);
    // Nothing under-bought remains: the ladder stands down.
    g.players[0].gold = 10_000.0;
    assert!(!ai.young_empire_purchase(&mut g, 0, reserve));
    let _ = builder;
}

/// The Voidsingers' cities have no Monument on offer: their Obelisk stands in its place.
#[test]
fn a_voidsinger_buys_the_obelisk_for_a_city_without_one() {
    let (mut g, city) = board();
    let mut ai = AdvancedAi::new();
    ai.enable_treasury_at_work_2();
    g.players[0].secret_society = Some("voidsingers".into());
    let capital = g.cities.get_mut(&city).unwrap();
    capital.queue.clear();
    capital.buildings.retain(|building| building != "monument");
    let has = |g: &Game, name: &str| g.cities[&city].buildings.iter().any(|b| b == name);
    g.players[0].gold = 10_000.0;
    assert!(ai.young_empire_purchase(&mut g, 0, 100.0), "the Builder");
    assert!(ai.young_empire_purchase(&mut g, 0, 100.0));
    assert!(has(&g, "old_god_obelisk") && !has(&g, "monument"));
    assert!(!ai.young_empire_purchase(&mut g, 0, 100.0));
    // A city that had its Monument before is not short of one.
    let capital = g.cities.get_mut(&city).unwrap();
    capital
        .buildings
        .retain(|building| building != "old_god_obelisk");
    capital.buildings.push(crate::name!("monument"));
    assert!(!ai.young_empire_purchase(&mut g, 0, 100.0));
}

#[test]
fn the_upgrade_floor_keeps_the_armys_bill_only_while_on() {
    assert_eq!(upgrade_floor_from(30.0, 0.0), 30.0);
    assert_eq!(upgrade_floor_from(30.0, 140.0), 210.0);
    assert_eq!(
        upgrade_floor_from(300.0, 140.0),
        300.0,
        "a larger floor stands"
    );
    let (mut g, _) = board();
    std::sync::Arc::make_mut(&mut g.host_maintenance).insert(
        0,
        crate::game::HostMaintenance {
            units: Some(140.0),
            buildings: None,
            districts: None,
        },
    );
    let mut ai = AdvancedAi::new();
    assert_eq!(
        ai.upgrade_treasury_floor(&g, 0, 30.0),
        30.0,
        "off by default"
    );
    ai.enable_upkeep_reserve();
    assert_eq!(ai.upgrade_treasury_floor(&g, 0, 30.0), 210.0);
    ai.disable_upkeep_reserve();
    assert_eq!(ai.upgrade_treasury_floor(&g, 0, 30.0), 30.0);
}

#[test]
fn surplus_gold_buys_housing_and_production_core_buys_granary_and_water_mill() {
    let (mut g, city) = board();
    g.players[0]
        .techs
        .extend([crate::name!("pottery"), crate::name!("wheel")]);
    let pos = g.cities[&city].pos;
    g.map.tiles.get_mut(&pos).unwrap().river_edges[0] = true;
    g.board_written();
    g.spawn_unit("builder", 0, pos);
    {
        let capital = g.cities.get_mut(&city).unwrap();
        capital.queue.clear();
        if !capital.buildings.contains(&crate::name!("monument")) {
            capital.buildings.push(crate::name!("monument"));
        }
        capital
            .buildings
            .retain(|b| b != "granary" && b != "water_mill");
    }
    let housing = g.city_housing(&g.cities[&city]);
    g.cities.get_mut(&city).unwrap().pop = housing.floor().max(2.0) as i32;
    g.players[0].gold = 5_000.0;
    let reserve = 100.0;

    let mut off = AdvancedAi::new();
    off.enable_treasury_at_work_2();
    assert!(!off.surplus_gold_buys_housing_and_production_core);
    let mut off_g = g.clone();
    assert!(
        !off.young_empire_purchase(&mut off_g, 0, reserve),
        "gene off stops after Builder and Monument"
    );

    let mut on = off.clone();
    on.enable_surplus_gold_buys_housing_and_production_core();
    assert!(
        on.young_empire_purchase(&mut g, 0, reserve),
        "gene on buys Granary for housing-bound city"
    );
    assert!(g.cities[&city].buildings.contains(&crate::name!("granary")));
    assert!(g.players[0].gold >= reserve);

    // Next turn, buys Water Mill in the river city.
    assert!(
        on.young_empire_purchase(&mut g, 0, reserve),
        "gene on buys Water Mill in river city"
    );
    assert!(g.cities[&city]
        .buildings
        .contains(&crate::name!("water_mill")));
    assert!(g.players[0].gold >= reserve);
    assert!(!AdvancedAi::legacy().surplus_gold_buys_housing_and_production_core);
}
