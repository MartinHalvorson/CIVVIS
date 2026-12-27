use super::rally::{land_steps, SIEGE_RALLY_LAND_REACH, SIEGE_RALLY_LAND_SLACK};
use super::*;
use crate::game::Game;
use crate::name;

/// A flat board of `majors` empires, every starting unit cleared, the
/// map explored and everyone met; each capital founded at the position
/// given, nobody at war, turn 60.
pub(super) fn flat_board(seed: u64, capitals: &[Pos], barbarians: bool) -> Game {
    let mut game = Game::new_full(capitals.len(), 36, 22, seed, 1_000, 0, barbarians);
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    game.barb_camps.clear();
    game.barb_naval_camps.clear();
    for tile in game.map.tiles.values_mut() {
        tile.terrain = name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = None;
    }
    for (pid, pos) in capitals.iter().enumerate() {
        game.found_city_for(pid, *pos, None);
    }
    for pid in 0..capitals.len() {
        for other in 0..capitals.len() {
            if pid != other {
                game.players[pid].met.insert(other);
            }
        }
        game.players[pid]
            .explored
            .extend(game.map.tiles.keys().copied());
    }
    game.at_war.clear();
    game.turn = 60;
    game.current = 0;
    game
}

pub(super) fn at(col: i32, row: i32) -> Pos {
    crate::hex::offset_to_axial(col, row)
}

pub(super) fn war(g: &mut Game, a: usize, b: usize) {
    g.at_war.insert((a.min(b), a.max(b)));
}

fn spawn(g: &mut Game, kind: &str, pid: usize, pos: Pos) -> u32 {
    let uid = g.spawn_test_unit(kind, pid, pos);
    let moves = g.unit_max_moves(uid);
    let unit = g.units.get_mut(&uid).unwrap();
    unit.moves_left = moves;
    unit.attacks_left = 1;
    uid
}

pub(super) fn conquest(g: &Game, target: Option<u32>) -> StrategicPlan {
    StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: target.map(|cid| g.cities[&cid].owner),
        target_city: target,
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: g.turn,
    }
}

pub(super) fn on() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_objective_board();
    ai
}

fn city_of(g: &Game, pid: usize, pos: Pos) -> u32 {
    g.city_at(pos)
        .filter(|cid| g.cities[cid].owner == pid)
        .expect("a city of ours")
}

fn row(ai: &AdvancedAi, key: ObjectiveKey) -> Option<&Objective> {
    ai.objective_board().rows.iter().find(|row| row.key == key)
}

fn force_for(ai: &AdvancedAi, key: ObjectiveKey) -> Option<&TaskForce> {
    ai.objective_board()
        .forces
        .iter()
        .find(|force| force.objective_key == key)
}

#[cfg(any())]
fn the_gene_ships_off_and_is_registered() {
    let ai = AdvancedAi::new();
    assert!(!ai.objective_board, "an opt-in ships off");
    assert!(super::super::GENES.iter().any(|gene| gene.opt_in()
        && gene.tag == "objective-board"
        && gene.field == "objective_board"));
    let mut on = AdvancedAi::new();
    on.enable_objective_board();
    assert!(on.objective_board);
    on.disable_objective_board();
    assert!(!on.objective_board);
    super::super::test_support::opt_in_off_in_both_controllers("objective-board", |ai| {
        ai.objective_board
    });
    assert!(ai.requisitions().is_empty());
}

/// Off, the shipped layer runs and the board is never written.
#[cfg(any())]
fn off_the_board_is_never_written() {
    let mut g = flat_board(11, &[at(6, 8), at(28, 8)], false);
    war(&mut g, 0, 1);
    spawn(&mut g, "warrior", 0, at(8, 8));
    spawn(&mut g, "warrior", 1, at(9, 8));
    let mut ai = AdvancedAi::new();
    let plan = conquest(&g, None);
    ai.rebuild_force_groups(&g, 0, &plan);
    assert!(ai.objective_board().rows.is_empty());
    assert!(ai.objective_board().forces.is_empty());
    assert_eq!(ai.force_groups.len(), 1, "the shipped proximity group");
}

#[cfg(any())]
fn siege_rally_stays_on_the_armys_approach_side() {
    let objective = at(24, 10);
    let approach = at(12, 10);
    let mut g = flat_board(91_620, &[at(6, 10), objective], false);
    war(&mut g, 0, 1);
    let target = city_of(&g, 1, objective);
    g.cities.get_mut(&target).unwrap().pop = 20;
    // A defender on the near side used to send the whole force around the
    // city: distance from this enemy outranked the army's approach.
    spawn(&mut g, "warrior", 1, at(22, 10));
    for _ in 0..12 {
        spawn(&mut g, "warrior", 0, approach);
    }
    let mut ai = on();
    ai.battlefront_observation = false;
    ai.rebuild_force_groups(&g, 0, &conquest(&g, Some(target)));
    let force = force_for(&ai, ObjectiveKey::Siege(target)).expect("siege force");
    assert_ne!(force.rally, approach, "the defender must affect the rally");
    assert!(
        g.wdist(approach, force.rally) < g.wdist(approach, objective),
        "rally {:?} must be on the army's side of {:?}",
        force.rally,
        objective
    );
    let group = ai
        .force_groups
        .iter()
        .find(|group| group.objective == objective)
        .expect("projected siege group");
    assert_eq!(group.posture, ForcePosture::Muster);
    assert_eq!(group.anchor, force.rally);
}

