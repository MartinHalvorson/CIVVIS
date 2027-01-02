//! `science-denial-every-pad`: a space race is answered at every pad.
//!
//! `science-threat-denial` aims one spy at one pad per threat — the Spaceport
//! city of theirs that produces the most — and `science-denial-spy-reads-the-
//! leader` makes that the posting that outranks the rest. A space project can
//! be built in any city with a Spaceport, and the Emperor AI builds several.
//!
//! Live Emperor G398 (civvis-20261008T123821Z) passed the production gate,
//! led Production and military at turn 200, and lost to Japan's Science
//! Victory at 210. Japan stood four Spaceports by turn 165. Both of our
//! Disrupt Rocketry runs (turns 178 and 197) landed — the Tokyo pad reads
//! pillaged on turns 182-189 and 201-202 — and Japan completed the Mars base
//! by 192 and the Exoplanet Expedition by 207 from the other three. Three of
//! our spies sat in Tokyo at once (turns 199-201) while the other pads had
//! none, and the one spy in a second pad city, Japan's (39, 25), ran Foment
//! Unrest on turns 184, 188 and 192 with the host offering Disrupt Rocketry
//! there each time: the board files a foreign Spaceport under the NEAREST
//! city of its owner, and (40, 27) is two tiles from both (39, 25) and
//! (40, 29), so the board never offered the operation the host did.
//!
//! Against a rival with [`EVERY_PAD_MIN_STAGES`] space projects landed, or a
//! science race reading [`EVERY_PAD_MIN_PRESSURE`]:
//!
//! - **Posting.** Every standing pad city we have explored — and, when the
//!   pad is equidistant from two of the owner's cities, each of them — is
//!   worth [`EVERY_PAD_ASSIGN_PRIORITY`] to a spy while no other spy of ours
//!   holds it, so the network spreads one to a pad.
//! - **Repost.** An idle spy in a foreign city that is no such pad city, or
//!   one another spy of ours already holds, leaves for the nearest free one —
//!   unless the host offers Disrupt Rocketry where it stands.
//! - **Disrupt.** In such a rival's city, Disrupt Rocketry is run whenever it
//!   is offered, whatever the stock table's value-times-chance reads; and when
//!   the host offers it from this city but the board filed the Spaceport under
//!   a neighbour, the pad is filed under this city first.
//!
//! Spies are not bought: the board prices a unit at four times its cost, and
//! a 337-Production Spy against G398's 140-407 Gold treasury over turns
//! 170-206 never came within reach.

use std::collections::{BTreeMap, BTreeSet};

use super::{AdvancedAi, GrandStrategy};
use crate::game::{Action, Game};
use crate::think;
use crate::Pos;

/// Space projects a rival must have landed before every pad of theirs is a
/// target: the Moon landing, so the Mars project is the one being built.
pub(crate) const EVERY_PAD_MIN_STAGES: usize = 2;

/// Or a science race reading this, in `rival_victory_pressure`'s currency.
pub(crate) const EVERY_PAD_MIN_PRESSURE: i32 = 80;

/// Added to a posting at a free pad city of such a rival. Clears the
/// leader's [`super::science_threat_denial::DENIAL_LEADER_SPY_ASSIGN_PRIORITY`]
/// plus the base pad bonus, so a second spy goes to a second pad rather than
/// to the stock table's favourite.
pub(crate) const EVERY_PAD_ASSIGN_PRIORITY: i32 = 1_500;

/// Civ VI places a district within three tiles of its city.
const PAD_CITY_REACH: i32 = 3;

/// Turns a pad city stays out of the posting after the host refused a spy of
/// ours Disrupt Rocketry there with its pad standing.
pub(crate) const EVERY_PAD_REFUSAL_MEMORY: u32 = 30;

/// A live disruption with at least even odds can be worth attempting once
/// the leader is building accelerators; do not risk the Spy on weaker
/// forecasts merely because the flight is shown.
const LASER_DISRUPT_MIN_ODDS: f64 = 0.5;

