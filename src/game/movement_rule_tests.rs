//! The stacking half of Civilization VI's movement rules, one test per rule.
//!
//! ★★★★★ THESE TESTS ARE THE RULE. Everything here was, until 2026-08-26,
//! decided by a single boolean named `can_enter` that answered two different
//! questions at once — may this unit step onto that hex, and may it be left
//! standing there — and answered both with "not while one of ours is on it".
//! The shipped game asks the second question only at the END of a move. The
//! whole engine consequently read a friendly unit as a wall: no column filed
//! through a defile, no front line rotated, and every route planned around its
//! own army. It was found by a person playing the Tactics arena.
//!
//! Nothing in the repository would have caught it. `tools/civ6_fidelity.py`
//! compares *data* against the shipped database and cannot see a behavioural
//! rule; `tools/live_divergence.py` is projection-only and replays no orders;
//! and every gene screen, ladder and arena bench plays both arms under the
//! same rules, so a rule error cancels out of all of them. A rule is pinned
//! here, against its published source, or it is not pinned at all.
//!
//! Reference basis: the in-game Civilopedia "Movement" entry,
//! <https://www.civilopedia.net/en-US/standard-rules/concepts/movement_3/>,
//! the shipped end-turn blocker `ENDTURN_BLOCKING_STACKED_UNITS` that this
//! repository's own Civilization VI bridge already handles (see
//! `docs/CIV6_COMPUTER_CONTROL.md`) and which exists precisely because units
//! may be stacked in the middle of a turn, and `docs/MOVEMENT.md`.

use super::*;

/// Flat plains, no rivers, no borders, no roads, nothing owned, two seats at
/// war. Every answer in this file is decided by the units placed into it.
fn plain_board(seed: u64) -> (Game, Pos, Vec<Pos>) {
    let mut g = Game::new_full(2, 20, 14, seed, 40, 0, false);
    let ids: Vec<u32> = g.units.keys().copied().collect();
    for id in ids {
        g.remove_unit(id);
    }
    for player in g.players.iter_mut() {
        player.civ = "Rome".to_string();
        player.unit_lifetimes.clear();
        player.government = None;
        player.policies.clear();
        player.techs.clear();
        player.civics.clear();
    }
    g.map.clear_rivers();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
        tile.district = None;
        tile.owner_city = None;
        tile.hills = false;
        tile.road = 0;
    }
    let center = *g
        .map
        .tiles
        .keys()
        .find(|p| g.wdisk(**p, 2).len() == 19)
        .expect("the controlled map has an interior tile");
    let ring = g.nbrs(center).to_vec();
    assert_eq!(ring.len(), 6);
    g.current = 0;
    (g, center, ring)
}

/// A straight line of three tiles: where the mover stands, the tile in front
/// of it, and the tile beyond that. Derived from the board rather than
/// assumed, so a change of hex geometry fails loudly here instead of quietly
/// asserting nothing.
fn straight_line(g: &Game, start: Pos) -> (Pos, Pos) {
    for middle in g.nbrs(start) {
        for beyond in g.nbrs(middle) {
            if beyond != start && g.wdist(start, beyond) == 2 {
                return (middle, beyond);
            }
        }
    }
    panic!("the controlled map has a two-step line from the interior tile");
}

/// Movement floods enumerate candidates through `nbrs`, so their fast entry
/// gate may omit `wdist(from, to) == 1`. That precondition must hold on the
/// wrapped cylinder and the globe, where coordinate arithmetic alone is not a
/// proof of adjacency.
#[test]
fn neighbor_fast_path_matches_the_generic_entry_gate_on_both_world_shapes() {
    let size = crate::setup::MapSize::for_players(2);
    let (planet_width, planet_height) = size.dimensions(crate::setup::MapTopology::Planet);
    let worlds = [
        ("cylinder", Game::new_full(2, 20, 14, 6_105, 40, 0, false)),
        (
            "planet",
            Game::new_with(GameOptions {
                map_topology: crate::setup::MapTopology::Planet,
                ..GameOptions::new(2, planet_width, planet_height, 6_106, 40, 0)
            }),
        ),
    ];

    for (shape, game) in worlds {
        let uid = *game
            .units
            .keys()
            .next()
            .expect("a newly started game has a unit");
        let _memo = game.query_memo();
        for from in game.map.tiles.keys().copied() {
            for to in game.nbrs(from) {
                assert_eq!(game.wdist(from, to), 1, "{shape}: {from:?} -> {to:?}");
                assert_eq!(
                    game.entry_at(uid, from, to, false),
                    game.entry_at_neighbor(uid, from, to, false),
                    "{shape}: entry gate differs on {from:?} -> {to:?}"
                );
                assert_eq!(
                    game.can_enter(uid, from, to),
                    game.can_enter_neighbor(uid, from, to),
                    "{shape}: stop gate differs on {from:?} -> {to:?}"
                );
                assert_eq!(
                    game.can_pass(uid, from, to),
                    game.can_pass_neighbor(uid, from, to),
                    "{shape}: crossing gate differs on {from:?} -> {to:?}"
                );
            }
        }
    }
}

// ---------------------------------------------------------------- T1, T2, T3

#[test]
fn no_improvement_opens_impassable_ground_or_changes_a_frontier_prior() {
    let (mut g, pos, _) = plain_board(6_107);
    g.edit_rules().enable_unknown_terrain();
    let _memo = g.query_memo();
    let mut tile = g.map.tiles[&pos].clone();
    for flags in 0..8 {
        let class = TraversalClass {
            sea: flags & 1 != 0,
            embark: flags & 2 != 0,
            ocean: flags & 4 != 0,
        };
        for name in g.rules.improvements.keys() {
            tile.improvement = Some(*name);
            for pillaged in [false, true] {
                tile.pillaged = pillaged;
                for (terrain, feature, expected) in [
                    ("plains", None, !class.sea),
                    ("mountain", None, false),
                    ("coast", None, class.sea || class.embark),
                    ("ocean", None, class.ocean && (class.sea || class.embark)),
                    ("coast", Some("ice"), false),
                ] {
                    tile.terrain = Name::new(terrain);
                    tile.feature = feature.map(Name::new);
                    assert_eq!(g.class_can_traverse(class, &tile), expected,
                        "class={class:?}, terrain={terrain}, feature={feature:?}, improvement={name}, pillaged={pillaged}");
                }
                tile.terrain = crate::name!("unknown");
                for land_prior in [false, true] {
                    for sea_prior in [false, true] {
                        tile.assumed_traversable = land_prior;
                        tile.assumed_navigable = sea_prior;
                        assert_eq!(g.class_can_traverse(class, &tile),
                            land_prior || (class.sea && sea_prior),
                            "unknown terrain follows the observed frontier, regardless of its improvement");
                    }
                }
            }
        }
    }
}

