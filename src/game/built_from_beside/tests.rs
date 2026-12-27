use super::*;

/// Grassland with one city of ours, one peak beside it, and one peak five
/// tiles off on neutral ground.
fn board() -> (Game, Pos, Pos, Pos) {
    let mut g = Game::new_full(2, 40, 24, 9_831, 300, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    g.barb_naval_camps.clear();
    g.map.clear_rivers();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
        tile.hills = false;
    }
    let home = (8, 10);
    g.found_city_for(0, home, None);
    let (near, far) = ((9, 10), (13, 10));
    for peak in [near, far] {
        g.map.tiles.get_mut(&peak).unwrap().terrain = crate::name!("mountain");
    }
    g.players[0].explored.extend(g.map.tiles.keys().copied());
    g.current = 0;
    (g, home, near, far)
}

fn beside(unit: u32, improvement: &str, pos: Pos) -> Action {
    Action::ImproveBeside {
        unit,
        improvement: Name::new(improvement),
        pos,
    }
}

/// **The rule.** `BuildOnAdjacentPlot`: the Builder stands on the next tile,
/// and the Ski Resort goes up on the mountain.
#[cfg(any())]
fn a_ski_resort_is_built_from_the_tile_beside_its_mountain() {
    let (mut g, home, near, _) = board();
    let builder = g.spawn_test_unit("builder", 0, home);
    let resort = beside(builder, "ski_resort", near);
    assert!(!g.legal_actions(0).contains(&resort));
    assert!(g.apply(0, &resort).is_err(), "Professional Sports first");

    g.players[0]
        .civics
        .insert(crate::name!("professional_sports"));
    assert!(g.legal_actions(0).contains(&resort));
    assert!(
        !g.can_move(builder, near),
        "nobody walks onto the mountain itself"
    );
    let charges = g.units[&builder].charges;
    g.apply(0, &resort).unwrap();
    assert_eq!(
        g.map.tiles[&near].improvement,
        Some(crate::name!("ski_resort"))
    );
    let unit = &g.units[&builder];
    assert_eq!((unit.pos, unit.charges), (home, charges - 1));
    assert_eq!(unit.moves_left, 0.0, "building takes the whole move");
    assert!(g.improvements_beside(0, builder).is_empty());
}

#[cfg(any())]
fn a_peak_is_not_worked_from_afar_nor_a_farm_from_beside() {
    let (mut g, home, near, _) = board();
    g.players[0]
        .civics
        .insert(crate::name!("professional_sports"));
    let away = (6, 10);
    assert_eq!(g.wdist(away, near), 3);
    let builder = g.spawn_test_unit("builder", 0, away);
    assert!(g.apply(0, &beside(builder, "ski_resort", near)).is_err());

    let builder = g.spawn_test_unit("builder", 0, home);
    assert!(g.apply(0, &beside(builder, "farm", (7, 10))).is_err());
    let climbed = Action::Improve {
        unit: builder,
        improvement: crate::name!("ski_resort"),
    };
    assert!(g.apply(0, &climbed).is_err());
}

/// `CanBuildOutsideTerritory`, and only a Military Engineer builds it.
#[cfg(any())]
fn an_engineer_tunnels_a_neutral_mountain_from_beside_it() {
    let (mut g, _, _, far) = board();
    g.players[0].techs.insert(crate::name!("chemistry"));
    let ground = (12, 10);
    let builder = g.spawn_test_unit("builder", 0, ground);
    let engineer = g.spawn_test_unit("military_engineer", 0, ground);
    let legal = g.legal_actions(0);
    assert!(legal.contains(&beside(engineer, "mountain_tunnel", far)));
    assert!(!legal.contains(&beside(builder, "mountain_tunnel", far)));
    g.apply(0, &beside(engineer, "mountain_tunnel", far))
        .unwrap();
    assert_eq!(
        g.map.tiles[&far].improvement,
        Some(crate::name!("mountain_tunnel"))
    );
    assert_eq!(g.units[&engineer].pos, ground);
}

/// A peak with mountains all round it can be worked by nobody.
#[cfg(any())]
fn a_peak_inside_a_range_has_no_ground_to_work_from() {
    let (mut g, home, near, _) = board();
    let builder = g.spawn_test_unit("builder", 0, home);
    assert!(g.has_ground_to_work(near) && g.stands_to_work(builder, near));
    assert_eq!(g.ground_to_work(builder, near), Some(home));
    let walled = (9, 14);
    for pos in g.nbrs(walled).into_iter().chain([walled]) {
        g.map.tiles.get_mut(&pos).unwrap().terrain = crate::name!("mountain");
    }
    assert!(!g.has_ground_to_work(walled));
    assert_eq!(g.ground_to_work(builder, walled), None);
}

#[cfg(any())]
fn every_peak_improvement_and_no_other_is_built_from_beside() {
    let (g, ..) = board();
    for (name, spec) in &g.rules.improvements {
        assert_eq!(
            spec.build_on_adjacent_plot,
            matches!(
                name.as_str(),
                "ski_resort" | "mountain_tunnel" | "qhapaq_nan"
            ),
            "{name}"
        );
    }
}
