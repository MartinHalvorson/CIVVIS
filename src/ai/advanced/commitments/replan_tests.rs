use super::tests::{aim, conquest_fixture};
use super::*;

fn present_siege() -> (Game, AdvancedAi, u32) {
    let (mut g, target) = conquest_fixture();
    g.turn = 50;
    let at = g.cities[&target].pos;
    let beside = g
        .wdisk(at, 1)
        .into_iter()
        .find(|pos| {
            *pos != at && !g.rules.is_water(&g.map.tiles[pos]) && g.units_at(*pos).is_empty()
        })
        .unwrap();
    g.spawn_test_unit("warrior", 0, beside);
    let mut ai = AdvancedAi::new();
    aim(&mut ai, &g, target);
    ai.reconcile_commitments(&mut g, 0);
    (g, ai, target)
}

#[cfg(any())]
fn observation_replans_do_not_age_a_siege_three_times_per_turn() {
    let (mut g, mut ai, target) = present_siege();
    for turn in 51..=54 {
        g.turn = turn;
        for _ in 0..=crate::ai::player::REPLAN_FRAMES {
            ai.reconcile_commitments(&mut g, 0);
        }
    }
    let c = ai
        .commitments
        .open_for(Kind::Capture, Owner::Empire)
        .unwrap();
    assert_eq!(
        c.turns_open, 4,
        "four game turns elapsed, regardless of planning frames"
    );
    assert_eq!(c.stalled_streak, 2);
    assert!(!ai.capture_stood_down.contains_key(&target));
    assert_eq!(ai.commitments.census.capture.open_turns, 4);
}

#[cfg(any())]
fn same_turn_replans_cannot_exhaust_a_missing_armys_patience() {
    let (mut g, target) = conquest_fixture();
    let mut ai = AdvancedAi::new();
    ai.enable_capture_go_or_stand_down();
    aim(&mut ai, &g, target);
    for _ in 0..=CAPTURE_GO_TURNS {
        ai.reconcile_commitments(&mut g, 0);
    }
    assert!(!ai.capture_stood_down.contains_key(&target));
    for _ in 0..CAPTURE_GO_TURNS {
        g.turn += 1;
        ai.reconcile_commitments(&mut g, 0);
    }
    assert!(
        ai.capture_stood_down.contains_key(&target),
        "real forgotten turns still exhaust patience"
    );
}

#[cfg(any())]
fn a_replan_still_observes_damage_and_capture_in_the_same_turn() {
    let (mut g, mut ai, target) = present_siege();
    g.turn = 54;
    ai.reconcile_commitments(&mut g, 0);
    let before = ai
        .commitments
        .open_for(Kind::Capture, Owner::Empire)
        .unwrap()
        .clone();
    g.cities.get_mut(&target).unwrap().hp -= 40;
    ai.reconcile_commitments(&mut g, 0);
    let after = ai
        .commitments
        .open_for(Kind::Capture, Owner::Empire)
        .unwrap();
    assert_eq!(after.best, before.best - 40);
    assert_eq!(after.stalled_streak, 0);
    assert_eq!(after.turns_open, before.turns_open);
    g.cities.get_mut(&target).unwrap().owner = 0;
    ai.reconcile_commitments(&mut g, 0);
    assert!(ai
        .commitments
        .open_for(Kind::Capture, Owner::Empire)
        .is_none());
    assert_eq!(ai.commitments.census.capture.completed, 1);
}

/// A later frame of the same turn rebuilds the board, so a Settler and a
/// Builder that have walked read as unacted with the movement they have left.
/// When that cannot pay the next tile they keep their destinations: the tile
/// is closed for the rest of this turn, not off their road.
#[cfg(any())]
fn an_owner_short_of_movement_on_a_later_frame_keeps_its_destination() {
    let (mut g, _) = conquest_fixture();
    // The road is judged here, not a raider's reach.
    g.at_war.clear();
    let home = g.cities[&g.player_city_ids(0)[0]].pos;
    let open = |g: &Game, pos: Pos| {
        let tile = &g.map.tiles[&pos];
        !g.rules.is_water(tile) && g.rules.is_passable(tile) && g.units_at(pos).is_empty()
    };
    let start = g
        .wdisk(home, 2)
        .into_iter()
        .filter(|pos| *pos != home && open(&g, *pos))
        .min()
        .expect("open land beside the capital");
    for (kind, unit) in [(Kind::Settle, "settler"), (Kind::Improve, "builder")] {
        let mut g = g.clone();
        let uid = g.spawn_test_unit(unit, 0, start);
        let (site, next) = g
            .wdisk(start, 6)
            .into_iter()
            .filter(|pos| g.wdist(*pos, start) >= 3 && open(&g, *pos))
            .filter_map(|pos| Some((pos, g.route_step(uid, pos, 0)?)))
            .find(|(_, next)| open(&g, *next))
            .expect("a site with an open road");
        g.map.tiles.get_mut(&next).unwrap().feature = Some(crate::name!("forest"));
        let mut ai = AdvancedAi::new();
        ai.enable_commitment_owner_acts();
        match kind {
            Kind::Settle => ai.settler_targets.insert(uid, site),
            _ => ai.builder_targets.insert(uid, site),
        };
        let kept = |ai: &AdvancedAi| match kind {
            Kind::Settle => ai.settler_targets.get(&uid) == Some(&site),
            _ => ai.builder_targets.get(&uid) == Some(&site),
        };
        std::sync::Arc::make_mut(&mut g.host_unit_facts).insert(
            uid,
            crate::game::HostUnitFacts {
                max_moves: Some(2.0),
                ..Default::default()
            },
        );
        g.units.get_mut(&uid).unwrap().moves_left = 0.5;
        assert_eq!(
            g.route_step(uid, site, 0).map(|step| g.can_move(uid, step)),
            Some(false)
        );
        ai.commitment_owners_act(&mut g, 0);
        assert!(kept(&ai), "{unit}: the destination stands");
        assert!(!ai.settler_site_is_dead(uid, site));
        assert!(!ai.builder_avoid.contains_key(&uid));
        assert_eq!(g.units[&uid].pos, start);

        // The next turn's first frame gives it a full move, and it walks.
        g.units.get_mut(&uid).unwrap().moves_left = 2.0;
        ai.commitment_owners_act(&mut g, 0);
        assert!(kept(&ai), "{unit}: and still stands");
        assert_ne!(g.units[&uid].pos, start, "{unit}: it walks on");
    }
}
