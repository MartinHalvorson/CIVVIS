//! Games under Civilization VI's two older rule sets: Rise and Fall, and the
//! base game's Standard Rules.

use super::*;
use crate::rules::space_race::OLDER_SPACE_RACE;
use crate::setup::BaseRuleset;

mod governors;

const OLDER: [BaseRuleset; 2] = [BaseRuleset::RiseAndFall, BaseRuleset::Standard];
const HOME: Pos = (6, 8);

/// Bare flat plains with a city of the first player on them who knows
/// everything.
fn board(base_ruleset: BaseRuleset) -> (Game, u32) {
    let mut g = Game::new_with(GameOptions {
        base_ruleset,
        barbarians: false,
        ..GameOptions::new(2, 24, 16, 311, 200, 0)
    });
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
        tile.hills = false;
        tile.owner_city = None;
    }
    for player in g.players.iter_mut() {
        player.civ = "Rome".into();
    }
    let city = g.found_city_for(0, HOME, None);
    g.found_city_for(1, (16, 8), None);
    g.players[0].techs = g.rules.techs.keys().copied().collect();
    g.players[0].civics = g.rules.civics.keys().copied().collect();
    g.board_written();
    (g, city)
}

/// Mines on so many of the city's plots, with Iron under them.
fn iron(g: &mut Game, city: u32, sources: usize) {
    let plots: Vec<Pos> = g.cities[&city].owned_tiles.to_vec();
    let ring = plots.into_iter().filter(|pos| *pos != HOME);
    for (at, pos) in ring.enumerate() {
        let tile = g.map.tiles.get_mut(&pos).unwrap();
        tile.resource = (at < sources).then(|| crate::name!("iron"));
        tile.improvement = (at < sources).then(|| crate::name!("mine"));
    }
    g.board_written();
    g.process_strategic_resources(0);
    g.board_written();
}

/// `STRATEGIC_RESOURCE_MINIMUM_FOR_PRODUCTION_ANYWHERE` 2 and
/// `_WITH_DISTRICT` 1: what a unit needs is the source, and it uses none up.
#[test]
fn a_unit_asks_for_sources_and_uses_none_up() {
    let knight = Item::Unit {
        unit: crate::name!("man_at_arms"),
    };
    for base in OLDER {
        let (mut g, city) = board(base);
        // The technology that retires the unit is not known yet.
        let later = crate::name!("replaceable_parts");
        g.players[0].techs.remove(&later);
        let held = |g: &Game| g.strategic_stockpile(0, crate::name!("iron"));
        assert_eq!(held(&g), 0.0);
        assert!(!g.can_produce(0, city, &knight), "{base:?}: no iron");
        iron(&mut g, city, 1);
        assert_eq!(held(&g), 1.0);
        assert!(!g.can_produce(0, city, &knight), "{base:?}: one source");
        assert_eq!(g.unit_resource_cost(city, &knight), 2.0);
        // Turn after turn it is the same source.
        g.process_strategic_resources(0);
        assert_eq!(held(&g), 1.0);
        iron(&mut g, city, 2);
        assert!(g.can_produce(0, city, &knight), "{base:?}: two sources");
        // With an Encampment one is enough, and a unit built of it leaves it.
        iron(&mut g, city, 1);
        let site = *(g.cities[&city].owned_tiles.iter())
            .find(|pos| **pos != HOME && g.map.tiles[*pos].resource.is_none())
            .unwrap();
        g.map.tiles.get_mut(&site).unwrap().district = Some(crate::name!("encampment"));
        let districts = &mut g.cities.get_mut(&city).unwrap().districts;
        districts.insert(crate::name!("encampment"), site);
        g.board_written();
        assert_eq!(g.unit_resource_cost(city, &knight), 1.0);
        for _ in 0..2 {
            g.current = 0;
            let item = knight.clone();
            g.apply(0, &Action::Produce { city, item }).unwrap();
            assert_eq!(held(&g), 1.0, "{base:?}: nothing is spent");
            g.cities.get_mut(&city).unwrap().queue.clear();
        }
        // A unit of it heals only while there is a source.
        let uid = g
            .place_city_unit(city, crate::name!("man_at_arms"))
            .unwrap();
        assert!(!g.unit_fuel_starved(&g.units[&uid]));
        iron(&mut g, city, 0);
        assert!(g.unit_fuel_starved(&g.units[&uid]), "{base:?}");
    }
    // Gathering Storm has its stock, which fills and is spent.
    let (mut g, city) = board(BaseRuleset::Civ6);
    iron(&mut g, city, 1);
    g.process_strategic_resources(0);
    assert_eq!(g.strategic_stockpile(0, crate::name!("iron")), 4.0);
}

