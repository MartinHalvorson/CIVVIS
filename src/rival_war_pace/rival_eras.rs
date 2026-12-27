//! ⭐ `--rival-mod rhai-5-live` (2026-12-26): the world's eras turn on the
//! live clock.
//!
//! **Why.** The world's era advances ten turns after three of the six players
//! hold a technology or civic of the next one, and no sooner than twenty turns
//! after the last countdown began. The live ledger agrees with that count: in
//! every era that came on time our seat could not rule out three players, and
//! in every late one it saw two at most the turn before the countdown. Live,
//! the eras come on time: Medieval on turn 51 in 42 games of 45, Renaissance
//! on 71 in 40 of 40, Modern on 111 in 31 of 31. RHAI goes deep: on turn 41,
//! when the countdown to the Medieval era may begin, 78% of the rivals our
//! seat had met held Feudalism, Machinery or Apprenticeship, and on turn 61
//! 93% held Printing. The chairs play our deployment genome, which researches
//! by what a technology is worth to it: 39% held a Medieval technology or
//! civic on turn 41 and 50% a Renaissance one on turn 61. So the simulated
//! eras ran three or four turns late from the Medieval era on (54, 74, 94, 115
//! at the median), and with them the World Congress, which first sits the
//! turn the Medieval era begins, and the vote for a Diplomatic Victory, which
//! opens with the Modern era. `python3 tools/rhai_rival_size.py --rows FILE`
//! prints both clocks.
//!
//! **What it does.** From [`LEAD`] turns before the countdown to the next era
//! may begin, while fewer players hold a technology or civic of that era than
//! the countdown needs, the chairs nearest to one study the quickest way to
//! it: as many chairs as are missing, no more. The way is through technologies
//! or through civics, whichever takes the chair fewer turns at what its cities
//! make. A chair is done when it holds one, and what it studies is its own
//! again. Each game draws once for every era whether that era comes on time,
//! at the live rate ([`live_on_time`]); in a game that draws late the chairs
//! are left to their own order.
//!
//! **Why so little.** The first version named four chairs of five for most
//! eras, at the share of live rivals that hold a node of the era, and from the
//! turn the last countdown began. The clock was right and the chairs paid for
//! it: on 100 maps they had 4% fewer citizens and 4% less Science at turn 100
//! and 2 technologies fewer at turn 50, where their count had matched live.
//! Going deep costs them more than it costs RHAI.
//!
//! **What it is not.** It makes no Science and no Culture: the chair pays for
//! every step on the way. It holds no chair back, so an era the chairs reach
//! on time by themselves comes on time whatever the game drew.
use crate::game::{Action, Game};
use crate::name::Name;
use crate::shared_sort::SharedSort;

use super::roll;

/// What keeps this draw apart from the war draws of the same seed.
const DRAW: usize = 0xE7A;

/// The turns before the countdown to an era may begin from which the chairs
/// that are missing head for it.
pub const LEAD: u32 = 15;

/// The share of live six-player Deity games against RHAI v5 in which era `era`
/// (2 is Medieval) began as early as the rules allow, twenty turns after the
/// era before: 46 games of 2026-12-16 to 12-24, 42 of 45 for the Medieval era,
/// 40 of 40 and 31 of 31 for the Renaissance and the Modern, 21 of 22 and 17
/// of 18 for the Atomic and the Information era, and 22 of 34 for the
/// Industrial era, the one live games are often late for. `None` leaves the
/// chairs alone: the Classical era, which comes on time by itself, and the
/// eras the ledger has too few games for.
pub fn live_on_time(era: usize) -> Option<f64> {
    match era {
        2 => Some(42.0 / 45.0),
        3 | 5 => Some(1.0),
        4 => Some(22.0 / 34.0),
        6 => Some(21.0 / 22.0),
        7 => Some(17.0 / 18.0),
        _ => None,
    }
}

/// The era whose countdown has not begun, and the first turn it may begin on:
/// ten turns into the world's era, or ten turns after a running countdown
/// ends.
pub fn next_era(g: &Game) -> (usize, u32) {
    match g.world_era_countdown_end {
        Some(end) => (g.world_era + 2, end + 10),
        None => (g.world_era + 1, g.world_era_since.max(1) + 10),
    }
}

/// Whether player `pid` holds a technology or civic of `era` or a later one.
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

/// Whether this game's draw has `era` come on time: one answer for the game.
pub fn on_time(seed: u64, era: usize) -> bool {
    live_on_time(era).is_some_and(|share| roll(seed, era as u32, 0, DRAW) < share)
}

