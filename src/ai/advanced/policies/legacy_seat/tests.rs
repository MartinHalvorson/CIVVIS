use super::*;
use std::collections::BTreeSet;

/// A Monarchy one Amenity short in its one city, a Campus in it, and both wildcard seats
/// taken: one by Natural Philosophy, which pays, one by `idle`, which does not.
fn one_amenity_short(idle: &str) -> Game {
    let mut g = Game::new(2, 24, 16, 132_010, 200, 0);
    let cid = g.found_city_for(0, (6, 8), None);
    crate::game::install_test_district(&mut g, cid, "campus");
    let player = &mut g.players[0];
    player.government = Some("monarchy".into());
    player.policies = [
        "discipline",
        "limes",
        "merchant_confederation",
        "urban_planning",
        "natural_philosophy",
        idle,
    ]
    .into_iter()
    .map(Name::new)
    .collect();
    assert_eq!(g.gov_slots(0).wildcard, 2);
    std::sync::Arc::make_mut(&mut g.host)
        .host_policy_choices
        .insert(0, BTreeSet::from([Name::new(LEGACY)]));
    for pop in 1..30 {
        g.cities.get_mut(&cid).unwrap().pop = pop;
        g.board_written();
        if g.city_amenity_surplus(&g.cities[&cid]) == -1 {
            return g;
        }
    }
    panic!("no population leaves the city one Amenity short");
}

fn science_seat(gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    if gene {
        ai.enable_republican_legacy_claims_its_seat();
    }
    ai
}

fn culture_seat() -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
    ai.enable_republican_legacy_claims_its_seat();
    ai
}

fn holds(g: &Game, card: &str) -> bool {
    g.players[0].policies.contains(&Name::new(card))
}

#[test]
fn the_legacy_takes_the_seat_worth_least_and_only_with_the_gene() {
    for gene in [false, true] {
        let mut g = one_amenity_short("strategos");
        let ai = science_seat(gene);
        ai.strategic_policies(&mut g, 0, GrandStrategy::Science);
        let held = g.players[0].policies.clone();
        assert_eq!(holds(&g, LEGACY), gene, "{held:?}");
        assert_eq!(holds(&g, "strategos"), !gene, "{held:?}");
        assert!(holds(&g, "natural_philosophy"), "{held:?}");
        // A second look at the same board leaves the deck alone.
        ai.strategic_policies(&mut g, 0, GrandStrategy::Science);
        assert_eq!(g.players[0].policies, held);
    }
}

#[test]
fn a_card_that_answers_an_emergency_or_is_worth_more_keeps_its_seat() {
    let mut g = one_amenity_short("strategos");
    let ai = science_seat(true);
    let now = ai.policy_outlook(&g, 0, GrandStrategy::Science);
    let mut deck = ai.wanted_cards(&g, &now);
    assert_eq!(
        AdvancedAi::legacy_takes_the_seat(&deck, "strategos"),
        None,
        "nothing is measured yet"
    );
    ai.measure_the_legacy(&mut g, &now, &mut deck);
    let takes = |deck: &Deck, card| AdvancedAi::legacy_takes_the_seat(deck, card).unwrap();
    assert!(takes(&deck, "strategos"));
    assert!(takes(&deck, "conscription"));
    assert!(!takes(&deck, "praetorium"));
    deck.upkeep.emergency = true;
    assert!(!takes(&deck, "conscription"));
    let more = deck.beside_the_legacy.get(Name::new(LEGACY)).unwrap() + 1.0;
    deck.beside_the_legacy.set(Name::new("strategos"), more);
    assert!(!takes(&deck, "strategos"));
}

#[test]
fn one_of_the_plans_cards_must_be_worth_more_to_take_the_legacys_seat() {
    let mut g = one_amenity_short("strategos");
    let ai = science_seat(true);
    let now = ai.policy_outlook(&g, 0, GrandStrategy::Science);
    let mut deck = ai.wanted_cards(&g, &now);
    ai.measure_the_legacy(&mut g, &now, &mut deck);
    let legacy = Name::new(LEGACY);
    let keeps = |deck: &Deck, card| AdvancedAi::outearns_the_claim(&now, deck, card, legacy);
    assert!(keeps(&deck, "cryptography"));
    let more = deck.beside_the_legacy.get(legacy).unwrap() + 1.0;
    deck.beside_the_legacy.set(Name::new("cryptography"), more);
    assert!(!keeps(&deck, "cryptography"));
    // Not one of the plan's: it answers a city losing its Loyalty.
    assert!(!keeps(&deck, "praetorium"));
}

