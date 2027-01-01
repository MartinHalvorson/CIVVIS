//! `free-technologies-count-as-science`: while the space race still asks a
//! Science seat for a technology, a Great Person who gives free technologies
//! is bought as a space person is, whatever their class.
//!
//! **Why (Series 5 Game 12, ten players, 2026-12-31).** Grace Hopper gives two
//! free technologies and is an Admiral. She was on offer from turn 145 to 158.
//! Rome, a Science seat, had 2,677 Faith against her price of 2,380 on turn 147;
//! its bank then grew and her price fell on every turn until she went. It never
//! asked: `advanced_great_people` rates a named Admiral 0.85, below the 1.0 a
//! Science seat spends on, and keeps the seat's Faith from Generals and Admirals
//! besides. Macedon took her on turn 159, launched on turn 167 and won on turn
//! 173. Rome launched on turn 156 and had 5,073 Faith unspent on turn 158. In
//! the filmed games of 12-29 to 12-31, 12 of the 29 seats of ours without the
//! Grand Master's Chapel ended with 2,000 Faith or more.
//!
//! **The rule.** The person on offer (the host's named one on a live board, the
//! roster's own elsewhere) counts as a Science person when their
//! `free_technologies` effect is above zero: the price may be paid from no
//! points at all, with Gold or Faith, above the same reserves, and the offer is
//! rated with Margaret Mead's 2,000 Science. Two technologies of the Atomic
//! Era on cost at least that much. Nobody is named here, so a person who gives
//! technologies in another ruleset counts too.
//!
//! It stops with the last technology a space race project needs. A technology
//! brings no launch nearer after that, and the Faith is better kept. City
//! projects are not steered at the class: only the buyer reads this.
//! Off, nothing changes. Grep the journal for `Buying out the admiral race`.
//!
//! The gene alone switches it, on large tables without Barbarians too: its
//! paired test is played there, and arming the rule in code would leave that
//! test no side without it. `deploy/large-table-force-on.txt` can arm it live.

use super::*;

/// What a named offer who gives free technologies is worth to a Science seat:
/// Margaret Mead's own rating in `science_live_great_person_affinity`.
pub(super) const AFFINITY: f64 = 2.8;

impl AdvancedAi {
    /// Whether the person on offer in `kind` gives free technologies this
    /// seat's space race can still use. False with the gene off.
    pub(super) fn free_technologies_count_as_science(
        &self,
        g: &Game,
        pid: usize,
        kind: &str,
    ) -> bool {
        self.free_technologies_count_as_science
            && Self::gives_free_technologies(g, pid, kind)
            && Self::space_race_asks_for_a_technology(g, pid)
    }

    fn gives_free_technologies(g: &Game, pid: usize, kind: &str) -> bool {
        let person = match g.live_great_person_offer_individual(pid, kind) {
            Some(named) => g.rules.great_people.get(named),
            None => g.current_great_person(kind).map(|(_, person)| person),
        };
        person
            .and_then(|person| person.effects.get("free_technologies"))
            .is_some_and(|technologies| *technologies > 0.0)
    }

    fn space_race_asks_for_a_technology(g: &Game, pid: usize) -> bool {
        let known = &g.players[pid].techs;
        g.rules
            .projects
            .iter()
            .filter(|(project, _)| Game::is_space_race_project(project.as_str()))
            .filter_map(|(_, spec)| spec.tech.as_ref())
            .any(|tech| !known.contains(tech))
    }
}

#[cfg(test)]
mod tests;
