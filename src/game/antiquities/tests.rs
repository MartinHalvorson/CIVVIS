use super::*;
use crate::game::{Action, GameOptions};
use crate::name::Name;

const SITE: &str = "antiquity_site";
const WRECK: &str = "shipwreck";

fn world(seed: u64) -> Game {
    Game::new_full(4, 60, 38, seed, 250, 0, true)
}

fn lying(game: &Game, resource: &str) -> Vec<Pos> {
    game.map
        .tiles
        .iter()
        .filter(|(_, tile)| tile.resource.as_deref() == Some(resource))
        .map(|(&pos, _)| pos)
        .collect()
}

/// Let `pid` learn `civic` as a finished civic does.
fn learn(game: &mut Game, pid: usize, civic: &str) {
    let first = game.players[pid].civics.insert(Name::new(civic));
    game.apply_tree_completion(pid, false, civic, first);
}

/// Bare land with nothing on it and no unit there.
fn is_open_land(game: &Game, pos: Pos) -> bool {
    game.can_hold_antiquities(&game.map.tiles[&pos], false) && game.unit_ids_at(pos).is_empty()
}

fn open_land(game: &Game) -> Vec<Pos> {
    game.map
        .tiles
        .keys()
        .copied()
        .filter(|&pos| is_open_land(game, pos))
        .collect()
}

/// A board of nothing but `terrain` for `seats` civilizations without a unit,
/// each with its first city in a corner.
fn bare(seats: usize, terrain: &str) -> Game {
    let mut game = Game::new_full(seats, 44, 26, 91_010, 250, 0, false);
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    let everywhere: Vec<Pos> = game.map.tiles.keys().copied().collect();
    for pos in everywhere {
        let mut tile = Tile::new(pos);
        tile.terrain = "grassland".into();
        *game.map.tiles.get_mut(&pos).unwrap() = tile;
    }
    for (seat, corner) in [(3, 3), (40, 3), (3, 22), (40, 22)]
        .into_iter()
        .take(seats)
        .enumerate()
    {
        game.place_city(seat, at(corner.0, corner.1), None);
    }
    for tile in game.map.tiles.values_mut() {
        if tile.owner_city.is_none() {
            tile.terrain = terrain.into();
        }
    }
    game
}

fn at(column: i32, row: i32) -> Pos {
    crate::hex::offset_to_axial(column, row)
}

fn no_two_touch(game: &Game, sites: &[Pos]) -> bool {
    let apart = |(i, site): (usize, &Pos)| {
        let mut others = sites[i + 1..].iter();
        others.all(|other| game.wdist(*site, *other) > 1)
    };
    sites.iter().enumerate().all(apart)
}

#[cfg(any())]
fn natural_history_lays_six_sites_a_civilization_and_cultural_heritage_two_wrecks() {
    let mut game = world(91_001);
    assert!(lying(&game, SITE).is_empty() && lying(&game, WRECK).is_empty());

    learn(&mut game, 1, "natural_history");
    let sites = lying(&game, SITE);
    assert_eq!((sites.len(), lying(&game, WRECK).len()), (24, 0));
    assert_eq!(game.antiquities.len(), 24);
    for site in &sites {
        let tile = &game.map.tiles[site];
        assert!(!game.rules.is_water(tile));
        assert!(tile.improvement.is_none() && tile.district.is_none());
    }
    assert!(no_two_touch(&game, &sites));

    // The next civilization to learn it finds the same sites, and nothing that
    // happens on land from then on leaves another.
    learn(&mut game, 0, "natural_history");
    let pos = open_land(&game)[0];
    game.leave_in_the_ground(pos, 0, None);
    assert_eq!(lying(&game, SITE), sites);
    assert!(game.past_events.is_empty());

    // The sea goes on keeping its wrecks until the first Cultural Heritage.
    let coast = |tile: &Tile| tile.terrain == "coast" && game.can_hold_antiquities(tile, true);
    let coast = game
        .map
        .tiles
        .values()
        .find(|tile| coast(tile))
        .unwrap()
        .pos;
    game.leave_a_battle(coast, 0, 1, true);
    assert_eq!(game.past_events.len(), 1);
    learn(&mut game, 2, "cultural_heritage");
    let wrecks = lying(&game, WRECK);
    assert_eq!((lying(&game, SITE), wrecks.len()), (sites, 8));
    assert!(wrecks.contains(&coast) && no_two_touch(&game, &wrecks));
    assert!(wrecks.iter().all(|wreck| {
        let tile = &game.map.tiles[wreck];
        game.rules.is_water(tile) && tile.terrain != "lake"
    }));
    let kept = game.antiquities.clone();
    learn(&mut game, 3, "cultural_heritage");
    game.leave_a_battle(coast, 0, 1, true);
    assert!(game.past_events.is_empty() && *game.antiquities == *kept);
}

