use super::*;
use crate::ai::VictoryTarget;
use crate::mirror::StateSnapshot;
use crate::trade_decider::answer::{answer, Answer, Exchange};
use crate::trade_decider::board::{DealOutcome, IncomingDeal, OutgoingDeal};
use crate::trade_decider::fixtures::{board, CANADA_T32, OTTOMAN_T32};

/// Seat p1 (holy, Ottoman) and seat p3 (moonshot, Canada) of the owner's
/// game `hotseat-20261128T045523Z` at turn 32, from their own boards.
fn ottoman() -> Position {
    Position::from_board(&board(OTTOMAN_T32), Some(VictoryTarget::Religion))
}

fn canada() -> Position {
    Position::from_board(&board(CANADA_T32), Some(VictoryTarget::Science))
}

fn rivals(json: &str) -> Vec<StateRival> {
    board(json).rivals
}

fn seen(json: &str, player: usize) -> StateRival {
    rivals(json)
        .into_iter()
        .find(|rival| rival.player == player)
        .expect("met")
}

/// The deal board of a seat that has nothing pending: who each other seat is.
fn table(counterparts: &[(usize, &str)]) -> DealBoard {
    DealBoard {
        counterparts: counterparts
            .iter()
            .map(|(player, kind)| (*player, kind.to_string()))
            .collect(),
        ..DealBoard::default()
    }
}

fn ottoman_table() -> DealBoard {
    table(&[(0, "person"), (2, "civvis"), (3, "civvis")])
}

fn none() -> BTreeMap<String, String> {
    BTreeMap::new()
}

fn gold_of(items: &[BoardItem], per_turn: bool) -> i64 {
    items
        .iter()
        .filter(|item| item.gold_kind() == Some(per_turn))
        .map(|item| item.amount)
        .sum()
}

#[test]
fn a_payment_is_lump_when_it_can_be_and_the_fewest_gold_a_turn_otherwise() {
    assert_eq!(payment(30.0, 19.6, 47, 2), Some(vec![BoardItem::gold(30)]));
    assert_eq!(
        payment(68.5, 19.6, 47, 2),
        Some(vec![BoardItem::gold_per_turn(2), BoardItem::gold(30)])
    );
    assert_eq!(
        payment(39.0, 19.6, 0, 2),
        Some(vec![BoardItem::gold_per_turn(2)])
    );
    assert_eq!(
        payment(100.0, 19.6, 47, 2),
        None,
        "more than the payer carries"
    );
    assert_eq!(payment(0.4, 19.6, 47, 2), None, "nothing worth a session");
}

#[test]
fn equally_valuable_spares_start_with_one_the_buyer_can_take() {
    let mut seat = ottoman();
    seat.luxuries = [
        ("RESOURCE_AMBER".to_string(), 3),
        ("RESOURCE_IVORY".to_string(), 3),
    ]
    .into();
    let mut buyer = seen(OTTOMAN_T32, 3);
    buyer.tradeable_luxuries = Some(vec!["RESOURCE_TEA".to_string()]);
    let swap = |buyer: &StateRival, skip: &str| {
        propose_where(
            &seat,
            std::slice::from_ref(buyer),
            &ottoman_table(),
            &none(),
            false,
            |_, terms| {
                terms.get == [luxury("RESOURCE_TEA")]
                    && terms.give.len() == 1
                    && terms.give[0].class.as_deref() == Some("luxury")
                    && terms.give[0].name.as_deref() != Some(skip)
            },
        )
        .expect("swap a spare for Tea")
    };
    buyer.our_tradeable_resources = None;
    let original = swap(&buyer, "");
    assert_eq!(original.terms.give, [luxury("RESOURCE_AMBER")]);
    buyer.our_tradeable_resources = Some(
        [
            ("RESOURCE_AMBER".to_string(), 0),
            ("RESOURCE_IVORY".to_string(), 1),
        ]
        .into(),
    );
    let listed = swap(&buyer, "");
    assert_eq!(listed.terms.give, [luxury("RESOURCE_IVORY")]);
    assert_eq!(listed.gain, original.gain);
    // The controller can hide an item promised elsewhere. An unlisted
    // spare remains available when the other terms have been refused.
    assert_eq!(swap(&buyer, "RESOURCE_IVORY").terms, original.terms);
    let menu = buyer.our_tradeable_resources.as_mut().unwrap();
    menu.insert("RESOURCE_AMBER".to_string(), 1);
    assert_eq!(swap(&buyer, "").terms, original.terms);
}

