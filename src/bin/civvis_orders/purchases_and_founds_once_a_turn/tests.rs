//! `purchases-and-founds-go-once-a-turn`: the frames copy the owner's duel
//! `duel-dev-20261129T0248Z` seat p1 (turn 13's three frames, `decisions.jsonl`
//! :23-25, and turn 2's, :3-5) and three other recorded turns. A case that
//! drops an order keeps another beside it (but for the frame asked twice), and
//! a case that keeps every order has one a later frame might drop, so a rule
//! that dropped everything, or nothing, fails one.

use super::*;
use civvis::mirror::{StateCity, StatePurchaseItem, StateSnapshot};

fn order(kind: &'static str, subject: i64, verb: &str, pos: Option<(i32, i32)>) -> Order {
    Order {
        kind,
        subject: Some(subject),
        verb: Some(verb.to_string()),
        pos,
    }
}

fn plot(city: i64, cap: u32, at: (i32, i32)) -> Order {
    order(
        "buy_plot",
        city,
        &format!("GOLD_CAP={cap}.000000"),
        Some(at),
    )
}

fn board(turn: u32, frame: u32, gold: i64) -> StateSnapshot {
    StateSnapshot {
        turn,
        frame,
        gold,
        ..Default::default()
    }
}

fn shown(orders: &[Order]) -> Vec<String> {
    orders
        .iter()
        .map(|order| {
            format!(
                "{}:{}:{:?}:{:?}",
                order.kind,
                order.verb.as_deref().unwrap_or("-"),
                order.subject,
                order.pos
            )
        })
        .collect()
}

const KYOTO: i64 = 65_536;
const WARRIOR: i64 = 196_608;

/// Turn 13: frame 0 bought (18,11) for 35 of 39 Gold; frames 1 and 2, opened
/// by the Warrior's strike, still read 39 and asked (15,8) for 35.
#[test]
fn the_strike_frames_do_not_spend_the_gold_frame_zero_spent() {
    let mut memory = PurchasesAndFounds::default();
    let mut first = vec![
        order("unit", WARRIOR, "ATTACK", Some((14, 6))),
        plot(KYOTO, 35, (18, 11)),
        order("unit", 131_073, "MOVE_TO", Some((15, 10))),
        order("produce_next", KYOTO, "UNIT_SLINGER", None),
    ];
    let (bought, founded) = memory.keep(&mut first, &board(13, 0, 39));
    assert!(bought.is_empty() && founded.is_empty());
    assert_eq!(first.len(), 4, "frame 0 sends everything");
    for frame in [1, 2] {
        let mut again = vec![
            order("unit", WARRIOR, "ATTACK", Some((14, 6))),
            plot(KYOTO, 35, (15, 8)),
            order("produce_next", KYOTO, "UNIT_SLINGER", None),
        ];
        let (bought, founded) = memory.keep(&mut again, &board(13, frame, 39));
        assert_eq!(
            bought,
            vec!["buy_plot:65536@15,8".to_string()],
            "frame {frame}"
        );
        assert!(founded.is_empty());
        assert_eq!(
            shown(&again),
            vec![
                "unit:ATTACK:Some(196608):Some((14, 6))".to_string(),
                "produce_next:UNIT_SLINGER:Some(65536):None".to_string(),
            ],
            "frame {frame} keeps the strike and the queue"
        );
    }
}

/// `selfplay-duel-20261127T0654Z` p0 turn 11: each frame's board showed the
/// last purchase paid (79, 54, 29 Gold), and each bought one more plot.
#[test]
fn a_board_that_shows_the_gold_spent_buys_again() {
    let mut memory = Purchases::default();
    for (frame, gold, at) in [(0, 79, (20, 14)), (1, 54, (18, 15)), (2, 29, (17, 14))] {
        let mut orders = vec![plot(KYOTO, 25, at)];
        assert!(
            memory
                .keep_paid(&mut orders, &board(11, frame, gold))
                .is_empty(),
            "frame {frame}"
        );
        assert_eq!(orders.len(), 1, "frame {frame}");
    }
}

