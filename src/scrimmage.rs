//! Paired, fog-limited practice on one fixed map per pair. See docs/CPL_SCRIMMAGE.md.
//!
//! Only the agents change ends. Both games get their own copy of the initial
//! world, including its civilizations, city-states and random stream.

use civvis::ai::{Ai, BasicAi};
use civvis::game::{
    premier_expansion as expansion, DuelTrades, Game, GameOptions, LeaderPool, VictoryConditions,
};
use civvis::setup::{
    BaseRuleset, GameSpeed, MapScript, MapSize, MapTopology, StartPosition, TurnStructure, WorldAge,
};
use civvis::strategies::{self, PlayerStrategy};
use serde_json::{json, Value};
use std::collections::BTreeSet;

mod duel;
mod resources;
mod starts;
#[cfg(test)]
mod tests;
mod transcript;
mod worked;

use civvis::setup::{PREMIER_EXCLUSIONS as EXCLUDED, PREMIER_MAPS as MAPS, PREMIER_TEAMS as SEATS};

type Roster = Vec<&'static PlayerStrategy>;

struct Match {
    sides: [Roster; 2],
    seed: u64,
    pairs: u64,
    jobs: usize,
    map: MapScript,
    transcript: Option<transcript::Transcript>,
    inspect: bool,
    require_clear_start: bool,
    /// Only the duel study can override the Online limit. It also disables Religious victory.
    no_religious_duel: Option<u32>,
    duel_pacts: Option<bool>,
    duel_trades: Option<DuelTrades>,
    duel_agents: Option<[&'static str; 2]>,
}

fn roster(names: &str) -> Result<Roster, String> {
    names
        .split(',')
        .map(|name| strategies::find(name.trim()).ok_or_else(|| format!("unknown agent {name:?}")))
        .collect()
}

impl Match {
    fn parse(args: &[String]) -> Result<Self, String> {
        let mut sides = [vec![], vec![]];
        let (mut seed, mut pairs, mut jobs) = (0_u64, 1_u64, 1_usize);
        let mut map = "lakes";
        let (mut draft, mut history, mut opening) = (None, None, None);
        let mut no_religious_duel = None;
        let mut duel_pacts = None;
        let mut duel_trades = None;
        let mut seen = BTreeSet::new();
        let mut words = args.iter().map(String::as_str);
        while let Some(key) = words.next() {
            if !seen.insert(key) {
                return Err(format!("repeated option {key}"));
            }
            if matches!(
                key,
                "--inspect-starts" | "--require-clear-start" | "--require-distinct-duel"
            ) {
                continue;
            }
            let value = words
                .next()
                .ok_or_else(|| format!("expected a value for {key}"))?;
            match key {
                "--side-a" => sides[0] = roster(value)?,
                "--side-b" => sides[1] = roster(value)?,
                "--map" if MAPS.contains(&value) || value == "highlands" => map = value,
                "--map" => return Err(format!("choose a practice map from {}", MAPS.join(", "))),
                "--duel-trades" => {
                    duel_trades = Some(
                        DuelTrades::parse(value)
                            .ok_or("choose --duel-trades ppl or royal-rumble")?,
                    );
                }
                "--duel-pacts" => {
                    duel_pacts = Some(match value {
                        "on" => true,
                        "off" => false,
                        _ => return Err("choose --duel-pacts on or off".into()),
                    });
                }
                "--duel-no-religious-victory" => {
                    no_religious_duel = Some(match value {
                        "137" => 137,
                        "150" => 150,
                        "250" => 250,
                        _ => {
                            return Err("use 137, 150 or 250 turns without Religious victory".into())
                        }
                    });
                }
                "--draft" => draft = Some(value),
                "--history" => history = Some(value),
                "--opening" => opening = Some(value),
                "--seed" => seed = value.parse().map_err(|_| "invalid seed")?,
                "--pairs" => pairs = value.parse().map_err(|_| "invalid pair count")?,
                "--jobs" => jobs = value.parse().map_err(|_| "invalid job count")?,
                _ => return Err(format!("unsupported scrimmage option {key}")),
            }
        }
        if !matches!(sides[0].len(), 1 | 4) || sides[0].len() != sides[1].len() {
            return Err("supply --side-a and --side-b with one agent each or four each".into());
        }
        if seen.contains("--require-clear-start") && sides[0].len() != 4 {
            return Err("Premier opening checks require four players per side".into());
        }
        if map == "highlands" && sides[0].len() == 4 {
            return Err(
                "ordinary Highlands is outside the Premier pool, use --map rich_highlands".into(),
            );
        }
        if no_religious_duel.is_some() && sides[0].len() != 1 {
            return Err("--duel-no-religious-victory requires one agent per side".into());
        }
        if duel_trades.is_some() && sides[0].len() != 1 {
            return Err("--duel-trades requires one agent per side".into());
        }
        if duel_pacts.is_some() && sides[0].len() != 1 {
            return Err("--duel-pacts requires one agent per side".into());
        }
        let transcript = transcript::Transcript::load(draft, history, opening)?;
        if let Some(t) = &transcript {
            if sides[0].len() != 4 {
                return Err("a Premier draft requires four agents per side".into());
            }
            if seen.contains("--map") && map != t.map() {
                return Err("requested map differs from the draft".into());
            }
            map = t.map();
            if let Some(recorded) = t.seed() {
                if pairs != 1 || (seen.contains("--seed") && seed != recorded) {
                    return Err("an archived opening fixes one pair and its seed".into());
                }
                seed = recorded;
            }
        }
        if pairs == 0 || seed.checked_add(pairs - 1).is_none() || jobs == 0 {
            return Err(
                "need valid consecutive seeds, at least one pair and at least one job".into(),
            );
        }
        let duel_agents = seen
            .contains("--require-distinct-duel")
            .then(|| duel::distinct(&sides, no_religious_duel.is_none()))
            .transpose()?;
        Ok(Self {
            sides,
            seed,
            pairs,
            jobs,
            map: MapScript::from_id(map).ok_or("unavailable practice map")?,
            transcript,
            inspect: seen.contains("--inspect-starts"),
            require_clear_start: seen.contains("--require-clear-start"),
            no_religious_duel,
            duel_pacts,
            duel_trades,
            duel_agents,
        })
    }