/// **The rule.** A unit walks through a tile held by its own unit of the same
/// stacking layer and finishes beyond it; it may not finish on it.
#[test]
fn a_unit_passes_through_its_own_military_with_movement_to_spare() {
    let (mut g, start, _) = plain_board(6101);
    let (middle, beyond) = straight_line(&g, start);
    let mover = g.spawn_unit("warrior", 0, start);
    let friend = g.spawn_unit("warrior", 0, middle);
    g.begin_turn(0);
    assert_eq!(
        g.units[&mover].moves_left, 2.0,
        "a warrior on flat plains has the two movement points this rule needs"
    );

    let reach = g.reachable(mover);
    assert!(
        reach.contains(&beyond),
        "the tile past our own column is reachable: one plains step to cross, one to arrive"
    );
    assert!(
        !reach.contains(&middle),
        "and the tile our own unit stands on is not somewhere the mover may be left"
    );
    assert_eq!(
        g.path_to(mover, beyond),
        Some(vec![middle, beyond]),
        "the path crosses the friendly tile rather than detouring around it"
    );

    g.apply(
        0,
        &Action::MoveTo {
            unit: mover,
            to: beyond,
        },
    )
    .expect("a walk across our own column is a legal order");
    assert_eq!(g.units[&mover].pos, beyond);
    assert_eq!(
        g.units[&friend].pos, middle,
        "the unit crossed stays exactly where it stood"
    );
}

/// The half of the rule that has always been right, and must stay right.
#[test]
fn a_unit_cannot_end_on_its_own_unit() {
    let (mut g, start, _) = plain_board(6102);
    let (middle, _) = straight_line(&g, start);
    let mover = g.spawn_unit("warrior", 0, start);
    g.spawn_unit("warrior", 0, middle);
    g.begin_turn(0);

    assert!(!g.can_move(mover, middle));
    assert_eq!(
        g.apply(
            0,
            &Action::Move {
                unit: mover,
                to: middle
            }
        ),
        Err("invalid move".to_string())
    );
    assert_eq!(
        g.apply(
            0,
            &Action::MoveTo {
                unit: mover,
                to: middle
            }
        ),
        Err("unreachable".to_string())
    );
    assert_eq!(
        g.units[&mover].pos, start,
        "a refused order moves nothing at all"
    );
}

/// A host movement event may arrive after the last exported state.  Its
/// reported source is still the fact to replay, and asking that question must
/// neither require the old mirror position nor mutate the authoritative game.
#[test]
fn observed_step_probe_rebases_without_mutating_the_game() {
    let (mut g, start, _) = plain_board(61021);
    let (middle, beyond) = straight_line(&g, start);
    let mover = g.spawn_unit("warrior", 0, start);
    g.begin_turn(0);
    g.units.get_mut(&mover).expect("the mover").moves_left = 0.0;

    assert_eq!(g.can_move_observed_step(mover, middle, beyond), Some(true));
    assert_eq!(
        g.units[&mover].pos, start,
        "the probe cannot relocate the game"
    );
    assert_eq!(
        g.units[&mover].moves_left, 0.0,
        "the probe cannot replenish the authoritative unit"
    );
    assert!(
        g.unit_ids_at(middle).is_empty(),
        "the source stays unoccupied"
    );

    let friend = g.spawn_unit("warrior", 0, beyond);
    assert_eq!(
        g.can_move_observed_step(mover, middle, beyond),
        Some(false),
        "the replay still enforces the destination stacking rule"
    );
    assert_eq!(g.units[&friend].pos, beyond);
}

/// Passing through is not free: the unit needs the Movement to leave again,
/// and one movement point buys the crossing and nothing else.
#[test]
fn passing_through_needs_the_movement_to_get_out() {
    let (mut g, start, _) = plain_board(6103);
    let (middle, beyond) = straight_line(&g, start);
    let mover = g.spawn_unit("warrior", 0, start);
    g.spawn_unit("warrior", 0, middle);
    g.begin_turn(0);
    g.units.get_mut(&mover).expect("the mover").moves_left = 1.0;

    assert!(
        !g.reachable(mover).contains(&beyond),
        "one movement point pays for the crossing and leaves nothing to arrive with"
    );
    assert_eq!(g.path_to(mover, beyond), None);
    assert!(g
        .apply(
            0,
            &Action::MoveTo {
                unit: mover,
                to: beyond
            }
        )
        .is_err());
    assert_eq!(
        g.units[&mover].pos, start,
        "and the unit is left where it was, never halfway on top of its own"
    );
}

/// Civilization VI lets one untouched unit take a step it cannot afford. That
/// allowance is for arriving somewhere, and it never lands a unit on its own.
#[test]
fn the_first_free_step_never_lands_on_a_friend() {
    let (mut g, start, _) = plain_board(6104);
    let (middle, beyond) = straight_line(&g, start);
    let mover = g.spawn_unit("settler", 0, start);
    g.spawn_unit("settler", 0, middle);
    g.begin_turn(0);
    g.units.get_mut(&mover).expect("the mover").moves_left = g.unit_max_moves(mover).min(1.0);

    assert!(
        !g.reachable(mover).contains(&middle),
        "the free step is not a licence to stand on our own settler"
    );
    assert!(
        !g.reachable(mover).contains(&beyond),
        "nor to cross it with nothing left to arrive on"
    );
}

// -------------------------------------------------------------------- T5, T6

/// Zone of control ends movement on entry, so a friendly tile inside one is a
/// dead end and not a crossing: the unit arrives with nothing left to leave
/// with, on a tile it may not be left on.
#[test]
fn enemy_zone_of_control_on_a_friends_tile_is_a_dead_end() {
    let (mut g, start, _) = plain_board(6105);
    let (middle, beyond) = straight_line(&g, start);
    let mover = g.spawn_unit("warrior", 0, start);
    g.spawn_unit("warrior", 0, middle);
    // A hostile unit adjacent to the crossing, and not adjacent to the mover,
    // so the only zone of control in play is the one over `middle`.
    let watcher = g
        .nbrs(middle)
        .into_iter()
        .find(|pos| *pos != start && *pos != beyond && g.wdist(*pos, start) > 1)
        .expect("a tile adjacent to the crossing and not to the mover");
    g.at_war.insert(pair(0, 1));
    g.spawn_unit("warrior", 1, watcher);
    g.begin_turn(0);

    assert!(
        g.formation_enters_enemy_zoc(mover, middle),
        "the fixture puts the crossing inside a hostile zone of control"
    );
    assert!(
        !g.reachable(mover).contains(&beyond),
        "movement ends on entering the zone, so there is nothing left to leave our own tile with"
    );

    // The control, so this is a measurement and not an empty fixture: take the
    // hostile unit away and the identical crossing works.
    let hostile = g.unit_ids_at(watcher).to_vec();
    for id in hostile {
        g.remove_unit(id);
    }
    assert!(
        g.reachable(mover).contains(&beyond),
        "with nothing projecting a zone of control the same walk crosses our own unit"
    );
}

