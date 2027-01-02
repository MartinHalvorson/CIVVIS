//! One production player, with observation and execution owned by adapters.
use std::collections::BTreeSet;
use std::sync::Arc;

use super::{finishing::begin_player_turn, AdvancedAi};
use crate::game::{Action, Game, Item};
use crate::Pos;

pub mod aid;
pub mod native_air_assault;
pub(crate) mod policy_window;
pub mod scripted;

/// Changes to information access or the fixed policy bundle change the
/// experimental regime even when the set of randomized gene names does not.
pub const CONTRACT: &str = "observed-player-v1";
/// Coverage prior, not a claim to have recovered Firaxis's private policy.
pub const TRAINING_TARGETS: &str =
    "civvis,science,culture,religion,diplomatic,domination,score,production";
/// Opening frame plus the live launcher's two default observation refreshes.
pub const REPLAN_FRAMES: usize = 2;

/// How a production player's planning view answers for a city yield it has
/// already derived in the same frame.
///
/// ★★★ THE VIEW WAS THE ONE BOARD THAT KEPT NOTHING. A seat's planning asks
/// what the same cities yield pass after pass, and `Game::keep_rival_yields`
/// with `Game::keep_own_yields` answers the repeats from what the last pass
/// derived until the board changes. The spectator session turned that on for
/// civvis.ai's seats, which plan on the authoritative board. A production
/// player plans on a disposable view instead (`Game::player_decision_view`),
/// the view is a clone, and a clone keeps nothing: so the gene screen, the
/// leader sweeps and every other native game of production players derived
/// every repeat afresh. On the screen's Deity recipe a view answers 47% of
/// its city-yield reads from what it kept, and the game costs 5% fewer
/// instructions (`docs/SIMULATOR_PERFORMANCE.md`, 2026-11-15).
///
/// The contract is `Game::keep_rival_yields`'s and nothing is added to it:
/// whatever is kept is dropped by every action the plan applies to the view,
/// by every tile write, by `Game::board_written`, and for the seat's own
/// cities by any change to its deck, food bias or directives; nothing is
/// reused while a policy trace records. Keeping is switched on after the
/// view is built and blocked, so no yield derived while the view was being
/// corrected is ever kept, and the view is dropped at the end of its frame.
///
/// Only [`take_turn`] does this. The live Civilization VI seat calls
/// [`plan_frame`] on its own mirror board and has that board keep them for the
/// length of the call.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ViewYields {
    /// Kept between the plan's passes. What every production player does.
    #[default]
    Kept,
    /// Derived afresh on every ask, as every view did before. The same game,
    /// the slow way: `gene_screen --no-kept-yields` prices the difference.
    Derived,
    /// Kept, and every reused answer is derived again and compared; a
    /// difference panics (`Game::audit_rival_yields`). Slower than `Derived`.
    Audited,
}

/// One seat's [`ViewYields`] and what its views have answered so far.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ViewYieldKeeping {
    pub mode: ViewYields,
    /// City yields the seat's views answered from what they had kept.
    pub reused: u64,
    /// City yields the seat's views derived while keeping was on.
    pub derived: u64,
}

impl ViewYieldKeeping {
    /// Turn keeping on for a view that is built and about to be planned on.
    fn begin(&self, view: &mut Game) {
        if self.mode == ViewYields::Derived {
            view.discard_precomputed_yields();
            return;
        }
        view.audit_rival_yields(self.mode == ViewYields::Audited);
        view.resume_kept_yields();
    }

    /// Add what a planned view answered to the seat's running count.
    fn count(&mut self, view: &Game) {
        let (reused, derived) = view.rival_yields_reused();
        self.reused += reused;
        self.derived += derived;
    }
}

impl AdvancedAi {
    /// `gene_screen --rivals firaxis-faithful`: this chair plays the Firaxis
    /// AI, which plans on the game's drawn future tree rather than on the
    /// nodes the host has shown. See `game/hidden_future_tree.rs`.
    pub fn set_rival_knows_the_drawn_tree(&mut self) {
        self.research_belief.knows_the_drawn_tree = true;
    }

    /// How this seat's planning views answer for city yields. See
    /// [`ViewYields`]; every mode plays the same game.
    pub fn set_view_yields(&mut self, mode: ViewYields) {
        self.view_yields.mode = mode;
    }

