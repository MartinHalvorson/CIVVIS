//! `elimination-yields-to-a-launch`: the front that eliminates a Diplomatic
//! Victory contender gives way to a rival at war with us whose own race is
//! past the point an army can wait out. The live games behind it are on
//! [`AdvancedAi::elimination_yields_to_a_launch`].

use super::AdvancedAi;
use crate::game::Game;
use crate::rules::space_race::reached_mars;

/// `elimination-yields-to-a-launch`: the engine culture clock, in standard
/// turns (20 live turns at the seat's Online speed), at which an at-war
/// rival's Culture Victory outranks a Diplomatic Victory elimination.
#[allow(non_snake_case)]
#[inline(always)]
fn LAUNCH_CULTURE_CLOCK_TURNS() -> u32 { crate::ai::knobs::u(913, 40) }

impl AdvancedAi {
    /// `elimination-yields-to-a-launch`: whether the elimination front on
    /// `contender` yields to another living major already at war with us
    /// whose race is past the point an army can wait out: its Mars stage or
    /// Exoplanet Expedition launched (`rival_victory_pressure`'s 65 and up),
    /// or the engine's culture clock at most [`LAUNCH_CULTURE_CLOCK_TURNS`]
    /// standard turns once `ENGINE_CLOCK_MIN_TOURISTS` visitors back it.
    /// Unlike `elimination_yields_to_a_shorter_clock` it does not wait for the
    /// contender's capital, and it reads the launch ladder, which the Science
    /// Victory points behind that rule show only after the Expedition flies.
    /// Live Immortal civvis-20261013T220550Z held "Eliminating Hungary" (14
    /// points, flat for 60 turns) from turn 179 to 196 while the Mapuche, at
    /// war with us since 114, launched Mars at 181 and the Expedition at 188
    /// and won on Science at 201; civvis-20261013T163500Z eliminated Russia
    /// from 217 while the Maori, at war with us, flew at 214 and won at 221.
    /// `false` with the gene off.
    pub(crate) fn elimination_yields_to_a_launch(
        &self,
        g: &Game,
        pid: usize,
        contender: usize,
    ) -> bool {
        if !self.elimination_yields_to_a_launch && !self.elimination_yields_to_a_launch_2 {
            return false;
        }
        let clock = f64::from(g.standard_duration(LAUNCH_CULTURE_CLOCK_TURNS()));
        g.players.iter().any(|rival| {
            rival.id != pid
                && rival.id != contender
                && rival.alive
                && rival.is_major()
                && g.is_at_war(pid, rival.id)
                && (reached_mars(&rival.science_projects)
                    || rival.science_projects.contains("exoplanet_expedition")
                    || g.culture_turns_to_victory(rival.id).is_some_and(|turns| {
                        (0.0..=clock).contains(&turns)
                            && g.foreign_tourists(rival.id)
                                >= super::denial_nearest_finish::ENGINE_CLOCK_MIN_TOURISTS()
                    }))
        })
    }
}

#[cfg(test)]
mod tests;