/// Twelve sites for two civilizations, and more events than that: every site is
/// where one was, or beside a plot that cannot hold a site itself.
#[cfg(any())]
fn sites_lie_where_something_happened_or_beside_it() {
    let mut game = bare(2, "grassland");
    let fields: Vec<Pos> = (0..16)
        .map(|i| at(10 + 3 * (i % 8), 8 + 4 * (i / 8)))
        .collect();
    for field in &fields {
        game.leave_a_battle(*field, 0, 1, false);
    }
    let mut busy = game.clone();
    learn(&mut busy, 0, "natural_history");
    let sites = lying(&busy, SITE);
    assert_eq!(sites.len(), 12);
    assert!(sites.iter().all(|site| fields.contains(site)));

    // On built-over ground it is a plot beside, at half the worth.
    for field in &fields {
        game.map.tiles.get_mut(field).unwrap().improvement = Some("farm".into());
    }
    let places = game.places_for_antiquities(false, 12);
    assert!(places.len() > 16);
    for place in &places {
        assert!(!fields.contains(&place.pos));
        assert!(fields
            .iter()
            .any(|field| game.wdist(*field, place.pos) == 1));
        let slot = game.map.tiles.index_of(place.pos).unwrap();
        let own = game.antiquity_priority(slot, &game.map.tiles[&place.pos]);
        assert_eq!(place.score, 50 * own);
        assert!(place.left.is_some());
    }

    // Too few events, and the rest of the world is asked as well.
    let mut quiet = bare(2, "grassland");
    quiet.leave_a_battle(fields[0], 0, 1, false);
    let places = quiet.places_for_antiquities(false, 12);
    assert!(places.len() > 100);
    assert_eq!(
        places.iter().filter(|place| place.left.is_some()).count(),
        1
    );
    learn(&mut quiet, 0, "natural_history");
    let sites = lying(&quiet, SITE);
    assert!(sites.len() == 12 && sites.contains(&fields[0]));
    assert!(no_two_touch(&quiet, &sites));
}

#[cfg(any())]
fn a_plot_counts_for_its_ground_and_for_being_left_alone() {
    let mut game = bare(2, "grassland");
    let plot = at(20, 12);
    let worth =
        |game: &Game, digit: usize| game.antiquity_priority(120 + digit, &game.map.tiles[&plot]);
    // Grassland's 2 and the last digit, with no road, no owner and no unit.
    assert_eq!(worth(&game, 0), 2 * 2 * 3 * 2);
    assert_eq!(worth(&game, 7), 9 * 2 * 3 * 2);
    for (terrain, feature, priority) in [
        ("plains", None, 2),
        ("desert", None, 5),
        ("desert", Some("oasis"), 7),
        ("desert", Some("floodplains"), 6),
        ("tundra", Some("forest"), 5),
        ("snow", None, 1),
        ("plains", Some("jungle"), 7),
        ("grassland", Some("volcanic_soil"), 3),
        ("coast", Some("reef"), 2),
        ("ocean", None, 0),
    ] {
        let tile = game.map.tiles.get_mut(&plot).unwrap();
        (tile.terrain, tile.feature) = (terrain.into(), feature.map(Name::new));
        assert_eq!(worth(&game, 0), priority * 12, "{terrain} {feature:?}");
    }
    let tile = game.map.tiles.get_mut(&plot).unwrap();
    (tile.terrain, tile.feature) = ("grassland".into(), None);
    tile.road = 1;
    assert_eq!(worth(&game, 0), 2 * 3 * 2);
    game.spawn_unit("warrior", 0, plot);
    assert_eq!(worth(&game, 0), 2 * 3);
    let city = *game.cities.keys().next().unwrap();
    game.map.tiles.get_mut(&plot).unwrap().owner_city = Some(city);
    assert_eq!(worth(&game, 0), 2 * 2);
    game.players[0].is_minor = true;
    assert_eq!(worth(&game, 0), 2);
}

