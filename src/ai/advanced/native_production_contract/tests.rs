use super::*;
use crate::game::{HostMenuEntry, ObservedPublicEmpireStats};
use std::sync::Arc;

fn board() -> Game {
    let mut g = Game::new_full(
        2,
        24,
        16,
        crate::rng::fixture_seed("FIRSTPADFORGE", 47_121),
        250,
        0,
        false,
    );
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| g.units[uid].kind == "settler")
        .unwrap();
    g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let capital = g.player_city_ids(0)[0];
    let center = g.cities[&capital].pos;
    for (dq, dr) in [(5, 0), (-5, 0), (0, 5), (0, -5), (5, -5), (-5, 5)] {
        if g.player_city_ids(0).len() == 3 {
            break;
        }
        let pos = (center.0 + dq, center.1 + dr);
        if g.map.tiles.get(&pos).is_some_and(|tile| {
            tile.owner_city.is_none() && !g.rules.is_water(tile) && g.rules.is_passable(tile)
        }) {
            g.place_city(0, pos, None);
        }
    }
    assert_eq!(g.player_city_ids(0).len(), 3);
    g.players[0].techs.insert(crate::name!("rocketry"));
    for cid in g.player_city_ids(0) {
        let city = g.cities.get_mut(&cid).unwrap();
        city.pop = if cid == capital { 12 } else { 1 };
        city.queue.clear();
    }
    g
}

#[cfg(any())]
fn untreated_native_bridge_has_no_extra_production_contract() {
    assert!(AdvancedAi::new()
        .native_first_pad_allowed_cities(&board(), 0)
        .is_none());
}

#[cfg(any())]
fn first_pad_selection_applies_only_to_the_current_board() {
    let mut g = board();
    let mut ai = AdvancedAi::new();
    ai.enable_first_pad_in_the_forge();
    let cities = g.player_city_ids(0);
    let all = cities
        .iter()
        .copied()
        .collect::<std::collections::BTreeSet<_>>();
    let producers = ai.native_first_pad_allowed_cities(&g, 0).unwrap();
    assert!(!producers.is_empty() && producers.len() < all.len());

    for unlocked in [false, true] {
        if unlocked {
            g.players[0].techs.insert(crate::name!("rocketry"));
        } else {
            g.players[0].techs.remove(&crate::name!("rocketry"));
        }
        let allowed = ai.native_first_pad_allowed_cities(&g, 0).unwrap();
        assert_eq!(&allowed, if unlocked { &producers } else { &all });
        for &city in &cities {
            assert_eq!(
                allowed.contains(&city),
                ai.base.first_pad_city_allowed(&g, 0, city)
            );
        }
    }
}

#[cfg(any())]
fn a_discarded_planned_pad_cannot_relax_the_observed_producer_floor() {
    let observed = board();
    let mut ai = AdvancedAi::new();
    ai.enable_first_pad_in_the_forge();
    let allowed = ai.native_first_pad_allowed_cities(&observed, 0).unwrap();
    let placing: Vec<_> = observed
        .player_city_ids(0)
        .into_iter()
        .filter(|cid| {
            observed
                .district_sites(*cid, crate::name!("spaceport"))
                .into_iter()
                .any(|pos| {
                    observed.can_produce(
                        0,
                        *cid,
                        &Item::District {
                            district: crate::name!("spaceport"),
                            pos,
                        },
                    )
                })
        })
        .collect();
    let weak = *placing.iter().find(|cid| !allowed.contains(cid)).unwrap();
    let forge = *placing
        .iter()
        .filter(|cid| allowed.contains(cid))
        .max_by(|a, b| {
            observed
                .city_yields(**a)
                .production
                .total_cmp(&observed.city_yields(**b).production)
        })
        .unwrap();
    let pos = observed
        .district_sites(forge, crate::name!("spaceport"))
        .into_iter()
        .find(|pos| {
            observed.can_produce(
                0,
                forge,
                &Item::District {
                    district: crate::name!("spaceport"),
                    pos: *pos,
                },
            )
        })
        .unwrap();
    let mut planned = observed.clone();
    planned
        .apply(
            0,
            &Action::Produce {
                city: forge,
                item: Item::District {
                    district: crate::name!("spaceport"),
                    pos,
                },
            },
        )
        .unwrap();
    planned
        .apply(
            0,
            &Action::Produce {
                city: forge,
                item: Item::Unit {
                    unit: crate::name!("builder"),
                },
            },
        )
        .unwrap();
    assert!(
        ai.native_first_pad_allowed_cities(&planned, 0)
            .unwrap()
            .contains(&weak),
        "the speculative foundation explains the old planner's relaxed floor"
    );
    assert!(!allowed.contains(&weak));
    assert_eq!(
        ai.native_first_pad_allowed_cities(&observed, 0).unwrap(),
        allowed,
        "native eligibility must still come from the unmutated observation"
    );
}