/// A mine on Iron and Rockefeller's Oil are one source each, asked about alone and
/// together, which are two pieces of code.
#[test]
fn a_source_counts_once() {
    let resources = [crate::name!("iron"), crate::name!("oil")];
    for base in OLDER {
        let (mut g, city) = board(base);
        iron(&mut g, city, 2);
        let given = g.rules.great_people["john_rockefeller"].effects["oil_per_turn"];
        let gift = "great_person:oil_per_turn".to_string();
        g.players[0].counters.insert(gift, given as i64);
        let together = g.modeled_strategic_resource_rates_batch(0, &resources);
        assert_eq!(
            together,
            resources.into_iter().zip([2.0, 1.0]).collect::<Vec<_>>()
        );
        for (resource, sources) in together {
            let alone = g.strategic_resource_rate(0, resource.as_str());
            assert_eq!(alone, sources, "{base:?}: {resource}");
        }
    }
}

/// Rise and Fall brought Loyalty, the ages, Governors and Emergencies; Gathering
/// Storm the World Congress with its Favor and its victory, and the disasters.
#[test]
fn what_an_expansion_brought_is_not_there_before_it() {
    for base in [OLDER[0], OLDER[1], BaseRuleset::Civ6] {
        let (mut g, city) = board(base);
        let (first, second) = (base != BaseRuleset::Standard, base == BaseRuleset::Civ6);

        assert_eq!(g.victory_conditions.diplomatic, second, "{base:?}");
        let disasters = ["drought", "tornado", "meteor_shower"];
        let struck = disasters.map(|class| g.disaster_rate(class) > 0.0);
        assert_eq!(struck, [second; 3], "{base:?}");
        g.game_modes.insert("apocalypse".into());
        assert_eq!(g.meteor_showers_per_game() > 0, second, "{base:?}");
        g.game_modes.clear();
        assert_eq!(g.volcanoes_erupt(), second, "{base:?}");

        // A city with a much larger foreign one beside it.
        let rival = g.found_city_for(1, (10, 8), None);
        g.cities.get_mut(&rival).unwrap().pop = 30;
        g.board_written();
        let pressed = g.city_loyalty_per_turn(&g.cities[&city]) < 0.0;
        assert_eq!(pressed, first, "{base:?}");

        let spy = serde_json::json!({ "id": 900, "owner": 0, "level": 0, "city": rival });
        let spy: Spy = serde_json::from_value(spy).unwrap();
        let menu = g.spy_operation_actions(&spy, &g.cities[&rival]);
        let unrest = menu.iter().any(|action| {
            matches!(action, Action::SpyMission { mission, .. } if mission == "foment_unrest")
        });
        assert_eq!((unrest, menu.is_empty()), (first, false), "{base:?}");

        assert_eq!(g.players[0].normal_age_threshold > 0, first, "{base:?}");
        let title = "district_governor_titles".to_string();
        g.players[0].counters.insert(title, 1);
        assert_eq!(g.governor_titles_available(0) > 0, first, "{base:?}");
        let offered = g.legal_actions(0);
        let appoints = |action: &Action| matches!(action, Action::AssignGovernor { .. });
        assert_eq!(offered.iter().any(appoints), first, "{base:?}");
        let plaza = g.district_sites(city, crate::name!("government_plaza"));
        assert_eq!(!plaza.is_empty(), first, "{base:?}");

        g.world_era = 3;
        assert_eq!(g.emergencies_are_heard_against(1), first, "{base:?}");
        g.players[0].diplomatic_favor = 40.0;
        for turn in 0..70 {
            g.turn = 100 + turn;
            g.process_congress();
            assert!(second || g.congress.is_none(), "{base:?}");
        }
        assert_eq!(g.next_regular_congress.is_some(), second, "{base:?}");
        g.begin_turn(0);
        assert_eq!(g.players[0].diplomatic_favor > 0.0, second, "{base:?}");
    }
}

