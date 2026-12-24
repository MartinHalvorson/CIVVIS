//! A simulated seat plans on the future tree Civilization VI has shown it.
//!
//! ## The rule in the shipped game
//!
//! `DLC/Expansion2/Data/Expansion2_Technologies.xml:249-256`: the six
//! future-era technologies, Offworld Mission and Future Tech carry
//! `HiddenUntilPrereqComplete="true" RandomPrereqs="true"`. The game draws
//! their prerequisites when it is created and shows a node once one of its
//! prerequisites is researched (or the node is boosted). The live mod exports
//! a shown node only when every direct parent is shown too, with its real
//! prerequisites and the host's `CanResearch` (`research_tree`: `t`,
//! `requires`, `can_research`; see `mirror/research_tree.rs`). For every node
//! it was not shown, the live mirror keeps its own draw, built on its own seed
//! (`Game::set_host_research_prerequisites`).
//!
//! ## The gap
//!
//! A simulated seat's view used the game's own draw, so it knew every hidden
//! prerequisite from turn one. Every live-board research rule
//! (`hidden_goal_opens_the_tree`, `research/host_offer.rs`) stood down on a
//! board "whose drawn layout is the real one", and the seat beelined Offworld
//! Mission on knowledge no live seat has.
//!
//! Live, the hidden tree costs the Science lane its lasers. In 42 live 6P
//! Deity Science games that launched the Exoplanet Expedition and lost
//! (2026-11-18..12-15), 24 never researched Offworld Mission before the rival
//! won, and in most of the rest it came 8 to 20 turns after the launch.
//! civvis-t11-20261205T163522Z launched at t182, saw Offworld Mission's
//! prerequisites only at t201 and lost on 22 of 25 light-years. All 24 live
//! wins had it, at a median of 3 turns after the launch.
//!
//! ## What a seat sees now
//!
//! [`Game::plan_on_the_shown_research_tree`] gives a seat's planning view
//! what the live board gives the live seat:
//! - the export ([`Game::shown_research_tree`]), with each shown node's real
//!   prerequisites and whether it can be researched now;
//! - for every node not shown, the seat's own guess
//!   (`Rules::with_guessed_future_techs`), drawn once a game for the seat,
//!   from its first planning view's seed. Every cost stays real, as the
//!   host's quotes are.
//!
//! The authoritative board still plays the drawn tree, and what a seat can
//! research now is unchanged: a node whose prerequisites are all researched
//! has a prerequisite researched, so it is shown. A `firaxis-faithful` rival
//! chair plays the Firaxis AI, which plans on the drawn tree, and keeps it
//! ([`SeatResearchBelief::knows_the_drawn_tree`]). A board that already
//! carries a host tree is left as it is.

use super::*;

/// One seat's guessed future tree, and the last view built on it.
#[derive(Clone, Default)]
pub(crate) struct SeatResearchBelief {
    /// The seat plans on the game's drawn tree: a `firaxis-faithful` rival
    /// chair, which plays the Firaxis AI.
    pub(crate) knows_the_drawn_tree: bool,
    /// The guess, drawn once a game over the rules it is keyed by. The
    /// rules are held, so a freed ruleset's address can never match. A
    /// planning view's seed is its turn's, and keying the guess by it drew
    /// a new tree every turn: the seat changed its mind about every hidden
    /// prerequisite each turn, at the price of a whole ruleset copy.
    guessed: Option<(Arc<Rules>, Arc<Rules>)>,
    /// The last export laid over the guess, with what laying it built:
    /// the planning rules, the guess they were built on, and the shown nodes.
    shown: Option<ShownTree>,
}

#[derive(Clone)]
struct ShownTree {
    guess: usize,
    observations: BTreeMap<Name, Vec<Name>>,
    rules: Arc<Rules>,
    base: Option<Arc<Rules>>,
    revealed: Arc<BTreeSet<Name>>,
}

