//! The profile the recipe tests start from.

use super::*;

impl Profile {
    /// The screen's own map with one measured seat against faithful rivals at
    /// Deity: the chairs alone play the rung's bonuses, settle at the live
    /// field's pace and fight with the live host's tactics. A test names what
    /// its recipe changes and takes the rest from here.
    pub(super) fn deity_field() -> Profile {
        Profile {
            target_mix: civvis::ai::player::parse_targets("science").expect("a lane"),
            difficulty: "deity".to_string(),
            rivals: true,
            faithful: true,
            rival_pace: true,
            rival_host_tactics: true,
            rival_chairs: SCREEN_PLAYERS - 1,
            handicap_rivals: true,
            ..Profile::screen()
        }
    }
}
