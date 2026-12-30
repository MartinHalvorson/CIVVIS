use super::*;
use crate::ai::BasicAi;
use crate::game::GameOptions;
use crate::rng::Rng;
use crate::setup::MapScript;

/// A map of continents that player 0 knows, and the tiles a land unit can stand on.
fn continents(seed: u64) -> (Game, Vec<Pos>) {
    let mut options = GameOptions::new(6, 74, 46, seed, 250, 9);
    options.map_script = MapScript::Continents;
    let mut g = Game::new_with(options);
    let tiles = g.map.tiles.values().as_slice().iter();
    let land = tiles
        .filter(|tile| !g.rules.is_water(tile) && g.rules.is_passable(tile))
        .map(|tile| tile.pos)
        .collect();
    let explored: Vec<Pos> = g.map.tiles.keys().copied().collect();
    g.players[0].explored.extend(explored);
    (g, land)
}

fn any(rng: &mut Rng, land: &[Pos]) -> Pos {
    land[rng.randint(0, land.len() as i32 - 1) as usize]
}

/// Once steps are refused the march gets the same step as before, or one refused for another.
#[test]
fn a_refused_step_stands_for_another_refused_one_only() {
    let mut rng = Rng::new(11);
    let (mut g, land) = continents(6);
    let (mut asked, mut moved, mut refused, mut held, mut known) = (0, 0, 0, 0, 0);
    for _ in 0..200 {
        let uid = g.spawn_test_unit("apostle", 0, any(&mut rng, &land));
        let mut tiles: Vec<Pos> = g.nbrs(g.units[&uid].pos).to_vec();
        tiles.retain(|tile| g.can_move(uid, *tile) && rng.randint(0, 2) == 0);
        let shut: Vec<Pos> = (tiles.iter().copied())
            .filter(|_| rng.randint(0, 2) > 0)
            .collect();
        let before = SafeSteps::new(tiles.clone());
        let mut after = SafeSteps::new(tiles);
        if let Some(step) = shut.first() {
            after.refuse(*step, |tile| shut.contains(&tile));
        }
        for _ in 0..20 {
            let to = any(&mut rng, &land);
            let one = before.toward(&g, uid, to, 1);
            let other = after.toward(&g, uid, to, 1);
            let is_shut = |step: Option<Pos>| step.is_some_and(|step| shut.contains(&step));
            assert!(
                one == other || (is_shut(one) && is_shut(other)),
                "to {to:?}"
            );
            asked += 1;
            moved += usize::from(one.is_some() && !is_shut(one));
            refused += usize::from(is_shut(one));
            held += usize::from(one.is_none());
            known += usize::from(is_shut(one) && after.refused.len() == after.tiles.len());
        }
        g.remove_unit(uid);
    }
    let kinds = [moved, refused, held, known];
    assert!(kinds.iter().all(|kind| kind * 10 > asked), "{kinds:?}");
}

/// Only a safe step can be refused, and one refused for good stays so.
#[test]
fn a_march_remembers_what_it_would_not_do() {
    let steps = [(1, 1), (1, 2), (2, 1), (2, 2)];
    let mut safe = SafeSteps::new(steps.to_vec());
    safe.refuse((99, 99), |_| false);
    assert!(safe.refused.is_empty());
    safe.refuse(steps[3], |tile| tile == steps[1]);
    assert_eq!(safe.refused, [steps[1], steps[3]]);
    safe.refuse(steps[0], |_| false);
    assert_eq!(safe.refused, [steps[0], steps[1], steps[3]]);
    assert!(!safe.all_refused());
    safe.refuse_those(|tile| tile == steps[2]);
    assert!(safe.all_refused());
}

/// A unit that is said to step nowhere does not, whatever its target.
#[test]
fn a_cornered_unit_steps_nowhere() {
    let mut rng = Rng::new(23);
    let (mut g, land) = continents(8);
    let (mut corners, mut asked, mut stood) = (0, 0, 0);
    for _ in 0..900 {
        let uid = g.spawn_test_unit("apostle", 0, any(&mut rng, &land));
        g.units.get_mut(&uid).unwrap().moves_left = 2.0;
        // It walks a step, so the tile it came from is shut to it, and rough ground too dear.
        let ai = BasicAi::new();
        let beside = g.nbrs(g.units[&uid].pos).to_vec();
        let step = any(&mut rng, &beside);
        if g.can_move(uid, step) && ai.path_move(&mut g, 0, uid, step) {
            let nowhere = ai.steps_nowhere(&g, uid);
            corners += usize::from(nowhere);
            let here = g.units[&uid].pos;
            for _ in 0..12 {
                let to = any(&mut rng, &land);
                if g.pass_through_destination(uid, to, 1).is_some() {
                    continue;
                }
                let mut then = g.clone();
                let acted = ai.clone().step_toward_range(&mut then, 0, uid, to, 1);
                assert!(!nowhere || !acted, "{here:?} to {to:?}");
                asked += usize::from(nowhere);
                stood += usize::from(!nowhere && acted);
            }
        }
        g.remove_unit(uid);
    }
    assert!(
        corners > 20 && asked > 200 && stood > 200,
        "{corners} {asked} {stood}"
    );
}