    /// This seat's [`ViewYields`] and its views' running counts.
    pub fn view_yields(&self) -> ViewYieldKeeping {
        self.view_yields
    }
}

/// The production decision sequence, shared rather than independently
/// orchestrated by the native and live executors. The supplied board must be
/// disposable observed state; the caller owns execution and re-observation.
pub fn plan_frame(
    ai: &mut AdvancedAi,
    view: &mut Game,
    pid: usize,
    mapped: &std::collections::BTreeMap<u32, i64>,
) -> (super::finishing::WarFinishingVolley, usize) {
    let finishing = begin_player_turn(ai, view, pid, mapped);
    (finishing, plan_ordinary(ai, view, pid))
}

fn plan_ordinary(ai: &mut AdvancedAi, view: &mut Game, pid: usize) -> usize {
    let ordinary_begin = view.log.len();
    aid::plan_native(view, pid);
    ai.plan_observed_turn(view, pid);
    ordinary_begin
}

/// What a tournament seat is told to play.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SeatPlan {
    /// `civvis`: nothing, and the seat follows whichever victory is open.
    Open,
    /// One victory, from turn 1.
    Lane(super::VictoryTarget),
    /// `production`: ProdMaxxer's plan (`AdvancedAi::play_industry_first`),
    /// industry first and the victory named late. In the standard mix since
    /// 2026-12-24 (operator: "we should be swapping this in more often in our
    /// self-play games and testing, like the other civvis strategies"). It
    /// came up in 2.6% of seats before, when a draw left `production-first` on
    /// and `adaptive-early-victory` off in a seat with no lane.
    Production,
}

impl SeatPlan {
    /// The name a row, a report and `--target-mix` know it by.
    pub fn as_str(self) -> &'static str {
        match self {
            SeatPlan::Open => "civvis",
            SeatPlan::Lane(target) => target.as_str(),
            SeatPlan::Production => "production",
        }
    }

    /// Tell a seat to play it.
    pub fn give(self, ai: &mut AdvancedAi) {
        match self {
            SeatPlan::Open => {}
            SeatPlan::Lane(target) => ai.retarget(target),
            SeatPlan::Production => ai.play_industry_first(),
        }
    }
}

impl std::str::FromStr for SeatPlan {
    type Err = String;

    fn from_str(name: &str) -> Result<Self, String> {
        match name {
            "civvis" => Ok(SeatPlan::Open),
            "production" => Ok(SeatPlan::Production),
            lane => lane
                .parse()
                .map(SeatPlan::Lane)
                .map_err(|_| format!("unknown victory target: {lane}")),
        }
    }
}

pub fn parse_targets(text: &str) -> Result<Vec<SeatPlan>, String> {
    if text.is_empty() {
        return Err("target mix must not be empty".into());
    }
    text.split(',').map(str::parse).collect()
}

/// Domain-separated from map generation and genome sampling. Repeated entries
/// are explicit weights; no chair is reserved and every genome remains data.
pub fn target_for(seed: u64, seat: usize, targets: &[SeatPlan]) -> SeatPlan {
    assert!(!targets.is_empty());
    let mut mixed = seed ^ (seat as u64).wrapping_mul(0x9e3779b97f4a7c15) ^ 0x504c415945524149;
    mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d049bb133111eb);
    mixed ^= mixed >> 31;
    targets[(mixed % targets.len() as u64) as usize]
}

/// Authoritative tournament telemetry, never fed back to a player's view.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct PaceSample {
    pub turn: u32,
    /// Older trajectory files did not distinguish elimination from zero pace.
    #[serde(default)]
    pub alive: Option<bool>,
    pub cities: usize,
    pub techs: usize,
    pub civics: usize,
    pub science: f64,
    pub culture: f64,
    pub military: f64,
    pub wars: usize,
}

