//! Focused tests for the capture forecast (`advanced/assault_forecast.rs`)
//! and the two genes that read it.
//!
//! The board is open grassland: our city in the west at (2, 8); player 1, at
//! war with us, holds the city at [`TARGET`] with the walls and the defence
//! each test poses.

use super::*;
use crate::ai::advanced::siege_train::SiegeStage;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use crate::ai::advanced::{GrandStrategy, StrategicPlan};
use crate::ai::Ai;
use crate::game::Action;
use crate::reasoning::Journal;
use std::sync::Arc;

const TARGET: Pos = (18, 8);

/// Our city at (2, 8) and player 1's at [`TARGET`], at war, turn 80. The
/// target's walls are `walls` (also its maximum) and its defence `defence`.
fn front(walls: i32, defence: f64) -> (Game, u32) {
    let mut g = Game::new_full(2, 36, 22, 4_175, 300, 0, false);
    let ids: Vec<_> = g.units.keys().copied().collect();
    for id in ids {
        g.remove_unit(id);
    }
    g.barb_camps.clear();
    g.barb_naval_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = None;
    }
    g.found_city_for(0, (2, 8), None);
    let target = g.found_city_for(1, TARGET, None);
    {
        let city = g.cities.get_mut(&target).unwrap();
        if walls > 0 {
            city.buildings.push(crate::name!("walls"));
        }
        city.wall_hp = walls;
    }
    Arc::make_mut(&mut g.observed_city_max_wall_hp).insert(target, walls);
    Arc::make_mut(&mut g.observed_city_strength).insert(target, defence);
    for pid in 0..2 {
        g.players[pid].met.insert(1 - pid);
    }
    g.record_contact(0, 1);
    g.at_war.insert((0, 1));
    g.current = 0;
    g.turn = 80;
    (g, target)
}

/// Land tiles exactly `distance` from the target, west side first.
fn ring(g: &Game, distance: i32) -> Vec<Pos> {
    let mut tiles: Vec<Pos> = g
        .wring(TARGET, distance)
        .into_iter()
        .filter(|pos| g.map.get(*pos).is_some() && g.city_at(*pos).is_none())
        .collect();
    tiles.sort_by_key(|pos| (pos.0, pos.1));
    tiles
}

/// `kinds` spawned for player 0 on free tiles `distance` from the target.
fn army(g: &mut Game, kinds: &[&str], distance: i32) -> Vec<u32> {
    let free: Vec<Pos> = ring(g, distance)
        .into_iter()
        .filter(|pos| g.unit_ids_at(*pos).is_empty())
        .collect();
    kinds
        .iter()
        .zip(free)
        .map(|(kind, pos)| g.spawn_test_unit(kind, 0, pos))
        .collect()
}

fn forecast(g: &Game, cid: u32, force: &[u32]) -> AssaultForecast {
    AdvancedAi::new()
        .assault_forecast(g, 0, cid, force)
        .expect("a city at war reads")
}

fn plan_against(g: &Game, cid: u32) -> StrategicPlan {
    StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: Some(cid),
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: g.turn,
    }
}

/// Every unit of `pid` through the siege doctrine, as the ladder loops a
/// unit while it acts (`siege_train`'s own test driver).
fn play(ai: &mut AdvancedAi, g: &mut Game, pid: usize, plan: &StrategicPlan) {
    ai.rebuild_force_groups(g, pid, plan);
    let mut ids = g.player_unit_ids(pid);
    ids.sort_unstable();
    for uid in ids {
        for _ in 0..8 {
            if !g.units.contains_key(&uid) || g.units[&uid].moves_left <= 0.0 {
                break;
            }
            if ai.force_groups_dirty {
                ai.rebuild_force_groups(g, pid, plan);
                ai.force_groups_dirty = false;
            }
            match ai.siege_doctrine_step(g, pid, uid, plan) {
                Some(true) => {}
                _ => break,
            }
        }
    }
}

fn end_round(g: &mut Game) {
    assert!(g.apply(0, &Action::EndTurn).is_ok());
    assert!(g.apply(1, &Action::EndTurn).is_ok());
    assert_eq!(g.current, 0);
}

fn siege_seat() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_siege_train();
    ai.enable_siege_needs_a_breaker();
    ai
}

#[test]
fn both_genes_ship_off() {
    opt_in_off_in_both_controllers("assault-forecast-is-read", |ai| ai.assault_forecast_is_read);
    opt_in_off_in_both_controllers("siege-goes-on-the-forecast", |ai| {
        ai.siege_goes_on_the_forecast
    });
    let mut ai = AdvancedAi::new();
    assert!(!ai.assault_forecast_read());
    ai.enable_siege_goes_on_the_forecast();
    assert!(
        ai.assault_forecast_read(),
        "the go gene implies the reading"
    );
}

