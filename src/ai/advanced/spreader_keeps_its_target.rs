//! Opt-in gene `spreader-keeps-its-target`: a Missionary or Apostle on the
//! march keeps the city it set out for.
//!
//! **Why (12-22).** `advanced_missionary_step` scores every open city again
//! each turn, and nothing remembers the last answer. Eight recorded Religion
//! games against RHAI v5 (12-14 to 12-22), read turn by turn: a marching
//! spreader named another city than the turn before on 786 of 1,870 turns
//! (42%). A unit that marched five turns or more named 5.2 cities on average.
//! In 503 of the 786 changes the city it left was still open, and in 47% of
//! those the new one was as far away or farther. The first spread came 13.6
//! turns (Missionary) and 16.9 (Apostle) after setting out; the first city
//! named was 8.2 and 9.8 turns away.
//!
//! **What it does.** After the ordinary order is made, the city the unit
//! walked to last goes back to the front, while it is still a target. The
//! new first choice is taken instead when
//! - it is urgent (one of our own cities, or one that reopens recruitment)
//!   and the kept one is not;
//! - it is at most half as far as the kept one;
//! - the kept one's owner is at war with us; or
//! - the unit has come no nearer to the kept one for [`STUCK_TURNS`] turns.
//!
//! An Apostle's foothold (`native_apostle_foothold`) is still put first.
//! A city that converted, closed with a war or is covered by an earlier
//! order is not in the list, so it is dropped by itself. Off, nothing changes.

use super::*;

/// Turns without coming nearer before a kept target is given up.
pub(crate) const STUCK_TURNS: u32 = 3;

/// The city a spreader walks to, the nearest it has been to it, the turn it
/// first stood that near, and the turn of its last step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SpreaderTarget {
    pub city: Pos,
    pub nearest: i32,
    pub since: u32,
    pub walked: u32,
}

impl AdvancedAi {
    /// Where in `sites`, best first, the city `uid` keeps walking to stands.
    /// Each comes with whether it reopens recruitment. `None` leaves the order
    /// alone.
    pub(super) fn kept_spreader_target(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        sites: impl Iterator<Item = (bool, Pos)>,
    ) -> Option<usize> {
        if !self.spreader_keeps_its_target {
            return None;
        }
        let kept = *self.spreader_targets.borrow().get(&uid)?;
        if g.turn > kept.since + STUCK_TURNS {
            return None;
        }
        let mut sites = sites.enumerate().peekable();
        let (_, (first_reopens, first)) = *sites.peek()?;
        let (index, (kept_reopens, _)) = sites.find(|(_, (_, site))| *site == kept.city)?;
        if index == 0 {
            return None;
        }
        let owner = |site| g.city_at(site).map(|city| g.cities[&city].owner);
        let first_urgent = first_reopens || owner(first) == Some(pid);
        let kept_urgent = kept_reopens || owner(kept.city) == Some(pid);
        let from = g.units.get(&uid)?.pos;
        if (first_urgent && !kept_urgent)
            || g.wdist(from, first) * 2 <= g.wdist(from, kept.city)
            || owner(kept.city).is_some_and(|owner| g.is_at_war(pid, owner))
        {
            return None;
        }
        think!(self.journal(), Faith, Detail,
            "Spreader {} keeps its target", uid;
            "spreader-keeps-its-target: still open {} tiles away; the new first choice is {} away",
            g.wdist(from, kept.city), g.wdist(from, first);
            kept.city);
        Some(index)
    }

    /// Remember the city `uid` has just walked toward. Nothing with this gene
    /// and `spreaders-share-out-the-targets` off.
    pub(super) fn remember_spreader_target(&self, g: &Game, uid: u32, city: Pos) {
        if !self.spreader_keeps_its_target && !self.spreaders_share_out_the_targets {
            return;
        }
        let Some(unit) = g.units.get(&uid) else {
            return;
        };
        let nearest = g.wdist(unit.pos, city);
        let mut targets = self.spreader_targets.borrow_mut();
        let (nearest, since) = targets
            .get(&uid)
            .filter(|kept| kept.city == city && kept.nearest <= nearest)
            .map_or((nearest, g.turn), |kept| (kept.nearest, kept.since));
        targets.insert(
            uid,
            SpreaderTarget {
                city,
                nearest,
                since,
                walked: g.turn,
            },
        );
    }

    /// Carry the memory over to the unit ids of a rebuilt native board.
    pub(super) fn remap_spreader_targets(&mut self, map: &BTreeMap<u32, u32>) {
        let targets = self.spreader_targets.get_mut();
        *targets = targets
            .iter()
            .filter_map(|(uid, kept)| map.get(uid).map(|new| (*new, *kept)))
            .collect();
    }
}

#[cfg(test)]
mod tests;
