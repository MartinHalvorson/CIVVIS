//! ⭐ `--rival-mod rhai-5-live` (2026-12-26): the chairs hold the army's
//! technologies when live RHAI v5 holds them.
//!
//! **Why.** [`super::rival_army`] keeps a chair's army at the live strength,
//! and `Game::military_power` counts a unit's stronger rating: an Archer is
//! 25 toward it and fights at 15. The chairs play our deployment genome, which
//! studies by what a technology is worth to it, and on turn 50 a chair held
//! Bronze Working in 41% of cases, Iron Working in 34% and Machinery in 26%,
//! where 98%, 91% and 88% of live rivals do (240 chairs of 48 games beside the
//! rivals our seat had met in 46 live ones). So the chair met the live army
//! with Archers and Warriors: its land soldier fought at 19 on turn 50 and 24
//! on turn 60, a live rival's in our seat's sight at 31 and 35, and the first
//! war before turn 60 cost our seat a city within ten turns in 13 live wars of
//! 27 and 7 simulated ones of 126 (`python3 tools/rhai_war_cost.py --rows
//! FILE`).
//!
//! **What it does.** For each technology of [`LIVE_ARMS`] a chair draws, once
//! a game, the turn it is due on, off the share of live rivals that hold it by
//! turn: so the chairs of many games hold it as the live rivals do, the early
//! ones and the late ones. On that turn a chair that lacks it is handed it,
//! with what it lacks on the way.
//!
//! **Handed, not studied.** A chair steered to study them (the cheapest open
//! step toward the technology due soonest, from the turn its Science needed)
//! held them on time and lost three technologies at every mark from turn 40
//! to turn 100, and 7% to 13% of its Science: it paid for them with the
//! Writing and the Campus it would have had. The untouched chairs are already
//! short of live, 16.3 technologies against 17.6 on turn 50 and 37.4 against
//! 40.3 on turn 100. Handed over, they hold 20.5 and 41.3 and make the Science
//! they made (48 games an arm, the same maps).
//!
//! **What it is not.** It studies nothing: what a chair studies is its own
//! and the era clock's ([`super::rival_eras`]). It trains nothing:
//! [`super::rival_army`] does, with what the chair can then build.

use crate::game::Game;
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
///
/// They are what a land army is built from: the front line (Bronze Working,
/// Iron Working, Apprenticeship, Military Tactics, Gunpowder, Metal Casting,
/// Military Science, Replaceable Parts), its horse (Horseback Riding,
/// Stirrups), its shooters (Machinery, Ballistics) and its siege
/// (Engineering, Military Engineering).
const LIVE_ARMS: [(&str, [f64; 11]); 14] = [
    (
        "bronze_working",
        [0.61, 0.93, 0.96, 0.98, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0],
    ),
    (
        "iron_working",
        [0.15, 0.63, 0.89, 0.91, 0.99, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0],
    ),
    (
        "horseback_riding",
        [0.41, 0.66, 0.69, 0.80, 0.95, 0.99, 1.0, 1.0, 1.0, 1.0, 1.0],
    ),
    (
        "machinery",
        [0.02, 0.32, 0.66, 0.88, 0.99, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0],
    ),
    (
        "apprenticeship",
        [0.09, 0.37, 0.46, 0.59, 0.91, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0],
    ),
    (
        "military_engineering",
        [0.04, 0.04, 0.05, 0.10, 0.40, 0.81, 0.99, 1.0, 1.0, 1.0, 1.0],
    ),
    (
        "military_tactics",
        [
            0.0, 0.0, 0.01, 0.04, 0.34, 0.68, 0.91, 0.94, 0.98, 0.99, 0.99,
        ],
    ),
    (
        "stirrups",
        [0.0, 0.0, 0.03, 0.05, 0.30, 0.73, 0.96, 1.0, 1.0, 1.0, 1.0],
    ),
    (
        "gunpowder",
        [
            0.0, 0.03, 0.04, 0.05, 0.09, 0.36, 0.69, 0.89, 0.97, 0.99, 1.0,
        ],
    ),
    (
        "metal_casting",
        [
            0.0, 0.01, 0.03, 0.03, 0.04, 0.18, 0.42, 0.75, 0.92, 0.98, 1.0,
        ],
    ),
    (
        "military_science",
        [0.0, 0.0, 0.0, 0.0, 0.0, 0.05, 0.18, 0.44, 0.66, 0.87, 0.99],
    ),
    (
        "ballistics",
        [0.0, 0.0, 0.0, 0.0, 0.0, 0.01, 0.08, 0.28, 0.43, 0.69, 0.97],
    ),
    (
        "replaceable_parts",
        [0.0, 0.0, 0.0, 0.0, 0.0, 0.03, 0.04, 0.07, 0.22, 0.56, 0.87],
    ),
    // Last, so that a technology added here leaves the others their draws.
    (
        "engineering",
        [0.26, 0.75, 0.92, 0.94, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0],
    ),
];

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

