//! `serfdom-builder-wave` (opt-in): drives the cross-lane `Feudalism` civic
//! chain on peaceful three-city non-Religion seats, slots `Serfdom` (or
//! `Public Works` once unlocked) in free policy windows to Gold-buy five-charge
//! Builders, buys urgent first-copy luxury Builders, and flips one-envoy
//! zero-copy connected-luxury city-state suzerainties.
//!
//! ## Why
//!
//! 1. **Prerequisite gap before `Feudalism`.** `science_feudalism.rs` only
//!    triggered once `feudalism` was already in `available_civics`, leaving
//!    peaceful expansion seats stalling 20-30 turns on unrelated civics instead
//!    of stepping through `games_recreation -> defensive_tactics -> feudalism`
//!    (with a low-Culture `drama_poetry` guard when unboosted) after
//!    `political_philosophy`.
//! 2. **Three-charge Gold Builders and missed free policy windows.** `AdvancedAi`
//!    runs peacetime Gold purchases ahead of `strategic_policies`, so even on
//!    the turn `Feudalism` completed with a free policy window and surplus Gold,
//!    Builder purchases executed before `Serfdom` entered the deck (spawning
//!    three-charge Builders instead of five-charge Builders), and free policy
//!    windows did not demand `Serfdom` / `Public Works` for an immediately
//!    affordable Gold Builder wave.
//! 3. **Idle envoys beside one-envoy zero-copy luxury suzerain flips.** A single
//!    envoy at a met peaceful city-state where the seat holds `>= 2` envoys,
//!    rivals hold no more, and the city-state has connected a visible luxury of
//!    which the seat owns zero copies immediately grants suzerainty and `+4`
//!    empire Amenities across four cities.
//!
//! Off by default (`Kind::OptIn`); every entry point returns immediately while
//! disabled or when `rival_rules_frozen` holds.

use super::*;
use crate::game::City;
use std::collections::BTreeSet;

/// Last Standard-speed turn (`76` Online) to drive the early `Feudalism` civic chain.
const SERFDOM_WAVE_CIVIC_END_STANDARD: u32 = 114;

/// Standard-speed purchase window (`14..=107` Online).
const SERFDOM_WAVE_BUY_START_STANDARD: u32 = 21;
const SERFDOM_WAVE_BUY_END_STANDARD: u32 = 160;

/// Minimum city health and loyalty floors for the civic chain and Builder wave.
const SERFDOM_WAVE_MIN_CITY_HP: i32 = 150;
const SERFDOM_WAVE_CIVIC_MIN_LOYALTY: f64 = 75.0;
const SERFDOM_WAVE_BUY_MIN_LOYALTY: f64 = 80.0;

/// Turns after a city strike during which Gold Builder purchases skip that city.
const SERFDOM_WAVE_ATTACK_MEMORY: u32 = 4;

/// Standard-speed peacetime mobilization reserve (`65` Gold Online).
const SERFDOM_WAVE_GOLD_BUFFER_STANDARD: f64 = 97.5;

/// Minimum empire Amenity yield gain required for an unboosted zero-copy luxury buy.
const SERFDOM_WAVE_LUXURY_MIN_VALUE: f64 = 2.0;

impl AdvancedAi {
    fn serfdom_wave_active(&self) -> bool {
        self.serfdom_builder_wave && !self.rival_rules_frozen && !self.base.minor && !self.base.barb
    }

    pub(super) fn has_builder_charge_policy(g: &Game, pid: usize) -> bool {
        g.has_policy(pid, "serfdom") || g.has_policy(pid, "public_works")
    }

    fn next_city_amenity_gain(g: &Game, city: &City) -> f64 {
        let surplus = g.city_amenity_surplus(city);
        let now = g.rules.parameters.happiness_at(surplus);
        let then = g.rules.parameters.happiness_at(surplus + 1);
        let delta = then.yield_multiplier() / now.yield_multiplier().max(0.01) - 1.0;
        let growth = then.growth_multiplier() - now.growth_multiplier();
        let y = g.city_yields(city.id);
        let nonfood = y.production + y.science + y.culture + (y.gold + y.faith) * 0.25;
        let extra_food = (y.food - 2.0 * f64::from(city.pop)).max(0.0);
        (delta * nonfood + growth * extra_food).max(0.0)
    }