/// A rival's Great Person is not a unit on this board: the live mirror records
/// only the plot it holds. Religious units have a layer of their own, so they
/// cross that plot and may finish on it, at peace and at war (28 live
/// games, December 23 and 24, 2026: 84 entries in 18 of them). Every other unit is
/// still refused.
#[test]
fn a_rivals_great_person_shares_its_tile_with_a_religious_unit_only() {
    for kind in ["missionary", "apostle", "inquisitor", "guru"] {
        let (mut g, start, _) = plain_board(6106);
        let (middle, beyond) = straight_line(&g, start);
        let spreader = g.spawn_unit(kind, 0, start);
        g.great_person_plots.insert(middle, 1);
        g.begin_turn(0);
        for at_war in [false, true] {
            if at_war {
                g.at_war.insert(pair(0, 1));
            }
            assert!(g.can_move(spreader, middle), "{kind}, at war: {at_war}");
            assert!(g.can_stop(spreader, middle), "{kind}, at war: {at_war}");
            assert!(
                g.reachable(spreader).contains(&middle),
                "{kind}: the flood agrees with the step, at war: {at_war}"
            );
            assert_eq!(
                g.path_to(spreader, beyond),
                Some(vec![middle, beyond]),
                "{kind}: and the route goes straight across, at war: {at_war}"
            );
        }
        g.apply(
            0,
            &Action::Move {
                unit: spreader,
                to: middle,
            },
        )
        .expect("a religious unit steps onto the Great Person's plot");
        assert_eq!(g.units[&spreader].pos, middle);
    }

    for kind in ["warrior", "builder"] {
        let (mut g, start, _) = plain_board(6106);
        let (middle, _) = straight_line(&g, start);
        let walker = g.spawn_unit(kind, 0, start);
        g.great_person_plots.insert(middle, 1);
        g.begin_turn(0);
        assert!(!g.can_move(walker, middle), "{kind} is still refused");
        assert!(!g.reachable(walker).contains(&middle), "{kind}");
        g.at_war.insert(pair(0, 1));
        assert!(!g.can_move(walker, middle), "{kind}, at war as well");
        assert!(!g.reachable(walker).contains(&middle), "{kind}, at war");
    }
}

/// A foreign Trader at peace is travelling its route and holds no tile: any
/// unit may finish on it, where a foreign Builder still refuses the arrival
/// (28 live games, December 23 and 24, 2026). At war nothing changes: a
/// soldier takes it by entering, and a civilian may not enter.
#[test]
fn a_foreign_trader_at_peace_does_not_hold_its_tile() {
    for kind in ["warrior", "builder", "settler"] {
        let (mut g, start, _) = plain_board(6106);
        let (middle, _) = straight_line(&g, start);
        let mover = g.spawn_unit(kind, 0, start);
        let other = g.spawn_unit("builder", 1, middle);
        g.begin_turn(0);
        assert!(!g.can_move(mover, middle), "{kind}: a Builder holds it");
        assert!(!g.can_stop(mover, middle), "{kind}: a Builder holds it");

        g.remove_unit(other);
        let trader = g.spawn_unit("trader", 1, middle);
        assert!(g.can_move(mover, middle), "{kind}: a Trader does not");
        assert!(g.can_stop(mover, middle), "{kind}: a Trader does not");
        assert!(
            g.reachable(mover).contains(&middle),
            "{kind}: the flood agrees with the step"
        );

        g.at_war.insert(pair(0, 1));
        assert_eq!(
            g.can_move(mover, middle),
            kind == "warrior",
            "{kind}: at war only a soldier enters"
        );
        g.at_war.remove(&pair(0, 1));

        g.apply(
            0,
            &Action::Move {
                unit: mover,
                to: middle,
            },
        )
        .expect("the step onto the Trader's tile is legal at peace");
        assert_eq!(g.units[&mover].pos, middle);
        assert_eq!(g.units[&trader].owner, 1, "{kind}: and takes nothing");
    }
}

/// Walking through a neighbour's undefended unit at peace takes nothing. A
/// capture is an act of war: until December 24, 2026 a soldier crossing a
/// peaceful Builder or Settler took it, and destroyed a Trader or a support
/// unit, because only the arrival asked about war and not the take-over.
#[test]
fn a_soldier_crossing_a_peaceful_unit_takes_nothing() {
    for kind in [
        "builder",
        "settler",
        "trader",
        "battering_ram",
        "archaeologist",
    ] {
        let (mut g, start, _) = plain_board(6106);
        let (middle, beyond) = straight_line(&g, start);
        let mover = g.spawn_unit("warrior", 0, start);
        let theirs = g.spawn_unit(kind, 1, middle);
        g.begin_turn(0);
        g.apply(
            0,
            &Action::MoveTo {
                unit: mover,
                to: beyond,
            },
        )
        .expect("peace permits the crossing");
        assert_eq!(g.units[&mover].pos, beyond, "{kind}");
        let unit = g.units.get(&theirs).expect("it is still on the board");
        assert_eq!((unit.owner, unit.pos), (1, middle), "{kind} is untouched");
    }
}

/// Native run civvis-20260909T055408Z, turns 9 and 12: a Roman warrior
/// crosses a neutral city-state warrior, then finishes on the next tile.
/// Peaceful occupancy blocks arrival, while war blocks the crossing itself.
#[test]
fn peaceful_units_allow_transit_but_hostile_units_block_it() {
    let (mut g, start, _) = plain_board(6106);
    let (middle, beyond) = straight_line(&g, start);
    let mover = g.spawn_unit("warrior", 0, start);
    let foreign = g.spawn_unit("warrior", 1, middle);
    g.begin_turn(0);

    assert!(g.can_pass(mover, start, middle));
    assert!(!g.can_move(mover, middle));
    assert!(!g.can_stop(mover, middle));
    assert!(!g.reachable(mover).contains(&middle));
    assert_eq!(g.path_to(mover, beyond), Some(vec![middle, beyond]));
    g.apply(
        0,
        &Action::MoveTo {
            unit: mover,
            to: beyond,
        },
    )
    .expect("peace permits transit through the neutral warrior");
    assert_eq!(g.units[&mover].pos, beyond);
    assert_eq!(g.units[&foreign].pos, middle);
    g.relocate(mover, start);
    g.units.get_mut(&mover).unwrap().moves_left = 2.0;

    g.at_war.insert(pair(0, 1));
    assert!(
        !g.can_pass(mover, start, middle),
        "nor at war — that tile is an attack, not a crossing"
    );
    assert!(!g.reachable(mover).contains(&beyond));

    // The capture case is untouched: a lone enemy civilian is taken by
    // entering its tile, which is an arrival and not a crossing.
    g.remove_unit(foreign);
    let civilian = g.spawn_unit("builder", 1, middle);
    assert!(g.can_move(mover, middle));
    g.apply(
        0,
        &Action::Move {
            unit: mover,
            to: middle,
        },
    )
    .expect("a military unit at war captures a lone civilian by entering");
    assert_eq!(g.units[&civilian].owner, 0);
}

