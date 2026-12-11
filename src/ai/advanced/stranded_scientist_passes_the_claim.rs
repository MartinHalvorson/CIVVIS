//! `stranded-scientist-passes-the-claim`: when the Great Scientist on offer
//! is one the seat cannot use, the live bridge PASSES on them (Civilization
//! VI's own Pass button) instead of letting the host hand them over, so the
//! banked points wait for the next scientist.
//!
//! **Why (live T11, 2026-12-05).** `stranded-scientist-frees-the-queue`
//! (PR #6708, armed 15:14Z) stopped the activation paths for Margaret Mead
//! and Mary Leakey, and it was force-on in all eight games the reviewer
//! flagged afterwards, yet the two still stood idle for 25-100 turns: Mead in
//! 172005Z (t164-t250) and 181048Z (t147-t250), Leakey in 172005Z, 185601Z,
//! 190633Z (t144-t250) and 192041Z. Freeing the queue never reached the
//! cause, which is how they were recruited. CIVVIS never ordered Leakey: the
//! mirror's `can_activate_current_great_person` withholds a recruit nobody
//! can activate. But a human seat with the points gets the
//! `ENDTURN_BLOCKING_CLAIM_GREAT_PERSON` prompt ("choose whether to accept
//! them or pass on them"), the control mod's blocker ladder forfeits it with
//! a forced end turn, and the host then claims the person anyway. Every
//! Leakey arrival is the turn after such a forfeit: 190633Z t143 -> t144,
//! 185601Z t125 -> t126, 192041Z t144 -> t145, 172005Z t174 -> t175. Each
//! one spent a full scientist's points (Leakey's offer cost the same as
//! Schrodinger's) on a person who then never acted, while the next scientist
//! (Schrodinger, Salam) went to a rival who out-researched us 340 to 113.
//!
//! **What Pass does.** `PlayerOperations.REJECT_GREAT_PERSON` (shipped
//! `GreatPeoplePopup.lua:897-902`, guarded by `CanRejectPerson`) costs a
//! fraction of the points (`GetRejectCost`) and keeps the rest; the person
//! stays on the timeline for the rivals, and once one of them takes the
//! person our banked points meet the next scientist.
//!
//! **What the gene does.** While the scientist offered to the seat is
//! - Margaret Mead and every known foreign Campus belongs to a major we are
//!   at war with or have not met (`foreign-site-buys-the-open-border`'s
//!   `NoSeller` reading: no site is reachable and no Open Borders seller
//!   exists), or
//! - Mary Leakey, the seat's active victory target is not Culture, and the
//!   seat holds no Artifact (her 350 Science per Artifact pays nothing),
//!
//! the bridge drops any recruit or patronage order for the class and, once
//! the banked points meet the live cost, sends `gp_pass` naming that exact
//! individual. The mod passes only if the host's current offer is that
//! individual and `CanRejectPerson` agrees. Anyone else, or either person
//! with a use, is untouched. Headless games never fire it: the mirror's live
//! offer individual is empty there. Off, nothing changes.
//!
//! **Version 2, `stranded-scientist-passes-the-claim-2` (bench fixer,
//! 2026-12-11).** v1 was force-on in the five T11 Lv 8 duels the reviewer
//! flagged next, and fired there (Mead/Leakey `gp_pass` rows), but the idle
//! people had changed: the host's `CLAIM_GREAT_PERSON` prompt was forfeited
//! and the host handed us a person the ruleset will not let act.
//! - Hildegard of Bingen (`ActionRequiresCompletedDistrictType`
//!   `DISTRICT_HOLY_SITE`): 001733Z forfeit t68, ours t69, our first Holy
//!   Site placed t82, activated t114; 054055Z forfeit t60, ours t61, Holy
//!   Site placed t112, activated t121.
//! - Stephanie Kwolek (needs a Spaceport) in games with the technology
//!   victory off, where no space project or Spaceport can ever be built:
//!   001733Z forfeit t177, ours t178, idle to t250; 010236Z forfeit t162,
//!   ours t163, idle to t213. Carl Sagan the same in 021544Z (held as
//!   `reserved_space_boost` t168-t243, technology off, launches 0/4).
//!
//! v2 carries v1 and also passes on
//! - Hildegard while the seat has no Holy Site: none built, none placed, none
//!   queued in any city;
//! - the four space-race people (Kwolek, Sagan, and the Engineers von Braun
//!   and Korolev, whose whole effect is Production toward space projects)
//!   while the technology victory is disabled.
//! Charles Darwin (on or beside a natural wonder) is left alone: 051452Z did
//! use him, once passage opened.
use super::AdvancedAi;
use crate::game::{Game, Item};

