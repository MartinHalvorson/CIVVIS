//! `orszaghaz-doubles-the-favor`: claims the Országház wonder in our fastest
//! unthreatened river city across every planning lane once the empire holds at
//! least two City-State Suzerainties and Diplomatic Victory is enabled.
//!
//! **Why.** Országház (`suzerain_diplomatic_favor_pct = 100`) doubles every
//! City-State Suzerainty's Diplomatic Favor per turn (`+1 -> +2` per
//! Suzerain). With 2 to 5 Suzerainties that is `+2` to `+5` permanent Favor
//! per turn for the rest of the game. Under `lane-delegates-production-2`,
//! routine queues belong to the baseline governor and non-Diplomacy lanes never
//! price `suzerain_diplomatic_favor_pct` at all, so Országház goes unbuilt even
//! when our seat holds four Suzerainties.
//!
//! **What the gene does.** When enabled on a planning controller with
//! Diplomatic Victory on, outside `GrandStrategy::Recovery`, and at peace with
//! all living majors (or behind an unthreatened non-front city outside war
//! holds — guarded identically to `claim_diplo_competition`):
//! - If our seat holds at least [`ORSZAGHAZ_MIN_SUZERAINS`] living City-State
//!   Suzerainties and no city of ours already queues `orszaghaz`, the
//!   unthreatened, unstruck city that legally finishes `orszaghaz` soonest
//!   within [`ORSZAGHAZ_MAX_TURNS`] (and within [`ORSZAGHAZ_REMAINING_SHARE`]
//!   of remaining turns) claims it, yielding to every held queue item.
//! - Also prices `suzerain_diplomatic_favor_pct` in `strategic_wonder_value`
//!   for non-Diplomacy lanes so routine rescoring agrees with the claim once
//!   started.
//!
//! Strictly off by default; legacy and frozen rival controllers are unchanged.

use super::*;

pub(super) const ORSZAGHAZ: &str = "orszaghaz";

/// Fewest living City-State Suzerainties required before claiming Országház.
/// Two Suzerainties already yield +2 permanent Diplomatic Favor/turn.
pub(super) const ORSZAGHAZ_MIN_SUZERAINS: usize = 2;

/// Fewest cities an empire must hold before dedicating a queue to Országház.
const ORSZAGHAZ_MIN_CITIES: usize = 3;

/// Maximum build time in turns at the claiming city's Production.
const ORSZAGHAZ_MAX_TURNS: f64 = 18.0;

/// Maximum share of remaining turns before the turn limit.
const ORSZAGHAZ_REMAINING_SHARE: f64 = 0.55;

impl AdvancedAi {
    pub(super) fn orszaghaz_claim_active(&self, g: &Game, plan: &StrategicPlan) -> bool {
        self.orszaghaz_doubles_the_favor
            && self.plays_planning_rules()
            && g.victory_conditions.diplomatic
            && plan.strategy != GrandStrategy::Recovery
    }

    /// Number of living City-States whose current Suzerain is `pid`.
    pub(super) fn active_suzerainty_count(g: &Game, pid: usize) -> usize {
        g.players
            .iter()
            .filter(|minor| {
                minor.is_city_state() && minor.alive && g.suzerain_of(minor.id) == Some(pid)
            })
            .count()
    }