#[test]
fn the_ottomans_ask_canada_for_its_furs_with_what_they_can_pay_and_canada_takes_it() {
    // Two Displeased cities and no luxury: a new type is worth about 137
    // Gold to the Ottomans. Canada, a CIVVIS seat, offers Furs; the person
    // offers Silver and Sugar for as much, but a seat is asked first.
    let seat = ottoman();
    let proposal = propose(&seat, &rivals(OTTOMAN_T32), &ottoman_table(), &none(), true)
        .expect("a deal worth proposing");
    assert_eq!(proposal.to, 3);
    assert_eq!(
        proposal.terms.get,
        vec![BoardItem {
            kind: "RESOURCE".to_string(),
            name: Some("RESOURCE_FURS".to_string()),
            amount: 1,
            duration: 30,
            class: Some("luxury".to_string()),
            ..BoardItem::default()
        }]
    );
    // Half its worth to us, in what the Ottomans hold: 2 Gold a turn (their
    // whole income) and the rest from their 47 Gold.
    assert_eq!(gold_of(&proposal.terms.give, true), 2);
    let lump = gold_of(&proposal.terms.give, false);
    assert!((20..=40).contains(&lump), "{lump}");
    assert!(proposal.gain > 50.0, "{}", proposal.gain);
    // Canada answers from its own board: its only Furs cost it about 41.
    let incoming = IncomingDeal {
        from: 1,
        from_kind: "civvis".to_string(),
        id: 1,
        pending_turns: 0,
        terms: Terms {
            give: proposal.terms.get.clone(),
            get: proposal.terms.give.clone(),
        },
        counter_of: None,
        round: Some(1),
    };
    assert_eq!(
        answer(
            &canada(),
            &incoming,
            Some(&seen(CANADA_T32, 1)),
            &none(),
            &Exchange::default()
        ),
        Some(Answer::Accept)
    );
}

#[test]
fn the_person_is_asked_when_no_seat_offers_as_much_and_never_twice_with_the_same_terms() {
    let seat = ottoman();
    let people = table(&[(0, "person"), (2, "civvis")]);
    let first =
        propose(&seat, &rivals(OTTOMAN_T32), &people, &none(), true).expect("the person's Silver");
    assert_eq!(first.to, 0);
    assert!(first.gain >= PERSON_MIN_GAIN);
    // Refused: the same terms are never sent again; the other luxury is.
    let mut refused = people.clone();
    refused.refused_by_person.push((7, 20, first.terms.clone()));
    let second =
        propose(&seat, &rivals(OTTOMAN_T32), &refused, &none(), true).expect("Sugar instead");
    assert_eq!(second.to, 0);
    assert_ne!(second.terms.key(), first.terms.key());
    // Asked seven turns ago: the person is left alone for ten.
    let mut asked = people.clone();
    asked.outcomes.push(DealOutcome {
        with: 0,
        id: 7,
        turn: 25,
        outcome: "rejected".to_string(),
        terms: first.terms.clone(),
    });
    // (Seat 2 may still be asked: its passage, which it does not grant us.)
    let later = propose(&seat, &rivals(OTTOMAN_T32), &asked, &none(), true);
    assert!(
        later.as_ref().is_none_or(|proposal| proposal.to != 0),
        "{later:?}"
    );
}

