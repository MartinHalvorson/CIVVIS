//! Civ AI Agents: frozen genomes with a handle, a tilt and a measured Elo.
//!
//! A **Civ AI Agent** (in code, a *player-strategy*) is one of our controllers
//! frozen at a named genome: a chassis, an optional victory contract and a
//! fixed list of gene tags. The gene screen prices behaviours one at a time;
//! this is the layer above it, the thing a person picks to play against and
//! the thing a rating can be attached to.
//!
//! The ratings are measured by `strategy_elo` (`src/bin/strategy_elo.rs`) and
//! published in `data/strategy_elo.json`, which this module embeds. The scale
//! is pinned to Civilization VI's own ladder: Prince, the rung where neither
//! side is handed anything, is [`PRINCE_ELO`], and every other rung is rated
//! by seating the [`CIV6_REFERENCE`] agent with that rung's shipped handicap
//! alone at a table of agents playing on the human's terms. `docs/ELO.md`
//! says what that does and does not prove.
use crate::ai::player::scripted::ScriptedSeat;
use crate::ai::{AdvancedAi, Ai, BasicAi, SeatPlan, TableSeat, VictoryTarget};
use crate::game::Game;
use crate::shared_sort::SharedSort;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

/// The Elo of Civilization VI's unhandicapped rung. Everything else is
/// measured relative to it.
pub const PRINCE_ELO: f64 = 1000.0;

/// The rung the scale is pinned to.
pub const PRINCE: &str = "prince";

/// Civilization VI's difficulty ladder, lowest first: id and display name.
pub const CIV6_RUNGS: [(&str, &str); 8] = [
    ("settler", "Settler"),
    ("chieftain", "Chieftain"),
    ("warlord", "Warlord"),
    ("prince", "Prince"),
    ("king", "King"),
    ("emperor", "Emperor"),
    ("immortal", "Immortal"),
    ("deity", "Deity"),
];

/// The agent that stands in for Firaxis's own AI in the rung tables. At
/// Prince it plays with nothing added, so its own rating *is* Prince.
pub const CIV6_REFERENCE: &str = "stock";

/// Fewer rated tables than this and a rating is shown as provisional.
pub const PROVISIONAL_TABLES: u32 = 30;

/// The `index`th hand of `seats` roster agents, by id. A round is one shuffle
/// of the whole roster dealt into hands, so every agent sits equally often; a
/// last hand that comes up short is filled from the top of the same shuffle,
/// so no hand ever holds one agent twice. `seed` names the series.
pub fn dealt(seed: u64, index: usize, seats: usize) -> Vec<&'static str> {
    let every: Vec<&'static str> = ROSTER.iter().map(|row| row.id).collect();
    dealt_from(&every, seed, index, seats)
}

/// [`dealt`] from the agents `from` names instead of the whole roster.
fn dealt_from(from: &[&'static str], seed: u64, index: usize, seats: usize) -> Vec<&'static str> {
    let seats = seats.clamp(1, from.len());
    let per_round = from.len().div_ceil(seats);
    let round = index / per_round;
    let mut order: Vec<usize> = (0..from.len()).collect();
    let mut rng = crate::rng::Rng::new(seed ^ (round as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15));
    for last in (1..order.len()).rev() {
        order.swap(last, rng.below(last + 1));
    }
    let start = (index % per_round) * seats;
    (0..seats)
        .map(|seat| from[order[(start + seat) % order.len()]])
        .collect()
}

/// The strategies rated with an AI's bonuses too: the ones the site ranks,
/// because Civilization VI can seat them (`beta/elo_page.py` `TESTABLE`).
/// Operator, 2026-12-30: "we should test and rank our top CIVVIS strategies
/// at higher cheat levels too".
pub const RATED_WITH_BONUSES: [&str; 6] = ["jack", "siege", "moonshot", "tourist", "holy", "swing"];

/// The bonuses they are rated with, counted in steps of the yields an AI is
/// paid (8% Science and 20% Production each): 1 is what Prince pays its own
/// AI, 2 is King's and 5 is Deity's. A CIVVIS strategy without bonuses has 0,
/// so King, one step over Prince on the scale of cheating, is two over it.
/// The page lists King's and up. Prince's own are played to measure the way
/// there: King's against none won 180 duels of 180 and 175 six-player tables
/// of 180, which says far ahead and not how far.
pub const BONUS_STEPS: std::ops::RangeInclusive<usize> = 1..=5;

/// Who sits at the `index`th table of the series that rates `step`, and the
/// bonuses each plays with: every other seat has that many steps and the
/// seats between have one fewer. Two tables running seat the same hand with
/// the bonuses the other way round, so every strategy plays both sides of
/// every step equally often, and from every seat.
pub fn dealt_with_bonuses(
    seed: u64,
    step: usize,
    index: usize,
    seats: usize,
) -> Vec<(&'static str, usize)> {
    dealt_from(&RATED_WITH_BONUSES, seed, index / 2, seats)
        .into_iter()
        .enumerate()
        .map(|(seat, id)| (id, step - (seat + index) % 2))
        .collect()
}

/// The plan an agent plays that no other does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OwnPlan {
    /// None: its target and its genes say everything.
    Ordinary,
    /// Industry first, and the victory named late
    /// (`AdvancedAi::play_industry_first`).
    IndustryFirst,
    /// Peace, a war for cities, then a sprint to the count
    /// (`AdvancedAi::play_for_points`).
    Points,
    /// No friendship or alliance that would outlast the peace it wants
    /// (`AdvancedAi::plan_wars_around_pacts`).
    Conquest,
}

/// The controller a strategy is built on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chassis {
    /// `AdvancedAi` with the deployment genome (`enable_native_deployment`)
    /// and [`DEPLOYMENT_CHASSIS_GENES`] over it.
    Deployment,
    /// `AdvancedAi::new()`: the production genes alone, every opt-in off.
    Stock,
    /// `AdvancedAi::legacy()`, the first promoted hierarchical agent.
    Legacy,
    /// `BasicAi`, the scripted baseline, seated as a player
    /// (`ScriptedSeat`).
    Basic,
}

/// The genes every [`Chassis::Deployment`] agent plays over the deployment
/// genome, before its row's own genes.
///
/// **`no-city-limit`: no agent works to a fixed city count.** Operator,
/// 2026-12-05: *"we should not force most strats to cap at 10 cities. should
/// be much more flexible. should do whatever is optimal."* Under the shared
/// city contract the deployment genome's plan wants between ten and fifteen
/// cities (`SHARED_CITY_TARGET_FLOOR`, `SHARED_CITY_TARGET_CEILING`), and the
/// era cadence does not pass ten until late in the game, so a deployment major
/// settles to ten and stops. Six of the seven deployment agents played that way;
/// only ForwardSettle, whose row names this gene, kept going.
///
/// With the gene the count is a payback test, not a number
/// (`src/ai/advanced/no_city_limit.rs`): a Settler is trained while the city it
/// founds is expected to add more Science and Culture before the game ends
/// than the same Production spent on the cities already held, on a free seat
/// the empire can hold. So the count follows the board. Land, the walk,
/// Settler prices that climb with each city, and the turns left decide it, and
/// an agent can stop below ten on a crowded map or pass twenty on an open one.
/// The plan's own number is unchanged, so each lane leaves its expansion half,
/// and a war lane goes to war, when it did before.
///
/// What was measured before this became the chassis: ForwardSettle (this gene
/// over the deployment genome) rated 1148 ± 12 against JackOfAllTrades'
/// 1153 ± 12 over about 3,500 pool tables each (`data/strategy_elo.json`),
/// the same agent within the noise. On the site's own world (4 majors,
/// Prince, Online, 8 paired seeds, 2026-11-11) the majors peaked at 18 cities
/// instead of ten, with Science at turn 100 22% lower, Science at turn 150
/// 13% higher and at turn 175 22% higher, Production at turn 150 18% higher,
/// and wall time 1.19 times as long.
///
/// The live Civilization VI seat and the site's house player
/// (`SITE_EXPERIMENT_GENES`) already carried it; the Stock, Legacy and Basic
/// reference agents do not, because the Elo scale is pinned to the Stock
/// agent. `!no-city-limit` on a name (`build_named`) still takes it off one
/// agent.
pub const DEPLOYMENT_CHASSIS_GENES: &[&str] = &["no-city-limit"];

/// The deployment chassis on `ai`: the deployment genome, then
/// [`DEPLOYMENT_CHASSIS_GENES`]. How the agent reads the board is not the
/// chassis's to say: every row is seated through fog ([`through_fog`]).
fn seat_deployment_chassis(ai: &mut AdvancedAi) {
    ai.enable_native_deployment();
    for tag in DEPLOYMENT_CHASSIS_GENES {
        let gene = crate::ai::gene(tag)
            .unwrap_or_else(|| panic!("the deployment chassis names an unknown gene `{tag}`"));
        (gene.enable)(ai);
    }
}

/// Every roster agent plans on what its civilization can see.
///
/// Operator, 2026-12-13: "we should abide by honest play at all times, even
/// when testing. this will also ensure we are rewarding the right genes."
/// Until then a row was built to plan on the whole board, and it was the
/// table that turned that over: civvis.ai did (`Session::set_fog_honest`),
/// and the Elo tables (`strategy_elo`) did not, so every published rating
/// was of agents that knew the unexplored map, every rival's army and every
/// city they had never met. All of them did, and none was handed anything
/// else, but a gene that wins by what it could not have known was being
/// rewarded for it.
///
/// So the row itself is fog-honest and no table has to remember: a planner
/// plans its turn on a fog-redacted copy of the board and replays the plan
/// on the board (`ai::player::take_turn`), and the scripted player does the
/// same (`ai::player::scripted::ScriptedSeat`). A tool that wants the other
/// arm asks for it by name (`Ai::set_fog_honest(false)`, the site's
/// `--no-fog-honest`).
fn through_fog(mut ai: AdvancedAi) -> AdvancedAi {
    Ai::set_fog_honest(&mut ai, true);
    ai
}

/// A planner of the roster as it is seated: through the fog, and with a vote
/// in every session of the World Congress, one free vote a resolution when
/// the victory it plays for is not the Diplomatic one.
///
/// ⭐ An agent told to win one way sits out the Congress unless told otherwise
/// (`AdvancedAi::enable_tournament_ballots`), and only the gene screen told
/// it. So LeapOfFaith, MoonshotMaven, CultureShock and SiegeTheDay cast no vote
/// at any rated table or on the website, and the few that did carried every
/// resolution, where Civilization VI makes every player vote on every
/// proposal (operator 2026-12-24, asked whether every strategy should vote in
/// both: "yes"). The frozen OldGuard plays for no one victory and has always
/// voted; it is left as it was.
fn seated(mut ai: AdvancedAi) -> AdvancedAi {
    ai.enable_tournament_ballots();
    through_fog(ai)
}

/// One frozen genome a person can pick and a rating can be attached to.
#[derive(Debug)]
pub struct PlayerStrategy {
    /// Stable key: the rating ledger, the game log and `/new` all use it.
    pub id: &'static str,
    /// The gamer name the picker shows.
    pub handle: &'static str,
    /// What it leans toward, in a word or two.
    pub tilt: &'static str,
    /// One line on how it plays.
    pub blurb: &'static str,
    pub chassis: Chassis,
    /// The victory it is contracted to, when it has one.
    pub target: Option<VictoryTarget>,
    /// The plan of its own it plays: as a target is, not a gene.
    pub plan: OwnPlan,
    /// Gene tags switched on over the chassis.
    pub genes: &'static [&'static str],
    /// Older ids and handles that still resolve here, so a remembered choice keeps working.
    pub aliases: &'static [&'static str],
}