// ------------------------------------------------------------------------ T7

/// The layers are the units' own. A civilian crosses a civilian and stops
/// beside it; a civilian and a military unit never contend at all.
#[test]
fn the_stacking_layers_decide_who_crosses_whom() {
    let (mut g, start, _) = plain_board(6107);
    let (middle, beyond) = straight_line(&g, start);
    let builder = g.spawn_unit("builder", 0, start);
    let other_builder = g.spawn_unit("builder", 0, middle);
    g.begin_turn(0);

    assert!(
        !g.can_stop(builder, middle),
        "two Builders contend for the civilian layer"
    );
    assert!(g.can_pass(builder, start, middle));

    // Replace the civilian in the way with a military unit: different layer,
    // so the tile is simply open.
    g.remove_unit(other_builder);
    g.spawn_unit("warrior", 0, middle);
    assert!(
        g.can_stop(builder, middle),
        "a Builder and a Warrior share a tile in the shipped game and here"
    );
    assert!(g.reachable(builder).contains(&middle));
    let _ = beyond;
}

// ------------------------------------------------------------------------ T9

/// ★★★ THE INVARIANT. However a walk ends — out of Movement, refused by a
/// linked escort, stopped by a zone of control — it never leaves two of one
/// player's units contending for one tile.
#[test]
fn a_walk_never_leaves_two_units_stacked() {
    for seed in [6201, 6202, 6203, 6204] {
        let (mut g, start, ring) = plain_board(seed);
        let mover = g.spawn_unit("warrior", 0, start);
        for (index, pos) in ring.iter().enumerate() {
            // A ring of our own units around the mover, so every direction it
            // could take is a crossing.
            if index % 2 == 0 {
                g.spawn_unit("warrior", 0, *pos);
            }
        }
        g.begin_turn(0);
        let targets: Vec<Pos> = g.wdisk(start, 3).into_iter().collect();
        for to in targets {
            let _ = g.apply(0, &Action::MoveTo { unit: mover, to });
            let at = g.units[&mover].pos;
            let same_layer = g
                .unit_ids_at(at)
                .iter()
                .filter(|id| **id != mover && g.units[id].owner == 0)
                .filter(|id| {
                    g.rules.units[g.units[id].kind].class
                        == g.rules.units[g.units[&mover].kind].class
                })
                .count();
            assert_eq!(
                same_layer, 0,
                "seed {seed}: a walk to {to:?} left the mover stacked at {at:?}"
            );
        }
    }
}

// ----------------------------------------------------------------------- T12

/// Two adjacent units of one player exchange tiles, and both pay for it.
#[test]
fn adjacent_friendly_units_swap_and_both_pay_the_step() {
    let (mut g, start, _) = plain_board(6301);
    let (middle, _) = straight_line(&g, start);
    let front = g.spawn_unit("warrior", 0, middle);
    let back = g.spawn_unit("warrior", 0, start);
    g.begin_turn(0);

    g.apply(
        0,
        &Action::Swap {
            unit: back,
            other: front,
        },
    )
    .expect("two adjacent warriors may exchange tiles");
    assert_eq!(g.units[&back].pos, middle);
    assert_eq!(g.units[&front].pos, start);
    assert_eq!(
        g.units[&back].moves_left, 1.0,
        "each half of a swap is a step and is charged like one"
    );
    assert_eq!(g.units[&front].moves_left, 1.0);
    assert!(!g.units[&front].fortified && !g.units[&back].fortified);
}

/// An escort takes its Builder along, if there is room for it.
#[test]
fn a_swap_moves_the_whole_formation() {
    let (mut g, start, _) = plain_board(6301);
    let (middle, _) = straight_line(&g, start);
    let front = g.spawn_unit("warrior", 0, middle);
    let back = g.spawn_unit("warrior", 0, start);
    let builder = g.spawn_unit("builder", 0, start);
    g.units.get_mut(&back).unwrap().linked_to = Some(builder);
    g.units.get_mut(&builder).unwrap().linked_to = Some(back);
    g.begin_turn(0);
    let swap = |g: &mut Game, unit, other| g.apply(0, &Action::Swap { unit, other });

    let mut crowded = g.clone();
    crowded.spawn_unit("settler", 0, middle);
    assert!(
        swap(&mut crowded, back, front).is_err(),
        "a Settler is there"
    );

    swap(&mut g, back, front).expect("the Builder comes along");
    for unit in [back, builder] {
        assert_eq!(g.units[&unit].pos, middle);
        assert_eq!(g.units[&unit].moves_left, 1.0);
    }
    assert_eq!(g.units[&front].pos, start);
    assert_eq!(g.units[&back].linked_to, Some(builder));
    // And back, asked of the one without a charge.
    swap(&mut g, front, back).expect("either may ask");
    assert_eq!(g.units[&builder].pos, start);
}

/// A levied soldier may stand on a Builder of its city-state's. The soldier that
/// takes its place may not.
#[test]
fn a_swap_puts_nobody_on_a_foreign_builder() {
    let (mut g, start, _) = plain_board(6301);
    let (middle, _) = straight_line(&g, start);
    let front = g.spawn_unit("warrior", 0, middle);
    let back = g.spawn_unit("warrior", 0, start);
    let foreign = g.spawn_unit("trader", 1, middle);
    g.begin_turn(0);
    let (unit, other) = (back, front);

    let mut crowded = g.clone();
    crowded.remove_unit(foreign);
    crowded.spawn_unit("builder", 1, middle);
    for (unit, other) in [(back, front), (front, back)] {
        assert!(crowded.apply(0, &Action::Swap { unit, other }).is_err());
    }
    assert_eq!(crowded.units[&back].pos, start);

    g.apply(0, &Action::Swap { unit, other })
        .expect("a Trader on its route holds no tile");
    assert_eq!(g.units[&back].pos, middle);
}

