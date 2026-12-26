//! ⭐ `--rival-mod rhai-5-live` (2026-12-26): the rival chairs reach each era
//! when live RHAI v5 does, so the world's eras turn on the live clock.
//!
//! **Why.** The world's era advances ten turns after three of the six players
//! hold a technology or civic of the next one, and no sooner than twenty turns
//! after the last countdown began. The live ledger agrees with that count: in
//! every era that came on time our seat could not rule out three players, and
//! in every late one it saw two at most the turn before the countdown. Live,
//! the eras come on time: Medieval on turn 51 in 42 games of 45, Renaissance
//! on 71 in 40 of 40, Industrial on 91 in 22 of 34, Modern on 111 in 31 of 31.
//! RHAI goes deep: on turn 41, when the countdown to the Medieval era may
//! begin, 78% of the rivals our seat had met held Feudalism, Machinery or
//! Apprenticeship, and on turn 61 93% held Printing. The chairs play our
//! deployment genome, which researches by what a technology is worth to it. Of
//! them 39% held a Medieval technology or civic on turn 41 and 50% a
//! Renaissance one on turn 61, so the simulated eras ran three or four turns
//! late from the Medieval era on (54, 74, 95, 115 at the median), and with
//! them the World Congress and the vote for a Diplomatic Victory.
//! `python3 tools/rhai_rival_size.py --rows FILE` prints both clocks.
//!
//! **What it does.** The next era is the one whose countdown has not begun.
//! Each chair draws once for it, with the share of live rivals that held a
//! technology or civic of that era on the first turn its countdown may begin
//! ([`live_share`]). A chair the draw names, and that holds nothing of the era
//! yet, researches the cheapest way to a technology of it. Then its research
//! is its own again.
//!
//! **What it is not.** It makes no Science: the chair pays for every
//! technology on the way. A chair the draw does not name is left to its own
//! order, and so is every chair's civic.
use crate::game::{Action, Game};
use crate::name::Name;

use super::roll;

/// What keeps this draw apart from the war draws of the same seed.
const DRAW: usize = 0xE7A;

/// The share of live RHAI v5 rivals at Deity that held a technology or civic
/// of era `era` (2 is Medieval) on turn `20 * era + 1`, the first turn the
/// countdown to it may begin: the rivals our seat had met in 46 six-player
/// games of 2026-12-16 to 12-24 (69 rivals on turn 41, 138 on turn 101, 49 on
/// turn 161). `None` for the Classical era, which every game reaches on time,
/// and past the last era the ledger has games for.
pub fn live_share(era: usize) -> Option<f64> {
    match era {
        2 => Some(0.78),
        3 => Some(0.97),
        4 => Some(0.57),
        5 => Some(0.71),
        6 => Some(0.67),
        7 => Some(0.76),
        8 => Some(0.57),
        _ => None,
    }
}

/// The era whose countdown has not begun: the one after the world's, or the
/// one after that while a countdown runs.
pub fn next_era(g: &Game) -> usize {
    g.world_era + 1 + usize::from(g.world_era_countdown_end.is_some())
}

/// Whether chair `pid` holds a technology or civic of `era` or a later one.
pub fn holds(g: &Game, pid: usize, era: usize) -> bool {
    let player = &g.players[pid];
    let tech = |name: &Name| {
        g.rules
            .techs
            .get(name.as_str())
            .is_some_and(|spec| spec.era >= era)
    };
    let civic = |name: &Name| {
        g.rules
            .civics
            .get(name.as_str())
            .is_some_and(|spec| spec.era >= era)
    };
    player.techs.iter().any(tech) || player.civics.iter().any(civic)
}

/// Whether the draw names chair `pid` for `era`: the same answer on every turn
/// of a game.
pub fn drawn(seed: u64, pid: usize, era: usize) -> bool {
    live_share(era).is_some_and(|share| roll(seed, era as u32, pid, DRAW) < share)
}

/// The technologies chair `pid` lacks on the way to `goal`, `goal` among them.
fn missing(g: &Game, pid: usize, goal: Name) -> Vec<Name> {
    let known = &g.players[pid].techs;
    let mut lacking: Vec<Name> = Vec::new();
    let mut ahead = vec![goal];
    while let Some(node) = ahead.pop() {
        if known.contains(&node) || lacking.contains(&node) {
            continue;
        }
        lacking.push(node);
        if let Some(spec) = g.rules.techs.get(node.as_str()) {
            ahead.extend(spec.requires.iter().map(|need| Name::new(need)));
        }
    }
    lacking
}

