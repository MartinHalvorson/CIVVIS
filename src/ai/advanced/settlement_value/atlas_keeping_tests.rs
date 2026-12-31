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

#[test]
fn a_rebuilt_map_compares_every_tile_a_saved_site_can_read() {
    use crate::world::WorldMap;

    let mut g = Game::new_with(GameOptions::new(2, 44, 28, 3_770_014, TURNS, 0));
    let ai = AdvancedAi::new();
    let mut inputs = ai.settlement_inputs(&g, 0);
    let reach = super::SITE_READS_WONDERS_WITHIN;
    // Narrow cylinders, partial rows and all remainders of the width.
    for width in [1, 3, 4, 7, 8, 44, 45, 46, 47] {
        for map in [WorldMap::new(width, 13), WorldMap::arena(width, 13)] {
            g.map = map;
            inputs.topology = g.map.topology;
            let ground = SettlementGround::new(&g, inputs, None);
            for tile in g.map.tiles.values_mut() {
                tile.hills = !tile.hills;
            }
            let mut atlas = SettlementAtlas::default();
            atlas.values.ensure_map(&g.map);
            atlas.growth.ensure_map(&g.map);
            for col in [0, 3, 4, width / 2, width - 3, width - 1] {
                if !(0..width).contains(&col) {
                    continue;
                }
                for row in [0, 3, 4, 7, 8, 11, 12] {
                    let pos = crate::hex::offset_to_axial(col, row);
                    // Check the two maps independently. The whole can be
                    // gone while its growth part is still worth keeping.
                    if row % 2 == 0 {
                        atlas.growth.insert(&g.map, pos, 0.0);
                    } else {
                        atlas.values.insert(&g.map, pos, 1.0);
                    }
                    let changed = ground
                        .plots_near_sites(&g, &atlas.growth, Some(&atlas.values))
                        .unwrap();
                    // A single map, as in the prefilter, covers the same
                    // plots when the second map has no independent scores.
                    let only = if row % 2 == 0 {
                        &atlas.growth
                    } else {
                        &atlas.values
                    };
                    assert_eq!(ground.plots_near_sites(&g, only, None).unwrap(), changed);
                    if width >= 44 {
                        assert!(changed.len() < g.map.tiles.len() / 2);
                    }
                    for plot in g.map.disk(pos, reach) {
                        if g.map.tiles.contains_key(&plot) {
                            assert!(changed.contains(&plot), "{width} {pos:?} missed {plot:?}");
                        }
                    }
                    atlas.values.clear();
                    atlas.growth.clear();
                }
            }
        }
    }
}

#[test]
fn the_prefilter_drops_a_score_across_the_seam_and_keeps_the_distant_one() {
    let mut g = Game::new_with(GameOptions::new(2, 44, 28, 3_770_016, TURNS, 0));
    g.map = crate::world::WorldMap::new(44, 28);
    let ai = AdvancedAi::new();
    let near = crate::hex::offset_to_axial(0, 7);
    let far = crate::hex::offset_to_axial(22, 7);
    {
        let mut memo = ai.settlement_prefilter_memo(&g, 0);
        memo.scores.insert(&g.map, near, 1.0);
        memo.scores.insert(&g.map, far, 2.0);
    }
    let west = crate::hex::offset_to_axial(43, 7);
    let mut tiles: Vec<_> = g.map.tiles.values().copied().collect();
    let tile = &mut tiles[g.map.tiles.index_of(west).unwrap()];
    tile.hills = !tile.hills;
    g.map.tiles.replace_tiles_in_order(tiles);
    let memo = ai.settlement_prefilter_memo(&g, 0);
    assert_eq!(memo.scores.get(&g.map.tiles, near), None);
    assert_eq!(memo.scores.get(&g.map.tiles, far), Some(2.0));
}