impl AdvancedAi {
    /// A legal native Disrupt Rocketry that can still interfere with a
    /// launched leader's accelerators. Piloting the existing flight does not
    /// require a working Spaceport; building its next laser does. Do not
    /// turn this into a claim that the base expedition stops.
    ///
    /// Live Deity Culture 062825Z: at t169 Gaul had Offworld Mission, 11/25
    /// points at speed one and a 0.625 host quote at Aduatuca. The spy
    /// passed up that same-city order to re-post to an Inca pad. Gaul's
    /// speed rose to two at t175, three at t176, and it won at t177.
    pub(super) fn native_active_laser_disruption(
        &self,
        g: &Game,
        pid: usize,
        spy: u32,
        legal: &[Action],
    ) -> Option<Action> {
        if !self.racer_keeps_the_spies
            || !(self.seen_pad_starts_the_denial || self.large_no_barbarians_planning_game(g))
            || !g.victory_conditions.science
        {
            return None;
        }
        let agent = g.spies.get(&spy)?;
        if agent.owner != pid
            || agent.captured_by.is_some()
            || agent.ready_turn > g.turn
            || agent.mission.is_some()
        {
            return None;
        }
        let city = g.cities.get(&agent.city?)?;
        let owner = g.players.get(city.owner)?;
        if owner.id == pid
            || !owner.alive
            || !owner.is_major()
            || !g.has_met(pid, owner.id)
            || g.shares_the_win(pid, owner.id)
            || !owner.science_projects.contains("exoplanet_expedition")
        {
            return None;
        }
        // Require a host flight observation rather than a guessed native
        // rate. Use the same mission duration as the engine and leave a
        // one turn of margin because the remaining flight can speed up.
        let host_clock = |seat| {
            let reading = g.observed_public_empire_stats.get(&seat)?;
            let points = reading.science_victory_points?;
            let rate = reading.science_victory_points_per_turn?;
            let goal = reading.science_victory_points_needed?;
            if !points.is_finite()
                || points < 0.0
                || !rate.is_finite()
                || rate <= 0.0
                || !goal.is_finite()
                || goal <= 0.0
            {
                return None;
            }
            let clock = (goal - points).max(0.0) / rate;
            clock.is_finite().then_some(clock)
        };
        let clock = host_clock(owner.id)?;
        let duration = g.spy_mission_duration(agent, "disrupt_rocketry")?;
        if clock <= f64::from(duration.saturating_add(g.standard_duration(1).max(1)))
            || Self::science_expedition_clock(g, pid).is_some_and(|ours| ours <= clock)
            || g.players.iter().any(|other| {
                other.id != owner.id
                    && other.id != pid
                    && other.alive
                    && other.is_major()
                    && !g.shares_the_win(pid, other.id)
                    && other.science_projects.contains("exoplanet_expedition")
                    && host_clock(other.id).is_some_and(|earlier| earlier < clock)
            })
        {
            return None;
        }
        let quote = g
            .host_unit_facts
            .get(&spy)?
            .spy_targets
            .as_ref()?
            .get("disrupt_rocketry")?;
        let odds = quote.success?;
        if !owner.techs.contains(&crate::name!("offworld_mission"))
            && !Self::early_laser_window(g, pid, spy, owner.id, clock)
        {
            return None;
        }
        if !(LASER_DISRUPT_MIN_ODDS..=1.0).contains(&odds)
            || g.spies.values().any(|other| {
                other.id != spy
                    && other.owner == pid
                    && other.captured_by.is_none()
                    && other.mission.as_ref().is_some_and(|mission| {
                        mission.kind == "disrupt_rocketry"
                            && mission.target == quote.pos
                            && mission.ends >= g.turn
                    })
            })
        {
            return None;
        }
        // The real district the host names must also be on the legal menu.
        // Do not substitute a different or stale pad in a neighboring city.
        legal
            .iter()
            .find(|action| {
                matches!(action, Action::SpyMission { spy: id, mission, target }
                    if *id == spy && mission == "disrupt_rocketry" && *target == quote.pos)
            })
            .cloned()
    }