#[test]
fn a_card_is_priced_beside_the_deck_held_when_it_was_listed() {
    let mut g = one_amenity_short("strategos");
    let ai = science_seat(true);
    let now = ai.policy_outlook(&g, 0, GrandStrategy::Science);
    let mut deck = ai.wanted_cards(&g, &now);
    let listed = |g: &mut Game, deck: &mut Deck| {
        ai.measure_the_legacy(g, &now, deck);
        std::mem::take(&mut deck.beside_the_legacy)
    };
    let (early, late) = (listed(&mut g, &mut deck), listed(&mut g, &mut deck));
    let mut cards: Vec<Name> = g.players[0].policies.iter().copied().collect();
    let held = cards.clone();
    cards.extend(["cryptography", LEGACY].map(Name::new));
    let first: Vec<Option<f64>> = cards.iter().map(|card| early.get(*card)).collect();
    assert!(first[cards.len() - 1] > Some(0.0), "{first:?}");
    assert!(first.iter().flatten().any(|worth| *worth == 0.0));
    // Every seat changes hands before the other list is read, and it is read backwards.
    for policy in held {
        g.apply(0, &Action::UnslotPolicy { policy }).unwrap();
    }
    g.apply(
        0,
        &Action::SlotPolicy {
            policy: Name::new(LEGACY),
        },
    )
    .unwrap();
    let mut second: Vec<Option<f64>> = cards.iter().rev().map(|card| late.get(*card)).collect();
    second.reverse();
    assert_eq!(first, second);
    assert_eq!(late.get(crate::name!("wars_of_religion")), None);
}

#[test]
fn a_card_that_drives_the_victory_keeps_its_seat() {
    let takes = |ai: &AdvancedAi, g: &mut Game, objective, card| {
        let now = ai.policy_outlook(g, 0, objective);
        assert_eq!(now.objective, objective);
        let mut deck = ai.wanted_cards(g, &now);
        ai.measure_the_legacy(g, &now, &mut deck);
        AdvancedAi::legacy_takes_the_seat(&deck, card).unwrap()
    };
    let (science, culture) = (science_seat(true), culture_seat());
    // Tourism wins for Culture and for nobody else.
    for card in [
        "heritage_tourism",
        "satellite_broadcasts",
        "online_communities",
    ] {
        let mut g = one_amenity_short(card);
        assert!(!takes(&culture, &mut g, GrandStrategy::Culture, card));
        assert!(takes(&science, &mut g, GrandStrategy::Science, card));
    }
    // Production toward launches counts while a launch is being built.
    let cell = "integrated_space_cell";
    let mut g = one_amenity_short(cell);
    assert!(takes(&science, &mut g, GrandStrategy::Science, cell));
    let cid = g.player_city_ids(0)[0];
    g.cities.get_mut(&cid).unwrap().queue = vec![Item::Project {
        project: "launch_earth_satellite".into(),
    }];
    assert!(!takes(&science, &mut g, GrandStrategy::Science, cell));
}

#[test]
fn legacy_protects_active_serfdom_and_stops_same_turn_thrash_with_off_list_cards() {
    let mut g = one_amenity_short("serfdom");
    let cid = g.player_city_ids(0)[0];
    g.players[0].civics.insert(crate::name!("feudalism"));
    g.players[0].civics.insert(crate::name!("recorded_history"));
    g.cities.get_mut(&cid).unwrap().queue = vec![Item::Unit {
        unit: crate::name!("builder"),
    }];
    g.board_written();

    let mut diplo = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    diplo.enable_republican_legacy_claims_its_seat();
    diplo.enable_expansion_scales_with_difficulty();

    let now = diplo.policy_outlook(&g, 0, GrandStrategy::Diplomacy);
    let mut deck = diplo.wanted_cards(&g, &now);
    assert!(
        deck.wants("serfdom"),
        "fixture: Diplomacy deck wants serfdom while a Builder is queued; got {:?}",
        deck.cards
    );
    diplo.measure_the_legacy(&mut g, &now, &mut deck);
    assert!(
        !AdvancedAi::legacy_takes_the_seat(&deck, "serfdom").unwrap(),
        "Republican Legacy must not evict active Serfdom (+2 Builder charges) as a 0-yield card"
    );

    // Verify off-list wanted cards (`natural_philosophy` on Diplomacy) obey
    // `outearns_the_claim` symmetrically against Republican Legacy so the
    // pass cannot swap them out and immediately back in on the same turn.
    deck.cards.push("natural_philosophy");
    let legacy = Name::new(LEGACY);
    let legacy_worth = deck.beside_the_legacy.get(legacy).unwrap();
    deck.beside_the_legacy
        .set(crate::name!("natural_philosophy"), legacy_worth - 1.0);
    assert!(
        AdvancedAi::outearns_the_claim(&now, &deck, "natural_philosophy", legacy),
        "Republican Legacy must block an off-list wanted card worth less than it so the deck does not thrash"
    );
}