#[test]
fn outside_its_window_a_seat_does_not_ask_the_person_but_still_asks_a_seat() {
    let seat = ottoman();
    // The person alone: nothing is proposed outside the window.
    let people = table(&[(0, "person")]);
    assert_eq!(
        propose(&seat, &rivals(OTTOMAN_T32), &people, &none(), true).map(|p| p.to),
        Some(0)
    );
    assert_eq!(
        propose(&seat, &rivals(OTTOMAN_T32), &people, &none(), false),
        None
    );
    // A CIVVIS seat is asked whatever the window says.
    let both = ottoman_table();
    let with_window = propose(&seat, &rivals(OTTOMAN_T32), &both, &none(), true);
    let without = propose(&seat, &rivals(OTTOMAN_T32), &both, &none(), false);
    assert!(without.is_some());
    assert_ne!(without.as_ref().map(|p| p.to), Some(0));
    assert_eq!(with_window.map(|p| p.to), without.map(|p| p.to));
}

#[test]
fn the_table_takes_turns_asking_the_person() {
    // Six players, CIVVIS in seats 1 to 5, over a whole game: each turn at
    // most one seat holds the window, and a seat's windows come one rotation
    // apart, past the per-seat gap.
    let mut last_open: BTreeMap<i64, i64> = BTreeMap::new();
    for turn in 0..250 {
        let open: Vec<i64> = (1..6)
            .filter(|seat| person_slot_open(*seat, 6, turn))
            .collect();
        assert!(open.len() <= 1, "turn {turn}: {open:?}");
        for seat in open {
            if let Some(last) = last_open.insert(seat, turn) {
                let gap = turn - last;
                assert!(
                    gap == 1 || gap >= PERSON_PROPOSE_GAP_TURNS,
                    "seat {seat}: windows {last} and {turn}"
                );
            }
        }
    }
    // Every seat gets its window, within one rotation.
    for seat in 1..6 {
        assert!(
            (0..18).any(|turn| person_slot_open(seat, 6, turn)),
            "{seat}"
        );
    }
    // Windows of three turns: seat 1 holds turns 3-5, seat 2 turns 6-8.
    assert!((3..6).all(|turn| person_slot_open(1, 6, turn)));
    assert!(!person_slot_open(1, 6, 6) && person_slot_open(2, 6, 6));
    // A two-player table rotates over two windows; the player count read as
    // nothing falls back to six seats; an unknown seat never asks.
    assert!(person_slot_open(1, 2, 3) && !person_slot_open(1, 2, 6));
    assert!(person_slot_open(1, 0, 3) && !person_slot_open(1, 0, 9));
    assert!(!person_slot_open(-1, 6, 3));
}

#[test]
fn a_seat_with_a_deal_pending_either_way_or_inside_the_cooldown_is_not_asked() {
    let seat = ottoman();
    let pending = Terms::default();
    let mut incoming = ottoman_table();
    incoming.incoming.push(IncomingDeal {
        from: 3,
        from_kind: "civvis".to_string(),
        id: 9,
        pending_turns: 0,
        terms: pending.clone(),
        counter_of: None,
        round: None,
    });
    let mut outgoing = ottoman_table();
    outgoing.outgoing.push(OutgoingDeal {
        to: 3,
        id: 9,
        proposed_turn: 31,
        terms: pending,
    });
    let mut cooling = ottoman_table();
    cooling.outcomes.push(DealOutcome {
        with: 3,
        id: 9,
        turn: 29,
        outcome: "accepted".to_string(),
        terms: Terms::default(),
    });
    for board in [incoming, outgoing, cooling] {
        let proposal = propose(&seat, &rivals(OTTOMAN_T32), &board, &none(), true);
        assert_ne!(proposal.as_ref().map(|p| p.to), Some(3), "{proposal:?}");
    }
    // A seat that is not a hotseat human (a Firaxis leader) is the sell/buy
    // lane's, never this one's.
    let leaders = table(&[(0, "ai"), (2, "ai"), (3, "ai")]);
    assert_eq!(
        propose(&seat, &rivals(OTTOMAN_T32), &leaders, &none(), true),
        None
    );
}

