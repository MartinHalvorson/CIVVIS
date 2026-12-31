use std::collections::BTreeSet;

use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;

/// Three majors at peace, seat 0 ours. Seat 1 leads the space race from a
/// second city with a Spaceport we have seen; seat 2 races too, and our Spy
/// stands in its capital.
fn board() -> (Game, u32, u32, u32, Pos) {
    let mut g = Game::new_full(3, 30, 20, 79_208, 250, 0, false);
    for pid in 0..3 {
        let settler = g
            .player_unit_ids(pid)
            .into_iter()
            .find(|uid| g.units[uid].kind == "settler")
            .expect("each fixture major begins with a Settler");
        let position = g.units[&settler].pos;
        g.found_city_for(pid, position, None);
        for uid in g.player_unit_ids(pid) {
            g.remove_unit(uid);
        }
    }
    let capital = g.player_city_ids(1)[0];
    let centre = g.cities[&capital].pos;
    let site = g
        .map
        .tiles
        .keys()
        .copied()
        .filter(|pos| {
            let tile = &g.map.tiles[pos];
            tile.owner_city.is_none()
                && !g.rules.is_water(tile)
                && g.cities.values().all(|city| g.wdist(city.pos, *pos) >= 5)
        })
        .min_by_key(|pos| (g.wdist(centre, *pos), *pos))
        .expect("the fixture map has room for a second city");
    let pad_city = g.found_city_for(1, site, None);
    g.current = 0;
    g.turn = 150;
    g.at_war.clear();
    g.record_contact(0, 1);
    g.record_contact(0, 2);
    let pad = g
        .wdisk(site, 1)
        .into_iter()
        .find(|pos| {
            *pos != site
                && g.map
                    .get(*pos)
                    .is_some_and(|tile| tile.district.is_none() && !g.rules.is_water(tile))
        })
        .expect("the fixture city has a free land neighbour");
    let tile = g.map.tiles.get_mut(&pad).unwrap();
    tile.owner_city = Some(pad_city);
    tile.district = Some(crate::name!("spaceport"));
    tile.pillaged = false;
    tile.improvement = None;
    g.cities
        .get_mut(&pad_city)
        .unwrap()
        .districts
        .insert(crate::name!("spaceport"), pad);
    g.players[0].explored.insert(pad);
    g.players[1]
        .science_projects
        .insert("launch_earth_satellite".to_string());
    let racer_city = g.player_city_ids(2)[0];
    let spy = g.next_id;
    g.next_id += 1;
    g.spies.insert(
        spy,
        crate::game::Spy {
            id: spy,
            owner: 0,
            level: 0,
            promotions: BTreeSet::new(),
            city: Some(racer_city),
            ready_turn: g.turn,
            mission: None,
            sources_city: Some(racer_city),
            sources_until: g.turn + 20,
            captured_by: None,
        },
    );
    (g, spy, pad_city, racer_city, pad)
}

fn post(ai: &AdvancedAi, g: &Game, spy: u32, here: u32, legal: &[Action]) -> Option<u32> {
    ai.spy_masses_on_the_leader(g, spy, Some(here), Some(1), &BTreeSet::from([1, 2]), legal)
}

fn on() -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_spies_mass_on_the_leading_racer();
    ai
}

#[test]
fn the_gene_is_opt_in() {
    opt_in_off_in_both_controllers("spies-mass-on-the-leading-racer", |ai| {
        ai.spies_mass_on_the_leading_racer
    });
}

#[test]
fn a_spy_at_another_racer_leaves_for_the_leaders_free_pad() {
    let (g, spy, pad_city, here, _) = board();
    let legal = [Action::AssignSpy {
        spy,
        city: pad_city,
    }];
    assert_eq!(post(&on(), &g, spy, here, &legal), Some(pad_city));
    let off = AdvancedAi::targeting(VictoryTarget::Science);
    assert_eq!(post(&off, &g, spy, here, &legal), None, "off: it stays");
}

#[test]
fn it_waits_for_the_leaders_first_project() {
    let (mut g, spy, pad_city, here, _) = board();
    g.players[1].science_projects.clear();
    let legal = [Action::AssignSpy {
        spy,
        city: pad_city,
    }];
    assert_eq!(post(&on(), &g, spy, here, &legal), None);
}

#[test]
fn no_free_seen_standing_pad_keeps_it_where_it_is() {
    let (mut g, spy, pad_city, here, pad) = board();
    let legal = [Action::AssignSpy {
        spy,
        city: pad_city,
    }];
    g.map.tiles.get_mut(&pad).unwrap().pillaged = true;
    assert_eq!(post(&on(), &g, spy, here, &legal), None, "a pillaged pad");
    g.map.tiles.get_mut(&pad).unwrap().pillaged = false;
    g.players[0].explored.remove(&pad);
    assert_eq!(post(&on(), &g, spy, here, &legal), None, "an unseen pad");
    g.players[0].explored.insert(pad);
    assert_eq!(
        post(&on(), &g, spy, here, &[]),
        None,
        "the host refuses the post"
    );
}

#[test]
fn a_spy_in_the_leaders_city_or_a_bystanders_stays() {
    let (g, spy, pad_city, here, _) = board();
    let legal = [Action::AssignSpy {
        spy,
        city: pad_city,
    }];
    let ai = on();
    assert_eq!(
        ai.spy_masses_on_the_leader(&g, spy, Some(here), Some(1), &BTreeSet::from([1]), &legal),
        None,
        "seat 2 is no racer"
    );
    let leader_capital = g.player_city_ids(1)[0];
    assert_eq!(
        post(&ai, &g, spy, leader_capital, &legal),
        None,
        "already the leader's"
    );
}

