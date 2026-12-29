//! The beliefs of the rules league games are played on, each beside the game's own.

use super::*;
use crate::setup::BaseRuleset;

mod older;

const HOME: Pos = (6, 8);
const AWAY: Pos = (16, 8);
const STOCK: BaseRuleset = BaseRuleset::Civ6;
const LEAGUE: BaseRuleset = BaseRuleset::Bbg;

/// Bare flat grassland with a city of each player on it.
fn board(base_ruleset: BaseRuleset) -> (Game, u32, u32) {
    let mut g = Game::new_with(GameOptions {
        base_ruleset,
        barbarians: false,
        ..GameOptions::new(2, 24, 16, 311, 200, 0)
    });
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.map.clear_rivers();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
        tile.hills = false;
        tile.owner_city = None;
    }
    for player in g.players.iter_mut() {
        player.civ = "Rome".into();
    }
    let ours = g.found_city_for(0, HOME, None);
    let theirs = g.found_city_for(1, AWAY, None);
    g.record_contact(0, 1);
    g.board_written();
    (g, ours, theirs)
}

fn change(g: &Game, how: impl FnOnce(&mut Game)) -> Game {
    let mut changed = g.clone();
    how(&mut changed);
    changed.board_written();
    changed
}

fn with_pantheon(g: &Game, belief: &str) -> Game {
    change(g, |g| g.players[0].pantheon = Some(belief.into()))
}

/// The first player's religion, which every city on the list follows whole.
fn with_religion(g: &Game, belief: &str, cities: &[u32]) -> Game {
    change(g, |g| {
        g.players[0].religion = Some("Test Faith".into());
        g.players[0].religion_beliefs = vec![Name::new(belief)];
        for city in cities {
            let city = g.cities.get_mut(city).unwrap();
            city.pressure.insert("Test Faith".into(), 1_000.0);
            city.atheist_pressure = 0.0;
        }
    })
}

/// The same board without the belief.
fn unbelieving(g: &Game) -> Game {
    change(g, |g| {
        g.players[0].pantheon = None;
        g.players[0].religion_beliefs.clear();
    })
}

fn round(more: f64) -> f64 {
    (more * 1e6).round() / 1e6
}

fn less(with: Yields, bare: Yields) -> Yields {
    Yields {
        food: round(with.food - bare.food),
        production: round(with.production - bare.production),
        gold: round(with.gold - bare.gold),
        science: round(with.science - bare.science),
        culture: round(with.culture - bare.culture),
        faith: round(with.faith - bare.faith),
    }
}

/// What the belief adds to the city.
fn gained(g: &Game, cid: u32) -> Yields {
    less(g.city_yields(cid), unbelieving(g).city_yields(cid))
}

fn paid(pairs: &[(&str, f64)]) -> Yields {
    let mut yields = Yields::default();
    for &(name, amount) in pairs {
        match name {
            "food" => yields.food += amount,
            "production" => yields.production += amount,
            "gold" => yields.gold += amount,
            "science" => yields.science += amount,
            "culture" => yields.culture += amount,
            "faith" => yields.faith += amount,
            _ => panic!("{name}"),
        }
    }
    yields
}

fn district(g: &mut Game, cid: u32, district: &str, buildings: &[&str]) -> Pos {
    let position = install_test_district(g, cid, district);
    let city = g.cities.get_mut(&cid).unwrap();
    city.buildings
        .extend(buildings.iter().map(|building| Name::new(building)));
    g.board_written();
    position
}

type Pay = &'static [(&'static str, f64)];

/// (belief, feature, resource, improvement, the game's pay, the league's).
type Plot = (
    &'static str,
    Option<&'static str>,
    Option<&'static str>,
    Option<&'static str>,
    Pay,
    Pay,
);