impl PaceSample {
    pub fn observe(game: &Game, pid: usize) -> Self {
        // One memo for the whole sweep; see `Game::query_memo`.
        let _memo = game.query_memo();
        let cities = game.player_city_ids(pid);
        let mut yields = game.player_yield_extras(pid);
        for id in &cities {
            yields.add(game.city_yields(*id));
        }
        Self {
            turn: game.turn,
            alive: Some(game.players[pid].alive),
            cities: cities.len(),
            techs: game.players[pid].techs.len(),
            civics: game.players[pid].civics.len(),
            science: yields.science,
            culture: yields.culture,
            military: game.military_power(pid),
            wars: (0..game.players.len())
                .filter(|other| {
                    !game.players[*other].is_minor
                        && !game.players[*other].is_barbarian
                        && game.is_at_war(pid, *other)
                })
                .count(),
        }
    }
}

pub fn take_turn(ai: &mut AdvancedAi, game: &mut Game, pid: usize) {
    game.with_deferred_visibility(|game| take_turn_deferred(ai, game, pid));
    // The window is this seat's turn's; see `policy_window`.
    game.host_policy_windows.remove(&pid);
}

fn take_turn_deferred(ai: &mut AdvancedAi, game: &mut Game, pid: usize) {
    // Only a replan keeps the queues of the frame before it. The last frame of
    // our turn before is none: a turn has passed, and the live seat weighs its
    // production on every turn's first look. See `advanced/standing_production.rs`.
    ai.expect_standing_production(false);
    // Production orders the authoritative board refused this turn. A view
    // can offer what the board will not build — a wonder site on a strategic
    // resource the seat has not revealed yet is one measured case — and
    // without this every replanned frame chose the same refused order again,
    // so the city ended its turn with an empty queue and its Production was
    // lost. Carried as the same per-city block the live bridge fills from
    // host refusals, for this turn's remaining frames only.
    let mut refused: Vec<(u32, Item)> = Vec::new();
    let open_view = |ai: &AdvancedAi, game: &Game, refused: &[(u32, Item)]| {
        let mut view = game.player_decision_view(pid);
        // The view is this seat's private planning world: it is dropped at
        // the end of the frame, and what outlives it is read below — the
        // actions it logged, the seat's notes, its governor settings — all
        // of it written before the plan's closing `EndTurn`. That close is
        // the planner's last write (`take_turn_inner`), and the executor
        // skips it (`execute_frame_recorded`), so a close that only moves
        // the cursor plans the same frame. As a played world's close it was
        // a whole world turn: the next seat's upkeep, the round's world
        // systems on a wrap, the monopoly census and every seat's sight,
        // computed on a copy nothing reads again, once per frame.
        // Measured on `civvis site-bench` at 150-200 turns, seeds 7, 11, 13
        // and 17: 1.6-2.0% of all instructions, every checkpoint identical.
        view.set_planning_role(crate::game::PlanningRole::Seat);
        block_refused_production(&mut view, refused);
        block_refused_city_sites(&mut view, &ai.refused_city_sites);
        // The live seat reads Civilization VI's settler lens while it holds a
        // Settler, and every founding forecast takes its nearby-city Loyalty
        // from it; this seat reads the board's. See `Game::board_settler_lens`.
        if view.observed_settlement_loyalty.is_none() && game.player_has_settler(pid) {
            view.observed_settlement_loyalty = Some(game.board_settler_lens_cached(pid));
        }
        // From here to the end of the frame only the plan writes the view,
        // and it writes it through the routes that drop a kept yield. See
        // `ViewYields`.
        ai.view_yields.begin(&mut view);
        view
    };
    for frame in 0..=REPLAN_FRAMES {
        if game.current != pid || game.winner.is_some() {
            return;
        }
        game.flush_deferred_visibility_if_pending();
        ai.policy_window.open(game, pid);
        let deck = game.players[pid].policies.clone();
        let mut view = open_view(ai, game, &refused);
        // The live seat plans on the future tree the host has shown it, with
        // its own guess for every hidden node. See
        // `game/hidden_future_tree.rs`.
        view.plan_on_the_shown_research_tree(pid, &mut ai.research_belief);
        let mapped = view.units.keys().map(|id| (*id, i64::from(*id))).collect();
        let movement_memory = ai.observed_movement_memory();
        let finishing = begin_player_turn(ai, &mut view, pid, &mapped);
        // A volley with a target on the board is fired before the rest of the
        // turn is planned, while a frame is left to plan it in: the plan then
        // reads what the volley did, not what the view expected of it. Planned
        // first, as it was until 2026-12-22, that plan was dropped unread
        // every time, and dropped plans were 4% of all planning time.
        if frame < REPLAN_FRAMES && finishing.fires_on(game) {
            ai.view_yields.count(&view);
            let notes = view.players[pid].counters.clone();
            drop(view);
            game.players[pid].counters.adopt_notes(&notes);
            drop(notes);
            let mut executed_movement = Vec::new();
            ai.production_stands = false;
            execute_frame_recorded(
                game,
                pid,
                &finishing,
                std::iter::empty(),
                &mut executed_movement,
                &mut refused,
                &mut ai.refused_city_sites,
            );
            ai.policy_window.note(game, pid, &deck);
            ai.reconcile_observed_movement(game, movement_memory, &executed_movement);
            record_replan(game, pid);
            continue;
        }
        let before_ordinary = ai.timed_turn_orders_on(&view).then(|| view.clone());
        let ordinary_begin = plan_ordinary(ai, &mut view, pid);
        // Extract the small outputs needed from `view` and drop it before
        // mutating `game` (`adopt_notes`, `city_directives`, and
        // `execute_frame_recorded`). Keeping `view` alive across frame
        // execution leaves `Arc::strong_count == 2` on `Player`,
        // `PlayerAside`, `Counters`, `ExploredSet`, `Unit`, `City`, and
        // `MemoryUnder`, forcing copy-on-write clones on every board write.
        let timed_ordinary = before_ordinary.and_then(|before| {
            let raw = if ai.districts_price_the_improvement_on() {
                final_production_only(view.log.since(ordinary_begin))
            } else {
                view.log.since(ordinary_begin).collect()
            };
            let can_remap_creations = before.next_id == game.next_id && !finishing.fires_on(game);
            ai.prepare_timed_turn_orders(&before, &view, pid, &raw, can_remap_creations)
        });
        let view_counters = view.players[pid].counters.clone();
        let view_food_bias = view.players[pid].citizen_food_bias;
        let view_directives_changed = game.players[pid].citizen_food_bias.to_bits()
            != view_food_bias.to_bits()
            || game.players[pid].city_directives != view.players[pid].city_directives;
        let view_directives =
            view_directives_changed.then(|| view.players[pid].city_directives.clone());
        // The citizens the seat placed, as its directives are: a player's decision.
        let view_placed = (game.players[pid].specialist_locks
            != view.players[pid].specialist_locks)
            .then(|| view.players[pid].specialist_locks.clone());
        let planned_posts = ai.snapshot_planned_post_positions(&view);
        ai.view_yields.count(&view);
        let view_log = std::mem::take(&mut view.log);
        drop(view);

        // The seat's notes (the raids, campaigns and commitments it opened)
        // were written on the view, which is dropped at the end of the frame.
        // Without this every one was lost: over the 41,556 seats of self-play
        // batch 20261211T171649Z-2658 `raid_wars`, `campaign:planned` and
        // `commit:made` read 0 in every row while the journals showed the
        // raids declared, and a gene that reads a note back on a later turn
        // never saw it. Adopted before the frame executes, so the refusals
        // the board counts below land on top of them.
        game.players[pid].counters.adopt_notes(&view_counters);
        drop(view_counters);
        // Governor preferences are player decisions, not predicted resources.
        //
        // Written, and reported, only when the plan changed them. Reporting
        // drops every city yield the board has kept (`Game::board_written`),
        // the rivals' as well as the seat's own, and the next frame's view
        // reads every met rival's cities off the board to correct its model
        // (`Game::player_decision_view`). Reported unconditionally, nothing
        // the board kept ever outlived a frame: a 150-turn site game derived
        // 53,315 city yields on the board and answered none from what it
        // kept. A plan that leaves both as they were has written nothing.
        if let Some(directives) = view_directives {
            game.players[pid].citizen_food_bias = view_food_bias;
            game.players[pid].city_directives = directives;
            game.owner_yields_written(pid);
        }
        if let Some(placed) = view_placed {
            game.players[pid].specialist_locks = placed;
            game.owner_yields_written(pid);
        }
        let mut executed_movement = Vec::new();
        // `districts-price-the-improvement`: like the live bridge, which sends
        // the host only each city's last Produce of a batch, a city's earlier
        // Produce orders this frame are dropped — so a District the planner
        // re-sited before ending its turn never lands on (and bulldozes) the
        // first site. Off, every logged action executes as before.
        let ordinary: Vec<&(usize, Action)> = if let Some(timed) = &timed_ordinary {
            timed.iter().collect()
        } else if ai.districts_price_the_improvement_on() {
            final_production_only(view_log.since(ordinary_begin))
        } else {
            view_log.since(ordinary_begin).collect()
        };
        // A refused order is skipped and the orders behind it still run, as
        // the live bridge sends every logged order. The refusal re-opens the
        // turn when a frame is left to plan it again. See
        // `advanced/frame_steps_past_a_refusal.rs`.
        let (refused_before, cities) = (refused.len(), game.player_city_ids(pid));
        // Only the last frame still has a volley to fire here, and it carries
        // its orders out behind it: no frame is left to plan them again.
        let volleyed = execute_frame_recorded(
            game,
            pid,
            &finishing,
            std::iter::empty(),
            &mut executed_movement,
            &mut refused,
            &mut ai.refused_city_sites,
        );
        let (changed, stepped) = execute_past_refusals(
            game,
            pid,
            ordinary,
            volleyed,
            &mut executed_movement,
            &mut refused,
            &mut ai.refused_city_sites,
        );
        ai.note_frame_steps_past_a_refusal(game, pid, &stepped);
        // The queues this frame chose are on the board, and the next frame
        // may keep them. See `advanced/standing_production.rs`.
        ai.production_stands =
            refused.len() == refused_before && game.player_city_ids(pid) == cities;
        ai.policy_window.note(game, pid, &deck);
        ai.reconcile_observed_movement(game, movement_memory, &executed_movement);
        // The hold drew its posts on the view; a post whose orders the
        // executor did not carry to the board is not held.
        ai.drop_unheld_posts_from_snapshot(&planned_posts, game);
        if !changed {
            break;
        }
        record_replan(game, pid);
    }
    // A random combat outcome can introduce a mandatory city disposition
    // absent from the projection. Clear it before the last free ballots.
    for _ in 0..64 {
        if game.current != pid || game.winner.is_some() {
            break;
        }
        ai.finish_tournament_ballots(game, pid);
        game.fortify_idle_soldiers(pid);
        if game.apply(pid, &Action::EndTurn).is_ok() {
            break;
        }
        let resolution = game.legal_actions(pid).into_iter().find(|action| {
            matches!(
                action,
                Action::KeepCity { .. } | Action::LiberateCity { .. }
            )
        });
        let Some(action) = resolution else {
            break;
        };
        if game.apply(pid, &action).is_err() {
            break;
        }
    }
}

