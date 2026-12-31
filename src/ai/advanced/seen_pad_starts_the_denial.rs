//! `seen-pad-starts-the-denial`: the space race starts at the first Spaceport
//! we see standing, not at the first launch, and the Spaceport takes the Spy.
//!
//! ## Why
//!
//! Lv 8 Deity, Diplomatic Victory off (Tournament 7, 2026-11-23..26): 59
//! reviewed games, 2 won; 40 of the 57 losses were a rival's Science Victory,
//! t172-t203. The reviews read "the first denial came at t180". The logs say
//! otherwise: in the 11 of those losses whose runs are still on disk, the
//! denial network trained and posted Spies from t110-t154 and ordered its
//! first Disrupt Rocketry at t130-t156. (The reviewer reads only a game's last
//! 25 decisions, and of civvis-t7-20261125T065313Z only its `-cont1` segment,
//! which starts at t179.)
//!
//! What came late was the first Disrupt Rocketry against the rival that won.
//! The host offers the operation only against a completed Spaceport, and the
//! board files a foreign district only under a city we know. From the turn the
//! winner's completed pad and its city were both known to our first Disrupt
//! Rocketry against it took 9 turns (Kongo, 065313Z), 1 (Scotland, 092547Z),
//! 6 (Macedon, 094034Z), 8 (Germany, 095636Z), 18 (Russia, 122122Z) and 5
//! (Canada, 152046Z). Macedon's first pad was pillaged on the turn it
//! launched the Exoplanet Expedition (t168), Germany's two turns after
//! (t156); without BBG nothing at a pad stops a launched expedition. Meanwhile, between
//! the winner's Earth Satellite and its expedition, 319 of 496 Spy-turns (64%)
//! were spent outside the winner's cities: 191 with another racer within a
//! project of the lead (which did not win), 88 with racers further back, 40 at
//! home. In Macedon's game two Spies stood in Cahokia and Alexandria Troas,
//! cities with no Spaceport, stealing Eurekas six times from t133 to t158; in
//! Germany's, a Spy ran Listening Posts and a steal in Ulm from t124 to t146
//! while Dortmund's pad stood from t144. The pad search
//! (`racer-spies-search-for-the-pad`) and the green Spy's disruption
//! (`disrupt-before-the-sources`) wait for the racer's first project, and the
//! cover (`denial-spies-cover-every-racer`) gives every racer within a project
//! one Spy before any gets a second.
//!
//! Pillaging the winner's pads does slow it: from Earth Satellite to
//! Exoplanet Expedition took 28-40 turns in the four games where we pillaged
//! its pads two to six times before the launch, against 16-36 (mean 26) in
//! the six where we pillaged them once or not at all.
//!
//! ## What the gene does
//!
//! The *racers* this gene answers are the met, living, non-team majors that
//! stand a completed Spaceport we have seen (the board carries a foreign
//! district only once it is complete) and
//!
//! - have not launched the Exoplanet Expedition, unless the game plays by BBG
//!   (see "A ship under way" below),
//! - are within one project of the racer that has landed the most and has
//!   not launched, and
//! - lead us in the space race: more space progress than ours, or as much and
//!   more Science a turn. Racers we lead are not answered.
//!
//! They are ranked by projects landed, a racer one project behind counting
//! level when it makes [`RACER_SCIENCE_EDGE`] times the Science a turn of the
//! best racer ahead, and then by Science a turn. Over the 228 race-turns of
//! the 10 losses above with two or more such racers, that ranking named the
//! eventual winner first on 179 (79%): projects then Science, the cover's
//! order, 161 (71%); the edge then Production, `racer-keeps-the-spies`'
//! leader, 154 (68%); Production alone 108 (47%). Russia (122122Z) landed
//! its Satellite at t149, a project behind Vietnam and the Inca, at 377
//! Science a turn against Vietnam's 276, and won; our Spies searched the
//! Inca's cities and stood in Vietnam's until the first Disrupt Rocketry on
//! St. Petersburg at t163.
//!
//! Every rule reads nothing when the Science Victory is off. Against those
//! racers, in that order:
//!
//! 1. **Post.** A Spy standing outside every racer's pad cities (at home or
//!    abroad, but not in a culture racer's city, where the heist keeps it)
//!    goes to the best-ranked racer's pad city that no Spy of ours holds, the
//!    nearest first. One Spy to a pad city. With both co-leader coverage and
//!    pad search armed, a Spy assigned to search an uncovered, pre-expedition
//!    leader is not diverted to a rival with fewer landed projects.
//!    Under co-leader coverage on a native board, two racers with the same
//!    launches past the Moon split their first Spies before an already
//!    covered rival gets another. This needs a seen, legal, vacant pad at
//!    the uncovered co-leader; it never leaves a standing pad to do it.
//!    The same native handoff keeps an agent on the leading uncovered Mars
//!    rival's legal vacant pad instead of adding another agent at a slower
//!    Moon rival already covered. It does not turn on the broad pad search.
//! 2. **Release.** A Spy whose order is still running (`spy-mission-patience`)
//!    gives way to the post when that order is only a Listening Post or Gain
//!    Sources, the operations `racer-keeps-the-spies` already lets go.
//! 3. **Disrupt.** A Spy standing in a racer's pad city runs Disrupt Rocketry
//!    when the board or the host offers it, before the green Spy's Gain Sources
//!    training and the Eureka steal, from the first seen pad on, not the first
//!    launch. A long-odds disruption still waits for its sources under
//!    `disrupt-waits-for-the-sources`, which runs first.
//!
//! The trigger is a rival with a seen Spaceport or its first launch: a
//! completed pad is the first thing a Spy can act on. It reads the same in
//! every lane; Religious and Culture seats lose to the same launches.
//!
//! ## A ship under way
//!
//! Without BBG nothing at a pad stops a launched Expedition. Under BBG the ship, and
//! each laser station, stands still while the Spaceport of the city that built it is
//! pillaged (`Game::pad_counts`). In Series 5 Game 12 (`rhai5-ffa-20261231T135110Z`)
//! three of our ships stood still for that until the end, while Macedon launched on
//! turn 167 and won on 173. Our five seats had room for 35 Spies. In ten such games
//! they had room for 382 Spy-turns while a computer player's ship flew, and spent 8 of
//! them on Disrupt Rocketry at its pads.
//!
//! So under BBG a launched racer stays one of the racers, unless our own ship arrives
//! first. The ship that arrives soonest comes before every other racer, a pad of its
//! that our board shows pillaged still takes a Spy (it moves, so a pad of its works),
//! and a Spy leaves the pad of a racer that has not launched to stop it.
//!
//! `Kind::OptIn`. With the gene off [`AdvancedAi::seen_pad_racers`] is empty
//! and every rule below returns before it reads the board.

