//! One focal seat on a ten-player free-for-all. Resolve the opening once,
//! clone it for both arms and pass no run metadata to any controller.
use super::sha256::sha256_hex;
use civvis::ai::{Ai, BasicAi};
use civvis::game::{DuelTrades, Game, LeaderPool, VictoryConditions};
use civvis::leaders;
use civvis::setup::{
    BaseRuleset, GameSpeed, MapScript, MapSize, MapTopology, StartPosition, TurnStructure,
    WorldAge, PREMIER_MAPS,
};
use civvis::simultaneous::{step_observed_cycle_with_receipts, SimultaneousCensus};
use civvis::strategies::{self, PlayerStrategy};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::num::NonZeroUsize;

mod fronts;
pub mod hand;
pub mod inputs;
pub mod player;
mod record;
pub mod refusals;
pub mod review;
pub mod stacks;
mod watch;
use inputs::Inputs;
use refusals::Refusal;

const N: usize = 10;
const MINORS: usize = 15;
const VICTORIES: VictoryConditions = VictoryConditions {
    science: true,
    culture: true,
    religious: true,
    diplomatic: true,
    domination: true,
    score: true,
};
const FIELD: &str = "tourist,siege,moonshot,holy,jack,tally,forward,foundry,swing";

#[derive(Clone, Copy)]
struct Seat {
    id: &'static str,
    script: Option<&'static PlayerStrategy>,
}

struct Practice {
    seed: u64,
    pairs: u64,
    map: MapScript,
    leaders: Vec<String>,
    seat: usize,
    opponents: Vec<Seat>,
    refuse: Option<Refusal>,
    reference: Seat,
    candidate: Seat,
    through: Option<u32>,
    measure: bool,
    audit_builders: bool,
    inputs: Inputs,
}

fn agent(id: &str) -> Result<Seat, String> {
    if let Some(row) = strategies::find(id) {
        return Ok(Seat {
            id: row.id,
            script: Some(row),
        });
    }
    let id = player::names()
        .iter()
        .copied()
        .find(|&name| name == id)
        .ok_or_else(|| format!("unknown player {id:?}"))?;
    Ok(Seat { id, script: None })
}

fn leader(game: &Game, seat: usize) -> Option<&str> {
    game.observed_leader_types
        .get(&seat)
        .map(String::as_str)
        .or_else(|| leaders::who_plays(&game.players[seat].civ).map(|l| l.host))
}

impl Practice {
    fn parse(args: &[String]) -> Result<Self, String> {
        let (mut seed, mut pairs, mut seat) = (0_u64, 1_u64, 0_usize);
        let (mut map, mut field) = ("pangaea", FIELD);
        let mut leaders = Vec::new();
        let (mut reference, mut candidate) = ("jack", None);
        let mut through = None;
        let mut measure = false;
        let mut audit_builders = false;
        let mut order_limit = None;
        let mut seconds = None;
        let mut refuse = None;
        let mut seen = BTreeSet::new();
        let mut args = args.iter().map(String::as_str);
        while let Some(key) = args.next() {
            if !seen.insert(key) {
                return Err(format!("repeated option {key}"));
            }
            if key == "--measure-time" {
                measure = true;
                continue;
            }
            if key == "--audit-builders" {
                audit_builders = true;
                continue;
            }
            let value = args
                .next()
                .ok_or_else(|| format!("missing value for {key}"))?;
            match key {
                "--seconds-per-order" => {
                    seconds = Some(
                        value
                            .parse::<NonZeroUsize>()
                            .map_err(|_| "need 1 to 24 seconds per order")?,
                    );
                }
                "--order-limit" => {
                    order_limit = Some(
                        value
                            .parse::<NonZeroUsize>()
                            .map_err(|_| "need a positive order limit")?,
                    );
                }
                "--refuse" => {
                    refuse = Some(match value {
                        "luxuries" => Refusal::Luxuries,
                        "pacts" => Refusal::Pacts,
                        "both" => Refusal::Both,
                        _ => return Err("expected luxuries, pacts or both".into()),
                    })
                }
                "--seed" => seed = value.parse().map_err(|_| "invalid seed")?,
                "--pairs" => pairs = value.parse().map_err(|_| "invalid pair count")?,
                "--seat" => seat = value.parse().map_err(|_| "invalid focal seat")?,
                "--opponents" => field = value,
                "--reference" => reference = value,
                "--candidate" => candidate = Some(value),
                "--map" if PREMIER_MAPS.contains(&value) || value == "highlands" => map = value,
                "--map" => return Err(format!("unsupported practice map {value:?}")),
                "--through" => {
                    through = Some(value.parse::<u32>().map_err(|_| "invalid sample turn")?)
                }
                "--leaders" => {
                    let catalog = civvis_rules::premier::catalog();
                    let mut civs = BTreeSet::new();
                    for id in value.split(',').map(str::trim) {
                        let civ = catalog
                            .civilizations
                            .get(id)
                            .filter(|_| leaders::of_type(id).is_some())
                            .ok_or_else(|| format!("unknown practice leader {id:?}"))?;
                        if !civs.insert(civ) {
                            return Err(format!("repeated practice civilization {civ}"));
                        }
                        leaders.push(id.to_owned());
                    }
                    if leaders.len() != N {
                        return Err("supply ten leader IDs in seat order".into());
                    }
                }
                _ => return Err(format!("unsupported FFA option {key}")),
            }
        }
        if pairs == 0 || seed.checked_add(pairs - 1).is_none() {
            return Err("need at least one pair and valid consecutive seeds".into());
        }
        if seat >= N || through.is_some_and(|t| t == 0 || t > GameSpeed::Online.turn_limit()) {
            return Err("seat must be 0 to 9, sample turn must be within the Online game".into());
        }
        let opponents = field
            .split(',')
            .map(|s| agent(s.trim()))
            .collect::<Result<Vec<_>, _>>()?;
        if opponents.len() != N - 1 {
            return Err("supply nine opponents in order, skipping the focal seat".into());
        }
        Ok(Self {
            seed,
            pairs,
            map: MapScript::from_id(map).ok_or("unsupported map")?,
            leaders,
            seat,
            opponents,
            refuse,
            reference: agent(reference)?,
            candidate: agent(candidate.ok_or("specify a candidate player")?)?,
            through,
            measure,
            audit_builders,
            inputs: Inputs::parse(order_limit, seconds)?,
        })
    }