fn record_replan(game: &mut Game, pid: usize) {
    *game.players[pid]
        .counters
        .entry("player:replans".into())
        .or_default() += 1;
}

/// Block every refused production order in a freshly observed view, so the
/// frame planned on it cannot choose the same order again.
fn block_refused_production(view: &mut Game, refused: &[(u32, Item)]) {
    if refused.is_empty() {
        return;
    }
    let mut blocked = (*view.blocked_production).clone();
    for (city, item) in refused {
        blocked
            .entry(*city)
            .or_default()
            .insert(Game::production_block_key(item));
    }
    view.replace_blocked_production(blocked);
}

/// Block every site this seat has been refused a city on, so no frame plans a
/// Settler onto one again. The view is fog-honest and the board is not: a
/// city the seat has never seen, standing within three tiles, makes a site
/// the view offers one the board refuses. Without this the planner re-chose
/// the same site every frame of every turn, and a Settler stood on it for 39
/// turns (ladder proxy, King, seed 37140001: Geneva, unseen, three tiles
/// away). The native bridge already carries host refusals the same way —
/// `refused_sites` into `Game::blocked_city_sites` — so this is that channel,
/// filled from the in-engine board's refusal instead of the host's.
fn block_refused_city_sites(view: &mut Game, refused: &BTreeSet<Pos>) {
    if refused.is_empty() {
        return;
    }
    Arc::make_mut(&mut view.blocked_city_sites).extend(refused.iter().copied());
}

