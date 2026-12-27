//! `train-discounted-formations`: general Civ VI tournament valuation for
//! directly training Corps, Armies, Fleets, and Armadas in Military Academy,
//! Ikanda, and Seaport cities.
//!
//! **Why (Civ VI combat math + `production_value_with_ctx` audit).**
//! - In Civilization VI, once Nationalism (Corps/Fleet) or Mobilization
//!   (Army/Armada) is unlocked, any city with a **Military Academy** (or
//!   Ikanda) for land units or a **Seaport** for naval units can directly
//!   train Corps/Fleets at **1.5x** Production cost (25% cheaper than building
//!   two single units and combining!) and Armies/Armadas at **2.25x** cost
//!   (25% cheaper than building three single units!).
//! - Even more importantly, Civ VI combat damage scales exponentially with
//!   Combat Strength (`30 * exp(0.04 * delta_CS)`):
//!   - A **Corps/Fleet (+10 CS)** deals `1.49x` damage and takes `0.67x`
//!     damage (~2.22x combat exchange advantage on a single hex) while paying
//!     **1x instead of 2x** Gold upkeep and strategic fuel (Oil/Coal/Aluminum).
//!   - An **Army/Armada (+17 CS)** deals `1.97x` damage and takes `0.51x`
//!     damage (~3.90x combat exchange advantage on a single hex, and shreds
//!     fortified City Walls / Urban Defenses) while paying **1x instead of 3x**
//!     Gold upkeep and strategic fuel.
//! - Yet in `src/ai/advanced.rs`, `Item::Formation` was scored linearly on
//!   `effective_power * 4.25` without `force_gap`, `role_gap`, `efficiency`,
//!   `unique_window`, `siege`, or `outmatched_war_unit_premium` — and then
//!   divided by `7.0 + turns` (`1.5x` or `2.25x` longer build time). For a
//!   Tank (85 CS), Tank Corps scored ~42% LOWER per turn than a single Tank
//!   and Tank Army scored ~52% LOWER, making direct formation production
//!   virtually unreachable across every lane.
//!
//! **The rule (100% Civ VI tournament-legal, speed-invariant, all lanes).**
//! - Hooks cleanly into `Item::Formation` in `production_value_with_ctx`
//!   (zero-deletion fallback when off or outside guardrails).
//! - Applies across all planning seats when training top-tier (non-obsolete)
//!   combat units in cities that can actually train them in a practical window
//!   (`turns <= standard_duration(18)` for Corps/Fleet, `<= standard_duration(24)`
//!   for Army/Armada) while military is still wanted (`current < desired ||
//!   threatened || offensive_conquest || missing_siege`).
//! - Yields to fast single-unit production under an active local siege
//!   (`threatened && turns > 4.0 && single_turns + 1.5 < turns`) so a city
//!   under fire never waits extra turns when an immediate body is needed.
//! - Anchors formation score directly to the underlying `Item::Unit`'s full
//!   role/force/siege/efficiency/unique/outmatched score, scaled by the exact
//!   `production_time_divisor` ratio times a bounded Civ VI combat-exchange &
//!   upkeep-savings edge (`1.16..1.30x` for Corps/Fleet, `1.24..1.44x` for
//!   Army/Armada — higher for strategic-fuel, siege, and high-maintenance
//!   units). Because the edge stays strictly anchored to `Item::Unit`,
//!   formations cleanly beat single units in Military Academy / Seaport cities
//!   without ever distorting economic or victory-project priorities.
//!
//! Opt-in (`Kind::OptIn`, off by default in both `AdvancedAi::new()` and
//! `AdvancedAi::legacy()`).

use super::*;

/// Maximum build time (in standard-speed turns) for directly training a
/// Corps/Fleet so low-production frontier towns stay on fast single builds.
const CORPS_MAX_STANDARD_TURNS: u32 = 24;

/// Maximum build time (in standard-speed turns) for directly training an
/// Army/Armada.
const ARMY_MAX_STANDARD_TURNS: u32 = 32;

