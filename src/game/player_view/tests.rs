use super::*;

/// A live decision plans on the mean blow (`mirror::native_base_game`), and a
/// simulated seat has to weigh an attack as a live one does. The world it
/// plays in keeps its dice.
#[test]
fn a_decision_view_lands_every_blow_at_its_mean_and_the_world_still_rolls() {
    let mut game = Game::new_full(2, 20, 14, 5, 250, 0, false);
    let blows = |rng: &mut Rng| -> BTreeSet<i32> {
        (0..200)
            .map(|_| {
                crate::game::damage(40.0, 40.0, &crate::rules::Rules::shared().parameters, rng)
            })
            .collect()
    };
    for turn in [1, 30] {
        game.turn = turn;
        for pid in [0, 1] {
            let mut view = game.player_decision_view(pid);
            let mean = crate::game::BLOW_MEAN.round() as i32;
            assert_eq!(blows(&mut view.rng), BTreeSet::from([mean]));
        }
    }
    assert_eq!(blows(&mut game.rng), (24..=35).collect());
}

#[test]
fn tile_memory_walk_matches_direct_reads_with_gaps_repeats_and_a_second_pass() {
    let positions: Vec<Pos> = (-7..=8)
        .flat_map(|q| (-4..=5).map(move |r| (q, r)))
        .collect();
    for step in [1, 3, 19, 200] {
        let memory: BTreeMap<_, _> = positions
            .iter()
            .copied()
            .enumerate()
            .filter(|(i, _)| (i + 1) % step == 0)
            .map(|(i, pos)| (pos, i))
            .collect();
        let mut read = tile_memory_reader(&memory);
        for pos in positions
            .iter()
            .step_by(2)
            .chain(positions.iter().rev().step_by(3))
            .chain(&positions)
            .chain([&(99, 99)])
            .chain(&positions)
        {
            assert_eq!(read(pos), memory.get(pos));
            assert_eq!(read(pos), memory.get(pos));
        }
    }
}

#[test]
fn remembered_terrain_uses_the_latest_sighting_and_the_later_viewer_on_ties() {
    let mut game = Game::new_full(2, 30, 20, 91_706, 120, 0, false);
    game.turn = 2;
    game.players[0].team = Some(7);
    game.players[1].team = Some(7);
    assert_eq!(game.visibility_viewers(0), BTreeSet::from([0, 1]));
    let hidden: Vec<_> = game
        .map
        .tiles
        .keys()
        .copied()
        .filter(|&pos| !game.player_can_see(0, pos))
        .take(4)
        .collect();
    assert_eq!(hidden.len(), 4);
    for player in [0, 1] {
        game.players[player].remembered_tiles.forget_all();
        for &pos in &hidden[..3] {
            let mut tile = Tile::new(pos);
            tile.terrain = if player == 0 {
                crate::name!("plains")
            } else {
                crate::name!("grassland")
            };
            let memory = RememberedTile {
                tile,
                owner: None,
                seen_turn: 1,
            };
            game.players[player]
                .remembered_tiles
                .remember(pos, memory, 1);
            game.players[player].explored.insert(pos);
        }
    }
    game.players[0].remembered_tiles.mark_seen(hidden[0], 2);
    game.players[1].remembered_tiles.mark_seen(hidden[1], 2);
    for pid in [0, 1] {
        let view = game.player_decision_view(pid);
        for (&pos, expected) in hidden
            .iter()
            .zip(["plains", "grassland", "grassland", "unknown"])
        {
            assert_eq!(view.map.tiles[&pos].terrain.as_str(), expected);
        }
    }
}

#[test]
fn decision_views_share_one_ruleset_until_the_ruleset_changes() {
    let mut game = Game::new_full(2, 30, 20, 918, 40, 0, false);
    let first = game.player_decision_view(0);
    let second = game.player_decision_view(1);
    assert!(first.rules.terrains.contains_key("unknown"));
    assert!(Arc::ptr_eq(&first.rules, &second.rules));

    // An in-place edit must not reach a view through the shared copy.
    let before = Arc::as_ptr(&game.rules);
    game.edit_rules();
    assert_ne!(
        Arc::as_ptr(&game.rules),
        before,
        "the cell holds a reference"
    );
    let edited = game.player_decision_view(0);
    assert!(edited.rules.terrains.contains_key("unknown"));
    assert!(!Arc::ptr_eq(&first.rules, &edited.rules));
}

#[test]
fn visible_rival_units_do_not_reveal_private_lifetime_or_training_records() {
    let mut game = Game::new_full(2, 30, 20, 918, 40, 0, false);
    let own = game.player_unit_ids(0)[0];
    let rival = game.player_unit_ids(1)[0];
    let pos = game.units[&own].pos;
    let unit = game.units.get_mut(&rival).unwrap();
    unit.pos = pos;
    unit.damage_dealt = 900;
    unit.production_cost = 700.0;
    unit.xp_bonus_pct = 75.0;
    unit.free_upkeep = true;
    unit.linked_to = Some(999_999);
    let view = game.player_decision_view(0);
    let observed = &view.units[&rival];
    assert_eq!(observed.damage_dealt, 0);
    assert_eq!(observed.production_cost, 0.0);
    assert_eq!(observed.xp_bonus_pct, 0.0);
    assert!(!observed.free_upkeep);
    assert!(observed.linked_to.is_none());
    assert_eq!(observed.hp, game.units[&rival].hp);
    assert_eq!(
        view.units[&own].production_cost,
        game.units[&own].production_cost
    );
}