    /// Claim `orszaghaz` in our fastest unthreatened river city when the empire
    /// holds at least [`ORSZAGHAZ_MIN_SUZERAINS`] City-State Suzerainties.
    pub(super) fn claim_orszaghaz(&self, g: &mut Game, pid: usize, plan: &StrategicPlan) {
        if !self.orszaghaz_claim_active(g, plan) {
            return;
        }
        let suzerains = Self::active_suzerainty_count(g, pid);
        if suzerains < ORSZAGHAZ_MIN_SUZERAINS {
            return;
        }
        let city_ids = g.player_city_ids(pid);
        if city_ids.len() < ORSZAGHAZ_MIN_CITIES {
            return;
        }
        if g.host_unavailable_wonders
            .contains(&crate::name!("orszaghaz"))
        {
            return;
        }
        if city_ids.iter().any(|cid| {
            g.cities[cid].queue.first().is_some_and(
                |head| matches!(head, Item::Wonder { wonder, .. } if *wonder == ORSZAGHAZ),
            )
        }) {
            return;
        }
        let at_major_war = g.players.iter().any(|other| {
            other.id != pid
                && other.alive
                && !other.is_barbarian
                && !other.is_minor
                && g.is_at_war(pid, other.id)
        });
        if at_major_war {
            return;
        }
        let remaining = g
            .turn_limit()
            .map_or(f64::INFINITY, |limit| limit.saturating_sub(g.turn) as f64);

        let best: Option<(f64, f64, u32, Item)> = {
            let _memo = g.query_memo();
            let mut best: Option<(f64, f64, u32, Item)> = None;
            for cid in city_ids {
                let city = &g.cities[&cid];
                if plan.threatened_city == Some(cid)
                    || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4)
                {
                    continue;
                }
                if self.launch_pad_holds_city(g, pid, cid)
                    || self.every_pad_holds_city(g, pid, cid)
                    || self.pillaged_repair_item(g, pid, cid).is_some()
                    || self.paused_district_finish_item(g, pid, cid).is_some()
                {
                    continue;
                }
                if let Some(head) = city.queue.first() {
                    if self.early_settler_floor_holds(g, pid, cid, plan)
                        || self.bound_granary_holds(g, pid, cid, plan, head)
                        || self.deterrence_unit_holds(g, pid, head)
                        || self.idle_route_trader_holds(g, pid, cid, plan, head)
                        || self.backlog_builder_holds(g, pid, cid, plan, head)
                        || self.capped_aqueduct_holds(g, pid, cid, plan, head)
                        || self.diplo_wonder_holds(g, pid, cid, plan, head)
                        || self.diplo_competition_holds(g, pid, cid, plan, head)
                        || self.statue_harbor_holds(g, pid, cid, plan, head)
                        || self.near_done_head_holds(g, pid, cid, plan, head)
                        || self.capital_door_defender_holds(g, pid, cid, head)
                        || self.post_peace_defender_holds(g, pid, head)
                        || self.stuck_trade_slot_market_holds(g, pid, cid, plan, head)
                        || self.science_road_build_holds(g, pid, cid, plan, head)
                        || self.factory_claim_holds(g, pid, cid, plan, head)
                        || self.producer_zone_claim_holds(g, pid, cid, plan, head)
                        || Self::queued_wall_breaker(g, head)
                        || !Self::culture_theater_may_defer(g, pid, cid, head, at_major_war)
                    {
                        continue;
                    }
                }
                if g.blocked_wonders
                    .get(&cid)
                    .is_some_and(|blocked| blocked.contains(&crate::name!("orszaghaz")))
                {
                    continue;
                }
                let production = g.city_yields(cid).production.max(0.5);
                let Some((item, turns)) = g
                    .producible_items(pid, cid)
                    .into_iter()
                    .filter_map(|item| {
                        let Item::Wonder { wonder, .. } = &item else {
                            return None;
                        };
                        if *wonder != ORSZAGHAZ {
                            return None;
                        }
                        let turns = g.item_remaining_cost_for_city(pid, cid, &item) / production;
                        (turns <= ORSZAGHAZ_MAX_TURNS
                            && turns <= remaining * ORSZAGHAZ_REMAINING_SHARE)
                            .then_some((item, turns))
                    })
                    .min_by(|(_, a), (_, b)| a.total_cmp(b))
                else {
                    continue;
                };
                let better = best
                    .as_ref()
                    .is_none_or(|(old_turns, old_prod, old_cid, _)| {
                        turns
                            .total_cmp(old_turns)
                            .then_with(|| old_prod.total_cmp(&production))
                            .then_with(|| cid.cmp(old_cid))
                            .is_lt()
                    });
                if better {
                    best = Some((turns, production, cid, item));
                }
            }
            best
        };

