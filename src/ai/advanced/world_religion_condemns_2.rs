//! `world-religion-condemns-the-faith-2`: coordinated World Congress option B
//! targeting on the leading rival religion, Favor-backed ballot sizing against
//! threatening faiths, and active peacetime heretic hunting across every lane.
//!
//! Version 1 (`world-religion-condemns-the-faith`) leased a Lua-side ballot on
//! the live host and allowed `condemn_step` to condemn adjacent condemned
//! spreaders at peace, but in native simulation `diplomacy.rs` still scored
//! every rival religion identically at `150.0` (scattering non-founder votes
//! while founders bid `320.0` for option A), non-Diplomacy assigned seats
//! skipped or cast only 1 free vote on `world_religion`, and `plan_heretic_hunt`
//! never ran or pursued condemned spreaders at peace on non-Domination lanes.
//!
//! Under version 2 (carrying version 1's peacetime condemnation and live bridge
//! lease):
//! 1. **Coordinated Option B targeting**: identifies the single highest-threat
//!    rival religion (`majors_following`, `our_cities_converted + our_leaning`,
//!    total converted cities) and concentrates non-founder Option B votes onto
//!    it with urgency-scaled scores (`360+`) that outbid option A (`320.0`),
//!    while lowering non-leading rival faiths (`40.0`) so counterfaiths are not
//!    split or weakened.
//! 2. **Threat-scaled Favor backing**: in native World Congress sessions,
//!    non-Diplomacy assigned lanes vote on `world_religion` instead of
//!    skipping it and commit 1–8 Favor-backed votes scaled to the leading
//!    faith's conversion progress (each peaceful condemnation repays +25
//!    Diplomatic Favor).
//! 3. **Universal peacetime heretic hunt & pursuit**: runs `plan_heretic_hunt`
//!    (including 2-turn home pursuit) on every lane whenever `world_religion`
//!    option B is active, condemning approaching spreaders at peace without
//!    breaking Open Borders, Rock Band stages, or incurring war grievances.
//!
//! Off: exact no-op.

use super::*;
use crate::game::Game;

/// Summary of the single most dangerous rival religion on the board.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LeadingFaithThreat {
    pub(crate) faith: String,
    pub(crate) founder: usize,
    pub(crate) majors_converted: usize,
    pub(crate) living_majors: usize,
    pub(crate) our_converted: usize,
    pub(crate) our_leaning: usize,
    pub(crate) total_cities: usize,
}

impl AdvancedAi {
    /// Identifies the single highest-threat rival religion on the board for
    /// coordinated `world_religion` option B voting. Returns `None` when the
    /// gene is off, Religious Victory is off, or no met rival has founded a
    /// distinct religion that our own table does not play for.
    pub(crate) fn leading_religious_threat_faith(
        &self,
        g: &Game,
        pid: usize,
    ) -> Option<LeadingFaithThreat> {
        if !self.world_religion_condemns_the_faith_2 || !g.victory_conditions.religious {
            return None;
        }
        let own_faith = g.players.get(pid).and_then(|p| p.religion.as_deref());
        let our_city_ids = g.player_city_ids(pid);
        let mut best: Option<LeadingFaithThreat> = None;

        for player in &g.players {
            let founder = player.id;
            if founder == pid || !player.alive || !player.is_major() {
                continue;
            }
            if !g.has_met(pid, founder) {
                continue;
            }
            let Some(faith) = player.religion.as_deref() else {
                continue;
            };
            if own_faith == Some(faith) || self.is_our_tables_faith(g, founder) {
                continue;
            }
            let (majors_converted, living_majors) = self.religious_conversion_tally(g, founder);
            let our_converted = our_city_ids
                .iter()
                .filter_map(|cid| g.cities.get(cid))
                .filter(|city| g.city_religion(city) == Some(faith))
                .count();
            let our_leaning = Self::our_cities_on_the_faith(g, pid, faith);
            let total_cities = g
                .cities
                .values()
                .filter(|city| g.city_religion(city) == Some(faith))
                .count();
            let cand = LeadingFaithThreat {
                faith: faith.to_string(),
                founder,
                majors_converted,
                living_majors,
                our_converted,
                our_leaning,
                total_cities,
            };
            let better = best.as_ref().is_none_or(|cur| {
                let c_key = (
                    cand.majors_converted,
                    cand.our_converted,
                    cand.our_leaning,
                    cand.total_cities,
                    std::cmp::Reverse(cand.faith.as_str()),
                );
                let b_key = (
                    cur.majors_converted,
                    cur.our_converted,
                    cur.our_leaning,
                    cur.total_cities,
                    std::cmp::Reverse(cur.faith.as_str()),
                );
                c_key > b_key
            });
            if better {
                best = Some(cand);
            }
        }
        best
    }