/// See `held_siege_rally`: a siege rally on the staging ring holds until
/// a fresh pick is better by the switch margin; an off-ring prior (the
/// row's own tile on the force's first turn) never holds.
#[cfg(any())]
fn a_siege_rally_holds_until_a_clearly_better_one_appears() {
    let objective = at(24, 10);
    let mut g = flat_board(91_623, &[at(6, 10), objective], false);
    war(&mut g, 0, 1);
    let mut ai = on();
    ai.battlefront_observation = false;
    ai.enable_siege_rally_holds();
    let visible = ai.battlefront_visibility(&g, 0);
    let ring: Vec<Pos> = g
        .wdisk(objective, 3)
        .into_iter()
        .filter(|pos| (2..=3).contains(&g.wdist(*pos, objective)))
        .collect();
    let medoid = at(12, 10);
    let nearest = *ring
        .iter()
        .min_by_key(|pos| (g.wdist(**pos, medoid), **pos))
        .unwrap();
    let one_worse = *ring
        .iter()
        .find(|pos| g.wdist(**pos, medoid) == g.wdist(nearest, medoid) + 1)
        .expect("fixture: a ring tile one step farther");
    let far = *ring
        .iter()
        .max_by_key(|pos| (g.wdist(**pos, medoid), **pos))
        .unwrap();
    assert!(g.wdist(far, medoid) >= g.wdist(nearest, medoid) + 2);
    let held = |prior, fresh| ai.held_siege_rally(&g, 0, objective, medoid, &visible, prior, fresh);
    // A fresh pick better by less than the margin does not move the force.
    assert_eq!(held(one_worse, nearest), one_worse);
    // A clearly better one does.
    assert_eq!(held(far, nearest), nearest);
    // A prior off the ring (the row's tile) never holds.
    assert_eq!(held(objective, nearest), nearest);
}

/// See `far_side`: a siege across a bay rallies where the army can walk,
/// on the near side of the land road around the water, not on the
/// straight-line approach that lies across it (Bristol, game 37).
#[cfg(any())]
fn a_siege_across_a_bay_rallies_on_the_land_road() {
    let objective = at(24, 10);
    let approach = at(12, 10);
    let mut g = flat_board(91_624, &[at(4, 10), objective], false);
    war(&mut g, 0, 1);
    // A bay of water columns 16-21, closed except a land bridge at the
    // southern rows.
    for tile in g.map.tiles.values_mut() {
        let (col, row) = crate::hex::axial_to_offset(tile.pos.0, tile.pos.1);
        if (16..=21).contains(&col) && row < 18 {
            tile.terrain = name!("coast");
        }
    }
    let mut ai = on();
    ai.battlefront_observation = false;
    let visible = ai.battlefront_visibility(&g, 0);
    let rally = ai.far_side(&g, 0, objective, approach, &visible, true);
    let land = land_steps(&g, approach, SIEGE_RALLY_LAND_REACH);
    let nearest = g
        .wdisk(objective, 3)
        .into_iter()
        .filter(|pos| g.wdist(*pos, objective) >= 2)
        .filter_map(|pos| land.get(&pos).copied())
        .min()
        .expect("the ring is reachable around the bay");
    let steps = *land.get(&rally).expect("the rally is reachable by land");
    assert!(
        steps <= nearest + SIEGE_RALLY_LAND_SLACK,
        "rally {rally:?} at {steps} steps, nearest {nearest}"
    );
}

#[cfg(any())]
fn defensive_rally_can_still_shelter_beyond_the_objective() {
    let objective = at(24, 10);
    let approach = at(12, 10);
    let mut g = flat_board(91_621, &[objective, at(6, 10)], false);
    war(&mut g, 0, 1);
    spawn(&mut g, "warrior", 1, at(22, 10));
    let mut ai = on();
    ai.battlefront_observation = false;
    let visible = ai.battlefront_visibility(&g, 0);
    let rally = ai.far_side(&g, 0, objective, approach, &visible, false);
    assert!(g.wdist(approach, rally) > g.wdist(approach, objective));
}