/// The technology chair `pid` can research now on the cheapest way to a
/// technology of `era`: the way that costs the least Science in all, and on it
/// the cheapest open step. Names break ties.
pub fn step_toward(g: &Game, pid: usize, era: usize) -> Option<Name> {
    let cost = |way: &[Name]| -> f64 { way.iter().map(|node| g.tech_cost(node.as_str())).sum() };
    let mut ways: Vec<(f64, Name, Vec<Name>)> = g
        .rules
        .techs
        .iter()
        .filter(|(_, spec)| spec.era == era && !spec.repeatable)
        .map(|(goal, _)| {
            let way = missing(g, pid, *goal);
            (cost(&way), *goal, way)
        })
        .collect();
    ways.sort_by(|a, b| {
        a.0.total_cmp(&b.0)
            .then_with(|| a.1.as_str().cmp(b.1.as_str()))
    });
    let (_, _, way) = ways.into_iter().next()?;
    let open = g.available_techs(pid);
    way.into_iter()
        .filter(|node| open.contains(node))
        .map(|node| (g.tech_cost(node.as_str()), node))
        .min_by(|a, b| {
            a.0.total_cmp(&b.0)
                .then_with(|| a.1.as_str().cmp(b.1.as_str()))
        })
        .map(|(_, node)| node)
}

/// Put chair `pid` on the way to the next era when the draw names it and it
/// holds nothing of that era. Whether its research changed. See the module.
pub fn keep(g: &mut Game, pid: usize, seed: u64) -> bool {
    let era = next_era(g);
    if !drawn(seed, pid, era) || holds(g, pid, era) {
        return false;
    }
    let Some(tech) = step_toward(g, pid, era) else {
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

    /// Two majors; seat 1 is the chair, on its turn, in a Classical world.
    fn chair() -> Game {
        let mut g = Game::new_full(2, 40, 30, 44_800_200, 250, 0, false);
        g.difficulty = "deity".into();
        g.current = 1;
        g.world_era = 1;
        g.world_era_countdown_end = None;
        g
    }

    /// A seed whose draw for `era` names seat 1, or does not.
    fn seed_where(named: bool, era: usize) -> u64 {
        (0..10_000)
            .find(|&seed| drawn(seed, 1, era) == named)
            .expect("fixture: a seed of each kind")
    }

    #[test]
    fn the_next_era_is_the_one_whose_countdown_has_not_begun() {
        let mut g = chair();
        assert_eq!(next_era(&g), 2, "Medieval, in a Classical world");
        g.world_era_countdown_end = Some(g.turn + 10);
        assert_eq!(next_era(&g), 3, "the Medieval countdown runs: Renaissance");
    }

    #[test]
    fn the_shares_are_the_live_ones() {
        assert_eq!(
            live_share(1),
            None,
            "every game reaches the Classical era on time"
        );
        assert_eq!(live_share(2), Some(0.78));
        assert_eq!(live_share(3), Some(0.97));
        assert_eq!(live_share(9), None);
        assert!(!drawn(7, 1, 1));
        // The draw is one answer for the whole era, and near its share over many chairs.
        assert_eq!(drawn(7, 1, 4), drawn(7, 1, 4));
        let named = (0..2_000).filter(|&seed| drawn(seed, 1, 4)).count();
        assert!(
            (1_040..=1_240).contains(&named),
            "{named} of 2000 at a share of 57%"
        );
    }

    #[test]
    fn a_named_chair_researches_its_way_into_the_next_era() {
        let mut g = chair();
        let seed = seed_where(true, 2);
        assert!(!holds(&g, 1, 2));
        let mut learned = Vec::new();
        for _ in 0..40 {
            if holds(&g, 1, 2) {
                break;
            }
            assert!(keep(&mut g, 1, seed), "it has a step to take");
            let step = Name::new(
                g.players[1]
                    .research
                    .as_deref()
                    .expect("a technology under way"),
            );
            assert!(g.rules.techs[step.as_str()].era <= 2);
            assert!(!keep(&mut g, 1, seed), "the step under way stays");
            // The technology lands.
            g.players[1].research = None;
            g.players[1].research_progress = 0.0;
            g.players[1].techs.insert(step);
            learned.push(step);
        }
        assert!(holds(&g, 1, 2), "{learned:?}");
        let last = learned.last().expect("it learned something");
        assert_eq!(g.rules.techs[last.as_str()].era, 2);
        assert!(
            learned.len() <= 12,
            "the cheapest way is a short one: {learned:?}"
        );
        assert!(
            !keep(&mut g, 1, seed),
            "in the era, its research is its own"
        );
        assert_eq!(g.players[1].research, None);
    }

    #[test]
    fn a_chair_the_draw_passes_over_is_left_alone() {
        let mut g = chair();
        let seed = seed_where(false, 2);
        assert!(!keep(&mut g, 1, seed));
        assert_eq!(g.players[1].research, None);
    }

    #[test]
    fn a_civic_of_the_era_counts() {
        let mut g = chair();
        let seed = seed_where(true, 2);
        g.players[1].civics.insert(crate::name!("feudalism"));
        assert!(holds(&g, 1, 2));
        assert!(!holds(&g, 1, 3));
        assert!(!keep(&mut g, 1, seed));
        assert_eq!(g.players[1].research, None);
    }

    #[test]
    fn a_running_countdown_points_the_chair_at_the_era_after() {
        let mut g = chair();
        g.world_era_countdown_end = Some(g.turn + 10);
        let seed = seed_where(true, 3);
        assert!(keep(&mut g, 1, seed));
        let step = g.players[1]
            .research
            .clone()
            .expect("a technology under way");
        let way = missing(&g, 1, Name::new(&step));
        assert_eq!(way.len(), 1, "an open step");
    }
}
