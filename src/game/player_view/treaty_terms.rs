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
    /// The current turn's answer only. A decision view has no war ledger.
    peace_blocked: bool,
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
    /// The terms `pid`'s next view carries. Peace can be offered before
    /// either side discovers Early Empire.
    pub(super) fn shown_treaty_terms(
        &self,
        pid: usize,
    ) -> Option<(usize, BTreeMap<usize, TreatyTerms>)> {
        if !self.players[pid].is_major() || !self.host_observed.is_empty() {
            return None;
        }
        let mut terms = if self.tree_effect(pid, "open_borders") > 0.0 {
            self.shown_pacts(pid)
        } else {
            BTreeMap::new()
        };
        if self.duel_trades == Some(DuelTrades::CplFfa) && !self.at_war.is_empty() {
            for other in &self.players {
                if other.alive
                    && !other.is_barbarian
                    && self.at_war.contains(&pair(pid, other.id))
                    && self.has_met(pid, other.id)
                    && self.peace_is_open(pid, other.id).is_err()
                {
                    terms.entry(other.id).or_default().peace_blocked = true;
                }
            }
        }
        (!terms.is_empty()).then_some((pid, terms))
    }

    fn shown_pacts(&self, pid: usize) -> BTreeMap<usize, TreatyTerms> {
        self.players
            .iter()
            .filter(|other| {
                other.id != pid && other.alive && other.is_major() && self.has_met(pid, other.id)
            })
            .map(|other| {
                let alliance = self.can_ally(pid, other.id);
                let shown = TreatyTerms {
                    peace_blocked: false,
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
            .collect()
    }

    fn terms_with(&self, pid: usize, other: usize) -> Option<&TreatyTerms> {
        let (seat, terms) = self.treaty_terms.as_ref()?;
        (*seat == pid).then(|| terms.get(&other)).flatten()
    }

    /// An incoming deal is checked in sender order on its recipient's view.
    pub(in crate::game) fn view_blocks_peace(&self, from: usize, to: usize) -> bool {
        self.duel_trades == Some(DuelTrades::CplFfa)
            && self
                .terms_with(from, to)
                .or_else(|| self.terms_with(to, from))
                .is_some_and(|terms| terms.peace_blocked)
    }

    /// This seat has only the current turn's treaty options. The authority
    /// keeps the war records and supplies a fresh answer on the next turn.
    pub(in crate::game) fn ffa_decision_seat(&self) -> Option<usize> {
        self.observed_by.filter(|_| self.simulated_cpl_ffa())
    }

    /// A declaration or a fresh Joint War commitment closes the option to
    /// settle that front for the rest of this plan. Ignore other seats' wars.
    pub(in crate::game) fn block_view_peace(&mut self, seat: usize, a: usize, b: usize) {
        if seat != a && seat != b {
            return;
        }
        let other = if seat == a { b } else { a };
        let (owner, terms) = self
            .treaty_terms
            .get_or_insert_with(|| (seat, BTreeMap::new()));
        debug_assert_eq!(*owner, seat);
        terms.entry(other).or_default().peace_blocked = true;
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
mod peace_tests;
#[cfg(test)]
mod tests;