/// The seed of seat `pid`'s guess: its own in every game, as the live
/// mirror's draw is its own.
fn guess_seed(seed: u64, pid: usize) -> u64 {
    seed ^ (pid as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15)
}

/// What the live mod exports for one seat: each shown node's prerequisites,
/// and whether the host would take a research order for it now.
pub(crate) type ShownResearchTree = (BTreeMap<Name, Vec<Name>>, BTreeMap<Name, bool>);

impl Game {
    /// The research tree Civilization VI shows seat `pid`, as the live mod
    /// exports it. Every fixed technology is shown. A randomized one is shown
    /// once the seat has it, has its boost or has one of its prerequisites,
    /// and is exported when every direct parent is shown too.
    pub(crate) fn shown_research_tree(&self, pid: usize) -> ShownResearchTree {
        let player = &self.players[pid];
        let shown = |name: &Name| {
            self.rules.techs.get(name).is_some_and(|spec| {
                !spec.random_prereqs
                    || player.techs.contains(name)
                    || player.boosted_techs.contains(name)
                    || spec
                        .requires
                        .iter()
                        .any(|parent| player.techs.contains(parent))
            })
        };
        let mut observations = BTreeMap::new();
        let mut eligibility = BTreeMap::new();
        for (name, spec) in self.rules.techs.iter() {
            if !shown(name) || !spec.requires.iter().all(&shown) {
                continue;
            }
            let can = (!player.techs.contains(name) || spec.repeatable)
                && spec
                    .requires
                    .iter()
                    .all(|parent| player.techs.contains(parent));
            observations.insert(*name, spec.requires.clone());
            eligibility.insert(*name, can);
        }
        (observations, eligibility)
    }

    /// Lay the tree seat `pid` has been shown over this planning view, with
    /// the seat's guess for every node it has not. See the module.
    pub(crate) fn plan_on_the_shown_research_tree(
        &mut self,
        pid: usize,
        belief: &mut SeatResearchBelief,
    ) {
        if belief.knows_the_drawn_tree
            || self.host_research_base_rules.is_some()
            || !self.host_research_eligibility.is_empty()
            || !self.host_revealed_research.is_empty()
            || !self.rules.techs.values().any(|spec| spec.random_prereqs)
        {
            return;
        }
        let (observations, eligibility) = self.shown_research_tree(pid);
        let drawn = Arc::clone(&self.rules);
        let guess = match &belief.guessed {
            Some((rules, guess)) if Arc::ptr_eq(rules, &drawn) => Arc::clone(guess),
            _ => {
                let guess = Arc::new(drawn.with_guessed_future_techs(guess_seed(self.seed, pid)));
                belief.guessed = Some((Arc::clone(&drawn), Arc::clone(&guess)));
                belief.shown = None;
                guess
            }
        };
        let guess_id = Arc::as_ptr(&guess) as usize;
        if let Some(shown) = belief
            .shown
            .as_ref()
            .filter(|shown| shown.guess == guess_id && shown.observations == observations)
        {
            self.rules = Arc::clone(&shown.rules);
            self.host_research_base_rules = shown.base.clone();
            self.host_revealed_research = Arc::clone(&shown.revealed);
        } else {
            self.rules = guess;
            if self
                .set_host_research_prerequisites(observations.clone())
                .is_err()
            {
                // A guess the export cannot be laid over: plan on the draw.
                self.rules = drawn;
                self.host_research_base_rules = None;
                self.host_revealed_research = Arc::new(BTreeSet::new());
                return;
            }
            belief.shown = Some(ShownTree {
                guess: guess_id,
                observations,
                rules: Arc::clone(&self.rules),
                base: self.host_research_base_rules.clone(),
                revealed: Arc::clone(&self.host_revealed_research),
            });
        }
        self.host_research_eligibility = Arc::new(BTreeMap::from([(pid, eligibility)]));
    }
}

#[cfg(test)]
#[path = "hidden_future_tree_tests.rs"]
mod tests;