#[test]
fn every_major_gets_only_own_and_visible_units() {
    let game = Game::new_full(6, 40, 28, 91, 40, 0, false);
    for pid in 0..6 {
        let view = game.player_decision_view(pid);
        assert_eq!(view.player_unit_ids(pid), game.player_unit_ids(pid));
        for unit in view.units.values().filter(|u| u.owner != pid) {
            assert!(game.player_can_see(pid, unit.pos));
            assert!(game.unit_visible_to(unit.id, pid));
        }
        assert!(view.log.is_empty());
        for tile in view.map.tiles.values() {
            if !game.player_can_see(pid, tile.pos)
                && !game.players[pid].remembered_tiles.contains_key(&tile.pos)
            {
                assert_eq!(tile.terrain.as_str(), "unknown");
                assert!(tile.resource.is_none());
                assert!(tile.owner_city.is_none());
            }
        }
    }
}

#[test]
fn hidden_terrain_and_future_rolls_do_not_change_the_board() {
    let game = Game::new_full(2, 30, 20, 918, 40, 0, false);
    let before = game.player_decision_view(0);
    let mut changed = game.clone();
    let hidden = *game
        .map
        .tiles
        .keys()
        .find(|p| !game.player_can_see(0, **p) && !game.players[0].remembered_tiles.contains_key(p))
        .unwrap();
    let tile = changed.map.tiles.get_mut(&hidden).unwrap();
    tile.terrain = crate::name!("desert");
    tile.resource = Some(crate::name!("uranium"));
    changed.rng = Rng::new(987654);
    changed.seed = 444;
    let after = changed.player_decision_view(0);
    assert_eq!(
        serde_json::to_value(&before).unwrap(),
        serde_json::to_value(&after).unwrap()
    );
}

#[test]
fn visible_and_remembered_resources_both_require_discovery() {
    let mut game = Game::new_full(2, 30, 20, 91_332_019, 120, 0, false);
    let seen = game.units[&game.player_unit_ids(0)[0]].pos;
    let remembered = game
        .map
        .tiles
        .keys()
        .copied()
        .find(|&pos| !game.player_can_see(0, pos))
        .unwrap();
    let uranium = crate::name!("uranium");
    game.map.tiles.get_mut(&seen).unwrap().resource = Some(uranium);
    let mut tile = game.map.tiles[&remembered];
    tile.resource = Some(uranium);
    let memory = RememberedTile {
        tile,
        owner: None,
        seen_turn: game.turn,
    };
    game.players[0]
        .remembered_tiles
        .remember(remembered, memory, game.turn);
    game.players[0].explored.insert(remembered);

    for discovered in [false, true] {
        if discovered {
            game.players[0]
                .techs
                .extend(game.rules.techs.keys().copied());
            game.players[0]
                .civics
                .extend(game.rules.civics.keys().copied());
        }
        assert_eq!(game.resource_visible_to(0, "uranium"), discovered);
        let view = game.player_decision_view(0);
        let expected = discovered.then_some(uranium);
        for pos in [seen, remembered] {
            assert_eq!(view.map.tiles[&pos].resource, expected);
        }
        assert_eq!(
            view.players[0].remembered_tiles[&remembered].tile.resource,
            expected
        );
        assert_eq!(
            game.players[0].remembered_tiles[&remembered].tile.resource,
            Some(uranium)
        );
    }
}

#[test]
fn unknown_rival_research_and_treasury_are_not_exposed() {
    let game = Game::new_full(2, 30, 20, 812, 40, 0, false);
    let mut changed = game.clone();
    changed.players[0].met.clear();
    changed.players[1].research_progress = 9000.0;
    changed.players[1].gold = 12345.0;
    changed.players[1]
        .techs
        .insert(crate::name!("nuclear_fission"));
    let view = changed.player_decision_view(0);
    assert!(view.players[1].techs.is_empty());
    assert_eq!(view.players[1].research_progress, 0.0);
    assert_ne!(view.players[1].gold, 12345.0);
    assert!(!view.observed_public_empire_stats.contains_key(&1));
}

#[test]
fn a_met_leaders_attitude_to_the_viewer_is_shown_and_no_other() {
    let mut game = Game::new_full(3, 40, 30, 91_706, 120, 0, false);
    for seat in [0, 2] {
        game.players[1]
            .observed_diplomatic_state
            .insert(seat, "NEUTRAL".into());
    }
    let shown = |game: &Game| {
        game.player_decision_view(0).players[1]
            .observed_diplomatic_state
            .clone()
    };
    assert!(shown(&game).is_empty(), "nobody has met");
    game.players[0].met.insert(1);
    game.players[1].met.insert(0);
    assert_eq!(shown(&game), BTreeMap::from([(0, "NEUTRAL".to_string())]));
    // The kept copy of a rival follows a change, and a state taken away.
    game.players[1]
        .observed_diplomatic_state
        .insert(0, "UNFRIENDLY".into());
    assert_eq!(
        shown(&game),
        BTreeMap::from([(0, "UNFRIENDLY".to_string())])
    );
    game.players[1].observed_diplomatic_state.remove(&0);
    assert!(shown(&game).is_empty());
}