const PLOTS: [Plot; 17] = [
    (
        "fertility_rites",
        None,
        Some("wheat"),
        None,
        &[],
        &[("food", 1.0)],
    ),
    (
        "fertility_rites",
        None,
        Some("cattle"),
        Some("pasture"),
        &[],
        &[("food", 1.0)],
    ),
    (
        "fertility_rites",
        None,
        Some("sheep"),
        Some("pasture"),
        &[],
        &[],
    ),
    (
        "goddess_of_the_hunt",
        None,
        Some("deer"),
        Some("camp"),
        &[("food", 1.0), ("production", 1.0)],
        &[("food", 1.0), ("gold", 2.0)],
    ),
    (
        "stone_circles",
        None,
        Some("stone"),
        Some("quarry"),
        &[("faith", 2.0)],
        &[("faith", 1.0), ("production", 1.0)],
    ),
    (
        "religious_idols",
        None,
        Some("copper"),
        Some("mine"),
        &[("faith", 2.0)],
        &[("faith", 3.0), ("gold", 3.0)],
    ),
    (
        "god_of_healing",
        None,
        None,
        Some("fishing_boats"),
        &[],
        &[("culture", 1.0)],
    ),
    (
        "lady_of_the_reeds_and_marshes",
        Some("marsh"),
        None,
        None,
        &[("production", 2.0)],
        &[("production", 1.0)],
    ),
    (
        "lady_of_the_reeds_and_marshes",
        Some("oasis"),
        None,
        None,
        &[("production", 2.0)],
        &[("production", 1.0)],
    ),
    (
        "lady_of_the_reeds_and_marshes",
        Some("floodplains"),
        None,
        None,
        &[("production", 2.0)],
        &[],
    ),
    (
        "lady_of_the_reeds_and_marshes",
        Some("floodplains"),
        None,
        Some("farm"),
        &[("production", 2.0)],
        &[("production", 1.0)],
    ),
    (
        "lady_of_the_reeds_and_marshes",
        Some("plains_floodplains"),
        None,
        Some("farm"),
        &[],
        &[("production", 1.0)],
    ),
    (
        "lady_of_the_reeds_and_marshes",
        Some("grassland_floodplains"),
        None,
        None,
        &[],
        &[],
    ),
    (
        "goddess_of_fire",
        Some("geothermal_fissure"),
        None,
        None,
        &[("faith", 2.0)],
        &[("faith", 3.0)],
    ),
    (
        "goddess_of_fire",
        Some("volcanic_soil"),
        None,
        None,
        &[("faith", 2.0)],
        &[("faith", 1.0)],
    ),
    ("goddess_of_fire", None, None, None, &[], &[]),
    ("earth_goddess", None, None, None, &[], &[]),
];

/// A citizen works the plot, and both ways of adding a city's tiles up agree.
#[cfg(any())]
fn a_league_pantheon_pays_its_own_plots() {
    for (belief, feature, resource, improvement, stock, league) in PLOTS {
        for (rules, pay) in [(STOCK, stock), (LEAGUE, league)] {
            let (mut g, cid, _) = board(rules);
            let plot = g.nbrs(HOME)[0];
            let tile = g.map.tiles.get_mut(&plot).unwrap();
            tile.feature = feature.map(Name::new);
            tile.resource = resource.map(Name::new);
            tile.improvement = improvement.map(Name::new);
            g.players[0]
                .citizen_locks
                .entry(cid)
                .or_default()
                .insert(plot);
            let g = with_pantheon(&g, belief);
            let case = format!("{belief} {feature:?} {resource:?} {improvement:?} {rules:?}");
            assert_eq!(gained(&g, cid), paid(pay), "{case}");
            assert_eq!(
                less(
                    g.workable_tile_yields(plot),
                    unbelieving(&g).workable_tile_yields(plot)
                ),
                paid(pay),
                "{case}, the plot by itself"
            );
        }
    }
}

#[cfg(any())]
fn a_volcano_pays_the_plots_around_it_on_top_of_their_own_faith() {
    for (rules, bare, soil) in [(STOCK, 0.0, 2.0), (LEAGUE, 2.0, 3.0)] {
        for (feature, faith) in [(None, bare), (Some("volcanic_soil"), soil)] {
            let (mut g, cid, _) = board(rules);
            let volcano = (HOME.0 + 2, HOME.1);
            let plot = g
                .nbrs(HOME)
                .into_iter()
                .find(|&at| g.wdist(at, volcano) == 1)
                .unwrap();
            let tile = g.map.tiles.get_mut(&volcano).unwrap();
            tile.terrain = crate::name!("mountain");
            tile.feature = Some(crate::name!("volcano"));
            g.map.tiles.get_mut(&plot).unwrap().feature = feature.map(Name::new);
            g.players[0]
                .citizen_locks
                .entry(cid)
                .or_default()
                .insert(plot);
            let g = with_pantheon(&g, "goddess_of_fire");
            assert_eq!(
                gained(&g, cid),
                paid(&[("faith", faith)]),
                "{rules:?} {feature:?}"
            );
        }
    }
}