#[cfg(any())]
fn siege_rally_keeps_the_only_land_when_no_approach_ring_exists() {
    let objective = at(24, 10);
    let approach = at(12, 10);
    let landing = at(27, 10);
    let mut g = flat_board(91_622, &[at(6, 10), objective], false);
    war(&mut g, 0, 1);
    spawn(&mut g, "warrior", 1, objective);
    for pos in g.wdisk(objective, 3) {
        if g.wdist(pos, objective) >= 2 && pos != landing {
            g.map.tiles.get_mut(&pos).unwrap().terrain = name!("coast");
        }
    }
    let mut ai = on();
    ai.battlefront_observation = false;
    let visible = ai.battlefront_visibility(&g, 0);
    assert_eq!(
        ai.far_side(&g, 0, objective, approach, &visible, true),
        landing
    );
}

/// Two cities under pressure at once produce two Defend rows, and both
/// are served — the argmax-flip failure of `threatened_city` is gone.
#[cfg(any())]
fn two_pressured_cities_produce_two_defend_rows_both_served() {
    let mut g = flat_board(3, &[at(6, 8), at(30, 8)], false);
    war(&mut g, 0, 1);
    let second = g.found_city_for(0, at(6, 16), None);
    let first = city_of(&g, 0, at(6, 8));
    // Two enemy warriors at each city, and two of ours beside each.
    for pos in [at(8, 8), at(7, 9)] {
        spawn(&mut g, "warrior", 1, pos);
    }
    for pos in [at(8, 16), at(7, 17)] {
        spawn(&mut g, "warrior", 1, pos);
    }
    let ours_first: Vec<u32> = [at(5, 8), at(5, 9)]
        .iter()
        .map(|pos| spawn(&mut g, "warrior", 0, *pos))
        .collect();
    let ours_second: Vec<u32> = [at(5, 16), at(5, 17)]
        .iter()
        .map(|pos| spawn(&mut g, "warrior", 0, *pos))
        .collect();
    let mut ai = on();
    let plan = conquest(&g, None);
    assert!(AdvancedAi::city_pressure(&g, 0, first) >= BASTION_PRESSURE);
    assert!(AdvancedAi::city_pressure(&g, 0, second) >= BASTION_PRESSURE);
    ai.rebuild_force_groups(&g, 0, &plan);
    let defend_first =
        row(&ai, ObjectiveKey::Defend(first)).expect("a Defend row for the first city");
    let defend_second =
        row(&ai, ObjectiveKey::Defend(second)).expect("a Defend row for the second city");
    assert!(defend_first.deadline.is_some() && defend_second.deadline.is_some());
    let force_first = force_for(&ai, ObjectiveKey::Defend(first)).expect("served");
    let force_second = force_for(&ai, ObjectiveKey::Defend(second)).expect("served");
    assert!(force_first.units.iter().all(|uid| ours_first.contains(uid)));
    assert!(force_second
        .units
        .iter()
        .all(|uid| ours_second.contains(uid)));
    assert!(!force_first.units.is_empty() && !force_second.units.is_empty());
    // And the projection: one group per force, standing at its own city
    // and holding it or engaging the threat beside it.
    assert_eq!(ai.force_groups.len(), 2);
    for group in &ai.force_groups {
        assert!(matches!(
            group.posture,
            ForcePosture::Hold | ForcePosture::Engage
        ));
        assert!(group.anchor == g.cities[&first].pos || group.anchor == g.cities[&second].pos);
        assert!(g.wdist(group.objective, group.anchor) <= THREAT_RELIEF_RADIUS + 2);
    }
}

/// A row served first keeps its need: a lower row cannot strip it.
#[cfg(any())]
fn a_force_is_not_stripped_below_its_need_by_a_lower_row() {
    let mut g = flat_board(5, &[at(6, 8), at(30, 8)], false);
    war(&mut g, 0, 1);
    let home = city_of(&g, 0, at(6, 8));
    // Three enemy warriors at our city: a Defend that needs everyone.
    for pos in [at(8, 8), at(7, 9), at(7, 7)] {
        spawn(&mut g, "warrior", 1, pos);
    }
    // One enemy warrior in the field, fifteen tiles out, seen by a scout
    // of ours (no body for a fight): a Destroy row with nothing free.
    let stray = spawn(&mut g, "warrior", 1, at(18, 14));
    let scout = spawn(&mut g, "scout", 0, at(16, 14));
    let ours: Vec<u32> = [at(5, 8), at(5, 9), at(4, 8)]
        .iter()
        .map(|pos| spawn(&mut g, "warrior", 0, *pos))
        .collect();
    let mut ai = on();
    let plan = conquest(&g, None);
    ai.rebuild_force_groups(&g, 0, &plan);
    let board = ai.objective_board();
    let defend = board
        .rows
        .iter()
        .position(|row| row.key == ObjectiveKey::Defend(home))
        .expect("a Defend row");
    let destroy = board
        .rows
        .iter()
        .position(|row| row.key == ObjectiveKey::Destroy(stray))
        .expect("a Destroy row for the stray");
    assert!(defend < destroy, "the Defend ranks above the Destroy");
    let force = force_for(&ai, ObjectiveKey::Defend(home)).expect("served");
    assert_eq!(force.units, ours, "every warrior holds the city");
    assert!(
        force_for(&ai, ObjectiveKey::Destroy(stray)).is_none(),
        "nothing left to strip"
    );
    assert!(!force.units.contains(&scout));
    assert!(ai
        .requisitions()
        .iter()
        .any(|req| req.kind == ObjectiveKind::Destroy));
}