/// A rival's Delegation or Embassy with the viewer is shown once they have met,
/// as the live mirror fills it in, and it counts toward that rival's sight of
/// us. Its missions at other courts are on no screen of ours.
#[test]
fn a_met_rivals_mission_with_the_viewer_is_shown_and_no_other() {
    let mission = |kind: &str| DiplomaticMission {
        kind: kind.into(),
        sent: 3,
    };
    let mut game = Game::new_full(3, 40, 30, 91_706, 120, 0, false);
    for court in [0, 2] {
        game.players[1]
            .diplomatic_missions
            .insert(court, mission("delegation"));
    }
    let shown = |game: &Game| {
        let view = game.player_decision_view(0);
        let at = |court| view.diplomatic_mission_to(1, court).map(|m| m.kind.clone());
        (at(0), at(2), view.diplomatic_visibility(1, 0))
    };
    assert_eq!(shown(&game), (None, None, 0.0), "nobody has met");
    game.players[0].met.insert(1);
    game.players[1].met.insert(0);
    assert_eq!(shown(&game), (Some("delegation".into()), None, 1.0));
    // The kept copy of a rival follows an Embassy, and a mission war ends.
    game.players[1]
        .diplomatic_missions
        .insert(0, mission("embassy"));
    assert_eq!(shown(&game), (Some("embassy".into()), None, 1.0));
    game.players[1].diplomatic_missions.remove(&0);
    assert_eq!(shown(&game), (None, None, 0.0));
}

/// A rival's denouncement of the viewer, and its Grievances against them, are
/// shown once they have met, as the live mirror fills them in. Whoever has been
/// denounced may answer with a Formal War at once and cannot denounce back, so a
/// planner that is not told asks for what the board refuses. What the rival
/// thinks of a third player stays off the board.
#[test]
fn a_met_rivals_denouncement_of_the_viewer_is_shown_and_no_other() {
    let mut game = Game::new_full(3, 40, 30, 91_706, 120, 0, false);
    game.turn = 60;
    for target in [0, 2] {
        game.players[1].denounced_until.insert(target, 80);
        game.players[1].denounced_since.insert(target, 58);
        game.players[1].grievances.insert(target, 25.0);
    }
    let formal = |view: &Game| {
        view.legal_actions(0).iter().any(|action| {
            matches!(action, Action::DeclareWarWithCasusBelli { player: 1, casus_belli }
                     if casus_belli == "formal_war")
        })
    };
    let denounce = |view: &Game| {
        view.legal_actions(0)
            .contains(&Action::Denounce { player: 1 })
    };
    let view = game.player_decision_view(0);
    assert!(view.players[1].denounced_until.is_empty(), "nobody has met");
    game.players[0].met.insert(1);
    game.players[1].met.insert(0);
    let view = game.player_decision_view(0);
    let shown = &view.players[1];
    assert_eq!(shown.denounced_until.get(&0), Some(&80));
    assert_eq!(shown.denounced_since.get(&0), Some(&58));
    assert_eq!(shown.grievances.get(&0), Some(&25.0));
    assert!(shown.denounced_until.get(&2).is_none());
    assert!(shown.grievances.get(&2).is_none());
    assert!(formal(&view), "the board allows it, so the view offers it");
    assert!(!denounce(&view), "nobody denounces back");
    // The kept copy of a rival follows the end of it.
    game.players[1].denounced_until.remove(&0);
    game.players[1].denounced_since.remove(&0);
    let view = game.player_decision_view(0);
    assert!(!formal(&view));
    assert!(denounce(&view));
}

#[test]
fn global_religion_choices_survive_anonymous_rival_redaction() {
    let mut game = Game::new_full(2, 30, 20, 812, 40, 0, false);
    game.players[0].met.clear();
    game.players[1].pantheon = Some("religious_settlements".into());
    game.players[1].religion = Some("buddhism".into());
    game.players[1].religion_beliefs = vec!["tithe".into()];
    let view = game.player_decision_view(0);
    assert!(view
        .blocked_pantheons
        .contains(&crate::name!("religious_settlements")));
    assert_eq!(view.players[1].religion, game.players[1].religion);
    assert_eq!(
        view.players[1].religion_beliefs,
        game.players[1].religion_beliefs
    );
    assert!(!view.has_met(0, 1));
    assert!(view.players[1].pantheon.is_none());
}

#[test]
fn public_rivals_do_not_disclose_private_accumulators_or_camp_timers() {
    let mut game = Game::new_full(2, 30, 20, 812, 40, 0, false);
    game.players[0].met.insert(1);
    game.players[1].culture_lifetime = 12345.0;
    game.players[1].tourism_lifetime = 9876.0;
    let visible = game.units[&game.player_unit_ids(0)[0]].pos;
    game.barb_camps.insert(visible, 17);
    let view = game.player_decision_view(0);
    assert_eq!(view.players[1].culture_lifetime, 0.0);
    assert_eq!(view.players[1].tourism_lifetime, 0.0);
    assert_eq!(view.domestic_tourists(1), game.domestic_tourists(1));
    assert_eq!(view.barb_camps.get(&visible), Some(&0));
}