#[test]
fn one_empty_tank_does_not_set_the_recovery_of_the_whole_army() {
    let (mut g, cid) = front(0, 30.0);
    let tank = g.spawn_test_unit("tank", 0, (16, 8));
    let warrior = g.spawn_test_unit("warrior", 0, (16, 9));
    let enemy_tank = g.spawn_test_unit("tank", 1, (20, 8));
    let enemy_warrior = g.spawn_test_unit("warrior", 1, (20, 9));
    for uid in [tank, warrior, enemy_tank, enemy_warrior] {
        let unit = g.units.get_mut(&uid).unwrap();
        unit.hp = 50;
        unit.acted = false;
    }
    for pid in 0..2 {
        g.players[pid]
            .strategic_resources
            .insert(crate::name!("oil"), 0.0);
    }
    let members = [tank, warrior];
    let defenders = [enemy_warrior, enemy_tank];
    let empty = signature(&g, 0, &members, &defenders);
    let check = |g: &Game, ours: &[u32], theirs: &[u32]| {
        let layout = pose_layout(g, 0, cid, ours, theirs, &[], &BTreeMap::new()).unwrap();
        let battle = &layout.posed;
        let cached = CorpsPoseCache::new(g, 0, cid, &[], theirs)
            .unwrap()
            .pose_subset(ours)
            .unwrap();
        assert_eq!(cached.board.heal, battle.board.heal);
        assert_eq!(cached.board.supplied, battle.board.supplied);
        assert_eq!(layout.ids.len(), 4);
        let mut sim = Sim::new(&battle.board, &battle.state, Weights::default(), None);
        sim.begin_side(OURS);
        sim.begin_side(THEIRS);
        for (i, uid) in layout.ids.iter().copied().enumerate() {
            assert_eq!(
                i32::from(sim.s.units[i].hp),
                50 + g.unit_heal_rate(uid),
                "soldier {uid} on a mixed front"
            );
        }
    };
    assert_eq!(g.unit_heal_rate(tank), 0);
    assert!(g.unit_heal_rate(warrior) > 0);
    check(&g, &members, &defenders);
    check(&g, &[warrior, tank], &[enemy_tank, enemy_warrior]);
    g.players[0]
        .strategic_resources
        .insert(crate::name!("oil"), 1.0);
    assert!(g.unit_heal_rate(tank) > 0);
    assert_ne!(empty, signature(&g, 0, &members, &defenders));
    check(&g, &members, &defenders);
}

#[test]
fn a_reinforcement_can_be_the_first_soldier_with_supplies() {
    let (mut g, cid) = front(0, 30.0);
    let tank = g.spawn_test_unit("tank", 0, (16, 8));
    g.players[0]
        .strategic_resources
        .insert(crate::name!("oil"), 0.0);
    let mut layout = pose_layout(&g, 0, cid, &[tank], &[], &[], &BTreeMap::new()).unwrap();
    let extra_tank = g.spawn_test_unit("tank", 0, (16, 9));
    let warrior = g.spawn_test_unit("warrior", 0, (17, 9));
    let extras = [(ShortOf::Taker, extra_tank), (ShortOf::Taker, warrior)];
    extend_posed_with_extras(&mut layout, &g, &extras);
    let expected = pose(&g, 0, cid, &[tank], &[], &extras, &BTreeMap::new()).unwrap();
    let board = &layout.posed.board;
    assert_eq!(board.supplied, [false, false, true]);
    assert_eq!(board.heal, expected.board.heal);
    assert!(board.heal.iter().any(|rates| rates[OURS as usize] > 0));
}

#[test]
fn an_open_city_before_enough_melee_reads_high() {
    let (mut g, cid) = front(0, 20.0);
    let force = army(&mut g, &["swordsman"; 4], 2);
    let read = forecast(&g, cid, &force);
    assert_eq!((read.present, read.arriving), (4, 0));
    assert!(
        read.p() >= 0.8,
        "an open city before four Swordsmen: {read:?}"
    );
    assert!(read.within(4) >= 0.5, "and soon: {read:?}");
    for k in 1..HORIZON {
        assert!(read.within(k) <= read.within(k + 1), "a curve: {read:?}");
    }
}

#[test]
fn four_hundred_walls_and_no_breaker_read_near_zero() {
    let (mut g, cid) = front(400, 40.0);
    g.spawn_test_unit("spearman", 1, TARGET);
    let mut force = army(&mut g, &["swordsman"; 6], 2);
    force.extend(army(&mut g, &["archer", "archer"], 3));
    let read = forecast(&g, cid, &force);
    assert!(
        read.p() <= 0.05,
        "400 walls, nothing to open them: {read:?}"
    );
}

/// Live t100 (the -c2 brief): 771 military against 197 sat in `stage`
/// before a 100-wall city of defence 67 while our best unit was 35-36
/// strength. A defence over our best unit reads near zero however many
/// bodies stand there.
#[test]
fn a_defence_over_our_best_unit_reads_near_zero_whatever_the_bodies() {
    let (mut g, cid) = front(100, 67.0);
    g.spawn_test_unit("line_infantry", 1, TARGET);
    let mut force = army(&mut g, &["swordsman"; 6], 2);
    force.extend(army(&mut g, &["horseman"; 4], 3));
    force.extend(army(&mut g, &["catapult", "catapult"], 3));
    let read = forecast(&g, cid, &force);
    assert!(read.p() <= 0.05, "defence 67 against 35-36: {read:?}");
}

#[test]
fn the_forecast_grows_with_the_force() {
    let mut last = -1.0f32;
    let mut first = None;
    for size in 1..=5 {
        let (mut g, cid) = front(0, 30.0);
        let force = army(&mut g, &vec!["swordsman"; size], 2);
        let p = forecast(&g, cid, &force).p();
        assert!(
            p + 0.03 >= last,
            "{size} Swordsmen read {p}, fewer read {last}"
        );
        last = last.max(p);
        first.get_or_insert(p);
    }
    assert!(
        last - first.unwrap() >= 0.3,
        "five Swordsmen read well over one: {first:?} -> {last}"
    );
}

