//! What the league's Wonders pay, beside what the same ones pay in the game.
use super::*;
use crate::setup::{BaseRuleset, GameSpeed};

pub(super) const RULES: [BaseRuleset; 3] = [
    BaseRuleset::Civ6,
    BaseRuleset::Bbg,
    BaseRuleset::CplPractice,
];
const HOME: Pos = (8, 12);

/// Player 0's Capital at `HOME`, its second city six tiles off and its third
/// fourteen, and a city of player 1, on one continent of dry grass.
pub(super) fn board(base: BaseRuleset) -> (Game, [u32; 3], u32) {
    let mut g = Game::new_full(2, 40, 24, 86_941, 200, 0, false);
    g.base_ruleset = base;
    g.rules = Rules::base(base);
    g.game_speed = GameSpeed::Online;
    for pid in 0..2 {
        for unit in g.player_unit_ids(pid) {
            g.remove_unit(unit);
        }
        g.players[pid].civ = "Rome".to_string();
    }
    let everywhere: Vec<Pos> = g.map.tiles.keys().copied().collect();
    for pos in everywhere {
        let mut tile = crate::world::Tile::new(pos);
        tile.terrain = crate::name!("grassland");
        tile.continent = Some(1);
        *g.map.tiles.get_mut(&pos).unwrap() = tile;
    }
    let own = [HOME, (14, 12), (22, 12)].map(|at| g.place_city(0, at, None));
    let abroad = g.place_city(1, (30, 12), None);
    g.record_contact(0, 1);
    (g, own, abroad)
}

/// `wonder` stands in `city`, on the plot north-east of it.
fn place(g: &mut Game, city: u32, wonder: &str) -> Pos {
    let (wonder, at) = (Name::new(wonder), g.nbrs(g.cities[&city].pos)[0]);
    let owner = g.cities.get_mut(&city).unwrap();
    owner.wonders.insert(wonder, at);
    g.map.tiles.get_mut(&at).unwrap().wonder = Some(wonder);
    g.board_written();
    at
}

fn finish(g: &mut Game, city: u32, wonder: &str) {
    let at = place(g, city, wonder);
    let spec = g.rules.wonders[&Name::new(wonder)].clone();
    let owner = g.cities[&city].owner;
    g.apply_wonder_completion_effects(owner, city, wonder, at, &spec);
}

pub(super) fn less(after: Yields, before: Yields) -> [f64; 6] {
    [
        after.food - before.food,
        after.production - before.production,
        after.gold - before.gold,
        after.science - before.science,
        after.culture - before.culture,
        after.faith - before.faith,
    ]
}

/// What `wonder` in the Capital adds to a plot with that feature beside `city`.
fn plot_gain(base: BaseRuleset, wonder: &str, city: usize, feature: &str) -> [f64; 6] {
    let (mut g, own, _) = board(base);
    let plot = g.nbrs(g.cities[&own[city]].pos)[3];
    let tile = g.map.tiles.get_mut(&plot).unwrap();
    if feature == "lake" {
        tile.terrain = crate::name!("lake");
    } else {
        tile.feature = Some(Name::new(feature));
    }
    g.board_written();
    let before = g.modeled_tile_yields(plot);
    place(&mut g, own[0], wonder);
    less(g.modeled_tile_yields(plot), before)
}

