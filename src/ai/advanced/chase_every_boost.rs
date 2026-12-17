//! `chase-every-boost`: one opt-in gene that hunts Eurekas AND Inspirations
//! everywhere the planner already decides something a boost trigger names.
//!
//! Version one is deliberately the broad historical control described below.
//! It expands every trigger into the chase table and lets the resulting
//! research value influence beelines, queue items, Builder work, and clean
//! kills. That breadth made stale or irrelevant future boosts compete with
//! current plans.
//!
//! `chase-every-boost-2` keeps only a narrow, cashable slice: a city may break
//! a close production tie for the *final* unit, building, or district trigger
//! of the technology or civic already under study. The city must finish before
//! the study itself, and another city already queued to finish the same trigger
//! suppresses the premium. Version two does not alter research selection,
//! Builder work, or combat; v1 remains available as the family control.
//!
//! Measured on the live King/Emperor ladder (ledger runs of 2026-08-30 to
//! 2026-09-01, 32 runs past turn 100): of the technologies the seat
//! researched, **13–40 % had been boosted**; of the civics it adopted,
//! **0–26 %, typically 5–12 %**. Each boost is 40 % of the node's cost. The
//! one near-win on Emperor (run 20260901T132005Z) lost the space race by a
//! single turn with 29 of 72 techs boosted and 11 of 43 civics inspired. A
//! strong human science player boosts most of both trees; the gap is a
//! research-pace lever the size of the whole late-game deficit.
//!
//! Why the six existing boost genes did not close it: three of them only
//! re-order research (`boost-first-research`, `boost-wait-research-2`,
//! `boost-unlock-research`), two chase a trigger by building the thing it
//! names (`eureka-chasing-builder`, `eureka-chasing-production`), and all
//! five read [`AdvancedAi::eureka_chases`], whose progress reader knew **six
//! buildable trigger prefixes** and returned `None` for every other one —
//! kills, camps, contacts, trade routes, population, districts, wonders,
//! great people. Nothing anywhere steered a unit action toward a boost, and
//! the science lane's beeline (`goal_pick` in `plan_research`) walked the
//! cheapest prerequisite by printed cost, blind to which prerequisite was
//! already 40 % paid for — on the live seat the lane beelines nearly every
//! turn, so the ordering genes were inert exactly where they mattered.
//!
//! What this gene does, as one arm so the live ladder can screen it whole:
//!
//! 1. **Every trigger is a chase.** [`Game::boost_progress`] is the engine's
//!    own `(have, need)` for every one of the ~45 trigger forms, so the chase
//!    table covers both trees completely. Counter-backed triggers (`kills`,
//!    `barbs_killed`, `kill_with:*`, `camps`, …) read zero on the host seat,
//!    where the mirror never fills `player.counters`; that keeps them open as
//!    chases-by-action until the host reports the boost fired, which is the
//!    truthful answer.
//! 2. **Research and civics.** The in-hand scale (`boost_in_hand_scale`) is
//!    deliberately NOT armed (its isolation read negative, see that function);
//!    a node whose boost is
//!    **one actionable step away** is deferred (`boost_wait_penalty`, in its
//!    tight form); a node is credited the chases it opens, under a cap a
//!    third of the standalone gene's; and the **beeline** takes the goal's
//!    prerequisites by effective cost — printed cost less the boost in hand,
//!    or half the boost when one action away — which never lengthens the
//!    path because every prerequisite is walked anyway.
//! 3. **Production.** A unit, building, district or wonder that advances an
//!    open chase is worth the research per step it earns, discounted by the
//!    steps still to go, less what other cities already have queued for the
//!    same trigger, so two cities do not both build "the second Archer".
//! 4. **Builders** keep `eureka-chasing-builder`'s premium, the strongest of
//!    the old family (+11.7 pp wins in its own probe).
//! 5. **Kills.** A kill that fires `kill_with:<kind>`, `kills`, `barbs_killed`
//!    or clears a camp is worth the research it earns — only when the exact
//!    evaluation says the attacker survives, so the premium can raise a kill
//!    above the threshold but never make a losing exchange acceptable.
//!
//! Off, every path is byte-identical: each hook is gated on the flag and the
//! old genes keep their own flags and behaviour.
use super::deity_habits::EurekaChase;
use super::AdvancedAi;
use crate::game::{Game, Item};
use crate::Pos;

