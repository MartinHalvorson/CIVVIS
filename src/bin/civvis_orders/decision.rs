//! One reply to the host: the plan of a turn, and every order that comes of it.
//!
//! [`play_turn`] lists the stages. Their order is the contract: a filter sees what the
//! stages before it left, the host carries the orders out in the order they are
//! sent, and what is written down as sent is what really went.

use std::collections::{BTreeMap, BTreeSet};

use civvis::ai::finishing::WarFinishingVolley;
use civvis::ai::{AdvancedAi, GunResourceWant, HostFrameMovement, Learned, PlanReport};
use civvis::game::{Action, Game};
use civvis::hex;
use civvis::mirror::{self, LiveMirror, Snapshot, StateSnapshot};

use super::board_note::{BeforeTurn, Note};
use super::planned_actions::Crossed;
use super::*;

#[path = "decision/creator.rs"]
mod creator;
#[path = "decision/incoming_peace.rs"]
mod incoming_peace;
#[cfg(any(target_arch = "wasm32", test))]
#[path = "decision/learned.rs"]
pub(super) mod learned;
#[path = "decision/plot_upkeep.rs"]
mod plot_upkeep;
#[path = "decision/production_focus.rs"]
mod production_focus;
#[path = "decision/walk_allowance.rs"]
mod walk_allowance;

/// The immutable live-arm identity. Keeping it as one value prevents a new
/// experimental gene from growing the already busy turn-decider signature.
#[derive(Clone, Copy)]
pub(super) struct DecisionArm<'a> {
    /// A named roster already carries its complete genome. Reapplying
    /// the live ledger here can erase a row's own switches on every turn.
    pub(super) roster_plan: bool,
    pub(super) war_from_plan: bool,
    pub(super) forced_on: &'a [&'static str],
    pub(super) withheld: &'a [String],
}

/// What the decider carries from one turn of a game to the next.
#[derive(Clone, Default)]
pub(super) struct DecisionMemory {
    pub(super) ledger: civvis::ai::gene_ledger::LiveLedger,
    /// What each city was last asked to build, by the host's id. It tells our own plan
    /// from a queue the host's ladder filled. See `release_foreign_production`.
    pub(super) ours: BTreeMap<i64, String>,
    pub(super) host_peace_retries: HostPeaceRetries,
    pub(super) host_move_refusals: HostMoveRefusals,
    /// The actuation contract's memory: orders the host has provably refused.
    pub(super) host_order_refusals: HostOrderRefusals,
    pub(super) air_assault_continuation: air_assault_continuation::Continuation,
    pub(super) governor_exchange: governor_exchange::Continuation,
    /// The turn of the last look, and the cities it settled the queues of.
    pub(super) last_look: Option<(u32, BTreeSet<i64>)>,
}

pub(super) fn decide(
    mirror_state: &mut LiveMirror,
    ai: &mut AdvancedAi,
    snapshot: &Snapshot,
    state: &StateSnapshot,
    arm: DecisionArm<'_>,
    memory: &mut DecisionMemory,
) -> String {
    play_turn(mirror_state, ai, snapshot, state, arm, memory, true).reply()
}

/// The in-game dispatcher needs only the ordered actions. Avoid allocating,
/// serializing and parsing a diagnostic trace just to recover those actions,
/// and do not list every legal action twice for a note that nobody reads.
/// With them comes the board as the plan leaves it.
#[cfg(any(target_arch = "wasm32", test))]
pub(super) fn order_rows(
    mirror_state: &mut LiveMirror,
    ai: &mut AdvancedAi,
    snapshot: &Snapshot,
    state: &StateSnapshot,
    arm: DecisionArm<'_>,
    memory: &mut DecisionMemory,
) -> (Vec<Order>, Game) {
    let turn = play_turn(mirror_state, ai, snapshot, state, arm, memory, false);
    (turn.orders, turn.planned)
}

/// Without `told`, the figures that only the reply's note shows are not worked out.
fn play_turn<'a>(
    mirror_state: &'a mut LiveMirror,
    ai: &'a mut AdvancedAi,
    snapshot: &'a Snapshot,
    state: &'a StateSnapshot,
    arm: DecisionArm<'_>,
    memory: &'a mut DecisionMemory,
    told: bool,
) -> Turn<'a> {
    ready_the_agent(mirror_state, ai, state, arm, &mut memory.ledger);

    // A Workshop rival looks at a turn up to three times. Like a simulated seat, it
    // keeps what the look before chose for the same cities, while none stands idle.
    // Its plan can be a named one or, in a new Single Player game, a plain victory:
    // what tells it from the ladder's seat is that the computer plays it.
    let look = Some((
        state.turn,
        state.cities.iter().map(|city| city.id).collect(),
    ));
    let rival = arm.roster_plan || state.seat.computer;
    ai.expect_standing_production(rival && memory.last_look == look);
    memory.last_look = look;

    let scope = Scope {
        told,
        roster_plan: arm.roster_plan,
        learned: None,
    };
    let mut turn = Turn::plan(mirror_state, ai, snapshot, state, memory, scope);
    let work = turn.cross_the_plan(arm.withheld);
    // Decide which Generals are leading before pricing a possible rush.
    // Still issue the orders in their usual place, after the deals.
    let (people, stall) = great_person_orders_led(state, turn.ai.generals_lead_the_army_enabled());
    turn.cross_the_queues(&people);
    let plan = turn.ai.plan_report();
    let (buys_material, refill) = turn.bargain(plan.as_ref());
    turn.use_great_people(people, stall);
    turn.note_production();
    let reclaim = turn.war_peace_and_aid(plan.as_ref(), arm.war_from_plan);
    turn.keep_the_sequence();
    turn.evacuate_writings();
    turn.pass_great_people();
    if let Some(note) = creator::append(turn.ai, &turn.mirror.game, state, &mut turn.orders) {
        turn.notes.push(note);
    }
    if corporation::enabled(state) {
        corporation::reserve_offer(&mut turn.orders);
    }
    turn.hang_the_art();
    turn.route_traders_and_spies();

    let walks = turn.fold_walks();
    turn.cap_walks(&walks);
    turn.choose_better_ground();
    turn.drop_replays();
    turn.continue_exchanges();
    turn.withhold_refused();
    turn.hold_unready_work(work.bound_work);
    let held = air_assault::hold_breach_walk(
        &mut turn.orders,
        turn.ai,
        turn.mirror,
        turn.state,
        &turn.memory.host_order_refusals,
    );
    turn.note("deferred_air_breach_steps", held);
    let held = walk_allowance::hold(
        &mut turn.orders,
        &turn.memory.host_move_refusals,
        turn.mirror,
        turn.snapshot,
        turn.state,
    );
    turn.note("walk_waits_for_full_allowance", held);
    turn.record_moves(&walks);
    let peace_waits = turn.limit_the_batch();

    turn.buy_a_great_work();
    let replying_to_invitation = turn.hotseat_deals(buys_material);
    turn.one_session_at_a_time(buys_material);
    if !replying_to_invitation {
        turn.last_asks(refill);
    }
    let barred = lobby_trade_limits::keep(state, &turn.mirror.game, &mut turn.orders);
    turn.note("asks_the_lobby_bars", barred);
    turn.reserve_envoys(reclaim);
    if told {
        turn.note_the_board(&peace_waits, work.skipped);
    }
    turn.close();
    turn
}

/// Give the agent its switches and what it reads off the host before any plan.
fn ready_the_agent(
    mirror_state: &mut LiveMirror,
    ai: &mut AdvancedAi,
    state: &StateSnapshot,
    arm: DecisionArm<'_>,
    ledger: &mut civvis::ai::gene_ledger::LiveLedger,
) {
    // Every live-bridge adapter and repair, in one place, so that the headless
    // measurement arms play the controller the bridge deploys. The names were
    // checked before the first board was read; a registry that has drifted since must
    // not turn a treatment arm into the deployment arm in the middle of a game.
    if !arm.roster_plan {
        ai.enable_live_bridge_universe();
        ledger.apply(ai, arm.forced_on);
        if let Err(why) = withhold_live_treatments(ai, arm.withheld) {
            eprintln!("civvis-orders: {why}");
            std::process::exit(2);
        }
    }
    ai.observe_native_duel_aluminum_offer(state);
    ai.observe_native_embrasure(state);
    ai.observe_native_space_chop(&mirror_state.game, 0);
    // `unseen-capital-is-unseen`: the city memory was taken before the host's facts
    // about capitals reached the board, and still crowns each rival's first city.
    if ai.unseen_capital_is_unseen() {
        mirror::refresh_city_memory(&mut mirror_state.game);
    }
}

/// How much of a turn is planned, and for whom.
#[derive(Clone, Copy)]
struct Scope {
    /// Work out the figures that only the reply's note shows.
    told: bool,
    /// A named roster plays, which keeps back what its plots cost.
    roster_plan: bool,
    /// Only what a civic, a technology or a Governor title has brought: [`learned`].
    learned: Option<Learned>,
}

/// A turn on its way to the host.
struct Turn<'a> {
    /// The last state the host exported. The plan never touches it.
    mirror: &'a LiveMirror,
    snapshot: &'a Snapshot,
    state: &'a StateSnapshot,
    ai: &'a mut AdvancedAi,
    memory: &'a mut DecisionMemory,
    /// The board the plan was made on, a throwaway.
    planned: Game,
    /// The attacks that finish a war, made before the ordinary plan.
    finishers: WarFinishingVolley,
    /// Where the ordinary plan starts in the planned board's log.
    planned_from: usize,
    before: BeforeTurn,
    opening: Opening,
    orders: Vec<Order>,
    notes: Vec<String>,
}