#[test]
fn plots_of_the_whole_empire_are_paid_in_the_league() {
    for base in RULES {
        let league = base.uses_bbg();
        for city in [0, 2] {
            let at_home = city == 0;
            let jungle = match (league, at_home) {
                (true, _) => [0.0, 1.0, 0.0, 0.0, 1.0, 0.0],
                (false, true) => [0.0, 1.0, 0.0, 0.0, 2.0, 0.0],
                (false, false) => [0.0; 6],
            };
            assert_eq!(plot_gain(base, "chichen_itza", city, "jungle"), jungle);
            assert_eq!(plot_gain(base, "chichen_itza", city, "forest"), [0.0; 6]);

            let culture = if league { 2.0 } else { 0.0 };
            let lake = [1.0, 1.0, 0.0, 0.0, culture, 0.0];
            assert_eq!(plot_gain(base, "huey_teocalli", city, "lake"), lake);

            let each = if league { 1.0 } else { 0.0 };
            for plain in ["floodplains", "grassland_floodplains", "plains_floodplains"] {
                let mont = [each, 0.0, 0.0, 0.0, each, 0.0];
                assert_eq!(plot_gain(base, "mont_st_michel", city, plain), mont);
                let bath = [if at_home { each } else { 0.0 }, 0.0, 0.0, 0.0, 0.0, 0.0];
                assert_eq!(plot_gain(base, "great_bath", city, plain), bath);
            }
        }
    }
}

pub(super) fn route(g: &Game, origin: u32, dest: u32) -> TradeRoute {
    TradeRoute {
        origin,
        dest,
        owner: g.cities[&origin].owner,
        ends: g.turn + 30,
    }
}

/// What `wonder` in `city` adds to a route from `origin` to `dest`.
fn route_gain(
    base: BaseRuleset,
    wonder: &str,
    ends: impl Fn([u32; 3], u32) -> [u32; 3],
) -> [f64; 6] {
    let (mut g, own, abroad) = board(base);
    let [city, origin, dest] = ends(own, abroad);
    let sent = route(&g, origin, dest);
    let before = g.whole_route_yields(&sent);
    place(&mut g, city, wonder);
    less(g.whole_route_yields(&sent), before)
}

#[test]
fn sankore_pays_each_route_of_its_owner_in_the_league() {
    let sankore = "university_of_sankore";
    for base in RULES {
        let league = base.uses_bbg();
        let paid = if league {
            [0.0, 0.0, 2.0, 1.0, 0.0, 0.0]
        } else {
            [0.0; 6]
        };
        // Neither end is the city with the Wonder.
        assert_eq!(
            route_gain(base, sankore, |own, _| [own[0], own[1], own[2]]),
            paid
        );
        assert_eq!(
            route_gain(base, sankore, |own, abroad| [own[0], own[1], abroad]),
            paid
        );
        // Its own city gets the stock 2 Science and 1 Faith on top.
        let here = route_gain(base, sankore, |own, _| [own[0], own[1], own[0]]);
        assert_eq!(here, [0.0, 0.0, paid[2], paid[3] + 2.0, 0.0, 1.0]);
        // Others keep the Gold and lose the Science.
        let theirs = route_gain(base, sankore, |own, abroad| [own[0], abroad, own[0]]);
        assert_eq!(
            theirs,
            [0.0, 0.0, 1.0, if league { 0.0 } else { 1.0 }, 0.0, 0.0]
        );
    }
}

#[test]
fn the_colossus_pays_both_ends_of_a_foreign_route_in_the_league() {
    for base in RULES {
        let gold = if base.uses_bbg() { 2.0 } else { 0.0 };
        let theirs = route_gain(base, "colossus", |own, abroad| [own[0], abroad, own[0]]);
        assert_eq!(theirs, [0.0, 0.0, gold, 0.0, 0.0, 0.0]);
        let ours = route_gain(base, "colossus", |own, _| [own[0], own[1], own[0]]);
        assert_eq!(ours, [0.0; 6]);

        let hosting = |wonder: bool, hosts: bool| {
            let (mut g, own, abroad) = board(base);
            if wonder {
                place(&mut g, own[0], "colossus");
            }
            if hosts {
                let sent = route(&g, abroad, own[0]);
                g.routes.push(sent);
            }
            g.board_written();
            g.city_yields(own[0]).gold
        };
        let hosted = hosting(true, true) - hosting(true, false) - hosting(false, true)
            + hosting(false, false);
        // The city's own percentages apply to it too.
        assert!(
            (hosted - gold).abs() < 0.25 * gold + 1e-9,
            "{base:?} {hosted}"
        );
    }
}