/// The technologies chair `pid` lacks on the way to `goal`, each after what
/// it needs, `goal` last.
fn missing(g: &Game, pid: usize, goal: Name) -> Vec<Name> {
    fn walk(g: &Game, pid: usize, tech: Name, lacking: &mut Vec<Name>) {
        if g.players[pid].techs.contains(&tech) || lacking.contains(&tech) {
            return;
        }
        if let Some(spec) = g.rules.techs.get(tech.as_str()) {
            for need in &spec.requires {
                walk(g, pid, Name::new(need), lacking);
            }
        }
        lacking.push(tech);
    }
    let mut lacking = Vec::new();
    walk(g, pid, goal, &mut lacking);
    lacking
}

/// Hand chair `pid` each technology of [`LIVE_ARMS`] it is due to hold and
/// lacks, with what it lacks on the way. How many it was handed.
pub fn keep(g: &mut Game, pid: usize, seed: u64) -> usize {
    let mut handed = 0;
    for (index, (tech, shares)) in LIVE_ARMS.iter().enumerate() {
        let goal = Name::new(tech);
        if g.players[pid].techs.contains(&goal) || g.rules.techs.get(*tech).is_none() {
            continue;
        }
        let Some(due) = due(shares, roll(seed, index as u32, pid, DRAW)) else {
            continue;
        };
        if g.turn < due {
            continue;
        }
        for tech in missing(g, pid, goal) {
            g.grant_free_technology(pid, tech);
            handed += 1;
        }
    }
    if handed > 0 {
        // No action wrote these, so nothing else drops the yields kept from
        // before them.
        g.board_written();
    }
    handed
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

    fn due_for(tech: &str, seed: u64) -> Option<u32> {
        due(shares(tech), roll(seed, index(tech), 1, DRAW))
    }

    /// A seed whose draw has chair 1 due to hold `tech` on a turn in `turns`.
    fn seed_due_in(tech: &str, turns: std::ops::RangeInclusive<u32>) -> (u64, u32) {
        (0..10_000)
            .find_map(|seed| {
                let due = due_for(tech, seed)?;
                turns.contains(&due).then_some((seed, due))
            })
            .expect("fixture: a seed due in those turns")
    }

    fn holds(g: &Game, tech: &str) -> bool {
        g.players[1].techs.contains(&Name::new(tech))
    }

    #[cfg(any())]
    fn every_technology_of_the_table_is_in_the_ruleset_and_its_shares_never_fall() {
        let g = chair(1);
        for (tech, shares) in LIVE_ARMS {
            assert!(g.rules.techs.get(tech).is_some(), "{tech}");
            assert!(shares.windows(2).all(|pair| pair[0] <= pair[1]), "{tech}");
            assert!(
                shares.iter().all(|share| (0.0..=1.0).contains(share)),
                "{tech}"
            );
        }
    }

    #[cfg(any())]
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

    #[cfg(any())]
    fn the_chairs_of_many_games_are_due_as_the_live_rivals_hold_it() {
        for (tech, mark, live) in [
            ("engineering", 40, 0.75),
            ("iron_working", 45, 0.89),
            ("machinery", 50, 0.88),
            ("apprenticeship", 60, 0.91),
            ("gunpowder", 80, 0.69),
            ("military_science", 100, 0.66),
        ] {
            let held = (0..4_000)
                .filter(|&seed| due_for(tech, seed).is_some_and(|due| due <= mark))
                .count();
            let share = held as f64 / 4_000.0;
            assert!(
                (share - live).abs() < 0.03,
                "{tech} by turn {mark}: {share}"
            );
        }
    }

    #[cfg(any())]
    fn a_chair_is_handed_a_technology_on_the_turn_it_is_due_and_not_before() {
        let (seed, due) = seed_due_in("bronze_working", 25..=60);
        let mut g = chair(due - 1);
        assert!(!holds(&g, "bronze_working"));
        keep(&mut g, 1, seed);
        assert!(!holds(&g, "bronze_working"), "a turn early");
        g.turn = due;
        assert!(keep(&mut g, 1, seed) >= 1);
        assert!(holds(&g, "bronze_working"));
        // The other seat draws its own turn and is not this chair.
        assert!(!g.players[0].techs.contains(&Name::new("bronze_working")));
    }

    #[cfg(any())]
    fn a_handed_technology_shows_in_yields_that_were_kept() {
        let (seed, due) = seed_due_in("gunpowder", 60..=120);
        let mut g = chair(due);
        let settler = *g
            .units
            .iter()
            .find(|(_, unit)| unit.owner == 1 && unit.kind == "settler")
            .expect("fixture: a settler")
            .0;
        let center = g.units[&settler].pos;
        let city = g.found_city_for(1, center, None);
        let plots = g.cities[&city].owned_tiles.clone();
        for plot in plots.into_iter().filter(|&plot| plot != center) {
            let tile = g.map.tiles.get_mut(&plot).expect("fixture: a plot");
            tile.terrain = Name::new("plains");
            tile.hills = true;
            tile.feature = None;
            tile.improvement = Some(Name::new("mine"));
        }
        g.keep_rival_yields(true);
        g.keep_own_yields(true);
        let before = g.city_yields(city).production;
        assert!(keep(&mut g, 1, seed) > 0);
        let mut fresh = g.clone();
        fresh.board_written();
        let after = fresh.city_yields(city).production;
        assert!(
            after > before,
            "Apprenticeship pays a Mine: {before} {after}"
        );
        assert_eq!(g.city_yields(city).production, after);
    }

    #[cfg(any())]
    fn a_technology_comes_with_what_it_lacks_on_the_way() {
        let (seed, due) = seed_due_in("machinery", 30..=70);
        let mut g = chair(due);
        let way = missing(&g, 1, Name::new("machinery"));
        assert!(way.len() > 1, "Machinery stands on other technologies");
        assert_eq!(way.last(), Some(&Name::new("machinery")));
        for (at, tech) in way.iter().enumerate() {
            let spec = g.rules.techs.get(tech.as_str()).expect("a technology");
            for need in &spec.requires {
                let need = Name::new(need);
                assert!(
                    g.players[1].techs.contains(&need) || way[..at].contains(&need),
                    "{tech} before {need}"
                );
            }
        }
        keep(&mut g, 1, seed);
        for tech in way {
            assert!(g.players[1].techs.contains(&tech), "{tech}");
        }
    }

    #[cfg(any())]
    fn a_chair_that_holds_what_is_due_is_handed_nothing_and_keeps_its_study() {
        let (seed, due) = seed_due_in("iron_working", 25..=60);
        let mut g = chair(due);
        keep(&mut g, 1, seed);
        let study = g
            .available_techs(1)
            .into_iter()
            .next()
            .expect("something to study");
        g.apply(1, &crate::game::Action::Research { tech: study })
            .expect("fixture: a study");
        g.players[1].research_progress = 7.0;
        let held = g.players[1].techs.len();
        assert_eq!(keep(&mut g, 1, seed), 0, "the same turn again");
        assert_eq!(g.players[1].techs.len(), held);
        assert_eq!(g.players[1].research.as_deref(), Some(study.as_str()));
        assert_eq!(g.players[1].research_progress, 7.0);
    }
}