/// Every Civ AI Agent, flagship first.
///
/// A row is frozen: change what an agent *is* by adding a row under a new id,
/// not by editing one, or its recorded games stop describing it.
pub const ROSTER: &[PlayerStrategy] = &[
    PlayerStrategy {
        id: "jack",
        handle: "JackOfAllTrades",
        tilt: "Balanced",
        blurb: "The standard CIVVIS AI. Reads the table and takes whichever victory is open.",
        chassis: Chassis::Deployment,
        target: None,
        plan: OwnPlan::Ordinary,
        genes: &[],
        aliases: &["advanced_evolved"],
    },
    PlayerStrategy {
        id: "siege",
        handle: "SiegeTheDay",
        tilt: "Aggressive · Domination",
        blurb: "Builds an army early and comes for your capital.",
        chassis: Chassis::Deployment,
        target: Some(VictoryTarget::Domination),
        plan: OwnPlan::Conquest,
        genes: &[],
        aliases: &[],
    },
    PlayerStrategy {
        id: "moonshot",
        handle: "MoonshotFactory",
        tilt: "Science",
        blurb: "Campuses first, then a straight line to the launch pad.",
        chassis: Chassis::Deployment,
        target: Some(VictoryTarget::Science),
        plan: OwnPlan::Ordinary,
        genes: &[],
        aliases: &["MoonshotMaven"],
    },
    PlayerStrategy {
        id: "tourist",
        handle: "CultureShock",
        tilt: "Culture",
        blurb: "Theatres, wonders and Great Works until your people holiday in its cities.",
        chassis: Chassis::Deployment,
        target: Some(VictoryTarget::Culture),
        plan: OwnPlan::Ordinary,
        genes: &[],
        aliases: &["TouristTrap"],
    },
    PlayerStrategy {
        id: "holy",
        handle: "LeapOfFaith",
        tilt: "Religion",
        blurb: "Founds a faith and sends Apostles until yours is gone.",
        chassis: Chassis::Deployment,
        target: Some(VictoryTarget::Religion),
        plan: OwnPlan::Ordinary,
        genes: &[],
        aliases: &["HolyRoller"],
    },
    PlayerStrategy {
        id: "swing",
        handle: "SwingVote",
        tilt: "Diplomacy",
        blurb: "Banks Favor, courts city-states and wins the World Congress.",
        chassis: Chassis::Deployment,
        target: Some(VictoryTarget::Diplomacy),
        plan: OwnPlan::Ordinary,
        genes: &[],
        aliases: &[],
    },
    // It names no genes: the deployment genome already carries the rules written
    // for a Score seat that the gene screen kept (`score-seat-*`). What sets it
    // apart from `jack@score` is its plan (`ai/advanced/runs_up_the_score.rs`).
    PlayerStrategy {
        id: "tally",
        handle: "RunUpTheScore",
        tilt: "Score",
        blurb: "Plays for the highest score at the turn limit. If only Score can win, it also takes a neighbour's cities.",
        chassis: Chassis::Deployment,
        target: Some(VictoryTarget::Score),
        plan: OwnPlan::Points,
        genes: &[],
        aliases: &["ScoreToSettle"],
    },
    // Since 2026-12-05 every deployment agent carries `no-city-limit`
    // (`DEPLOYMENT_CHASSIS_GENES`), so this row now plays as `jack` does. It is
    // kept, frozen, so its recorded games and rating still resolve.
    PlayerStrategy {
        id: "forward",
        handle: "ForwardSettle",
        tilt: "Expansion",
        blurb: "Keeps founding cities for as long as one more still pays.",
        chassis: Chassis::Deployment,
        target: None,
        plan: OwnPlan::Ordinary,
        genes: &["no-city-limit"],
        aliases: &[],
    },
    // Its gene has been in the deployment genome since 2026-12-23, so what sets
    // it apart from `jack` is the plan: no race chosen on turn 1.
    PlayerStrategy {
        id: "foundry",
        handle: "HammerTime",
        tilt: "Production",
        blurb: "Mines, Workshops and Factories first, then all of it goes into one victory.",
        chassis: Chassis::Deployment,
        target: None,
        plan: OwnPlan::IndustryFirst,
        genes: &["production-first"],
        aliases: &["ProdMaxxer"],
    },
    PlayerStrategy {
        id: "stock",
        handle: "ByTheBook",
        tilt: "Balanced · lighter",
        blurb: "The CIVVIS AI with none of its tested improvements. Stands in for Civilization VI's own AI.",
        chassis: Chassis::Stock,
        target: None,
        plan: OwnPlan::Ordinary,
        genes: &[],
        aliases: &["advanced"],
    },
    PlayerStrategy {
        id: "oldguard",
        handle: "OldGuard",
        tilt: "Classic",
        blurb: "An early version of the CIVVIS AI, kept exactly as it was.",
        chassis: Chassis::Legacy,
        target: None,
        plan: OwnPlan::Ordinary,
        genes: &[],
        aliases: &["advanced_v1"],
    },
    PlayerStrategy {
        id: "wheels",
        handle: "TrainingWheels",
        tilt: "Casual",
        blurb: "A simple scripted opponent for a first game.",
        chassis: Chassis::Basic,
        target: None,
        plan: OwnPlan::Ordinary,
        genes: &[],
        aliases: &["basic"],
    },
];

/// The deployment agents that play only where they are asked for by name: a
/// person's pick on the website, a rating table, a search. The Steam mod does
/// not offer them, and the watched table does not deal them, because the mod's
/// civvis.ai lineup has to seat the players the website seats.
///
/// `tally` waits here for a reason to go to players. With every victory open
/// almost no game is settled on score: 4 of 3,000 of the standard tables of the
/// batch of 2026-12-30, where a Score seat won 4.7% and the average seat 16.7%
/// (`docs/gene_screens/2026-12-30-*.json`, `by_table`).
pub const BY_NAME_ONLY: &[&str] = &["tally"];

impl PlayerStrategy {
    /// Whether it is one of [`BY_NAME_ONLY`].
    pub fn by_name_only(&self) -> bool {
        BY_NAME_ONLY.contains(&self.id)
    }

    /// What the others at the table know of this player's plan.
    fn seat_plan(&self) -> SeatPlan {
        match self.target {
            Some(victory) => SeatPlan::PlaysFor(victory),
            None if self.chassis == Chassis::Deployment && self.plan == OwnPlan::Ordinary => {
                SeatPlan::Free
            }
            None => SeatPlan::Unknown,
        }
    }

    /// The agent this row describes. Panics on a gene tag the registry does
    /// not hold; `every_roster_row_builds` keeps that from shipping.
    pub fn build(&self) -> Box<dyn Ai + Send> {
        match self.chassis {
            Chassis::Basic => Box::new(ScriptedSeat::new(BasicAi::new())),
            Chassis::Legacy => Box::new(through_fog(AdvancedAi::legacy())),
            Chassis::Stock | Chassis::Deployment => {
                // The watched table and the Workshop companion must build
                // the same planner. A dealt row has no extra switches.
                let named = Named {
                    row: self,
                    target: None,
                    switches: Vec::new(),
                    points_turn: None,
                    points_early: None,
                    points_shop: None,
                };
                let ai = named
                    .planner()
                    .unwrap_or_else(|e| panic!("{}: {e}", self.id));
                Box::new(ai)
            }
        }
    }
}

/// Tell every agent at a table who the others are, as the lobby shows them:
/// `rows` has each player's roster row, `None` for a person, a city-state and
/// whoever else is not of the roster. A seat that chooses its own victory leaves
/// the races of the others to them (`ai/advanced/reads_the_line_up.rs`).
pub fn announce(rows: &[Option<&PlayerStrategy>], agents: &mut [Box<dyn Ai + Send>]) {
    let line_up = line_up(rows);
    for agent in agents {
        agent.read_the_line_up(&line_up);
    }
}

pub(crate) fn line_up(rows: &[Option<&PlayerStrategy>]) -> Vec<SeatPlan> {
    rows.iter()
        .map(|row| row.map_or(SeatPlan::Unknown, PlayerStrategy::seat_plan))
        .collect()
}

/// A strategy by current or former id or handle.
pub fn find(name: &str) -> Option<&'static PlayerStrategy> {
    ROSTER
        .iter()
        .find(|row| row.id == name || row.handle == name || row.aliases.contains(&name))
}

/// A Civ AI by a name a search or the debugger may give it: a roster row's,
/// or one with a victory target and gene switches on top,
/// `<row>[@<target>][+<gene>|!<gene>...]`, as in `jack@science+no-city-limit`.
/// `+` switches a gene on and `!` switches one off. The roster has a handful
/// of agents; a search's alphabet is wider than that because a gene is a
/// switch an agent reads as it plays (operator 2026-11-23, pasting a review
/// of Autosearch: "Let a stretch be a chassis, a victory target and a list
/// of gene tags, since genes are runtime booleans"). A gene switched off is
/// the AI Debugger's: one gene of a Civ AI flipped on a branch, to see what
/// it changes (operator 2026-12-02: "from point in time in a given strategy
/// we can flip a single gene to be on or off and play the strategy out see
/// what about the game changes").
///
/// The agent is the row's, built the way the row builds it: the target, when
/// one is named, replaces the row's, and the switches are thrown after the
/// row's own genes, in the order they are written. The scripted chassis
/// (TrainingWheels, the frozen OldGuard) take no target and no genes. The
/// answer is the agent and the name written the one way
/// (`jack@science+no-city-limit`), which is what the seat is said to be held
/// by.
pub fn build_named(name: &str) -> Result<(Box<dyn Ai + Send>, String), String> {
    let named = Named::parse(name)?;
    if named.target.is_none()
        && named.switches.is_empty()
        && named.points_turn.is_none()
        && named.points_early.is_none()
        && named.points_shop.is_none()
    {
        return Ok((named.row.build(), named.row.id.to_string()));
    }
    Ok((Box::new(named.planner()?), named.written()))
}

/// The planner `build_named` seats for a name, as itself rather than behind
/// the seat's interface, so its flags can be read and set. A scripted row is
/// refused.
pub fn planner_named(name: &str) -> Result<(AdvancedAi, String), String> {
    let named = Named::parse(name)?;
    Ok((named.planner()?, named.written()))
}

/// Tell `ai` who else of ours is at its table (`ai/advanced/a_race_each.rs`):
/// `tourist,jack:me,holy:no-prophet` names the agents of the computer seats in
/// their order, marks this one, and says whose civilization can recruit no Great
/// Prophet.
pub fn sit_at(ai: &mut AdvancedAi, table: &str) -> Result<(), String> {
    let (mut seats, mut place) = (Vec::new(), None);
    for word in table.split(',') {
        let mut marks = word.split(':');
        let named = Named::parse(marks.next().unwrap_or_default())?;
        let mut seat = TableSeat {
            victory: named.target.or(named.row.target),
            names_it_late: named.row.plan == OwnPlan::IndustryFirst,
            no_prophet: false,
        };
        for mark in marks {
            match mark {
                "me" if place.is_none() => place = Some(seats.len()),
                "no-prophet" => seat.no_prophet = true,
                _ => return Err(format!("cannot read {word} in the table {table}")),
            }
        }
        seats.push(seat);
    }
    let place = place.ok_or_else(|| format!("no seat of the table {table} is marked :me"))?;
    ai.sit_at(seats, place);
    Ok(())
}

