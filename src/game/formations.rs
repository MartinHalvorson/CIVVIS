//! Formations of more than two: a soldier, a ship, a civilian and a support unit may all go
//! together, one of each (`54f828`).
//!
//! One of them leads: the ship, or else the soldier. `Unit::linked_to` of everybody else
//! names the leader, and the leader's names the first of them. So a pair reads as it always
//! did, and whoever asks a passenger for its escort gets the right one.

use super::*;

impl Game {
    /// Those `leader` leads besides the one it is linked to. Only a formation of three or
    /// four has any.
    pub(super) fn further_passengers<'a>(
        &'a self,
        leader: &'a Unit,
    ) -> impl Iterator<Item = &'a Unit> + 'a {
        let here: &[u32] = match leader.linked_to {
            Some(_) => self.unit_ids_at(leader.pos),
            None => &[],
        };
        here.iter()
            .filter(move |id| Some(**id) != leader.linked_to)
            .filter_map(|id| self.units.get(id))
            .filter(move |unit| unit.linked_to == Some(leader.id) && unit.owner == leader.owner)
    }

    /// Everybody `unit` leads.
    pub(super) fn passengers<'a>(&'a self, unit: &'a Unit) -> impl Iterator<Item = &'a Unit> + 'a {
        let leads = unit.linked_to.is_some() && self.is_linked_leader(unit.id);
        let leader = leads.then_some(unit);
        leader.into_iter().flat_map(|leader| {
            let first = leader.linked_to.and_then(|peer| self.units.get(&peer));
            first.into_iter().chain(self.further_passengers(leader))
        })
    }

    /// Everybody in `uid`'s formation, the leader first; `uid` alone if it has none.
    pub(super) fn formation_of(&self, uid: u32) -> Vec<u32> {
        let unit = &self.units[&uid];
        let Some(peer) = unit.linked_to.and_then(|peer| self.units.get(&peer)) else {
            return vec![uid];
        };
        // A passenger's link leads to the leader, and a leader's to a passenger.
        let leads = |one: &Unit, other: &Unit| {
            other.linked_to == Some(one.id)
                && (one.linked_to != Some(other.id) || self.leads_before(one, other))
        };
        let (leader, first) = if leads(unit, peer) {
            (unit, peer.id)
        } else {
            (peer, peer.linked_to.unwrap_or(uid))
        };
        let mut all = vec![leader.id, first];
        all.extend(self.further_passengers(leader).map(|unit| unit.id));
        if !all.contains(&uid) {
            all.push(uid);
        }
        all.retain(|id| self.units.contains_key(id));
        all
    }

    /// Whether `one` would lead `other`: a ship anybody, a soldier those who cannot fight.
    pub(super) fn leads_before(&self, one: &Unit, other: &Unit) -> bool {
        self.formation_rank(one) > self.formation_rank(other)
    }

    /// 3 a ship, 2 a soldier, and 0 and 1 a civilian and a support unit, who lead nobody.
    /// No two of a formation have the same.
    fn formation_rank(&self, unit: &Unit) -> u8 {
        let spec = &self.rules.units[unit.kind];
        match (spec.class.as_str(), spec.domain.as_deref()) {
            ("military", Some("sea")) => 3,
            ("military", _) => 2,
            ("support", _) => 1,
            _ => 0,
        }
    }

    /// Who would go together if `a` joined `b` (`b80d10`, `b81140`), if the game lets it:
    /// one of a rank, no aircraft, no religious unit, no Trader and no Spy. A lone unit
    /// joins `a`'s formation, and `a` leaves its own for one `b` is in. A civilian and a
    /// support unit do not start one, though they may meet in one.
    pub(super) fn formation_with(&self, pid: usize, a: u32, b: u32) -> Option<Vec<u32>> {
        let own = |id: u32| self.units.get(&id).filter(|unit| unit.owner == pid);
        let (one, other) = (own(a)?, own(b)?);
        let goes_along = |unit: &Unit| {
            let spec = &self.rules.units[unit.kind];
            // Aircraft share a basing plot with land support, not a movement layer.
            // Native Bomber/Balloon and Jet Bomber/Convoy link commands are refused even
            // when both units stand on that same plot.
            spec.domain.as_deref() != Some("air")
                && matches!(spec.class.as_str(), "military" | "civilian" | "support")
                && !matches!(unit.kind.as_str(), "trader" | "spy")
        };
        if one.pos != other.pos
            || !goes_along(one)
            || !goes_along(other)
            || self.noncombat_action_blocked_by_zoc(a)
            || self.noncombat_action_blocked_by_zoc(b)
        {
            return None;
        }
        let (ours, theirs) = (self.formation_of(a), self.formation_of(b));
        let rank = |id: &u32| self.formation_rank(&self.units[id]);
        let mut ranks: Vec<u8> = ours.iter().chain(&theirs).map(rank).collect();
        ranks.sort_unstable();
        if ranks.windows(2).any(|pair| pair[0] == pair[1]) {
            return None;
        }
        let party = if theirs.len() > 1 {
            theirs.into_iter().chain([a]).collect()
        } else if rank(&a) > 1 || rank(&b) > 1 {
            ours.into_iter().chain([b]).collect::<Vec<u32>>()
        } else {
            return None;
        };
        // A ship takes a soldier along at sea.
        let soldier = party.iter().find(|id| rank(id) == 2);
        let ashore = soldier.is_some_and(|id| !self.is_embarked(&self.units[id]));
        (!ashore || party.iter().all(|id| rank(id) != 3)).then_some(party)
    }

    /// Bind `units` to each other. Without a fighter among them they stay apart: the game
    /// lets a civilian and a support unit whose soldier is gone go on together.
    pub(crate) fn bind_formation(&mut self, units: &[u32]) {
        let leader = *units
            .iter()
            .max_by_key(|id| self.formation_rank(&self.units[id]))
            .expect("a formation has members");
        let bound = units.len() > 1 && self.formation_rank(&self.units[&leader]) > 1;
        let first = units.iter().copied().find(|id| *id != leader);
        for &id in units {
            let link = if id == leader { first } else { Some(leader) };
            self.set_formation_link(id, link.filter(|_| bound));
        }
    }

    /// A passenger can detach itself or be left by its leader. Rebinding
    /// the other members of a larger formation can also change the escort.
    fn set_formation_link(&mut self, uid: u32, link: Option<u32>) {
        self.units.update_in_place(&uid, |unit| {
            if unit.escorted_zoc && unit.linked_to != link {
                unit.zoc_stopped = true;
            }
            unit.linked_to = link;
        });
    }

    /// `uid` leaves its formation, if it has one. The others stay together.
    pub(super) fn unlink(&mut self, uid: u32) {
        if self.units[&uid].linked_to.is_none() {
            return;
        }
        let mut others = self.formation_of(uid);
        others.retain(|id| *id != uid);
        self.set_formation_link(uid, None);
        if !others.is_empty() {
            self.bind_formation(&others);
        }
    }
}

#[cfg(test)]
mod tests;
