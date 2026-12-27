//! `loyalty-governors-save-rebellious-frontier-cities` (opt-in): when any
//! ungoverned city of ours is actively losing Loyalty (`loyalty_per_turn < -1`
//! and `loyalty < 85`), immediately appoints a free Governor title (preferring
//! Victor, then Amani/Liang/Reyna/Moksha) or reassigns a non-essential seated
//! Governor to that city for the instant +8 Loyalty/turn stabilization.
//!
//! In Civ VI, a Governor's +8 Loyalty/turn takes effect on the very turn of
//! assignment (zero 5-turn wait), preventing conquered and forward-settled
//! cities from flipping to Free Cities and spawning hostile rebels in our rear.
//!
//! Off by default (`AdvancedAi::legacy()` and frozen rival chairs stay
//! bit-identical). Grep the journal for
//! `loyalty-governors-save-rebellious-frontier-cities:`.

use super::*;

const LOYALTY_RESCUE_MAX_LEVEL: f64 = 85.0;
const LOYALTY_RESCUE_MAX_RATE: f64 = -1.0;
const LOYALTY_GOV_ORDER: [&str; 6] = ["victor", "amani", "liang", "reyna", "moksha", "magnus"];

impl AdvancedAi {
    /// Appoint or reassign a Governor to stabilize the most urgent ungoverned
    /// city losing Loyalty (+8 Loyalty/turn immediately). Exact no-op when off
    /// or frozen.
    pub(super) fn stabilize_rebellious_cities_with_governors(
        &self,
        g: &mut Game,
        pid: usize,
        _plan: &StrategicPlan,
    ) -> bool {
        if !self.loyalty_governors_save_rebellious_frontier_cities || !self.plays_planning_rules() {
            return false;
        }
        let governed_cities: BTreeSet<u32> = g.players[pid]
            .governor_roster
            .values()
            .filter_map(|st| st.city)
            .collect();

        // Pick the ungoverned city closest to flipping.
        let urgent = g
            .player_city_ids(pid)
            .into_iter()
            .filter(|cid| !governed_cities.contains(cid))
            .filter_map(|cid| {
                let city = &g.cities[&cid];
                let rate = g.city_loyalty_per_turn(city);
                if !city.loyalty.is_finite()
                    || !rate.is_finite()
                    || city.loyalty >= LOYALTY_RESCUE_MAX_LEVEL
                    || rate >= LOYALTY_RESCUE_MAX_RATE
                {
                    return None;
                }
                let turns_to_flip = (city.loyalty.max(0.0) / (-rate)).min(999.0);
                Some((turns_to_flip, city.loyalty, cid, rate))
            })
            .min_by(|a, b| {
                a.0.total_cmp(&b.0)
                    .then_with(|| a.1.total_cmp(&b.1))
                    .then_with(|| a.2.cmp(&b.2))
            });
        let Some((_, loyalty, cid, rate)) = urgent else {
            return false;
        };

        // 1. Spend an available Governor title on Victor (or next available) directly in `cid`.
        if g.governor_titles_available(pid) > 0 {
            for &gov in &LOYALTY_GOV_ORDER {
                if g.players[pid].governor_roster.contains_key(gov) {
                    continue;
                }
                if g.apply(
                    pid,
                    &Action::AppointGovernor {
                        governor: Name::new(gov),
                        city: cid,
                    },
                )
                .is_ok()
                {
                    let cname = &g.cities[&cid].name;
                    think!(self.journal(), Government, Decision,
                        "Appointing {} to stabilize loyalty in {cname}", crate::reasoning::plain(gov);
                        "loyalty-governors-save-rebellious-frontier-cities: {loyalty:.0} loyalty at \
                         {rate:+.1}/turn");
                    return true;
                }
            }
        }

        // 2. Otherwise reassign a seated non-essential Governor whose current city
        //    will remain solidly loyal without them (rate >= 9.0, i.e., >= +1.0 after leaving).
        for &gov in &LOYALTY_GOV_ORDER {
            let Some(state) = g.players[pid].governor_roster.get(gov) else {
                continue;
            };
            if state.disabled_until > g.turn {
                continue;
            }
            if let Some(old_cid) = state.city {
                if old_cid == cid {
                    continue;
                }
                let old_safe = g.cities.get(&old_cid).is_some_and(|old_city| {
                    let old_rate = g.city_loyalty_per_turn(old_city);
                    old_rate.is_finite() && old_rate >= 9.0 && old_city.loyalty >= 95.0
                });
                if !old_safe {
                    continue;
                }
                // Never pull Magnus off a Spaceport city or mid-chop launch hub.
                if gov == "magnus"
                    && g.cities
                        .get(&old_cid)
                        .is_some_and(|c| g.city_has_district_family(c, crate::name!("spaceport")))
                {
                    continue;
                }
            }
            if g.apply(
                pid,
                &Action::ReassignGovernor {
                    governor: Name::new(gov),
                    city: cid,
                },
            )
            .is_ok()
            {
                let cname = &g.cities[&cid].name;
                think!(self.journal(), Government, Decision,
                    "Reassigning {} to save loyalty in {cname}", crate::reasoning::plain(gov);
                    "loyalty-governors-save-rebellious-frontier-cities: {loyalty:.0} loyalty at \
                     {rate:+.1}/turn");
                return true;
            }
        }
        false
    }
}

#[cfg(test)]
mod tests;
