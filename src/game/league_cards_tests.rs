//! What policy cards do in a league game and nowhere else: the effects that
//! only cards of `mods/better-balanced-game/policies.json` have.
use super::*;

/// The card `card` in the hands of a major with one capital on open grassland.
/// `card` can be empty: the same seat without it.
fn holder(card: &str) -> (Game, u32) {
    let mut game = Game::new_full(2, 40, 20, 774_751, 300, 0, false);
    game.rules = Rules::better_balanced_game();
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.continent = Some(0);
    }
    game.map.clear_rivers();
    let city = game.place_city(0, (10, 8), None);
    if !card.is_empty() {
        assert!(game.rules.policies.contains_key(card), "{card} is no card");
        game.players[0].policies.insert(Name::new(card));
    }
    (game, city)
}

/// What a card changes about something read off the board.
fn gain(card: &str, set_up: impl Fn(&mut Game, u32), read: impl Fn(&Game, u32) -> f64) -> f64 {
    let at = |card: &str| {
        let (mut game, city) = holder(card);
        set_up(&mut game, city);
        read(&game, city)
    };
    at(card) - at("")
}

/// The unit a test has just put on the board, after those the seat began with.
fn last_unit(game: &Game) -> u32 {
    let newest = game.units.values().max_by_key(|unit| unit.id).unwrap();
    assert_eq!(newest.owner, 0);
    newest.id
}

fn near(have: f64, want: f64, what: &str) {
    assert!((have - want).abs() < 1e-6, "{what}: {have} is not {want}");
}

fn neighborhood_plot(base: BaseRuleset) -> (Game, u32, Pos) {
    let (mut g, city) = holder("public_transport");
    g.base_ruleset = base;
    g.rules = Rules::base(base);
    g.players[0].civ = "Rome".into();
    g.players[0].civics.insert(crate::name!("urbanization"));
    let plot = g.district_sites(city, crate::name!("neighborhood"))[0];
    g.map.tiles.get_mut(&plot).unwrap().improvement = Some(crate::name!("farm"));
    let center = g.cities[&city].pos;
    for pos in g.nbrs(plot).into_iter().filter(|&p| p != center).take(3) {
        g.map.tiles.get_mut(&pos).unwrap().feature = Some(crate::name!("forest"));
    }
    assert_eq!(g.tile_appeal(plot), 3);
    (g, city, plot)
}

#[cfg(any())]
fn premier_blocks_only_the_public_transport_farm_placement() {
    let district = crate::name!("neighborhood");
    for (base, turn, team) in [
        (BaseRuleset::CplPractice, TurnStructure::Sequential, None),
        (BaseRuleset::CplPractice, TurnStructure::Sequential, Some(0)),
        (BaseRuleset::Bbg, TurnStructure::Simultaneous, Some(0)),
    ] {
        let (mut g, city, pos) = neighborhood_plot(base);
        g.turn_structure = turn;
        g.players[0].team = team;
        let item = Item::District { district, pos };
        let gold = g.players[0].gold;
        for as_seat in [false, true] {
            let mut table = g.clone();
            if as_seat {
                table.set_planning_role(PlanningRole::Seat);
            }
            let sites = table.district_sites(city, district);
            assert!(!sites.is_empty());
            let mut alternate = table.clone();
            assert!(alternate.complete_item(
                0,
                city,
                &Item::District {
                    district,
                    pos: sites[0]
                }
            ));
            assert_eq!(alternate.players[0].gold, gold);
            assert!(!sites.contains(&pos));
            assert!(!table.can_produce(0, city, &item));
            let menu = table.producible_items(0, city);
            assert!(!menu.contains(&item));
            assert!(menu
                .iter()
                .any(|it| matches!(it, Item::District {district: d, ..} if *d == district)));
            assert!(table
                .apply(
                    0,
                    &Action::Produce {
                        city,
                        item: item.clone()
                    }
                )
                .is_err());
            assert!(!table.complete_item(0, city, &item));
            assert_eq!(
                table.map.tiles[&pos].improvement,
                Some(crate::name!("farm"))
            );
            assert_eq!(table.players[0].gold, gold);
            // A host offer can be legal to the game and still violate the
            // league rule. It must not widen to unoffered sites either.
            Arc::make_mut(&mut Arc::make_mut(&mut table.host).host_district_sites)
                .entry(city)
                .or_default()
                .entry(district)
                .or_default()
                .insert(pos);
            assert!(table.district_sites(city, district).is_empty());
        }
        let mut inactive = g.clone();
        inactive.players[0].anarchy_turns = 1;
        assert!(inactive.district_sites(city, district).contains(&pos));
        assert!(inactive.complete_item(0, city, &item));
        assert_eq!(inactive.players[0].gold, gold);
        g.players[0].policies.clear();
        assert!(g.place_district_foundation(0, city, "neighborhood", pos));
        g.players[0]
            .policies
            .insert(crate::name!("public_transport"));
        assert!(
            g.complete_item(0, city, &item),
            "a legal foundation can finish"
        );
        assert_eq!(g.players[0].gold, gold);
    }
}