#[cfg(test)]
fn execute_frame<'a>(
    game: &mut Game,
    pid: usize,
    finishing: &super::finishing::WarFinishingVolley,
    ordinary: impl Iterator<Item = &'a (usize, Action)>,
) -> bool {
    execute_frame_recorded(
        game,
        pid,
        finishing,
        ordinary,
        &mut Vec::new(),
        &mut Vec::new(),
        &mut BTreeSet::new(),
    )
}

/// `districts-price-the-improvement`: drop a city's earlier `Produce` of a
/// District when a later `Produce` this frame re-sites the SAME District
/// elsewhere, as the live bridge (which sends only each city's last Produce)
/// effectively does. Nothing else is dropped: collapsing every earlier order
/// left a city idle whenever the board refused its last one (the war-paced
/// Deity read with the wholesale collapse lost 11.5 Production a turn at t100).
fn final_production_only<'a>(
    actions: impl Iterator<Item = &'a (usize, Action)>,
) -> Vec<&'a (usize, Action)> {
    let actions: Vec<&(usize, Action)> = actions.collect();
    let superseded = |index: usize| -> bool {
        let Action::Produce {
            city,
            item: Item::District { district, pos },
        } = &actions[index].1
        else {
            return false;
        };
        actions[index + 1..].iter().any(|(_, later)| {
            matches!(
                later,
                Action::Produce {
                    city: later_city,
                    item: Item::District { district: later_district, pos: later_pos },
                } if later_city == city && later_district == district && later_pos != pos
            )
        })
    };
    (0..actions.len())
        .filter(|&index| !superseded(index))
        .map(|index| actions[index])
        .collect()
}

