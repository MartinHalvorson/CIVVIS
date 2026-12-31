//! What the league's buildings and districts pay beyond their own numbers.
use super::league_wonders_tests::{board, less, route, RULES};
use super::*;
use crate::setup::BaseRuleset;

/// `building` stands in `city`, with its district where it needs one.
fn build(g: &mut Game, city: u32, building: &str) {
    let building = Name::new(building);
    let district = g.rules.buildings[&building]
        .district
        .filter(|district| *district != crate::name!("city_center"));
    if let Some(district) = district {
        settle(g, city, district.as_str());
    }
    g.cities.get_mut(&city).unwrap().buildings.push(building);
    g.board_written();
}

/// `district` stands south-west of `city`.
fn settle(g: &mut Game, city: u32, district: &str) {
    let (district, at) = (Name::new(district), g.nbrs(g.cities[&city].pos)[4]);
    g.cities
        .get_mut(&city)
        .unwrap()
        .districts
        .insert(district, at);
    g.map.tiles.get_mut(&at).unwrap().district = Some(district);
    g.board_written();
}

/// What `building` in the Capital adds to a plot of `city` that `set` has prepared.
fn plot_gain(
    base: BaseRuleset,
    building: &str,
    city: usize,
    set: impl Fn(&mut crate::world::Tile),
) -> [f64; 6] {
    let (mut g, own, _) = board(base);
    let plot = g.nbrs(g.cities[&own[city]].pos)[1];
    set(g.map.tiles.get_mut(&plot).unwrap());
    g.board_written();
    let before = g.modeled_tile_yields(plot);
    build(&mut g, own[0], building);
    less(g.modeled_tile_yields(plot), before)
}

fn improved(name: &'static str) -> impl Fn(&mut crate::world::Tile) {
    move |tile| tile.improvement = Some(Name::new(name))
}

const NOTHING: [f64; 6] = [0.0; 6];
const FOOD: [f64; 6] = [1.0, 0.0, 0.0, 0.0, 0.0, 0.0];
const PRODUCTION: [f64; 6] = [0.0, 1.0, 0.0, 0.0, 0.0, 0.0];

#[test]
fn the_league_drops_only_the_river_requirement_on_both_mills() {
    for base in RULES {
        for (civ, mill, tech) in [
            ("Rome", "water_mill", "wheel"),
            ("Babylon", "palgum", "irrigation"),
        ] {
            let (mut g, [city, ..], _) = board(base);
            g.players[0].civ = civ.into();
            let at = g.cities[&city].pos;
            assert!(!g.map.tiles[&at].has_river());
            let item = Item::Building {
                building: Name::new(mill),
            };
            g.board_written();
            assert!(!g.can_produce(0, city, &item));
            g.players[0].techs.insert(Name::new(tech));
            g.board_written();
            assert_eq!(
                g.can_produce(0, city, &item),
                base.uses_bbg(),
                "{base:?} {mill}"
            );
            g.map.tiles.get_mut(&at).unwrap().riverside = true;
            g.board_written();
            assert!(g.can_produce(0, city, &item), "{base:?} {mill}");
            build(&mut g, city, mill);
            assert!(!g.can_produce(0, city, &item));
        }
    }
}

#[test]
fn a_water_mill_works_the_farms_of_its_city_in_the_league() {
    for base in RULES {
        let paid = if base.uses_bbg() { PRODUCTION } else { NOTHING };
        for improvement in ["farm", "terrace_farm"] {
            assert_eq!(
                plot_gain(base, "water_mill", 0, improved(improvement)),
                paid
            );
            assert_eq!(
                plot_gain(base, "water_mill", 1, improved(improvement)),
                NOTHING
            );
        }
        assert_eq!(plot_gain(base, "water_mill", 0, improved("mine")), NOTHING);
        assert_eq!(
            plot_gain(base, "water_mill", 0, |tile| {
                tile.improvement = Some(crate::name!("farm"));
                tile.pillaged = true;
            }),
            NOTHING
        );
        let wheat = plot_gain(base, "water_mill", 0, |tile| {
            tile.resource = Some(crate::name!("wheat"));
        });
        assert_eq!(wheat, if base.uses_bbg() { NOTHING } else { FOOD });
    }
}

#[test]
fn a_palgum_waters_other_improvements_than_farms_in_the_league() {
    for base in RULES {
        let league = base.uses_bbg();
        // A lake beside the plot gives it fresh water.
        let gain = |improvement: Option<&'static str>| {
            let (mut g, own, _) = board(base);
            let plot = g.nbrs(g.cities[&own[0]].pos)[1];
            let lake = g
                .nbrs(plot)
                .into_iter()
                .find(|at| g.wdist(*at, g.cities[&own[0]].pos) == 2)
                .unwrap();
            g.map.tiles.get_mut(&lake).unwrap().terrain = crate::name!("lake");
            g.map.tiles.get_mut(&plot).unwrap().improvement = improvement.map(Name::new);
            g.board_written();
            let before = g.modeled_tile_yields(plot);
            build(&mut g, own[0], "palgum");
            less(g.modeled_tile_yields(plot), before)
        };
        assert_eq!(gain(Some("farm")), if league { PRODUCTION } else { FOOD });
        assert_eq!(gain(Some("pasture")), FOOD);
        assert_eq!(gain(None), if league { NOTHING } else { FOOD });
    }
}

#[test]
fn a_shipyard_pays_more_on_the_leagues_coast() {
    for base in RULES {
        let league = base.uses_bbg();
        let coast = |improvement: Option<&'static str>| {
            plot_gain(base, "shipyard", 0, move |tile| {
                tile.terrain = crate::name!("coast");
                tile.improvement = improvement.map(Name::new);
            })[1]
        };
        assert_eq!(coast(None), if league { 2.0 } else { 1.0 });
        assert_eq!(coast(Some("fishery")), if league { 1.0 } else { 0.0 });
        assert_eq!(coast(Some("fishing_boats")), 0.0);
    }
}

