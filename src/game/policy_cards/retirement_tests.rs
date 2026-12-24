//! Available and slotted policies follow civic unlocks and the remaining roster.

use super::*;

fn board() -> Game {
    let mut g = Game::new_full(2, 24, 16, 728_301, 250, 0, false);
    g.current = 0;
    g.players[0].government = Some("classical_republic".into());
    g.players[0].policies.clear();
    g
}

fn unlock(g: &mut Game, civic: &str) {
    assert!(g.players[0].civics.insert(Name::new(civic)));
    g.apply_tree_completion(0, false, civic, true);
}

#[cfg(any())]
fn exhaustion_retires_a_card_for_every_player_and_spares_other_classes() {
    let mut g = board();
    let writers = crate::name!("literary_tradition");
    let artists = crate::name!("frescoes");
    let civic = g.rules.policies[writers].civic.unwrap();
    for pid in [0, 1] {
        g.players[pid].civics.insert(civic);
        assert!(g.available_policies(pid).contains(&writers));
        g.players[pid].policies.extend([writers, artists]);
    }
    let (mut count, mut last) = (0, false);
    while let Some((id, _)) = g.current_great_person("writer") {
        count += 1;
        g.retire_great_person(id.to_owned(), "writer");
        last = g.current_great_person("writer").is_none();
        for pid in [0, 1] {
            assert_eq!(g.players[pid].policies.contains(&writers), !last);
            assert!(g.players[pid].policies.contains(&artists));
        }
    }
    assert!(count > 1 && last);
    for pid in [0, 1] {
        assert!(!g.available_policies(pid).contains(&writers));
        assert!(g
            .apply(pid, &Action::SlotPolicy { policy: writers })
            .is_err());
    }
}

#[cfg(any())]
fn the_hosts_roster_has_priority_and_laissez_faire_follows_merchants() {
    let mut g = board();
    let card = crate::name!("laissez_faire");
    let civic = g.rules.policies[card].civic.unwrap();
    g.players[0].civics.insert(civic);
    let exhausted = |kind: &str| Some(BTreeSet::from([kind.to_owned()]));
    g.players[0].live_great_person_exhausted = exhausted("admiral");
    assert!(g.available_policies(0).contains(&card));
    g.players[0].live_great_person_exhausted = exhausted("merchant");
    assert!(!g.available_policies(0).contains(&card));
    g.players[0].live_great_person_exhausted = Some(BTreeSet::new());
    g.players[0].policies.insert(card);
    g.players[1].policies.insert(card);
    while let Some((id, _)) = g.current_great_person("merchant") {
        g.retire_great_person(id.to_owned(), "merchant");
    }
    assert!(g.players[0].policies.contains(&card));
    assert!(!g.players[1].policies.contains(&card));
}

#[cfg(any())]
fn revelation_follows_each_seats_prophet_and_its_successor_civic() {
    let mut g = board();
    let card = crate::name!("revelation");
    assert!(g.max_religions() >= 2);
    for pid in [0, 1] {
        g.players[pid].civics.insert(crate::name!("mysticism"));
        assert!(g.available_policies(pid).contains(&card));
        g.players[pid].policies.insert(card);
    }
    let mut later = g.clone();
    g.receive_great_prophet(0);
    assert!(!g.players[0].policies.contains(&card));
    assert!(!g.available_policies(0).contains(&card));
    assert!(g.players[1].policies.contains(&card));
    unlock(&mut later, "humanism");
    assert!(later.great_person_class_earnable(0, "prophet"));
    assert!(!later.players[0].policies.contains(&card));
    assert!(!later.available_policies(0).contains(&card));
}

#[cfg(any())]
fn ideology_retires_both_adjacency_cards_before_five_year_plan_is_slotted() {
    let mut g = board();
    let philosophy = crate::name!("natural_philosophy");
    let craftsmen = crate::name!("craftsmen");
    let plan = crate::name!("five_year_plan");
    let colonization = crate::name!("colonization");
    let civics = ["early_empire", "recorded_history", "guilds"].map(Name::new);
    g.players[0].civics.extend(civics);
    g.players[1].civics.extend(civics);
    for pid in [0, 1] {
        let choices = g.available_policies(pid);
        assert!(!choices.contains(&plan));
        for card in [philosophy, craftsmen, colonization] {
            assert!(choices.contains(&card));
            g.players[pid].policies.insert(card);
        }
    }
    unlock(&mut g, "ideology");
    assert_eq!(g.players[0].policies, BTreeSet::from([colonization]));
    assert_eq!(g.players[1].policies.len(), 3);
    assert_eq!(g.policy_effect(0, "campus_adjacency_pct"), 0.0);
    let choices = g.available_policies(0);
    assert!(choices.contains(&plan));
    for card in [philosophy, craftsmen] {
        assert!(!choices.contains(&card));
        assert!(g.apply(0, &Action::SlotPolicy { policy: card }).is_err());
    }
    g.apply(0, &Action::SlotPolicy { policy: plan }).unwrap();
    assert_eq!(g.policy_effect(0, "campus_adjacency_pct"), 100.0);
    assert_eq!(g.policy_effect(0, "industrial_zone_adjacency_pct"), 100.0);
}

#[cfg(any())]
fn a_successor_retires_its_predecessor_even_when_the_slot_will_stay_empty() {
    for (card, civic, successor) in [
        ("god_king", "theology", "scripture"),
        ("urban_planning", "the_enlightenment", "rationalism"),
        ("military_research", "space_race", "integrated_space_cell"),
        ("retainers", "mass_media", "propaganda"),
        ("charismatic_leader", "ideology", "gunboat_diplomacy"),
    ] {
        let mut g = board();
        let old = Name::new(card);
        let next = Name::new(successor);
        let gate = g.rules.policies[&old].civic.unwrap();
        g.players[0].civics.insert(gate);
        assert!(g.available_policies(0).contains(&old), "{card}");
        g.players[0].policies.insert(old);
        unlock(&mut g, civic);
        assert!(g.players[0].policies.is_empty(), "{card}");
        let choices = g.available_policies(0);
        assert!(choices.contains(&next), "{successor}");
        assert!(!choices.contains(&old), "{card}");
    }
}
