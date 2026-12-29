//! Faith-purchased religious units adopt their city's majority religion —
//! the stock rule that lets civilizations without a founded religion field
//! Missionaries of an adopted faith.
use super::{Action, Game, Pos};
use crate::name::Name;

mod league;

fn founded_two_cities() -> (Game, u32) {
    let mut game = Game::new_full(2, 30, 18, 4_242, 200, 0, false);
    for pid in 0..2 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        game.current = pid;
        game.apply(pid, &Action::FoundCity { unit: settler })
            .unwrap();
    }
    game.current = 0;
    let city = game.player_city_ids(0)[0];
    (game, city)
}

fn enable_faith_purchase(game: &mut Game, city: u32) -> Pos {
    let pos = game.cities[&city].pos;
    let site = game
        .wdisk(pos, 2)
        .into_iter()
        .find(|p| {
            game.wdist(*p, pos) == 2 && game.map.get(*p).is_some_and(|t| t.district.is_none())
        })
        .expect("open tile for holy site");
    let tile = game.map.tiles.get_mut(&site).unwrap();
    tile.district = Some(crate::name!("holy_site"));
    tile.owner_city = Some(city);
    tile.terrain = crate::name!("grassland");
    tile.feature = None;
    let c = game.cities.get_mut(&city).unwrap();
    c.districts.insert(crate::name!("holy_site"), site);
    c.buildings.push(crate::name!("shrine"));
    game.players[0].techs.insert(crate::name!("astrology"));
    game.players[0].faith = 1_000.0;
    site
}

#[cfg(any())]
fn religious_purchases_use_holy_site_then_center_with_source_city_bonuses() {
    for district in ["holy_site", "lavra"] {
        let (mut game, city) = founded_two_cities();
        let site = enable_faith_purchase(&mut game, city);
        let center = game.cities[&city].pos;
        game.map.tiles.get_mut(&site).unwrap().district = Some(Name::new(district));
        let c = game.cities.get_mut(&city).unwrap();
        c.districts.clear();
        c.districts.insert(Name::new(district), site);
        c.buildings.push(crate::name!("mosque"));
        c.pressure.insert("Adopted Faith".to_string(), 1_000.0);
        game.players[1].religion = Some("Adopted Faith".to_string());
        // A friendly military unit can share the religious unit's district.
        game.spawn_unit("warrior", 0, site);
        for expected in [site, center] {
            let before = game.player_unit_ids(0);
            game.apply(
                0,
                &Action::Buy {
                    city,
                    unit: crate::name!("missionary"),
                    formation: 0,
                    currency: "faith".to_string(),
                },
            )
            .expect("religious purchase");
            let uid = game
                .player_unit_ids(0)
                .into_iter()
                .find(|uid| !before.contains(uid))
                .unwrap();
            let purchased = &game.units[&uid];
            assert_eq!(purchased.pos, expected, "{district} placement");
            assert_eq!(purchased.religion.as_deref(), Some("Adopted Faith"));
            assert_eq!(
                purchased.charges,
                game.rules.units["missionary"].charges + 1
            );
        }
    }
}

#[cfg(any())]
fn purchased_missionary_adopts_the_city_majority_religion() {
    let (mut game, city) = founded_two_cities();
    enable_faith_purchase(&mut game, city);
    // Player 1 founded "Foreign Faith"; player 0 founded nothing, but their
    // city has been converted to the rival majority's sibling faith.
    game.players[1].religion = Some("Adopted Faith".to_string());
    game.cities
        .get_mut(&city)
        .unwrap()
        .pressure
        .insert("Adopted Faith".to_string(), 1_000.0);
    assert_eq!(
        game.city_religion(&game.cities[&city]),
        Some("Adopted Faith")
    );

    game.apply(
        0,
        &Action::Buy {
            city,
            unit: crate::name!("missionary"),
            formation: 0,
            currency: "faith".to_string(),
        },
    )
    .expect("faith purchase in a majority-religion city");
    let missionary = game
        .units
        .values()
        .find(|unit| unit.owner == 0 && unit.kind == "missionary")
        .expect("missionary spawned");
    assert_eq!(missionary.religion.as_deref(), Some("Adopted Faith"));
}

#[cfg(any())]
fn founder_purchase_still_prefers_the_city_majority() {
    let (mut game, city) = founded_two_cities();
    enable_faith_purchase(&mut game, city);
    // A founder buying in a converted city gets the city's faith, not their
    // own — matching the stock behavior and keeping the AI guard (never buy
    // in a converted city) meaningful.
    game.players[0].religion = Some("Home Faith".to_string());
    game.players[1].religion = Some("Rival Faith".to_string());
    game.cities
        .get_mut(&city)
        .unwrap()
        .pressure
        .insert("Rival Faith".to_string(), 1_000.0);

    game.apply(
        0,
        &Action::Buy {
            city,
            unit: crate::name!("missionary"),
            formation: 0,
            currency: "faith".to_string(),
        },
    )
    .expect("faith purchase");
    let missionary = game
        .units
        .values()
        .find(|unit| unit.owner == 0 && unit.kind == "missionary")
        .expect("missionary spawned");
    assert_eq!(missionary.religion.as_deref(), Some("Rival Faith"));
}

