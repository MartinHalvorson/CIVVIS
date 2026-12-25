//! One game, answered a turn at a time by one process.
//!
//! The export describes a board, not a game: it has no plan, no order that is still on
//! its way, and no refusal. [`Session`] keeps those between turns.
//!
//! The bridge plays with `--serve --fresh-board`: a board built anew each turn, and one
//! agent for the whole game. The agent carries the plan, such as the war target and the
//! city it marches on. The board cannot be kept as well as built: only the engine's own
//! `begin_turn` readies a board for `Ai::take_turn`, and on a kept one the agent gave no
//! orders when this was measured.

use std::io::{BufRead, Write};

use civvis::ai::AdvancedAi;
use civvis::mirror::input_capture::InputCapture;
use civvis::mirror::{LiveMirror, Snapshot, StateSnapshot};
use civvis::reasoning::Journal;

use super::*;

pub(super) struct Session<'a> {
    options: &'a Options,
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
}

/// What the host did or showed on an earlier frame that this frame's export leaves out.
#[derive(Default)]
struct HostMemory {
    attack_cooldowns: HostCityAttackCooldowns,
    /// A replan frame can export an empty menu while a queue changes over.
    buildable_menus: HostCityBuildableMenus,
    /// A rival city's fire is exported only while the city is in sight.
    city_fire: mirror::CityFireMemory,
    /// A city strikes once a turn, and no export says that it has.
    city_strikes: HostCityStrikes,
    air_strikes: HostAirStrikes,
    ranged_history: host_ranged_history::History,
    spy_posts: spy_travel_posts::Posts,
    /// Fog the host refused a move onto, as the start of a war.
    closed_ground: closed_ground::Ledger,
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
        self.closed_ground.apply(board, state.turn);
        self.spy_posts.apply(&mut board.game);
    }
}

/// The answer to a turn the log has no board for.
fn no_board(turn: u32) -> String {
    format!(r#"{{"turn":{turn},"orders":[],"note":"no revealed terrain or no state yet"}}"#)
}

impl<'a> Session<'a> {
    pub(super) fn new(
        options: &'a Options,
        mut ai: AdvancedAi,
        capture: Option<InputCapture>,
    ) -> Self {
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
        let options = self.options;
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

    fn next_turn(&mut self, want: Option<u32>) -> String {
        let Some((snapshot, mut state)) = self.options.recording.load(want) else {
            return no_board(want.unwrap_or(0));
        };
        self.host.buildable_menus.carry_or_record(&mut state);
        self.host.attack_cooldowns.observe(&state);
        // Before the orders are settled: an upgrade gives a unit a new id, and its siege
        // or escort goes on.
        let upgraded = unit_identity::replacement_ids(&self.pending, &state);
        let verdicts = self.settle_orders(&snapshot, &state);
        let board = self.board.as_ref();
        let majors = board.map_or(0, |board| mirror::modeled_major_player_count(&board.game));
        self.read_the_log(&state, majors);
        self.host.spy_posts.observe(&state, &self.host.spy_losses);

        let mut board = self.next_board(&snapshot, &state, &upgraded);
        let moves = &self.memory.host_move_refusals;
        let city_fire = self.options.city_fire_memory;
        self.host.put_on(&mut board, &state, moves, city_fire);
        let reply = self.decide(&mut board, &snapshot, &state);
        self.board = Some(board);
        self.note_orders(&reply, state);
        append_rows_to_reply(&reply, &verdicts)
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
        let (verdicts, moves) = settle_pending_orders_with_moves(
            &mut self.pending,
            events,
            state,
            snapshot,
            &mut self.memory.host_order_refusals,
        );
        self.memory.host_peace_retries.forget_unasked(&verdicts);
        // Before the board is built: the host names the reason a step at the edge of the
        // map failed, and a passing one is no dead ground.
        let refusals = &mut self.memory.host_move_refusals;
        refusals.observe(state, &moves);
        self.host.closed_ground.refresh(events);
        refusals.closed_fog_plots = self.host.closed_ground.closed_on(state.turn);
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
        let recording = &self.options.recording;
        let last = self.board.take();
        if !self.options.fresh_board {
            let Some(mut board) = last else {
                return recording.board(snapshot, state);
            };
            recording.sync(&mut board, snapshot, state);
            return board;
        }
        if last.is_none() {
            self.take_over(state);
        }
        let mut board = recording.board(snapshot, state);
        self.carry_memory(last.as_ref(), &board, state, upgraded);
        // `gold_per_turn` is read against the last treasury; without it no answer to a
        // bankruptcy ever comes.
        board.carry_treasury_baseline(last.and_then(|last| last.treasury_baseline()));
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

    fn note_orders(&mut self, reply: &str, state: StateSnapshot) {
        let orders = IssuedOrder::from_reply(reply);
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
