//! Snapshots which cities may start the empire's first Spaceport before
//! speculative actions run, so a planned foundation the live bridge never
//! places cannot authorize a slow first pad elsewhere.

use super::*;
#[allow(unused_imports)]
use crate::chipcheck::{ChipCmp as _, PlatMath as _};

const SPACEPORT_MENU_KEY: &str = "district:spaceport";
/// Native flight and outcome updates can straddle the host's turn boundary.
/// Leave a full turn of slack on top of the slower, unaccelerated flight.
const NATIVE_PAD_DEADLINE_SLACK: f64 = 1.0;

impl AdvancedAi {
    /// Snapshot the existing first-pad producer rule before speculative actions.
    /// A planned district immediately creates a simulated foundation, even when
    /// a later queue revision means the native bridge will never place it. That
    /// discarded commitment must not authorize another city's slow first pad.
    /// `None` preserves the untreated native production stream.
    pub fn native_first_pad_allowed_cities(
        &self,
        observed: &Game,
        pid: usize,
    ) -> Option<std::collections::BTreeSet<u32>> {
        self.first_pad_in_the_forge.then(|| {
            let _memo = observed.query_memo();
            observed
                .player_city_ids(pid)
                .into_iter()
                .filter(|cid| self.base.first_pad_city_allowed(observed, pid, *cid))
                .collect()
        })
    }

    /// New first pads whose native production quote exceeds even a rival's
    /// unaccelerated flight. The clock and the quote must both come from the
    /// host. This never drops an existing commitment, a city that can buy
    /// districts, or an unquoted or faster site.
    pub fn native_first_pad_past_flight(
        &self,
        observed: &Game,
        pid: usize,
    ) -> Option<(f64, std::collections::BTreeMap<u32, f64>)> {
        if !self.first_pad_in_the_forge
            || !observed.victory_conditions.science
            || self.raced_target() != Some(VictoryTarget::Science)
            || observed.host_buildable.is_empty()
            || !observed.players[pid]
                .techs
                .contains(&crate::name!("rocketry"))
            || observed.players[pid]
                .science_projects
                .contains("launch_earth_satellite")
        {
            return None;
        }
        let deadline = observed
            .players
            .iter()
            .filter(|rival| {
                rival.id != pid
                    && rival.alive
                    && rival.is_major()
                    && !observed.same_team(pid, rival.id)
                    && observed.has_met(pid, rival.id)
                    && rival.science_projects.contains("exoplanet_expedition")
            })
            .filter_map(|rival| {
                let facts = observed.observed_public_empire_stats.get(&rival.id)?;
                let speed = facts.science_victory_points_per_turn?;
                let points = facts.science_victory_points?;
                let needed = facts.science_victory_points_needed?;
                (speed.is_finite()
                    && speed >= 1.0
                    && points.is_finite()
                    && points >= 0.0
                    && needed.is_finite()
                    && needed > points)
                    // One point per turn is the base flight rate. Do not
                    // assume the rival's laser acceleration will stay on.
                    .then(|| (needed - points).ceil())
            })
            .min_by(|a: &f64, b: &f64| a.chip_cmp(b))?;
        let owned = observed.player_city_ids(pid);
        if owned
            .iter()
            .any(|cid| BasicAi::city_spaceport_committed(observed, *cid))
        {
            return None;
        }
        let late: std::collections::BTreeMap<u32, f64> = owned
            .into_iter()
            .filter_map(|cid| {
                let quote = observed.host_buildable.get(&cid)?.get(SPACEPORT_MENU_KEY)?.turns?;
                let no_native_work = !observed
                    .host_saved_work
                    .get(&cid)
                    .and_then(|work| work.get(SPACEPORT_MENU_KEY))
                    .is_some_and(|progress| *progress > 0.0);
                (quote.is_finite()
                    && quote.ceil() > deadline + NATIVE_PAD_DEADLINE_SLACK
                    && no_native_work
                    // District purchases use the same placement validation
                    // as construction, so preserve cities that can buy one.
                    && observed.governor_effect(pid, cid, crate::name!("gold_purchase_districts")) <= 0.0
                    && observed.governor_effect(pid, cid, crate::name!("faith_purchase_districts")) <= 0.0)
                    .then_some((cid, quote))
            })
            .collect();
        (!late.is_empty()).then_some((deadline, late))
    }

    /// Mask only the throwaway planning board before any writer can place
    /// a pad. Clear its production memo through the usual menu replacement.
    pub fn native_plan_skips_late_first_pads(
        &self,
        planned: &mut Game,
        deadline: f64,
        late: &std::collections::BTreeMap<u32, f64>,
    ) {
        let mut excluded = planned.blocked_production.as_ref().clone();
        for (&cid, &quote) in late {
            excluded
                .entry(cid)
                .or_default()
                .insert(SPACEPORT_MENU_KEY.to_string());
            if let Some(city) = planned.cities.get(&cid) {
                think!(self.journal(), Cities, Decision,
                    "{} leaves the first Spaceport unstarted", city.name;
                    "its native build quote is {quote:.0} turns and the rival has at most {deadline:.0} base flight turns left");
            }
        }
        planned.replace_blocked_production(excluded);
    }
}

#[cfg(test)]
mod tests;
