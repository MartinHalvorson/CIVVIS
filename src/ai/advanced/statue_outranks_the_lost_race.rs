//! `statue-outranks-the-lost-race`: while our own space race trails a rival,
//! the Statue of Liberty's four Diplomatic points go back to the head of the
//! city our space race had taken over.
//!
//! ## Why
//!
//! Of the 17 six-player live games with the Diplomatic victory on that ended
//! 2026-12-01..05, 10 were lost, and 9 of those ended on 16 to 18 of the
//! twenty points. In 7 of the 9 we never built the Statue of Liberty, whose
//! four points would have reached twenty. Every one of the 7 was lost to a
//! rival's Science (6) or Culture (1) victory at t176-t203.
//!
//! T11 civvis-t11-20261204T234201Z (Lv 8 Deity Maya, all victories, Science
//! lane) lost to the Cree's Science victory at t179 on 16 points:
//! - Civil Engineering landed at t126 and the Statue was on Chichen Itza's
//!   menu from t128 to the end: about 620 Production, 11 turns at 57 a turn.
//!   We held 13 points from t133 and 16 from t153, so the Statue landing
//!   by t153 was the twenty.
//! - t128-t143: `diplo-seat-wonder-claim` claimed it every turn and
//!   `launch-pad-holds-its-queue` put the first Spaceport back at the head
//!   every turn, 16 times "statue of liberty waits". We knew 41 techs to
//!   the Cree's 61.
//! - t145-t179: the pad stood and the science endgame ran Chichen Itza's
//!   queue: Earth Satellite (t150), Moon Landing (t162), Mars Colony (t172),
//!   with the Cree's Exoplanet Expedition in flight from t155. The claim
//!   passed over the city every turn without a line, because
//!   `culture_theater_may_defer` defers no project at a head.
//!
//! The claim's own Science-seat rule says why the Statue is claimed at all:
//! "a lost Science race is when this seat most needs the points"
//! (`science-seat-builds-the-statue`). The space writers that run after it
//! did not read the race.
//!
//! ## What the gene does
//!
//! A late production writer, run after the space holds
//! (`launch-pad-holds-its-queue`, `every-pad-holds-its-queue`,
//! `satellite-holds-the-pad`) and the science endgame's schedule, and just
//! before `diplo-seat-statue-is-the-finisher`'s hold. While our space race
//! trails ([`AdvancedAi::our_space_race_trails`]: a met rival has landed more
//! space projects than we have, or as many while knowing more techs), no
//! city of ours already has a Diplomatic-point wonder at its head, and a
//! city whose head is a Spaceport or a space project could be offered the
//! Statue by `diplo-seat-wonder-claim` (`diplo_wonder_item`: the claim's lane
//! switches, its 30-turn bar, its threatened-city rule and the finisher's
//! held wonder all apply), the best such city (the claim's own ranking)
//! puts the Statue at the head. The space item keeps its progress and
//! resumes once the Statue lands. The writer leaves alone a city that is the
//! plan's threatened city, was attacked in the last
//! [`STATUE_RACE_ATTACK_MEMORY`] turns or can be struck next turn, and a head
//! the host finishes this turn. A Statue the finisher holds at its last turn
//! is not offered, so the finisher's own writer keeps it.
//!
//! A seat that leads the space race keeps every space hold. Off, nothing
//! runs. Journal: "statue-outranks-the-lost-race:".

use super::diplo_wonder_claim::{
    diplo_wonder_ranks_before, diplomatic_points, SCIENCE_SEAT_WONDER_POINTS,
};
use super::*;

/// Turns since the city was last attacked under which the writer leaves its
/// queue to the defence: the space holds' memory.
pub(super) const STATUE_RACE_ATTACK_MEMORY: u32 = 4;

/// The projects of the space race, laser stations included: what the
/// science endgame and the satellite hold put at a pad city's head.
const SPACE_RACE_PROJECTS: [&str; 6] = [
    "launch_earth_satellite",
    "launch_moon_landing",
    "launch_mars_colony",
    "exoplanet_expedition",
    "terrestrial_laser_station",
    "lagrange_laser_station",
];