/// A Domination war's surplus marches with the campaign: the Siege row
/// is met on paper by its bill, but every other body used to wait at the
/// Reserve tile. Two stay home; the rest join the siege force. Another
/// lane, or a Domination seat at peace, keeps the old Reserve.
#[cfg(any())]
fn a_domination_wars_surplus_joins_the_top_siege_and_keeps_two_home() {
    let mut g = flat_board(91_640, &[at(6, 8), at(30, 8)], false);
    let target = city_of(&g, 1, at(30, 8));
    let ours: Vec<u32> = (0..8)
        .map(|index| spawn(&mut g, "warrior", 0, at(8 + index % 4, 7 + index / 4)))
        .collect();
    let plan = conquest(&g, Some(target));
    let run = |g: &Game, mut ai: AdvancedAi| {
        ai.enable_objective_board();
        ai.battlefront_observation = false;
        ai.rebuild_force_groups(g, 0, &plan);
        let siege = force_for(&ai, ObjectiveKey::Siege(target)).map_or(0, |f| f.units.len());
        let reserve = force_for(&ai, ObjectiveKey::Reserve).map_or(0, |f| f.units.len());
        (siege, reserve)
    };

    let mut at_war = g.clone();
    war(&mut at_war, 0, 1);
    let (bill_only, home) = run(&at_war, AdvancedAi::new());
    assert!(
        home > CAMPAIGN_SURPLUS_HOME_KEEP,
        "the bill leaves a surplus: {home}"
    );
    assert_eq!(
        bill_only + home,
        ours.len(),
        "every warrior is on the board"
    );

    let (siege, reserve) = run(&at_war, AdvancedAi::targeting(VictoryTarget::Domination));
    assert_eq!(reserve, CAMPAIGN_SURPLUS_HOME_KEEP);
    assert_eq!(siege, ours.len() - CAMPAIGN_SURPLUS_HOME_KEEP);

    let peace = run(&g, AdvancedAi::targeting(VictoryTarget::Domination));
    assert!(
        peace.1 > CAMPAIGN_SURPLUS_HOME_KEEP,
        "no campaign surplus without a war: {peace:?}"
    );
}

/// `siege-needs-a-breaker`: a walled Siege row asks for its guns by the
/// wall still standing, counts only guns fit to fire, keeps infantry home
/// rather than the guns, and takes the Siege Tower that opens its walls.
/// Live King civvis-20261003T135713Z: Kwadukuza's row held one healing
/// Bombard while two fresh ones and the Tower stood in the Reserve.
#[cfg(any())]
fn a_walled_siege_row_claims_its_guns_and_the_tower_that_opens_its_walls() {
    let mut g = flat_board(91_641, &[at(6, 8), at(30, 8)], false);
    war(&mut g, 0, 1);
    let target = city_of(&g, 1, at(30, 8));
    let walled = g.cities.get_mut(&target).unwrap();
    walled.buildings = vec![name!("walls"), name!("medieval_walls")];
    walled.wall_hp = 200;
    // The guns and the Tower are the newest units, beside home.
    let guns: Vec<u32> = [at(7, 8), at(7, 9)]
        .iter()
        .map(|pos| spawn(&mut g, "bombard", 0, *pos))
        .collect();
    let tower = spawn(&mut g, "siege_tower", 0, at(6, 9));
    let infantry: Vec<u32> = (0..6)
        .map(|index| spawn(&mut g, "man_at_arms", 0, at(9 + index % 3, 7 + index / 3)))
        .collect();
    let plan = conquest(&g, Some(target));
    let run = |ai: &mut AdvancedAi| {
        ai.enable_objective_board();
        ai.battlefront_observation = false;
        ai.rebuild_force_groups(&g, 0, &plan);
        let units = |key| force_for(ai, key).map_or(Vec::new(), |force| force.units.clone());
        (
            units(ObjectiveKey::Siege(target)),
            units(ObjectiveKey::Reserve),
        )
    };

    let mut off = AdvancedAi::targeting(VictoryTarget::Domination);
    let (_, home) = run(&mut off);
    assert!(
        home.contains(&tower),
        "a Tower is no surplus body: {home:?}"
    );
    assert!(
        guns.iter().any(|gun| home.contains(gun)),
        "the newest guns stay home"
    );

    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.enable_siege_needs_a_breaker();
    let row = ai.siege_requirement(&g, 0, target);
    assert_eq!(row.siege, 2, "two guns against 200 walls");
    let (siege, home) = run(&mut ai);
    assert!(guns.iter().all(|gun| siege.contains(gun)), "{siege:?}");
    assert!(siege.contains(&tower), "{siege:?}");
    assert_eq!(home.len(), CAMPAIGN_SURPLUS_HOME_KEEP);
    assert!(home.iter().all(|uid| infantry.contains(uid)), "{home:?}");

    // A gun the planner holds out to heal is a body, not the gun.
    let mut healing = AdvancedAi::targeting(VictoryTarget::Domination);
    healing.enable_siege_needs_a_breaker();
    healing.battle_planner_recovering.insert(guns[0]);
    healing.enable_objective_board();
    healing.battlefront_observation = false;
    healing.rebuild_force_groups(&g, 0, &plan);
    assert!(healing
        .requisitions()
        .iter()
        .any(|req| req.kind == ObjectiveKind::Siege && req.unmet.siege == 1));
}