        let Some((turns, production, cid, item)) = best else {
            return;
        };
        let head = g.cities[&cid].queue.first().cloned();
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
            think!(
                self.journal(),
                Cities,
                Decision,
                "{name} claims Országház to double {suzerains} Suzerain Favor stream(s)";
                "orszaghaz-doubles-the-favor: +{suzerains} Diplomatic Favor/turn, \
                 {production:.0} Production, {turns:.1} turns, ahead of {}",
                head.map_or_else(
                    || "an idle queue".to_string(),
                    |prev| format!("{} (it keeps its progress)", Self::plain_item(&prev))
                )
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::advanced::tests::{strategic_wonder_fixture, wonder_plan};

    fn orszaghaz_fixture() -> (Game, u32, Vec<usize>) {
        let (mut g, cid) = strategic_wonder_fixture(6_491, ORSZAGHAZ);
        let center = g.cities[&cid].pos;
        let owned: Vec<Pos> = g.cities[&cid].owned_tiles.to_vec();
        for pos in owned {
            if pos == center || g.wdist(pos, center) > 3 {
                continue;
            }
            let tile = g.map.tiles.get_mut(&pos).unwrap();
            if tile.district.is_none() && tile.wonder.is_none() {
                tile.riverside = true;
                tile.river_edges = [true, false, false, false, false, false];
                tile.flooded = false;
                tile.improvement = None;
                tile.resource = None;
                tile.feature = None;
                tile.terrain = crate::name!("grassland");
                tile.hills = false;
                break;
            }
        }
        g.edit_rules()
            .wonders
            .get_mut(ORSZAGHAZ)
            .expect("orszaghaz wonder spec")
            .cost = 15.0;
        g.board_written();
        let minors: Vec<usize> = g
            .players
            .iter()
            .filter(|p| p.is_city_state() && p.alive)
            .map(|p| p.id)
            .take(2)
            .collect();
        assert_eq!(minors.len(), 2, "fixture provides at least two city-states");
        (g, cid, minors)
    }

    #[test]
    fn orszaghaz_doubles_the_favor_is_opt_in_and_off_in_both_controllers() {
        assert!(!AdvancedAi::new().orszaghaz_doubles_the_favor);
        assert!(!AdvancedAi::legacy().orszaghaz_doubles_the_favor);
    }

    #[test]
    fn claims_orszaghaz_across_lanes_with_two_suzerains_and_respects_guards() {
        let (mut g, cid, minors) = orszaghaz_fixture();
        let plan = wonder_plan(GrandStrategy::Science, g.turn);

        // Clear any starting first-meet envoys so counts are exact.
        for idx in 0..g.players.len() {
            g.players[idx].envoys.clear();
        }
        // One Suzerainty is below the threshold.
        g.players[0].envoys.retain(|(cs, _)| *cs != minors[0]);
        g.players[0].envoys.push((minors[0], 5));
        g.board_written();
        let mut seat = AdvancedAi::targeting(VictoryTarget::Science);
        seat.enable_orszaghaz_doubles_the_favor();
        let mut one_suz = g.clone();
        seat.claim_orszaghaz(&mut one_suz, 0, &plan);
        assert!(one_suz.cities[&cid].queue.is_empty());

        // Two Suzerainties unlock the claim when enabled, while off/legacy stay inert.
        g.players[0].envoys.retain(|(cs, _)| *cs != minors[1]);
        g.players[0].envoys.push((minors[1], 5));
        g.board_written();
        assert_eq!(
            AdvancedAi::active_suzerainty_count(&g, 0),
            2,
            "fixture suzerainties"
        );
        assert!(
            g.producible_items(0, cid)
                .iter()
                .any(|item| matches!(item, Item::Wonder { wonder, .. } if *wonder == ORSZAGHAZ)),
            "fixture offers orszaghaz (prod={})",
            g.city_yields(cid).production
        );

        let off_seat = AdvancedAi::targeting(VictoryTarget::Science);
        let mut off_g = g.clone();
        off_seat.claim_orszaghaz(&mut off_g, 0, &plan);
        assert!(off_g.cities[&cid].queue.is_empty(), "off leaves queue idle");

        let mut legacy = AdvancedAi::legacy();
        legacy.enable_orszaghaz_doubles_the_favor();
        let mut legacy_g = g.clone();
        legacy.claim_orszaghaz(&mut legacy_g, 0, &plan);
        assert!(
            legacy_g.cities[&cid].queue.is_empty(),
            "legacy controller skips planning claim"
        );

        let mut on_g = g.clone();
        seat.claim_orszaghaz(&mut on_g, 0, &plan);
        assert!(
            matches!(
                on_g.cities[&cid].queue.first(),
                Some(Item::Wonder { wonder, .. }) if *wonder == ORSZAGHAZ
            ),
            "on: claims Országház on Science lane with 2 Suzerains"
        );

        // Routine wonder scoring also rises strictly on non-Diplomacy lanes.
        let spec = &g.rules.wonders[ORSZAGHAZ];
        let off_val = off_seat.strategic_wonder_value(&g, 0, cid, spec, GrandStrategy::Science);
        let on_val = seat.strategic_wonder_value(&g, 0, cid, spec, GrandStrategy::Science);
        assert!(
            on_val > off_val + 100.0,
            "on_val={on_val} should exceed off_val={off_val}"
        );

        // Disabled when Diplomatic Victory is off.
        let mut no_diplo = g.clone();
        no_diplo.victory_conditions.diplomatic = false;
        seat.claim_orszaghaz(&mut no_diplo, 0, &plan);
        assert!(no_diplo.cities[&cid].queue.is_empty());
    }
}
