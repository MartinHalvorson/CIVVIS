use super::*;

/// A four-seat board played until our capital stands, as the site gate's own
/// live-board test plays it.
fn played_capital(seed: u64) -> (Game, u32) {
    let mut game = Game::new_full(4, 24, 16, seed, 200, 1, false);
    let mut ais: Vec<AdvancedAi> = (0..game.players.len()).map(|_| AdvancedAi::new()).collect();
    while game.player_city_ids(0).is_empty() && game.turn < 40 && game.winner.is_none() {
        let pid = game.current;
        ais[pid].take_turn(&mut game, pid);
        if game.winner.is_none() && game.current == pid {
            let _ = game.apply(pid, &Action::EndTurn);
        }
    }
    let cid = game.player_city_ids(0)[0];
    (game, cid)
}

/// A two-seat board with our capital founded where the opening Settler
/// stands, population three, every unit removed and every queue empty.
fn bare_capital(seed: u64) -> (Game, u32) {
    let mut game = Game::new_full(2, 32, 20, seed, 200, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")
        .expect("fixture: a settler");
    game.apply(0, &Action::FoundCity { unit: settler })
        .expect("fixture: the capital founds");
    for pid in 0..2 {
        for uid in game.player_unit_ids(pid) {
            game.remove_unit(uid);
        }
    }
    let cid = game.player_city_ids(0)[0];
    let city = game.cities.get_mut(&cid).expect("fixture: the capital");
    city.pop = 3;
    city.queue.clear();
    game.turn = 12;
    (game, cid)
}

fn seat(gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    if gene {
        ai.enable_delegated_settler_asks_the_walker();
    }
    ai
}

/// The gene ships off, and off it lends nothing.
#[cfg(any())]
fn off_the_gene_lends_no_caps() {
    let (game, _) = played_capital(470_001);
    let ai = seat(false);
    assert!(
        !ai.delegated_settler_asks_the_walker,
        "an OptIn gene ships off"
    );
    assert_eq!(ai.delegated_settler_seat_caps(&game, 0), None);
    let mut on = seat(true);
    assert!(on.delegated_settler_seat_caps(&game, 0).is_some());
    on.disable_delegated_settler_asks_the_walker();
    assert_eq!(on.delegated_settler_seat_caps(&game, 0), None);
}

/// Only cities choosing this turn, those with an empty queue, are lent a
/// cap; the value is that city's own cap.
#[cfg(any())]
fn only_an_empty_queue_is_lent_a_cap() {
    let (mut game, cid) = played_capital(470_001);
    let ai = seat(true);
    game.cities.get_mut(&cid).unwrap().queue.clear();
    let caps = ai.delegated_settler_seat_caps(&game, 0).unwrap();
    assert_eq!(
        caps.get(&cid).copied(),
        Some(ai.settler_site_gate_cap(&game, 0, game.cities[&cid].pos))
    );
    game.cities.get_mut(&cid).unwrap().queue.push(Item::Unit {
        unit: crate::name!("warrior"),
    });
    let caps = ai.delegated_settler_seat_caps(&game, 0).unwrap();
    assert!(!caps.contains_key(&cid), "a busy queue is not choosing");
}

/// At the city target no Settler arm has room, so no city is scanned for a
/// cap. A Settler already walking counts towards the target.
#[cfg(any())]
fn an_empire_at_its_city_target_scans_no_sites() {
    let (mut game, cid) = played_capital(470_001);
    game.cities.get_mut(&cid).unwrap().queue.clear();
    for unit in game.player_unit_ids(0) {
        if game.units[&unit].kind == "settler" {
            game.remove_unit(unit);
        }
    }
    let mut ai = seat(true);
    let held = game.player_city_ids(0).len() as f64;
    ai.base.w.city_target = held + 1.0;
    assert!(ai.delegated_settler_seat_caps(&game, 0).is_some());
    let at = game.cities[&cid].pos;
    game.spawn_unit("settler", 0, at);
    assert_eq!(ai.delegated_settler_seat_caps(&game, 0), None);
    ai.base.w.city_target = held + 2.0;
    assert!(ai.delegated_settler_seat_caps(&game, 0).is_some());
}

/// No cap lent admits every Settler; a lent cap admits below it only, and
/// a city that was not lent one reads its own gates.
#[cfg(any())]
fn a_lent_cap_admits_below_it_only() {
    let mut base = BasicAi::new();
    assert!(base.settler_seat_admits(7, 0));
    assert!(base.settler_seat_admits(7, 50));
    base.settler_seat_caps = Some(BTreeMap::from([(7, 2), (8, 0)]));
    assert!(base.settler_seat_admits(7, 0));
    assert!(base.settler_seat_admits(7, 1));
    assert!(!base.settler_seat_admits(7, 2));
    assert!(!base.settler_seat_admits(8, 0), "no free seat: no Settler");
    assert!(base.settler_seat_admits(9, 3), "a city without a cap");
}

/// The delegated governor's pick: with the cap at zero it never starts a
/// Settler, and with room under the cap it picks exactly what it picks
/// with no cap. At least one fixture picks a Settler uncapped, so the
/// refusal is exercised.
#[cfg(any())]
fn the_governor_starts_no_settler_past_the_cap() {
    let mut uncapped_settlers = 0;
    for seed in [936_431, 470_001, 5_416, 97, 9_311, 31_337] {
        let (game, cid) = bare_capital(seed);
        let mut base = BasicAi::new();
        let pick = |base: &BasicAi| base.pick_item(&game, 0, cid, 1, 0, 10, 10, 0, 99, 99, 99);
        let uncapped = pick(&base);
        let is_settler =
            |item: &Option<Item>| matches!(item, Some(Item::Unit { unit }) if unit == "settler");
        if is_settler(&uncapped) {
            uncapped_settlers += 1;
        }
        base.settler_seat_caps = Some(BTreeMap::from([(cid, 0)]));
        assert!(
            !is_settler(&pick(&base)),
            "seed {seed}: no free seat, no Settler"
        );
        base.settler_seat_caps = Some(BTreeMap::from([(cid, 5)]));
        assert_eq!(pick(&base), uncapped, "seed {seed}: room under the cap");
    }
    assert!(
        uncapped_settlers > 0,
        "no fixture picked a Settler, so the cap was never tested"
    );
}
