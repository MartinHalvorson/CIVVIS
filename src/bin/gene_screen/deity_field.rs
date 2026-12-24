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
            players: SCREEN_PLAYERS,
            width: SCREEN_WIDTH,
            height: SCREEN_HEIGHT,
            turns: GameSpeed::Online.turn_limit(),
            city_states: SCREEN_CITY_STATES,
            speed: GameSpeed::Online,
            map: SCREEN_MAP,
            randomize_civs: true,
            victories: civvis::game::VictoryConditions::default(),
            field: Vec::new(),
            native_competitions: true,
            simultaneous: None,
            field_genes: Vec::new(),
            victory_mask: None,
            difficulty: "deity".to_string(),
            difficulty_rotate: None,
            rivals: true,
            faithful: true,
            oldguard: false,
            trace: false,
            rival_rung: None,
            rival_pace: true,
            seat_pace: false,
            rival_victory_pace: None,
            rival_late_science: None,
            rival_live_yields: false,
            rival_space_floor: None,
            rival_luxury_sales: None,
            rival_war_pace: None,
            rival_peace_rate: None,
            rival_walls: None,
            rival_host_tactics: true,
            rival_mod: None,
            rival_lanes: None,
            rival_statue: None,
            rival_contests_diplomacy: false,
            rival_apostle_attacks: None,
            rival_no_era_boosts: false,
            chair_tactics_census: false,
            seat_civ: None,
            rival_chairs: SCREEN_PLAYERS - 1,
            handicap_rivals: true,
            journal_seeds: BTreeSet::new(),
            journal_base: String::new(),
        }
    }
}