    pub(super) fn serfdom_wave_luxury_value(g: &Game, pid: usize, cities: &[u32]) -> f64 {
        let mut priority = cities
            .iter()
            .map(|id| {
                let c = &g.cities[id];
                (g.city_amenity_surplus(c), *id)
            })
            .collect::<Vec<_>>();
        priority.sort_unstable();
        let served = if g.has_ability(pid, "gifts_for_the_tlatoani") {
            6
        } else {
            4
        };
        priority
            .into_iter()
            .take(served)
            .map(|(_, id)| Self::next_city_amenity_gain(g, &g.cities[&id]))
            .sum()
    }

    fn new_visible_zero_copy_luxury(g: &Game, pid: usize, pos: Pos) -> Option<Name> {
        let tile = g.map.get(pos)?;
        let resource = tile.resource?;
        (g.rules.resources.get(resource)?.class == "luxury"
            && g.resource_visible_to(pid, resource)
            && g.resource_access_count(pid, resource.as_str()) == 0)
            .then_some(resource)
    }

    fn luxury_connector_improvement(
        g: &Game,
        pid: usize,
        pos: Pos,
        resource: Name,
    ) -> Option<Name> {
        g.valid_builder_improvements(pid, pos)
            .into_iter()
            .find(|imp_name| {
                g.rules
                    .improvements
                    .get(imp_name)
                    .is_some_and(|imp| imp.resources.contains(&resource))
            })
    }

