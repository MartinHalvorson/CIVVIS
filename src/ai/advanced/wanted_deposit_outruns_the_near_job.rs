//! `wanted-deposit-outruns-the-near-job`: the work that opens a strategic
//! deposit the army lacks keeps the untreated travel price, so a nearer,
//! smaller job does not hold it back turn after turn.
//!
//! **Why (live Emperor duel civvis-t12-20261213T081847Z, Aztec against
//! Mali, Domination).** Our borders took an Oil tile (civ6 (19,5), tundra)
//! at turn 140, after Refining. Flight was researched by then and Steel
//! soon after, so the Biplane and the Artillery each read "Oil required".
//! From turn 157, "Siege of Niani: the artillery waits on oil (33 oil for 3
//! guns that hit 22.7 a shot against 87, where our best gun now hits 8.3)".
//! `hopeless-army-yields-the-queue` then gave the army's queues to the
//! economy, and the campaign left Niani at 400 walls. Four to eight
//! Builders were working the whole time. On every turn from 140 to 147 the
//! journal read "Builder takes the nearer work |
//! builder-prices-travel-in-turns: the job at (-4, 22) is 1 turn(s) off and
//! the one at (17, 5) 11; per turn of the Builder's time the nearer one is
//! worth more". Each Builder with a charge to spare preferred a 1-turn Farm
//! or Mine worth about 24 to the Oil Well worth 45.8 three to thirteen turns
//! off. The well was built at turn 197, 57 turns after the tile was ours
//! and 40 after the siege started waiting on it. The game was lost on Score
//! at turn 251.
//!
//! Across the 122 live runs of 2026-12-11..13, 85 had a siege waiting on
//! Oil, Aluminum or Niter. A sample of 321 of those waiting turns found an
//! owned land deposit of the missing resource unimproved on 37 of them.
//!
//! **What the gene does.** For a seat whose victory target is Domination,
//! or one at war with a major, `builder-prices-travel-in-turns` stops
//! dividing one kind of job by its walking turns: the improvement that works
//! a strategic deposit the army lacks (`strategic_deposits_wanted`: a
//! military unit we have the technology for needs it, the deposit is
//! revealed to us, and the empire draws none of it). That job keeps the
//! untreated price, its value less 0.7 a hex, which is what the Builder's
//! last charge already pays (or the per-turn price where that is higher, as
//! it is a hex away). Every other job is priced per Builder-turn as
//! before. Once the deposit yields an income the resource is no longer
//! wanted and the rule rests.
//!
//! Off, or with `builder-prices-travel-in-turns` off, nothing changes. Grep
//! the journal for `wanted-deposit-outruns-the-near-job:`.

use super::builder_travel_turns::BuilderTravel;
use super::*;
use std::collections::BTreeSet;

// Fuel, usual reveal technology and plant. Oil follows the rules' reveal.
const PLANT_FUELS: [(&str, &str, &str); 3] = [
    ("coal", "industrialization", "coal_power_plant"),
    ("oil", "refining", "oil_power_plant"),
    ("uranium", "combined_arms", "nuclear_power_plant"),
];

impl AdvancedAi {
    /// Power-plant strategic fuels (`coal`, `oil`, `uranium`) revealed by tech
    /// that this empire currently lacks (or, on a Science seat with Industrial
    /// Zones or dark Research Labs, draws under 6/turn of). Connecting these
    /// fuels powers Factories and Research Labs without relying on war or
    /// military unit unlocks.
    pub(super) fn power_fuel_deposits_wanted(&self, g: &Game, pid: usize) -> BTreeSet<Name> {
        let player = &g.players[pid];
        let is_science = self.active_victory_target(g) == Some(VictoryTarget::Science);
        let needs_extra_grid_fuel = is_science
            && g.player_city_ids(pid).into_iter().any(|cid| {
                let city = &g.cities[&cid];
                g.city_has_district_family(city, crate::name!("industrial_zone"))
                    || (!g.city_is_powered(city)
                        && city
                            .buildings
                            .iter()
                            .any(|b| g.building_is_family(*b, crate::name!("research_lab"))))
            });
        let mut wanted = BTreeSet::new();
        for (fuel, usual, plant) in PLANT_FUELS {
            let reveal_tech = if fuel == "oil" {
                g.rules
                    .resources
                    .get(fuel)
                    .and_then(|r| r.tech.as_deref())
                    .unwrap_or(usual)
            } else {
                usual
            };
            if self.diplomatic_lane_refuses_fossil_power(plant)
                || !player.techs.contains(&Name::new(reveal_tech))
            {
                continue;
            }
            let rate = g.strategic_resource_rate(pid, fuel);
            if rate <= 0.0 || (needs_extra_grid_fuel && rate < 6.0) {
                wanted.insert(Name::new(fuel));
            }
        }
        wanted
    }

    /// The strategic resources whose deposits keep the untreated travel
    /// price this decision. Empty with the gene off, for a minor or a
    /// barbarian, and for seats outside Domination, Science, or an active
    /// major war. Peaceful Science seats exempt only Power Plant fuels (Coal,
    /// Oil, Uranium), keeping military-only deposits like Iron per-turn.
    pub(super) fn builder_wanted_deposits(&self, g: &Game, pid: usize) -> BTreeSet<Name> {
        if !self.wanted_deposit_outruns_the_near_job || self.base.minor || self.base.barb {
            return BTreeSet::new();
        }
        let target = self.active_victory_target(g);
        let military_need = target == Some(VictoryTarget::Domination) || g.at_war_with_a_major(pid);
        if military_need {
            let mut wanted = self.strategic_deposits_wanted(g, pid);
            wanted.extend(self.power_fuel_deposits_wanted(g, pid));
            return wanted;
        }
        if target == Some(VictoryTarget::Science) {
            return self.power_fuel_deposits_wanted(g, pid);
        }
        BTreeSet::new()
    }

    /// The score of `improvement` on `pos`, worth `value`, `distance` hexes
    /// off, under `travel`. When the improvement works a deposit of a
    /// resource in `wanted`, the job keeps the untreated price, or the
    /// per-turn price if that is higher, so the gene never ranks a deposit
    /// lower than `travel` does.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn builder_job_score(
        g: &Game,
        pos: Pos,
        improvement: &str,
        travel: BuilderTravel,
        wanted: impl FnOnce(&Name) -> bool,
        value: f64,
        distance: i32,
    ) -> f64 {
        let score = travel.score(value, distance);
        if !travel.priced_in_turns() {
            return score;
        }
        // An exemption cannot lower the score. Only survey income if it
        // could change this job, and only once in a search on a fixed board.
        let Some(resource) = g.map.get(pos).and_then(|tile| tile.resource.as_ref()) else {
            return score;
        };
        let legacy = BuilderTravel::LEGACY.score(value, distance);
        if score > legacy
            || !g
                .rules
                .improvements
                .get(improvement)
                .is_some_and(|spec| spec.resources.contains(resource))
        {
            return score;
        }
        // The army asks only for strategic resources. A power plant asks
        // for its named fuel even if a ruleset changed that resource's class.
        let eligible = g
            .rules
            .resources
            .get_interned(*resource)
            .is_some_and(|spec| spec.class == "strategic")
            || PLANT_FUELS
                .iter()
                .any(|&(fuel, _, _)| resource.as_str() == fuel);
        if eligible && wanted(resource) {
            score.max(legacy)
        } else {
            score
        }
    }
}

#[cfg(test)]
mod tests;