/// One gun and four Swordsmen: every 100 of wall is about three more shots
/// before the melee may go in, so the chance within eight turns falls as
/// the walls rise.
#[test]
fn the_forecast_falls_with_the_walls() {
    let mut reads = Vec::new();
    for walls in [0, 100, 200, 400] {
        let (mut g, cid) = front(walls, 30.0);
        let mut force = army(&mut g, &["swordsman"; 4], 2);
        force.extend(army(&mut g, &["catapult"], 3));
        reads.push((walls, forecast(&g, cid, &force).within(8)));
    }
    for pair in reads.windows(2) {
        assert!(
            pair[1].1 <= pair[0].1 + 0.03,
            "more walls never read higher: {reads:?}"
        );
    }
    assert!(reads[0].1 >= reads[3].1 + 0.3, "{reads:?}");
}

/// The original ordered search. Keep every arrival and ask the game
/// separately about each edge, even where a cheaper walk already exists.
fn routes_pricing_every_edge(
    g: &Game,
    rep: u32,
    center: Pos,
    wanted: &[Pos],
    reach: i32,
) -> BTreeMap<Pos, (u32, Pos)> {
    let mut best: BTreeMap<Pos, (u32, Pos)> = BTreeMap::new();
    let mut heap: BinaryHeap<Reverse<(u32, Pos)>> = BinaryHeap::new();
    for edge in g.wring(center, GROUND_RADIUS) {
        if g.map.get(edge).is_some() {
            best.insert(edge, (0, edge));
            heap.push(Reverse((0, edge)));
        }
    }
    let mut left: BTreeSet<Pos> = wanted.iter().copied().collect();
    while let Some(Reverse((cost, at))) = heap.pop() {
        let Some(&(known, origin)) = best.get(&at) else {
            continue;
        };
        if known < cost {
            continue;
        }
        left.remove(&at);
        if left.is_empty() {
            break;
        }
        for from in g.nbrs(at) {
            let distance = g.wdist(from, center);
            if distance <= GROUND_RADIUS || distance > reach {
                continue;
            }
            let Some(step) = g.battle_step_cost(rep, from, at) else {
                continue;
            };
            let next = cost + (step * f64::from(MP)).round().max(1.0) as u32;
            if best.get(&from).is_none_or(|(old, _)| next < *old) {
                best.insert(from, (next, origin));
                heap.push(Reverse((next, from)));
            }
        }
    }
    best
}

#[test]
fn forecast_edges_match_individual_steps_in_both_directions() {
    let (mut g, _) = front(0, 30.0);
    let mut units = army(&mut g, &["warrior", "galley", "helicopter", "biplane"], 7);
    let observed = g.units[&units[0]].pos;
    g.units.get_mut(&units[0]).unwrap().host_embarked = Some((observed, true));
    units.push(u32::MAX);
    for tile in g.map.tiles.values_mut() {
        let (x, y) = tile.pos;
        if x % 5 == 0 {
            tile.terrain = crate::name!("coast");
        }
        tile.hills = x % 5 == 1;
        tile.road = if y % 3 == 0 { 2 } else { 0 };
        tile.river_edges = [x % 3 == 1; 6];
    }
    for uid in units {
        let step = g.battle_step_costs(uid);
        assert_eq!(step(TARGET, (-1, -1)), None);
        for tile in g.map.tiles.values() {
            for to in g.nbrs(tile.pos) {
                assert_eq!(
                    step(tile.pos, to).map(f64::to_bits),
                    g.battle_step_cost(uid, tile.pos, to).map(f64::to_bits),
                    "{uid} {:?} to {to:?}",
                    tile.pos
                );
            }
        }
    }
}

#[test]
fn reverse_walk_keeps_every_price_and_the_first_edge_on_ties() {
    let (mut g, _) = front(0, 30.0);
    let units = army(&mut g, &["warrior", "galley", "helicopter"], 8);
    for varied in [false, true] {
        for tile in g.map.tiles.values_mut() {
            let (x, y) = tile.pos;
            tile.road = if varied && x % 3 == 1 { 3 } else { 0 };
            tile.hills = varied && x % 3 == 2;
            tile.river_edges = [varied && y % 3 == 1; 6];
            if varied && y == 8 {
                tile.terrain = crate::name!("coast");
            }
        }
        for &uid in &units {
            for center in [TARGET, (1, 4)] {
                for wanted in [&[(10, 8)][..], &[(25, 9), (25, 9), (4, 5)], &[(0, 0)]] {
                    let reference = routes_pricing_every_edge(&g, uid, center, wanted, 12);
                    let routes = routes_in(&g, uid, center, wanted, 12);
                    assert_eq!(routes.len(), reference.len());
                    for (pos, entry) in reference {
                        assert_eq!(routes.get(&pos), Some(&entry), "{uid} at {pos:?}");
                    }
                }
            }
        }
    }
}