fn action_is_immediate_replan_attack(action: &Action) -> bool {
    matches!(
        action,
        Action::Attack { .. }
            | Action::Ranged { .. }
            | Action::CityStrike { .. }
            | Action::EncampmentStrike { .. }
            | Action::DistrictStrike { .. }
            | Action::AirStrike { .. }
            | Action::TheologicalAttack { .. }
    )
}

fn action_cannot_explore(action: &Action) -> bool {
    matches!(
        action,
        Action::Produce { .. }
            | Action::Research { .. }
            | Action::Civic { .. }
            | Action::Fortify { .. }
            | Action::SlotPolicy { .. }
            | Action::UnslotPolicy { .. }
            | Action::Government { .. }
            | Action::ChooseDedication { .. }
            | Action::ChoosePantheon { .. }
            | Action::ChooseSecretSociety { .. }
            | Action::AppointGovernor { .. }
            | Action::PromoteGovernor { .. }
            | Action::CongressVote { .. }
            | Action::CallSpecialSession { .. }
            | Action::ProposeDeal { .. }
            | Action::RejectDeal { .. }
            | Action::Denounce { .. }
            | Action::SendDelegation { .. }
            | Action::SendEmbassy { .. }
            | Action::DemandGold { .. }
            | Action::RequestPromise { .. }
            | Action::MoveProduct { .. }
            | Action::EvangelizeBelief { .. }
            | Action::LaunchInquisition { .. }
            | Action::LinkUnits { .. }
            | Action::UnlinkUnits { .. }
            | Action::DisbandUnit { .. }
            | Action::BuyBuilding { .. }
            | Action::RepairImprovement { .. }
            | Action::ClearContamination { .. }
            | Action::ContributeProject { .. }
            | Action::ContributeDistrict { .. }
            | Action::PromoteSpy { .. }
            | Action::SpyEscape { .. }
    )
}

fn execute_frame_recorded<'a>(
    game: &mut Game,
    pid: usize,
    finishing: &super::finishing::WarFinishingVolley,
    ordinary: impl Iterator<Item = &'a (usize, Action)>,
    movement: &mut Vec<(u32, crate::Pos, crate::Pos)>,
    refused: &mut Vec<(u32, Item)>,
    refused_sites: &mut BTreeSet<Pos>,
) -> bool {
    let mut changed = false;
    for (target, actions) in &finishing.execution {
        if game.units.contains_key(target) {
            for action in actions {
                match execute_observed_action_recorded_inner(
                    game,
                    pid,
                    action,
                    !changed,
                    movement,
                    refused,
                    refused_sites,
                ) {
                    Some(refresh) => changed |= refresh,
                    None => return true,
                }
            }
        }
    }
    // Complete the conditional volley as a batch, then observe its actual
    // result before ordinary movement. The frame budget is NOT an attack cap.
    if changed {
        return true;
    }
    for (seat, action) in ordinary {
        if *seat == pid && !matches!(action, Action::EndTurn) {
            match execute_observed_action_recorded_inner(
                game,
                pid,
                action,
                !changed,
                movement,
                refused,
                refused_sites,
            ) {
                Some(refresh) => changed |= refresh,
                None => return true,
            }
        }
    }
    changed
}

