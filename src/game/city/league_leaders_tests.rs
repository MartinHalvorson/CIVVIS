//! Mali, Canada and Babylon under Better Balanced Game, beside the shipped rules.
use super::*;
use crate::setup::BaseRuleset;

const RULES: [BaseRuleset; 3] = [
    BaseRuleset::Civ6,
    BaseRuleset::Bbg,
    BaseRuleset::CplPractice,
];

/// A one-citizen Capital of `civ` on bare `terrain`, and a plot it owns.
fn on(base_ruleset: BaseRuleset, civ: &str, terrain: &str, hills: bool) -> (Game, u32, Pos) {
    let mut g = Game::new_with(GameOptions {
        base_ruleset,
        barbarians: false,
        ..GameOptions::new(2, 40, 24, 86_941, 200, 0)
    });
    for unit in g.player_unit_ids(0) {
        g.remove_unit(unit);
    }
    let plots: Vec<Pos> = g.map.tiles.keys().copied().collect();
    for pos in plots {
        let mut tile = crate::world::Tile::new(pos);
        tile.terrain = Name::new(terrain);
        tile.hills = hills;
        *g.map.tiles.get_mut(&pos).unwrap() = tile;
    }
    g.players[0].civ = civ.into();
    let home = (8, 12);
    let id = g.found_city_for(0, home, None);
    let plot = g.nbrs(home)[0];
    assert_eq!(g.map.tiles[&plot].owner_city, Some(id));
    (g, id, plot)
}

fn plot_yields(g: &Game, pos: Pos) -> Yields {
    g.player_tile_yields(0, pos, &g.map.tiles[&pos])
}

/// What `civ` has over Rome on the same ground.
fn over_rome(civ: &str, of: impl Fn(&str) -> Yields) -> Yields {
    let mut ours = of(civ);
    ours.add_scaled(of("Rome"), -1.0);
    ours
}

fn food(food: f64) -> Yields {
    Yields {
        food,
        ..Yields::default()
    }
}

#[cfg(any())]
fn league_desert_feeds_mali_away_from_water_and_city_centers() {
    for base in RULES {
        for (hills, feature, league) in [
            (false, None, 2.0),
            (true, None, 2.0),
            (true, Some("geothermal_fissure"), 2.0),
            (false, Some("oasis"), 0.0),
            (false, Some("floodplains"), 0.0),
        ] {
            let more = over_rome("Mali", |civ| {
                let (mut g, _, plot) = on(base, civ, "desert", hills);
                g.map.tiles.get_mut(&plot).unwrap().feature = feature.map(Name::new);
                plot_yields(&g, plot)
            });
            let expected = if base.uses_bbg() { league } else { 0.0 };
            assert_eq!(more, food(expected), "{base:?} {hills} {feature:?}");
        }
        let plains = over_rome("Mali", |civ| {
            let (g, _, plot) = on(base, civ, "plains", false);
            plot_yields(&g, plot)
        });
        assert_eq!(plains, Yields::default());
    }
}

#[cfg(any())]
fn only_a_league_mine_on_desert_pays_mali_more_gold_and_none_costs_production() {
    for (base, terrain, gold, production) in [
        (BaseRuleset::Civ6, "desert", 4.0, -1.0),
        (BaseRuleset::Civ6, "plains", 4.0, -1.0),
        (BaseRuleset::Bbg, "desert", 2.0, 0.0),
        (BaseRuleset::Bbg, "plains", 0.0, 0.0),
    ] {
        let mine = |civ: &str| {
            let (mut g, _, plot) = on(base, civ, terrain, true);
            let mut added = plot_yields(&g, plot);
            g.map.tiles.get_mut(&plot).unwrap().improvement = Some(crate::name!("mine"));
            let built = plot_yields(&g, plot);
            added.add_scaled(built, -1.0);
            added
        };
        let less = over_rome("Mali", mine);
        assert_eq!(
            (-less.gold, -less.production),
            (gold, production),
            "{base:?} {terrain}"
        );
    }
}

#[cfg(any())]
fn mali_farms_league_desert_and_its_hills_with_civil_engineering() {
    for base in RULES {
        let farm = crate::name!("farm");
        let may = |g: &Game, plot| g.valid_builder_improvements(0, plot).contains(&farm);
        let (mut mali, _, plot) = on(base, "Mali", "desert", false);
        assert_eq!(may(&mali, plot), base.uses_bbg());
        mali.map.tiles.get_mut(&plot).unwrap().hills = true;
        assert!(!may(&mali, plot));
        mali.players[0]
            .civics
            .insert(crate::name!("civil_engineering"));
        assert_eq!(may(&mali, plot), base.uses_bbg());
        let (rome, _, plot) = on(base, "Rome", "desert", false);
        assert!(!may(&rome, plot));
    }
}

#[cfg(any())]
fn a_league_malian_center_waits_for_foreign_trade_and_pays_once() {
    for terrain in ["desert", "plains"] {
        let (mut g, id, _) = on(BaseRuleset::Bbg, "Mali", terrain, false);
        let center = g.cities[&id].pos;
        assert_eq!(g.leader_center_yields(0, center), Yields::default());
        g.players[0].civics.insert(crate::name!("foreign_trade"));
        assert_eq!(g.leader_center_yields(0, center).faith, 2.0, "{terrain}");
        assert_eq!(g.leader_center_yields(0, center).food, 0.0);
        // Only the Desert pays a city that is not the Capital.
        g.cities.get_mut(&id).unwrap().is_capital = false;
        let elsewhere = if terrain == "desert" { 2.0 } else { 0.0 };
        assert_eq!(g.leader_center_yields(0, center).faith, elsewhere);
    }
    let (g, id, _) = on(BaseRuleset::Civ6, "Mali", "desert", false);
    let shipped = g.leader_center_yields(0, g.cities[&id].pos);
    assert_eq!((shipped.food, shipped.faith), (6.0, 6.0));
}