    /// Coordinated `world_religion` resolution score under
    /// `world-religion-condemns-the-faith-2`. Returns `None` while the gene is
    /// off (or when an earlier rival bloc has already locked an unbeatable lead
    /// outside match point, so late 1-vote seats do not forfeit +1 Diplomatic
    /// Victory Point on a lost ballot).
    pub(super) fn world_religion_v2_choice_score(
        &self,
        g: &Game,
        pid: usize,
        resolution: &CongressResolution,
        strategy: GrandStrategy,
        outcome: &str,
        target: &str,
    ) -> Option<f64> {
        if !self.world_religion_condemns_the_faith_2 || !g.victory_conditions.religious {
            return None;
        }
        let mine = g.players[pid].religion.as_deref() == Some(target);
        let leading = self.leading_religious_threat_faith(g, pid);
        let is_religion_lane = self.active_victory_target(g) == Some(VictoryTarget::Religion)
            || strategy == GrandStrategy::Religion;
        if is_religion_lane {
            return None;
        }
        let is_diplo = strategy == GrandStrategy::Diplomacy
            || self.victory_target == Some(VictoryTarget::Diplomacy);
        let threat = leading.as_ref()?;
        let at_match_point = threat.majors_converted + 1 >= threat.living_majors.max(2);
        if !is_diplo && !at_match_point {
            // Non-Diplomacy seats outside match point keep v1's exact
            // Congress ballot so they never split from table consensus or
            // forfeit +1 Diplomatic Victory Point.
            return None;
        }
        if !at_match_point {
            let target_choice = format!("B:{}", threat.faith);
            let mut tally: std::collections::BTreeMap<&str, u32> =
                std::collections::BTreeMap::new();
            for (cast, votes) in resolution.ballots.values() {
                *tally.entry(cast.as_str()).or_insert(0) += *votes;
            }
            let on_target = tally.get(target_choice.as_str()).copied().unwrap_or(0);
            let best_other = tally
                .iter()
                .filter(|(cast, _)| **cast != target_choice.as_str())
                .map(|(_, votes)| *votes)
                .max()
                .unwrap_or(0);
            let our_votes = self
                .world_religion_v2_vote_count(g, pid, strategy, &target_choice)
                .unwrap_or(1);
            if best_other > on_target.saturating_add(our_votes) {
                return None;
            }
        }
        if outcome == "A" && mine {
            // A non-Religion founder still prefers Option A for its own faith
            // unless a bigger rival threat outbids it below.
            return Some(320.0);
        }
        if outcome == "B" && !mine {
            if let Some(threat) = leading.as_ref().filter(|t| t.faith == target) {
                let own_majors = g.players[pid]
                    .religion
                    .as_deref()
                    .map(|_| self.religious_conversion_tally(g, pid).0)
                    .unwrap_or(0);
                let at_match_point = threat.majors_converted + 1 >= threat.living_majors.max(2);
                let real_threat = at_match_point
                    || threat.majors_converted >= 2
                    || threat.our_leaning >= 1
                    || (g.players[pid].religion.is_none() && threat.majors_converted >= 1);
                let outbids_own_faith = !is_religion_lane
                    && (g.players[pid].religion.is_none()
                        || at_match_point
                        || threat.our_leaning >= 1
                        || threat.majors_converted > own_majors);
                if real_threat && outbids_own_faith {
                    let diplo_bonus = if strategy == GrandStrategy::Diplomacy {
                        80.0
                    } else {
                        0.0
                    };
                    let match_point_bonus = if at_match_point { 140.0 } else { 0.0 };
                    return Some(
                        360.0
                            + 75.0 * threat.majors_converted as f64
                            + 45.0 * threat.our_converted as f64
                            + 25.0 * threat.our_leaning as f64
                            + diplo_bonus
                            + match_point_bonus,
                    );
                }
                return Some(180.0);
            }
            // Keep secondary / competing rival faiths below the leading threat
            // so non-founders coalesce onto one ballot and preserve counterfaiths.
            return Some(40.0);
        }
        Some(0.0)
    }

