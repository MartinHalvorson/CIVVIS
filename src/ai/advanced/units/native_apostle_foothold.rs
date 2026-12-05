//! Finish a reachable conversion with the charges already on the front.

use super::super::religion_seat_counts_the_pressure::FlipRows;
use super::*;

const RETARGET_DISTANCE: i32 = 9;
const MAX_LOCAL_DISTANCE: i32 = 6;
const MAX_LOCAL_CASTS: u32 = 3;

impl AdvancedAi {
    /// A healthy Apostle which can buy a nearby city with its own charges
    /// should not abandon it for an easier city a long march away. Saladin's
    /// Translator left Egypt at t168 with two charges and a forecasted
    /// two-charge conversion within reach. Eleven charged units were near
    /// Egypt on t165, and none was near when it became the final holdout.
    /// The ordinary movement/combat checks still own the actual order.
    pub(super) fn native_apostle_foothold(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        faith: &str,
        ranked: impl IntoIterator<Item = Pos>,
    ) -> Option<usize> {
        if pid != crate::game::MIRRORED_SEAT
            || !self.religion_seat_counts_the_pressure
            || !g.victory_conditions.religious
            || self.lane_lost
            || self.active_victory_target(g) != Some(VictoryTarget::Religion)
        {
            return None;
        }
        let [converted, living] = g
            .observed_public_empire_stats
            .get(&pid)?
            .religious_conversion?;
        if converted < 2 || converted < living.div_ceil(2) || converted >= living {
            return None;
        }
        let unit = g.units.get(&uid)?;
        if unit.owner != pid
            || unit.kind != "apostle"
            || unit.hp < 70
            || unit.charges < 2
            || unit.moves_left <= 0.0
            || unit.religion.as_deref() != Some(faith)
            || g.players[pid].religion.as_deref() != Some(faith)
            || !g.civ_follows_religion(pid, faith)
        {
            return None;
        }
        let current = unit.pos;
        let mut ranked = ranked.into_iter();
        let away = ranked.next()?;
        let away_city = &g.cities[&g.city_at(away)?];
        if away_city.owner == pid || g.wdist(current, away) < RETARGET_DISTANCE {
            return None;
        }

        let (spread, eviction) = Self::spreader_strength(g, uid);
        let budget = (unit.charges as u32).min(MAX_LOCAL_CASTS);
        let _memo = g.query_memo();
        let (needed, distance, cid, index) = ranked
            .enumerate()
            .filter_map(|(index, pos)| {
                let distance = g.wdist(current, pos);
                if distance > MAX_LOCAL_DISTANCE || !g.host_observed.contains(&pos) {
                    return None;
                }
                let id = g.city_at(pos)?;
                let city = &g.cities[&id];
                let rival = &g.players[city.owner];
                if city.owner == pid
                    || !rival.alive
                    || rival.is_minor
                    || rival.is_barbarian
                    || rival.is_free_city
                    || g.same_team(pid, rival.id)
                    || g.is_at_war(pid, rival.id)
                    || g.observed_majority_religion.get(&rival.id)? == faith
                    || !g.observed_city_religion_markers.contains(&id)
                    || g.city_religion(city) == Some(faith)
                    || g.governor_effect(
                        rival.id,
                        id,
                        crate::name!("ignore_foreign_religious_pressure"),
                    ) > 0.0
                {
                    return None;
                }
                let needed = FlipRows::observed(g, city, faith)?.charges(spread, eviction);
                if !(1..=budget).contains(&needed)
                    || (distance > 1
                        && !g
                            .route_step(uid, pos, 1)
                            .is_some_and(|step| g.can_move(uid, step)))
                {
                    return None;
                }
                Some((needed, distance, id, index + 1))
            })
            .min()?;
        think!(self.journal(), Faith, Decision,
               "Apostle {} prioritizes the nearby conversion at {}", uid, g.cities[&cid].name;
               "native-foothold: {} of its own charges can finish the observed city {} tiles away, before a new {}-tile march", needed, distance, g.wdist(current, away);
               g.cities[&cid].pos);
        Some(index)
    }
}

#[cfg(test)]
mod tests;