/// A name `build_named` takes, read: the row, the victory target named, and
/// each gene switched, on (`true`) or off, in the order written.
struct Named<'a> {
    row: &'a PlayerStrategy,
    target: Option<VictoryTarget>,
    switches: Vec<(&'static crate::ai::Gene, bool)>,
    points_turn: Option<(f64, char)>,
    points_early: Option<(u32, u8)>,
    points_shop: Option<(u32, char)>,
}

impl Named<'_> {
    fn parse(name: &str) -> Result<Named<'static>, String> {
        let sign = |c: char| c == '+' || c == '!';
        let start = name.find(sign).unwrap_or(name.len());
        let head = name[..start].trim();
        let (base, target) = match head.split_once('@') {
            Some((base, target)) => (base.trim(), Some(target.trim())),
            None => (head, None),
        };
        let row = find(base).ok_or_else(|| format!("no strategy named {base}"))?;
        let target = target
            .map(|target| target.parse::<VictoryTarget>())
            .transpose()?;
        let mut switches: Vec<(&'static crate::ai::Gene, bool)> = Vec::new();
        let mut points_turn = None;
        let mut points_early = None;
        let mut points_shop = None;
        let mut rest = &name[start..];
        while let Some(on) = rest.chars().next().map(|c| c == '+') {
            let body = &rest[1..];
            let end = body.find(sign).unwrap_or(body.len());
            let tag = body[..end].trim();
            rest = &body[end..];
            if tag.is_empty() {
                continue;
            }
            // EXPERIMENT: `turn-<online turn>-<s|c|d|n|r>`.
            if let Some((at, lane)) = tag.strip_prefix("turn-").and_then(|t| t.split_once('-')) {
                let at: f64 = at.parse().map_err(|_| format!("no turn {tag}"))?;
                points_turn = lane.chars().next().map(|lane| (at / 250.0, lane));
                continue;
            }
            // EXPERIMENT: `shop-<online turn>-<f|b|a>`.
            if let Some((at, how)) = tag.strip_prefix("shop-").and_then(|t| t.split_once('-')) {
                let at = at.parse().map_err(|_| format!("no turn {tag}"))?;
                points_shop = how.chars().next().map(|how| (at, how));
                continue;
            }
            // EXPERIMENT: `early-<online turn>-<0|1|2>`.
            if let Some((at, more)) = tag.strip_prefix("early-").and_then(|t| t.split_once('-')) {
                points_early = Some((
                    at.parse().map_err(|_| format!("no turn {tag}"))?,
                    more.parse().map_err(|_| format!("no level {tag}"))?,
                ));
                continue;
            }
            let gene = crate::ai::gene(tag).ok_or_else(|| format!("no gene tagged {tag}"))?;
            match switches.iter().find(|(held, _)| held.tag == gene.tag) {
                Some(&(_, was)) if was != on => {
                    return Err(format!("{tag} is switched both on and off"));
                }
                Some(_) => {}
                None => switches.push((gene, on)),
            }
        }
        Ok(Named {
            row,
            target,
            switches,
            points_turn,
            points_early,
            points_shop,
        })
    }

    /// Only the planners take a victory target or a gene.
    fn takes_genes(&self) -> Result<(), String> {
        if matches!(self.row.chassis, Chassis::Stock | Chassis::Deployment) {
            Ok(())
        } else {
            Err(format!(
                "{} is scripted and takes no victory target or genes",
                self.row.handle
            ))
        }
    }

    /// Build every roster planner here. A named target replaces the row's
    /// target and the switches follow the row's own genes.
    fn planner(&self) -> Result<AdvancedAi, String> {
        self.takes_genes()?;
        let row = self.row;
        let mut ai = match self.target.or(row.target) {
            Some(target) => AdvancedAi::targeting(target),
            None => AdvancedAi::new(),
        };
        if row.chassis == Chassis::Deployment {
            seat_deployment_chassis(&mut ai);
        }
        match row.plan {
            OwnPlan::Ordinary => {}
            OwnPlan::IndustryFirst => ai.play_industry_first(),
            OwnPlan::Points => ai.play_for_points(),
            OwnPlan::Conquest => ai.plan_wars_around_pacts(),
        }
        ai.points_turn = self.points_turn;
        ai.points_early = self.points_early;
        ai.points_shop = self.points_shop;
        for tag in row.genes {
            let gene = crate::ai::gene(tag).ok_or_else(|| format!("no gene tagged {tag}"))?;
            (gene.enable)(&mut ai);
        }
        for &(gene, on) in &self.switches {
            if on {
                (gene.enable)(&mut ai);
            } else {
                (gene.disable)(&mut ai);
            }
        }
        Ok(seated(ai))
    }

    /// The name written the one way: the row's id, the target, the switches.
    fn written(&self) -> String {
        let mut written = self.row.id.to_string();
        if let Some(target) = self.target {
            written.push('@');
            written.push_str(target.as_str());
        }
        for (gene, on) in &self.switches {
            written.push(if *on { '+' } else { '!' });
            written.push_str(gene.tag);
        }
        written
    }
}

/// The genes on in the Civ AI `build_named(name)` seats, in the order they
/// were switched on, and its name written the one way.
///
/// Read from the registry's own account of each chassis, the same one
/// `gene_screen` and `/gene-program` give: the stock planner carries the
/// production genes (`production_and_opt_in_rows_are_real` holds the
/// constructor to that), and the deployment genome is those and the live
/// bundle, with the ledger's holds taken off and its opt-ins put on
/// (`apply_gene_ledger`), then [`DEPLOYMENT_CHASSIS_GENES`]. Then the row's
/// own genes and the name's switches, in order. A version of a gene that
/// clears its siblings when it is switched on clears them here too,
/// including versions where the reverse switch keeps both on.
/// The scripted chassis have no genes to switch, and are refused.
pub fn genes_on(name: &str) -> Result<(String, Vec<&'static str>), String> {
    use crate::ai::gene_ledger::{
        cleared_treatments, ledger_default_on, mutually_exclusive_family,
    };
    let named = Named::parse(name)?;
    named.takes_genes()?;
    let mut on: Vec<&'static str> = Vec::new();
    let mut switch = |tag: &'static str, wanted: bool| {
        if wanted {
            if let Some(family) = mutually_exclusive_family(tag) {
                on.retain(|held| mutually_exclusive_family(held) != Some(family));
            } else {
                let cleared = cleared_treatments(tag);
                if !cleared.is_empty() {
                    on.retain(|held| !cleared.contains(held));
                }
            }
            if !on.contains(&tag) {
                on.push(tag);
            }
        } else {
            on.retain(|held| *held != tag);
        }
    };
    let pool = crate::ai::GENES;
    for gene in pool.iter().filter(|gene| gene.stock_on()) {
        switch(gene.tag, true);
    }
    if named.row.chassis == Chassis::Deployment {
        for gene in pool.iter().filter(|gene| gene.live()) {
            switch(gene.tag, true);
        }
        for gene in pool.iter().filter(|gene| gene.live() || gene.production()) {
            if ledger_default_on(gene.tag) == Some(false) {
                switch(gene.tag, false);
            }
        }
        for gene in pool.iter().filter(|gene| gene.opt_in()) {
            if ledger_default_on(gene.tag) == Some(true) {
                switch(gene.tag, true);
            }
        }
        for tag in DEPLOYMENT_CHASSIS_GENES {
            let gene = crate::ai::gene(tag).ok_or_else(|| format!("no gene tagged {tag}"))?;
            switch(gene.tag, true);
        }
    }
    for tag in named.row.genes {
        let gene = crate::ai::gene(tag).ok_or_else(|| format!("no gene tagged {tag}"))?;
        switch(gene.tag, true);
    }
    for &(gene, wanted) in &named.switches {
        switch(gene.tag, wanted);
    }
    Ok((named.written(), on))
}

/// The roster by published Elo, strongest first. An agent nothing has rated
/// ranks below every rated one, and equal ratings keep roster order.
pub fn ranked() -> Vec<&'static PlayerStrategy> {
    let file = published();
    let elo = |row: &PlayerStrategy| {
        file.ratings
            .get(row.id)
            .map_or(f64::NEG_INFINITY, |rating| rating.elo)
    };
    let mut rows: Vec<&'static PlayerStrategy> = ROSTER.iter().collect();
    rows.sort_by_shared(|a, b| elo(b).total_cmp(&elo(a)));
    rows
}

/// Keeps the deal apart from every other stream drawn from a game's seed.
const TABLE_DEAL_STREAM: u64 = 0x7ab1_e0f5_ea75_d0a1;

/// Whether two rows seat the same player under two names, as `jack` and
/// `forward` do since every deployment agent settles without a city count.
fn same_player(one: &PlayerStrategy, other: &PlayerStrategy) -> bool {
    let genes = |row: &PlayerStrategy| {
        genes_on(row.id).map(|(_, on)| on.into_iter().collect::<BTreeSet<&str>>())
    };
    one.chassis == other.chassis
        && one.target == other.target
        && one.plan == other.plan
        && matches!((genes(one), genes(other)), (Ok(a), Ok(b)) if a == b)
}

/// [`ranked`] with each player in it once, under its first name in the roster,
/// and without the ones that are [`BY_NAME_ONLY`].
fn distinct() -> &'static [&'static PlayerStrategy] {
    static DISTINCT: std::sync::OnceLock<Vec<&'static PlayerStrategy>> = std::sync::OnceLock::new();
    DISTINCT.get_or_init(|| {
        let mut players: Vec<&'static PlayerStrategy> = Vec::new();
        for row in ROSTER.iter().filter(|row| !row.by_name_only()) {
            if !players.iter().any(|held| same_player(held, row)) {
                players.push(row);
            }
        }
        ranked()
            .into_iter()
            .filter(|row| players.iter().any(|held| held.id == row.id))
            .collect()
    })
}

/// Who plays a watched table of `seats` majors: the strongest agents, one to
/// a seat and none under two names, with the last seat dealt by `seed` among
/// the other rated deployment agents.
///
/// The last seat is what gets every strategy we develop played. By rating
/// alone the agents below the cut never sat down at all, HammerTime among
/// them, while `jack` and `forward`, one player, held two seats (operator
/// 2026-12-24: "we should be swapping this in more often in our self-play
/// games and testing, like the other civvis strategies"). An agent with no
/// rating waits for one, because a table with an unrated seat has no opening
/// odds to show (`Session::rated_table`).
///
/// The deal is what keeps an agent from always drawing the first seat, and
/// with it the first move and the first start position. It is a stream of
/// its own, never the game's, so seating a table cannot move the world it
/// is played on. A table larger than the roster seats the ranking again from
/// the top.
pub fn table(seats: usize, seed: u64) -> Vec<&'static PlayerStrategy> {
    let players = distinct();
    let mut table: Vec<&'static PlayerStrategy> = (0..seats)
        .map(|seat| players[seat % players.len()])
        .collect();
    let mut rng = crate::rng::Rng::new(seed ^ TABLE_DEAL_STREAM);
    if (2..players.len()).contains(&seats) {
        let waiting: Vec<&'static PlayerStrategy> = players[seats - 1..]
            .iter()
            .copied()
            .filter(|row| row.chassis == Chassis::Deployment)
            .filter(|row| published().ratings.contains_key(row.id))
            .collect();
        if !waiting.is_empty() {
            table[seats - 1] = waiting[rng.below(waiting.len())];
        }
    }
    for index in (1..table.len()).rev() {
        table.swap(index, rng.below(index + 1));
    }
    table
}

