//! `bleeding-city-draws-a-new-governor`: a Governor title appoints a new
//! Governor into an ungoverned city of ours that is bleeding Loyalty, before
//! it deepens a tree.
//!
//! `strategic_governors` builds deep: every Governor takes two promotions
//! before the next is appointed, and after three it finishes their trees
//! before it widens again. The live seats therefore hold two or three
//! Governors, and a city that starts to bleed Loyalty has none to answer it:
//! `reassign_governor_for_loyalty` can only move one of those few, and a moved
//! Governor leaves its own city and takes its establishment turns again.
//!
//! **Why (live, this host, 12-11/12-12, T11/T12 Prince to Immortal).** Every
//! run held 2-3 Governors at t150 on 8-14 titles, against 8-15 cities. An
//! established Governor is worth +8 Loyalty a turn to its city
//! (`Game::city_loyalty_per_turn`), whoever it is. Of the 59 cities we lost
//! in those runs, 34 flipped on Loyalty, none with a Governor. In Immortal
//! `civvis-t12-20261211T230945Z` (continued) five cities held 100 Loyalty for
//! 80 turns and flipped within 20 turns of a Dark Age (t158), bleeding -8,
//! -7, -7, -2 and -9 a turn: +8 holds four of the five. That seat held 2
//! Governors on 9 titles and spent its ninth, at t158, on the Defender's
//! sixth promotion.
//!
//! **The gene.** At the top of each title in `strategic_governors`, once a
//! Governor holds its two-promotion foundation: when an ungoverned city of
//! ours bleeds Loyalty (`BasicAi::city_bleeds_loyalty`: it flips within 25
//! turns at its rate) and an unappointed Governor remains, the title appoints
//! the one that establishes soonest into the bleeding city with the least
//! Loyalty. Otherwise the stock order runs unchanged. Off, nothing changes.
//!
//! **Not the broad version.** Appointing a new Governor into every ungoverned
//! city before any tree deepens (screened as `governor-roster-widens-first`,
//! live genome, seeds 99352500-05, 18 seats on and 18 off) cost score share
//! (z -2.01), cities (10.8 against 12.3) and techs (52.9 against 58.3) at an
//! equal win rate: the deep promotions are worth more than more base titles.
//! This version spends a title differently only while a city is bleeding.

use super::*;

impl AdvancedAi {
    /// See the module. True when it appointed a Governor.
    pub(super) fn bleeding_city_draws_a_governor(
        &self,
        g: &mut Game,
        pid: usize,
        priority: &[&'static str],
    ) -> bool {
        if !self.bleeding_city_draws_a_new_governor {
            return false;
        }
        let roster = &g.players[pid].governor_roster;
        if !roster.values().any(|state| state.promotions.len() >= 2) {
            return false;
        }
        let governed: BTreeSet<u32> = roster.values().filter_map(|state| state.city).collect();
        let Some(city) = g
            .player_city_ids(pid)
            .into_iter()
            .filter(|cid| !governed.contains(cid))
            .filter(|cid| crate::ai::BasicAi::city_bleeds_loyalty(g, &g.cities[cid]))
            .min_by(|left, right| {
                g.cities[left]
                    .loyalty
                    .total_cmp(&g.cities[right].loyalty)
                    .then(left.cmp(right))
            })
        else {
            return false;
        };
        let Some(governor) = priority
            .iter()
            .copied()
            .filter(|name| !roster.contains_key(*name))
            .filter_map(|name| {
                g.rules
                    .governors
                    .get(name)
                    .map(|spec| (name, spec.establish_turns))
            })
            .min_by_key(|(_, turns)| *turns)
            .map(|(name, _)| name)
        else {
            return false;
        };
        if g.apply(
            pid,
            &Action::AppointGovernor {
                governor: Name::new(governor),
                city,
            },
        )
        .is_err()
        {
            return false;
        }
        let bleeding = &g.cities[&city];
        let rate = g.city_loyalty_per_turn(bleeding);
        think!(self.journal(), Government, Decision, "Posting {} to {}", plain(governor), bleeding.name;
               "bleeding-city-draws-a-new-governor: {} holds no Governor and bleeds Loyalty \
                ({:.0} at {rate:+.1} a turn); an established Governor adds 8 a turn; {} Governors now",
               bleeding.name, bleeding.loyalty, g.players[pid].governor_roster.len());
        true
    }
}

#[cfg(test)]
#[path = "bleeding_city_draws_a_new_governor/tests.rs"]
mod tests;