/// The cap, in turns of research, on the unlock credit under this gene.
/// `boost-unlock-research` capped at six turns (132 on the value scale
/// against a flat 28 for a boost in hand) and measured slightly negative;
/// two turns keeps the permission worth less than the boost it opens.
pub(super) const CHASE_UNLOCK_TURNS_CAP: f64 = 2.0;
/// `chase-every-boost-2`: a cashable final trigger is a production tiebreak,
/// not a second strategic objective. The raw queue scale is hundreds to low
/// thousands, so half a raw point per granted research point is enough to
/// distinguish close local choices without displacing a Settler, district, or
/// urgent defender on the boost alone.
pub(super) const CHASE_V2_PRODUCTION_VALUE_PER_POINT: f64 = 0.5;
/// The absolute ceiling on version two's one-item production tiebreak.
pub(super) const CHASE_V2_PRODUCTION_VALUE_CAP: f64 = 50.0;
/// The same tiebreak may never exceed one quarter of the item's ordinary raw
/// score; the ordinary city plan remains the reason to build it.
pub(super) const CHASE_V2_PRODUCTION_RAW_FRACTION: f64 = 0.25;

impl AdvancedAi {
    /// Is this chase one actionable step from firing: exactly one trigger
    /// step left, and the thing that step names is something the empire can
    /// do right now?
    pub(super) fn chase_one_action_away(&self, g: &Game, pid: usize, chase: &EurekaChase) -> bool {
        chase.remaining == 1 && self.chase_actionable(g, pid, chase)
    }

    /// Can the empire act on this trigger now — build the thing, improve the
    /// tile, make the kill? Triggers that only time or growth advance
    /// (population, contacts, alliances, great people) are not actions and
    /// read `false`, so nothing is deferred waiting for them.
    pub(super) fn chase_actionable(&self, g: &Game, pid: usize, chase: &EurekaChase) -> bool {
        let trigger = chase.trigger.as_str();
        let owns_unit = |want: &dyn Fn(&str) -> bool| {
            g.units
                .values()
                .any(|unit| unit.owner == pid && want(unit.kind.as_str()))
        };
        let military = |kind: &str| {
            g.rules
                .units
                .get(kind)
                .is_some_and(|spec| spec.class == "military")
        };
        if let Some(kind) = trigger.strip_prefix("kill_with:") {
            return owns_unit(&|have| have == kind);
        }
        if matches!(trigger, "kills" | "barbs_killed" | "camps") {
            return owns_unit(&military);
        }
        if trigger == "cities" {
            return owns_unit(&|have| have == "settler");
        }
        if trigger == "trade_routes" {
            return owns_unit(&|have| have == "trader")
                || Self::trigger_gates(g, "units_of:trader")
                    .iter()
                    .all(|(gate, techs)| Self::node_known(g, pid, gate.as_str(), *techs));
        }
        if trigger == "wonders" {
            return g
                .cities
                .values()
                .filter(|city| city.owner == pid)
                .any(|city| {
                    city.queue
                        .iter()
                        .any(|item| matches!(item, Item::Wonder { .. }))
                });
        }
        let gates = Self::trigger_gates(g, trigger);
        if gates.is_empty() {
            return false;
        }
        gates
            .iter()
            .all(|(gate, techs)| Self::node_known(g, pid, gate.as_str(), *techs))
    }

    /// The cost the beeline should walk a prerequisite at: the printed cost
    /// less the boost in hand, or less half the boost when it is one action
    /// away; the printed cost with the gene off. Ordering the goal's own
    /// prerequisites this way cannot lengthen the path — every one of them is
    /// researched before the goal whatever the order.
    pub(super) fn beeline_step_cost(&self, g: &Game, node: &str, techs: bool) -> f64 {
        let cost = if techs {
            g.rules.techs[node].cost
        } else {
            g.rules.civics[node].cost
        };
        cost
    }

    /// The production premium `production_value` adds for `item` in city
    /// `cid`: the old `eureka-chasing-production` rate when only that gene is
    /// on, v1's broad chase-aware version when it is on, or v2's active-study
    /// final-trigger tiebreak. Zero with all three genes off.
    pub(super) fn production_boost_premium(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        item: &Item,
        raw: f64,
    ) -> f64 {
        if self.chase_every_boost_2 {
            self.chase_current_production_premium(g, pid, cid, item)
                .min(raw.max(0.0) * CHASE_V2_PRODUCTION_RAW_FRACTION)
        } else {
            self.eureka_production_premium(g, pid, item)
        }
    }

    /// The builder premium `improvement_value_with_appeal` adds: the old
    /// `eureka-chasing-builder` rate when that gene is on, the same rate held
    /// under half the improvement's own value when only this gene is on.
    pub(super) fn builder_boost_premium(
        &self,
        g: &Game,
        pos: Pos,
        improvement: &str,
        value: f64,
    ) -> f64 {
        if self.eureka_chasing_builder_2 {
            return self.eureka_builder_v2_premium(g, pos, improvement, value);
        }
        0.0
    }

