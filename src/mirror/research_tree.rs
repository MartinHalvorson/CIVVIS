//! Import revealed prerequisite facts without rerolling or revealing hidden nodes.

use super::{civvis_node_name, Name, StateSnapshot};
use crate::game::Game;
use crate::rules::Rules;
use serde::Deserialize;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

#[derive(Clone, Debug, Default, Deserialize)]
pub struct StateResearchTreeRow {
    #[serde(default)]
    pub t: String,
    /// Missing is unknown, while an explicit empty list is an observed root.
    #[serde(default)]
    pub requires: Option<Vec<String>>,
    /// An instantaneous host reading for native action eligibility. It does
    /// not constrain prerequisite searches after hypothetical research.
    #[serde(default)]
    pub can_research: Option<bool>,
}

/// The tree a host showed last, and the rules that came of laying it over a
/// board's own.
struct Shown {
    /// The board's own rules. Held, so that their address stays theirs.
    base: Arc<Rules>,
    observations: BTreeMap<Name, Vec<Name>>,
    rules: Arc<Rules>,
    revealed: Arc<BTreeSet<Name>>,
}

thread_local! {
    static SHOWN: RefCell<Option<Shown>> = const { RefCell::new(None) };
}

/// [`Game::set_host_research_prerequisites`] for one board of many. The host
/// shows the same tree on nearly all of them, and boards that share it share
/// its rules. With rules of its own, each board worked out every table that is
/// read from the rules again, from the first revealed Future technology on.
fn lay(game: &mut Game, observations: BTreeMap<Name, Vec<Name>>) -> Result<(), String> {
    let own = game.host_research_base_rules.as_ref();
    let base = Arc::clone(own.unwrap_or(&game.rules));
    let last = SHOWN.take();
    if let Some(shown) =
        last.filter(|shown| Arc::ptr_eq(&shown.base, &base) && shown.observations == observations)
    {
        game.rules = Arc::clone(&shown.rules);
        game.host_research_base_rules = Some(base);
        game.host_revealed_research = Arc::clone(&shown.revealed);
        SHOWN.set(Some(shown));
        return Ok(());
    }
    game.set_host_research_prerequisites(observations.clone())?;
    // A tree that says what the rules already said leaves the board its own.
    if game.host_research_base_rules.is_some() {
        SHOWN.set(Some(Shown {
            base,
            observations,
            rules: Arc::clone(&game.rules),
            revealed: Arc::clone(&game.host_revealed_research),
        }));
    }
    Ok(())
}

pub(super) fn apply(game: &mut Game, state: &StateSnapshot, unmapped: &mut Vec<String>) {
    let observations = (|| {
        let mut observations = BTreeMap::new();
        let mut eligibility = BTreeMap::new();
        for row in state.research_tree.iter().flatten() {
            let node = civvis_node_name(&game.rules.techs, &row.t, "TECH_")
                .ok_or_else(|| format!("unknown_node:{}", row.t))?;
            let requires = row
                .requires
                .as_ref()
                .ok_or_else(|| format!("missing_requires:{}", row.t))?;
            let mut parents = Vec::new();
            for parent in requires {
                let name = civvis_node_name(&game.rules.techs, parent, "TECH_")
                    .ok_or_else(|| format!("unknown_prerequisite:{parent}"))?;
                parents.push(Name::new(&name));
            }
            if let Some(can) = row.can_research {
                eligibility.insert(Name::new(&node), can);
            }
            if observations.insert(Name::new(&node), parents).is_some() {
                return Err(format!("duplicate_node:{}", row.t));
            }
        }
        Ok((observations, eligibility))
    })();
    let result = match observations {
        Ok((observations, eligibility)) => {
            let result = lay(game, observations);
            if result.is_ok() {
                game.host_research_eligibility = Arc::new(BTreeMap::from([(0, eligibility)]));
            }
            result
        }
        Err(error) => {
            // Invalid observations must not retain an earlier export's graph.
            game.set_host_research_prerequisites(BTreeMap::new())
                .unwrap();
            Err(error)
        }
    };
    if let Err(error) = result {
        let diagnostic = format!("research_tree:{error}");
        if !unmapped.contains(&diagnostic) {
            unmapped.push(diagnostic);
        }
    }
}

#[cfg(test)]
mod tests;