    /// On Deity 042750Z the public standings showed Australia's only
    /// flight at 1/25, but did not name its techs. At t157 a 74% four-turn
    /// disruption gave way to travel to a Moon rival. Australia accelerated
    /// at t166 and won at t170. A preemptive hit risks the Spy before a
    /// laser is known, so require a sole launcher, better than even odds
    /// and room for the mission followed by another full mission window.
    fn early_laser_window(g: &Game, pid: usize, spy: u32, rival: usize, clock: f64) -> bool {
        let Some(offer) = g.current_spy_offer(spy, "disrupt_rocketry") else {
            return false;
        };
        pid == crate::game::MIRRORED_SEAT
            && g.players[rival].techs.is_empty()
            && offer.success.is_some_and(|odds| odds >= 0.6)
            && offer
                .turns
                .is_some_and(|turns| turns > 0 && clock > 2.0 * f64::from(turns))
            && !g.players.iter().any(|other| {
                other.id != rival
                    && other.alive
                    && other.is_major()
                    && other.science_projects.contains("exoplanet_expedition")
            })
            && g.host_observed.contains(&offer.pos)
            && g.map.get(offer.pos).is_some_and(|tile| {
                !tile.pillaged
                    && tile.district_foundation.is_none()
                    && tile
                        .district
                        .is_some_and(|district| g.district_family(district) == "spaceport")
                    && tile
                        .owner_city
                        .and_then(|cid| g.cities.get(&cid))
                        .is_some_and(|city| city.owner == rival)
            })
    }

    /// The rivals whose every pad is a target. Empty with the gene off.
    pub(crate) fn every_pad_threats(&self, g: &Game, pid: usize) -> BTreeSet<usize> {
        if !(self.science_denial_every_pad || self.large_no_barbarians_planning_game(g)) {
            return BTreeSet::new();
        }
        self.denial_spy_racers(g, pid)
    }

    /// The rivals the denial SPY network answers: the decisive space racers
    /// and, under `space-denial-spies-from-rocketry`, any met living non-team
    /// major that holds Rocketry or has landed a space project. Wars keep
    /// reading [`Self::decisive_space_racers`]; only the spies move earlier.
    /// Census (9 science losses after the t150 gate, 10-08/09): the winner's
    /// Rocketry came 31-60 turns before its Exoplanet launch, its Moon landing
    /// 8-23 turns before, and the network that waits for the Moon held 0-3
    /// Spies against a capacity of 2-5 when it mattered.
    pub(crate) fn denial_spy_racers(&self, g: &Game, pid: usize) -> BTreeSet<usize> {
        let mut racers = self.decisive_space_racers(g, pid);
        if !(self.space_denial_spies_from_rocketry || self.large_no_barbarians_planning_game(g))
            || !g.victory_conditions.science
        {
            return racers;
        }
        racers.extend(
            g.players
                .iter()
                .filter(|rival| {
                    rival.id != pid
                        && rival.alive
                        && rival.is_major()
                        && !g.shares_the_win(pid, rival.id)
                        && g.has_met(pid, rival.id)
                        && (rival.techs.contains(&crate::name!("rocketry"))
                            || Self::science_denial_stages(g, rival.id) >= 1
                            || (self.plays_planning_rules()
                                && Self::known_pads(g, pid, rival.id).next().is_some()))
                })
                .map(|rival| rival.id),
        );
        racers
    }

    /// The decisive space racers, whichever gene asks: met, living,
    /// non-team majors with [`EVERY_PAD_MIN_STAGES`] space projects landed or
    /// a science race reading [`EVERY_PAD_MIN_PRESSURE`]. Empty when the
    /// Science Victory is off.
    pub(crate) fn decisive_space_racers(&self, g: &Game, pid: usize) -> BTreeSet<usize> {
        if !g.victory_conditions.science {
            return BTreeSet::new();
        }
        g.players
            .iter()
            .filter(|rival| {
                rival.id != pid
                    && rival.alive
                    && rival.is_major()
                    && !g.shares_the_win(pid, rival.id)
                    && g.has_met(pid, rival.id)
            })
            .filter(|rival| {
                Self::science_denial_stages(g, rival.id) >= EVERY_PAD_MIN_STAGES || {
                    let pressure = self.rival_victory_pressure(g, rival.id);
                    pressure.strategy == GrandStrategy::Science
                        && pressure.progress >= EVERY_PAD_MIN_PRESSURE
                }
            })
            .map(|rival| rival.id)
            .collect()
    }