#[test]
fn route_wonders_grant_the_leagues_capacity_and_traders() {
    for base in RULES {
        let league = base.uses_bbg();
        for (wonder, capacity, traders) in [
            (
                "great_zimbabwe",
                if league { 2 } else { 1 },
                if league { 2 } else { 0 },
            ),
            ("university_of_sankore", i64::from(league), 0),
            ("colossus", 1, 1),
        ] {
            let (mut g, own, _) = board(base);
            // Without it nobody has a Trade Route, whatever they built.
            g.players[0].civics.insert(crate::name!("foreign_trade"));
            let before = g.trade_capacity(0);
            finish(&mut g, own[0], wonder);
            assert_eq!(g.trade_capacity(0) - before, capacity, "{wonder}");
            let units = g.units.values().filter(|unit| unit.kind == "trader");
            assert_eq!(units.count(), traders, "{wonder}");
        }
    }
}

#[test]
fn the_hanging_gardens_house_the_cities_near_them_in_the_league() {
    for base in RULES {
        let (mut g, own, abroad) = board(base);
        let all = [own[0], own[1], own[2], abroad];
        let housing = |g: &Game| all.map(|city| g.city_housing(&g.cities[&city]));
        let before = housing(&g);
        place(&mut g, own[0], "hanging_gardens");
        let after = housing(&g);
        let gained: Vec<f64> = after
            .iter()
            .zip(before)
            .map(|(now, was)| now - was)
            .collect();
        // Its own city: 2 in the game, and 1 of its own and 1 as a neighbor in the league.
        // The second city is five or six tiles from the plot, the third over ten.
        let near = if base.uses_bbg() { 1.0 } else { 0.0 };
        let expected = [2.0, near, 0.0, 0.0];
        assert_eq!(gained, expected);
    }
}

#[test]
fn the_taj_mahal_pays_gold_in_a_golden_age_in_the_league() {
    for base in RULES {
        for (age, golden) in [
            ("normal", false),
            ("dark", false),
            ("golden", true),
            ("heroic", true),
        ] {
            let (mut g, own, _) = board(base);
            g.players[0].age = age.to_string();
            g.board_written();
            let before = g.city_yields(own[2]).gold;
            place(&mut g, own[0], "taj_mahal");
            let after = g.city_yields(own[2]).gold;
            let share = if base.uses_bbg() && golden { 1.1 } else { 1.0 };
            assert!((after - before * share).abs() < 1e-9, "{base:?} {age}");
        }
    }
}

#[test]
fn the_research_station_doubles_on_tundra_in_the_league_and_on_snow_elsewhere() {
    // What it adds to the Production of a city, as a share, with this ground around it.
    let gain = |base: BaseRuleset, terrain: &str| {
        let (mut g, own, _) = board(base);
        place(&mut g, own[0], "amundsen_scott_research_station");
        for plot in g.nbrs(g.cities[&own[2]].pos) {
            let tile = g.map.tiles.get_mut(&plot).unwrap();
            tile.terrain = Name::new(terrain);
            assert_eq!(tile.owner_city, Some(own[2]));
        }
        g.board_written();
        let mut without = g.clone();
        without.cities.get_mut(&own[0]).unwrap().wonders.clear();
        without.board_written();
        g.city_yields(own[2]).production / without.city_yields(own[2]).production - 1.0
    };
    for base in RULES {
        // The city's other percentages are the same on any ground.
        let plain = gain(base, "grassland");
        assert!(plain > 0.05, "{base:?} {plain}");
        for terrain in ["tundra", "snow"] {
            let doubled = base.uses_bbg() == (terrain == "tundra");
            let times = gain(base, terrain) / plain;
            let expected = if doubled { 2.0 } else { 1.0 };
            assert!(
                (times - expected).abs() < 0.05,
                "{base:?} {terrain} {times}"
            );
        }
    }
}

