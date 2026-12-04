//! The cities' part of the attack-envelope keys is kept with the roster.
//! Whatever is done to the cities, the kept value must be a fresh fold of
//! the roster it travels with, and the whole key must still move when a
//! city changes hands.
use super::*;
use crate::game::Game;

fn assert_fresh(g: &Game, step: &str) -> u64 {
    let kept = BasicAi::envelope_city_fingerprint(g);
    assert_eq!(kept, BasicAi::envelope_city_fold(&g.cities), "{step}");
    // Asked again, the kept value answers.
    assert_eq!(
        BasicAi::envelope_city_fingerprint(g),
        kept,
        "{step}, asked again"
    );
    kept
}

#[test]
fn the_kept_city_fold_is_a_fresh_fold_after_every_kind_of_city_write() {
    let mut g = Game::new_full(2, 28, 18, 5_161, 300, 0, false);
    let empty = assert_fresh(&g, "before any city");
    let mut founded = Vec::new();
    for pid in 0..2 {
        let settler = g
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| g.units[unit].kind == "settler")
            .unwrap();
        founded.push(g.found_city_for(pid, g.units[&settler].pos, None));
        g.remove_unit(settler);
    }
    let two = assert_fresh(&g, "two capitals founded");
    assert_ne!(two, empty);

    // A capture: the owner changes through a mutable handle.
    g.cities.get_mut(&founded[1]).unwrap().owner = 0;
    let captured = assert_fresh(&g, "capital captured");
    assert_ne!(captured, two);
    // A write that changes nothing the fold reads still drops the kept value,
    // and the fresh fold gives the same number back.
    g.cities.get_mut(&founded[1]).unwrap().pop += 1;
    assert_eq!(assert_fresh(&g, "population written"), captured);
    g.cities
        .values_mut()
        .for_each(|city| city.pop = city.pop.max(0));
    assert_eq!(assert_fresh(&g, "every city exposed"), captured);

    // A copy carries the value with the roster it describes; writing the
    // copy leaves the original's alone.
    let mut branch = g.clone();
    assert_eq!(assert_fresh(&branch, "cloned"), captured);
    branch.cities.get_mut(&founded[1]).unwrap().owner = 1;
    assert_eq!(assert_fresh(&branch, "branch hands it back"), two);
    assert_eq!(
        assert_fresh(&g, "original after the branch wrote"),
        captured
    );

    // A whole roster assigned over another brings its own value with it.
    g.cities = branch.cities.clone();
    assert_eq!(assert_fresh(&g, "roster assigned"), two);
    let moved = g.cities[&founded[0]].clone();
    g.cities.remove(&founded[0]);
    assert_fresh(&g, "city removed");
    g.cities.insert(moved.id, moved);
    assert_eq!(assert_fresh(&g, "city put back"), two);
    g.cities.clear();
    assert_eq!(assert_fresh(&g, "roster cleared"), empty);
}

#[test]
fn the_attack_envelope_key_moves_when_a_city_changes_hands() {
    let mut g = Game::new_full(2, 28, 18, 5_162, 300, 0, false);
    let mut founded = Vec::new();
    for pid in 0..2 {
        let settler = g
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| g.units[unit].kind == "settler")
            .unwrap();
        founded.push(g.found_city_for(pid, g.units[&settler].pos, None));
        g.remove_unit(settler);
    }
    let key = |g: &Game| BasicAi::attack_envelope_fingerprint(g, None);
    let before = key(&g);
    assert_eq!(key(&g), before, "an unchanged board keeps its key");
    g.cities.get_mut(&founded[1]).unwrap().owner = 0;
    let captured = key(&g);
    assert_ne!(captured, before, "a capture moves the key");
    g.cities.get_mut(&founded[1]).unwrap().owner = 1;
    assert_eq!(key(&g), before, "handing it back restores the key");
}
