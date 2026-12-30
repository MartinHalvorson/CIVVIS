//! `denial-charts-the-racer`: chart the leading Science rival for our Spies.
//!
//! **Why (live Deity Kristina, Online, Small Continents; the ten Science
//! losses of 2026-11-10).** In five of ten the seat ran no Disrupt Rocketry on
//! the eventual winner: it knew 0-4 of the winner's 9-15 cities, so the city
//! with the Spaceport was never a target a Spy could travel to, and its Spies
//! sat 40-60 turns on Listening Post. In civvis-20261110T205256Z the seat held
//! Open Borders with Babylon from turn 110 to 160 and saw none of its cities
//! until turn 154; Babylon won on Science at turn 170. Nothing sends a unit
//! into a met rival's ground once one of its cities is known: `contact-fleet`
//! closes its gap on the first city, and `find-the-capital` hunts only the
//! Domination lane's unseen capitals.
//!
//! **What the gene does**, for a seat on the Culture or Domination lane once a
//! met rival is on the Science clock (`science_race_pressure` above zero) or
//! from [`RACER_CHARTING_FROM_STANDARD`] standard turns (turn 100 Online),
//! while the Science Victory is on:
//! - **Racer** ([`AdvancedAi::charting_racer`]): the met living major with the
//!   highest science race pressure, then the most technologies. It is charted
//!   while the seat knows fewer of its cities than the host's public count
//!   ([`AdvancedAi::racer_under_seen`]).
//! - **Gap.** The contact gap stays open and the Religion seat's charting parts
//!   act (`lane_charts_the_water`, as for `domination-charts-every-capital`):
//!   the hull claim and hold, the ocean-crossing landfall routing, and one
//!   warship kept off the objective board to chart.
//! - **Land.** `find-the-capital`'s hunt row takes the racer as well: once its
//!   ground is open to us (Open Borders, or war) one Recon row aims a Scout or
//!   a fast land unit at the fog nearest the middle of its known ground, and
//!   the border-buy lane may pay `FIND_CAPITAL_PASSAGE_GOLD` for the passage.
//!
//! A native Science seat uses this same chart only when a leading rival has
//! publicly reached Rocketry, or landed a space project, and we already have
//! a Spy to use the discovery. Stop when a usable pad is observed or the
//! rival launches its expedition, and do not open the chart when our own
//! space program is a stage ahead. This is a short denial window, not a new
//! map-coverage objective for Science seats. The existing chart limits and
//! defense priorities still apply.
//!
//! A Diplomacy or Religion seat charts no racer, but pays for the passage like
//! the others ([`AdvancedAi::passage_racer`]). In 22 live Deity games on the
//! Diplomacy lane a Scout stood at the closed border of the leading Science
//! rival, with Gold in hand and cities of its unseen, on 67 of the turns that
//! buy passage in 16 of them, and one ask went out: the book prices passage at
//! 28 Gold, under the 30 of the smallest ask. Of 59 quotes from rivals that had
//! not denounced us, none was over 135.

use super::*;

/// Standard turns from which the leading Science rival is charted even before
/// it is on the Science clock: turn 100 Online.
pub(super) const RACER_CHARTING_FROM_STANDARD: u32 = 150;

impl AdvancedAi {
    /// The leading Science rival among met living majors and its science race
    /// pressure: the highest pressure, then the most technologies (the host's
    /// public count), then the lower id.
    fn charting_racer_where(
        &self,
        g: &Game,
        pid: usize,
        eligible: impl Fn(usize) -> bool,
    ) -> Option<(usize, i32)> {
        g.players
            .iter()
            .filter(|rival| {
                rival.id != pid
                    && rival.alive
                    && rival.is_major()
                    && !g.shares_the_win(pid, rival.id)
                    && g.has_met(pid, rival.id)
                    && eligible(rival.id)
            })
            .map(|rival| {
                // The host's public technology count: a live board redacts a
                // rival's technology identities.
                let techs = g
                    .observed_public_empire_stats
                    .get(&rival.id)
                    .and_then(|stats| stats.techs)
                    .unwrap_or(rival.techs.len());
                (
                    self.science_race_pressure(g, rival.id),
                    techs,
                    std::cmp::Reverse(rival.id),
                )
            })
            .max()
            .map(|(pressure, _, std::cmp::Reverse(rival))| (rival, pressure))
    }