/// `trade-live-1-p4` turn 24: frame 1's board showed frame 0's plot paid and
/// bought another; frame 2's still showed frame 1's Gold, and its plot failed.
#[test]
fn the_board_is_read_against_the_last_frame_that_bought() {
    let mut memory = Purchases::default();
    let mut first = vec![plot(KYOTO, 30, (11, 14))];
    assert!(memory.keep_paid(&mut first, &board(24, 0, 79)).is_empty());
    let mut second = vec![plot(KYOTO, 30, (9, 11))];
    assert!(memory.keep_paid(&mut second, &board(24, 1, 49)).is_empty());
    assert_eq!(second.len(), 1, "49 Gold shows frame 0's 30 paid");
    let mut third = vec![
        plot(KYOTO, 30, (9, 12)),
        order("unit", 131_073, "MOVE_TO", Some((9, 13))),
    ];
    assert_eq!(
        memory.keep_paid(&mut third, &board(24, 2, 49)),
        vec!["buy_plot:65536@9,12".to_string()]
    );
    assert_eq!(
        shown(&third),
        vec!["unit:MOVE_TO:Some(131073):Some((9, 13))".to_string()]
    );
}

/// A Gold `purchase` is a purchase like a plot, whatever its menu says
/// (`selfplay-duel-20261127T0654Z` p0 turn 72: a Trader for 130 of 187; the
/// next frame showed 57 and bought a plot).
#[test]
fn a_gold_purchase_of_an_item_counts_like_a_plot() {
    let menu = |gold| {
        let mut state = board(72, 0, gold);
        state.cities = vec![StateCity {
            id: KYOTO,
            purchasable: Some(vec![StatePurchaseItem {
                t: "UNIT_TRADER".to_string(),
                g: Some(130.0),
                f: None,
                ..StatePurchaseItem::default()
            }]),
            ..Default::default()
        }];
        state
    };
    let trader = || order("purchase", KYOTO, "UNIT_TRADER", Some((0, -1)));
    let mut stale = Purchases::default();
    let mut first = vec![trader()];
    assert!(stale.keep_paid(&mut first, &menu(187)).is_empty());
    let mut unpaid = menu(187);
    unpaid.frame = 1;
    let mut again = vec![
        trader(),
        order("purchase", KYOTO, "BUILDING_MONUMENT", None),
        plot(KYOTO, 45, (13, 17)),
        order("produce", KYOTO, "UNIT_BUILDER", None),
    ];
    assert_eq!(
        stale.keep_paid(&mut again, &unpaid),
        vec![
            "purchase:65536:UNIT_TRADER".to_string(),
            "purchase:65536:BUILDING_MONUMENT".to_string(),
            "buy_plot:65536@13,17".to_string(),
        ]
    );
    assert_eq!(
        shown(&again),
        vec!["produce:UNIT_BUILDER:Some(65536):None".to_string()]
    );
    let mut paid = Purchases::default();
    let mut first = vec![trader()];
    paid.keep_paid(&mut first, &menu(187));
    let mut shown_paid = menu(57);
    shown_paid.frame = 1;
    let mut next = vec![plot(KYOTO, 45, (13, 17))];
    assert!(paid.keep_paid(&mut next, &shown_paid).is_empty());
    assert_eq!(next.len(), 1, "57 Gold shows the Trader paid");
}

