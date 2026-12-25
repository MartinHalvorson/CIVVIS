use super::*;
use crate::game::{Action, GameOptions};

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

/// Let `pid` learn Natural History as a finished civic does.
fn learn_natural_history(game: &mut Game, pid: usize) {
    let civic = crate::name!("natural_history");
    let first = game.players[pid].civics.insert(civic);
    game.apply_tree_completion(pid, false, "natural_history", first);
}

/// Bare land with nothing on it and no unit there.
fn is_open_land(game: &Game, pos: Pos) -> bool {
    let tile = &game.map.tiles[&pos];
    !game.rules.is_water(tile)
        && game.can_hold_antiquities(tile)
        && game.unit_ids_at(pos).is_empty()
}

fn open_land(game: &Game) -> Vec<Pos> {
    game.map
        .tiles
        .keys()
        .copied()
        .filter(|&pos| is_open_land(game, pos))
        .collect()
}

#[cfg(any())]
fn the_first_to_learn_natural_history_lays_six_sites_and_two_wrecks_a_civilization() {
    let mut game = world(91_001);
    assert!(lying(&game, SITE).is_empty() && lying(&game, WRECK).is_empty());

    learn_natural_history(&mut game, 1);
    let (sites, wrecks) = (lying(&game, SITE), lying(&game, WRECK));
    assert_eq!((sites.len(), wrecks.len()), (24, 8));
    assert_eq!(game.antiquities.len(), 32);
    for (i, &site) in sites.iter().enumerate() {
        let tile = &game.map.tiles[&site];
        assert!(!game.rules.is_water(tile));
        assert!(tile.improvement.is_none() && tile.district.is_none());
        // No two sites on land lie side by side.
        assert!(sites[i + 1..]
            .iter()
            .all(|&other| game.wdist(site, other) > 1));
    }
    assert!(wrecks
        .iter()
        .all(|wreck| game.rules.is_water(&game.map.tiles[wreck])));

    // The next civilization to learn it finds the same sites, and nothing
    // that happens now leaves another.
    let kept = game.antiquities.clone();
    learn_natural_history(&mut game, 0);
    let pos = open_land(&game)[0];
    game.leave_in_the_ground(pos, 0, None);
    assert_eq!(lying(&game, SITE), sites);
    assert_eq!(lying(&game, WRECK), wrecks);
    assert!(*game.antiquities == *kept);
}

#[cfg(any())]
fn a_plot_with_a_past_is_four_times_as_likely_to_hold_a_site() {
    let (mut hits, mut plots) = ([0usize; 2], [0usize; 2]);
    for seed in 0..40 {
        let mut game = world(92_000 + seed);
        let land = open_land(&game);
        for (i, &pos) in land.iter().enumerate() {
            if i % 8 == 0 {
                game.leave_a_battle(pos, 0, 1, false);
            }
        }
        learn_natural_history(&mut game, 0);
        for (i, pos) in land.iter().enumerate() {
            let past = usize::from(i % 8 == 0);
            plots[past] += 1;
            hits[past] += usize::from(game.map.tiles[pos].resource.as_deref() == Some(SITE));
        }
    }
    let rate = |past: usize| hits[past] as f64 / plots[past] as f64;
    let ratio = rate(1) / rate(0);
    assert!(
        (3.0..5.0).contains(&ratio),
        "{ratio} from {hits:?} of {plots:?}"
    );
}

#[cfg(any())]
fn the_first_event_on_a_plot_is_what_lies_there() {
    let mut game = world(91_002);
    let pos = open_land(&game)[0];
    game.leave_in_the_ground(pos, 2, None);
    game.world_era = 3;
    game.leave_a_battle(pos, 0, 1, true);
    let village = Antiquity {
        era: 0,
        acting: 2,
        target: None,
    };
    assert_eq!(game.antiquities[&pos], village);

    // No Artifact is of an era after the Industrial one.
    let late = open_land(&game)[1];
    game.world_era = 6;
    game.leave_a_battle(late, 0, 1, false);
    assert_eq!(game.antiquities[&late].era, 4);
}

#[cfg(any())]
fn a_village_a_camp_and_a_fight_leave_something_and_at_sea_only_a_sunk_ship_does() {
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
        (game.antiquities[&hut].acting, game.antiquities[&hut].target),
        (1, None)
    );

    let camp = *land.last().unwrap();
    game.map.tiles.get_mut(&camp).unwrap().improvement = Some(crate::name!("barbarian_camp"));
    game.barb_camps.insert(camp, 0);
    let warrior = game.spawn_unit("warrior", 0, camp);
    game.maybe_clear_camp(warrior);
    assert_eq!(
        (
            game.antiquities[&camp].acting,
            game.antiquities[&camp].target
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
            game.antiquities[&field].acting,
            game.antiquities[&field].target
        ),
        (0, Some(barbarians))
    );

    let coast = *game
        .map
        .tiles
        .iter()
        .find(|(_, tile)| tile.terrain == "coast")
        .unwrap()
        .0;
    game.leave_a_battle(coast, 0, 1, false);
    assert!(!game.antiquities.contains_key(&coast));
    game.leave_a_battle(coast, 0, 1, true);
    assert_eq!(game.antiquities[&coast].target, Some(1));
}

#[cfg(any())]
fn a_dig_brings_up_what_happened_there() {
    let mut game = world(91_004);
    let civ = |game: &Game, pid: usize| game.players[pid].civ.clone();
    let [first, second, third] = [0, 1, 2].map(|i| open_land(&game)[i * 3]);
    game.world_era = 2;
    for pos in [first, second] {
        game.leave_a_battle(pos, 1, 2, false);
    }
    game.leave_in_the_ground(third, 1, None);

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
    let game = Game::new_with(GameOptions {
        start_era: 6,
        ..GameOptions::new(2, 44, 26, 91_006, 250, 3)
    });
    assert!(game.antiquities_laid);
    assert_eq!(
        (lying(&game, SITE).len(), lying(&game, WRECK).len()),
        (12, 4)
    );
}

#[cfg(any())]
fn a_save_keeps_what_lies_there_and_no_view_shows_it() {
    let mut game = Game::new_full(2, 44, 26, 91_005, 250, 0, true);
    let pos = open_land(&game)[0];
    game.leave_in_the_ground(pos, 1, None);
    learn_natural_history(&mut game, 0);
    let saved = serde_json::to_string(&game).unwrap();
    let restored: Game = serde_json::from_str(&saved).unwrap();
    assert!(restored.antiquities_laid);
    assert!(*restored.antiquities == *game.antiquities);

    let view = game.player_decision_view(0);
    assert!(view.antiquities.is_empty() && view.antiquities_laid);
}