/// The class v1 reads. Only Great Scientists were left stranded.
const KIND: &str = "scientist";

impl AdvancedAi {
    /// The individual the seat should pass on now, when the gene is on: the
    /// offered scientist's host type (`GREAT_PERSON_INDIVIDUAL_*`), and
    /// whether the claim is due (banked points at or above the live cost).
    /// `None` when the offer is anyone the seat can use.
    pub fn stranded_scientist_to_pass(&self, g: &Game, pid: usize) -> Option<(String, bool)> {
        self.stranded_person_to_pass(g, pid, KIND)
    }

    /// [`Self::stranded_scientist_to_pass`] for any class `kind` (mirror
    /// spelling, `"scientist"` or `"engineer"`). v1 reads only Scientists;
    /// v2 adds the people the game's own settings strand, see the module.
    pub fn stranded_person_to_pass(
        &self,
        g: &Game,
        pid: usize,
        kind: &str,
    ) -> Option<(String, bool)> {
        let v2 = self.stranded_scientist_passes_the_claim_2;
        if !(self.stranded_scientist_passes_the_claim || v2) {
            return None;
        }
        let individual = g.live_great_person_offer_individual(pid, kind)?;
        let stranded = (kind == KIND && self.stranded_scientist_offer(g, pid, individual))
            || (v2 && Self::stranded_by_the_settings(g, pid, kind, individual));
        if !stranded {
            return None;
        }
        let points = g.players[pid].gpp.get(kind).copied().unwrap_or(0.0);
        let due = points + f64::EPSILON >= g.gp_cost(pid, kind);
        Some((
            format!(
                "GREAT_PERSON_INDIVIDUAL_{}",
                individual.to_ascii_uppercase()
            ),
            due,
        ))
    }

    /// Whether `individual` (mirror spelling) offered to `pid` has no use the
    /// seat can reach.
    fn stranded_scientist_offer(&self, g: &Game, pid: usize, individual: &str) -> bool {
        match individual {
            "margaret_mead" => Self::foreign_campus_has_no_seller(g, pid),
            "mary_leakey" => {
                !self.base.activation_serves_the_culture_lane
                    && g.players[pid]
                        .counters
                        .get("great_work:artifact")
                        .copied()
                        .unwrap_or(0)
                        <= 0
            }
            _ => false,
        }
    }

    /// v2: whether `individual` of `kind` can never act in this game, or not
    /// before the seat starts a Holy Site.
    fn stranded_by_the_settings(g: &Game, pid: usize, kind: &str, individual: &str) -> bool {
        match (kind, individual) {
            ("scientist", "stephanie_kwolek" | "carl_sagan")
            | ("engineer", "wernher_von_braun" | "sergei_korolev") => !g.victory_conditions.science,
            ("scientist", "hildegard_of_bingen") => !Self::seat_has_a_holy_site(g, pid),
            _ => false,
        }
    }

    /// Whether any of `pid`'s cities holds a Holy Site, a placed one still
    /// being built, or one in its queue.
    fn seat_has_a_holy_site(g: &Game, pid: usize) -> bool {
        let family = crate::name!("holy_site");
        g.cities
            .values()
            .filter(|city| city.owner == pid)
            .any(|city| {
                g.city_has_district_or_foundation_family(city, family)
                    || city.queue.iter().any(|item| {
                        matches!(item, Item::District { district, .. }
                            if g.district_family(*district).as_str() == "holy_site")
                    })
            })
    }
}

#[cfg(test)]
#[path = "stranded_scientist_passes_the_claim/tests.rs"]
mod tests;
