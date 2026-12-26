//! The World Congress of the rules league games are played on, beside the stock one.

use super::*;
use crate::setup::BaseRuleset;

const RULESETS: [BaseRuleset; 2] = [BaseRuleset::Civ6, BaseRuleset::Bbg];

/// Two civilizations that have met, a city each.
fn board(base_ruleset: BaseRuleset) -> (Game, [u32; 2]) {
    let mut g = Game::new_with(GameOptions {
        base_ruleset,
        barbarians: false,
        ..GameOptions::new(2, 24, 16, 311, 200, 0)
    });
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = "grassland".into();
        (tile.feature, tile.hills, tile.resource) = (None, false, None);
    }
    let cities = [(6, 8), (12, 8)];
    let cities = [0, 1].map(|pid| g.found_city_for(pid, cities[pid], None));
    for pid in [0, 1] {
        g.players[pid].met.insert(1 - pid);
    }
    g.board_written();
    (g, cities)
}

/// The same board with a side of a resolution in force.
fn passed(g: &Game, resolution: &str, outcome: &str, target: &str) -> Game {
    let mut after = g.clone();
    after.active_congress_effects.push(CongressEffect {
        resolution: resolution.to_string(),
        outcome: outcome.to_string(),
        target: target.to_string(),
        expires: g.turn + 30,
    });
    after.board_written();
    after
}

/// What each side does to a number, under the stock rules and the league's.
fn sides(resolution: &str, target: &str, read: impl Fn(&Game, [u32; 2]) -> f64) -> [[f64; 2]; 2] {
    RULESETS.map(|ruleset| {
        let (g, cities) = board(ruleset);
        let before = read(&g, cities);
        ["A", "B"].map(|outcome| {
            let more = read(&passed(&g, resolution, outcome, target), cities) - before;
            (more * 1e6).round() / 1e6
        })
    })
}

#[cfg(any())]
fn the_pool_of_an_era_is_the_rulesets() {
    let offered = |ruleset, era| -> BTreeSet<String> {
        let (mut g, _) = board(ruleset);
        g.world_era = era;
        g.players[0].religion = Some("Catholicism".to_string());
        let pool = g.regular_congress_candidates();
        pool.into_iter().map(|resolution| resolution.id).collect()
    };
    for era in 2..=8 {
        let [stock, league] = RULESETS.map(|ruleset| offered(ruleset, era));
        assert_eq!(stock.contains("world_religion"), era <= 4);
        assert_eq!(stock.contains("public_relations"), era <= 6);
        assert!(!league.contains("world_religion") && !league.contains("public_relations"));
        assert_eq!(stock.contains("world_ideology"), era >= 5);
        assert!(league.contains("world_ideology"));
        assert_eq!(stock.contains("migration_treaty"), era >= 4);
        assert_eq!(league.contains("migration_treaty"), era <= 3);
        assert_eq!(stock.contains("border_control_treaty"), era <= 5);
        assert_eq!(league.contains("border_control_treaty"), era <= 4);
    }
}

#[cfg(any())]
fn military_advisory_is_worth_three() {
    let strength = |fast: bool| {
        sides("military_advisory", "melee", move |g, _| {
            let mut g = g.clone();
            let uid = g.spawn_test_unit("warrior", 0, (6, 8));
            let unit = &g.units[&uid];
            if fast {
                g.unit_strength(unit, false)
            } else {
                g.congress_military_strength_bonus(unit)
            }
        })
    };
    for fast in [true, false] {
        assert_eq!(strength(fast), [[5.0, -5.0], [3.0, -3.0]]);
    }
}

#[cfg(any())]
fn mercenaries_cost_half_more_or_a_quarter_less() {
    let warrior = Item::Unit {
        unit: crate::name!("warrior"),
    };
    // A Warrior is 40 in the game and in the league.
    let production = sides("mercenary_companies", "production", |g, cities| {
        g.item_cost_for_city(0, cities[0], &warrior)
    });
    assert_eq!(production, [[40.0, -20.0], [20.0, -10.0]]);
    let gold = sides("mercenary_companies", "gold", |g, cities| {
        g.unit_purchase_cost(0, cities[0], "warrior", "gold")
            .unwrap()
    });
    assert_eq!(gold, [[160.0, -80.0], [80.0, -40.0]]);
}

/// The league's Trade Policy pays the sender too, and its B side takes Gold
/// from both ends of the player's trade and stops none of it.
#[cfg(any())]
fn trade_policy_moves_gold_and_bans_nobody() {
    let gold = |sender: usize, of: usize, target: &str| {
        sides("trade_policy", target, |g, cities| {
            let mut g = g.clone();
            g.routes.push(TradeRoute {
                origin: cities[sender],
                dest: cities[1 - sender],
                owner: sender,
                ends: g.turn + 30,
            });
            g.board_written();
            g.city_yields(cities[of]).gold
        })
    };
    // Player 0 sends player 1 a route, and the resolution names player 1.
    assert_eq!(gold(0, 1, "1"), [[4.0, 0.0], [2.0, 0.0]]);
    assert_eq!(gold(0, 0, "1"), [[0.0, 0.0], [4.0, -4.0]]);
    // It names the sender: only the league's B side looks at it.
    assert_eq!(gold(0, 0, "0"), [[0.0, 0.0], [0.0, -4.0]]);
    assert_eq!(gold(0, 1, "0"), [[0.0, 0.0], [0.0, 0.0]]);
    let worth = sides("trade_policy", "1", |g, cities| {
        g.trade_route_yields_from(0, cities[0], cities[1]).gold
    });
    assert_eq!(worth, [[0.0, 0.0], [4.0, -4.0]]);

    for (ruleset, banned) in RULESETS.into_iter().zip([true, false]) {
        let (g, cities) = board(ruleset);
        let embargoed = passed(&g, "trade_policy", "B", "1");
        let sent = embargoed.validate_trade_route(0, cities[0], cities[1], |_, _| true);
        let embargo = Err("World Congress embargoes that trade route");
        assert_eq!(sent == embargo, banned);
    }
}

