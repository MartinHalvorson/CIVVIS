//! `encampments-anchor-threatened-frontiers`: value 1–2 frontier Encampments
//! on non-Conquest lanes facing an explored rival border within 14 hexes,
//! preferring sites that screen the approach between our city and the rival.
//!
//! Outside `GrandStrategy::Conquest`, `district_production_value` prices
//! Encampments at 0.0 strategic family value. Yet exposed border cities gain
//! a second independent ranged city-strike every turn, a permanent impassable
//! tile barrier (`can_enter_past` blocks foreign units even at war),
//! `+10/+20/+30` strategic stockpile cap from Barracks/Armory/Military Academy,
//! Production and Housing buildings, and Great General points.

use super::*;

/// Maximum hex distance from an explored living major rival city for a border
/// city to count as a frontier anchor candidate.
const FRONTIER_RIVAL_RADIUS: i32 = 14;
/// Close-border threshold where invasion risk rises sharply.
const CLOSE_FRONTIER_RADIUS: i32 = 10;
/// Maximum empire-wide Encampments encouraged outside Conquest.
const MAX_NON_CONQUEST_ENCAMPMENTS: usize = 2;

impl AdvancedAi {
    /// Additional district score for a frontier Encampment outside Conquest.
    /// Returns `0.0` when off, frozen, in Conquest, for non-Encampment
    /// districts, when the empire already has two Encampments (built or
    /// queued), when the city has not built its first district yet, or when no
    /// explored major rival city lies within [`FRONTIER_RIVAL_RADIUS`].
    pub(super) fn frontier_encampment_anchor_bonus(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
        family: &str,
        pos: Pos,
    ) -> f64 {
        if !self.encampments_anchor_threatened_frontiers
            || !self.plays_planning_rules()
            || family != "encampment"
            || plan.strategy == GrandStrategy::Conquest
        {
            return 0.0;
        }
        let city = &g.cities[&cid];
        // Preserve the city's first specialty district before anchoring its border.
        if city.districts.is_empty() {
            return 0.0;
        }
        let enc_family = crate::name!("encampment");
        let existing_or_queued = g
            .player_city_ids(pid)
            .into_iter()
            .filter(|&other_cid| {
                let other = &g.cities[&other_cid];
                g.city_has_district_family(other, enc_family)
                    || other.queue.iter().any(|item| {
                        matches!(
                            item,
                            Item::District { district, .. }
                                if g.district_family(*district) == enc_family
                        )
                    })
            })
            .count();
        if existing_or_queued >= MAX_NON_CONQUEST_ENCAMPMENTS {
            return 0.0;
        }

        let explored = &g.players[pid].explored;
        let nearest_rival = g
            .cities
            .values()
            .filter(|other| {
                other.owner != pid
                    && g.players[other.owner].alive
                    && g.players[other.owner].is_major()
                    && g.has_met(pid, other.owner)
                    && explored.contains(&other.pos)
            })
            .map(|other| (g.wdist(city.pos, other.pos), other.owner, other.pos))
            .min_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
        let Some((d_city, rival_pid, rival_pos)) = nearest_rival else {
            return 0.0;
        };
        if d_city > FRONTIER_RIVAL_RADIUS {
            return 0.0;
        }

        let mut bonus = 165.0;
        if d_city <= CLOSE_FRONTIER_RADIUS {
            bonus += 25.0;
        }
        if g.is_at_war(pid, rival_pid)
            || g.denounced_active(pid, rival_pid)
            || g.denounced_active(rival_pid, pid)
        {
            bonus += 45.0;
        }
        // Prefer tiles physically positioned between our city center and the
        // nearest rival approach so the Encampment screens the road and doubles
        // defensive strike reach toward the invader.
        if g.wdist(pos, rival_pos) < d_city {
            bonus += 35.0;
        }
        // Strategic stockpile cap headroom matters once Iron/Niter/Coal/Oil unlock.
        let techs = &g.players[pid].techs;
        if techs.contains(&crate::name!("iron_working"))
            || techs.contains(&crate::name!("military_engineering"))
            || techs.contains(&crate::name!("industrialization"))
            || techs.contains(&crate::name!("refining"))
        {
            bonus += 25.0;
        }
        bonus
    }
}

#[cfg(test)]
mod tests;
