//! `spies-take-machiavellianism` tests an existing card in the same free
//! policy review as Revelation. In seven Deity losses at 17–19 Diplomatic
//! points to a Science winner, we spent 109 distinct city-turns training
//! Spies while the card was offered but absent. The first board showed
//! an unused free policy change on 24 of those turns. The card displaces
//! a slot that might otherwise pay Gold, Envoys or yields.

use super::*;

impl AdvancedAi {
    pub(super) fn spy_time_card(&self, g: &Game, now: &Outlook) -> Option<&'static str> {
        let pid = now.pid;
        if !(self.spies_take_machiavellianism || self.large_no_barbarians_planning_game(g))
            || !g.victory_conditions.science
            || now.objective == GrandStrategy::Recovery
            || !g.policy_available(pid, crate::name!("machiavellianism"))
        {
            return None;
        }
        let effects = &g.rules.policies["machiavellianism"].effects;
        let held = g.players[pid]
            .policies
            .contains(&crate::name!("machiavellianism"));
        let training = effects.get("spy_production_pct").is_some_and(|v| *v > 0.0)
            && now.cities.iter().any(|cid| {
                g.cities[cid].queue.first().is_some_and(|item| {
                    matches!(item, Item::Unit { unit } if *unit == "spy")
                        && (held || g.host_production_turns(*cid, item).is_none_or(|t| t > 1.0))
                })
            });
        // Five captured decks changed for agents who only moved on to
        // another city. Travel earns no discount. Require an actual
        // Disrupt Rocketry offer before spending the slot on a mission.
        let racers = std::cell::LazyCell::new(|| self.denial_spy_racers(g, pid));
        let on_post = || {
            effects.get("spy_time_pct").is_some_and(|v| *v < 0.0)
                && g.spies.values().any(|spy| {
                    spy.owner == pid
                        && spy.captured_by.is_none()
                        && spy.ready_turn <= g.turn
                        && spy.mission.is_none()
                        && spy
                            .city
                            .and_then(|cid| g.cities.get(&cid))
                            .is_some_and(|city| city.owner != pid && racers.contains(&city.owner))
                        && g.legal_spy_actions(pid, spy.id).iter().any(|action| {
                            matches!(action, Action::SpyMission { mission, .. } if mission == "disrupt_rocketry")
                        })
                        && (held || g.spy_mission_duration(spy, "disrupt_rocketry").is_some_and(|t| t > 1))
                })
        };
        ((training && !racers.is_empty()) || on_post()).then_some("machiavellianism")
    }
}

#[cfg(test)]
mod tests;
