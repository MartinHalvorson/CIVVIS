//! Membership in a seat's researched names during a whole menu scan.

use super::{BTreeSet, Name};

// A short stack table avoids a tree search per candidate without changing
// the player's ordered sets, their serialization, or the order of the menu.
// Slots depend on the process's intern order. They never decide an order.
const SLOTS: usize = 256;

pub(super) struct KnownResearch<'a> {
    source: &'a BTreeSet<Name>,
    slots: [Option<Name>; SLOTS],
}

impl<'a> KnownResearch<'a> {
    pub(super) fn new(source: &'a BTreeSet<Name>) -> Self {
        let mut slots = [None; SLOTS];
        for &name in source {
            slots[name.id() as usize % SLOTS] = Some(name);
        }
        Self { source, slots }
    }

    #[inline]
    pub(super) fn contains(&self, name: &Name) -> bool {
        // Empty is a definite miss. A collision can hide another member,
        // so defer to the original set when two full names differ.
        self.slots[name.id() as usize % SLOTS]
            .is_some_and(|hit| hit == *name || self.source.contains(name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::Game;

    #[test]
    fn collisions_keep_both_members_and_reject_an_absent_name() {
        let g = Game::new_full(1, 24, 16, 73_800, 100, 0, false);
        let mut groups = vec![Vec::new(); SLOTS];
        let names: BTreeSet<_> = g
            .rules
            .techs
            .keys()
            .chain(g.rules.civics.keys())
            .chain(g.rules.buildings.keys())
            .chain(g.rules.policies.keys())
            .chain(g.rules.units.keys())
            .chain(g.rules.improvements.keys())
            .copied()
            .collect();
        for n in names {
            groups[n.id() as usize % SLOTS].push(n);
        }
        let same = groups.iter().find(|g| g.len() >= 3).unwrap();
        let original = BTreeSet::from([same[0], same[1]]);
        let index = KnownResearch::new(&original);
        assert!(index.contains(&same[0]));
        assert!(index.contains(&same[1]));
        assert!(!index.contains(&same[2]));
    }

    #[test]
    fn every_research_menu_matches_the_original_sets_in_order() {
        let mut g = Game::new_full(1, 24, 16, 73_801, 100, 0, false);
        let techs: Vec<_> = g.rules.techs.keys().copied().collect();
        let civics: Vec<_> = g.rules.civics.keys().rev().copied().collect();
        for i in 0..=techs.len().max(civics.len()) {
            g.players[0].techs = techs.iter().take(i).copied().collect();
            g.players[0].civics = civics.iter().take(i).copied().collect();
            let check = |tree: &crate::specmap::SpecMap<crate::rules::TechSpec>,
                         known: &BTreeSet<Name>| {
                tree.iter()
                    .filter(|(name, spec)| {
                        (!known.contains(*name) || spec.repeatable)
                            && spec.requires.iter().all(|r| known.contains(r))
                    })
                    .map(|(name, _)| *name)
                    .collect::<Vec<_>>()
            };
            assert_eq!(
                g.available_techs(0),
                check(&g.rules.techs, &g.players[0].techs)
            );
            assert_eq!(
                g.available_civics(0),
                check(&g.rules.civics, &g.players[0].civics)
            );
        }
    }
}