    /// The trigger key an item advances, in the chase table's own spelling.
    /// A wonder advances the tree-agnostic `wonders` trigger (Drama and
    /// Poetry's inspiration); projects and repairs advance nothing.
    fn item_trigger_key(g: &Game, item: &Item) -> Option<String> {
        Some(match item {
            Item::Unit { unit } => format!("units_of:{unit}"),
            Item::Building { building } => format!("building:{building}"),
            Item::District { district, .. } => {
                format!("district:{}", g.district_family(*district))
            }
            Item::Wonder { .. } => "wonders".to_string(),
            _ => return None,
        })
    }

    /// The deliberately smaller item surface that version two may price.
    /// Wonders remain a v1-only global chase: their shared trigger is too
    /// broad for a city-local, already-active-study tiebreak.
    fn v2_item_trigger_key(g: &Game, item: &Item) -> Option<String> {
        match item {
            Item::Unit { .. } | Item::Building { .. } | Item::District { .. } => {
                Self::item_trigger_key(g, item)
            }
            _ => None,
        }
    }

    /// The final remaining production trigger for one active study, together
    /// with its research payout and the time before that study completes.
    /// This deliberately reads the engine's progress predicate directly,
    /// rather than expanding the whole v1 chase table.
    fn active_study_production_trigger(
        &self,
        g: &Game,
        pid: usize,
        node: &str,
        techs: bool,
    ) -> Option<(String, f64, f64)> {
        let player = &g.players[pid];
        let (boost, progress, cost, base_cost) = if techs {
            let spec = g.rules.techs.get(node)?;
            (
                spec.boost.as_ref()?,
                player.research_progress,
                g.tech_cost(node),
                spec.cost,
            )
        } else {
            let spec = g.rules.civics.get(node)?;
            (
                spec.boost.as_ref()?,
                player.civic_progress,
                g.civic_cost(node),
                spec.cost,
            )
        };
        if Self::boost_in_hand(g, pid, node, techs) {
            return None;
        }
        let (have, need) = g.boost_progress(pid, boost);
        if need.saturating_sub(have) != 1 {
            return None;
        }
        let study_left = (cost - progress).max(0.0);
        if study_left <= 0.0 {
            return None;
        }
        let payout = g.game_speed.scale(base_cost) * boost.percent.unwrap_or(40.0) / 100.0;
        let study_turns = study_left / Self::research_rate(g, pid, techs);
        // A boost can only save the research still outstanding. Near the end
        // of a study the nominal 40% is not a reason to buy a costly trigger.
        Some((boost.trigger.clone(), payout.min(study_left), study_turns))
    }

    /// `chase-every-boost-2`: reward only a current study's final city
    /// production trigger, and only if this city can complete it before the
    /// study. A matching front-of-queue item elsewhere has already claimed
    /// the one remaining step, so this city receives no duplicate premium.
    pub(super) fn chase_current_production_premium(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        item: &Item,
    ) -> f64 {
        if !self.chase_every_boost_2 {
            return 0.0;
        }
        let Some(key) = Self::v2_item_trigger_key(g, item) else {
            return 0.0;
        };
        let claimed_elsewhere = g.cities.values().any(|city| {
            city.owner == pid
                && city.id != cid
                && city.queue.first().is_some_and(|queued| {
                    Self::v2_item_trigger_key(g, queued).as_deref() == Some(key.as_str())
                })
        });
        if claimed_elsewhere {
            return 0.0;
        }
        let production =
            (g.city_yields(cid).production * g.item_prod_mult(pid, cid, Some(item))).max(1.0);
        let build_turns = g.item_remaining_cost_for_city(pid, cid, item) / production;
        let active = [
            (g.players[pid].research.as_deref(), true),
            (g.players[pid].civic.as_deref(), false),
        ];
        let payout: f64 = active
            .into_iter()
            .filter_map(|(node, techs)| node.map(|node| (node, techs)))
            .filter_map(|(node, techs)| self.active_study_production_trigger(g, pid, node, techs))
            .filter(|(trigger, _, study_turns)| trigger == &key && build_turns <= *study_turns)
            .map(|(_, payout, _)| payout)
            .sum();
        (payout * CHASE_V2_PRODUCTION_VALUE_PER_POINT).min(CHASE_V2_PRODUCTION_VALUE_CAP)
    }
}

#[cfg(test)]
mod tests;