#[cfg(any())]
fn warrior_monks_require_the_belief_and_temple_and_use_faith() {
    let (mut game, city) = founded_two_cities();
    enable_faith_purchase(&mut game, city);
    game.players[0].religion = Some("Home Faith".to_string());
    game.players[0].religion_beliefs = vec!["warrior_monks".into()];
    game.cities
        .get_mut(&city)
        .unwrap()
        .pressure
        .insert("Home Faith".to_string(), 1_000.0);
    game.cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .push(crate::name!("temple"));

    for uid in game
        .player_unit_ids(0)
        .into_iter()
        .filter(|uid| game.units[uid].kind == "warrior")
        .collect::<Vec<_>>()
    {
        game.remove_unit(uid);
    }

    assert_eq!(game.rules.units["warrior_monk"].cost, 100.0);
    assert_eq!(
        game.unit_purchase_cost(0, city, "warrior_monk", "faith"),
        Some(200.0)
    );
    assert_eq!(
        game.unit_purchase_cost(0, city, "warrior_monk", "gold"),
        None
    );

    game.players[0].religion_beliefs.clear();
    assert_eq!(
        game.unit_purchase_cost(0, city, "warrior_monk", "faith"),
        None
    );
    game.players[0].religion_beliefs = vec!["warrior_monks".into()];
    game.cities.get_mut(&city).unwrap().buildings.clear();
    assert_eq!(
        game.unit_purchase_cost(0, city, "warrior_monk", "faith"),
        None
    );
    game.cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .push(crate::name!("temple"));

    game.apply(
        0,
        &Action::Buy {
            city,
            unit: crate::name!("warrior_monk"),
            formation: 0,
            currency: "faith".to_string(),
        },
    )
    .expect("faith purchase");
    let monk = game
        .units
        .values()
        .find(|unit| unit.owner == 0 && unit.kind == "warrior_monk")
        .expect("Warrior Monk spawned");
    assert_eq!(monk.religion.as_deref(), Some("Home Faith"));
    assert_eq!(game.players[0].faith, 800.0);
}

#[cfg(any())]
fn religious_units_scale_per_copy_and_round_down_to_five() {
    use crate::setup::GameSpeed;

    let (mut game, city) = founded_two_cities();
    enable_faith_purchase(&mut game, city);
    game.cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .push(crate::name!("temple"));
    game.players[0].civics.insert(crate::name!("theology"));
    game.players[0].religion = Some("Home Faith".to_string());
    game.players[0].counters.insert("inquisition".into(), 1);
    game.cities
        .get_mut(&city)
        .unwrap()
        .pressure
        .insert("Home Faith".to_string(), 1_000.0);

    // Online speed (`0.5x`), floored before x2 Faith and rounded down to 5:
    // matches live Online quotes (Missionary 70/80/.../110, Apostle 200/.../240,
    // Inquisitor 70/.../90, Guru 120).
    game.game_speed = GameSpeed::Online;
    let online_cases: &[(&str, &[f64])] = &[
        ("missionary", &[70.0, 80.0, 85.0, 90.0, 95.0, 100.0, 110.0]),
        ("apostle", &[200.0, 210.0, 230.0, 240.0, 260.0]),
        ("inquisitor", &[70.0, 80.0, 85.0, 90.0]),
        ("guru", &[120.0, 130.0, 140.0, 155.0]),
    ];
    for &(unit, expected) in online_cases {
        for (copies, &price) in expected.iter().enumerate() {
            game.players[0]
                .counters
                .insert(format!("trained:{unit}"), copies as i64);
            assert_eq!(
                game.unit_purchase_cost(0, city, unit, "faith"),
                Some(price),
                "online {unit} copy #{copies}"
            );
        }
    }

    // Standard speed (`1.0x`):
    game.game_speed = GameSpeed::Standard;
    let standard_cases: &[(&str, &[f64])] = &[
        ("missionary", &[150.0, 160.0, 170.0, 185.0]),
        ("apostle", &[400.0, 430.0, 460.0, 490.0]),
        ("inquisitor", &[150.0, 160.0, 170.0, 185.0]),
        ("guru", &[240.0, 260.0, 285.0, 310.0]),
    ];
    for &(unit, expected) in standard_cases {
        for (copies, &price) in expected.iter().enumerate() {
            game.players[0]
                .counters
                .insert(format!("trained:{unit}"), copies as i64);
            assert_eq!(
                game.unit_purchase_cost(0, city, unit, "faith"),
                Some(price),
                "standard {unit} copy #{copies}"
            );
        }
    }

    // Buying an Apostle debits the exact quote and bumps the next Apostle's price.
    game.game_speed = GameSpeed::Online;
    game.players[0].counters.remove("trained:apostle");
    game.players[0].faith = 500.0;
    assert_eq!(
        game.unit_purchase_cost(0, city, "apostle", "faith"),
        Some(200.0)
    );
    game.apply(
        0,
        &Action::Buy {
            city,
            unit: crate::name!("apostle"),
            formation: 0,
            currency: "faith".to_string(),
        },
    )
    .expect("first apostle purchase");
    assert_eq!(game.players[0].faith, 300.0);
    assert_eq!(
        game.unit_purchase_cost(0, city, "apostle", "faith"),
        Some(210.0)
    );
    game.apply(
        0,
        &Action::Buy {
            city,
            unit: crate::name!("apostle"),
            formation: 0,
            currency: "faith".to_string(),
        },
    )
    .expect("second apostle purchase");
    assert_eq!(game.players[0].faith, 90.0);
    assert_eq!(
        game.unit_purchase_cost(0, city, "apostle", "faith"),
        Some(230.0)
    );
}

