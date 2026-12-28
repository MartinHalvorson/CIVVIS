//! What burning fuel gives off, and when the world counts it.
//!
//! The installed game has one function for it (`575788`), called with what burnt the
//! fuel: a power plant, a project, a Railroad or a unit. A unit's half share
//! (`CLIMATE_CO2_PERCENT_FROM_UNITS`) covers what it costs to train, buy or upgrade as
//! well as its upkeep. The world counts once a turn (`5745f8`), before the new turn's
//! fuel burns, so Favor pays for the turn before. See docs/FIDELITY.md, "Fuel burnt
//! outside a power plant".

use super::*;

/// What burnt the fuel (`RESOURCE_USAGE_…`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Burner {
    Plant,
    Project,
    Railroad,
    /// Its price or its upkeep.
    Unit,
}

/// `CLIMATE_CO2_PERCENT_FROM_UNITS`.
const UNIT_SHARE: f64 = 0.5;

/// Whole lumps in `burnt`: half a lump is not counted before the other half burns.
fn whole_lumps(burnt: f64) -> f64 {
    (burnt + 1e-9).floor()
}

/// `co2` in the climate screen's whole points.
fn points(co2: f64) -> f64 {
    (co2 / Game::CO2_PER_POINT).trunc()
}

/// What a lifetime total grew by from `before` to `now`, in whole points.
fn grown(before: f64, now: f64) -> f64 {
    (points(now) - points(before)) * Game::CO2_PER_POINT
}

impl Game {
    /// What a unit of fuel emits beside Standard speed. Online, where a build
    /// costs half, counts double: one coal reads 6.56 points on the host's
    /// climate screen, twice 4 Power at 820.
    fn emissions_factor(&self) -> f64 {
        100.0 / f64::from(self.game_speed.cost_percent())
    }

    /// Book what `amount` of `fuel` gives off when `by` burns it. Only a major
    /// civilization's fires count, and a resource that is no fuel gives off nothing.
    pub(super) fn give_off_carbon(&mut self, pid: usize, fuel: Name, amount: f64, by: Burner) {
        if amount <= 0.0 || !self.players[pid].is_major() {
            return;
        }
        let Some((_, power, co2, _)) = self.fuel_resource_profile(fuel.as_str()) else {
            return;
        };
        let share = match by {
            Burner::Unit => {
                let saved = self.tree_effect(pid, "unit_co2_reduction_pct") / 100.0;
                UNIT_SHARE * (1.0 - saved).max(0.0)
            }
            Burner::Plant | Burner::Project | Burner::Railroad => 1.0,
        };
        let a_lump = power * co2 * self.emissions_factor();
        let player = &mut self.players[pid];
        let burnt = player.fuel_burnt.entry(fuel).or_insert(0.0);
        let before = whole_lumps(*burnt);
        *burnt += amount * share;
        player.co2_emissions += (whole_lumps(*burnt) - before) * a_lump;
    }

    /// Count what every civilization's total grew by since the last count: the turn's
    /// upkeep and power, and whatever its orders and its cities burnt or took back.
    pub(super) fn count_emissions(&mut self) {
        for player in self.players.iter_mut().filter(|player| player.is_major()) {
            if let Some(counted) = player.co2_counted {
                player.co2_this_turn = grown(counted, player.co2_emissions);
                player.co2_counted = Some(player.co2_emissions);
            }
        }
    }

    /// Burn the turn's fuel. A board read off a live game has not seen last turn's
    /// burn, so there this turn's stands for it until the first count.
    pub(super) fn burn_the_turns_fuel(&mut self, pid: usize) {
        let before = self.players[pid].co2_emissions;
        self.process_strategic_resources(pid);
        let player = &mut self.players[pid];
        if player.co2_counted.is_none() {
            player.co2_this_turn = grown(before, player.co2_emissions);
            player.co2_counted = Some(before);
        }
    }

    /// Favor a turn `pid`'s emissions cost: 1 for each 3 points it emitted on
    /// its last turn above the average civilization, at most 20
    /// (`FAVOR_CO2_DIVISOR`, `FAVOR_CO2_MINIMUM`). Last turn's and not the
    /// lifetime total, and the average counts the civilizations that have
    /// fallen as emitting nothing. The points, the average and the charge are each
    /// cut to a whole number (`c19510`): exact on 1,703 of 1,762 logged turns where
    /// ours were the world's only emissions, and on 1,411 without the cuts.
    ///
    /// A mirrored rival burns nothing on our board, so there the rivals' share
    /// is what the host's world total grew by without us.
    pub(crate) fn carbon_favor_penalty(&self, pid: usize) -> f64 {
        ((self.points_emitted(pid) - self.average_points_emitted()) / 3.0)
            .trunc()
            .clamp(0.0, 20.0)
    }

    /// The whole points `pid` emitted on its last turn.
    pub(super) fn points_emitted(&self, pid: usize) -> f64 {
        points(self.players[pid].co2_this_turn)
    }

    /// The average of [`Game::points_emitted`] over the civilizations, a whole number.
    pub(super) fn average_points_emitted(&self) -> f64 {
        let majors = self.players.iter().filter(|player| player.is_major());
        let (mut civilizations, mut emitted) = (0, 0.0);
        for player in majors {
            civilizations += 1;
            if player.alive {
                emitted += self.points_emitted(player.id);
            }
        }
        if let Some(rivals) = self
            .observed_climate
            .as_ref()
            .and_then(|climate| climate.co2_rivals_per_turn)
        {
            emitted = self.points_emitted(0) + points(rivals);
        }
        (emitted / f64::from(civilizations.max(1))).trunc()
    }
}

#[cfg(test)]
mod tests;