#[test]
fn an_offer_turned_down_comes_back_higher() {
    let mut history = History::default();
    assert_eq!(history.share("RESOURCE_FURS"), OPENING_SHARES[0]);
    history.turned_down.insert("RESOURCE_FURS".to_string(), 1);
    assert_eq!(history.share("RESOURCE_FURS"), OPENING_SHARES[1]);
    history.turned_down.insert("RESOURCE_FURS".to_string(), 9);
    assert_eq!(history.share("RESOURCE_FURS"), OPENING_SHARES[2]);
    // From the board: a refusal six turns ago (outside the five-turn
    // cooldown) raises the next offer for the same item.
    let mut board = ottoman_table();
    board.outcomes.push(DealOutcome {
        with: 3,
        id: 9,
        turn: 26,
        outcome: "rejected".to_string(),
        terms: Terms {
            give: vec![BoardItem::gold(20)],
            get: vec![luxury("RESOURCE_FURS")],
        },
    });
    let read = History::from_board(&board, 3, 32);
    assert_eq!(read.turned_down.get("RESOURCE_FURS"), Some(&1));
    assert_eq!(read.last_proposed, Some(26));
    assert!(read.refused.contains("give=GOLD=20;get=RESOURCE_FURS=1@30"));
}

#[test]
fn a_strategic_sale_must_fit_our_side_of_this_partners_trade_screen() {
    let seller = canada();
    let mut buyer = seen(CANADA_T32, 1);
    let sells_horses = |rival: &StateRival| {
        candidates(&seller, rival, &History::default())
            .iter()
            .any(|terms| terms.give == [strategic("RESOURCE_HORSES", STRATEGIC_LOT)])
    };
    // Older boards supply no catalogue. The seat can still make its usual offer.
    buyer.our_tradeable_resources = None;
    assert!(sells_horses(&buyer));
    // An empty catalogue and a column with only a luxury are both known limits.
    buyer.our_tradeable_resources = Some(BTreeMap::new());
    assert!(!sells_horses(&buyer));
    buyer.our_tradeable_resources = Some(BTreeMap::from([("RESOURCE_HONEY".into(), 1)]));
    assert!(!sells_horses(&buyer));
    for (limit, allowed) in [(STRATEGIC_LOT - 1, false), (STRATEGIC_LOT, true)] {
        buyer.our_tradeable_resources = Some(BTreeMap::from([("RESOURCE_HORSES".into(), limit)]));
        assert_eq!(sells_horses(&buyer), allowed);
    }
}

#[test]
fn canada_sells_its_spare_horses_and_the_two_seats_settle_by_counter() {
    // Canada's 12 Horses rise 2 a turn toward the cap: 10 cost it nothing.
    // It asks the Ottomans 40 Gold, in what its board says they hold
    // (2 Gold a turn and 1 Gold); the Ottomans' own price for 10 Horses is
    // about 45, so they counter without the lump; Canada takes that.
    let seller = canada();
    let buyer = ottoman();
    let proposal = propose(
        &seller,
        &rivals(CANADA_T32),
        &table(&[(0, "person"), (1, "civvis")]),
        &none(),
        true,
    )
    .expect("the spare Horses");
    assert_eq!(proposal.to, 1);
    assert_eq!(proposal.terms.give.len(), 1);
    assert_eq!(
        proposal.terms.give[0].name.as_deref(),
        Some("RESOURCE_HORSES")
    );
    let mut on_table = Terms {
        give: proposal.terms.get.clone(),
        get: proposal.terms.give.clone(),
    };
    // Buyer first, then seller, each from its own board.
    let seats = [
        (&buyer, seen(OTTOMAN_T32, 3)),
        (&seller, seen(CANADA_T32, 1)),
    ];
    let mut counters = [0u32; 2];
    let mut closed = None;
    for step in 0..6 {
        let (seat, partner) = (&seats[step % 2].0, &seats[step % 2].1);
        let deal = IncomingDeal {
            from: 9,
            from_kind: "civvis".to_string(),
            id: 1,
            pending_turns: 0,
            terms: on_table.clone(),
            counter_of: None,
            round: None,
        };
        let exchange = Exchange {
            counters_sent: counters[step % 2],
            ..Exchange::default()
        };
        match answer(seat, &deal, Some(partner), &none(), &exchange).expect("priced") {
            Answer::Accept => {
                closed = Some((step, on_table.clone()));
                break;
            }
            Answer::Reject(why) => panic!("rejected at step {step}: {why}"),
            Answer::Counter(terms) => {
                counters[step % 2] += 1;
                on_table = Terms {
                    give: terms.get,
                    get: terms.give,
                };
            }
        }
    }
    let (step, terms) = closed.expect("the deal closes");
    assert_eq!(step, 1, "a counter, then the seller's acceptance");
    // From the seller's side: its Horses for Gold a turn, both sides gaining.
    let for_seller = terms.deal(&none()).unwrap();
    assert!(seller.net(&for_seller, None) > 0.0);
    assert!(buyer.net(&for_seller.mirrored(), None) > 0.0);
}