/// A site nobody remembers is of the two peoples that started nearest, and every
/// site a people has counts as two plots more.
#[cfg(any())]
fn a_forgotten_relic_is_of_the_peoples_that_started_near() {
    let mut game = bare(4, "grassland");
    let mut named = vec![0; game.players.len()];
    let relic = game.forgotten_relic(at(8, 3), &mut named);
    assert_eq!((relic.acting, relic.target, relic.era), (0, Some(1), 0));
    assert_eq!(named[..4], [1, 1, 0, 0]);
    named = vec![9, 0, 0, 0, 0];
    named.resize(game.players.len(), 0);
    let relic = game.forgotten_relic(at(8, 3), &mut named);
    assert_eq!(relic.acting, 1);

    // With three eras behind it, the present one has 2 lots of 14 and the
    // first one 5.
    for (tech, spec) in game.rules.clone().techs.iter() {
        if spec.era <= 3 {
            game.players[0].techs.insert(Name::new(tech));
        }
    }
    let mut eras = [0; 5];
    for _ in 0..14_000 {
        let relic = game.forgotten_relic(at(8, 3), &mut vec![0; named.len()]);
        eras[relic.era] += 1;
    }
    for (era, lots) in [5_000, 4_000, 3_000, 2_000, 0].into_iter().enumerate() {
        assert!((lots - 300..=lots + 300).contains(&eras[era]), "{eras:?}");
    }
}

#[cfg(any())]
fn the_first_event_on_a_plot_is_what_lies_there() {
    let mut game = world(91_002);
    let pos = open_land(&game)[0];
    game.leave_in_the_ground(pos, 2, None);
    game.leave_a_battle(pos, 0, 1, true);
    let village = Antiquity {
        era: 0,
        acting: 2,
        target: None,
    };
    assert_eq!(game.past_events[&(pos, false)].left, village);

    // Each side has reached an era of its own, and the older one counts. No
    // Artifact is of an era after the Industrial one.
    let mut reach = |pid: usize, era: usize| {
        for (tech, spec) in game.rules.clone().techs.iter() {
            if spec.era <= era {
                game.players[pid].techs.insert(Name::new(tech));
            }
        }
    };
    reach(0, 6);
    reach(1, 2);
    reach(3, 5);
    let [second, third] = [1, 2].map(|i| open_land(&game)[i]);
    game.leave_a_battle(second, 0, 1, false);
    game.leave_a_battle(third, 0, 3, false);
    assert_eq!(game.past_events[&(second, false)].left.era, 2);
    assert_eq!(game.past_events[&(third, false)].left.era, 4);
}

/// A battle at sea leaves a wreck where a ship went down, and may leave a site
/// on the shore beside it where none did.
#[cfg(any())]
fn a_battle_at_sea_leaves_a_wreck_only_when_a_ship_is_sunk() {
    let mut game = bare(2, "ocean");
    let shore = at(20, 12);
    game.map.tiles.get_mut(&shore).unwrap().terrain = "desert".into();
    let sea = game.map.neighbors(shore)[0];
    game.leave_a_battle(sea, 0, 1, false);
    game.leave_a_battle(sea, 1, 0, true);
    assert_eq!(game.past_events[&(sea, false)].left.acting, 0);
    assert_eq!(game.past_events[&(sea, true)].left.acting, 1);
    learn(&mut game, 0, "natural_history");
    assert_eq!(game.antiquities[&shore].acting, 0);
    learn(&mut game, 0, "cultural_heritage");
    assert_eq!(game.antiquities[&sea].acting, 1);
}

#[cfg(any())]
fn a_village_a_camp_and_a_fight_leave_something() {
    let mut game = world(91_003);
    let barbarians = game.barb_pid.unwrap();
    let land: Vec<Pos> = open_land(&game)
        .into_iter()
        .filter(|&pos| {
            game.map
                .neighbors(pos)
                .into_iter()
                .any(|beside| is_open_land(&game, beside))
        })
        .collect();

    let hut = land[0];
    game.map.tiles.get_mut(&hut).unwrap().improvement = Some(crate::name!("goody_hut"));
    let scout = game.spawn_unit("scout", 1, hut);
    game.maybe_goody_hut(scout);
    assert_eq!(
        (
            game.past_events[&(hut, false)].left.acting,
            game.past_events[&(hut, false)].left.target
        ),
        (1, None)
    );

    let camp = *land.last().unwrap();
    game.map.tiles.get_mut(&camp).unwrap().improvement = Some(crate::name!("barbarian_camp"));
    game.barb_camps.insert(camp, 0);
    let warrior = game.spawn_unit("warrior", 0, camp);
    game.maybe_clear_camp(warrior);
    assert_eq!(
        (
            game.past_events[&(camp, false)].left.acting,
            game.past_events[&(camp, false)].left.target
        ),
        (0, None)
    );

    let field = game
        .map
        .neighbors(camp)
        .into_iter()
        .find(|&beside| is_open_land(&game, beside))
        .unwrap();
    game.spawn_unit("warrior", barbarians, field);
    game.units.get_mut(&warrior).unwrap().moves_left = 4.0;
    game.apply(
        0,
        &Action::Attack {
            unit: warrior,
            target: field,
        },
    )
    .unwrap();
    assert_eq!(
        (
            game.past_events[&(field, false)].left.acting,
            game.past_events[&(field, false)].left.target
        ),
        (0, Some(barbarians))
    );
}

