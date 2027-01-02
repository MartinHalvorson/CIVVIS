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

/// What a randomized technology of `cost` hangs from: the dearest technologies
/// cheaper than it, whether the fixed ones of the era before or a randomized
/// column.
///
/// In the shipped rules Nanotechnology, Nuclear Fusion and Robotics (2155) come
/// before both columns (2200 and 2300), so the columns hang off one another.
/// Better Balanced Game raises every fixed technology by 5% (`Base/base.sql:316`)
/// and leaves `TechnologyRandomCosts` alone. That puts the three (2262.75)
/// between the columns: the first hangs off the 1942.5 tier (Composites, Guidance
/// Systems, Lasers, Satellites, Stealth Technology, Telecommunications) and leads
/// nowhere, and the second hangs off the three. So it was in all ten League games
/// of Series 5 that showed their trees (2026-12-29 to 2027-01-02), one of them with
/// an empty second column and Offworld Mission directly behind the three.
pub(super) fn column_before(
    tree: &SpecMap<TechSpec>,
    previous_era: usize,
    columns: &[(f64, &[Name])],
    cost: f64,
) -> Vec<Name> {
    let fixed = || {
        tree.iter()
            .filter(|(_, spec)| !spec.random_prereqs && spec.era == previous_era)
            .filter(|(_, spec)| spec.cost < cost)
    };
    let dearest = fixed().map(|(_, spec)| spec.cost).fold(0.0, f64::max);
    let column = columns
        .iter()
        .filter(|(price, names)| *price < cost && !names.is_empty())
        .max_by(|a, b| a.0.total_cmp(&b.0));
    match column {
        Some((price, names)) if *price > dearest => names.to_vec(),
        _ => fixed()
            .filter(|(_, spec)| spec.cost >= dearest)
            .map(|(name, _)| *name)
            .collect::<BTreeSet<Name>>()
            .into_iter()
            .collect(),
    }
}

/// Whether every node of a saved tree hangs off the column before it, and Future
/// Tech off Offworld Mission.
pub(super) fn fits(
    tree: &SpecMap<TechSpec>,
    previous_era: usize,
    layout: &BTreeMap<Name, TreeLayoutEntry>,
    [first, second]: [&BTreeSet<Name>; 2],
    gateway: Name,
    terminal: Name,
) -> bool {
    let [first, second]: [Vec<Name>; 2] =
        [first, second].map(|names| names.iter().copied().collect());
    let price = |names: &[Name]| names.first().map_or(0.0, |name| layout[name].cost);
    let columns = [(price(&first), &first[..]), (price(&second), &second[..])];
    layout.iter().all(|(name, entry)| {
        if *name == terminal {
            return entry.requires == [gateway];
        }
        let before = column_before(tree, previous_era, &columns, entry.cost);
        !entry.requires.is_empty() && entry.requires.iter().all(|parent| before.contains(parent))
    })
}

/// Join the *occupied* columns ([`column_before`]). GetActiveTechNodes shows both
/// branches and merges. In a widening layer each new node takes a single
/// parent. In a narrowing layer some old nodes can be leaves. In particular
/// 27 of 46 observed Offworld Missions needed a strict subset of the last
/// column. Approximate the unknown draw with a uniform count up to the
/// rounded-up parent/child ratio, dealing prerequisites without replacement
/// until the parent list wraps. Every child has a path from the roots.
pub(super) fn connect(
    tree: &SpecMap<TechSpec>,
    previous_era: usize,
    first: &[Name],
    second: &[Name],
    gateway: Name,
    rng: &mut Rng,
    requirements: &mut BTreeMap<Name, Vec<Name>>,
) {
    let price = |names: &[Name], column: usize| {
        names
            .first()
            .map_or(0.0, |name| tree[name].random_costs[column])
    };
    let columns = [(price(first, 0), first), (price(second, 1), second)];
    let last = (tree[&gateway].cost, std::slice::from_ref(&gateway));
    for (cost, children) in columns.into_iter().chain([last]) {
        if children.is_empty() {
            continue;
        }
        let mut order = column_before(tree, previous_era, &columns, cost);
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
    }
}

#[cfg(test)]
mod tests;
