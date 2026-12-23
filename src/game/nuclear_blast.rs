//! What a nuclear detonation does to the ground under it, launched or not:
//! the fallout, the units it kills, and the people, health and walls it takes
//! from a City Center (`detonate_tile`), and the Giant Death Robot's
//! resistance to the blast and to standing in what it leaves
//! (`blast_damage`, `fallout_damage`).
//!
//! The shipped Civilopedia (`LOC_PEDIA_CONCEPTS_PAGE_NUKES_2`): "units
//! occupying the affected tiles are destroyed ... districts and buildings in
//! the affected tiles are also pillaged", over the whole blast radius. The one
//! exception is `GDR_WMD_RESISTANCE` (`Expansion2_UnitAbilities.xml`: `Blast`
//! 50, `Fallout` 100). No shipped row says what a hit City Center keeps, so
//! its health and Outer Defenses going to zero rest on players' accounts and
//! the community wiki, which agree.

use super::*;

/// Damage a unit in the blast radius takes, before any resistance.
const BLAST_UNIT_DAMAGE: i32 = 100;

impl Game {
    /// Damage a detonation deals `unit`.
    pub(crate) fn blast_damage(&self, unit: &Unit) -> i32 {
        (BLAST_UNIT_DAMAGE - self.unit_resistance(unit, crate::name!("wmd_blast_resistance")))
            .max(0)
    }

    /// Damage `unit` takes for beginning its turn in fallout.
    pub(crate) fn fallout_damage(&self, unit: &Unit) -> i32 {
        let resisted = self.unit_resistance(unit, crate::name!("fallout_resistance"));
        Self::FALLOUT_UNIT_DAMAGE * (100 - resisted.clamp(0, 100)) / 100
    }

    fn unit_resistance(&self, unit: &Unit, effect: Name) -> i32 {
        self.rules.units[unit.kind]
            .effects
            .get(effect.as_str())
            .copied()
            .unwrap_or(0.0) as i32
    }

    /// One tile of a detonation. `culprit` is whose war it is counted in, if
    /// anybody's.
    pub(super) fn detonate_tile(
        &mut self,
        position: Pos,
        fallout_until: u32,
        culprit: Option<usize>,
    ) {
        if let Some(tile) = self.map.tiles.get_mut(&position) {
            tile.fallout_until = tile.fallout_until.max(fallout_until);
        }
        self.damage_tile_area_by(position, culprit, |game, unit| game.blast_damage(unit));
        if let Some(struck) = self.city_at(position) {
            let turn = self.turn;
            let city = self.cities.get_mut(&struck).unwrap();
            // Half the population goes with the blast, and with it the
            // garrison's health and the Outer Defenses: whoever walks in
            // next takes the city, as after a bombardment that emptied it.
            city.pop = (city.pop - (city.pop / 2)).max(1);
            city.wall_hp = 0;
            city.hp = 0;
            city.last_attacked = turn;
        }
    }
}