    fn teams(&self) -> bool {
        self.sides[0].len() == 4
    }

    fn profile(&self) -> BaseRuleset {
        if self.teams() {
            BaseRuleset::CplPractice
        } else {
            BaseRuleset::Bbg
        }
    }

    fn turn_limit(&self) -> u32 {
        self.no_religious_duel
            .unwrap_or_else(|| GameSpeed::Online.turn_limit())
    }

    fn victories(&self) -> VictoryConditions {
        VictoryConditions {
            religious: self.no_religious_duel.is_none(),
            ..VictoryConditions::default()
        }
    }

    fn options(&self, seed: u64) -> GameOptions {
        let n = self.sides[0].len() * 2;
        let size = MapSize::for_players(n);
        GameOptions {
            base_ruleset: self.profile(),
            victory_conditions: self.victories(),
            turn_structure: TurnStructure::Simultaneous,
            speed: GameSpeed::Online.id().to_string(),
            map_script: self.map,
            map_topology: MapTopology::Flat,
            start_position: StartPosition::Balanced,
            world_age: WorldAge::New,
            excluded_natural_wonders: if self.teams() { EXCLUDED } else { &[] },
            disaster_intensity: 0,
            barbarians: false,
            randomize_civs: true,
            difficulty: "prince".into(),
            seat_cheat_levels: (0..n).map(|seat| (seat, 0)).collect(),
            teams: if self.teams() {
                SEATS.into_iter().map(Some).collect()
            } else {
                vec![]
            },
            ..GameOptions::new(
                n,
                size.width,
                size.height,
                seed,
                self.turn_limit(),
                size.default_city_states,
            )
        }
    }