/// A member off the board walks in on its route instead of being dropped.
#[test]
fn a_far_member_walks_in_and_is_not_dropped() {
    let (mut g, cid) = front(0, 20.0);
    let force = army(&mut g, &["swordsman"; 4], 12);
    let read = forecast(&g, cid, &force);
    assert_eq!((read.present, read.arriving), (0, 4), "{read:?}");
    assert_eq!(read.within(1), 0.0, "nobody is there yet: {read:?}");
    assert!(read.p() >= 0.3, "they arrive and take it: {read:?}");
    assert!(!read.gathered(), "four turns out is not gathered: {read:?}");
}

#[test]
fn walls_before_melee_alone_are_short_of_a_breaker() {
    let (mut g, cid) = front(200, 30.0);
    // A gun of ours at home: the kind is fielded, so it can be named.
    g.spawn_test_unit("catapult", 0, (3, 8));
    let force = army(&mut g, &["swordsman"; 6], 2);
    let read = forecast(&g, cid, &force);
    assert_eq!(read.short_of, Some(ShortOf::Breaker), "{read:?}");
}

#[test]
fn an_open_city_before_shooters_alone_is_short_of_a_taker() {
    let (mut g, cid) = front(0, 25.0);
    g.spawn_test_unit("swordsman", 0, (3, 8));
    let force = army(&mut g, &["archer"; 4], 2);
    let read = forecast(&g, cid, &force);
    assert_eq!(read.p(), 0.0, "shooters cannot take a city: {read:?}");
    assert_eq!(read.short_of, Some(ShortOf::Taker), "{read:?}");
}

#[test]
fn the_turn_pays_once() {
    let (mut g, cid) = front(0, 20.0);
    let force = army(&mut g, &["swordsman"; 3], 2);
    let ai = AdvancedAi::new();
    let first = ai.assault_forecast(&g, 0, cid, &force);
    let again = ai.assault_forecast(&g, 0, cid, &force);
    let curve = ai.assault_capture_curve(&g, 0, cid, &force);
    assert_eq!(first, again);
    assert_eq!(
        curve.map(|read| read.by_turn),
        first.as_ref().map(|read| read.by_turn)
    );
    assert_eq!(ai.assault_forecasts_computed(&g), 1, "all of it was read");
    let fewer = &force[..2];
    ai.assault_capture_curve(&g, 0, cid, fewer);
    assert_eq!(ai.assault_forecasts_computed(&g), 2);
}

/// A siege under way pays for what it is short of only where someone reads
/// it: a gathered force under `HOPELESS_P`, or the journal.
#[test]
fn a_siege_asks_what_it_is_short_of_only_when_it_looks_hopeless() {
    let (mut g, cid) = front(0, 20.0);
    let taking = army(&mut g, &["swordsman"; 2], 2);
    let full = AdvancedAi::new()
        .assault_forecast(&g, 0, cid, &taking)
        .unwrap();
    assert!(
        full.p() >= HOPELESS_P && full.short_of.is_some(),
        "{full:?}"
    );
    let read = AdvancedAi::new()
        .siege_forecast(&g, 0, cid, &taking)
        .unwrap();
    assert_eq!(read.short_of, None, "nobody asked: {read:?}");
    let answers = |read: &AssaultForecast| {
        let soon = read.within(GO_HORIZON);
        (soon >= GO_P, soon >= HOLD_P, read.p() >= HOPELESS_P)
    };
    assert_eq!(answers(&read), answers(&full), "{read:?} for {full:?}");

    let journal = Journal::recording();
    let mut told = AdvancedAi::new();
    told.attach_journal(journal.handle());
    assert_eq!(told.siege_forecast(&g, 0, cid, &taking), Some(full));

    let (mut g, cid) = front(0, 25.0);
    g.spawn_test_unit("swordsman", 0, (3, 8));
    let shooters = army(&mut g, &["archer"; 4], 2);
    let mut ai = AdvancedAi::new();
    ai.enable_siege_goes_on_the_forecast();
    let read = ai.siege_forecast(&g, 0, cid, &shooters).unwrap();
    assert!(read.gathered() && read.p() < HOPELESS_P, "{read:?}");
    assert_eq!(read.short_of, Some(ShortOf::Taker), "{read:?}");

    // Stood down, the reading waits for the ten turns to pass.
    let mut down = AdvancedAi::new();
    down.enable_siege_goes_on_the_forecast();
    let until = g.turn + 5;
    down.siege_forecast_hopeless
        .entry(TARGET)
        .or_default()
        .down_until = until;
    let read = down.siege_forecast(&g, 0, cid, &shooters).unwrap();
    assert_eq!(read.short_of, None, "{read:?}");
}

/// The reading changes nothing: four turns of a posed siege play out the
/// same, unit for unit and record for record, with the gene on, and the
/// journal has its lines.
#[test]
fn the_reading_changes_no_decision() {
    let run = |read: bool| {
        let (mut g, cid) = front(100, 25.0);
        g.spawn_test_unit("spearman", 1, TARGET);
        army(&mut g, &["swordsman"; 4], 3);
        army(&mut g, &["catapult", "catapult"], 4);
        let journal = Journal::recording();
        let mut ai = siege_seat();
        ai.attach_journal(journal.handle());
        if read {
            ai.enable_assault_forecast_is_read();
        }
        let plan = plan_against(&g, cid);
        let mut trace = Vec::new();
        for _ in 0..4 {
            play(&mut ai, &mut g, 0, &plan);
            let units: Vec<(u32, Pos, i32)> = g
                .units
                .values()
                .map(|unit| (unit.id, unit.pos, unit.hp))
                .collect();
            let city = &g.cities[&cid];
            trace.push((
                units,
                city.hp,
                city.wall_hp,
                format!("{:?}", ai.sieges.get(&cid)),
            ));
            end_round(&mut g);
        }
        let lines = journal
            .since(0)
            .thoughts
            .iter()
            .filter(|thought| thought.headline.starts_with("Assault forecast for"))
            .count();
        (trace, lines)
    };
    let (off, off_lines) = run(false);
    let (on, on_lines) = run(true);
    assert_eq!(off, on, "the reading changes no decision");
    assert_eq!(off_lines, 0);
    assert!(on_lines >= 3, "a line a turn: {on_lines}");
}

