//! Spend charges on separate cities once an earlier spread in this native
//! plan is enough to convert a city. Its observed banner stays authoritative
//! until the host answers. Nothing is kept between plans.

use super::*;

impl AdvancedAi {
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
            if !campaigns.contains_key(&cid)
                || !g.observed_city_religion_markers.contains(&cid)
                || g.governor_effect(
                    city.owner,
                    cid,
                    crate::name!("ignore_foreign_religious_pressure"),
                ) > 0.0
            {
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
            let (added, removed) = Self::spreader_strength(g, *uid);
            rows.own += added;
            for other in &mut rows.others {
                *other *= 1.0 - removed;
            }
        }
        projected
            .into_iter()
            .filter_map(|(cid, rows)| {
                let incoming: f64 = g.observed_city_faiths[&cid]
                    .iter()
                    .filter(|r| r.religion.as_deref() != Some(faith))
                    .map(|r| r.per_turn.max(0.0))
                    .sum();
                (rows.holds() && rows.own > rows.none + rows.others.iter().sum::<f64>() + incoming)
                    .then_some(cid)
            })
            .collect()
    }
}

// The host spread order has no city id. Require an unambiguous destination.
fn spread_target(g: &Game, pos: Pos) -> Option<u32> {
    g.city_at(pos).or_else(|| {
        let mut adjacent = g.nbrs(pos).into_iter().filter_map(|p| g.city_at(p));
        let cid = adjacent.next()?;
        adjacent.next().is_none().then_some(cid)
    })
}

#[cfg(test)]
mod tests;
