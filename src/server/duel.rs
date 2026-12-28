//! Optional friendship and trade restrictions in a two-player practice world.
//! The map and victory switches remain independent.

use super::*;

#[cfg(test)]
mod tests;

pub(super) fn eligible(p: &Params) -> bool {
    p.base_ruleset == BaseRuleset::Bbg
        && p.num_players == 2
        && !p.map_script.is_battlefield()
        && p.teams.iter().all(Option::is_none)
}

/// A missing field means the ordinary rules, as it did before this switch.
pub(super) fn report(settings: &mut Value, barred: bool, trades: Option<crate::game::DuelTrades>) {
    if let Some(profile) = trades {
        settings["duel_trades"] = json!(profile);
    }
    if barred {
        settings["duel_pacts"] = json!(false);
    }
}