    fn opening(&self, seed: u64) -> Result<Game, String> {
        let mut game = Game::new_ffa_practice(seed, self.map, &self.leaders)?;
        if let Some(why) = self.refuse {
            game.host_gate = Some(Box::new(why));
        }
        self.check(&game, seed)?;
        Ok(game)
    }

    fn check(&self, g: &Game, seed: u64) -> Result<(), String> {
        let size = MapSize::for_players(N);
        // An unrelated gate cannot masquerade as an unrestricted game.
        let gate_matches = match (&g.host_gate, self.refuse) {
            (None, None) => true,
            (Some(gate), Some(expected)) => {
                gate.as_any().downcast_ref::<Refusal>() == Some(&expected)
            }
            _ => false,
        };
        if g.seed != seed
            || g.turn != 1
            || g.current != 0
            || !g.cities.is_empty()
            || g.players
                .iter()
                .filter(|p| p.is_major() || p.is_city_state())
                .any(|p| {
                    !g.player_unit_ids(p.id)
                        .iter()
                        .any(|id| g.units[id].kind == "settler")
                })
            || g.start_era != 0
            || g.barb_pid.is_some()
            || !g.game_modes.is_empty()
            || g.disaster_intensity != 0
            || g.world_age != WorldAge::New
            || g.start_position != StartPosition::Balanced
            || g.leader_pool != LeaderPool::Civ6
            || g.mercy_rule.is_some()
            || g.required_victory_types != 1
            || g.victory_conditions != VICTORIES
            || g.base_ruleset != BaseRuleset::CplPractice
            || g.turn_structure != TurnStructure::Simultaneous
            || g.game_speed != GameSpeed::Online
            || g.max_turns != GameSpeed::Online.turn_limit()
            || g.map_script != self.map
            || MapTopology::of_world(&g.map) != MapTopology::Flat
            || (g.map.width, g.map.height) != self.map.grid_dimensions(size.width, size.height)
            || g.difficulty != "prince"
            || g.duel_trades != Some(DuelTrades::CplFfa)
            || g.players.iter().filter(|p| p.is_city_state()).count() != MINORS
            || g.players.iter().filter(|p| p.is_major()).count() != N
            || g.seat_cheat_levels.len() != N
            || !gate_matches
        {
            return Err(format!("unexpected free-for-all settings on seed {seed}"));
        }
        for i in 0..N {
            let p = &g.players[i];
            if p.id != i
                || !p.is_major()
                || p.team.is_some()
                || g.seat_cheat_level(i) != Some(0)
                || g.ai_handicap_spec(i).is_some()
                || g.handicap_yield_pct(i) != Default::default()
                || g.handicap_xp_pct(i) != 0.0
                || g.handicap_combat_strength(i) != 0.0
            {
                return Err(format!("unexpected seat or handicap at {i}"));
            }
            if leader(g, i).is_none() {
                return Err(format!("no known leader at seat {i}"));
            }
            if let Some(id) = self.leaders.get(i) {
                if leader(g, i) != Some(id.as_str())
                    || leaders::of_type(id).map(|l| l.civ) != Some(p.civ.as_str())
                {
                    return Err(format!("leader changed at seat {i}"));
                }
            }
        }
        Ok(())
    }