/// A swap is two moves, so a unit with nothing left cannot make one.
#[test]
fn a_swap_needs_movement_on_both_sides() {
    let (mut g, start, _) = plain_board(6302);
    let (middle, _) = straight_line(&g, start);
    let front = g.spawn_unit("warrior", 0, middle);
    let back = g.spawn_unit("warrior", 0, start);
    g.begin_turn(0);
    g.units.get_mut(&front).expect("the front unit").moves_left = 0.0;

    assert!(g
        .apply(
            0,
            &Action::Swap {
                unit: back,
                other: front
            }
        )
        .is_err());
    assert_eq!(g.units[&back].pos, start, "a refused swap moves nothing");
    assert_eq!(g.units[&front].pos, middle);
}

/// Units on different layers already share a tile, so there is nothing to
/// exchange and the swap is refused rather than silently doing a move.
#[test]
fn a_swap_across_stacking_layers_is_refused() {
    let (mut g, start, _) = plain_board(6303);
    let (middle, _) = straight_line(&g, start);
    let builder = g.spawn_unit("builder", 0, middle);
    let warrior = g.spawn_unit("warrior", 0, start);
    g.begin_turn(0);

    assert!(g
        .apply(
            0,
            &Action::Swap {
                unit: warrior,
                other: builder
            }
        )
        .is_err());
    assert_eq!(g.units[&warrior].pos, start);
    assert!(
        g.can_move(warrior, middle),
        "it did not need a swap: that tile was open to it all along"
    );
}

/// A swap belongs to one player. It is not a way to displace somebody else's
/// unit, at peace or at war.
#[test]
fn a_swap_never_touches_a_foreign_unit() {
    let (mut g, start, _) = plain_board(6304);
    let (middle, _) = straight_line(&g, start);
    let foreign = g.spawn_unit("warrior", 1, middle);
    let mine = g.spawn_unit("warrior", 0, start);
    g.at_war.insert(pair(0, 1));
    g.begin_turn(0);

    assert!(g
        .apply(
            0,
            &Action::Swap {
                unit: mine,
                other: foreign
            }
        )
        .is_err());
    assert_eq!(g.units[&mine].pos, start);
    assert_eq!(g.units[&foreign].pos, middle);
}

// ----------------------------------------------------------------------- T13

/// The reading a watcher is shown for somebody else's unit is unchanged by any
/// of this: it already passed units, and it still stops at zone of control.
#[test]
fn the_threat_reading_still_passes_everything() {
    let (mut g, start, _) = plain_board(6401);
    let (middle, beyond) = straight_line(&g, start);
    let mover = g.spawn_unit("warrior", 0, start);
    g.spawn_unit("warrior", 1, middle);
    g.begin_turn(0);

    assert!(
        g.threat_reach(mover).contains(&middle) && g.threat_reach(mover).contains(&beyond),
        "a threat envelope reads through whatever is parked in the way, ours or theirs"
    );
    assert!(
        !g.reachable(mover).contains(&middle),
        "the threat envelope includes occupied tiles that are not legal arrivals"
    );
}

// ----------------------------------------------------------------------- T11

/// ★★★★ THE REASON THIS MATTERS AT THE BOARD. A column in a one-tile defile
/// has no legal step at all under the old rule: each unit's only way forward
/// holds the unit in front of it, so the whole column stands still for the
/// rest of the game. Here the controller walks the rear unit through its own
/// column and out the far end, which is one order (`MoveTo`) and never one
/// step.
#[test]
fn the_controller_files_a_column_through_a_defile() {
    let (mut g, start, _) = plain_board(6501);
    // A one-tile-wide corridor: everything that is not the line is mountain.
    let mut line = vec![start];
    let mut cursor = start;
    let mut previous: Option<Pos> = None;
    for _ in 0..5 {
        let step = g
            .nbrs(cursor)
            .into_iter()
            .find(|pos| {
                Some(*pos) != previous
                    && !line.contains(pos)
                    && line.iter().all(|held| g.wdist(*held, *pos) >= 1)
                    && g.wdist(start, *pos) == line.len() as i32
            })
            .expect("the controlled map continues the corridor");
        previous = Some(cursor);
        cursor = step;
        line.push(step);
    }
    let corridor: std::collections::BTreeSet<Pos> = line.iter().copied().collect();
    for pos in g.wdisk(start, 6) {
        if !corridor.contains(&pos) {
            g.map.tiles.get_mut(&pos).expect("a tile").terrain = crate::name!("mountain");
        }
    }
    let target = *line.last().expect("the corridor has an end");

    // Three horsemen nose to tail, the rear one ordered forward. Four
    // movement points: enough to cross both and arrive, and not enough to
    // make the arrival free.
    let front = g.spawn_unit("horseman", 0, line[2]);
    let middle_unit = g.spawn_unit("horseman", 0, line[1]);
    let rear = g.spawn_unit("horseman", 0, line[0]);
    g.begin_turn(0);

    assert!(
        g.nbrs(line[0])
            .into_iter()
            .filter(|pos| corridor.contains(pos))
            .all(|pos| !g.can_move(rear, pos)),
        "the fixture is a real defile: the rear unit has no single legal step forward"
    );

    let ai = crate::ai::BasicAi::new();
    let moved = ai.step_toward_range(&mut g, 0, rear, target, 0);

    assert!(
        moved,
        "the rear unit advances through its own column instead of standing still"
    );
    assert_eq!(
        g.units[&rear].pos, line[4],
        "it crosses both units in front and spends the rest of its movement \
         advancing, exactly as a walk ordered to a distant tile does"
    );
    assert_eq!(
        g.units[&rear].moves_left, 0.0,
        "and it paid a movement point for every tile, crossings included"
    );
    assert_eq!(
        g.units[&middle_unit].pos, line[1],
        "the column does not shuffle"
    );
    assert_eq!(g.units[&front].pos, line[2]);
}

// ----------------------------------------------------------------------- T14

