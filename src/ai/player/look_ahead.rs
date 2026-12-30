//! Experiment (`gene_screen --look-ahead N`): a seat plans the first look of
//! its next turn as soon as its turn is over, on the board as it then stands,
//! and opens the turn with whatever of that plan still fits. `N` ordinary looks
//! follow. A full round lies between the plan and its orders.
//!
//! It asks what the Steam mod would lose if its rivals did their first look
//! while the person is still playing.
use super::*;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default)]
pub struct LookAhead {
    /// How many ordinary looks follow the early one; none is off. Ten more
    /// (`11`, `12`): and none at all in a turn that brought nothing new.
    pub looks: usize,
    plan: Option<Plan>,
}

#[derive(Clone, Debug)]
struct Plan {
    turn: u32,
    orders: Vec<(usize, Action)>,
    foreign: BTreeMap<u32, (Pos, i32)>,
    own: BTreeMap<u32, (Pos, i32)>,
    cities: BTreeMap<u32, (usize, i32)>,
    directives: Option<(f64, BTreeMap<u32, crate::game::CityDirective>)>,
}

/// An order for a unit stands while nothing foreign within this many tiles of
/// where the unit is or goes came, left, moved or was hurt.
const NEAR: i32 = 4;

type Seen = BTreeMap<u32, (Pos, i32)>;

/// Switches of the study, given once: `--look-ahead 102:fresh,near=2`.
/// `fresh` plans on the board of the turn itself: the control without age.
/// `forget` gives the seat its memory from before the early plan back.
/// `units`, `empire`, `none` carry out only those of its orders.
pub static SWITCHES: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();

fn told(word: &str) -> bool {
    SWITCHES
        .get()
        .is_some_and(|given| given.iter().any(|one| one == word))
}

fn near() -> i32 {
    (0..NEAR)
        .find(|n| told(&format!("near={n}")))
        .unwrap_or(NEAR)
}

fn units(view: &Game, pid: usize, own: bool) -> Seen {
    view.units
        .values()
        .filter(|unit| (unit.owner == pid) == own && (own || unit.kind != "trader"))
        .map(|unit| (unit.id, (unit.pos, unit.hp)))
        .collect()
}

fn cities(view: &Game) -> BTreeMap<u32, (usize, i32)> {
    view.cities
        .values()
        .map(|city| (city.id, (city.owner, city.hp)))
        .collect()
}

pub(super) fn plan(ai: &mut AdvancedAi, game: &mut Game, pid: usize, turn: u32) {
    if !told("fresh") {
        plan_now(ai, game, pid, turn);
    }
}

fn plan_now(ai: &mut AdvancedAi, game: &mut Game, pid: usize, turn: u32) {
    if ai.look_ahead.looks == 0 || game.winner.is_some() || !game.players[pid].alive {
        return;
    }
    let mut view = game.player_decision_view(pid);
    if !told("fresh") {
        view.current = pid;
        view.turn = turn + 1;
        view.rest_for_a_look_ahead(pid);
    }
    let memory = told("forget").then(|| ai.clone());
    view.set_planning_role(crate::game::PlanningRole::Seat);
    block_refused_city_sites(&mut view, &ai.refused_city_sites);
    if view.observed_settlement_loyalty.is_none() && game.player_has_settler(pid) {
        view.observed_settlement_loyalty = Some(game.board_settler_lens_cached(pid));
    }
    ai.expect_standing_production(false);
    ai.view_yields.begin(&mut view);
    view.plan_on_the_shown_research_tree(pid, &mut ai.research_belief);
    let mapped = view.units.keys().map(|id| (*id, i64::from(*id))).collect();
    let (foreign, own) = (units(&view, pid, false), units(&view, pid, true));
    let cities = cities(&view);
    let _finishing = begin_player_turn(ai, &mut view, pid, &mapped);
    let begin = plan_ordinary(ai, &mut view, pid);
    ai.view_yields.count(&view);
    let directives = (game.players[pid].citizen_food_bias.to_bits()
        != view.players[pid].citizen_food_bias.to_bits()
        || game.players[pid].city_directives != view.players[pid].city_directives)
        .then(|| {
            (
                view.players[pid].citizen_food_bias,
                view.players[pid].city_directives.clone(),
            )
        });
    let orders = view.log.since(begin).cloned().collect();
    let notes = view.players[pid].counters.clone();
    drop(view);
    if let Some(memory) = memory {
        *ai = memory;
    } else {
        game.players[pid].counters.adopt_notes(&notes);
    }
    ai.look_ahead.plan = Some(Plan {
        turn: turn + 1,
        orders,
        foreign,
        own,
        cities,
        directives,
    });
}

