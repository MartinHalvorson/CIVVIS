//! `prophet-race-holds-the-queue`: a Religion-target seat protects its first
//! Holy Site and Holy Site Prayers from opening distractions while the Great
//! Prophet race is open.
//!
//! **Why (live T12 Online runs, 2026-12-13..14).**
//! - `civvis-t12-20261214T011135Z` (King Georgia, Religious): finished
//!   Astrology at t10 and started its Holy Site at t12. At t14 the barbarian
//!   opening preempt paused the already-invested Holy Site for a Slinger
//!   (costing a full turn). At t19, with 1 of 4 religions founded and Tbilisi
//!   at 15 of 30 Prophet points, `religion-seat-third-city-first` displaced
//!   `holy_site_prayers` for a third Settler because `second_city_slot_guard`
//!   only fires at 1 slot left (`3/4` founded). Rivals jumped from `1/4` to
//!   `3/4` on t20 and took the last Prophet on t21 while Tbilisi stood at
//!   29/30 points — missing by a single turn.
//! - `civvis-t12-20261214T012549Z` (Prince Khmer, Religious): finished
//!   Astrology at t11. Because a barbarian camp 4 tiles off set
//!   `plan.threatened_city == Some(capital)`, `religion-seat-founds-first`
//!   passed over Angkor Thom from t12 through t19; `capital-settler-after-completion`
//!   trained a 5-turn Settler (t12-t16) and `monument-first` trained a
//!   Monument (t18-t19, with 2 of 4 religions already gone). The Holy Site
//!   started at t20 (9 turns after Astrology) and all four religions were gone
//!   at t26.
//! - `civvis-t12-20261213T094432Z` (Deity Matthias, Religious): finished the
//!   Holy Site at t21, had 2 of 4 religions founded at t25, and then
//!   `religion-seat-third-city-first` displaced Prayers for a 7-turn Settler
//!   (t29-t35), delaying founding to t37 (one turn before the last slot closed
//!   at t38).
//!
//! **What the gene does.** While the seat aims at Religion, has not founded,
//! holds no pending Prophet, is not Arabia, and the Prophet race is still open:
//! 1. `second_city_slot_guard` triggers as soon as at least one religion is
//!    founded or pending (`claimed >= 1`), instead of waiting for one slot
//!    left, so a Settler never displaces the Holy Site or Prayers once rivals
//!    are actively claiming Prophets.
//! 2. `religion-seat-third-city-first` passes over any city actively building
//!    a Holy Site, and once `claimed >= 1` passes over any city holding a
//!    completed Holy Site or running Prayers while unfounded.
//! 3. After the ordinary production writers (and before the Walls, Prayers-guard
//!    and emergency defence handoffs):
//!    - If no completed Holy Site stands yet, the highest-production eligible
//!      city that can place (or resume a paused) Holy Site takes it ahead of
//!      non-defensive work (Monument, Granary, Builder, Scout, Trader, empty
//!      queue, or a Settler once `claimed >= 1` or a Holy Site foundation is
//!      already paused) — even when a distant barbarian camp marks
//!      `plan.threatened_city`. A freshly attacked or damaged city, Walls, an
//!      item finishing this turn (outside a paused Holy Site reclaiming from a
//!      peacetime barbarian defender), or a military unit needed for war or an
//!      undefended city still keeps its queue; an already-invested Holy Site
//!      foundation resumes ahead of a peacetime barbarian defender when at
//!      least one home defender stands.
//!    - Once a completed Holy Site stands and `claimed >= 1`, the
//!      highest-production city able to run `holy_site_prayers` keeps Prayers
//!      at its head ahead of Settlers, Shrines, and routine work, while
//!      keeping the same defence, Walls, repair, and finishing-this-turn
//!      protections.
//!
//! Exact no-op with the gene off, for another victory target, for Arabia, once
//! founded, with a Prophet in hand, or once the Prophet race closes.

use super::*;

/// A city attacked this recently keeps its queue for defence.
const PROPHET_RACE_ATTACK_MEMORY: u32 = 4;

