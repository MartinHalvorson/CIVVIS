//! Import revealed civic-tree prerequisite facts without rerolling or revealing hidden nodes.

use super::{civvis_node_name, Name, StateSnapshot};
use crate::game::Game;
use crate::rules::Rules;
use serde::Deserialize;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

#[derive(Clone, Debug, Default, Deserialize)]
pub struct StateCivicTreeRow {
    #[serde(default)]
    pub t: String,
    /// Missing is unknown, while an explicit empty list is an observed root.
    #[serde(default)]
    pub requires: Option<Vec<String>>,
    /// An instantaneous host reading for native `CanProgress` eligibility. It
    /// does not constrain prerequisite searches after hypothetical civics.
    #[serde(default)]
    pub can_progress: Option<bool>,
}

/// The civic tree a host showed last, and the rules that came of laying it over
/// a board's current rules (which may already carry a host tech-tree overlay).
struct ShownCivics {
    base: Arc<Rules>,
    observations: BTreeMap<Name, Vec<Name>>,
    rules: Arc<Rules>,
    civic_base: Option<Arc<Rules>>,
    revealed: Arc<BTreeSet<Name>>,
}

thread_local! {
    static SHOWN_CIVICS: RefCell<Option<ShownCivics>> = const { RefCell::new(None) };
}

fn lay(game: &mut Game, observations: BTreeMap<Name, Vec<Name>>) -> Result<(), String> {
    if game.host_civic_base_rules.is_none() {
        let current = Arc::clone(&game.rules);
        let last = SHOWN_CIVICS.take();
        if let Some(shown) = last.filter(|shown| {
            Arc::ptr_eq(&shown.base, &current) && shown.observations == observations
        }) {
            game.rules = Arc::clone(&shown.rules);
            game.host_civic_base_rules = shown.civic_base.clone();
            game.host_revealed_civics = Arc::clone(&shown.revealed);
            SHOWN_CIVICS.set(Some(shown));
            return Ok(());
        }
        game.set_host_civic_prerequisites(observations.clone())?;
        if game.host_civic_base_rules.is_some() {
            SHOWN_CIVICS.set(Some(ShownCivics {
                base: current,
                observations,
                rules: Arc::clone(&game.rules),
                civic_base: game.host_civic_base_rules.clone(),
                revealed: Arc::clone(&game.host_revealed_civics),
            }));
        }
        return Ok(());
    }
    game.set_host_civic_prerequisites(observations)
}

pub(super) fn apply(game: &mut Game, state: &StateSnapshot, unmapped: &mut Vec<String>) {
    let observations = (|| {
        let mut observations = BTreeMap::new();
        let mut eligibility = BTreeMap::new();
        for row in state.civic_tree.iter().flatten() {
            let node = civvis_node_name(&game.rules.civics, &row.t, "CIVIC_")
                .ok_or_else(|| format!("unknown_node:{}", row.t))?;
            let requires = row
                .requires
                .as_ref()
                .ok_or_else(|| format!("missing_requires:{}", row.t))?;
            let mut parents = Vec::new();
            for parent in requires {
                let name = civvis_node_name(&game.rules.civics, parent, "CIVIC_")
                    .ok_or_else(|| format!("unknown_prerequisite:{parent}"))?;
                parents.push(Name::new(&name));
            }
            if let Some(can) = row.can_progress {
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
                game.host_civic_eligibility = Arc::new(BTreeMap::from([(0, eligibility)]));
            }
            result
        }
        Err(error) => {
            game.set_host_civic_prerequisites(BTreeMap::new()).unwrap();
            Err(error)
        }
    };
    if let Err(error) = result {
        let diagnostic = format!("civic_tree:{error}");
        if !unmapped.contains(&diagnostic) {
            unmapped.push(diagnostic);
        }
    }
}

#[cfg(test)]
mod tests;
