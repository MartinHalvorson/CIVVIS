//! Compare a government-first opening against a builder wave. Never
//! abandon stored civic progress or buy an extra change of policy.
use super::*;

pub(super) fn civic(v: &Game, pid: usize) -> Option<Order> {
    let p = &v.players[pid];
    if p.civic.is_some()
        || !p.civics.contains(&civvis::name!("political_philosophy"))
        || p.civics.contains(&civvis::name!("feudalism"))
        || v.turn > 76
    {
        return None;
    }
    let cities = v.player_city_ids(pid);
    let choices = v.available_civics(pid);
    let culture = v.empire_reading(pid).culture;
    let urgent = v.at_war_with_a_major(pid)
        || cities
            .iter()
            .any(|id| v.cities[id].loyalty < 75.0 || v.cities[id].hp < 150);
    let inspired = p.boosted_civics.contains(&civvis::name!("feudalism"));
    let underway = p.civics.contains(&civvis::name!("defensive_tactics"));
    if (urgent || cities.len() < 3) && !inspired && !underway {
        return None;
    }
    // A single detour opens the Theater Square and keeps the government
    // plan within reach. A timely inspiration or a strong culture economy
    // can already deliver the policy before the next round of builders.
    let protect = !inspired && !underway && culture < (cities.len() as f64 * 4.0).max(18.0);
    for key in [
        "drama_poetry",
        "games_recreation",
        "defensive_tactics",
        "feudalism",
    ] {
        if key == "drama_poetry" && !protect {
            continue;
        }
        if let Some(&civic) = choices.iter().find(|c| *c == key) {
            return Some(Order::new(
                Action::Civic { civic },
                if key == "drama_poetry" {
                    "theater_before_builders"
                } else {
                    "builder_civic"
                },
            ));
        }
    }
    None
}