/// Three Swordsmen seven tiles from an open, empty city: nothing is staged,
/// so the bill holds the stock train in Stage, and the forecast reads them
/// walking in and taking it, so the gene goes.
#[test]
fn the_forecast_goes_where_the_bill_holds() {
    let stage_after = |gene: bool| {
        let (mut g, cid) = front(0, 20.0);
        army(&mut g, &["swordsman"; 3], 7);
        let mut ai = siege_seat();
        if gene {
            ai.enable_siege_goes_on_the_forecast();
        }
        let plan = plan_against(&g, cid);
        play(&mut ai, &mut g, 0, &plan);
        ai.sieges.get(&cid).map(|siege| siege.stage)
    };
    assert_eq!(stage_after(false), Some(SiegeStage::Stage));
    let on = stage_after(true);
    assert!(
        matches!(
            on,
            Some(SiegeStage::Invest | SiegeStage::Reduce | SiegeStage::Take)
        ),
        "the forecast goes: {on:?}"
    );
}

/// Three gathered hopeless readings stand the siege down: the train stops
/// mustering for it and the stand-down is kept by the city's tile.
#[test]
fn hopeless_readings_stand_the_siege_down() {
    let (mut g, cid) = front(400, 60.0);
    g.spawn_test_unit("musketman", 1, TARGET);
    army(&mut g, &["warrior"; 4], 3);
    let journal = Journal::recording();
    let mut ai = siege_seat();
    ai.attach_journal(journal.handle());
    ai.enable_siege_goes_on_the_forecast();
    let plan = plan_against(&g, cid);
    let mut down_at = None;
    for round in 0..5 {
        play(&mut ai, &mut g, 0, &plan);
        if ai.forecast_stood_down_at(&g, TARGET) {
            down_at = Some(round);
            break;
        }
        end_round(&mut g);
    }
    assert_eq!(
        down_at,
        Some(2),
        "the third hopeless reading stands it down"
    );
    assert!(journal
        .since(0)
        .thoughts
        .iter()
        .any(|thought| thought.headline.contains("the forecast reads it hopeless")));
    end_round(&mut g);
    ai.rebuild_force_groups(&g, 0, &plan);
    let groups = ai.force_groups.clone();
    assert!(
        groups
            .iter()
            .all(|group| ai.siege_city_of(&g, 0, &plan, group).is_none()),
        "no train musters for a stood-down city"
    );
    // Off, the same readings stand nothing down.
    let mut off = siege_seat();
    off.siege_forecast_hopeless.insert(
        TARGET,
        HopelessRun {
            last: g.turn,
            down_until: g.turn + 5,
            ..HopelessRun::default()
        },
    );
    assert!(!off.forecast_stood_down_at(&g, TARGET));
}

/// The Objective Board's Siege row is worth value x P / expected turns
/// with the gene on, its raw value with it off.
#[test]
fn the_siege_row_ranks_on_the_forecast() {
    let row_value = |gene: bool| {
        let (mut g, cid) = front(0, 20.0);
        army(&mut g, &["swordsman"; 4], 3);
        let mut ai = AdvancedAi::new();
        ai.enable_objective_board();
        ai.enable_siege_train();
        if gene {
            ai.enable_siege_goes_on_the_forecast();
        }
        let plan = plan_against(&g, cid);
        ai.assess_board_if_stale(&g, 0, &plan);
        let row = ai
            .objective_board()
            .rows
            .iter()
            .find(|row| row.key == crate::ai::advanced::objective_board::ObjectiveKey::Siege(cid))
            .map(|row| row.value);
        let pool = ai.board_pool(&g, 0);
        let rate = ai.forecast_siege_rate(&g, 0, cid, &pool);
        (row, rate)
    };
    let (off, _) = row_value(false);
    let (on, rate) = row_value(true);
    let (off, on, rate) = (off.unwrap(), on.unwrap(), rate.unwrap());
    assert!(rate > 0.0, "four Swordsmen take an open city");
    let want = off * rate * crate::ai::advanced::objective_board::NO_DEADLINE_HORIZON;
    assert!((on - want).abs() < 1e-6, "on {on}, off {off}, rate {rate}");
}

// ---- For callers: at peace, recruits, the corps, rams and towers, the
// provisional calibration.

/// [`front`] at peace with player 1.
fn front_at_peace(walls: i32, defence: f64) -> (Game, u32) {
    let (mut g, cid) = front(walls, defence);
    g.at_war.clear();
    assert!(!g.is_at_war(0, 1));
    (g, cid)
}