#[test]
fn future_era_victory_wildcards_keep_their_seat_on_their_own_lane() {
    let takes = |ai: &AdvancedAi, g: &mut Game, objective, card| {
        let now = ai.policy_outlook(g, 0, objective);
        assert_eq!(now.objective, objective);
        let mut deck = ai.wanted_cards(g, &now);
        ai.measure_the_legacy(g, &now, &mut deck);
        AdvancedAi::legacy_takes_the_seat(&deck, card).unwrap()
    };

    let mut diplo = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    diplo.enable_republican_legacy_claims_its_seat();
    let mut conquest = AdvancedAi::targeting(VictoryTarget::Domination);
    conquest.enable_republican_legacy_claims_its_seat();
    let science = science_seat(true);
    let culture = culture_seat();

    // Diplomacy: Diplomatic Victory wildcard (+4 Favor/turn) stays protected,
    // while off-lane Science and frozen rival chairs still let Legacy replace it.
    let mut g = one_amenity_short("future_victory_diplomatic");
    assert!(!takes(
        &diplo,
        &mut g,
        GrandStrategy::Diplomacy,
        "future_victory_diplomatic"
    ));
    assert!(takes(
        &science,
        &mut g,
        GrandStrategy::Science,
        "future_victory_diplomatic"
    ));
    let mut frozen_diplo = diplo.clone();
    frozen_diplo.set_rival_rules_frozen();
    assert!(takes(
        &frozen_diplo,
        &mut g,
        GrandStrategy::Diplomacy,
        "future_victory_diplomatic"
    ));

    // Culture: Hells Bells (any Rock Band promotion) stays protected on Culture only.
    let mut g = one_amenity_short("future_victory_culture");
    assert!(!takes(
        &culture,
        &mut g,
        GrandStrategy::Culture,
        "future_victory_culture"
    ));
    assert!(takes(
        &science,
        &mut g,
        GrandStrategy::Science,
        "future_victory_culture"
    ));

    // Conquest: +1 enemy-territory Movement & +50% GDR stays protected on Conquest only.
    let mut g = one_amenity_short("future_victory_domination");
    assert!(!takes(
        &conquest,
        &mut g,
        GrandStrategy::Conquest,
        "future_victory_domination"
    ));
    assert!(takes(
        &culture,
        &mut g,
        GrandStrategy::Culture,
        "future_victory_domination"
    ));

    // Science: +3 Spaceport Aluminum stays protected once a Spaceport stands,
    // and yields before any Spaceport exists.
    let mut g = one_amenity_short("future_victory_science");
    assert!(takes(
        &science,
        &mut g,
        GrandStrategy::Science,
        "future_victory_science"
    ));
    let cid = g.player_city_ids(0)[0];
    crate::game::install_test_district(&mut g, cid, "spaceport");
    g.board_written();
    assert!(!takes(
        &science,
        &mut g,
        GrandStrategy::Science,
        "future_victory_science"
    ));
    assert!(takes(
        &culture,
        &mut g,
        GrandStrategy::Culture,
        "future_victory_science"
    ));
}

