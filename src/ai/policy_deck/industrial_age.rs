//! The live history records buildings but cannot prove a trade route
//! completed. When our research is still short of the Industrial Era,
//! a route already under way can earn the next age sooner than a building.
use super::*;

pub(super) fn prefer_active_route_on_tie(g: &Game, pid: usize, offered: &mut [Name]) {
    const INDUSTRIAL: usize = 4;
    let p = &g.players[pid];
    if g.world_era != INDUSTRIAL
        || g.host_observed.is_empty()
        || !matches!(p.age.as_str(), "normal" | "dark")
        || offered.first().is_none_or(|d| d != "heartbeat_of_steam")
        || g.projected_dedication_score(pid, "heartbeat_of_steam") != 0
        || !g.routes.iter().any(|r| r.owner == pid && r.ends > g.turn)
    {
        return;
    }
    // Keep Steam if either tree has reached Industrial, or if even one
    // Industrial technology can already be researched. Don't infer a
    // research deficit from an empty list.
    if p.techs.is_empty()
        || p.civics.is_empty()
        || g.rules
            .civics
            .iter()
            .any(|(c, spec)| spec.era >= INDUSTRIAL && p.civics.contains(c))
        || g.rules.techs.iter().any(|(t, spec)| {
            (spec.era >= INDUSTRIAL && p.techs.contains(t))
                || (spec.era == INDUSTRIAL && spec.requires.iter().all(|r| p.techs.contains(r)))
        })
    {
        return;
    }
    if let Some(index) = offered.iter().position(|d| d == "reform_the_coinage") {
        offered[..=index].rotate_right(1);
    }
}

#[cfg(test)]
mod tests;