/// A task force keeps its id across turns and across the death of its
/// lowest-id member.
#[cfg(any())]
fn a_task_force_id_survives_the_death_of_its_lowest_member() {
    let mut g = flat_board(7, &[at(6, 8), at(30, 8)], false);
    war(&mut g, 0, 1);
    let home = city_of(&g, 0, at(6, 8));
    for pos in [at(8, 8), at(7, 9)] {
        spawn(&mut g, "warrior", 1, pos);
    }
    let ours: Vec<u32> = [at(5, 8), at(5, 9), at(4, 8)]
        .iter()
        .map(|pos| spawn(&mut g, "warrior", 0, *pos))
        .collect();
    let mut ai = on();
    let plan = conquest(&g, None);
    ai.rebuild_force_groups(&g, 0, &plan);
    let before = force_for(&ai, ObjectiveKey::Defend(home))
        .expect("served")
        .clone();
    // Two warriors meet the need; the third is the reserve.
    assert_eq!(before.units, ours[..2].to_vec());
    assert!(
        force_for(&ai, ObjectiveKey::Reserve).is_some_and(|reserve| reserve.units == vec![ours[2]])
    );
    let lowest = *before.units.iter().min().unwrap();
    g.remove_unit(lowest);
    g.turn += 1;
    ai.rebuild_force_groups(&g, 0, &plan);
    let after = force_for(&ai, ObjectiveKey::Defend(home)).expect("still served");
    assert_eq!(after.id, before.id, "the force's id is stable");
    assert!(!after.units.contains(&lowest));
    // The row is short again, so the reserve warrior is pulled in.
    assert_eq!(after.units, vec![ours[1], ours[2]]);
    assert_eq!(ai.census.board_reassignments, 1, "one unit changed row");
    let group = ai
        .force_groups
        .iter()
        .find(|group| group.id == before.id)
        .expect("the group carries the force's id");
    assert_eq!(group.units, after.units);
}

/// Last turn's Reserve stays in the Reserve. Its members are seeded as
/// assigned to the Reserve, and the Reserve is rewritten from the
/// leftovers, which used to drop them from every force on alternate turns.
#[cfg(any())]
fn the_reserve_keeps_its_members_from_turn_to_turn() {
    let mut g = flat_board(7, &[at(6, 8), at(30, 8)], false);
    let ours: Vec<u32> = [at(5, 8), at(5, 9), at(4, 8)]
        .iter()
        .map(|pos| spawn(&mut g, "warrior", 0, *pos))
        .collect();
    let mut ai = on();
    let plan = conquest(&g, None);
    for _ in 0..3 {
        ai.rebuild_force_groups(&g, 0, &plan);
        let reserve = force_for(&ai, ObjectiveKey::Reserve).expect("a reserve");
        assert_eq!(reserve.units, ours, "turn {}", g.turn);
        g.turn += 1;
    }
}

/// The surplus is found on a persistent board too: an army that sat in
/// the peacetime Reserve joins the siege when the war opens, not only one
/// a fresh board allocates.
#[cfg(any())]
fn a_peacetime_reserve_joins_the_siege_when_the_war_opens() {
    let mut g = flat_board(91_640, &[at(6, 8), at(30, 8)], false);
    let target = city_of(&g, 1, at(30, 8));
    let ours: Vec<u32> = (0..8)
        .map(|index| spawn(&mut g, "warrior", 0, at(8 + index % 4, 7 + index / 4)))
        .collect();
    let plan = conquest(&g, Some(target));
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.enable_objective_board();
    ai.battlefront_observation = false;
    ai.rebuild_force_groups(&g, 0, &plan);
    let reserve = force_for(&ai, ObjectiveKey::Reserve).map_or(0, |f| f.units.len());
    assert!(
        reserve > CAMPAIGN_SURPLUS_HOME_KEEP,
        "peace keeps the army home: {reserve}"
    );

    war(&mut g, 0, 1);
    g.turn += 1;
    ai.rebuild_force_groups(&g, 0, &plan);
    let siege = force_for(&ai, ObjectiveKey::Siege(target)).map_or(0, |f| f.units.len());
    let reserve = force_for(&ai, ObjectiveKey::Reserve).map_or(0, |f| f.units.len());
    assert_eq!(reserve, CAMPAIGN_SURPLUS_HOME_KEEP, "two stay home");
    assert_eq!(
        siege,
        ours.len() - CAMPAIGN_SURPLUS_HOME_KEEP,
        "the rest march"
    );
}