/// Carry a frame's ordinary orders to the board, each through the executor's
/// own per-order step. A refusal that would have stopped the frame (`None`) is
/// stepped past, re-opens the turn and is returned with the others; a refused
/// deal or economic order never stopped one and is not. `changed` is whether
/// the frame has re-opened the turn already.
///
/// Ground the frame explored re-opens the turn only while one of the seat's
/// units can still move, as the live bridge's `CivvisFrames.why` asks for a
/// mover before it opens a frame on revealed plots.
fn execute_past_refusals<'a>(
    game: &mut Game,
    pid: usize,
    ordinary: Vec<&'a (usize, Action)>,
    mut changed: bool,
    movement: &mut Vec<(u32, crate::Pos, crate::Pos)>,
    refused: &mut Vec<(u32, Item)>,
    refused_sites: &mut BTreeSet<Pos>,
) -> (bool, Vec<&'a Action>) {
    let mut stepped = Vec::new();
    let explored = game.players[pid].explored.len();
    for (seat, action) in ordinary {
        if game.current != pid || game.winner.is_some() {
            break;
        }
        if *seat != pid || matches!(action, Action::EndTurn) {
            continue;
        }
        match execute_observed_action_recorded_inner(
            game,
            pid,
            action,
            false,
            movement,
            refused,
            refused_sites,
        ) {
            Some(refresh) => changed |= refresh,
            None if game.current == pid && game.winner.is_none() => {
                changed = true;
                stepped.push(action);
            }
            None => break,
        }
    }
    let changed = changed
        || (game.players[pid].explored.len() != explored
            && game
                .units
                .values()
                .any(|unit| unit.owner == pid && unit.moves_left > 0.0));
    (changed, stepped)
}

/// None stops a tactical refusal or terminal batch immediately. Some(false) is an order
/// that leaves the plan standing. Some(true) requests a fresh observation AFTER the batch, preserving the live adapter's bounded
/// batch cadence instead of silently limiting an army to three attacks.
#[cfg(test)]
fn execute_observed_action(game: &mut Game, pid: usize, action: &Action) -> Option<bool> {
    execute_observed_action_recorded(
        game,
        pid,
        action,
        &mut Vec::new(),
        &mut Vec::new(),
        &mut BTreeSet::new(),
    )
}

fn execute_observed_action_recorded(
    game: &mut Game,
    pid: usize,
    action: &Action,
    movement: &mut Vec<(u32, crate::Pos, crate::Pos)>,
    refused: &mut Vec<(u32, Item)>,
    refused_sites: &mut BTreeSet<Pos>,
) -> Option<bool> {
    execute_observed_action_recorded_inner(
        game,
        pid,
        action,
        true,
        movement,
        refused,
        refused_sites,
    )
}

