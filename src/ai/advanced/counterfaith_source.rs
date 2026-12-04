//! When conversion closes a seat's last source of its defensive faith, the
//! remaining spreaders reopen recruitment before spending themselves on
//! ordinary targets.

use super::*;

impl AdvancedAi {
    fn city_equipped_to_recruit_missionaries(g: &Game, city: &crate::game::City) -> bool {
        city.buildings.iter().any(|building| {
            g.building_is_family(building, crate::name!("shrine"))
                && !city.pillaged_buildings.contains(building)
        }) && city.districts.iter().any(|(district, position)| {
            g.district_family(*district).as_str() == "holy_site"
                && g.map.get(*position).is_some_and(|tile| !tile.pillaged)
        })
    }

    /// Recover the founder's lost Holy City only when the Missionary can
    /// reopen recruitment with one actual charge. A working source elsewhere
    /// frees the unit to convert its ordinary targets. The host mirror's
    /// pressure markers cannot prove that one charge will restore a majority.
    pub(super) fn founder_reopens_lost_holy_city(
        &self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        faith: &str,
    ) -> bool {
        if !self.founder_holds_the_holy_city
            || !self.religion_seat_or_domination(g)
            || !g.victory_conditions.religious
            || !g.host_observed.is_empty()
            || g.players[pid].religion.as_deref() != Some(faith)
        {
            return false;
        }
        let Some(cid) = g.players[pid].holy_city else {
            return false;
        };
        let Some(city) = g.cities.get(&cid) else {
            return false;
        };
        let Some(unit) = g.units.get(&uid) else {
            return false;
        };
        if city.owner != pid
            || g.city_religion(city) == Some(faith)
            || g.observed_city_religion_markers.contains(&cid)
            || !Self::city_equipped_to_recruit_missionaries(g, city)
            || unit.owner != pid
            || unit.kind != "missionary"
            || unit.religion.as_deref() != Some(faith)
            || unit.charges <= 0
            || unit.moves_left <= 0.0
        {
            return false;
        }
        // Spread targets the unit's city first, then the first adjacent city.
        // Being beside the Holy City is not proof this action would hit it.
        let target = g
            .city_at(unit.pos)
            .or_else(|| g.nbrs(unit.pos).into_iter().find_map(|pos| g.city_at(pos)));
        if target != Some(cid)
            || g.player_city_ids(pid).into_iter().any(|other| {
                let other = &g.cities[&other];
                g.city_religion(other) == Some(faith)
                    && Self::city_equipped_to_recruit_missionaries(g, other)
            })
        {
            return false;
        }
        let spread = Action::Spread { unit: uid };
        let mut probe = g.speculative_clone();
        if probe.apply(pid, &spread).is_err()
            || probe.city_religion(&probe.cities[&cid]) != Some(faith)
            || probe
                .unit_purchase_cost(pid, cid, "missionary", "faith")
                .is_none()
        {
            return false;
        }
        if g.apply(pid, &spread).is_err() {
            return false;
        }
        think!(self.journal(), Faith, Decision, "{} Missionary reopens recruitment in {}", faith, g.cities[&cid].name;
            "founder-holds-the-holy-city: no city recruits our faith and one charge restores a working Shrine city; use it before converting other towns");
        true
    }

    /// When conversion closes our last source of a defensive faith, the
    /// remaining spreaders must reopen recruitment before spending themselves
    /// on ordinary population targets. An existing supplier releases this
    /// priority immediately; additional Holy Sites are not a second mission.
    pub(super) fn counterfaith_recruitment_targets(
        &self,
        g: &Game,
        pid: usize,
        faith: &str,
    ) -> Vec<u32> {
        if self.active_victory_target(g) != Some(VictoryTarget::Domination)
            || !g.victory_conditions.religious
        {
            return Vec::new();
        }
        if let Some(founded) = g.players[pid].religion.as_deref() {
            // Our own faith also needs a working source of replacement
            // spreaders. A missing observed holy-city ID is not a reason to
            // abandon the city's usable recruitment infrastructure.
            if faith != founded {
                return Vec::new();
            }
        } else {
            let Some(threat) = self.adopted_faith_threat(g, pid) else {
                return Vec::new();
            };
            if faith == threat || !self.counterfaith_is_safe(g, pid, faith) {
                return Vec::new();
            }
        }
        let equipped: Vec<u32> = g
            .player_city_ids(pid)
            .into_iter()
            .filter(|cid| Self::city_equipped_to_recruit_missionaries(g, &g.cities[cid]))
            .collect();
        if equipped
            .iter()
            .any(|cid| g.city_religion(&g.cities[cid]) == Some(faith))
        {
            return Vec::new();
        }
        equipped
    }
}

#[cfg(test)]
mod tests;