/// A Spy goes to a city-state since Rise and Fall, and a Lumber Mill into Rainforest
/// since Gathering Storm. In one base game, turns 366 to 426, Civ VI refused all 144
/// such journeys and all 24 such Mills, and none of 51 Mills in Woods.
#[test]
fn a_place_an_expansion_opened_is_closed_before_it() {
    for base in [OLDER[0], OLDER[1], BaseRuleset::Civ6] {
        let (mut g, city) = board(base);
        let rival = g.player_city_ids(1)[0];
        let abroad = g.cities[&rival].pos;
        g.players[0].explored.insert(abroad);
        let spy = 900;
        let row = serde_json::json!({ "id": spy, "owner": 0, "level": 0, "city": city });
        g.spies.insert(spy, serde_json::from_value(row).unwrap());
        let post = Action::AssignSpy { spy, city: rival };
        assert!(g.legal_spy_actions(0, spy).contains(&post), "{base:?}");
        g.players[1].is_minor = true;
        let open = g.legal_spy_actions(0, spy).contains(&post);
        assert_eq!(open, base != BaseRuleset::Standard, "{base:?}");

        let mut plots = g.cities[&city].owned_tiles.iter().copied();
        let plot = plots.find(|pos| *pos != HOME).unwrap();
        for (feature, sited) in [("forest", true), ("jungle", base == BaseRuleset::Civ6)] {
            g.map.tiles.get_mut(&plot).unwrap().feature = Some(Name::new(feature));
            g.board_written();
            let offered = g.valid_improvements(0, plot);
            let mill = offered.contains(&crate::name!("lumber_mill"));
            assert_eq!(mill, sited, "{feature} {base:?}");
        }
    }
}

/// Prices and pay an expansion changed. The game's own numbers: a Swordsman asks
/// for 50 Production more than a Warrior, and Gathering Storm charges all of it.
#[test]
fn prices_an_expansion_changed_are_the_older_ones() {
    for (base, upgrade, mended, writing, visitor) in [
        (OLDER[0], 85.0, 10.0, 4.0, 200.0),
        (OLDER[1], 85.0, 1.0, 4.0, 150.0),
        (BaseRuleset::Civ6, 110.0, 10.0, 2.0, 200.0),
    ] {
        let (mut g, city) = board(base);
        // Rome's own Swordsman is the Legion.
        g.players[0].civ = "Egypt".into();
        g.board_written();
        let (warrior, swordsman) = (crate::name!("warrior"), crate::name!("swordsman"));
        let quoted = g.unit_upgrade_price_to(0, warrior, swordsman);
        assert_eq!(quoted.unwrap().0, upgrade, "{base:?}");

        let whole = g.city_max_wall_hp(&g.cities[&city]);
        g.cities.get_mut(&city).unwrap().wall_hp = whole - 60;
        let repair = g.wall_repair_production(&g.cities[&city]);
        assert_eq!(repair, 60.0 / mended, "{base:?}");

        let hall = crate::name!("amphitheater");
        g.cities.get_mut(&city).unwrap().buildings.push(hall);
        g.board_written();
        let culture = |g: &Game| g.city_yields(city).culture;
        let bare = culture(&g);
        // Everybody's was the same before Gathering Storm, and Rumi's is still.
        g.grant_great_work(0, "writing", 2, "Rumi");
        g.board_written();
        let rumi = culture(&g) - bare;
        g.grant_great_work(0, "writing", 2, "Ovid");
        g.board_written();
        let ovid = culture(&g) - bare - rumi;
        // Both by what the city's mood makes of it.
        assert!((4.0..5.0).contains(&rumi), "{base:?}: {rumi}");
        assert!((ovid / writing - rumi / 4.0).abs() < 1e-9, "{base:?}");
        assert_eq!(g.printed_work_tourism("writing"), writing, "{base:?}");

        assert_eq!(g.tourism_per_visitor(), 2.0 * visitor, "{base:?}");
    }
}

/// A seat is never dealt a civilization the rule set does not have, asked for or
/// not.
#[test]
fn a_civilization_that_came_later_is_not_dealt() {
    for base in OLDER {
        for randomize_civs in [false, true] {
            for seed in 0..3 {
                let g = Game::new_with(GameOptions {
                    base_ruleset: base,
                    randomize_civs,
                    civs: vec!["Maori".to_string()],
                    ..GameOptions::new(16, 60, 38, seed, 100, 0)
                });
                let dealt = g.players.iter().filter(|player| player.is_major());
                for player in dealt {
                    let civ = &player.civ;
                    assert!(g.rules.civs.contains_key(civ), "{base:?} {seed}: {civ}");
                }
            }
        }
    }
}

/// Prices that follow the world's era came with Rise and Fall, and Trade Routes
/// that do with Gathering Storm.
#[test]
fn the_era_changes_what_it_did_then() {
    for (base, before, after) in [
        (BaseRuleset::Civ6, -20.0, 48),
        (BaseRuleset::RiseAndFall, -20.0, 32),
        (BaseRuleset::Standard, 0.0, 32),
    ] {
        let (mut g, _) = board(base);
        g.world_era = 6;
        for prices in g.study_price_changes() {
            assert_eq!((prices[0], prices[6]), (before, 0.0), "{base:?}");
            assert_eq!(prices[7], -before, "{base:?}");
        }
        // A third lap of eight tiles there and back.
        assert_eq!(g.trade_route_duration(8, 0), 32, "{base:?}");
        assert_eq!(g.trade_route_duration(8, 6), after, "{base:?}");
    }
}