fn execute_observed_action_recorded_inner(
    game: &mut Game,
    pid: usize,
    action: &Action,
    need_refresh_check: bool,
    movement: &mut Vec<(u32, crate::Pos, crate::Pos)>,
    refused: &mut Vec<(u32, Item)>,
    refused_sites: &mut BTreeSet<Pos>,
) -> Option<bool> {
    if game.current != pid || game.winner.is_some() {
        return None;
    }
    let founding = match action {
        Action::FoundCity { unit } => game.units.get(unit).map(|settler| (*unit, settler.pos)),
        _ => None,
    };
    let explored = game.players[pid].explored.len();
    let is_immediate_attack = action_is_immediate_replan_attack(action);
    let cannot_explore = action_cannot_explore(action);
    let allocator = game.next_id;
    let moved_unit = match action {
        Action::Move { unit, .. } | Action::MoveTo { unit, .. } => {
            game.units.get(unit).map(|u| (*unit, u.pos))
        }
        _ => None,
    };
    let defer_safe = cannot_explore
        || matches!(
            action,
            Action::Ranged { .. }
                | Action::CityStrike { .. }
                | Action::EncampmentStrike { .. }
                | Action::DistrictStrike { .. }
                | Action::AirStrike { .. }
                | Action::TheologicalAttack { .. }
        )
        || moved_unit.is_some_and(|(uid, _)| !game.unit_has_special_sight(uid));
    if game.apply(pid, action).is_err() {
        *game.players[pid]
            .counters
            .entry("player:refused".into())
            .or_default() += 1;
        if let Action::Produce { city, item } = action {
            refused.push((*city, item.clone()));
        }
        // Only the site itself is condemned: the Settler's own tile, read
        // before the order and checked against the board's own founding
        // rule, so a refusal for any other reason (a policy, a unit that is
        // not a Settler) blocks nothing. Like the native bridge's, the block
        // lasts the game.
        if let Some((unit, site)) = founding {
            if game
                .units
                .get(&unit)
                .is_some_and(|settler| settler.pos == site)
                && !game.can_found_city(unit)
                && refused_sites.insert(site)
            {
                *game.players[pid]
                    .counters
                    .entry("player:refused_city_site".into())
                    .or_default() += 1;
            }
        }
        // A rejected queue, plot purchase, proposal or financial trade leaves independent
        // production and military orders executable: stopping here can
        // repeat the same economic refusal in every frame and never reach
        // the army. Orders still pay their authoritative costs when applied.
        // District foundations clear terrain; city transfers and access
        // treaties change tactical facts too. Their refusals still invalidate
        // the remaining plan.
        let economic = match action {
            // A failed annexation changes neither ownership nor treasury.
            // Visible borders can have an unseen city, so the view offers a
            // plot the board refuses; aborting repeats it before any queue.
            Action::BuyPlot { .. } => true,
            // A recruitment the board refuses changes nothing on it. The
            // measured case: `great-person-housing` sells a Great Work on the
            // view to free a slot and recruits the Writer; the board refuses
            // the sale, so the slot stays full and it refuses the recruit.
            // Aborting there repeated both refusals in every frame, and no
            // city with an empty queue received its order.
            Action::RecruitGreatPerson { .. } => true,
            // Proposals are validated before being queued. A refusal cannot
            // change peace, borders or terrain, so it must not starve later
            // Builder work or military orders.
            Action::ProposeDeal { .. } => true,
            Action::Produce { item, .. } => !matches!(item, crate::game::Item::District { .. }),
            Action::Trade { offer, request, .. } => {
                offer.cities.is_empty()
                    && request.cities.is_empty()
                    && !offer.open_borders
                    && !request.open_borders
            }
            _ => false,
        };
        // Only a refused queue asks for another look: its city stands idle, and
        // the next frame's view has the item blocked. The other refusals leave
        // the board as the plan read it, so a frame opened on one re-planned
        // the whole turn to repeat itself; no live frame opens on one either.
        return economic.then_some(matches!(action, Action::Produce { .. }));
    }
    if !defer_safe || game.players[pid].team.is_some() {
        game.flush_deferred_visibility_if_pending();
    }
    if let Some((unit, from)) = moved_unit {
        if let Some(to) = game
            .units
            .get(&unit)
            .map(|u| u.pos)
            .filter(|to| *to != from)
        {
            movement.push((unit, from, to));
        }
    }
    Some(
        game.current != pid
            || game.winner.is_some()
            || (need_refresh_check
                && !cannot_explore
                && game.players[pid].explored.len() != explored)
            || game.next_id != allocator
            || is_immediate_attack,
    )
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod execution_tests;

#[cfg(test)]
mod plot_refusal_tests;

#[cfg(test)]
mod kept_yields_tests;

#[cfg(test)]
mod frame_steps_past_a_refusal_tests;

#[cfg(test)]
mod sim_seat_reads_the_settler_lens_tests;

#[cfg(test)]
mod exploration_replans_need_a_sighting_tests;

#[cfg(test)]
mod policy_window_tests;

#[cfg(test)]
mod volley_first_tests;
