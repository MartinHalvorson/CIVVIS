//! Launch support can live in the Government Plaza, outside the launch city.

use super::super::StrategicPlan;
use super::*;
use crate::game::Action;

const MAX_BUILD_TURNS: f64 = 10.0;
const MAX_PAD_TURNS: f64 = 12.0;
const MIN_CREW: u32 = 2;
const MIN_CHARGES: u32 = 6;
const LOCAL_CREW_REACH: i32 = 6;
const MAX_CREW_WALK: usize = 8;
const LAUNCHES: [&str; 4] = [
    "launch_earth_satellite",
    "launch_moon_landing",
    "launch_mars_colony",
    "exoplanet_expedition",
];

impl AdvancedAi {
    fn native_royal_society_lane(&self, g: &Game, pid: usize) -> bool {
        pid == crate::game::MIRRORED_SEAT
            && !g.host_observed.is_empty()
            && g.difficulty == "deity"
            && crate::mirror::modeled_major_player_count(g) == 6
            && self.victory_target == Some(VictoryTarget::Science)
            && g.victory_conditions.science
            && g.players[pid].techs.contains(&crate::name!("rocketry"))
    }

    fn native_royal_society_item() -> Item {
        Item::Building {
            building: crate::name!("royal_society"),
        }
    }

    fn royal_society_native_turns(g: &Game, city: u32, item: &Item, limit: f64) -> Option<f64> {
        g.host_production_turns(city, item)
            .filter(|quoted| *quoted >= 1.0 && *quoted <= limit)
    }

    fn royal_society_recent_attack(g: &Game, city: &crate::game::City) -> bool {
        city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4
    }

    fn native_royal_society_claim(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> Option<(u32, u32, f64, u32)> {
        if !self.native_royal_society_lane(g, pid)
            || g.players[pid]
                .science_projects
                .contains("launch_mars_colony")
            || (g.players[pid].gold_per_turn < 0.0 && g.players[pid].gold < 50.0)
        {
            return None;
        }
        let cities = g.player_city_ids(pid);
        let item = Self::native_royal_society_item();
        if cities.iter().any(|id| {
            let city = &g.cities[id];
            city.buildings.contains(&crate::name!("royal_society")) || city.queue.contains(&item)
        }) {
            return None;
        }
        let mut plazas = cities.iter().filter_map(|&id| {
            let city = &g.cities[&id];
            if !city.queue.is_empty()
                || plan.threatened_city == Some(id)
                || Self::royal_society_recent_attack(g, city)
                || !g.can_produce(pid, id, &item)
            {
                return None;
            }
            Self::royal_society_native_turns(g, id, &item, MAX_BUILD_TURNS).map(|eta| (id, eta))
        });
        let (plaza, eta) = plazas.next()?;
        if eta + 6.0 >= Self::science_support_horizon(g, pid) {
            return None;
        }
        // Expansion2_Projects.xml:32,72. After the Moon Landing a working
        // Spaceport cannot quote Mars until Nanotechnology. Use the gap to
        // prepare the Society in a different city, never to order Mars.
        let awaiting_mars_tech = g.players[pid]
            .science_projects
            .contains("launch_moon_landing")
            && !g.players[pid]
                .techs
                .contains(&crate::name!("nanotechnology"));
        let builders = g.player_unit_ids(pid);
        let (charges, launch) = cities
            .iter()
            .filter_map(|&id| {
                let city = &g.cities[&id];
                if id == plaza
                    || plan.threatened_city == Some(id)
                    || Self::royal_society_recent_attack(g, city)
                {
                    return None;
                }
                // A native queue gives an unfinished pad its actual ETA. An
                // operating pad needs a launch quote outside the tech gap.
                let pos = match city.queue.first() {
                    Some(head @ Item::District { district, pos })
                        if g.district_family(*district) == "spaceport" =>
                    {
                        Self::royal_society_native_turns(g, id, head, MAX_PAD_TURNS)?;
                        *pos
                    }
                    _ => {
                        let pos =
                            g.city_district_family_position(city, crate::name!("spaceport"))?;
                        if !awaiting_mars_tech
                            && !LAUNCHES.iter().any(|project| {
                                Self::royal_society_native_turns(
                                    g,
                                    id,
                                    &Item::Project {
                                        project: Name::new(project),
                                    },
                                    f64::MAX,
                                )
                                .is_some()
                            })
                        {
                            return None;
                        }
                        pos
                    }
                };
                if !g.host_observed.contains(&pos)
                    || g.map.get(pos).is_none_or(|tile| tile.pillaged)
                {
                    return None;
                }
                let mut members = 0_u32;
                let mut charges = 0_u32;
                for &uid in &builders {
                    let unit = &g.units[&uid];
                    if unit.kind == "builder"
                        && unit.charges > 0
                        && unit.hp >= 60
                        && !g.is_embarked(unit)
                        && g.wdist_capped(unit.pos, pos, LOCAL_CREW_REACH) <= LOCAL_CREW_REACH
                        && g.route_distance(uid, pos, 0)
                            .is_some_and(|walk| walk <= MAX_CREW_WALK)
                    {
                        members += 1;
                        charges += unit.charges as u32;
                    }
                }
                (members >= MIN_CREW && charges >= MIN_CHARGES).then_some((charges, id))
            })
            .max_by_key(|(charges, id)| (*charges, std::cmp::Reverse(*id)))?;
        Some((plaza, launch, eta, charges))
    }

    pub(in crate::ai::advanced) fn claim_native_royal_society(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) {
        let Some((city, launch, eta, charges)) = self.native_royal_society_claim(g, pid, plan)
        else {
            return;
        };
        if g.apply(
            pid,
            &Action::Produce {
                city,
                item: Self::native_royal_society_item(),
            },
        )
        .is_ok()
        {
            think!(self.journal(), Economy, Decision,
                   "{} starts the Royal Society for {}", g.cities[&city].name, g.cities[&launch].name;
                   "the host quotes {eta:.0} turns, and {charges} existing Builder charges can reach the launch pad");
        }
    }

    pub(super) fn keep_native_royal_society(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        item: &Item,
    ) -> bool {
        *item == Self::native_royal_society_item()
            && self.native_royal_society_lane(g, pid)
            && !g.players[pid]
                .science_projects
                .contains("exoplanet_expedition")
            && g.cities[&cid].queue.first() == Some(item)
            && !Self::royal_society_recent_attack(g, &g.cities[&cid])
            && Self::royal_society_native_turns(g, cid, item, MAX_BUILD_TURNS)
                .is_some_and(|eta| eta + 2.0 < Self::science_support_horizon(g, pid))
    }

    pub(in crate::ai::advanced) fn native_science_reserves_project_builders(
        &self,
        g: &Game,
        pid: usize,
    ) -> bool {
        self.native_royal_society_lane(g, pid)
            && g.player_city_ids(pid)
                .iter()
                .any(|id| g.city_has_district_family(&g.cities[id], crate::name!("spaceport")))
    }

    pub(in crate::ai::advanced) fn royal_society_space_head(item: Option<&Item>) -> bool {
        matches!(item, Some(Item::Project { project }) if LAUNCHES.contains(&project.as_str())
            || matches!(project.as_str(), "lagrange_laser_station" | "terrestrial_laser_station"))
    }
}

#[cfg(test)]
mod tests;