#[test]
fn legacy_protects_victory_cards_during_recovery_war_and_spaceport_gaps() {
    let takes = |ai: &AdvancedAi, g: &mut Game, objective, card| {
        let now = ai.policy_outlook(g, 0, objective);
        let mut deck = ai.wanted_cards(g, &now);
        ai.measure_the_legacy(g, &now, &mut deck);
        AdvancedAi::legacy_takes_the_seat(&deck, card).unwrap()
    };

    // Science seat at war (Recovery) with a standing Spaceport must keep
    // Integrated Space Cell even between launch projects.
    let science = science_seat(true);
    let mut g = one_amenity_short("integrated_space_cell");
    let cid = g.player_city_ids(0)[0];
    crate::game::install_test_district(&mut g, cid, "spaceport");
    g.board_written();
    assert!(!takes(
        &science,
        &mut g,
        GrandStrategy::Recovery,
        "integrated_space_cell"
    ));

    // Culture seat at war (Recovery) must keep Heritage Tourism.
    let culture = culture_seat();
    let mut g_cul = one_amenity_short("heritage_tourism");
    assert!(!takes(
        &culture,
        &mut g_cul,
        GrandStrategy::Recovery,
        "heritage_tourism"
    ));

    // Religion seat with an extinct faith must not slot -25% Science Inquisition.
    let mut rel = AdvancedAi::targeting(VictoryTarget::Religion);
    rel.enable_republican_legacy_claims_its_seat();
    let mut g_rel = one_amenity_short("strategos");
    g_rel.players[0].religion = Some("Hinduism".to_string());
    g_rel.players[0].age = "dark".to_string();
    g_rel.world_era = 2;
    let rcid = g_rel.player_city_ids(0)[0];
    g_rel
        .cities
        .get_mut(&rcid)
        .unwrap()
        .pressure
        .insert("Buddhism".to_string(), 600.0);
    g_rel.board_written();
    let now = rel.policy_outlook(&g_rel, 0, GrandStrategy::Religion);
    let deck = rel.wanted_cards(&g_rel, &now);
    assert!(
        !deck.wants("inquisition"),
        "extinct founder must not ask for -25% Science inquisition card"
    );
}

/// The card costs a quarter of all Science. Only the launch it cheapens, with
/// an Apostle to make it and a rival faith to answer, is worth that.
#[test]
fn the_inquisition_card_waits_for_a_launch_that_answers_a_threat() {
    let mut rel = AdvancedAi::targeting(VictoryTarget::Religion);
    rel.enable_republican_legacy_claims_its_seat();
    let mut g = one_amenity_short("strategos");
    g.players[0].religion = Some("Hinduism".to_string());
    g.players[1].religion = Some("Buddhism".to_string());
    g.players[0].age = "dark".to_string();
    g.world_era = 2;
    let cid = g.player_city_ids(0)[0];
    let pos = g.cities[&cid].pos;
    let faiths = &mut g.cities.get_mut(&cid).unwrap().pressure;
    faiths.clear();
    faiths.insert("Hinduism".to_string(), 1000.0);
    let apostle = g.spawn_unit("apostle", 0, pos);
    g.units.get_mut(&apostle).unwrap().religion = Some("Hinduism".to_string());
    let wants = |g: &mut Game| {
        g.board_written();
        let now = rel.policy_outlook(g, 0, GrandStrategy::Religion);
        rel.wanted_cards(g, &now).wants("inquisition")
    };
    assert!(!wants(&mut g), "no rival faith near");
    let faiths = &mut g.cities.get_mut(&cid).unwrap().pressure;
    faiths.insert("Buddhism".to_string(), 700.0);
    assert!(wants(&mut g), "a rival faith at 70% of ours");
    g.players[0].counters.insert("inquisition".to_string(), 1);
    assert!(!wants(&mut g), "launched already");
    g.players[0].counters.remove("inquisition");
    g.remove_unit(apostle);
    assert!(!wants(&mut g), "no Apostle to launch it");
}