/// A Siege row asks the campaign's own bill times the margin, with a
/// melee taker and siege while the walls stand.
#[cfg(any())]
fn a_siege_rows_requirement_is_the_campaign_bill_times_the_margin_with_a_taker() {
    let mut g = flat_board(9, &[at(6, 8), at(20, 8)], false);
    war(&mut g, 0, 1);
    let target = city_of(&g, 1, at(20, 8));
    g.cities.get_mut(&target).unwrap().wall_hp = 50;
    for pos in [at(21, 8), at(19, 8)] {
        spawn(&mut g, "warrior", 1, pos);
    }
    for pos in [at(8, 8), at(8, 9), at(7, 8), at(9, 8)] {
        spawn(&mut g, "warrior", 0, pos);
    }
    let mut ai = on();
    let plan = conquest(&g, Some(target));
    ai.rebuild_force_groups(&g, 0, &plan);
    let siege = row(&ai, ObjectiveKey::Siege(target)).expect("a Siege row");
    let appraisal = ai.appraise_neighbour(&g, 0, 1).expect("a neighbour");
    let army = ai.campaign_field_army(&g, 0);
    let average = AdvancedAi::campaign_strength_of(&g, &army) / army.len() as f64;
    let bill = ai.campaign_city_requirement(&g, 0, target, &appraisal, average);
    assert!((siege.requirement.strength - bill.strength * SIEGE_MARGIN).abs() < 1e-9);
    assert_eq!(siege.requirement.melee, 1, "a melee taker");
    assert_eq!(siege.requirement.siege, 1, "siege while the walls stand");
    assert!(siege.value > 0.0);
    let force = force_for(&ai, ObjectiveKey::Siege(target)).expect("a siege force");
    assert!(!force.units.is_empty());
    assert!(ai
        .force_groups
        .iter()
        .any(|group| group.objective == g.cities[&target].pos));
}

/// A Defend whose deadline is inside the relief time outranks a Siege of
/// far higher value.
#[cfg(any())]
fn a_defend_inside_relief_time_outranks_a_siege_of_higher_value() {
    let mut g = flat_board(13, &[at(6, 8), at(30, 8)], false);
    war(&mut g, 0, 1);
    let home = city_of(&g, 0, at(6, 8));
    let target = city_of(&g, 1, at(30, 8));
    // Their capital is worth a great deal…
    {
        let city = g.cities.get_mut(&target).unwrap();
        city.pop = 20;
        for _ in 0..3 {
            city.buildings.push(name!("monument"));
        }
    }
    // …and ours is under the gun, taking damage.
    for pos in [at(8, 8), at(7, 9), at(7, 7)] {
        spawn(&mut g, "warrior", 1, pos);
    }
    let ours: Vec<u32> = [at(5, 8), at(5, 9), at(18, 8)]
        .iter()
        .map(|pos| spawn(&mut g, "warrior", 0, *pos))
        .collect();
    let mut ai = on();
    let plan = conquest(&g, Some(target));
    ai.rebuild_force_groups(&g, 0, &plan);
    // A turn of damage gives the Defend its rate and deadline.
    g.cities.get_mut(&home).unwrap().hp = 140;
    g.cities.get_mut(&home).unwrap().last_attacked = g.turn;
    g.turn += 1;
    ai.rebuild_force_groups(&g, 0, &plan);
    let board = ai.objective_board();
    let defend = board
        .rows
        .iter()
        .position(|row| row.key == ObjectiveKey::Defend(home))
        .expect("Defend");
    let siege = board
        .rows
        .iter()
        .position(|row| row.key == ObjectiveKey::Siege(target))
        .expect("Siege");
    assert!(
        board.rows[siege].value > board.rows[defend].value,
        "the siege is worth more"
    );
    assert!(
        board.rows[defend].urgent,
        "the deadline is inside the relief time"
    );
    assert!(defend < siege, "and the Defend ranks first");
    assert!(board.rows[defend]
        .deadline
        .is_some_and(|deadline| deadline >= DEFEND_DEADLINE_FLOOR));
    // The far warrior is pulled home by the urgent Defend.
    let force = force_for(&ai, ObjectiveKey::Defend(home)).expect("served");
    assert!(
        force.units.contains(&ours[2]),
        "an urgent Defend pulls anyone"
    );
}