/// What was settled before the plan was made and is told or used after it.
struct Opening {
    walls_adopted: usize,
    hints_consumed: usize,
    hints_expired: usize,
    queues_released: usize,
    builder_operations_held: usize,
    air_assault_resumed: bool,
    first_pads: Option<FirstPads>,
    friend_gift: FriendGift,
    /// The movement memory before this frame was planned, for
    /// `own-column-is-not-a-refusal`; `None` with the gene off.
    own_column: Option<HostFrameMovement>,
    /// Each Trader before the turn, in words for the note.
    traders: Vec<String>,
}

/// The cities the producer rule lets start a first launch pad, by host id, and what
/// each city was last asked for when the frame opened.
struct FirstPads {
    allowed: BTreeSet<i64>,
    asked: BTreeMap<i64, String>,
}

/// The Gold gift of the turn, or why there is none; `None` with the genes off or a
/// board without the host's rules, where the older pickers answer.
type FriendGift = Option<Result<friend_price::Gift, &'static str>>;

/// What the walks of the batch looked like before each became one order.
struct Walks {
    /// By unit, the first step onto a plot the host has not shown.
    first_unknown_steps: BTreeMap<i64, (i32, i32)>,
    steps: BTreeMap<i64, Vec<(i32, i32)>>,
}

/// A peace that wins back a city-state, and the Envoys to keep for it.
struct EnvoyReclaim {
    /// The city-state itself, or its hostile Suzerain.
    peace_with: i64,
    minor: i64,
    needed: i64,
}

/// The seat's plan of the turn, as the diplomacy lanes read it.
fn plan_facts(plan: Option<&PlanReport>) -> Option<(&str, Option<&str>)> {
    plan.map(|report| (report.strategy, report.victory_target))
}

// ---- before the orders --------------------------------------------------------

impl<'a> Turn<'a> {
    /// Tell the agent what the host shows, and have it play the turn.
    ///
    /// `Ai::take_turn` is a whole simulated turn: it changes queues, spends and ends
    /// the turn. None of that happened in Civilization VI because we asked for a
    /// recommendation, so it plays on a clone, and the next decision never sees a
    /// mixture of one real turn and one imagined one.
    fn plan(
        mirror: &'a LiveMirror,
        ai: &'a mut AdvancedAi,
        snapshot: &'a Snapshot,
        state: &'a StateSnapshot,
        memory: &'a mut DecisionMemory,
        scope: Scope,
    ) -> Self {
        let game = &mirror.game;
        let ours = &mut memory.ours;
        let walls_adopted = adopt_emergency_wall_production(ours, state);
        let (hints_consumed, hints_expired) = settle_deferred_production_hints(ours, state);
        let late_pads = ai.native_first_pad_past_flight(game, 0);
        let first_pads = ai
            .native_first_pad_allowed_cities(game, 0)
            .map(|allowed| FirstPads {
                allowed: mirror
                    .cid_of
                    .iter()
                    .filter(|(_, city)| {
                        let late = late_pads
                            .as_ref()
                            .is_some_and(|(_, l)| l.contains_key(city));
                        allowed.contains(city) && !late
                    })
                    .map(|(host, _)| *host)
                    .collect(),
                asked: ours.clone(),
            });

        let mut planned = game.clone_for_live_orders();
        if scope.roster_plan {
            plot_upkeep::reserve(&mut planned, state);
        }
        // Of the `EndTurn` a plan closes with only whose turn comes next is read.
        planned.close_without_a_next_turn();
        // A hostile seen as the frame opened stays known while our own units walk out
        // of sight of it. See `Game::rival_unit_sight`.
        planned.mark_observed_by(0);
        let friend_gift = set_the_gift_aside(ai, mirror, state, &mut planned);
        ai.hold_lane_alliances(!state.seat.computer);
        if state.seat.computer {
            // In Single Player every order of a rival holds up the person's game for a draw.
            ai.enable_idle_patrols_rest();
        }
        ai.native_plan_for_space_people(&mut planned, state);
        if let Some((deadline, late)) = &late_pads {
            ai.native_plan_skips_late_first_pads(&mut planned, *deadline, late);
        }
        planned.log.track_work_sites();
        ai.observe_air_surge_city_owners(game);
        ai.observe_frame_cities(game);
        keep_paid_queues(ai, mirror, state, ours);
        // The host shows a Trader on its way; the model turns it into a route. Left
        // on the planning board it would be sent a second `TRADE_ROUTE`.
        remove_active_route_traders_from_plan(&mut planned, mirror);
        keep_the_capitals_guard_queue(ai, mirror, state, ours);
        let queues_released = release_foreign_production(&mut planned, &mirror.cid_of, state, ours);

        let logged = planned.log.len();
        let own_column = ai.host_frame_movement();
        // Before the volley, which takes the raiders it wounds off the board: a
        // Settler stepping afterwards must still price them, for the host has left
        // such kills alive. See `AdvancedAi::observe_turn_start_hostiles`.
        ai.observe_confirmed_host_deaths(&planned, state);
        let refusals = &mut memory.host_order_refusals;
        let builder_operations_held =
            tell_refusals(ai, mirror, snapshot, state, refusals, &mut planned);
        // A plan asks again and again what the same cities yield. Kept for its length,
        // as for a seat of the simulator. See `Game::keep_rival_yields`.
        planned.keep_rival_yields(true);
        planned.keep_own_yields(true);
        let (finishers, planned_from, air_assault_resumed) = if let Some(learned) = scope.learned {
            let planned_from = planned.log.len();
            ai.plan_what_was_learned(&mut planned, 0, learned);
            (WarFinishingVolley::default(), planned_from, false)
        } else {
            let assault = &mut memory.air_assault_continuation;
            assault.plan_frame(ai, &mut planned, state, &mirror.civ6_of)
        };
        planned.keep_own_yields(false);
        planned.keep_rival_yields(false);
        let (before, traders) = if scope.told {
            board_before_the_turn(mirror, logged)
        } else {
            (BeforeTurn::uncounted(logged), Vec::new())
        };
        Turn {
            mirror,
            snapshot,
            state,
            ai,
            memory,
            planned,
            finishers,
            planned_from,
            before,
            opening: Opening {
                walls_adopted,
                hints_consumed,
                hints_expired,
                queues_released,
                builder_operations_held,
                air_assault_resumed,
                first_pads,
                friend_gift,
                own_column,
                traders,
            },
            orders: Vec::new(),
            notes: Vec::new(),
        }
    }
}

/// Choose the Gold gift that warms a cold rival, at the host's price, and take the
/// Gold off the planning board before the plan can spend it. See `friend_price`.
fn set_the_gift_aside(
    ai: &AdvancedAi,
    mirror: &LiveMirror,
    state: &StateSnapshot,
    planned: &mut Game,
) -> FriendGift {
    let armed =
        ai.tribute_buys_the_friendship_enabled() || ai.tribute_warms_the_neighbour_enabled();
    let mut choice = armed
        .then(|| {
            friend_price::choose(state, ai.friend_gift_grants_borders_enabled(), |player| {
                ai.friend_gift_sent_lately(player, state.turn)
            })
        })
        .filter(|gift| *gift != Err("friend_gift_hold:no_rules"));
    let mut neutral_seat = None;
    if let Some(Ok(gift)) = choice {
        let seat = (1..planned.players.len())
            .find(|seat| host_player_target(mirror, state, *seat) == Some(gift.player as i64));
        if seat.is_some_and(|seat| ai.mission_goes_first(planned, 0, seat)) {
            choice = Some(Err("friend_gift_hold:mission_first"));
        } else {
            planned.players[0].gold -= gift.gold as f64;
            neutral_seat = seat.filter(|_| gift.neutral);
        }
    } else if armed && ai.friend_gift_grants_borders_enabled() {
        let unmet = planned
            .players
            .iter()
            .skip(1)
            .any(|other| other.alive && other.is_major() && !planned.has_met(0, other.id));
        planned.players[0].gold -= friend_price::kept_for_a_meeting(state, unmet) as f64;
    }
    ai.expect_friend_gift(neutral_seat);
    choice
}

/// A short frontier wall yields to faster work the host has already paid for. Where
/// the wall we asked for did not become the host's queue, the unit it shows there is
/// ours now, instead of an idle slot for a Builder or a Trader. Other queues of the
/// host are not adopted.
fn keep_paid_queues(
    ai: &mut AdvancedAi,
    mirror: &LiveMirror,
    state: &StateSnapshot,
    ours: &mut BTreeMap<i64, String>,
) {
    let game = &mirror.game;
    ai.observe_native_frontier_wall_production(game, 0);
    ai.observe_native_builder_queue(game, 0, state.frame);
    ai.observe_opening_finishes(game, 0);
    for city in &state.cities {
        let unit = city.producing.as_deref();
        let Some(unit) = unit.filter(|head| head.starts_with("UNIT_")) else {
            continue;
        };
        let asked = ours.get(&city.id).map(String::as_str);
        if matches!(
            asked,
            Some("BUILDING_WALLS" | "BUILDING_CASTLE" | "BUILDING_STAR_FORT")
        ) && mirror
            .cid_of
            .get(&city.id)
            .is_some_and(|cid| ai.native_frontier_wall_should_keep_host_queue(game, 0, *cid))
        {
            ours.insert(city.id, unit.to_string());
        }
    }
}

fn keep_the_capitals_guard_queue(
    ai: &mut AdvancedAi,
    mirror: &LiveMirror,
    state: &StateSnapshot,
    ours: &mut BTreeMap<i64, String>,
) {
    let producing = |cid: u32| {
        let mut cities = state.cities.iter();
        let city = cities.find(|city| mirror.cid_of.get(&city.id) == Some(&cid))?;
        let head = city.producing.as_ref().filter(|head| !head.is_empty())?;
        Some((city.id, head.clone()))
    };
    ai.observe_native_capital_ground_queue(&mirror.game, 0, |cid| producing(cid).is_some());
    let kept = ai.native_capital_ground_cover_paid_host_queue(&mirror.game, 0);
    if let Some((city, head)) = kept.and_then(producing) {
        ours.insert(city, head);
    }
}

