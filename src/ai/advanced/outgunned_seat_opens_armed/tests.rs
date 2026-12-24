use super::super::test_support::opt_in_off_in_both_controllers;
use super::*;
use crate::ai::advanced::GrandStrategy;
use crate::setup::GameSpeed;

#[cfg(any())]
fn outgunned_seat_opens_armed_is_opt_in() {
    opt_in_off_in_both_controllers("outgunned-seat-opens-armed", |ai| {
        ai.outgunned_seat_opens_armed
    });
}

/// Two majors at Online turn 30, our seat human (the difficulty arms the other
/// one), with Archery and Political Philosophy, a founded capital that makes
/// something and no soldier.
fn opening(difficulty: &str, gene: bool) -> (Game, AdvancedAi, u32) {
    let mut g = Game::new_full(2, 24, 16, 41_046, 250, 0, false);
    g.game_speed = GameSpeed::Online;
    g.turn = 30;
    g.difficulty = difficulty.to_string();
    g.human_seats.insert(0);
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| g.units[unit].kind == "settler")
        .expect("every major starts with a settler");
    g.apply(0, &Action::FoundCity { unit: settler })
        .expect("the capital is founded where the settler stands");
    for unit in g.player_unit_ids(0) {
        g.remove_unit(unit);
    }
    let player = &mut g.players[0];
    player.government = Some("chiefdom".to_string());
    player.techs.insert(crate::name!("archery"));
    player.civics.insert(crate::name!("code_of_laws"));
    player.civics.insert(crate::name!("political_philosophy"));
    let mut ai = AdvancedAi::new();
    if gene {
        ai.enable_outgunned_seat_opens_armed();
    }
    let city = g.player_city_ids(0)[0];
    g.cities.get_mut(&city).expect("our capital").queue = vec![unit_item("warrior")];
    (g, ai, city)
}

fn unit_item(unit: &str) -> Item {
    Item::Unit {
        unit: Name::from(unit),
    }
}

fn head(g: &Game, city: u32) -> Option<Item> {
    g.cities[&city].queue.first().cloned()
}

fn government_after(difficulty: &str, gene: bool, running: &str) -> Option<String> {
    let (mut g, ai, _) = opening(difficulty, gene);
    g.players[0].government = Some(running.to_string());
    ai.strategic_government(&mut g, 0, GrandStrategy::Science);
    g.players[0].government.clone()
}

#[cfg(any())]
fn at_deity_the_science_lane_takes_oligarchy_first() {
    assert_eq!(
        government_after("deity", false, "chiefdom").as_deref(),
        Some("classical_republic")
    );
    assert_eq!(
        government_after("deity", true, "chiefdom").as_deref(),
        Some("oligarchy")
    );
}

#[cfg(any())]
fn below_deity_the_government_is_unchanged() {
    for difficulty in ["prince", "emperor", "immortal"] {
        assert_eq!(
            government_after(difficulty, true, "chiefdom").as_deref(),
            Some("classical_republic"),
            "{difficulty}"
        );
    }
}

#[cfg(any())]
fn a_republic_already_running_is_kept() {
    assert_eq!(
        government_after("deity", true, "classical_republic").as_deref(),
        Some("classical_republic")
    );
}

#[cfg(any())]
fn the_opening_trains_an_archer_ahead_of_the_queue() {
    let (mut g, ai, city) = opening("deity", true);
    ai.claim_opening_archer(&mut g, 0);
    assert_eq!(head(&g, city), Some(unit_item("archer")));
}

#[cfg(any())]
fn no_archer_is_claimed_with_the_gene_off_or_below_deity() {
    for (difficulty, gene) in [("deity", false), ("immortal", true), ("prince", true)] {
        let (mut g, ai, city) = opening(difficulty, gene);
        ai.claim_opening_archer(&mut g, 0);
        assert_eq!(head(&g, city), Some(unit_item("warrior")), "{difficulty}");
    }
}

#[cfg(any())]
fn the_archers_keep_to_their_window() {
    for (turn, claimed) in [(19, false), (20, true), (60, true), (61, false)] {
        let (mut g, ai, city) = opening("deity", true);
        g.turn = turn;
        ai.claim_opening_archer(&mut g, 0);
        assert_eq!(
            head(&g, city) == Some(unit_item("archer")),
            claimed,
            "turn {turn}"
        );
    }
}

#[cfg(any())]
fn a_settler_keeps_its_queue() {
    let (mut g, ai, city) = opening("deity", true);
    g.cities.get_mut(&city).expect("our capital").queue = vec![unit_item("settler")];
    ai.claim_opening_archer(&mut g, 0);
    assert_eq!(head(&g, city), Some(unit_item("settler")));
}

#[cfg(any())]
fn four_shooters_are_enough() {
    for (held, claimed) in [(OPENING_ARCHERS - 1, true), (OPENING_ARCHERS, false)] {
        let (mut g, ai, city) = opening("deity", true);
        let pos = g.cities[&city].pos;
        for _ in 0..held {
            g.spawn_unit("archer", 0, pos);
        }
        ai.claim_opening_archer(&mut g, 0);
        assert_eq!(
            head(&g, city) == Some(unit_item("archer")),
            claimed,
            "{held} held"
        );
    }
}