use std::collections::BTreeSet;

use super::racer_keeps_the_spies::RACER_SCIENCE_EDGE;
use super::AdvancedAi;
use crate::game::{Action, Game};
use crate::rules::space_race::reached_mars;
use crate::shared_sort::SharedSort;
use crate::think;

/// Operations a running order may be that the post interrupts: the ones that
/// hold a Spy waiting rather than doing something it cannot take back.
const RELEASED_OPERATIONS: [&str; 2] = ["listening_post", "gain_sources"];

/// A racer this gene answers and its pad cities: the cities a Spy can disrupt
/// one of its standing, seen Spaceports from.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SeenPadRacer {
    /// The racing major.
    pub(crate) racer: usize,
    /// Its pad cities (`every_pad_cities`), less those where the host refused
    /// us the disruption with the pad standing.
    pub(crate) pads: BTreeSet<u32>,
}

impl AdvancedAi {
    /// Whether this seat leads the space race against `racer`: more space
    /// progress (`racer_space_progress`: projects landed plus the share of a
    /// launched expedition's trip), or as much and at least its Science a turn.
    pub(crate) fn seen_pad_we_lead(g: &Game, pid: usize, racer: usize) -> bool {
        let ours = Self::racer_space_progress(g, pid);
        let theirs = Self::racer_space_progress(g, racer);
        ours > theirs + 1e-9
            || ((ours - theirs).abs() <= 1e-9
                && Self::seat_science_per_turn(g, pid) >= Self::seat_science_per_turn(g, racer))
    }

