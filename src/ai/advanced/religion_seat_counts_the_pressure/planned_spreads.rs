//! Spend charges on separate cities once an earlier spread in this native
//! plan is enough to convert a city. Its observed banner stays authoritative
//! until the host answers. Nothing is kept between plans.
//!
//! A Missionary also spends one before a step that a rival spreader's zone of
//! control would end: see [`AdvancedAi::spreads_before_a_zone_ends_its_turn`].

use super::*;

impl FlipRows {
    /// Seat the followers again after one turn of opposing pressure. The
    /// largest remainders can give a faith half the citizens on less than
    /// half the pressure, or deny it a majority on more. As before, take
    /// no credit for passive pressure of our own.
    fn covers_incoming(mut self, g: &Game, cid: u32, faith: &str) -> bool {
        // FlipRows::observed keeps positive rival rows in banner order.
        // add_spread scales those rows in place. A faith starting at zero
        // needs a new row if it will begin exerting pressure this turn.
        let mut rival = 0;
        for row in &g.observed_city_faiths[&cid] {
            let incoming = row.per_turn.max(0.0);
            match row.religion.as_deref() {
                Some(name) if name == faith => {}
                Some(_) if row.pressure > 0.0 => {
                    self.others[rival] += incoming;
                    rival += 1;
                }
                Some(_) if incoming > 0.0 => self.others.push(incoming),
                Some(_) => {}
                None => self.none += incoming,
            }
        }
        self.holds()
    }
}

impl AdvancedAi {
    /// Korea 20261215T205415Z, turn 46. A Missionary with all three
    /// charges left walked away from Memphis to look for an unseen rival.
    /// Keep the last charge for its existing duties. With charges to spare,
    /// convert a city here before walking off to chart or find another.
    pub(in crate::ai::advanced) fn convert_before_scouting(
        &self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        faith: &str,
    ) -> bool {
        let unit = &g.units[&uid];
        if unit.charges <= 1 || g.host_observed.is_empty() {
            return false;
        }
        let Some((cid, rows)) = self.adjacent_one_charge_conversion(g, pid, uid, true) else {
            return false;
        };
        if spread_target(g, unit.pos) != Some(cid)
            || !g.observed_city_religion_markers.contains(&cid)
            || !rows.covers_incoming(g, cid, faith)
            || self
                .planned_conversions(g, pid, faith, &BTreeMap::from([(cid, 0)]))
                .contains(&cid)
            || g.apply(pid, &Action::Spread { unit: uid }).is_err()
        {
            return false;
        }
        think!(self.journal(), Faith, Decision,
            "Converting {} before scouting", g.cities[&cid].name;
            "one charge here holds the city through next turn's observed rival pressure and leaves a charge in hand");
        true
    }

    /// One step of a quiet march, after [`Self::spreads_before_a_zone_ends_its_turn`].
    pub(in crate::ai::advanced) fn quiet_march_step(
        &self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        target: Pos,
        stop_range: i32,
    ) -> bool {
        // The tile the march would open with: its road's, and where that is
        // shut the closest legal neighbour that gains ground, dry land first.
        // Only read where a wasted turn is possible at all.
        let next = self.spread_worth_taking_here(g, pid, uid).and_then(|_| {
            let here = g.units[&uid].pos;
            let road = g.route_step(uid, target, stop_range);
            if road.is_some_and(|to| g.step_movement_shortfall(uid, to).is_some()) {
                return None;
            }
            road.filter(|to| g.can_move(uid, *to)).or_else(|| {
                g.nbrs(here)
                    .into_iter()
                    .filter(|to| g.wdist(*to, target) < g.wdist(here, target))
                    .filter(|to| g.can_move(uid, *to))
                    .min_by_key(|to| {
                        let wet = g.map.get(*to).is_some_and(|tile| g.rules.is_water(tile));
                        (wet, g.wdist(*to, target), *to)
                    })
            })
        });
        next.is_some_and(|next| self.spreads_before_a_zone_ends_its_turn(g, pid, uid, next))
            || self.base.step_toward_range(g, pid, uid, target, stop_range)
    }

    /// One chosen step past visible raiders, after
    /// [`Self::spreads_before_a_zone_ends_its_turn`].
    pub(in crate::ai::advanced) fn field_march_step(
        &self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        next: Pos,
    ) -> bool {
        self.spreads_before_a_zone_ends_its_turn(g, pid, uid, next)
            || self.base.path_move(g, pid, uid, next)
    }

    /// A Missionary beside a city our faith wants, whose next step stays
    /// beside that city, spreads now when a rival spreader's zone would take
    /// the rest of its Movement on arrival.
    ///
    /// The step used to look free: the unit walked and spread from the new
    /// tile. Civilization VI leaves it no Movement there. Over 28 live
    /// games (December 23 and 24, 2026) 77 Spreads were lost that way, and in
    /// 21 of them the tile the unit had just left was already in reach.
    /// The last charge is left to the rules that keep it.
    pub(in crate::ai::advanced) fn spreads_before_a_zone_ends_its_turn(
        &self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        next: Pos,
    ) -> bool {
        let Some(cid) = self.spread_worth_taking_here(g, pid, uid) else {
            return false;
        };
        if spread_target(g, next) != Some(cid)
            || !g.zone_spends_all_movement_at(uid, next)
            || g.apply(pid, &Action::Spread { unit: uid }).is_err()
        {
            return false;
        }
        think!(self.journal(), Faith, Decision,
            "Missionary {} spreads to {} before it moves on", uid, g.cities[&cid].name;
            "the next tile is in a rival spreader's zone, which would leave no movement to spread from there";
            next);
        true
    }