    /// Favor-backed vote count for a `world_religion` option B ballot against
    /// the leading threatening rival religion in native World Congress.
    /// Returns `None` when the gene is off or the ballot is not option B on a
    /// threatening leading faith.
    pub(super) fn world_religion_v2_vote_count(
        &self,
        g: &Game,
        pid: usize,
        strategy: GrandStrategy,
        choice: &str,
    ) -> Option<u32> {
        if !self.world_religion_condemns_the_faith_2 || !g.victory_conditions.religious {
            return None;
        }
        let (outcome, target) = Game::congress_choice_parts(choice);
        if outcome != "B" {
            return None;
        }
        let threat = self.leading_religious_threat_faith(g, pid)?;
        if threat.faith != target {
            return None;
        }
        if self.active_victory_target(g) == Some(VictoryTarget::Religion)
            || strategy == GrandStrategy::Religion
        {
            return None;
        }
        let affordable = g.congress_affordable_votes(pid).max(1);
        if strategy == GrandStrategy::Diplomacy
            || self.victory_target == Some(VictoryTarget::Diplomacy)
        {
            return Some(affordable);
        }
        let at_match_point = threat.majors_converted + 1 >= threat.living_majors.max(2);
        if !at_match_point {
            return None;
        }
        Some(4_u32.min(affordable).max(1))
    }

    /// Whether a non-Diplomacy native seat should override `free_vote` to cast
    /// a Favor-backed match-point `world_religion` option B ballot.
    pub(super) fn world_religion_v2_native_override(
        &self,
        g: &Game,
        pid: usize,
        strategy: GrandStrategy,
    ) -> bool {
        if !self.world_religion_condemns_the_faith_2
            || !g.victory_conditions.religious
            || !g.host_observed.is_empty()
            || self.active_victory_target(g) == Some(VictoryTarget::Religion)
            || strategy == GrandStrategy::Religion
        {
            return false;
        }
        if strategy == GrandStrategy::Diplomacy
            || self.victory_target == Some(VictoryTarget::Diplomacy)
        {
            return true;
        }
        self.leading_religious_threat_faith(g, pid)
            .is_some_and(|t| t.majors_converted + 1 >= t.living_majors.max(2))
    }

    /// Whether `world-religion-condemns-the-faith-2` permits peaceful home
    /// pursuit of a spreader whose religion is actively condemned by World
    /// Congress option B (on Diplomatic seats farming +25 Favor/kill or when
    /// the faith is at match point, inside our borders or within 4 tiles of
    /// our cities).
    pub(crate) fn world_religion_v2_pursues(
        &self,
        g: &Game,
        pid: usize,
        unit: &crate::game::Unit,
    ) -> bool {
        if !self.world_religion_condemns_the_faith_2 || !self.world_religion_condemns(g, unit) {
            return false;
        }
        let is_diplo = self.active_victory_target(g) == Some(VictoryTarget::Diplomacy);
        let at_mp = self
            .leading_religious_threat_faith(g, pid)
            .is_some_and(|t| {
                t.majors_converted + 1 >= t.living_majors.max(2)
                    && unit.religion.as_deref() == Some(t.faith.as_str())
            });
        if !is_diplo && !at_mp {
            return false;
        }
        let in_borders = g.map.get(unit.pos).is_some_and(|tile| {
            tile.owner_city
                .and_then(|cid| g.cities.get(&cid))
                .is_some_and(|city| city.owner == pid)
        });
        in_borders
            || g.player_city_ids(pid)
                .into_iter()
                .any(|cid| g.wdist(g.cities[&cid].pos, unit.pos) <= 4)
    }
}

#[cfg(test)]
mod tests;
