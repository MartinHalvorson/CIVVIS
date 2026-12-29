//! The local player's emergency requests and Special Session ballots.
//!
//! WorldCongressPopup.lua reads GetEmergencies(Game.GetLocalPlayer()) on
//! the proposals tab and GetProposals(Game.GetLocalPlayer()) for voting.
//! The first can show a disabled proposal. The second omits a vote blocked
//! in both directions (Expansion2 UI, lines 1182, 1245–1257 and 1766).

use super::*;

// The menu needs to know that someone has already proposed an emergency
// against this target. Neither that person's identity nor the record of
// ownership of the city is needed. These are never player indices.
const UNKNOWN_SEAT: usize = usize::MAX;

impl Game {
    /// Keep a resolution and its eligibility check together. In particular,
    /// an emergency without its backing proposal would admit ordinary votes.
    pub(super) fn proposals_shown_to(
        &self,
        pid: usize,
        congress: &mut Option<CongressSession>,
    ) -> Vec<EmergencyProposal> {
        if !self.simulated_cpl_ffa() {
            return self.pending_emergencies.clone();
        }

        let mut ballots = BTreeSet::new();
        if let Some(session) = congress {
            session.resolutions.retain(|row| {
                if !row.id.starts_with("emergency:") {
                    return true;
                }
                let Some(request) = self.emergency_proposal_for_resolution(&row.id) else {
                    return false;
                };
                let shown = row.ballots.contains_key(&pid)
                    || row
                        .choices
                        .iter()
                        .any(|choice| self.emergency_vote_open_to(pid, request, choice));
                if shown {
                    ballots.insert(request.id);
                }
                shown
            });
        }

        self.pending_emergencies
            .iter()
            .filter_map(|request| {
                let invited = request.eligible.contains(&pid) && self.has_met(pid, request.target);
                // The target asks for aid, while an invited player asks for
                // a hostile session. A lack of Favor or an active cooldown
                // disables the button. Recheck those on the planning board.
                let proposes = if emergency_is_aid(&request.kind) {
                    pid == request.target
                } else {
                    invited
                };
                if !proposes && !ballots.contains(&request.id) {
                    return None;
                }
                // The one-request-per-target blocker can come from another
                // proposal that was never offered to this player.
                let called_by = if request.called_by == Some(pid) {
                    Some(pid)
                } else {
                    self.pending_emergencies
                        .iter()
                        .any(|other| other.target == request.target && other.called_by.is_some())
                        .then_some(UNKNOWN_SEAT)
                };
                Some(EmergencyProposal {
                    id: request.id,
                    kind: request.kind.clone(),
                    target: request.target,
                    eligible: invited.then_some(pid).into_iter().collect(),
                    called_by,
                    city: 0,
                    original_owner: UNKNOWN_SEAT,
                    requested: 0,
                    taken_from: None,
                    religion: None,
                })
            })
            .collect()
    }

    /// An emergency win can leave an active coalition or an Aid Request.
    /// WorldCrisisSupport.lua:34 uses GetVisiblePlayerName for the target.
    /// WorldCrisisPopup.lua:240–261 substitutes a generic portrait for an
    /// unmet participant. Keep identities only for known players, after the
    /// view has learned its cities and contacts. A score in these maps is
    /// keyed by a real seat. Do not attribute an anonymous score to one.
    pub(super) fn show_emergency_participants(&self, pid: usize, view: &mut Game) {
        if !self.simulated_cpl_ffa() {
            return;
        }
        let known = |seat: &usize| *seat < self.players.len() && self.has_met(pid, *seat);
        view.active_emergencies.retain_mut(|event| {
            if !known(&event.target) {
                return false;
            }
            event.members.retain(known);
            event.contributions.retain(|seat, _| known(seat));
            if !view.cities.contains_key(&event.city) {
                event.city = 0;
                event.original_owner = UNKNOWN_SEAT;
                event.religion = None;
            } else if !known(&event.original_owner) {
                event.original_owner = UNKNOWN_SEAT;
            }
            true
        });

        let show_scores = |contest: &mut Competition| {
            if contest.target.is_some_and(|target| !known(&target)) {
                return false;
            }
            let admitted = contest.admits(pid);
            contest.members.retain(known);
            contest.scores.retain(|seat, _| known(seat));
            // An empty member list means open to everyone. When the only
            // participants are unknown, never open a project to a bystander.
            contest.admits(pid) == admitted
        };
        view.aid_requests.retain_mut(show_scores);
        if view.competition.as_mut().is_some_and(|c| !show_scores(c)) {
            view.competition = None;
        }
    }

    /// Regular competitions use public type names. The other entries are
    /// host bookkeeping keyed by kind:target and joined:target:member. They
    /// can identify an unseen target even after a proposal has disappeared.
    pub(super) fn shown_competition_lockouts(&self) -> CowMap<String, u32> {
        if !self.simulated_cpl_ffa() {
            return self.competition_lockout_until.clone();
        }
        self.competition_lockout_until
            .iter()
            .filter(|(key, _)| !key.contains(':'))
            .map(|(key, &until)| (key.clone(), until))
            .collect::<BTreeMap<_, _>>()
            .into()
    }
}

#[cfg(test)]
mod tests;
