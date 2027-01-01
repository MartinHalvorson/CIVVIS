//! One game, answered a turn at a time by one process.
//!
//! The export describes a board, not a game: it has no plan, no order that is still on
//! its way, and no refusal. [`Session`] keeps those between turns.
//!
//! The bridge plays with `--serve --fresh-board`: a board built anew each turn, and one
//! agent for the whole game. The agent carries the plan, such as the war target and the
//! city it marches on. The board has to be new, because only the engine's own `begin_turn`
//! readies a board for `Ai::take_turn`: when this was measured, the agent gave no orders
//! on a kept one.

use std::io::{BufRead, Write};

use civvis::ai::AdvancedAi;
use civvis::mirror::input_capture::InputCapture;
use civvis::mirror::{LiveMirror, Snapshot, StateSnapshot};
use civvis::reasoning::Journal;

use super::*;

#[cfg(target_arch = "wasm32")]
#[path = "session/ahead.rs"]
mod ahead;
#[path = "session/zone_stops.rs"]
mod zone_stops;

pub(super) struct Session {
    options: Options,
    ai: AdvancedAi,
    /// The board of the last turn answered.
    board: Option<LiveMirror>,
    memory: DecisionMemory,
    host: HostMemory,
    /// What left for the host on each frame, until the next turn's frame answers for it.
    pending: Vec<PendingOrders>,
    /// The AI's reasons with `--explain`, and how many were told.
    journal: Option<Journal>,
    told: u64,
    /// The bytes each answer was read from, for a replay against a log that grew.
    capture: Option<InputCapture>,
    /// What to go back to if the turn planned ahead opens differently.
    #[cfg(target_arch = "wasm32")]
    before: Option<Box<ahead::Before>>,
    /// The turn whose first orders were planned ahead, until a board shows it.
    #[cfg(target_arch = "wasm32")]
    planned: Option<u32>,
    /// What that plan took for done.
    #[cfg(target_arch = "wasm32")]
    foreseen: Option<ahead::Foreseen>,
}

/// What the host did or showed on an earlier frame that this frame's export leaves out.
#[derive(Clone, Default)]
struct HostMemory {
    discarded_orders: DiscardedOrders,
    attack_cooldowns: HostCityAttackCooldowns,
    zone_stops: zone_stops::Stops,
    /// A replan frame can export an empty menu while a queue changes over.
    buildable_menus: HostCityBuildableMenus,
    /// A rival city's fire is exported only while the city is in sight.
    city_fire: mirror::CityFireMemory,
    /// A city strikes once a turn, and no export says that it has.
    city_strikes: HostCityStrikes,
    air_strikes: HostAirStrikes,
    ranged_history: host_ranged_history::History,
    spy_posts: spy_travel_posts::Posts,
    spy_losses: SpyLossLedger,
    /// Partners our barter could not reach (`luxury-asks-pay-in-strategics-2`).
    barter_shorts: BarterShortLedger,
    /// Surprise wars on us (`mobilization-hears-the-declaration`).
    declarations: DeclarationLedger,
}

impl HostMemory {
    fn put_on(
        &mut self,
        board: &mut LiveMirror,
        state: &StateSnapshot,
        moves: &HostMoveRefusals,
        city_fire: bool,
    ) {
        self.ranged_history.observe_and_apply(board, state);
        self.attack_cooldowns.apply(board);
        if city_fire {
            self.city_fire.apply(&mut board.game);
        }
        self.city_strikes.apply(board, state.turn);
        self.air_strikes.apply(board, state.turn);
        moves.apply(board);
        moves.closed_ground.apply(board, state.turn);
        self.spy_posts.apply(&mut board.game);
    }
}

