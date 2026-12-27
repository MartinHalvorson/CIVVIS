//! `empires-build-civic-tempo-theaters`: price 1-3 high-adjacency Theater
//! Squares and their Amphitheaters in mature non-Culture empires whose civic
//! tree lags behind Tier-3 Governments / Enlightenment / Globalization.
//!
//! Why:
//! - In live Series 3 Game 4 (t178), all three of our seats (`p2` 10 cities,
//!   `p3` 12 cities, `p5` 10 cities — 32 cities total!) built **zero** Theater
//!   Squares, stalling at 27-34 Civics in Tier-2 Governments (Monarchy,
//!   Merchant Republic, Theocracy) without Tier-3 Governments, Globalization,
//!   or strong Domestic Tourist defense.
//! - Building 1-3 high-adjacency Theater Squares (`+2+` beside Wonders,
//!   Entertainment Complexes, Water Parks, or Government Plaza) plus
//!   Amphitheaters in mature non-Culture cities unlocks Feudalism/Enlightenment
//!   (`Rationalism`), Nationalism (Corps), Mobilization (Armies), Tier-3
//!   Governments, and Globalization (`International Space Agency`).
//!
//! Uses only own cities, own civics, own districts, and standard Civ VI rules.
//! Opt-in (`empires_build_civic_tempo_theaters = false`) and gated on
//! `self.plays_planning_rules()`.

use super::*;

impl AdvancedAi {
    /// Count standing, founded, or queued Theater Squares owned by `pid`.
    fn empire_theater_square_count(g: &Game, pid: usize) -> usize {
        let theater = crate::name!("theater_square");
        g.player_city_ids(pid)
            .into_iter()
            .filter(|cid| {
                let city = &g.cities[cid];
                g.city_has_district_family(city, theater) || city.queue.iter().any(|item| {
                    matches!(
                        item,
                        Item::District { district, .. } if g.district_family(*district) == theater
                    )
                }) || city.owned_tiles.iter().any(|&pos| {
                    g.map
                        .get(pos)
                        .and_then(|t| t.district_foundation.as_ref())
                        .is_some_and(|f| g.district_family(f.district) == theater)
                })
            })
            .count()
    }

    /// Whether a non-Culture empire still needs civic tempo (lacking Tier-3
    /// Governments, Enlightenment, or Globalization).
    fn empire_needs_civic_tempo(g: &Game, pid: usize) -> bool {
        let civics = &g.players[pid].civics;
        let has_tier3_gov = civics.contains(&crate::name!("suffrage"))
            || civics.contains(&crate::name!("class_struggle"))
            || civics.contains(&crate::name!("totalitarianism"));
        let has_globalization = civics.contains(&crate::name!("globalization"));
        let has_enlightenment = civics.contains(&crate::name!("the_enlightenment"));
        !(has_tier3_gov && has_globalization && has_enlightenment)
    }

    /// Additive `district_production_value` score for a high-adjacency Theater
    /// Square in a mature non-Culture city when civic tempo lags. Exact `0.0`
    /// with the gene off, `!self.plays_planning_rules()`, or on Culture seats.
    pub(super) fn civic_tempo_theater_district_bonus(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        district: Name,
        pos: Pos,
        strategy: GrandStrategy,
    ) -> f64 {
        if !self.empires_build_civic_tempo_theaters
            || !self.plays_planning_rules()
            || !g.players[pid].is_major()
            || matches!(strategy, GrandStrategy::Culture | GrandStrategy::Recovery)
            || g.district_family(district) != "theater_square"
            || !Self::empire_needs_civic_tempo(g, pid)
        {
            return 0.0;
        }
        let n_cities = g.player_city_ids(pid).len();
        if n_cities < 4 {
            return 0.0;
        }
        let target_theaters = (n_cities / 4).clamp(1, 3);
        if Self::empire_theater_square_count(g, pid) >= target_theaters {
            return 0.0;
        }
        let Some(city) = g.cities.get(&cid) else {
            return 0.0;
        };
        // Only mature cities that already have at least one specialty district.
        if city.pop < 7 || city.districts.is_empty() {
            return 0.0;
        }
        let adj = g.district_yields(district, pos).culture;
        if adj < 1.5 {
            return 0.0;
        }
        (190.0 + adj.min(6.0) * 55.0).min(520.0)
    }

    /// Additive `Item::Building` score for an Amphitheater in a non-Culture
    /// city with a standing Theater Square while civic tempo lags. Exact `0.0`
    /// with the gene off or `!self.plays_planning_rules()`.
    pub(super) fn civic_tempo_theater_building_bonus(
        &self,
        g: &Game,
        pid: usize,
        building: Name,
        strategy: GrandStrategy,
    ) -> f64 {
        if !self.empires_build_civic_tempo_theaters
            || !self.plays_planning_rules()
            || !g.players[pid].is_major()
            || matches!(strategy, GrandStrategy::Culture | GrandStrategy::Recovery)
            || building != "amphitheater"
            || !Self::empire_needs_civic_tempo(g, pid)
        {
            return 0.0;
        }
        240.0
    }
}

#[cfg(test)]
mod tests;
