//! `home-war-calls-off-the-camp`: no barbarian camp is chased while a major
//! civilization's army stands at one of our cities and its Defend row is
//! short.
//!
//! Three Lv 8 T11 games of 2026-12-08 sent land task forces after barbarian
//! camps while a major's army pressed our cities. `civvis-t11-20261208T102511Z`
//! logged 114 "will advance for ClearCamp" lines from t40 to t63, with two
//! ClearCamp forces of two to three units each. Over the same turns Defend
//! Cologne stayed short (need 90-118, value 140 against a camp's 320), and
//! Cologne fell to Hungary at t51. `civvis-t11-20261208T100546Z` gave a force
//! of four to a camp at t41 while Defend and Relieve Mecca had no force at
//! all (power 69-81 against 264-309). Cairo fell at t48. A camp row is worth
//! `CAMP_VALUE` plus its guard and the Age premium, which is more than a
//! small city's Defend value, so the ranked board fills the camp first.
//!
//! With the gene on, the board posts no ClearCamp row on a turn when some
//! Defend row still asks for strength and an observed military unit of a
//! major civilization we are at war with stands within
//! `THREAT_RELIEF_RADIUS` of that city. The camp's units go back to the
//! pool, where the Defend and Relieve rows (and the Reserve) can take them.
//! Barbarian raiders alone never call the camp off: clearing their camp is
//! the answer to them. Off by default.

use super::objective_board::{Objective, ObjectiveKind};
use super::*;

impl AdvancedAi {
    /// True when the gene is on and a Defend row in `rows` is short while a
    /// major civilization at war with `pid` has an observed soldier within
    /// relief range of that city.
    pub(super) fn home_war_calls_off_the_camps(
        &self,
        g: &Game,
        pid: usize,
        rows: &[Objective],
        visible: &crate::world::TileBits,
    ) -> bool {
        if !self.home_war_calls_off_the_camp {
            return false;
        }
        let short_defences: Vec<Pos> = rows
            .iter()
            .filter(|row| row.kind == ObjectiveKind::Defend && row.requirement.strength > 0.0)
            .map(|row| row.at)
            .collect();
        if short_defences.is_empty() {
            return false;
        }
        g.units.values().any(|unit| {
            unit.owner != pid
                && g.is_at_war(pid, unit.owner)
                && g.players.get(unit.owner).is_some_and(|player| {
                    !player.is_minor && !player.is_barbarian && !player.is_free_city
                })
                && g.rules.units[unit.kind].class == "military"
                && self.observed(g, pid, visible, unit)
                && short_defences
                    .iter()
                    .any(|pos| g.wdist(unit.pos, *pos) <= THREAT_RELIEF_RADIUS)
        })
    }
}
