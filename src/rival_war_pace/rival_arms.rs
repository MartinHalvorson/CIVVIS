//! ⭐ `--rival-mod rhai-5-live` (2026-12-26): the chairs hold the military
//! technologies live RHAI v5 holds, by the turn it holds them.
//!
//! **Why.** [`super::rival_army`] keeps a chair's army at the live strength,
//! and `Game::military_power` counts a unit's stronger rating: an Archer is
//! 25 toward it and fights at 15. The chairs play our deployment genome, which
//! studies by what a technology is worth to it, so at turn 50 a chair met the
//! live 651 with 25 land units of mean Combat strength 19, where the live
//! rivals' land units in our seat's sight stood at 28.5 (46 six-player Deity
//! games of 2026-12-16..24 against 192 simulated ones; 51.3 against 43.5 at
//! turn 100). Live, 89% of rivals hold Iron Working on turn 45, 88% Machinery
//! on turn 50 and 91% Apprenticeship on turn 60, and from turn 50 the units
//! that come for our cities are Men-at-Arms, Crossbowmen and Swordsmen. A city
//! falls to melee and ten points of strength are half as much damage again:
//! the first war before turn 60 cost our seat a city within ten turns in 13
//! live wars of 27 and 7 simulated ones of 126
//! (`python3 tools/rhai_war_cost.py --rows FILE`).
//!
//! **What it does.** For each technology of [`LIVE_ARMS`] a chair draws, once
//! a game, the turn it is due on, off the share of live rivals that hold it by
//! turn: so the chairs of many games hold it as the live rivals do, the early
//! ones and the late ones. A chair that lacks a technology studies toward it
//! from the turn its own Science needs to be there on time, the cheapest open
//! step first, and the technology due soonest first. What it studies
//! otherwise is its own.
//!
//! **What it is not.** It makes no Science: the chair pays for every step.
//! It trains nothing: [`super::rival_army`] does, with what the chair can
//! then build. The hook runs before [`super::rival_eras`], so a chair the era
//! clock names studies for the era that turn.

use crate::game::{Action, Game};
use crate::name::Name;

use super::roll;

/// What keeps this draw apart from the other draws of the same seed.
const DRAW: usize = 0xA2B5;

/// The turns the live shares were read on.
const MARKS: [u32; 11] = [30, 40, 45, 50, 60, 70, 80, 90, 100, 120, 150];

/// The turn before which no live rival held any of them.
const FIRST: u32 = 20;

/// The share of live RHAI v5 rivals at Deity that hold a technology on each of
/// [`MARKS`]: the rivals our seat had met in 46 six-player games of
/// 2026-12-16..24, 46 of them on turn 30, 82 on turn 50, 138 on turn 100 and
/// 98 on turn 150 (`tech_names` of the live state). A share never falls.
const LIVE_ARMS: [(&str, [f64; 11]); 14] = [
    ("bronze_working", [0.61, 0.93, 0.96, 0.98, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0]),
    ("iron_working", [0.15, 0.63, 0.89, 0.91, 0.99, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0]),
    ("horseback_riding", [0.41, 0.66, 0.69, 0.80, 0.95, 0.99, 1.0, 1.0, 1.0, 1.0, 1.0]),
    ("machinery", [0.02, 0.32, 0.66, 0.88, 0.99, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0]),
    ("apprenticeship", [0.09, 0.37, 0.46, 0.59, 0.91, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0]),
    ("military_engineering", [0.04, 0.04, 0.05, 0.10, 0.40, 0.81, 0.99, 1.0, 1.0, 1.0, 1.0]),
    ("military_tactics", [0.0, 0.0, 0.01, 0.04, 0.34, 0.68, 0.91, 0.94, 0.98, 0.99, 0.99]),
    ("stirrups", [0.0, 0.0, 0.03, 0.05, 0.30, 0.73, 0.96, 1.0, 1.0, 1.0, 1.0]),
    ("gunpowder", [0.0, 0.03, 0.04, 0.05, 0.09, 0.36, 0.69, 0.89, 0.97, 0.99, 1.0]),
    ("metal_casting", [0.0, 0.01, 0.03, 0.03, 0.04, 0.18, 0.42, 0.75, 0.92, 0.98, 1.0]),
    ("military_science", [0.0, 0.0, 0.0, 0.0, 0.0, 0.05, 0.18, 0.44, 0.66, 0.87, 0.99]),
    ("ballistics", [0.0, 0.0, 0.0, 0.0, 0.0, 0.01, 0.08, 0.28, 0.43, 0.69, 0.97]),
    ("replaceable_parts", [0.0, 0.0, 0.0, 0.0, 0.0, 0.03, 0.04, 0.07, 0.22, 0.56, 0.87]),
    // EXPERIMENT (`e`): Catapults. Last, so the other rows keep their draws.
    ("engineering", [0.26, 0.75, 0.92, 0.94, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0]),
];

