//! Opt-in gene `laser-pads-multiply-exoplanet-speed`: actually build the 2nd
//! and 3rd Spaceports that `science_spaceport_target` admits during the Space
//! Race, so parallel Lagrange and Terrestrial Laser Stations accelerate the
//! Exoplanet Expedition 2-3x faster and provide anti-nuke / anti-spy launch
//! redundancy.
//!
//! **Why this matters.**
//! `science_spaceport_target` already sets `desired = 2` once Earth Satellite
//! starts and `desired = 3` at Mars Colony, and `schedule_science_endgame`
//! already runs parallel Lagrange & Terrestrial Laser Stations across every
//! standing Spaceport. However, `production_arms.rs` drops the Spaceport
//! strategic bonus from `3_000.0` (first pad) to `250.0` (2nd/3rd pad) and
//! `science_victory_drive` only boosts the single `launch_city`, so the 2nd
//! and 3rd admitted high-Production cities almost never start their Spaceport
//! ahead of filler buildings or projects.
//!
//! Off by default (`laser_pads_multiply_exoplanet_speed = false`) and gated on
//! `self.plays_planning_rules()` for exact frozen/legacy rival parity.

use super::*;

/// Minimum city Production before a city is claimed for a 2nd/3rd laser pad.
const LASER_PAD_MIN_PROD: f64 = 18.0;

/// Maximum build turns for claiming a 2nd/3rd laser Spaceport.
const LASER_PAD_MAX_TURNS: f64 = 24.0;

impl AdvancedAi {
    pub fn enable_laser_pads_multiply_exoplanet_speed(&mut self) {
        self.laser_pads_multiply_exoplanet_speed = true;
    }

    pub fn disable_laser_pads_multiply_exoplanet_speed(&mut self) {
        self.laser_pads_multiply_exoplanet_speed = false;
    }

    pub(super) fn laser_pad_desired_count_from(&self, g: &Game, pid: usize, base: usize) -> usize {
        if !self.laser_pads_multiply_exoplanet_speed
            || !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
            || !g.victory_conditions.science
            || !g.players[pid].techs.contains(&crate::name!("rocketry"))
            || !self.science_endgame_committed(g, pid)
        {
            return base;
        }
        let completed = &g.players[pid].science_projects;
        let desired = if completed.contains("launch_moon_landing")
            || completed.contains("launch_mars_colony")
            || completed.contains("exoplanet_expedition")
            || Self::science_project_is_queued(g, pid, "launch_mars_colony")
            || Self::science_project_is_queued(g, pid, "exoplanet_expedition")
        {
            3
        } else if completed.contains("launch_earth_satellite")
            || Self::science_project_is_queued(g, pid, "launch_earth_satellite")
            || Self::science_project_is_queued(g, pid, "launch_moon_landing")
        {
            2
        } else {
            1
        };
        let cities = g.player_city_ids(pid).len();
        base.max(desired).min(SCIENCE_SPACEPORT_CAP).min(cities)
    }

    /// Target Spaceport count under `laser-pads-multiply-exoplanet-speed`.
    #[cfg(test)]
    pub(super) fn laser_pad_desired_count(&self, g: &Game, pid: usize) -> usize {
        self.science_spaceport_target(g, pid)
    }

    /// Strategic bonus for an admitted 2nd or 3rd Spaceport in
    /// `district_production_value`, lifting it above filler buildings/projects
    /// while staying below emergency defense and active launch projects.
    pub(super) fn laser_pad_spaceport_bonus(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        spaceport_count: usize,
        threatened: bool,
    ) -> f64 {
        if !self.laser_pads_multiply_exoplanet_speed
            || !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
            || threatened
            || spaceport_count == 0
            || !g.victory_conditions.science
            || !self.science_endgame_committed(g, pid)
        {
            return 0.0;
        }
        let target = self.science_spaceport_target(g, pid);
        if spaceport_count >= target {
            return 0.0;
        }
        let city = &g.cities[&cid];
        if city.loyalty < 76.0
            || g.city_yields(cid).production < LASER_PAD_MIN_PROD
            || !self.science_spaceport_city_is_admitted(g, pid, cid)
        {
            return 0.0;
        }
        1_800.0
    }

