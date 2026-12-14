//! `capital-breach-reads-wing-and-robot`: late-game wall-breach readings
//! recognize Giant Death Robots upgraded with the Particle Beam Siege Cannon
//! (`advanced_power_cells`) and fielded Bomber/Jet Bomber air wings reaching
//! the target city.
//!
//! **Why (live T12 Emperor–Deity Domination, 2026-12-13).**
//! - `civvis-t12-20261213T125402Z` (Deity Shaka vs Spain, t244–250): Shaka had
//!   researched `TECH_ADVANCED_POWER_CELLS` and fielded four Jet Bombers plus
//!   a Giant Death Robot against Madrid (142 CS, 400 walls). Because
//!   `breakers_matched_to_walls` inspected only land `spec.siege` units (max
//!   Rocket Artillery, 100 bombard -> 5.6 damage against 142),
//!   `unbreachable-capital-yields-the-front` logged `"our best gun hits 5.6 a
//!   shot against 142; 6 guns cannot breach Madrid's 400 walls"` and abandoned
//!   Spain's capital for Córdoba until the t251 Score loss.
//! - `civvis-t12-20261213T202852Z` (Immortal Khmer vs Ottomans, t250): Khmer
//!   also held `TECH_ADVANCED_POWER_CELLS` and three Jet Bombers against
//!   Istanbul (130 CS, 400 walls), yet `unbreachable-capital-yields-the-front`
//!   read Rocket Artillery's 9.0 damage and abandoned Istanbul for Adana.
//! - Meanwhile `siege_train::wall_damage_per_shot`, `breach_reading_within`,
//!   and `victory_conversion::conversion_siege_budget_within` omitted the
//!   engine's `gdr_ranged_vs_district` (+30) and `gdr_full_wall_damage` (100%
//!   wall multiplier) effects from `src/game/actions/combat.rs`, undercounting
//!   a Particle-Beam GDR's wall damage against 142 CS by 6.6x (3.15 vs 20.9)
//!   and treating it as a non-breaker shooter.
//!
//! **What the gene does.**
//! 1. `breakers_matched_to_walls` (`siege_production.rs`): counts a buildable
//!    or fielded Giant Death Robot with `gdr_full_wall_damage` at its true
//!    engine city-ranged strength (`ranged_strength + gdr_ranged_vs_district
//!    - 17.0`, matching `Game::ranged_city_strengths`).
//! 2. `unbreachable_capital_alternative`
//!    (`unbreachable_capital_yields_the_front.rs`): keeps the finishing capital
//!    when our fielded siege air wing (Bombers / Jet Bombers based within
//!    strike range of the capital) can breach its walls and take it within the
//!    breach horizon on its own.
//! 3. `siege_train` (`wall_damage_per_shot`, `breach_reading_within`) and
//!    `victory_conversion` (`conversion_siege_budget_within`): include
//!    `gdr_ranged_vs_district` and `gdr_full_wall_damage` for Giant Death
//!    Robots, recognize melee-capable Giant Death Robots as city takers in the
//!    damage budget, and count a fit Particle-Beam GDR in the staging ring as
//!    a wall breaker (`BreachReading::guns`).
//!
//! Exact no-op while the gene is off.

use super::siege_production::{BREAKER_MATCH_CITY_HEAL, BREAKER_MATCH_DEFAULT_TURNS};
use super::*;
use crate::game::{effective_strength, expected_damage, Unit};

impl AdvancedAi {
    /// Whether `pid` has unlocked the Giant Death Robot's Particle Beam Siege
    /// Cannon (`advanced_power_cells`), which grants full wall damage and
    /// `+gdr_ranged_vs_district` against cities and Encampments.
    pub(super) fn gdr_has_particle_beam(g: &Game, pid: usize) -> bool {
        g.tree_effect(pid, "gdr_full_wall_damage") > 0.0
    }

    /// Extra ranged strength a Giant Death Robot receives against cities and
    /// Encampments (mirrors `Game::gdr_siege_bonus` in `game/actions/combat.rs`).
    pub(super) fn gdr_city_ranged_bonus(g: &Game, unit: &Unit) -> f64 {
        if unit.kind == "giant_death_robot" {
            g.tree_effect(unit.owner, "gdr_ranged_vs_district")
        } else {
            0.0
        }
    }

