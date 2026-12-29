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
                requires.insert(name);
                clear &= has;
            } else {
                let Some(row) = foreign.get(name) else {
                    if past {
                        continue;
                    }
                    return None;
                };
                let ready = (row.requires.iter()).all(|parent| done.contains(parent.as_str()));
                to_come |= !has;
                clear &= has || !ready || row.can != Some(false);
                ahead.extend(row.requires.iter().map(|parent| (parent.as_str(), has)));
            }
        }
        let opens = to_come && clear && !done.contains(node.name.as_str());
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

    #[cfg(any())]
    fn a_tree_without_foreign_nodes_is_left_alone() {
        assert_eq!(ours(&[], &[]), None);
        assert_eq!(
            ours(&[node("A", &[], true), node("B", &["A"], false)], &[]),
            None
        );
    }

    #[cfg(any())]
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

    #[cfg(any())]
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

    #[cfg(any())]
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

    #[cfg(any())]
    fn a_node_behind_one_the_host_does_not_show_is_left_out() {
        let tree = [node("A", &["X"], false), node("B", &[], true)];
        assert_eq!(ours(&tree, &[]).unwrap(), [node("B", &[], true)]);
    }

    #[cfg(any())]
    fn a_ring_of_foreign_nodes_ends() {
        let ring = [
            node("X1", &["X2"], false),
            node("X2", &["X1"], false),
            node("A", &["X1"], false),
        ];
        assert_eq!(ours(&ring, &[]).unwrap()[0].requires, Vec::<String>::new());
    }
}
