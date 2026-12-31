//! `spies-mass-on-the-leading-racer`: once the leading space racer has
//! landed a space project, a Spy standing in another racer's city leaves for
//! a free city of the leader with a Spaceport we have seen standing.
//!
//! **Why (live 6-player Deity, 2026-12-08..15).** 108 of our 178 games were
//! lost to a rival's Science victory, at a median turn 189. The winner landed
//! the Satellite at a median 143, the Moon at 148, Mars at 162 and the
//! Exoplanet at 173. Our Spies ran Disrupt Rocketry 584 times in those games
//! (326 succeeded), but 361 runs (62%) hit a rival that did not win, and in
//! 180 of those the eventual winner already led the space race. In 28 of the
//! 92 games with a disruption, none hit the winner. Each success on the winner
//! after its first launch went with 3.1 more turns to its victory, against
//! 0.6 for a success on another rival (least squares over the 108 games). In
//! 14 of the 55 losses on our Science lane we had landed three or four
//! projects ourselves, eight of them with our Exoplanet in flight.
//!
//! `racer-keeps-the-spies` already posts an idle Spy to the leader, but a Spy
//! in another racer's city stays wherever this seat can run the Disrupt
//! Rocketry offered there. Winners usually stand on several pads (of 60 live
//! winners, 20 showed four), so the leader has a free pad to go to.
//!
//! **What it does.** In the idle-Spy pass, before `racer_spy_post_for`: a Spy
//! standing in a racer's city that is not the leader's, with the leader on at
//! least one landed project, is posted to the leader's city that has a
//! Spaceport we have seen standing, that no Spy of ours holds or is heading
//! to, and that the host lets us post to, the most Production first. With no
//! such city it stays, as before.

use super::*;

impl AdvancedAi {
    /// `spies-mass-on-the-leading-racer`: the leader's pad city `spy` should
    /// leave another racer's city for, if any. See the module.
    pub(crate) fn spy_masses_on_the_leader(
        &self,
        g: &Game,
        spy: u32,
        current_city: Option<u32>,
        leader: Option<usize>,
        racers: &BTreeSet<usize>,
        legal: &[Action],
    ) -> Option<u32> {
        if !(self.spies_mass_on_the_leading_racer || self.large_no_barbarians_planning_game(g)) {
            return None;
        }
        let leader = leader?;
        if Self::science_denial_stages(g, leader) == 0 {
            return None;
        }
        let pid = g.spies.get(&spy)?.owner;
        let here = current_city.and_then(|city| g.cities.get(&city))?;
        let explored = &g.players[pid].explored;
        if here.owner == leader {
            let here_pads_all_pillaged = self.plays_planning_rules() && {
                let mut saw_pad = false;
                let mut all_pillaged = true;
                for (district, position) in &here.districts {
                    if g.district_family(*district) == "spaceport" {
                        saw_pad = true;
                        if !explored.contains(position)
                            || g.map.get(*position).is_none_or(|tile| !tile.pillaged)
                        {
                            all_pillaged = false;
                            break;
                        }
                    }
                }
                saw_pad && all_pillaged
            };
            if !here_pads_all_pillaged {
                return None;
            }
        } else if !racers.contains(&here.owner) {
            let leader_projects = &g.players[leader].science_projects;
            let match_point_recall = self.plays_planning_rules()
                && (reached_mars(leader_projects)
                    || leader_projects.contains("exoplanet_expedition"));
            if !match_point_recall {
                return None;
            }
        }
        g.player_city_ids(leader)
            .into_iter()
            .filter(|cid| {
                legal
                    .iter()
                    .any(|action| matches!(action, Action::AssignSpy { city, .. } if city == cid))
            })
            .filter(|cid| {
                !Self::other_spy_of_ours_in(g, pid, spy, *cid)
                    && !Self::host_spy_inbound(g, pid, *cid)
            })
            .filter(|cid| {
                g.cities[cid].districts.iter().any(|(district, position)| {
                    g.district_family(*district) == "spaceport"
                        && explored.contains(position)
                        && g.map.get(*position).is_some_and(|tile| !tile.pillaged)
                })
            })
            .max_by(|left, right| {
                g.city_yields(*left)
                    .production
                    .total_cmp(&g.city_yields(*right).production)
                    .then_with(|| right.cmp(left))
            })
    }
}

#[cfg(test)]
mod tests;