    /// Exact native evidence outranks nearest-city filing. The quote names a
    /// particular tile from the Spy's current city. A bare menu or two
    /// contradictory quotes leave the old ambiguous candidates intact.
    fn native_spy_quotes_by_pad(g: &Game, pid: usize) -> BTreeMap<Pos, Option<u32>> {
        let mut by_pad = BTreeMap::new();
        if g.host_observed.is_empty() {
            return by_pad;
        }
        for agent in g.spies.values().filter(|spy| {
            spy.owner == pid
                && spy.captured_by.is_none()
                && spy.ready_turn <= g.turn
                && spy.mission.is_none()
        }) {
            let Some(city) = agent.city.and_then(|id| g.cities.get(&id)) else {
                continue;
            };
            let Some(facts) = g.host_unit_facts.get(&agent.id) else {
                continue;
            };
            if city.owner == pid
                || facts.spy_operation.is_some()
                || facts
                    .spy_missions
                    .as_ref()
                    .is_some_and(|menu| !menu.contains("disrupt_rocketry"))
            {
                continue;
            }
            let Some(quote) = facts
                .spy_targets
                .as_ref()
                .and_then(|targets| targets.get("disrupt_rocketry"))
            else {
                continue;
            };
            let pad = quote.pos;
            if g.wdist(city.pos, pad) > PAD_CITY_REACH
                || !g.players[pid].explored.contains(&pad)
                || !g.map.get(pad).is_some_and(|tile| {
                    !tile.pillaged
                        && tile
                            .district
                            .is_some_and(|district| g.district_family(district) == "spaceport")
                        && tile
                            .owner_city
                            .and_then(|id| g.cities.get(&id))
                            .is_some_and(|filed| filed.owner == city.owner)
                })
            {
                continue;
            }
            let owner = by_pad.entry(pad).or_insert(Some(city.id));
            if *owner != Some(city.id) {
                *owner = None;
            }
        }
        by_pad
    }

    /// The cities a spy can disrupt `threats`' standing, explored pads from:
    /// the city the board files each pad under, and any other city of the
    /// same owner exactly as near the pad, since the board's nearest-city
    /// filing cannot tell those apart. An exact current quote from an idle
    /// native Spy establishes which of those cities actually serves that pad;
    /// failing that, a parent named by the host's plot export takes precedence.
    pub(crate) fn every_pad_cities(
        g: &Game,
        pid: usize,
        threats: &BTreeSet<usize>,
    ) -> BTreeSet<u32> {
        let mut cities = BTreeSet::new();
        if threats.is_empty() {
            return cities;
        }
        let explored = &g.players[pid].explored;
        let quoted = Self::native_spy_quotes_by_pad(g, pid);
        for rival in threats {
            let owned = g.player_city_ids(*rival);
            for cid in &owned {
                for (district, pad) in g.cities[cid].districts.iter() {
                    if g.district_family(*district) != "spaceport"
                        || !explored.contains(pad)
                        || g.map.get(*pad).is_none_or(|tile| tile.pillaged)
                    {
                        continue;
                    }
                    if let Some(Some(confirmed)) = quoted.get(pad) {
                        if g.cities[confirmed].owner == *rival {
                            cities.insert(*confirmed);
                            continue;
                        }
                    }
                    let nearest = owned
                        .iter()
                        .map(|other| g.wdist(*pad, g.cities[other].pos))
                        .min()
                        .unwrap_or(i32::MAX);
                    if let Some(parent) = g
                        .observed_foreign_spaceport_parents
                        .get(pad)
                        .copied()
                        .filter(|parent| g.cities.get(parent).is_some_and(|c| c.owner == *rival))
                    {
                        // A host-named city does not need a geographic proxy.
                        // France repeatedly treated Edirne and Istanbul as
                        // alternate posts for one reported Istanbul Spaceport.
                        cities.insert(parent);
                    } else {
                        cities.extend(owned.iter().copied().filter(|other| {
                            let reach = g.wdist(*pad, g.cities[other].pos);
                            reach == nearest && reach <= PAD_CITY_REACH
                        }));
                        cities.insert(*cid);
                    }
                }
            }
        }
        cities
    }

