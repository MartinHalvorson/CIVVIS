//! `fuel-units-wait-for-the-income`: a unit that burns a strategic resource
//! each turn is trained, or upgraded into, only while that resource's income
//! can carry it.
//!
//! **The finding (live 2026-12-11/12, every lane).**
//! - In Gathering Storm a unit whose fuel stockpile is empty does not heal
//!   (`GlobalParameters.xml`: `STRATEGIC_RESOURCE_MINIMUM_FOR_UNIT_HEALING`
//!   1), and every unit on that fuel loses a point of Strength per unpaid
//!   unit. On the host, a damaged fuel-burning unit that stood still with no
//!   order healed on 13 of 1,167 turns when its fuel stockpile read below 1
//!   after upkeep, and on 360 of 552 turns otherwise.
//! - Of the 73 games that fielded a fuel-burning unit, 47 ran one of those
//!   stockpiles below 1 for ten turns or more: Domination, Science,
//!   Religious, Culture, Diplomatic and the Civvis lane alike. Counted in
//!   unit-turns on an empty stockpile, 7,921 of 10,901 (73%) were an army
//!   that burned more than the empire produced: Oil 5,319 (six Oil units on
//!   +3 a turn in 065335Z, ten on +7 in 193810Z), Aluminum 2,306 (two units
//!   on +0 for 90 turns in 225645Z). The rest were mostly Coal that the
//!   power plants burned first.
//! - Domination duel civvis-t12-20261212T191501Z ran its Oil to 0 at turn 204
//!   on +7 a turn while Modern Armor and Helicopters kept coming. Four Rocket
//!   Artillery then sat at 37-57 hp in our cities to the score loss at 251,
//!   and the Siege of Istanbul read "0 gun(s) fit" for 40 turns with 1.5-3x
//!   the Ottoman army.
//!
//! **What already existed, and the gap.** `upkeep-waits-for-the-income`
//! budgets Gold upkeep, not fuel. `guns-keep-the-oil` holds a Domination
//! seat's Oil for its land siege guns and nothing else. Nothing stopped any
//! seat from training or upgrading into a burner its income could not feed.
//!
//! **What the gene does (any seat, on).** A unit that burns a fuel each turn
//! is priced out of `production_value`, and its Gold upgrade refused, unless
//! the stockpile, less the unit's cost, plus [`FUEL_RUNWAY_TURNS`] turns of
//! income, less what the power plants burned last turn and the upkeep of
//! every fielded unit and every other city's queue head on that fuel and its
//! own, still holds [`FUEL_HEALING_FLOOR`]. A land defender in a threatened
//! city, a queue head at least half paid, a unit on free upkeep, a
//! Domination seat's land siege gun (`guns-keep-the-oil` budgets those) and
//! a bomber (the air wing's own budget) never wait.
//!
//! Off, nothing changes.

use super::gun_resource::land_gun;
use super::*;
use crate::shared_sort::SharedSort;

/// Turns of the projected fuel deficit the stockpile must cover for a
/// burner to start anyway: a unit trained into a ten-turn shortfall is one
/// that will fight most of its war unable to heal.
pub(crate) const FUEL_RUNWAY_TURNS: f64 = 10.0;

/// What must still stand in the stockpile at the end of the runway: the
/// host's `STRATEGIC_RESOURCE_MINIMUM_FOR_UNIT_HEALING`.
pub(crate) const FUEL_HEALING_FLOOR: f64 = 1.0;