    fn check_outcome(&self, game: &Game) -> bool {
        // A Tactics draw or a turn-cap exit without a winner has no place
        // in this all-victories benchmark.
        if game.is_finished() {
            game.winner.is_some_and(|i| i < N)
                && game
                    .victory_type
                    .as_deref()
                    .is_some_and(|v| VictoryConditions::NAMES.contains(&v))
        } else {
            self.through == Some(game.turn) && game.victory_label().is_none()
        }
    }

    fn play(&self, mut g: Game, arm: &str, focal: Seat) -> Result<Value, String> {
        let mut lineup = self.opponents.clone();
        lineup.insert(self.seat, focal);
        let mut ais = Vec::<Box<dyn Ai + Send>>::new();
        let mut separation = Vec::new();
        let (notes, records) = review::channel();
        let mut reviews = Vec::new();
        let (reports, check) = std::sync::mpsc::channel();
        let (tx, rx) = std::sync::mpsc::channel();
        for (pid, row) in lineup.iter().enumerate() {
            let mut ai = match row.script {
                Some(script) => Box::new(hand::Script {
                    inner: script.build(),
                    inputs: self.inputs,
                }) as Box<dyn Ai + Send>,
                None => player::build(
                    row.id,
                    (pid == self.seat).then(|| notes.clone()),
                    self.inputs,
                )?,
            };
            ai.set_fog_honest(true);
            if !ai.uses_player_observation() {
                return Err(format!("{} requires full-board access", row.id));
            }
            ai = Box::new(stacks::First {
                inner: ai,
                reports: reports.clone(),
            });
            if row.script.is_none() {
                let inputs = self.inputs;
                ai = civvis::simultaneous::remember_refused_settlements_on_schedule(
                    ai,
                    move |turn| inputs.at(turn),
                );
            }
            if self.inputs.limited() || (self.measure && pid == self.seat) {
                ai = Box::new(watch::Watch {
                    inner: ai,
                    readings: tx.clone(),
                });
            }
            ais.push(ai);
        }
        ais.resize_with(g.players.len(), || Box::new(BasicAi::new()));

        // The normal Online turn limit and all victory paths stay in effect
        // even in a short study. Stopping early cannot award a score win.
        let mut trace = record::Trace::default();
        let mut observed = review::Openings::default();
        let mut market = review::Market::default();
        let mut fronts = fronts::History::default();
        let mut counts = SimultaneousCensus::default();
        let mut receipts = Vec::new();
        let mut planning = self.measure.then(Vec::new);
        let mut submissions = self.inputs.limited().then(Vec::new);
        let mut calls_per_seat = [0u32; N];
        g.set_fog_memory(true);
        g.set_war_ledger(false);
        let opening = self.audit_builders.then(|| g.clone());
        while !g.is_finished() && g.turn <= g.max_turns {
            let last = self.through == Some(g.turn);
            trace.observe(&g, self.seat, last);
            observed.read(&g, self.seat);
            if last {
                break;
            }
            let turn = g.turn;
            let limit = self.inputs.at(turn);
            let clock = self.measure.then(|| review::clock_seconds(&g));
            let start = g.log.len();
            let next_id = g.next_id;
            receipts.clear();
            let ran = step_observed_cycle_with_receipts(
                &mut g,
                &mut ais,
                &mut counts,
                limit,
                &mut receipts,
            );
            if !ran || counts.aborted {
                return Err(format!("aborted {arm} on seed {}, turn {turn}", g.seed));
            }
            market.read(&g, self.seat, &receipts)?;
            separation.extend(check.try_iter().map(|r| r.confirm(&receipts, limit)));
            for call in rx.try_iter() {
                calls_per_seat[call.seat] += 1;
                if let (Some(rows), Some(n)) = (&mut submissions, limit) {
                    let mut row = call.submission(n);
                    self.inputs.record(&mut row, limit);
                    rows.push(row);
                }
                if call.seat == self.seat {
                    if let Some(row) = &mut planning {
                        let mut reading = call.finish(&receipts, limit)?;
                        self.inputs.record(&mut reading, limit);
                        reading["clock_seconds"] = json!(clock);
                        row.push(reading);
                    }
                }
            }
            reviews.extend(records.cycle(&receipts, self.seat, limit.map(NonZeroUsize::get))?);
            trace.committed(&g, start, next_id, turn, self.seat);
            fronts.after(&g, turn, self.seat);
        }
        if !self.check_outcome(&g) {
            return Err(format!("invalid {arm} outcome on seed {}", g.seed));
        }
        let ending = g
            .is_finished()
            .then(|| record::field(&g, g.reported_turn()));
        let builders = opening
            .map(|start| review::builders(start, &g, self.seat))
            .transpose()?;
        Ok(json!({
            "builders":builders,"separation":separation,"submissions":submissions,"calls_per_seat":self.inputs.limited().then_some(calls_per_seat),"field":trace.field,"ending":ending,
            "arm":arm,"agent":focal.id,"reviews":reviews,"roster":lineup.iter().map(|r|r.id).collect::<Vec<_>>(),
            "pacts":observed.pacts,"ages":observed.ages,"market":market.totals(),
            "wars":fronts.events,"samples":trace.samples,"towns":trace.towns,"payback":trace.payback,"milestones":trace.milestones,"decisions":trace.decisions,
            "orders":counts,"planning":planning,"trades":trace.trades,"swaps":trace.swaps,"result":{"finished":g.is_finished(),"turn":if g.is_finished(){g.reported_turn()}else{g.turn},
                "winner":g.winner,"victory":g.victory_label(),"first":g.winner.map(|pid|pid==self.seat)}
        }))
    }