/// Charming is an Appeal of 2 and Breathtaking of 4, and the league leaves the City
/// Center out.
#[cfg(any())]
fn earth_goddess_asks_the_league_for_a_charming_plot() {
    for woods in 0..=5_usize {
        for rules in [STOCK, LEAGUE] {
            let (mut g, cid, _) = board(rules);
            let plot = g.nbrs(HOME)[0];
            let around: Vec<Pos> = g.nbrs(plot).into_iter().filter(|&at| at != HOME).collect();
            for at in around.iter().take(woods) {
                g.map.tiles.get_mut(at).unwrap().feature = Some(crate::name!("forest"));
            }
            g.players[0]
                .citizen_locks
                .entry(cid)
                .or_default()
                .insert(plot);
            let g = with_pantheon(&g, "earth_goddess");
            let appeal = g.tile_appeal(plot);
            let asked = if rules == LEAGUE { 2 } else { 4 };
            let faith = f64::from(u8::from(appeal >= asked));
            let gained = less(
                g.workable_tile_yields(plot),
                unbelieving(&g).workable_tile_yields(plot),
            );
            assert_eq!(
                gained,
                paid(&[("faith", faith)]),
                "{rules:?}, Appeal {appeal}"
            );
        }
    }
    for (rules, faith) in [(STOCK, 1.0), (LEAGUE, 0.0)] {
        let (mut g, _, _) = board(rules);
        for at in g.nbrs(HOME) {
            g.map.tiles.get_mut(&at).unwrap().feature = Some(crate::name!("forest"));
        }
        let g = with_pantheon(&g, "earth_goddess");
        assert!(g.tile_appeal(HOME) >= 4);
        let gained = less(
            g.workable_tile_yields(HOME),
            unbelieving(&g).workable_tile_yields(HOME),
        );
        assert_eq!(
            gained,
            paid(&[("faith", faith)]),
            "{rules:?}, the City Center"
        );
    }
}

#[cfg(any())]
fn a_league_city_center_on_floodplains_counts_as_improved() {
    for (rules, production) in [(STOCK, 0.0), (LEAGUE, 1.0)] {
        let (mut g, cid, _) = board(rules);
        g.map.tiles.get_mut(&HOME).unwrap().feature = Some(crate::name!("grassland_floodplains"));
        let g = with_pantheon(&g, "lady_of_the_reeds_and_marshes");
        assert_eq!(
            gained(&g, cid),
            paid(&[("production", production)]),
            "{rules:?}"
        );
    }
}

/// (belief, district, its buildings, class, the game's points, the league's).
type Points = (
    &'static str,
    &'static str,
    &'static [&'static str],
    &'static str,
    f64,
    f64,
);

const POINTS: [Points; 14] = [
    ("divine_spark", "campus", &[], "scientist", 0.0, 1.0),
    (
        "divine_spark",
        "campus",
        &["library"],
        "scientist",
        1.0,
        1.0,
    ),
    ("divine_spark", "holy_site", &[], "prophet", 1.0, 1.0),
    ("divine_spark", "theater_square", &[], "writer", 0.0, 0.0),
    (
        "divine_spark",
        "theater_square",
        &["amphitheater"],
        "writer",
        1.0,
        1.0,
    ),
    (
        "divine_spark",
        "industrial_zone",
        &["workshop"],
        "engineer",
        0.0,
        1.0,
    ),
    ("god_of_war", "encampment", &[], "general", 0.0, 0.0),
    (
        "god_of_war",
        "encampment",
        &["barracks"],
        "general",
        0.0,
        1.0,
    ),
    ("god_of_war", "encampment", &["stable"], "general", 0.0, 1.0),
    (
        "god_of_war",
        "encampment",
        &["stable", "military_academy"],
        "general",
        0.0,
        2.0,
    ),
    ("god_of_war", "harbor", &["lighthouse"], "admiral", 0.0, 1.0),
    (
        "god_of_war",
        "harbor",
        &["lighthouse", "seaport"],
        "admiral",
        0.0,
        2.0,
    ),
    (
        "god_of_war",
        "commercial_hub",
        &["market"],
        "merchant",
        0.0,
        1.0,
    ),
    (
        "god_of_war",
        "commercial_hub",
        &["market", "stock_exchange"],
        "merchant",
        0.0,
        2.0,
    ),
];

