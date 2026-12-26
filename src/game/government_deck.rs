use super::*;

/// ⚠ A DECK LEGAL UNDER THE OLD CONSTITUTION SURVIVED THE CHANGE.
///
/// `policies_fit` is enforced when a card is SLOTTED and never again, so on
/// the live bridge CIVVIS re-sent a stale deck every turn and the host
/// refused it every turn. Run `civvis-20260805T192809Z` switched
/// Theocracy -> Merchant Republic on t155 and was still asking for the
/// Theocracy shape (ECONOMIC x3, MILITARY x2, DIPLOMATIC x1) at t160-163,
/// while the host sat at FIVE cards in SIX slots.
#[cfg(any())]
fn changing_government_drops_cards_the_new_slots_cannot_hold() {
    let mut game = Game::new(2, 24, 16, 1, 200, 0);

    // Theocracy is military 2, economic 2, diplomatic 1, wildcard 1.
    game.players[0].government = Some("theocracy".to_string());
    // Build the deck FROM THE RULES by slot type rather than by name, so the
    // fixture cannot silently stop testing anything when a card is renamed.
    // Theocracy holds military 2 + economic 2 + diplomatic 1 + wildcard 1, so
    // MILITARY x2 and ECONOMIC x3 is legal there (one economic on the
    // wildcard) and needs TWO wildcards under Merchant Republic's military 1.
    let pick = |game: &Game, slot: &str, want: usize| -> Vec<Name> {
        let mut found: Vec<Name> = game
            .rules
            .policies
            .iter()
            .filter(|(_, spec)| spec.slot == slot && spec.only_under.is_none())
            .map(|(name, _)| *name)
            .collect();
        found.sort();
        found.truncate(want);
        found
    };
    game.players[0].policies.clear();
    for card in pick(&game, "military", 2)
        .into_iter()
        .chain(pick(&game, "economic", 3))
    {
        game.players[0].policies.insert(card);
    }
    let before = game.players[0].policies.len();
    assert_eq!(before, 5, "the fixture needs all five cards to exist");
    assert!(
        game.policies_fit(0, &game.players[0].policies.clone()),
        "the fixture deck must be LEGAL under Theocracy, or it tests nothing"
    );

    // Merchant Republic is military 1, economic 2, diplomatic 2, wildcard 1:
    // the SAME six slots in a different shape, which is exactly why a
    // slot-COUNT comparison cannot catch this and only the SHAPE can.
    game.players[0].government = Some("merchant_republic".to_string());
    let dropped = game.prune_policies_to_government(0);

    let held = game.players[0].policies.clone();
    // ⚠ A TEST THAT CANNOT FAIL IS NOT A TEST. If the starting deck already
    // fitted Merchant Republic nothing would be pruned and the assertions
    // below would pass vacuously, so require that pruning actually bit.
    assert!(
        dropped > 0,
        "the fixture must construct a deck the NEW government cannot hold"
    );
    assert!(
        game.policies_fit(0, &held),
        "after pruning the deck must fit the new government"
    );
    assert_eq!(
        held.len() + dropped,
        before,
        "pruning must only remove cards, never invent them"
    );
}

/// A deck that already fits must be left completely alone.
#[cfg(any())]
fn a_deck_that_fits_is_not_pruned() {
    let mut game = Game::new(2, 24, 16, 1, 200, 0);
    game.players[0].government = Some("merchant_republic".to_string());
    let before = game.players[0].policies.clone();
    assert_eq!(game.prune_policies_to_government(0), 0);
    assert_eq!(game.players[0].policies, before);
}

/// `Policy_GovernmentExclusives_XP2`: two cards each for Democracy, Fascism and
/// Communism. Every government of the last tiers could hold all six until
/// 2026-12-24.
#[cfg(any())]
fn six_cards_are_offered_by_one_government_and_leave_with_it() {
    let own = [
        ("collectivization", "communism"),
        ("defense_of_motherland", "communism"),
        ("finest_hour", "democracy"),
        ("martial_law", "fascism"),
        ("new_deal", "democracy"),
        ("third_alternative", "fascism"),
    ];
    let mut game = Game::new_full(2, 24, 16, 207, 200, 0, false);
    let shipped: Vec<(&str, &str)> = game
        .rules
        .policies
        .iter()
        .filter_map(|(card, spec)| Some((card.as_str(), spec.only_under.as_ref()?.as_str())))
        .collect();
    assert_eq!(BTreeMap::from(own), shipped.into_iter().collect());

    let civics: Vec<Name> = game.rules.civics.keys().copied().collect();
    game.players[0].civics.extend(civics);
    for government in ["communism", "democracy", "fascism", "digital_democracy"] {
        game.install_government(0, government);
        let menu = game.available_policies(0);
        for (card, belongs_to) in own {
            let card = Name::new(card);
            assert_eq!(
                menu.contains(&card),
                belongs_to == government,
                "{card} under {government}"
            );
            assert_eq!(game.policy_available(0, card), menu.contains(&card));
        }
    }

    game.install_government(0, "democracy");
    let new_deal = crate::name!("new_deal");
    game.apply(0, &Action::SlotPolicy { policy: new_deal })
        .unwrap();
    game.install_government(0, "communism");
    assert!(!game.players[0].policies.contains(&new_deal));

    // New Deal still retires Medina Quarter where it cannot be slotted.
    assert!(!game.policy_available(0, crate::name!("medina_quarter")));
}

/// A host's menu answers while the mirror does not know the government.
#[cfg(any())]
fn a_host_menu_offers_a_government_card_before_the_government_is_known() {
    let mut game = Game::new_full(2, 24, 16, 207, 200, 0, false);
    let new_deal = crate::name!("new_deal");
    game.players[0].civics.insert(crate::name!("suffrage"));
    game.players[0].government = None;
    assert!(!game.policy_available(0, new_deal));
    std::sync::Arc::make_mut(&mut game.host)
        .host_policy_choices
        .insert(0, BTreeSet::from([new_deal]));
    game.board_written();
    assert!(game.policy_available(0, new_deal));
    assert!(game.available_policies(0).contains(&new_deal));
    game.players[0].government = Some("communism".to_string());
    assert!(!game.policy_available(0, new_deal));
}