/// The affordance a browser's "go there" and a controller's march both need,
/// asked directly: where does a unit walk when the way forward is blocked by
/// nothing but its own column?
///
/// The negative half is the load-bearing one. This must stay silent on an
/// ordinary march, or it stops being a pass-through and becomes a second,
/// quieter mover competing with the router.
#[test]
fn the_pass_through_destination_answers_for_own_and_peaceful_units() {
    let (mut g, start, _) = plain_board(6601);
    let (middle, beyond) = straight_line(&g, start);
    let mover = g.spawn_unit("warrior", 0, start);
    g.begin_turn(0);

    assert_eq!(
        g.pass_through_destination(mover, beyond, 0),
        None,
        "open ground is the router's business, not this one's"
    );

    let friend = g.spawn_unit("warrior", 0, middle);
    assert_eq!(
        g.pass_through_destination(mover, beyond, 0),
        Some(beyond),
        "with one of ours in the way the answer is the tile past it"
    );

    g.remove_unit(friend);
    g.spawn_unit("warrior", 1, middle);
    assert_eq!(
        g.pass_through_destination(mover, beyond, 0),
        Some(beyond),
        "the controller also crosses a peaceful foreign unit"
    );
    g.at_war.insert(pair(0, 1));
    assert_eq!(
        g.pass_through_destination(mover, beyond, 0),
        None,
        "a hostile unit still blocks the crossing"
    );
}

/// Transit must not turn a one-point move into an illegal occupied arrival.
#[test]
fn peaceful_transit_requires_movement_to_leave_and_preserves_closed_borders() {
    let (mut g, start, _) = plain_board(61061);
    let (middle, beyond) = straight_line(&g, start);
    let mover = g.spawn_unit("warrior", 0, start);
    g.spawn_unit("warrior", 1, middle);
    g.begin_turn(0);
    g.units.get_mut(&mover).unwrap().moves_left = 1.0;
    assert!(!g.reachable(mover).contains(&middle));
    assert!(!g.reachable(mover).contains(&beyond));
    g.units.get_mut(&mover).unwrap().moves_left = 2.0;
    assert_eq!(g.path_to(mover, beyond), Some(vec![middle, beyond]));
    g.closed_borders.insert(middle);
    assert!(!g.can_pass(mover, start, middle));
}

/// The neutral unit must not hide an enemy occupant on the same plot.
#[test]
fn peaceful_transit_does_not_mask_a_hostile_occupant() {
    let (mut g, start, _) = plain_board(61062);
    let (middle, _) = straight_line(&g, start);
    let mover = g.spawn_unit("warrior", 0, start);
    g.spawn_unit("warrior", 1, middle);
    let hostile = g.spawn_unit("warrior", 0, middle);
    // Add a third owner using an existing player value for this controlled board.
    let mut player = g.players[1].clone();
    player.id = 2;
    g.players.push(player);
    g.units.get_mut(&hostile).unwrap().owner = 2;
    g.at_war.insert(pair(0, 2));
    g.begin_turn(0);
    assert!(!g.can_pass(mover, start, middle));
}

/// **The rule.** A mountain is impassable, whatever its owner may build on it
/// or has built. The Ski Resort, the Mountain Tunnel and Qhapaq Ñan are built
/// from the next tile (`BuildOnAdjacentPlot`), and a unit goes through a tunnel
/// without ever standing on it (`movement/tunnels/tests.rs`).
#[test]
fn no_unlock_lets_a_unit_climb_a_bare_mountain() {
    let (mut g, start, _) = plain_board(6_109);
    let (peak, beyond) = straight_line(&g, start);
    g.map.tiles.get_mut(&peak).unwrap().terrain = crate::name!("mountain");
    g.players[0].civ = "Inca".to_string();
    g.players[0].techs.insert(crate::name!("chemistry"));
    for civic in ["foreign_trade", "professional_sports"] {
        g.players[0].civics.insert(Name::new(civic));
    }
    let builder = g.spawn_unit("builder", 0, start);
    let engineer = g.spawn_unit("military_engineer", 0, start);
    g.begin_turn(0);
    for unit in [builder, engineer] {
        assert!(!g.can_move(unit, peak));
        let step = g.route_step(unit, beyond, 0).expect("a way around");
        assert_ne!(step, peak, "the route goes round");
    }
    g.map.tiles.get_mut(&peak).unwrap().improvement = Some(crate::name!("qhapaq_nan"));
    assert!(!g.can_move(builder, peak));
}

/// Ground closed to the observing seat stops that seat's units and no one
/// else's: a Barbarian is at war with every owner and walks in.
#[test]
fn closed_ground_binds_only_the_observing_seat() {
    let (mut g, start, _) = plain_board(61063);
    let (middle, _) = straight_line(&g, start);
    let ours = g.spawn_unit("warrior", 0, start);
    let theirs = g.spawn_unit("warrior", 1, start);
    g.begin_turn(0);
    g.closed_borders.insert(middle);
    g.mark_observed_by(0);
    assert!(
        !g.can_move(ours, middle),
        "our closed ground stops our unit"
    );
    assert!(!g.reachable(ours).contains(&middle));
    g.units.get_mut(&theirs).unwrap().moves_left = 2.0;
    assert!(
        g.can_move(theirs, middle),
        "it is not closed to the other seat"
    );
    assert!(g.reachable(theirs).contains(&middle));
}

/// The Logistics card counts the land of a city-state we are suzerain of as our
/// own, and no other foreign land.
#[test]
fn logistics_counts_the_land_of_a_city_state_we_lead() {
    let mut game = Game::new_full(2, 24, 16, 3_301, 120, 0, false);
    for pid in 0..2 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        game.found_city_for(pid, game.units[&settler].pos, None);
    }
    game.players[1].is_minor = true;
    game.players[0].policies.insert(crate::name!("logistics"));
    let theirs = game.player_city_ids(1)[0];
    let beside = game.nbrs(game.cities[&theirs].pos)[0];
    game.map.tiles.get_mut(&beside).unwrap().terrain = crate::name!("plains");
    assert_eq!(game.map.tiles[&beside].owner_city, Some(theirs));
    let warrior = game.spawn_unit("warrior", 0, beside);
    assert_eq!(
        game.unit_turn_moves_model(warrior),
        2.0,
        "a stranger's land"
    );
    // In place of the one that meeting the city-state gave.
    game.players[0].envoys = vec![(1, 6)];
    assert_eq!(game.suzerain_of(1), Some(0));
    assert_eq!(
        game.unit_turn_moves_model(warrior),
        3.0,
        "a city-state we lead"
    );
    game.reset_player_units_for_turn(0);
    assert_eq!(
        game.units[&warrior].moves_left, 3.0,
        "and the turn grants it"
    );
    game.players[0].policies.remove(&crate::name!("logistics"));
    assert_eq!(game.unit_turn_moves_model(warrior), 2.0, "without the card");
}