#[cfg(any())]
fn league_pantheons_pay_great_person_points_by_building() {
    for (belief, home, buildings, class, stock, league) in POINTS {
        for (rules, points) in [(STOCK, stock), (LEAGUE, league)] {
            let (mut g, cid, _) = board(rules);
            district(&mut g, cid, home, buildings);
            let g = with_pantheon(&g, belief);
            let of = |g: &Game| {
                let all = g.great_person_points_per_turn(0);
                all.get(class).copied().unwrap_or(0.0)
            };
            let more = round(of(&g) - of(&unbelieving(&g)));
            assert_eq!(
                more, points,
                "{belief} {home} {buildings:?} {class} {rules:?}"
            );
        }
    }
}

/// (belief, terrain, feature, hills, river, the game's Faith, the league's), for one
/// plot beside the Holy Site.
type Ring = (
    &'static str,
    &'static str,
    Option<&'static str>,
    bool,
    bool,
    f64,
    f64,
);

const RINGS: [Ring; 8] = [
    ("desert_folklore", "desert", None, true, false, 1.0, 1.0),
    (
        "dance_of_the_aurora",
        "tundra",
        None,
        false,
        false,
        1.0,
        1.0,
    ),
    ("dance_of_the_aurora", "tundra", None, true, false, 1.0, 0.0),
    (
        "sacred_path",
        "grassland",
        Some("jungle"),
        false,
        false,
        1.0,
        1.0,
    ),
    (
        "sacred_path",
        "grassland",
        Some("forest"),
        false,
        false,
        0.0,
        1.0,
    ),
    (
        "sacred_path",
        "grassland",
        Some("marsh"),
        false,
        false,
        0.0,
        1.0,
    ),
    ("river_goddess", "grassland", None, false, false, 0.0, 0.0),
    ("river_goddess", "grassland", None, false, true, 0.0, 1.0),
];

#[cfg(any())]
fn league_pantheons_pay_a_holy_site_for_other_ground() {
    for (belief, terrain, feature, hills, river, stock, league) in RINGS {
        for (rules, faith) in [(STOCK, stock), (LEAGUE, league)] {
            let (mut g, cid, _) = board(rules);
            let site = district(&mut g, cid, "holy_site", &[]);
            let beside = g.nbrs(site).into_iter().find(|&at| at != HOME).unwrap();
            let tile = g.map.tiles.get_mut(&beside).unwrap();
            tile.terrain = Name::new(terrain);
            tile.feature = feature.map(Name::new);
            tile.hills = hills;
            if river {
                g.map.tiles.get_mut(&site).unwrap().river_edges =
                    [true, false, false, false, false, false];
            }
            let g = with_pantheon(&g, belief);
            let of = |g: &Game| g.district_yields(crate::name!("holy_site"), site).faith;
            let more = round(of(&g) - of(&unbelieving(&g)));
            assert_eq!(
                more, faith,
                "{belief} {terrain} {feature:?} {hills} {rules:?}"
            );
        }
    }
    for (rules, amenities, housing) in [(STOCK, 2.0, 2.0), (LEAGUE, 1.0, 0.0)] {
        let (mut g, cid, _) = board(rules);
        let site = district(&mut g, cid, "holy_site", &[]);
        g.map.tiles.get_mut(&site).unwrap().river_edges = [true, false, false, false, false, false];
        let g = with_pantheon(&g, "river_goddess");
        let bare = unbelieving(&g);
        let of = |g: &Game| {
            (
                g.district_amenity(crate::name!("holy_site"), site),
                g.district_housing(crate::name!("holy_site"), site),
            )
        };
        let (with, without) = (of(&g), of(&bare));
        assert_eq!(
            (with.0 - without.0, with.1 - without.1),
            (amenities, housing),
            "{rules:?}"
        );
    }
}

#[cfg(any())]
fn league_fertility_rites_houses_a_city_without_fresh_water() {
    for (rules, river, housing) in [
        (STOCK, false, 0.0),
        (STOCK, true, 0.0),
        (LEAGUE, false, 2.0),
        (LEAGUE, true, 0.0),
    ] {
        let (mut g, cid, _) = board(rules);
        g.map.tiles.get_mut(&HOME).unwrap().river_edges =
            [river, false, false, false, false, false];
        let g = with_pantheon(&g, "fertility_rites");
        let of = |g: &Game| g.city_housing(&g.cities[&cid]);
        assert_eq!(
            of(&g) - of(&unbelieving(&g)),
            housing,
            "{rules:?} river={river}"
        );
    }
}

