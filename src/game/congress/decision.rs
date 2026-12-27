//! Which option and which target a resolution's votes settle on, as the shipped
//! library decides it (`c28d78`; `docs/FIDELITY.md`, "How the World Congress
//! breaks a tie").

use super::*;

/// What stands behind one target of an option.
#[derive(Default)]
struct Backing {
    votes: u32,
    /// The Favor its voters' votes cost.
    spent: f64,
    /// What they hold and what they spent, as the game adds it up: each voter
    /// brings its own Favor and the cost of every vote for the target so far.
    held: f64,
}

impl Backing {
    fn share(&self) -> f64 {
        if self.held > 0.0 {
            self.spent / self.held
        } else {
            0.0
        }
    }
}

impl Game {
    /// A living civilization that cast no vote has one for option A all the same,
    /// on the first target it could have named.
    pub(super) fn vote_for_the_silent(&self, resolution: &mut CongressResolution) {
        for player in &self.players {
            if !player.is_major() || !player.alive || resolution.ballots.contains_key(&player.id) {
                continue;
            }
            let first = resolution.choices.iter().find(|choice| {
                Self::congress_choice_parts(choice).0 == "A"
                    && self.congress_choice_open_to(player.id, &resolution.id, choice)
            });
            if let Some(choice) = first.cloned() {
                resolution.ballots.insert(player.id, (choice, 1));
            }
        }
    }

    /// The option and the target that carry. `favor` is what each player has left
    /// once every vote of the session is paid for.
    ///
    /// A target needs the most votes among those of its option. Of targets level on
    /// votes it is the one whose voters gave the greater share of their Favor, then
    /// the one that cost more, then the one whose voters hold less, so where nobody
    /// bought a vote the poorest backers win. The option with more votes carries;
    /// level, it is the one whose best target has more, then the one that the first
    /// civilization in the order of play to vote chose.
    ///
    /// For option B the library adds up the Favor of option A's voters instead, by
    /// the targets those named (`c29e68` reads the same list as `c294c0`). It looks
    /// like a slip, and all four ties of the logs under option B went that way.
    pub(super) fn congress_decision(
        &self,
        resolution: &CongressResolution,
        favor: &BTreeMap<usize, f64>,
    ) -> Option<(String, String)> {
        let side = |option: &str| {
            let mut total = 0;
            let mut first_voter = usize::MAX;
            let mut backed: BTreeMap<&str, Backing> = BTreeMap::new();
            for (voter, (choice, votes)) in &resolution.ballots {
                let (cast, target) = Self::congress_choice_parts(choice);
                if cast == option {
                    total += votes;
                    first_voter = first_voter.min(*voter);
                    backed.entry(target).or_default().votes += votes;
                }
                if cast == "A" {
                    let backing = backed.entry(target).or_default();
                    backing.spent += self.congress_vote_cost(*votes);
                    backing.held += favor.get(voter).copied().unwrap_or(0.0) + backing.spent;
                }
            }
            if total == 0 {
                return None;
            }
            let listed = |target: &str| {
                let place = |choice: &String| Self::congress_choice_parts(choice).1 == target;
                resolution.choices.iter().position(place)
            };
            let (target, best) = backed.into_iter().min_by(|(left, one), (right, other)| {
                (other.votes.cmp(&one.votes))
                    .then_with(|| other.share().total_cmp(&one.share()))
                    .then_with(|| other.spent.total_cmp(&one.spent))
                    .then_with(|| one.held.total_cmp(&other.held))
                    .then_with(|| listed(left).cmp(&listed(right)))
            })?;
            let rank = (total, best.votes, std::cmp::Reverse(first_voter));
            Some((rank, option.to_string(), target.to_string()))
        };
        let (_, option, target) = [side("A"), side("B")].into_iter().flatten().max()?;
        Some((option, target))
    }
}

#[cfg(test)]
mod tests;
