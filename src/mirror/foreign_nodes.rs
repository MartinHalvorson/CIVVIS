//! Technologies and civics another mod adds to the host's tree.
//!
//! The rules here do not know them, and one such node used to cost the whole
//! tree: the board went back to the prerequisites Gathering Storm ships with,
//! and lost what the host says can be researched now. So a node that needs an
//! unknown one needs what that one needs. It is on offer as soon as only
//! unknown nodes are in its way, for the host then researches the way there
//! (`GetResearchPath` and `GetCivicPath`, `applyOrder` in
//! `CivvisControlAgent.lua`).

use std::collections::{BTreeMap, BTreeSet};

/// A technology or civic as the host shows it, by the host's own names.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct HostNode {
    pub name: String,
    pub requires: Vec<String>,
    /// Whether it can be researched now.
    pub can: Option<bool>,
}

/// Whether a directed subgraph of unowned foreign prerequisites contains a cycle.
fn has_foreign_cycle(edges: &[(&str, &str)]) -> bool {
    if edges.is_empty() {
        return false;
    }
    let mut next: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for &(from, to) in edges {
        next.entry(from).or_default().push(to);
    }
    let mut state: BTreeMap<&str, u8> = BTreeMap::new(); // 1 = visiting, 2 = done
    for &start in next.keys() {
        if state.contains_key(start) {
            continue;
        }
        let mut stack = vec![(start, 0usize)];
        state.insert(start, 1);
        while let Some((u, idx)) = stack.last_mut() {
            let children = next.get(*u).map(Vec::as_slice).unwrap_or(&[]);
            if *idx < children.len() {
                let v = children[*idx];
                *idx += 1;
                match state.get(v).copied() {
                    Some(1) => return true,
                    Some(2) => {}
                    _ => {
                        state.insert(v, 1);
                        stack.push((v, 0));
                    }
                }
            } else {
                state.insert(*u, 2);
                stack.pop();
            }
        }
    }
    false
}