/// The game's Builder and Settler go, and Initiation Rites brings a Warrior, or the
/// unit a civilization has in its place.
#[cfg(any())]
fn a_league_pantheon_brings_its_own_unit() {
    for (civ, belief, stock, league) in [
        ("Rome", "fertility_rites", Some("builder"), None),
        ("Rome", "religious_settlements", Some("settler"), None),
        ("Rome", "initiation_rites", None, Some("warrior")),
        ("Aztec", "initiation_rites", None, Some("eagle_warrior")),
    ] {
        for (rules, unit) in [(STOCK, stock), (LEAGUE, league)] {
            let (mut g, _, _) = board(rules);
            g.players[0].civ = civ.into();
            g.players[0].faith = 25.0;
            g.board_written();
            g.do_choose_pantheon(0, belief).unwrap();
            let brought: Vec<&str> = g.units.values().map(|unit| unit.kind.as_str()).collect();
            assert_eq!(
                brought,
                unit.into_iter().collect::<Vec<_>>(),
                "{civ} {belief} {rules:?}"
            );
        }
    }
}

#[cfg(any())]
fn league_religious_settlements_open_a_city_with_more_land() {
    for (civ, rules, tiles) in [
        ("Rome", STOCK, 7),
        ("Rome", LEAGUE, 9),
        ("Russia", STOCK, 12),
        ("Russia", LEAGUE, 14),
    ] {
        let (g, cid, _) = board(rules);
        let mut g = with_pantheon(&g, "religious_settlements");
        g.players[0].civ = civ.into();
        g.board_written();
        let new = g.found_city_for(0, (6, 2), None);
        assert_eq!(g.cities[&new].owned_tiles.len(), tiles, "{civ} {rules:?}");
        let settler = Item::Unit {
            unit: crate::name!("settler"),
        };
        let faster = g.item_prod_mult(0, cid, Some(&settler))
            - unbelieving(&g).item_prod_mult(0, cid, Some(&settler));
        let more = if rules == LEAGUE { 0.2 } else { 0.0 };
        assert_eq!(round(faster), more, "{civ} {rules:?}");
    }
}

/// Both ways of counting the resource, for one improved source.
#[cfg(any())]
fn league_god_of_craftsmen_mines_one_more() {
    for (rules, more) in [(STOCK, 0.0), (LEAGUE, 1.0)] {
        let (mut g, _, _) = board(rules);
        let plot = g.nbrs(HOME)[0];
        let tile = g.map.tiles.get_mut(&plot).unwrap();
        tile.resource = Some(crate::name!("iron"));
        tile.improvement = Some(crate::name!("mine"));
        g.players[0].techs.insert(crate::name!("bronze_working"));
        let g = with_pantheon(&g, "god_of_craftsmen");
        let bare = unbelieving(&g);
        let of = |g: &Game| g.modeled_strategic_resource_rate(0, "iron");
        assert!(of(&bare) > 0.0);
        assert_eq!(of(&g) - of(&bare), more, "{rules:?}");
        let banked = |g: &Game| {
            let mut g = g.clone();
            g.process_strategic_resources(0);
            g.strategic_stockpile(0, crate::name!("iron"))
        };
        assert_eq!(banked(&g) - banked(&bare), more, "{rules:?}, a turn of it");
    }
}

#[cfg(any())]
fn league_initiation_rites_pay_for_a_trained_unit() {
    for (rules, unit, share) in [
        (STOCK, "warrior", 0.0),
        (LEAGUE, "warrior", 0.25),
        (LEAGUE, "builder", 0.0),
    ] {
        let (g, cid, _) = board(rules);
        let mut g = with_pantheon(&g, "initiation_rites");
        let item = Item::Unit {
            unit: Name::new(unit),
        };
        let cost = g.item_cost(&item);
        let before = g.players[0].faith;
        assert!(g.complete_item(0, cid, &item));
        assert_eq!(
            round(g.players[0].faith - before),
            round(cost * share),
            "{rules:?} {unit}"
        );
    }
}