impl AdvancedAi {
    /// Whether `prophet-race-holds-the-queue` is active for `pid` on this turn.
    pub(super) fn prophet_race_holds_the_queue_active(&self, g: &Game, pid: usize) -> bool {
        if !self.prophet_race_holds_the_queue
            || self.base.minor
            || self.base.barb
            || self.active_victory_target(g) != Some(VictoryTarget::Religion)
        {
            return false;
        }
        let player = &g.players[pid];
        player.religion.is_none()
            && !player.prophet_pending
            && player.civ != "Arabia"
            && !Self::prophet_class_exhausted(g, pid)
            && self.prophet_race_open_for(g, pid)
    }

    /// Religions already founded plus Great Prophets currently held by any major.
    pub(super) fn prophet_race_claimed_slots(g: &Game) -> usize {
        g.religions_founded()
            + g.players
                .iter()
                .filter(|candidate| candidate.prophet_pending)
                .count()
    }

    fn prophet_race_is_holy_site(g: &Game, item: &Item) -> bool {
        matches!(item, Item::District { district, .. } if g.district_family(*district) == "holy_site")
    }

    fn prophet_race_is_prayers(item: &Item) -> bool {
        matches!(item, Item::Project { project } if *project == "holy_site_prayers")
    }

    fn prophet_race_city_under_direct_attack(g: &Game, cid: u32) -> bool {
        let city = &g.cities[&cid];
        city.hp < CITY_MAX_HP
            || (city.last_attacked > 0
                && g.turn.saturating_sub(city.last_attacked) <= PROPHET_RACE_ATTACK_MEMORY)
    }

    fn prophet_race_head_finishes_this_turn(g: &Game, pid: usize, cid: u32, head: &Item) -> bool {
        g.item_cost_for_city(pid, cid, head) - g.item_invested_production(cid, head)
            <= g.city_yields(cid).production
    }

    fn prophet_race_is_walls(g: &Game, item: &Item) -> bool {
        matches!(item, Item::Building { building }
        if building.as_str() == "walls"
            || g.rules.buildings.get(building).is_some_and(|spec| {
                spec.outer_defense > 0 || spec.replaces.as_deref() == Some("walls")
            }))
    }

    /// Whether `cid`'s current queue head must keep its place ahead of our
    /// Prophet race claim.
    fn prophet_race_head_keeps(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        has_paused_holy_site: bool,
        for_prayers: bool,
    ) -> bool {
        let city = &g.cities[&cid];
        let Some(head) = city.queue.first() else {
            return false;
        };
        if Self::prophet_race_is_holy_site(g, head)
            || Self::prophet_race_is_prayers(head)
            || Self::prophet_race_is_walls(g, head)
            || matches!(head, Item::Repair { .. })
        {
            return true;
        }
        let claimed = Self::prophet_race_claimed_slots(g);
        match head {
            Item::Unit { unit } | Item::Formation { unit, .. }
                if g.rules
                    .units
                    .get(unit)
                    .is_some_and(|spec| spec.class == "military") =>
            {
                if self.hint_city_in_reach_of_war(g, pid, cid) {
                    return true;
                }
                let defenders = self
                    .base
                    .barbarian_local_defenders_for_controller(g, pid, cid);
                if defenders == 0 {
                    return true;
                }
                // An already-invested Holy Site foundation resumes ahead of a
                // peacetime barbarian defender once at least one home defender
                // stands (even if the defender carries saved production).
                if has_paused_holy_site && !for_prayers {
                    return false;
                }
                Self::prophet_race_head_finishes_this_turn(g, pid, cid, head)
                    || (self.base.barbarian_defense_item(g, pid, cid).is_some() && defenders < 2)
            }
            _ if Self::prophet_race_head_finishes_this_turn(g, pid, cid, head) => true,
            Item::Unit { unit } if *unit == "settler" => {
                // Before any rival has claimed a Prophet, let Settlers finish
                // unless a Holy Site foundation is already paused on the board.
                claimed == 0 && !has_paused_holy_site
            }
            _ => false,
        }
    }