/// EXPERIMENT ONLY: which parts of the change are on (`CIVVIS_EXP_ARMS`, letters).
pub fn exp(flag: char) -> bool {
    static ON: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    ON.get_or_init(|| std::env::var("CIVVIS_EXP_ARMS").unwrap_or_default())
        .contains(flag)
}

/// The turn a chair whose draw is `draw` (in `[0, 1)`) is due to hold a
/// technology with these live `shares`: the turn the share reaches the draw,
/// on a straight line between the marks. `None` for a draw over the last
/// share: such a rival had not got there by turn 150.
pub fn due(shares: &[f64; 11], draw: f64) -> Option<u32> {
    let (mut turn, mut share) = (FIRST, 0.0);
    for (&mark, &at_mark) in MARKS.iter().zip(shares) {
        if draw < at_mark {
            let along = (draw - share) / (at_mark - share);
            return Some(turn + (along * f64::from(mark - turn)).ceil() as u32);
        }
        (turn, share) = (mark, at_mark.max(share));
    }
    None
}

/// Whether a chair must start now on a way that costs `cost` Science to hold
/// its end on turn `due`, at `income` Science a turn.
fn must_start(turn: u32, due: u32, cost: f64, income: f64) -> bool {
    f64::from(turn) + cost / income >= f64::from(due)
}

/// What the cities of chair `pid` make in Science a turn, 1 at the least.
fn science(g: &Game, pid: usize) -> f64 {
    let made: f64 = g
        .player_city_ids(pid)
        .into_iter()
        .map(|city| g.city_yields(city).science)
        .sum();
    made.max(1.0)
}

/// The technologies chair `pid` lacks on the way to `goal`, `goal` among them.
fn missing(g: &Game, pid: usize, goal: Name) -> Vec<Name> {
    let mut lacking: Vec<Name> = Vec::new();
    let mut ahead = vec![goal];
    while let Some(tech) = ahead.pop() {
        if g.players[pid].techs.contains(&tech) || lacking.contains(&tech) {
            continue;
        }
        lacking.push(tech);
        if let Some(spec) = g.rules.techs.get(tech.as_str()) {
            ahead.extend(spec.requires.iter().map(|need| Name::new(need)));
        }
    }
    lacking
}

/// What chair `pid` studies for its army now: of the technologies it must
/// start on to hold them when due, the one due soonest, and on the way to it
/// the cheapest step it can study. `None` when nothing is pressing.
pub fn step(g: &Game, pid: usize, seed: u64) -> Option<Name> {
    let income = science(g, pid);
    let open = g.available_techs(pid);
    let mut pressing: Option<(u32, Name)> = None;
    for (index, (tech, shares)) in LIVE_ARMS.iter().enumerate() {
        let goal = Name::new(tech);
        if g.players[pid].techs.contains(&goal) || g.rules.techs.get(*tech).is_none() {
            continue;
        }
        if *tech == "engineering" && !exp('e') {
            continue;
        }
        let Some(due) = due(shares, roll(seed, index as u32, pid, DRAW)) else {
            continue;
        };
        if pressing.is_some_and(|(sooner, _)| sooner <= due) {
            continue;
        }
        let way = missing(g, pid, goal);
        let cost: f64 = way.iter().map(|tech| g.tech_cost(tech.as_str())).sum();
        if !must_start(g.turn, due, cost, income) {
            continue;
        }
        let first = way
            .into_iter()
            .filter(|tech| open.contains(tech))
            .map(|tech| (g.tech_cost(tech.as_str()), tech))
            .min_by(|a, b| {
                a.0.total_cmp(&b.0)
                    .then_with(|| a.1.as_str().cmp(b.1.as_str()))
            });
        if let Some((_, tech)) = first {
            pressing = Some((due, tech));
        }
    }
    pressing.map(|(_, tech)| tech)
}

/// EXPERIMENT (`g`): the chair is handed each technology of the table on the
/// turn it is due, with what it lacks on the way. How many it was handed.
pub fn grant_due(g: &mut Game, pid: usize, seed: u64) -> usize {
    let mut granted = 0;
    for (index, (tech, shares)) in LIVE_ARMS.iter().enumerate() {
        let goal = Name::new(tech);
        if g.players[pid].techs.contains(&goal) || g.rules.techs.get(*tech).is_none() {
            continue;
        }
        if *tech == "engineering" && !exp('e') {
            continue;
        }
        let Some(due) = due(shares, roll(seed, index as u32, pid, DRAW)) else {
            continue;
        };
        if g.turn < due {
            continue;
        }
        let mut way = missing(g, pid, goal);
        way.reverse();
        for tech in way {
            g.grant_free_technology(pid, tech);
            granted += 1;
        }
    }
    // EXPERIMENT (`z`): a chair handed a technology starts over on what it
    // was studying, which is what the hand-out costs it.
    if granted > 0 && exp('z') {
        g.players[pid].research_progress = 0.0;
    }
    granted
}