fn city_with_hidden_loyalty_pressure() -> (Game, u32, u32) {
    let mut g = Game::new_full(2, 40, 26, 91_170, 200, 0, false);
    let home = g.units[&g.player_unit_ids(0)[0]].pos;
    g.found_city_for(0, home, None);
    let frontier = g
        .map
        .tiles
        .values()
        .find(|tile| {
            (8..=10).contains(&g.wdist(home, tile.pos))
                && !g.rules.is_water(tile)
                && g.rules.is_passable(tile)
                && g.city_at(tile.pos).is_none()
        })
        .unwrap()
        .pos;
    g.found_city_for(0, frontier, None);
    let own = g.city_at(frontier).unwrap();
    let hidden = g
        .map
        .tiles
        .values()
        .find(|tile| {
            (5..=7).contains(&g.wdist(frontier, tile.pos))
                && !g.rules.is_water(tile)
                && g.rules.is_passable(tile)
                && !g.player_can_see(0, tile.pos)
                && g.city_at(tile.pos).is_none()
        })
        .unwrap()
        .pos;
    g.found_city_for(1, hidden, None);
    let rival = g.city_at(hidden).unwrap();
    g.cities.get_mut(&rival).unwrap().pop = 40;
    // Only a civilization that has met us presses on our cities.
    g.players[0].met.insert(1);
    g.players[1].met.insert(0);
    assert!(!g.player_can_see(0, hidden));
    (g, own, rival)
}

#[test]
fn owned_city_loyalty_rate_survives_hidden_population_redaction() {
    let (g, own, rival) = city_with_hidden_loyalty_pressure();
    let actual = g.city_loyalty_per_turn(&g.cities[&own]);
    assert!(
        actual < 0.0,
        "the city must actually be losing loyalty: {actual}"
    );
    let view = g.player_decision_view(0);
    assert!(
        !view.cities.contains_key(&rival),
        "the pressure source stays hidden"
    );
    assert_eq!(view.city_loyalty_per_turn(&view.cities[&own]), actual);
    assert!(view
        .observed_city_loyalty_per_turn
        .keys()
        .all(|id| view.cities[id].owner == 0));
    assert!(
        g.observed_city_loyalty_per_turn.is_empty(),
        "building a view does not mutate the world"
    );
}

#[test]
fn loyalty_readback_preserves_own_reports_without_exposing_foreign_reports() {
    let (mut g, own, rival) = city_with_hidden_loyalty_pressure();
    Arc::make_mut(&mut g.observed_city_loyalty_per_turn).extend([(own, -7.5), (rival, -99.0)]);
    let view = g.player_decision_view(0);
    assert_eq!(view.city_loyalty_per_turn(&view.cities[&own]), -7.5);
    assert!(!view.observed_city_loyalty_per_turn.contains_key(&rival));
    assert!(!view.cities.contains_key(&rival));
}

#[test]
fn each_observation_refreshes_the_current_owned_loyalty_rate() {
    let (mut g, own, rival) = city_with_hidden_loyalty_pressure();
    let before = g.player_decision_view(0);
    g.cities.get_mut(&rival).unwrap().pop = 1;
    let actual = g.city_loyalty_per_turn(&g.cities[&own]);
    let after = g.player_decision_view(0);
    assert_eq!(after.city_loyalty_per_turn(&after.cities[&own]), actual);
    assert_ne!(before.city_loyalty_per_turn(&before.cities[&own]), actual);
    assert!(!after.cities.contains_key(&rival));
}

/// A World Wonder finished in a city the observer has never seen is public
/// knowledge: Civilization VI announces the completion to every player and
/// takes the wonder off every build list. The view hid it with the city, so
/// the planner kept ordering a wonder the authoritative board then refused,
/// and the city ended its turn with an empty queue.
#[test]
fn a_wonder_finished_in_an_unseen_city_leaves_the_observers_build_list() {
    let (mut g, own, rival) = city_with_hidden_loyalty_pressure();
    let names: Vec<Name> = g.rules.wonders.keys().cloned().collect();
    let (wonder, site) = names
        .iter()
        .find_map(|name| {
            let spec = &g.rules.wonders[*name];
            let mut probe = g.clone();
            if let Some(tech) = spec.tech {
                probe.players[0].techs.insert(tech);
            }
            if let Some(civic) = spec.civic {
                probe.players[0].civics.insert(civic);
            }
            let site = probe.wonder_sites(own, name.as_str()).first().copied()?;
            Some((*name, site))
        })
        .expect("some wonder has a legal site beside the observer's city");
    let spec = g.rules.wonders[wonder].clone();
    if let Some(tech) = spec.tech {
        g.players[0].techs.insert(tech);
    }
    if let Some(civic) = spec.civic {
        g.players[0].civics.insert(civic);
    }
    let item = Item::Wonder { wonder, pos: site };
    assert!(g.clone().can_produce(0, own, &item));
    assert!(
        g.player_decision_view(0).can_produce(0, own, &item),
        "a wonder nobody has finished stays on the view's build list"
    );

    let rival_pos = g.cities[&rival].pos;
    g.cities
        .get_mut(&rival)
        .unwrap()
        .wonders
        .insert(wonder, rival_pos);
    assert!(!g.clone().can_produce(0, own, &item));
    let view = g.player_decision_view(0);
    assert!(
        !view.cities.contains_key(&rival),
        "the builder's city stays hidden"
    );
    assert!(
        !view.can_produce(0, own, &item),
        "a wonder finished in an unseen city must leave the view's build list"
    );
}

