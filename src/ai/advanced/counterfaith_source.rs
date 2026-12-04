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

    /// A home source already on our faith can safely skip this reinforcement
    /// while we open another source. Retain a two-Missionary buffer and price
    /// even a stronger visible rival whose unit can reach a spread plot next
    /// turn. This is a model pressure calculation, never a native estimate.
    fn model_source_can_spare_its_guard(
        g: &Game,
        pid: usize,
        city: &crate::game::City,
        faith: &str,
    ) -> bool {
        let own = city.pressure.get(faith).copied().unwrap_or(0.0);
        let rival = city
            .pressure
            .iter()
            .filter(|(religion, _)| religion.as_str() != faith)
            .map(|(_, pressure)| *pressure)
            .fold(0.0, f64::max);
        let ordinary = g.rules.units[crate::name!("missionary")].religious_spread;
        if !own.is_finite() || !rival.is_finite() || own - rival < 2.0 * ordinary {
            return false;
        }
        let (own_after, other_after) = g
            .units
            .values()
            .filter(|u| {
                u.owner != pid
                    && u.charges > 0
                    && u.religion.as_deref().is_some_and(|r| r != faith)
                    && g.unit_visible_to(u.id, pid)
                    && f64::from(g.wdist(u.pos, city.pos)) <= g.unit_max_moves(u.id).ceil() + 1.0
            })
            .fold((own, rival), |(ours, theirs), u| {
                let spec = &g.rules.units[u.kind];
                if spec.religious_spread <= 0.0 {
                    return (ours, theirs);
                }
                let base = match u.kind.as_str() {
                    "apostle" => 0.25_f64,
                    "missionary" => 0.10_f64,
                    _ => 0.0_f64,
                };
                let eviction = base
                    .max(g.promotion_effect(u, crate::name!("rival_pressure_removed_pct")) / 100.0)
                    .clamp(0.0, 1.0);
                let amplification =
                    1.0 + g.promotion_effect(u, crate::name!("foreign_spread_pct")) / 100.0;
                let hit =
                    spec.religious_spread * amplification * f64::from(u.hp.clamp(0, 100)) / 100.0;
                (ours * (1.0 - eviction), theirs + hit)
            });
        own_after > other_after
    }

    /// Once our only recruiting city is back on our faith, a second equipped
    /// city can matter more than another spread in the same place. The China
    /// model's t69 autonomous turn reinforced Chengdu instead of opening
    /// Xian. Open the backup only if the guard can spare the charge and the
    /// exact walked route and spread deliver a legal purchase city now.
    pub(super) fn founder_opens_second_recruitment_source(
        &self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        faith: &str,
    ) -> bool {
        if !g.host_observed.is_empty()
            || !self.founder_keeps_two_sources
            || !self.founder_holds_the_holy_city
            || self.active_victory_target(g) != Some(VictoryTarget::Religion)
            || !g.victory_conditions.religious
            || g.players[pid].religion.as_deref() != Some(faith)
        {
            return false;
        }
        let Some(unit) = g.units.get(&uid) else {
            return false;
        };
        if unit.kind != "missionary"
            || unit.owner != pid
            || unit.charges <= 0
            || unit.moves_left <= 0.0
            || unit.religion.as_deref() != Some(faith)
        {
            return false;
        }
        let here = unit.pos;
        let Some(home) = self.holy_city_at_risk(g, pid) else {
            return false;
        };
        let equipped = g
            .player_city_ids(pid)
            .into_iter()
            .filter(|cid| Self::city_equipped_to_recruit_missionaries(g, &g.cities[cid]));
        let (sources, prospects): (Vec<_>, Vec<_>) =
            equipped.partition(|cid| g.city_religion(&g.cities[cid]) == Some(faith));
        if sources.as_slice() != [home]
            || !Self::model_source_can_spare_its_guard(g, pid, &g.cities[&home], faith)
        {
            return false;
        }
        let raiders = self.religious_field_threats(g, pid, uid);
        let apostles = self.theological_threats(g, pid, uid);
        let spread = Action::Spread { unit: uid };
        let target_at = |pos| {
            g.city_at(pos)
                .or_else(|| g.nbrs(pos).into_iter().find_map(|n| g.city_at(n)))
        };
        let horizon = g.unit_max_moves(uid).ceil() as i32;
        let mut choices = Vec::new();
        for cid in prospects {
            let pos = g.cities[&cid].pos;
            if g.wdist(here, pos) > horizon + 1 {
                continue;
            }
            for to in std::iter::once(pos).chain(g.nbrs(pos)) {
                if target_at(to) != Some(cid) {
                    continue;
                }
                let route = if to == here {
                    Vec::new()
                } else {
                    let Some(steps) = g.route_preview(uid, to) else {
                        continue;
                    };
                    steps
                };
                if route.iter().any(|(tile, turn)| {
                    *turn != 0
                        || Self::religious_tile_in_reach(g, pid, *tile, &raiders)
                        || Self::theological_threats_reaching(g, uid, *tile, &apostles) > 0
                }) {
                    continue;
                }
                let moves: Vec<_> = route
                    .into_iter()
                    .map(|(to, _)| Action::Move { unit: uid, to })
                    .collect();
                let mut probe = g.speculative_clone();
                if moves.iter().any(|a| probe.apply(pid, a).is_err())
                    || probe.apply(pid, &spread).is_err()
                    || probe.city_religion(&probe.cities[&cid]) != Some(faith)
                    || probe
                        .unit_purchase_cost(pid, cid, "missionary", "faith")
                        .is_none()
                {
                    continue;
                }
                choices.push((moves.len(), cid, to, moves));
            }
        }
        let Some((_, cid, _, steps)) = choices.into_iter().min_by_key(|x| (x.0, x.1, x.2)) else {
            return false;
        };
        let mut moved = false;
        for step in steps {
            if g.apply(pid, &step).is_err() {
                return moved;
            }
            moved = true;
        }
        if g.apply(pid, &spread).is_err() {
            return moved;
        }
        think!(self.journal(), Faith, Decision, "{} Missionary opens a second faith source in {}", faith, g.cities[&cid].name;
            "founder-keeps-two-sources: the warned Holy City can spare this charge and the exact spread opens a second legal recruiting city");
        true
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
