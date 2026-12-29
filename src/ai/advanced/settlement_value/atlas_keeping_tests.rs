//! The settlement atlas keeps a site's static value across a restart only
//! when nothing it reads has moved, so a game plays exactly as it did when
//! every restart started empty.
use super::super::*;
use super::{ground_change_reach, growth_reach, SettlementAtlasTest, SETTLEMENT_ATLAS_TEST};
use crate::ai::run_game;
use crate::game::GameOptions;
use crate::world::Tile;

/// Long enough for every seat to settle its first few cities, which is when
/// the atlas is asked the most.
const TURNS: u32 = 70;

/// One native game of four production players and three city-states, the
/// atlas set up as `test` says. Returns the final board and how many kept
/// values the audit checked.
fn played(seed: u64, test: SettlementAtlasTest) -> (Game, u64) {
    SETTLEMENT_ATLAS_TEST.with(|cell| cell.set(test));
    let mut game = Game::new_with(GameOptions {
        speed: "online".to_string(),
        ..GameOptions::new(4, 44, 28, seed, TURNS, 3)
    });
    let mut ais: Vec<AdvancedAi> = (0..game.players.len())
        .map(|_| {
            let mut ai = AdvancedAi::new();
            ai.enable_engine_repairs();
            ai
        })
        .collect();
    run_game(&mut game, &mut ais);
    let audited = SETTLEMENT_ATLAS_TEST.with(|cell| cell.get().audited);
    SETTLEMENT_ATLAS_TEST.with(|cell| cell.set(SettlementAtlasTest::default()));
    (game, audited)
}

fn saved(game: &Game) -> String {
    serde_json::to_string(game).expect("a game serializes")
}

/// Keeping is an optimization: the board at the end must be the board an
/// atlas that forgot everything at each restart reaches, field for field.
#[cfg(any())]
fn an_atlas_that_keeps_sites_plays_the_game_it_played_without() {
    let (forgot, _) = played(
        3_770_001,
        SettlementAtlasTest {
            forget: true,
            ..SettlementAtlasTest::default()
        },
    );
    let (kept, _) = played(3_770_001, SettlementAtlasTest::default());
    assert_eq!(kept.turn, forgot.turn);
    assert!(
        saved(&kept) == saved(&forgot),
        "keeping settlement sites changed the game"
    );
}

/// Every value a restart keeps is the value the site derives on the board it
/// is asked about, and the run really kept some.
#[cfg(any())]
fn every_kept_site_derives_what_it_kept() {
    let (_, audited) = played(
        3_770_002,
        SettlementAtlasTest {
            audit: true,
            ..SettlementAtlasTest::default()
        },
    );
    assert!(
        audited > 0,
        "the audit must check kept values, or this proves nothing"
    );
}