/// Faith purchases, Gold deals and production are not Gold purchases; a
/// board with more Gold than the buying frame's (income) is still unpaid.
#[test]
fn only_gold_purchases_wait_for_the_board() {
    let mut memory = Purchases::default();
    let mut first = vec![plot(KYOTO, 25, (60, 17))];
    memory.keep_paid(&mut first, &board(12, 0, 50));
    let mut second = vec![
        plot(KYOTO, 25, (61, 21)),
        order("purchase_faith", KYOTO, "UNIT_MISSIONARY", Some((0, -1))),
        order("buy", 3, "OPEN_BORDERS", Some((40, 0))),
        order("produce", KYOTO, "BUILDING_MONUMENT", None),
    ];
    assert_eq!(
        memory.keep_paid(&mut second, &board(12, 1, 56)),
        vec!["buy_plot:65536@61,21".to_string()]
    );
    assert_eq!(
        shown(&second),
        vec![
            "purchase_faith:UNIT_MISSIONARY:Some(65536):Some((0, -1))".to_string(),
            "buy:OPEN_BORDERS:Some(3):Some((40, 0))".to_string(),
            "produce:BUILDING_MONUMENT:Some(65536):None".to_string(),
        ]
    );
}

/// A frame the mod asks twice is the same frame and buys both times; the
/// next frame still waits; a new host turn buys again.
#[test]
fn a_frame_asked_twice_buys_both_times_and_a_new_turn_buys_again() {
    let mut memory = Purchases::default();
    for _ in 0..2 {
        let mut asked = vec![plot(KYOTO, 25, (64, 18))];
        assert!(memory.keep_paid(&mut asked, &board(10, 0, 27)).is_empty());
        assert_eq!(asked.len(), 1);
    }
    let mut later = vec![plot(KYOTO, 25, (64, 18))];
    assert_eq!(
        memory.keep_paid(&mut later, &board(10, 1, 27)),
        vec!["buy_plot:65536@64,18".to_string()]
    );
    let mut next_turn = vec![plot(KYOTO, 25, (64, 19))];
    assert!(memory
        .keep_paid(&mut next_turn, &board(11, 1, 30))
        .is_empty());
    assert_eq!(next_turn.len(), 1, "turn 11 buys");
}

/// Turn 2: frame 0 walked the Settler onto (15,11) and sent FOUND_CITY there;
/// frame 1's board still showed it on its site and no city, and sent FOUND
/// again (refused, `found_refused can_start=false`); frame 2 chose the new
/// city's production.
#[test]
fn the_found_is_not_sent_again_from_a_board_without_its_city() {
    let settler = 65_536;
    let mut memory = PurchasesAndFounds::default();
    let mut first = vec![
        order("unit", settler, "MOVE_TO", Some((15, 11))),
        order("unit", settler, "FOUND_CITY", Some((15, 11))),
        order("unit", 131_073, "MOVE_TO", Some((14, 11))),
    ];
    let (bought, founded) = memory.keep(&mut first, &board(2, 0, 5));
    assert!(bought.is_empty() && founded.is_empty());
    assert_eq!(first.len(), 3, "frame 0 sends everything");
    let mut again = vec![
        order("unit", settler, "FOUND_CITY", Some((15, 11))),
        order("unit", 131_073, "MOVE_TO", Some((14, 12))),
    ];
    let (bought, founded) = memory.keep(&mut again, &board(2, 1, 5));
    assert!(bought.is_empty());
    assert_eq!(founded, vec!["65536@15,11".to_string()]);
    assert_eq!(
        shown(&again),
        vec!["unit:MOVE_TO:Some(131073):Some((14, 12))".to_string()]
    );
    let mut production = vec![order("produce", KYOTO, "UNIT_SCOUT", None)];
    let (bought, founded) = memory.keep(&mut production, &board(2, 2, 5));
    assert!(bought.is_empty() && founded.is_empty());
    assert_eq!(production.len(), 1);
}

