//! The engine on the constants of Better Balanced Game, the league's rules
//! mod, as `mods/better-balanced-game` has them, beside the stock ones.
use super::*;

fn league_rules() -> Arc<Rules> {
    Rules::better_balanced_game()
}

/// Three majors who have met, each with a capital, on the stock rules or the
/// league's.
fn three_majors(seed: u64, league: bool) -> Game {
    let mut game = Game::new_full(3, 26, 16, seed, 300, 0, false);
    if league {
        game.rules = league_rules();
    }
    for pid in 0..3 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .expect("every major starts with a Settler");
        game.found_city_for(pid, game.units[&settler].pos, None);
        for other in 0..pid {
            game.record_contact(pid, other);
        }
    }
    game
}

#[cfg(any())]
fn a_league_blow_has_no_die() {
    let league = league_rules();
    let mut rng = Rng::new(7);
    let mut blows = |rules: &Rules| -> BTreeSet<i32> {
        (0..200)
            .map(|_| damage(40.0, 40.0, &rules.parameters, &mut rng))
            .collect()
    };
    assert_eq!(blows(&league), BTreeSet::from([30]));
    assert_eq!(blows(&Rules::shared()), (24..=35).collect());

    // What a person is told before the blow is what the blow does.
    let range = |rules: &Rules, mean| CombatForecast::roll_range(mean, &rules.parameters);
    assert_eq!(range(&league, 30.0), (30, 30));
    assert_eq!(range(&Rules::shared(), 29.5), (24, 35));
}

#[cfg(any())]
fn every_league_city_has_an_amenity_and_the_palace_one_less() {
    let amenities = |league: bool| {
        let mut game = three_majors(774_700, league);
        let capital = game.player_city_ids(0)[0];
        // The Palace's city, and one of another player's without its Palace.
        let other = game.player_city_ids(1)[0];
        let with = game.city_amenities(&game.cities[&other]);
        game.cities
            .get_mut(&other)
            .unwrap()
            .ruined
            .insert(crate::name!("palace"));
        let without = game.city_amenities(&game.cities[&other]);
        (game.city_amenities(&game.cities[&capital]), with, without)
    };
    let (stock, league) = (amenities(false), amenities(true));
    assert_eq!(league.0, stock.0, "one free, and one less from the Palace");
    assert_eq!(league.1, stock.1);
    assert_eq!(
        league.2,
        stock.2 + 1,
        "a city without a Palace has one more"
    );
}

#[cfg(any())]
fn the_league_calls_four_too_few_amenities_unrest() {
    let (stock, league) = (Rules::shared(), league_rules());
    let band = |rules: &Rules, surplus| {
        let band = rules.parameters.happiness_at(surplus);
        (band.name.as_str(), band.growth, band.yields)
    };
    assert_eq!(band(&stock, -4), ("unhappy", -30.0, -20.0));
    assert_eq!(band(&league, -4), ("unrest", -100.0, -30.0));
    assert_eq!(band(&stock, -3), ("unhappy", -30.0, -20.0));
    assert_eq!(band(&league, -3), ("displeased", -15.0, -10.0));
    assert_eq!(band(&league, 3), ("happy", 8.0, 8.0));
    // BBG's level from 8 up has the rates of the one from 5.
    assert_eq!(band(&league, 9), ("ecstatic", 16.0, 16.0));
}

#[cfg(any())]
fn a_league_city_taken_back_is_more_loyal_than_one_taken() {
    let loyalty = |league: bool| {
        let mut game = three_majors(774_701, league);
        game.do_declare_war(1, 0).unwrap();
        let city = game.player_city_ids(0)[0];
        game.capture_city(city, 1);
        let taken = game.cities[&city].loyalty;
        game.capture_city(city, 0);
        (taken, game.cities[&city].loyalty)
    };
    assert_eq!(loyalty(false), (50.0, 50.0));
    assert_eq!(loyalty(true), (50.0, 75.0));
}

