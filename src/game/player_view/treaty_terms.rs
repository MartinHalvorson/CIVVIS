//! The treaties each met rival could sign with a seat.
//!
//! Open Borders needs Early Empire on both sides, an Alliance of any kind
//! Civil Service (`DiplomaticActions` names no technology for one, the
//! Research Alliance included), and neither side may hold two Alliances of a
//! kind. A decision view hides what a rival has learned,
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
    /// The kinds of Alliance the rival already has with somebody.
    kinds_taken: BTreeSet<String>,
    /// On a live board the host lists only the available choices.
    host: Option<HostOffers>,
}

#[derive(Clone)]
struct HostOffers {
    turn: u32,
    alliances: Vec<&'static str>,
    joint_wars: Vec<usize>,
}

impl Game {
    /// The terms `pid`'s next view carries. Each is shown only once the seat
    /// has its own half of the condition.
    pub(super) fn shown_treaty_terms(
        &self,
        pid: usize,
    ) -> Option<(usize, BTreeMap<usize, TreatyTerms>)> {
        let player = &self.players[pid];
        if !player.is_major()
            || !self.host_observed.is_empty()
            || self.tree_effect(pid, "open_borders") <= 0.0
        {
            return None;
        }
        let terms: BTreeMap<usize, TreatyTerms> = self
            .players
            .iter()
            .filter(|other| {
                other.id != pid && other.alive && other.is_major() && self.has_met(pid, other.id)
            })
            .map(|other| {
                let alliance = self.can_ally(pid, other.id);
                let shown = TreatyTerms {
                    borders: self.can_open_borders(pid, other.id),
                    alliance,
                    host: None,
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

    pub(crate) fn set_host_treaties(
        &mut self,
        pid: usize,
        offers: impl Iterator<Item = (usize, Vec<&'static str>, Vec<usize>)>,
    ) {
        let terms = offers
            .map(|(other, alliances, joint_wars)| {
                let menu = TreatyTerms {
                    host: Some(HostOffers {
                        turn: self.turn,
                        alliances,
                        joint_wars,
                    }),
                    ..Default::default()
                };
                (other, menu)
            })
            .collect();
        self.treaty_terms = Some((pid, terms));
    }

    pub(in crate::game) fn host_alliances(
        &self,
        pid: usize,
        other: usize,
    ) -> Option<&[&'static str]> {
        let menu = self.terms_with(pid, other)?.host.as_ref()?;
        Some(if menu.turn == self.turn {
            &menu.alliances
        } else {
            &[]
        })
    }

    /// A live deal screen can answer for one partner and target without
    /// disclosing the partner's civics or contacts. Expired menus refuse.
    pub(crate) fn host_joint_war(&self, pid: usize, other: usize, target: usize) -> Option<bool> {
        let menu = self.terms_with(pid, other)?.host.as_ref()?;
        Some(menu.turn == self.turn && menu.joint_wars.contains(&target))
    }

    /// Whether both have what Open Borders needs.
    pub(crate) fn can_open_borders(&self, pid: usize, other: usize) -> bool {
        self.tree_effect(pid, "open_borders") > 0.0
            && (self.tree_effect(other, "open_borders") > 0.0
                || self
                    .terms_with(pid, other)
                    .is_some_and(|terms| terms.borders))
    }

    /// Whether both have what an Alliance needs, whatever its kind.
    pub(crate) fn can_ally(&self, pid: usize, other: usize) -> bool {
        let civil_service = crate::name!("civil_service");
        if let Some(offers) = self.host_alliances(pid, other) {
            return self.players[pid].civics.contains(&civil_service) && !offers.is_empty();
        }
        self.players[pid].civics.contains(&civil_service)
            && (self.players[other].civics.contains(&civil_service)
                || self
                    .terms_with(pid, other)
                    .is_some_and(|terms| terms.alliance))
    }

    /// Whether `kind` is unavailable under the lobby rules or already in use
    /// by `other`, as far as `pid` can tell.
    pub(crate) fn alliance_kind_taken(&self, pid: usize, other: usize, kind: &str) -> bool {
        if self.duel_trades == Some(DuelTrades::CplFfa) && kind == "military" {
            return true;
        }
        if self
            .host_alliances(pid, other)
            .is_some_and(|offers| !offers.contains(&kind))
        {
            return true;
        }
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
