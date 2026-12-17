//! Pay one forecasted conversion instead of scouting with its final charge.

use super::super::religion_seat_counts_the_pressure::FlipRows;
use super::*;
use std::cmp::Reverse;

impl AdvancedAi {
    pub(super) fn spend_native_holdout_missionary_charge(
        &self,
        g: &mut Game,
        pid: usize,
        offensive: bool,
    ) -> bool {
        if !offensive
            || pid != crate::game::MIRRORED_SEAT
            || g.host_observed.is_empty()
            || g.observed_city_faiths.is_empty()
            || !g.victory_conditions.religious
            || !self.last_charge_joins_the_army
            || !self.religion_seat_counts_the_pressure
            || !self.religion_finishes_majorities
            || self.active_victory_target(g) != Some(VictoryTarget::Religion)
            || g.players[pid].team.is_some()
        {
            return false;
        }
        let Some(faith) = g.players[pid].religion.as_deref() else {
            return false;
        };
        if !g.civ_follows_religion(pid, faith) {
            return false;
        }
        let mut holdout = None;
        let mut converted = 0;
        for rival in g.players.iter().filter(|rival| {
            rival.id != pid
                && rival.alive
                && !rival.is_minor
                && !rival.is_barbarian
                && !rival.is_free_city
        }) {
            match g.observed_majority_religion.get(&rival.id) {
                Some(religion) if religion == faith => converted += 1,
                Some(_) if holdout.is_none() => holdout = Some(rival.id),
                // An unreported majority is not a converted civilization.
                _ => return false,
            }
        }
        let Some(holdout) = holdout.filter(|&rival| {
            converted > 0 && self.religion_target_war_allowed(g, pid, rival, faith)
        }) else {
            return false;
        };
        let Some((_, uid, city)) = g
            .player_unit_ids(pid)
            .into_iter()
            .filter_map(|uid| {
                let unit = &g.units[&uid];
                if unit.kind != "missionary"
                    || unit.charges != 1
                    || unit.religion.as_deref() != Some(faith)
                    || unit.moves_left <= 0.0
                    || unit.acted
                    || g.is_embarked(unit)
                {
                    return None;
                }
                // Spread has no target argument. Require it to resolve to
                // one city even if the host orders its neighbors differently.
                let mut neighbors = g.nbrs(unit.pos).into_iter().filter_map(|p| g.city_at(p));
                let cid = if let Some(center) = g.city_at(unit.pos) {
                    if neighbors.next().is_some() {
                        return None;
                    }
                    center
                } else {
                    let candidate = neighbors.next()?;
                    if neighbors.next().is_some() {
                        return None;
                    }
                    candidate
                };
                let city = &g.cities[&cid];
                if city.owner != holdout
                    || !g.host_observed.contains(&city.pos)
                    || !g.observed_city_religion_markers.contains(&cid)
                    || g.city_religion(city) == Some(faith)
                    || g.governor_effect(
                        city.owner,
                        cid,
                        crate::name!("ignore_foreign_religious_pressure"),
                    ) > 0.0
                {
                    return None;
                }
                let spread = g.rules.units[unit.kind].religious_spread
                    * (1.0 + g.promotion_effect(unit, "foreign_spread_pct") / 100.0)
                    * f64::from(unit.hp.clamp(0, 100))
                    / 100.0;
                let eviction =
                    0.10_f64.max(g.promotion_effect(unit, "rival_pressure_removed_pct") / 100.0);
                (FlipRows::observed(g, city, faith)?.charges(spread, eviction) == 1
                    && self.keeps_its_last_charge(g, pid, uid))
                .then_some((Reverse(unit.hp), uid, cid))
            })
            .min()
        else {
            return false;
        };
        // Native city faith rows are a snapshot, not a prediction written
        // back by applying Spread. Do not buy the same flip twice because two
        // scouts reach it. Take at most one shortcut in this unit pass.
        if g.apply(pid, &Action::Spread { unit: uid }).is_err() {
            return false;
        }
        think!(self.journal(), Faith, Decision,
               "The Missionary spends its kept charge in {}", g.cities[&city].name;
               "all other majors already follow our faith, and the host's observed pressure puts this city one charge away");
        true
    }
}

#[cfg(test)]
mod tests;