/// A near camp with no guard in sight asks for two bodies and a guard's
/// strength; a far one keeps the plain rule.
#[cfg(any())]
fn a_near_camp_asks_for_a_real_party_even_when_its_guard_is_unseen() {
    let mut g = flat_board(17, &[at(6, 8), at(30, 8)], true);
    let near = at(12, 10);
    g.barb_camps.insert(near, g.turn);
    assert!(g.wdist(near, at(6, 8)) <= CAMP_NEAR_RADIUS);
    spawn(&mut g, "warrior", 0, at(7, 8));
    let mut ai = on();
    let plan = conquest(&g, None);
    ai.rebuild_force_groups(&g, 0, &plan);
    let near_row = row(&ai, ObjectiveKey::Camp(near)).expect("a ClearCamp row");
    assert_eq!(near_row.requirement.bodies, CAMP_NEAR_BODIES);
    assert!(near_row.requirement.strength >= CAMP_UNSEEN_GUARD_STRENGTH * CAMP_MARGIN - 1e-9);
    let far = g
        .map
        .tiles
        .keys()
        .copied()
        .find(|pos| {
            let d = g.wdist(*pos, at(6, 8));
            d > CAMP_NEAR_RADIUS
                && d <= CAMP_RADIUS
                && g.wdist(*pos, at(30, 8)) > g.wdist(*pos, at(6, 8)) + 4
                && g.city_at(*pos).is_none()
                && g.map
                    .get(*pos)
                    .is_some_and(|tile| g.rules.is_passable(tile) && !g.rules.is_water(tile))
        })
        .expect("a tile in the outer camp band");
    g.barb_camps.clear();
    g.barb_camps.insert(far, g.turn);
    let beside = g
        .nbrs(far)
        .into_iter()
        .find(|pos| g.unit_ids_at(*pos).is_empty())
        .unwrap();
    spawn(&mut g, "warrior", 0, beside);
    g.turn += 1;
    ai.rebuild_force_groups(&g, 0, &plan);
    let far_row = row(&ai, ObjectiveKey::Camp(far)).expect("a far ClearCamp row");
    assert_eq!(
        far_row.requirement.bodies, 0,
        "a far camp keeps the plain rule"
    );
}

/// A camp within nine of a city is a row before turn 100 and not after.
#[cfg(any())]
fn a_camp_within_nine_is_a_row_before_turn_100_and_not_after() {
    let mut g = flat_board(17, &[at(6, 8), at(30, 8)], true);
    let camp = at(12, 10);
    g.barb_camps.insert(camp, g.turn);
    assert!(g.wdist(camp, at(6, 8)) <= CAMP_RADIUS);
    spawn(&mut g, "warrior", 0, at(7, 8));
    spawn(&mut g, "warrior", 0, at(7, 9));
    let mut ai = on();
    let plan = conquest(&g, None);
    g.turn = g.standard_duration(CAMP_TURN_LIMIT) - 1;
    ai.rebuild_force_groups(&g, 0, &plan);
    let camp_row = row(&ai, ObjectiveKey::Camp(camp)).expect("a ClearCamp row before turn 100");
    assert_eq!(camp_row.kind, ObjectiveKind::ClearCamp);
    assert!(
        (camp_row.value - CAMP_VALUE).abs() < 1e-9,
        "an unguarded camp is worth the base"
    );
    assert_eq!(camp_row.requirement.melee, 1);
    let force = force_for(&ai, ObjectiveKey::Camp(camp)).expect("a force walks to it");
    assert_eq!(force.doctrine_state, ForcePosture::Advance);
    g.turn = g.standard_duration(CAMP_TURN_LIMIT);
    ai.rebuild_force_groups(&g, 0, &plan);
    assert!(
        row(&ai, ObjectiveKey::Camp(camp)).is_none(),
        "no row after turn 100"
    );
    assert!(ai
        .objective_board()
        .forces
        .iter()
        .all(|force| force.objective_key == ObjectiveKey::Reserve));
}

/// On an arena — `central_position`, our army between two hostile
/// bodies — the board raises one land force, not one per body: nothing
/// is coming, so a force under its row's bill joins the top force and so
/// do the leftovers, and nothing stands still.
#[cfg(any())]
fn on_an_arena_the_army_is_one_force_and_nothing_stands_still() {
    let g = crate::doctrine::build(
        crate::doctrine::position("central_position").expect("known"),
        3,
    )
    .expect("buildable");
    assert!(g.is_arena());
    let mut ai = on();
    let plan = conquest(&g, None);
    ai.rebuild_force_groups(&g, 0, &plan);
    let land: Vec<&TaskForce> = ai
        .objective_board()
        .forces
        .iter()
        .filter(|force| force.domain == ForceDomain::Land)
        .collect();
    assert_eq!(land.len(), 1, "one land force on an arena");
    assert!(!land[0].units.is_empty());
    assert!(land[0].units.iter().all(|uid| g.units[uid].owner == 0));
    assert!(ai
        .force_groups
        .iter()
        .all(|group| matches!(group.posture, ForcePosture::Engage | ForcePosture::Advance)));
}

