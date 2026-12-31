//! Under the league's rules the first real government is Autocracy.
//!
//! None of the lists in `government_priorities` names Autocracy: they were
//! written for the stock rules, where it pays the capital alone. Better
//! Balanced Game 7.5.1 has it pay every Monument in a city with a specialty
//! district +1 Food and +1 Production, and the Government Plaza, the
//! Diplomatic Quarter and each building in them +1 of every yield. A Monument
//! stands in half our cities at turn 40, when Political Philosophy lands, and
//! in nearly nine of ten by turn 100, so the government pays in proportion to
//! the empire. The league also took Oligarchy's flat strength away.
//!
//! Measured at the ten-player table (Large Pangaea, Online, no Barbarians,
//! five of our seats against five of RHAI's fit). First by drawing one of the
//! three governments for each of 4,800 seats: Autocracy made 6% more
//! Production at turn 100 than the Republic (z 2.8) and Oligarchy 4% less
//! (z 2.1). Then by playing 480 other maps twice, 480 seats a lane:
//!
//! | lane | Production t100 | Science t100 | Culture t100 | wins of 100 |
//! |---|---:|---:|---:|---:|
//! | adaptive | +8.3% (z 5.4) | +5.1% (z 2.9) | +12.4% (z 7.1) | +0.6 (z 0.7) |
//! | Culture | +9.2% (z 5.6) | +5.7% (z 3.5) | +11.6% (z 6.5) | -0.2 (z 0.2) |
//! | Domination | +10.0% (z 5.8) | +9.2% (z 5.1) | +14.5% (z 7.9) | +0.6 (z 0.8) |
//! | Science | +8.4% (z 5.2) | +6.5% (z 3.7) | +11.6% (z 6.5) | -0.2 (z 0.2) |
//! | Religion | +6.4% (z 4.0) | +6.5% (z 3.5) | +6.2% (z 3.7) | -4.4 (z 2.2) |
//!
//! So a Religion seat keeps the Republic. It made 2.6% less Faith at turn 70
//! under Autocracy (z 3.6), in the turns that decide its race; it founded its
//! religion as often either way (98%).
//!
//! The rule answers only where it was measured: a large game without
//! Barbarians. It asks the rules for the Monument's Production rather than
//! for the league's name, so a later version that takes the bonus away gets
//! the old choice back. A second-tier government replaces Autocracy on its
//! policy slots as it replaced the Republic.

use super::{AdvancedAi, GrandStrategy, VictoryTarget};
use crate::game::Game;
use crate::think;

impl AdvancedAi {
    /// The government `strategic_government` should pursue given `choice`:
    /// Autocracy in place of another first-tier government, where a Monument
    /// makes Production under it. A Religion seat keeps the Republic. See the
    /// module.
    pub(super) fn league_autocracy_choice(
        &self,
        g: &Game,
        pid: usize,
        objective: GrandStrategy,
        choice: Option<String>,
    ) -> Option<String> {
        if !matches!(choice.as_deref(), Some("classical_republic" | "oligarchy"))
            || !self.large_no_barbarians_planning_game(g)
        {
            return choice;
        }
        // EXPERIMENT: by coin the Republic once the Plaza is begun, for its card.
        if let Some(republic) = self.exp_republic_choice(g, pid) {
            return Some(republic);
        }
        let player = &g.players[pid];
        let runs_it = player.government.as_deref() == Some("autocracy");
        let religion = objective == GrandStrategy::Religion
            || self.victory_target == Some(VictoryTarget::Religion);
        if religion && !runs_it {
            return choice;
        }
        let pays = g.rules.governments.get("autocracy").is_some_and(|spec| {
            spec.effects.monument_yields.production > 0.0
                && spec
                    .civic
                    .as_ref()
                    .is_none_or(|civic| player.civics.contains(civic))
        });
        if !pays {
            return choice;
        }
        if !runs_it {
            think!(self.journal(), Government, Detail,
                   "Autocracy for the Monuments";
                   "each Monument beside a specialty district makes Food and Production \
                    under it, in every city we hold");
        }
        Some("autocracy".to_string())
    }
}

#[cfg(test)]
mod tests;
