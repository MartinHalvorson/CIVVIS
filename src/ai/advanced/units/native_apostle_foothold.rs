//! Finish a reachable conversion with the charges already on the front.

use super::super::religion_seat_counts_the_pressure::FlipRows;
use super::*;

mod assignment;
mod coverage;

const RETARGET_DISTANCE: i32 = 9;
const MAX_LOCAL_DISTANCE: i32 = 6;
const MAX_LOCAL_CASTS: u32 = 3;

/// Two nearby spreaders can each spend up to two charges while keeping a
/// final charge for the existing escort or scouting policy. This estimates a
/// joint conversion, never reserves a destination or issues a second order.
fn pair_can_finish(g: &Game, uid: u32, pos: Pos, rows: &FlipRows) -> bool {
    let unit = &g.units[&uid];
    let (add, remove) = AdvancedAi::spreader_strength(g, uid);
    let mut after = rows.clone();
    for _ in 0..(unit.charges - 1).min(2) {
        after.own += add;
        for other in &mut after.others {
            *other *= 1.0 - remove;
        }
    }
    let mut enough = false;
    for partner in g.units.values() {
        if partner.id == uid
            || partner.owner != unit.owner
            || !matches!(partner.kind.as_str(), "apostle" | "missionary")
            || partner.hp < 70
            || partner.religion != unit.religion
            || partner.charges < 2
            || g.wdist(partner.pos, pos) > 4
        {
            continue;
        }
        let (pressure, eviction) = AdvancedAi::spreader_strength(g, partner.id);
        let available = (partner.charges - 1).min(2) as u32;
        let distance = g.wdist(partner.pos, pos);
        let solo = rows.charges(pressure, eviction);
        // Guangzhou t134 had two Missionaries in range, but an Apostle
        // already nearby could convert it alone. Don't send a third unit.
        if distance <= 2 && partner.moves_left > 0.0 && solo == 1 {
            return false;
        }
        if !enough
            && solo > available
            && (1..=available).contains(&after.charges(pressure, eviction))
        {
            enough = distance <= 1
                || (partner.moves_left > 0.0
                    && g.route_step(partner.id, pos, 1)
                        .is_some_and(|step| g.can_move(partner.id, step)));
        }
    }
    enough
}

impl AdvancedAi {
    /// Keep a healthy spreader on a nearby conversion it can finish alone
    /// or with the spare charges of a nearby partner. Saladin's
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
        ranked: impl IntoIterator<Item = Pos, IntoIter: Clone>,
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
        if converted < 2 || converted >= living {
            return None;
        }
        let unit = g.units.get(&uid)?;
        if unit.owner != pid
            || !matches!(unit.kind.as_str(), "apostle" | "missionary")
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
        let trip = g.wdist(current, away);
        if away_city.owner == pid || trip < 5 {
            self.drop_crossing(g, uid);
            return None;
        }

        if converted >= living.div_ceil(2) && trip >= 6 {
            if let Some(index) = self.finish_nearby_conversion(g, uid, faith, trip, ranked.clone())
            {
                self.drop_crossing(g, uid);
                return Some(index);
            }
        }
        if let Some(index) = self.continue_crossing(g, uid, faith, away, ranked.clone()) {
            return Some(index);
        }
        let (index, pos) = coverage::reinforce(g, uid, faith, away_city, ranked)?;
        let city = &g.cities[&g.city_at(pos)?];
        self.start_crossing(g, uid, city);
        think!(self.journal(), Faith, Decision,
            "Spreader {} reinforces the campaign at {}", uid, city.name;
            "nearby spreaders already cover the observed majority twice over around {} and this rival needs more charges", away_city.name;
            pos);
        Some(index + 1)
    }

    fn finish_nearby_conversion(
        &self,
        g: &Game,
        uid: u32,
        faith: &str,
        trip: i32,
        ranked: impl Iterator<Item = Pos>,
    ) -> Option<usize> {
        let unit = &g.units[&uid];
        let pid = unit.owner;
        let current = unit.pos;
        let (spread, eviction) = Self::spreader_strength(g, uid);
        let missionary = unit.kind == "missionary";
        let budget = (unit.charges as u32 - u32::from(missionary)).min(MAX_LOCAL_CASTS);
        let _memo = g.query_memo();
        let (pair, needed, distance, cid, index) = ranked
            .enumerate()
            .filter_map(|(index, pos)| {
                let distance = g.wdist(current, pos);
                if distance > MAX_LOCAL_DISTANCE
                    || (trip < RETARGET_DISTANCE && distance > 2)
                    || !g.host_observed.contains(&pos)
                {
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
                let rows = FlipRows::observed(g, city, faith)?;
                let needed = rows.charges(spread, eviction);
                let pair = needed > budget;
                if needed == 0
                    || ((pair || missionary) && distance > 4)
                    || (pair && !pair_can_finish(g, uid, pos, &rows))
                    || (distance > 1
                        && !g
                            .route_step(uid, pos, 1)
                            .is_some_and(|step| g.can_move(uid, step)))
                {
                    return None;
                }
                Some((pair, needed, distance, id, index + 1))
            })
            .min()?;
        if pair {
            think!(self.journal(), Faith, Decision,
                   "Spreader {} stays near {} with a second spreader", uid, g.cities[&cid].name;
                   "local-pair: two nearby spreaders have enough spare charges to convert the observed city {} tiles away", distance;
                   g.cities[&cid].pos);
            return Some(index);
        }
        think!(self.journal(), Faith, Decision,
               "Spreader {} prioritizes the nearby conversion at {}", uid, g.cities[&cid].name;
               "native-foothold: {} of its own charges can finish the observed city {} tiles away, before a new {}-tile march", needed, distance, trip;
               g.cities[&cid].pos);
        Some(index)
    }
}

#[cfg(test)]
mod tests;