impl AdvancedAi {
    /// The `fuel` a turn every unit we field burns (a unit on free upkeep
    /// burns none) and every city's queue head but `except`'s will burn.
    pub(super) fn fuel_burn_committed(
        g: &Game,
        pid: usize,
        fuel: Name,
        except: Option<u32>,
    ) -> f64 {
        let fielded: f64 = g
            .units
            .values()
            .filter(|unit| unit.owner == pid && !unit.free_upkeep)
            .map(|unit| &g.rules.units[unit.kind])
            .filter(|spec| spec.requires_resource == Some(fuel))
            .map(|spec| spec.resource_maintenance.max(0.0))
            .sum();
        let queued: f64 = g
            .cities
            .values()
            .filter(|city| city.owner == pid && Some(city.id) != except)
            .filter_map(|city| city.queue.first())
            .filter_map(|item| match item {
                Item::Unit { unit } | Item::Formation { unit, .. } => {
                    g.rules.units.get_interned(*unit)
                }
                _ => None,
            })
            .filter(|spec| spec.requires_resource == Some(fuel))
            .map(|spec| spec.resource_maintenance.max(0.0))
            .sum();
        fielded + queued
    }

    /// The `fuel` left at the end of [`FUEL_RUNWAY_TURNS`] once a burner
    /// costing `cost` now and `upkeep` a turn joins, less
    /// [`FUEL_HEALING_FLOOR`]: negative when the stockpile would run below
    /// the healing floor. With it, the numbers the journal prints: stock,
    /// income, last turn's power-plant burn, the committed upkeep.
    pub(super) fn fuel_income_margin(
        g: &Game,
        pid: usize,
        fuel: Name,
        cost: f64,
        upkeep: f64,
        except: Option<u32>,
    ) -> (f64, [f64; 4]) {
        let stock = g.strategic_stockpile(pid, fuel);
        let income = g.strategic_resource_rate(pid, fuel.as_str());
        let power = g.players[pid]
            .power_fuel_consumed
            .get(fuel.as_str())
            .copied()
            .unwrap_or(0.0)
            .max(0.0);
        let committed = Self::fuel_burn_committed(g, pid, fuel, except);
        let carried = stock - cost + FUEL_RUNWAY_TURNS * (income - power - committed - upkeep);
        (
            carried - FUEL_HEALING_FLOOR,
            [stock, income, power, committed],
        )
    }

    /// Whether this seat's land siege guns are left to `guns-keep-the-oil`.
    fn fuel_gate_spares_the_gun(&self, g: &Game, spec: &crate::rules::UnitSpec) -> bool {
        land_gun(spec) && self.active_victory_target(g) == Some(VictoryTarget::Domination)
    }

    /// `fuel-units-wait-for-the-income`: whether a unit of `unit`, costing
    /// `cost` of its fuel now and `upkeep` more a turn, may start. Always
    /// true with the gene off, for a unit that burns nothing a turn, for a
    /// bomber and for a Domination seat's land siege gun.
    pub(super) fn fuel_income_allows(
        &self,
        g: &Game,
        pid: usize,
        unit: Name,
        cost: f64,
        upkeep: f64,
        except: Option<u32>,
    ) -> bool {
        if !self.fuel_units_wait_for_the_income || (cost <= 0.0 && upkeep <= 0.0) {
            return true;
        }
        let Some(spec) = g.rules.units.get_interned(unit) else {
            return true;
        };
        let Some(fuel) = spec.requires_resource else {
            return true;
        };
        if spec.resource_maintenance <= 0.0
            || spec.promotion_class == "air_bomber"
            || self.fuel_gate_spares_the_gun(g, spec)
        {
            return true;
        }
        Self::fuel_income_margin(g, pid, fuel, cost, upkeep, except).0 >= -1e-9
    }