/// A city of player 1's behind Medieval Walls (pool 200): a ram's immunity.
fn medieval_front(defence: f64) -> (Game, u32) {
    let (mut g, cid) = front(200, defence);
    g.cities
        .get_mut(&cid)
        .unwrap()
        .buildings
        .push(crate::name!("medieval_walls"));
    (g, cid)
}

#[test]
fn at_peace_reads_as_at_war_once_declared() {
    let (mut war, cid) = front(0, 25.0);
    war.spawn_test_unit("spearman", 1, TARGET);
    let force = army(&mut war, &["swordsman"; 4], 3);
    let (mut peace, peace_cid) = front_at_peace(0, 25.0);
    peace.spawn_test_unit("spearman", 1, TARGET);
    let peace_force = army(&mut peace, &["swordsman"; 4], 3);
    assert_eq!(force, peace_force, "the same board");
    let at_war = AdvancedAi::new().assault_forecast(&war, 0, cid, &force);
    let read = AdvancedAi::new().assault_forecast_at_peace(&peace, 0, peace_cid, &peace_force);
    assert!(at_war.is_some());
    assert_eq!(at_war, read, "at peace reads the war that would begin");
    // At peace the at-war reading keeps its None, and at war the at-peace
    // reading is the at-war one.
    assert_eq!(
        AdvancedAi::new().assault_forecast(&peace, 0, peace_cid, &peace_force),
        None
    );
    assert_eq!(
        AdvancedAi::new().assault_forecast_at_peace(&war, 0, cid, &force),
        at_war
    );
}

#[test]
fn recruits_raise_the_forecast_and_late_ones_less() {
    let (mut g, cid) = front_at_peace(0, 35.0);
    g.spawn_test_unit("spearman", 1, TARGET);
    let force = army(&mut g, &["swordsman"], 3);
    let legions = |count: u32, turns: u32| Recruit {
        kind: crate::name!("legion"),
        count,
        turns,
    };
    let mut last = -1.0f32;
    let mut reads = Vec::new();
    for count in 0..=4 {
        let p = AdvancedAi::new()
            .assault_forecast_recruiting(&g, 0, cid, &force, &[legions(count, 2)])
            .expect("reads at peace")
            .p();
        assert!(
            p + 0.03 >= last,
            "{count} Legions read {p} after {last}: {reads:?}"
        );
        last = last.max(p);
        reads.push(p);
    }
    assert!(reads[4] >= reads[0] + 0.3, "four Legions help: {reads:?}");
    let soon = AdvancedAi::new()
        .assault_forecast_recruiting(&g, 0, cid, &force, &[legions(4, 2)])
        .unwrap()
        .within(8);
    let late = AdvancedAi::new()
        .assault_forecast_recruiting(&g, 0, cid, &force, &[legions(4, 7)])
        .unwrap()
        .within(8);
    assert!(
        late <= soon + 0.03,
        "later Legions read {late} against {soon}"
    );
}

/// Legions alone wait for the breach; a Battering Ram beside Ancient Walls
/// lets them hit the walls in full; Medieval Walls are immune to it, and a
/// Siege Tower passes them.
#[test]
fn a_ram_opens_ancient_walls_for_legions_and_a_tower_medieval_ones() {
    let read = |g: &Game, cid: u32, force: &[u32]| {
        AdvancedAi::new()
            .assault_forecast(g, 0, cid, force)
            .expect("at war")
            .p()
    };
    let (mut g, cid) = front(100, 30.0);
    let force = army(&mut g, &["legion"; 4], 2);
    let alone = read(&g, cid, &force);
    let ram = g.spawn_test_unit("battering_ram", 0, ring(&g, 1)[0]);
    let mut with_ram = force.clone();
    with_ram.push(ram);
    let rammed = read(&g, cid, &with_ram);
    assert!(alone <= 0.05, "Legions alone before Ancient Walls: {alone}");
    assert!(rammed >= 0.5, "with a ram beside them: {rammed}");

    let (mut g, cid) = medieval_front(30.0);
    let force = army(&mut g, &["legion"; 4], 2);
    let ram = g.spawn_test_unit("battering_ram", 0, ring(&g, 1)[0]);
    let mut with_ram = force.clone();
    with_ram.push(ram);
    let medieval_rammed = read(&g, cid, &with_ram);
    assert!(
        medieval_rammed <= 0.05,
        "Medieval Walls are immune to the ram: {medieval_rammed}"
    );

    let (mut g, cid) = medieval_front(30.0);
    let force = army(&mut g, &["legion"; 4], 2);
    let tower = g.spawn_test_unit("siege_tower", 0, ring(&g, 1)[0]);
    let mut with_tower = force.clone();
    with_tower.push(tower);
    let towered = read(&g, cid, &with_tower);
    assert!(towered >= 0.5, "a tower passes Medieval Walls: {towered}");
}

#[test]
fn a_ram_among_the_recruits_arrives_and_works() {
    let (mut g, cid) = front_at_peace(100, 30.0);
    let force = army(&mut g, &["legion"; 4], 3);
    let ram = |turns: u32| Recruit {
        kind: crate::name!("battering_ram"),
        count: 1,
        turns,
    };
    let none = AdvancedAi::new()
        .assault_forecast_recruiting(&g, 0, cid, &force, &[])
        .unwrap()
        .p();
    let soon = AdvancedAi::new()
        .assault_forecast_recruiting(&g, 0, cid, &force, &[ram(1)])
        .unwrap()
        .p();
    let late = AdvancedAi::new()
        .assault_forecast_recruiting(&g, 0, cid, &force, &[ram(9)])
        .unwrap()
        .p();
    assert!(none <= 0.05, "no ram: {none}");
    assert!(soon >= 0.5, "a ram in a turn: {soon}");
    assert!(late <= soon + 0.03, "a ram in nine: {late} against {soon}");
}