/// A session that passes the B side calls routes home in the stock game alone.
#[cfg(any())]
fn only_the_stock_rules_call_the_traders_home() {
    for (ruleset, left) in RULESETS.into_iter().zip([0, 1]) {
        let (mut g, cities) = board(ruleset);
        g.routes.push(TradeRoute {
            origin: cities[0],
            dest: cities[1],
            owner: 0,
            ends: g.turn + 30,
        });
        let targets = ["0".to_string(), "1".to_string()];
        let policy = Game::congress_resolution("trade_policy", "Trade Policy", targets).unwrap();
        g.congress = Some(CongressSession {
            convened: g.turn,
            closes: g.turn + 1,
            resolutions: vec![policy],
        });
        for pid in [0, 1] {
            g.do_congress_vote(pid, "trade_policy", "B:1", 1).unwrap();
        }
        g.turn += 1;
        g.resolve_congress();
        assert!(g.congress_effect_active("trade_policy", "B", "1"));
        assert_eq!(g.routes.len(), left, "{ruleset:?}");
    }
}

#[cfg(any())]
fn the_urban_development_treaty_slows_a_district_down() {
    let library = Item::Building {
        building: crate::name!("library"),
    };
    let speed = sides("urban_development_treaty", "campus", |g, cities| {
        g.item_prod_mult(0, cities[0], Some(&library))
    });
    assert_eq!(speed, [[1.0, -1.0], [1.0, -0.5]]);
    for (ruleset, closed) in RULESETS.into_iter().zip([true, false]) {
        let treaty = passed(&board(ruleset).0, "urban_development_treaty", "B", "campus");
        assert_eq!(
            treaty.congress_forbids_building(crate::name!("library")),
            closed
        );
    }
}

#[cfg(any())]
fn the_border_treaty_sells_tiles_for_half() {
    let price = sides("border_control_treaty", "0", |g, _| {
        g.tile_purchase_cost(0, 50.0)
    });
    assert_eq!(price, [[0.0, 0.0], [-25.0, 0.0]]);
    // No Culture Bomb with it: the city's land stays as it was.
    for (ruleset, bombs) in RULESETS.into_iter().zip([true, false]) {
        let (g, cities) = board(ruleset);
        let mut g = passed(&g, "border_control_treaty", "A", "0");
        g.players[0].techs.insert(crate::name!("writing"));
        g.board_written();
        let owned = |g: &Game| g.cities[&cities[0]].owned_tiles.len();
        let before = owned(&g);
        let campus = Item::District {
            district: crate::name!("campus"),
            pos: (7, 8),
        };
        assert!(g.complete_item(0, cities[0], &campus));
        assert_eq!(owned(&g) > before, bombs, "{ruleset:?}");
    }
}

#[cfg(any())]
fn heritage_takes_half_of_a_works_tourism() {
    let writing = sides("heritage_organization", "writing", |g, _| {
        g.great_work_tourism(0, "writing")
    });
    let printed = board(BaseRuleset::Civ6).0.great_work_tourism(0, "writing");
    let league = board(BaseRuleset::Bbg).0.great_work_tourism(0, "writing");
    assert_eq!(writing[0], [printed, -printed]);
    assert_eq!(writing[1], [league, -league / 2.0]);
}

#[cfg(any())]
fn the_page_says_the_leagues_numbers() {
    let [stock, league] = RULESETS.map(|ruleset| congress_words(&board(ruleset).0.rules));
    let changed: Vec<&str> = stock
        .iter()
        .filter(|(id, words)| league.get(*id) != Some(words))
        .map(|(id, _)| *id)
        .collect();
    assert_eq!(
        changed,
        [
            "border_control_treaty",
            "heritage_organization",
            "mercenary_companies",
            "military_advisory",
            "public_relations",
            "trade_policy",
            "urban_development_treaty",
            "world_religion",
        ]
    );
    let says = |id: &str, side: usize| league[id][side].as_str();
    assert_eq!(
        says("border_control_treaty", 0),
        "Tiles cost {} 50% less Gold."
    );
    assert_eq!(
        says("heritage_organization", 1),
        "-50% Tourism from this kind of Great Work: {}."
    );
    assert_eq!(
        says("mercenary_companies", 0),
        "Military units cost 50% more when paid for with {}."
    );
    assert_eq!(
        says("military_advisory", 1),
        "-3 Combat Strength for every unit of this class: {}."
    );
    assert_eq!(
        says("trade_policy", 0),
        "+4 Gold for each Trade Route another civilization sends {}. {} earns 2 Gold a turn \
         from each, and can run 1 more of its own."
    );
    assert_eq!(
        says("trade_policy", 1),
        "-4 Gold for each Trade Route another civilization sends {}. -4 Gold for each that {} \
         sends abroad."
    );
    assert_eq!(
        says("urban_development_treaty", 1),
        "-50% Production toward buildings in this district: {}."
    );
}