/// The Ottoman board at turn 32 read as a Culture seat's: its Tourism gains a
/// quarter toward a civilization whose borders are open to it.
fn ottoman_culture() -> Position {
    Position::from_board(&board(OTTOMAN_T32), Some(VictoryTarget::Culture))
}

fn passage() -> BoardItem {
    open_borders()
}

#[test]
fn a_culture_seat_asks_a_seat_for_open_borders_and_the_seat_takes_the_swap() {
    let seat = ottoman_culture();
    let partner = seen(OTTOMAN_T32, 3);
    assert_ne!(
        partner.open_borders,
        Some(true),
        "the fixture grants no passage"
    );
    let swap = Terms {
        give: vec![passage()],
        get: vec![passage()],
    };
    let all = candidates(&seat, &partner, &History::default());
    assert!(all.contains(&swap), "{all:?}");
    assert!(
        all.iter().any(|terms| terms.get == vec![passage()]
            && !terms.give.is_empty()
            && terms.give.iter().all(|item| item.gold_kind().is_some())),
        "passage is also bought for Gold: {all:?}"
    );
    // The swap gains the Culture seat more than the margin.
    let deal = swap.deal(&none()).expect("priced");
    assert!(seat.net(&deal, Some(&partner)) >= margin(&seat, &deal, Some(&partner)));
    assert_eq!(
        swap.render().as_deref(),
        Some("give=OPEN_BORDERS@30;get=OPEN_BORDERS@30")
    );
    // Canada answers from its own board: passage for passage is worth it.
    let incoming = IncomingDeal {
        from: 1,
        from_kind: "civvis".to_string(),
        id: 7,
        pending_turns: 0,
        terms: Terms {
            give: swap.get.clone(),
            get: swap.give.clone(),
        },
        counter_of: None,
        round: Some(1),
    };
    assert_eq!(
        answer(
            &canada(),
            &incoming,
            Some(&seen(CANADA_T32, 1)),
            &none(),
            &Exchange::default()
        ),
        Some(Answer::Accept)
    );
}

#[test]
fn passage_already_held_is_not_asked_and_passage_already_granted_is_not_offered() {
    let seat = ottoman_culture();
    let mut partner = seen(OTTOMAN_T32, 3);
    partner.open_borders = Some(true);
    assert!(
        !candidates(&seat, &partner, &History::default())
            .iter()
            .any(|terms| terms.get.contains(&passage())),
        "their borders are already open to us"
    );
    partner.open_borders = None;
    partner.open_borders_granted = Some(true);
    let all = candidates(&seat, &partner, &History::default());
    assert!(
        !all.iter().any(|terms| terms.give.contains(&passage())),
        "ours are already open to them: {all:?}"
    );
    assert!(all.iter().any(|terms| terms.get == vec![passage()]));
}

