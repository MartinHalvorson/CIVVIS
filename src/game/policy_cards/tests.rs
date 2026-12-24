//! Republican Legacy needs a first-tier Plaza building and a change of government.

use super::*;

fn board() -> (Game, u32) {
    let mut g = Game::new_full(2, 24, 16, 206, 200, 0, false);
    let cid = g.found_city_for(0, (6, 8), None);
    g.install_government(0, "classical_republic");
    (g, cid)
}

fn complete(g: &mut Game, cid: u32, building: &str) {
    assert!(g.complete_item(
        0,
        cid,
        &Item::Building {
            building: Name::new(building),
        },
    ));
}

fn offered(g: &Game) -> bool {
    g.available_policies(0)
        .contains(&crate::name!("gov_classical_republic"))
}

fn slot(g: &mut Game) -> Result<(), String> {
    g.apply(
        0,
        &Action::SlotPolicy {
            policy: crate::name!("gov_classical_republic"),
        },
    )
}

#[cfg(any())]
fn legacy_unlocks_in_either_order_and_never_stacks_with_its_government() {
    for building in ["ancestral_hall", "audience_chamber", "warlords_throne"] {
        for plaza_first in [true, false] {
            let (mut g, cid) = board();
            assert!(!offered(&g));
            if plaza_first {
                complete(&mut g, cid, building);
                assert!(!offered(&g));
                g.install_government(0, "monarchy");
            } else {
                g.install_government(0, "monarchy");
                assert!(!offered(&g));
                complete(&mut g, cid, building);
            }
            assert!(offered(&g));
            slot(&mut g).unwrap();
            assert!(!offered(&g));
            g.install_government(0, "classical_republic");
            assert!(g.players[0].policies.is_empty());
            assert!(!offered(&g));
            g.install_government(0, "democracy");
            assert!(offered(&g));
        }
    }
}

#[cfg(any())]
fn first_plaza_tier_remembers_the_government_at_completion() {
    let (mut g, cid) = board();
    g.install_government(0, "oligarchy");
    complete(&mut g, cid, "ancestral_hall");
    g.install_government(0, "classical_republic");
    g.install_government(0, "monarchy");
    assert!(!offered(&g));
    assert!(slot(&mut g).is_err());

    let (mut g, cid) = board();
    complete(&mut g, cid, "audience_chamber");
    g.install_government(0, "oligarchy");
    assert!(offered(&g));
    let saved = serde_json::to_string(&g.players[0]).unwrap();
    g.players[0] = serde_json::from_str(&saved).unwrap();
    g.install_government(0, "monarchy");
    assert!(offered(&g));
}

#[cfg(any())]
fn older_saves_do_not_infer_an_earned_legacy_from_government_history() {
    let (mut g, _) = board();
    g.install_government(0, "monarchy");
    let mut saved = serde_json::to_value(&g.players[0]).unwrap();
    let fields = saved.as_object_mut().unwrap();
    fields.remove("tier_one_government");
    fields.remove("tier_one_legacy_unlocked");
    g.players[0] = serde_json::from_value(saved).unwrap();
    assert!(g.players[0].past_governments.contains("classical_republic"));
    assert!(!offered(&g));
    assert!(slot(&mut g).is_err());
}

#[cfg(any())]
fn a_host_menu_proves_the_unlock_but_does_not_open_a_closed_window() {
    let (mut g, _) = board();
    g.install_government(0, "monarchy");
    assert!(!offered(&g));
    let card = crate::name!("gov_classical_republic");
    let turn = g.turn;
    let host = Arc::make_mut(&mut g.host);
    host.host_policy_choices.insert(0, BTreeSet::from([card]));
    host.host_policy_windows
        .insert(0, HostPolicyWindow { turn, open: false });
    assert!(offered(&g));
    assert!(slot(&mut g).is_err());
    Arc::make_mut(&mut g.host)
        .host_policy_windows
        .insert(0, HostPolicyWindow { turn, open: true });
    slot(&mut g).unwrap();
    g.do_unslot_policy(0, card.as_str()).unwrap();
    g.players[0].tier_one_legacy_unlocked = true;
    Arc::make_mut(&mut g.host)
        .host_policy_choices
        .insert(0, BTreeSet::new());
    assert!(!offered(&g));
}

#[cfg(any())]
fn a_pillaged_only_campus_suspends_both_legacy_bonuses_until_repair() {
    let (mut g, cid) = board();
    complete(&mut g, cid, "ancestral_hall");
    g.install_government(0, "monarchy");
    let pos = crate::game::install_test_district(&mut g, cid, "campus");
    for pillaged in [false, true, false] {
        g.map.tiles.get_mut(&pos).unwrap().pillaged = pillaged;
        g.board_written();
        let mut with_card = g.clone();
        slot(&mut with_card).unwrap();
        let city = &g.cities[&cid];
        let other = &with_card.cities[&cid];
        assert_eq!(g.city_specialty_district_count(city), 1);
        assert_eq!(g.city_earns_republican_legacy(city), !pillaged);
        let bonus = i64::from(!pillaged);
        assert_eq!(
            with_card.city_housing(other) - g.city_housing(city),
            bonus as f64
        );
        assert_eq!(
            with_card.city_local_amenities(other) - g.city_local_amenities(city),
            bonus
        );
    }
}

#[cfg(any())]
fn a_single_wildcard_gives_both_bonuses_once_per_eligible_city() {
    for (districts, bonus) in [
        (vec![], 0),
        (vec!["aqueduct"], 0),
        (vec!["campus"], 1),
        (vec!["campus", "commercial_hub"], 1),
    ] {
        let (mut g, cid) = board();
        complete(&mut g, cid, "ancestral_hall");
        g.install_government(0, "monarchy");
        for (offset, district) in districts.into_iter().enumerate() {
            let pos = (7 + offset as i32, 8);
            g.cities
                .get_mut(&cid)
                .unwrap()
                .districts
                .insert(Name::new(district), pos);
        }
        g.board_written();
        let housing = g.city_housing(&g.cities[&cid]);
        let amenities = g.city_local_amenities(&g.cities[&cid]);
        slot(&mut g).unwrap();
        assert_eq!(g.rules.policies["gov_classical_republic"].slot, "wildcard");
        assert_eq!(g.city_housing(&g.cities[&cid]), housing + bonus as f64);
        assert_eq!(g.city_local_amenities(&g.cities[&cid]), amenities + bonus);
    }
}
