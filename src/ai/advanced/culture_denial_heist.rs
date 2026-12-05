//! `culture-denial-heist`: a culture race is answered with the spies too.
//!
//! The science genes post a spy to every pad of a decisive space racer and run
//! Disrupt Rocketry there. A culture winner had no espionage answer at all, and
//! the board could not have sent one: the mirror carries only OUR Great Works,
//! so a rival city's `spy_city_has_stealable_work` always read false and the
//! Great Work heist was never a legal mission live.
//!
//! Today's eight culture losses (civvis-20261008T*, victory 3): the host
//! listed the heist on a spy's menu in seven of them, for 2-15 turns each, and
//! in the WINNER's city in three — St. Petersburg 14 turns (T062856Z, Russia
//! won at 160), Tokyo 12 (T083432Z, Japan at 169), Mistahi-Sipihk 8
//! (T090439Z, Cree at 145). Not one heist was sent. In the other four the spy
//! sat in a city of a rival that did not win. In all eight we captured none
//! of the winner's cities, held neither open borders nor a trade route with
//! it, and its power was within 0.5-1.4 times ours in five of them, so a war
//! was not the answer the seat had either.
//!
//! **What a heist is worth.** One Great Work's Tourism (two to four, more in
//! a themed building) out of the 200-450 a turn these winners made. This gene
//! takes the lever the host offers; it is not expected to turn a race on its
//! own.
//!
//! Read the culture race for the spy network independently of an army's lane.
//! None of the 208 native Deity games in the 2026-11-27 Continents cohort were
//! assigned Domination. In its 17 Culture losses, eight had a legal heist in
//! the winner's cities. Five spies took Gain Sources on the first such frame
//! instead. The previous rule borrowed the Domination army's target predicate,
//! so arming the gene could not name those rivals in those games.
//!
//! - **Legal.** The host's menu makes the heist a legal mission
//!   (`Game::heist_reads_the_host_menu`).
//! - **Heist.** In such a rival's city the heist is run whenever it is
//!   offered after training. Skip training only if the known clock leaves
//!   time for this plausible heist but not both operations. Do not displace
//!   a decisive Science spy's pad or treat a host's no-path as a deadline.
//! - **Posting.** Every explored, standing Theater Square city of such a rival
//!   is worth [`CULTURE_HEIST_ASSIGN_PRIORITY`] to a spy while no other spy of
//!   ours holds it — below a decisive space racer's pad.
//! - **Repost.** An idle spy in a foreign city that is no such city, or one
//!   another spy of ours already holds, leaves for the nearest free one —
//!   unless the host offers the heist where it stands.

use std::collections::BTreeSet;

use super::AdvancedAi;
use crate::game::{Action, Game};
use crate::think;

/// Added to a posting at a free Theater Square city of a culture-clock
/// rival. Under `science-denial-every-pad`'s 1,500, so a launch pad keeps
/// first call on the network; well over the stock table's Culture 140.
pub(crate) const CULTURE_HEIST_ASSIGN_PRIORITY: i32 = 700;
const HEIST_MIN_VISITORS: i64 = 12;
const HEIST_MIN_BAR: i64 = 20;
const HEIST_POSTING_CLOCK: u32 = 40;
const HEIST_RUSH_MIN_ODDS: f64 = 0.25;

impl AdvancedAi {
    /// The rivals whose Great Works are a target. Empty with the gene off.
    pub(crate) fn culture_heist_targets(&self, g: &Game, pid: usize) -> BTreeSet<usize> {
        if !self.culture_denial_heist || !g.victory_conditions.culture {
            return BTreeSet::new();
        }
        let rivals = || {
            g.players
                .iter()
                .filter(|rival| {
                    rival.id != pid
                        && rival.alive
                        && !rival.is_minor
                        && !rival.is_barbarian
                        && !rival.is_free_city
                        && !g.same_team(pid, rival.id)
                        && g.has_met(pid, rival.id)
                })
                .map(|rival| rival.id)
        };
        let mut targets: BTreeSet<_> = rivals()
            .filter(|rival| self.culture_clock_rival(g, *rival))
            .collect();
        // Arm one additional credible Culture leader, regardless of our lane
        // or which of its own victory clocks happens to be highest.
        let leading = rivals()
            .filter(|rival| !g.are_allied(pid, *rival))
            .filter_map(|rival| {
                let visitors = g.foreign_tourists(rival);
                let bar = g
                    .observed_culture_target(rival)
                    .map(|required| (required - 1).max(1))
                    .unwrap_or_else(|| {
                        g.players
                            .iter()
                            .filter(|p| {
                                p.id != rival
                                    && p.alive
                                    && !p.is_minor
                                    && !p.is_barbarian
                                    && !p.is_free_city
                            })
                            .map(|p| g.domestic_tourists(p.id))
                            .max()
                            .unwrap_or_default()
                    });
                if visitors < HEIST_MIN_VISITORS || bar < HEIST_MIN_BAR {
                    return None;
                }
                let share = 100 * visitors / bar;
                let turns = self
                    .projected_culture_finish(g, rival)
                    .filter(|turns| *turns <= f64::from(g.standard_duration(HEIST_POSTING_CLOCK)));
                if share < 50 && (share < 40 || turns.is_none()) {
                    return None;
                }
                // The visible bar is incomplete, but a passed bar with no
                // usable clock is not evidence of a spy window. The Kongo
                // heist first appeared three turns from defeat, already above
                // the bar. Do not replace another job with new training then.
                if share >= 100 && turns.is_none_or(|n| n <= f64::from(g.standard_duration(4))) {
                    return None;
                }
                let soon = turns.map_or(0, |n| {
                    1 + g
                        .standard_duration(HEIST_POSTING_CLOCK)
                        .saturating_sub(n.ceil() as u32)
                });
                Some((soon, share, visitors, std::cmp::Reverse(rival)))
            })
            .max();
        if let Some((_, _, _, std::cmp::Reverse(rival))) = leading {
            targets.insert(rival);
        }
        targets
    }

