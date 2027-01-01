//! A Builder or a Military Engineer cleans a contaminated City Center.
//!
//! The host applies no Production to anything on contaminated ground: no
//! repair, no building, no unit. A ruined center has no health until it is
//! repaired, and its city falls to the first soldier who walks in. In 80 such
//! strikes on our cities in logged games the repair was first on offer nine
//! turns later at the earliest, or 19 after the larger device, when the fallout
//! had run out. 32 of the cities were lost before that. A Builder or Engineer stood
//! within three tiles of 32 of the 80 in the first four turns. One build
//! charge cleans the tile.
//!
//! A live planning seat first reserves centers its crews can clear in place.
//! Then the capital and the largest remaining centers get the nearest crew.
//! A crew that can arrive with movement left cleans this turn.
//! Otherwise it walks up, and accepts one turn's
//! damage only two tiles or less from the center and only while it survives
//! it. A unit the host has refused leaves the job to others.

use super::*;

/// Farther than this the fallout is about to end by itself.
const CLEANER_DISTANCE: i32 = 8;
/// From here an ordinary walker enters the center next turn with movement
/// left to clean it.
const LAST_LEG: i32 = 2;

impl AdvancedAi {
    /// The contaminated City Center `uid` is to clean, if any.
    pub(super) fn center_to_clean(&self, g: &Game, pid: usize, uid: u32) -> Option<Pos> {
        let mut centers: Vec<_> = g
            .player_city_ids(pid)
            .into_iter()
            .map(|cid| &g.cities[&cid])
            .filter(|city| g.fallout_at(city.pos))
            .map(|city| (!city.is_capital, -city.pop, city.id, city.pos))
            .collect();
        if centers.is_empty() {
            return None;
        }
        let mut cleaners: Vec<(u32, Pos)> = g
            .player_unit_ids(pid)
            .into_iter()
            .filter_map(|id| {
                let unit = &g.units[&id];
                (matches!(unit.kind.as_str(), "builder" | "military_engineer")
                    && unit.charges > 0
                    && unit.hp > 0
                    && !self.refused_to_clean(id))
                .then_some((id, unit.pos))
            })
            .collect();
        // At Ravenna a Builder standing in the affected center walked
        // away, came back, and lost 50 HP before cleaning.
        // Assign in-place work first so a second crew still gets a distinct
        // job. Keep the old order among centers that need a walk.
        let local_first = centers.len() > 1
            && self.plays_planning_rules()
            && super::battle_planner::mirrored_board(g, pid);
        centers.sort_unstable_by_key_shared(|&key| {
            let (_, _, _, center) = key;
            let ready = local_first
                && cleaners
                    .iter()
                    .any(|&(id, pos)| pos == center && g.can_clear_contamination(pid, id));
            (!ready, key)
        });
        for (_, _, _, center) in centers {
            let nearest = cleaners
                .iter()
                .enumerate()
                .map(|(at, &(id, pos))| (g.wdist(pos, center), id, at))
                .filter(|&(distance, _, _)| distance <= CLEANER_DISTANCE)
                .min();
            let Some((_, id, at)) = nearest else {
                continue;
            };
            if id == uid {
                return Some(center);
            }
            cleaners.swap_remove(at);
        }
        None
    }

    /// Whether the host has just turned down this order from `uid`.
    pub(super) fn refused_to_clean(&self, uid: u32) -> bool {
        let clean = Name::new("clear_contamination");
        self.refused_builder_operations
            .get(&uid)
            .is_some_and(|sites| sites.values().any(|names| names.contains(&clean)))
    }

    /// Whether `uid` stands in the fallout on its way to clean a center, and
    /// lives through this turn there.
    pub(super) fn waits_to_clean(&self, g: &Game, pid: usize, uid: u32) -> bool {
        let unit = &g.units[&uid];
        unit.hp > Game::FALLOUT_UNIT_DAMAGE
            && self
                .center_to_clean(g, pid, uid)
                .is_some_and(|center| g.wdist(unit.pos, center) <= LAST_LEG)
    }

    /// Clean the center, or walk towards it. `None` when `uid` has none to
    /// clean or cannot get nearer, so its ordinary work goes on.
    pub(super) fn clean_the_city_center_step(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
    ) -> Option<bool> {
        let center = self.center_to_clean(g, pid, uid)?;
        let clean = Action::ClearContamination { unit: uid };
        if g.units[&uid].pos != center {
            let enter = Action::MoveTo {
                unit: uid,
                to: center,
            };
            // Strikes are rare enough to try the walk on a copy.
            let mut trial = g.clone();
            let this_turn =
                trial.apply(pid, &enter).is_ok() && trial.can_clear_contamination(pid, uid);
            let step = if this_turn {
                enter
            } else {
                Action::MoveTo {
                    unit: uid,
                    to: Self::nearer_to_clean(g, uid, center)?,
                }
            };
            g.apply(pid, &step).ok()?;
            self.builder_targets.remove(&uid);
            if !this_turn {
                return Some(true);
            }
        }
        self.builder_targets.remove(&uid);
        let name = g.city_at(center).map(|cid| g.cities[&cid].name.clone());
        let done = g.apply(pid, &clean).is_ok();
        if done && self.journal().wants(crate::reasoning::Level::Detail) {
            think!(self.journal(), Economy, Detail,
                   "Fallout cleaned from {}", name.unwrap_or_default();
                   "{uid} spends a build charge on the City Center: nothing can be built or \
                    repaired there while it is contaminated";
                   center);
        }
        Some(done)
    }

    /// The tile nearest to `center` where `uid` can end this turn and still
    /// clean it later.
    fn nearer_to_clean(g: &Game, uid: u32, center: Pos) -> Option<Pos> {
        let unit = &g.units[&uid];
        let survives = unit.hp > Game::FALLOUT_UNIT_DAMAGE;
        let now = g.wdist(unit.pos, center);
        g.reachable(uid)
            .into_iter()
            .filter(|&pos| {
                let left = g.wdist(pos, center);
                left < now && (!g.fallout_at(pos) || (survives && left <= LAST_LEG))
            })
            .min_by_key(|&pos| (g.wdist(pos, center), pos))
    }
}

#[cfg(test)]
mod tests;