/// Compare both flags, the number of writes and the order of those writes.
/// Every tile's two assumptions, the epoch, and the writes since a base.
type FrontierReading = (Vec<(Pos, bool, bool)>, u64, Option<Vec<Pos>>);

/// What a frontier pass left: every tile's two assumptions, how far it moved
/// the epoch, and the tiles it wrote since `base`, the chain the boards being
/// compared share (`None` for a whole-map write). Two boards never share a
/// chain past a whole-map write, so the writes since a common start are what
/// can be compared.
fn frontier_reading(view: &Game, base: u64) -> FrontierReading {
    (
        view.map
            .tiles
            .values()
            .map(|tile| (tile.pos, tile.assumed_traversable, tile.assumed_navigable))
            .collect(),
        view.map.tiles.epoch(),
        view.map.tiles.writes_since(base),
    )
}

#[test]
fn frontier_visits_match_the_coordinate_walk_across_seams_and_replaced_maps() {
    use crate::world::{Topology, WorldMap};
    let game = Game::new_full(2, 30, 20, 918, 40, 0, false);
    let mut view = game.player_decision_view(0);
    let mut changed = WorldMap::arena(11, 10);
    changed.topology = Topology::Cylinder;
    let mut replaced = WorldMap::new(11, 10);
    replaced.tiles = WorldMap::arena(11, 10).tiles;
    for (n, map) in [
        WorldMap::new(1, 11),
        WorldMap::new(11, 10),
        WorldMap::mobius(9, 8),
        WorldMap::arena(13, 9),
        WorldMap::globe(3),
        WorldMap::solid(crate::sphere::Solid::Tetrahedron, 5),
        changed,
        replaced,
    ]
    .into_iter()
    .enumerate()
    {
        view.map = map;
        assert_eq!(view.map.indexed_edits().is_some(), n < 6);
        for (i, tile) in view.map.tiles.values_mut().enumerate() {
            tile.terrain = match i % 9 {
                0 | 5 => crate::name!("grassland"),
                2 | 8 => crate::name!("coast"),
                _ => crate::name!("unknown"),
            };
            tile.feature = (i % 9 == 8).then_some(crate::name!("ice"));
            tile.assumed_traversable = i % 2 == 0;
            tile.assumed_navigable = i % 2 == 1;
        }
        let base = view.map.tiles.write_chain();
        let original = frontier_reading(&view, base);
        for depth in [0, 1, 2, 6, 60] {
            let mut actual = view.clone();
            let mut reference = view.clone();
            actual.grow_player_frontier(depth);
            reference.grow_player_frontier_by_ordered_set(depth);
            assert_eq!(
                frontier_reading(&actual, base),
                frontier_reading(&reference, base),
                "map {n}, depth {depth}"
            );
            assert_eq!(frontier_reading(&view, base), original);
        }
    }
}

#[test]
fn indexed_tile_writes_keep_the_exact_history_including_repeats_and_log_wraps() {
    let mut map = crate::world::WorldMap::new(17, 15);
    let mut other = map.clone();
    let positions: Vec<_> = map.tiles.keys().copied().collect();
    let mut checkpoints = vec![map.tiles.write_chain()];
    for block in 0..16 {
        let (_, mut edits) = map.indexed_edits().unwrap();
        for offset in 0..80 {
            let index = (13 * block + offset * 5 / 6) % positions.len();
            edits.open(index).assumed_traversable = true;
            other
                .tiles
                .get_mut(&positions[index])
                .unwrap()
                .assumed_traversable = true;
        }
        assert_eq!(map.tiles.epoch(), other.tiles.epoch());
        assert_eq!(map.tiles.write_chain(), other.tiles.write_chain());
        for &at in &checkpoints {
            assert_eq!(map.tiles.writes_since(at), other.tiles.writes_since(at));
        }
        checkpoints.push(map.tiles.write_chain());
    }
    assert!(map.tiles.writes_since(checkpoints[0]).is_none());
    assert_eq!(map.tiles.writes_since(checkpoints[15]).unwrap().len(), 80);
}

