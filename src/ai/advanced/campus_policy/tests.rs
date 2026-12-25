use super::*;
use crate::game::HostPolicyWindow;

fn board(mountains: usize, incumbent: &str) -> (Game, u32, AdvancedAi) {
    let mut g = Game::new_full(2, 24, 16, 132_009, 250, 0, false);
    let unit = g
        .player_unit_ids(0)
        .into_iter()
        .find(|id| g.units[id].kind == "settler")
        .unwrap();
    g.apply(0, &Action::FoundCity { unit }).unwrap();
    let cid = g.player_city_ids(0)[0];
    let center = g.cities[&cid].pos;
    let site = g
        .wdisk(center, 2)
        .into_iter()
        .find(|p| g.wdist(*p, center) == 2 && g.nbrs(*p).len() == 6)
        .unwrap();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("plains");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
    }
    for p in g.nbrs(site).into_iter().take(mountains) {
        g.map.tiles.get_mut(&p).unwrap().terrain = crate::name!("mountain");
    }
    let campus = crate::name!("campus");
    let tile = g.map.tiles.get_mut(&site).unwrap();
    tile.owner_city = Some(cid);
    tile.district = Some(campus);
    let city = g.cities.get_mut(&cid).unwrap();
    if !city.owned_tiles.contains(&site) {
        city.owned_tiles.push(site);
    }
    city.districts.insert(campus, site);
    city.pop = 15;
    city.buildings.push(crate::name!("library"));
    g.players[0].government = Some("chiefdom".into());
    g.players[0]
        .civics
        .extend(["code_of_laws", "recorded_history", "the_enlightenment"].map(Name::new));
    g.players[0].policies = ["discipline", incumbent]
        .into_iter()
        .map(Name::new)
        .collect();
    Arc::make_mut(&mut g.host).host_policy_choices.insert(
        0,
        BTreeSet::from([
            crate::name!("rationalism"),
            crate::name!("natural_philosophy"),
        ]),
    );
    let turn = g.turn;
    g.host_policy_windows
        .insert(0, HostPolicyWindow { turn, open: true });
    g.board_written();
    (g, cid, AdvancedAi::targeting(VictoryTarget::Science))
}

fn review(g: &mut Game, ai: &AdvancedAi) {
    if let Some(review) = ai.host_campus_review(g, 0) {
        ai.finish_host_campus_review(g, 0, review);
    }
}

#[cfg(any())]
fn a_paying_library_can_still_lose_the_slot_to_adjacency() {
    let (mut g, cid, ai) = board(3, "rationalism");
    assert!(g.city_qualifies_for_rationalism(&g.cities[&cid]));
    let before = g.city_yields(cid);
    review(&mut g, &ai);
    assert_eq!(
        g.players[0].policies,
        BTreeSet::from([
            crate::name!("natural_philosophy"),
            crate::name!("discipline")
        ])
    );
    let after = g.city_yields(cid);
    assert!(after.science > before.science);
    assert_eq!(after.production, before.production);
    let decisions = g.log.len();
    review(&mut g, &ai);
    assert_eq!(g.log.len(), decisions);
}

#[cfg(any())]
fn leave_strong_buildings_and_existing_adjacency_alone() {
    for incumbent in ["rationalism", "natural_philosophy", "five_year_plan"] {
        let (mut g, cid, ai) = board(1, incumbent);
        g.cities
            .get_mut(&cid)
            .unwrap()
            .buildings
            .push(crate::name!("university"));
        if incumbent == "five_year_plan" {
            g.players[0].civics.insert(crate::name!("ideology"));
        }
        g.board_written();
        let before = g.players[0].policies.clone();
        review(&mut g, &ai);
        assert_eq!(g.players[0].policies, before);
    }
}

#[cfg(any())]
fn ignore_hypothetical_growth_and_buildings_in_the_planning_turn() {
    let (mut g, cid, ai) = board(2, "rationalism");
    g.cities.get_mut(&cid).unwrap().pop = 14;
    g.board_written();
    let proposal = ai.host_campus_review(&g, 0).unwrap();
    let city = g.cities.get_mut(&cid).unwrap();
    city.pop = 15;
    city.buildings.push(crate::name!("university"));
    g.board_written();
    assert!(ai.host_campus_review(&g, 0).is_none());
    ai.finish_host_campus_review(&mut g, 0, proposal);
    assert!(g.players[0]
        .policies
        .contains(&crate::name!("natural_philosophy")));
}

#[cfg(any())]
fn a_missing_power_delivery_cannot_cost_rationalism_the_slot() {
    let (mut g, cid, ai) = board(6, "rationalism");
    let city = g.cities.get_mut(&cid).unwrap();
    city.pop = 14;
    city.buildings
        .extend([crate::name!("university"), crate::name!("research_lab")]);
    g.board_written();
    assert!(!g.city_is_powered(&g.cities[&cid]));
    // At 6 base adjacency, half of 9 would lose to doubling, but half
    // of the fully powered 14 wins.
    assert!(ai.host_campus_review(&g, 0).is_none());
    assert!(!g.city_is_powered(&g.cities[&cid]));
    assert!(g.players[0].policies.contains(&crate::name!("rationalism")));
}

#[cfg(any())]
fn the_successor_can_take_the_slot_when_the_old_card_has_retired() {
    let (mut g, _, ai) = board(3, "rationalism");
    g.players[0].civics.insert(crate::name!("ideology"));
    Arc::make_mut(&mut g.host)
        .host_policy_choices
        .insert(0, BTreeSet::from([crate::name!("five_year_plan")]));
    review(&mut g, &ai);
    assert!(g.players[0]
        .policies
        .contains(&crate::name!("five_year_plan")));
}

#[cfg(any())]
fn keep_a_tie_both_cards_and_incomplete_decks() {
    for case in ["tie", "both", "empty"] {
        let (mut g, _, ai) = board(if case == "tie" { 1 } else { 3 }, "rationalism");
        if case != "tie" {
            g.players[0].government = Some("classical_republic".to_owned());
            g.players[0].policies.remove(&crate::name!("discipline"));
        }
        if case == "both" {
            g.players[0].policies.extend(
                ["natural_philosophy", "merchant_confederation", "liberalism"].map(Name::new),
            );
        }
        let before = g.log.len();
        review(&mut g, &ai);
        assert_eq!(g.log.len(), before, "{case}");
    }
}

#[cfg(any())]
fn require_the_live_offer_free_window_and_stable_government() {
    for case in [
        "absent",
        "locked",
        "expired",
        "transition",
        "blocked",
        "menu",
        "anarchy",
    ] {
        let (mut g, _, ai) = board(3, "rationalism");
        let before = g.log.len();
        let proposal = ai.host_campus_review(&g, 0).unwrap();
        match case {
            "absent" => {
                g.host_policy_windows.clear();
            }
            "locked" => g.host_policy_windows.get_mut(&0).unwrap().open = false,
            "expired" => g.turn += 1,
            "transition" => g.players[0].pending_government = Some("oligarchy".into()),
            "blocked" => {
                Arc::make_mut(&mut g.blocked_policies).insert(crate::name!("natural_philosophy"));
            }
            "menu" => {
                Arc::make_mut(&mut g.host)
                    .host_policy_choices
                    .get_mut(&0)
                    .unwrap()
                    .clear();
            }
            "anarchy" => g.players[0].anarchy_turns = 1,
            _ => unreachable!(),
        }
        ai.finish_host_campus_review(&mut g, 0, proposal);
        assert_eq!(g.log.len(), before, "{case}");
        assert!(g.players[0].policies.contains(&crate::name!("rationalism")));
    }
}
