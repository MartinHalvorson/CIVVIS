use super::*;

/// A seat with four cities, a garrison, every civic and so every card.
fn empire() -> Game {
    let mut game = Game::new_full(2, 30, 20, 91_517, 160, 0, false);
    let land: Vec<Pos> = game
        .map
        .tiles
        .iter()
        .filter(|(pos, tile)| {
            game.rules.is_passable(tile)
                && !game.rules.is_water(tile)
                && game.unit_ids_at(**pos).is_empty()
        })
        .map(|(pos, _)| *pos)
        .collect();
    let mut sites: Vec<Pos> = Vec::new();
    for pos in land {
        if sites.iter().all(|site| game.wdist(*site, pos) >= 5) {
            sites.push(pos);
        }
        if sites.len() == 4 {
            break;
        }
    }
    for site in &sites {
        game.found_city_for(0, *site, None);
    }
    game.spawn_test_unit("spearman", 0, sites[0]);
    let civics: Vec<Name> = game.rules.civics.keys().copied().collect();
    game.players[0].civics.extend(civics);
    game.players[0].government = Some("chiefdom".to_string());
    game.current = 0;
    game
}

/// Every card scored by parts reads exactly as scored by whole sweeps, in
/// every combination of the two empire-wide terms, and the unchanged
/// reading is the same number.
#[test]
fn a_card_scored_by_parts_reads_exactly_as_a_whole_sweep_does() {
    let mut game = empire();
    let weights = Weights {
        policy_deck: PolicyDeck::Live,
        ..Weights::default()
    };
    let mut cards = game.available_policies(0);
    cards.sort();
    cards.dedup();
    assert!(
        cards.len() > 10,
        "the fixture offers a real deck: {}",
        cards.len()
    );
    if let Some(first) = cards.first().copied() {
        game.players[0].policies.insert(first);
    }
    let mut checked = 0;
    for (net_maintenance, player_income) in
        [(false, false), (true, false), (false, true), (true, true)]
    {
        let (current, reads) =
            reading_with_policy_trace(&game, 0, &weights, net_maintenance, player_income);
        let parts = ReadingParts::new(&game, 0, &weights, net_maintenance, player_income);
        assert_eq!(parts.reading(&weights).to_bits(), current.to_bits());
        for card in &cards {
            let Some(spec) = game.rules.policies.get_interned(*card) else {
                continue;
            };
            let candidate = (0usize, spec.slot.clone(), *card);
            let whole = policy_card_score(
                &mut game,
                0,
                &weights,
                &candidate,
                current,
                &reads,
                net_maintenance,
                player_income,
            );
            let by_parts = policy_card_score_by_parts(
                &mut game,
                0,
                &weights,
                &candidate,
                &parts,
                current,
                net_maintenance,
                player_income,
            );
            assert_eq!(whole.0.to_bits(), by_parts.0.to_bits(), "{}", card.as_str());
            assert_eq!(
                (whole.1, &whole.2, whole.3),
                (by_parts.1, &by_parts.2, by_parts.3)
            );
            checked += 1;
        }
    }
    assert!(checked > 40);
}

/// Split-trace `ReadingParts::new_in_place` matches whole-empire sweeps
/// bit-for-bit when growth is priced and cities actively queue units,
/// buildings, wonders, and projects alongside luxuries and districts.
#[test]
fn split_trace_parts_match_whole_sweep_with_queues_growth_and_luxuries() {
    let mut game = empire();
    let cids = game.player_city_ids(0);
    assert!(cids.len() >= 4);
    let techs: Vec<Name> = game.rules.techs.keys().copied().collect();
    game.players[0].techs.extend(techs);
    // Give each city a distinct queued item so production-multiplier cards
    // (`agoge`, `colonization`, `ilkum`, `limes`, `corvee`, `public_works`)
    // exercise the split `prod_reads` path while `city_yields` stays inert.
    game.cities.get_mut(&cids[0]).unwrap().queue = vec![crate::game::Item::Unit {
        unit: crate::name!("settler"),
    }];
    game.cities.get_mut(&cids[1]).unwrap().queue = vec![crate::game::Item::Unit {
        unit: crate::name!("spearman"),
    }];
    game.cities.get_mut(&cids[2]).unwrap().queue = vec![crate::game::Item::Building {
        building: crate::name!("ancient_walls"),
    }];
    game.cities.get_mut(&cids[3]).unwrap().queue = vec![crate::game::Item::Unit {
        unit: crate::name!("builder"),
    }];
    // Connect a luxury under the capital so `luxury_amenity_allocations` is
    // non-empty and exercises the shared amenity trace.
    let cap_pos = game.cities[&cids[0]].pos;
    if let Some(tile) = game.map.tiles.get_mut(&cap_pos) {
        tile.resource = Some(crate::name!("silk"));
    }

    let weights = Weights {
        policy_deck: PolicyDeck::Live,
        pol_growth: DECK_GROWTH_FOOD_SHARE,
        ..Weights::default()
    };
    let mut cards = game.available_policies(0);
    cards.sort();
    cards.dedup();
    let (current, reads) = reading_with_policy_trace(&game, 0, &weights, true, true);
    let parts = ReadingParts::new_in_place(&mut game, 0, &weights, true, true);
    assert_eq!(parts.reading(&weights).to_bits(), current.to_bits());

    let mut prod_card_reused_yields = false;
    for card in &cards {
        let Some(spec) = game.rules.policies.get_interned(*card) else {
            continue;
        };
        if *card == crate::name!("colonization") {
            assert!(parts.shared_reads.card_is_inert(&game.rules, *card));
            assert!(parts
                .cities
                .iter()
                .all(|part| part.yields_reads.card_is_inert(&game.rules, *card)));
            assert!(!parts.inert(&game, *card));
            prod_card_reused_yields = true;
        }
        let candidate = (0usize, spec.slot.clone(), *card);
        let whole = policy_card_score(
            &mut game, 0, &weights, &candidate, current, &reads, true, true,
        );
        let by_parts = policy_card_score_by_parts(
            &mut game, 0, &weights, &candidate, &parts, current, true, true,
        );
        assert_eq!(whole.0.to_bits(), by_parts.0.to_bits(), "{}", card.as_str());
        assert_eq!(
            (whole.1, &whole.2, whole.3),
            (by_parts.1, &by_parts.2, by_parts.3)
        );
    }
    assert!(
        prod_card_reused_yields,
        "colonization should be scored via split item_prod_mult without recomputing city_yields"
    );
}