#[cfg(any())]
fn a_dig_brings_up_what_happened_there() {
    let mut game = world(91_004);
    let civ = |game: &Game, pid: usize| game.players[pid].civ.clone();
    let [first, second, third] = [0, 1, 2].map(|i| open_land(&game)[i * 3]);
    let fight = Antiquity {
        era: 2,
        acting: 1,
        target: Some(2),
    };
    let camp = Antiquity {
        target: None,
        ..fight
    };
    for (pos, left) in [(first, fight), (second, fight), (third, camp)] {
        game.antiquities.insert(pos, left);
    }

    assert_eq!(game.dig_up(0, first), (2, civ(&game, 1)));
    game.grant_great_work(0, "artifact", 2, &civ(&game, 1));
    // With one of the attacker's already in hand, the defender's is taken.
    assert_eq!(game.dig_up(0, second), (2, civ(&game, 2)));
    // A camp or a village had one side only.
    assert_eq!(game.dig_up(0, third), (2, civ(&game, 1)));
    assert!(game.antiquities.is_empty());
}

#[cfg(any())]
fn a_later_start_opens_with_its_sites() {
    for (start_era, wrecks) in [(6, 0), (7, 4)] {
        let game = Game::new_with(GameOptions {
            start_era,
            ..GameOptions::new(2, 44, 26, 91_006, 250, 3)
        });
        assert_eq!(
            (game.antiquities_laid, game.wrecks_laid),
            (true, wrecks > 0)
        );
        let lie = (lying(&game, SITE).len(), lying(&game, WRECK).len());
        assert_eq!(lie, (12, wrecks));
    }
}

#[cfg(any())]
fn a_save_keeps_what_lies_there_and_no_view_shows_it() {
    let mut game = Game::new_full(2, 44, 26, 91_005, 250, 0, true);
    let pos = open_land(&game)[0];
    let reload = |game: &Game| -> Game {
        serde_json::from_str(&serde_json::to_string(game).unwrap()).unwrap()
    };
    game.leave_in_the_ground(pos, 1, None);
    assert!(*reload(&game).past_events == *game.past_events);
    learn(&mut game, 0, "natural_history");
    let restored = reload(&game);
    assert!(restored.antiquities_laid && !restored.wrecks_laid);
    assert!(*restored.antiquities == *game.antiquities);

    let view = game.player_decision_view(0);
    assert!(view.antiquities.is_empty() && view.past_events.is_empty());
    assert!(view.antiquities_laid && view.wrecks_laid);
}

/// A save from before Shipwrecks were laid on their own has the events in the
/// list of the sites, and one with its sites laid has its wrecks as well.
#[cfg(any())]
fn an_older_save_opens_as_it_was() {
    let mut game = bare(2, "ocean");
    let (land, sea) = (game.cities.values().next().unwrap().pos, at(20, 12));
    let left = Antiquity {
        era: 1,
        acting: 1,
        target: Some(0),
    };
    game.antiquities.insert(land, left);
    game.antiquities.insert(sea, left);
    let mut save = serde_json::to_value(&game).unwrap();
    let old: Game = serde_json::from_value(save.clone()).unwrap();
    assert!(old.antiquities.is_empty() && !old.wrecks_laid);
    let event = PastEvent { turn: 0, left };
    assert_eq!(old.past_events[&(land, false)], event);
    assert_eq!(old.past_events[&(sea, true)], event);

    save["antiquities_laid"] = true.into();
    let old: Game = serde_json::from_value(save).unwrap();
    assert!(old.wrecks_laid && old.past_events.is_empty());
    assert!(*old.antiquities == *game.antiquities);
}