/// What a seat says about the agent playing it: its handle, its tilt, and
/// the rating it sat down with when `strategy_elo` has measured one.
pub fn seat_json(row: &PlayerStrategy) -> Value {
    let file = published();
    let rating = file.ratings.get(row.id);
    json!({
        "ai_agent": row.id,
        "ai_username": row.handle,
        "ai_strat_label": row.tilt,
        "ai_elo": rating.map(|r| r.elo.round() as i64),
        "ai_elo_sd": rating.map(|r| r.sd.round() as i64),
        "ai_elo_tables": rating.map_or(0, |r| r.games),
        "ai_elo_provisional": rating.is_none_or(|r| r.games < PROVISIONAL_TABLES),
        "ai_civ6_level": rating.and_then(|r| nearest_rung(file, r.elo)),
    })
}

/// The lane our own seat plays in a mirrored game of Civilization VI, as the
/// live decider is launched with it (`civvis-orders --victory`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LiveLane {
    /// `civvis`: no contract, the agent follows whichever victory is open.
    Adaptive,
    /// Contracted to one victory for the whole game.
    Target(VictoryTarget),
}

impl LiveLane {
    /// A lane by the id the decider takes. An id it would refuse is no lane.
    pub fn from_id(id: &str) -> Option<LiveLane> {
        if id == "civvis" {
            return Some(LiveLane::Adaptive);
        }
        id.parse().ok().map(LiveLane::Target)
    }
}

/// Civilization VI's level `level` as a player's name says it: `Lv 8 (Deity)`.
/// The two steps past Deity (`data/cheat_scale.json`) are levels the game has
/// no word for, so they say how far past it they are: `Lv 9 (Deity+1)`.
/// `beta/elo_page.py` `level_name` writes the same words for the site's tables.
pub fn level_name(level: usize) -> String {
    let top = CIV6_RUNGS.len();
    match level.checked_sub(1).and_then(|at| CIV6_RUNGS.get(at)) {
        Some((_, name)) => format!("Lv {level} ({name})"),
        None if level > top => format!("Lv {level} ({}+{})", CIV6_RUNGS[top - 1].1, level - top),
        None => format!("Lv {level}"),
    }
}

/// ⭐ HOW EVERY PLAYER IS NAMED: its level, who made its AI, and which AI it
/// is (operator, 2026-12-24: "lets standardize the player naming format to "Lv
/// 8 (Deity) CIVVIS HolyRoller" or "Lv 4 (Prince) RHAI v5.222 Beta" or "Lv 6
/// (Emperor) Firaxis". like that for all players. so it is easily apparent
/// what cheat level each player gets, who made the AI, and anything else
/// relevant"). `who` is the maker and the AI ("CIVVIS LeapOfFaith", "Firaxis",
/// "Human Rowan"); a player whose level nothing says is `who` alone.
/// This replaces "8 Deity AI Firaxis" (2026-11-19).
pub fn player_name(level: Option<usize>, who: &str) -> String {
    match level {
        Some(level) => format!("{} {who}", level_name(level)),
        None => who.to_string(),
    }
}

/// A CIVVIS player's maker and AI, with the version of CIVVIS playing it:
/// `CIVVIS LeapOfFaith 20261224` (operator, 2026-12-24: "maybe we should version
/// civvis too", then "for the civ ai versioning, lets use 20261224 instead of
/// 26-12-24"). The version is the day its build was committed, `built` as
/// ISO-8601; a build nobody stamped has none, and is named without one.
pub fn civvis_name(who: &str, built: Option<&str>) -> String {
    match built.and_then(version_date) {
        Some(version) => format!("CIVVIS {who} {version}"),
        None => format!("CIVVIS {who}"),
    }
}

/// `2026-12-24T11:34:05Z` as a version: `20261224`, and `2027-01-05` as
/// `20270105`, so versions sort by day. `beta/elo_page.py` `version` writes the
/// same for the site.
pub fn version_date(at: &str) -> Option<String> {
    let mut parts = at
        .get(..10)?
        .split('-')
        .map(|part| part.parse::<u32>().ok());
    let (year, month, day) = (parts.next()??, parts.next()??, parts.next()??);
    Some(format!("{year:04}{month:02}{day:02}"))
}

/// The level a major seat plays at: the level of Civilization VI whose AI gets
/// the bonuses this seat gets. An AI on the game's own terms is at the game's
/// level, a seat dealt its own place on the scale of cheating is that many
/// steps over Prince (`Game::seat_cheat_levels`), and a seat that is handed
/// nothing, a person's or an exempt one, is at Prince, the level that hands
/// nobody anything. Below Prince the game helps the person instead of the AI,
/// which no level of an AI says, so a person there has none.
pub fn seat_level(game: &Game, pid: usize) -> Option<usize> {
    if !game.players.get(pid).is_some_and(|seat| seat.is_major()) {
        return None;
    }
    let level = |rung: &str| game.rules.difficulties.get(rung).map(|spec| spec.order + 1);
    let fair = level(PRINCE)?;
    if let Some(steps) = game.seat_cheat_level(pid) {
        if let Some(actual) = game.players[pid].observed_bonus_difficulty {
            return Some(actual);
        }
        return Some(fair + steps);
    }
    if game.is_handicap_exempt(pid) {
        return Some(fair);
    }
    let table = level(&game.difficulty)?;
    if game.is_human_seat(pid) {
        return (table >= fair).then_some(fair);
    }
    Some(table)
}

/// What a seat says when Civilization VI's own AI is playing it: every rival
/// of a mirrored game (operator, 2026-11-13: "for validation games, the
/// player should just be something like "Civ 6 Deity AI" or whatever the
/// level is"). `ai_player` is its whole name (`player_name`), at the level the
/// host reported: `difficulty` is that level's rung id. The site's tables name
/// the levels the same way (`beta/elo_page.py`).
/// Nothing of ours
/// plays the seat, so it carries no agent id and no rating: the published
/// rung ratings were measured on our stand-in for that AI, not on it.
///
/// `mod_label` is the AI mod the game says its computer players use, by its
/// label ("CIVVIS AI fix", "RHAI v5.222 Beta"), and takes the place of
/// "Firaxis". Operator 2026-12-22: "We can go up against 5 CIVVIS AIs (but
/// really it will be 6 CIVVIS AIs playing). this way I can watch the games".
pub fn civ6_ai_seat_json(difficulty: &str, mod_label: Option<&str>) -> Value {
    let rung = CIV6_RUNGS.iter().position(|(id, _)| *id == difficulty);
    let who = mod_label.unwrap_or("Firaxis");
    json!({
        "ai_username": who,
        "ai_player": player_name(rung.map(|at| at + 1), who),
        "ai_strat_label": match mod_label {
            Some(label) => format!("Civilization VI's AI, steered by {label}"),
            None => "Civilization VI's own AI".to_string(),
        },
    })
}

/// The roster agent the live decider is on `lane`: the deployment agent
/// contracted to that victory, or `jack` with no contract. Hot Seat
/// (`tools/hotseat_options.py` `AGENT_LANES`) and the ELO tables
/// (`beta/elo_page.py` `TWINS`) pair them the same way. A live Score seat is
/// nobody on the roster: it has the target but not RunUpTheScore's plan, Hot
/// Seat does not offer it, and the tables rate it as `jack`.
fn live_agent(lane: LiveLane) -> Option<&'static PlayerStrategy> {
    let target = match lane {
        LiveLane::Adaptive => None,
        LiveLane::Target(target) => Some(target),
    };
    ROSTER.iter().find(|row| {
        row.chassis == Chassis::Deployment
            && row.target == target
            && row.genes.is_empty()
            && matches!(row.plan, OwnPlan::Ordinary | OwnPlan::Conquest)
    })
}

/// What our own seat in a mirrored game says: the strategy the live decider
/// is actually playing (same instruction: "where we control the player ai
/// strategy, then we should list out the actual strategy being used"), under
/// the agent's own name. Until 2026-12-24 it was named by its victory, and the
/// operator could not tell who that was: "what "CIVVIS SCIENCE" is. is this
/// moonshotmaven? or different? not clear".
/// The live game adds rules to the agent's genes (`deploy/live-force-on.txt`),
/// so the seat borrows no rating.
/// `None` is a follower that has not said which lane the decider is on.
/// It plays from the person's seat, so its level is that seat's (`seat_level`).
pub fn live_seat_json(lane: Option<LiveLane>, level: Option<usize>, built: Option<&str>) -> Value {
    let victory = |target: VictoryTarget| {
        let id = target.as_str();
        format!("{}{}", id[..1].to_ascii_uppercase(), &id[1..])
    };
    let tilt = match lane {
        None => "Live agent".to_string(),
        Some(LiveLane::Adaptive) => "Live agent · whichever victory is open".to_string(),
        Some(LiveLane::Target(target)) => format!("Live agent · {} victory", victory(target)),
    };
    let who = match (lane, lane.and_then(live_agent)) {
        (_, Some(agent)) => agent.handle.to_string(),
        (Some(LiveLane::Target(target)), None) => victory(target),
        _ => "Advanced AI".to_string(),
    };
    json!({
        "ai_username": civvis_name(&who, None),
        "ai_player": player_name(level, &civvis_name(&who, built)),
        "ai_strat_label": tilt,
    })
}

/// The ledger key of a Civilization VI rung's rivals.
pub fn rung_key(rung: &str) -> String {
    format!("civ6:{rung}")
}

/// One entrant's published rating.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct Rating {
    pub elo: f64,
    /// Bootstrap standard deviation, in Elo.
    #[serde(default)]
    pub sd: f64,
    /// Rated tables it sat at.
    #[serde(default)]
    pub games: u32,
    #[serde(default)]
    pub wins: u32,
    /// `"lower"` when it has never lost a table and `"upper"` when it has
    /// never won one: the fit then only bounds the rating from one side.
    #[serde(default)]
    pub bound: String,
}

/// `data/strategy_elo.json` as `strategy_elo` writes it.
#[derive(Debug, Default, Deserialize)]
pub struct RatingFile {
    #[serde(default)]
    pub reference: String,
    #[serde(default)]
    pub tables: u32,
    /// Strategy ids and `civ6:<rung>` keys.
    #[serde(default)]
    pub ratings: BTreeMap<String, Rating>,
    /// Rung id to its Elo on the ladder a person is shown: the measured rung
    /// ratings after [`monotone_ladder`].
    #[serde(default)]
    pub ladder: BTreeMap<String, f64>,
}

/// The ratings this build shipped with. An unreadable file is no ratings, and
/// `the_published_ratings_parse` is what keeps one from shipping.
pub fn published() -> &'static RatingFile {
    static FILE: std::sync::OnceLock<RatingFile> = std::sync::OnceLock::new();
    FILE.get_or_init(|| {
        serde_json::from_str(include_str!("../data/strategy_elo.json")).unwrap_or_default()
    })
}

/// The Civilization VI rung whose rivals rate nearest `elo`, by display name.
pub fn nearest_rung(file: &RatingFile, elo: f64) -> Option<&'static str> {
    CIV6_RUNGS
        .iter()
        .filter_map(|(id, name)| Some(((file.ladder.get(*id)? - elo).abs(), *name)))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, name)| name)
}

