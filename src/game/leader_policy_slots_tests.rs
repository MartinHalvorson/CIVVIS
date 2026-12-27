//! A host leader's own policy slot: Barbarossa's Military slot and Kublai
//! Khan's Economic slot, read from the leader the host reports for the seat.

use super::*;

/// Player 0 in Chiefdom (one Military and one Economic slot), with the Code
/// of Laws cards unlocked and the leader the host reports, if any.
fn chiefdom(leader: Option<&str>) -> Game {
    let mut g = Game::new(2, 24, 16, 206, 40, 0);
    g.players[0].civics.insert(crate::name!("code_of_laws"));
    g.apply(
        0,
        &Action::Government {
            government: crate::name!("chiefdom"),
        },
    )
    .unwrap();
    if let Some(leader) = leader {
        Arc::make_mut(&mut g.observed_leader_types).insert(0, leader.to_owned());
    }
    g
}

fn slot(g: &mut Game, card: &str) -> Result<(), String> {
    g.apply(
        0,
        &Action::SlotPolicy {
            policy: Name::new(card),
        },
    )
    .map(|_| ())
}

#[cfg(any())]
fn barbarossa_adds_a_military_slot() {
    let base = chiefdom(None).gov_slots(0);
    assert_eq!((base.military, base.economic, base.wildcard), (1, 1, 0));
    let g = chiefdom(Some("LEADER_BARBAROSSA"));
    let slots = g.gov_slots(0);
    assert_eq!(slots.military, base.military + 1);
    assert_eq!(slots.economic, base.economic);
    assert_eq!(slots.diplomatic, base.diplomatic);
    assert_eq!(slots.wildcard, base.wildcard);
}

#[cfg(any())]
fn kublai_khan_adds_an_economic_slot() {
    let base = chiefdom(None).gov_slots(0);
    for leader in ["LEADER_KUBLAI_KHAN_CHINA", "LEADER_KUBLAI_KHAN_MONGOLIA"] {
        let slots = chiefdom(Some(leader)).gov_slots(0);
        assert_eq!(slots.economic, base.economic + 1, "{leader}");
        assert_eq!(slots.military, base.military, "{leader}");
        assert_eq!(slots.wildcard, base.wildcard, "{leader}");
    }
}

/// The other leaders of the same civilizations, and a seat with no reported
/// leader (the historical simulator), keep the government's slots.
#[cfg(any())]
fn other_leaders_keep_the_government_slots() {
    let base = chiefdom(None).gov_slots(0);
    for leader in [
        "LEADER_LUDWIG",
        "LEADER_QIN",
        "LEADER_YONGLE",
        "LEADER_WU_ZETIAN",
        "LEADER_GENGHIS_KHAN",
    ] {
        let slots = chiefdom(Some(leader)).gov_slots(0);
        assert_eq!(
            (
                slots.military,
                slots.economic,
                slots.diplomatic,
                slots.wildcard
            ),
            (base.military, base.economic, base.diplomatic, base.wildcard),
            "{leader}"
        );
    }
}

/// The live shape: Barbarossa's Chiefdom seats Discipline, Survey and Urban
/// Planning together; under Ludwig the second Military card has nowhere to go.
#[cfg(any())]
fn the_extra_slot_seats_a_second_military_card() {
    for (leader, seats) in [("LEADER_BARBAROSSA", true), ("LEADER_LUDWIG", false)] {
        let mut g = chiefdom(Some(leader));
        slot(&mut g, "discipline").unwrap();
        slot(&mut g, "urban_planning").unwrap();
        assert_eq!(slot(&mut g, "survey").is_ok(), seats, "{leader}");
        assert_eq!(g.players[0].policies.len(), if seats { 3 } else { 2 });
    }
}

/// No government, no slots: the leader's slot comes with a government, as
/// Plato's Republic does.
#[cfg(any())]
fn no_government_no_leader_slot() {
    let mut g = Game::new(2, 24, 16, 206, 40, 0);
    Arc::make_mut(&mut g.observed_leader_types).insert(0, "LEADER_BARBAROSSA".to_owned());
    g.players[0].government = None;
    let slots = g.gov_slots(0);
    assert_eq!(
        slots.military + slots.economic + slots.diplomatic + slots.wildcard,
        0
    );
}
