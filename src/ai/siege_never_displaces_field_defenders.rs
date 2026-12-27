//! `siege-never-displaces-field-defenders`: separate Siege units from Field
//! Ranged units in military selection and production valuation.
//!
//! `UnitSpec::ranged_attack_strength()` returns
//! `ranged_strength.max(bombard_strength)`, and `has_ranged_attack()` is true
//! for Siege units (`catapult`, `trebuchet`, `bombard`, `artillery`,
//! `rocket_artillery`). Because Bombard attacks suffer `-17` Combat Strength
//! against land and naval units and require setup (cannot move and shoot),
//! treating Siege as Field Ranged caused three severe defects:
//! 1. `AdvancedAi::production_value` placed Siege and Field Ranged in the same
//!    `has_ranged_attack()` bucket, so unlocking Engineering (Catapult 35 vs
//!    Archer 25), Metal Casting (Bombard 55 vs Crossbowman 40), Steel
//!    (Artillery 80 vs Field Cannon 60), or Guidance Systems (Rocket Artillery
//!    95 vs Machine Gun 85) vetoed (`-2,000.0`) the contemporary field shooter
//!    and built Siege guns in Recovery / threatened-city defense (observed in
//!    live Series 3 Game 3: `Medina` switched to a Catapult on t114 and
//!    `Jeddah` defended against Khmer with a lone Catapult on t133).
//! 2. `BasicAi::best_military` (all callers are garrison/field/barbarian
//!    defenders) selected Siege units over Archers, Crossbowmen, Field
//!    Cannons, and melee defenders whenever `bombard_strength` was higher.
//! 3. `BasicAi::buy_gold_military` spent emergency Gold on Siege guns instead
//!    of field defenders.

use super::*;

/// Civ VI Gathering Storm penalty on Bombard attacks against land and sea
/// units (`ABILITY_BOMBARD_VS_UNITS` / `-17`).
const BOMBARD_VS_UNIT_PENALTY: f64 = 17.0;

impl BasicAi {
    /// Honest anti-unit field combat power for a Siege unit in Civilization VI
    /// Gathering Storm (accounting for the `-17` Bombard penalty vs units).
    pub(crate) fn siege_field_power(spec: &crate::rules::UnitSpec) -> f64 {
        spec.strength
            .max((spec.bombard_strength - BOMBARD_VS_UNIT_PENALTY).max(spec.ranged_strength))
    }
}
