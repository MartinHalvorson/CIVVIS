//! Identify the explicit 4v4 practice setup after the lobby has resolved
//! every option. A raw turn structure is never a way to opt in.
use super::*;
use crate::setup::{PREMIER_EXCLUSIONS, PREMIER_MAPS, PREMIER_TEAMS};

mod draw;

#[cfg(test)]
mod tests;

fn preset(p: &Params) -> bool {
    let size = MapSize::for_players(8);
    p.base_ruleset == BaseRuleset::CplPractice
        && p.num_players == 8
        && p.teams == PREMIER_TEAMS.map(Some)
        && (p.width, p.height, p.num_city_states) == (size.width, size.height, 12)
        && p.map_topology == MapTopology::Flat
        && p.map_poles == MapPoles::Poles
        && PREMIER_MAPS.contains(&p.map_script.id())
        && (p.map_script != MapScript::EastWest
            || p.civs.iter().enumerate().all(|(seat, choice)| {
                choice.is_empty()
                    || GameOptions::east_west_eligible(&Rules::base(p.base_ruleset), seat, choice)
            }))
        && p.start_era == 0
        && p.future_era == FutureEra::Classic
        && p.leader_pool == LeaderPool::Civ6
        && p.start_position == StartPosition::Balanced
        && p.world_age == WorldAge::New
        && p.game_speed == GameSpeed::Online
        && p.max_turns == GameSpeed::Online.turn_limit()
        && p.victory_conditions == VictoryConditions::default()
        && p.required_victory_types == 1
        && p.mercy_rule.is_none()
        && p.disaster_intensity == 0
        && !p.barbarians
        && p.difficulty == "prince"
        && p.cheat_levels.len() == 8
        && p.cheat_levels
            .iter()
            .enumerate()
            .all(|(i, level)| *level == Some(0) || (!p.spectate && i == 0 && level.is_none()))
}

/// A blank table has no player choices to override. Resolve it from the
/// actual world seed each time, so the next game never inherits a draft.
pub(super) fn draft(p: &Params) -> Option<civvis_rules::premier::Draft> {
    (p.civs.is_empty() && preset(p)).then(|| draw::generate(&p.seed.to_string(), p.map_script.id()))
}

pub(super) fn exclusions(p: &Params) -> &'static [&'static str] {
    if preset(p) {
        PREMIER_EXCLUSIONS
    } else {
        &[]
    }
}

pub(super) fn resolve_turns(previous: &Params, p: &mut Params) {
    if !p.spectate {
        p.turn_structure = TurnStructure::Sequential;
    } else if preset(p) {
        p.turn_structure = TurnStructure::Simultaneous;
    } else if preset(previous) {
        // Switching back to an ordinary game must not inherit the preset.
        p.turn_structure = TurnStructure::Sequential;
    }
}