/// The frontier flood keeps what it has reached in a table in the map's own
/// order. It must mark the tiles the ordered set marked, and open the map for
/// writing exactly as often: the grid's epoch counts every `get_mut`, caches
/// compare that number, and which neighbours get one is what the set decided.
#[test]
fn the_frontier_table_marks_what_the_ordered_set_marked_and_moves_the_epoch_as_far() {
    // The opening, where nearly all of the map is unknown, and a played
    // position, where each seat knows an irregular region with holes in it.
    let opening = Game::new_full(6, 40, 28, 91, 40, 0, false);
    let mut played = Game::new_with(GameOptions::new(4, 32, 22, 90_002, 400, 4));
    let mut ais = crate::ai::AdvancedAi::fleet(&played);
    while played.turn < 40 && played.winner.is_none() {
        let pid = played.current;
        crate::ai::Ai::take_turn(&mut ais[pid], &mut played, pid);
        if played.winner.is_none() && played.current == pid {
            let _ = played.apply(pid, &Action::EndTurn);
        }
    }
    let mut compared = 0;
    let mut marked = 0;
    for (game, seats) in [(&opening, 6), (&played, 4)] {
        for pid in 0..seats {
            let view = game.player_decision_view(pid);
            // Compare every observed field, including remembered districts,
            // foreign units, the city's yield corrections and hidden plots.
            let reference = {
                let _memo = game.query_memo();
                game.decision_view_with_sight(pid, &game.player_visibility(pid))
            };
            assert!(
                serde_json::to_value(&view).unwrap() == serde_json::to_value(&reference).unwrap(),
                "ordered sight and the tile bits disagree for seat {pid} on turn {}",
                game.turn
            );
            let built = game.map.tiles.write_chain();
            assert_eq!(
                frontier_reading(&view, built),
                frontier_reading(&reference, built)
            );
            assert!(
                view.map.tiles.values().any(|t| t.terrain == "unknown"),
                "seat {pid} has nothing left to flood into"
            );
            let base = view.map.tiles.write_chain();
            for depth in [0, 1, 2, 6, 60] {
                let mut table = view.clone();
                let mut ordered_set = view.clone();
                table.grow_player_frontier(depth);
                ordered_set.grow_player_frontier_by_ordered_set(depth);
                let reading = frontier_reading(&table, base);
                assert_eq!(
                    reading,
                    frontier_reading(&ordered_set, base),
                    "seat {pid} at depth {depth}, turn {}",
                    game.turn
                );
                compared += 1;
                marked += reading
                    .0
                    .iter()
                    .filter(|(_, land, water)| *land || *water)
                    .count();
            }
        }
    }
    assert_eq!(compared, 50);
    assert!(
        marked > 0,
        "a comparison in which nothing was marked proves nothing"
    );
    // The view itself is built with the table, and at the depth it uses the
    // two give one view.
    let mut again = played.player_decision_view(0);
    let base = again.map.tiles.write_chain();
    let built = frontier_reading(&again, base);
    again.grow_player_frontier_by_ordered_set(6);
    assert_eq!(built.0, frontier_reading(&again, base).0);
}

/// A view built from the seat's last one names the tiles that changed, the
/// fog's guesses included, and names no others. What is worked out on one
/// view is kept on the next wherever nothing was named, so a tile left out
/// would leave a stale answer.
#[test]
fn a_view_names_the_tiles_that_differ_from_the_last_one() {
    let mut game = Game::new_with(GameOptions::new(4, 32, 22, 90_002, 400, 4));
    let mut ais = crate::ai::AdvancedAi::fleet(&game);
    let mut last: Vec<Option<crate::world::TileGrid>> = vec![None; game.players.len()];
    let (mut named, mut revealed, mut guessed) = (0, 0, 0);
    while game.turn < 30 && game.winner.is_none() {
        let pid = game.current;
        let now = game.player_decision_view(pid).map.tiles;
        if let Some(before) = last[pid].replace(now.clone()) {
            if let Some(writes) = now.single_writes_since_state(before.state_id()) {
                let written: BTreeSet<Pos> = writes.iter().filter_map(|&(_, _, at)| at).collect();
                let mut differing = BTreeSet::new();
                for (was, is) in before.values().zip(now.values()) {
                    if was.same_contents(is) {
                        continue;
                    }
                    differing.insert(is.pos);
                    if was.terrain == "unknown" {
                        *(if is.terrain == "unknown" {
                            &mut guessed
                        } else {
                            &mut revealed
                        }) += 1;
                    }
                }
                assert_eq!(written, differing, "seat {pid} on turn {}", game.turn);
                named += 1;
            }
        }
        crate::ai::Ai::take_turn(&mut ais[pid], &mut game, pid);
        if game.winner.is_none() && game.current == pid {
            let _ = game.apply(pid, &Action::EndTurn);
        }
    }
    assert!(
        named > 50 && revealed > 50 && guessed > 50,
        "views that revealed nothing prove nothing: {named} {revealed} {guessed}"
    );
}

