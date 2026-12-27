//! Opt-in gene `counterspies-guard-every-pad-and-hub`: extend home Counterspy
//! protection from `GrandStrategy::Science`'s single Spaceport to EVERY lane's
//! Spaceports (e.g., Domination/Adaptive/Diplomatic Space Race pivots like
//! Game 4 China `SiegeTheDay`) and to our highest-value home economic hub
//! (Industrial Zone / Commercial Hub / City Center) when spare idle spies are
//! available, never pulling an agent off an active rival space racer.
//!
//! Off by default (`counterspies_guard_every_pad_and_hub = false`) and gated
//! on `self.plays_planning_rules()` for exact frozen/legacy rival parity.

use super::*;

impl AdvancedAi {
    /// Score a Counterspy mission target district inside our own city `cid`:
    /// Spaceport first, then Industrial Zone / Commercial Hub / Diplomatic
    /// Quarter / City Center, weighted by how many adjacent districts of ours
    /// sit within Civ VI's 1-tile Counterspy protection ring.
    pub(super) fn counterspy_target_priority(
        g: &Game,
        pid: usize,
        cid: u32,
        target: Pos,
    ) -> (i32, usize, std::cmp::Reverse<Pos>) {
        let Some(city) = g.cities.get(&cid) else {
            return (0, 0, std::cmp::Reverse(target));
        };
        let target_family = city
            .districts
            .iter()
            .find_map(|(district, pos)| (*pos == target).then(|| g.district_family(*district)));
        let base_rank = match target_family.as_deref() {
            Some("spaceport") => 100,
            Some("industrial_zone") => 75,
            Some("commercial_hub") => 70,
            Some("diplomatic_quarter") => 65,
            Some("campus") => 55,
            Some("theater_square") => 50,
            None if target == city.pos => 60,
            _ => 30,
        };
        let adjacent_districts = city
            .districts
            .iter()
            .filter(|(_, pos)| g.wdist(**pos, target) <= 1)
            .count()
            + usize::from(g.wdist(city.pos, target) <= 1);
        let pad_covered = city
            .districts
            .iter()
            .any(|(d, pos)| g.district_family(*d) == "spaceport" && g.wdist(*pos, target) <= 1);
        let rank = if pad_covered && base_rank < 100 {
            90
        } else {
            base_rank
        };
        let _ = pid;
        (rank, adjacent_districts, std::cmp::Reverse(target))
    }

    /// Score a home city `cid` as a Counterspy hub posting (ignoring Spaceports,
    /// which always outrank economic hubs). Returns `0` when the city is too
    /// small or has no Industrial Zone / Commercial Hub worth defending.
    pub(super) fn home_economic_hub_score(g: &Game, cid: u32) -> i32 {
        let Some(city) = g.cities.get(&cid) else {
            return 0;
        };
        let has_iz = city
            .districts
            .keys()
            .any(|d| g.district_family(*d) == "industrial_zone");
        let has_hub = city
            .districts
            .keys()
            .any(|d| g.district_family(*d) == "commercial_hub");
        if !has_iz && !has_hub {
            return 0;
        }
        let yields = g.city_yields(cid);
        let mut score = (yields.production * 4.0 + yields.gold * 2.0) as i32;
        if has_iz {
            score += 45;
        }
        if has_hub {
            score += 35;
        }
        if city.is_capital {
            score += 25;
        }
        score += (city.districts.len() as i32) * 15;
        score
    }

    /// Whether `spy_id`, stationed at our own city `current_city`, should launch
    /// a home `counterspy` mission under `counterspies-guard-every-pad-and-hub`
    /// even outside `GrandStrategy::Science | Recovery`.
    pub(super) fn counterspy_guards_home_city(
        &self,
        g: &Game,
        pid: usize,
        spy_id: u32,
        current_city: Option<u32>,
        infiltrated_cities: &BTreeSet<u32>,
        racers: &BTreeSet<usize>,
    ) -> bool {
        if !self.counterspies_guard_every_pad_and_hub
            || !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
        {
            return false;
        }
        let Some(cid) = current_city else {
            return false;
        };
        let Some(city) = g.cities.get(&cid) else {
            return false;
        };
        if city.owner != pid {
            return false;
        }
        // Always guard a Spaceport city (any victory lane!) or an infiltrated
        // city of ours unless another Counterspy already covers that exact city.
        let other_counterspy_here = g.spies.values().any(|other| {
            other.id != spy_id
                && other.owner == pid
                && other.captured_by.is_none()
                && other.city == Some(cid)
                && other
                    .mission
                    .as_ref()
                    .is_some_and(|m| m.kind == "counterspy")
        });
        if other_counterspy_here {
            return false;
        }
        if Self::holds_a_spaceport(g, cid) || infiltrated_cities.contains(&cid) {
            return true;
        }
        // Only post an economic-hub Counterspy when no rival Space Racer lacks
        // an agent of ours, or when we already own at least two spies.
        let own_spies = g
            .spies
            .values()
            .filter(|s| s.owner == pid && s.captured_by.is_none())
            .count();
        let uncovered_racer = racers.iter().any(|racer| {
            !g.spies.values().any(|s| {
                s.owner == pid
                    && s.captured_by.is_none()
                    && s.city
                        .and_then(|c| g.cities.get(&c))
                        .is_some_and(|c| c.owner == *racer)
            })
        });
        if uncovered_racer && own_spies < 2 {
            return false;
        }
        let hub_score = Self::home_economic_hub_score(g, cid);
        if hub_score < 80 {
            return false;
        }
        // Only guard our top-scoring uncovered economic hub (at most one
        // economic-hub Counterspy unless we have 3+ spies).
        let existing_hub_guards = g
            .spies
            .values()
            .filter(|s| {
                s.id != spy_id
                    && s.owner == pid
                    && s.captured_by.is_none()
                    && s.mission.as_ref().is_some_and(|m| m.kind == "counterspy")
                    && s.city.is_some_and(|c| !Self::holds_a_spaceport(g, c))
            })
            .count();
        let max_hub_guards = if own_spies >= 3 { 2 } else { 1 };
        existing_hub_guards < max_hub_guards
    }

