use super::*;
use crate::game::combat_scenarios::controlled_game;

const CENTER: Pos = (12, 12);

/// Player 0's first city stands at `CENTER`, on a map of one flat, dry `terrain`.
fn city_on(terrain: &str) -> (Game, u32) {
    let mut g = Game::new_full(2, 40, 24, 86_941, 200, 0, false);
    for pid in 0..2 {
        for unit in g.player_unit_ids(pid) {
            g.remove_unit(unit);
        }
        g.players[pid].civ = "Rome".to_string();
    }
    let everywhere: Vec<Pos> = g.map.tiles.keys().copied().collect();
    for pos in everywhere {
        let mut tile = crate::world::Tile::new(pos);
        tile.terrain = Name::new(terrain);
        tile.continent = Some(1);
        *g.map.tiles.get_mut(&pos).unwrap() = tile;
    }
    let city = g.place_city(0, CENTER, None);
    (g, city)
}

fn center(g: &Game) -> (f64, f64) {
    let paid = g.modeled_tile_yields(CENTER);
    (paid.food, paid.production)
}

#[test]
fn league_plantations_add_production_only_off_hills_and_while_intact() {
    use crate::setup::BaseRuleset;
    for base in [
        BaseRuleset::Civ6,
        BaseRuleset::Bbg,
        BaseRuleset::CplPractice,
    ] {
        let (mut g, _) = city_on("grassland");
        g.base_ruleset = base;
        g.rules = crate::rules::Rules::base(base);
        let pos = g.nbrs(CENTER)[0];
        let mut plot = g.map.tiles[&pos];
        plot.resource = Some(crate::name!("citrus"));
        for hills in [true, false] {
            plot.hills = hills;
            plot.improvement = None;
            plot.pillaged = false;
            let pay = |tile: &crate::world::Tile| g.modeled_tile_yields_uncached(tile).production;
            let bare = pay(&plot);
            plot.improvement = Some(crate::name!("plantation"));
            assert_eq!(
                pay(&plot) - bare,
                if base.uses_bbg() && !hills { 1. } else { 0. }
            );
            plot.pillaged = true;
            assert_eq!(pay(&plot), bare);
        }
    }
}

/// Live: a Desert City Center had 4 Food, 2 Production and 2 Gold once its city had Petra,
/// and 3 Food beside Yosemite. The least of 2 and 1 is the ground's own.
#[test]
fn what_is_added_to_a_city_center_comes_on_top_of_its_least() {
    let (mut g, city) = city_on("desert");
    assert_eq!(center(&g), (2.0, 1.0));

    let beside = g.nbrs(CENTER)[0];
    g.map.tiles.get_mut(&beside).unwrap().feature = Some(crate::name!("yosemite"));
    assert_eq!(center(&g), (3.0, 1.0));
    g.map.tiles.get_mut(&beside).unwrap().feature = Some(crate::name!("mato_tipila"));
    assert_eq!(center(&g), (2.0, 2.0));
    g.map.tiles.get_mut(&beside).unwrap().feature = None;

    let far = g.nbrs(CENTER)[3];
    let there = g.cities.get_mut(&city).unwrap();
    there.wonders.insert(crate::name!("petra"), far);
    g.map.tiles.get_mut(&far).unwrap().wonder = Some(crate::name!("petra"));
    g.board_written();
    assert_eq!(center(&g), (4.0, 2.0));
    assert_eq!(g.modeled_tile_yields(CENTER).gold, 2.0);
}

/// Live: fifteen City Centers on Grassland and Plains were at 1 Food for as long as a drought
/// lay on them.
#[test]
fn a_drought_takes_its_food_from_a_city_center_too() {
    let (mut g, _) = city_on("grassland");
    g.resolve_drought(&[CENTER], 1, &mut crate::rng::Rng::new(1));
    assert_eq!(center(&g), (1.0, 1.0));
    g.clear_drought(&[CENTER]);
    assert_eq!(center(&g), (2.0, 1.0));
}

