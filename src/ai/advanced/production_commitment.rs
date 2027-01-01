//! Finish useful interrupted work after urgent reservations, before new bids.
use super::*;
use crate::shared_sort::SharedSort;

impl AdvancedAi {
    pub(super) fn reconcile_production_commitments(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) {
        if !self.victory_planning {
            return;
        }
        for cid in g.player_city_ids(pid) {
            if self.replace_unbuildable_city_production(g, pid, cid, plan) {
                continue;
            }
            if let Some(item) = self.stopped_ship_pad_repair(g, pid, cid) {
                if g.apply(pid, &Action::Produce { city: cid, item }).is_ok() {
                    think!(self.journal(), Cities, Decision,
                        "{} repairs its Spaceport", g.cities[&cid].name;
                        "the expedition is stopped and the one-turn training building has no work invested");
                    continue;
                }
            }
            // Most cities have no paused work. Avoid a menu/scoring pass there.
            if !g.cities[&cid].queue.is_empty()
                || !g.cities[&cid]
                    .production_progress
                    .values()
                    .any(|p| *p > 0.0)
            {
                continue;
            }
            let counts = self.counts(g, pid);
            self.resume_city_production(g, pid, cid, plan, &counts);
        }
    }

    /// Stirling on turn 157 had a stopped expedition and a one-turn repair.
    /// The planner filled the idle city with Barracks. Repair-first deferred
    /// to a one-turn finish, then the governor swapped the Barracks for a Spy.
    /// A new training building has no investment to protect in that tie.
    fn stopped_ship_pad_repair(&self, g: &Game, pid: usize, cid: u32) -> Option<Item> {
        let city = &g.cities[&cid];
        let [head @ Item::Building { building }] = city.queue.as_slice() else {
            return None;
        };
        if !(g.building_is_family(*building, crate::name!("barracks"))
            || g.building_is_family(*building, crate::name!("stable")))
            || g.host_production_turns(cid, head) != Some(1.0)
            || g.item_invested_production(cid, head) != 0.0
            || g.host_saved_work
                .get(&cid)
                .is_some_and(|bank| bank.contains_key(&Game::item_progress_key(head)))
        {
            return None;
        }
        self.urgent_spaceport_repair(g, pid, cid)
    }

    /// The host offers a safe, one-turn repair while our expedition is stopped.
    /// Each caller decides which work, if any, can wait for it.
    pub(super) fn urgent_spaceport_repair(&self, g: &Game, pid: usize, cid: u32) -> Option<Item> {
        let stats = g.observed_public_empire_stats.get(&pid)?;
        let distance = stats.science_victory_points?;
        if stats.science_victory_points_per_turn? != 0.0
            || !(distance > 0.0 && distance < stats.science_victory_points_needed?)
            || !g.players[pid]
                .science_projects
                .contains("exoplanet_expedition")
        {
            return None;
        }
        let city = &g.cities[&cid];
        let district = crate::name!("spaceport");
        let pos = *city.districts.get(district)?;
        let offer = Item::District { district, pos };
        if g.host_production_turns(cid, &offer) != Some(1.0)
            || g.blocked_production
                .get(&cid)
                .is_some_and(|b| b.contains(&Game::production_block_key(&offer)))
        {
            return None;
        }
        let repair = self.pillaged_repair_item(g, pid, cid)?;
        (repair
            == Item::Repair {
                repair: crate::name!("district"),
                pos,
            }
            && self.science_endgame_vital_repair(g, pid, cid, &repair)
            && !Self::imminent_city_attack(g, pid, cid, &g.player_vision_frame(pid)))
        .then_some(repair)
    }

    pub(super) fn production_commitment_is_legal(
        g: &Game,
        pid: usize,
        cid: u32,
        current: &Item,
    ) -> bool {
        // A live queue may have paid its strategic resource at construction
        // start. The local new-start gate cannot invalidate the host's positive
        // continuation answer just because the remaining stockpile is lower.
        // Explicit refusals still win over a menu from the same snapshot.
        let key = Game::production_block_key(current);
        let host_confirms = g.cities[&cid].queue.first() == Some(current)
            && g.host_buildable
                .get(&cid)
                .is_some_and(|menu| menu.contains_key(&key))
            && !g
                .blocked_production
                .get(&cid)
                .is_some_and(|blocked| blocked.contains(&key));
        host_confirms
            || g.can_produce(pid, cid, current)
            || g.can_continue_live_paid_unit(pid, cid, current)
    }