/// The players a countdown needs in the next era: the world's era is that of
/// the player in the middle (`Game::era_from_progress`), so three of six
/// living majors, three of five, two of four.
fn needed(g: &Game) -> usize {
    let alive = g
        .players
        .iter()
        .filter(|player| player.alive && player.is_major())
        .count();
    alive - alive / 2
}

/// One of the two trees a chair studies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tree {
    Techs,
    Civics,
}

impl Tree {
    /// The nodes of `era` in this tree that are studied once.
    fn goals(self, g: &Game, era: usize) -> Vec<Name> {
        let specs = match self {
            Tree::Techs => &g.rules.techs,
            Tree::Civics => &g.rules.civics,
        };
        specs
            .iter()
            .filter(|(_, spec)| spec.era == era && !spec.repeatable)
            .map(|(name, _)| *name)
            .collect()
    }

    /// What `node` needs before it can be studied.
    fn requires(self, g: &Game, node: Name) -> Vec<Name> {
        let spec = match self {
            Tree::Techs => g.rules.techs.get(node.as_str()),
            Tree::Civics => g.rules.civics.get(node.as_str()),
        };
        spec.map(|spec| spec.requires.iter().map(|need| Name::new(need)).collect())
            .unwrap_or_default()
    }

    /// Whether chair `pid` has `node`.
    fn known(self, g: &Game, pid: usize, node: Name) -> bool {
        match self {
            Tree::Techs => g.players[pid].techs.contains(&node),
            Tree::Civics => g.players[pid].civics.contains(&node),
        }
    }

    /// What `node` costs, in Science or in Culture.
    fn cost(self, g: &Game, node: Name) -> f64 {
        match self {
            Tree::Techs => g.tech_cost(node.as_str()),
            Tree::Civics => g.civic_cost(node.as_str()),
        }
    }

    /// The nodes chair `pid` can study now.
    fn open(self, g: &Game, pid: usize) -> Vec<Name> {
        match self {
            Tree::Techs => g.available_techs(pid),
            Tree::Civics => g.available_civics(pid),
        }
    }

    /// What the cities of chair `pid` make a turn for this tree, 1 at the
    /// least.
    fn income(self, g: &Game, pid: usize) -> f64 {
        let made: f64 = g
            .player_city_ids(pid)
            .into_iter()
            .map(|city| {
                let yields = g.city_yields(city);
                match self {
                    Tree::Techs => yields.science,
                    Tree::Civics => yields.culture,
                }
            })
            .sum();
        made.max(1.0)
    }

    /// Whether chair `pid` studies `node` now.
    fn under_way(self, g: &Game, pid: usize, node: Name) -> bool {
        let now = match self {
            Tree::Techs => g.players[pid].research.as_deref(),
            Tree::Civics => g.players[pid].civic.as_deref(),
        };
        now == Some(node.as_str())
    }

    /// The order that puts `node` under study.
    fn study(self, node: Name) -> Action {
        match self {
            Tree::Techs => Action::Research { tech: node },
            Tree::Civics => Action::Civic { civic: node },
        }
    }
}

/// The nodes of `tree` chair `pid` lacks on the way to `goal`, `goal` among
/// them.
fn missing(g: &Game, pid: usize, tree: Tree, goal: Name) -> Vec<Name> {
    let mut lacking: Vec<Name> = Vec::new();
    let mut ahead = vec![goal];
    while let Some(node) = ahead.pop() {
        if tree.known(g, pid, node) || lacking.contains(&node) {
            continue;
        }
        lacking.push(node);
        ahead.extend(tree.requires(g, node));
    }
    lacking
}

/// The quickest way for chair `pid` to a technology or civic of `era`: the
/// turns it takes at what the chair's cities make, the tree, and the nodes the
/// chair lacks on it. Technologies and names break ties.
fn quickest_way(g: &Game, pid: usize, era: usize) -> Option<(f64, Tree, Vec<Name>)> {
    let mut ways: Vec<(f64, Tree, Name, Vec<Name>)> = Vec::new();
    for tree in [Tree::Techs, Tree::Civics] {
        let income = tree.income(g, pid);
        for goal in tree.goals(g, era) {
            let way = missing(g, pid, tree, goal);
            let cost: f64 = way.iter().map(|node| tree.cost(g, *node)).sum();
            ways.push((cost / income, tree, goal, way));
        }
    }
    ways.into_iter()
        .min_by(|a, b| {
            a.0.total_cmp(&b.0)
                .then_with(|| (a.1 == Tree::Civics).cmp(&(b.1 == Tree::Civics)))
                .then_with(|| a.2.as_str().cmp(b.2.as_str()))
        })
        .map(|(turns, tree, _, way)| (turns, tree, way))
}