#[test]
fn denunciation_closes_passage_but_keeps_the_luxury_ask() {
    let seat = ottoman_culture();
    let mut partner = seen(OTTOMAN_T32, 3);
    partner.enforces_borders = Some(true);
    partner.open_borders_granted = Some(false);
    let sale = EngineOffer::GrantPassage(20);
    for state in [None, Some("DIPLO_STATE_UNFRIENDLY")] {
        partner.diplomatic_state = state.map(str::to_owned);
        let all = candidates(&seat, &partner, &History::default());
        assert!(all.iter().any(passage_swap));
        assert!(sale.terms(&seat, &partner).is_some());
    }

    partner.diplomatic_state = Some("DIPLO_STATE_DENOUNCED".into());
    let all = candidates(&seat, &partner, &History::default());
    assert!(all
        .iter()
        .all(|terms| { !terms.give.contains(&passage()) && !terms.get.contains(&passage()) }));
    assert!(sale.terms(&seat, &partner).is_none());

    let mut rivals = rivals(OTTOMAN_T32);
    for rival in &mut rivals {
        rival.diplomatic_state = partner.diplomatic_state.clone();
    }
    let next = propose(&seat, &rivals, &ottoman_table(), &none(), false)
        .expect("still ask Canada for Furs");
    assert!(
        next.terms.get.contains(&luxury("RESOURCE_FURS")),
        "{next:?}"
    );
}

#[test]
fn passage_is_not_asked_of_a_seat_whose_borders_are_not_closed_yet() {
    let seat = ottoman_culture();
    let mut partner = seen(OTTOMAN_T32, 3);
    let mut asked = |enforces: Option<bool>| {
        partner.enforces_borders = enforces;
        candidates(&seat, &partner, &History::default())
            .iter()
            .any(|terms| terms.get.contains(&passage()))
    };
    assert!(!asked(Some(false)), "anyone may walk in without a treaty");
    assert!(asked(Some(true)));
    assert!(asked(None), "an older board does not say");
}

#[test]
fn passage_is_not_offered_before_we_unlock_early_empire() {
    let mut state = board(OTTOMAN_T32);
    state.civics = vec!["CIVIC_CODE_OF_LAWS".into(), "CIVIC_FOREIGN_TRADE".into()];
    let before = Position::from_board(&state, Some(VictoryTarget::Culture));
    assert_eq!(before.enforces_borders, Some(false));
    let mut partner = seen(OTTOMAN_T32, 3);
    partner.enforces_borders = Some(true);
    partner.open_borders_granted = Some(false);

    let all_before = candidates(&before, &partner, &History::default());
    assert!(
        !all_before
            .iter()
            .any(|terms| terms.give.contains(&passage())),
        "must not offer our own Open Borders before CIVIC_EARLY_EMPIRE: {all_before:?}"
    );
    assert!(
        all_before
            .iter()
            .any(|terms| terms.get == vec![passage()] && !terms.give.is_empty()),
        "buying their Open Borders for Gold remains available before Early Empire: {all_before:?}"
    );
    assert!(
        EngineOffer::GrantPassage(20)
            .terms(&before, &partner)
            .is_none(),
        "must not sell our own Open Borders before CIVIC_EARLY_EMPIRE"
    );

    state.civics.push("CIVIC_EARLY_EMPIRE".into());
    let after = Position::from_board(&state, Some(VictoryTarget::Culture));
    assert_eq!(after.enforces_borders, Some(true));
    let all_after = candidates(&after, &partner, &History::default());
    assert!(
        all_after
            .iter()
            .any(|terms| terms.give == vec![passage()] && terms.get == vec![passage()]),
        "mutual Open Borders swap opens once CIVIC_EARLY_EMPIRE is complete: {all_after:?}"
    );
    assert!(
        EngineOffer::GrantPassage(20)
            .terms(&after, &partner)
            .is_some(),
        "selling our Open Borders opens once CIVIC_EARLY_EMPIRE is complete"
    );
}