    /// Whether `pid` knows fewer of `rival`'s cities than the host's public
    /// count (the board's own count off the live seat).
    pub(super) fn racer_under_seen(g: &Game, pid: usize, rival: usize) -> bool {
        let count = g
            .observed_public_empire_stats
            .get(&rival)
            .and_then(|stats| stats.city_count)
            .unwrap_or_else(|| g.player_city_ids(rival).len());
        BasicAi::rival_cities_known(g, pid, rival) < count
    }

    /// The racer the gene charts this turn, if it acts. See the module.
    pub(super) fn denial_racer(&self, g: &Game, pid: usize) -> Option<usize> {
        if !self.denial_charts_the_racer || !g.victory_conditions.science {
            return None;
        }
        let lane = self.active_victory_target(g);
        let native = pid == crate::game::MIRRORED_SEAT && !g.host_observed.is_empty();
        let native_science = native && lane == Some(VictoryTarget::Science);
        if !native_science
            && !matches!(
                lane,
                Some(VictoryTarget::Culture | VictoryTarget::Domination)
            )
        {
            return None;
        }
        let uncovered = native
            .then(|| {
                self.charting_racer_where(g, pid, |rival| {
                    Self::racer_under_seen(g, pid, rival)
                        && self.science_needs_to_find_the_pad(g, pid, rival)
                })
            })
            .flatten();
        if let Some((racer, _)) = uncovered {
            return Some(racer);
        }
        if native_science {
            return None;
        }
        // Preserve the ordinary early Culture/Domination charting when there
        // is no actionable uncovered competitor, and on the modeled board.
        self.unseen_leader(g, pid)
    }

    /// The racer whose border is worth paying for: the one this seat charts,
    /// or on a Diplomacy or Religion seat the leader. Those lanes send nobody
    /// after it, but a Spy is posted only to a city we have seen, and a Scout
    /// at the border walks in by itself.
    pub(super) fn passage_racer(&self, g: &Game, pid: usize) -> Option<usize> {
        if !self.denial_charts_the_racer || !g.victory_conditions.science {
            return None;
        }
        match self.active_victory_target(g) {
            Some(VictoryTarget::Diplomacy | VictoryTarget::Religion) => self.unseen_leader(g, pid),
            _ => self.denial_racer(g, pid),
        }
    }

    /// The leading Science rival once it is on the Science clock or the time
    /// for charting has come, while we know fewer of its cities than it has.
    fn unseen_leader(&self, g: &Game, pid: usize) -> Option<usize> {
        let (racer, pressure) = self.charting_racer_where(g, pid, |_| true)?;
        ((pressure > 0 || g.turn >= g.standard_duration(RACER_CHARTING_FROM_STANDARD))
            && Self::racer_under_seen(g, pid, racer))
        .then_some(racer)
    }

    /// No stock-model fog or inferred world knowledge on the native path.
    /// A posted agent's own host menu can locate an actionable pad even
    /// when our tile feed cannot.
    fn science_needs_to_find_the_pad(&self, g: &Game, pid: usize, rival: usize) -> bool {
        let racer = &g.players[rival];
        let stages = Self::science_denial_stages(g, rival);
        if (stages == 0 && !racer.techs.contains(&crate::name!("rocketry")))
            || Self::science_denial_stages(g, pid) > stages
            || racer.science_projects.contains("exoplanet_expedition")
        {
            return false;
        }
        let mut has_spy = false;
        for spy in g
            .spies
            .values()
            .filter(|spy| spy.owner == pid && spy.captured_by.is_none())
        {
            has_spy = true;
            if spy
                .city
                .and_then(|city| g.cities.get(&city))
                .is_some_and(|city| city.owner == rival)
                && (Self::host_lists_spy_mission(g, spy.id, "disrupt_rocketry")
                    || spy.mission.as_ref().is_some_and(|mission| {
                        mission.kind == "disrupt_rocketry" && mission.ends > g.turn
                    }))
            {
                return false;
            }
        }
        has_spy
            && !Self::science_denial_pad(g, pid, rival)
                .and_then(|(_, pad)| g.map.get(pad))
                .is_some_and(|tile| !tile.pillaged)
    }
}

#[cfg(test)]
mod tests;
