//! `capital-taken-moves-on`: once a rival's original capital is ours, the
//! Domination army moves on to the next capital instead of mopping up the
//! rival's towns.
//!
//! Domination needs only the original capitals. `one_war_peace` offers the
//! beaten rival "the required capital is secure" peace and
//! `one_war_second_front` names the next capital's owner, but a refused
//! peace left the army on the remnant: the declaration desk asks a staged
//! siege of the next capital, and the Board writes no Siege row for a rival
//! at peace, so nothing ever staged there. Live King civvis-20261005T051413Z
//! offered Canada that peace 57 times from turn 88 while "Holding off war
//! with Sumeria | the Siege row for Uruk asks 489 strength and 0 is staged"
//! and only reached Uruk's siege at 146; civvis-20261005T212727Z (game 165)
//! offered France it 28 times after Paris fell at 195 and spent until 244
//! eliminating France; Indonesia won on Diplomacy at 266. Over the 10-04..06
//! control runs, captures whose game another rival won held their army on the
//! beaten rival's ordinary towns a median 13 siege-turns (11 of 21 at 13 or
//! more), against 7 in the wins.
//!
//! Under the gene:
//!
//! 1. After [`CAPITAL_MOVES_ON_TURNS`] standard turns of a refused
//!    CapitalSecured peace, with the beaten rival neither the Diplomatic
//!    Victory contender the seat must eliminate nor the rival with the
//!    shortest victory clock, the next capital's owner is the second front
//!    and the desk declares on it without a staged siege (it must pass the
//!    version-2 edge), the way `blocker-becomes-the-target` opens a road. The
//!    remnant war stays at war on the defensive; the front then moves to the
//!    new war (`one_war_choose_front`).
//! 2. The elimination front (`diplomatic_contender_to_eliminate`) yields when
//!    another rival's concrete victory clock (Science Victory points, the
//!    engine's culture clock) runs out [`CLOCK_MARGIN_TURNS`] standard turns
//!    before the contender can reach the Diplomatic Victory, so the army goes
//!    to the clock that ends the game first. Live King
//!    civvis-20261006T004226Z (game 177) read "Eliminating Egypt" from turn
//!    207 to 231 at 14-15 points and took seven more Egyptian towns; Ethiopia
//!    won on Science at 248.

use super::AdvancedAi;
use crate::game::Game;

/// `elimination-yields-to-a-launch`: the engine culture clock, in standard
/// turns (20 live turns at the seat's Online speed), at which an at-war
/// rival's Culture Victory outranks a Diplomatic Victory elimination.
const LAUNCH_CULTURE_CLOCK_TURNS: u32 = 40;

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
        let clock = f64::from(g.standard_duration(LAUNCH_CULTURE_CLOCK_TURNS));
        g.players.iter().any(|rival| {
            rival.id != pid
                && rival.id != contender
                && rival.alive
                && !rival.is_minor
                && !rival.is_barbarian
                && g.is_at_war(pid, rival.id)
                && (rival.science_projects.contains("launch_mars_colony")
                    || rival.science_projects.contains("exoplanet_expedition")
                    || g.culture_turns_to_victory(rival.id).is_some_and(|turns| {
                        (0.0..=clock).contains(&turns)
                            && g.foreign_tourists(rival.id)
                                >= super::denial_nearest_finish::ENGINE_CLOCK_MIN_TOURISTS
                    }))
        })
    }
}

#[cfg(test)]
mod tests;