/// Another site, another Settler and a new host turn found; a frame asked
/// twice sends its FOUND both times.
#[test]
fn another_site_another_settler_or_a_new_turn_founds() {
    let mut memory = PurchasesAndFounds::default();
    for _ in 0..2 {
        let mut asked = vec![order("unit", 7, "FOUND_CITY", Some((3, 5)))];
        memory.keep(&mut asked, &board(9, 0, 0));
        assert_eq!(asked.len(), 1, "frame 0 asked twice");
    }
    let mut later = vec![
        order("unit", 7, "FOUND_CITY", Some((3, 5))),
        order("unit", 7, "FOUND_CITY", Some((4, 5))),
        order("unit", 8, "FOUND_CITY", Some((3, 5))),
    ];
    let (_, founded) = memory.keep(&mut later, &board(9, 1, 0));
    assert_eq!(founded, vec!["7@3,5".to_string()]);
    assert_eq!(
        shown(&later),
        vec![
            "unit:FOUND_CITY:Some(7):Some((4, 5))".to_string(),
            "unit:FOUND_CITY:Some(8):Some((3, 5))".to_string(),
        ]
    );
    let mut next_turn = vec![order("unit", 7, "FOUND_CITY", Some((3, 5)))];
    let (_, founded) = memory.keep(&mut next_turn, &board(10, 1, 0));
    assert!(founded.is_empty());
    assert_eq!(next_turn.len(), 1, "turn 10 founds");
}

fn kongo(frame: u32) -> StateSnapshot {
    let mut state = board(2, frame, 5);
    state.units.push(civvis::mirror::StateUnit {
        id: 65_536,
        kind: "UNIT_SETTLER".to_string(),
        x: 28,
        y: 26,
        ..Default::default()
    });
    if frame > 0 {
        state.cities.push(StateCity {
            id: 65_536,
            x: 28,
            y: 26,
            ..Default::default()
        });
    }
    state
}

fn found_kongo(memory: &mut PurchasesAndFounds, board: &StateSnapshot) {
    let mut first = vec![order("unit", 65_536, "FOUND_CITY", Some((28, 26)))];
    let (_, dropped) = memory.keep(&mut first, board);
    assert!(dropped.is_empty());
    assert_eq!(first.len(), 1);
}

#[test]
fn mbanza_kongo_keeps_production_and_the_escort_but_its_settler_is_spent() {
    let mut memory = PurchasesAndFounds::default();
    found_kongo(&mut memory, &kongo(0));
    found_kongo(&mut memory, &kongo(0));
    for frame in [1, 1, 2] {
        let state = kongo(frame);
        let mut orders = vec![
            order("unit", 65_536, "MOVE_TO", Some((27, 26))),
            order("produce", 65_536, "UNIT_SLINGER", None),
            order("unit", 131_073, "MOVE_TO", Some((27, 26))),
        ];
        assert_eq!(
            memory.drop_spent_settlers(&mut orders, &state),
            ["65536@28,26"]
        );
        memory.keep(&mut orders, &state);
        assert_eq!(orders.len(), 2);
        assert_eq!(orders[0].kind, "produce");
        assert_eq!(orders[1].subject, Some(131_073));
    }
}

#[test]
fn an_unconfirmed_founding_does_not_trap_a_settler() {
    let check = |memory: &PurchasesAndFounds, state: &StateSnapshot| {
        let mut orders = vec![order("unit", 65_536, "MOVE_TO", Some((27, 26)))];
        assert!(memory.drop_spent_settlers(&mut orders, state).is_empty());
        assert_eq!(orders.len(), 1);
    };
    let mut memory = PurchasesAndFounds::default();
    check(&memory, &kongo(1));
    let mut existing = kongo(1);
    existing.frame = 0;
    found_kongo(&mut memory, &existing);
    check(&memory, &kongo(1));
    let mut memory = PurchasesAndFounds::default();
    found_kongo(&mut memory, &kongo(0));
    check(&memory, &existing);
    let mut state = kongo(1);
    state.turn += 1;
    check(&memory, &state);
    let mut state = kongo(1);
    state.units[0].x += 1;
    check(&memory, &state);
    let mut state = kongo(1);
    state.units[0].kind = "UNIT_WARRIOR".to_string();
    check(&memory, &state);
    let mut state = kongo(1);
    state.cities[0].x += 1;
    check(&memory, &state);
    state.cities.clear();
    check(&memory, &state);
}
