//! What the forest the world has lost does to its climate.
//!
//! From the first CO2 on, every turn is given points for the share of the
//! starting Woods, Rainforest and Marsh that is gone (`DeforestationLevels`).
//! Their average so far picks a percentage (`DeforestationEffects`), and the
//! world's whole CO2 total is raised or lowered by it. Nobody's own emissions
//! change. How that was read from live games is in docs/FIDELITY.md, "The
//! surcharge for lost forest".
use super::*;

/// `DeforestationLevels`: below this percentage lost, these points a turn.
const LEVELS: [(f64, i32); 3] = [(10.0, -1), (25.0, 1), (40.0, 3)];
/// `DEFORESTATION_EXTREME`: the points a turn from there on.
const EXTREME_POINTS: i32 = 5;
/// `DeforestationEffects`: below this average, this percentage of CO2 more.
const EFFECTS: [(f64, f64); 4] = [(0.0, -20.0), (1.0, 0.0), (2.0, 10.0), (3.0, 30.0)];
/// `DEFORESTATIONEFFECT_HUGEINCREASE`: the percentage from there on.
const HUGE_INCREASE_PCT: f64 = 50.0;

/// The points one turn is given with `pct` of the forest gone.
fn points_at(pct: f64) -> i32 {
    LEVELS
        .iter()
        .find(|(below, _)| pct < *below)
        .map_or(EXTREME_POINTS, |(_, points)| *points)
}

impl Game {
    /// Tiles of Woods, Rainforest and Marsh. Woods on fire or burnt are still
    /// Woods: they grow back.
    pub(super) fn forest_tiles(&self) -> u32 {
        self.map
            .tiles
            .values()
            .filter(|tile| {
                matches!(
                    tile.feature.as_deref(),
                    Some(
                        "forest"
                            | "jungle"
                            | "marsh"
                            | "burning_forest"
                            | "burnt_forest"
                            | "burning_jungle"
                            | "burnt_jungle"
                    )
                )
            })
            .count() as u32
    }

    /// Give the turn just played its points for the forest gone by now.
    pub(super) fn process_deforestation(&mut self) {
        // A mirrored board carries the host's total, surcharge and all.
        if self.observed_climate.is_some() || self.forest_at_start == 0 {
            return;
        }
        let begun = self.deforestation_turns > 0
            || self.players.iter().any(|player| player.co2_emissions > 0.0);
        if !begun {
            return;
        }
        let start = f64::from(self.forest_at_start);
        let lost = 100.0 * (start - f64::from(self.forest_tiles())) / start;
        self.deforestation_points += points_at(lost);
        self.deforestation_turns += 1;
    }

    /// How much more than was emitted the world's CO2 counts for, in percent.
    pub fn co2_surcharge_pct(&self) -> f64 {
        if self.deforestation_turns == 0 {
            return 0.0;
        }
        let average = f64::from(self.deforestation_points) / f64::from(self.deforestation_turns);
        EFFECTS
            .iter()
            .find(|(below, _)| average < *below)
            .map_or(HUGE_INCREASE_PCT, |(_, pct)| *pct)
    }
}

#[cfg(test)]
mod tests;
