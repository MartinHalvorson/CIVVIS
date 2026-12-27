//! Revisit governor posts when the original city's job has moved elsewhere.
//! Three independent opt-ins; existing appointments and title spending are intact.
use super::{AdvancedAi, GrandStrategy, StrategicPlan};
use crate::game::{Action, Game, Item};
use crate::name::Name;
use crate::think;

#[derive(Clone)]
pub(super) struct ObservedGovernorPost {
    city: crate::Pos,
    owner: usize,
    assignment_bound: u32,
    last_seen: u32,
    last_request: Option<u32>,
}

impl AdvancedAi {
    /// Observe the roster before moving anyone. A proposed post on the
    /// planning board tells us nothing about which move the host accepted.
    pub(super) fn plan_governors(&mut self, g: &mut Game, pid: usize, plan: &StrategicPlan) {
        if self.live_governor_assignment_adapter {
            self.observe_governor_posts(g, pid);
        } else {
            self.remembered_governor_posts.clear();
        }
        // A reciprocal launch exchange must precede any title operation.
        if self.relocate_pingala_for_launch(g, pid, plan) {
            return;
        }
        let start = self.live_governor_assignment_adapter.then(|| g.log.len());
        self.strategic_governors(g, pid, plan);
        self.relocate_governors_for_dividends(g, pid, plan);
        // The control bridge sends just the first governor operation. A
        // move after an appointment or promotion must remain available
        // when we replan from the next host frame.
        if let Some(start) = start {
            if let Some((_, Action::ReassignGovernor { governor, .. })) = g.log.since(start).next()
            {
                if let Some(post) = self.remembered_governor_posts.get_mut(governor.as_str()) {
                    post.last_request = Some(g.turn);
                }
            }
        }
    }

    /// The live mirror reports an established governor at only the minimum
    /// establishment age on every fresh board. Preserve the earliest observed
    /// assignment bound while its physical post stays unchanged. This is an
    /// observation clock for our relocation cooldown, not a host tenure claim
    /// or a change to the game's establishment timer.
    fn observe_governor_posts(&mut self, g: &Game, pid: usize) {
        let roster = &g.players[pid].governor_roster;
        self.remembered_governor_posts
            .retain(|name, _| roster.contains_key(name.as_str()));
        for (name, state) in roster {
            let key = name.to_string();
            let city = state.city.and_then(|cid| g.cities.get(&cid));
            let Some(city) = city.filter(|_| state.disabled_until <= g.turn) else {
                self.remembered_governor_posts.remove(&key);
                continue;
            };
            let Some(spec) = g.rules.governors.get(name.as_str()) else {
                self.remembered_governor_posts.remove(&key);
                continue;
            };
            let establish = g.governor_establishment_turns(spec.establish_turns);
            let fresh = || ObservedGovernorPost {
                city: city.pos,
                owner: city.owner,
                assignment_bound: state.assigned_turn.min(g.turn),
                last_seen: g.turn,
                last_request: None,
            };
            let post = self
                .remembered_governor_posts
                .entry(key)
                .or_insert_with(fresh);
            if post.city != city.pos
                || post.owner != city.owner
                || g.turn < post.last_seen
                || g.turn.saturating_sub(state.assigned_turn) < establish
            {
                *post = fresh();
            } else {
                post.assignment_bound = post.assignment_bound.min(state.assigned_turn);
                post.last_seen = g.turn;
            }
        }
    }

    pub(super) fn governor_residence_age(&self, g: &Game, pid: usize, governor: &str) -> u32 {
        let Some(state) = g.players[pid].governor_roster.get(governor) else {
            return 0;
        };
        let age = g.turn.saturating_sub(state.assigned_turn);
        if !self.live_governor_assignment_adapter {
            return age;
        }
        let post = self.remembered_governor_posts.get(governor).filter(|post| {
            state.disabled_until <= g.turn
                && g.turn >= post.last_seen
                && state
                    .city
                    .and_then(|cid| g.cities.get(&cid))
                    .is_some_and(|city| city.pos == post.city && city.owner == post.owner)
        });
        post.map_or(age, |post| {
            age.max(g.turn.saturating_sub(post.assignment_bound))
        })
    }

