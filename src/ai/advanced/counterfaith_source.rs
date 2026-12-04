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

    /// A recoverable founder needs an actual Holy Site, a usable Shrine and
    /// no other city already supplying this faith. Host majorities cannot
    /// certify the model's next-spread pressure or purchase legality.
    fn lost_founder_recruitment_city(&self, g: &Game, pid: usize, faith: &str) -> Option<u32> {
        if !self.founder_holds_the_holy_city
            || !self.religion_seat_or_domination(g)
            || !g.victory_conditions.religious
            || !g.host_observed.is_empty()
            || g.players[pid].religion.as_deref() != Some(faith)
        {
            return None;
        }
        let cid = g.players[pid].holy_city?;
        let city = g.cities.get(&cid)?;
        if city.owner != pid
            || g.city_religion(city) == Some(faith)
            || g.observed_city_religion_markers.contains(&cid)
            || !Self::city_equipped_to_recruit_missionaries(g, city)
            || g.player_city_ids(pid).into_iter().any(|other| {
                let other = &g.cities[&other];
                g.city_religion(other) == Some(faith)
                    && Self::city_equipped_to_recruit_missionaries(g, other)
            })
        {
            return None;
        }
        Some(cid)
    }

    fn exact_founder_recovery_spread(
        g: &Game,
        pid: usize,
        cid: u32,
        uid: u32,
        faith: &str,
    ) -> Option<Action> {
        let unit = g.units.get(&uid)?;
        if unit.owner != pid
            || unit.kind != "missionary"
            || unit.religion.as_deref() != Some(faith)
            || unit.charges <= 0
            || unit.moves_left <= 0.0
        {
            return None;
        }
        // Spread targets the unit's city first, then the first adjacent city.
        // Being beside the Holy City is not proof this action would hit it.
        let target = g
            .city_at(unit.pos)
            .or_else(|| g.nbrs(unit.pos).into_iter().find_map(|pos| g.city_at(pos)));
        if target != Some(cid) {
            return None;
        }
        let spread = Action::Spread { unit: uid };
        let mut probe = g.speculative_clone();
        (probe.apply(pid, &spread).is_ok()
            && probe.city_religion(&probe.cities[&cid]) == Some(faith)
            && probe
                .unit_purchase_cost(pid, cid, "missionary", "faith")
                .is_some())
        .then_some(spread)
    }

    fn apply_founder_recovery(
        &self,
        g: &mut Game,
        pid: usize,
        cid: u32,
        faith: &str,
        spread: &Action,
        before_planning: bool,
    ) -> bool {
        if g.apply(pid, spread).is_err() {
            return false;
        }
        let timing = if before_planning {
            "before planning"
        } else {
            "in the unit phase"
        };
        think!(self.journal(), Faith, Decision, "{} Missionary reopens recruitment in {}", faith, g.cities[&cid].name;
            "founder-holds-the-holy-city: no city recruits our faith and one charge restores a working Shrine city {timing}");
        true
    }

    /// If a Religion founder can restore its only source without moving, do
    /// it on the real model board before the rest of the turn is planned. In
    /// the matched Chengdu opening, the same legal spreads at the end of the
    /// unit passes reopened recruitment but changed the city's growth and
    /// Temple timing. Planning against the restored source held it through
    /// the later Buddhist wave. The normal unit pass still handles movement
    /// and situations where early flight, combat, or healing has priority.
    pub(super) fn founder_reopens_before_planning(&self, g: &mut Game, pid: usize) -> bool {
        if g.current != pid
            || g.winner.is_some()
            || !g.host_observed.is_empty()
            || self.active_victory_target(g) != Some(VictoryTarget::Religion)
        {
            return false;
        }
        let Some(faith) = g.players[pid].religion.clone() else {
            return false;
        };
        let Some(cid) = self.lost_founder_recruitment_city(g, pid, &faith) else {
            return false;
        };
        for uid in g.player_unit_ids(pid) {
            let Some(spread) = Self::exact_founder_recovery_spread(g, pid, cid, uid, &faith) else {
                continue;
            };
            let pos = g.units[&uid].pos;
            let raiders = self.religious_field_threats(g, pid, uid);
            let apostles = self.theological_threats(g, pid, uid);
            if Self::religious_tile_in_reach(g, pid, pos, &raiders)
                || Self::theological_threats_reaching(g, uid, pos, &apostles) > 0
                || self.religious_unit_holds_to_heal(g, pid, uid)
                || self.keeps_its_last_charge(g, pid, uid)
            {
                continue;
            }
            self.journal().begin_turn(g.turn, pid);
            return self.apply_founder_recovery(g, pid, cid, &faith, &spread, true);
        }
        false
    }

    /// Tactical fallback when the unit phase has already started. It uses the
    /// same exact legal restoration, not a second pressure model.
    pub(super) fn founder_reopens_lost_holy_city(
        &self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        faith: &str,
    ) -> bool {
        let Some(cid) = self.lost_founder_recruitment_city(g, pid, faith) else {
            return false;
        };
        let Some(spread) = Self::exact_founder_recovery_spread(g, pid, cid, uid, faith) else {
            return false;
        };
        self.apply_founder_recovery(g, pid, cid, faith, &spread, false)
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