    fn replace_unbuildable_city_production(
        &self,
        g: &mut Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
    ) -> bool {
        let Some(current) = g.cities[&cid].queue.first().cloned() else {
            return false;
        };
        if Self::production_commitment_is_legal(g, pid, cid, &current) {
            return false;
        }
        let counts = self.counts_without_city_queue(g, pid, cid);
        let mut candidates = {
            let _memo = g.query_memo();
            g.producible_items(pid, cid)
                .into_iter()
                .filter_map(|item| {
                    if let Item::Project { project } = &item {
                        if !g.rules.projects[project].repeatable
                            && g.cities.values().any(|other| {
                                other.owner == pid
                                    && other.id != cid
                                    && other.queue.first() == Some(&item)
                            })
                        {
                            return None;
                        }
                    }
                    let value = self.production_value(g, pid, cid, &item, plan, &counts);
                    (value.is_finite() && value > -1_000.0)
                        .then(|| (value, format!("{item:?}"), item))
                })
                .collect::<Vec<_>>()
        };
        candidates.sort_by_shared(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        for (_, _, item) in candidates {
            if g.apply(
                pid,
                &Action::Produce {
                    city: cid,
                    item: item.clone(),
                },
            )
            .is_ok()
            {
                if self.journal().wants(crate::reasoning::Level::Decision) {
                    let city_name = g.cities[&cid].name.clone();
                    think!(self.journal(), Economy, Decision,
                        "{} replaces unavailable {} with {}", city_name,
                        Self::plain_item(&current), Self::plain_item(&item);
                        "the current build is no longer legal; a completion commitment cannot keep an impossible queue");
                }
                return true;
            }
        }
        // Preserve the authoritative queue if there is no accepted alternative.
        false
    }

    pub(super) fn resume_city_production(
        &self,
        g: &mut Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
        counts: &EmpireCounts,
    ) -> bool {
        let city = &g.cities[&cid];
        if !self.victory_planning
            || !city.queue.is_empty()
            || !city.production_progress.values().any(|p| *p > 0.0)
            || plan.strategy == GrandStrategy::Recovery
            || plan.threatened_city == Some(cid)
            || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4)
            || self.live_war_economy_requires_recovery(g, pid, counts)
            || self.base.barbarian_local_alarm_for_controller(g, pid, cid)
        {
            return false;
        }
        let mut candidates = {
            let _memo = g.query_memo();
            g.producible_items(pid, cid)
                .into_iter()
                .filter_map(|item| {
                    let invested = g.item_invested_production(cid, &item);
                    if !invested.is_finite() || invested <= 0.0 {
                        return None;
                    }
                    if let Item::Project { project } = &item {
                        // A repeatable filler is not a finite commitment; do
                        // not resume it ahead of missing infrastructure.
                        if g.rules.projects[project].repeatable
                            || g.cities.values().any(|other| {
                                other.owner == pid
                                    && other.id != cid
                                    && other.queue.first() == Some(&item)
                            })
                        {
                            return None;
                        }
                    }
                    let turns = self.production_build_turns(g, pid, cid, &item);
                    if matches!(&item, Item::Unit { unit } if unit == "settler")
                        && Self::settler_queue_loyalty_risk(g, cid, turns).is_some()
                    {
                        return None;
                    }
                    let score = self.production_value(g, pid, cid, &item, plan, counts);
                    if !score.is_finite() || score <= 0.0 || !turns.is_finite() {
                        return None;
                    }
                    Some((
                        matches!(&item, Item::Wonder { .. }),
                        turns,
                        score,
                        format!("{item:?}"),
                        item,
                    ))
                })
                .collect::<Vec<_>>()
        };
        // Wonders are contested; otherwise realize the nearest useful payoff.
        // Stable tie-breaking makes menu order irrelevant on every platform.
        candidates.sort_by_shared(|a, b| {
            b.0.cmp(&a.0)
                .then_with(|| a.1.total_cmp(&b.1))
                .then_with(|| b.2.total_cmp(&a.2))
                .then_with(|| a.3.cmp(&b.3))
        });
        for (_, turns, _, _, item) in candidates {
            if g.apply(
                pid,
                &Action::Produce {
                    city: cid,
                    item: item.clone(),
                },
            )
            .is_err()
            {
                continue;
            }
            if self.journal().wants(crate::reasoning::Level::Decision) {
                let city_name = g.cities[&cid].name.clone();
                think!(self.journal(), Economy, Decision,
                    "{} resumes {}", city_name, Self::plain_item(&item);
                    "saved work remains useful and legal; about {turns:.1} production turns remain after urgent reservations");
            }
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests;
