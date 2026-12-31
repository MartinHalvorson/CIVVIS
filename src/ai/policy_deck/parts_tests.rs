use super::*;

/// A seat with four cities, a garrison, every civic and so every card.
fn empire() -> Game {
    empire_beside(0)
}

/// The same with `states` city-states on the map.
fn empire_beside(states: usize) -> Game {
    let mut game = Game::new_full(2, 30, 20, 91_517, 160, states, false);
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

#[test]
fn a_garrison_a_flat_yield_and_a_queue_bonus_reach_different_stages() {
    let mut game = empire();
    let cid = game
        .player_city_ids(0)
        .into_iter()
        .find(|id| {
            game.unit_ids_at(game.cities[id].pos).iter().any(|u| {
                game.units[u].owner == 0 && game.rules.units[game.units[u].kind].class == "military"
            })
        })
        .unwrap();
    game.cities.get_mut(&cid).unwrap().queue = vec![Item::Unit {
        unit: crate::name!("settler"),
    }];
    let weights = Weights {
        pol_growth: 1.0,
        ..Weights::default()
    };
    let cards = ["retainers", "urban_planning", "colonization"].map(Name::new);
    for incumbent in [false, true] {
        game.players[0].policies.clear();
        if incumbent {
            game.players[0].policies.extend(cards);
        }
        game.board_written();
        let city = CityReading::new(&game, 0, &weights, cid);
        let (_, early) = city.base.as_ref().unwrap();
        assert!(!early.card_is_inert(&game.rules, cards[0]));
        assert!(early.card_is_inert(&game.rules, cards[1]));
        assert!(!city.yield_reads.card_is_inert(&game.rules, cards[1]));
        assert!(early.card_is_inert(&game.rules, cards[2]));
        assert!(city.yield_reads.card_is_inert(&game.rules, cards[2]));
        assert!(!city.price_reads.card_is_inert(&game.rules, cards[2]));
        for card in cards {
            let mut changed = game.clone();
            if incumbent {
                changed.players[0].policies.remove(&card);
            } else {
                changed.players[0].policies.insert(card);
            }
            let actual = city.with_card(&changed, 0, &weights, card);
            let expected = city_reading(&changed, 0, &weights, cid);
            assert_eq!(
                actual.0.to_bits(),
                expected.0.to_bits(),
                "{}",
                card.as_str()
            );
            assert_eq!(actual.1.map(f64::to_bits), expected.1.map(f64::to_bits));
        }
    }
}

/// Every card scored by parts reads exactly as scored by whole sweeps, in
/// every combination of the two empire-wide terms, and the unchanged
/// reading is the same number.
#[test]
fn a_card_scored_by_parts_reads_exactly_as_a_whole_sweep_does() {
    every_card_reads_the_same_by_parts(empire());
}

/// The same for an empire paid a percentage of what its cities make, which
/// prices every card that moves a city from the cities already read.
#[test]
fn a_percentage_on_the_empire_reads_the_same_by_parts() {
    let mut game = empire_beside(3);
    game.players[0].civ = "Greece".to_string();
    let states = game.players.iter().filter(|state| state.is_city_state());
    let states: Vec<usize> = states.map(|state| state.id).collect();
    assert_eq!(states.len(), 3);
    for state in states {
        game.players[0].envoys.push((state, 3));
        assert_eq!(game.suzerain_of(state), Some(0));
    }
    game.board_written();
    assert!(game.empire_percent_yields(0).culture > 0.0);
    every_card_reads_the_same_by_parts(game);
}

/// Heritage Tourism makes a painting draw as much as a song, so the slots for
/// any work take the paintings first, in every city that has such slots.
#[test]
fn a_card_that_moves_great_works_reads_the_same_by_parts() {
    let mut game = empire();
    let museum = *game.player_city_ids(0).last().unwrap();
    let city = game.cities.get_mut(&museum).unwrap();
    city.buildings.push(crate::name!("national_history_museum"));
    for number in 0..4 {
        game.grant_great_work(0, "art", 3, &format!("painter {number}"));
        game.grant_great_work(0, "music", 5, &format!("composer {number}"));
    }
    game.board_written();
    let mut hung = game.clone();
    hung.players[0]
        .policies
        .insert(crate::name!("heritage_tourism"));
    hung.board_written();
    for cid in [game.player_city_ids(0)[0], museum] {
        let (before, after) = (game.city_yields(cid), hung.city_yields(cid));
        assert_ne!(before.culture, after.culture, "city {cid}");
    }
    every_card_reads_the_same_by_parts(game);
}

fn every_card_reads_the_same_by_parts(mut game: Game) {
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

/// A percentage on the whole empire moves with every card that moves a city,
/// so a card priced city by city must still match the whole sweep.
#[test]
fn a_card_scored_by_parts_carries_the_empires_percentage() {
    let mut game = empire();
    for state in ["Muscat", "Fez", "Hunza"] {
        let id = game.players.len();
        let mut minor = game.players[1].clone();
        (minor.id, minor.civ, minor.is_minor) = (id, state.to_string(), true);
        game.players.push(minor);
        game.players[0].envoys.push((id, 3));
        assert_eq!(game.suzerain_of(id), Some(0));
    }
    let weights = Weights {
        policy_deck: PolicyDeck::Live,
        ..Weights::default()
    };
    let agency = crate::name!("international_space_agency");
    let cards = ["international_space_agency", "raj", "rationalism"]
        .into_iter()
        .chain(["urban_planning", "natural_philosophy", "conscription"])
        .map(Name::new)
        .collect::<Vec<_>>();
    for (held, player_income) in [(false, false), (true, false), (false, true), (true, true)] {
        game.players[0].policies.clear();
        if held {
            game.players[0].policies.insert(agency);
        }
        game.board_written();
        let (current, reads) = reading_with_policy_trace(&game, 0, &weights, false, player_income);
        let parts = ReadingParts::new(&game, 0, &weights, false, player_income);
        assert_eq!(parts.reading(&weights).to_bits(), current.to_bits());
        for card in &cards {
            let slot = game.rules.policies[card].slot.clone();
            let candidate = (0usize, slot, *card);
            let whole = policy_card_score(
                &mut game,
                0,
                &weights,
                &candidate,
                current,
                &reads,
                false,
                player_income,
            );
            let by_parts = policy_card_score_by_parts(
                &mut game, 0, &weights, &candidate, &parts, current, false,
            );
            assert_eq!(whole.0.to_bits(), by_parts.0.to_bits(), "{}", card.as_str());
            if *card == agency {
                assert!(whole.0 > 0.0, "held {held}: the card is worth its Science");
            }
        }
    }
}

/// A card that only pays Amenities reads a city again if that takes the city
/// over a limit its yields ask about, and leaves it alone if not. Every such
/// card must score as in a whole sweep, slotted or not, from cities with
/// Amenities to spare to cities in revolt.
#[test]
fn a_card_that_pays_amenities_scores_as_a_whole_sweep_in_every_mood() {
    let mut game = empire();
    let cities = game.player_city_ids(0);
    let kinds = ["campus", "holy_site", "theater_square"].map(Name::new);
    for (index, cid) in cities.iter().enumerate() {
        let city = game.cities.get_mut(cid).unwrap();
        let ground: Vec<Pos> = city.owned_tiles.to_vec();
        let ground = ground.into_iter().filter(|pos| *pos != city.pos);
        for (kind, pos) in kinds.into_iter().take(index).zip(ground) {
            city.districts.insert(kind, pos);
        }
    }
    let weights = Weights {
        policy_deck: PolicyDeck::Live,
        pol_growth: 0.5,
        ..Weights::default()
    };
    let effects = Game::effects_on_amenities_alone();
    let pays = |card: &Name| {
        let spec = game.rules.policies.get_interned(*card).unwrap();
        spec.effects
            .iter_named()
            .any(|(it, _)| effects.contains(&it))
    };
    let mut cards = game.available_policies(0);
    cards.retain(pays);
    assert!(cards.len() >= 4, "{cards:?}");
    let candidates: Vec<(usize, String, Name)> = cards
        .iter()
        .map(|card| (0, game.rules.policies[card].slot.clone(), *card))
        .collect();
    let (mut left_alone, mut read_again) = (0, 0);
    for people in 1..=25 {
        for (index, cid) in cities.iter().enumerate() {
            game.cities.get_mut(cid).unwrap().pop = people + index as i32;
        }
        for slotted in [false, true] {
            game.players[0].policies.clear();
            if slotted {
                game.players[0].policies.extend(cards.iter().copied());
            }
            game.board_written();
            let (current, reads) = reading_with_policy_trace(&game, 0, &weights, true, true);
            let parts = ReadingParts::new(&game, 0, &weights, true, true);
            assert_eq!(parts.reading(&weights).to_bits(), current.to_bits());
            let (index, compiled) = CandidateEffectIndex::build(&game.rules, &candidates);
            let compiled_parts = CompiledReadingParts::build(&parts, &index);
            let mut stages = Vec::new();
            for (candidate, compiled) in candidates.iter().zip(&compiled) {
                let card = candidate.2;
                let whole = policy_card_score(
                    &mut game, 0, &weights, candidate, current, &reads, true, true,
                );
                let by_parts = policy_card_score_by_parts_compiled(
                    &mut game,
                    0,
                    &weights,
                    candidate,
                    compiled,
                    &parts,
                    &compiled_parts,
                    current,
                    true,
                    &mut stages,
                );
                assert_eq!(whole.0.to_bits(), by_parts.0.to_bits(), "{card} {people}");
                if compiled_parts.shared_reach(compiled) != SharedReach::Amenities {
                    continue;
                }
                let mut other = game.clone();
                if slotted {
                    other.players[0].policies.remove(&card);
                } else {
                    other.players[0].policies.insert(card);
                }
                other.board_written();
                for city in &parts.cities {
                    let surplus = other.city_amenity_surplus(&other.cities[&city.cid]);
                    if other.yields_alike_at(city.surplus, surplus) {
                        left_alone += 1;
                    } else {
                        read_again += 1;
                    }
                }
            }
        }
    }
    assert!(
        left_alone > 50 && read_again > 20,
        "{left_alone} cities left alone and {read_again} read again"
    );
}