/// The picker's rows: every agent with its handle, tilt and rating.
pub fn roster_json() -> Value {
    let file = published();
    json!(ROSTER
        .iter()
        .map(|row| {
            let rating = file.ratings.get(row.id);
            json!({
                "name": row.id,
                "username": row.handle,
                "label": format!("{} — {}", row.tilt, row.blurb),
                "tilt": row.tilt,
                "blurb": row.blurb,
                "by_name_only": row.by_name_only(),
                "elo": rating.map(|r| r.elo.round()),
                "elo_sd": rating.map(|r| r.sd.round()),
                "bound": rating.map(|r| r.bound.as_str()),
                "rated_tables": rating.map_or(0, |r| r.games),
                "civ6_level": rating.and_then(|r| nearest_rung(file, r.elo)),
                "provisional": rating.is_none_or(|r| r.games < PROVISIONAL_TABLES),
            })
        })
        .collect::<Vec<_>>())
}

/// Civilization VI's ladder on our scale, lowest rung first. A rung nothing
/// has measured yet carries a null Elo rather than a guess.
pub fn civ6_ladder_json() -> Value {
    let file = published();
    json!(CIV6_RUNGS
        .iter()
        .enumerate()
        .map(|(order, (id, name))| {
            let rating = file.ratings.get(&rung_key(id));
            json!({
                "id": id,
                "name": name,
                "level": order + 1,
                "elo": file.ladder.get(*id).map(|elo| elo.round()),
                "measured_elo": rating.map(|r| r.elo.round()),
                "elo_sd": rating.map(|r| r.sd.round()),
                "bound": rating.map(|r| r.bound.as_str()),
                "rated_tables": rating.map_or(0, |r| r.games),
            })
        })
        .collect::<Vec<_>>())
}

/// The measured rung ratings made non-decreasing up the ladder.
///
/// Each rung's handicap contains the one below it, so a higher rung cannot
/// truly be easier; when two measure the wrong way round, that is noise, and
/// showing it would tell a person King is harder than Emperor. Neighbours out
/// of order are pooled to their weighted mean (isotonic regression), with the
/// `pin` rung held where it is because it defines the scale. Rungs the
/// tables cannot tell apart therefore show the same Elo, which is the honest
/// reading of them.
pub fn monotone_ladder(elo: &[f64], weight: &[f64], pin: usize) -> Vec<f64> {
    // Blocks of (weighted sum, weight, rungs); a pinned block outweighs all.
    let mut blocks: Vec<(f64, f64, usize)> = Vec::new();
    for (index, value) in elo.iter().enumerate() {
        let w = if index == pin {
            1e12
        } else {
            weight[index].max(1.0)
        };
        blocks.push((value * w, w, 1));
        while blocks.len() > 1 {
            let (last, before) = (blocks[blocks.len() - 1], blocks[blocks.len() - 2]);
            if before.0 / before.1 <= last.0 / last.1 {
                break;
            }
            blocks.truncate(blocks.len() - 2);
            blocks.push((before.0 + last.0, before.1 + last.1, before.2 + last.2));
        }
    }
    blocks
        .iter()
        .flat_map(|(sum, w, rungs)| std::iter::repeat_n(sum / w, *rungs))
        .collect()
}

/// One finished table: the entrant in each major seat and the seat that won.
#[derive(Clone, Debug)]
pub struct Table {
    pub seats: Vec<usize>,
    pub winner: usize,
}

/// Fit every entrant's strength to who won each table, on the Elo scale
/// (unanchored: only differences mean anything).
///
/// The model is the one `elo::win_shares` already states: a seat wins its
/// table with probability proportional to `10^(elo / 400)`. That makes a
/// two-seat table the ordinary Elo expectation, and it lets a table hold the
/// same entrant in several seats, which is how a rung's three rivals are
/// rated as one thing. The fit is the maximum-likelihood one (Hunter's MM
/// iteration), so it does not depend on the order the games were played in,
/// which a running K-factor update would.
///
/// Each entrant also plays two imaginary head-to-head games against an
/// average player, one won and one lost. Without them an entrant that has
/// never won, or never lost, has no finite rating.
pub fn fit(entrants: usize, tables: &[Table]) -> Vec<f64> {
    fit_from(&[], &[], entrants, tables)
}

/// [`fit`] with the first entrants held where `known` has them: the tables
/// then place the others beside them and move none of the known. It is how a
/// strategy with an AI's bonuses joins the scale: the ratings without
/// bonuses stay what their own tables say.
///
/// `peers` has the group of each of the others, their step of bonuses, and a
/// group's rivals are the group below it and the one above; the known
/// entrants at these tables are the lowest. The two imaginary games of
/// [`fit`] are against an average player of the entrant's own group. Against
/// an average player of all, those of every step would pull on the few
/// tables that say how far the lowest step is from no bonuses: simulated at
/// 191 Elo a step, Deity's four steps then read 590 of their 764 from 240
/// tables a step, and 768 this way. Two groups running play two such games
/// as well, shared out among their members, so that a group that never lost
/// to the one below still has a finite rating.
pub fn fit_beside(known: &[f64], peers: &[usize], tables: &[Table]) -> Vec<f64> {
    let seated: BTreeSet<usize> = tables
        .iter()
        .flat_map(|table| table.seats.iter().copied())
        .collect();
    let mut steps: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (at, step) in peers.iter().enumerate() {
        steps.entry(*step).or_default().push(known.len() + at);
    }
    let lowest: Vec<usize> = (0..known.len())
        .filter(|entrant| seated.contains(entrant))
        .collect();
    let groups: Vec<Vec<usize>> = std::iter::once(lowest)
        .chain(steps.into_values())
        .filter(|group| !group.is_empty())
        .collect();
    fit_from(known, &groups, known.len() + peers.len(), tables)
}

/// The fit of [`fit`] and [`fit_beside`]. An entrant in none of the `groups`
/// plays its imaginary games against an average player of all.
fn fit_from(known: &[f64], groups: &[Vec<usize>], entrants: usize, tables: &[Table]) -> Vec<f64> {
    let mut wins = vec![1.0_f64; entrants];
    for table in tables {
        wins[table.seats[table.winner]] += 1.0;
    }
    let beside = |at: usize| {
        [at.checked_sub(1), Some(at + 1)]
            .into_iter()
            .flatten()
            .filter(|next| *next < groups.len())
    };
    for (at, group) in groups.iter().enumerate() {
        for entrant in group {
            wins[*entrant] += beside(at).count() as f64 / group.len() as f64;
        }
    }
    let mut strength = vec![1.0_f64; entrants];
    for (held, elo) in strength.iter_mut().zip(known) {
        *held = 10.0_f64.powf(elo / 400.0);
    }
    for _ in 0..5000 {
        let mut exposure: Vec<f64> = strength.iter().map(|s| 2.0 / (s + 1.0)).collect();
        // The strength at each group's mean Elo.
        let average: Vec<f64> = groups
            .iter()
            .map(|group| {
                let sum: f64 = group.iter().map(|entrant| strength[*entrant].ln()).sum();
                (sum / group.len() as f64).exp()
            })
            .collect();
        for (at, group) in groups.iter().enumerate() {
            for entrant in group {
                let against = |rival: usize| 2.0 / (strength[*entrant] + average[rival]);
                exposure[*entrant] =
                    against(at) + beside(at).map(against).sum::<f64>() / group.len() as f64;
            }
        }
        for table in tables {
            let total: f64 = table.seats.iter().map(|seat| strength[*seat]).sum();
            for seat in &table.seats {
                exposure[*seat] += 1.0 / total;
            }
        }
        let mut moved = 0.0_f64;
        for index in known.len()..entrants {
            let next = wins[index] / exposure[index];
            moved = moved.max((next / strength[index]).ln().abs());
            strength[index] = next;
        }
        if moved < 1e-10 {
            break;
        }
    }
    strength.iter().map(|s| 400.0 * s.log10()).collect()
}

/// The standard deviation of each entrant's Elo relative to `anchor`, from
/// refitting `rounds` resamples of the tables drawn with replacement.
pub fn bootstrap_sd(
    entrants: usize,
    tables: &[Table],
    anchor: usize,
    rounds: usize,
    seed: u64,
) -> Vec<f64> {
    if tables.is_empty() || rounds < 2 {
        return vec![0.0; entrants];
    }
    let mut rng = crate::rng::Rng::new(seed);
    let mut sum = vec![0.0_f64; entrants];
    let mut squares = vec![0.0_f64; entrants];
    for _ in 0..rounds {
        let sample: Vec<Table> = (0..tables.len())
            .map(|_| tables[rng.below(tables.len())].clone())
            .collect();
        let elo = fit(entrants, &sample);
        for index in 0..entrants {
            let relative = elo[index] - elo[anchor];
            sum[index] += relative;
            squares[index] += relative * relative;
        }
    }
    let n = rounds as f64;
    (0..entrants)
        .map(|index| {
            let mean = sum[index] / n;
            (squares[index] / n - mean * mean).max(0.0).sqrt()
        })
        .collect()
}

/// [`bootstrap_sd`] of the entrants [`fit_beside`] places, after the `known`
/// ones its `base` tables rate. Each round resamples both sets of tables and
/// fits the base again, so what is uncertain about the ratings that are held
/// is in the deviation too.
pub fn bootstrap_sd_beside(
    known: usize,
    base: &[Table],
    peers: &[usize],
    tables: &[Table],
    anchor: usize,
    rounds: usize,
    seed: u64,
) -> Vec<f64> {
    let entrants = known + peers.len();
    if tables.is_empty() || base.is_empty() || rounds < 2 {
        return vec![0.0; entrants];
    }
    let mut rng = crate::rng::Rng::new(seed);
    let mut again = |from: &[Table]| -> Vec<Table> {
        (0..from.len())
            .map(|_| from[rng.below(from.len())].clone())
            .collect()
    };
    let samples: Vec<Vec<f64>> = (0..rounds)
        .map(|_| {
            let held = fit(known, &again(base));
            let elo = fit_beside(&held, peers, &again(tables));
            elo.iter().map(|rating| rating - elo[anchor]).collect()
        })
        .collect();
    let n = rounds as f64;
    (0..entrants)
        .map(|index| {
            let mean = samples.iter().map(|sample| sample[index]).sum::<f64>() / n;
            let square = |sample: &Vec<f64>| (sample[index] - mean).powi(2);
            (samples.iter().map(square).sum::<f64>() / n).sqrt()
        })
        .collect()
}

/// Which side the tables place an entrant from, when only one: `"lower"` for
/// "at least", `"upper"` for "at most", `""` for both.
///
/// An entrant that never lost, or never won, is placed from one side. So is
/// every winner once the anchor never won (`anchor_won` is 0): no table says
/// how far above the anchor it stands, only that it is above, and what puts a
/// number on the distance is the fit's imaginary games (see [`fit`]).
pub fn bound(sat: u32, won: u32, anchor_won: u32) -> &'static str {
    if won == 0 {
        "upper"
    } else if won == sat || anchor_won == 0 {
        "lower"
    } else {
        ""
    }
}

/// Half-width of the 95% interval in bootstrap deviations: a rating's
/// margin of error is `MARGIN_Z * sd`.
pub const MARGIN_Z: f64 = 1.96;