    /// The racers this gene answers, best first; see the module header. Empty
    /// with the gene off (outside large No-Barbarians planning boards) or the
    /// Science Victory off.
    pub(crate) fn seen_pad_racers(&self, g: &Game, pid: usize) -> Vec<SeenPadRacer> {
        let auto_large_nobarb = self.large_no_barbarians_planning_game(g);
        if !(self.seen_pad_starts_the_denial || auto_large_nobarb) || !g.victory_conditions.science
        {
            return Vec::new();
        }
        // A ship flies only while its pads stand (BBG): what our board shows pillaged of a
        // ship that moves is an old sighting.
        let flies = |racer: usize| Self::spies_stop_its_ship(g, racer);
        let pads_of = |racer: usize| {
            let threats = BTreeSet::from([racer]);
            let mut pads = Self::pad_cities(g, pid, &threats, flies(racer));
            pads.retain(|cid| !self.science_denial_refused_pads.contains_key(cid));
            pads
        };
        let our_has_pad = g
            .player_city_ids(pid)
            .into_iter()
            .any(|cid| g.city_has_district_family(&g.cities[&cid], crate::name!("spaceport")));
        let our_techs = g.players[pid].techs.len();
        let racers: Vec<usize> = g
            .players
            .iter()
            .filter(|rival| {
                rival.id != pid
                    && rival.alive
                    && rival.is_major()
                    && !g.shares_the_win(pid, rival.id)
                    && g.has_met(pid, rival.id)
                    && (flies(rival.id) || !rival.science_projects.contains("exoplanet_expedition"))
            })
            .map(|rival| rival.id)
            .filter(|rival| {
                Self::science_denial_stages(g, *rival) >= 1 || !pads_of(*rival).is_empty()
            })
            .collect();
        let stages = |racer: usize| Self::science_denial_stages(g, racer);
        let science = |racer: usize| Self::seat_science_per_turn(g, racer);
        let Some(top) = racers.iter().map(|racer| stages(*racer)).max() else {
            return Vec::new();
        };
        let top_science = racers
            .iter()
            .filter(|racer| stages(**racer) == top)
            .map(|racer| science(*racer))
            .fold(0.0_f64, f64::max);
        // A racer one project behind with the Science edge counts level.
        let level = |racer: usize| {
            let landed = stages(racer);
            if landed + 1 == top
                && top_science > 0.0
                && science(racer) >= RACER_SCIENCE_EDGE * top_science
            {
                top
            } else {
                landed
            }
        };
        // On a large No-Barbarians planning board, equal landed space stages
        // does not mean we lead a Spaceport-holding rival when we hold no
        // Spaceport yet or they already lead in public World Rankings techs.
        let we_clearly_lead = |racer: usize| {
            if flies(racer) {
                let ours = Self::science_expedition_clock(g, pid);
                let theirs = Self::science_expedition_clock(g, racer);
                return ours.is_some_and(|ours| theirs.is_none_or(|theirs| ours <= theirs));
            }
            if !Self::seen_pad_we_lead(g, pid, racer) {
                return false;
            }
            if auto_large_nobarb
                && (Self::racer_space_progress(g, pid) - Self::racer_space_progress(g, racer)).abs()
                    <= 1e-9
            {
                let their_techs = g
                    .observed_public_empire_stats
                    .get(&racer)
                    .and_then(|stats| stats.techs)
                    .unwrap_or(g.players[racer].techs.len());
                if (!our_has_pad && !pads_of(racer).is_empty()) || their_techs > our_techs {
                    return false;
                }
            }
            true
        };
        let mut ranked: Vec<(usize, usize, f64)> = racers
            .into_iter()
            .filter(|racer| stages(*racer) + 1 >= top && !we_clearly_lead(*racer))
            .map(|racer| (racer, level(racer), science(racer)))
            .collect();
        let clock = |racer: usize| {
            flies(racer)
                .then(|| Self::science_expedition_clock(g, racer))
                .flatten()
        };
        ranked.sort_by_shared(|left, right| {
            Self::compare_expedition_clocks(clock(left.0), clock(right.0))
                .then_with(|| right.1.cmp(&left.1))
                .then_with(|| right.2.total_cmp(&left.2))
                .then_with(|| left.0.cmp(&right.0))
        });
        ranked
            .into_iter()
            .filter_map(|(racer, _, _)| {
                let pads = pads_of(racer);
                (!pads.is_empty()).then_some(SeenPadRacer { racer, pads })
            })
            .collect()
    }