    /// `pads`, less the cities where the host has refused us the operation
    /// with the pad standing: an idle spy of ours stands there, the host's
    /// menu for it is on the wire and lists no Disrupt Rocketry, and no
    /// operation of ours runs there. That is the tie expansion above naming
    /// the wrong city of two. Live G408 (civvis-20261008T143512Z): Nubia's
    /// (33, 7) pad stood two tiles from both (32, 5) and (35, 7); our one spy
    /// in (35, 7) held it as a pad city and ran Foment Unrest from turn 199
    /// to 209 with the host never offering the disruption, while the pad
    /// launched. Remembered for [`EVERY_PAD_REFUSAL_MEMORY`] turns, so the
    /// spy leaves for the sibling and no other spy is posted back.
    pub(crate) fn every_pad_drop_refused(
        &mut self,
        g: &Game,
        pid: usize,
        pads: &mut BTreeSet<u32>,
    ) {
        self.science_denial_refused_pads
            .retain(|_, turn| g.turn.saturating_sub(*turn) < EVERY_PAD_REFUSAL_MEMORY);
        // A native quote is a new offer, even if this city had no operation
        // before the launch district completed. France t160 got 62.5%
        // at Istanbul, yet an older no-offer and the ambiguous map tile sent
        // the Spy to Edirne. Clear the stale veto before choosing any pad.
        if !self.science_denial_refused_pads.is_empty() {
            for city in Self::native_spy_quotes_by_pad(g, pid)
                .into_values()
                .flatten()
            {
                self.science_denial_refused_pads.remove(&city);
            }
        }
        if pads.is_empty() {
            return;
        }
        let running = |cid: u32| {
            g.spies.values().any(|other| {
                other.owner == pid
                    && other.city == Some(cid)
                    && (other.mission.is_some()
                        || g.host_unit_facts
                            .get(&other.id)
                            .is_some_and(|facts| facts.spy_operation.is_some()))
            })
        };
        for spy in g.spies.values() {
            if spy.owner != pid || spy.captured_by.is_some() || spy.mission.is_some() {
                continue;
            }
            let Some(here) = spy.city.filter(|cid| pads.contains(cid)) else {
                continue;
            };
            let Some(menu) = g
                .host_unit_facts
                .get(&spy.id)
                .and_then(|facts| facts.spy_missions.as_ref())
            else {
                continue;
            };
            if !menu.contains("disrupt_rocketry") && !running(here) {
                self.science_denial_refused_pads.insert(here, g.turn);
            }
        }
        pads.retain(|cid| !self.science_denial_refused_pads.contains_key(cid));
    }

    /// What posting `spy` to `cid` is worth under the gene:
    /// [`EVERY_PAD_ASSIGN_PRIORITY`] for a pad city no other spy of ours
    /// holds, nothing elsewhere or with the gene off (`pads` empty).
    pub(crate) fn every_pad_assignment_bonus(
        g: &Game,
        pid: usize,
        spy: u32,
        pads: &BTreeSet<u32>,
        cid: u32,
    ) -> i32 {
        Self::unheld_spy_target_bonus(g, pid, spy, pads, cid, EVERY_PAD_ASSIGN_PRIORITY)
    }

    /// The free pad city an idle `spy` standing in a foreign city should
    /// leave for: when its city is no pad city of a threat, or another spy of
    /// ours holds it. A spy the host offers Disrupt Rocketry to stays.
    pub(crate) fn every_pad_repost(
        g: &Game,
        pid: usize,
        spy: u32,
        current_city: Option<u32>,
        pads: &BTreeSet<u32>,
    ) -> Option<u32> {
        Self::spy_repost_to_free_target(g, pid, spy, current_city, pads, "disrupt_rocketry")
    }

