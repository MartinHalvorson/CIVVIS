//! Import revealed prerequisite facts without rerolling or revealing hidden nodes.

use super::{civvis_node, Name, StateSnapshot};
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

/// The tree a host showed last, and what came of laying it over a board.
struct Shown {
    /// The board's own rules. Held, so that their address stays theirs.
    base: Arc<Rules>,
    rows: Vec<StateResearchTreeRow>,
    /// The input row index and technology of each recognized row.
    nodes: Vec<(usize, Name)>,
    /// None for a tree that says what the board's own rules already said.
    rules: Option<Arc<Rules>>,
    revealed: Arc<BTreeSet<Name>>,
    eligibility: Eligibility,
    diagnostics: Vec<String>,
}

type Eligibility = Arc<BTreeMap<usize, BTreeMap<Name, bool>>>;

thread_local! {
    static SHOWN: RefCell<Option<Shown>> = const { RefCell::new(None) };
}

fn eligibility(nodes: &[(usize, Name)], rows: &[StateResearchTreeRow]) -> Eligibility {
    let can = nodes
        .iter()
        .filter_map(|&(index, node)| Some((node, rows.get(index)?.can_research?)))
        .collect();
    Arc::new(BTreeMap::from([(0, can)]))
}

/// Lay the tree these rows show from what came of the last ones, if they show
/// the same. A host shows one tree on nearly all of its boards, and boards that
/// share it share its rules. With rules of its own, each board worked out every
/// table that is read from the rules again, from the first revealed Future
/// technology on. What may be researched now moves from turn to turn and is no
/// part of the tree.
fn recall(game: &mut Game, rows: &[StateResearchTreeRow], unmapped: &mut Vec<String>) -> bool {
    SHOWN.with_borrow_mut(|last| {
        let own = game.host_research_base_rules.as_ref();
        let base = own.unwrap_or(&game.rules);
        let Some(shown) = last.as_mut().filter(|shown| {
            Arc::ptr_eq(&shown.base, base)
                && (own.is_none() || shown.rules.is_some())
                && shown.rows.len() == rows.len()
                && (shown.rows.iter().zip(rows))
                    .all(|(then, now)| then.t == now.t && then.requires == now.requires)
        }) else {
            return false;
        };
        let moved = |(then, now): (&StateResearchTreeRow, &StateResearchTreeRow)| {
            then.can_research != now.can_research
        };
        if shown.rows.iter().zip(rows).any(moved) {
            shown.rows = rows.to_vec();
            shown.eligibility = eligibility(&shown.nodes, rows);
        }
        if let Some(rules) = &shown.rules {
            game.host_research_base_rules = Some(Arc::clone(&shown.base));
            game.rules = Arc::clone(rules);
        }
        game.host_revealed_research = Arc::clone(&shown.revealed);
        game.host_research_eligibility = Arc::clone(&shown.eligibility);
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

fn named(rules: &Rules, rows: &[StateResearchTreeRow]) -> Result<Named, String> {
    let mut nodes = Vec::with_capacity(rows.len());
    let mut observations = BTreeMap::new();
    let mut skipped = Vec::new();
    for (index, row) in rows.iter().enumerate() {
        let Some(node) = civvis_node(&rules.techs, &row.t, "TECH_") else {
            let diagnostic = format!("research_tree:unknown_node:{}", row.t);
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
            if let Some(name) = civvis_node(&rules.techs, parent, "TECH_") {
                parents.push(name);
            } else {
                all_parents_known = false;
                let diagnostic = format!("research_tree:unknown_prerequisite:{parent}");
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

/// [`Game::set_host_research_prerequisites`], kept for the boards to come.
fn lay(
    game: &mut Game,
    rows: &[StateResearchTreeRow],
    (nodes, observations, diagnostics): Named,
    unmapped: &mut Vec<String>,
) -> Result<(), String> {
    let own = game.host_research_base_rules.as_ref();
    let base = Arc::clone(own.unwrap_or(&game.rules));
    // The rules of the last tree go before those of this one come.
    SHOWN.set(None);
    game.set_host_research_prerequisites(observations)?;
    let eligibility = eligibility(&nodes, rows);
    game.host_research_eligibility = Arc::clone(&eligibility);
    for diagnostic in &diagnostics {
        if !unmapped.contains(diagnostic) {
            unmapped.push(diagnostic.clone());
        }
    }
    // Rules that carry a civic tree too are this board's alone.
    if game.host_civic_base_rules.is_none() {
        let laid = game.host_research_base_rules.is_some();
        SHOWN.set(Some(Shown {
            base,
            rows: rows.to_vec(),
            nodes,
            rules: laid.then(|| Arc::clone(&game.rules)),
            revealed: Arc::clone(&game.host_revealed_research),
            eligibility,
            diagnostics,
        }));
    }
    Ok(())
}

pub(super) fn apply(game: &mut Game, state: &StateSnapshot, unmapped: &mut Vec<String>) {
    let rows = state.research_tree.as_deref().unwrap_or_default();
    if recall(game, rows, unmapped) {
        return;
    }
    let result = match named(&game.rules, rows) {
        Ok(named) => lay(game, rows, named, unmapped),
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
pub(super) fn forget() {
    SHOWN.set(None);
}

#[cfg(test)]
mod tests;