/// Without Gathering Storm a deal lends one copy for its turns. A lot of ten as
/// a lump is no deal there.
#[test]
fn without_stockpiles_one_copy_is_asked_for_thirty_turns() {
    let mut state = board(OTTOMAN_T32);
    let mut partner = seen(OTTOMAN_T32, 3);
    partner.tradeable_strategics = Some([("RESOURCE_HORSES".to_string(), 2)].into());
    let asked = |state: &StateSnapshot, partner: &StateRival| -> Vec<(i64, i64)> {
        let seat = Position::from_board(state, Some(VictoryTarget::Culture));
        let all = candidates(&seat, partner, &History::default());
        let lots = all.iter().flat_map(|terms| &terms.get);
        let horses = lots.filter(|item| item.name.as_deref() == Some("RESOURCE_HORSES"));
        horses.map(|item| (item.amount, item.duration)).collect()
    };
    assert_eq!(asked(&state, &partner), [(2, 0)], "units of a stockpile");
    state.seat.ruleset = Some("RULESET_EXPANSION_2".to_string());
    assert_eq!(asked(&state, &partner), [(2, 0)], "units of a stockpile");
    for ruleset in ["RULESET_STANDARD", "RULESET_EXPANSION_1"] {
        state.seat.ruleset = Some(ruleset.to_string());
        let lent = [(1, i64::from(DEAL_TURNS))];
        assert_eq!(asked(&state, &partner), lent, "{ruleset}");
    }
}

#[test]
fn a_refused_passage_is_asked_again_for_more_gold() {
    let seat = ottoman_culture();
    let partner = seen(OTTOMAN_T32, 3);
    let bought = |history: &History| -> i64 {
        candidates(&seat, &partner, history)
            .into_iter()
            .filter(|terms| terms.get == vec![passage()] && !terms.give.contains(&passage()))
            .map(|terms| gold_of(&terms.give, false) + 30 * gold_of(&terms.give, true))
            .max()
            .expect("a purchase")
    };
    let first = bought(&History::default());
    let mut history = History::default();
    history.turned_down.insert("OPEN_BORDERS".to_string(), 1);
    assert!(bought(&history) > first);
}

#[test]
fn a_culture_seat_sends_its_fellow_seats_the_passage_swap_before_its_luxury_ask() {
    // The Religion reading of this board asks Canada for its Furs (gain over
    // 50, the test above); the Culture reading sends a CIVVIS seat the
    // passage swap first.
    let seat = ottoman_culture();
    let first = propose(
        &seat,
        &rivals(OTTOMAN_T32),
        &ottoman_table(),
        &none(),
        false,
    )
    .expect("a proposal");
    assert!([2, 3].contains(&first.to), "{first:?}");
    assert!(passage_swap(&first.terms), "{first:?}");
    // Both seats refused the swap: the luxury ask is back, to Canada.
    let mut refused = ottoman_table();
    for (id, with) in [(1, 2), (2, 3)] {
        refused.outcomes.push(DealOutcome {
            with,
            id,
            turn: 25,
            outcome: "rejected".to_string(),
            terms: first.terms.clone(),
        });
    }
    let next =
        propose(&seat, &rivals(OTTOMAN_T32), &refused, &none(), false).expect("the luxury ask");
    assert!(!passage_swap(&next.terms), "{next:?}");
    // The person is never sent the swap ahead of the rest.
    let people = table(&[(0, "person")]);
    let asked = propose(&seat, &rivals(OTTOMAN_T32), &people, &none(), true);
    assert!(
        asked
            .as_ref()
            .is_none_or(|proposal| !passage_swap(&proposal.terms)),
        "{asked:?}"
    );
    // A seat of another lane ranks the swap by its gain, like the rest.
    let religion = propose(
        &ottoman(),
        &rivals(OTTOMAN_T32),
        &ottoman_table(),
        &none(),
        false,
    )
    .expect("a proposal");
    assert!(!passage_swap(&religion.terms), "{religion:?}");
}

