//! `space-person-is-worth-the-wait`: a Science seat saves points for Wernher
//! von Braun, Sergei Korolev, Stephanie Kwolek and Carl Sagan. It can pass on
//! other late Engineers or Scientists while a space specialist is still to come.
//!
//! **Why (live T11/T12, 2026-12-05..08).** The four space-race people (the
//! ones `space-people-call-the-projects` chases) were offered 104 times and
//! we recruited 31. The bank we held when they appeared decided it: at or
//! above their cost we took 5 of 5, under a quarter of it 9 of 48. The bank
//! was usually low because we had just spent it. 26 times we recruited a
//! non-space person of the class (Kenzo Tange, John A. Roebling, Abdus Salam,
//! Janaki Ammal, ...) late in the game and the very next offer was a space
//! person; a rival took 15 of those, usually within one to seven turns.
//! 182910Z (Emperor, Science) lost the space race by one turn at t231 after
//! spending 660 Engineer points on Tange at t196: von Braun came on offer at
//! t197 and a rival had him by t204. 180107Z (Deity): Tange at t170, von
//! Braun offered t171 and gone t172.
//!
//! **What a pass does.** `REJECT_GREAT_PERSON` keeps all but the host's
//! reject cost. The person stays on offer to the rivals, who pay less by what
//! we spent, so the class moves on sooner. A person from this pool stayed on
//! offer for a median 10 turns (quartiles 6-17, n = 122) before a rival took
//! them, and our bank kept growing meanwhile. ⚠ This needs the actuator fix
//! `gp-pass-reads-the-reserved-claim`: before it, the control mod refused
//! every live pass as `gp_pass_not_offered`.
//!
//! **What the gene does.** A Science seat (`raced_target`) can skip the
//! people in [`WAITED_OUT`] and sometimes Shah Jahan. It only waits when a
//! space specialist in that class could still come up for recruitment.
//! Patronage spends the whole earned points too. On 225622Z t164 we paid
//! for Paxton with 599 points and von Braun appeared in the same turn with
//! zero points left. Keep both currencies available for other purchases.
//! Leave a Scientist in play when the expected return includes a full
//! Eureka on the fixed launch path. Schrödinger on 202614Z t136 gave
//! Rocketry, Lasers and Guidance Systems.
//! Once the banked points meet the live cost the bridge
//! sends `gp_pass` naming that individual, or claims them when no rival can
//! (`advanced/passed_person_needs_a_taker.rs`). The space people themselves,
//! and everyone outside the pool, are untouched. "Seen leaving": the gene
//! remembers each class's last live offer across frames, and a space person
//! replaced on offer by someone else has been claimed. The memory lives in
//! the `--serve` decider for the whole game. A decider restart forgets it, and
//! the worst that does is wait out one person after the space people have
//! gone. Headless games never
//! fire it, because the mirror's live offer individual is empty there. Off,
//! nothing changes.
use super::passed_person_needs_a_taker::UnwantedPerson;
use super::{AdvancedAi, VictoryTarget};
use crate::game::Game;

/// The space-race people, by class, in mirror spelling: the four
/// `space-people-call-the-projects` reads.
const SPACE_PEOPLE: [(&str, &str); 4] = [
    ("engineer", "wernher_von_braun"),
    ("engineer", "sergei_korolev"),
    ("scientist", "stephanie_kwolek"),
    ("scientist", "carl_sagan"),
];

/// The non-space Atomic and Information era Engineers and Scientists of
/// Gathering Storm and its packs (`GreatPeople_*.xml`, Babylon's Kenzo
/// Tange). These are the people whose recruitment emptied the bank right
/// before a space person in the games above.
const WAITED_OUT: [(&str, &str); 10] = [
    ("engineer", "jane_drew"),
    ("engineer", "john_a_roebling"),
    ("engineer", "charles_correa"),
    ("engineer", "joseph_paxton"),
    ("engineer", "kenzo_tange"),
    ("scientist", "erwin_schrodinger"),
    ("scientist", "janaki_ammal"),
    ("scientist", "mary_leakey"),
    ("scientist", "margaret_mead"),
    ("scientist", "abdus_salam"),
];

/// The classes this gene reads, and their host class types.
const CLASSES: [(&str, &str); 2] = [
    ("engineer", "GREAT_PERSON_CLASS_ENGINEER"),
    ("scientist", "GREAT_PERSON_CLASS_SCIENTIST"),
];