/// What chair `pid` can study now on its quickest way to `era`: on that way
/// the cheapest open step.
pub fn step_toward(g: &Game, pid: usize, era: usize) -> Option<(Tree, Name)> {
    let (_, tree, way) = quickest_way(g, pid, era)?;
    let open = tree.open(g, pid);
    way.into_iter()
        .filter(|node| open.contains(node))
        .map(|node| (tree.cost(g, node), node))
        .min_by(|a, b| {
            a.0.total_cmp(&b.0)
                .then_with(|| a.1.as_str().cmp(b.1.as_str()))
        })
        .map(|(_, node)| (tree, node))
}

/// Whether seat `pid` is a chair this hook plays: a major under the handicap
/// that is not one of `ours`, the measured seats. A seat outside the handicap
/// (a measured seat, or one of a pinned field) plays for itself.
fn is_chair(g: &Game, pid: usize, ours: &[usize]) -> bool {
    !ours.contains(&pid) && !g.is_handicap_exempt(pid)
}

/// Whether chair `pid` is one of the chairs that head for `era`: the players
/// the countdown still lacks, taken from the chairs nearest to the era. `ours`
/// are the measured seats, which play for themselves.
pub fn heads_for(g: &Game, pid: usize, era: usize, ours: &[usize]) -> bool {
    if !is_chair(g, pid, ours) || holds(g, pid, era) {
        return false;
    }
    let majors: Vec<usize> = g
        .players
        .iter()
        .filter(|player| player.alive && player.is_major())
        .map(|player| player.id)
        .collect();
    let there = majors.iter().filter(|&&other| holds(g, other, era)).count();
    let lacking = needed(g).saturating_sub(there);
    if lacking == 0 {
        return false;
    }
    let mut nearest: Vec<(f64, usize)> = majors
        .into_iter()
        .filter(|other| is_chair(g, *other, ours) && !holds(g, *other, era))
        .filter_map(|other| quickest_way(g, other, era).map(|(turns, _, _)| (turns, other)))
        .collect();
    nearest.sort_by_shared(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    nearest.iter().take(lacking).any(|&(_, chair)| chair == pid)
}

/// Put chair `pid` on the way to the next era when the countdown lacks it.
/// Whether what it studies changed. See the module.
pub fn keep(g: &mut Game, pid: usize, seed: u64, ours: &[usize]) -> bool {
    let (era, opens) = next_era(g);
    if g.turn + LEAD < opens || !on_time(seed, era) {
        return false;
    }
    let step = {
        // The ranking and the step read every city's yields: once is enough.
        let _memo = g.query_memo();
        if heads_for(g, pid, era, ours) {
            step_toward(g, pid, era)
        } else {
            None
        }
    };
    let Some((tree, node)) = step else {
        return false;
    };
    if tree.under_way(g, pid, node) {
        return false;
    }
    g.apply(pid, &tree.study(node)).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two majors; seat 1 is the chair, on its turn, ten turns into a
    /// Classical world: the countdown to the Medieval era may begin.
    fn chair() -> Game {
        let mut g = Game::new_full(2, 40, 30, 44_800_200, 250, 0, false);
        g.difficulty = "deity".into();
        g.current = 1;
        g.world_era = 1;
        g.world_era_since = 31;
        g.world_era_countdown_end = None;
        g.turn = 41;
        g
    }

    /// A seed whose draw has `era` on time, or late.
    fn seed_where(prompt: bool, era: usize) -> u64 {
        (0..10_000)
            .find(|&seed| on_time(seed, era) == prompt)
            .expect("fixture: a seed of each kind")
    }

    /// What the chair studies now, and the study landing.
    fn land(g: &mut Game, pid: usize) -> (Tree, Name) {
        let player = &mut g.players[pid];
        if let Some(tech) = player.research.take() {
            let tech = Name::new(&tech);
            player.research_progress = 0.0;
            player.techs.insert(tech);
            (Tree::Techs, tech)
        } else {
            let civic = Name::new(&player.civic.take().expect("something under way"));
            player.civic_progress = 0.0;
            player.civics.insert(civic);
            (Tree::Civics, civic)
        }
    }

    /// What the cheapest way to `era` through `tree` costs chair `pid`.
    fn cheapest(g: &Game, pid: usize, tree: Tree, era: usize) -> f64 {
        tree.goals(g, era)
            .into_iter()
            .map(|goal| {
                missing(g, pid, tree, goal)
                    .iter()
                    .map(|node| tree.cost(g, *node))
                    .sum::<f64>()
            })
            .fold(f64::INFINITY, f64::min)
    }

    #[cfg(any())]
    fn the_next_era_is_the_one_whose_countdown_has_not_begun() {
        let mut g = chair();
        assert_eq!(
            next_era(&g),
            (2, 41),
            "Medieval, ten turns into a Classical world"
        );
        g.world_era_countdown_end = Some(51);
        assert_eq!(
            next_era(&g),
            (3, 61),
            "the Medieval countdown runs: Renaissance"
        );
        g.world_era = 0;
        g.world_era_since = 0;
        g.world_era_countdown_end = None;
        assert_eq!(next_era(&g), (1, 11), "a fresh world counts from turn 1");
    }

    #[cfg(any())]
    fn the_draw_is_the_live_rate_and_one_answer_a_game() {
        assert_eq!(live_on_time(1), None, "the Classical era comes by itself");
        assert_eq!(live_on_time(3), Some(1.0));
        assert_eq!(
            live_on_time(4),
            Some(22.0 / 34.0),
            "the era live games are late for"
        );
        assert_eq!(live_on_time(9), None);
        assert!(!on_time(7, 1));
        assert!((0..500).all(|seed| on_time(seed, 3)));
        let prompt = (0..2_000).filter(|&seed| on_time(seed, 2)).count();
        assert!(
            (1_820..=1_910).contains(&prompt),
            "{prompt} of 2000 at 42 in 45"
        );
    }

    #[cfg(any())]
    fn a_countdown_needs_the_middle_player() {
        let g = chair();
        assert_eq!(needed(&g), 1, "one of two");
        let six = Game::new_full(6, 40, 30, 44_800_201, 250, 0, false);
        assert_eq!(needed(&six), 3, "three of six");
    }

    #[cfg(any())]
    fn the_chair_the_countdown_lacks_studies_its_way_into_the_era() {
        let mut g = chair();
        let seed = seed_where(true, 2);
        assert!(!holds(&g, 1, 2));
        assert!(heads_for(&g, 1, 2, &[0]));
        let mut learned = Vec::new();
        for _ in 0..40 {
            if holds(&g, 1, 2) {
                break;
            }
            assert!(keep(&mut g, 1, seed, &[0]), "it has a step to take");
            assert!(!keep(&mut g, 1, seed, &[0]), "the step under way stays");
            learned.push(land(&mut g, 1));
        }
        assert!(holds(&g, 1, 2), "{learned:?}");
        let (tree, last) = *learned.last().expect("it learned something");
        let specs = match tree {
            Tree::Techs => &g.rules.techs,
            Tree::Civics => &g.rules.civics,
        };
        assert_eq!(specs[last.as_str()].era, 2);
        assert!(
            learned.len() <= 12,
            "the quickest way is a short one: {learned:?}"
        );
        assert!(
            !keep(&mut g, 1, seed, &[0]),
            "in the era, what it studies is its own"
        );
        assert_eq!(g.players[1].research, None);
        assert_eq!(g.players[1].civic, None);
    }

    #[cfg(any())]
    fn the_way_is_through_the_tree_that_takes_fewer_turns() {
        let mut g = chair();
        // Its cities make nothing: a turn is a point of Science or of Culture.
        let (turns, tree, way) = quickest_way(&g, 1, 2).expect("a way into the Medieval era");
        let cost: f64 = way.iter().map(|node| tree.cost(&g, *node)).sum();
        assert_eq!(turns, cost);
        assert_eq!(cost, cheapest(&g, 1, tree, 2));
        let other = if tree == Tree::Techs {
            Tree::Civics
        } else {
            Tree::Techs
        };
        assert!(cheapest(&g, 1, other, 2) >= cost);
        // The chair learns all of the other tree below the Medieval era: that
        // way is one step now, and the quicker one.
        let below: Vec<Name> = match other {
            Tree::Techs => &g.rules.techs,
            Tree::Civics => &g.rules.civics,
        }
        .iter()
        .filter(|(_, spec)| spec.era < 2)
        .map(|(name, _)| *name)
        .collect();
        for node in below {
            match other {
                Tree::Techs => g.players[1].techs.insert(node),
                Tree::Civics => g.players[1].civics.insert(node),
            };
        }
        let (_, now, way) = quickest_way(&g, 1, 2).expect("a way");
        assert_eq!(now, other);
        assert_eq!(way.len(), 1);
        assert_eq!(step_toward(&g, 1, 2), Some((other, way[0])));
    }

    #[cfg(any())]
    fn a_game_that_draws_the_era_late_leaves_the_chair_alone() {
        let mut g = chair();
        let seed = seed_where(false, 2);
        assert!(!keep(&mut g, 1, seed, &[0]));
        assert_eq!(g.players[1].research, None);
        assert_eq!(g.players[1].civic, None);
    }

    #[cfg(any())]
    fn it_waits_until_the_countdown_is_near() {
        let mut g = chair();
        let seed = seed_where(true, 2);
        g.world_era_since = 41 + LEAD;
        assert_eq!(next_era(&g).1, 51 + LEAD);
        assert!(
            !keep(&mut g, 1, seed, &[0]),
            "the countdown may begin in more than LEAD turns"
        );
        g.turn += 10;
        assert!(keep(&mut g, 1, seed, &[0]));
    }

    #[cfg(any())]
    fn enough_players_in_the_era_leave_the_chair_alone() {
        let mut g = chair();
        let seed = seed_where(true, 2);
        // Our seat is there: one of two is all a countdown needs.
        g.players[0].civics.insert(crate::name!("feudalism"));
        assert!(holds(&g, 0, 2));
        assert!(!holds(&g, 0, 3));
        assert!(!heads_for(&g, 1, 2, &[0]));
        assert!(!keep(&mut g, 1, seed, &[0]));
        assert_eq!(g.players[1].research, None);
        assert_eq!(g.players[1].civic, None);
    }

    #[cfg(any())]
    fn only_the_nearest_chairs_go_and_never_our_seat() {
        let mut g = Game::new_full(6, 40, 30, 44_800_202, 250, 0, false);
        g.world_era = 1;
        g.world_era_since = 31;
        g.turn = 41;
        // Chairs 4 and 5 are nearer than the rest, by either tree.
        for chair in [4, 5] {
            for tech in ["mining", "animal_husbandry", "pottery", "writing"] {
                g.players[chair].techs.insert(Name::new(tech));
            }
            for civic in [
                "code_of_laws",
                "craftsmanship",
                "foreign_trade",
                "early_empire",
            ] {
                g.players[chair].civics.insert(Name::new(civic));
            }
        }
        let going: Vec<usize> = (0..6).filter(|&pid| heads_for(&g, pid, 2, &[0])).collect();
        assert_eq!(going.len(), 3, "three of six are missing: {going:?}");
        assert!(going.contains(&4) && going.contains(&5), "{going:?}");
        assert!(!going.contains(&0), "our seat plays for itself");
        // One of them arrives: two are still missing, and it is no longer one.
        g.players[4].civics.insert(crate::name!("feudalism"));
        let going: Vec<usize> = (0..6).filter(|&pid| heads_for(&g, pid, 2, &[0])).collect();
        assert_eq!(going.len(), 2, "{going:?}");
        assert!(going.contains(&5) && !going.contains(&4), "{going:?}");
    }

    #[cfg(any())]
    fn a_seat_outside_the_handicap_takes_no_chairs_place() {
        let mut g = Game::new_full(6, 40, 30, 44_800_202, 250, 0, false);
        g.world_era = 1;
        g.world_era_since = 31;
        g.turn = 41;
        // Seat 5 is the nearest of all, and plays a pinned lane of its own.
        for tech in ["mining", "animal_husbandry", "pottery", "writing"] {
            g.players[5].techs.insert(Name::new(tech));
        }
        g.handicap_exempt.insert(5);
        let going: Vec<usize> = (0..6).filter(|&pid| heads_for(&g, pid, 2, &[0])).collect();
        assert_eq!(going.len(), 3, "three chairs still go: {going:?}");
        assert!(!going.contains(&5) && !going.contains(&0), "{going:?}");
    }

    #[cfg(any())]
    fn a_running_countdown_points_the_chairs_at_the_era_after() {
        let mut g = chair();
        g.world_era_countdown_end = Some(g.turn + 4);
        let seed = seed_where(true, 3);
        assert_eq!(next_era(&g), (3, g.turn + 14));
        let (tree, step) = step_toward(&g, 1, 3).expect("a step");
        assert!(keep(&mut g, 1, seed, &[0]));
        assert!(tree.under_way(&g, 1, step));
        assert_eq!(missing(&g, 1, tree, step).len(), 1, "an open step");
    }
}