/// A settler outside our borders is an Escort row; its shortfall is a
/// requisition.
/// With the Reserve the one force left, its own members used to join it again,
/// one more copy of each every turn the enemy was out of sight.
#[cfg(any())]
fn an_arena_reserve_counts_each_unit_once() {
    let position = crate::doctrine::position("central_position").expect("known");
    let mut g = crate::doctrine::build(position, 3).expect("buildable");
    for uid in g.player_unit_ids(1) {
        g.remove_unit(uid);
    }
    let mut ai = on();
    for _ in 0..3 {
        let plan = conquest(&g, None);
        ai.rebuild_force_groups(&g, 0, &plan);
        g.turn += 1;
    }
    assert_eq!(ai.objective_board().rows, []);
    let [reserve] = &ai.objective_board().forces[..] else {
        panic!("one force: {:?}", ai.objective_board().forces);
    };
    assert_eq!(reserve.units, ai.board_pool(&g, 0));
}

#[cfg(any())]
fn a_settler_outside_the_borders_is_an_escort_row_and_a_requisition() {
    let mut g = flat_board(19, &[at(6, 8), at(30, 8)], false);
    let settler = spawn(&mut g, "settler", 0, at(16, 14));
    assert!(!inside_borders(&g, 0, at(16, 14)));
    let mut ai = on();
    let plan = conquest(&g, None);
    ai.rebuild_force_groups(&g, 0, &plan);
    let escort = row(&ai, ObjectiveKey::Escort(settler)).expect("an Escort row");
    let cost = g.rules.units.get("settler").unwrap().cost;
    assert!((escort.value - (cost + SETTLER_PREMIUM)).abs() < 1e-9);
    assert_eq!(escort.requirement.melee, 1);
    let requisitions = ai.requisitions();
    assert!(requisitions
        .iter()
        .any(|req| req.kind == ObjectiveKind::Escort && req.count == 1));
}

/// `siege-at-the-walls-dies-first`: a Catapult in reach of our capital
/// stands the Siege row down outside a Conquest plan, so the army stays
/// home; a Conquest plan keeps its siege, and off nothing changes.
#[cfg(any())]
fn a_gun_at_our_walls_stands_the_siege_down() {
    let mut g = flat_board(91_650, &[at(6, 8), at(30, 8)], false);
    war(&mut g, 0, 1);
    let target = city_of(&g, 1, at(30, 8));
    let capital = g.cities[&city_of(&g, 0, at(6, 8))].pos;
    for index in 0..6 {
        spawn(&mut g, "warrior", 0, at(8 + index % 3, 7 + index / 3));
    }
    let gun_at = g
        .wdisk(capital, 2)
        .into_iter()
        .filter(|pos| g.wdist(*pos, capital) == 2 && g.unit_ids_at(*pos).is_empty())
        .min()
        .expect("a free tile two from the capital");
    spawn(&mut g, "catapult", 1, gun_at);
    let recovery = StrategicPlan {
        strategy: GrandStrategy::Recovery,
        ..conquest(&g, Some(target))
    };
    let siege = |ai: AdvancedAi, plan: &StrategicPlan| {
        let mut ai = ai;
        ai.enable_objective_board();
        ai.battlefront_observation = false;
        ai.rebuild_force_groups(&g, 0, plan);
        (
            row(&ai, ObjectiveKey::Siege(target)).is_some(),
            force_for(&ai, ObjectiveKey::Siege(target)).map_or(0, |f| f.units.len()),
        )
    };
    let gene = || {
        let mut ai = AdvancedAi::new();
        ai.enable_siege_at_the_walls_dies_first();
        ai
    };
    assert!(siege(AdvancedAi::new(), &recovery).0, "off: the row stands");
    assert_eq!(siege(gene(), &recovery), (false, 0), "on: it stands down");
    assert!(
        siege(gene(), &conquest(&g, Some(target))).0,
        "a Conquest plan keeps its siege"
    );
    let mut quiet = g.clone();
    let gun = quiet.unit_ids_at(gun_at)[0];
    quiet.remove_unit(gun);
    let mut ai = gene();
    ai.enable_objective_board();
    ai.battlefront_observation = false;
    ai.rebuild_force_groups(&quiet, 0, &recovery);
    assert!(
        row(&ai, ObjectiveKey::Siege(target)).is_some(),
        "no gun, no stand-down"
    );
}