impl AdvancedAi {
    /// Whether a met major rival is ahead of our space race: more space
    /// projects landed than ours, or as many while it knows more techs.
    pub(super) fn our_space_race_trails(g: &Game, pid: usize) -> bool {
        let ours = Self::science_denial_stages(g, pid);
        let our_techs = g.players[pid].techs.len();
        g.players.iter().any(|rival| {
            rival.id != pid
                && rival.alive
                && !rival.is_minor
                && !rival.is_barbarian
                && !g.same_team(pid, rival.id)
                && g.has_met(pid, rival.id)
                && {
                    let theirs = Self::science_denial_stages(g, rival.id);
                    theirs > ours || (theirs == ours && rival.techs.len() > our_techs)
                }
        })
    }

    /// Whether `item` is our space race's: a Spaceport or a space project.
    pub(super) fn space_race_item(g: &Game, item: &Item) -> bool {
        match item {
            Item::Project { project } => SPACE_RACE_PROJECTS.iter().any(|name| *project == *name),
            Item::District { district, .. } => g.district_family(*district) == "spaceport",
            _ => false,
        }
    }

    /// See the module. Exact no-op with the gene off.
    pub(super) fn statue_outranks_the_lost_race(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) {
        if !self.statue_outranks_the_lost_race
            || self.base.minor
            || self.base.barb
            || !g.victory_conditions.diplomatic
            || !Self::our_space_race_trails(g, pid)
        {
            return;
        }
        let city_ids = g.player_city_ids(pid);
        if city_ids.iter().any(|cid| {
            g.cities[cid]
                .queue
                .first()
                .is_some_and(|head| diplomatic_points(g, head) > 0.0)
        }) {
            return;
        }
        let visible = g.player_vision_frame(pid);
        let mut best: Option<(f64, f64, f64, u32, Item, Item)> = None;
        for cid in city_ids {
            let city = &g.cities[&cid];
            let Some(head) = city.queue.first() else {
                continue;
            };
            if !Self::space_race_item(g, head) {
                continue;
            }
            let attacked = city.last_attacked > 0
                && g.turn.saturating_sub(city.last_attacked) <= STATUE_RACE_ATTACK_MEMORY;
            if plan.threatened_city == Some(cid)
                || attacked
                || Self::imminent_city_attack(g, pid, cid, &visible)
            {
                continue;
            }
            // The head the host finishes this turn keeps its turn.
            if g.host_production_turns(cid, head)
                .is_some_and(|turns| turns.is_finite() && turns > 0.0 && turns <= 1.0)
            {
                continue;
            }
            let head = head.clone();
            let Some((item, points, turns)) = self.diplo_wonder_item(g, pid, cid, plan) else {
                continue;
            };
            if points < SCIENCE_SEAT_WONDER_POINTS {
                continue;
            }
            let production = g.city_yields(cid).production;
            if best
                .as_ref()
                .is_none_or(|(old_points, old_turns, old_production, old_city, ..)| {
                    diplo_wonder_ranks_before(
                        (points, turns, production, cid),
                        (*old_points, *old_turns, *old_production, *old_city),
                    )
                })
            {
                best = Some((points, turns, production, cid, item, head));
            }
        }
        let Some((points, turns, _, cid, item, head)) = best else {
            return;
        };
        if g.apply(
            pid,
            &Action::Produce {
                city: cid,
                item: item.clone(),
            },
        )
        .is_ok()
        {
            think!(self.journal(), Cities, Decision,
                "{} puts the {} ahead of our space race", g.cities[&cid].name, Self::plain_item(&item);
                "statue-outranks-the-lost-race: a rival leads the space race; {points:.0} of the \
                 twenty points in {turns:.1} turns, ahead of {} (it keeps its progress)",
                Self::plain_item(&head));
        }
    }
}

#[cfg(test)]
mod tests;
