//! Import revealed civic-tree prerequisite facts without rerolling or revealing hidden nodes.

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
    /// The input row index and civic of each recognized row.
    nodes: Vec<(usize, Name)>,
    /// The rules with the tree and those without; None for a tree that says
    /// what the board's rules already said.
    laid: Option<(Arc<Rules>, Arc<Rules>)>,
    revealed: Arc<BTreeSet<Name>>,
    eligibility: Eligibility,
    diagnostics: Vec<String>,
}

type Eligibility = Arc<BTreeMap<usize, BTreeMap<Name, bool>>>;

thread_local! {
    static SHOWN_CIVICS: RefCell<Option<ShownCivics>> = const { RefCell::new(None) };
}

fn eligibility(nodes: &[(usize, Name)], rows: &[StateCivicTreeRow]) -> Eligibility {
    let can = nodes
        .iter()
        .filter_map(|&(index, node)| Some((node, rows.get(index)?.can_progress?)))
        .collect();
    Arc::new(BTreeMap::from([(0, can)]))
}

/// Lay the tree these rows show from what came of the last ones, if they show
/// the same, as `research_tree::recall` does.
fn recall(game: &mut Game, rows: &[StateCivicTreeRow], unmapped: &mut Vec<String>) -> bool {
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
        for diagnostic in &shown.diagnostics {
            if !unmapped.contains(diagnostic) {
                unmapped.push(diagnostic.clone());
            }
        }
        true
    })
}

/// The recognized rows, the tree they show, and any skipped modded names.
type Named = (Vec<(usize, Name)>, BTreeMap<Name, Vec<Name>>, Vec<String>);

fn named(rules: &Rules, rows: &[StateCivicTreeRow]) -> Result<Named, String> {
    let mut nodes = Vec::with_capacity(rows.len());
    let mut observations = BTreeMap::new();
    let mut skipped = Vec::new();
    for (index, row) in rows.iter().enumerate() {
        let Some(node) = civvis_node(&rules.civics, &row.t, "CIVIC_") else {
            let diagnostic = format!("civic_tree:unknown_node:{}", row.t);
            if !skipped.contains(&diagnostic) {
                skipped.push(diagnostic);
            }
            continue;
        };
        let requires = row
            .requires
            .as_ref()
            .ok_or_else(|| format!("missing_requires:{}", row.t))?;
        let mut parents = Vec::new();
        let mut all_parents_known = true;
        for parent in requires {
            if let Some(name) = civvis_node(&rules.civics, parent, "CIVIC_") {
                parents.push(name);
            } else {
                all_parents_known = false;
                let diagnostic = format!("civic_tree:unknown_prerequisite:{parent}");
                if !skipped.contains(&diagnostic) {
                    skipped.push(diagnostic);
                }
            }
        }
        nodes.push((index, node));
        if all_parents_known {
            if observations.insert(node, parents).is_some() {
                return Err(format!("duplicate_node:{}", row.t));
            }
        } else if observations.contains_key(&node) {
            return Err(format!("duplicate_node:{}", row.t));
        }
    }
    Ok((nodes, observations, skipped))
}

/// [`Game::set_host_civic_prerequisites`], kept for the boards to come.
fn lay(
    game: &mut Game,
    rows: &[StateCivicTreeRow],
    (nodes, observations, diagnostics): Named,
    unmapped: &mut Vec<String>,
) -> Result<(), String> {
    let fresh = game.host_civic_base_rules.is_none();
    let base = Arc::clone(&game.rules);
    // The rules of the last tree go before those of this one come.
    SHOWN_CIVICS.set(None);
    game.set_host_civic_prerequisites(observations)?;
    let eligibility = eligibility(&nodes, rows);
    game.host_civic_eligibility = Arc::clone(&eligibility);
    for diagnostic in &diagnostics {
        if !unmapped.contains(diagnostic) {
            unmapped.push(diagnostic.clone());
        }
    }
    if fresh {
        let without = game.host_civic_base_rules.as_ref();
        SHOWN_CIVICS.set(Some(ShownCivics {
            base,
            rows: rows.to_vec(),
            nodes,
            laid: without.map(|without| (Arc::clone(&game.rules), Arc::clone(without))),
            revealed: Arc::clone(&game.host_revealed_civics),
            eligibility,
            diagnostics,
        }));
    }
    Ok(())
}

pub(super) fn apply(game: &mut Game, state: &StateSnapshot, unmapped: &mut Vec<String>) {
    let rows = state.civic_tree.as_deref().unwrap_or_default();
    if recall(game, rows, unmapped) {
        return;
    }
    let result = match named(&game.rules, rows) {
        Ok(named) => lay(game, rows, named, unmapped),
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