/// Put chair `pid` on the way to the military technology it is due to hold.
/// Whether what it studies changed. See the module.
pub fn keep(g: &mut Game, pid: usize, seed: u64) -> bool {
    let step = {
        // The step reads every city's yields: once is enough.
        let _memo = g.query_memo();
        step(g, pid, seed)
    };
    let Some(tech) = step else {
        return false;
    };
    if g.players[pid].research.as_deref() == Some(tech.as_str()) {
        return false;
    }
    g.apply(pid, &Action::Research { tech }).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two majors; seat 1 is the chair, on its turn.
    fn chair(turn: u32) -> Game {
        let mut g = Game::new_full(2, 40, 30, 44_800_300, 250, 0, false);
        g.difficulty = "deity".into();
        g.current = 1;
        g.turn = turn;
        g
    }

    fn shares(tech: &str) -> &'static [f64; 11] {
        &LIVE_ARMS
            .iter()
            .find(|(name, _)| *name == tech)
            .expect("fixture: a technology of the table")
            .1
    }

    fn index(tech: &str) -> u32 {
        LIVE_ARMS
            .iter()
            .position(|(name, _)| *name == tech)
            .expect("fixture: a technology of the table") as u32
    }

    /// A seed whose draw has chair 1 due to hold `tech` by `turn`, or after it.
    fn seed_where(tech: &str, by: u32, on_time: bool) -> u64 {
        (0..10_000)
            .find(|&seed| {
                let due = due(shares(tech), roll(seed, index(tech), 1, DRAW));
                due.is_some_and(|due| due <= by) == on_time
            })
            .expect("fixture: a seed of each kind")
    }

    #[test]
    fn every_technology_of_the_table_is_in_the_ruleset_and_its_shares_never_fall() {
        let g = chair(1);
        for (tech, shares) in LIVE_ARMS {
            assert!(g.rules.techs.get(tech).is_some(), "{tech}");
            assert!(shares.windows(2).all(|pair| pair[0] <= pair[1]), "{tech}");
        }
    }

    #[test]
    fn the_due_turn_is_where_the_live_share_reaches_the_draw() {
        let machinery = shares("machinery");
        // 2% hold it on turn 30, 32% on turn 40, 66% on turn 45.
        assert_eq!(due(machinery, 0.0), Some(FIRST));
        assert_eq!(due(machinery, 0.01), Some(25));
        assert_eq!(due(machinery, 0.18), Some(36));
        assert_eq!(due(machinery, 0.49), Some(43));
        assert_eq!(due(machinery, 0.9935), Some(64));
        // 13% of the live rivals had no Replaceable Parts on turn 150.
        assert_eq!(due(shares("replaceable_parts"), 0.90), None);
        assert_eq!(due(shares("replaceable_parts"), 0.50), Some(117));
    }

    #[test]
    fn the_chairs_of_many_games_are_due_as_the_live_rivals_hold_it() {
        for (tech, mark, live) in [("iron_working", 45, 0.89), ("machinery", 50, 0.88),
                                   ("apprenticeship", 60, 0.91), ("gunpowder", 80, 0.69)] {
            let held = (0..4_000)
                .filter(|&seed| {
                    due(shares(tech), roll(seed, index(tech), 1, DRAW))
                        .is_some_and(|due| due <= mark)
                })
                .count();
            let share = held as f64 / 4_000.0;
            assert!((share - live).abs() < 0.03, "{tech} by turn {mark}: {share}");
        }
    }

    #[test]
    fn a_chair_behind_studies_the_cheapest_open_step_toward_what_is_due() {
        let seed = seed_where("iron_working", 40, true);
        let mut g = chair(45);
        let before = g.players[1].techs.len();
        assert!(!g.players[1].techs.contains(&Name::new("iron_working")));
        let step = step(&g, 1, seed).expect("Iron Working is overdue");
        assert!(g.available_techs(1).contains(&step));
        assert!(keep(&mut g, 1, seed));
        assert_eq!(g.players[1].research.as_deref(), Some(step.as_str()));
        // The same turn again changes nothing.
        assert!(!keep(&mut g, 1, seed));
        assert_eq!(g.players[1].techs.len(), before, "it pays for every step");
    }

    #[test]
    fn a_chair_that_holds_everything_due_is_left_alone() {
        let mut g = chair(45);
        let seed = seed_where("iron_working", 40, true);
        for (tech, _) in LIVE_ARMS {
            for need in missing(&g, 1, Name::new(tech)) {
                g.players[1].techs.insert(need);
            }
        }
        g.players[1].research = None;
        assert_eq!(step(&g, 1, seed), None);
        assert!(!keep(&mut g, 1, seed));
        assert_eq!(g.players[1].research, None);
    }

    #[test]
    fn a_chair_starts_when_its_science_needs_the_turns_that_are_left() {
        // 120 Science at 10 a turn is twelve turns: due on turn 50, it starts on turn 38.
        assert!(!must_start(37, 50, 120.0, 10.0));
        assert!(must_start(38, 50, 120.0, 10.0));
        // Past its due turn it starts whatever the way costs.
        assert!(must_start(51, 50, 0.0, 10.0));
    }
}