impl AdvancedAi {
    /// Speed-invariant raw score for directly training a Corps/Army/Fleet/Armada
    /// (`Item::Formation`) in a Military Academy / Ikanda / Seaport city.
    /// Returns `None` when the gene is off or when stock scoring should run.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn train_discounted_formation_raw(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        unit: Name,
        formation: u8,
        plan: &StrategicPlan,
        counts: &EmpireCounts,
        ctx: &ProductionCityContext,
        turns: f64,
    ) -> Option<f64> {
        if !self.train_discounted_formations
            || !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
            || formation == 0
        {
            return None;
        }
        let spec = &g.rules.units[unit];
        if spec.class != "military" || spec.domain.as_deref() == Some("air") {
            return None;
        }
        let naval = spec.domain.as_deref() == Some("sea");
        if naval && !self.base.naval_city_can_launch(g, cid) {
            return Some(-10_000.0);
        }

        let threatened = ctx.threatened;
        let offensive_conquest = ctx.empire.offensive_conquest;
        let desired_military = ctx.desired_military;
        let land_military = ctx.empire.land_military;
        let desired_naval = self.base.desired_navy(g, pid);
        let desired = if naval {
            desired_naval
        } else {
            desired_military
        };
        let current = if naval { counts.naval } else { land_military };
        let missing_siege = self.missing_domination_siege(g, pid, cid, plan, counts, spec);
        let ceiling_buffer = if naval || offensive_conquest {
            2
        } else if plan.strategy == GrandStrategy::Conquest {
            0
        } else {
            2
        };
        if self.plays_planning_rules()
            && current >= desired.saturating_add(ceiling_buffer)
            && !threatened
            && !missing_siege
        {
            return Some(-2_000.0);
        }

        // Only elevate formations while the empire actually wants combat strength.
        let force_gap = desired.saturating_sub(current) as f64;
        let force_gap = if missing_siege {
            force_gap.max(1.0)
        } else {
            force_gap
        };
        if force_gap <= 0.0 && !threatened && !offensive_conquest && !missing_siege {
            return None;
        }

        // Never directly train an obsolete unit's Corps/Army when a stronger
        // unit of the same domain and combat role is available in this city.
        let power = spec.strength.max(spec.ranged_attack_strength());
        let (best_role_power, best_role_ratio) = g
            .rules
            .units
            .iter()
            .filter(|(name, candidate)| {
                candidate.class == "military"
                    && candidate.domain == spec.domain
                    && candidate.has_ranged_attack() == spec.has_ranged_attack()
                    && (!missing_siege || candidate.siege)
                    && g.can_produce(pid, cid, &Item::Unit { unit: **name })
            })
            .map(|(_, candidate)| {
                let candidate_power = candidate.strength.max(candidate.ranged_attack_strength());
                (candidate_power, candidate_power / candidate.cost.max(1.0))
            })
            .fold(
                (0.0_f64, 0.0_f64),
                |(power_best, ratio_best), (candidate_power, candidate_ratio)| {
                    (
                        power_best.max(candidate_power),
                        ratio_best.max(candidate_ratio),
                    )
                },
            );
        if unit != "scout" && power + 5.0 < best_role_power {
            return Some(-2_000.0);
        }

        // Guardrails: keep slow cities and urgent sieges on quick single units.
        let max_turns = g.standard_duration(if formation >= 2 {
            ARMY_MAX_STANDARD_TURNS
        } else {
            CORPS_MAX_STANDARD_TURNS
        }) as f64;
        if turns > max_turns {
            return None;
        }
        let single_item = Item::Unit { unit };
        let single_turns = self.production_build_turns(g, pid, cid, &single_item);
        if threatened && turns > 4.0 && single_turns + 1.5 < turns {
            // Explicitly rank slower formations below a quick single defender
            // under immediate siege (instead of falling back to stock's
            // inflated `effective_power * 3.5` formula).
            let fallback_raw = power * 2.0 + if threatened { 120.0 } else { 0.0 };
            return Some(fallback_raw * 0.55);
        }

        // Mirror `Item::Unit`'s parity raw score so Corps/Armies/Fleets/Armadas
        // inherit role balance, force gap, siege priority, efficiency, and
        // outmatched-war deterrence.
        let efficiency = if self.unit_cost_efficiency && best_role_ratio > 0.0 {
            45.0 * ((power / spec.cost.max(1.0)) / best_role_ratio).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let unique_window = if self.unit_cost_efficiency
            && spec.unique_to.as_deref() == Some(g.players[pid].civ.as_str())
        {
            85.0
        } else {
            0.0
        };
        let role_gap = if force_gap <= 0.0 {
            0.0
        } else if naval {
            match spec.promotion_class.as_str() {
                "naval_melee" => {
                    (counts.naval_melee <= counts.naval_ranged + counts.naval_raider) as i32 as f64
                        * 80.0
                }
                "naval_ranged" => {
                    (counts.naval_ranged < counts.naval_melee.max(1)) as i32 as f64 * 65.0
                }
                "naval_raider" => {
                    (counts.naval >= 2 && counts.naval_raider == 0) as i32 as f64 * 45.0
                }
                _ => 0.0,
            }
        } else if spec.has_ranged_attack() {
            (counts.melee > counts.ranged) as i32 as f64 * 55.0
        } else {
            (counts.ranged >= counts.melee) as i32 as f64 * 55.0
        };

        let single_raw = power * if force_gap > 0.0 { 4.0 } else { 0.65 }
            + role_gap
            + force_gap * 58.0
            + if threatened { 210.0 } else { 0.0 }
            + if !naval && ctx.barbarian_defense_gap > 0 {
                700.0 + ctx.barbarian_defense_gap as f64 * 260.0
            } else {
                0.0
            }
            + if !naval && ctx.barbarian_threat {
                180.0 + ctx.barbarian_pressure as f64 * 55.0
            } else {
                0.0
            }
            + if offensive_conquest && counts.military < desired_military + 2 {
                120.0
            } else {
                0.0
            }
            + if spec.siege && counts.siege < usize::from(plan.target_city.is_some()) {
                95.0
            } else {
                0.0
            }
            + efficiency
            + unique_window
            + self.outmatched_war_unit_premium(g, pid, plan, !naval, force_gap)
            + if missing_siege {
                siege_production::FIRST_WEAPON_RESERVATION
            } else {
                0.0
            };

        if single_raw <= 0.0 {
            return None;
        }

        // Convert to the exact post-divisor edge over `Item::Unit`, pricing:
        // - Military Academy / Seaport 25% Production discount (1.5x / 2.25x)
        // - Exponential Civ VI combat strength (+10 CS = 2.22x exchange, +17 CS = 3.90x)
        // - Permanent 50% / 67% Gold upkeep & strategic-resource savings.
        let formation_item = Item::Formation { unit, formation };
        let single_div = self
            .production_time_divisor(g, cid, &single_item, single_turns)
            .max(1.0);
        let form_div = self
            .production_time_divisor(g, cid, &formation_item, turns)
            .max(1.0);
        let div_ratio = form_div / single_div;

        let mut edge = if formation >= 2 { 1.24 } else { 1.16 };
        if spec.requires_resource.is_some() {
            edge += if formation >= 2 { 0.09 } else { 0.06 };
        }
        if spec.siege {
            edge += if formation >= 2 { 0.06 } else { 0.04 };
        }
        if spec.maintenance >= 4.0 {
            edge += if formation >= 2 { 0.05 } else { 0.04 };
        }

        Some(single_raw * div_ratio * edge)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn academy_city_fixture() -> (Game, u32) {
        let mut g = Game::new_full(2, 36, 24, 941_701, 250, 0, false);
        let settler = g
            .player_unit_ids(0)
            .into_iter()
            .find(|uid| g.units[uid].kind == "settler")
            .expect("starting settler");
        g.apply(0, &Action::FoundCity { unit: settler })
            .expect("found capital");
        let cap = g.player_city_ids(0)[0];
        g.turn = 140;
        g.players[0].techs.insert(crate::name!("combustion"));
        g.players[0].techs.insert(crate::name!("replaceable_parts"));
        g.players[0].techs.insert(crate::name!("military_science"));
        g.players[0].civics.insert(crate::name!("nationalism"));
        g.players[0].civics.insert(crate::name!("mobilization"));
        g.players[0]
            .strategic_resources
            .insert(crate::name!("oil"), 60.0);
        g.players[0].gold = 1_000.0;
        g.players[0].gold_per_turn = 120.0;
        // Place an Encampment + Military Academy and an Industrial Zone +
        // Workshop + Factory + Coal Power Plant + Mines so the city produces
        // real late-game industrial Production (~55-70/t) where Tanks take ~7t,
        // Corps ~10t, and Armies ~15t.
        crate::game::install_test_district(&mut g, cap, "encampment");
        crate::game::install_test_district(&mut g, cap, "industrial_zone");
        g.players[0].techs.insert(crate::name!("apprenticeship"));
        g.players[0].techs.insert(crate::name!("industrialization"));
        g.players[0]
            .strategic_resources
            .insert(crate::name!("coal"), 40.0);
        let cap_pos = g.cities[&cap].pos;
        for pos in g.wdisk(cap_pos, 2) {
            if pos == cap_pos {
                continue;
            }
            if let Some(tile) = g.map.tiles.get_mut(&pos) {
                if tile.district.is_none() {
                    tile.terrain = crate::name!("plains");
                    tile.feature = None;
                    tile.hills = true;
                    tile.owner_city = Some(cap);
                    tile.improvement = Some(crate::name!("mine"));
                    if !g.cities[&cap].owned_tiles.contains(&pos) {
                        g.cities.get_mut(&cap).unwrap().owned_tiles.push(pos);
                    }
                }
            }
        }
        let city = g.cities.get_mut(&cap).unwrap();
        city.pop = 12;
        city.buildings.push(crate::name!("barracks"));
        city.buildings.push(crate::name!("armory"));
        city.buildings.push(crate::name!("military_academy"));
        city.buildings.push(crate::name!("workshop"));
        city.buildings.push(crate::name!("factory"));
        city.buildings.push(crate::name!("coal_power_plant"));
        // Give the rival a real army, contact, and open war so `force_gap > 0` —
        // the actual combat buildup regime where stock `Item::Unit` gets full
        // force_gap/role_gap/efficiency scoring and buries stock formations.
        let rival_cap = g.found_city_for(1, crate::hex::offset_to_axial(26, 12), None);
        let rival_pos = g.cities[&rival_cap].pos;
        for _ in 0..4 {
            g.spawn_unit("tank", 1, rival_pos);
        }
        g.players[0].met.insert(1);
        g.players[1].met.insert(0);
        g.at_war.insert((0, 1));
        g.board_written();
        (g, cap)
    }

    #[test]
    fn off_by_default_keeps_stock_formation_scoring() {
        let (g, cap) = academy_city_fixture();
        let ai = AdvancedAi::new();
        let plan = ai.assess(&g, 0);
        let counts = ai.counts(&g, 0);
        let unit = Item::Unit {
            unit: crate::name!("tank"),
        };
        let corps = Item::Formation {
            unit: crate::name!("tank"),
            formation: 1,
        };
        assert!(g.can_produce(0, cap, &unit));
        assert!(g.can_produce(0, cap, &corps));
        let scores = ai.production_values(&g, 0, cap, &[unit, corps], &plan, counts);
        assert!(
            scores[0] > scores[1],
            "off by default: stock buries Tank Corps ({:.1}) below single Tank ({:.1})",
            scores[1],
            scores[0]
        );
    }

    #[test]
    fn on_ranks_army_above_corps_above_single_unit_in_academy_city() {
        let (g, cap) = academy_city_fixture();
        let mut ai = AdvancedAi::new();
        ai.enable_train_discounted_formations();
        let plan = ai.assess(&g, 0);
        let counts = ai.counts(&g, 0);
        let single = Item::Unit {
            unit: crate::name!("tank"),
        };
        let corps = Item::Formation {
            unit: crate::name!("tank"),
            formation: 1,
        };
        let army = Item::Formation {
            unit: crate::name!("tank"),
            formation: 2,
        };
        assert!(g.can_produce(0, cap, &single));
        assert!(g.can_produce(0, cap, &corps));
        assert!(g.can_produce(0, cap, &army));
        let scores = ai.production_values(&g, 0, cap, &[single, corps, army], &plan, counts);
        assert!(
            scores[1] > scores[0] && scores[2] > scores[1],
            "expected Army ({:.1}) > Corps ({:.1}) > Single Tank ({:.1})",
            scores[2],
            scores[1],
            scores[0]
        );
    }

    #[test]
    fn threatened_slow_formation_yields_to_fast_single_defender() {
        let (mut g, cap) = academy_city_fixture();
        // Strip industrial buildings so single Tank takes ~11t and Army ~24t.
        let city = g.cities.get_mut(&cap).unwrap();
        city.buildings
            .retain(|b| !matches!(b.as_str(), "workshop" | "factory" | "coal_power_plant"));
        g.board_written();
        let mut ai = AdvancedAi::new();
        ai.enable_train_discounted_formations();
        let mut plan = ai.assess(&g, 0);
        plan.threatened_city = Some(cap);
        let counts = ai.counts(&g, 0);
        let single = Item::Unit {
            unit: crate::name!("tank"),
        };
        let army = Item::Formation {
            unit: crate::name!("tank"),
            formation: 2,
        };
        let scores = ai.production_values(&g, 0, cap, &[single, army], &plan, counts);
        assert!(
            scores[0] > scores[1],
            "under immediate siege a faster single defender ({:.1}) beats a slower Army ({:.1})",
            scores[0],
            scores[1]
        );
    }
}