/// Open ground for a Heavy Chariot, a Tank and Egypt's chariot: flat land that
/// no feature slows, and any city, on Hills too.
#[test]
fn a_chariot_is_fast_from_flat_ground_and_from_every_city_but_not_from_marsh() {
    let (mut game, center, ring) = plain_board(3_302);
    for (kind, base, bonus) in [
        ("heavy_chariot", 2.0, 1.0),
        ("tank", 4.0, 1.0),
        ("maryannu_chariot_archer", 2.0, 2.0),
    ] {
        let uid = game.spawn_unit(kind, 0, ring[0]);
        for (feature, hills, open) in [
            (None, false, true),
            (None, true, false),
            (Some("floodplains"), false, true),
            (Some("marsh"), false, false),
            (Some("forest"), false, false),
            (Some("jungle"), false, false),
        ] {
            let tile = game.map.tiles.get_mut(&ring[0]).unwrap();
            tile.feature = feature.map(Name::new);
            tile.hills = hills;
            assert_eq!(
                game.unit_base_max_moves(uid),
                if open { base + bonus } else { base },
                "{kind} on {feature:?}, hills {hills}"
            );
        }
        game.remove_unit(uid);
    }
    game.found_city_for(0, center, None);
    game.map.tiles.get_mut(&center).unwrap().hills = true;
    let tank = game.spawn_unit("tank", 0, center);
    assert_eq!(game.unit_base_max_moves(tank), 5.0, "a city on Hills");
}

/// `unit` at `at` has `expected` Movement, however the engine asks.
fn assert_allowance(game: &Game, unit: u32, at: Pos, expected: f64, what: &str) {
    assert_eq!(game.unit_base_max_moves_at(unit, at), expected, "{what}");
    let step = game.step_position(&game.units[&unit], at);
    assert_eq!(
        game.flood_allowance(unit)(step),
        expected,
        "{what}, in a flood"
    );
}

/// `TRIEU_FRIENDLY_MOVEMENT` 2 and `TRIEU_UNFRIENDLY_MOVEMENT` 1.
#[test]
fn vietnam_is_faster_in_woods_rainforest_and_marsh_and_most_at_home() {
    let (mut game, center, ring) = plain_board(3_303);
    game.players[0].civ = "Vietnam".to_string();
    game.found_city_for(0, center, None);
    let home = ring[0];
    let abroad = *game
        .map
        .tiles
        .iter()
        .find(|(_, tile)| tile.owner_city.is_none())
        .expect("land nobody owns")
        .0;
    for kind in ["warrior", "builder", "settler", "trader"] {
        let unit = game.spawn_unit(kind, 0, home);
        let rival = game.spawn_unit(kind, 1, abroad);
        let base = game.rules.units[kind].moves;
        for feature in ["forest", "jungle", "marsh"] {
            for tile in [home, abroad] {
                game.map.tiles.get_mut(&tile).unwrap().feature = Some(Name::new(feature));
            }
            assert_allowance(&game, unit, home, base + 2.0, "at home");
            assert_allowance(&game, unit, abroad, base + 1.0, "abroad");
            assert_allowance(&game, rival, abroad, base, "Rome");
        }
        for tile in [home, abroad] {
            game.map.tiles.get_mut(&tile).unwrap().feature = None;
        }
        assert_allowance(&game, unit, home, base, "open ground");
        game.remove_unit(unit);
        game.remove_unit(rival);
    }
}

/// `LONGSHIP_FASTER_COAST` 1 and `BERSERKER_FASTER_ENEMY_TERRITORY` 2.
#[test]
fn a_longship_is_faster_on_the_coast_and_a_berserker_on_an_enemys_land() {
    let (mut game, center, ring) = plain_board(3_304);
    game.map.tiles.get_mut(&ring[0]).unwrap().terrain = crate::name!("coast");
    game.map.tiles.get_mut(&ring[1]).unwrap().terrain = crate::name!("ocean");
    let longship = game.spawn_unit("viking_longship", 0, ring[0]);
    let galley = game.spawn_unit("galley", 0, ring[1]);
    assert_allowance(&game, longship, ring[0], 4.0, "a Longship on the coast");
    assert_allowance(&game, longship, ring[1], 3.0, "a Longship on Ocean");
    assert_allowance(&game, galley, ring[0], 3.0, "a Galley on the coast");

    let theirs = ring[3];
    game.found_city_for(1, center, None);
    let berserker = game.spawn_unit("berserker", 0, theirs);
    assert_allowance(&game, berserker, theirs, 2.0, "a rival's land at peace");
    game.at_war.insert(pair(0, 1));
    assert_allowance(&game, berserker, theirs, 4.0, "an enemy's land");
    game.map.tiles.get_mut(&theirs).unwrap().owner_city = None;
    assert_allowance(&game, berserker, theirs, 2.0, "nobody's land");
}

/// `EFFECT_ADJUST_UNIT_IGNORE_SHORES`, and Phoenicia's Settlers at sea.
#[test]
fn who_boards_and_lands_for_free() {
    for (civ, kind, free, embarked) in [
        ("Phoenicia", "settler", true, 4.0),
        ("Phoenicia", "warrior", false, 2.0),
        ("Rome", "settler", false, 2.0),
        ("England", "redcoat", true, 2.0),
        ("Indonesia", "missionary", true, 2.0),
        ("Indonesia", "warrior", false, 2.0),
        ("Norway", "warrior", true, 2.0),
        ("Norway", "settler", true, 2.0),
    ] {
        let (mut game, center, ring) = plain_board(3_305);
        game.players[0].civ = civ.to_string();
        game.map.tiles.get_mut(&ring[0]).unwrap().terrain = crate::name!("coast");
        let unit = game.spawn_unit(kind, 0, center);
        let price = if free { 1.0 } else { 3.0 };
        assert_eq!(
            game.unit_step_cost(unit, center, ring[0]),
            price,
            "{civ} {kind} boards"
        );
        assert_eq!(
            game.unit_step_cost(unit, ring[0], center),
            price,
            "{civ} {kind} lands"
        );
        assert_allowance(
            &game,
            unit,
            ring[0],
            embarked,
            &format!("{civ} {kind} at sea"),
        );
    }
}