    /// The cities of `targets` a heist is run from: each one with a standing
    /// Theater Square we have explored.
    pub(crate) fn culture_heist_cities(
        g: &Game,
        pid: usize,
        targets: &BTreeSet<usize>,
    ) -> BTreeSet<u32> {
        let explored = &g.players[pid].explored;
        targets
            .iter()
            .flat_map(|rival| g.player_city_ids(*rival))
            .filter(|cid| {
                g.cities[cid].districts.iter().any(|(district, position)| {
                    g.district_family(*district) == "theater_square"
                        && explored.contains(position)
                        && g.map.get(*position).is_some_and(|tile| !tile.pillaged)
                })
            })
            .collect()
    }

    /// What posting `spy` to `cid` is worth under the gene:
    /// [`CULTURE_HEIST_ASSIGN_PRIORITY`] for a heist city no other spy of
    /// ours holds, nothing elsewhere or with the gene off (`cities` empty).
    pub(crate) fn culture_heist_assignment_bonus(
        g: &Game,
        pid: usize,
        spy: u32,
        cities: &BTreeSet<u32>,
        cid: u32,
    ) -> i32 {
        Self::unheld_spy_target_bonus(g, pid, spy, cities, cid, CULTURE_HEIST_ASSIGN_PRIORITY)
    }

    /// The free heist city an idle `spy` standing in a foreign city should
    /// leave for: when its city is no heist city of a target, or another spy
    /// of ours holds it. A spy the host offers the heist to stays.
    pub(crate) fn culture_heist_repost(
        g: &Game,
        pid: usize,
        spy: u32,
        current_city: Option<u32>,
        cities: &BTreeSet<u32>,
    ) -> Option<u32> {
        Self::spy_repost_to_free_target(g, pid, spy, current_city, cities, "great_work_heist")
    }

    /// The heist to run for `spy` in a target's city, if one is legal.
    pub(crate) fn culture_heist_action(
        g: &Game,
        pid: usize,
        spy: u32,
        targets: &BTreeSet<usize>,
    ) -> Option<Action> {
        let here = g.spies.get(&spy)?.city?;
        if !targets.contains(&g.cities.get(&here)?.owner) {
            return None;
        }
        g.legal_spy_actions(pid, spy).into_iter().find(
            |action| matches!(action, Action::SpyMission { mission, .. } if mission == "great_work_heist"),
        )
    }

    /// Send a legal, plausible heist now only if the credible deadline
    /// excludes an intervening training operation. Do not rush a job that
    /// would complete in the victory turn itself.
    pub(super) fn culture_heist_before_training(
        &self,
        g: &Game,
        spy: u32,
        targets: &BTreeSet<usize>,
        legal: &[Action],
    ) -> Option<Action> {
        let agent = g.spies.get(&spy)?;
        let victim = g.cities.get(&agent.city?)?.owner;
        if !targets.contains(&victim) || agent.level >= 2 {
            return None;
        }
        let turns = self.projected_culture_finish(g, victim)?;
        let heist = g.spy_mission_duration(agent, "great_work_heist")?;
        let train = g.spy_mission_duration(agent, "gain_sources")?;
        if turns <= f64::from(heist)
            || turns > f64::from(heist + train)
            || !legal.iter().any(|action| {
                matches!(action,
                Action::SpyMission { mission, .. } if mission == "gain_sources")
            })
        {
            return None;
        }
        let action = legal.iter().find(|action| {
            matches!(action,
            Action::SpyMission { mission, .. } if mission == "great_work_heist")
        })?;
        let Action::SpyMission { target, .. } = action else {
            return None;
        };
        let mission = crate::game::SpyMission {
            kind: "great_work_heist".to_string(),
            city: agent.city?,
            target: *target,
            started: g.turn,
            ends: g.turn + heist,
        };
        let odds = g
            .host_unit_facts
            .get(&spy)
            .and_then(|facts| facts.spy_targets.as_ref())
            .and_then(|quotes| quotes.get("great_work_heist"))
            .filter(|quote| quote.pos == *target)
            .and_then(|quote| quote.success)
            .unwrap_or_else(|| g.spy_success_chance(spy, &mission));
        (odds >= HEIST_RUSH_MIN_ODDS).then(|| action.clone())
    }

    /// The journal line for a heist this gene sent.
    pub(crate) fn culture_heist_note(&self, g: &Game, spy: u32) {
        let Some(city) = g
            .spies
            .get(&spy)
            .and_then(|spy| spy.city)
            .and_then(|cid| g.cities.get(&cid))
        else {
            return;
        };
        think!(self.journal(), Military, Decision,
               "Stealing a Great Work from {}", city.name;
               "culture-denial-heist: {} is racing to a Culture Victory; each work taken is Tourism it no longer makes",
               g.players[city.owner].civ;
               city.pos);
    }
}

#[cfg(test)]
mod tests;
