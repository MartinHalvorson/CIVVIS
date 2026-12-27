//! `ecstatic-cities-skip-redundant-amenities`: taper marginal Amenity
//! production weights once a city is already Happy or Ecstatic.
//!
//! In Civilization VI Gathering Storm, Ecstatic (`>= +5` amenity surplus) is
//! the maximum happiness band (`+20%` yields and growth); extra amenities at
//! `+6` or higher yield zero additional production, science, culture, or gold.
//!
//! Shipped district, building, and regional-amenity scoring all pay their full
//! baseline amenity weight (`amenity_gain * 55.0`, `spec.amenity * 30.0`, and
//! `30.0 * REGIONAL_AMENITY_REACH_DISCOUNT` per neighbor) even when every
//! affected city is already `+6` Ecstatic. In Live Series 3 Game 3 (turn 120),
//! Mali's `+6` Ecstatic capital `Niani` built an `Arena` while every city in
//! the empire stood at `+3` to `+6`, and Gran Colombia's 33-prod `Guayaquil`
//! (`+4`, surrounded by `+4` to `+7` cities) built a second `Entertainment
//! Complex` instead of a Theater Square or Commercial Hub.
//!
//! With this opt-in gene enabled:
//! - `surplus <= 2` (Displeased, Content, or below Happy): `1.0` (unchanged).
//! - `surplus` in `3..=4` (Happy, approaching Ecstatic `+5`): `0.55`.
//! - `surplus == 5` (Ecstatic with zero growth cushion): `0.15`.
//! - `surplus >= 6` (Ecstatic with growth cushion): `0.0` (no redundant local
//!   amenity credit, while a regional Zoo/Stadium still earns full credit for
//!   any non-Ecstatic neighbor cities it reaches).

use super::*;

impl AdvancedAi {
    /// Multiplier applied to the baseline local or per-neighbor amenity weight
    /// in district, building, and regional-reach scoring.
    ///
    /// Always `1.0` when the gene is off or on frozen/legacy chairs.
    pub(super) fn amenity_surplus_weight(&self, surplus: i64) -> f64 {
        if !self.ecstatic_cities_skip_redundant_amenities || !self.plays_planning_rules() {
            return 1.0;
        }
        match surplus {
            ..=2 => 1.0,
            3 | 4 => 0.55,
            5 => 0.15,
            _ => 0.0,
        }
    }

    /// Regional amenity reach weighted by each reached neighbor's own
    /// `amenity_surplus_weight`, so an Ecstatic capital can still build a Zoo
    /// or Stadium for Displeased neighbors while skipping one when every
    /// neighbor is already Ecstatic.
    pub(super) fn regional_amenity_reach_weighted(
        &self,
        g: &Game,
        pid: usize,
        city: &crate::game::City,
        building: &Name,
        spec: &crate::rules::BuildingSpec,
    ) -> f64 {
        if !self.ecstatic_cities_skip_redundant_amenities || !self.plays_planning_rules() {
            return Self::regional_amenity_reach(g, pid, city, building, spec);
        }
        if spec.regional_range <= 0 || spec.amenity <= 0.0 {
            return 0.0;
        }
        let range = spec.regional_range;
        let own: Vec<&crate::game::City> = g
            .cities
            .values()
            .filter(|other| other.owner == pid)
            .collect();
        own.iter()
            .filter(|other| other.id != city.id && g.wdist(city.pos, other.pos) <= range)
            .filter(|other| {
                !own.iter().any(|source| {
                    source.buildings.contains(building) && g.wdist(source.pos, other.pos) <= range
                })
            })
            .map(|other| {
                let surplus = g.city_amenity_surplus(other);
                let need = (-surplus).max(0) as f64;
                (30.0 + need * 22.0)
                    * REGIONAL_AMENITY_REACH_DISCOUNT
                    * self.amenity_surplus_weight(surplus)
            })
            .sum()
    }
}

#[cfg(test)]
mod tests;