/// Which look of the turn comes next: 0 without an early one.
pub(super) fn play(
    ai: &mut AdvancedAi,
    game: &mut Game,
    pid: usize,
    refused: &mut Vec<(u32, Item)>,
) -> usize {
    if told("fresh") && ai.look_ahead.looks > 0 {
        game.flush_deferred_visibility_if_pending();
        ai.policy_window.open(game, pid);
        plan_now(ai, game, pid, game.turn - 1);
    }
    let Some(plan) = ai.look_ahead.plan.take() else {
        return 0;
    };
    if plan.turn != game.turn || game.current != pid {
        return 0;
    }
    game.flush_deferred_visibility_if_pending();
    ai.policy_window.open(game, pid);
    let deck = game.players[pid].policies.clone();
    let now = game.player_decision_view(pid);
    let (foreign, own, cities_now) = (units(&now, pid, false), units(&now, pid, true), cities(&now));
    drop(now);
    // Where something foreign came, left, moved or was hurt.
    let mut stirred: Vec<Pos> = Vec::new();
    for (id, was) in &plan.foreign {
        if foreign.get(id) != Some(was) {
            stirred.push(was.0);
            stirred.extend(foreign.get(id).map(|is| is.0));
        }
    }
    stirred.extend(
        foreign
            .iter()
            .filter(|(id, _)| !plan.foreign.contains_key(id))
            .map(|(_, is)| is.0),
    );
    for (id, was) in &plan.cities {
        if cities_now.get(id) != Some(was) {
            stirred.extend(game.cities.get(id).map(|city| city.pos));
        }
    }
    let calm = |pos: Pos| stirred.iter().all(|spot| crate::hex::distance(*spot, pos) > near());
    let mut dropped = BTreeSet::new();
    let mut kept: Vec<(usize, Action)> = Vec::new();
    let (mut asked, mut followed, mut fresh_state) = (0i64, 0i64, 0i64);
    for (seat, action) in &plan.orders {
        if *seat != pid || matches!(action, Action::EndTurn) {
            continue;
        }
        let told = serde_json::to_value(action).unwrap_or_default();
        let name = told["type"].as_str().unwrap_or_default();
        if ["war", "peace", "denounce", "alliance", "friend", "deal", "vote"]
            .iter()
            .any(|word| name.contains(word))
        {
            fresh_state += 1;
            continue;
        }
        let for_unit = told["unit"].is_u64();
        if self::told("none") || (self::told("units") && !for_unit) || (self::told("empire") && for_unit) {
            continue;
        }
        if let Some(unit) = told["unit"].as_u64().map(|id| id as u32) {
            asked += 1;
            let target = ["to", "target", "pos"]
                .iter()
                .find_map(|key| serde_json::from_value::<Pos>(told[*key].clone()).ok());
            let stands = match (plan.own.get(&unit), own.get(&unit)) {
                (Some(was), Some(is)) => {
                    was.0 == is.0
                        && is.1 + 10 >= was.1
                        && calm(is.0)
                        && target.is_none_or(&calm)
                }
                _ => false,
            };
            if !stands || dropped.contains(&unit) {
                dropped.insert(unit);
                continue;
            }
            followed += 1;
        }
        kept.push((*seat, action.clone()));
    }
    for (name, count) in [
        ("ahead:unit_orders", asked),
        ("ahead:unit_orders_kept", followed),
        ("ahead:orders_kept", kept.len() as i64),
        ("ahead:left_to_the_turn", fresh_state),
        ("ahead:turns", 1),
    ] {
        *game.players[pid].counters.entry(name.into()).or_default() += count;
    }
    if let Some((bias, directives)) = plan.directives {
        game.players[pid].citizen_food_bias = bias;
        game.players[pid].city_directives = directives;
        game.owner_yields_written(pid);
    }
    let memory = ai.observed_movement_memory();
    let mut moved = Vec::new();
    let (before, cities) = (refused.len(), game.player_city_ids(pid));
    let whole = dropped.is_empty() && own.keys().all(|id| plan.own.contains_key(id));
    let (changed, _) = execute_past_refusals(
        game,
        pid,
        kept.iter().collect(),
        false,
        &mut moved,
        refused,
        &mut ai.refused_city_sites,
    );
    ai.production_stands = refused.len() == before && game.player_city_ids(pid) == cities;
    ai.policy_window.note(game, pid, &deck);
    ai.reconcile_observed_movement(game, memory, &moved);
    if game.turn.is_multiple_of(25) && std::env::var_os("CIVVIS_AHEAD_LOG").is_some() {
        let notes = &game.players[pid].counters;
        let read = |name: &str| notes.get(name).copied().unwrap_or_default();
        eprintln!(
            "AHEAD turn {} seat {pid}: turns {} stood {} unit orders {} kept {} all kept {} left {}",
            game.turn,
            read("ahead:turns"),
            read("ahead:turns_that_stood"),
            read("ahead:unit_orders"),
            read("ahead:unit_orders_kept"),
            read("ahead:orders_kept"),
            read("ahead:left_to_the_turn"),
        );
    }
    let player = &game.players[pid];
    let nothing_new = whole
        && !changed
        && refused.len() == before
        && player.research.is_some()
        && player.civic.is_some()
        && player.envoys_free == 0
        && cities.iter().all(|id| {
            game.cities
                .get(id)
                .is_some_and(|city| !city.queue.is_empty())
        });
    if ai.look_ahead.looks >= 10 && nothing_new {
        *game.players[pid]
            .counters
            .entry("ahead:turns_that_stood".into())
            .or_default() += 1;
        return REPLAN_FRAMES + 1;
    }
    REPLAN_FRAMES + 1 - (ai.look_ahead.looks % 10).min(REPLAN_FRAMES + 1)
}
