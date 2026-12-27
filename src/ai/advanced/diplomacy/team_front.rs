//! On a two-team board a single pact or peace treaty binds both whole sides.
//! Preserve the option of war, then check the fighting on the whole front
//! before one member signs away a teammate's imminent capture.

use super::*;

impl AdvancedAi {
    /// A single cross-team pact bars every teammate from declaring war on
    /// any member of that side. With only one opposing team in contact,
    /// every known enemy capital would be protected for the whole term.
    /// Use only public contacts. An alliance inside our team remains useful.
    pub(in crate::ai::advanced) fn only_opposing_team(
        &self,
        g: &Game,
        pid: usize,
        other: usize,
    ) -> bool {
        if !self.adaptive_early_victory
            || !g.victory_conditions.domination
            || g.players[pid].team.is_none()
            || g.same_team(pid, other)
            || pid == other
            || !g.has_met(pid, other)
        {
            return false;
        }
        let Some(foe) = g
            .players
            .get(other)
            .filter(|p| p.alive && p.is_major())
            .and_then(|p| p.team)
        else {
            return false;
        };
        let mut teammate = false;
        for player in g
            .players
            .iter()
            .filter(|p| p.id != pid && p.alive && p.is_major())
        {
            if g.same_team(pid, player.id) {
                teammate = true;
            } else if g.has_met(pid, player.id) && player.team != Some(foe) {
                return false;
            }
        }
        teammate
    }

    /// Check the shared view again on every offer. An army that withdraws,
    /// loses its last melee unit, or lets the city heal releases the hold.
    pub(in crate::ai::advanced) fn team_siege_keeps_the_war(
        &self,
        g: &Game,
        pid: usize,
        other: usize,
    ) -> bool {
        if !self.only_opposing_team(g, pid, other) || !g.is_at_war(pid, other) {
            return false;
        }
        let ours = |p| p == pid || g.same_team(pid, p);
        let theirs = |p| p == other || g.same_team(other, p);
        // Foreign cities expose the health bars. Their last-attack dates
        // are private even when the city is visible to the entire team.
        let sight = g.player_vision_frame(pid);
        // A just-taken city also starts at half health. Look at home
        // cities so the capture itself cannot read as a home emergency.
        if g.cities.values().any(|c| {
            ours(c.owner)
                && ours(c.original_owner)
                && c.hp <= CITY_MAX_HP() / 2
                && g.sees(&sight, c.pos)
        }) {
            return false;
        }
        g.cities.values().any(|c| {
            if !theirs(c.owner)
                || !g.sees(&sight, c.pos)
                || c.hp >= CITY_MAX_HP()
                || c.wall_hp > g.city_max_wall_hp(c) / 3
                || (c.hp > CITY_MAX_HP() * 3 / 4 && !c.is_capital && g.city_max_wall_hp(c) == 0)
            {
                return false;
            }
            g.units.values().any(|u| {
                if !ours(u.owner)
                    || u.hp < 60
                    || g.wdist(u.pos, c.pos) > 3
                    || !g.sees(&sight, u.pos)
                    || !g.unit_visible_to(u.id, pid)
                    || g.is_embarked(u)
                {
                    return false;
                }
                let spec = &g.rules.units[u.kind];
                spec.class == "military"
                    && spec.is_melee_capable()
                    && spec.promotion_class != "recon"
                    && spec.domain.as_deref() != Some("air")
                    && g.unit_can_melee_target_domain(u.id, c.pos)
            })
        })
    }
}

#[cfg(test)]
mod tests;