#[cfg(any())]
fn holy_order_discounts_only_missionaries_and_apostles() {
    use crate::setup::GameSpeed;

    let (mut game, city) = founded_two_cities();
    enable_faith_purchase(&mut game, city);
    game.cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .push(crate::name!("temple"));
    game.players[0].civics.insert(crate::name!("theology"));
    game.players[0].religion = Some("Home Faith".to_string());
    game.players[0].religion_beliefs = vec!["holy_order".into()];
    game.players[0].counters.insert("inquisition".into(), 1);
    game.cities
        .get_mut(&city)
        .unwrap()
        .pressure
        .insert("Home Faith".to_string(), 1_000.0);
    game.game_speed = GameSpeed::Online;

    // Missionary: floor(75 * 0.5) = 37 -> 37 * 2 * 0.70 = 51.8 -> 50.
    assert_eq!(
        game.unit_purchase_cost(0, city, "missionary", "faith"),
        Some(50.0)
    );
    // Apostle: floor(200 * 0.5) = 100 -> 100 * 2 * 0.70 = 140 -> 140.
    assert_eq!(
        game.unit_purchase_cost(0, city, "apostle", "faith"),
        Some(140.0)
    );
    // Inquisitor and Guru are unaffected by Holy Order.
    assert_eq!(
        game.unit_purchase_cost(0, city, "inquisitor", "faith"),
        Some(70.0)
    );
    assert_eq!(
        game.unit_purchase_cost(0, city, "guru", "faith"),
        Some(120.0)
    );
}

#[cfg(any())]
fn league_philip_gets_the_missionary_discount_even_without_founding() {
    use crate::setup::{BaseRuleset, GameSpeed};
    use std::sync::Arc;

    for rules in [
        BaseRuleset::Civ6,
        BaseRuleset::Bbg,
        BaseRuleset::CplPractice,
    ] {
        let (mut g, city) = founded_two_cities();
        g.base_ruleset = rules;
        g.rules = crate::rules::Rules::base(rules);
        g.game_speed = GameSpeed::Online;
        g.players[0].civ = "Spain".into();
        enable_faith_purchase(&mut g, city);
        g.players[0].civics.insert(crate::name!("theology"));
        g.players[1].religion = Some("Adopted".into());
        g.players[1].religion_beliefs = vec![crate::name!("holy_order")];
        let c = g.cities.get_mut(&city).unwrap();
        c.buildings.push(crate::name!("temple"));
        c.pressure.insert("Adopted".into(), 1_000.0);
        let price = |g: &Game, kind| g.unit_purchase_cost(0, city, kind, "faith").unwrap();
        let missionary = if rules.uses_bbg() { 55.0 } else { 70.0 };
        assert_eq!(price(&g, "missionary"), missionary);
        assert_eq!(price(&g, "apostle"), 200.0);
        let seat = |g: &mut Game, leader: &str| {
            Arc::make_mut(&mut Arc::make_mut(&mut g.host).observed_leader_types)
                .insert(0, leader.into());
        };
        seat(&mut g, "LEADER_TRAJAN");
        assert_eq!(price(&g, "missionary"), 70.0);
        seat(&mut g, "LEADER_PHILIP_II");
        assert_eq!(price(&g, "missionary"), missionary);

        // The founder's own Holy Order is separate, even in a converted city.
        g.players[1].religion_beliefs.clear();
        g.players[0].religion = Some("Home".into());
        g.players[0].religion_beliefs = vec![crate::name!("holy_order")];
        let cost = if rules.uses_bbg() { 35.0 } else { 50.0 };
        assert_eq!(price(&g, "missionary"), cost);
        assert_eq!(
            price(&g, "apostle"),
            if rules.uses_bbg() { 150.0 } else { 140.0 }
        );
        g.players[0].faith = cost;
        g.apply(
            0,
            &Action::Buy {
                city,
                unit: crate::name!("missionary"),
                formation: 0,
                currency: "faith".into(),
            },
        )
        .unwrap();
        assert_eq!(g.players[0].faith, 0.0);
        assert!(g.units.values().any(|u| u.owner == 0
            && u.kind == "missionary"
            && u.religion.as_deref() == Some("Adopted")));
    }
}