/// The Ottoman seat burning seven Coal a turn on an income of three, and a
/// fellow seat at its cap.
fn dark_labs() -> (Position, StateRival) {
    let coal = || "RESOURCE_COAL".to_string();
    let mut seat = ottoman();
    seat.gold = 400.0;
    seat.strategic_cap = 25.0;
    seat.strategics.insert(coal(), 1.0);
    seat.strategic_income.insert(coal(), 3.0);
    seat.fuel_burn.insert(coal(), 7.0);
    seat.strategic_needs.insert(coal(), 210.0);
    let mut partner = seen(OTTOMAN_T32, 3);
    partner.tradeable_strategics = Some([(coal(), 25)].into());
    (seat, partner)
}

#[test]
fn fuel_for_the_dark_labs_is_bought_alone_and_beside_every_swap() {
    let (seat, partner) = dark_labs();
    // Four a turn short for five turns, one in the bank: nineteen, at half of
    // the eight Gold each is worth to us.
    let coal = strategic("RESOURCE_COAL", 19);
    let all = candidates(&seat, &partner, &History::default());
    let alone = Terms {
        give: vec![BoardItem::gold(76)],
        get: vec![coal.clone()],
    };
    assert!(all.contains(&alone), "{all:?}");
    let asks_gold = |terms: &&Terms| terms.get.iter().any(|item| item.gold_kind().is_some());
    let plain = |terms: &&Terms| !terms.get.iter().any(|item| item.name == coal.name);
    let payable = |terms: &&Terms| terms.lump_gold_from_us() + 76 <= 400;
    for swap in all
        .iter()
        .filter(plain)
        .filter(|t| !asks_gold(t))
        .filter(payable)
    {
        let both = add_purchase(swap, &coal, 76, 400).unwrap();
        assert!(all.contains(&both), "{swap:?}");
        assert_eq!(both.lump_gold_from_us(), swap.lump_gold_from_us() + 76);
        assert!(both.render().is_some());
    }
    assert!(
        !all.iter().filter(asks_gold).any(|terms| !plain(&terms)),
        "Gold is never sent both ways"
    );
}

#[test]
fn fuel_is_bought_only_for_what_the_plants_will_miss() {
    let (mut seat, mut partner) = dark_labs();
    let coal = |all: &[Terms]| -> Vec<i64> {
        let mut lots: Vec<i64> = all
            .iter()
            .flat_map(|terms| &terms.get)
            .filter(|item| item.name.as_deref() == Some("RESOURCE_COAL"))
            .map(|item| item.amount)
            .collect();
        lots.dedup();
        lots
    };
    let asked = |seat: &Position, partner: &StateRival| {
        coal(&candidates(seat, partner, &History::default()))
    };
    partner.tradeable_strategics = Some([("RESOURCE_COAL".to_string(), 6)].into());
    assert_eq!(asked(&seat, &partner), [6], "no more than they can give");
    partner.tradeable_strategics = Some([("RESOURCE_COAL".to_string(), 25)].into());
    seat.strategics.insert("RESOURCE_COAL".to_string(), 25.0);
    assert!(!asked(&seat, &partner).contains(&19), "the bank lasts");
    seat.strategics.insert("RESOURCE_COAL".to_string(), 1.0);
    seat.gold = 70.0;
    assert!(
        !asked(&seat, &partner).contains(&19),
        "the treasury is short"
    );
}

#[test]
fn a_seat_at_its_cap_lets_its_coal_go_and_one_that_burns_it_does_not() {
    let coal = "RESOURCE_COAL".to_string();
    let deal = Terms {
        give: vec![strategic(&coal, 19)],
        get: vec![BoardItem::gold(76)],
    }
    .deal(&none())
    .expect("priced");
    let mut seller = canada();
    seller.strategic_cap = 25.0;
    seller.strategics.insert(coal.clone(), 25.0);
    seller.strategic_income.insert(coal.clone(), 3.0);
    assert!(seller.net(&deal, None) >= margin(&seller, &deal, None));
    seller.strategic_needs.insert(coal.clone(), 210.0);
    assert!(seller.net(&deal, None) < 0.0);
}