    fn lineup(&self, swap: usize) -> Roster {
        let mut next = [0, 0];
        SEATS
            .iter()
            .take(self.sides[0].len() * 2)
            .map(|&slot| {
                let side = slot ^ swap;
                let agent = self.sides[side][next[side]];
                next[side] += 1;
                agent
            })
            .collect()
    }

    fn play(&self, mut game: Game, swap: usize) -> Result<Value, String> {
        let seats = self.lineup(swap);
        let mut agents = fleet(&game, &seats)?;
        let jobs = self.jobs.min(seats.len());
        let mut relations = duel::Relations::default();
        let census = if self.duel_pacts.is_some() {
            civvis::simultaneous::run_simultaneous_observed(&mut game, &mut agents, jobs, |world| {
                relations.observe(world)
            })
        } else {
            civvis::simultaneous::run_structured_jobs(&mut game, &mut agents, jobs)
                .ok_or("expected simultaneous planning")?
        };
        if census.aborted || (game.winner.is_none() && !game.is_draw()) {
            return Err(format!(
                "unfinished game on seed {}, leg {}",
                game.seed,
                swap + 1
            ));
        }
        // An eliminated seat or a victory can stop the cursor before it
        // tries every action. Separate these from actual rule refusals.
        let unattempted = census
            .planned
            .checked_sub(census.applied + census.dropped)
            .ok_or("more orders resolved than planned")?;
        let winner = match game.winner {
            Some(seat) if seat < seats.len() => Some(["A", "B"][SEATS[seat] ^ swap]),
            Some(_) => return Err("winner outside the two sides".into()),
            None => None,
        };
        let mut result = json!({
            "agents": seats.iter().map(|row| row.id).collect::<Vec<_>>(),
            "side_at_seat_zero": (["A","B"][swap]),
            "winner": winner, "winning_seat": game.winner, "victory": game.victory_label(),
            "turn": game.reported_turn(),
            "step_refusals": census.step_refusals,
            "orders": {
                "planned": census.planned, "applied": census.applied, "dropped": census.dropped,
                "unattempted": unattempted,
                "dropped_by_kind": census.dropped_by_kind, "unit_conflicts": census.unit_conflicts,
                "forced": census.forced, "unplanned_seats": census.unplanned_seats,
                "lost_seats": census.lost_seats
            }
        });
        if let Some(allow) = self.duel_pacts {
            result["relations"] = relations.report(&game, allow)?;
        }
        Ok(result)
    }