#[test]
fn the_corps_is_the_smallest_set_that_reaches() {
    let (mut g, cid) = front_at_peace(0, 20.0);
    let mut pool = army(&mut g, &["swordsman"; 4], 2);
    pool.extend(army(&mut g, &["swordsman"; 4], 4));
    let ai = AdvancedAi::new();
    let corps = ai
        .assault_corps_for(&g, 0, cid, &pool, 0.8, HORIZON)
        .expect("eight Swordsmen take an empty open city");
    assert!(corps.forecast.within(HORIZON) >= 0.8, "{corps:?}");
    assert!(corps.members.len() < pool.len(), "a subset: {corps:?}");
    assert!(corps.members.iter().all(|uid| pool.contains(uid)));
    // Asked again the same turn, the same answer from the one search.
    assert_eq!(
        ai.assault_corps_for(&g, 0, cid, &pool, 0.8, HORIZON),
        Some(corps.clone())
    );
    assert_eq!(
        ai.assault_corps_best(&g, 0, cid, &pool, 0.8, HORIZON),
        Some(corps)
    );

    let (mut g, cid) = front_at_peace(400, 60.0);
    g.spawn_test_unit("musketman", 1, TARGET);
    let pool = army(&mut g, &["warrior"; 4], 3);
    let ai = AdvancedAi::new();
    assert_eq!(
        ai.assault_corps_for(&g, 0, cid, &pool, 0.5, HORIZON),
        None,
        "400 walls before Warriors fall short"
    );
    let best = ai
        .assault_corps_best(&g, 0, cid, &pool, 0.5, HORIZON)
        .expect("the best the pool reached is read");
    assert!(best.forecast.within(HORIZON) < 0.5, "{best:?}");
    assert!(!best.members.is_empty());

    let (g, _) = front(0, 20.0);
    let ours = g.player_city_ids(0)[0];
    let ai = AdvancedAi::new();
    assert_eq!(ai.assault_corps_for(&g, 0, ours, &pool, 0.5, HORIZON), None);
    assert_eq!(
        ai.assault_corps_best(&g, 0, ours, &pool, 0.5, HORIZON),
        None
    );
}

/// Siege `case` of a drawn set: walls or none, a wounded or whole city with or
/// without a defender, and one to nine soldiers of ours one to four tiles off.
/// The last is another draw for the caller, 0 or 1.
fn drawn_siege(case: u64) -> (Game, u32, Vec<u32>, usize) {
    let kinds = [
        "warrior",
        "archer",
        "catapult",
        "swordsman",
        "battering_ram",
        "siege_tower",
        "trebuchet",
        "knight",
        "musketman",
        "bombard",
    ];
    let pick = |salt: u64, n: usize| (mix(case * 64 + salt) % n as u64) as usize;
    let walls = [0, 100, 200, 300][pick(1, 4)];
    let (mut g, cid) = front(walls, 15.0 + 5.0 * pick(2, 11) as f64);
    if pick(3, 2) == 0 {
        g.spawn_test_unit("spearman", 1, TARGET);
    }
    let mut force = Vec::new();
    for k in 0..1 + pick(4, 9) as u64 {
        let kind = kinds[pick(8 + 2 * k, kinds.len())];
        force.extend(army(&mut g, &[kind], 1 + pick(9 + 2 * k, 4) as i32));
    }
    (g, cid, force, pick(5, 2))
}

/// What a siege under way acts on reads the same however few of the rollouts
/// it took.
#[test]
fn a_siege_acts_on_the_answers_of_the_full_reading() {
    let (mut go, mut hold, mut low, mut nothing) = (0, 0, 0, 0);
    let mut fewer = 0;
    for case in 0..120_u64 {
        let (g, cid, force, _) = drawn_siege(case);
        let reader = || {
            let mut ai = AdvancedAi::new();
            ai.enable_siege_goes_on_the_forecast();
            ai
        };
        let full = reader().assault_forecast(&g, 0, cid, &force);
        let read = reader().siege_forecast(&g, 0, cid, &force);
        let (Some(full), Some(read)) = (&full, &read) else {
            assert_eq!(full, read, "case {case}");
            continue;
        };
        let city = &g.cities[&cid];
        let answers = |read: &AssaultForecast| {
            let soon = read.within(GO_HORIZON);
            let hopeless = looks_hopeless(city, read);
            let helped = hopeless.then(|| read.short_of != Some(ShortOf::Nothing));
            (soon >= GO_P, soon >= HOLD_P, hopeless, helped)
        };
        assert_eq!(
            answers(read),
            answers(full),
            "case {case}: {read:?} for {full:?}"
        );
        assert_eq!(read.gathered(), full.gathered(), "case {case}");
        fewer += u32::from(read.by_turn != full.by_turn);
        go += u32::from(answers(full).0);
        hold += u32::from(answers(full).1);
        low += u32::from(answers(full).2);
        nothing += u32::from(answers(full).3 == Some(false));
    }
    assert!(go >= 10 && hold >= go, "{go} go, {hold} hold");
    assert!(
        low >= 10 && nothing >= 3,
        "{low} are low, {nothing} for good"
    );
    assert!(fewer >= 10, "and {fewer} were settled early");
}

