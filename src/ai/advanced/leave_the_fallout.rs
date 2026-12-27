//! No unit of ours ends its turn on contaminated ground it can walk off.
//!
//! Fallout takes 50 from every unit that ends its turn in it, for the 10 or 20
//! turns after a strike (`docs/FIDELITY.md`, "Fallout on the live board"). The
//! passes that price a route avoid it, but a unit that has no route to walk is
//! not asked: a Builder holding its decision because a raider might reach the
//! next tile, a garrison at its post, a Missionary with nobody to convert. In
//! 17 logged games with strikes on our cities 97 units, 39 of them Builders,
//! stood through it once and were gone the turn after.
//!
//! So this runs last, on what every other pass left standing. A unit with
//! movement left on such a tile walks to clean ground it reaches this turn: out
//! of an enemy's reach if it can, then where the least fire falls, then the
//! nearest. Where none is in reach it goes as far as it gets towards the
//! nearest, or, if a turn there would kill it, cleans the tile under it. One reason to stay: the strike has left it more than one turn's
//! damage, no enemy reaches it here, and one reaches every way out.

use super::*;
use std::cmp::Reverse;

/// How far to look for clean ground beyond this turn's walk. A thermonuclear
/// blast is two tiles in radius, and strikes come in clusters.
#[allow(non_snake_case)]
#[inline(always)]
fn CLEAN_GROUND_SEARCH() -> i32 { crate::ai::knobs::i(307, 6) }

impl AdvancedAi {
    pub(super) fn leave_the_fallout(&self, g: &mut Game, pid: usize) {
        let standing = |g: &Game, uid: u32| {
            g.units.get(&uid).is_some_and(|unit| {
                let spec = &g.rules.units[unit.kind];
                unit.owner == pid
                    && unit.hp > 0
                    && unit.moves_left > 0.0
                    && g.fallout_at(unit.pos)
                    && spec.domain.as_deref() != Some("air")
                    // The host walks a Trader itself, and a Spy is on no tile.
                    && unit.kind != "trader"
                    && unit.kind != "spy"
            })
        };
        let units: Vec<u32> = g
            .player_unit_ids(pid)
            .into_iter()
            .filter(|&uid| standing(g, uid))
            .collect();
        for uid in units {
            // One it is linked to may have taken it along; one on its way to
            // clean a City Center has counted the cost.
            if !standing(g, uid) || self.waits_to_clean(g, pid, uid) {
                continue;
            }
            let from = g.units[&uid].pos;
            let exit = self.way_out_of_the_fallout(g, pid, uid);
            // No clean tile in reach and another turn here kills it: a Builder
            // or an Engineer can still clean the ground it stands on.
            if g.units[&uid].hp <= Game::FALLOUT_UNIT_DAMAGE
                && exit.is_none_or(|to| g.fallout_at(to))
                && !self.refused_to_clean(uid)
                && g.apply(pid, &Action::ClearContamination { unit: uid })
                    .is_ok()
            {
                continue;
            }
            let Some(to) = exit else {
                continue;
            };
            let kind = g.units[&uid].kind;
            if g.apply(pid, &Action::MoveTo { unit: uid, to }).is_ok()
                && self.journal().wants(crate::reasoning::Level::Detail)
            {
                let clean = !g.fallout_at(to);
                think!(self.journal(), Military, Detail,
                       "{} leaves the fallout", crate::reasoning::plain(kind.as_str());
                       "{uid} walks from {from:?} to {}ground; a turn here takes {}",
                       if clean { "clean " } else { "the edge of the contaminated " },
                       Game::FALLOUT_UNIT_DAMAGE;
                       to);
            }
        }
    }

    /// Where `uid` should end this turn instead, or `None` to stay.
    fn way_out_of_the_fallout(&self, g: &Game, pid: usize, uid: u32) -> Option<Pos> {
        let unit = &g.units[&uid];
        let here = unit.pos;
        let reach = g.reachable(uid);
        let envelopes = self.base.enemy_attack_envelopes(g, pid);
        let threatened = |pos: Pos| BasicAi::anything_can_reach(g, pid, pos, &envelopes);
        let best = reach
            .iter()
            .copied()
            .filter(|&pos| pos != here && !g.fallout_at(pos))
            .map(|pos| {
                let fire = BasicAi::incoming_damage(g, pid, uid, pos, &envelopes).total;
                (
                    threatened(pos),
                    fire.round() as i64,
                    g.wdist(here, pos),
                    pos,
                )
            })
            .min();
        if let Some((risky, _, _, pos)) = best {
            // `anything_can_reach` counts the fallout itself, so ask for a
            // soldier by name.
            let quiet_here = BasicAi::incoming_damage(g, pid, uid, here, &envelopes).total
                <= f64::from(Game::FALLOUT_UNIT_DAMAGE);
            let stays = risky && quiet_here && unit.hp > Game::FALLOUT_UNIT_DAMAGE;
            return (!stays).then_some(pos);
        }
        // Nothing clean this turn: get as near as this turn allows.
        let exits: Vec<Pos> = g
            .wdisk(here, CLEAN_GROUND_SEARCH())
            .into_iter()
            .filter(|&pos| {
                !g.fallout_at(pos) && g.map.get(pos).is_some_and(|tile| g.rules.is_passable(tile))
            })
            .collect();
        let gap = |pos: Pos| exits.iter().map(|&exit| g.wdist(pos, exit)).min();
        let now = gap(here)?;
        reach
            .into_iter()
            .filter(|&pos| gap(pos).is_some_and(|left| left < now))
            .min_by_key(|&pos| (gap(pos), Reverse(g.wdist(here, pos)), pos))
    }
}

#[cfg(test)]
mod tests;