#[test]
fn orszaghaz_brings_envoys_influence_and_favor_in_the_league() {
    for base in RULES {
        let league = base.uses_bbg();
        let (mut g, own, _) = board(base);
        g.players[0].government = Some("chiefdom".into());
        let mut without = g.clone();
        let envoys = g.players[0].envoys_free;
        finish(&mut g, own[0], "orszaghaz");
        assert_eq!(
            g.players[0].envoys_free - envoys,
            if league { 2 } else { 0 }
        );
        let favor = if league { 4.0 } else { 2.0 };
        assert_eq!(g.suzerain_diplomatic_favor_per_turn(0), favor);
        without.process_influence(0);
        g.process_influence(0);
        let share = g.players[0].influence / without.players[0].influence;
        assert_eq!(share, if league { 1.5 } else { 1.0 });
    }
}

#[test]
fn the_grants_on_completion_are_the_leagues() {
    for base in RULES {
        let league = base.uses_bbg();
        let count = |wonder: &str, kind: &str| {
            let (mut g, own, _) = board(base);
            finish(&mut g, own[0], wonder);
            g.units.values().filter(|unit| unit.kind == kind).count()
        };
        assert_eq!(count("pyramids", "builder"), usize::from(!league));
        assert_eq!(
            count("sydney_opera_house", "rock_band"),
            if league { 2 } else { 0 }
        );
        for wonder in ["cristo_redentor", "st_basils_cathedral"] {
            let (mut g, own, _) = board(base);
            finish(&mut g, own[0], wonder);
            let relics = g.players[0].great_work_pieces.iter();
            let relics = relics.filter(|piece| piece.kind == "relic").count();
            assert_eq!(relics, usize::from(league), "{wonder}");
        }
    }
}

#[test]
fn promotions_go_to_land_units_or_to_ships_in_the_league() {
    for base in RULES {
        let league = base.uses_bbg();
        for (wonder, land, sea) in [
            ("terracotta_army", true, !league),
            ("torre_de_belem", false, league),
        ] {
            let (mut g, own, _) = board(base);
            let site = g.nbrs(HOME)[0];
            g.map.tiles.get_mut(&site).unwrap().terrain = if wonder == "torre_de_belem" {
                crate::name!("coast")
            } else {
                crate::name!("grassland")
            };
            let warrior = g.spawn_test_unit("warrior", 0, HOME);
            let galley = g.spawn_test_unit("galley", 0, HOME);
            let builder = g.spawn_test_unit("builder", 0, HOME);
            let spec = g.rules.wonders[&Name::new(wonder)].clone();
            g.promote_for_wonder(0, &spec);
            let ready = |unit: u32| g.units[&unit].xp > 0;
            assert_eq!(ready(warrior), land, "{base:?} {wonder}");
            assert_eq!(ready(galley), sea, "{base:?} {wonder}");
            assert!(!ready(builder));
            assert!(g.cities[&own[0]].wonders.is_empty());
        }
    }
}

#[test]
fn the_venetian_arsenal_speeds_ships_in_every_city_and_copies_none_in_the_league() {
    for base in RULES {
        let league = base.uses_bbg();
        let (mut g, own, _) = board(base);
        let speed = |g: &Game, kind: &str| {
            let unit = Name::new(kind);
            g.item_prod_mult(0, own[2], Some(&Item::Unit { unit }))
        };
        let ships = ["galley", "frigate", "privateer", "aircraft_carrier"];
        let before = ships.map(|ship| speed(&g, ship));
        let warrior = speed(&g, "warrior");
        place(&mut g, own[0], "venetian_arsenal");
        for (ship, before) in ships.iter().zip(before) {
            let gained = speed(&g, ship) - before;
            assert!(
                (gained - if league { 0.75 } else { 0.0 }).abs() < 1e-9,
                "{ship}"
            );
            assert_eq!(g.arsenal_copies(0, Name::new(ship)), !league, "{ship}");
        }
        assert_eq!(speed(&g, "warrior"), warrior);
    }
}