#[test]
fn logged_writes_and_off_board_sites_use_the_general_comparison() {
    let mut g = Game::new_with(GameOptions::new(2, 44, 28, 3_770_015, TURNS, 0));
    let ai = AdvancedAi::new();
    let ground = SettlementGround::new(&g, ai.settlement_inputs(&g, 0), None);
    let mut atlas = SettlementAtlas::default();
    let pos = crate::hex::offset_to_axial(0, 0);
    atlas.values.insert(&g.map, pos, 1.0);
    atlas.growth.insert(&g.map, pos, 1.0);
    g.map.tiles.get_mut(&pos).unwrap().hills = !ground.tiles[&pos].hills;
    assert!(ground.plots_near_sites(&g, &atlas.values, None).is_none());
    let tiles = g.map.tiles.values().copied().collect();
    g.map.tiles.replace_tiles_in_order(tiles);
    assert_eq!(
        ground.plots_near_sites(&g, &atlas.values, None),
        Some(vec![pos])
    );
    // The same number of cells does not establish the row stride.
    std::mem::swap(&mut g.map.width, &mut g.map.height);
    assert!(ground.plots_near_sites(&g, &atlas.values, None).is_none());
    std::mem::swap(&mut g.map.width, &mut g.map.height);
    atlas.growth.insert(&g.map, (-20, -20), 1.0);
    assert!(ground
        .plots_near_sites(&g, &atlas.values, Some(&atlas.growth))
        .is_none());
    let changed = ground
        .changed_plots(&g, None, &atlas.values, Some(&atlas.growth))
        .unwrap();
    assert!(changed.iter().any(|change| change.plot == pos));
}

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
#[test]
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
#[test]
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
#[test]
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
#[test]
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
#[test]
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

/// `game` as the live bridge would lay it out again: every city but `pid`'s
/// under another number, on the board and on the tiles it holds.
fn renumbered(game: &Game, pid: usize) -> Game {
    let mut again = game.clone();
    let rivals: Vec<u32> = (game.cities.values())
        .filter(|city| city.owner != pid)
        .map(|city| city.id)
        .collect();
    let number = |id: u32| 2_000 - id;
    for &id in &rivals {
        again.renumber_city(id, number(id));
    }
    let plots: Vec<Pos> = game.map.tiles.keys().copied().collect();
    for plot in plots {
        let holder = game.map.tiles[&plot].owner_city;
        if let Some(id) = holder.filter(|id| rivals.contains(id)) {
            again.map.tiles.get_mut(&plot).unwrap().owner_city = Some(number(id));
        }
    }
    again
}

/// A controller that keeps an atlas, and one lookup of every site of `game`.
fn keeper(game: &Game) -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.wonder_adjacent_sites_2 = true;
    ai.coastal_city_sites_2 = true;
    ai.settlement_atlas.borrow_mut().production_preview = true;
    assert!(kept_and_right(&ai, game) == 0);
    ai
}

/// How many sites the atlas kept when it met `game`. Every site it answers
/// for is worth what the site derives afresh.
fn kept_and_right(ai: &AdvancedAi, game: &Game) -> usize {
    let sites: Vec<Pos> = game.map.tiles.keys().copied().collect();
    ai.settlement_atlas_values(game, 0, &sites[..1]);
    let kept = ai.settlement_atlas.borrow().values.len() - 1;
    ai.settlement_atlas_values(game, 0, &sites);
    let bare: Vec<(Pos, Option<f64>)> = sites.iter().map(|&at| (at, None)).collect();
    for (at, fresh) in ai.settlement_static_values_uncached(game, 0, &bare) {
        let answer = ai.settlement_atlas_value(game, 0, at);
        assert_eq!(
            answer.to_bits(),
            fresh.whole.to_bits(),
            "the site at {at:?}"
        );
    }
    kept
}

/// The live bridge numbers the rivals' cities afresh at every look at the
/// board. No site is worth another figure for that, so all are kept.
#[test]
fn sites_are_kept_when_the_rivals_cities_are_renumbered() {
    // How much of the rivals' ground seat 0 has seen depends on how a game
    // goes, and that on the default genome: the first game that shows enough.
    let held = |game: &Game, at: &Pos| game.map.tiles[at].owner_city;
    let (game, mut again) = (0..8)
        .map(|nth| {
            let (game, _) = played(3_770_005 + 100 * nth, SettlementAtlasTest::default());
            let mut game = game.player_decision_view(0);
            game.players[0].explored = game.map.tiles.keys().copied().collect();
            let again = renumbered(&game, 0);
            (game, again)
        })
        .find(|(game, again)| {
            let moved = (game.map.tiles.keys()).filter(|at| held(game, at) != held(again, at));
            moved.count() > 100
        })
        .expect("the rivals hold too little ground in every game");
    let ai = keeper(&game);
    assert_eq!(kept_and_right(&ai, &again), again.map.tiles.len() - 1);

    // One of them falls as they are renumbered once more: only the sites
    // around its ground go.
    let lost = (again.cities.values())
        .find(|city| city.owner != 0 && !again.players[city.owner].is_barbarian)
        .map(|city| city.id)
        .unwrap();
    again.cities.get_mut(&lost).unwrap().owner = 0;
    let taken = renumbered(&again, 0);
    let kept = kept_and_right(&ai, &taken);
    assert!(
        kept > 300 && kept < taken.map.tiles.len() - 1,
        "{kept} kept"
    );
}