/// The bound reads a city's wounds as the rollouts do.
#[test]
fn wounds_cost_a_city_the_same_strength_in_whole_numbers() {
    for hp in -5..=205 {
        let rolled = (10.0 - hp.clamp(0, 200) as f32 / 20.0).round();
        assert_eq!(wounds_at(hp) as f32, rolled, "at {hp}");
    }
}

/// The rollouts already seen are the first of a longer reading.
#[test]
fn a_reading_goes_on_from_the_rollouts_already_seen() {
    let mut taken = 0;
    for case in 0..60_u64 {
        let (g, cid, force, _) = drawn_siege(case);
        let hostiles = g.player_unit_ids(1);
        let Some(posed) = pose(&g, 0, cid, &force, &hostiles, &[], &BTreeMap::new()) else {
            continue;
        };
        let ask = captures(HORIZON, 0);
        let reads = Reads::Captures(&ask);
        let first = play_out_inner(&posed, None, case, 24, &[], reads);
        let on = play_on(&posed, None, case, first, 64, &[], reads);
        let whole = play_out_inner(&posed, None, case, 64, &[], reads);
        assert_eq!((on.captured, on.runs), (whole.captured, 64), "case {case}");
        assert_eq!(on.turn_sum, whole.turn_sum, "case {case}");
        taken += u32::from(whole.taken > 0);
    }
    assert!(taken >= 20, "{taken} of the cities can fall");
}

#[test]
fn a_city_sure_to_stand_is_never_taken() {
    let (mut sure, mut open) = (0, 0);
    for case in 0..160_u64 {
        let (g, cid, force, flies) = drawn_siege(case);
        let hostiles = g.player_unit_ids(1);
        let Some(posed) = pose(&g, 0, cid, &force, &hostiles, &[], &BTreeMap::new()) else {
            continue;
        };
        let bombers = [AirVolley {
            walls: 20,
            health: 15,
        }; HORIZON];
        let air = &bombers[..[0, HORIZON][flies]];
        // `play_out` reads every round and never asks the bound.
        let full = play_out(&posed, None, case, 48, air);
        let mut stand = LastStand::new(&posed, &posed.enter, air);
        let nobody = vec![false; posed.state.units.len()];
        for rounds in [2, 6, HORIZON] {
            let taken = full.captured[rounds - 1];
            if (stand.may_fall(&posed.state, &nobody, 1, rounds as u8)).is_none() {
                assert_eq!(taken, 0, "case {case}: taken within {rounds}");
                sure += 1;
            } else if taken > 0 {
                open += 1;
            }
            // Asked again before each turn, it ends no siege that is won.
            let ask = captures(rounds, 0);
            let quick = play_out_inner(&posed, None, case, 48, air, Reads::Captures(&ask));
            assert_eq!(
                quick.captured[..rounds],
                full.captured[..rounds],
                "case {case}"
            );
            assert_eq!(quick.runs, 48);
        }
    }
    assert!(sure >= 60, "the bound settles many of the sieges: {sure}");
    assert!(open >= 60, "and many are taken: {open}");
}

#[test]
fn the_calibrated_reading_discounts_high_and_passes_low() {
    let at = |p: f32| AssaultForecast {
        by_turn: [p; HORIZON],
        units_lost: 0.0,
        mean_turn: None,
        short_of: None,
        present: 1,
        arriving: 0,
        gathered: 1,
        hostiles: 0,
        rollouts: ROLLOUTS,
        city_health: [0.0; HORIZON],
    };
    // Low readings pass through.
    for walls in [0, 100, 200, 400] {
        assert_eq!(at(0.1).calibrated_within(HORIZON, walls), 0.1);
    }
    // A sure reading falls to the high bin's realized rate, by wall pool.
    for (walls, read_high, taken) in HIGH_BIN_TAKEN {
        let want = taken as f32 / read_high as f32;
        let got = at(1.0).calibrated_within(HORIZON, walls);
        assert!(
            (got - want).abs() < 1e-6,
            "walls {walls}: {got} against {want}"
        );
    }
    // Monotone in the raw reading, never above it, lower behind more walls.
    let mut last = 0.0;
    for raw in [0.0, 0.1, 0.2, 0.4, 0.6, 0.8, 1.0] {
        let got = at(raw).calibrated_within(HORIZON, 0);
        assert!(got >= last && got <= raw, "{raw} -> {got}");
        last = got;
    }
    assert!(at(1.0).calibrated_within(HORIZON, 400) < at(1.0).calibrated_within(HORIZON, 0));
}

/// The constants are the doc's table, line for line.
#[test]
fn the_calibration_constants_are_the_docs_table() {
    let doc = include_str!("../../../../docs/ASSAULT_FORECAST.md");
    for (walls, read_high, taken) in HIGH_BIN_TAKEN {
        let line = format!(
            "| {walls} | {read_high} | {taken} | {:.2} |",
            taken as f32 / read_high as f32
        );
        assert!(doc.contains(&line), "the doc's table holds `{line}`");
    }
}
