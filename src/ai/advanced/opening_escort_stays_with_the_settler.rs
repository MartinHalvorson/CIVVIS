//! `opening-escort-stays-with-the-settler`: while a seat holds no city, its
//! soldier nearest the first Settler stays on or beside it; once the seat
//! holds its one city, a lone soldier holds that city until a second unit
//! that fights or scouts exists.
//!
//! **The finding** (hotseat check game `crash-p4-fa`, 2026-11-28, seat p1,
//! Greece, agent jack, eliminated on turn 10 with no city). Its only Warrior
//! stood 3, 6, 5, 6, 6, 8, 8, 9 and 9 plots from the Settler on turns 2 to
//! 10 (`state.units`), while every turn's journal said "Task force #1: a land
//! force of 1 will hold for Escort settler ... 0% ready". Its orders on turns
//! 1, 2, 4 and 6 to 9 were one-step `move`s west with no journal line; on
//! turns 3 and 5 it walked toward a barbarian Scout. Across the night's
//! hotseat runs, 42 of 201 CIVVIS seat-games had their first Warrior more
//! than two plots from the unfounded Settler at some turn's start, and 55 of
//! the 101 cityless seat-turns from turn 2 on (frame 0) did.
//!
//! **Why.** A seat with no city has no home, so no barbarian is an enemy of
//! the advanced ladder (`barbarian_presence_at_home_inner` is false without
//! a city) and the Warrior takes the peacetime exit of
//! `advanced_military_step_with_decline` into `BasicAi::military_step`.
//! There `BasicAi::should_explore` makes the lowest-id land soldier the
//! empire's explorer while it has no Recon unit, and `explore_step` walks it
//! a tile toward the deepest fog with no journal line; with a barbarian in
//! sight, `nearest_enemy` counts every raider as near home for a seat with no
//! city and `tactical_step` walks toward it. The Escort row's "will hold" is
//! a journal line the ladder never acts on in peacetime, and the guard
//! binding (`stacked_escort_pace`) sits after the first-city branch's
//! returns, so `settler_guards` never names the Warrior.
//!
//! **The gene** (opt-in, off). First thing in the peacetime branch (no enemy
//! in reach), for a land soldier that is not a Scout, with movement left:
//! 1. *Escort.* The seat holds no city and has a Settler: the soldier nearest
//!    its first Settler (lowest id; ties to the lower soldier id) steps toward
//!    that Settler's plot, a Settler and a soldier sharing a plot, and holds
//!    once on it or beside it. Every other soldier plays on as before.
//! 2. *Garrison.* The seat holds one city and no other unit that fights or
//!    scouts: the soldier walks into the city and holds there, or beside it
//!    when the city's plot cannot be entered.
//!
//! A hold is a FORTIFY only for a soldier that has not moved this turn (Civ
//! VI starts no fortification for a unit that moved; the hotseat records
//! verified 1 of 1,282 FORTIFY orders sent behind a same-turn move); a soldier
//! that walked this turn stops, and the next turn's hold fortifies it.
//! The Settlers move before the soldiers, so the escort follows the plot its
//! Settler reached this turn. Off, nothing changes. Grep the journal for
//! `opening-escort-stays-with-the-settler:`.

use super::*;

impl AdvancedAi {
    /// See the module. `None` with the gene off and for every soldier the
    /// rules leave alone; otherwise whether the soldier moved (a hold is
    /// `false`).
    pub(super) fn opening_escort_step(&self, g: &mut Game, pid: usize, uid: u32) -> Option<bool> {
        if !self.opening_escort_stays_with_the_settler {
            return None;
        }
        let unit = g.units.get(&uid)?;
        if unit.owner != pid || unit.moves_left <= 0.0 || !Self::opening_land_soldier(g, uid) {
            return None;
        }
        let cities = g.player_city_ids(pid);
        let (post, escort) = match cities.as_slice() {
            [] => {
                let settler = g
                    .player_unit_ids(pid)
                    .into_iter()
                    .filter(|other| g.units[other].kind == "settler")
                    .min()?;
                let at = g.units[&settler].pos;
                let nearest = g
                    .player_unit_ids(pid)
                    .into_iter()
                    .filter(|other| Self::opening_land_soldier(g, *other))
                    .min_by_key(|other| (g.wdist(g.units[other].pos, at), *other))?;
                if nearest != uid {
                    return None;
                }
                (at, true)
            }
            [city] => {
                let others = g.player_unit_ids(pid).into_iter().any(|other| {
                    other != uid && g.rules.units[g.units[&other].kind].class == "military"
                });
                if others {
                    return None;
                }
                (g.cities.get(city)?.pos, false)
            }
            _ => return None,
        };
        let here = g.units[&uid].pos;
        let off = g.wdist(here, post);
        let kind = plain(g.units[&uid].kind.as_str());
        if off > 0 && self.base.step_toward(g, pid, uid, post) {
            let to = g.units[&uid].pos;
            if escort {
                think!(self.journal(), Military, Detail, "The {kind} keeps to the Settler";
                       "opening-escort-stays-with-the-settler: the seat holds no city and this \
                        is its soldier nearest the first Settler, {off} plot(s) off at {post:?}, \
                        so it steps to {to:?} instead of exploring"; to);
            } else {
                think!(self.journal(), Military, Detail, "The {kind} holds the only city";
                       "opening-escort-stays-with-the-settler: the seat holds one city at \
                        {post:?} and no other unit that fights or scouts, so its only soldier \
                        walks back, to {to:?}, instead of exploring"; to);
            }
            return Some(true);
        }
        if off > 1 {
            return None;
        }
        let unit = &g.units[&uid];
        let walked = unit.moved || unit.moves_left + 1e-9 < g.unit_max_moves(uid);
        if !walked {
            self.base.fortify_or_stop(g, pid, uid);
        }
        let what = if escort {
            "the first Settler"
        } else {
            "the city"
        };
        let how = if walked {
            "stops (it moved this turn, so it fortifies next turn)"
        } else {
            "fortifies"
        };
        think!(self.journal(), Military, Detail, "The {kind} holds by {what}";
               "opening-escort-stays-with-the-settler: it stands {off} plot(s) from {what} at \
                {post:?} and {how}"; here);
        Some(false)
    }

    /// A soldier this gene moves: land, fighting, not a Scout.
    fn opening_land_soldier(g: &Game, uid: u32) -> bool {
        let Some(unit) = g.units.get(&uid) else {
            return false;
        };
        let spec = &g.rules.units[unit.kind];
        spec.class == "military"
            && spec.strength > 0.0
            && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
            && matches!(
                BasicAi::unit_doctrine(g, uid),
                UnitDoctrine::Assault | UnitDoctrine::Mobile | UnitDoctrine::Ranged
            )
    }
}

#[cfg(test)]
mod tests;
