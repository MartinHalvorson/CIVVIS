//! A home city that can fall can still warrant peace after the power ratio recovers.

use super::*;

impl AdvancedAi {
    /// When already fighting two majors, a badly breached original city and a
    /// live, adjacent city-taker are stronger evidence than the empire-wide
    /// strength total. The ordinary diplomacy pass retains every treaty veto
    /// and lets the other side decide whether to accept. This never asks the
    /// other opponent for peace just because the army is still at its front.
    pub(super) fn home_front_truce_city(
        &self,
        g: &Game,
        pid: usize,
        rival: usize,
        plan: &StrategicPlan,
    ) -> Option<u32> {
        if !matches!(
            self.active_victory_target(g),
            Some(VictoryTarget::Domination | VictoryTarget::Score)
        ) || plan.strategy != GrandStrategy::Recovery
            || self.forced_target_player.is_some()
            || !g.is_at_war(pid, rival)
            || g.peace_available_at(pid, rival).is_some()
            || !g
                .players
                .get(rival)
                .is_some_and(|p| p.alive && !p.is_minor && !p.is_barbarian && !p.is_free_city)
            || !g.players.iter().any(|p| {
                p.id != pid
                    && p.id != rival
                    && p.alive
                    && !p.is_minor
                    && !p.is_barbarian
                    && !p.is_free_city
                    && g.is_at_war(pid, p.id)
            })
            || self.home_front_truce_bars_peace(g, pid, rival)
            || self
                .domination_finish_front(g, pid)
                .is_some_and(|(target, _)| target == rival)
        {
            return None;
        }
        let sight = g.player_vision_frame(pid);
        g.player_city_ids(pid)
            .into_iter()
            .filter_map(|id| {
                let city = &g.cities[&id];
                if city.original_owner != pid
                    || city.hp > CITY_MAX_HP / 4
                    || g.city_max_wall_hp(city).max(1) / 3 < city.wall_hp
                {
                    return None;
                }
                g.units
                    .values()
                    .any(|unit| {
                        if unit.owner != rival
                            || unit.hp < 30
                            || g.wdist(unit.pos, city.pos) != 1
                            || !g.sees(&sight, unit.pos)
                            || !g.unit_visible_to(unit.id, pid)
                        {
                            return false;
                        }
                        let spec = &g.rules.units[unit.kind];
                        spec.class == "military"
                            && spec.is_melee_capable()
                            && spec.promotion_class != "recon"
                            && spec.domain.as_deref() != Some("air")
                            && g.unit_can_melee_target_domain(unit.id, city.pos)
                    })
                    .then_some((city.hp, id))
            })
            .min()
            .map(|(_, city)| city)
    }

    /// An urgent named finish is different from the time-limit scoreboard.
    /// In a Domination/Score lobby the latter may read urgent just because
    /// an empire is ahead with a few dozen turns left. That by itself does
    /// not make a counterattack possible while one of our cities is falling.
    /// A real siege already within reach still gets its existing grace.
    fn home_front_truce_bars_peace(&self, g: &Game, pid: usize, rival: usize) -> bool {
        let victories = &g.victory_conditions;
        let only_score_alarm = victories.domination
            && victories.score
            && !victories.science
            && !victories.culture
            && !victories.religious
            && !victories.diplomatic
            && self.rival_pressure(g, rival).0 == GrandStrategy::Expansion;
        self.domination_siege_has_grace(g, pid, rival)
            || (!only_score_alarm && self.urgent_victory_threat(g, rival))
    }
}

#[cfg(test)]
mod tests;
