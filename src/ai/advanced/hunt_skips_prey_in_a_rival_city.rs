//! `hunt-skips-prey-in-a-rival-city` (opt-in): the Apostle hunt of
//! `last-charge-joins-the-army` never picks a rival religious unit standing
//! in a city centre that is not ours.
//!
//! **Why (live Prince Religious run `civvis-t12-20261214T004835Z`).** By t193
//! France, Vietnam, Greece and the Maori all followed Buddhism. Germany held
//! two cities, and Berlin (population 15, nine Catholic followers to four
//! Buddhist) was the last city the victory needed. A German Guru stood in
//! Berlin's centre. From t104 to past t200 the journal read "Apostle N hunts
//! a rival religious unit" at Berlin's plot on every turn, 60 to 157 lines a
//! turn and 105 turns in all, with "the host's rows put Berlin at 6 of this
//! unit's charges" beside them. No Apostle ever struck it: a theological
//! attack cannot enter a rival city's centre (`theological_target_open`, the
//! engine's own rule, as in Civilization VI). The hunt runs before the
//! spread, so every Debater within ten tiles walked at the Guru instead of
//! spending its charges on Berlin. Our Apostle corps reached 43 units. In the
//! other 23 Religious runs of 2026-12-13/14, hunt targets on a rival city's plot
//! were 0 to 18% of hunt target-turns, 16 to 26 in each Deity game.
//!
//! `religion-seat-presses-the-campaign` already asks
//! `theological_target_open` before it fights. The army's prey filter asks
//! whether the fight is winnable, but not whether it can be started.
//!
//! **What it does.** In the army's prey filter a rival religious unit
//! standing in the centre of a city that is not ours is not prey. A Debater
//! or home guard with charges then finds no prey and spreads as usual. An
//! Apostle on its kept last charge escorts the corps. A rival unit anywhere
//! else is hunted as before. The test reads only the city on the plot, which
//! a human in the seat sees. Off, nothing changes.

use super::*;

impl AdvancedAi {
    /// Whether a rival religious unit at `pos` stands where no theological
    /// attack of `pid`'s can reach it: the centre of a city that is not ours.
    /// `false` with the gene off.
    pub(super) fn hunt_prey_in_a_rival_city(&self, g: &Game, pid: usize, pos: Pos) -> bool {
        self.hunt_skips_prey_in_a_rival_city
            && g.city_at(pos)
                .is_some_and(|city| g.cities.get(&city).is_some_and(|city| city.owner != pid))
    }
}

#[cfg(test)]
mod tests;