    /// The standing Spaceport of `owner` that a host's Disrupt Rocketry from
    /// the city at `centre` must mean, when the board does not offer it: the
    /// nearest one within [`PAD_CITY_REACH`] that the board reads unpillaged.
    /// `None` when every such pad on the board reads pillaged (or there is
    /// none): the board cannot file, and so cannot run, that disruption.
    pub(crate) fn every_pad_refile_pad(g: &Game, owner: usize, centre: Pos) -> Option<Pos> {
        g.wdisk(centre, PAD_CITY_REACH)
            .into_iter()
            .filter(|pos| {
                g.map.get(*pos).is_some_and(|tile| {
                    !tile.pillaged
                        && tile
                            .district
                            .is_some_and(|district| g.district_family(district) == "spaceport")
                        && tile
                            .owner_city
                            .and_then(|cid| g.cities.get(&cid))
                            .is_some_and(|city| city.owner == owner)
                })
            })
            .min_by_key(|pos| (g.wdist(centre, *pos), *pos))
    }

    /// The Disrupt Rocketry to run for `spy` in a threat's city, if any. When
    /// the host offers it from here and the board does not, the nearest
    /// standing Spaceport of the same owner within reach is filed under this
    /// city first — the host's menu names the pad's owner, the board's
    /// nearest-city filing only guesses it.
    pub(crate) fn every_pad_disrupt(
        g: &mut Game,
        pid: usize,
        spy: u32,
        threats: &BTreeSet<usize>,
    ) -> Option<Action> {
        let here = g.spies.get(&spy)?.city?;
        let (owner, centre) = g.cities.get(&here).map(|city| (city.owner, city.pos))?;
        if !threats.contains(&owner) {
            return None;
        }
        let disrupt = |g: &Game| {
            g.legal_spy_actions(pid, spy).into_iter().find(|action| {
                matches!(action, Action::SpyMission { mission, .. } if mission == "disrupt_rocketry")
            })
        };
        if let Some(action) = disrupt(g) {
            return Some(action);
        }
        if !Self::host_lists_spy_mission(g, spy, "disrupt_rocketry") {
            return None;
        }
        let pad = Self::every_pad_refile_pad(g, owner, centre)?;
        let district = g.map.get(pad)?.district?;
        let previous = g.map.get(pad).and_then(|tile| tile.owner_city);
        if let Some(old) = previous
            .filter(|cid| *cid != here)
            .and_then(|cid| g.cities.get_mut(&cid))
        {
            let kept: Vec<Pos> = old
                .districts
                .positions(district)
                .iter()
                .copied()
                .filter(|pos| *pos != pad)
                .collect();
            old.districts.remove(district);
            for pos in kept {
                old.districts.insert(district, pos);
            }
            old.owned_tiles.retain(|held| *held != pad);
        }
        if let Some(tile) = g.map.tiles.get_mut(&pad) {
            tile.owner_city = Some(here);
        }
        let city = g.cities.get_mut(&here)?;
        if !city.districts.positions(district).contains(&pad) {
            city.districts.insert(district, pad);
        }
        if !city.owned_tiles.contains(&pad) {
            city.owned_tiles.push(pad);
        }
        // Another seat's districts and tiles, rewritten without an action.
        g.board_written();
        disrupt(g)
    }

    /// The journal line for a disruption this gene sent.
    pub(crate) fn every_pad_note(&self, g: &Game, spy: u32) {
        let Some(city) = g
            .spies
            .get(&spy)
            .and_then(|spy| spy.city)
            .and_then(|cid| g.cities.get(&cid))
        else {
            return;
        };
        think!(self.journal(), Military, Decision,
               "Disrupting the Spaceport at {}", city.name;
               "science-denial-every-pad: {} has landed {} space projects; every pad they stand is a launch site",
               g.players[city.owner].civ, Self::science_denial_stages(g, city.owner);
               city.pos);
    }
}

#[cfg(test)]
mod tests;