#[cfg(any())]
fn a_league_treaty_binds_for_one_turn() {
    let binds = |league: bool| {
        let mut game = three_majors(774_702, league);
        game.turn = 20;
        game.do_declare_war(0, 1).unwrap();
        game.turn = 30;
        game.do_make_peace(0, 1).unwrap();
        game.peace_treaty_until(0, 1).unwrap() - game.turn
    };
    assert_eq!((binds(false), binds(true)), (10, 1));
}

#[cfg(any())]
fn a_league_unit_is_dug_in_after_one_turn() {
    for (league, strength) in [(false, [0.0, 3.0, 6.0]), (true, [0.0, 4.0, 4.0])] {
        let mut game = three_majors(774_703, league);
        let home = game.cities[&game.player_city_ids(0)[0]].pos;
        let unit = game.spawn_unit("warrior", 0, home);
        let bare = game.unit_strength(&game.units[&unit], true);
        let dug = [0, 1, 2].map(|turns| {
            game.units.get_mut(&unit).unwrap().fortify_turns = turns;
            game.unit_strength(&game.units[&unit], true) - bare
        });
        assert_eq!(dug, strength, "league {league}");
    }
}

#[cfg(any())]
fn league_steel_waits_for_one_set_of_renaissance_walls() {
    use crate::setup::BaseRuleset;
    for base in [
        BaseRuleset::Civ6,
        BaseRuleset::Bbg,
        BaseRuleset::CplPractice,
    ] {
        let mut game = three_majors(774_721, false);
        game.base_ruleset = base;
        game.rules = Rules::base(base);
        let city = game.player_city_ids(0)[0];
        let steel = crate::name!("steel");
        for (kind, expected) in [
            ("medieval_walls", false),
            ("renaissance_walls", base.uses_bbg()),
        ] {
            game.cities
                .get_mut(&city)
                .unwrap()
                .buildings
                .push(Name::new(kind));
            game.check_boosts(0);
            assert_eq!(game.players[0].boosted_techs.contains(&steel), expected);
        }
    }
}

#[cfg(any())]
fn future_techs_keep_their_column_costs_in_league_play_and_saves() {
    use crate::setup::{BaseRuleset, FutureEra};
    let drawn = [
        "advanced_ai",
        "advanced_power_cells",
        "cybernetics",
        "predictive_systems",
        "seasteads",
        "smart_materials",
    ];
    for base in [
        BaseRuleset::Civ6,
        BaseRuleset::Bbg,
        BaseRuleset::CplPractice,
    ] {
        let initial = Rules::base(base);
        let listed = if base.uses_bbg() { 2310.0 } else { 2200.0 };
        for name in drawn {
            assert_eq!(initial.techs[name].cost, listed);
            assert_eq!(initial.techs[name].random_costs, [2200.0, 2300.0]);
        }
        for mode in [FutureEra::Classic, FutureEra::Modified] {
            let rules = Rules::for_game(730, None, base, mode);
            let layout = rules.future_tree_layout();
            let replay = Rules::for_game(730, Some(&layout), base, mode);
            let prices = drawn.map(|name| rules.techs[name].cost);
            assert!(prices.contains(&2200.0) && prices.contains(&2300.0));
            assert!(prices.iter().all(|&v| v == 2200.0 || v == 2300.0));
            assert_eq!(prices, drawn.map(|name| replay.techs[name].cost));
            let mission = if base.uses_bbg() { 2625.0 } else { 2500.0 };
            assert_eq!(rules.techs["offworld_mission"].cost, mission);
        }
    }
}

#[cfg(any())]
fn league_technologies_ahead_of_the_world_cost_more_and_civics_do_not() {
    let share = |league: bool| {
        let game = three_majors(774_704, league);
        let (tech, civic) = (
            &game.rules.techs["machinery"],
            &game.rules.civics["feudalism"],
        );
        assert!(tech.era > game.world_era && civic.era > game.world_era);
        let scale = f64::from(game.game_speed.cost_percent()) / 100.0;
        (
            game.tech_cost("machinery") / (tech.cost * scale),
            game.civic_cost("feudalism") / (civic.cost * scale),
        )
    };
    let near = |have: (f64, f64), want: (f64, f64)| {
        assert!((have.0 - want.0).abs() < 0.01, "{have:?}");
        assert!((have.1 - want.1).abs() < 0.01, "{have:?}");
    };
    near(share(false), (1.2, 1.2));
    near(share(true), (1.3, 1.2));
}

