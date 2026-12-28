//! The Spearthrower Owl's Emissary in the Premier practice rules. Ordinary
//! city effects apply through the Governor roster. These are the effects
//! that cross the borders of the city or the player who hosts him.
use super::*;

impl Game {
    #[inline]
    pub(in crate::game) fn emissary_post(&self, pid: usize) -> Option<&City> {
        if self.base_ruleset != BaseRuleset::CplPractice {
            return None;
        }
        let city = self.established_governor_city(pid, crate::name!("fire_is_born"))?;
        self.expanded_leader_is(pid, "LEADER_LIME_TEO_OWL")
            .then(|| &self.cities[&city])
    }

    #[inline]
    pub(in crate::game) fn emissary_minor(&self, pid: usize) -> Option<usize> {
        let owner = self.emissary_post(pid)?.owner;
        (owner != pid).then_some(owner)
    }

    /// City production tests the receiving city, including the post itself.
    pub(in crate::game) fn emissary_production(
        &self,
        city: &City,
        family: Name,
        building: bool,
    ) -> f64 {
        if self.base_ruleset != BaseRuleset::CplPractice
            || !(matches!(family.as_str(), "commercial_hub" | "harbor")
                || building && family == crate::name!("city_center"))
        {
            return 0.0;
        }
        let Some(post) = self.emissary_post(city.owner) else {
            return 0.0;
        };
        if self.wdist(post.pos, city.pos) > 15 {
            return 0.0;
        }
        let effect = if building {
            crate::name!("nearby_commercial_building_production_pct")
        } else {
            crate::name!("nearby_commercial_district_production_pct")
        };
        self.governor_effect(city.owner, post.id, effect)
    }

    /// The 10-tile requirement is on the levied unit that receives the
    /// ability. Neither the donor nor the target has a distance condition.
    pub(in crate::game) fn emissary_levy_strength(&self, unit: &Unit) -> f64 {
        let Some(post) = self.emissary_post(unit.owner) else {
            return 0.0;
        };
        if self.wdist(post.pos, unit.pos) > 10 {
            return 0.0;
        }
        self.governor_effect(
            unit.owner,
            post.id,
            crate::name!("nearby_levied_unit_strength"),
        )
    }

    /// A Governor on foreign soil belongs to his appointing civilization.
    /// City defense normally only reads the roster of the city's owner.
    pub(in crate::game) fn emissary_garrison(&self, city: &City) -> f64 {
        if self.base_ruleset != BaseRuleset::CplPractice
            || !self.players[city.owner].is_city_state()
        {
            return 0.0;
        }
        self.players
            .iter()
            .filter(|p| p.alive && p.is_major())
            .filter(|p| self.emissary_post(p.id).is_some_and(|c| c.id == city.id))
            .map(|p| self.governor_effect(p.id, city.id, crate::name!("garrison_strength")))
            .sum()
    }

    /// The active attachment targets all cities, then all players meeting
    /// PLAYER_IS_SUZERAIN for that city. There is no radius or owner filter.
    pub(in crate::game) fn emissary_favor(&self, pid: usize) -> f64 {
        if self.base_ruleset != BaseRuleset::CplPractice {
            return 0.0;
        }
        let amount = self
            .players
            .iter()
            .filter(|p| p.alive && p.is_major())
            .filter_map(|p| self.emissary_post(p.id).map(|c| (p.id, c.id)))
            .map(|(owner, cid)| {
                self.governor_effect(owner, cid, crate::name!("suzerain_favor_per_city_state"))
            })
            .sum::<f64>();
        if amount == 0.0 {
            return 0.0;
        }
        amount
            * self
                .players
                .iter()
                .filter(|p| p.alive && p.is_city_state())
                .filter(|p| {
                    self.suzerain_of(p.id) == Some(pid)
                        && !self.is_at_war(pid, p.id)
                        && self.grants_city_state_unique_bonus(pid, &p.civ)
                })
                .count() as f64
    }
}

#[cfg(test)]
mod tests;
