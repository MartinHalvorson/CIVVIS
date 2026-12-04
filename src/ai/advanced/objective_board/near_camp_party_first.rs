//! Inside `settle-sooner`: the party for a barbarian camp beside our cities
//! forms before those cities' defence, while only barbarians press them.
//!
//! **Why (the owner's hot seat game replayed from its turn-10 save,
//! `settle-check-foge_10x-20261204T1430Z`, Macedon, 2026-12-04).** The board
//! raised `ClearCamp camp at (18, 12)`, five tiles from Pella, on turn 18 and
//! kept it to the end of the recording on turn 45. From turn 24 to turn 45
//! the row had no force on 13 turns, a force of one on four, of two on four
//! and of three on the last. Every other soldier stood in `Defend Pella`
//! (need 41 to 102) or `Defend Dion`: the first cities' Defend rows go ahead
//! of every other row (`early_cities_defend_first`) and ask 1.2 times the
//! strength of every raider in relief range, which three to six soldiers
//! never met. The camp went on sending raiders, twenty-one of them first seen
//! between turns 22 and 45; thirteen were killed and four Warriors lost, and
//! the queue trained soldiers in place of Settlers (see
//! `ai/raid_yields_to_a_due_settler.rs`). The seat ended turn 45 with two
//! cities and the camp standing.
//!
//! A higher value does not move the row. The same boards replayed with the
//! `camps-close-the-age` family forced read `ClearCamp camp at (18, 12)
//! (value 320, need 56, no force)` on 12 of the same 22 turns: an urgent
//! Defend ranks above every offensive row whatever it is worth, and a unit
//! in a force is kept there by the allocation's hysteresis unless the row
//! asking is urgent.
//!
//! **The rule.** A camp within [`CAMP_NEAR_RADIUS`] of a city of ours asks
//! for a party: [`NEAR_CAMP_PARTY_BODIES`] bodies, [`NEAR_CAMP_PARTY_SHOOTERS`]
//! of them a shooter, whose blow draws no return from the fortified guard. On
//! a turn when
//!
//! - the seat is at war with nobody but the barbarians,
//! - a Defend row stands for a city within that radius of the camp, and
//! - the board's land soldiers can fill the party with one melee body left
//!   over for the cities (or a party of [`NEAR_CAMP_PARTY_COMMITTED`] already
//!   stands against the camp from an earlier turn),
//!
//! that camp's row goes to the head of the board, urgent, so the allocation
//! fills it first and the Defend rows take the soldiers that remain. A camp
//! whose party cannot be filled leaves the board as it was: one Warrior sent
//! alone is the force of one the row had before.
//!
//! Barbarians pillage and take civilians; they do not take the city. At war
//! with a major or a city-state the rule reads nothing and the cities keep
//! their rank.
//!
//! Off, [`AdvancedAi::near_camp_asks_a_party`] answers `false` and the board
//! is byte-identical. Tests: `near_camp_party_first_tests.rs`.

use super::*;

/// Bodies the party for a near camp brings: a shooter and two to finish.
pub(super) const NEAR_CAMP_PARTY_BODIES: usize = 3;

/// Shooters among them.
pub(super) const NEAR_CAMP_PARTY_SHOOTERS: usize = 1;

/// A party of this many already held against the camp keeps its rank
/// through a loss or a turn spent healing.
pub(super) const NEAR_CAMP_PARTY_COMMITTED: usize = 2;

impl AdvancedAi {
    /// Whether a camp beside our cities asks for the party. `false` with
    /// `settle-sooner` off.
    pub(super) fn near_camp_asks_a_party(&self, g: &Game) -> bool {
        self.settle_sooner && !g.is_arena()
    }

    /// Move the row of the nearest pressed-on camp to the head of `rows`,
    /// urgent, when its party can be filled. See the module.
    pub(super) fn near_camp_party_first(
        &self,
        g: &Game,
        pid: usize,
        pool: &[u32],
        facts: &BTreeMap<u32, UnitFacts>,
        rows: &mut Vec<Objective>,
    ) {
        if !self.near_camp_asks_a_party(g) {
            return;
        }
        let at_war = g.players.iter().any(|player| {
            player.id != pid && player.alive && !player.is_barbarian && g.is_at_war(pid, player.id)
        });
        if at_war {
            return;
        }
        let pressed: Vec<Pos> = rows
            .iter()
            .filter(|row| row.kind == ObjectiveKind::Defend)
            .map(|row| row.at)
            .collect();
        let nearest = rows
            .iter()
            .enumerate()
            .filter(|(_, row)| row.kind == ObjectiveKind::ClearCamp)
            .filter_map(|(index, row)| {
                pressed
                    .iter()
                    .map(|city| g.wdist(*city, row.at))
                    .min()
                    .filter(|distance| *distance <= CAMP_NEAR_RADIUS)
                    .map(|distance| (distance, row.key, index))
            })
            .min();
        let Some((_, key, index)) = nearest else {
            return;
        };
        let behind_a_defence = rows[..index]
            .iter()
            .any(|row| matches!(row.kind, ObjectiveKind::Defend | ObjectiveKind::Relieve));
        if !behind_a_defence {
            return;
        }
        let committed = self.objective_board_state.forces.iter().any(|force| {
            force.objective_key == key
                && force.domain == ForceDomain::Land
                && force.units.iter().filter(|uid| pool.contains(uid)).count()
                    >= NEAR_CAMP_PARTY_COMMITTED
        });
        if !committed && !Self::pool_fills_the_party(pool, facts, &rows[index].requirement) {
            return;
        }
        let passed: Vec<String> = rows[..index]
            .iter()
            .filter(|row| matches!(row.kind, ObjectiveKind::Defend | ObjectiveKind::Relieve))
            .map(|row| format!("{} {}", row.kind.as_str(), row.label))
            .collect();
        let mut row = rows.remove(index);
        row.urgent = true;
        think!(self.journal(), Military, Decision,
            "The party for the {} forms first", row.label;
            "settle-sooner: only barbarians press our cities and the camp sends them; ahead of {}",
            passed.join(", "); row.at);
        rows.insert(0, row);
    }

    /// Whether the board's land soldiers meet `requirement` with their
    /// weakest melee body left out for the cities.
    fn pool_fills_the_party(
        pool: &[u32],
        facts: &BTreeMap<u32, UnitFacts>,
        requirement: &ForceNeed,
    ) -> bool {
        let mut soldiers: Vec<&UnitFacts> = pool
            .iter()
            .filter_map(|uid| facts.get(uid))
            .filter(|unit| unit.domain == ForceDomain::Land && !unit.recon && unit.strength > 0.0)
            .collect();
        let stays = soldiers
            .iter()
            .enumerate()
            .filter(|(_, unit)| unit.melee)
            .min_by(|left, right| {
                left.1
                    .strength
                    .total_cmp(&right.1.strength)
                    .then(left.0.cmp(&right.0))
            })
            .map(|(index, _)| index);
        let Some(stays) = stays else {
            return false;
        };
        soldiers.remove(stays);
        let mut have = ForceNeed::default();
        for unit in soldiers {
            have.add(unit);
        }
        requirement.unmet(&have).is_zero()
    }
}