    pub(super) fn governor_can_move_after(
        &self,
        g: &Game,
        pid: usize,
        governor: &str,
        turns: u32,
    ) -> bool {
        self.governor_residence_age(g, pid, governor) >= turns
            && !(self.live_governor_assignment_adapter
                && self
                    .remembered_governor_posts
                    .get(governor)
                    .is_some_and(|post| post.last_request == Some(g.turn)))
    }

    /// Enable this independently screenable governor relocation.
    pub fn enable_magnus_follows_settlers(&mut self) {
        self.magnus_follows_settlers = true;
    }
    /// Withhold this governor relocation.
    pub fn disable_magnus_follows_settlers(&mut self) {
        self.magnus_follows_settlers = false;
    }
    /// Enable this independently screenable governor relocation.
    pub fn enable_pingala_follows_research(&mut self) {
        self.pingala_follows_research = true;
    }
    /// Withhold this governor relocation.
    pub fn disable_pingala_follows_research(&mut self) {
        self.pingala_follows_research = false;
    }
    pub(super) fn governor_dividend_safe_city(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
    ) -> bool {
        let Some(city) = g.cities.get(&cid) else {
            return false;
        };
        plan.threatened_city != Some(cid)
            && !(city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4)
            && (city.owner != pid
                || (city.loyalty >= 90.0
                    && self.base.loyalty_emergency(g, cid).is_none()
                    && !self.base.barbarian_local_alarm_for_controller(g, pid, cid)))
    }

    /// Clone only the analysis world. No trial orders reach the actual game.
    fn governor_dividend_world(g: &Game, pid: usize, governor: &str, city: Option<u32>) -> Game {
        let mut probe = g.clone();
        let duration = g.governor_establishment_turns(g.rules.governors[governor].establish_turns);
        let state = probe.players[pid]
            .governor_roster
            .get_mut(governor)
            .unwrap();
        state.city = city;
        state.assigned_turn = g.turn.saturating_sub(duration);
        probe.players[pid].governors = probe.players[pid]
            .governor_roster
            .values()
            .filter_map(|state| state.city)
            .filter(|cid| probe.cities.get(cid).is_some_and(|city| city.owner == pid))
            .collect();
        probe
    }

    fn governor_dividend_reading(g: &Game, pid: usize) -> f64 {
        let _memo = g.query_memo();
        g.player_city_ids(pid)
            .into_iter()
            .map(|cid| {
                let y = g.city_yields(cid);
                y.science + 0.5 * y.culture
            })
            .sum()
    }

    fn magnus_production_reading(g: &Game, pid: usize) -> f64 {
        let _memo = g.query_memo();
        g.player_city_ids(pid)
            .into_iter()
            .map(|cid| {
                let has_pad = g.cities.get(&cid).is_some_and(|city| {
                    city.districts
                        .keys()
                        .any(|d| g.district_family(*d) == "spaceport")
                        || city.queue.iter().any(|item| {
                            matches!(item, Item::District { district, .. }
                                if g.district_family(*district) == "spaceport")
                        })
                });
                let weight = if has_pad { 1.5 } else { 1.0 };
                g.city_yields(cid).production * weight
            })
            .sum()
    }