    fn pair(&self, seed: u64) -> Result<[Value; 2], String> {
        let g = self.opening(seed)?;
        let mut bytes = Vec::new();
        civvis::protocol::write_save(&g, None, &mut bytes).map_err(|e| e.to_string())?;
        let mut settings = json!({
            "binary_sha256":executable_digest()?,
            "profile":g.base_ruleset.id(),"fingerprint":g.rules.source_fingerprint(),"terms":g.duel_trades,
            "map":g.map_script.id(),"grid":[g.map.width,g.map.height],"start":g.start_position,
            "resources":"bbm_abundant","capital_yields":"maximum","minor_start":"settlers",
            "world_age":g.world_age,"barbarians":false,"disasters":g.disaster_intensity,
            "speed":g.game_speed.id(),"limit":g.max_turns,"turn_structure":g.turn_structure.id(),
            "majors":N,"minors":MINORS,"teams":false,
            "victories":g.victory_conditions,"difficulty":g.difficulty,"bonuses":g.seat_cheat_levels,
            "observation":"player","visibility":"after_upkeep","refuse":self.refuse.map(Refusal::id),
        });
        self.inputs.settings(&mut settings);
        let meta = json!({
            "format":"civvis-ffa-1","seed":seed,"map":self.map.id(),"seat":self.seat,
            "leaders":(0..N).map(|pid|leader(&g,pid)).collect::<Vec<_>>(),
            "civ":g.players[self.seat].civ,"leader":leader(&g,self.seat),
            "start_id":sha256_hex(&bytes),"rules_id":sha256_hex(settings.to_string().as_bytes()),
            "settings":settings
        });
        // Alternate the order in consecutive pairs to share any warm-up
        // effect. Always print the reference first for streaming consumers.
        let mut arms = if seed.is_multiple_of(2) {
            [
                self.play(g.clone(), "reference", self.reference)?,
                self.play(g, "candidate", self.candidate)?,
            ]
        } else {
            let candidate = self.play(g.clone(), "candidate", self.candidate)?;
            [self.play(g, "reference", self.reference)?, candidate]
        };
        for arm in &mut arms {
            arm.as_object_mut()
                .unwrap()
                .extend(meta.as_object().unwrap().clone());
        }
        Ok(arms)
    }
}

// A strategy name can mean different things in two builds. Include the
// executing binary in the comparison key, once per CLI invocation.
fn executable_digest() -> Result<&'static str, String> {
    use std::sync::OnceLock;
    static DIGEST: OnceLock<Result<String, String>> = OnceLock::new();
    DIGEST
        .get_or_init(|| {
            std::env::current_exe()
                .and_then(std::fs::read)
                .map(|bytes| sha256_hex(&bytes))
                .map_err(|e| format!("cannot stamp practice executable: {e}"))
        })
        .as_deref()
        .map_err(Clone::clone)
}

pub fn run(args: &[String]) -> Result<(), String> {
    let setup = Practice::parse(args)?;
    for i in 0..setup.pairs {
        for arm in setup.pair(setup.seed + i)? {
            println!("{arm}");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
