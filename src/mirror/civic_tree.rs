//! Import revealed civic-tree prerequisite facts without rerolling or revealing hidden nodes.

use super::foreign_nodes::{self, HostNode};
use super::{civvis_node, Name, StateSnapshot};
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

/// The civic tree a host showed last, and what came of laying it over a board.
struct ShownCivics {
    /// The rules of that board, which may already carry a host tech-tree
    /// overlay. Held, so that their address stays theirs.
    base: Arc<Rules>,
    rows: Vec<StateCivicTreeRow>,
    /// The civic of each row.
    nodes: Vec<Name>,
    /// The rules with the tree and those without; None for a tree that says
    /// what the board's rules already said.
    laid: Option<(Arc<Rules>, Arc<Rules>)>,
    revealed: Arc<BTreeSet<Name>>,
    eligibility: Eligibility,
}

type Eligibility = Arc<BTreeMap<usize, BTreeMap<Name, bool>>>;

thread_local! {
    static SHOWN_CIVICS: RefCell<Option<ShownCivics>> = const { RefCell::new(None) };
}

fn eligibility(nodes: &[Name], rows: &[StateCivicTreeRow]) -> Eligibility {
    let can = nodes
        .iter()
        .zip(rows)
        .filter_map(|(node, row)| Some((*node, row.can_progress?)))
        .collect();
    Arc::new(BTreeMap::from([(0, can)]))
}

/// Lay the tree these rows show from what came of the last ones, if they show
/// the same, as `research_tree::recall` does.
fn recall(game: &mut Game, rows: &[StateCivicTreeRow]) -> bool {
    if game.host_civic_base_rules.is_some() {
        return false;
    }
    SHOWN_CIVICS.with_borrow_mut(|last| {
        let Some(shown) = last.as_mut().filter(|shown| {
            Arc::ptr_eq(&shown.base, &game.rules)
                && shown.rows.len() == rows.len()
                && (shown.rows.iter().zip(rows))
                    .all(|(then, now)| then.t == now.t && then.requires == now.requires)
        }) else {
            return false;
        };
        let moved = |(then, now): (&StateCivicTreeRow, &StateCivicTreeRow)| {
            then.can_progress != now.can_progress
        };
        if shown.rows.iter().zip(rows).any(moved) {
            shown.rows = rows.to_vec();
            shown.eligibility = eligibility(&shown.nodes, rows);
        }
        if let Some((rules, without)) = &shown.laid {
            game.rules = Arc::clone(rules);
            game.host_civic_base_rules = Some(Arc::clone(without));
        }
        game.host_revealed_civics = Arc::clone(&shown.revealed);
        game.host_civic_eligibility = Arc::clone(&shown.eligibility);
        true
    })
}

/// The civic of each row, and the tree they show.
type Named = (Vec<Name>, BTreeMap<Name, Vec<Name>>);

fn named(rules: &Rules, rows: &[StateCivicTreeRow]) -> Result<Named, String> {
    let mut nodes = Vec::with_capacity(rows.len());
    let mut observations = BTreeMap::new();
    for row in rows {
        let node = civvis_node(&rules.civics, &row.t, "CIVIC_")
            .ok_or_else(|| format!("unknown_node:{}", row.t))?;
        let requires = row
            .requires
            .as_ref()
            .ok_or_else(|| format!("missing_requires:{}", row.t))?;
        let mut parents = Vec::new();
        for parent in requires {
            let name = civvis_node(&rules.civics, parent, "CIVIC_")
                .ok_or_else(|| format!("unknown_prerequisite:{parent}"))?;
            parents.push(name);
        }
        nodes.push(node);
        if observations.insert(node, parents).is_some() {
            return Err(format!("duplicate_node:{}", row.t));
        }
    }
    Ok((nodes, observations))
}

/// [`Game::set_host_civic_prerequisites`], kept for the boards to come.
fn lay(
    game: &mut Game,
    rows: &[StateCivicTreeRow],
    (nodes, observations): Named,
) -> Result<(), String> {
    let fresh = game.host_civic_base_rules.is_none();
    let base = Arc::clone(&game.rules);
    // The rules of the last tree go before those of this one come.
    SHOWN_CIVICS.set(None);
    game.set_host_civic_prerequisites(observations)?;
    let eligibility = eligibility(&nodes, rows);
    game.host_civic_eligibility = Arc::clone(&eligibility);
    if fresh {
        let without = game.host_civic_base_rules.as_ref();
        SHOWN_CIVICS.set(Some(ShownCivics {
            base,
            rows: rows.to_vec(),
            nodes,
            laid: without.map(|without| (Arc::clone(&game.rules), Arc::clone(without))),
            revealed: Arc::clone(&game.host_revealed_civics),
            eligibility,
        }));
    }
    Ok(())
}

/// These rows without the nodes the rules do not know, if there are any
/// ([`foreign_nodes`]).
fn bridged(
    rules: &Rules,
    rows: &[StateCivicTreeRow],
    done: &[String],
) -> Option<Vec<StateCivicTreeRow>> {
    let nodes: Option<Vec<HostNode>> = (rows.iter())
        .map(|row| {
            Some(HostNode {
                name: row.t.clone(),
                requires: row.requires.clone()?,
                can: row.can_progress,
            })
        })
        .collect();
    let known = |name: &str| civvis_node(&rules.civics, name, "CIVIC_").is_some();
    let bridged = foreign_nodes::bridged(&nodes?, known, done)?;
    let row = |node: HostNode| StateCivicTreeRow {
        t: node.name,
        requires: Some(node.requires),
        can_progress: node.can,
    };
    Some(bridged.into_iter().map(row).collect())
}

pub(super) fn apply(game: &mut Game, state: &StateSnapshot, unmapped: &mut Vec<String>) {
    let mut report = |error: String| {
        let diagnostic = format!("civic_tree:{error}");
        if !unmapped.contains(&diagnostic) {
            unmapped.push(diagnostic);
        }
    };
    let mut rows = state.civic_tree.as_deref().unwrap_or_default();
    if recall(game, rows) {
        return;
    }
    let mut result = named(&game.rules, rows);
    let ours = match &result {
        Err(_) => bridged(&game.rules, rows, &state.civics),
        Ok(_) => None,
    };
    if let (Some(ours), Err(error)) = (&ours, result.as_ref()) {
        report(error.clone());
        rows = ours;
        if recall(game, rows) {
            return;
        }
        result = named(&game.rules, rows);
    }
    let result = match result {
        Ok(named) => lay(game, rows, named),
        Err(error) => {
            game.set_host_civic_prerequisites(BTreeMap::new()).unwrap();
            Err(error)
        }
    };
    if let Err(error) = result {
        report(error);
    }
}

#[cfg(test)]
mod tests;
