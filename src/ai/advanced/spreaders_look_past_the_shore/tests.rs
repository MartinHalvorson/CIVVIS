use super::*;

/// How far the seat has seen around the start: open water in every direction.
const SEEN: i32 = 6;

/// LeapOfFaith's board in the middle of a crossing: it has seen water around
/// the start and nothing beyond it, holds a religion, and has met a rival none
/// of whose cities it knows. Returns the game, its Apostles and the start.
fn at_sea(apostles: usize, tech: bool) -> (Game, Vec<u32>, Pos) {
    let mut g = Game::new_full(2, 44, 26, 940_100, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.current = 0;
    g.turn = 82;
    g.edit_rules().enable_unknown_terrain();
    let start = crate::hex::offset_to_axial(22, 13);
    for pos in g.map.tiles.keys().copied().collect::<Vec<_>>() {
        let seen = g.wdist(pos, start) <= SEEN;
        let tile = g.map.tiles.get_mut(&pos).unwrap();
        tile.feature = None;
        tile.resource = None;
        tile.terrain = if seen {
            "ocean".into()
        } else {
            "unknown".into()
        };
    }
    g.grow_player_frontier(3);
    g.players[0].explored = g.wdisk(start, SEEN).into_iter().collect();
    g.players[0].religion = Some("Buddhism".into());
    g.players[0].met.insert(1);
    g.players[1].met.insert(0);
    std::sync::Arc::make_mut(&mut g.observed_public_empire_stats)
        .entry(1)
        .or_default()
        .city_count = Some(8);
    if tech {
        for tech in ["sailing", "shipbuilding", "cartography"] {
            g.players[0].techs.insert(Name::new(tech));
        }
    }
    let corps = g.wdisk(start, 1).into_iter().take(apostles);
    let corps = corps
        .collect::<Vec<_>>()
        .into_iter()
        .map(|pos| {
            let uid = g.spawn_test_unit("apostle", 0, pos);
            let unit = g.units.get_mut(&uid).unwrap();
            unit.religion = Some("Buddhism".into());
            unit.charges = 3;
            uid
        })
        .collect();
    (g, corps, start)
}

fn crusader() -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Religion);
    ai.enable_religion_seat_charts_the_rivals();
    ai
}

#[test]
fn an_apostle_at_sea_with_no_open_fog_makes_for_the_edge_of_the_water() {
    let (mut g, corps, start) = at_sea(1, true);
    let ai = crusader();
    let uid = corps[0];
    // What held the fleet: to a land unit, no unseen tile beyond water is open.
    let mut unseen = g.map.tiles.values().filter(|tile| g.rules.is_unknown(tile));
    assert!(unseen.all(|tile| !g.unit_can_traverse(uid, tile.pos)));

    let goal = ai
        .religion_seat_charting_goal(&g, 0, uid, "Buddhism", true)
        .expect("the edge of the known water");
    assert_eq!(g.wdist(start, goal), SEEN + 1);
    assert!(g.rules.is_unknown(&g.map.tiles[&goal]));
    assert_eq!(ai.charting_stop_range(&g, uid, goal), 1);

    let before = g.wdist(g.units[&uid].pos, goal);
    assert!(ai.religion_seat_spreader_charts(&mut g, 0, uid, "Buddhism", true));
    assert!(g.wdist(g.units[&uid].pos, goal) < before, "it sails there");
    // On the next step it holds its course.
    assert_eq!(
        ai.religion_seat_charting_goal(&g, 0, uid, "Buddhism", true),
        Some(goal)
    );
}

#[test]
fn the_corps_fans_out() {
    let (g, corps, _) = at_sea(3, true);
    let ai = crusader();
    let goals: Vec<Pos> = corps
        .iter()
        .map(|uid| {
            ai.religion_seat_charting_goal(&g, 0, *uid, "Buddhism", true)
                .expect("a goal for each")
        })
        .collect();
    for (index, goal) in goals.iter().enumerate() {
        for other in &goals[..index] {
            assert!(g.wdist(*goal, *other) >= FAN_OUT, "{goals:?}");
        }
    }
}

#[test]
fn before_it_can_embark_it_stays_ashore() {
    let (g, corps, _) = at_sea(1, false);
    let ai = crusader();
    assert_eq!(
        ai.religion_seat_charting_goal(&g, 0, corps[0], "Buddhism", true),
        None
    );
}
