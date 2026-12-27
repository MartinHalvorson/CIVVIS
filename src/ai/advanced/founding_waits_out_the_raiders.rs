//! `founding-waits-out-the-raiders`: a Settler does not found a coastal city
//! while a barbarian fleet stands at the site's doorstep.
//!
//! Live Deity, 2026-12-05 to 12-08. Of 119 cities lost by turn 110, 106 were
//! stormed and 39 of those had no Walls at all. In a sample of 13 of those
//! 39, seven had been founded two to nine turns before they fell, and in
//! five of the seven, barbarian Galleys (player 63) already stood one or two
//! tiles from the site on the turn the Settler founded:
//!
//! | run | city | founded | fell | Galleys at the site |
//! |---|---|---|---|---|
//! | `civvis-t11-20261205T101801Z` | Bagacum (14,35) | t54 | t55 | 1 at 1 tile, 4 more by t54 |
//! | `civvis-t11-20261205T101801Z` | Alesia (13,35) | t61 | t66 | 1 at 1 tile, 2 at 2 tiles |
//! | `civvis-t11-20261207T095636Z` | Damietta (13,12) | t46 | t47 | 2 at 1 tile |
//! | `civvis-t11-20261207T095636Z` | Hattin (13,12) | t61 | t63 | 2 at 1 tile |
//! | `civvis-t11-20261205T062200Z` | Jenne (30,35) | t74 | t76 | 2 at 1 tile |
//!
//! Each one was lost. Damietta and Hattin are the same tile, founded fifteen
//! turns apart into the same Galleys, which stood on the doorstep for eight
//! turns after the first city was gone. Bagacum and Alesia are neighbouring
//! tiles in one game.
//!
//! The asymmetry is the whole point. A ship cannot step onto land, so a
//! Settler standing on a coastal tile is out of a Galley's reach. The pop-1,
//! unwalled city it founds there is not: naval melee storms coastal cities.
//! `raiders_spare_the_city` (`settler-founds-under-raiders`, armed live)
//! prices one turn of damage, and two Galleys deal well under three quarters
//! of a fresh city's health in one turn. But the raiders camp, and a city
//! with no Walls has no strike of its own to drive them off.
//!
//! The claim, opt-in: on a coastal site (any water neighbour), with a visible
//! barbarian sea military unit within [`RAIDER_DOORSTEP_TILES`], a Settler
//! does not found. On its targeted arrival it holds the site for up to
//! [`FOUNDING_RAIDER_HOLD_TURNS`] standard turns, waiting for the fleet to
//! sail, then retires the site for this Settler as the Loyalty arrival check
//! does. The fallbacks that found where a Settler stands (a stall, a
//! stranding, the watchdog) skip founding there. Inland sites, sites with no
//! barbarian ship in reach, and land raiders are unchanged: the land threat
//! is already priced by the safe-step and escort machinery. Exact no-op with
//! the gene off.
use super::*;

/// Tiles from the site within which a visible barbarian warship holds the
/// founding. Every sampled loss had its first Galley at one or two tiles.
#[allow(non_snake_case)]
#[inline(always)]
pub(crate) fn RAIDER_DOORSTEP_TILES() -> i32 { crate::ai::knobs::i(1304, 3) }

/// Standard turns a Settler waits at its site for the fleet to sail before
/// it retires the site.
#[allow(non_snake_case)]
#[inline(always)]
pub(crate) fn FOUNDING_RAIDER_HOLD_TURNS() -> u32 { crate::ai::knobs::u(719, 4) }

impl AdvancedAi {
    /// The nearest visible barbarian warship within [`RAIDER_DOORSTEP_TILES`]
    /// of a coastal `site`. `None` with the gene off, inland, at peace with
    /// the barbarians, or with no such ship in sight.
    pub(super) fn raider_fleet_at_the_doorstep(
        &self,
        g: &Game,
        pid: usize,
        site: Pos,
    ) -> Option<Pos> {
        if !self.founding_waits_out_the_raiders {
            return None;
        }
        let barbarian = g.barb_pid?;
        if !g.is_at_war(pid, barbarian) {
            return None;
        }
        let coastal = g
            .nbrs(site)
            .into_iter()
            .any(|tile| g.map.get(tile).is_some_and(|tile| g.rules.is_water(tile)));
        if !coastal {
            return None;
        }
        g.units
            .values()
            .filter(|unit| {
                let spec = &g.rules.units[unit.kind];
                unit.owner == barbarian
                    && spec.class == "military"
                    && spec.domain.as_deref() == Some("sea")
                    && g.unit_visible_to(unit.id, pid)
                    && g.wdist(unit.pos, site) <= RAIDER_DOORSTEP_TILES()
            })
            .map(|unit| unit.pos)
            .min_by_key(|pos| (g.wdist(*pos, site), *pos))
    }

    /// The targeted arrival's hold. `true` when the Settler must not found at
    /// `site` this turn: it waits for the fleet, or, once the wait is spent,
    /// retires the site and drops its target. `false` (and any old hold
    /// cleared) when no fleet is at the doorstep.
    pub(super) fn founding_waits_out_the_raiders_holds(
        &mut self,
        g: &Game,
        pid: usize,
        uid: u32,
        site: Pos,
    ) -> bool {
        let Some(ship) = self.raider_fleet_at_the_doorstep(g, pid, site) else {
            self.founding_raider_holds.remove(&uid);
            return false;
        };
        let since = match self.founding_raider_holds.get(&uid) {
            Some(&(held, since)) if held == site => since,
            _ => {
                self.founding_raider_holds.insert(uid, (site, g.turn));
                g.turn
            }
        };
        let waited = g.turn.saturating_sub(since);
        if waited >= g.standard_duration(FOUNDING_RAIDER_HOLD_TURNS()) {
            self.retire_the_raided_site(g, uid, site);
            think!(self.journal(), Expansion, Detail,
                   "Settler gives up the raided coast at {site:?}";
                   "a barbarian warship at {ship:?} still stands at the doorstep after \
                    {waited} turns, and a fresh city cannot drive it off; the site is \
                    retired and the next best is asked"; site);
            return true;
        }
        think!(self.journal(), Expansion, Detail,
               "Settler waits for the raiders to sail from {site:?}";
               "a barbarian warship at {ship:?} can storm a city founded here but cannot \
                reach the Settler on land"; site);
        true
    }

    /// A fallback that would found where the Settler stands. `true` when the
    /// barbarian fleet makes `here` a lost city; the site is retired for this
    /// Settler so the fallback does not ask again next turn.
    pub(super) fn raiders_refuse_the_fallback_founding(
        &mut self,
        g: &Game,
        pid: usize,
        uid: u32,
        here: Pos,
    ) -> bool {
        let Some(ship) = self.raider_fleet_at_the_doorstep(g, pid, here) else {
            return false;
        };
        self.retire_the_raided_site(g, uid, here);
        think!(self.journal(), Expansion, Detail,
               "Settler declines to found beside the raiders at {here:?}";
               "a barbarian warship at {ship:?} can storm a city founded here but cannot \
                reach the Settler on land"; here);
        true
    }

    fn retire_the_raided_site(&mut self, g: &Game, uid: u32, site: Pos) {
        self.retire_settler_site(g, uid, site);
        if self.settler_targets.get(&uid) == Some(&site) {
            self.settler_targets.remove(&uid);
        }
        self.founding_raider_holds.remove(&uid);
    }
}

#[cfg(test)]
mod tests;