/// What the host has lately refused, so that the plan does not ask for it again.
/// Returns how many Builder operations are held for it.
fn tell_refusals(
    ai: &mut AdvancedAi,
    mirror: &LiveMirror,
    snapshot: &Snapshot,
    state: &StateSnapshot,
    refusals: &mut HostOrderRefusals,
    planned: &mut Game,
) -> usize {
    let civ6_of = &mirror.civ6_of;
    let operations =
        builder_operation_refusals::refused_operations(planned, civ6_of, state, refusals);
    let held = operations
        .values()
        .flat_map(|sites| sites.values())
        .map(|operations| operations.len())
        .sum();
    ai.set_refused_builder_operations(operations);
    ai.observe_held_builder_steps(planned, civ6_of, &state.held_builder_steps);
    air_assault::apply_cooldowns(planned, civ6_of, state.turn, refusals);
    air_assault::observe(ai, snapshot, state);
    ai.set_refused_combinations(formation_refusals::refused_pairs(
        civ6_of, state.turn, refusals,
    ));
    // `refused-friendship-waits`: read only with the gene on.
    let majors = mirror::modeled_major_player_count(&mirror.game);
    let seats = mirror::host_major_seat_map(state, majors);
    ai.set_refused_friendships(friendship_refusals::refused_seats(&seats, state, refusals));
    // `hold_human_sessions` drops these asks when either deal gene is on.
    let drops = ai.own_price_answers_the_deal_enabled() || ai.own_price_proposes_the_deal_enabled();
    ai.set_unheard_friendships(if drops {
        hotseat_deals::unheard_friendships(&seats, state)
    } else {
        Default::default()
    });
    // The planner must not count placements the outbound cap will discard.
    ai.set_envoy_order_budget(Some(ENVOY_ORDERS_PER_TURN));
    held
}

/// The board's figures before anything acts, and a line on each of our Traders. Asked
/// afterwards, a healthy turn reads no legal action and no unit that can move.
fn board_before_the_turn(mirror: &LiveMirror, logged: usize) -> (BeforeTurn, Vec<String>) {
    let game = &mirror.game;
    let legal = game.legal_actions(0);
    let mine = game.units.iter().filter(|(_, unit)| unit.owner == 0);
    let traders = mine
        .filter(|(_, unit)| unit.kind == "trader")
        .map(|(uid, unit)| {
            let civ6 = mirror.civ6_of.get(uid).copied().unwrap_or_default();
            let active = mirror.active_trade_route_traders.contains(&civ6);
            let is_route =
                |action: &&Action| matches!(action, Action::TradeRoute { unit, .. } if unit == uid);
            let routes = if active {
                0
            } else {
                legal.iter().filter(is_route).count()
            };
            let city = game.city_at(unit.pos).and_then(|cid| game.cities.get(&cid));
            format!(
                "civ6={civ6} city={} moves={:.1} active={active} routes={routes}",
                city.map_or("none", |city| city.name.as_str()),
                unit.moves_left
            )
        })
        .collect();
    let wars = legal
        .iter()
        .filter(|action| board_note::declares_war(action));
    let before = BeforeTurn {
        legal_actions: legal.len(),
        legal_wars: wars.count(),
        movable: board_note::movable(game),
        logged,
    };
    (before, traders)
}

// ---- what the plan asks for ---------------------------------------------------

impl Turn<'_> {
    /// Say `name=count` in the note, unless nothing was counted.
    fn note(&mut self, name: &str, count: usize) {
        self.notes.push_count(name, count);
    }

    fn gold_after_the_plan(&self) -> f64 {
        self.planned.players[0].gold
    }

    /// The finishing attacks, the questions to the host's combat preview, the
    /// citizens' focus and then the plan itself, action by action.
    fn cross_the_plan(&mut self, withheld: &[String]) -> Crossed {
        let mut positions = BTreeMap::new();
        for action in &self.finishers.actions {
            let order = translate_with_pos(action, self.mirror, self.state, &mut positions);
            self.orders.extend(order);
        }
        self.ask_for_previews();
        self.note(
            "builder_operations_held",
            self.opening.builder_operations_held,
        );
        let ai = &*self.ai;
        let focused = append_citizen_growth_orders(
            self.snapshot,
            self.state,
            ai.food_focus_grows_the_small_city(),
            citizen_growth::ProductionLeans {
                settler_pump: ai.settler_pump_leans_on_production(),
                space_city: ai.space_city_leans_on_production()
                    || ai.space_city_focus_auto_armed(&self.mirror.game),
                diplo_wonder: ai.diplo_wonder_leans_on_production(),
                capped_city: ai.capped_city_leans_on_production(),
            },
            &mut self.orders,
        );
        self.note("citizen_growth_orders", focused);
        let seats = campus_places::choose(&self.planned, &self.mirror.city_ids, self.state);
        self.note("campus_places_filled", seats.len());
        self.orders.extend(seats);
        if self.opening.air_assault_resumed {
            self.notes.push("air_assault_continuation=1".into());
        }
        board_note::append_plan_note(
            self.mirror,
            withheld,
            &self.opening.traders,
            &self.finishers,
            &mut self.notes,
        );
        planned_actions::append(
            self.ai,
            self.mirror,
            self.state,
            &self.planned,
            self.planned_from,
            &mut self.memory.ours,
            &mut positions,
            &mut self.orders,
            &mut self.notes,
        )
    }

    /// `battle-planner-3`: the pairs the kill plan wants priced, ahead of the frame's
    /// strikes. Nothing moves for a `preview`; the mod answers it, and the answer
    /// reaches `Game::host_previews` on the turn's next frame.
    fn ask_for_previews(&mut self) {
        for (unit, target, ranged) in self.ai.wanted_previews() {
            if let Some(civ6) = self.mirror.civ6_of.get(&unit) {
                let attack = if ranged { "RANGE_ATTACK" } else { "ATTACK" };
                self.orders.push(Order {
                    kind: "preview",
                    subject: Some(*civ6),
                    verb: Some(attack.to_string()),
                    pos: Some(hex::axial_to_offset(target.0, target.1)),
                });
            }
        }
    }

    /// What each city builds after its present work, and the work that goes first.
    fn cross_the_queues(&mut self, people: &[Order]) {
        let (mirror, state) = (self.mirror, self.state);
        let ours = &mut self.memory.ours;
        let orders = &mut self.orders;
        let hints = match rushed_cities(state, orders, people) {
            Rushed::Cities(rushed) if rushed.is_empty() => 0,
            Rushed::Cities(rushed) => append_next_production_hints(
                self.ai,
                &self.planned,
                mirror,
                state,
                orders,
                ours,
                Some(&rushed),
            ),
            Rushed::Any => append_next_production_hints(
                self.ai,
                &self.planned,
                mirror,
                state,
                orders,
                ours,
                None,
            ),
        };
        let repairs = native_industrial_repair::prioritize(mirror, state, orders, ours);
        let lijia = native_yongle_lijia::prioritize(mirror, state, orders, ours);
        self.note(
            "production_kept",
            usize::from(self.ai.kept_its_production()),
        );
        self.note("production_next_hints", hints);
        self.note("production_next_consumed", self.opening.hints_consumed);
        self.note("production_next_expired", self.opening.hints_expired);
        self.note("short_native_industrial_repairs", repairs);
        if let Some(lijia) = lijia {
            self.notes.push(format!("native_lijia_food={lijia:?}"));
        }
    }

    /// Say what became of the queues that were not our own. A `released` that stays
    /// high all game means our choices are not taking: read the refusal ledger.
    fn note_production(&mut self) {
        self.note("released", self.opening.queues_released);
        self.note(
            "emergency_wall_production_adopted",
            self.opening.walls_adopted,
        );
    }
}

/// Which cities can finish their build before this turn is over (`rushed_cities`).
#[derive(Debug, PartialEq)]
pub(super) enum Rushed {
    Any,
    Cities(BTreeSet<i64>),
}

/// A city's land ends five tiles from its center.
const CITY_LAND: i32 = 5;

/// Normal turn yields arrive after Single Player has handed the seat back,
/// when the controller has discarded its hints. A same-turn rush can finish
/// earlier. Keep the fallback of each city that one can reach, and that of
/// every city on a repair board. Previews for every finishing city were 43% of
/// the two late looks in eight that made any (recorded games, turn 145).
pub(super) fn rushed_cities(state: &StateSnapshot, orders: &[Order], people: &[Order]) -> Rushed {
    if !state.seat.computer || !state.production_recheck {
        return Rushed::Any;
    }
    let mut spots: Vec<(i32, i32)> = Vec::new();
    // The host can offer retirement even while this General leads the
    // army. CivvisComandante.ledByCivvis reserves exactly these two orders.
    for unit in &state.units {
        let Some(person) = unit.great_person.as_ref().filter(|p| p.can_activate) else {
            continue;
        };
        // A mod can change the class. Match the controller's actual test,
        // and keep the fallback if the class could not be read.
        let general = generals_lead_the_army::is_general(&unit.kind)
            && matches!(
                person.class.as_deref(),
                Some("GREAT_PERSON_CLASS_GENERAL" | "GREAT_PERSON_CLASS_COMANDANTE_GENERAL")
            );
        let leads = people.iter().any(|order| {
            order.kind == "unit"
                && order.subject == Some(unit.id)
                && matches!(order.verb.as_deref(), Some("MOVE_TO" | "KEEP_GREAT_PERSON"))
        });
        if !general || !leads {
            spots.push((unit.x, unit.y));
        }
    }
    let mut cities = BTreeSet::new();
    for order in orders {
        match (order.kind, order.verb.as_deref()) {
            ("unit", Some(verb))
                if matches!(
                    verb,
                    "REMOVE_FEATURE" | "HARVEST_RESOURCE" | "ACTIVATE_GREAT_PERSON"
                ) || verb.starts_with("CONTRIBUTE_") =>
            {
                // Where the unit stands, and wherever this batch sends it first.
                let Some(unit) = state
                    .units
                    .iter()
                    .find(|unit| Some(unit.id) == order.subject)
                else {
                    return Rushed::Any;
                };
                spots.push((unit.x, unit.y));
                spots.extend(
                    (orders.iter().chain(people))
                        .filter(|other| other.kind == "unit" && other.subject == order.subject)
                        .filter_map(|other| other.pos),
                );
            }
            ("purchase" | "purchase_faith", Some(item)) => cities.extend(
                (state.cities.iter())
                    .filter(|city| {
                        Some(city.id) == order.subject && city.producing.as_deref() == Some(item)
                    })
                    .map(|city| city.id),
            ),
            _ => {}
        }
    }
    cities.extend(
        (state.cities.iter())
            .filter(|city| {
                (spots.iter()).any(|spot| offset_distance(*spot, (city.x, city.y)) <= CITY_LAND)
            })
            .map(|city| city.id),
    );
    Rushed::Cities(cities)
}