/// A map whose grid holds a tile outside its own rectangle has no slot for
/// it, and a save can carry one. The flood must still treat it as the
/// ordered set did.
#[test]
fn the_frontier_table_agrees_on_a_grid_with_a_tile_outside_its_rectangle() {
    let game = Game::new_full(2, 30, 20, 918, 40, 0, false);
    let mut view = game.player_decision_view(0);
    let stray: Pos = (400, 400);
    assert!(view.map.tiles.index_of(stray).is_none());
    let mut saved = serde_json::to_value(&view.map).unwrap();
    let known = view
        .map
        .tiles
        .values()
        .find(|tile| tile.terrain != "unknown")
        .expect("the observer knows its own start");
    let mut outside = known.clone();
    outside.pos = stray;
    saved["tiles"]
        .as_array_mut()
        .expect("a saved map lists its tiles")
        .push(serde_json::to_value(&outside).unwrap());
    view.map = serde_json::from_value(saved).unwrap();
    assert_eq!(view.map.tiles.len(), game.map.tiles.len() + 1);
    assert!(view.map.tiles.index_of(stray).is_none());
    let bits = TileBits::all(view.map.tiles.len());
    let sight = GridSight::new(&view.map.tiles, &bits);
    let positions: BTreeSet<_> = view.map.tiles.positions(&bits).collect();
    assert!(positions.contains(&stray));
    for (index, tile) in view.map.tiles.values().enumerate() {
        assert_eq!(sight.sees_tile(tile.pos), positions.contains(&tile.pos));
        assert_eq!(
            sight.sees_index(index, tile.pos),
            positions.contains(&tile.pos)
        );
    }
    let mut table = view.clone();
    let mut ordered_set = view.clone();
    let base = view.map.tiles.write_chain();
    table.grow_player_frontier(6);
    ordered_set.grow_player_frontier_by_ordered_set(6);
    assert_eq!(
        frontier_reading(&table, base),
        frontier_reading(&ordered_set, base)
    );
    assert!(frontier_reading(&table, base)
        .0
        .iter()
        .any(|(_, land, water)| *land || *water));
}

/// `Players::replace` is the assignment it stands in for: the same roster,
/// the same epoch, and the board the roster was cloned from keeps its seat.
#[test]
fn replacing_a_seat_is_the_assignment_without_the_copy() {
    let game = Game::new_full(3, 30, 20, 918, 40, 0, false);
    let stand_in = Player::new(1, CIV_NAMES[0], false);
    let mut assigned = game.clone();
    let mut replaced = game.clone();
    assigned.players[1] = stand_in.clone();
    replaced.players.replace(1, stand_in);
    assert_eq!(
        serde_json::to_value(&assigned.players).unwrap(),
        serde_json::to_value(&replaced.players).unwrap()
    );
    // Both move the roster's stamp. Two rosters never share a stamp they
    // drew (`fresh_players_stamp`), so the two moves are not equal.
    assert_ne!(assigned.players.epoch(), game.players.epoch());
    assert_ne!(replaced.players.epoch(), game.players.epoch());
    assert_ne!(
        serde_json::to_value(&game.players[1]).unwrap(),
        serde_json::to_value(&replaced.players[1]).unwrap(),
        "the stand-in must differ from the seat it replaces for this to test anything"
    );
    let untouched = game.clone();
    assert_eq!(
        serde_json::to_value(&game.players).unwrap(),
        serde_json::to_value(&untouched.players).unwrap(),
        "the board the roster was cloned from keeps its own seat"
    );
    // A whole view built this way hides what the assignment hid.
    let view = game.player_decision_view(0);
    for other in 1..3 {
        assert!(view.players[other].techs.is_empty(), "seat {other}");
        assert_eq!(
            view.players[other].remembered_tiles.iter().count(),
            0,
            "seat {other}"
        );
    }
}

#[test]
fn observed_foreign_spaceports_enable_only_the_observed_spy_target() {
    let mut game = Game::new_full(2, 40, 24, 774_260, 100, 0, false);
    for pid in [0, 1] {
        for uid in game.player_unit_ids(pid) {
            game.remove_unit(uid);
        }
    }
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
    }
    game.record_contact(0, 1);
    let target = game.found_city_for(1, (18, 10), None);
    let location = (19, 10);
    let pad = crate::name!("spaceport");
    let tile = game.map.tiles.get_mut(&location).unwrap();
    tile.owner_city = Some(target);
    tile.district = Some(pad);
    game.cities
        .get_mut(&target)
        .unwrap()
        .districts
        .insert(pad, location);
    assert!(!game.player_can_see(0, location));
    let unseen = game.player_decision_view(0);
    assert_ne!(unseen.map.get(location).unwrap().district, Some(pad));
    assert!(!unseen.cities.contains_key(&target));

    let spy = game.next_id;
    game.next_id += 1;
    game.spies.insert(
        spy,
        Spy {
            id: spy,
            owner: 0,
            level: 0,
            promotions: BTreeSet::new(),
            city: Some(target),
            ready_turn: game.turn,
            mission: None,
            sources_city: None,
            sources_until: 0,
            captured_by: None,
        },
    );
    let offers = |view: &Game| {
        view.legal_spy_actions(0, spy).iter().any(|action| {
            matches!(action, Action::SpyMission { mission, target, .. }
                if mission == "disrupt_rocketry" && *target == location)
        })
    };
    // The established Spy itself grants sight. Record that sight before
    // temporarily taking the operative out of action.
    assert!(offers(&game));
    assert!(game.player_can_see(0, location));
    game.refresh_player_visibility(0);
    let view = game.player_decision_view(0);
    assert!(view.cities[&target].districts.contains_key(pad));
    assert!(offers(&view), "visible pad");

    game.spies.get_mut(&spy).unwrap().captured_by = Some(1);
    assert!(!game.player_can_see(0, location));
    game.map.tiles.get_mut(&location).unwrap().pillaged = true;
    let remembered = game.player_decision_view(0);
    assert!(remembered.cities[&target].districts.contains_key(pad));
    assert!(!remembered.map.get(location).unwrap().pillaged);

    game.spies.get_mut(&spy).unwrap().captured_by = None;
    assert!(game.player_can_see(0, location));
    let seen_again = game.player_decision_view(0);
    assert!(seen_again.map.get(location).unwrap().pillaged);
    assert!(!offers(&seen_again), "visibly pillaged");
}

