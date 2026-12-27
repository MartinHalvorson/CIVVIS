//! `point-blank-barbarian-dodge-saves-builders` (opt-in): without restoring
//! the paralyzing multi-tile barbarian freeze that `builders-work-through-raiders`
//! removed, gives unstacked Builders a point-blank survival reflex against
//! visible barbarian military units standing adjacent (`wdist <= 1`):
//!
//! 1. If an unstacked Builder outside our City Centers has a visible barbarian
//!    military unit standing directly adjacent (`wdist == 1`), it immediately
//!    steps to a safe tile (preferring our City Center, a tile with our
//!    military unit, or a tile at `wdist >= 2` from every visible barbarian).
//! 2. When walking toward a job, refuses to land unstacked on a tile adjacent
//!    (`wdist <= 1`) to a visible barbarian military unit—taking a safe
//!    sidestep or holding on its currently safe tile instead.
//!
//! 300-map autopsy measured 438 Builders lost to barbarians (1.46/game) under
//! `builders-work-through-raiders` + `builders-dodge-the-war-reach` (which
//! leaves barbarians entirely out of the Builder reach envelope).
//!
//! Off by default (`AdvancedAi::legacy()` and frozen rival chairs stay
//! bit-identical). Grep the journal for
//! `point-blank-barbarian-dodge-saves-builders:`.

use super::*;

impl AdvancedAi {
    fn tile_is_covered_for_builder(g: &Game, pid: usize, pos: Pos) -> bool {
        if g.city_at(pos)
            .is_some_and(|cid| g.cities.get(&cid).is_some_and(|c| c.owner == pid))
        {
            return true;
        }
        g.unit_ids_at(pos).iter().any(|other| {
            g.units.get(other).is_some_and(|u| {
                u.owner == pid
                    && g.rules
                        .units
                        .get(u.kind)
                        .is_some_and(|spec| spec.class == "military")
            })
        })
    }

    fn visible_barbarian_raiders(&self, g: &Game, pid: usize) -> Vec<Pos> {
        let visible = self.battlefront_visibility(g, pid);
        g.units
            .values()
            .filter(|u| {
                u.owner != pid
                    && g.players.get(u.owner).is_some_and(|p| p.is_barbarian)
                    && g.sees(&visible, u.pos)
                    && g.rules.units.get(u.kind).is_some_and(|spec| {
                        spec.class == "military" && spec.domain.as_deref() != Some("sea")
                    })
            })
            .map(|u| u.pos)
            .collect()
    }

    fn tile_in_point_blank_barb_capture(g: &Game, pid: usize, pos: Pos, raiders: &[Pos]) -> bool {
        if Self::tile_is_covered_for_builder(g, pid, pos) {
            return false;
        }
        raiders.iter().any(|rpos| g.wdist(pos, *rpos) <= 1)
    }

    /// Immediate dodge if an unstacked Builder currently stands directly
    /// adjacent (`wdist == 1`) to a visible barbarian military unit. Returns
    /// `Some(true)` if the Builder stepped to safety, `None` otherwise.
    pub(super) fn builder_point_blank_barbarian_dodge(
        &self,
        g: &mut Game,
        pid: usize,
        uid: u32,
    ) -> Option<bool> {
        if !self.point_blank_barbarian_dodge_saves_builders || !self.plays_planning_rules() {
            return None;
        }
        let unit = g.units.get(&uid)?;
        if unit.owner != pid || unit.kind != "builder" || unit.moves_left <= 0.0 {
            return None;
        }
        let here = unit.pos;
        let raiders = self.visible_barbarian_raiders(g, pid);
        if raiders.is_empty() || !Self::tile_in_point_blank_barb_capture(g, pid, here, &raiders) {
            return None;
        }
        let best_escape = g
            .reachable(uid)
            .into_iter()
            .filter(|pos| {
                *pos != here && !Self::tile_in_point_blank_barb_capture(g, pid, *pos, &raiders)
            })
            .max_by(|a, b| {
                let rank = |pos: Pos| {
                    let in_city = u8::from(
                        g.city_at(pos)
                            .is_some_and(|cid| g.cities.get(&cid).is_some_and(|c| c.owner == pid)),
                    );
                    let covered = u8::from(Self::tile_is_covered_for_builder(g, pid, pos));
                    let min_dist = raiders.iter().map(|r| g.wdist(pos, *r)).min().unwrap_or(99);
                    (in_city, covered, min_dist, std::cmp::Reverse(pos))
                };
                rank(*a).cmp(&rank(*b))
            })?;
        if g.apply(
            pid,
            &Action::MoveTo {
                unit: uid,
                to: best_escape,
            },
        )
        .is_ok()
        {
            think!(self.journal(), Expansion, Decision,
                "Builder dodges a point-blank barbarian from {:?} to {:?}", here, best_escape;
                "point-blank-barbarian-dodge-saves-builders: avoided adjacent capture without \
                 freezing work against distant raiders";
                best_escape);
            return Some(true);
        }
        None
    }

    /// Safe step wrapper: refuses to walk an unstacked Builder onto a tile
    /// directly adjacent (`wdist <= 1`) to a visible barbarian military unit.
    /// Returns `Some(acted)` when the gene overrides the raw step, or `None`
    /// to delegate to normal movement.
    pub(super) fn builder_point_blank_safe_step(
        &self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        target: Pos,
    ) -> Option<bool> {
        if !self.point_blank_barbarian_dodge_saves_builders || !self.plays_planning_rules() {
            return None;
        }
        let unit = g.units.get(&uid)?;
        if unit.owner != pid || unit.kind != "builder" || unit.moves_left <= 0.0 {
            return None;
        }
        let raiders = self.visible_barbarian_raiders(g, pid);
        if raiders.is_empty() {
            return None;
        }
        let planned = g.route_step(uid, target, 0)?;
        if !Self::tile_in_point_blank_barb_capture(g, pid, planned, &raiders) {
            return None;
        }
        let here = unit.pos;
        let cur_dist = g.wdist(here, target);
        // Pick a safe reachable neighbor that still reduces or keeps distance to target.
        let sidestep = g
            .reachable(uid)
            .into_iter()
            .filter(|pos| {
                *pos != here
                    && g.wdist(*pos, target) <= cur_dist
                    && !Self::tile_in_point_blank_barb_capture(g, pid, *pos, &raiders)
            })
            .min_by(|a, b| {
                g.wdist(*a, target)
                    .cmp(&g.wdist(*b, target))
                    .then_with(|| a.cmp(b))
            });
        if let Some(step) = sidestep {
            if g.apply(
                pid,
                &Action::MoveTo {
                    unit: uid,
                    to: step,
                },
            )
            .is_ok()
            {
                think!(self.journal(), Expansion, Detail,
                    "Builder sidesteps a point-blank barbarian to {:?}", step;
                    "point-blank-barbarian-dodge-saves-builders: avoided stepping beside raider at {:?}",
                    planned;
                    step);
                return Some(true);
            }
        }
        // Hold safely where we stand rather than stepping into adjacent capture.
        Some(false)
    }
}

#[cfg(test)]
mod tests;