    /// 1. Cross-lane `Feudalism` civic chain: steps through
    /// `[drama_poetry,] games_recreation -> defensive_tactics -> feudalism`
    /// on peaceful `3+`-city non-Religion seats through `standard_duration(114)`
    /// (`T76` Online) once `political_philosophy` is complete.
    pub(super) fn serfdom_wave_civic_goal(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
        available: &[Name],
    ) -> Option<&'static str> {
        if !self.serfdom_wave_active() {
            return None;
        }
        let player = &g.players[pid];
        if (player.civic.is_some() && player.civic_progress > 0.0)
            || !player
                .civics
                .contains(&crate::name!("political_philosophy"))
            || player.civics.contains(&crate::name!("feudalism"))
            || g.turn > g.standard_duration(SERFDOM_WAVE_CIVIC_END_STANDARD)
            || plan.strategy == GrandStrategy::Recovery
            || plan.threatened_city.is_some()
            || g.at_war_with_a_major(pid)
            || self.active_victory_target(g) == Some(VictoryTarget::Religion)
            || plan.strategy == GrandStrategy::Religion
        {
            return None;
        }
        let cities = g.player_city_ids(pid);
        if cities.is_empty()
            || cities.iter().any(|id| {
                let c = &g.cities[id];
                c.loyalty < SERFDOM_WAVE_CIVIC_MIN_LOYALTY || c.hp < SERFDOM_WAVE_MIN_CITY_HP
            })
        {
            return None;
        }
        let inspired = player.boosted_civics.contains(&crate::name!("feudalism"));
        let underway = player.civics.contains(&crate::name!("defensive_tactics"));
        if cities.len() < 3 && !inspired && !underway {
            return None;
        }
        let culture = g.empire_reading(pid).culture;
        let culture_lane = self.active_victory_target(g) == Some(VictoryTarget::Culture)
            || plan.strategy == GrandStrategy::Culture;
        let include_drama = culture_lane
            || (!inspired && !underway && culture < (cities.len() as f64 * 4.0).max(18.0));
        for key in [
            "drama_poetry",
            "games_recreation",
            "defensive_tactics",
            "feudalism",
        ] {
            if key == "drama_poetry" && !include_drama {
                continue;
            }
            if available.contains(&Name::new(key)) {
                return Some(key);
            }
        }
        None
    }

    /// Spendable Gold above mobilization, upkeep, threatened-city, watched-capital,
    /// and imminent unit-upgrade reserves. Zero when recurring income is negative.
    pub(super) fn serfdom_wave_spendable_gold(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> f64 {
        let player = &g.players[pid];
        if player.gold_per_turn < 0.0 {
            return 0.0;
        }
        let base_floor = g
            .game_speed
            .scale(SERFDOM_WAVE_GOLD_BUFFER_STANDARD)
            .max(super::gold_and_cards::UPKEEP_RESERVE_TURNS * g.unit_gold_maintenance(pid));
        let floor = self.reserve_for_the_threatened_city(
            g,
            pid,
            plan,
            self.purchase_upkeep_floor(g, pid, base_floor),
        ) + self.watched_capital_defender_reserve(g, pid);
        (player.gold - floor).max(0.0)
    }

    fn serfdom_wave_fallback_plan(&self, g: &Game, pid: usize) -> StrategicPlan {
        if let Some(plan) = &self.plan {
            return plan.clone();
        }
        let threatened_city = g
            .player_city_ids(pid)
            .into_iter()
            .find(|&cid| self.native_city_emergency_on(g, pid, cid));
        StrategicPlan {
            strategy: GrandStrategy::Expansion,
            target_player: None,
            target_city: None,
            threatened_city,
            desired_cities: 6,
            assessed_turn: g.turn,
        }
    }

    /// Select the highest-scoring safe city for a Gold Builder purchase:
    /// returns `(city_id, first_luxury, jobs, price, score)`.
    fn serfdom_wave_pick_city(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
        assume_boosted: bool,
        require_boosted_jobs: bool,
    ) -> Option<(u32, bool, usize, f64, f64)> {
        if !self.serfdom_wave_active() {
            return None;
        }
        if g.turn < g.standard_duration(SERFDOM_WAVE_BUY_START_STANDARD)
            || g.turn > g.standard_duration(SERFDOM_WAVE_BUY_END_STANDARD)
            || g.at_war_with_a_major(pid)
            || plan.strategy == GrandStrategy::Recovery
            || plan.threatened_city.is_some()
        {
            return None;
        }
        let cities = g.player_city_ids(pid);
        if cities.len() < 2 {
            return None;
        }
        let spend = self.serfdom_wave_spendable_gold(g, pid, plan);
        if spend <= 0.0 {
            return None;
        }
        let builders: Vec<u32> = g
            .player_unit_ids(pid)
            .into_iter()
            .filter(|uid| g.units[uid].kind == "builder")
            .collect();
        if builders.len() >= cities.len().div_ceil(3) {
            return None;
        }
        let queued_builders = cities
            .iter()
            .filter(|id| {
                g.cities[*id]
                    .queue
                    .iter()
                    .any(|item| matches!(item, Item::Unit { unit } if *unit == "builder"))
            })
            .count();
        if queued_builders > 0 {
            return None;
        }
        let boosted = assume_boosted || Self::has_builder_charge_policy(g, pid);
        let lux_val = Self::serfdom_wave_luxury_value(g, pid, &cities);
        if !boosted && (require_boosted_jobs || lux_val < SERFDOM_WAVE_LUXURY_MIN_VALUE) {
            return None;
        }

        let _memo = g.query_memo();
        let visible = g.player_vision_frame(pid);
        let builder_item = Item::Unit {
            unit: crate::name!("builder"),
        };
        let mut seen = BTreeSet::new();
        let mut best: Option<(f64, u32, bool, usize, f64)> = None;

        for &city_id in &cities {
            let c = &g.cities[&city_id];
            let attacked = c.last_attacked > 0
                && g.turn.saturating_sub(c.last_attacked) <= SERFDOM_WAVE_ATTACK_MEMORY;
            let raided = g.units.values().any(|unit| {
                unit.owner != pid
                    && g.rules.units[unit.kind].class == "military"
                    && g.sees(&visible, unit.pos)
                    && g.unit_visible_to(unit.id, pid)
                    && g.wdist(unit.pos, c.pos) <= crate::ai::HOME_THREAT_RADIUS
                    && (BasicAi::is_barbarian_raider(g, unit) || g.is_at_war(pid, unit.owner))
            });
            if c.loyalty < SERFDOM_WAVE_BUY_MIN_LOYALTY
                || c.hp < SERFDOM_WAVE_MIN_CITY_HP
                || attacked
                || raided
                || builders
                    .iter()
                    .any(|uid| g.wdist(g.units[uid].pos, c.pos) <= 3)
                || !g.can_produce(pid, city_id, &builder_item)
                || g.purchase_is_blocked(city_id, &builder_item)
            {
                continue;
            }
            let Some(price) = g.unit_purchase_cost(pid, city_id, "builder", "gold") else {
                continue;
            };
            if !price.is_finite() || price <= 0.0 || price > spend + 1e-9 {
                continue;
            }

            let mut jobs = 0usize;
            let mut first_luxury = false;
            for pos in g.map.disk(c.pos, 3) {
                let Some(t) = g.map.get(pos) else {
                    continue;
                };
                if t.owner_city != Some(city_id)
                    || t.improvement.is_some()
                    || t.district.is_some()
                    || t.district_foundation.is_some()
                    || !seen.insert(pos)
                {
                    continue;
                }
                if let Some(res) = Self::new_visible_zero_copy_luxury(g, pid, pos) {
                    first_luxury |= Self::luxury_connector_improvement(g, pid, pos, res).is_some();
                }
                let y = g.workable_tile_yields(pos);
                if (t.resource.is_some() || y.food + y.production >= 3.0)
                    && g.has_valid_builder_improvement(pid, pos)
                {
                    jobs += 1;
                }
            }

            let qualifies_boosted = boosted && jobs >= 3 && c.pop >= 3;
            let qualifies_luxury =
                !require_boosted_jobs && first_luxury && lux_val >= SERFDOM_WAVE_LUXURY_MIN_VALUE;
            if require_boosted_jobs {
                if !qualifies_boosted {
                    continue;
                }
            } else if !qualifies_luxury && !qualifies_boosted {
                continue;
            }

            let score = jobs.min(c.pop as usize) as f64
                + if qualifies_luxury { lux_val * 2.0 } else { 0.0 };
            if best.as_ref().is_none_or(|(prev, ..)| score > *prev) {
                best = Some((score, city_id, qualifies_luxury, jobs, price));
            }
        }

        best.map(|(score, cid, first_lux, jobs, price)| (cid, first_lux, jobs, price, score))
    }

    pub(super) fn serfdom_wave_has_boosted_buy_candidate(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> bool {
        self.serfdom_wave_pick_city(g, pid, plan, true, true)
            .is_some()
    }

    pub(super) fn serfdom_wave_gold_builder_target(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> Option<(u32, bool, usize, f64, f64)> {
        self.serfdom_wave_pick_city(g, pid, plan, false, false)
    }

    /// 2. Free-window `Serfdom` / `Public Works` slotting + Gold Builder wave
    /// purchase (`serfdom_crew` / `luxury_crew`).
    ///
    /// Because `AdvancedAi` runs `buy_at_peace` ahead of `strategic_policies`,
    /// when a free policy window is open and `Serfdom` / `Public Works` is
    /// unlocked for an eligible boosted Gold Builder purchase, this seats the
    /// policy deck first so the purchased Builder spawns with five charges.
    pub(super) fn serfdom_wave_builder_purchase(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> bool {
        if !self.serfdom_wave_active() {
            return false;
        }
        if !Self::has_builder_charge_policy(g, pid)
            && !g.policy_deck_closed(pid)
            && self.serfdom_builder_wave_card(g, pid).is_some()
        {
            if g.government_is_free_to_change(pid) {
                self.strategic_government(g, pid, plan.strategy);
            }
            self.strategic_policies(g, pid, self.policy_lane(plan));
        }

        let Some((city, first_luxury, jobs, price, _)) =
            self.serfdom_wave_gold_builder_target(g, pid, plan)
        else {
            return false;
        };

        let spend = self.serfdom_wave_spendable_gold(g, pid, plan);
        if g.apply(
            pid,
            &Action::Buy {
                city,
                unit: crate::name!("builder"),
                formation: 0,
                currency: "gold".into(),
            },
        )
        .is_err()
        {
            return false;
        }

        if Self::has_builder_charge_policy(g, pid)
            && g.players[pid].policy_clock.changed == Some(g.turn)
        {
            self.serfdom_wave_policy_turn.set(Some((pid, g.turn)));
        }

        let tag = if first_luxury {
            "luxury_crew"
        } else {
            "serfdom_crew"
        };
        think!(
            self.journal(),
            Economy,
            Decision,
            "{} buys a Builder with Gold ({tag})",
            g.cities[&city].name;
            "serfdom-builder-wave: {jobs} unimproved high-yield/resource tiles in ring 3; \
             {price:.0} Gold of a {spend:.0} spendable budget ({} charges)",
            g.builder_charges(pid)
        );
        true
    }

    /// 3. Free-window `Serfdom` / `Public Works` card demand for
    /// `competitive_economy::builder_charge_window_card`.
    pub(super) fn serfdom_builder_wave_card(&self, g: &Game, pid: usize) -> Option<&'static str> {
        if !self.serfdom_wave_active() || g.host_policy_change_blocked(pid) {
            return None;
        }
        let available = g.available_policies(pid);
        let card = ["public_works", "serfdom"]
            .into_iter()
            .find(|&c| g.has_policy(pid, c) || available.contains(&Name::new(c)))?;

        let horizon = g.game_speed.scale(3.0).max(1.0);
        let due_in_queue = g.player_city_ids(pid).into_iter().any(|cid| {
            let Some(item @ Item::Unit { unit }) = g.cities[&cid].queue.first() else {
                return false;
            };
            if unit != "builder" {
                return false;
            }
            if g.host_buildable.contains_key(&cid) || g.host_policy_change_window(pid).is_some() {
                return g.host_policy_change_window(pid) != Some(false)
                    && g.host_production_turns(cid, item)
                        .is_some_and(|turns| turns >= 1.0 && turns <= horizon);
            }
            let rate =
                g.city_production_for_item(cid, item) * g.item_prod_mult(pid, cid, Some(item));
            rate > 0.0 && g.item_remaining_cost_for_city(pid, cid, item) / rate <= horizon
        });
        if due_in_queue {
            return Some(card);
        }

        // Keep the card slotted through the end of the turn on which a free
        // policy window seated it for a Gold-bought five-charge Builder, so a
        // later policy pass in the same turn never unslots it across the buy.
        if g.has_policy(pid, card)
            && g.players[pid].policy_clock.changed == Some(g.turn)
            && self.serfdom_wave_policy_turn.get() == Some((pid, g.turn))
        {
            return Some(card);
        }

        let free_or_slotted = g.policy_change_cost(pid) == 0.0 || g.has_policy(pid, card);
        if !free_or_slotted {
            return None;
        }
        let plan = self.serfdom_wave_fallback_plan(g, pid);
        self.serfdom_wave_has_boosted_buy_candidate(g, pid, &plan)
            .then_some(card)
    }

    /// Whether `serfdom-builder-wave` permits borrowing `current`'s economic
    /// slot for `Serfdom` / `Public Works`: protects `Colonization` /
    /// `Expropriation` during active Settler training, pre-pantheon `God King`
    /// while needed, Amenity cards, and high-tier late multipliers.
    pub(super) fn serfdom_wave_can_replace_economic_card(
        &self,
        g: &Game,
        pid: usize,
        current: &Name,
    ) -> bool {
        if !self.serfdom_wave_active() {
            return false;
        }
        if g.rules.policies[current].slot != "economic"
            || matches!(
                current.as_str(),
                "serfdom"
                    | "public_works"
                    | "liberalism"
                    | "civil_prestige"
                    | "new_deal"
                    | "rationalism"
                    | "free_market"
                    | "grand_opera"
                    | "simultaneum"
            )
        {
            return false;
        }
        if current == "god_king" && self.pantheon_faith_card_pays(g, pid) {
            return false;
        }
        !matches!(current.as_str(), "colonization" | "expropriation")
            || !g.player_city_ids(pid).into_iter().any(|cid| {
                matches!(g.cities[&cid].queue.first(), Some(Item::Unit { unit }) if unit == "settler")
            })
    }

    /// 4. One-envoy zero-copy connected-luxury Suzerain flip (`luxury_suzerain`).
    pub(super) fn serfdom_wave_luxury_envoy(&self, g: &mut Game, pid: usize) -> bool {
        if !self.serfdom_wave_active() || g.players[pid].envoys_free <= 0 {
            return false;
        }
        let minors: Vec<usize> = g
            .players
            .iter()
            .filter(|m| {
                m.alive
                    && m.is_city_state()
                    && g.has_met(pid, m.id)
                    && !g.is_at_war(pid, m.id)
                    && g.can_send_envoy(pid, m.id)
            })
            .map(|m| m.id)
            .collect();

        for minor in minors {
            let held = g.envoys_at(pid, minor);
            if held < 2 || g.suzerain_of(minor) == Some(pid) {
                continue;
            }
            let max_rival = g
                .players
                .iter()
                .filter(|p| p.id != pid && p.is_major())
                .map(|p| g.envoys_at(p.id, minor))
                .max()
                .unwrap_or(0);
            if max_rival > held {
                continue;
            }

            let mut luxury_found: Option<Name> = None;
            'cities: for cid in g.player_city_ids(minor) {
                let positions = g
                    .map
                    .disk(g.cities[&cid].pos, 3)
                    .into_iter()
                    .chain(g.cities[&cid].owned_tiles.iter().copied());
                for pos in positions {
                    let Some(resource) = Self::new_visible_zero_copy_luxury(g, pid, pos) else {
                        continue;
                    };
                    if g.map.get(pos).is_some_and(|t| t.owner_city == Some(cid))
                        && g.connected_resource_count(minor, resource.as_str()) > 0
                    {
                        luxury_found = Some(resource);
                        break 'cities;
                    }
                }
            }

            let Some(resource) = luxury_found else {
                continue;
            };
            if g.apply(pid, &Action::SendEnvoy { player: minor }).is_ok() {
                think!(
                    self.journal(),
                    Diplomacy,
                    Decision,
                    "Sending one envoy to {} for connected {} (luxury_suzerain)",
                    g.players[minor].civ,
                    resource;
                    "serfdom-builder-wave: {} -> {} envoys flips suzerainty for a zero-copy luxury",
                    held,
                    held + 1
                );
                return true;
            }
        }
        false
    }
}

#[cfg(test)]
mod tests;
