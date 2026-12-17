use super::super::outgunned_peace_learns_the_upgrade::OUTGUNNED_UPGRADE_FROM;
use super::*;

/// Two majors who have met, our city and theirs six tiles apart, two of our
/// Archers in our city (their upgrade is the Crossbowman, at Machinery),
/// Rome at 2.5 times our power, inside the window. Returns the game.
fn neighbours() -> Option<Game> {
    let mut game = Game::new_full(2, 32, 20, 936_221, 200, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")?;
    game.apply(0, &Action::FoundCity { unit: settler }).ok()?;
    for pid in 0..2 {
        for uid in game.player_unit_ids(pid) {
            game.remove_unit(uid);
        }
    }
    let ours = game.player_city_ids(0)[0];
    let home = game.cities[&ours].pos;
    let mut sites: Vec<Pos> = game
        .map
        .tiles
        .iter()
        .filter(|(pos, tile)| game.wdist(**pos, home) == 6 && !game.rules.is_water(tile))
        .map(|(pos, _)| *pos)
        .collect();
    sites.sort();
    let site = *sites.first()?;
    game.place_city(1, site, None);
    game.players[0].met.insert(1);
    game.players[1].met.insert(0);
    game.spawn_test_unit("archer", 0, home);
    game.spawn_test_unit("archer", 0, home);
    game.turn = game.standard_duration(OUTGUNNED_UPGRADE_FROM) + 5;
    power(&mut game, 0, 100.0);
    power(&mut game, 1, 250.0);
    game.players[0].techs.remove(&crate::name!("writing"));
    Some(game)
}

fn power(game: &mut Game, pid: usize, value: f64) {
    std::sync::Arc::make_mut(&mut game.observed_military_power).insert(pid, value);
}

fn waits_for_writing() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai
}

#[test]
fn research_takes_a_step_toward_writing_at_peace() {
    let Some(mut game) = neighbours() else {
        return;
    };
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 1,
        assessed_turn: game.turn,
        rush: false,
    };
    let mut path = vec![crate::name!("writing")];
    let mut at = 0;
    while at < path.len() {
        for need in &game.rules.techs[path[at]].requires {
            if !path.contains(need) {
                path.push(*need);
            }
        }
        at += 1;
    }
    game.players[0].research = None;
    waits_for_writing().advanced_research(&mut game, 0, &plan);
    let pick = game.players[0].research.clone().expect("a research pick");
    assert!(
        path.iter().any(|tech| tech.as_str() == pick),
        "{pick} is not on the way to Writing: {path:?}"
    );
}