    /// Pick the Prophet-race item to place at a city's head, if any:
    /// Stage 1 places or resumes the first Holy Site; Stage 2 keeps
    /// `holy_site_prayers` running in the fastest completed Holy Site city
    /// once at least one rival has claimed a Prophet.
    pub(super) fn prophet_race_hold_pick(
        &self,
        g: &Game,
        pid: usize,
        _plan: &StrategicPlan,
    ) -> Option<(u32, Item, &'static str)> {
        if !self.prophet_race_holds_the_queue_active(g, pid) {
            return None;
        }
        let family = crate::name!("holy_site");
        let city_ids = g.player_city_ids(pid);
        let has_completed_holy_site = city_ids
            .iter()
            .any(|cid| g.city_has_district_family(&g.cities[cid], family));

        if !has_completed_holy_site {
            // If any city is already actively building a Holy Site at the head,
            // nothing to override.
            if city_ids.iter().any(|cid| {
                g.cities[cid]
                    .queue
                    .first()
                    .is_some_and(|item| Self::prophet_race_is_holy_site(g, item))
            }) {
                return None;
            }
            let paused: BTreeSet<Pos> = city_ids
                .iter()
                .flat_map(|cid| &g.cities[cid].owned_tiles)
                .filter(|pos| {
                    g.map
                        .get(**pos)
                        .and_then(|tile| tile.district_foundation.as_ref())
                        .is_some_and(|foundation| g.district_family(foundation.district) == family)
                })
                .copied()
                .collect();
            let has_paused = !paused.is_empty();
            let mut best: Option<(f64, f64, u32, Item)> = None;
            for &cid in &city_ids {
                if Self::prophet_race_city_under_direct_attack(g, cid)
                    || self.prophet_race_head_keeps(g, pid, cid, has_paused, false)
                {
                    continue;
                }
                let production = g.city_yields(cid).production;
                for item in g.producible_items(pid, cid) {
                    let Item::District { district, pos } = &item else {
                        continue;
                    };
                    if g.district_family(*district) != family {
                        continue;
                    }
                    if has_paused && !paused.contains(pos) {
                        continue;
                    }
                    let faith = g.district_site_yields(*district, *pos).faith;
                    let better = best.as_ref().is_none_or(|(p, f, c, _)| {
                        production
                            .total_cmp(p)
                            .then(faith.total_cmp(f))
                            .then(c.cmp(&cid))
                            .is_gt()
                    });
                    if better {
                        best = Some((production, faith, cid, item));
                    }
                }
            }
            return best.map(|(_, _, cid, item)| {
                (
                    cid,
                    item,
                    if has_paused {
                        "resumes its Holy Site"
                    } else {
                        "starts its Holy Site"
                    },
                )
            });
        }

        // Stage 2: at least one completed Holy Site stands and at least one
        // rival has claimed or holds a Great Prophet. Keep Prayers at the head
        // of the fastest eligible Holy Site city until the Prophet arrives.
        if Self::prophet_race_claimed_slots(g) == 0 {
            return None;
        }
        if city_ids.iter().any(|cid| {
            g.cities[cid]
                .queue
                .first()
                .is_some_and(Self::prophet_race_is_prayers)
        }) {
            return None;
        }
        let prayers = Item::Project {
            project: crate::name!("holy_site_prayers"),
        };
        let best = city_ids
            .into_iter()
            .filter(|&cid| {
                g.city_has_district_family(&g.cities[&cid], family)
                    && g.can_produce(pid, cid, &prayers)
                    && !Self::prophet_race_city_under_direct_attack(g, cid)
                    && !self.prophet_race_head_keeps(g, pid, cid, false, true)
            })
            .max_by(|left, right| {
                g.city_yields(*left)
                    .production
                    .total_cmp(&g.city_yields(*right).production)
                    .then_with(|| right.cmp(left))
            })?;
        Some((best, prayers, "keeps Prayers for the Prophet"))
    }

    /// See the module. Exact no-op with the gene off or outside an open
    /// Religion-lane Prophet race.
    pub(super) fn claim_prophet_race_holds_the_queue(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) {
        let Some((cid, item, verb)) = self.prophet_race_hold_pick(g, pid, plan) else {
            return;
        };
        let displaced = g.cities[&cid].queue.first().cloned();
        let name = g.cities[&cid].name.clone();
        if g.apply(
            pid,
            &Action::Produce {
                city: cid,
                item: item.clone(),
            },
        )
        .is_ok()
        {
            think!(self.journal(), Faith, Decision,
            "{name} {verb}";
            "prophet-race-holds-the-queue: {} of {} religions claimed, ahead of {}",
            Self::prophet_race_claimed_slots(g),
            g.max_religions(),
            displaced.map_or_else(
                || "an idle queue".to_string(),
                |head| format!("{} (it keeps its progress)", Self::plain_item(&head))
            ));
        }
    }
}

#[cfg(test)]
mod tests;
