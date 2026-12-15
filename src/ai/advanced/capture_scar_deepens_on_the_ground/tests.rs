use super::*;
use crate::game::Action;

fn open_land(g: &Game, pos: Pos) -> bool {
    g.city_at(pos).is_none()
        && g.unit_ids_at(pos).is_empty()
        && g.map
            .get(pos)
            .is_some_and(|tile| g.rules.is_passable(tile) && !g.rules.is_water(tile))
}

/// Two majors, player 0's capital founded, turn 31. Returns the game and
/// two open tiles: `ground`, six or more tiles from the capital, and `far`,
/// more than twice the scar radius from `ground`.
fn board() -> (Game, Pos, Pos) {
    let mut game = Game::new_full(2, 24, 16, 91_407, 60, 0, false);
    game.current = 0;
    let founding_settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")
        .expect("player 0 has a starting Settler");
    game.apply(
        0,
        &Action::FoundCity {
            unit: founding_settler,
        },
    )
    .expect("the starting Settler founds the capital");
    game.turn = 31;
    let home = game.player_city_ids(0)[0];
    let home = game.cities[&home].pos;
    let mut open: Vec<Pos> = game
        .map
        .tiles
        .keys()
        .copied()
        .filter(|pos| game.wdist(*pos, home) >= 6 && open_land(&game, *pos))
        .collect();
    open.sort();
    let ground = *open.first().expect("open land away from the capital");
    let far = *open
        .iter()
        .find(|pos| game.wdist(**pos, ground) > 2 * SETTLER_CAPTURE_SCAR_RADIUS)
        .expect("open land far from the ground");
    (game, ground, far)
}

/// The live seat: the bridge's capture lessons, with or without the gene.
fn seat(gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_live_bridge();
    assert!(
        ai.live_settler_capture_lessons,
        "the live bridge carries the lessons"
    );
    if gene {
        ai.enable_capture_scar_deepens_on_the_ground();
    }
    ai
}

/// A Settler of player 0 at `at` leaves the board without founding.
fn lose_settler(ai: &mut AdvancedAi, game: &mut Game, at: Pos) {
    let taken = game.spawn_test_unit("settler", 0, at);
    ai.settler_last_seen.insert(taken, at);
    game.remove_unit(taken);
    ai.resolve_vanished_settlers(game, 0);
}

#[cfg(any())]
fn capture_scar_deepens_on_the_ground_is_opt_in() {
    let ai = seat(false);
    assert!(!ai.capture_scar_deepens_on_the_ground, "the gene ships off");
}

/// Live Emperor Inca 004156Z: the same tile took Settlers at t31, t74 and
/// t101. The first capture scars as before; the second on the same ground
/// scars twice as long, the third four times. Off, every scar is the first.
#[cfg(any())]
fn ground_that_took_a_settler_before_is_retired_longer() {
    let (mut game, ground, _) = board();
    let first = game.standard_duration(SETTLER_DEAD_SITE_AVOID_TURNS);
    let mut gene = seat(true);
    let mut stock = seat(false);
    let journal = crate::reasoning::Journal::recording();
    gene.attach_journal(journal.handle());

    lose_settler(&mut gene, &mut game, ground);
    lose_settler(&mut stock, &mut game, ground);
    assert_eq!(gene.settler_capture_scars.get(&ground), Some(&(31 + first)));
    assert_eq!(
        stock.settler_capture_scars.get(&ground),
        Some(&(31 + first))
    );

    // The scar has expired when the next Settler is taken there.
    game.turn = 74;
    lose_settler(&mut gene, &mut game, ground);
    lose_settler(&mut stock, &mut game, ground);
    let second = game.standard_duration(2 * SETTLER_DEAD_SITE_AVOID_TURNS);
    assert_eq!(
        gene.settler_capture_scars.get(&ground),
        Some(&(74 + second))
    );
    assert_eq!(
        stock.settler_capture_scars.get(&ground),
        Some(&(74 + first))
    );

    game.turn = 74 + second + 1;
    let now = game.turn;
    lose_settler(&mut gene, &mut game, ground);
    let third = game.standard_duration(4 * SETTLER_DEAD_SITE_AVOID_TURNS);
    assert_eq!(
        gene.settler_capture_scars.get(&ground),
        Some(&(now + third))
    );

    let lines: Vec<String> = journal
        .since(0)
        .thoughts
        .iter()
        .map(|thought| format!("{} | {}", thought.headline, thought.detail))
        .collect();
    assert!(
        lines
            .iter()
            .any(|line| line.contains("lost again") && line.contains("4 times the first scar")),
        "the journal names the deeper scar; journal:\n{}",
        lines.join("\n")
    );
}

/// A capture on other ground is a first scar, and the depth stops at
/// `CAPTURE_SCAR_MAX_DOUBLINGS`.
#[cfg(any())]
fn only_the_same_ground_deepens_and_the_depth_is_capped() {
    let (mut game, ground, far) = board();
    let mut gene = seat(true);
    lose_settler(&mut gene, &mut game, ground);
    assert_eq!(gene.capture_scar_multiplier(&game, far), 1, "new ground");
    assert_eq!(
        gene.capture_scar_multiplier(&game, ground),
        2,
        "one capture here before"
    );
    for _ in 0..6 {
        gene.remember_capture_ground(ground);
    }
    assert_eq!(
        gene.capture_scar_multiplier(&game, ground),
        1 << CAPTURE_SCAR_MAX_DOUBLINGS,
        "capped"
    );
    let stock = seat(false);
    assert_eq!(
        stock.capture_scar_multiplier(&game, ground),
        1,
        "off, never deeper"
    );
}