/// Three parts of a colony in any order, and the third wins on the spot.
#[test]
fn the_third_part_of_the_colony_wins() {
    for base in OLDER {
        let (mut g, city) = board(base);
        let launch = |g: &mut Game, project: &str| {
            let item = Item::Project {
                project: Name::new(project),
            };
            assert!(g.complete_item(0, city, &item), "{project}");
        };
        let [satellite, moon, habitation, hydroponics, reactor] = OLDER_SPACE_RACE;
        for project in [satellite, moon, reactor] {
            launch(&mut g, project);
        }
        assert_eq!(g.victory_races(0, 100).science, 65.0);
        launch(&mut g, habitation);
        assert_eq!(g.winner, None, "{base:?}");
        let race = g.victory_races(0, 100);
        assert_eq!((race.science, race.science_projects), (80.0, 4));
        g.advance_exoplanet(0);
        assert_eq!(g.winner, None, "{base:?}: two parts are no colony");
        launch(&mut g, hydroponics);
        g.advance_exoplanet(0);
        assert_eq!(g.winner, Some(0), "{base:?}");
        assert_eq!(g.victory_type.as_deref(), Some("science"));
    }
}

/// A game may open in any era under these rules too. Where the later table has a unit
/// that an expansion brought, theirs has an older one.
#[test]
fn a_later_start_deals_units_the_rule_set_has() {
    for base_ruleset in OLDER {
        for start_era in [3, 4, 7, crate::setup::last_start_era()] {
            let g = Game::new_with(GameOptions {
                base_ruleset,
                start_era,
                barbarians: false,
                civs: ["Rome", "Greece"].map(str::to_string).to_vec(),
                difficulty: "deity".to_string(),
                ..GameOptions::new(2, 40, 26, 88_201, 300, 2)
            });
            let has = |kind: &str| {
                (g.units.values()).any(|unit| unit.owner == 0 && unit.kind.as_str() == kind)
            };
            let scouts = match start_era {
                3 | 4 => "scout",
                _ if base_ruleset == BaseRuleset::Standard => "ranger",
                _ => "spec_ops",
            };
            assert!(has("settler"), "{base_ruleset:?} {start_era}");
            assert!(has(scouts), "{base_ruleset:?} {start_era}");
        }
    }
}

/// Our players play these games to the end, and no turn asks for a rule that
/// is not there. `CIVVIS_OLDER_RULES_TURNS` makes them longer, and tells of them.
#[test]
fn our_players_play_by_the_older_rules() {
    let turns = std::env::var("CIVVIS_OLDER_RULES_TURNS").ok();
    let long = turns.as_deref().map(|turns| turns.parse::<u32>().unwrap());
    let players = ["jack", "moonshot", "tourist", "holy", "siege", "swing"];
    for (at, base) in OLDER.into_iter().enumerate() {
        let seats = if long.is_some() { players.len() } else { 3 };
        let mut game = Game::new_with(GameOptions {
            base_ruleset: base,
            speed: "online".to_string(),
            ..GameOptions::new(seats, 60, 38, 774_800 + at as u64, 250, 6)
        });
        let mut ais: Vec<_> = (0..game.players.len())
            .map(|pid| crate::strategies::build_named(players[(pid + at) % players.len()]))
            .map(|built| built.unwrap().0)
            .collect();
        while game.turn <= long.unwrap_or(30) && game.winner.is_none() {
            let pid = game.current;
            ais[pid].take_turn(&mut game, pid);
            let _ = game.apply(pid, &Action::EndTurn);
            if long.is_some() && pid == 0 && game.turn % 20 == 0 {
                let seat = |pid: usize| {
                    let player = &game.players[pid];
                    let cities = game.player_city_ids(pid).len();
                    format!(
                        "{} {cities}c {}t {:?}",
                        players[(pid + at) % players.len()],
                        player.techs.len(),
                        player.science_projects
                    )
                };
                let seats: Vec<String> = (0..seats).map(seat).collect();
                eprintln!("{base:?} T{} {}", game.turn, seats.join(" | "));
            }
        }
        if long.is_some() {
            eprintln!(
                "{base:?}: turn {} winner {:?} by {:?}",
                game.turn, game.winner, game.victory_type
            );
        }
        assert!(game.players[0].techs.len() > 3, "{base:?}");
    }
}