/// One class's decision: the host class type, the host individual type
/// (`GREAT_PERSON_INDIVIDUAL_*`) and what to do about them.
pub type SpacePersonWait = (&'static str, String, UnwantedPerson);

impl AdvancedAi {
    /// The classes whose offer the seat should pass on now, when the gene is
    /// on. Updates the across-frame memory of space people seen leaving the
    /// offer, so it takes `&mut self`. Empty when off. See the module.
    pub fn space_person_waits(&mut self, g: &Game, pid: usize) -> Vec<SpacePersonWait> {
        if !(self.space_person_is_worth_the_wait || self.large_no_barbarians_planning_game(g)) {
            return Vec::new();
        }
        self.note_space_person_offers(g, pid);
        CLASSES
            .iter()
            .filter_map(|&(kind, class)| {
                let individual = self.waited_space_offer(g, pid, kind)?;
                Some((
                    class,
                    format!(
                        "GREAT_PERSON_INDIVIDUAL_{}",
                        individual.to_ascii_uppercase()
                    ),
                    Self::unwanted_person(g, pid, kind),
                ))
            })
            .collect()
    }

    /// Remember each class's live offer; a space person the host has replaced
    /// with someone else is gone. A frame with no offer (an exhausted class,
    /// or a frame without the field) neither clears nor marks anything.
    fn note_space_person_offers(&mut self, g: &Game, pid: usize) {
        for &(kind, _) in &CLASSES {
            let Some(now) = g.live_great_person_offer_individual(pid, kind) else {
                continue;
            };
            let replaced = self
                .space_person_last_offers
                .get(kind)
                .filter(|last| last.as_str() != now)
                .and_then(|last| {
                    SPACE_PEOPLE
                        .iter()
                        .find(|&&(k, name)| k == kind && name == last.as_str())
                        .map(|&(_, name)| name)
                });
            if let Some(name) = replaced {
                self.space_people_gone.insert(name);
            }
            self.space_person_last_offers.insert(kind, now.to_string());
        }
    }

    /// One decision for both the spending plan and the final host orders.
    /// Planning precedes the bridge's memory update. If the new person
    /// replaced our last space specialist, release the bank immediately.
    pub(super) fn waited_space_offer<'a>(
        &self,
        g: &'a Game,
        pid: usize,
        kind: &str,
    ) -> Option<&'a str> {
        let large_nobarb = self.large_no_barbarians_planning_game(g);
        let races_space = self.raced_target() == Some(VictoryTarget::Science)
            || (large_nobarb
                && self.victory_target.is_none()
                && (self.science_endgame_lane_committed(g, pid) || self.science_drive_active()));
        if !(self.space_person_is_worth_the_wait || large_nobarb)
            || !matches!(kind, "engineer" | "scientist")
            || !races_space
        {
            return None;
        }
        let now = g.live_great_person_offer_individual(pid, kind)?;
        let idle_engineer =
            (kind, now) == ("engineer", "shah_jahan") && Self::can_pass_on_shah_jahan(g, pid);
        if (!idle_engineer && !WAITED_OUT.contains(&(kind, now)))
            || (kind == "scientist" && self.launch_eureka_expected(g, pid, now))
        {
            return None;
        }
        let last = self.space_person_last_offers.get(kind).map(String::as_str);
        SPACE_PEOPLE
            .iter()
            .any(|&(k, name)| {
                k == kind && Some(name) != last && !self.space_people_gone.contains(name)
            })
            .then_some(now)
    }

    /// In Series 5 Games 5 and 10 the seat spent 425 Engineer points on
    /// Shah Jahan, never saw a place to use him, and saw Korolev next turn.
    /// Keep every queued wonder. Only bank the points after Industrialization
    /// when a rival can reach the full price by next turn at its public rate.
    fn can_pass_on_shah_jahan(g: &Game, pid: usize) -> bool {
        let player = &g.players[pid];
        if !player.techs.contains(&crate::name!("industrialization")) {
            return false;
        }
        let price = g.gp_cost(pid, "engineer");
        let Some(rivals) = player
            .live_great_person_rival_points
            .as_ref()
            .and_then(|market| market.get("engineer"))
        else {
            return false;
        };
        if !rivals.iter().any(|[points, rate]| points + rate >= price) {
            return false;
        }
        g.cities.with_ids_for_owner(pid, |cities| {
            !cities.is_empty()
                && !cities
                    .iter()
                    .flat_map(|id| &g.cities[id].queue)
                    .any(|item| matches!(item, crate::game::Item::Wonder { .. }))
        })
    }

    /// The host draws three Atomic or Information Eurekas for Schrödinger
    /// and grants all remaining Information Eurekas for Salam. Count a hit
    /// only where the observed price can still absorb the full credit.
    /// Satellites and Nanotechnology cover the fixed launch prerequisites.
    /// Do not assume which branch will reach a hidden Future technology.
    fn launch_eureka_expected(&self, g: &Game, pid: usize, individual: &str) -> bool {
        let first_era = match individual {
            "erwin_schrodinger" => 6,
            "abdus_salam" => 7,
            _ => return false,
        };
        if g.live_great_person_offer_blocker(pid, "scientist")
            .is_some()
        {
            return false;
        }
        let player = &g.players[pid];
        let (mut pool, mut useful) = (0, 0);
        for (&tech, entry) in g.rules.techs.iter() {
            if !(first_era..=7).contains(&entry.era)
                || player.techs.contains(&tech)
                || player.boosted_techs.contains(&tech)
            {
                continue;
            }
            pool += 1;
            if (self.tech_leads_to(g, tech.as_str(), "satellites")
                || self.tech_leads_to(g, tech.as_str(), "nanotechnology"))
                && g.host_remaining_research_cost(pid, tech)
                    .is_some_and(|left| left > 0.0 && left >= g.node_boost_credit(pid, tech, true))
            {
                useful += 1;
            }
        }
        // Estimate one or more useful draws without replacement.
        let draws = if first_era == 6 { pool.min(3) } else { pool };
        pool > 0 && useful * draws >= pool
    }
}

#[cfg(test)]
#[path = "space_person_is_worth_the_wait/tests.rs"]
mod tests;