/// The game asks who owns the plot, and which city the Grove beside it stands in.
#[test]
fn a_grove_pays_the_tiles_of_every_city_of_its_empire() {
    let (mut g, city) = city_on("grassland");
    let other = g.place_city(0, (18, 12), None);
    let rival = g.place_city(1, (28, 12), None);
    // Three tiles in a row: a Preserve on each side of `meadow`.
    let (west, meadow) = ((14, 12), (15, 12));
    let east = *g
        .nbrs(meadow)
        .iter()
        .find(|p| g.wdist(west, **p) == 2)
        .unwrap();
    // Two Mountains beside it for the Appeal.
    let peaks: Vec<Pos> = (g.nbrs(meadow).iter().copied())
        .filter(|p| *p != west && *p != east)
        .take(2)
        .collect();
    for peak in peaks {
        g.map.tiles.get_mut(&peak).unwrap().terrain = crate::name!("mountain");
    }
    let grove = |g: &mut Game, city: u32, at: Pos| {
        let there = g.cities.get_mut(&city).unwrap();
        there.districts.insert(crate::name!("preserve"), at);
        there.buildings.push(crate::name!("grove"));
        let tile = g.map.tiles.get_mut(&at).unwrap();
        tile.district = Some(crate::name!("preserve"));
        tile.owner_city = Some(city);
        g.board_written();
    };
    let hold = |g: &mut Game, city: u32| {
        g.map.tiles.get_mut(&meadow).unwrap().owner_city = Some(city);
        g.board_written();
    };
    let faith = |g: &Game| g.modeled_tile_yields(meadow).faith;
    hold(&mut g, other);
    assert_eq!(faith(&g), 0.0);

    grove(&mut g, city, west);
    let one = match g.tile_appeal(meadow) {
        4.. => 2.0,
        2..=3 => 1.0,
        low => panic!("Appeal {low}"),
    };
    assert_eq!(faith(&g), one, "the other city's tile");
    hold(&mut g, city);
    assert_eq!(faith(&g), one, "its own city's tile");
    hold(&mut g, rival);
    assert_eq!(faith(&g), 0.0, "a rival's tile");

    hold(&mut g, other);
    grove(&mut g, other, east);
    let one = if g.tile_appeal(meadow) >= 4 { 2.0 } else { 1.0 };
    assert_eq!(faith(&g), 2.0 * one, "one of each city's");
    g.map.tiles.get_mut(&west).unwrap().pillaged = true;
    g.board_written();
    let one = if g.tile_appeal(meadow) >= 4 { 2.0 } else { 1.0 };
    assert_eq!(faith(&g), one, "a plundered one pays nothing");
}