// ---- deals, people and peace --------------------------------------------------

impl Turn<'_> {
    /// The deals with rivals, the most needed first: each lane reads the asks already
    /// in the batch. Return the army purchase flag and any Lab refill that can wait.
    fn bargain(&mut self, plan: Option<&PlanReport>) -> (bool, Option<GunResourceWant>) {
        let facts = plan_facts(plan);
        self.hold_alliances();
        let (mirror, state) = (self.mirror, self.state);
        let ai = &*self.ai;
        let (orders, notes) = (&mut self.orders, &mut self.notes);
        paid_diplomacy::favor(ai, mirror, state, facts, orders, notes);
        paid_diplomacy::passage(ai, mirror, self.snapshot, state, facts, orders, notes);
        paid_diplomacy::captives(ai, mirror, state, facts, orders, notes);
        match self.opening.friend_gift {
            Some(gift) => self.send_the_friend_gift(gift),
            None => paid_diplomacy::tributes(ai, state, orders, notes),
        }

        let ai = &*self.ai;
        let (orders, notes) = (&mut self.orders, &mut self.notes);
        let refusals = &mut self.memory.host_order_refusals;
        resource_asks::gun_resource(ai, mirror, state, refusals, orders, notes);
        // Coal for a laser station the seat has paid for, ahead of the optional fuel
        // for its research buildings.
        native_laser_power::support(ai, &mirror.game, state, orders, notes);
        let refill = resource_asks::science_power_fuel(ai, mirror, state, orders, notes);
        resource_asks::luxury_swap(ai, mirror, state, orders, notes);
        self.buy_luxuries();
        self.sell_a_great_work();

        let gold = self.gold_after_the_plan().floor() as i64;
        let (orders, notes) = (&mut self.orders, &mut self.notes);
        let material = resource_asks::army_materials(self.ai, mirror, state, gold, orders, notes);
        let sales = orders.iter().filter(|order| order.kind == "sell").count();
        self.note("sales", sales);
        (material, refill)
    }

    fn hold_alliances(&mut self) {
        // `military-alliance-shield-2`: the host player and the type its ask went to.
        let ask = self.ai.military_alliance_shield_ask();
        let shield = ask.and_then(|(partner, kind)| {
            let partner = host_player_target(self.mirror, self.state, partner)?;
            Some((partner, civ6_alliance_type(kind)?))
        });
        // A computer player's seat allies with other engines alone, as in our own game:
        // they answer by their own plans, not by Civ VI's opinion of us.
        let held = if self.state.seat.computer {
            0
        } else {
            let crosses = self.ai.lane_alliances_cross(&self.mirror.game);
            drop_off_lane_alliances(crosses, shield, &mut self.orders)
        };
        self.note("alliance_hold:off_lane", held);
    }

    fn send_the_friend_gift(&mut self, gift: Result<friend_price::Gift, &'static str>) {
        let sent = gift.and_then(|gift| {
            friend_price::append(gift, &mut self.orders)?;
            self.ai.note_friend_gift(gift.player, self.state.turn);
            Ok(gift)
        });
        match sent {
            Ok(gift) => self.notes.push(format!(
                "friend_gift={}:{}{}{}{}",
                gift.player,
                gift.gold,
                if gift.per_turn > 0 {
                    format!("+{}/turn", gift.per_turn)
                } else {
                    String::new()
                },
                if gift.neutral { ":neutral" } else { "" },
                if gift.borders { ":borders" } else { "" }
            )),
            Err("friend_gift_hold:none_in_reach") => {}
            Err(why) => self.notes.push(why.to_string()),
        }
    }

    /// Gold for a luxury the seat lacks (`luxury-buy-asks`), and a second round three
    /// turns later (`luxury-asks-twice-a-week`). The note has the holds worth a
    /// glance: a shortage that stands because the seat cannot pay or nobody sells.
    fn buy_luxuries(&mut self) {
        if self.ai.luxury_buy_asks_enabled() {
            match append_luxury_buy_order(self.state, &mut self.orders) {
                None => self.notes.push("luxury_buy=1".to_string()),
                Some(
                    why @ ("luxury_buy_hold:income"
                    | "luxury_buy_hold:treasury"
                    | "luxury_buy_hold:no_stock"
                    | "luxury_buy_hold:no_seller"),
                ) => self.notes.push(why.to_string()),
                Some(_) => {}
            }
        }
        if self.ai.luxury_asks_twice_a_week_enabled() || self.state.deals.is_some() {
            match luxury_second_round::append(self.state, &mut self.orders) {
                None => self.notes.push("luxury_second=1".to_string()),
                Some("luxury_second_hold:cadence" | "luxury_second_hold:no_lift") => {}
                Some(why) => self.notes.push(why.to_string()),
            }
        }
    }

    /// Sell a placed Great Work to free its slot for a person who has none.
    fn sell_a_great_work(&mut self) {
        // `great-works-never-wait`: the Culture seat sells none. The note names the
        // turns a sale would have gone out, which depends on the deals in the batch.
        if self.ai.culture_keeps_its_great_works(&self.mirror.game) {
            let deals = self.orders.iter();
            let mut deals: Vec<Order> = deals
                .filter(|order| matches!(order.kind, "sell" | "buy"))
                .map(|order| Order {
                    kind: order.kind,
                    subject: order.subject,
                    verb: order.verb.clone(),
                    pos: order.pos,
                })
                .collect();
            if append_work_sale_order(self.state, &mut deals).is_none() {
                self.notes
                    .push("work_sale_held=culture_keeps_its_works".to_string());
            }
            return;
        }
        match append_work_sale_order(self.state, &mut self.orders) {
            None => self.notes.push("work_sale=1".to_string()),
            // A person whose kind has no placed work to free, or nobody at peace to
            // sell to.
            Some(why @ ("work_sale_hold:no_matching_work" | "work_sale_hold:no_buyer")) => {
                self.notes.push(why.to_string());
            }
            Some(_) => {}
        }
    }

    /// Orders for the Great People on the map, by the rules on where each may go.
    fn use_great_people(&mut self, mut people: Vec<Order>, stall: GreatPersonStall) {
        let (ai, state, game) = (&*self.ai, self.state, &self.mirror.game);
        let notes = &mut self.notes;
        if ai.writers_skip_the_palace(game) {
            let moved = great_works_never_wait::retarget_writers(state, &mut people);
            notes.push_count("writer_palace_retargets", moved);
        }
        if ai.palace_makes_room_for_the_music_on() {
            let moved = palace_makes_room_for_the_music::keep_the_palace(state, &mut people);
            notes.push_count("music_palace_retargets", moved);
        }
        if ai.kristina_fills_to_theme_on(game, 0) {
            let moved = kristina_fills_to_theme::retarget(state, &mut people);
            notes.push_count("kristina_theme_retargets", moved);
        }
        // The host refuses Activate to every Great Person on a shared plot.
        if ai.stacked_great_people_step_apart_on() {
            let stepped =
                stacked_great_people_step_apart::step_apart(state, self.snapshot, &mut people);
            notes.push_count("stacked_people_stepped_apart", stepped);
            let freed =
                stacked_great_people_step_apart::free_the_slot(state, self.snapshot, &mut people);
            notes.push_count("idle_people_freed_a_slot", freed);
        }
        notes.push_count("generals_leading", stall.generals_leading);
        notes.push_count("great_people_orders", people.len());
        notes.push_count("retired_founded_prophets", stall.retired_prophets);
        if stall.total() > 0 {
            // The split tells a cooldown frame from a person the empire cannot use.
            notes.push(format!(
                "great_people_without_activation_target={} (cooldown={} no_plot={} no_empty_slot={})",
                stall.total(),
                stall.on_cooldown,
                stall.no_activation_plot,
                stall.no_empty_slot,
            ));
        }
        // Retirements go first: other units of this batch want to walk through the
        // plot, and the host carries the orders out in turn.
        let (retired, others): (Vec<Order>, Vec<Order>) = people
            .into_iter()
            .partition(|order| order.verb.as_deref() == Some("DELETE"));
        self.orders.splice(0..0, retired);
        self.orders.extend(others);
    }

    /// The plan's wars and peaces, the gift to an emergency, and the peace that wins
    /// a city-state back.
    fn war_peace_and_aid(
        &mut self,
        plan: Option<&PlanReport>,
        war_from_plan: bool,
    ) -> Option<EnvoyReclaim> {
        let state = self.state;
        planned_war_and_peace::append_planned_war_and_peace(
            plan,
            war_from_plan,
            state,
            mirror::modeled_major_player_count(&self.mirror.game),
            &mut self.orders,
            &mut self.notes,
        );
        match append_aid_gift_order(state, &mut self.orders) {
            None => self.notes.push("aid_gift=1".to_string()),
            // The one hold worth telling: the emergency could be finished, but
            // another order of this batch changes how we stand with its target.
            Some(why @ "aid_gift_hold:diplomacy_conflict") => self.notes.push(why.to_string()),
            Some(_) => {}
        }
        // Peace with the city-state itself comes first, for it cannot cost a war with
        // a major. Failing that, a peace the plan chose with its hostile Suzerain.
        if let Some((minor, needed)) = queue_city_state_envoy_reclaim(&mut self.orders, state) {
            return Some(EnvoyReclaim {
                peace_with: minor,
                minor,
                needed,
            });
        }
        planned_suzerain_peace_envoy_reclaim(&self.orders, state).map(
            |(suzerain, minor, needed)| EnvoyReclaim {
                peace_with: suzerain,
                minor,
                needed,
            },
        )
    }

    /// Hold what may only follow an order of this batch once the host has answered.
    fn keep_the_sequence(&mut self) {
        let orders = std::mem::take(&mut self.orders);
        let (orders, waiting) = defer_great_person_plot_conflicts(orders, self.state);
        self.orders = orders;
        self.note("deferred_activation_plot_conflicts", waiting);
        let waiting = air_assault::defer_followups(
            &mut self.orders,
            self.ai.planned_air_city_assault(),
            self.snapshot,
            &self.mirror.civ6_of,
        );
        self.note("air_assault_phase_deferred", waiting);
    }

    /// Pass the offered Great People the seat cannot use, or who would take the place
    /// of a space-race person still to come.
    fn pass_great_people(&mut self) {
        let (ai, game) = (&mut *self.ai, &self.mirror.game);
        for (kind, class) in stranded_scientist_passes_the_claim::CLASSES {
            let person = ai.stranded_person_to_pass(game, 0, kind);
            let (dropped, passed) =
                stranded_scientist_passes_the_claim::apply(class, person, &mut self.orders);
            if dropped > 0 || passed {
                let passed = u8::from(passed);
                self.notes
                    .push(format!("stranded_{kind}_dropped={dropped},passed={passed}"));
            }
        }
        let waits = ai.space_person_waits(game, 0);
        let (dropped, passed) = space_person_is_worth_the_wait::apply(waits, &mut self.orders);
        if dropped > 0 || passed > 0 {
            self.notes.push(format!(
                "space_person_wait_dropped={dropped},passed={passed}"
            ));
        }
    }
}