    fn governor_dividend_destination(
        &self,
        g: &Game,
        pid: usize,
        governor: &str,
        plan: &StrategicPlan,
    ) -> Option<u32> {
        let state = g.players[pid].governor_roster.get(governor)?;
        let current = state.city?;
        let settle = g
            .governor_establishment_turns(g.rules.governors[governor].establish_turns)
            .max(1);
        let residence = g.standard_duration(20).max(settle);
        if state.disabled_until > g.turn
            || !self.governor_can_move_after(g, pid, governor, residence)
            || !self.governor_dividend_safe_city(g, pid, current, plan)
        {
            return None;
        }
        let horizon = g
            .turn_limit()
            .map(|limit| limit.saturating_sub(g.turn))
            .unwrap_or(g.standard_duration(40))
            .min(g.standard_duration(40));
        if horizon <= residence + settle {
            return None;
        }
        let old_city = &g.cities[&current];
        let magnus_cluster = governor == "magnus"
            && self.magnus_vertical_integration_seeks_cluster
            && (state.promotions.contains("vertical_integration")
                || state.promotions.contains("industrialist"));
        let magnus_settler_job = governor == "magnus"
            && !magnus_cluster
            && self.magnus_follows_settlers
            && state.promotions.contains("provision")
            && !state.promotions.contains("vertical_integration")
            && !state.promotions.contains("industrialist");
        // These advanced promotions carry benefits outside the reading below.
        if (governor == "pingala"
            && (state.promotions.contains("space_initiative")
                || state.promotions.contains("curator")
                || old_city
                    .districts
                    .keys()
                    .any(|d| g.district_family(*d) == "spaceport")))
            || (governor == "magnus" && !magnus_cluster && !magnus_settler_job)
        {
            return None;
        }
        let job = magnus_settler_job.then_some("settler");
        if let Some(job) = job {
            // Do not abandon an existing unit or district-production job.
            if old_city.queue.first().is_some_and(|item| {
                matches!(item,
                Item::Unit { unit } if unit == job)
                    || matches!(item, Item::District { .. })
            }) {
                return None;
            }
        }
        let reading = |board: &Game| {
            if magnus_cluster {
                Self::magnus_production_reading(board, pid)
            } else {
                Self::governor_dividend_reading(board, pid)
            }
        };
        let economic = governor == "pingala" || magnus_cluster;
        let baseline =
            economic.then(|| reading(&Self::governor_dividend_world(g, pid, governor, None)));
        let old_gain = baseline.map(|base| (reading(g) - base).max(0.0));
        let mut best: Option<(f64, u32)> = None;
        for cid in g.cities.keys().copied() {
            let city = &g.cities[&cid];
            if city.owner != pid
                || cid == current
                || g.players[pid]
                    .governor_roster
                    .values()
                    .any(|s| s.city == Some(cid))
                || !self.governor_dividend_safe_city(g, pid, cid, plan)
            {
                continue;
            }
            let score = if let Some(job) = job {
                let Some(item @ Item::Unit { unit }) = city.queue.first() else {
                    continue;
                };
                if unit != job {
                    continue;
                }
                let turns = g
                    .host_production_turns(cid, item)
                    .filter(|n| n.is_finite() && *n >= 0.0)
                    .unwrap_or_else(|| self.production_build_turns(g, pid, cid, item))
                    .ceil();
                // The bonus must be established before the committed unit finishes.
                if turns <= settle as f64 || turns > horizon as f64 {
                    continue;
                }
                1.0 / turns
            } else {
                let probe = Self::governor_dividend_world(g, pid, governor, Some(cid));
                let gain = reading(&probe) - baseline.unwrap();
                let old = old_gain.unwrap();
                let (min_edge, min_net) = if magnus_cluster {
                    (2.0, 10.0)
                } else {
                    (1.0, 5.0)
                };
                if gain <= old * 1.25 + min_edge {
                    continue;
                }
                let net = gain * (horizon - settle) as f64 - old * horizon as f64;
                if net <= min_net {
                    continue;
                }
                net
            };
            if best.is_none_or(|(value, old)| score > value || (score == value && cid < old)) {
                best = Some((score, cid));
            }
        }
        best.map(|(_, cid)| cid)
    }

    fn relocate_governors_for_dividends(&self, g: &mut Game, pid: usize, plan: &StrategicPlan) {
        let enabled = self.pingala_earns_the_launch
            || self.pingala_follows_research
            || self.magnus_follows_settlers
            || self.magnus_vertical_integration_seeks_cluster;
        if !enabled
            || self.base.minor
            || self.base.barb
            || !g.turn.is_multiple_of(g.standard_duration(16).max(1))
            || matches!(
                plan.strategy,
                GrandStrategy::Recovery | GrandStrategy::Conquest
            )
            || g.at_war_with_a_major(pid)
        {
            return;
        }
        for (governor, enabled) in [
            ("pingala", self.pingala_follows_research),
            (
                "magnus",
                self.magnus_follows_settlers || self.magnus_vertical_integration_seeks_cluster,
            ),
        ] {
            if !enabled {
                continue;
            }
            if let Some(city) = self.governor_dividend_destination(g, pid, governor, plan) {
                if g.apply(
                    pid,
                    &Action::ReassignGovernor {
                        governor: Name::new(governor),
                        city,
                    },
                )
                .is_ok()
                {
                    think!(self.journal(), Government, Decision,
                        "Moving {} to {}", governor, g.cities[&city].name;
                        "the governor-dividend gene found a safe, timely replacement job");
                    break; // One relocation per review; no empire-wide disruption.
                }
            }
        }
    }
}

#[path = "governor_dividends/pingala_launch.rs"]
mod pingala_launch;

#[cfg(test)]
mod tests;
