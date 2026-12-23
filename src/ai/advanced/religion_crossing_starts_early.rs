//! `religion-crossing-starts-early`: a Religion seat makes Cartography its
//! research goal as soon as one spreader is ready and a rival has no city on
//! its map, and a war far from its cities does not stop that.
//!
//! **Why (52 live Religion games, 2026-12-14..22, Continents, Online).** A
//! Religious victory needs a majority in every rival, and a spreader can only
//! be sent to a city we have seen. Against RHAI the seat had seen 14 of its
//! rivals' 45 cities at t100, and 16 of 36 games never learned Cartography
//! (median t118). The rivals left over are across the ocean: from t120 to
//! t170, without Cartography, no rival went from too few known cities to a
//! charted majority in 921 rival-turns; with it, 56 did in 2,358.
//!
//! `religion-seat-charts-the-rivals` already names Cartography as a goal
//! ([`AdvancedAi::religion_corps_needs_ocean`]), under four conditions. On the
//! turns without Cartography, that gate was open on 21% against RHAI:
//! - a war with any major shut it on 49%, and on a fifth of those turns no
//!   more than one enemy unit stood near a city of ours;
//! - it asked for two ready spreaders, though the way to Cartography is up to
//!   four technologies long;
//! - it asked for an unmet rival. One met through its Scout, with no city of
//!   its own on our map, is as far away as before.
//!
//! **What the gene does**, where that gate applies:
//! - a met rival with no city on our map counts as well as an unmet one;
//! - one ready spreader is enough ([`EARLY_CROSSING_CORPS`]);
//! - a war shuts the gate only while [`NEAR_WAR_SOLDIERS`] enemy soldiers we
//!   can see stand within [`NEAR_WAR_TILES`] tiles of a city of ours. The
//!   recovery plan and a threatened city shut it as before.
//!
//! On the recorded games this opens the gate on 45% of those turns against
//! RHAI and 77% against the others (57% before).
//!
//! The goal keeps its place among the others: walls, Archery, an imminent
//! barbarian attack and the production unlock come first, a wartime
//! modernization after. Off, or without `religion-seat-charts-the-rivals`,
//! nothing changes.

use super::*;

/// Ready spreaders (our faith, more than one charge) that open the crossing.
/// Without the gene it takes two.
pub(super) const EARLY_CROSSING_CORPS: usize = 1;

/// Enemy soldiers near one of our cities that make a war a near one. One is a
/// scout or a straggler.
pub(super) const NEAR_WAR_SOLDIERS: usize = 2;

/// How near one of our cities a soldier counts.
pub(super) const NEAR_WAR_TILES: i32 = 6;

impl AdvancedAi {
    /// The rivals whose absence from our map asks for the crossing: the unmet
    /// ones, and with the gene those met with no city known.
    pub(super) fn rivals_across_the_ocean(&self, g: &Game, pid: usize) -> usize {
        let (unmet, unlocated) = BasicAi::contact_fleet_missing_majors(g, pid);
        if self.religion_crossing_starts_early {
            unmet + unlocated
        } else {
            unmet
        }
    }

    /// The ready spreaders the crossing waits for.
    pub(super) fn crossing_corps(&self) -> usize {
        if self.religion_crossing_starts_early {
            EARLY_CROSSING_CORPS
        } else {
            2
        }
    }

    /// Whether a war keeps the seat's research at home: any war with a major,
    /// or with the gene only one whose soldiers stand near a city of ours.
    pub(super) fn war_holds_the_crossing(&self, g: &Game, pid: usize) -> bool {
        Self::at_war_with_a_major(g, pid)
            && (!self.religion_crossing_starts_early || Self::near_war(g, pid))
    }

    /// Whether [`NEAR_WAR_SOLDIERS`] soldiers of majors we are at war with, in
    /// our sight, stand within [`NEAR_WAR_TILES`] tiles of a city of ours.
    fn near_war(g: &Game, pid: usize) -> bool {
        let homes: Vec<Pos> = g
            .player_city_ids(pid)
            .into_iter()
            .map(|cid| g.cities[&cid].pos)
            .collect();
        let mut near = g
            .units
            .values()
            .filter(|unit| {
                Self::war_front_enemy(g, pid, unit.owner)
                    && Self::war_front_soldier(g, unit)
                    && homes
                        .iter()
                        .any(|home| g.wdist(*home, unit.pos) <= NEAR_WAR_TILES)
            })
            .peekable();
        if near.peek().is_none() {
            return false;
        }
        let visible = g.player_vision_frame(pid);
        near.filter(|unit| g.sees(&visible, unit.pos) && g.unit_visible_to(unit.id, pid))
            .take(NEAR_WAR_SOLDIERS)
            .count()
            == NEAR_WAR_SOLDIERS
    }
}

#[cfg(test)]
mod tests;