/// Two cities trade numbers and no tile is written: the ground is another
/// player's now, and the sites beside it are valued again.
#[test]
fn a_number_that_passes_to_another_city_moves_the_sites_on_its_ground() {
    let (game, _) = played(3_770_006, SettlementAtlasTest::default());
    let mut game = game.player_decision_view(0);
    game.players[0].explored = game.map.tiles.keys().copied().collect();
    let ours = (game.cities.values())
        .find(|city| city.owner == 0)
        .unwrap()
        .id;
    let theirs = (game.cities.values())
        .find(|city| city.owner != 0 && !game.players[city.owner].is_barbarian)
        .unwrap()
        .id;
    // A district pays the sites of whoever holds it.
    let mut placed = 0;
    let plots: Vec<Pos> = game.map.tiles.keys().copied().collect();
    for plot in plots {
        let tile = game.map.tiles[&plot];
        let held = tile.owner_city == Some(ours) || tile.owner_city == Some(theirs);
        if held && game.city_at(plot).is_none() && game.rules.is_passable(&tile) {
            let tile = game.map.tiles.get_mut(&plot).unwrap();
            tile.district = Some(crate::name!("campus"));
            placed += 1;
        }
    }
    assert!(placed > 4);
    let ai = keeper(&game);
    let mut traded = game.clone();
    traded.renumber_city(ours, 2_000);
    traded.renumber_city(theirs, ours);
    traded.renumber_city(2_000, theirs);
    assert!(traded.map.tiles.shares_tiles_with(&game.map.tiles));
    let bare: Vec<(Pos, Option<f64>)> = game.map.tiles.keys().map(|&at| (at, None)).collect();
    let was = ai.settlement_static_values_uncached(&game, 0, &bare);
    let is = ai.settlement_static_values_uncached(&traded, 0, &bare);
    let moved = was.iter().zip(&is);
    let moved = moved.filter(|((_, was), (_, is))| was.whole != is.whole);
    assert!(
        moved.count() > 0,
        "the trade moved no site, so this proves nothing"
    );
    kept_and_right(&ai, &traded);
}

/// The host answers for one more plot each time one is explored. Only the
/// site on that plot asks.
#[test]
fn a_new_answer_on_fresh_water_moves_its_own_site_alone() {
    let (game, _) = played(3_770_007, SettlementAtlasTest::default());
    let mut game = game.player_decision_view(0);
    let sites: Vec<Pos> = game.map.tiles.keys().copied().collect();
    let told = |game: &mut Game, at: Pos, fresh: bool| {
        std::sync::Arc::make_mut(&mut game.observed_fresh_water).insert(at, fresh);
    };
    for &at in sites.iter().step_by(2) {
        told(&mut game, at, false);
    }
    let ai = keeper(&game);
    let settled: Vec<Pos> = sites.iter().copied().skip(200).step_by(157).collect();
    for (round, &at) in settled.iter().enumerate() {
        let first = !game.observed_fresh_water.contains_key(&at);
        told(&mut game, at, true);
        let kept = kept_and_right(&ai, &game);
        assert_eq!(
            kept,
            sites.len() - 2,
            "round {round}, a first answer: {first}"
        );
    }
    std::sync::Arc::make_mut(&mut game.observed_fresh_water).remove(&settled[0]);
    assert_eq!(kept_and_right(&ai, &game), sites.len() - 2);
    // No answers at all is another board: nothing is kept.
    game.observed_fresh_water = Default::default();
    assert_eq!(kept_and_right(&ai, &game), 0);
}