#[test]
fn banks_and_exchanges_pay_on_routes_in_the_league() {
    for base in RULES {
        for (building, sent, received) in [
            ("bank", 2.0, 1.0),
            ("grand_bazaar", 2.0, 1.0),
            ("stock_exchange", 4.0, 2.0),
            ("market", 0.0, 0.0),
        ] {
            let gain = |ends: fn([u32; 3], u32) -> [u32; 2]| {
                let (mut g, own, abroad) = board(base);
                settle(&mut g, own[0], "commercial_hub");
                let [origin, dest] = ends(own, abroad);
                let sent = route(&g, origin, dest);
                let before = g.whole_route_yields(&sent);
                let home = g.cities.get_mut(&own[0]).unwrap();
                home.buildings.push(Name::new(building));
                g.board_written();
                less(g.whole_route_yields(&sent), before)
            };
            let gold = |amount: f64| {
                let amount = if base.uses_bbg() { amount } else { 0.0 };
                [0.0, 0.0, amount, 0.0, 0.0, 0.0]
            };
            assert_eq!(gain(|own, _| [own[0], own[1]]), gold(sent), "{building}");
            assert_eq!(gain(|own, abroad| [own[0], abroad]), gold(sent));
            assert_eq!(gain(|own, _| [own[1], own[0]]), gold(received));
            assert_eq!(gain(|own, abroad| [abroad, own[0]]), gold(received));
            assert_eq!(gain(|own, abroad| [own[1], abroad]), gold(0.0));
        }
    }
}

#[test]
fn the_leagues_districts_house_feed_and_teach_otherwise() {
    for base in RULES {
        let league = base.uses_bbg();
        let rules = Rules::base(base);
        for harbor in ["harbor", "cothon", "royal_navy_dockyard"] {
            let housing = rules.districts[&Name::new(harbor)].housing;
            assert_eq!(housing, if league { 1.0 } else { 0.0 }, "{harbor}");
        }
        let food = rules.districts["neighborhood"].yields.food;
        assert_eq!(food, if league { 2.0 } else { 0.0 });
        assert_eq!(
            rules.buildings["grand_bazaar"].trade_route_capacity,
            i32::from(league)
        );

        // Corps and Armies from an Ikanda: 5% and 5 more with each of four civics.
        let (mut g, own, _) = board(base);
        settle(&mut g, own[0], "ikanda");
        let discount = |g: &Game| g.formation_discount_pct(&g.cities[&own[0]], false);
        assert_eq!(discount(&g), if league { 5.0 } else { 25.0 });
        for (known, civic) in ["mercenaries", "nationalism", "mobilization", "ideology"]
            .into_iter()
            .enumerate()
        {
            g.players[0].civics.insert(Name::new(civic));
            let more = 5.0 * (known + 1) as f64;
            assert_eq!(discount(&g), if league { 5.0 + more } else { 25.0 });
        }

        let finished = |civ: &str, district: &str| {
            let (mut g, own, _) = board(base);
            let district = Name::new(district);
            g.players[0].civ = civ.to_string();
            g.players[0].techs.insert(crate::name!("iron_working"));
            g.players[0].civics.insert(crate::name!("drama_poetry"));
            g.cities.get_mut(&own[0]).unwrap().pop = 10;
            // Gaul's districts keep off the City Center, so the land reaches further.
            let (center, land) = (g.cities[&own[0]].pos, g.cities[&own[0]].owned_tiles.clone());
            let ring: Vec<Pos> = g.map.tiles.keys().copied().collect();
            for at in ring {
                if g.wdist(center, at) == 2 && !land.contains(&at) {
                    g.map.tiles.get_mut(&at).unwrap().owner_city = Some(own[0]);
                    g.cities.get_mut(&own[0]).unwrap().owned_tiles.push(at);
                }
            }
            for at in g.cities[&own[0]].owned_tiles.clone() {
                g.map.tiles.get_mut(&at).unwrap().hills = true;
            }
            g.board_written();
            let envoys = g.players[0].envoys_free;
            let pos = g.district_sites(own[0], district)[0];
            assert!(g.complete_item(0, own[0], &Item::District { district, pos }));
            let taught = g.players[0].techs.contains(&crate::name!("apprenticeship"));
            (g.players[0].envoys_free - envoys, taught)
        };
        let envoys = finished("Greece", "acropolis").0;
        assert_eq!(envoys, i64::from(!league));
        assert_eq!(finished("Gaul", "oppidum").1, !league);
    }
}

#[test]
fn nuclear_program_pays_the_leagues_research_labs() {
    for base in RULES {
        let (mut g, own, _) = board(base);
        settle(&mut g, own[0], "campus");
        for city in [own[0], own[1]] {
            let labs = crate::name!("research_lab");
            g.cities.get_mut(&city).unwrap().buildings.push(labs);
        }
        g.board_written();
        let science = |g: &Game, city: usize| g.city_yields(own[city]).science;
        let before = [science(&g, 0), science(&g, 1)];
        g.players[0].civics.insert(crate::name!("nuclear_program"));
        g.board_written();
        let gained = science(&g, 0) - before[0];
        // The city's Amenities take or give a share of it.
        let expected = if base.uses_bbg() { 2.0..4.0 } else { 0.0..1e-9 };
        assert!(expected.contains(&gained), "{base:?} {gained}");
        assert_eq!(science(&g, 1), before[1], "a Lab without a Campus");
    }
}