#[cfg(any())]
fn a_league_tundra_center_and_pasture_feed_canada() {
    for base in RULES {
        let league = f64::from(u8::from(base.uses_bbg()));
        for (terrain, more) in [("tundra", league), ("snow", 0.0), ("plains", 0.0)] {
            for hills in [false, true] {
                let center = over_rome("Canada", |civ| {
                    let (g, id, _) = on(base, civ, terrain, hills);
                    g.leader_center_yields(0, g.cities[&id].pos)
                });
                assert_eq!(center, food(more), "{base:?} {terrain}");
                let pasture = over_rome("Canada", |civ| {
                    let (mut g, _, plot) = on(base, civ, terrain, hills);
                    let tile = g.map.tiles.get_mut(&plot).unwrap();
                    tile.resource = Some(crate::name!("sheep"));
                    tile.improvement = Some(crate::name!("pasture"));
                    plot_yields(&g, plot)
                });
                assert_eq!(pasture, food(more), "{base:?} {terrain}");
            }
        }
    }
}

/// Seat 6 of `seven_seas`, seat 1 of `rich_highlands` and seat 1 of
/// `primordial`, private Premier practice of 2026-12-28: what the host reported
/// on turn two for a Capital with one citizen on the named plot.
#[cfg(any())]
fn three_capitals_make_what_the_host_reported_on_turn_two() {
    for (civ, center, worked, expected) in [
        (
            "Mali",
            ("desert", false, None),
            ("desert", true, Some("geothermal_fissure")),
            (Some(4.0), None, Some(0.0)),
        ),
        (
            "Canada",
            ("tundra", true, None),
            ("tundra", true, Some("forest")),
            (Some(4.0), None, None),
        ),
        (
            "Babylon",
            ("plains", true, Some("jungle")),
            ("plains", true, Some("jungle")),
            (None, Some(2.5), None),
        ),
    ] {
        let (mut g, id, plot) = on(BaseRuleset::CplPractice, civ, center.0, center.1);
        // The host's Desert Capital stands on the coast; here all is land.
        let tile = g.map.tiles.get_mut(&plot).unwrap();
        tile.terrain = Name::new(worked.0);
        tile.hills = worked.1;
        tile.feature = worked.2.map(Name::new);
        g.players[0].citizen_locks.insert(id, [plot].into());
        g.board_written();
        assert_eq!(g.city_citizen_plan(id).worked_tiles, [plot]);
        let made = g.city_yields_model(id);
        for (reported, ours) in [
            (expected.0, made.food),
            (expected.1, made.science),
            (expected.2, made.faith),
        ] {
            if let Some(reported) = reported {
                assert_eq!(ours, reported, "{civ}: {made:?}");
            }
        }
    }
}

#[cfg(any())]
fn league_mali_builds_at_the_common_rate_and_mansa_has_one_route_at_banking() {
    for base in RULES {
        let league = base.uses_bbg();
        let rate = |civ: &str, item: Item| {
            let (g, id, _) = on(base, civ, "plains", false);
            g.city_production_for_item(id, &item) * g.item_prod_mult(0, id, Some(&item))
        };
        let monument = Item::Building {
            building: crate::name!("monument"),
        };
        let warrior = Item::Unit {
            unit: crate::name!("warrior"),
        };
        for item in [monument, warrior] {
            let (mali, rome) = (rate("Mali", item.clone()), rate("Rome", item.clone()));
            assert_eq!(mali == rome, league, "{base:?} {item:?}: {mali} {rome}");
        }
        let (mut g, id, _) = on(base, "Mali", "desert", false);
        g.players[0].past_golden_ages = 3;
        assert_eq!(
            g.sahel_merchants_trade_routes(0),
            if league { 0 } else { 3 }
        );
        g.players[0].techs.insert(crate::name!("banking"));
        assert_eq!(
            g.sahel_merchants_trade_routes(0),
            if league { 1 } else { 3 }
        );
        assert_eq!(
            g.desert_origin_route_gold(&g.cities[&id]) == 0.0,
            league,
            "{base:?}"
        );
    }
}

#[cfg(any())]
fn league_babylon_keeps_its_science_and_learns_a_eureka_from_each_library() {
    for base in RULES {
        let league = base.uses_bbg();
        let science = |civ: &str| {
            let (g, id, _) = on(base, civ, "plains", true);
            g.city_yields_model(id).science
        };
        assert_eq!(science("Babylon") == science("Rome"), league, "{base:?}");

        let (mut g, id, plot) = on(base, "Babylon", "plains", false);
        assert_eq!(g.eurekas_pay_in_full(0), !league);
        let known = g.players[0].techs.len();
        g.grant_eureka(0, crate::name!("wheel"));
        assert_eq!(g.players[0].techs.len(), known + usize::from(!league));

        let envoys = g.players[0].envoys_free;
        let plaza = Item::District {
            district: crate::name!("government_plaza"),
            pos: plot,
        };
        g.complete_item(0, id, &plaza);
        assert_eq!(g.players[0].envoys_free, envoys + i64::from(!league));

        let boosts = |g: &Game| g.players[0].boosted_techs.len();
        let before = boosts(&g);
        for building in ["library", "monument"] {
            let building = Name::new(building);
            g.complete_item(0, id, &Item::Building { building });
        }
        assert_eq!(boosts(&g), before + usize::from(league), "{base:?}");
    }
}