/// The nodes `known` names, each with the nodes it names in front of it.
/// `done` is what the seat has. None if `known` names every one. A node
/// behind an unknown one the host does not show is left out.
pub(super) fn bridged(
    nodes: &[HostNode],
    known: impl Fn(&str) -> bool,
    done: &[String],
) -> Option<Vec<HostNode>> {
    let foreign: BTreeMap<&str, &HostNode> = (nodes.iter())
        .filter(|node| !known(&node.name))
        .map(|node| (node.name.as_str(), node))
        .collect();
    let done: BTreeSet<&str> = done.iter().map(String::as_str).collect();
    let unknown = |node: &HostNode| node.requires.iter().any(|parent| !known(parent));
    if foreign.is_empty() && !nodes.iter().any(unknown) {
        return None;
    }
    let bridge = |node: &HostNode| {
        let mut requires = BTreeSet::new();
        let mut seen = BTreeSet::new();
        // Is an unknown node still to come, and is there nothing else to wait for?
        let [mut to_come, mut clear] = [false, true];
        let mut has_open_foreign = false;
        let mut foreign_edges: Vec<(&str, &str)> = Vec::new();
        // A node, and whether it is in front of an unknown one the seat has.
        // That one can have come without it, by a free technology or a boost.
        let mut ahead: Vec<(&str, bool)> = Vec::new();
        ahead.extend(node.requires.iter().map(|name| (name.as_str(), false)));
        while let Some((name, past)) = ahead.pop() {
            let has = done.contains(name);
            if (past && !has) || !seen.insert((name, past)) {
                continue;
            }
            if known(name) {
                if name == node.name.as_str() {
                    clear = false;
                } else {
                    requires.insert(name);
                    clear &= has;
                }
            } else {
                let Some(row) = foreign.get(name) else {
                    if past {
                        continue;
                    }
                    return None;
                };
                let ready = (row.requires.iter()).all(|parent| done.contains(parent.as_str()));
                to_come |= !has;
                has_open_foreign |= !has && ready && row.can != Some(false);
                clear &= has || !ready || row.can != Some(false);
                if !past && !has {
                    for parent in &row.requires {
                        if !known(parent) && !done.contains(parent.as_str()) {
                            foreign_edges.push((name, parent.as_str()));
                        }
                    }
                }
                ahead.extend(row.requires.iter().map(|parent| (parent.as_str(), has)));
            }
        }
        if has_foreign_cycle(&foreign_edges) {
            clear = false;
        }
        let opens = to_come && clear && has_open_foreign && !done.contains(node.name.as_str());
        Some(HostNode {
            name: node.name.clone(),
            requires: requires.into_iter().map(str::to_owned).collect(),
            can: node.can.map(|can| can || opens),
        })
    };
    let ours = nodes.iter().filter(|node| known(&node.name));
    Some(ours.filter_map(bridge).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(name: &str, requires: &[&str], can: bool) -> HostNode {
        HostNode {
            name: name.into(),
            requires: requires.iter().map(|parent| parent.to_string()).collect(),
            can: Some(can),
        }
    }

    /// Everything without an X is ours.
    fn ours(nodes: &[HostNode], done: &[&str]) -> Option<Vec<HostNode>> {
        let done: Vec<String> = done.iter().map(|name| name.to_string()).collect();
        bridged(nodes, |name| !name.starts_with('X'), &done)
    }

    #[test]
    fn a_tree_without_foreign_nodes_is_left_alone() {
        assert_eq!(ours(&[], &[]), None);
        assert_eq!(
            ours(&[node("A", &[], true), node("B", &["A"], false)], &[]),
            None
        );
    }

    #[test]
    fn a_node_behind_foreign_ones_needs_what_they_need() {
        let tree = [
            node("A", &[], false),
            node("B", &[], true),
            node("X1", &["A"], true),
            node("X2", &["X1", "B"], false),
            node("C", &["X1"], false),
            node("D", &["X2", "A"], false),
        ];
        let bridged = ours(&tree, &["A"]).unwrap();
        assert_eq!(
            bridged,
            [
                node("A", &[], false),
                node("B", &[], true),
                // Only X1 is in the way of C, and the host can start on it.
                node("C", &["A"], true),
                // D waits for B, which is ours to research first.
                node("D", &["A", "B"], false),
            ]
        );
        let all = ours(&tree, &["A", "B"]).unwrap();
        assert_eq!(
            all[3],
            node("D", &["A", "B"], true),
            "both of them on the way"
        );
    }

    #[test]
    fn the_host_keeps_the_last_word() {
        // Refused although nothing is missing: an era the game does not reach, say.
        let shut = [node("X", &[], false), node("A", &["X"], false)];
        assert_eq!(ours(&shut, &[]).unwrap(), [node("A", &[], false)]);
        // Passed already, and A is refused for a reason of its own.
        assert_eq!(ours(&shut, &["X"]).unwrap(), [node("A", &[], false)]);
        // A came another way before X did.
        let given = [node("X", &[], true), node("A", &["X"], false)];
        assert_eq!(ours(&given, &["A"]).unwrap(), [node("A", &[], false)]);
        assert_eq!(ours(&given, &[]).unwrap(), [node("A", &[], true)]);
        // It did not say.
        let mut silent = given.clone();
        silent[1].can = None;
        assert_eq!(ours(&silent, &[]).unwrap()[0].can, None);
    }

    #[test]
    fn what_a_foreign_node_needed_is_not_needed_once_the_seat_has_it() {
        // Babylon gets X by its boost, without A.
        let tree = [
            node("A", &[], true),
            node("B", &[], false),
            node("X", &["A", "B"], false),
            node("C", &["X"], true),
        ];
        let all = ours(&tree, &["X", "B"]).unwrap();
        assert_eq!(all[2], node("C", &["B"], true));
        // A itself still counts where C asks for it, whichever comes first.
        for requires in [["A", "X"], ["X", "A"]] {
            let mut tree = tree.to_vec();
            tree[3] = node("C", &requires, false);
            let all = ours(&tree, &["X", "B"]).unwrap();
            assert_eq!(all[2], node("C", &["A", "B"], false));
        }
    }

    #[test]
    fn a_node_behind_one_the_host_does_not_show_is_left_out() {
        let tree = [node("A", &["X"], false), node("B", &[], true)];
        assert_eq!(ours(&tree, &[]).unwrap(), [node("B", &[], true)]);
    }

    #[test]
    fn a_ring_of_foreign_nodes_ends() {
        let ring = [
            node("X1", &["X2"], false),
            node("X2", &["X1"], false),
            node("A", &["X1"], false),
        ];
        let out = ours(&ring, &[]).unwrap();
        assert_eq!(out[0].requires, Vec::<String>::new());
        assert_eq!(
            out[0].can,
            Some(false),
            "a foreign cycle must not fabricate can_research=true"
        );
    }

    #[test]
    fn a_foreign_cycle_beside_an_open_foreign_branch_stays_closed() {
        let tree = [
            node("X1", &["X2"], false),
            node("X2", &["X1"], false),
            node("X3", &[], true),
            node("A", &["X1", "X3"], false),
        ];
        let out = ours(&tree, &[]).unwrap();
        assert_eq!(out[0].can, Some(false));
    }

    #[test]
    fn a_vanilla_foreign_cycle_omits_self_dependency() {
        let tree = [
            node("X1", &["A"], false),
            node("A", &["X1"], false),
            node("B", &[], true),
        ];
        let out = ours(&tree, &[]).unwrap();
        assert_eq!(out[0], node("A", &[], false));
        assert_eq!(out[1], node("B", &[], true));
    }
}
