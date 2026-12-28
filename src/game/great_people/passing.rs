//! Recruit, or pass: what a person at the board is asked about a Great Person.
//!
//! The computer's seats recruit whoever they have the points for as their turn begins.
//! A person has to answer before the turn can end, and an answer nobody gave is a
//! recruitment. Whoever passes pays a fifth of the price, the price falls by as much,
//! and that player can no longer have them (`docs/FIDELITY.md`, "Passing on a Great
//! Person").

use super::Game;

/// `REJECT_GREAT_PERSON` costs one point in this many of the price, whole points only.
const PASS_SHARE: f64 = 5.0;

impl Game {
    /// What passing on whoever `kind` offers costs `pid`, if they may.
    pub(crate) fn great_person_pass_price(&self, pid: usize, kind: &str) -> Option<f64> {
        if !self.may_still_have_great_person(pid, kind) {
            return None;
        }
        let price = self.gp_cost(pid, kind);
        let points = self.players[pid].gpp.get(kind).copied().unwrap_or(0.0);
        (points >= price).then(|| (price / PASS_SHARE).floor())
    }

    /// Is somebody of `kind` on offer whom `pid` has not passed on, and who does not wait
    /// for the answer of another player?
    pub(in crate::game) fn may_still_have_great_person(&self, pid: usize, kind: &str) -> bool {
        let Some((id, _)) = self.current_great_person(kind) else {
            return false;
        };
        self.great_person_class_offered_now(pid, kind)
            && self.great_person_class_earnable(pid, kind)
            && !self.passed_on(pid, id)
            && !self.held_for_another(pid, id)
    }

    pub(super) fn passed_on(&self, pid: usize, person: &str) -> bool {
        self.players[pid].great_people_passed.contains(person)
    }

    /// A pass hands the first claim to the player with the most points.
    pub(super) fn held_for_another(&self, pid: usize, person: &str) -> bool {
        let mut others = self.players.iter().filter(|other| other.id != pid);
        others.any(|other| other.alive && other.great_people_held.contains(person))
    }

    pub(in crate::game) fn do_pass_great_person(
        &mut self,
        pid: usize,
        kind: &str,
    ) -> Result<(), String> {
        let paid = self
            .great_person_pass_price(pid, kind)
            .ok_or("only a Great Person you could recruit now can be passed on")?;
        let (id, name) = self
            .current_great_person(kind)
            .map(|(id, person)| (id.to_string(), person.name.clone()))
            .ok_or("no Great Person of that type is on offer")?;
        let price = self.gp_cost(pid, kind) - paid;
        let player = &mut self.players[pid];
        *player.gpp.entry(kind.to_string()).or_insert(0.0) -= paid;
        player.great_people_held.remove(&id);
        player.great_people_passed.insert(id.clone());
        if let Some(offers) = player.live_great_person_offers.as_mut() {
            // The next look at the host's screen names the new price and claimant.
            offers.remove(kind);
            self.note(pid, "People", format!("passed on {name}"), None);
            return Ok(());
        }
        self.great_person_offer_costs.insert(id.clone(), price);
        self.note(
            pid,
            "People",
            format!("passed on {name} for {paid} points"),
            None,
        );
        self.offer_to_the_next(kind, &id, price);
        Ok(())
    }

    /// After a pass: the player with the most points of those who have enough comes next,
    /// and a computer's seat recruits at once. Where nobody is left who could ever have
    /// them, the person goes and another is drawn.
    fn offer_to_the_next(&mut self, kind: &str, id: &str, price: f64) {
        let points = |pid: usize| self.players[pid].gpp.get(kind).copied().unwrap_or(0.0);
        let majors = (0..self.players.len())
            .filter(|&pid| self.players[pid].alive && self.players[pid].is_major());
        let open: Vec<usize> = majors
            .filter(|&pid| self.may_still_have_great_person(pid, kind))
            .collect();
        if open.is_empty() {
            self.retire_great_person(id.to_string(), kind);
            self.refresh_great_person_offers();
            return;
        }
        let mut next: Option<usize> = None;
        for pid in open {
            if points(pid) >= price && next.is_none_or(|best| points(pid) > points(best)) {
                next = Some(pid);
            }
        }
        let Some(next) = next else { return };
        if self.is_human_seat(next) {
            let held = &mut self.players[next].great_people_held;
            held.insert(id.to_string());
        } else if !self.waits_with_great_person(next, kind) {
            let _ = self.claim_great_person(next, kind, None);
        }
    }

    /// `pid` has the points and could act on them at once, but the person is worth more
    /// later: a Merchant who can found a Corporation, or an Engineer for a Wonder that is
    /// not begun.
    fn waits_with_great_person(&self, pid: usize, kind: &str) -> bool {
        if kind == "merchant" && self.has_foundable_corporation(pid) {
            return true;
        }
        self.current_great_person(kind).is_some_and(|(_, person)| {
            person.effects.contains_key("wonder_production") && !self.has_queued_wonder(pid)
        })
    }

    /// Recruit everybody `pid` has the points for.
    pub(in crate::game) fn recruit_the_great_people_due(&mut self, pid: usize) {
        let due: Vec<String> = self.players[pid]
            .gpp
            .iter()
            .filter(|(kind, _)| self.great_person_class_offered_now(pid, kind))
            .filter(|(kind, _)| self.great_person_class_earnable(pid, kind))
            .filter(|(kind, points)| **points >= self.gp_cost(pid, kind))
            .map(|(kind, _)| kind.clone())
            .collect();
        for kind in due {
            if !self.waits_with_great_person(pid, &kind) {
                let _ = self.claim_great_person(pid, &kind, None);
            }
        }
    }

    /// A person's turn ends: whoever they gave no answer about is theirs.
    pub(in crate::game) fn settle_unanswered_great_people(&mut self, pid: usize) {
        if self.is_human_seat(pid) {
            self.recruit_the_great_people_due(pid);
            self.players[pid].great_people_held.clear();
        }
    }
}

#[cfg(test)]
mod tests;
