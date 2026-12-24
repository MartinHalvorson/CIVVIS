//! The treaties each met rival could sign with a seat.
//!
//! Open Borders needs Early Empire on both sides, an Alliance Civil Service,
//! a Research Alliance Scientific Theory as well, and neither side may hold
//! two Alliances of a kind. A decision view hides what a rival has learned,
//! so a seat took no rival to be able to sign any of them, and simulated
//! games had no Alliance at all.
//!
//! Civilization VI's deal screen shows each of these with a met leader once
//! it can be signed. This hands a simulated seat's view the same answers and
//! still tells it nothing else about the rival's research.

use super::*;

/// What one rival could sign with the seat a view belongs to.
#[derive(Clone, Default)]
pub(in crate::game) struct TreatyTerms {
    borders: bool,
    alliance: bool,
    research: bool,
    /// The kinds of Alliance the rival already has with somebody.
    kinds_taken: BTreeSet<String>,
}

impl Game {
    /// The terms `pid`'s next view carries. Each is shown only once the seat
    /// has its own half of the condition.
    pub(super) fn shown_treaty_terms(
        &self,
        pid: usize,
    ) -> Option<(usize, BTreeMap<usize, TreatyTerms>)> {
        let player = &self.players[pid];
        if player.is_minor
            || player.is_barbarian
            || !self.host_observed.is_empty()
            || self.tree_effect(pid, "open_borders") <= 0.0
        {
            return None;
        }
        let terms: BTreeMap<usize, TreatyTerms> = self
            .players
            .iter()
            .filter(|other| {
                other.id != pid
                    && other.alive
                    && !other.is_minor
                    && !other.is_barbarian
                    && self.has_met(pid, other.id)
            })
            .map(|other| {
                let alliance = self.can_ally(pid, other.id);
                let shown = TreatyTerms {
                    borders: self.can_open_borders(pid, other.id),
                    alliance,
                    research: self.can_ally_in_research(pid, other.id),
                    kinds_taken: if alliance {
                        other
                            .alliances
                            .values()
                            .filter(|held| held.ends > self.turn)
                            .map(|held| held.kind.clone())
                            .collect()
                    } else {
                        BTreeSet::new()
                    },
                };
                (other.id, shown)
            })
            .collect();
        (!terms.is_empty()).then_some((pid, terms))
    }

    fn terms_with(&self, pid: usize, other: usize) -> Option<&TreatyTerms> {
        let (seat, terms) = self.treaty_terms.as_ref()?;
        (*seat == pid).then(|| terms.get(&other)).flatten()
    }

    /// Whether both have what Open Borders needs.
    pub(crate) fn can_open_borders(&self, pid: usize, other: usize) -> bool {
        self.tree_effect(pid, "open_borders") > 0.0
            && (self.tree_effect(other, "open_borders") > 0.0
                || self
                    .terms_with(pid, other)
                    .is_some_and(|terms| terms.borders))
    }

    /// Whether both have what an Alliance needs.
    pub(crate) fn can_ally(&self, pid: usize, other: usize) -> bool {
        let civil_service = crate::name!("civil_service");
        self.players[pid].civics.contains(&civil_service)
            && (self.players[other].civics.contains(&civil_service)
                || self
                    .terms_with(pid, other)
                    .is_some_and(|terms| terms.alliance))
    }

    /// Whether both have what a Research Alliance needs beyond the rest.
    pub(crate) fn can_ally_in_research(&self, pid: usize, other: usize) -> bool {
        self.tree_effect(pid, "research_agreements") > 0.0
            && (self.tree_effect(other, "research_agreements") > 0.0
                || self
                    .terms_with(pid, other)
                    .is_some_and(|terms| terms.research))
    }

    /// Whether `other` already has a live Alliance of `kind`, as far as `pid`
    /// can tell.
    pub(crate) fn alliance_kind_taken(&self, pid: usize, other: usize, kind: &str) -> bool {
        self.players[other]
            .alliances
            .values()
            .any(|alliance| alliance.ends > self.turn && alliance.kind == kind)
            || self
                .terms_with(pid, other)
                .is_some_and(|terms| terms.kinds_taken.contains(kind))
    }
}

#[cfg(test)]
mod tests;