    /// Whether `racer` has a ship under way that stops while a Spaceport of its is
    /// pillaged. Only BBG has that rule (`Game::pad_counts`).
    pub(crate) fn spies_stop_its_ship(g: &Game, racer: usize) -> bool {
        g.base_ruleset.uses_bbg()
            && g.players[racer]
                .science_projects
                .contains("exoplanet_expedition")
    }

    /// The racer whose pad city `cid` is, if any.
    pub(crate) fn seen_pad_racer_at(racers: &[SeenPadRacer], cid: Option<u32>) -> Option<usize> {
        let cid = cid?;
        racers
            .iter()
            .find(|entry| entry.pads.contains(&cid))
            .map(|entry| entry.racer)
    }

    /// The first search of an uncovered leader can outrank a known pad of a
    /// slower rival. Only reserve a Spy that can stand in the leader's cities:
    /// if we know no legal post there, let it work a pad it can actually reach.
    /// After the expedition launches, keep the existing seen-pad priorities.
    pub(super) fn first_prelaunch_search_stages(
        &self,
        g: &Game,
        spy: u32,
        target: Option<usize>,
        co_leaders: &[usize],
        legal: &[Action],
    ) -> usize {
        let Some(leader) = target.filter(|target| co_leaders.first() == Some(target)) else {
            return 0;
        };
        if !self.racer_spies_search_for_the_pad
            || g.players[leader]
                .science_projects
                .contains("exoplanet_expedition")
        {
            return 0;
        }
        let stages = Self::science_denial_stages(g, leader);
        let Some(agent) = g.spies.get(&spy) else {
            return 0;
        };
        if stages == 0 || Self::racer_cover_spies(g, agent.owner, spy, leader) != 0 {
            return 0;
        }
        let belongs = |cid| g.cities.get(&cid).is_some_and(|city| city.owner == leader);
        let can_search = agent.city.is_some_and(belongs)
            || legal.iter().any(|action| {
                matches!(action, Action::AssignSpy { spy: id, city } if *id == spy && belongs(*city))
            });
        if can_search {
            stages
        } else {
            0
        }
    }

    /// Rule 1: the pad city `spy`, standing at `current_city`, goes to, and
    /// the racer it belongs to. `None` when the Spy stands in a racer's pad
    /// city already, when every pad city is
    /// held, or with the gene off (`racers` empty). Only cities the host lets
    /// us post to (`legal`) count, and only racers at or above `min_stages`.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn seen_pad_post(
        g: &Game,
        pid: usize,
        spy: u32,
        current_city: Option<u32>,
        racers: &[SeenPadRacer],