    /// `fuel-units-wait-for-the-income`: [`Self::fuel_income_allows`] for a
    /// production item in `cid`. The host takes a unit's cost when its
    /// production starts, so the head of the city's queue has paid it, and
    /// one paid at least half its hammers finishes. A land defender in a
    /// threatened city never waits.
    pub(super) fn fuel_income_item(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        item: &Item,
        plan: &StrategicPlan,
    ) -> bool {
        if !self.fuel_units_wait_for_the_income {
            return true;
        }
        let (unit, units) = match item {
            Item::Unit { unit } => (*unit, 1.0),
            Item::Formation { unit, formation } => (*unit, if *formation >= 2 { 3.0 } else { 2.0 }),
            _ => return true,
        };
        let Some(spec) = g.rules.units.get_interned(unit) else {
            return true;
        };
        if spec.class == "military"
            && !spec.siege
            && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
            && (Self::upkeep_city_threatened(g, cid, plan)
                || (self.plays_planning_rules() && self.city_under_active_attack(g, pid, cid)))
        {
            return true;
        }
        let queued = g
            .cities
            .get(&cid)
            .is_some_and(|city| city.queue.first() == Some(item));
        if queued && Self::upkeep_item_mostly_paid(g, pid, cid, item) {
            return true;
        }
        let cost = if queued {
            0.0
        } else {
            spec.resource_cost.max(0.0) * units
        };
        self.fuel_income_allows(
            g,
            pid,
            unit,
            cost,
            spec.resource_maintenance.max(0.0),
            Some(cid),
        )
    }

    /// Journal, once a governor pass, each fuel a burner would now wait on.
    /// `production_value` prices items out silently, so this line shows the
    /// gene acting.
    pub(super) fn note_fuel_units_wait(&self, g: &Game, pid: usize) {
        if !self.fuel_units_wait_for_the_income
            || !self.journal().wants(crate::reasoning::Level::Decision)
        {
            return;
        }
        let fuels: BTreeSet<Name> = g
            .units
            .values()
            .filter(|unit| unit.owner == pid)
            .filter_map(|unit| {
                let spec = &g.rules.units[unit.kind];
                (spec.resource_maintenance > 0.0)
                    .then_some(spec.requires_resource)
                    .flatten()
            })
            .collect();
        for fuel in fuels {
            let (margin, [stock, income, power, committed]) =
                Self::fuel_income_margin(g, pid, fuel, 1.0, 1.0, None);
            if margin >= -1e-9 {
                continue;
            }
            let name = fuel.as_str();
            think!(self.journal(), Economy, Decision,
                "New {} burners wait for the income", name;
                "fuel-units-wait-for-the-income: {stock:.0} {name} and {income:+.0} a turn, less \
                 {power:.0} for power and {committed:.0} for the units fielded and queued, cannot \
                 carry one more for {FUEL_RUNWAY_TURNS:.0} turns and keep the {FUEL_HEALING_FLOOR:.0} \
                 a unit needs to heal");
        }
    }