/// The answer to a turn the log has no board for.
fn no_board(turn: u32) -> String {
    format!(r#"{{"turn":{turn},"orders":[],"note":"no revealed terrain or no state yet"}}"#)
}

impl Session {
    #[cfg(target_arch = "wasm32")]
    pub(super) fn compact_journal(&mut self, turn: u32) {
        let oldest = self.pending.iter().fold(turn, |t, frame| t.min(frame.turn));
        mirror::compact_embedded_history(
            oldest,
            &mut [
                &mut self.host.spy_losses.offset,
                &mut self.host.barter_shorts.offset,
                &mut self.host.declarations.offset,
                &mut self.memory.host_move_refusals.closed_ground.offset,
                &mut self.memory.host_order_refusals.aluminum_barter.offset,
            ],
        );
    }

    pub(super) fn new(options: Options, mut ai: AdvancedAi, capture: Option<InputCapture>) -> Self {
        let journal = options.explain.then(|| {
            let journal = Journal::recording();
            ai.attach_journal(journal.handle());
            journal
        });
        Session {
            options,
            ai,
            board: None,
            memory: DecisionMemory::default(),
            host: HostMemory::default(),
            pending: Vec::new(),
            journal,
            told: 0,
            capture,
            #[cfg(target_arch = "wasm32")]
            before: None,
            #[cfg(target_arch = "wasm32")]
            planned: None,
            #[cfg(target_arch = "wasm32")]
            foreseen: None,
        }
    }

    /// Answer the turn named on each line of stdin, or the newest for an empty line,
    /// with one line of JSON.
    ///
    /// A turn without a board is answered with no orders. The mod then plays its own
    /// fallback and the game goes on, where a dead process would end the run.
    pub(super) fn serve(&mut self) {
        let mut out = std::io::stdout();
        for line in std::io::stdin().lock().lines() {
            let Ok(line) = line else { break };
            let turn = line.trim().parse().ok();
            let reply = self.recorded(|session| session.next_turn(turn));
            if writeln!(out, "{reply}").and_then(|()| out.flush()).is_err() {
                break;
            }
        }
    }

    /// Answer one turn with nothing before it: seconds, no game and no lock, to see what
    /// CIVVIS makes of a recorded turn and why.
    pub(super) fn answer_once(&mut self) -> String {
        self.recorded(|session| session.only_turn(session.options.turn))
    }

    fn recorded(&mut self, answer: impl FnOnce(&mut Self) -> String) -> String {
        let capture = self.capture.as_ref();
        let request = capture.map(|capture| capture.begin().expect("one decision at a time"));
        let reply = answer(self);
        if let Some(journal) = &self.journal {
            let new = journal.since(self.told);
            self.told = new.cursor;
            for thought in &new.thoughts {
                eprintln!("{}", explain_line(thought));
            }
        }
        attach_input_capture(reply, request)
    }

    fn only_turn(&mut self, want: Option<u32>) -> String {
        let options = &self.options;
        let Some((snapshot, state)) = options.recording.load(want) else {
            return no_board(0);
        };
        let mut board = options.recording.board(&snapshot, &state);
        if options.city_fire_memory {
            // Nothing was read earlier, but the seat's research still floors the fire of
            // a city in the fog.
            self.host.city_fire.apply(&mut board.game);
        }
        if options.resumed {
            self.take_over(&state);
        }
        self.read_the_log(&state, mirror::modeled_major_player_count(&board.game));
        self.decide(&mut board, &snapshot, &state)
    }

    #[cfg(target_arch = "wasm32")]
    pub(super) fn embedded_turn(
        &mut self,
        stamp: (u32, u32),
        seat: u32,
        compact: bool,
        learned: bool,
    ) -> Result<String, String> {
        let (snapshot, mut state) = self
            .options
            .recording
            .load(Some(stamp.0))
            .ok_or("missing board")?;
        if (state.turn, state.frame) != stamp || u32::try_from(state.seat.local_player) != Ok(seat)
        {
            return Err("wrong seat, turn or frame".to_owned());
        }
        if self.before.is_some() {
            ahead::open_the_turn(&mut state);
        } else {
            state.planned_ahead = self.planned.take() == Some(state.turn);
        }
        self.forget_unsent_orders(&state);
        if !compact {
            return Ok(self.answer_frame(snapshot, state));
        }
        let (mut board, verdicts) = self.prepare_frame(&snapshot, &mut state);
        if self.before.is_some() {
            self.foresee(&mut board, &mut state);
        }
        let (ai, arm, memory) = (&mut self.ai, self.options.arm(), &mut self.memory);
        let mut then = Vec::new();
        let mut rows = if learned {
            decision::learned::rows(&mut board, ai, &snapshot, &state, arm, memory)
        } else {
            let (rows, planned) =
                decision::order_rows(&mut board, ai, &snapshot, &state, arm, memory);
            if self.before.is_some() {
                then = self.what_comes_next(&mut board, planned, (&snapshot, &state), &rows);
            }
            rows
        };
        board.game.keep_only_who_was_there();
        self.board = Some(board);
        let issued: Vec<_> = rows
            .iter()
            .filter(|row| !VERDICT_ROW_KINDS.contains(&row.kind))
            .map(IssuedOrder::of)
            .collect();
        if self.before.is_some() {
            let same_turn = &mut self.memory.host_move_refusals;
            same_turn.keep_issued_production(&issued);
        }
        self.record_issued(issued, state);
        rows.extend(then);
        rows.extend(verdicts);
        embedded::tsv(stamp, &rows)
    }

    fn next_turn(&mut self, want: Option<u32>) -> String {
        let Some((snapshot, state)) = self.options.recording.load(want) else {
            return no_board(want.unwrap_or(0));
        };
        self.answer_frame(snapshot, state)
    }

    fn answer_frame(&mut self, snapshot: Snapshot, mut state: StateSnapshot) -> String {
        let (mut board, verdicts) = self.prepare_frame(&snapshot, &mut state);
        let reply = self.decide(&mut board, &snapshot, &state);
        self.board = Some(board);
        self.record_issued(IssuedOrder::from_reply(&reply), state);
        append_rows_to_reply(&reply, &verdicts)
    }

    fn prepare_frame(
        &mut self,
        snapshot: &Snapshot,
        state: &mut StateSnapshot,
    ) -> (LiveMirror, Vec<Order>) {
        self.host.buildable_menus.carry_or_record(state);
        self.host.attack_cooldowns.observe(state);
        // Before the orders are settled: an upgrade gives a unit a new id, and its siege
        // or escort goes on.
        let upgraded = unit_identity::replacement_ids(&self.pending, state);
        let verdicts = self.settle_orders(snapshot, state);
        let board = self.board.as_ref();
        let majors = board.map_or(0, |board| mirror::modeled_major_player_count(&board.game));
        self.read_the_log(state, majors);
        self.host.spy_posts.observe(state, &self.host.spy_losses);

        let mut board = self.next_board(snapshot, state, &upgraded);
        let moves = &self.memory.host_move_refusals;
        let city_fire = self.options.city_fire_memory;
        self.host.put_on(&mut board, state, moves, city_fire);
        if self.options.fresh_board {
            self.host.zone_stops.observe(
                &mut board,
                snapshot,
                self.pending.last(),
                state,
                &self.options.recording.events,
            );
        }
        (board, verdicts)
    }

    fn decide(
        &mut self,
        board: &mut LiveMirror,
        snapshot: &Snapshot,
        state: &StateSnapshot,
    ) -> String {
        let arm = self.options.arm();
        decide(board, &mut self.ai, snapshot, state, arm, &mut self.memory)
    }

    /// Check the orders sent earlier against this frame, before anything is decided on
    /// it. The verdicts ride at the end of this turn's reply.
    fn settle_orders(&mut self, snapshot: &Snapshot, state: &StateSnapshot) -> Vec<Order> {
        let events = &self.options.recording.events;
        let discarded = &mut self.host.discarded_orders;
        let (verdicts, moves) = settle_pending_orders_with_moves(
            &mut self.pending,
            events,
            state,
            snapshot,
            &mut self.memory.host_order_refusals,
            discarded,
        );
        self.memory.host_peace_retries.forget_unasked(&verdicts);
        // Before the board is built: the host names the reason a step at the edge of the
        // map failed, and a passing one is no dead ground.
        let refusals = &mut self.memory.host_move_refusals;
        refusals.resume_firing_move(&mut self.pending, state, events, discarded);
        if let Some(previous) = self.pending.last_mut() {
            refusals.release_discarded_rebases(previous, state, events, discarded);
            refusals
                .attacks
                .release_discarded(previous, state, events, discarded);
        }
        refusals.observe(state, &moves);
        refusals.closed_ground.refresh(events);
        verdicts
    }

    /// Tell the agent what the log holds beside the boards. `majors` is how many seats
    /// the declarations are read for.
    fn read_the_log(&mut self, state: &StateSnapshot, majors: usize) {
        let events = &self.options.recording.events;
        let (ai, host) = (&mut self.ai, &mut self.host);
        let counts_spies = ai.denial_spies_count_their_losses_enabled();
        if counts_spies || host.spy_posts.needs_readback() {
            host.spy_losses.refresh(events);
        }
        if counts_spies {
            ai.observe_spy_losses(host.spy_losses.through(state.turn));
        }
        if ai.luxury_asks_pay_in_strategics_2_enabled() {
            host.barter_shorts.refresh(events);
            ai.observe_luxury_barter_shorts(host.barter_shorts.through(state.turn));
        }
        if native_aluminum_barter::native_duel(state) {
            let refusals = &mut self.memory.host_order_refusals;
            refusals.aluminum_barter.refresh(events);
        }
        if ai.mobilization_hears_the_declaration_enabled() {
            host.declarations.refresh(events);
            ai.observe_surprise_declarations(host.declarations.heard(state, majors));
        }
    }

    /// Play on from the middle of a game. The bridge starts a new process whenever the
    /// decider is rebuilt, and an agent new to the game would play its opening book in
    /// every city for ten turns. What the host builds now is taken as our own plan, or
    /// every queue would be dropped and decided again.
    fn take_over(&mut self, state: &StateSnapshot) {
        if state.turn > 1 {
            self.ai.skip_opening_book();
            adopt_host_production(&mut self.memory.ours, state);
        }
    }

    fn next_board(
        &mut self,
        snapshot: &Snapshot,
        state: &StateSnapshot,
        upgraded: &std::collections::BTreeMap<i64, i64>,
    ) -> LiveMirror {
        let last = self.board.take();
        if !self.options.fresh_board {
            let recording = &self.options.recording;
            let Some(mut board) = last else {
                return recording.board(snapshot, state);
            };
            recording.sync(&mut board, snapshot, state);
            return board;
        }
        if last.is_none() {
            self.take_over(state);
        }
        let mut board = self.options.recording.order_board(snapshot, state);
        self.carry_memory(last.as_ref(), &board, state, upgraded);
        // `gold_per_turn` is read against the last treasury; without it no answer to a
        // bankruptcy ever comes.
        board.carry_treasury_baseline(last.as_ref().and_then(|last| last.treasury_baseline()));
        #[cfg(target_arch = "wasm32")]
        if let Some(before) = &mut self.before {
            before.board = last;
        }
        board
    }

    /// Hand what the agent remembers of units and cities to the ids of a new board.
    ///
    /// The ids are given out anew with each board, but both boards know the host's id of
    /// every unit, so the way from old to new is exact and a unit that died drops out.
    /// Without it a Settler chose its site again every turn and never arrived.
    fn carry_memory(
        &mut self,
        last: Option<&LiveMirror>,
        board: &LiveMirror,
        state: &StateSnapshot,
        upgraded: &std::collections::BTreeMap<i64, i64>,
    ) {
        let ai = &mut self.ai;
        let Some(last) = last else {
            ai.forget_unit_memory();
            ai.reconcile_native_last_orders(&Default::default(), &Default::default(), state);
            return;
        };
        let carried = unit_identity::carried_units(&last.civ6_of, &board.uid_of, upgraded);
        ai.reconcile_native_last_orders(&last.civ6_of, &carried, state);
        ai.remap_campaign_city_memory(&last.game, &board.game);
        ai.remap_siege_memory(&last.game, &board.game, &carried);
        ai.remap_objective_board_memory(&last.game, &board.game, &carried);
        ai.remap_city_memory(&last.game, &board.game, &carried);
        ai.remap_unit_memory(&carried);
    }

    fn record_issued(&mut self, orders: Vec<IssuedOrder>, state: StateSnapshot) {
        self.host.spy_posts.note_orders(&state, &orders);
        self.host.city_strikes.observe(state.turn, &orders);
        self.host.air_strikes.observe(state.turn, &orders);
        self.pending.push(PendingOrders {
            turn: state.turn,
            frame: state.frame,
            orders,
            before: state,
        });
    }
}

/// `--capture-inputs`: keep the bytes that each reader receives.
pub(super) fn input_capture(options: &Options) -> Result<Option<InputCapture>, String> {
    if !options.has("--capture-inputs") {
        return Ok(None);
    }
    let folder = arg_text(&options.args, "--capture-inputs")
        .ok_or("--capture-inputs requires a new directory")?;
    InputCapture::create(Path::new(&folder), &options.recording.events)
        .map(Some)
        .map_err(|error| format!("cannot create input capture: {error}"))
}

pub(super) fn attach_input_capture(
    reply: String,
    capture: Option<mirror::input_capture::RequestCapture>,
) -> String {
    let Some(capture) = capture else {
        return reply;
    };
    let mut payload: serde_json::Value =
        serde_json::from_str(&reply).expect("decision reply is JSON");
    payload["input_capture"] = capture.finish();
    payload.to_string()
}