        legal: &[Action],
        min_stages: usize,
        co_leaders: &[usize],
    ) -> Option<(u32, usize)> {
        let first = racers.first()?;
        // Only a ship under way takes a Spy from another racer's pad.
        if let Some(here) = Self::seen_pad_racer_at(racers, current_city) {
            if Self::spies_stop_its_ship(g, here) || !Self::spies_stop_its_ship(g, first.racer) {
                return None;
            }
        }
        let here = current_city.and_then(|city| g.cities.get(&city));
        let from = here.map(|city| city.pos);
        let post = |entry: &SeenPadRacer| {
            if min_stages > 0 && Self::science_denial_stages(g, entry.racer) < min_stages {
                return None;
            }
            entry
                .pads
                .iter()
                .copied()
                .filter(|cid| {
                    !Self::spy_post_is_covered(g, pid, *cid)
                        && legal.iter().any(|action| {
                            matches!(action, Action::AssignSpy { spy: id, city } if *id == spy && city == cid)
                        })
                })
                .min_by_key(|cid| {
                    (
                        from.map_or(0, |from| g.wdist(from, g.cities[cid].pos)),
                        *cid,
                    )
                })
                .map(|cid| (cid, entry.racer))
        };
        let stock = racers.iter().find_map(post)?;
        // The seen-pad pass runs before the normal co-leader assignment.
        // A free *city* of the first racer is not an uncovered *racer*.
        // Keep pressure on equally advanced rivals rather than sending the
        // next ready agent down the same circuit of pads.
        if pid == crate::game::MIRRORED_SEAT
            && !g.host_observed.is_empty()
            && co_leaders.len() > 1
            && co_leaders.contains(&stock.1)
        {
            let stages = Self::science_denial_stages(g, stock.1);
            if stages >= 2 && Self::racer_cover_spies(g, pid, spy, stock.1) != 0 {
                // A science-output edge can put a Moon racer ahead in the
                // seen-pad order even after its rival has landed on Mars.
                // Keep a free Spy off a covered rival when the actual
                // progress leader has a legal open pad and has not launched.
                let leader = co_leaders[0];
                if leader != stock.1
                    && Self::science_denial_stages(g, leader) > stages
                    && reached_mars(&g.players[leader].science_projects)
                    && !g.players[leader]
                        .science_projects
                        .contains("exoplanet_expedition")
                    && Self::racer_cover_spies(g, pid, spy, leader) == 0
                {
                    if let Some(uncovered) = racers
                        .iter()
                        .find(|entry| entry.racer == leader)
                        .and_then(post)
                    {
                        return Some(uncovered);
                    }
                }
                if let Some(uncovered) = racers
                    .iter()
                    .filter(|entry| {
                        entry.racer != stock.1
                            && co_leaders.contains(&entry.racer)
                            && Self::science_denial_stages(g, entry.racer) == stages
                            && Self::racer_cover_spies(g, pid, spy, entry.racer) == 0
                    })
                    .find_map(post)
                {
                    return Some(uncovered);
                }
            }
        }
        Some(stock)
    }

    /// Rule 2: whether `spy`, whose order is still running, gives way to the
    /// post: the order is only a Listening Post or Gain Sources and
    /// [`Self::seen_pad_post`] has a pad city for it. Never with the gene off.
    pub(crate) fn seen_pad_releases(
        g: &Game,
        pid: usize,
        spy: u32,
        racers: &[SeenPadRacer],
    ) -> bool {
        if racers.is_empty() {
            return false;
        }
        let Some(agent) = g.spies.get(&spy) else {
            return false;
        };
        let running = g
            .host_unit_facts
            .get(&spy)
            .and_then(|facts| facts.spy_operation.clone())
            .or_else(|| agent.mission.as_ref().map(|mission| mission.kind.clone()));
        running.is_some_and(|operation| RELEASED_OPERATIONS.contains(&operation.as_str()))
            && Self::seen_pad_post(
                g,
                pid,
                spy,
                agent.city,
                racers,
                &g.legal_spy_actions(pid, spy),
                0,
                &[],
            )
            .is_some()
    }

    /// Rule 3: the Disrupt Rocketry `spy` runs where it stands, in a racer's
    /// pad city; `every_pad_disrupt` files a pad the host names under this
    /// city first. `None` elsewhere or with the gene off.
    pub(crate) fn seen_pad_disrupt(
        g: &mut Game,
        pid: usize,
        spy: u32,
        racers: &[SeenPadRacer],
    ) -> Option<Action> {
        let here = g.spies.get(&spy)?.city;
        let racer = Self::seen_pad_racer_at(racers, here)?;
        Self::every_pad_disrupt(g, pid, spy, &BTreeSet::from([racer]))
    }

    /// The journal line of a post or a disruption under the gene.
    pub(crate) fn seen_pad_note(&self, g: &Game, cid: u32, racer: usize, disrupting: bool) {
        let Some(city) = g.cities.get(&cid) else {
            return;
        };
        let civ = &g.players[racer].civ;
        let landed = Self::science_denial_stages(g, racer);
        let science = Self::seat_science_per_turn(g, racer);
        if disrupting {
            think!(self.journal(), Military, Decision,
                   "Disrupting the Spaceport at {}", city.name;
                   "seen-pad-starts-the-denial: {civ} has landed {landed} space project(s) at \
                    {science:.0} Science a turn and stands this pad; it is disrupted before the \
                    Spy trains or steals";
                   city.pos);
        } else {
            think!(self.journal(), Military, Decision,
                   "A Spy goes to {civ}'s {}, a Spaceport we have seen", city.name;
                   "seen-pad-starts-the-denial: {civ} has landed {landed} space project(s) at \
                    {science:.0} Science a turn, leads us in the space race and stands a pad \
                    there no Spy of ours holds";
                   city.pos);
        }
    }
}

#[cfg(test)]
mod tests;