    /// The one city a Missionary with charges to spare would spread to from
    /// where it stands on a live board, when our faith still wants that city
    /// and no earlier charge this turn already covers it.
    pub(in crate::ai::advanced) fn spread_worth_taking_here(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
    ) -> Option<u32> {
        if pid != crate::game::MIRRORED_SEAT
            || g.host_observed.is_empty()
            || !g.victory_conditions.religious
        {
            return None;
        }
        let unit = g.units.get(&uid)?;
        if unit.owner != pid
            || unit.kind != "missionary"
            || unit.charges <= 1
            || unit.moves_left <= 0.0
            || unit.hp <= super::super::apostle_army::RETREAT_FLOOR
        {
            return None;
        }
        let faith = unit.religion.as_deref()?;
        if g.players[pid].religion.as_deref() != Some(faith)
            || self.active_victory_target(g) != Some(VictoryTarget::Religion)
        {
            return None;
        }
        let cid = spread_target(g, unit.pos)?;
        let city = &g.cities[&cid];
        let wanted = Self::city_needs_religious_support(g, pid, city, faith)
            || (city.owner != pid
                && self.religion_target_war_allowed(g, pid, city.owner, faith)
                && self.religion_campaign_needs_city(g, pid, city, faith)
                && g.city_religion(city) != Some(faith));
        (wanted
            && !self
                .planned_conversions(g, pid, faith, &BTreeMap::from([(cid, 0)]))
                .contains(&cid))
        .then_some(cid)
    }

    /// Only cities in the pressure plan are eligible. A projected conversion
    /// must have a majority even after one more turn of rival pressure. Keep
    /// the ordinary ranking available if there is nowhere else to spread.
    pub(in crate::ai::advanced) fn planned_conversions(
        &self,
        g: &Game,
        pid: usize,
        faith: &str,
        campaigns: &BTreeMap<u32, i32>,
    ) -> BTreeSet<u32> {
        if campaigns.is_empty()
            || pid != crate::game::MIRRORED_SEAT
            || g.host_observed.is_empty()
            || !g.victory_conditions.religious
            || !self.religion_seat_counts_the_pressure
            || self.active_victory_target(g) != Some(VictoryTarget::Religion)
            || g.players[pid].religion.as_deref() != Some(faith)
        {
            return BTreeSet::new();
        }
        let mut projected = BTreeMap::<u32, FlipRows>::new();
        // As in reinforce_fragile_foreign_majority, a short suffix is
        // sufficient. Forgetting an older charge only understates coverage.
        for (seat, action) in g.log.since(g.log.len().saturating_sub(128)).rev() {
            if matches!(action, Action::EndTurn) {
                break;
            }
            let Action::Spread { unit: uid } = action else {
                continue;
            };
            // A unit consumed by the order no longer gives a reliable
            // position, strength or promotion list. Don't guess its target.
            let Some(unit) = g.units.get(uid) else {
                continue;
            };
            if *seat != pid
                || unit.owner != pid
                || unit.moves_left > 0.0
                || unit.religion.as_deref() != Some(faith)
                || !matches!(unit.kind.as_str(), "apostle" | "missionary")
            {
                continue;
            }
            let Some(cid) = spread_target(g, unit.pos) else {
                continue;
            };
            let city = &g.cities[&cid];
            if !campaigns.contains_key(&cid) || !g.observed_city_religion_markers.contains(&cid) {
                continue;
            }
            let rows = match projected.entry(cid) {
                std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
                std::collections::btree_map::Entry::Vacant(entry) => {
                    let Some(rows) = FlipRows::observed(g, city, faith) else {
                        continue;
                    };
                    if rows.holds() {
                        continue;
                    }
                    entry.insert(rows)
                }
            };
            // The order of the spreads doesn't matter. Each adds to our
            // pressure and multiplies only the other faiths' pressures.
            rows.add_spread(Self::spreader_strength(g, *uid));
        }
        projected
            .into_iter()
            .filter_map(|(cid, rows)| {
                (rows.holds() && rows.covers_incoming(g, cid, faith)).then_some(cid)
            })
            .collect()
    }
}

// The host spread order has no city id. Require an unambiguous destination.
pub(in crate::ai::advanced) fn spread_target(g: &Game, pos: Pos) -> Option<u32> {
    g.city_at(pos).or_else(|| {
        let mut adjacent = g.nbrs(pos).into_iter().filter_map(|p| g.city_at(p));
        let cid = adjacent.next()?;
        adjacent.next().is_none().then_some(cid)
    })
}

#[cfg(test)]
mod tests;