/// Two cities of ours and one of theirs follow the religion.
#[cfg(any())]
fn league_founder_beliefs_pay_for_theology_and_for_followers_abroad() {
    // (belief, Theology, the game's pay, the league's).
    let cases: [(&str, bool, Pay, Pay); 6] = [
        ("tithe", false, &[("gold", 6.0)], &[("gold", 4.0)]),
        ("tithe", true, &[("gold", 6.0)], &[("gold", 6.0)]),
        ("pilgrimage", false, &[("faith", 4.0)], &[("faith", 4.0)]),
        ("pilgrimage", true, &[("faith", 4.0)], &[("faith", 6.0)]),
        // 5 followers here and 7 there: a quarter of 12, or a third of 7.
        (
            "world_church",
            false,
            &[("culture", 3.0)],
            &[("culture", 7.0 / 3.0)],
        ),
        (
            "cross_cultural_dialogue",
            false,
            &[("science", 3.0)],
            &[("science", 7.0 / 3.0)],
        ),
    ];
    for (belief, theology, stock, league) in cases {
        for (rules, pay) in [(STOCK, stock), (LEAGUE, league)] {
            let (mut g, ours, theirs) = board(rules);
            g.cities.get_mut(&ours).unwrap().pop = 5;
            g.cities.get_mut(&theirs).unwrap().pop = 7;
            if theology {
                g.players[0].civics.insert(crate::name!("theology"));
            }
            let g = with_religion(&g, belief, &[ours, theirs]);
            assert_eq!(
                g.founder_belief_yields(0),
                paid(pay),
                "{belief} {theology} {rules:?}"
            );
        }
    }
}

#[cfg(any())]
fn league_follower_beliefs_pay_a_shrine_and_a_temple() {
    let cases: [(&str, &[&str], Pay); 6] = [
        ("work_ethic", &[], &[]),
        ("work_ethic", &["shrine"], &[("production", 2.0)]),
        ("work_ethic", &["shrine", "temple"], &[("production", 6.0)]),
        ("religious_community", &[], &[]),
        ("religious_community", &["shrine"], &[("gold", 5.0)]),
        (
            "religious_community",
            &["shrine", "temple"],
            &[("gold", 15.0)],
        ),
    ];
    for (belief, buildings, pay) in cases {
        let (mut g, cid, _) = board(LEAGUE);
        district(&mut g, cid, "holy_site", buildings);
        let g = with_religion(&g, belief, &[cid]);
        assert_eq!(gained(&g, cid), paid(pay), "{belief} {buildings:?}");
    }
}

/// The game's Work Ethic mirrors the Holy Site's adjacency, and the league's does not.
#[cfg(any())]
fn only_the_games_work_ethic_reads_the_adjacency() {
    for (rules, production) in [(STOCK, 1.0), (LEAGUE, 0.0)] {
        let (mut g, cid, _) = board(rules);
        let site = district(&mut g, cid, "holy_site", &[]);
        let beside = g.nbrs(site).into_iter().find(|&at| at != HOME).unwrap();
        g.map.tiles.get_mut(&beside).unwrap().terrain = crate::name!("mountain");
        let g = with_religion(&g, "work_ethic", &[cid]);
        assert_eq!(
            gained(&g, cid),
            paid(&[("production", production)]),
            "{rules:?}"
        );
    }
}

#[cfg(any())]
fn league_zen_meditation_asks_for_one_district() {
    for (rules, districts, amenities) in [
        (STOCK, 1, 0),
        (STOCK, 2, 1),
        (LEAGUE, 0, 0),
        (LEAGUE, 1, 1),
        (LEAGUE, 2, 1),
    ] {
        let (mut g, cid, _) = board(rules);
        for home in ["campus", "commercial_hub"].into_iter().take(districts) {
            district(&mut g, cid, home, &[]);
        }
        let g = with_religion(&g, "zen_meditation", &[cid]);
        let of = |g: &Game| g.city_amenities(&g.cities[&cid]);
        assert_eq!(
            of(&g) - of(&unbelieving(&g)),
            amenities,
            "{rules:?} {districts}"
        );
    }
}