    /// Whether `unit` is a Giant Death Robot equipped with full wall damage
    /// (mirrors `Game::gdr_full_wall_damage` in `game/actions/combat.rs`).
    pub(super) fn is_particle_beam_gdr(g: &Game, unit: &Unit) -> bool {
        unit.kind == "giant_death_robot" && Self::gdr_has_particle_beam(g, unit.owner)
    }

    /// Effective city-bombard strength of a land breaker for
    /// `breakers_matched_to_walls`: ordinary land `spec.siege` guns use their
    /// `ranged_attack_strength()`; when `capital-breach-reads-wing-and-robot`
    /// is on and `pid` has Particle Beam Siege Cannon, `giant_death_robot`
    /// also qualifies at `ranged_strength + gdr_ranged_vs_district - 17.0`
    /// (matching `Game::ranged_city_strengths`).
    pub(super) fn breaker_city_attack_strength(
        &self,
        g: &Game,
        pid: usize,
        kind: Name,
    ) -> Option<f64> {
        let spec = g.rules.units.get(&kind)?;
        if spec.class != "military" || matches!(spec.domain.as_deref(), Some("sea" | "air")) {
            return None;
        }
        if spec.siege && spec.has_ranged_attack() {
            return Some(spec.ranged_attack_strength());
        }
        if self.capital_breach_reads_wing_and_robot
            && kind == "giant_death_robot"
            && spec.ranged_strength > 0.0
            && Self::gdr_has_particle_beam(g, pid)
        {
            return Some(
                spec.ranged_strength + g.tree_effect(pid, "gdr_ranged_vs_district") - 17.0,
            );
        }
        None
    }

    /// Total expected wall damage per turn from `pid`'s fielded siege aircraft
    /// (Bombers / Jet Bombers) whose current base is within strike range of
    /// `cid`, using `Game::do_air_strike` strength semantics.
    pub(super) fn capital_wing_wall_dps(&self, g: &Game, pid: usize, cid: u32) -> f64 {
        let Some(city) = g.cities.get(&cid) else {
            return 0.0;
        };
        let defense = g.city_strength(cid);
        g.units
            .values()
            .filter(|unit| {
                let spec = &g.rules.units[unit.kind];
                unit.owner == pid
                    && unit.hp > 0
                    && spec.class == "military"
                    && spec.domain.as_deref() == Some("air")
                    && spec.siege
                    && spec.bombard_strength > 0.0
                    && g.wdist(g.air_operation_origin(unit.id), city.pos)
                        <= g.unit_attack_range(unit.id)
            })
            .map(|unit| {
                let strength = g.unit_ranged_attack_strength(unit);
                expected_damage(effective_strength(strength, unit.hp), defense)
            })
            .sum()
    }

    /// Whether `pid`'s fielded siege air wing alone can breach `cid`'s
    /// standing walls and bring down its health within `target_turns`.
    pub(super) fn wing_can_breach_capital(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        target_turns: f64,
    ) -> bool {
        if !self.capital_breach_reads_wing_and_robot || target_turns <= 0.0 {
            return false;
        }
        let Some(city) = g.cities.get(&cid) else {
            return false;
        };
        if city.wall_hp <= 0 {
            return true;
        }
        let wing_dps = self.capital_wing_wall_dps(g, pid, cid);
        if wing_dps <= BREAKER_MATCH_CITY_HEAL {
            return false;
        }
        // Bombers strike from outside city-retaliation range, so a wounded
        // ground train's short endurance does not bound their breach window:
        // once the wing strips the walls within the default breach window and
        // out-damages city healing, ground takers can finish the open city.
        let horizon = target_turns.max(BREAKER_MATCH_DEFAULT_TURNS);
        let breach_turns = f64::from(city.wall_hp) / wing_dps;
        breach_turns <= horizon
    }
}

#[cfg(test)]
mod tests;