    /// Hold fuel-starved units out of `BasicAi::cities` during
    /// `delegated_cities` so `production-first` seats obey
    /// `fuel-units-wait-for-the-income` the same way `advanced_production`
    /// does (Series 3 Game 5 p5 Khmer t217 Cullen queued an Oil-burning
    /// `destroyer` while 13 Oil units burned +9/turn income, which
    /// `advanced_production` immediately displaced at `-10000` on t218).
    ///
    /// Gated on `self.plays_planning_rules()` and
    /// `self.fuel_units_wait_for_the_income` so `AdvancedAi::legacy()`,
    /// frozen rival chairs, and runs with the gene off stay bit-identical.
    pub(super) fn reserve_delegated_fuel_production(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> Option<super::recovery_holds_the_muster::HeldProduction> {
        if !self.plays_planning_rules() || !self.fuel_units_wait_for_the_income {
            return None;
        }
        let fuel_units: Vec<Name> = g
            .rules
            .units
            .iter()
            .filter_map(|(&unit, spec)| {
                (spec.requires_resource.is_some()
                    && spec.resource_maintenance > 0.0
                    && spec
                        .tech
                        .is_none_or(|tech| g.players[pid].techs.contains(&tech)))
                .then_some(unit)
            })
            .collect();
        if fuel_units.is_empty() {
            return None;
        }
        let large_nobarb = self.large_no_barbarians_planning_game(g);
        let launched_non_domination = large_nobarb
            && self.active_victory_target(g) != Some(VictoryTarget::Domination)
            && plan.strategy != GrandStrategy::Recovery
            && (g.players[pid]
                .science_projects
                .contains("exoplanet_expedition")
                || Self::science_project_is_queued(g, pid, "exoplanet_expedition"));
        let mut idle_cities: Vec<u32> = g
            .player_city_ids(pid)
            .into_iter()
            .filter(|cid| g.cities[cid].queue.is_empty())
            .collect();
        if large_nobarb {
            // Allocate scarce per-turn fuel slots to the fastest producers first
            // so N simultaneous idle cities cannot each start a 3-Uranium/15-Gold
            // Giant Death Robot against a single-unit fuel runway (live S5 Game 2).
            idle_cities.sort_by_shared(|a, b| {
                g.city_yields(*b)
                    .production
                    .total_cmp(&g.city_yields(*a).production)
                    .then_with(|| a.cmp(b))
            });
        }
        let mut reserved_fuel: BTreeMap<Name, (f64, f64)> = BTreeMap::new();
        let mut additions: Vec<(u32, Vec<String>)> = Vec::new();
        for cid in idle_cities {
            let mut keys = Vec::new();
            let mut city_reserved: BTreeMap<Name, (f64, f64)> = BTreeMap::new();
            let safe_city = !Self::upkeep_city_threatened(g, cid, plan)
                && !self.city_under_active_attack(g, pid, cid);
            for &unit in &fuel_units {
                let item = Item::Unit { unit };
                if !g.can_produce(pid, cid, &item) {
                    continue;
                }
                if launched_non_domination
                    && unit == "giant_death_robot"
                    && (safe_city || Self::city_has_spaceport(g, cid))
                {
                    keys.push(Game::production_block_key(&item));
                    continue;
                }
                if !self.fuel_income_item(g, pid, cid, &item, plan) {
                    keys.push(Game::production_block_key(&item));
                    continue;
                }
                if large_nobarb && safe_city {
                    let spec = &g.rules.units[&unit];
                    if let Some(fuel) = spec.requires_resource {
                        if spec.promotion_class != "air_bomber"
                            && !self.fuel_gate_spares_the_gun(g, spec)
                        {
                            let (extra_cost, extra_upkeep) =
                                reserved_fuel.get(&fuel).copied().unwrap_or((0.0, 0.0));
                            let cost = spec.resource_cost.max(0.0);
                            let upkeep = spec.resource_maintenance.max(0.0);
                            if Self::fuel_income_margin(
                                g,
                                pid,
                                fuel,
                                extra_cost + cost,
                                extra_upkeep + upkeep,
                                Some(cid),
                            )
                            .0 < -1e-9
                            {
                                keys.push(Game::production_block_key(&item));
                            } else {
                                let entry = city_reserved.entry(fuel).or_insert((0.0, 0.0));
                                entry.0 = entry.0.max(cost);
                                entry.1 = entry.1.max(upkeep);
                            }
                        }
                    }
                }
            }
            for (fuel, (cost, upkeep)) in city_reserved {
                let entry = reserved_fuel.entry(fuel).or_insert((0.0, 0.0));
                entry.0 += cost;
                entry.1 += upkeep;
            }
            if !keys.is_empty() {
                additions.push((cid, keys));
            }
        }
        if additions.is_empty() {
            return None;
        }
        let previous = std::sync::Arc::clone(&g.blocked_production);
        let mut blocked = (*previous).clone();
        for (cid, keys) in additions {
            blocked.entry(cid).or_default().extend(keys);
        }
        g.replace_blocked_production(blocked);
        Some(previous)
    }

    pub(super) fn restore_delegated_fuel_production(
        g: &mut Game,
        held: Option<super::recovery_holds_the_muster::HeldProduction>,
    ) {
        if let Some(held) = held {
            g.replace_blocked_production((*held).clone());
        }
    }
}

#[cfg(test)]
mod tests;
