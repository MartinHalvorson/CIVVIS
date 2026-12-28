//! `audience-chamber-lifts-settled-empires`: prefer `audience_chamber` (+2
//! Amenities and +4 Housing in every city with a Governor) over
//! `ancestral_hall` once the empire is settled, and widen the Governor roster
//! into ungoverned core cities before spending titles on deep 4th-6th
//! promotions.
//!
//! **Why.** Paired Series 3 probes show +3 Amenities per city is worth
//! +9.7pp wins (`z = 2.9`) because ~75% of cities sit below the +10% Happy
//! band all game, while live Game 7 logs showed CIVVIS capping at 3 Governors
//! (spending 5-6 titles per Governor) while 7 cities sat ungoverned and
//! `plaza_serves_the_scientist_2` hardcoded `ancestral_hall` on every lane.
//!
//! **What the gene does.**
//! 1. Once >= 4 cities stand (or >= 3 cities after t50 scaled / >= 2
//!    Governors), outside Conquest and unless `ancestral_hall` or
//!    `warlords_throne` is already built or has invested production, switches
//!    the Government Plaza Tier-1 claim target from `ancestral_hall` to
//!    `audience_chamber`.
//! 2. Once `audience_chamber` is built or queued and at least 3 Governors are
//!    appointed, appoints an unappointed city-anchor Governor into the
//!    highest-population ungoverned own city (Pop >= 3) before taking further
//!    promotions on existing Governors.
//! Exact no-op while the gene is off.

use super::*;

const AUDIENCE_CHAMBER_MIN_CITIES: usize = 4;
const AUDIENCE_CHAMBER_TURN_STANDARD: u32 = 50;
const AUDIENCE_CHAMBER_MIN_GOV_POP: i32 = 3;

impl AdvancedAi {
    /// Whether this empire should build `audience_chamber` instead of
    /// `ancestral_hall` as its Tier-1 Government Plaza building.
    pub(super) fn prefers_audience_chamber_tier_one(&self, g: &Game, pid: usize) -> bool {
        if !self.audience_chamber_lifts_settled_empires || self.base.minor || self.base.barb {
            return false;
        }
        if self.active_victory_target(g) == Some(VictoryTarget::Domination) {
            return false;
        }
        let city_ids = g.player_city_ids(pid);
        let turn_bar = g.game_speed.scale_whole(AUDIENCE_CHAMBER_TURN_STANDARD);
        let settled = city_ids.len() >= AUDIENCE_CHAMBER_MIN_CITIES
            || (city_ids.len() >= 3
                && (g.turn >= turn_bar || g.players[pid].governor_roster.len() >= 2));
        if !settled {
            return false;
        }
        // Never overturn an already-built or partially invested Tier-1 Plaza choice.
        let committed_elsewhere = city_ids.iter().any(|cid| {
            let city = &g.cities[cid];
            ["ancestral_hall", "warlords_throne"].iter().any(|other| {
                let name = Name::new(other);
                city.buildings.contains(&name)
                    || g.item_invested_production(*cid, &Item::Building { building: name })
                        > f64::EPSILON
            })
        });
        !committed_elsewhere
    }

    fn has_or_queues_audience_chamber(g: &Game, pid: usize) -> bool {
        let ac = crate::name!("audience_chamber");
        g.player_city_ids(pid).into_iter().any(|cid| {
            let city = &g.cities[&cid];
            city.buildings.contains(&ac)
                || city.queue.first().is_some_and(
                    |item| matches!(item, Item::Building { building } if *building == ac),
                )
        })
    }

    /// `audience-chamber-lifts-settled-empires`: when `audience_chamber` is
    /// standing or queued, appoint an available domestic Governor into an
    /// ungoverned Pop >= 3 city for +2 Amenities and +4 Housing before taking
    /// deep promotions on already-established Governors.
    pub(super) fn appoint_governor_for_audience_chamber(
        &self,
        g: &mut Game,
        pid: usize,
        priority: &[&str],
    ) -> bool {
        if !self.audience_chamber_lifts_settled_empires
            || self.base.minor
            || self.base.barb
            || !Self::has_or_queues_audience_chamber(g, pid)
        {
            return false;
        }
        let occupied: BTreeSet<u32> = g.players[pid]
            .governor_roster
            .values()
            .filter_map(|state| state.city)
            .collect();
        let best_city = g
            .player_city_ids(pid)
            .into_iter()
            .filter(|cid| {
                !occupied.contains(cid) && g.cities[cid].pop >= AUDIENCE_CHAMBER_MIN_GOV_POP
            })
            .max_by(|a, b| {
                let ca = &g.cities[a];
                let cb = &g.cities[b];
                // Prefer sub-Ecstatic cities, then higher population, then lowest id.
                let need_a = (5 - g.city_amenity_surplus(ca)).max(0);
                let need_b = (5 - g.city_amenity_surplus(cb)).max(0);
                need_a
                    .cmp(&need_b)
                    .then_with(|| ca.pop.cmp(&cb.pop))
                    .then_with(|| b.cmp(a))
            });
        let Some(target_city) = best_city else {
            return false;
        };
        let next_gov = priority.iter().copied().find(|&gov| {
            gov != "amani"
                && !g.players[pid].governor_roster.contains_key(gov)
                && g.rules.governors.contains_key(gov)
        });
        let Some(gov) = next_gov else {
            return false;
        };
        let city = target_city;
        if g.apply(
            pid,
            &Action::AppointGovernor {
                governor: Name::new(gov),
                city,
            },
        )
        .is_ok()
        {
            think!(self.journal(), Economy, Decision,
                "Appoints {} in {} for Audience Chamber (+2 Amenities, +4 Housing)",
                gov, g.cities[&city].name;
                "audience-chamber-lifts-settled-empires: widens Governor coverage before deep promotions");
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::opt_in_off_in_both_controllers;
    use super::*;

    #[test]
    fn off_by_default_in_both_controllers() {
        opt_in_off_in_both_controllers("audience-chamber-lifts-settled-empires", |ai| {
            ai.audience_chamber_lifts_settled_empires
        });
    }

    #[test]
    fn settled_empire_prefers_audience_chamber_over_ancestral_hall() {
        let mut g = Game::new_full(2, 40, 24, 483_196, 250, 0, false);
        for pos in [(8, 12), (12, 12), (8, 16), (18, 12)] {
            g.found_city_for(0, pos, None);
        }
        g.board_written();

        let off = AdvancedAi::new();
        assert!(!off.prefers_audience_chamber_tier_one(&g, 0));

        let mut on = AdvancedAi::new();
        on.enable_audience_chamber_lifts_settled_empires();
        assert!(on.prefers_audience_chamber_tier_one(&g, 0));

        // Domination seat keeps its own Tier-1 preference.
        let mut dom = AdvancedAi::targeting(VictoryTarget::Domination);
        dom.enable_audience_chamber_lifts_settled_empires();
        assert!(!dom.prefers_audience_chamber_tier_one(&g, 0));
    }
}
