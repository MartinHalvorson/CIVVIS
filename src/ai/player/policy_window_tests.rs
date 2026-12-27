//! A production player's cards change only in the window Civilization VI opens.
use super::policy_window::PolicyWindow;
use super::*;
use crate::game::GameOptions;

fn board(seed: u64) -> Game {
    let mut game = Game::new_full(2, 24, 16, seed, 250, 0, false);
    game.players[0].government = Some("chiefdom".into());
    game.players[0].civics.insert(crate::name!("code_of_laws"));
    game
}

/// Fill the two Chiefdom slots, so that no slot stands empty.
fn full_deck(game: &mut Game) {
    for card in ["discipline", "urban_planning"] {
        game.apply(
            0,
            &Action::SlotPolicy {
                policy: crate::name::Name::new(card),
            },
        )
        .expect("fixture: a Chiefdom seats one military and one economic card");
    }
}

fn read(window: &mut PolicyWindow, game: &mut Game) -> bool {
    window.open(game, 0);
    game.host_policy_change_window(0)
        .expect("the window names this turn")
}

#[test]
fn a_finished_civic_opens_the_deck_for_its_turn_alone() {
    let mut game = board(1);
    full_deck(&mut game);
    let mut window = PolicyWindow::default();
    assert!(
        read(&mut window, &mut game),
        "a seat just taken up may deal"
    );
    game.turn += 1;
    assert!(
        !read(&mut window, &mut game),
        "a full deck, no new civic: closed"
    );
    assert!(game
        .apply(
            0,
            &Action::UnslotPolicy {
                policy: crate::name!("discipline"),
            },
        )
        .is_err());
    game.turn += 1;
    game.players[0].civics.insert(crate::name!("craftsmanship"));
    assert!(read(&mut window, &mut game), "a civic was completed");
    game.turn += 1;
    assert!(!read(&mut window, &mut game), "and that was last turn");
}

#[test]
fn an_empty_slot_holds_the_deck_open() {
    let mut game = board(2);
    full_deck(&mut game);
    let mut window = PolicyWindow::default();
    read(&mut window, &mut game);
    game.turn += 1;
    game.players[0].policies.remove(&crate::name!("discipline"));
    assert!(read(&mut window, &mut game));
}

#[test]
fn a_confirmed_change_closes_the_deck_for_the_rest_of_the_turn() {
    let mut game = board(3);
    let mut window = PolicyWindow::default();
    let before = game.players[0].policies.clone();
    assert!(read(&mut window, &mut game));
    window.note(&game, 0, &before);
    assert!(read(&mut window, &mut game), "nothing was confirmed");
    full_deck(&mut game);
    window.note(&game, 0, &before);
    assert!(!read(&mut window, &mut game), "the deck was confirmed");
}

/// A Prophet claimed retires Revelation. Nobody confirmed that change, so the
/// slot it leaves can be filled on the same turn.
#[test]
fn a_card_the_rules_retire_leaves_the_deck_open() {
    let mut game = board(3);
    full_deck(&mut game);
    let mut window = PolicyWindow::default();
    read(&mut window, &mut game);
    game.turn += 1;
    assert!(!read(&mut window, &mut game), "a full deck, no new civic");
    let before = game.players[0].policies.clone();
    game.players[0].policies.remove(&crate::name!("discipline"));
    window.note(&game, 0, &before);
    assert!(read(&mut window, &mut game));
}

/// The rule in play: every turn on which a seat moved its cards is a turn a
/// civic was completed, a slot stood empty or the government changed, and no
/// window outlives the turn it was named for. A card tied to a Great Person
/// class is retired by the rules when the class closes, on any turn, and the
/// slot it leaves is an empty one the same turn may fill.
#[test]
fn a_played_game_moves_its_cards_only_when_the_deck_is_open() {
    let mut game = Game::new_with(GameOptions {
        speed: "online".to_string(),
        ..GameOptions::new(3, 40, 26, 20_261_222, 250, 2)
    });
    let mut ais: Vec<AdvancedAi> = (0..game.players.len()).map(|_| AdvancedAi::new()).collect();
    let mut civics = vec![None; ais.len()];
    let mut moved = 0;
    while game.turn < 90 && game.winner.is_none() {
        let pid = game.current;
        let player = &game.players[pid];
        let (turn, deck) = (game.turn, player.policies.clone());
        let slots = game.gov_slots(pid);
        let room = slots.military + slots.economic + slots.diplomatic + slots.wildcard;
        let held = player.civics.len();
        let open = civics[pid] != Some(held)
            || (deck.len() as i64) < room
            || !crate::ai::player::policy_window::seats_a_deck(&game, pid);
        civics[pid] = Some(held);
        let government = player.government.clone();
        take_turn(&mut ais[pid], &mut game, pid);
        assert!(!game.host_policy_windows.contains_key(&pid));
        let after = &game.players[pid];
        let retired =
            |card: &&crate::name::Name| game.rules.policies[*card].requires_great_person.is_some();
        let dealt = !after.policies.is_subset(&deck);
        let dropped = deck.difference(&after.policies).any(|card| !retired(&card));
        let vacated = deck.difference(&after.policies).any(|card| retired(&card));
        let civic_completed_mid_turn = after.civics.len() > held;
        let slots_after = game.gov_slots(pid);
        let room_after = slots_after.military
            + slots_after.economic
            + slots_after.diplomatic
            + slots_after.wildcard;
        let slot_added_mid_turn = room_after > room;
        if (dealt || dropped) && after.government == government {
            assert!(
                open || vacated || civic_completed_mid_turn || slot_added_mid_turn,
                "seat {pid} moved its cards on turn {turn} with the deck closed \
                 (civics {held}->{}, slots {room}->{room_after}, deck {:?}->{:?})",
                after.civics.len(),
                deck,
                after.policies
            );
            moved += 1;
        }
        civics[pid] = Some(if civic_completed_mid_turn && (dealt || dropped) {
            after.civics.len()
        } else {
            after.civics.len().min(held)
        });
    }
    assert!(moved > 0, "fixture: some seat dealt a card");
}