// ---- works, routes and walks --------------------------------------------------

impl Turn<'_> {
    fn move_a_work(&mut self, kind: &'static str, work: (i64, String, i64, i32)) -> bool {
        let (source, work, destination, slot) = work;
        let Ok(destination) = i32::try_from(destination) else {
            return false;
        };
        self.orders.push(Order {
            kind,
            subject: Some(source),
            verb: Some(work),
            pos: Some((destination, slot)),
        });
        true
    }

    /// Take the Writings out of a city that may fall.
    fn evacuate_writings(&mut self) {
        let (state, game) = (self.state, &self.mirror.game);
        for work in self.ai.native_writing_evacuations(game, 0, state) {
            self.move_a_work("writing_evacuation", work);
        }
    }

    /// The mod makes at most one `palace_rehang` or `museum_swap` a turn
    /// (`CivvisMuseumSwaps.lastTurn`), so a Palace that makes room for a Musician
    /// leaves the museums for another turn.
    fn hang_the_art(&mut self) {
        let (state, game) = (self.state, &self.mirror.game);
        if self.ai.palace_makes_room_for_the_music_on() {
            if let Some(rehang) = palace_makes_room_for_the_music::rehang(state) {
                self.notes.push("palace_rehang=1".to_string());
                self.orders.push(rehang);
                return;
            }
        }
        // A work inside its ten-turn lock is not proposed. See `locked_art`.
        let mut locked = 0;
        for swap in self.ai.native_art_museum_swaps(game, 0, state) {
            if locked_art::locked(state, swap.0, &swap.1, swap.2, swap.3) {
                locked += 1;
            } else if self.move_a_work("museum_swap", swap) {
                break;
            }
        }
        self.note("museum_swaps_wait_for_the_art_lock", locked);
    }

    fn route_traders_and_spies(&mut self) {
        let mirror = self.mirror;
        let (held, relocated) = trader_origin_coverage::prepare(
            self.ai,
            &mirror.game,
            &mirror.uid_of,
            &mirror.active_trade_route_traders,
            &mut self.orders,
            self.state,
        );
        self.note("culture_trade_origin_transfers", relocated);
        self.note("trader_routes_wait_for_movement", held);
        if rear_trade_route::apply(self.ai, mirror, &mut self.orders, &mut self.memory.ours) {
            self.notes.push("rear_second_trade_slot=1".to_owned());
        }
        let held = spy_travel_posts::hold_spent_departures(&mut self.orders, self.state);
        self.note("spy_travel_waits_for_movement", held);
    }

    /// Make each unit's steps one order to its last hex, where the host can walk the
    /// whole way, and avoid stopping on occupied tiles.
    fn fold_walks(&mut self) -> Walks {
        let (mirror, state) = (self.mirror, self.state);
        // Shorten the raw walk first so the probe and every path consumer
        // below describe only steps we actually intend to issue.
        let stops = self
            .memory
            .host_move_refusals
            .closed_ground
            .charted_approaches(&mut self.orders, state, self.snapshot, &mirror.game);
        self.note("charted_border_approaches", stops);
        // Read before the fold. `HostMoveRefusals` uses the step only if the host then
        // leaves the unit exactly where it stood.
        let first_unknown_steps = first_unknown_coalesced_steps(&self.orders, self.snapshot);
        // The site rides on the found, so the mod founds only where the walk was meant
        // to end.
        let sites = stamp_found_sites(&mut self.orders, state);
        self.note("found_sites", sites);
        let local_routes = self.local_routes();
        self.note("wounded_local_routes", local_routes.len());
        let steps = open_walk_steps(&self.orders);

        let held = held_on_board(&self.orders, mirror);
        let crossed = cross_held_steps(&mut self.orders, held);
        self.note("own_line_crossed", crossed);
        let (orders, waiting, folded) = coalesce_unit_paths_except(
            std::mem::take(&mut self.orders),
            state.seat.order_queue,
            &local_routes,
            &capture_tiles(state),
        );
        self.orders = orders;
        let dropped = drop_noop_opening_moves(&mut self.orders, state);
        self.note("noop_opening_moves_dropped", dropped);
        self.note("coalesced_path_steps", folded);
        if self.ai.own_column_is_not_a_refusal_enabled() && !steps.is_empty() {
            let held = held_on_board(&self.orders, mirror);
            let moved = retarget_friendly_held_walks(&mut self.orders, &steps, held);
            self.note("own_column_retargeted", moved);
        }
        self.note("deferred_unit_followups", waiting);
        if self.ai.ranged_before_melee_enabled() {
            let moved = ranged_before_melee(&mut self.orders);
            self.note("ranged_before_melee", moved);
        }
        Walks {
            first_unknown_steps,
            steps,
        }
    }

    /// The units that walk step by step: the wounded, and those whose long walk the
    /// host has just left where it began.
    fn local_routes(&self) -> BTreeSet<i64> {
        let state = self.state;
        let retries = self.memory.host_move_refusals.local_retry.iter();
        let stuck = retries.filter(|(uid, (turn, from))| {
            let mut units = state.units.iter();
            *turn == state.turn && units.any(|unit| unit.id == **uid && (unit.x, unit.y) == *from)
        });
        let mut routes = wounded_local_routes(state);
        routes.extend(stuck.map(|(uid, _)| *uid));
        routes
    }

    /// Stop walks at the edge of what the host has shown, and part two walks that end
    /// on one hex.
    fn cap_walks(&mut self, walks: &Walks) {
        let state = self.state;
        if state.seat.moves_at_turn_start {
            // Units the host had walked before this frame. Zero is the healthy reading
            // once every MOVE_TO is capped to the turn's reach.
            self.note("moves_short", self.mirror.units_short_of_movement());
        }
        let probes = self.memory.host_move_refusals.cap_pending_frontier_moves(
            &mut self.orders,
            state,
            &walks.first_unknown_steps,
        );
        self.note("host_frontier_probes", probes);
        let parted =
            resolve_same_frame_move_collisions(&mut self.orders, &walks.steps, self.mirror, state);
        self.note("same_frame_move_collisions_resolved", parted);
    }

    /// Move sites the plan chose to ground that serves better by the host's own facts.
    fn choose_better_ground(&mut self) {
        let (ai, mirror) = (&*self.ai, self.mirror);
        let memory = &mut self.memory;
        let (orders, notes) = (&mut self.orders, &mut self.notes);
        let dead = &memory.host_move_refusals.dead;
        let jobs = culture_ski_resorts::append(ai, mirror, dead, orders);
        notes.push_count("culture_ski_jobs", jobs);
        let moved = campus_above_sea::retarget(ai, mirror, orders);
        notes.push_count("campus_above_the_sea", moved);
        let moved = spaceport_above_sea::retarget(ai, mirror, orders);
        notes.push_count("spaceport_above_the_sea", moved);
        let moved = native_district_high_ground::retarget(ai, mirror, orders);
        notes.push_count("native_district_high_ground", moved);
        let moved = wonder_ground::retarget(ai, mirror, orders);
        notes.push_count("wonder_ground", moved);
        let refusals = &mut memory.host_order_refusals;
        let saved = worked_improvement::retarget(ai, mirror, refusals, self.state.turn, orders);
        notes.push_count("worked_improvements_saved", saved);
        if let Some(pads) = &self.opening.first_pads {
            let ours = &mut memory.ours;
            let held = keep_observed_first_pad_floor(orders, &pads.allowed, &pads.asked, ours);
            notes.push_count("observed_first_pad_held", held);
        }
    }
}