#[test]
fn religion_founder_protects_simultaneum_and_scripture_from_builder_cards_orders_and_legacy() {
    let mut g = one_amenity_short("simultaneum");
    g.base_ruleset = crate::setup::BaseRuleset::Bbg;
    let cid = g.player_city_ids(0)[0];
    let pos = g.cities[&cid].pos;
    crate::game::install_test_district(&mut g, cid, "holy_site");
    g.cities
        .get_mut(&cid)
        .unwrap()
        .buildings
        .push(crate::name!("shrine"));
    g.cities.get_mut(&cid).unwrap().queue.push(Item::Unit {
        unit: crate::name!("builder"),
    });
    g.players[0].religion = Some("Buddhism".to_string());
    g.players[0].civics.extend(
        [
            "theology",
            "feudalism",
            "civil_service",
            "reformed_church",
            "recorded_history",
        ]
        .into_iter()
        .map(Name::new),
    );
    let apostle = g.spawn_unit("apostle", 0, pos);
    g.units.get_mut(&apostle).unwrap().religion = Some("Buddhism".to_string());
    g.board_written();

    let mut rel = AdvancedAi::targeting(VictoryTarget::Religion);
    rel.enable_republican_legacy_claims_its_seat();
    rel.wide_map_capacity = true;
    rel.research_economy = true;

    let mut frozen = rel.clone();
    frozen.set_rival_rules_frozen();

    // 1. Queuing a Builder must not push Simultaneum / Scripture behind
    //    Serfdom / Urban Planning on a planning Religion founder.
    let now = rel.policy_outlook(&g, 0, GrandStrategy::Religion);
    let deck = rel.wanted_cards(&g, &now);
    let sim_pos = deck
        .cards
        .iter()
        .position(|c| *c == "simultaneum")
        .expect("simultaneum wanted");
    let serf_pos = deck
        .cards
        .iter()
        .position(|c| *c == "serfdom")
        .expect("serfdom wanted");
    assert!(
        sim_pos < serf_pos,
        "Simultaneum ({sim_pos}) must outrank queued Builder card Serfdom ({serf_pos})"
    );

    // 2. Religious Orders must never evict Simultaneum when a Holy Site
    //    building stands, while frozen retains legacy ordering behavior.
    assert!(
        !rel.religion_orders_may_displace(&g, 0, &deck.cards, "religious_orders", "simultaneum"),
        "Religious Orders must not displace Simultaneum"
    );

    // 3. Republican Legacy must not evict Simultaneum or Scripture on a
    //    planning Religion founder.
    let mut deck_for_legacy = deck;
    rel.measure_the_legacy(&mut g, &now, &mut deck_for_legacy);
    assert_eq!(
        AdvancedAi::legacy_takes_the_seat(&deck_for_legacy, "simultaneum"),
        Some(false),
        "Republican Legacy must not evict Simultaneum"
    );
    let mut frozen_deck = frozen.wanted_cards(&g, &now);
    frozen.measure_the_legacy(&mut g, &now, &mut frozen_deck);
    let f_sim = frozen_deck
        .cards
        .iter()
        .position(|c| *c == "simultaneum")
        .unwrap();
    let f_serf = frozen_deck
        .cards
        .iter()
        .position(|c| *c == "serfdom")
        .unwrap();
    assert!(
        f_serf < f_sim,
        "frozen rival preserves legacy Builder-ahead-of-Simultaneum ordering"
    );
}

#[test]
fn republican_legacy_spares_raid_card_during_imminent_major_pillage() {
    let mut g = one_amenity_short("raid");
    let enemy_cid = g.found_city_for(1, (14, 8), None);
    g.players[0].met.insert(1);
    g.players[1].met.insert(0);
    g.at_war.insert((0, 1));
    g.players[0]
        .civics
        .insert(crate::name!("military_training"));
    let mine_pos = g
        .nbrs((14, 8))
        .into_iter()
        .find(|p| g.map.get(*p).is_some_and(|t| !g.rules.is_water(t)))
        .unwrap();
    {
        let tile = g.map.tiles.get_mut(&mine_pos).unwrap();
        tile.owner_city = Some(enemy_cid);
        tile.terrain = crate::name!("grassland");
        tile.improvement = Some(crate::name!("mine"));
        tile.pillaged = false;
    }
    g.players[0].explored.insert(mine_pos);
    g.players[0].turn_visible.insert(mine_pos);
    g.spawn_unit("knight", 0, mine_pos);
    g.board_written();

    let mut ai = science_seat(true);
    let now = ai.policy_outlook(&g, 0, GrandStrategy::Science);
    let mut deck = ai.wanted_cards(&g, &now);
    deck.cards.insert(0, "raid");
    ai.measure_the_legacy(&mut g, &now, &mut deck);
    assert_eq!(
        AdvancedAi::legacy_takes_the_seat(&deck, "raid"),
        Some(false),
        "Republican Legacy must not evict Raid while a unit stands ready to harvest enemy plunder"
    );
}