/// Norway lands for free, but on no more Movement than the unit has ashore: all 90
/// landings and 29 boardings in 140 recorded games. A Builder told to land on
/// Woods and build there the same turn stood on them with none left. Phoenicia's
/// Settlers keep the 2 they have at sea (8 landings).
#[test]
fn a_free_landing_leaves_what_the_recorded_games_show() {
    for (civ, kind, feature, to_sea, start, left) in [
        ("Norway", "builder", Some("forest"), false, 6.0, 0.0),
        ("Norway", "builder", Some("jungle"), false, 6.0, 0.0),
        ("Norway", "builder", None, false, 6.0, 1.0),
        ("Norway", "spec_ops", None, false, 6.0, 2.0),
        ("Norway", "missionary", None, true, 4.0, 1.0),
        ("Phoenicia", "settler", Some("jungle"), false, 4.0, 2.0),
    ] {
        let what = format!("{civ} {kind} {feature:?}");
        let (mut game, land, ring) = plain_board(3_307);
        game.players[0].civ = civ.to_string();
        game.found_city_for(0, ring[3], None);
        let sea = ring[0];
        game.map.tiles.get_mut(&sea).unwrap().terrain = crate::name!("coast");
        let tile = game.map.tiles.get_mut(&land).unwrap();
        tile.feature = feature.map(Name::new);
        game.players[0].techs.insert(crate::name!("shipbuilding"));
        if feature == Some("forest") {
            game.players[0].techs.insert(crate::name!("construction"));
        }
        let (from, to) = if to_sea { (land, sea) } else { (sea, land) };
        let unit = game.spawn_unit(kind, 0, from);
        game.units.get_mut(&unit).unwrap().moves_left = start;

        let flood = game.flow(unit, from, start).into_iter();
        let flood = flood.filter(|(pos, _)| *pos == to).map(|(_, left)| left);
        assert_eq!(flood.collect::<Vec<_>>(), [left], "{what}, in a flood");
        game.apply(0, &Action::MoveTo { unit, to }).unwrap();
        assert_eq!(game.units[&unit].pos, to, "{what}");
        assert_eq!(game.units[&unit].moves_left, left, "{what}");
        if feature == Some("forest") {
            let improvement = crate::name!("lumber_mill");
            let mill = Action::Improve { unit, improvement };
            assert!(!game.legal_actions(0).contains(&mill), "{what}");
            game.units.get_mut(&unit).unwrap().moves_left = 2.0;
            assert!(game.legal_actions(0).contains(&mill), "{what} next turn");
        }
    }
}

/// `SUPPLY_CONVOY_MOVEMENT_REQUIREMENTS`.
#[test]
fn a_supply_convoy_speeds_up_land_units_and_no_ship() {
    let (mut game, center, ring) = plain_board(3_306);
    game.map.tiles.get_mut(&ring[0]).unwrap().terrain = crate::name!("coast");
    game.map.tiles.get_mut(&ring[2]).unwrap().terrain = crate::name!("coast");
    let infantry = game.spawn_unit("infantry", 0, ring[1]);
    let embarked = game.spawn_unit("infantry", 0, ring[0]);
    let ship = game.spawn_unit("battleship", 0, ring[2]);
    let before = [infantry, embarked, ship].map(|unit| game.unit_max_moves(unit));
    game.spawn_unit("supply_convoy", 0, center);
    let after = [infantry, embarked, ship].map(|unit| game.unit_max_moves(unit));
    assert_eq!(after[0], before[0] + 1.0, "beside it on land");
    assert_eq!(after[1], before[1] + 1.0, "beside it at sea, embarked");
    assert_eq!(after[2], before[2], "a ship");
}

/// `plain_board` with the two players at war, and a city of the second one far
/// off, so that losing its units does not end the game.
fn war_board(seed: u64) -> (Game, Pos, Vec<Pos>) {
    let (mut g, center, ring) = plain_board(seed);
    let far = g.map.tiles.keys().copied();
    let far = far.max_by_key(|pos| (g.wdist(*pos, center), *pos)).unwrap();
    g.found_city_for(1, far, None);
    g.at_war.insert((0, 1));
    (g, center, ring)
}

#[test]
fn a_captured_civilian_keeps_a_linked_one_off_its_tile() {
    for guarded in [false, true] {
        let (mut g, center, ring) = war_board(91_752);
        let soldier = g.spawn_unit("swordsman", 0, ring[0]);
        let settler = g.spawn_unit("settler", 0, ring[0]);
        g.units.get_mut(&soldier).unwrap().linked_to = Some(settler);
        g.units.get_mut(&settler).unwrap().linked_to = Some(soldier);
        let victim = g.spawn_unit("warrior", 1, center);
        g.units.get_mut(&victim).unwrap().hp = 1;
        let builder = guarded.then(|| g.spawn_unit("builder", 1, center));
        let attack = Action::Attack {
            unit: soldier,
            target: center,
        };
        g.apply(0, &attack).unwrap();
        assert!(!g.units.contains_key(&victim));
        assert_eq!(g.units[&soldier].pos, center);
        if let Some(builder) = builder {
            assert_eq!(
                (g.units[&builder].owner, g.units[&builder].pos),
                (0, center)
            );
            assert_eq!(g.units[&settler].pos, ring[0]);
            assert_eq!(g.units[&soldier].linked_to, None);
            assert_eq!(g.units[&settler].linked_to, None);
        } else {
            assert_eq!(g.units[&settler].pos, center);
            assert_eq!(g.units[&soldier].linked_to, Some(settler));
        }
    }
}

#[test]
fn a_death_robot_takes_civilians_at_sea_and_an_embarked_unit_does_not() {
    for (kind, takes) in [("giant_death_robot", true), ("swordsman", false)] {
        let (mut g, center, ring) = war_board(91_753);
        g.map.tiles.get_mut(&center).unwrap().terrain = crate::name!("coast");
        g.players[0].techs.insert(crate::name!("shipbuilding"));
        let mover = g.spawn_unit(kind, 0, ring[0]);
        assert!(g.can_move(mover, center), "{kind} crosses an empty coast");
        let builder = g.spawn_unit("builder", 1, center);
        assert_eq!(g.can_move(mover, center), takes, "{kind}");
        // Each route search has the step's rule.
        assert_eq!(g.path_to(mover, center).is_some(), takes, "{kind}");
        let unit = &g.units[&mover];
        let [from, to] = [ring[0], center].map(|pos| g.map.tiles.index_of(pos).unwrap());
        let tiles = &g.map.tiles;
        let passes = g.neighbor_passer_indexed_for(unit, false);
        let (start, end) = (&tiles[&ring[0]], &tiles[&center]);
        assert_eq!(passes(from, to, start, end), takes, "{kind}");
        let reached = g.flow_past(mover, ring[0], 20.0, false);
        let at_sea = reached.iter().any(|(pos, _)| *pos == center);
        assert_eq!(at_sea, takes, "{kind}");
        drop(passes);
        if !takes {
            continue;
        }
        let balloon = g.spawn_unit("observation_balloon", 1, center);
        let ship = g.spawn_unit("galley", 1, center);
        g.units.get_mut(&ship).unwrap().hp = 1;
        let attack = Action::Attack {
            unit: mover,
            target: center,
        };
        g.apply(0, &attack).unwrap();
        assert_eq!(g.units[&mover].pos, center);
        assert_eq!(g.units[&builder].owner, 0);
        assert!(!g.units.contains_key(&balloon) && !g.units.contains_key(&ship));
    }
}