/// Portsmouth, `civvis-t12-20261222T181724Z`: 3 Production from its worked plots
/// before its National Park was founded on turn 137 and 3 after.
#[test]
fn a_national_park_leaves_the_yields_of_its_plots_alone() {
    let (mut game, center, ring) = controlled_game(727_840);
    let city = game.found_city_for(0, center, None);
    for tech in game.rules.techs.keys().copied().collect::<Vec<_>>() {
        game.players[0].techs.insert(tech);
    }
    for civic in game.rules.civics.keys().copied().collect::<Vec<_>>() {
        game.players[0].civics.insert(civic);
    }
    let plot = ring[0];
    assert_eq!(game.map.tiles[&plot].owner_city, Some(city));
    let civs: Vec<String> = game.rules.civs.keys().map(|civ| civ.to_string()).collect();
    let resources: Vec<Option<Name>> = std::iter::once(None)
        .chain(game.rules.resources.keys().copied().map(Some))
        .collect();
    let features: Vec<Option<Name>> = [None, Some("forest"), Some("jungle"), Some("marsh")]
        .map(|feature| feature.map(Name::new))
        .to_vec();
    let mut wrong = BTreeSet::new();
    for civ in civs {
        game.players[0].civ = civ.as_str().into();
        for terrain in ["snow", "tundra", "grassland", "plains", "desert"] {
            for hills in [false, true] {
                for &feature in &features {
                    for &resource in &resources {
                        let tile = game.map.tiles.get_mut(&plot).unwrap();
                        tile.terrain = Name::new(terrain);
                        (tile.hills, tile.feature, tile.resource) = (hills, feature, resource);
                        tile.improvement = None;
                        game.board_written();
                        let bare = game.player_tile_yields(0, plot, &game.map.tiles[&plot]);
                        game.map.tiles.get_mut(&plot).unwrap().improvement =
                            Some(crate::name!("national_park"));
                        game.board_written();
                        let park = game.player_tile_yields(0, plot, &game.map.tiles[&plot]);
                        if park != bare {
                            wrong.insert(format!("{civ} {terrain} {hills} {feature:?} {resource:?}: {bare:?} {park:?}"));
                        }
                    }
                }
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "{} {:#?}",
        wrong.len(),
        wrong.iter().take(12).collect::<Vec<_>>()
    );
}

/// What a city adds is kept for a query, city by city, and no longer.
#[test]
fn what_a_city_adds_to_its_tiles_is_asked_anew_once_the_board_may_have_changed() {
    let (mut g, first) = city_on("coast");
    let second = g.place_city(0, (24, 12), None);
    let plot = |g: &Game, city: u32| {
        let city = &g.cities[&city];
        *city.owned_tiles.iter().find(|at| **at != city.pos).unwrap()
    };
    let (here, there) = (plot(&g, first), plot(&g, second));
    let food = |g: &Game| {
        let _memo = g.query_memo();
        let paid = [here, there].map(|at| g.modeled_tile_yields(at).food);
        assert!(g.memo.tile_bonuses.get(&first).is_some());
        assert!(g.memo.tile_bonuses.get(&second).is_some());
        paid
    };
    let [bare, other] = food(&g);
    let city = g.cities.get_mut(&first).unwrap();
    city.districts.insert(crate::name!("harbor"), here);
    city.buildings.push(crate::name!("lighthouse"));
    assert_eq!(food(&g), [bare + 1.0, other], "the Lighthouse's one city");
    assert!(g.memo.tile_bonuses.get(&first).is_none());
}

/// What the empire adds is worked out for one of its cities and serves them all.
#[test]
fn what_an_empire_adds_to_tiles_is_asked_once_for_all_its_cities() {
    let (mut g, first) = city_on("coast");
    let second = g.place_city(0, (24, 12), None);
    let rival = g.place_city(1, (4, 4), None);
    let _memo = g.query_memo();
    let of = |city: u32| {
        g.modeled_tile_yields(g.cities[&city].pos);
        Arc::clone(&g.memo.tile_bonuses.get(&city).unwrap().empire)
    };
    assert!(Arc::ptr_eq(&of(first), &of(second)));
    assert!(!Arc::ptr_eq(&of(first), &of(rival)));
}

/// A policy trace notes each card a reading asks about, kept answers or not.
/// The one that pays a city's tiles is the league's Resource Management.
#[test]
fn a_policy_trace_sees_what_a_citys_tiles_ask_of_the_deck() {
    let (mut g, city) = city_on("grassland");
    g.rules = Rules::better_balanced_game();
    let _memo = g.query_memo();
    g.modeled_tile_yields(CENTER);
    assert!(g.memo.tile_bonuses.get(&city).is_some());
    let trace = g.trace_policy_reads(0);
    g.modeled_tile_yields(g.nbrs(CENTER)[0]);
    let asked = trace.finish().effects;
    assert!(asked.contains_name(Game::card_effect_on_tiles()));
}

/// A review of the deck keeps what plots yield from one card to the next, so
/// that must ask the deck for one effect only, in both rulesets and with every
/// technology and civic, a pantheon and a governor.
#[test]
fn what_plots_yield_asks_the_deck_for_one_effect_only() {
    for league in [false, true] {
        let (mut g, city) = city_on("plains");
        if league {
            g.rules = Rules::better_balanced_game();
        }
        let techs: Vec<Name> = g.rules.techs.keys().copied().collect();
        let civics: Vec<Name> = g.rules.civics.keys().copied().collect();
        g.players[0].techs.extend(techs);
        g.players[0].civics.extend(civics);
        g.players[0].pantheon = Some("god_of_craftsmen".to_string());
        let kinds: Vec<Name> = g.rules.improvements.keys().copied().collect();
        let plots: Vec<Pos> = g.cities[&city].owned_tiles.to_vec();
        for kind in kinds {
            for pos in &plots {
                let tile = g.map.tiles.get_mut(pos).unwrap();
                tile.improvement = (*pos != CENTER).then_some(kind);
                tile.resource = Some(crate::name!("iron"));
            }
            g.board_written();
            let _memo = g.query_memo();
            let trace = g.trace_policy_reads(0);
            for pos in &plots {
                g.modeled_tile_yields(*pos);
            }
            let asked = trace.finish();
            for effect in &asked.effects {
                assert_eq!(*effect, Game::card_effect_on_tiles(), "{kind}");
            }
            assert!(asked.cards.is_empty(), "{kind}: {asked:?}");
        }
    }
}

#[test]
fn etemenanki_pays_marshes_across_the_empire_and_floodplains_only_at_home() {
    use crate::setup::BaseRuleset;

    for ruleset in [
        BaseRuleset::Civ6,
        BaseRuleset::Bbg,
        BaseRuleset::CplPractice,
    ] {
        let (mut g, city) = city_on("grassland");
        g.base_ruleset = ruleset;
        g.rules = crate::rules::Rules::base(ruleset);
        let league = ruleset.uses_bbg();
        let far = (22, 12);
        g.place_city(0, far, None);
        let wonder = crate::name!("etemenanki");
        let at = g.nbrs(CENTER)[0];
        let home = g.nbrs(CENTER)[3];
        let away = g.nbrs(far)[3];
        let bonus = |g: &mut Game, pos, feature: &str, farm| {
            let tile = g.map.tiles.get_mut(&pos).unwrap();
            tile.feature = Some(Name::new(feature));
            tile.improvement = if farm {
                Some(crate::name!("farm"))
            } else {
                None
            };
            g.board_written();
            let before = g.modeled_tile_yields(pos);
            g.cities.get_mut(&city).unwrap().wonders.insert(wonder, at);
            g.map.tiles.get_mut(&at).unwrap().wonder = Some(wonder);
            g.board_written();
            let after = g.modeled_tile_yields(pos);
            g.cities.get_mut(&city).unwrap().wonders.remove(&wonder);
            g.map.tiles.get_mut(&at).unwrap().wonder = None;
            (
                after.science - before.science,
                after.production - before.production,
            )
        };
        for pos in [home, away] {
            assert_eq!(
                bonus(&mut g, pos, "marsh", false),
                (if league { 1.0 } else { 2.0 }, 1.0)
            );
            for feature in ["pantanal", "ubsunur_hollow"] {
                let each = if league { 1.0 } else { 0.0 };
                assert_eq!(
                    bonus(&mut g, pos, feature, false),
                    (each, each),
                    "{feature}"
                );
            }
            assert_eq!(bonus(&mut g, pos, "forest", false), (0.0, 0.0));
        }
        for floodplain in ["floodplains", "grassland_floodplains", "plains_floodplains"] {
            assert_eq!(
                bonus(&mut g, home, floodplain, false),
                (if league { 0.0 } else { 1.0 }, 1.0)
            );
            assert_eq!(bonus(&mut g, home, floodplain, true), (1.0, 1.0));
            assert_eq!(bonus(&mut g, away, floodplain, true), (0.0, 0.0));
        }
    }
}