    fn laser_pad_may_displace(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        head: &Item,
        plan: &StrategicPlan,
    ) -> bool {
        if matches!(head, Item::Wonder { .. } | Item::Repair { .. }) {
            return false;
        }
        if matches!(head, Item::Project { project } if Game::is_space_race_project(project.as_str()))
        {
            return false;
        }
        if matches!(head, Item::District { district, .. } if g.district_family(*district) == "spaceport")
        {
            return false;
        }
        if Self::active_queue_is_defensive(g, head)
            || self.near_done_head_holds(g, pid, cid, plan, head)
            || self.capital_door_defender_holds(g, pid, cid, head)
            || self.post_peace_defender_holds(g, pid, head)
            || self.diplo_competition_holds(g, pid, cid, plan, head)
        {
            return false;
        }
        let cost = g.item_cost_for_city(pid, cid, head);
        let invested = g.item_invested_production(cid, head);
        !(cost > 0.0 && invested > 0.5 * cost)
    }

    /// Whether a queued 2nd/3rd Spaceport at `cid` holds its queue against
    /// routine `advanced_production` rescoring.
    pub(super) fn laser_spaceport_holds(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
        item: &Item,
    ) -> bool {
        if !self.laser_pads_multiply_exoplanet_speed
            || !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
            || plan.threatened_city == Some(cid)
            || !self.science_endgame_committed(g, pid)
        {
            return false;
        }
        let Item::District { district, .. } = item else {
            return false;
        };
        if g.district_family(*district) != "spaceport" {
            return false;
        }
        let Some(city) = g.cities.get(&cid) else {
            return false;
        };
        city.owner == pid
            && city.queue.first() == Some(item)
            && city.loyalty >= 76.0
            && g.can_produce(pid, cid, item)
            && self.science_spaceport_city_is_admitted(g, pid, cid)
    }

    /// Claim an admitted 2nd or 3rd Spaceport in the fastest safe high-Prod
    /// city so parallel Laser Stations are ready when Exoplanet launches.
    pub(super) fn claim_laser_spaceport(&self, g: &mut Game, pid: usize, plan: &StrategicPlan) {
        if !self.laser_pads_multiply_exoplanet_speed
            || !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
            || !g.victory_conditions.science
            || !g.players[pid].techs.contains(&crate::name!("rocketry"))
            || !self.science_endgame_committed(g, pid)
        {
            return;
        }
        let committed = Self::science_spaceport_commitments(g, pid);
        let target = self.science_spaceport_target(g, pid);
        if committed == 0 || committed >= target {
            return;
        }
        let mut best: Option<(f64, u32, Item)> = None;
        for cid in g.player_city_ids(pid) {
            let city = &g.cities[&cid];
            if Self::city_has_spaceport_commitment(g, cid)
                || plan.threatened_city == Some(cid)
                || city.loyalty < 76.0
                || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4)
                || g.city_yields(cid).production < LASER_PAD_MIN_PROD
                || !self.science_spaceport_city_is_admitted(g, pid, cid)
                || self.pillaged_repair_item(g, pid, cid).is_some()
                || self.paused_district_finish_item(g, pid, cid).is_some()
            {
                continue;
            }
            if let Some(head) = city.queue.first() {
                if !self.laser_pad_may_displace(g, pid, cid, head, plan) {
                    continue;
                }
            }
            let pad_item = g
                .producible_items(pid, cid)
                .into_iter()
                .filter(|item| {
                    matches!(item, Item::District { district, pos }
                        if g.district_family(*district) == "spaceport"
                            && !Self::modeled_spaceport_avoids_lowland(g, pid, cid, *pos))
                })
                .min_by_key(|item| match item {
                    Item::District { pos, .. } => (g.wdist(city.pos, *pos), *pos),
                    _ => (i32::MAX, (0, 0)),
                });
            let Some(item) = pad_item else {
                continue;
            };
            let turns = self.production_build_turns(g, pid, cid, &item);
            if !turns.is_finite() || turns > LASER_PAD_MAX_TURNS {
                continue;
            }
            if best
                .as_ref()
                .is_none_or(|(old_t, old_cid, _)| (turns, cid) < (*old_t, *old_cid))
            {
                best = Some((turns, cid, item));
            }
        }
        let Some((turns, cid, item)) = best else {
            return;
        };
        let name = g.cities[&cid].name.clone();
        if g.apply(
            pid,
            &Action::Produce {
                city: cid,
                item: item.clone(),
            },
        )
        .is_ok()
        {
            think!(self.journal(), Economy, Decision,
                "{name} starts a laser-ready Spaceport";
                "laser-pads-multiply-exoplanet-speed: pad {}/{target}, {turns:.1} turns",
                committed + 1);
        }
    }
}

#[cfg(test)]
mod tests;