#[cfg(any())]
fn outside_premier_only_bbg_pays_for_replacing_the_farm_and_only_once() {
    for base in [BaseRuleset::Civ6, BaseRuleset::Bbg] {
        let (mut g, city, pos) = neighborhood_plot(base);
        let district = crate::name!("neighborhood");
        let item = Item::District { district, pos };
        let gold = g.players[0].gold;
        let paid = gold + if base == BaseRuleset::Bbg { 150.0 } else { 0.0 };
        let mut purchase = g.clone();
        assert!(purchase.complete_item(0, city, &item));
        assert_eq!(purchase.players[0].gold, paid);
        for _ in 0..2 {
            assert!(g.place_district_foundation(0, city, "neighborhood", pos));
            assert_eq!(g.players[0].gold, paid);
        }
        assert!(g.complete_item(0, city, &item));
        assert_eq!(g.players[0].gold, paid);
    }
}

#[cfg(any())]
fn the_four_naval_cards_each_accelerate_the_expanded_jahazi_once() {
    for card in [
        "maritime_industries",
        "naval_guilds",
        "press_gangs",
        "international_waters",
    ] {
        let extra = gain(
            card,
            |g, _| {
                g.base_ruleset = BaseRuleset::CplPractice;
                g.rules = Rules::base(g.base_ruleset);
                g.players[0].civ = "Swahili".into();
            },
            |g, city| {
                g.item_prod_mult(
                    0,
                    city,
                    Some(&Item::Unit {
                        unit: crate::name!("jahazi"),
                    }),
                )
            },
        );
        near(extra, 1., card);
    }
}

#[cfg(any())]
fn a_production_card_names_classes_and_eras() {
    let faster = |card: &str, unit: &str| {
        gain(
            card,
            |_, _| (),
            |game, city| {
                let unit = Name::new(unit);
                game.item_prod_mult(0, city, Some(&Item::Unit { unit })) * 100.0
            },
        )
    };
    for (card, unit, pct) in [
        ("agoge", "scout", 50.0),
        ("agoge", "warrior", 50.0),
        ("agoge", "catapult", 0.0),
        ("agoge", "skirmisher", 0.0),
        ("feudal_contract", "skirmisher", 50.0),
        ("siege", "catapult", 50.0),
        ("siege", "bombard", 0.0),
        ("siege", "warrior", 0.0),
        ("hard_shell_explosives", "bombard", 50.0),
        ("hard_shell_explosives", "artillery", 0.0),
        ("trench_warfare", "artillery", 50.0),
        ("naval_guilds", "galley", 100.0),
        ("naval_guilds", "frigate", 0.0),
        ("grande_armee", "infantry", 0.0),
        ("modern_drill", "infantry", 50.0),
        ("strategic_air_force", "fighter", 50.0),
        ("strategic_air_force", "aircraft_carrier", 50.0),
        ("international_waters", "aircraft_carrier", 0.0),
        ("international_waters", "battleship", 100.0),
    ] {
        near(faster(card, unit), pct, &format!("{card}, {unit}"));
    }
}

#[cfg(any())]
fn command_center_and_arms_race_hurry_what_they_name() {
    let faster = |card: &str, item: Item| {
        gain(
            card,
            |_, _| (),
            |game, city| game.item_prod_mult(0, city, Some(&item)) * 100.0,
        )
    };
    let district = |name: &str| Item::District {
        district: Name::new(name),
        pos: (11, 8),
    };
    let building = |name: &str| Item::Building {
        building: Name::new(name),
    };
    let project = |name: &str| Item::Project {
        project: Name::new(name),
    };
    let card = "military_command_center";
    for (item, pct) in [
        (district("aerodrome"), 30.0),
        (district("encampment"), 30.0),
        (district("campus"), 0.0),
        (building("hangar"), 30.0),
        (building("barracks"), 30.0),
        (building("library"), 0.0),
    ] {
        near(faster(card, item.clone()), pct, &format!("{item:?}"));
    }
    near(faster("veterancy", district("aerodrome")), 0.0, "Veterancy");
    for (item, pct) in [
        (project("build_nuclear_device"), 25.0),
        (project("build_thermonuclear_device"), 25.0),
        (project("manhattan_project"), 0.0),
    ] {
        near(faster("arms_race", item.clone()), pct, &format!("{item:?}"));
    }
}