/// The run labels a rating window keeps: the newest `keep` distinct labels in
/// log order, a run's place being its first table. Tables logged before runs
/// were labelled carry `""` and count as one run, the oldest. `keep == 0`
/// keeps every run.
pub fn kept_runs<'a>(labels: impl IntoIterator<Item = &'a str>, keep: usize) -> BTreeSet<String> {
    let mut order: Vec<&str> = Vec::new();
    for label in labels {
        if !order.contains(&label) {
            order.push(label);
        }
    }
    let skip = if keep == 0 {
        0
    } else {
        order.len().saturating_sub(keep)
    };
    order[skip..]
        .iter()
        .map(|label| label.to_string())
        .collect()
}

/// The indices one series (the pool, or one rung) plays so that a labelled
/// run adds `count` tables to it. They continue after the highest index the
/// series has logged, so every added table is a new deal and seed even once
/// older runs have left the window, and a killed run resumes rather than
/// adding twice. `logged` pairs each logged index with whether this run
/// played it.
pub fn added_indices(
    logged: impl IntoIterator<Item = (usize, bool)>,
    count: usize,
) -> std::ops::Range<usize> {
    let mut next = 0;
    let mut mine = 0;
    for (index, this_run) in logged {
        next = next.max(index + 1);
        if this_run {
            mine += 1;
        }
    }
    next..next + count.saturating_sub(mine)
}

