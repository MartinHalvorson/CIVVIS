//! Gathering Storm's randomized technologies. The installed rules supply
//! the allowed costs, not a deterministic assignment of prerequisites.
//! Treat the distribution as a model and keep the full draw in the save.

use super::*;

/// Restrict this shape to the six costed Future technologies and the
/// Offworld Mission → Future Tech ending. Keep other catalogs and civics on
/// their own draw and validation rules.
pub(super) fn applies(kind: &str, regular: usize, gateways: &[Name], terminals: &[Name]) -> bool {
    kind == "technology"
        && regular == 6
        && gateways == [crate::name!("offworld_mission")]
        && terminals == [crate::name!("future_tech")]
}

/// The six names are already shuffled. One fair draw per name gives the
/// observed spread, including one occupied column. Among 189 stock T11
/// seeds, the counts of 0 through 6 cheaper nodes were 4, 22, 47, 60, 40,
/// 14 and 2. Source: unfinished GetResearchCost quotes relative to the
/// same-era Offworld Mission, before any of the six were finished.
pub(super) fn first_count(regular: usize, rng: &mut Rng) -> usize {
    (0..regular).filter(|_| rng.below(2) == 0).count()
}

/// Join consecutive *occupied* columns. GetActiveTechNodes shows both
/// branches and merges. In a widening layer each new node takes a single
/// parent. In a narrowing layer some old nodes can be leaves. In particular
/// 27 of 46 observed Offworld Missions needed a strict subset of the last
/// column. Approximate the unknown draw with a uniform count up to the
/// rounded-up parent/child ratio, dealing prerequisites without replacement
/// until the parent list wraps. Every child has a path from the roots.
pub(super) fn connect(
    roots: &[Name],
    first: &[Name],
    second: &[Name],
    gateway: Name,
    rng: &mut Rng,
    requirements: &mut BTreeMap<Name, Vec<Name>>,
) {
    let mut parents = roots;
    for children in [first, second, std::slice::from_ref(&gateway)] {
        if children.is_empty() {
            continue;
        }
        let mut order = parents.to_vec();
        shuffle_strings(&mut order, rng);
        let max_parents = order.len().div_ceil(children.len());
        let mut next = 0;
        for child in children {
            let count = if max_parents == 1 {
                1
            } else {
                1 + rng.below(max_parents)
            };
            let before = requirements.get_mut(child).expect("randomized technology");
            for _ in 0..count {
                // Share the first round across all parents. Extra children
                // can attach to the same parent, even several in succession.
                let i = if next < order.len() || max_parents > 1 {
                    next % order.len()
                } else {
                    rng.below(order.len())
                };
                before.push(order[i]);
                next += 1;
            }
        }
        parents = children;
    }
}

#[cfg(test)]
mod tests;