#[cfg(any())]
fn a_card_pays_a_city_for_having_the_district() {
    let yields = |card: &str, district: &str| {
        let at = |card: &str| {
            let (mut game, city) = holder(card);
            install_test_district(&mut game, city, district);
            game.city_yields(city)
        };
        let mut gain = at(card);
        gain.add_scaled(at(""), -1.0);
        gain
    };
    let natural = yields("natural_philosophy", "campus");
    near(natural.science, 1.0, "Natural Philosophy");
    near(
        yields("natural_philosophy", "harbor").science,
        0.0,
        "no Campus",
    );
    // Half of what the ground pays the Hub, and 2.
    let ground = {
        let (mut game, city) = holder("");
        let site = install_test_district(&mut game, city, "commercial_hub");
        game.district_yields(crate::name!("commercial_hub"), site)
            .gold
    };
    assert!(ground > 0.0, "the City Center is beside it");
    let charters = yields("town_charters", "commercial_hub").gold;
    near(charters, 2.0 + ground / 2.0, "Town Charters");
    for district in ["campus", "industrial_zone"] {
        let kolkhoz = yields("kolkhoz", district);
        near(kolkhoz.food, 2.0, district);
        near(kolkhoz.production, 2.0, district);
        near(kolkhoz.science, 0.0, district);
    }
}

#[cfg(any())]
fn a_card_pays_a_city_for_a_building() {
    let paid = |card: &str, district: &str, building: &str| {
        let at = |card: &str| {
            let (mut game, city) = holder(card);
            if !district.is_empty() {
                install_test_district(&mut game, city, district);
            }
            let buildings = &mut game.cities.get_mut(&city).unwrap().buildings;
            buildings.push(Name::new(building));
            game.city_yields(city)
        };
        let mut gain = at(card);
        gain.add_scaled(at(""), -1.0);
        gain
    };
    for (district, building, science) in [
        ("encampment", "armory", 1.0),
        ("encampment", "barracks", 0.0),
        ("encampment", "military_academy", 2.0),
        ("harbor", "shipyard", 1.0),
        ("harbor", "seaport", 2.0),
        ("aerodrome", "hangar", 2.0),
        ("", "medieval_walls", 1.0),
        ("", "renaissance_walls", 2.0),
    ] {
        let card = paid("military_research", district, building);
        near(card.science, science, building);
    }
    let seaport = paid("third_alternative", "harbor", "seaport");
    near(seaport.culture, 2.0, "a Seaport's Culture");
    near(seaport.gold, 4.0, "a Seaport's Gold");
}

#[cfg(any())]
fn a_resource_card_pays_before_there_is_a_source() {
    let rate = |card: &str, resource: &str, seen: bool| {
        gain(
            card,
            |game, _| {
                if !seen {
                    return;
                }
                for tech in game.rules.techs.keys().copied().collect::<Vec<_>>() {
                    game.players[0].techs.insert(tech);
                }
            },
            |game, _| {
                let one = game.strategic_resource_rate(0, resource);
                // Several at once are worked out by a second copy of the rule.
                let asked = [Name::new(resource), crate::name!("uranium")];
                let batch = game.modeled_strategic_resource_rates_batch(0, &asked);
                assert_eq!(batch[0].1, one, "{resource}");
                one
            },
        )
    };
    for (card, resource, pays) in [
        ("equestrian_orders", "horses", 2.0),
        ("equestrian_orders", "iron", 2.0),
        ("equestrian_orders", "niter", 0.0),
        ("drill_manuals", "niter", 2.0),
        ("drill_manuals", "coal", 2.0),
        ("resource_management", "oil", 2.0),
        ("resource_management", "aluminum", 2.0),
        ("resource_management", "uranium", 0.0),
    ] {
        let what = format!("{card}, {resource}");
        near(rate(card, resource, true), pays, &what);
        near(rate(card, resource, false), 0.0, &format!("{what}, hidden"));
    }
}

#[cfg(any())]
fn resource_management_works_improved_strategic_ground() {
    let production = |resource: &str, improved: bool| {
        gain(
            "resource_management",
            |game, _| {
                for tech in game.rules.techs.keys().copied().collect::<Vec<_>>() {
                    game.players[0].techs.insert(tech);
                }
                let tile = game.map.tiles.get_mut(&(11, 8)).unwrap();
                tile.resource = Some(Name::new(resource));
                tile.improvement = improved.then(|| crate::name!("mine"));
            },
            |game, _| game.modeled_tile_yields((11, 8)).production,
        )
    };
    near(production("iron", true), 2.0, "an Iron Mine");
    near(production("iron", false), 0.0, "bare Iron");
    near(production("diamonds", true), 0.0, "a Diamond Mine");
}