// ---- what the host would refuse -----------------------------------------------

impl Turn<'_> {
    /// A second frame of one turn is planned from the first frame's tiles. Drop what
    /// was already sent; a strike may be tried again.
    fn drop_replays(&mut self) {
        let state = self.state;
        let detours = native_settler_detour::continue_route(
            &self.memory.host_order_refusals,
            self.snapshot,
            state,
            &mut self.orders,
        );
        self.note("settler_detour", detours);
        let game = &self.mirror.game;
        let held = self.memory.host_move_refusals.hold_uncharted_retries(
            &mut self.orders,
            state,
            self.snapshot,
            |a, b| {
                use civvis::hex::offset_to_axial;
                game.wdist(offset_to_axial(a.0, a.1), offset_to_axial(b.0, b.1))
            },
        );
        self.note("uncharted_firing_retries_held", held);
        let moves = &mut self.memory.host_move_refusals;
        let replays =
            moves.suppress_same_turn_replays(&mut self.orders, state, &mut self.memory.ours);
        let resent = moves.resend_cleared_chained_moves(&mut self.orders, state);
        self.note("same_turn_replays", replays);
        self.note("chained_moves_resent", resent);
    }

    /// Exchanges begun on an earlier turn. They pass the same refusal filter and enter
    /// the same record as an order planned now.
    fn continue_exchanges(&mut self) {
        let state = self.state;
        if let Some(note) = self
            .memory
            .governor_exchange
            .prepare(state, &mut self.orders)
        {
            self.notes.push(format!("governor_exchange={note}"));
        }
        if let Some((city, uid, chop, pos)) = self.ai.native_space_chop_choice(state.turn) {
            let orders = &mut self.orders;
            if apply_ready_native_space_chop(self.mirror, state, orders, city, uid, chop, pos) {
                self.ai.note_native_space_chop_order(state.turn, uid);
                self.notes.push("native_space_chop=1".to_owned());
            }
        }
    }

    /// The actuation contract: an order that failed `ORDER_REFUSAL_STRIKES` times
    /// running for one reason is not sent for `ORDER_REFUSAL_COOLDOWN_TURNS`. It comes
    /// after every other suppressor, so that it judges the orders that would really
    /// have gone, and before `record_moves`, which writes down what was sent.
    fn withhold_refused(&mut self) {
        let (mirror, state) = (self.mirror, self.state);
        let refusals = &mut self.memory.host_order_refusals;
        let (orders, notes) = (&mut self.orders, &mut self.notes);
        // `tribute-and-friendship-land`: a friendship ask goes alone, without a
        // delegation or an embassy to the same rival, and is never withheld here. Its
        // three "failures" are one refusal and the two turns after it, which the mod's
        // own five-turn window refuses unasked.
        let friendship_lands = self.ai.tribute_and_friendship_land_enabled();
        if friendship_lands {
            let held = friendship_asks_alone(orders);
            notes.push_count("mission_held_for_friendship", held);
        }
        if mirror.game.victory_conditions.science {
            let retries = &mut self.memory.host_peace_retries;
            retries.observe(state);
            if let Some((target, cap)) =
                native_launch_peace::price_retry(orders, state, retries, refusals)
            {
                notes.push(format!("launch_peace_retry={target} cap={cap}"));
            }
        }
        // Reads the district sites as the batch now has them, deferred ones included.
        orders.extend(native_plot_swap::choose(self.snapshot, state, orders));
        let moved = refusals.retarget_city_strikes(mirror, state, orders);
        notes.push_count("city_strike_retargeted", moved);

        let (kept, refused, spared) = withhold_refused_orders_sparing(
            std::mem::take(orders),
            state,
            refusals,
            |order, reason| {
                (friendship_lands && order.kind == "friendship")
                    || declined_peace_is_paced_elsewhere(order, reason)
            },
        );
        *orders = kept;
        notes.push_count("diplomacy_ask_spared", spared);
        if !refused.is_empty() {
            let count = refused.len();
            notes.push(format!("withheld_refused={count} [{}]", refused.join("; ")));
        }
        let sent = orders.len();
        orders.retain(|order| !builder_operation_refusals::is_current_denial(order, state));
        notes.push_count("same_turn_builder_denials", sent - orders.len());
    }

    /// Hold the work whose plot is not reached or not yet ours, take back escort orders
    /// that undo each other, and part a Settler from a guard that walks elsewhere. Only
    /// on orders the host can still receive: a move
    /// withheld above cannot depend on an escort.
    fn hold_unready_work(&mut self, bound: builder_work_sites::BoundSites) {
        let (snapshot, state) = (self.snapshot, self.state);
        let (orders, notes) = (&mut self.orders, &mut self.notes);
        notes.push_count("deferred_tile_work", bound.defer_unreached(orders, state));
        let rules = &self.mirror.game.rules;
        let held = defer_unowned_same_frame_improvements(orders, snapshot, state, rules);
        notes.push_count("deferred_unowned_improves", held);
        let cancelled = formation_cancellation::cancel(orders, state);
        notes.push_count("cancelled_escort_pairs", cancelled);
        notes.push_count(
            "shared_escort_steps",
            escorts_part_ways::keep_shared_steps(orders, state),
        );
        notes.push_count("parted_escorts", escorts_part_ways::part(orders, state));
        if state.seat.order_queue {
            // The actions that still ride the mod's queue for a unit this frame.
            notes.push_count("sequenced_unit_followups", sequenced_unit_followups(orders));
        }
    }

    /// Write down where each move sends which unit, so that the next turn's positions
    /// can prove a destination closed. See `HostMoveRefusals`.
    fn record_moves(&mut self, walks: &Walks) {
        let state = self.state;
        let assault = self.ai.planned_air_city_assault();
        let air = &mut self.memory.air_assault_continuation;
        // The body in a sortie report can be just a spotter. Retain its
        // host identity only if the observed volley deferred a city attack.
        let taker = assault.and_then(|plan| {
            let uid = plan.cavalry?;
            let attacks = self
                .planned
                .log
                .since(self.planned_from)
                .any(|(seat, action)| {
                    *seat == 0
                        && matches!(action, Action::Attack { unit, target }
                    if *unit == uid && *target == plan.target)
                });
            if !attacks {
                return None;
            }
            self.mirror.civ6_of.get(&uid).copied()
        });
        air.record(state, assault, &self.orders, taker);
        let moves = &mut self.memory.host_move_refusals;
        moves.record(&self.orders, state, &walks.first_unknown_steps);
        self.notes.push_count("host_dead_plots", moves.dead.len());
        self.notes.push_count(
            "host_closed_fog_plots",
            moves.closed_ground.closed_on(state.turn),
        );
    }

    /// The host's limits on Governors, Envoys and peace asks. Returns the rivals whose
    /// peace waits out its cooldown.
    fn limit_the_batch(&mut self) -> Vec<i64> {
        let (state, game) = (self.state, &self.mirror.game);
        let (orders, waiting) =
            defer_governor_followups(std::mem::take(&mut self.orders), state.seat.lines_up_titles);
        self.note("deferred_governor_followups", waiting);
        let (orders, waiting) = bound_envoy_orders(orders);
        let sent = orders.iter().filter(|order| order.kind == "envoy").count();
        if sent > 0 || waiting > 0 {
            // `envoys unspent N` in the economy note is the same fact from the host.
            let held = game.players[0].envoys_free;
            self.notes.push(format!(
                "envoy_orders={sent} deferred={waiting} held={held}"
            ));
        }
        // Only now: an offer held back before a sortie was never made, so it may not
        // start the retry clock, nor reserve Envoys for a peace that did not happen.
        let (orders, peace_waits) =
            defer_host_peace_retries(orders, state, &mut self.memory.host_peace_retries);
        self.orders = orders;
        let first = peace_priority::prioritize(state, &mut self.orders, |a, b| game.wdist(a, b));
        if let Some(rival) = first {
            self.notes.push(format!("peace_first={rival}"));
        }
        peace_waits
    }
}

// ---- the last deals, and the reply --------------------------------------------