/// Change one plot at a time and value every site around it: none moves
/// beyond `ground_change_reach`, nor its growth part beyond `growth_reach`.
#[cfg(any())]
fn no_site_reads_ground_beyond_its_reach() {
    let (game, _) = played(3_770_003, SettlementAtlasTest::default());
    let mut game = game.player_decision_view(0);
    game.players[0].civ = "Indonesia".to_string();
    let mut ai = AdvancedAi::new();
    ai.wonder_adjacent_sites_2 = true;
    ai.coastal_city_sites_2 = true;
    ai.nusantara_settles_the_shore = true;
    game.players[0].explored = game.map.tiles.keys().copied().collect();
    let city = *game.cities.keys().next().unwrap();
    type Change<'a> = (&'a str, &'a dyn Fn(&mut Tile));
    let changes: [Change; 13] = [
        ("coast", &|t| t.terrain = crate::name!("coast")),
        ("mountain", &|t| t.terrain = crate::name!("mountain")),
        ("hills", &|t| t.hills = !t.hills),
        ("lake", &|t| {
            t.terrain = crate::name!("lake");
            t.feature = None;
        }),
        ("river", &|t| t.river_edges = [true; 6]),
        ("forest", &|t| t.feature = Some(crate::name!("forest"))),
        ("resource", &|t| t.resource = Some(crate::name!("fish"))),
        ("mine", &|t| t.improvement = Some(crate::name!("mine"))),
        ("campus", &|t| t.district = Some(crate::name!("campus"))),
        ("owner", &|t| t.owner_city = Some(city)),
        ("wonder", &|t| {
            t.terrain = crate::name!("coast");
            t.feature = Some(crate::name!("galapagos_islands"));
        }),
        ("walkable", &|t| {
            t.assumed_traversable = !t.assumed_traversable
        }),
        ("sailable", &|t| t.assumed_navigable = !t.assumed_navigable),
    ];
    let read = |game: &Game, at: Pos| -> Vec<(Pos, u64, [u64; 2])> {
        let sites = game.wdisk(at, 6).into_iter();
        let sites = sites.filter(|&site| game.map.tiles.contains_key(&site));
        let sites: Vec<(Pos, Option<f64>)> = sites.map(|site| (site, None)).collect();
        let values = ai.settlement_static_values_uncached(game, 0, &sites);
        let read = |(site, value): (Pos, super::SiteValue)| {
            let score = ai.settlement_prefilter_score_with_water_science_wonder(game, 0, site);
            let rest = [value.whole.to_bits(), score.to_bits()];
            (site, value.growth.to_bits(), rest)
        };
        values.into_iter().map(read).collect()
    };
    let plots: Vec<Pos> = game.map.tiles.keys().copied().step_by(23).collect();
    let mut moved = 0;
    let mut growth_moved = 0;
    for &at in &plots {
        let before = read(&game, at);
        let old = game.map.tiles[&at];
        for (name, change) in &changes {
            let mut new = old;
            change(&mut new);
            if new.same_contents(&old) {
                continue;
            }
            let reach = ground_change_reach(&game, &old, &new);
            *game.map.tiles.get_mut(&at).unwrap() = new;
            for (was, is) in before.iter().zip(read(&game, at)) {
                if *was != is {
                    let away = game.wdist(at, is.0);
                    assert!(
                        reach.is_some_and(|reach| away <= reach),
                        "{name} at {at:?} moves the site at {:?}, {away} tiles away",
                        is.0
                    );
                    moved += 1;
                }
                if was.1 != is.1 {
                    let away = game.wdist(at, is.0);
                    assert!(
                        reach.is_some_and(|reach| away <= growth_reach(reach)),
                        "{name} at {at:?} moves the growth at {:?}, {away} tiles away",
                        is.0
                    );
                    growth_moved += 1;
                }
            }
            *game.map.tiles.get_mut(&at).unwrap() = old;
        }
    }
    assert!(moved > 1_000, "only {moved} values moved");
    assert!(growth_moved > 500, "only {growth_moved} growths moved");
}

/// A growth part handed back in gives the value the site derives whole.
#[cfg(any())]
fn a_kept_growth_part_gives_the_same_value() {
    let (game, _) = played(3_770_004, SettlementAtlasTest::default());
    let ai = AdvancedAi::new();
    let bare: Vec<(Pos, Option<f64>)> = game.map.tiles.keys().map(|&at| (at, None)).collect();
    let whole = ai.settlement_static_values_uncached(&game, 0, &bare);
    let grown: Vec<_> = whole.iter().map(|(at, v)| (*at, Some(v.growth))).collect();
    let again = ai.settlement_static_values_uncached(&game, 0, &grown);
    assert!(whole.len() > 1_000);
    for ((at, first), (_, second)) in whole.iter().zip(&again) {
        assert_eq!(first.whole.to_bits(), second.whole.to_bits(), "{at:?}");
    }
}

/// Mali's league City Centers pay Faith from Foreign Trade on. No tile says so.
#[cfg(any())]
fn a_kept_site_is_valued_again_when_malis_centers_begin_to_pay() {
    for (base_ruleset, pays) in [
        (crate::setup::BaseRuleset::Bbg, true),
        (crate::setup::BaseRuleset::Civ6, false),
    ] {
        let mut game = Game::new_with(GameOptions {
            base_ruleset,
            ..GameOptions::new(2, 44, 28, 3_770_003, TURNS, 0)
        });
        game.players[0].civ = "Mali".into();
        let settler = (game.player_unit_ids(0).into_iter())
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        let site = game.units[&settler].pos;
        let tile = game.map.tiles.get_mut(&site).unwrap();
        tile.terrain = crate::name!("desert");
        tile.feature = None;

        let ai = AdvancedAi::new();
        ai.settlement_atlas.borrow_mut().production_preview = true;
        let before = ai.settlement_atlas_value(&game, 0, site);
        let civic = crate::name!("foreign_trade");
        game.players[0].civics.insert(civic);
        let after = ai.settlement_atlas_value(&game, 0, site);
        assert_eq!(after > before, pays, "{base_ruleset:?}: {before} {after}");
        assert_eq!(after, ai.settlement_static_value_uncached(&game, 0, site));
    }
}