#[test]
fn large_nobarb_planning_auto_arms_massing_on_the_leading_racer() {
    let mut g = Game::new_full(8, 84, 54, 79_215, 250, 0, false);
    g.barb_pid = None;
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
    }
    for pid in 0..8 {
        for uid in g.player_unit_ids(pid) {
            g.remove_unit(uid);
        }
    }
    g.found_city_for(0, (8, 22), None);
    let pad_city = g.found_city_for(1, (16, 22), None);
    let racer_city = g.found_city_for(2, (24, 22), None);
    for pid in 3..8 {
        g.found_city_for(pid, (24 + ((pid - 2) as i32) * 7, 22), None);
    }
    g.current = 0;
    g.turn = 150;
    g.at_war.clear();
    g.record_contact(0, 1);
    g.record_contact(0, 2);
    let site = g.cities[&pad_city].pos;
    let pad = g
        .wdisk(site, 1)
        .into_iter()
        .find(|pos| {
            *pos != site
                && g.map
                    .get(*pos)
                    .is_some_and(|tile| tile.district.is_none() && !g.rules.is_water(tile))
        })
        .expect("land tile for spaceport");
    {
        let tile = g.map.tiles.get_mut(&pad).unwrap();
        tile.owner_city = Some(pad_city);
        tile.district = Some(crate::name!("spaceport"));
        tile.pillaged = false;
        tile.improvement = None;
    }
    g.cities
        .get_mut(&pad_city)
        .unwrap()
        .districts
        .insert(crate::name!("spaceport"), pad);
    g.players[0].explored.insert(pad);
    g.players[1]
        .science_projects
        .insert("launch_earth_satellite".to_string());
    let spy = g.next_id;
    g.next_id += 1;
    g.spies.insert(
        spy,
        crate::game::Spy {
            id: spy,
            owner: 0,
            level: 0,
            promotions: BTreeSet::new(),
            city: Some(racer_city),
            ready_turn: g.turn,
            mission: None,
            sources_city: Some(racer_city),
            sources_until: g.turn + 20,
            captured_by: None,
        },
    );
    let legal = [Action::AssignSpy {
        spy,
        city: pad_city,
    }];

    let planning = AdvancedAi::targeting(VictoryTarget::Science);
    assert!(!planning.spies_mass_on_the_leading_racer);
    assert_eq!(
        post(&planning, &g, spy, racer_city, &legal),
        Some(pad_city),
        "large No-Barbarians planning seat masses Spies onto the leading racer's free pad"
    );

    let mut barb = g.clone();
    barb.barb_pid = Some(8);
    assert_eq!(
        post(&planning, &barb, spy, racer_city, &legal),
        None,
        "Barbarian-active boards stay unchanged without opt-in"
    );

    let mut frozen = AdvancedAi::targeting(VictoryTarget::Science);
    frozen.set_rival_rules_frozen();
    assert_eq!(
        post(&frozen, &g, spy, racer_city, &legal),
        None,
        "frozen controllers stay unchanged"
    );
}

#[test]
fn spy_rotates_off_leaders_pillaged_pad_and_recalls_from_bystander_after_mars() {
    let (mut g, spy, pad_city, bystander_city, _) = board();
    let leader_capital = g.player_city_ids(1)[0];
    let cap_pos = g.cities[&leader_capital].pos;
    let first_pad = g
        .wdisk(cap_pos, 1)
        .into_iter()
        .find(|pos| {
            *pos != cap_pos
                && g.map
                    .get(*pos)
                    .is_some_and(|tile| tile.district.is_none() && !g.rules.is_water(tile))
        })
        .expect("free land tile beside leader capital");
    {
        let tile = g.map.tiles.get_mut(&first_pad).unwrap();
        tile.owner_city = Some(leader_capital);
        tile.district = Some(crate::name!("spaceport"));
        tile.pillaged = true;
        tile.improvement = None;
    }
    g.cities
        .get_mut(&leader_capital)
        .unwrap()
        .districts
        .insert(crate::name!("spaceport"), first_pad);
    g.players[0].explored.insert(first_pad);
    g.spies.get_mut(&spy).unwrap().city = Some(leader_capital);

    let legal = [Action::AssignSpy {
        spy,
        city: pad_city,
    }];
    let ai = on();
    assert_eq!(
        post(&ai, &g, spy, leader_capital, &legal),
        Some(pad_city),
        "Spy on leader's already-pillaged Spaceport rotates to leader's active second pad"
    );

    let mut frozen = on();
    frozen.set_rival_rules_frozen();
    assert_eq!(
        post(&frozen, &g, spy, leader_capital, &legal),
        None,
        "frozen controller preserves pre-rotation parity"
    );

    // Bystander recall once Mars lands (only seat 1 in racers, spy in seat 2's city).
    g.spies.get_mut(&spy).unwrap().city = Some(bystander_city);
    assert_eq!(
        ai.spy_masses_on_the_leader(
            &g,
            spy,
            Some(bystander_city),
            Some(1),
            &BTreeSet::from([1]),
            &legal
        ),
        None,
        "before Mars, bystander Spy stays put"
    );
    g.players[1]
        .science_projects
        .insert("launch_mars_colony".to_string());
    assert_eq!(
        ai.spy_masses_on_the_leader(
            &g,
            spy,
            Some(bystander_city),
            Some(1),
            &BTreeSet::from([1]),
            &legal
        ),
        Some(pad_city),
        "once Mars lands, bystander Spy recalls onto leader's unpillaged Spaceport"
    );
    assert_eq!(
        frozen.spy_masses_on_the_leader(
            &g,
            spy,
            Some(bystander_city),
            Some(1),
            &BTreeSet::from([1]),
            &legal
        ),
        None,
        "frozen controller preserves bystander parity"
    );
}