impl Turn<'_> {
    /// Buy a Great Work, unless the batch already buys something the seat needs more.
    /// The AI says whether and from whom; the host names a work that is for sale.
    fn buy_a_great_work(&mut self) {
        if self.orders.iter().any(|order| order.kind == "buy") {
            return;
        }
        let state = self.state;
        let activation_pending = state.units.iter().any(|unit| self.fills_a_slot(unit));
        let Some((seller, ceiling, max_gold, max_gpt)) = self.ai.culture_work_purchase_ask(
            &self.mirror.game,
            0,
            self.gold_after_the_plan(),
            state.gold_per_turn,
            activation_pending,
        ) else {
            return;
        };
        if let Some(rival) = mirror::host_rival_for_seat(state, seller, 0) {
            self.orders.push(Order {
                kind: "buy",
                subject: Some(rival.player as i64),
                verb: Some(format!("GREATWORK_ANY;GPT_CAP={max_gpt}")),
                pos: Some((ceiling, max_gold)),
            });
            self.notes.push("culture_work_buy=1".to_string());
        }
    }

    /// Whether `unit` is a Writer, an Artist or a Musician about to fill a slot.
    fn fills_a_slot(&self, unit: &mirror::StateUnit) -> bool {
        let Some(person) = &unit.great_person else {
            return false;
        };
        let ordered = || {
            self.orders.iter().any(|order| {
                order.kind == "unit"
                    && order.subject == Some(unit.id)
                    && order.verb.as_deref() == Some("ACTIVATE_GREAT_PERSON")
            })
        };
        (person.can_activate || ordered())
            && matches!(
                person.class.as_deref(),
                Some(
                    "GREAT_PERSON_CLASS_WRITER"
                        | "GREAT_PERSON_CLASS_ARTIST"
                        | "GREAT_PERSON_CLASS_MUSICIAN"
                )
            )
    }

    /// Deals at a table with people, by the seat's own prices. See `hotseat_deals`.
    /// True when a strategic reply took the session.
    fn hotseat_deals(&mut self, buys_material: bool) -> bool {
        let state = self.state;
        // The mod refuses an ask for equal terms from a human seat unsent.
        let (dropped, engine_offers) = hotseat_deals::drop_human_seat_asks(state, &mut self.orders);
        self.note("human_seat_asks_dropped", dropped);
        let answers = self.ai.own_price_answers_the_deal_enabled();
        let proposes = self.ai.own_price_proposes_the_deal_enabled();
        if answers || proposes {
            let held = hotseat_deals::hold_human_sessions(state, &mut self.orders);
            self.note("own_price_human_sessions_held", held);
        }
        let (ai, mirror) = (&*self.ai, self.mirror);
        self.orders
            .extend(hotseat_deals::pact_welcome(state, |player| {
                (0..mirror.game.players.len()).any(|seat| {
                    host_player_target(mirror, state, seat) == Some(player as i64)
                        && ai.welcomes_a_pact(&mirror.game, 0, seat)
                })
            }));
        let target = self.ai.victory_target();
        let refusals = &self.memory.host_order_refusals;
        // Strategic agreements use the receiver's plan, even for a named
        // seat that has not opted into pricing resource and gold trades.
        if let Some(order) = incoming_peace::reply(state, refusals, |from, gold, per_turn| {
            let seats = mirror::host_major_seat_map(
                state,
                mirror::modeled_major_player_count(&mirror.game),
            );
            seats
                .get(&from)
                .is_some_and(|&seat| ai.welcomes_peace(&mirror.game, 0, seat, gold, per_turn))
        }) {
            if joint_war::reserve_reply(&mut self.orders, buys_material) {
                self.notes.push(format!(
                    "peace_offer={}:ACCEPT",
                    order.subject.unwrap_or(-1)
                ));
                self.orders.push(order);
                return true;
            }
            self.notes.push_count("peace_offer_held", 1);
        }
        let replies = hotseat_deals::answer_orders_with_invitations(
            state,
            target,
            answers,
            refusals,
            |from, rival| joint_war::welcome(ai, mirror, state, from, rival),
        );
        let mut deals = replies.orders;
        self.notes.extend(replies.notes);
        if proposes && !replies.invitation {
            if !answers {
                solo_passage::replies(mirror, state, &mut deals);
            }
            if let Some((order, note)) =
                hotseat_deals::propose_order(state, target, refusals, &engine_offers)
            {
                deals.push(order);
                self.notes.push(note);
            }
        }
        // `withhold_refused` ran before these were made.
        let withheld = hotseat_deals::withheld_deal_orders(&mut deals, refusals, state.turn);
        if !withheld.is_empty() {
            let count = withheld.len();
            let withheld = withheld.join("; ");
            self.notes
                .push(format!("own_price_deal_withheld={count} [{withheld}]"));
        }
        let held_sessions = hotseat_deals::keep_one_hotseat_session(state, &mut deals);
        self.note("hotseat_deal_sessions_held", held_sessions);
        let replying = replies.invitation && !deals.is_empty();
        if replying && !joint_war::reserve_reply(&mut self.orders, buys_material) {
            self.note("joint_war_reply_held", 1);
            return false;
        }
        self.orders.extend(deals);
        replying
    }

    /// A deal, a war, a peace and an alliance each open a session with the rival, and
    /// the host refuses a second beside it, or freezes. A war or a peace goes before a
    /// deal, the army's material before an alliance, an alliance before other deals.
    fn one_session_at_a_time(&mut self, buys_material: bool) {
        let held = joint_war::one_session(&mut self.orders, buys_material);
        self.note("joint_war_session_held", held);
        let dropped = drop_deals_beside_war_or_peace(&mut self.orders, self.state);
        self.note("deals_dropped_for_war_or_peace", dropped);
        let waiting = defer_alliances_for_defensive_material(&mut self.orders, buys_material);
        self.note("alliances_deferred_for_upgrade_material", waiting);
        let held = hold_deals_beside_an_alliance(&mut self.orders);
        self.note("deals_held_beside_alliance", held);
        let held = hotseat_deals::hold_luxuries_for_upgrades(self.state, &mut self.orders);
        self.note("luxuries_held_for_upgrades", held);
    }

    /// The asks that take only what the batch leaves. They come last so that none can
    /// displace a deal, a peace or a rescue already asked for.
    fn last_asks(&mut self, refill: Option<GunResourceWant>) {
        if self.orders.iter().any(|order| order.kind == "joint_war") {
            return;
        }
        let state = self.state;
        if prepare_favor_market(state, &mut self.orders) {
            self.notes.push("favor_market=1".to_string());
        }
        let gold = self.gold_after_the_plan();
        if !self.ai.captives_come_home_enabled()
            && launch_spy_rescue::append(&self.mirror.game, state, &mut self.orders, gold)
        {
            self.notes.push("native_empty_network_ransom=1".to_owned());
        }
        let spares = self.market_spares();
        let width = self.planned.map.width;
        if let Some((first, verb, floor)) =
            luxury_market::offer(state, &self.orders, &spares, width)
        {
            self.notes.push(format!("luxury_market={verb}"));
            self.orders.push(Order {
                kind: "luxury_market",
                subject: Some(first),
                verb: Some(verb),
                pos: Some((floor, 0)),
            });
        }
        let sales = hotseat_spares::asks(state, &self.orders, &spares);
        if !sales.is_empty() {
            let named: Vec<_> = sales.iter().filter_map(|ask| ask.verb.as_deref()).collect();
            self.notes
                .push(format!("hotseat_spares={}", named.join(",")));
            self.orders.extend(sales);
        }
        // A refill before this point cost China its Niter sale for 176
        // Gold in the replay of 20261229T042750Z on turn 146.
        if let Some(coal) = refill.filter(|_| luxury_market::quiet(state, &self.orders)) {
            resource_asks::buy_lab_fuel(
                self.ai,
                &self.mirror.game,
                state,
                &mut self.orders,
                &mut self.notes,
                &[coal],
                Some(&self.memory.host_order_refusals),
            );
        }
    }

    /// Keep the Envoys a city-state needs, if the peace that wins it back is still in
    /// the batch.
    fn reserve_envoys(&mut self, reclaim: Option<EnvoyReclaim>) {
        let Some(EnvoyReclaim {
            peace_with,
            minor,
            needed,
        }) = reclaim
        else {
            return;
        };
        let asked = |order: &Order| order.kind == "peace" && order.subject == Some(peace_with);
        if !self.orders.iter().any(asked) {
            return;
        }
        let free = self.state.envoys_free.unwrap_or_default();
        let deferred = reserve_envoys_for_submitted_reclaim(&mut self.orders, minor, free, needed);
        self.notes.push(if peace_with == minor {
            format!("envoy_reclaim_peace={minor} needed={needed} deferred_envoys={deferred}")
        } else {
            format!(
                "envoy_suzerain_reclaim_peace={peace_with} minor={minor} needed={needed} \
                 deferred_envoys={deferred}"
            )
        });
    }

    /// What the board could not show, and how far its economy is from the host's.
    fn note_the_board(&mut self, peace_waits: &[i64], skipped: untranslated::Tally) {
        let mirror = self.mirror;
        let notes = &mut self.notes;
        if !peace_waits.is_empty() {
            let rivals: Vec<String> = peace_waits.iter().map(ToString::to_string).collect();
            notes.push(format!("peace_host_cooldown=[{}]", rivals.join(",")));
        }
        if !mirror.unmapped.is_empty() {
            notes.push(format!("unmapped: {}", mirror.unmapped.join(",")));
        }
        // Told, never put on the board. See `mirror::economy_drift`.
        notes.extend(mirror::economy_drift(&mirror.game, self.state));
        // Units the host named and the board refused, with the reason: fog, water, a
        // type without a translation, a plot we may not stack on. No order reaches
        // them, and they stand where they were built.
        if !mirror.dropped_units.is_empty() {
            notes.push(format!(
                "dropped_units={} [{}]",
                mirror.dropped_units.len(),
                mirror.dropped_units.join(" ")
            ));
        }
        skipped.note(notes);
        board_note::append_board_note(mirror, self.snapshot, &self.before, notes);
    }

    /// The policy cards, the movement memory of units whose walk was not sent, and
    /// whatever the batch says twice.
    fn close(&mut self) {
        let (mirror, state) = (self.mirror, self.state);
        policy_leases::append_policy_leases(self.ai, mirror, state, &mut self.orders);
        if let Some(before) = self.opening.own_column.take() {
            let planned = self.planned.log.since(self.before.logged);
            let planned = planned.map(|(seat, action)| (*seat, action));
            let (sent, unsent) = split_planned_movers(&self.orders, planned, &mirror.civ6_of);
            let undone = self
                .ai
                .note_host_moves(&mirror.game, Some(before), &sent, &unsent);
            self.note("own_column_rolled_back", undone);
        }
        // The first check lets a stacked shooter step away and fire.
        // A later filter can remove that step, for instance when it was
        // already requested on the opening board. Check what will actually
        // go out before recording an attack as sent.
        let held = defer_same_frame_stacked_ranged_attacks(&mut self.orders, mirror);
        self.note("shot_waits_for_step", held);
        let kept = production_focus::keep_for_launch(
            &mut self.orders,
            state,
            self.ai.space_city_leans_on_production()
                || self.ai.space_city_focus_auto_armed(&mirror.game),
        );
        self.note("production_focus_kept_for_launch", kept);
        repeated_orders::drop_repeated_orders(
            self.ai,
            state,
            &mut self.memory.host_move_refusals,
            &mut self.orders,
            &mut self.notes,
        );
        // A replan can lose the very seller whose menu overlaps. Order only
        // the requests going out together, without crossing any other order.
        for round in self.orders.split_mut(|order| {
            order.kind != "buy"
                || !order
                    .verb
                    .as_deref()
                    .is_some_and(|verb| verb == "LUXURY_ANY" || verb.starts_with("LUXURY_ANY;"))
        }) {
            resource_asks::order_luxury_round(state, round);
        }
    }

    fn reply(&self) -> String {
        let (mirror, state) = (self.mirror, self.state);
        let orders: Vec<String> = self.orders.iter().map(Order::to_json).collect();
        let logged = self.planned.log.since(self.before.logged);
        let actions: Vec<&Action> = logged
            .filter(|(seat, _)| *seat == 0)
            .map(|(_, action)| action)
            .collect();
        let decision = serde_json::json!({
            "schema": 1,
            "player_contract": civvis::ai::player::CONTRACT,
            "turn": state.turn,
            "victory_portfolio": self.ai.victory_portfolio_snapshot(),
            "frame": state.frame,
            "native_actions": actions,
            "finishing_lines": self.finishers.execution,
            "unit_ids": mirror.civ6_of,
            "city_ids": mirror.cid_of,
            "unmapped": mirror.unmapped,
        });
        format!(
            "{{\"turn\":{},\"orders\":[{}],\"note\":{},\"decision\":{}}}",
            state.turn,
            orders.join(","),
            quote(&self.notes.join("; ")),
            decision,
        )
    }

    /// What the seat can trade away after the plan: not what its guns and the army's
    /// upgrades are waiting for.
    fn market_spares(&self) -> Vec<civvis::ai::BarterSpare> {
        let (ai, planned) = (&*self.ai, &self.planned);
        let wants = ai.siege_gun_resource_wants(planned, 0);
        let mut held = ai.siege_gun_resources_held(planned, 0, &wants);
        if ai.army_upgrade_materials_enabled() {
            let upgrades = ai.army_upgrade_material_wants(planned, 0);
            held.extend(upgrades.into_iter().map(|want| want.resource));
        }
        ai.siege_barter_spares(planned, 0, &held)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use civvis::mirror::TilesChunk;
    use serde_json::json;

    const WHOLE: Scope = Scope {
        told: false,
        roster_plan: false,
        learned: None,
    };

    #[test]
    fn only_sellers_left_in_the_reply_compete_for_a_luxury() {
        let chunk: TilesChunk = serde_json::from_value(json!({
            "turn": 130, "width": 20, "height": 12,
            "plots": [{"x": 4, "y": 4, "t": "TERRAIN_GRASS", "vis": true}]
        }))
        .unwrap();
        let snapshot = Snapshot::from_chunks(&[chunk]);
        let mut state: StateSnapshot = serde_json::from_value(json!({
            "turn": 130,
            "cities": [{"id": 7, "name": "Capital", "x": 4, "y": 4, "pop": 4}],
            "rivals": [
                {"player": 3, "tradeable_luxuries": ["RESOURCE_HONEY", "RESOURCE_TEA"]},
                {"player": 5, "tradeable_luxuries": ["RESOURCE_CITRUS", "RESOURCE_OLIVES"]},
                {"player": 1, "tradeable_luxuries": ["RESOURCE_TEA"]},
                {"player": 2, "tradeable_luxuries": ["RESOURCE_CITRUS"]}
            ]
        }))
        .unwrap();
        let mirror = LiveMirror::new(&snapshot, &state, 5, 1, 250, 0);
        let ask = |id| Order {
            kind: "buy",
            subject: Some(id),
            verb: Some("LUXURY_ANY".into()),
            pos: Some((106, 0)),
        };
        let mut memory = DecisionMemory::default();
        memory.host_move_refusals.suppress_same_turn_replays(
            &mut vec![ask(3)],
            &state,
            &mut memory.ours,
        );
        state.frame = 1;
        let mut ai = AdvancedAi::new();
        ai.enable_live_bridge();
        let mut turn = Turn::plan(&mirror, &mut ai, &snapshot, &state, &mut memory, WHOLE);
        turn.orders = vec![ask(3), ask(5), ask(1), ask(2)];
        turn.drop_replays();
        turn.close();
        // Seller 3 was asked already, so Tea no longer competes. Citrus still does.
        let sellers = turn
            .orders
            .iter()
            .filter(|o| o.kind == "buy")
            .map(|o| o.subject.unwrap())
            .collect::<Vec<_>>();
        assert_eq!(sellers, [2, 5, 1]);
    }

    /// The plan ends its turn on the board it was given. The next seat's turn does
    /// not begin there, with an income and a growth that nobody reads.
    #[test]
    fn the_close_of_a_plan_begins_nobody_elses_turn() {
        let ground = (0..20).flat_map(|x| (0..12).map(move |y| (x, y)));
        let plots: Vec<_> = ground
            .map(|(x, y)| json!({"x": x, "y": y, "t": "TERRAIN_GRASS", "vis": true}))
            .collect();
        let chunk: TilesChunk =
            serde_json::from_value(json!({"turn": 40, "width": 20, "height": 12, "plots": plots}))
                .unwrap();
        let snapshot = Snapshot::from_chunks(&[chunk]);
        let state: StateSnapshot = serde_json::from_value(json!({
            "turn": 40,
            "cities": [{"id": 7, "name": "Amphipolis", "x": 4, "y": 4, "pop": 4}],
            "rivals": [{"player": 3, "cities": [
                {"id": 8, "name": "Berlin", "x": 14, "y": 6, "pop": 5}
            ]}]
        }))
        .unwrap();
        let mirror = LiveMirror::new(&snapshot, &state, 2, 1, 250, 0);
        let mut ai = AdvancedAi::new();
        ai.enable_live_bridge();
        let mut memory = DecisionMemory::default();
        let turn = Turn::plan(&mirror, &mut ai, &snapshot, &state, &mut memory, WHOLE);

        let rival = |game: &Game| {
            let city = game.cities.values().find(|city| city.owner == 1).unwrap();
            (game.current, game.players[1].gold, city.food, city.pop)
        };
        let (_, gold, food, pop) = rival(&mirror.game);
        assert_eq!(rival(&turn.planned), (1, gold, food, pop));
        let mut played = mirror.game.clone();
        played.apply(0, &Action::EndTurn).unwrap();
        assert_ne!(rival(&played), (1, gold, food, pop));
    }

    #[test]
    fn a_stacked_archer_needs_its_step_in_the_reply() {
        // Reproduce the second look at a crowded capital. Both archers
        // still share the city with a Horseman. One tried to leave on the
        // opening board, but the host still shows it at the origin.
        let plots: Vec<_> = (0..12)
            .flat_map(|x| (0..12).map(move |y| (x, y)))
            .map(|(x, y)| json!({"x": x, "y": y, "t": "TERRAIN_GRASS", "vis": true}))
            .collect();
        let chunk: TilesChunk =
            serde_json::from_value(json!({"turn": 61, "width": 12, "height": 12, "plots": plots}))
                .unwrap();
        let snapshot = Snapshot::from_chunks(&[chunk]);
        let mut state: StateSnapshot = serde_json::from_value(json!({
            "turn": 61,
            "cities": [{"id": 7, "name": "Capital", "x": 4, "y": 4, "pop": 4}],
            "units": [
                {"id": 10, "kind": "UNIT_ARCHER", "x": 4, "y": 4, "moves": 2, "hp": 100},
                {"id": 11, "kind": "UNIT_HORSEMAN", "x": 4, "y": 4, "moves": 4, "hp": 100},
                {"id": 12, "kind": "UNIT_ARCHER", "x": 4, "y": 4, "moves": 2, "hp": 100},
                {"id": 13, "kind": "UNIT_ARCHER", "x": 6, "y": 4, "moves": 2, "hp": 100}
            ]
        }))
        .unwrap();
        let mirror = LiveMirror::new(&snapshot, &state, 2, 1, 250, 0);
        let order = |id, verb: &str, pos| Order {
            kind: "unit",
            subject: Some(id),
            verb: Some(verb.into()),
            pos: Some(pos),
        };
        let mut memory = DecisionMemory::default();
        let mut first = vec![order(10, "MOVE_TO", (5, 4))];
        memory
            .host_move_refusals
            .suppress_same_turn_replays(&mut first, &state, &mut memory.ours);
        assert_eq!(first.len(), 1);
        state.frame = 1;
        let mut ai = AdvancedAi::new();
        ai.enable_live_bridge();
        let mut turn = Turn::plan(&mirror, &mut ai, &snapshot, &state, &mut memory, WHOLE);
        turn.orders = vec![
            order(10, "MOVE_TO", (5, 4)),
            order(10, "RANGE_ATTACK", (5, 5)),
            order(12, "MOVE_TO", (4, 5)),
            order(12, "RANGE_ATTACK", (5, 5)),
            order(13, "RANGE_ATTACK", (5, 5)),
        ];
        assert_eq!(
            defer_same_frame_stacked_ranged_attacks(&mut turn.orders, &mirror),
            0
        );
        turn.drop_replays();
        assert_eq!(turn.orders.len(), 4);
        turn.close();
        let sent: Vec<_> = turn
            .orders
            .iter()
            .filter(|row| row.kind == "unit")
            .map(|row| (row.subject.unwrap(), row.verb.as_deref().unwrap()))
            .collect();
        assert_eq!(
            sent,
            [(12, "MOVE_TO"), (12, "RANGE_ATTACK"), (13, "RANGE_ATTACK")]
        );
        assert!(turn.notes.iter().any(|n| n == "shot_waits_for_step=1"));
    }
}