/// The order a run plays its tables in, as (series, place in that series).
/// `counts` is how many tables each series (the pool, each rung) has to play.
/// Every series advances through its own share of the run together, so a run
/// that is cut short has measured a little of everything, however many
/// tables each series has and wherever its indices start.
pub fn interleaved(counts: &[usize]) -> Vec<(usize, usize)> {
    let mut order: Vec<(usize, usize)> = counts
        .iter()
        .enumerate()
        .flat_map(|(series, count)| (0..*count).map(move |place| (series, place)))
        .collect();
    // By (place + 1/2) / count, compared as cross products to stay exact.
    order.sort_by_shared(|a, b| {
        let left = (2 * a.1 + 1) * counts[b.0];
        let right = (2 * b.1 + 1) * counts[a.0];
        left.cmp(&right).then(a.0.cmp(&b.0))
    });
    order
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn a_window_keeps_the_newest_runs_in_log_order() {
        let labels = ["", "", "a", "a", "b", "a", "c"];
        let kept = |keep| kept_runs(labels.iter().copied(), keep);
        assert_eq!(kept(2), ["b", "c"].iter().map(|s| s.to_string()).collect());
        assert_eq!(
            kept(0).len(),
            4,
            "0 keeps every run, the unlabelled one too"
        );
        assert_eq!(kept(9).len(), 4);
        assert!(kept(3).contains("a") && !kept(3).contains(""));
    }

    #[test]
    fn a_run_cut_short_has_played_some_of_every_series() {
        // A pool of eight tables, two rungs of two, and a rung with none.
        let counts = [8, 2, 0, 2];
        let order = interleaved(&counts);
        assert_eq!(order.len(), 12);
        for (series, count) in counts.iter().enumerate() {
            let places: Vec<usize> = order
                .iter()
                .filter(|(at, _)| *at == series)
                .map(|(_, place)| *place)
                .collect();
            assert_eq!(places, (0..*count).collect::<Vec<_>>());
        }
        let played = |series: usize| order[..6].iter().filter(|(at, _)| *at == series).count();
        assert_eq!((played(0), played(1), played(3)), (4, 1, 1), "{order:?}");
    }

    #[test]
    fn an_added_run_continues_after_the_newest_index_and_resumes() {
        assert_eq!(added_indices([], 5), 0..5);
        // Older runs (some of them already out of the window) end at 41.
        assert_eq!(added_indices([(30, false), (41, false)], 5), 42..47);
        // Killed after two of its five tables: three more, after them.
        assert_eq!(
            added_indices([(41, false), (42, true), (43, true)], 5),
            44..47
        );
        // Already complete: nothing to play.
        assert_eq!(added_indices([(42, true), (43, true)], 2), 44..44);
    }

    /// No roster agent reads the whole board: every row as built, a row
    /// named with a target and gene switches on top, and a copy of either,
    /// whichever chassis it is on. A table can still turn one over.
    #[test]
    fn every_roster_agent_plans_through_fog() {
        for row in ROSTER {
            let mut agent = row.build();
            assert!(
                agent.uses_player_observation(),
                "{} plans on the whole board",
                row.handle
            );
            if let Some(copy) = agent.fork() {
                assert!(copy.uses_player_observation(), "{}'s copy", row.handle);
            }
            agent.set_fog_honest(false);
            assert!(
                !agent.uses_player_observation(),
                "{} cannot be turned over for a tool",
                row.handle
            );
        }
        for name in [
            "jack@science+no-city-limit",
            "siege!no-city-limit",
            "stock@culture",
        ] {
            let (agent, written) = build_named(name).unwrap();
            assert!(agent.uses_player_observation(), "{written}");
        }
    }

    #[test]
    fn every_roster_row_builds() {
        let mut ids = BTreeSet::new();
        let mut handles = BTreeSet::new();
        for row in ROSTER {
            assert!(ids.insert(row.id), "duplicate id {}", row.id);
            assert!(
                handles.insert(row.handle),
                "duplicate handle {}",
                row.handle
            );
            for tag in row.genes {
                assert!(crate::ai::gene(tag).is_some(), "{}: no gene {tag}", row.id);
            }
            let _ = row.build();
        }
        assert!(find(CIV6_REFERENCE).is_some());
    }

    #[test]
    fn the_watched_table_and_the_workshop_planner_play_the_same_opening() {
        let start = Game::new_with(crate::game::GameOptions::new(4, 32, 22, 812_905, 250, 0));
        let play = |agent: &mut dyn Ai| {
            let mut game = start.clone();
            let before = game.log.len();
            agent.take_turn(&mut game, 0);
            game.log.since(before).cloned().collect::<Vec<_>>()
        };
        for row in ROSTER {
            let mut table = row.build();
            let planner = planner_named(row.id);
            if matches!(row.chassis, Chassis::Basic | Chassis::Legacy) {
                assert!(planner.is_err(), "{}", row.id);
                continue;
            }
            let (mut workshop, id) = planner.unwrap();
            assert_eq!(id, row.id);
            assert_eq!(workshop.victory_target(), row.target, "{id}");
            assert!(workshop.uses_player_observation(), "{id}");
            let opening = play(table.as_mut());
            assert!(opening.len() > 1, "{id}");
            assert_eq!(opening, play(&mut workshop), "{id}");
        }
    }

    /// `!` switches a gene off as `+` switches one on, in the order written,
    /// and the name is written back the one way.
    #[test]
    fn a_gene_is_switched_off_with_a_bang_and_named_one_way() {
        let (_, written) =
            build_named("JackOfAllTrades!war-reinforcement+no-city-limit!war-reinforcement")
                .unwrap();
        assert_eq!(written, "jack!war-reinforcement+no-city-limit");
        let (_, written) = build_named("forward@science!no-city-limit").unwrap();
        assert_eq!(written, "forward@science!no-city-limit");
        let refused = |name: &str| build_named(name).err().unwrap_or_default();
        assert!(refused("jack+no-city-limit!no-city-limit").contains("both on and off"));
        assert!(refused("jack!no such gene").contains("gene"));
        assert!(refused("oldguard!war-reinforcement").contains("scripted"));
        assert!(genes_on("wheels").is_err());
        // The row's own gene is switched off by name like any other.
        assert!(genes_on("forward").unwrap().1.contains(&"no-city-limit"));
        assert!(!genes_on("forward!no-city-limit")
            .unwrap()
            .1
            .contains(&"no-city-limit"));
        // The deployment genome the live seat reports is on in jack, and the
        // stock agent carries production genes alone.
        let (_, jack) = genes_on("jack").unwrap();
        for tag in crate::ai::deployment_treatments() {
            assert!(jack.contains(&tag), "{tag}");
        }
        let (_, stock) = genes_on("stock").unwrap();
        assert!(!stock.is_empty());
        assert!(stock
            .iter()
            .all(|tag| crate::ai::gene(tag).is_some_and(|gene| gene.production())));
    }

    /// No deployment agent works to a fixed city count (operator,
    /// 2026-12-05: "we should not force most strats to cap at 10 cities"):
    /// each settles by the payback test, the Stock reference that pins the
    /// scale does not, and a name can still take the test off one agent.
    #[test]
    fn every_deployment_agent_settles_what_pays() {
        let deployment: Vec<&PlayerStrategy> = ROSTER
            .iter()
            .filter(|row| row.chassis == Chassis::Deployment)
            .collect();
        assert!(deployment.len() >= 6, "the deployment agents went missing");
        for row in deployment {
            let (ai, _) = planner_named(row.id).unwrap();
            assert!(ai.plays_no_city_limit(), "{} works to a city count", row.id);
            assert!(
                genes_on(row.id).unwrap().1.contains(&"no-city-limit"),
                "{}: the gene list must say what the agent plays",
                row.id
            );
            let (off, written) = planner_named(&format!("{}!no-city-limit", row.id)).unwrap();
            assert!(!off.plays_no_city_limit(), "{written}");
        }
        let (stock, _) = planner_named(CIV6_REFERENCE).unwrap();
        assert!(
            !stock.plays_no_city_limit(),
            "the reference agent pins the Elo scale and must not move"
        );
        assert!(!genes_on(CIV6_REFERENCE)
            .unwrap()
            .1
            .contains(&"no-city-limit"));
    }

    #[test]
    fn an_older_id_still_finds_its_agent() {
        assert_eq!(find("advanced").map(|row| row.id), Some("stock"));
        assert_eq!(find("basic").map(|row| row.id), Some("wheels"));
        assert_eq!(find("CultureShock").map(|row| row.id), Some("tourist"));
        assert!(find("nobody").is_none());
    }

    /// A watched table seats the strongest agents, each exactly once, and the
    /// seed decides who sits where and who has the last seat.
    #[test]
    fn a_table_seats_the_top_rated_agents_and_one_of_the_others() {
        let ranked = ranked();
        assert_eq!(ranked.len(), ROSTER.len());
        let file = published();
        let rated: Vec<f64> = ranked
            .iter()
            .filter_map(|row| file.ratings.get(row.id).map(|rating| rating.elo))
            .collect();
        assert!(
            rated.windows(2).all(|pair| pair[0] >= pair[1]),
            "strongest first: {rated:?}"
        );
        for seats in [4, 6] {
            let top: BTreeSet<&str> = distinct()[..seats - 1].iter().map(|row| row.id).collect();
            let others: BTreeSet<&str> = distinct()[seats - 1..]
                .iter()
                .filter(|row| row.chassis == Chassis::Deployment)
                .filter(|row| file.ratings.contains_key(row.id))
                .map(|row| row.id)
                .collect();
            let mut first_seats = BTreeSet::new();
            let mut last_seats = BTreeSet::new();
            for seed in 0..200_u64 {
                let dealt: Vec<&str> = table(seats, seed).iter().map(|row| row.id).collect();
                let seated: BTreeSet<&str> = dealt.iter().copied().collect();
                assert_eq!(seated.len(), seats, "seed {seed} seated one twice");
                assert!(seated.is_superset(&top), "seed {seed}: {dealt:?}");
                last_seats.extend(seated.difference(&top).copied());
                let again: Vec<&str> = table(seats, seed).iter().map(|row| row.id).collect();
                assert_eq!(dealt, again, "the same seed deals the same table");
                first_seats.insert(dealt[0]);
            }
            assert_eq!(last_seats, others, "every rated strategy sits down");
            assert!(
                first_seats.is_superset(&top),
                "every agent draws the first seat sometimes"
            );
        }
        // More seats than players: everybody sits before anybody sits twice.
        let crowded = table(distinct().len() + 2, 7);
        let players: BTreeSet<&str> = crowded.iter().map(|row| row.id).collect();
        assert_eq!(players.len(), distinct().len());
        assert!(table(0, 7).is_empty());
    }

    /// One player under two names holds one seat, and HammerTime is a player
    /// of its own: the genes of `jack`, and another plan.
    #[test]
    fn a_player_under_two_names_is_seated_once() {
        let row = |id: &str| find(id).unwrap();
        assert!(same_player(row("jack"), row("forward")));
        assert!(!same_player(row("jack"), row("foundry")));
        assert!(!same_player(row("jack"), row("moonshot")));
        assert!(!same_player(row("wheels"), row("oldguard")));
        let held: BTreeSet<&str> = distinct().iter().map(|row| row.id).collect();
        assert!(held.contains("jack") && held.contains("foundry"));
        assert!(!held.contains("forward"));
    }

    /// SiegeTheDay alone plans its wars around its pacts, on the deployment genome.
    #[test]
    fn only_siege_the_day_plans_its_wars_around_its_pacts() {
        for row in ROSTER {
            assert_eq!(
                row.plan == OwnPlan::Conquest,
                row.id == "siege",
                "{}",
                row.id
            );
        }
        assert!(planner_named("siege").unwrap().0.has_war_pact_plan());
        assert!(!planner_named("jack@domination")
            .unwrap()
            .0
            .has_war_pact_plan());
        assert_eq!(genes_on("siege").unwrap().1, genes_on("jack").unwrap().1);
    }

    /// RunUpTheScore plays for Score on a plan of its own, with the deployment
    /// genome as it is, and no watched table deals it, rated or not.
    #[test]
    fn an_agent_by_name_only_is_found_and_never_dealt() {
        let row = find("RunUpTheScore").unwrap();
        assert_eq!((row.id, row.target), ("tally", Some(VictoryTarget::Score)));
        assert_eq!(genes_on("tally").unwrap().1, genes_on("jack").unwrap().1);
        assert_eq!(row.plan, OwnPlan::Points);
        assert!(ROSTER
            .iter()
            .all(|other| other.id == "tally" || other.plan != OwnPlan::Points));
        for id in BY_NAME_ONLY {
            let row = find(id).expect("a roster row");
            assert_eq!(row.chassis, Chassis::Deployment);
            assert!(distinct().iter().all(|held| held.id != row.id));
            assert!(roster_json()
                .as_array()
                .unwrap()
                .iter()
                .any(|told| told["name"] == json!(id) && told["by_name_only"] == json!(true)));
        }
    }

    #[test]
    fn renamed_agents_keep_their_seats_and_ratings() {
        for (id, old, current) in [
            ("holy", "HolyRoller", "LeapOfFaith"),
            ("foundry", "ProdMaxxer", "HammerTime"),
            ("tourist", "TouristTrap", "CultureShock"),
            ("tally", "ScoreToSettle", "RunUpTheScore"),
            ("moonshot", "MoonshotMaven", "MoonshotFactory"),
        ] {
            let seat = seat_json(find(id).unwrap());
            assert_eq!(seat["ai_agent"], json!(id));
            assert_eq!(seat["ai_username"], json!(current));
            for handle in [old, current] {
                assert_eq!(seat_json(find(handle).unwrap()), seat);
            }
        }
    }

    #[test]
    fn a_seat_carries_its_agents_handle_and_published_rating() {
        let seat = seat_json(find("jack").expect("the flagship"));
        assert_eq!(seat["ai_username"], json!("JackOfAllTrades"));
        assert_eq!(seat["ai_agent"], json!("jack"));
        let published = published()
            .ratings
            .get("jack")
            .map(|r| r.elo.round() as i64);
        assert_eq!(seat["ai_elo"].as_i64(), published);
    }

    #[test]
    fn a_mirrored_rival_is_named_for_civilization_vis_own_ai() {
        let deity = civ6_ai_seat_json("deity", None);
        assert_eq!(deity["ai_player"], json!("Lv 8 (Deity) Firaxis"));
        assert_eq!(deity["ai_username"], json!("Firaxis"));
        assert_eq!(deity["ai_strat_label"], json!("Civilization VI's own AI"));
        // Nothing of ours is in the seat: no roster id and no rating.
        assert!(deity["ai_agent"].is_null());
        assert!(deity["ai_elo"].is_null());
        // The number is the level as Civ VI counts it: Settler 1, Deity 8.
        for (level, (id, name)) in (1..).zip(CIV6_RUNGS) {
            assert_eq!(
                civ6_ai_seat_json(id, None)["ai_player"],
                json!(format!("Lv {level} ({name}) Firaxis"))
            );
        }
        assert_eq!(
            civ6_ai_seat_json("settler", None)["ai_player"],
            json!("Lv 1 (Settler) Firaxis")
        );
        // A level the ladder does not hold still says whose AI it is.
        assert_eq!(civ6_ai_seat_json("", None)["ai_player"], json!("Firaxis"));
        // A mod takes the name's place: its seats are not the stock AI.
        let ours = civ6_ai_seat_json("prince", Some("CIVVIS AI fix"));
        assert_eq!(ours["ai_player"], json!("Lv 4 (Prince) CIVVIS AI fix"));
        let rhai = civ6_ai_seat_json("prince", Some("RHAI v5.222 Beta"));
        assert_eq!(rhai["ai_player"], json!("Lv 4 (Prince) RHAI v5.222 Beta"));
        assert_eq!(
            ours["ai_strat_label"],
            json!("Civilization VI's AI, steered by CIVVIS AI fix")
        );
    }

    #[test]
    fn our_mirrored_seat_names_the_agent_it_plays() {
        // Every id the live decider accepts names the roster agent it plays.
        for (id, handle) in [
            ("science", "CIVVIS MoonshotFactory"),
            ("culture", "CIVVIS CultureShock"),
            ("religious", "CIVVIS LeapOfFaith"),
            ("diplomatic", "CIVVIS SwingVote"),
            ("domination", "CIVVIS SiegeTheDay"),
            // The target alone: the live seat does not play the points plan.
            ("score", "CIVVIS Score"),
            ("civvis", "CIVVIS JackOfAllTrades"),
        ] {
            let lane = LiveLane::from_id(id).unwrap_or_else(|| panic!("{id} is a lane"));
            let seat = live_seat_json(Some(lane), Some(4), Some("2027-01-05T09:00:00Z"));
            assert_eq!(seat["ai_username"], json!(handle));
            assert_eq!(
                seat["ai_player"],
                json!(format!("Lv 4 (Prince) {handle} 20270105"))
            );
            assert!(seat["ai_elo"].is_null(), "the live genome is unrated");
        }
        assert_eq!(
            live_seat_json(LiveLane::from_id("diplomatic"), None, None)["ai_strat_label"],
            json!("Live agent · Diplomatic victory")
        );
        assert_eq!(LiveLane::from_id(""), None);
        assert_eq!(
            live_seat_json(None, None, None)["ai_player"],
            json!("CIVVIS Advanced AI")
        );
    }

    /// Operator, 2026-12-24: "so it is easily apparent what cheat level each
    /// player gets, who made the AI, and anything else relevant".
    #[test]
    fn a_player_is_named_by_its_level_its_maker_and_its_ai() {
        assert_eq!(
            player_name(Some(8), "CIVVIS LeapOfFaith"),
            "Lv 8 (Deity) CIVVIS LeapOfFaith"
        );
        assert_eq!(player_name(Some(6), "Firaxis"), "Lv 6 (Emperor) Firaxis");
        assert_eq!(player_name(None, "Firaxis"), "Firaxis");
        // CIVVIS's version is its build's day, always eight digits.
        assert_eq!(
            player_name(
                Some(8),
                &civvis_name("LeapOfFaith", Some("2026-12-24T11:34:05-08:00"))
            ),
            "Lv 8 (Deity) CIVVIS LeapOfFaith 20261224"
        );
        assert_eq!(version_date("2027-01-05"), Some("20270105".to_string()));
        assert_eq!(version_date("yesterday, noon"), None);
        assert_eq!(civvis_name("LeapOfFaith", None), "CIVVIS LeapOfFaith");
        // The two steps past Deity, which the game has no word for.
        assert_eq!(level_name(9), "Lv 9 (Deity+1)");
        assert_eq!(level_name(10), "Lv 10 (Deity+2)");
        // The rungs' own order is the level's number, less one.
        let rules = crate::rules::Rules::embedded();
        for (at, (id, name)) in CIV6_RUNGS.iter().enumerate() {
            assert_eq!(rules.difficulties[*id].order, at);
            assert_eq!(&rules.difficulties[*id].name, name);
        }
    }

    #[test]
    fn a_seats_level_is_the_level_whose_bonuses_it_gets() {
        use crate::game::GameOptions;
        let levels = |difficulty: &str, change: &dyn Fn(&mut GameOptions)| {
            let mut options = GameOptions::new(4, 32, 22, 812_905, 250, 0);
            options.difficulty = difficulty.to_string();
            change(&mut options);
            let game = Game::new_with(options);
            (0..4).map(|pid| seat_level(&game, pid)).collect::<Vec<_>>()
        };
        // An AI plays at the game's level, a person on Prince's terms.
        assert_eq!(levels("deity", &|_| ()), [Some(8); 4]);
        let person = |o: &mut GameOptions| o.human_seats = [0].into_iter().collect();
        assert_eq!(levels("deity", &person)[..2], [Some(4), Some(8)]);
        // Below Prince the game helps the person: no AI level says that.
        assert_eq!(levels("settler", &person)[..2], [None, Some(1)]);
        // A seat's own place on the scale of cheating is its level.
        let dealt = |o: &mut GameOptions| {
            o.seat_cheat_levels = [(0, 0), (1, 4), (2, 6)].into_iter().collect();
        };
        assert_eq!(
            levels("king", &dealt),
            [Some(4), Some(8), Some(10), Some(5)]
        );
        // A seat exempt from the game's level is handed nothing.
        let exempt = |o: &mut GameOptions| o.handicap_exempt = [1].into_iter().collect();
        assert_eq!(levels("deity", &exempt)[..2], [Some(8), Some(4)]);
    }

    #[test]
    fn the_published_ratings_parse() {
        let file: RatingFile = serde_json::from_str(include_str!("../data/strategy_elo.json"))
            .expect("data/strategy_elo.json parses");
        for key in file.ratings.keys() {
            let known = ROSTER.iter().any(|row| row.id == key)
                || CIV6_RUNGS.iter().any(|(id, _)| &rung_key(id) == key);
            assert!(known, "rating for an entrant nobody registered: {key}");
        }
        if let Some(prince) = file.ratings.get(&rung_key(PRINCE)) {
            assert!((prince.elo - PRINCE_ELO).abs() < 0.5);
        }
        // The ladder a person is shown climbs, and Prince is where it is pinned.
        let ladder: Vec<f64> = CIV6_RUNGS
            .iter()
            .filter_map(|(id, _)| file.ladder.get(*id).copied())
            .collect();
        assert!(ladder.is_empty() || ladder.len() == CIV6_RUNGS.len());
        assert!(
            ladder.windows(2).all(|pair| pair[0] <= pair[1]),
            "{ladder:?}"
        );
        if let Some(prince) = file.ladder.get(PRINCE) {
            assert!((prince - PRINCE_ELO).abs() < 0.5);
        }
    }

    /// The strategies rated with bonuses are the ones that play for a victory,
    /// without those that play only where they are asked for by name.
    #[test]
    fn the_strategies_rated_with_bonuses_are_the_lanes_and_sit_evenly() {
        let lanes: BTreeSet<&str> = ROSTER
            .iter()
            .filter(|row| {
                row.chassis == Chassis::Deployment
                    && row.genes.is_empty()
                    && matches!(row.plan, OwnPlan::Ordinary | OwnPlan::Conquest)
                    && !row.by_name_only()
            })
            .map(|row| row.id)
            .collect();
        assert_eq!(lanes, BTreeSet::from(RATED_WITH_BONUSES));
        for (players, tables) in [(2, 6), (4, 4), (6, 2)] {
            for step in BONUS_STEPS {
                let mut sat: BTreeMap<(&str, usize), usize> = BTreeMap::new();
                for index in 0..tables * 30 {
                    let hand = dealt_with_bonuses(9, step, index, players);
                    let apart: BTreeSet<&str> = hand.iter().map(|(id, _)| *id).collect();
                    assert_eq!(apart.len(), players, "one agent sits twice: {hand:?}");
                    for entrant in hand {
                        *sat.entry(entrant).or_default() += 1;
                    }
                }
                assert_eq!(sat.len(), 2 * RATED_WITH_BONUSES.len());
                assert!(sat
                    .keys()
                    .all(|(_, bonus)| [step, step - 1].contains(bonus)));
                for id in RATED_WITH_BONUSES {
                    assert_eq!(sat[&(id, step)], sat[&(id, step - 1)], "{id} at {players}");
                }
            }
        }
    }

    /// A fit beside another holds the known ratings to the last digit and
    /// puts the newcomers where one fit of everything would.
    #[test]
    fn a_fit_beside_another_moves_none_of_it() {
        let duel = |seats: [usize; 2], first: usize, second: usize| {
            let table = move |winner| Table {
                seats: seats.to_vec(),
                winner,
            };
            std::iter::repeat_n(table(0), first).chain(std::iter::repeat_n(table(1), second))
        };
        let base: Vec<Table> = duel([0, 1], 300, 100).collect();
        let known = fit(2, &base);
        // The newcomer wins three of four against the stronger of the two.
        let new: Vec<Table> = duel([2, 0], 300, 100).collect();
        let beside = fit_beside(&known, &[1], &new);
        for (held, was) in beside.iter().zip(&known) {
            assert!((held - was).abs() < 1e-9);
        }
        let step = 400.0 * 3.0_f64.log10();
        assert!((beside[2] - beside[0] - step).abs() < 5.0, "{beside:?}");
        let sd = bootstrap_sd_beside(2, &base, &[1], &new, 1, 100, 7);
        assert_eq!(sd[1], 0.0, "the anchor is where the scale is set");
        // The newcomer is known through the held one, so no better than it.
        assert!(sd[2] > sd[0] && sd[0] > 0.0, "{sd:?}");
    }

    /// Each step of bonuses is as far from the one below as its own tables
    /// say, however many steps are fitted above it, and a step that never
    /// lost to the one below is far above it and no further.
    #[test]
    fn a_step_of_bonuses_is_read_from_its_own_tables() {
        let known = [40.0, -40.0];
        // Two strategies at four steps, entrant `2 * step + strategy`: each
        // step beats the one below three times in four.
        let tables = |steps: usize, lost: usize| -> Vec<Table> {
            (1..=steps)
                .flat_map(|step| (0..80).map(move |game| (step, game)))
                .map(|(step, game)| Table {
                    seats: vec![2 * step + game % 2, 2 * (step - 1) + game / 2 % 2],
                    winner: usize::from(game / 4 % 4 < lost),
                })
                .collect()
        };
        let mean = |elo: &[f64], step: usize| (elo[2 * step] + elo[2 * step + 1]) / 2.0;
        let four = fit_beside(&known, &[1, 1, 2, 2, 3, 3, 4, 4], &tables(4, 1));
        let one = fit_beside(&known, &[1, 1], &tables(1, 1));
        let expected = 400.0 * 3.0_f64.log10();
        for step in 1..=4 {
            let gap = mean(&four, step) - mean(&four, step - 1);
            assert!((gap - expected).abs() < 15.0, "{step}: {gap}");
        }
        assert!((mean(&four, 1) - mean(&one, 1)).abs() < 15.0);
        let unbeaten = mean(&fit_beside(&known, &[1, 1], &tables(1, 0)), 1);
        assert!((500.0..1000.0).contains(&unbeaten), "{unbeaten}");
    }

    /// Two entrants, one winning three head-to-head games in four: the fit
    /// must put them the Elo distance apart that predicts three in four once
    /// the two imaginary games each are counted (4 wins to 2).
    #[test]
    fn a_head_to_head_record_fits_its_elo_expectation() {
        let mut tables = Vec::new();
        for game in 0..40 {
            tables.push(Table {
                seats: vec![0, 1],
                winner: usize::from(game % 4 == 3),
            });
        }
        let elo = fit(2, &tables);
        let expected = crate::elo::expected(elo[0], elo[1]);
        assert!((expected - 0.75).abs() < 0.03, "expected {expected}");
    }

    /// One challenger against three seats of the same rival, winning a
    /// quarter of the tables, is exactly as strong as that rival.
    #[test]
    fn three_seats_of_one_rival_are_rated_as_one_entrant() {
        let tables: Vec<Table> = (0..80)
            .map(|game| Table {
                seats: vec![0, 1, 1, 1],
                winner: game % 4,
            })
            .collect();
        let elo = fit(2, &tables);
        assert!((elo[0] - elo[1]).abs() < 15.0, "{elo:?}");
        let sd = bootstrap_sd(2, &tables, 1, 50, 7);
        assert_eq!(sd[1], 0.0);
        assert!(sd[0] > 0.0 && sd[0] < 200.0, "{sd:?}");
    }

    #[test]
    fn a_ladder_measured_out_of_order_is_pooled_around_the_pin() {
        // Two low rungs measured above the pinned one, and the top two the
        // wrong way round.
        let ladder = monotone_ladder(
            &[1100.0, 950.0, 1000.0, 1200.0, 1500.0, 1400.0],
            &[30.0, 30.0, 0.0, 30.0, 30.0, 30.0],
            2,
        );
        assert!(
            ladder.windows(2).all(|pair| pair[0] <= pair[1]),
            "{ladder:?}"
        );
        assert!((ladder[2] - 1000.0).abs() < 1e-6, "the pin does not move");
        assert!((ladder[0] - 1000.0).abs() < 1e-6 && (ladder[1] - 1000.0).abs() < 1e-6);
        assert_eq!(ladder[3], 1200.0);
        assert!((ladder[4] - 1450.0).abs() < 1e-6 && (ladder[5] - 1450.0).abs() < 1e-6);
    }

    /// The fit is neutral about a table's shape. A rival four times as
    /// strong as its challengers loses 1 table in 13 when three of it face
    /// one challenger, and wins 4 in 7 alone against three; the fit reads the
    /// same distance out of either, and out of both together. So when real
    /// tables of the two shapes rate a rung differently (`docs/ELO.md`), the
    /// games differ, not the arithmetic.
    #[test]
    fn a_rating_over_an_anchor_that_never_won_is_only_at_least() {
        assert_eq!(bound(100, 40, 3), "");
        assert_eq!(bound(100, 40, 0), "lower");
        assert_eq!(bound(100, 100, 3), "lower");
        assert_eq!(bound(100, 0, 3), "upper");
        assert_eq!(bound(100, 0, 0), "upper");
        assert_eq!(bound(0, 0, 3), "upper", "nothing played yet");
    }

    #[test]
    fn the_fit_reads_one_distance_from_either_shape_of_table() {
        let crowded: Vec<Table> = (0..260)
            .map(|game| Table {
                seats: vec![0, 1, 1, 1],
                winner: if game % 13 == 0 { 0 } else { 1 + game % 3 },
            })
            .collect();
        let alone: Vec<Table> = (0..210)
            .map(|game| Table {
                seats: vec![1, 0, 0, 0],
                winner: if game % 7 < 4 { 0 } else { 1 + game % 3 },
            })
            .collect();
        let both: Vec<Table> = crowded.iter().chain(&alone).cloned().collect();
        let truth = 400.0 * 4.0_f64.log10();
        for tables in [&crowded, &alone, &both] {
            let elo = fit(2, tables);
            assert!((elo[1] - elo[0] - truth).abs() < 12.0, "{elo:?}");
        }
        // Per table, the even one says more: the same games give the lone
        // shape the tighter rating.
        let spread = |tables: &[Table]| bootstrap_sd(2, &tables[..200], 0, 60, 11)[1];
        assert!(spread(&alone) < spread(&crowded));
    }

    #[test]
    fn a_round_of_hands_seats_every_agent_and_none_twice_at_a_table() {
        for seats in [3, 4] {
            let per_round = ROSTER.len().div_ceil(seats);
            for round in 0..6 {
                let mut sat: BTreeMap<&str, usize> = BTreeMap::new();
                for hand in 0..per_round {
                    let dealt = dealt(77, round * per_round + hand, seats);
                    assert_eq!(dealt.len(), seats);
                    let distinct: BTreeSet<&str> = dealt.iter().copied().collect();
                    assert_eq!(distinct.len(), seats, "{dealt:?}");
                    for id in dealt {
                        *sat.entry(id).or_default() += 1;
                    }
                }
                assert_eq!(sat.len(), ROSTER.len(), "every agent sits each round");
                assert!(sat.values().all(|count| (1..=2).contains(count)), "{sat:?}");
            }
        }
        assert_ne!(dealt(77, 0, 4), dealt(77, ROSTER.len(), 4), "rounds differ");
        assert_ne!(dealt(77, 0, 3), dealt(78, 0, 3), "series differ");
    }

    #[test]
    fn an_entrant_that_never_won_still_has_a_finite_rating() {
        let tables: Vec<Table> = (0..20)
            .map(|_| Table {
                seats: vec![0, 1],
                winner: 0,
            })
            .collect();
        let elo = fit(2, &tables);
        assert!(elo.iter().all(|value| value.is_finite()));
        assert!(elo[0] > elo[1] + 300.0);
    }

    /// What `genes_on` says a name plays is what the planner it seats has,
    /// read off the planner's own flags: a repair, a production gene and an
    /// opt-in, on each kind of chassis, left alone and switched each way.
    #[test]
    fn the_genes_a_name_lists_are_the_flags_its_planner_has() {
        let tags = [
            "war-reinforcement",
            "great-person-housing",
            "lane-space-race",
            "no-city-limit",
        ];
        let flags = |ai: &AdvancedAi| {
            [
                ai.war_reinforcement,
                ai.great_person_housing,
                ai.lane_space_race,
                ai.plays_no_city_limit(),
            ]
        };
        for base in ["jack", "moonshot", "forward", "stock"] {
            for tag in tags {
                for name in [
                    base.to_string(),
                    format!("{base}+{tag}"),
                    format!("{base}!{tag}"),
                ] {
                    let (ai, written) = planner_named(&name).unwrap();
                    let (said, on) = genes_on(&name).unwrap();
                    assert_eq!(said, written);
                    for (flag, set) in tags.into_iter().zip(flags(&ai)) {
                        assert_eq!(on.contains(&flag), set, "{name}: {flag}");
                    }
                }
            }
        }
    }
}