#[cfg(any())]
fn a_league_colony_is_eight_tiles_away_and_not_overseas() {
    let growth = |league: bool, far: i32, continent: usize| {
        let at = |card: bool| {
            let (mut game, _) = holder(if card { "colonial_offices" } else { "" });
            if !league {
                game.rules = Rules::shared();
            }
            let site = (10 + far, 8);
            game.map.tiles.get_mut(&site).unwrap().continent = Some(continent);
            let colony = game.place_city(0, site, None);
            game.city_growth_surplus(0, colony, 100.0, 20.0, 1)
        };
        ((at(true) / at(false) - 1.0) * 100.0).round()
    };
    for (far, continent, stock, league) in [
        (7, 0, 0.0, 0.0),
        (8, 0, 0.0, 15.0),
        (7, 1, 15.0, 0.0),
        (8, 1, 15.0, 15.0),
    ] {
        let place = format!("{far} tiles, continent {continent}");
        assert_eq!(growth(false, far, continent), stock, "stock, {place}");
        assert_eq!(growth(true, far, continent), league, "league, {place}");
    }
}

#[cfg(any())]
fn medina_quarter_houses_every_district_and_insulae_the_first() {
    let housing = |card: &str, districts: usize| {
        gain(
            card,
            |game, city| {
                for district in ["campus", "holy_site", "theater_square"]
                    .iter()
                    .take(districts)
                {
                    install_test_district(game, city, district);
                }
            },
            |game, city| game.city_housing(&game.cities[&city]),
        )
    };
    for (districts, medina, insulae) in [(0, 0.0, 0.0), (1, 1.0, 1.0), (3, 3.0, 1.0)] {
        near(housing("medina_quarter", districts), medina, "Medina");
        near(housing("insulae", districts), insulae, "Insulae");
    }
}

#[cfg(any())]
fn praetorium_works_only_what_was_taken() {
    let faster = |taken: bool| {
        let at = |card: &str| {
            let (mut game, city) = holder(card);
            if taken {
                game.cities.get_mut(&city).unwrap().original_owner = 1;
            }
            game.city_yields(city).production
        };
        ((at("praetorium") / at("") - 1.0) * 100.0).round()
    };
    assert_eq!(faster(false), 0.0);
    assert_eq!(faster(true), 20.0);
}

#[cfg(any())]
fn field_medicine_heals_away_from_home_and_discipline_sees_further() {
    let heal = |home: bool| {
        gain(
            "battlefield_medicine",
            |game, _| {
                let at = if home { (11, 8) } else { (22, 8) };
                game.spawn_unit("warrior", 0, at);
            },
            |game, _| f64::from(game.unit_heal_rate(last_unit(game))),
        )
    };
    near(heal(false), 10.0, "neutral ground");
    near(heal(true), 0.0, "home");
    let sight = |unit: &str| {
        gain(
            "discipline",
            |game, _| {
                game.spawn_unit(unit, 0, (22, 8));
            },
            |game, _| f64::from(game.unit_sight(last_unit(game))),
        )
    };
    near(sight("scout"), 1.0, "a Scout");
    near(sight("warrior"), 0.0, "a Warrior");
}

#[cfg(any())]
fn religious_orders_carries_further_among_others() {
    let spread = |foreign: bool| {
        let at = |card: &str| {
            let (mut game, _) = holder(card);
            let unit = game.spawn_unit("missionary", 0, (22, 8));
            game.religious_spread_effect(&game.units[&unit], foreign).0
        };
        at("religious_orders") / at("")
    };
    near(spread(true), 1.5, "a foreign city");
    near(spread(false), 1.0, "a city at home");
}

#[cfg(any())]
fn raj_pays_by_the_route_and_not_by_the_city_state() {
    let rules = [Rules::shared(), Rules::better_balanced_game()];
    let paid = |effect: &str| {
        rules
            .each_ref()
            .map(|rules| rules.policies["raj"].effects.get(effect).copied())
    };
    assert_eq!(paid("suzerain_all_yields"), [Some(2.0), None]);
    let (mut game, city) = holder("raj");
    let state = 1;
    game.players[state].is_minor = true;
    let there = game.place_city(state, (16, 8), None);
    game.routes.push(TradeRoute {
        origin: city,
        dest: there,
        owner: 0,
        ends: game.turn + 30,
    });
    let with = game.city_yields(city);
    game.players[0].policies.clear();
    let without = game.city_yields(city);
    for (name, have, want) in [
        ("Gold", with.gold - without.gold, 2.0),
        ("Science", with.science - without.science, 2.0),
        ("Culture", with.culture - without.culture, 2.0),
        ("Faith", with.faith - without.faith, 2.0),
        ("Food", with.food - without.food, 1.0),
        ("Production", with.production - without.production, 1.0),
    ] {
        near(have, want, name);
    }
}