#[cfg(any())]
fn league_jesuit_education_makes_a_library_cheaper_in_gold_too() {
    for (rules, left) in [(STOCK, 1.0), (LEAGUE, 0.85)] {
        let (mut g, cid, _) = board(rules);
        g.players[0].techs.insert(crate::name!("writing"));
        district(&mut g, cid, "campus", &[]);
        let g = with_religion(&g, "jesuit_education", &[cid]);
        let gold = |g: &Game| g.building_gold_purchase_cost(0, cid, "library").unwrap();
        assert_eq!(
            gold(&g),
            Game::round_purchase_cost(gold(&unbelieving(&g)) * left),
            "{rules:?}"
        );
    }
}

/// Every city of the religion calls them, whoever founded it: from a Temple in the
/// game, from a Shrine in the league.
#[cfg(any())]
fn warrior_monks_come_from_the_city_and_not_from_the_founder() {
    for (rules, buildings, sold) in [
        (STOCK, &["shrine"][..], false),
        (STOCK, &["shrine", "temple"], true),
        (LEAGUE, &[], false),
        (LEAGUE, &["shrine"], true),
    ] {
        let (mut g, ours, theirs) = board(rules);
        for player in g.players.iter_mut() {
            player.faith = 5_000.0;
            player.techs.insert(crate::name!("astrology"));
            player.civics.insert(crate::name!("theology"));
        }
        for cid in [ours, theirs] {
            district(&mut g, cid, "holy_site", buildings);
        }
        let g = with_religion(&g, "warrior_monks", &[ours, theirs]);
        // A city of the founder's that follows nothing sells none.
        let bare = {
            let mut bare = g.clone();
            bare.cities.get_mut(&ours).unwrap().pressure.clear();
            bare
        };
        for (g, pid, cid, sold) in [
            (&g, 0, ours, sold),
            (&g, 1, theirs, sold),
            (&bare, 0, ours, false),
        ] {
            let mut g = g.clone();
            g.current = pid;
            let bought = g.apply(
                pid,
                &Action::Buy {
                    city: cid,
                    unit: crate::name!("warrior_monk"),
                    formation: 0,
                    currency: "faith".to_string(),
                },
            );
            assert_eq!(
                bought.is_ok(),
                sold,
                "{rules:?} {buildings:?} seat {pid}: {bought:?}"
            );
        }
    }
}

#[cfg(any())]
fn league_defender_of_the_faith_helps_only_the_defender() {
    for (rules, attack, defence) in [(STOCK, 5.0, 5.0), (LEAGUE, 0.0, 3.0)] {
        let (mut g, ours, theirs) = board(rules);
        let home = g.spawn_test_unit("warrior", 0, g.nbrs(HOME)[0]);
        let abroad = g.spawn_test_unit("warrior", 0, g.nbrs(AWAY)[0]);
        let g = with_religion(&g, "defender_of_the_faith", &[ours, theirs]);
        let bare = unbelieving(&g);
        let more = |uid: u32, defending: bool| {
            g.unit_strength(&g.units[&uid], defending)
                - bare.unit_strength(&bare.units[&uid], defending)
        };
        assert_eq!(
            (more(home, false), more(home, true)),
            (attack, defence),
            "{rules:?}"
        );
        assert_eq!(
            (more(abroad, false), more(abroad, true)),
            (0.0, 0.0),
            "{rules:?}"
        );
    }
}

/// The game's beliefs heal a Missionary beside a Holy Site, and the league's every
/// unit of the founder on the religion's land, whoever has it.
#[cfg(any())]
fn league_holy_waters_heal_an_army_on_the_religions_land() {
    for (rules, heal) in [(STOCK, 0), (LEAGUE, 20)] {
        let (mut g, ours, theirs) = board(rules);
        let units = [
            g.spawn_test_unit("warrior", 0, g.nbrs(HOME)[0]),
            g.spawn_test_unit("warrior", 0, g.nbrs(AWAY)[0]),
            g.spawn_test_unit("missionary", 0, g.nbrs(AWAY)[1]),
            g.spawn_test_unit("warrior", 0, (11, 13)),
            g.spawn_test_unit("warrior", 1, g.nbrs(AWAY)[2]),
        ];
        let g = with_religion(&g, "holy_waters", &[ours, theirs]);
        let bare = unbelieving(&g);
        let more = units.map(|uid| g.unit_heal_rate(uid) - bare.unit_heal_rate(uid));
        assert_eq!(more, [heal, heal, heal, 0, 0], "{rules:?}");
    }
}