fn quoted_race() -> (Game, AdvancedAi, u32, u32, Item) {
    let mut g = board();
    g.record_contact(0, 1);
    g.players[1]
        .science_projects
        .insert("exoplanet_expedition".into());
    Arc::make_mut(&mut g.observed_public_empire_stats).insert(
        1,
        ObservedPublicEmpireStats {
            science_victory_points: Some(10.0),
            science_victory_points_needed: Some(25.0),
            science_victory_points_per_turn: Some(3.0),
            ..Default::default()
        },
    );
    let cities: Vec<_> = g
        .player_city_ids(0)
        .into_iter()
        .filter_map(|cid| {
            let pad = crate::name!("spaceport");
            g.district_sites(cid, pad)
                .into_iter()
                .map(|pos| Item::District { district: pad, pos })
                .find(|item| g.can_produce(0, cid, item))
                .map(|item| (cid, item))
        })
        .collect();
    let (slow, pad) = cities[0].clone();
    let fast = cities[1].0;
    let options = Arc::make_mut(&mut g.host_buildable);
    for (cid, turns) in [(slow, 20.0), (fast, 16.0)] {
        let menu = options.entry(cid).or_default();
        menu.insert(
            SPACEPORT_MENU_KEY.to_string(),
            HostMenuEntry {
                cost: Some(900.0),
                turns: Some(turns),
            },
        );
        menu.insert(
            "unit:builder".to_string(),
            HostMenuEntry {
                cost: Some(65.0),
                turns: Some(3.0),
            },
        );
    }
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_first_pad_in_the_forge();
    (g, ai, slow, fast, pad)
}

#[cfg(any())]
fn a_native_pad_past_the_slowest_flight_releases_only_its_planning_slot() {
    let (g, ai, slow, fast, pad) = quoted_race();
    let (deadline, late) = ai.native_first_pad_past_flight(&g, 0).unwrap();
    assert_eq!(deadline, 15.0, "laser acceleration may be lost");
    assert_eq!(late, [(slow, 20.0)].into());
    assert!(g.can_produce(0, slow, &pad));
    let mut planned = g.clone();
    ai.native_plan_skips_late_first_pads(&mut planned, deadline, &late);
    assert!(!planned.can_produce(0, slow, &pad));
    assert!(planned.can_produce(
        0,
        slow,
        &Item::Unit {
            unit: crate::name!("builder")
        }
    ));
    assert!(
        g.can_produce(0, slow, &pad),
        "real host evidence stays untouched"
    );
    assert!(!planned.blocked_production.contains_key(&fast));
}

#[cfg(any())]
fn missing_quotes_or_clocks_and_paid_or_placed_work_keep_their_turn() {
    let (g, ai, slow, _, pad) = quoted_race();
    let mut missing = g.clone();
    Arc::make_mut(&mut missing.host_buildable)
        .get_mut(&slow)
        .unwrap()
        .get_mut(SPACEPORT_MENU_KEY)
        .unwrap()
        .turns = None;
    assert!(ai.native_first_pad_past_flight(&missing, 0).is_none());
    let mut unknown = g.clone();
    Arc::make_mut(&mut unknown.observed_public_empire_stats)
        .get_mut(&1)
        .unwrap()
        .science_victory_points_needed = None;
    assert!(ai.native_first_pad_past_flight(&unknown, 0).is_none());
    let mut paid = g.clone();
    Arc::make_mut(&mut paid.host_saved_work)
        .entry(slow)
        .or_default()
        .insert(SPACEPORT_MENU_KEY.to_string(), 70.0);
    assert!(ai.native_first_pad_past_flight(&paid, 0).is_none());
    let mut placed = g.clone();
    placed
        .apply(
            0,
            &Action::Produce {
                city: slow,
                item: pad,
            },
        )
        .unwrap();
    assert!(ai.native_first_pad_past_flight(&placed, 0).is_none());
}

#[cfg(any())]
fn another_lane_or_unarmed_controller_does_not_mask_native_build_choices() {
    let (g, mut ai, _, _, _) = quoted_race();
    ai.victory_target = Some(VictoryTarget::Culture);
    assert!(ai.native_first_pad_past_flight(&g, 0).is_none());
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    assert!(ai.native_first_pad_past_flight(&g, 0).is_none());
    ai.enable_first_pad_in_the_forge();
    let mut after_launch = g.clone();
    after_launch.players[0]
        .science_projects
        .insert("launch_earth_satellite".into());
    assert!(ai.native_first_pad_past_flight(&after_launch, 0).is_none());
}