    fn pair(&self, seed: u64) -> Result<Value, String> {
        let options = self.options(seed);
        let n = options.players;
        let excluded = options.excluded_natural_wonders;
        let mut game = match &self.transcript {
            Some(t) => t.game(options)?,
            None => Game::new_with(options),
        };
        // Check the actual deal, including any fallback the world builder took.
        let majors: Vec<_> = game.players.iter().filter(|p| p.is_major()).collect();
        let size = MapSize::for_players(n);
        if majors.len() != n
            || game.seed != seed
            || game.start_era != 0
            || game.barb_pid.is_some()
            || !game.game_modes.is_empty()
            || game.disaster_intensity != 0
            || game.world_age != WorldAge::New
            || game.start_position != StartPosition::Balanced
            || game.leader_pool != LeaderPool::Civ6
            || game.mercy_rule.is_some()
            || game.required_victory_types != 1
            || game.victory_conditions != self.victories()
            || game.base_ruleset != self.profile()
            || game.turn_structure != TurnStructure::Simultaneous
            || game.game_speed != GameSpeed::Online
            || game.max_turns != self.turn_limit()
            || game.map_script != self.map
            || MapTopology::of_world(&game.map) != MapTopology::Flat
            || (game.map.width, game.map.height)
                != self.map.grid_dimensions(size.width, size.height)
            || game.difficulty != "prince"
            || majors.iter().enumerate().any(|(seat, p)| {
                p.id != seat
                    || p.team != self.teams().then_some(SEATS[seat])
                    || game.seat_cheat_level(seat) != Some(0)
                    || game.ai_handicap_spec(seat).is_some()
                    || game.handicap_yield_pct(seat) != Default::default()
                    || game.handicap_xp_pct(seat) != 0.0
                    || game.handicap_combat_strength(seat) != 0.0
            })
        {
            return Err(format!(
                "unexpected lobby or difficulty grant on seed {seed}"
            ));
        }
        let format = if self.teams() {
            "pl6_4v4_practice"
        } else if self.no_religious_duel.is_some() {
            "duel_no_religious_victory"
        } else {
            "duel_practice"
        };
        let mut report = json!({
            "format": format,
            "rules_fingerprint":game.rules.source_fingerprint(),
            "seed":seed, "map":game.map_script.id(), "ruleset":game.base_ruleset.id(),
            "speed":game.game_speed.id(), "max_turns":game.max_turns, "turn_structure":game.turn_structure.id(),
            "lobby":{
                "shape":MapTopology::of_world(&game.map).id(), "width":game.map.width, "height":game.map.height,
                "world_age":game.world_age.id(), "start_position":game.start_position.id(),
                "start_era":game.start_era, "disasters":game.disaster_intensity, "barbarians":game.barb_pid.is_some(),
                "leader_pool":game.leader_pool.id(), "victories":game.victory_conditions,
                "required_victory_types":game.required_victory_types, "mercy_rule":game.mercy_rule,
                "modes":game.game_modes, "excluded_natural_wonders":excluded
            },
            "difficulty":game.difficulty, "cheat_levels":game.seat_cheat_levels,
            "civs": majors.iter().map(|p| &p.civ).collect::<Vec<_>>(),
            "teams": majors.iter().map(|p| p.team).collect::<Vec<_>>(),
            "starts": starts::review(&game, n)?,
        });
        if self.teams() {
            report["opening_balances"] = resources::opening(&game);
        }
        if let Some(t) = &self.transcript {
            t.record(&mut report);
        }
        if let Some(allow) = self.duel_pacts {
            duel::configure(&mut game, allow)?;
            report["lobby"]["duel_pacts"] = json!(allow);
        }
        if let Some(terms) = self.duel_trades {
            game.duel_trades = Some(terms);
            report["lobby"]["duel_trades"] = json!(terms);
        }
        if let Some(agents) = self.duel_agents {
            report["lobby"]["duel_agents"] = json!(agents);
        }
        if self.require_clear_start {
            let flags = report["starts"]["pl6_review"]
                .as_array()
                .ok_or("missing Premier start review")?;
            let clear = flags.is_empty();
            report["start_accepted"] = json!(clear);
            if !clear {
                return Ok(report);
            }
        }
        if self.inspect && report.get("opening").is_some() {
            report["opening_city_yields"] = worked::preview(game)?;
        } else if !self.inspect {
            let first = self.play(game.clone(), 0)?;
            let second = self.play(game, 1)?;
            report["games"] = json!([first, second]);
            report["player_observation"] = json!(true);
        }
        Ok(report)
    }
}

fn fleet(game: &Game, seats: &Roster) -> Result<Vec<Box<dyn Ai + Send>>, String> {
    // Do not supply the opposing agents' chosen victory plans. Each player
    // gets the same observation boundary as a human-facing simulator game.
    let mut agents = Vec::with_capacity(game.players.len());
    for row in seats {
        let mut agent = row.build();
        agent.set_fog_honest(true);
        if !agent.uses_player_observation() {
            return Err(format!("{} does not use the player view", row.id));
        }
        agents.push(agent);
    }
    agents.resize_with(game.players.len(), || Box::new(BasicAi::new()));
    Ok(agents)
}

pub(super) fn run(args: &[String]) -> Result<(), String> {
    let study = Match::parse(args)?;
    for offset in 0..study.pairs {
        // Never emit a half pair or discard an inconvenient seed.
        println!("{}", study.pair(study.seed + offset)?);
    }
    Ok(())
}