/// Nobody hears that a civilization they never met has fallen, except in a
/// world played to its last one: its last civilization has to know that it is.
#[test]
fn a_world_played_to_its_last_civ_tells_the_survivor_that_it_is() {
    let mut game = Game::new_full(3, 30, 20, 11, 250, 2, false);
    let (rival, state) = (2, 3);
    assert!(game.players[state].is_city_state());
    for seat in [0, state] {
        let settler = game.player_unit_ids(seat)[0];
        let at = game.units[&settler].pos;
        game.found_city_for(seat, at, None);
    }
    for (first, second) in [(0, 1), (0, state)] {
        game.players[first].met.insert(second);
        game.players[second].met.insert(first);
    }
    game.players[0].met.remove(&rival);
    for gone in [1, rival] {
        game.players[gone].alive = false;
    }
    let alive =
        |game: &Game| [1, rival].map(|seat| game.player_decision_view(0).players[seat].alive);
    assert_eq!(alive(&game), [false, true]);
    assert_eq!(alive(&game), [false, true], "from the kept seat too");

    game.winner = Some(0);
    game.victory_type = Some("score".to_string());
    assert!(game.play_on(PlayOnMode::LastCivStanding));
    assert_eq!(alive(&game), [false, false]);
    let view = game.player_decision_view(0);
    assert!(
        view.fight_to_the_last(0, state),
        "its city is still to take"
    );
}

/// No rule reads what a city-state makes, so a view does not work it out. It still says
/// that it holds not all of its cities.
#[test]
fn a_view_rates_the_civilizations_it_has_met_and_no_city_state() {
    let mut game = Game::new_full(2, 40, 24, 86_943, 200, 1, false);
    let state = game.players.iter().position(|p| p.is_city_state()).unwrap();
    for pid in [1, state] {
        if game.player_city_ids(pid).is_empty() {
            let settler = game.player_unit_ids(pid)[0];
            game.found_city_for(pid, game.units[&settler].pos, None);
        }
        game.record_contact(0, pid);
        assert!(game.public_science_and_culture(pid).0 > 0.0);
    }
    let view = game.player_decision_view(0);
    assert_eq!(view.yield_correction(state), Some(Yields::default()));
    let unseen = view.yield_correction(1).unwrap();
    let (science, culture) = game.public_science_and_culture(1);
    let (known_science, known_culture) = view.public_science_and_culture(1);
    assert!(unseen.science > 0.0);
    assert_eq!(unseen.science, science - known_science);
    assert_eq!(unseen.culture, culture - known_culture);
}

#[test]
fn a_view_hides_unseen_rival_city_counts_and_untradable_border_civics() {
    let mut game = Game::new_full(2, 40, 24, 86_944, 200, 1, false);
    let minor = game.players.iter().position(|p| p.is_city_state()).unwrap();
    for pid in [0, 1, minor] {
        if game.player_city_ids(pid).is_empty() {
            let settler = game.player_unit_ids(pid)[0];
            game.found_city_for(pid, game.units[&settler].pos, None);
        }
        game.players[pid].civics.clear();
    }
    game.record_contact(0, 1);
    game.record_contact(0, minor);
    assert!(!game.enforces_borders(0));
    assert!(!game.enforces_borders(1));
    assert!(!game.enforces_borders(minor));

    // Before seat 0 completes Early Empire, neither the major rival's nor the
    // city-state's lack of Early Empire is exposed. Nobody has a religion yet, so all
    // a seat can say is that the rival has a capital.
    let before = game.player_decision_view(0);
    assert_eq!(before.observed_public_empire_stats[&1].city_count, Some(1));
    assert_eq!(
        before.observed_public_empire_stats[&minor].city_count,
        None
    );
    assert_eq!(before.players[1].borders_enforced, Some(true));
    assert_eq!(before.players[minor].borders_enforced, Some(true));

    // Once seat 0 has Early Empire and is at peace, the Deal screen exposes
    // whether a met major can offer Open Borders, while city-states stay conservative
    // and an active war hides the major's Deal-screen agreement menu.
    game.players[0].civics.insert(crate::name!("early_empire"));
    let peaceful = game.player_decision_view(0);
    assert_eq!(peaceful.players[1].borders_enforced, Some(false));
    assert_eq!(peaceful.players[minor].borders_enforced, Some(true));

    game.at_war.insert((0, 1));
    let warring = game.player_decision_view(0);
    assert_eq!(warring.players[1].borders_enforced, Some(true));
}