#[cfg(any())]
fn a_held_capital_pays_favor_in_the_league_and_grievances_cost_none() {
    let earned = |league: bool| {
        let mut game = three_majors(774_705, league);
        game.players[0].diplomatic_favor = 100.0;
        game.do_declare_war(0, 1).unwrap();
        let before = game.players[0].diplomatic_favor;
        game.process_diplomacy(0);
        let plain = game.players[0].diplomatic_favor - before;
        let capital = game.player_city_ids(1)[0];
        game.capture_city(capital, 0);
        // The capture's own Grievances are not the question here.
        for player in game.players.iter_mut() {
            player.grievances.clear();
        }
        let before = game.players[0].diplomatic_favor;
        game.process_diplomacy(0);
        let held = game.players[0].diplomatic_favor - before - plain;
        game.players[2].grievances.insert(0, 450.0);
        (held, game.grievance_favor_penalty(0))
    };
    assert_eq!(earned(false), (-5.0, 5.0));
    assert_eq!(earned(true), (2.0, 0.0));
}

/// One process plays both rulesets, a stock world and then a league one, on
/// the same threads. The tables a thread keeps are the ruleset's: a league
/// game after a stock one of the same seed is the league game of a thread that
/// has played nothing.
#[cfg(any())]
fn a_league_game_is_the_same_after_a_stock_one() {
    use crate::ai::Ai;
    fn play(ruleset: BaseRuleset) -> String {
        let mut game = Game::new_with(GameOptions {
            base_ruleset: ruleset,
            speed: "online".to_string(),
            ..GameOptions::new(4, 44, 26, 774_706, 250, 4)
        });
        let mut ais: Vec<crate::ai::AdvancedAi> = (0..game.players.len())
            .map(|_| crate::ai::AdvancedAi::new())
            .collect();
        for _ in 0..60 {
            for (pid, ai) in ais.iter_mut().enumerate() {
                if game.players[pid].alive {
                    ai.take_turn(&mut game, pid);
                }
                let _ = game.apply(pid, &Action::EndTurn);
            }
        }
        serde_json::to_string(&game).unwrap()
    }
    let alone = || {
        std::thread::spawn(|| play(BaseRuleset::Bbg))
            .join()
            .unwrap()
    };
    let after = std::thread::spawn(|| (play(BaseRuleset::Civ6), play(BaseRuleset::Bbg)))
        .join()
        .unwrap();
    assert!(after.0 != after.1, "the rulesets play different games");
    assert!(after.1 == alone(), "a stock game left something behind");
}

/// The league plays at setting 0, where its mod leaves the eruptions of the
/// three Natural Wonders and nothing else. It has no meteor showers at any
/// setting, nor droughts, nor tornadoes.
#[cfg(any())]
fn a_league_game_has_no_disaster_but_a_wonders_eruption() {
    let mut game = three_majors(774_707, true);
    game.disaster_intensity = 0;
    assert!(!game.volcanoes_erupt());
    for (class, spec) in game.rules.disasters.iter() {
        assert!(
            spec.per_intensity_tiers[0].iter().all(|row| *row == 0.0),
            "{class}"
        );
    }
    let wonders = &game.rules.disasters["volcanic_eruption"].natural_wonders;
    assert_eq!(wonders[&crate::name!("vesuvius")][0], [0.0, 0.0, 2.0]);
    assert_eq!(wonders[&crate::name!("kilimanjaro")][0], [1.0, 0.5, 0.0]);
    let parameters = &game.rules.parameters;
    assert_eq!(parameters.meteor_showers_per_game, [0; 5]);
    assert_eq!(parameters.reactor_accidents_per_game[0], 0.0);
    assert_eq!(game.disaster_rate("meteor_shower"), 0.0);
}