    /// Assign an idle Spy (never pulling one off an active rival space racer)
    /// to an uncovered Spaceport city (any lane!) or, if all Spaceports are
    /// guarded and we have a spare home Spy, to our highest-value Industrial
    /// Zone / Commercial Hub city. Exact no-op while the gene is off.
    pub(super) fn counterspy_home_guard_post(
        &self,
        g: &Game,
        pid: usize,
        racers: &BTreeSet<usize>,
    ) -> Option<(u32, u32)> {
        if !self.counterspies_guard_every_pad_and_hub
            || !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
        {
            return None;
        }
        let owner_of_post = |spy: &crate::game::Spy| {
            spy.city
                .and_then(|city| g.cities.get(&city))
                .map(|city| city.owner)
        };
        let idle_spies: Vec<u32> = g
            .spies
            .values()
            .filter(|spy| {
                spy.owner == pid
                    && spy.captured_by.is_none()
                    && spy.mission.is_none()
                    && spy.ready_turn <= g.turn
                    && !(self.spy_mission_patience && self.spy_orders_until.contains_key(&spy.id))
                    && owner_of_post(spy).is_none_or(|owner| !racers.contains(&owner))
            })
            .map(|spy| spy.id)
            .collect();
        if idle_spies.is_empty() {
            return None;
        }
        // Priority 1: EVERY uncovered Spaceport city on ANY victory lane.
        if g.victory_conditions.science {
            let uncovered_pad = g
                .player_city_ids(pid)
                .into_iter()
                .filter(|cid| {
                    Self::holds_a_spaceport(g, *cid) && !Self::spy_post_is_covered(g, pid, *cid)
                })
                .max_by_key(|cid| {
                    let city = &g.cities[cid];
                    let races = city
                        .queue
                        .first()
                        .is_some_and(|item| Self::space_race_item(g, item));
                    (races, city.pop, std::cmp::Reverse(*cid))
                });
            if let Some(post) = uncovered_pad {
                let spy_id = idle_spies.into_iter().min_by_key(|id| {
                    let spy = &g.spies[id];
                    (owner_of_post(spy) != Some(pid), *id)
                })?;
                return Some((spy_id, post));
            }
        }
        // Priority 2: Top uncovered Industrial Zone / Commercial Hub city,
        // using a Spy already at home or when we hold 2+ spies and no rival
        // space racer is uncovered.
        let own_spies = g
            .spies
            .values()
            .filter(|s| s.owner == pid && s.captured_by.is_none())
            .count();
        let uncovered_racer = racers.iter().any(|racer| {
            !g.spies.values().any(|s| {
                s.owner == pid
                    && s.captured_by.is_none()
                    && s.city
                        .and_then(|c| g.cities.get(&c))
                        .is_some_and(|c| c.owner == *racer)
            })
        });
        if uncovered_racer && own_spies < 2 {
            return None;
        }
        let existing_hub_guards = g
            .spies
            .values()
            .filter(|s| {
                s.owner == pid
                    && s.captured_by.is_none()
                    && s.city.is_some_and(|c| {
                        g.cities.get(&c).is_some_and(|city| city.owner == pid)
                            && !Self::holds_a_spaceport(g, c)
                    })
                    && s.mission.as_ref().is_some_and(|m| m.kind == "counterspy")
            })
            .count();
        let max_hub_guards = if own_spies >= 3 { 2 } else { 1 };
        if existing_hub_guards >= max_hub_guards {
            return None;
        }
        let hub = g
            .player_city_ids(pid)
            .into_iter()
            .filter(|cid| !Self::spy_post_is_covered(g, pid, *cid))
            .filter_map(|cid| {
                let score = Self::home_economic_hub_score(g, cid);
                (score >= 80).then_some((score, std::cmp::Reverse(cid), cid))
            })
            .max()
            .map(|(_, _, cid)| cid)?;
        let spy_id = idle_spies
            .into_iter()
            .filter(|id| own_spies >= 2 || owner_of_post(&g.spies[id]) == Some(pid))
            .min_by_key(|id| (owner_of_post(&g.spies[id]) != Some(pid), *id))?;
        Some((spy_id, hub))
    }
}

#[cfg(test)]
mod tests;
