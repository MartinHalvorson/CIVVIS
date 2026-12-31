//! What a city builds next, for the baseline controller.
//!
//! `pick_item` chooses a city's next production: `next_build.rs` has the order
//! of its steps, and most of the items they build are here. They cover the
//! opening defence and the Settler book, recon and the front line (combined
//! arms, naval recon, siege support), the economic recovery items, and the
//! district and building items: the first Campus and its tiers, industry,
//! culture defence, the Plaza, housing (Granary, Aqueduct), amenities,
//! luxuries and the Builder backlog. When nothing else wins, it falls back to
//! a wonder. Gold is spent alongside it (`spend_gold`, the `buy_gold_*`
//! helpers), and so is the decision to add a Trader safely.
//!
//! Moved verbatim out of the main `impl BasicAi` block in `ai.rs`
//! (2026-11-05). Methods the rest of the controller calls are `pub(super)`;
//! the code is otherwise unchanged. `cities`, the city turn that calls
//! `pick_item`, stays in `ai.rs` for now because an open PR edits it.

use super::*;

mod next_build;
mod plaza_neighbors;
use crate::shared_sort::SharedSort;
use next_build::{Holdings, NextBuild};

impl BasicAi {
    /// Prefer a Native-quoted non-resort Campus site over a standing resort.
    /// `sites` already carries district legality; unquoted and all-resort
    /// choices retain the ordinary fallback, including repairable resorts.
    pub(super) fn culture_resort_site_is_displaced(
        g: &Game,
        cid: u32,
        district: Name,
        pos: Pos,
        sites: &[Pos],
    ) -> bool {
        if g.district_family(district) != "campus"
            || !sites.contains(&pos)
            || g.map.tiles.get(&pos).and_then(|tile| tile.improvement)
                != Some(crate::name!("seaside_resort"))
        {
            return false;
        }
        let Some(quoted) = g
            .host_district_plots
            .get(&cid)
            .and_then(|items| items.get(&district))
        else {
            return false;
        };
        quoted.contains(&pos)
            && sites.iter().any(|alternative| {
                quoted.contains(alternative)
                    && g.map.tiles.get(alternative).is_some_and(|tile| {
                        !tile.flooded
                            && !tile.submerged
                            && tile.improvement != Some(crate::name!("seaside_resort"))
                    })
            })
    }

    /// The strongest land recon unit this city can build right now.
    ///
    /// Ranked by movement first and strength second, because what this buys is
    /// tiles turned over per turn — a Scout that walks further finds a
    /// civilization sooner than a Ranger that fights better. Land only: the
    /// caller's trigger asks about unexplored *ground*, and a coastal city that
    /// answers a land-recon gap with a galley leaves the continent uncharted.
    pub(super) fn best_recon(&self, g: &Game, pid: usize, cid: u32) -> Option<String> {
        let mut best: Option<((f64, f64), String)> = None;
        for (name, spec) in &g.rules.units {
            // The same test `unit_doctrine` applies, read off the spec because
            // there is no unit yet to ask. `siege` is checked first there and
            // wins over the promotion class, so honour that order.
            if spec.class != "military"
                || matches!(spec.domain.as_deref(), Some("sea" | "air"))
                || spec.siege
                || spec.promotion_class != "recon"
            {
                continue;
            }
            if !g.can_produce(pid, cid, &Item::Unit { unit: *name }) {
                continue;
            }
            let rank = (spec.moves, spec.strength.max(spec.ranged_attack_strength()));
            if best.as_ref().map(|(b, _)| rank > *b).unwrap_or(true) {
                best = Some((rank, name.to_string()));
            }
        }
        best.map(|(_, n)| n)
    }

    pub(super) fn combined_arms_unit(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        melee: usize,
        ranged: usize,
    ) -> Option<String> {
        // Ranged units trade efficiently, but only melee units can take a
        // city. Alternate the strongest available unit in each role so an
        // advanced army never degenerates into an uncapturing firing line.
        // A walled enemy city is a wall problem, and only siege answers it.
        // Ask for that FIRST when one is in reach and the army has none, then
        // fall back to the ordinary melee/ranged alternation.
        let want_ranged = melee > ranged;
        self.best_military(g, pid, cid, Some(want_ranged))
            .or_else(|| self.best_military(g, pid, cid, None))
    }

    /// Price the additional body only when the governor already wants a unit
    /// in this role. It must still be contemporary, arrive promptly, and not
    /// replace the first full-range shooter or the army's chosen siege gun.
    fn scythian_training_alternative(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        ordinary: Name,
    ) -> Option<Name> {
        if !g.owns_civ_unique(pid, "Scythia") || g.has_scythian_training_copy(pid, ordinary) {
            return None;
        }
        let spec = &g.rules.units[&ordinary];
        if spec.class != "military"
            || spec.siege
            || matches!(spec.domain.as_deref(), Some("air" | "sea"))
            || g.player_city_ids(pid).into_iter().any(|city| {
                matches!(g.cities[&city].queue.first(), Some(Item::Unit { unit })
                    if g.has_scythian_training_copy(pid, *unit))
            })
        {
            return None;
        }
        let power =
            |spec: &crate::rules::UnitSpec| spec.strength.max(spec.ranged_attack_strength());
        let turns = |unit: Name| {
            g.host_production_turns(cid, &Item::Unit { unit })
                .unwrap_or_else(|| Self::unit_build_turns(g, pid, cid, unit.as_str()))
                .ceil()
                .max(1.0)
        };
        let ordinary_turns = turns(ordinary);
        let ordinary_power = power(spec);
        let ordinary_rate = ordinary_power / ordinary_turns;
        let maximum_delay = g.standard_duration(4).max(1) as f64;
        // An exposed city still needs its own full-range shooter. An intact
        // walled city has its own ranged strike, and an Archer within two
        // ordinary marches can cover it before even the original build.
        let city = &g.cities[&cid];
        let walls = g.city_max_wall_hp(city);
        let coverage = if city.hp >= 200 && walls > 0 && city.wall_hp >= walls {
            4
        } else {
            2
        };
        let existing_shooter = spec.has_ranged_attack()
            && g.player_unit_ids(pid).into_iter().any(|uid| {
                let unit = &g.units[&uid];
                let other = &g.rules.units[&unit.kind];
                unit.hp >= 50
                    && !other.siege
                    && other.has_ranged_attack()
                    && other.range >= spec.range
                    && g.wdist(unit.pos, city.pos) <= coverage
            });
        let mut best = None;
        let mut best_rate = ordinary_rate;
        for (unit, candidate) in &g.rules.units {
            let candidate_power = power(candidate);
            if !g.has_scythian_training_copy(pid, *unit)
                || candidate.class != "military"
                || candidate.has_ranged_attack() != spec.has_ranged_attack()
                || candidate_power + 5.0 < ordinary_power
                || (candidate.range < spec.range && !existing_shooter)
                || 2.0 * candidate.maintenance > g.players[pid].gold_per_turn.max(spec.maintenance)
                || !g.can_produce(pid, cid, &Item::Unit { unit: *unit })
            {
                continue;
            }
            let eta = turns(*unit);
            let rate = 2.0 * candidate_power / eta;
            if eta <= ordinary_turns + maximum_delay
                && eta < g.max_turns.saturating_sub(g.turn) as f64
                && rate > best_rate
            {
                best = Some(*unit);
                best_rate = rate;
            }
        }
        best
    }

    /// The sea's `recon_is_the_missing_arm`: no usable explorer, and water the
    /// empire has never seen. A hull trapped in a lake or linked to a Settler
    /// does not answer it. One free ship normally completes the arm; during a
    /// major naval war, retain a second eye so the fighting ship cannot make
    /// the unexplored world disappear from production's priorities.
    /// See `naval_recon`.
    /// Any version of the naval eye. See `naval_recon_2` and `naval_recon_3`.
    pub(crate) fn naval_recon_on(&self) -> bool {
        self.naval_recon || self.naval_recon_2 || self.naval_recon_3
    }

    pub(crate) fn naval_recon_is_the_missing_arm(&self, g: &Game, pid: usize) -> bool {
        if self.minor || self.barb || !self.naval_recon_on() {
            return false;
        }
        let mut has_coastal_city = false;
        let mut has_queued_ship = false;
        for city in g.cities.values() {
            if city.owner != pid || !Self::city_pos_is_coastal(g, city.pos) {
                continue;
            }
            has_coastal_city = true;
            if !has_queued_ship
                && city.queue.iter().any(|item| {
                    matches!(item,
                        Item::Unit { unit } | Item::Formation { unit, .. }
                            if g.rules.units.get(unit.as_str()).is_some_and(|spec| {
                                spec.class == "military" && spec.domain.as_deref() == Some("sea")
                            })
                    )
                })
            {
                has_queued_ship = true;
            }
        }
        if !has_coastal_city || !Self::unseen_water_remains(g, pid) {
            return false;
        }
        // Every hull and every city below asks about the same seas.
        let mut charts = super::naval::WaterwayCharts::new(g, pid);
        let mut arm_target: Option<usize> = None;
        let mut eyes = 0usize;
        for unit in g.units.values() {
            if unit.owner != pid || unit.linked_to.is_some() {
                continue;
            }
            let spec = &g.rules.units[unit.kind];
            if spec.class != "military" || spec.domain.as_deref() != Some("sea") {
                continue;
            }
            if Self::naval_recon_ship_can_chart_charted(g, unit.id, &mut charts) {
                eyes += 1;
                let target = *arm_target.get_or_insert_with(|| {
                    if self.naval_recon_2 {
                        // `NAVAL_RECON_WARTIME_ARM_MAX` is 2, so v2 always targets 2.
                        2
                    } else if self.naval_recon_major_war(g, pid) {
                        NAVAL_RECON_WARTIME_ARM_MAX
                    } else {
                        1
                    }
                });
                if eyes >= target {
                    return false;
                }
            }
        }
        if has_queued_ship {
            for city in g.cities.values() {
                if city.owner != pid || !Self::city_pos_is_coastal(g, city.pos) {
                    continue;
                }
                let queued_ships = city
                    .queue
                    .iter()
                    .filter(|item| {
                        matches!(item,
                            Item::Unit { unit } | Item::Formation { unit, .. }
                                if g.rules.units.get(unit.as_str()).is_some_and(|spec| {
                                    spec.class == "military" && spec.domain.as_deref() == Some("sea")
                                })
                        )
                    })
                    .count();
                if queued_ships > 0
                    && Self::city_has_naval_recon_launch_charted(g, city.id, &mut charts)
                {
                    eyes += queued_ships;
                    let target = *arm_target.get_or_insert_with(|| {
                        if self.naval_recon_2 {
                            2
                        } else if self.naval_recon_major_war(g, pid) {
                            NAVAL_RECON_WARTIME_ARM_MAX
                        } else {
                            1
                        }
                    });
                    if eyes >= target {
                        return false;
                    }
                }
            }
        }
        g.cities.values().any(|city| {
            city.owner == pid
                && Self::city_pos_is_coastal(g, city.pos)
                && Self::city_has_naval_recon_launch_charted(g, city.id, &mut charts)
        })
    }

    /// The cheapest ship this city can lay down. Exploration wants a hull
    /// that moves, not a broadside; the cost is the whole price of an eye.
    pub(crate) fn best_naval_recon(&self, g: &Game, pid: usize, cid: u32) -> Option<String> {
        if !Self::city_has_naval_recon_launch(g, pid, cid) {
            return None;
        }
        // `contact-fleet`: the faster hull, when it is in reach. See
        // `advanced/contact_fleet.rs`.
        if let Some(fast) = self.contact_fleet_fast_hull(g, pid, cid) {
            return Some(fast);
        }
        let mut best: Option<((i64, i64), String)> = None;
        for (name, spec) in &g.rules.units {
            if spec.class != "military" || spec.domain.as_deref() != Some("sea") {
                continue;
            }
            if !g.can_produce(pid, cid, &Item::Unit { unit: *name }) {
                continue;
            }
            let rank = (spec.cost as i64, -(spec.moves as i64));
            if best.as_ref().map(|(b, _)| rank < *b).unwrap_or(true) {
                best = Some((rank, name.to_string()));
            }
        }
        best.map(|(_, n)| n)
    }

    pub(super) fn siege_support_unit(&self, g: &Game, pid: usize, cid: u32) -> Option<String> {
        let walled_enemy = g
            .cities
            .values()
            .any(|city| city.wall_hp > 0 && g.is_at_war(pid, city.owner));
        if walled_enemy {
            let has_siege_gun = g.units.values().any(|unit| {
                unit.owner == pid && g.rules.units[unit.kind].promotion_class == "siege"
            }) || g.cities.values().filter(|c| c.owner == pid).any(|c| {
                matches!(c.queue.first(), Some(Item::Unit { unit })
                    if g.rules.units[*unit].promotion_class == "siege")
            });
            let has_range_support = g.units.values().any(|unit| {
                unit.owner == pid
                    && g.rules.units[unit.kind]
                        .effects
                        .get("adjacent_siege_range")
                        .is_some_and(|v| *v > 0.0)
            }) || g.cities.values().filter(|c| c.owner == pid).any(|c| {
                matches!(c.queue.first(), Some(Item::Unit { unit })
                    if g.rules.units[*unit]
                        .effects
                        .get("adjacent_siege_range")
                        .is_some_and(|v| *v > 0.0))
            });
            if has_siege_gun && !has_range_support {
                for unit in ["drone", "observation_balloon"] {
                    if g.can_produce(
                        pid,
                        cid,
                        &Item::Unit {
                            unit: Name::new(unit),
                        },
                    ) {
                        return Some(unit.to_string());
                    }
                }
            }
        }
        if !siege_support::has_attackers(g, pid) {
            return None;
        }
        for unit in ["siege_tower", "battering_ram"] {
            let useful = g.cities.values().any(|city| {
                city.wall_hp > 0
                    && g.is_at_war(pid, city.owner)
                    && g.city_allows_siege_support(city.id, unit)
            });
            if useful
                && g.can_produce(
                    pid,
                    cid,
                    &Item::Unit {
                        unit: Name::new(unit),
                    },
                )
            {
                return Some(unit.to_string());
            }
        }
        None
    }

    /// City-local counterpart used by production. With the gene off this is
    /// the old empire-wide decision; with it on, a threatened frontier cannot
    /// veto a safe origin or cause an unsafe city to build a Trader that then
    /// has to walk elsewhere.
    pub(crate) fn should_add_trader_in_city_for_controller(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        traders: usize,
    ) -> bool {
        if self.barbarian_tactics && self.solvency_first_trade_slot {
            Self::should_add_trader(g, pid, traders)
                && self.safe_trade_origin_for_controller(g, pid, cid)
        } else {
            self.should_add_trader_for_controller(g, pid, traders)
        }
    }

    pub(super) fn economic_recovery_item(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        traders: usize,
    ) -> Option<Item> {
        if let Some(defence) = self.barbarian_defense_item(g, pid, cid) {
            return Some(defence);
        }
        if self.should_add_trader_in_city_for_controller(g, pid, cid, traders) {
            let trader = Item::Unit {
                unit: crate::name!("trader"),
            };
            if g.can_produce(pid, cid, &trader) {
                return Some(trader);
            }
        }

        let profitable_building = g
            .rules
            .buildings
            .iter()
            .filter(|(_, spec)| spec.yields.gold > spec.maintenance)
            .filter(|(building, _)| {
                g.can_produce(
                    pid,
                    cid,
                    &Item::Building {
                        building: **building,
                    },
                )
            })
            .map(|(building, spec)| {
                let net_gold = spec.yields.gold - spec.maintenance;
                (
                    net_gold / spec.cost.max(1.0),
                    net_gold,
                    std::cmp::Reverse(spec.cost as i64),
                    std::cmp::Reverse(*building),
                    *building,
                )
            })
            .max_by(|left, right| {
                left.0
                    .partial_cmp(&right.0)
                    .unwrap()
                    .then_with(|| left.1.partial_cmp(&right.1).unwrap())
                    .then(left.2.cmp(&right.2))
                    .then(left.3.cmp(&right.3))
            })
            .map(|(_, _, _, _, building)| Item::Building { building });
        if profitable_building.is_some() {
            return profitable_building;
        }

        ["commercial_hub", "harbor"]
            .into_iter()
            .flat_map(|district| {
                g.district_sites(cid, Name::new(district))
                    .into_iter()
                    .map(move |pos| (district, pos))
            })
            .filter_map(|(district, pos)| {
                let item = Item::District {
                    district: Name::new(district),
                    pos,
                };
                g.can_produce(pid, cid, &item).then_some((
                    g.district_yields(Name::new(district), pos).gold,
                    std::cmp::Reverse(district),
                    std::cmp::Reverse(pos),
                    item,
                ))
            })
            .max_by(|left, right| {
                left.0
                    .partial_cmp(&right.0)
                    .unwrap()
                    .then(left.1.cmp(&right.1))
                    .then(left.2.cmp(&right.2))
            })
            .map(|(_, _, _, item)| item)
    }

    /// A deficit city that cannot build direct Gold infrastructure must still
    /// use its Production without making the deficit worse. The recovery pass
    /// used to return `None` in that case and bypass every ordinary fallback,
    /// leaving otherwise productive cities idle for dozens of turns. Prefer a
    /// useful zero-maintenance building, then a repeatable district project;
    /// both convert the turn into value without adding unit/building upkeep.
    pub(super) fn upkeep_free_recovery_item(&self, g: &Game, pid: usize, cid: u32) -> Option<Item> {
        let building = g
            .rules
            .buildings
            .iter()
            .filter(|(_, spec)| spec.maintenance <= f64::EPSILON)
            .filter_map(|(name, spec)| {
                let item = Item::Building { building: *name };
                if !g.can_produce(pid, cid, &item) {
                    return None;
                }
                let value = spec.yields.production * 5.0
                    + spec.yields.food * 3.0
                    + spec.yields.gold * 3.0
                    + spec.yields.science * 2.0
                    + spec.yields.culture * 2.0
                    + spec.yields.faith
                    + spec.housing * 3.0
                    + spec.amenity.max(0.0) * 4.0;
                (value > 0.0).then_some((
                    value / spec.cost.max(1.0),
                    value,
                    std::cmp::Reverse(*name),
                    item,
                ))
            })
            .max_by(|left, right| {
                left.0
                    .total_cmp(&right.0)
                    .then_with(|| left.1.total_cmp(&right.1))
                    .then(left.2.cmp(&right.2))
            })
            .map(|(_, _, _, item)| item);
        if building.is_some() {
            return building;
        }

        g.rules
            .projects
            .iter()
            .filter(|(project, spec)| {
                spec.repeatable
                    && !matches!(
                        project.as_str(),
                        "lagrange_laser_station"
                            | "terrestrial_laser_station"
                            | "cothon_capital_move"
                    )
                    // Nobody has priced a leader's own project.
                    && spec.leader.is_none()
            })
            .filter(|(project, _)| !self.nuclear_project_barred(project.as_str()))
            .filter_map(|(project, spec)| {
                let item = Item::Project { project: *project };
                if !g.can_produce(pid, cid, &item) {
                    return None;
                }
                // These yields accrue each turn as a percentage of Production,
                // not only on completion. A cheap loyalty project cannot repair
                // a deficit, and must not win an alphabetical tie over research.
                let gold = spec.ongoing_yields.get("gold").copied().unwrap_or(0.0);
                let output = spec
                    .ongoing_yields
                    .iter()
                    .map(|(yield_type, value)| {
                        let weight = match yield_type.as_str() {
                            "production" => 5.0,
                            "food" | "gold" => 3.0,
                            "science" | "culture" => 2.0,
                            _ => 1.0,
                        };
                        value.max(0.0) * weight
                    })
                    .sum::<f64>();
                let cost = g.item_cost_for_city(pid, cid, &item);
                let points = spec.completion_gpp.values().sum::<f64>() / cost.max(1.0);
                Some((gold, output, points, cost, *project, item))
            })
            .max_by(|left, right| {
                left.0
                    .total_cmp(&right.0)
                    .then_with(|| left.1.total_cmp(&right.1))
                    .then_with(|| left.2.total_cmp(&right.2))
                    .then_with(|| right.3.total_cmp(&left.3))
                    .then_with(|| right.4.cmp(&left.4))
            })
            .map(|(_, _, _, _, _, item)| item)
    }

    fn minor_district_item(g: &Game, pid: usize, cid: u32) -> Option<Item> {
        let family = Self::minor_district_family(g, pid);
        if g.city_has_district_family(&g.cities[&cid], Name::new(family)) {
            return None;
        }
        let district = Self::civ_district(g, pid, family);
        g.district_sites(cid, district)
            .into_iter()
            .filter_map(|pos| {
                let item = Item::District { district, pos };
                g.can_produce(pid, cid, &item).then_some((
                    g.district_yields(district, pos).total(),
                    std::cmp::Reverse(pos),
                    item,
                ))
            })
            .max_by(|left, right| {
                left.0
                    .total_cmp(&right.0)
                    .then_with(|| left.1.cmp(&right.1))
            })
            .map(|(_, _, item)| item)
    }

    /// `nuclear-goal-needs-a-launcher`: whether `project` is a nuclear
    /// project the base picker leaves alone. Always false with the gene off.
    pub(crate) fn nuclear_project_barred(&self, project: &str) -> bool {
        self.nuclear_goal_needs_a_launcher
            && matches!(
                project,
                "manhattan_project"
                    | "operation_ivy"
                    | "build_nuclear_device"
                    | "build_thermonuclear_device"
            )
    }

    /// What `cid` builds next. The city loop counts the seat's units again after every item
    /// it selects, and the diagnostic binary asks the same question with counts of its own.
    #[allow(clippy::too_many_arguments)]
    pub fn pick_item(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        n_cities: usize,
        settlers: usize,
        builders: usize,
        traders: usize,
        siege_support: usize,
        military: usize,
        melee: usize,
        ranged: usize,
    ) -> Option<Item> {
        let has = Holdings {
            cities: n_cities,
            settlers,
            builders,
            traders,
            siege_support,
            military,
            melee,
            ranged,
        };
        let item = NextBuild::new(self, g, pid, cid, has).choose()?;
        // The threatened-city and barbarian branches can answer before the
        // ordinary military floor. Price the second training body on the
        // actual queue selection, where all of those paths meet. Neither a
        // gold purchase nor a nomination of the first exposed shooter changes.
        if let Item::Unit { unit } = item {
            return Some(Item::Unit {
                unit: self
                    .scythian_training_alternative(g, pid, cid, unit)
                    .unwrap_or(unit),
            });
        }
        let Item::District { district, pos } = item else {
            return Some(item);
        };
        if !self.preserve_culture_resort_sites {
            return Some(item);
        }
        let sites = g.district_sites(cid, district);
        if !Self::culture_resort_site_is_displaced(g, cid, district, pos, &sites) {
            return Some(item);
        }
        // Apply after every production priority, including forced Campus picks.
        let quoted = &g.host_district_plots[&cid][&district];
        let alternative = sites
            .iter()
            .copied()
            .filter(|pos| {
                quoted.contains(pos)
                    && g.map.tiles.get(pos).is_some_and(|tile| {
                        !tile.flooded
                            && !tile.submerged
                            && tile.improvement != Some(crate::name!("seaside_resort"))
                    })
            })
            .filter(|pos| {
                g.can_produce(
                    pid,
                    cid,
                    &Item::District {
                        district,
                        pos: *pos,
                    },
                )
            })
            .max_by(|a, b| {
                g.district_yields(district, *a)
                    .total()
                    .total_cmp(&g.district_yields(district, *b).total())
                    .then(a.cmp(b))
            });
        Some(alternative.map_or(item, |pos| Item::District { district, pos }))
    }

    /// The repeatable projects `cid` can run, the fallback's choice first:
    /// cheapest, then the one that feeds the seat's goal (`goal_project`), then
    /// by name, with one that does nothing for the city last.
    ///
    /// District projects cost the same, so the name decided and
    /// `bread_and_circuses` leads the alphabet. Three computer seats in four
    /// live games of 2026-12-24 ran it 803 times, and all 114 starts replayed
    /// from them were this choice, not a scored one. A city offered it is
    /// nearly always loyal: 4,334 of 4,342 city-turns in three such games.
    pub(super) fn fallback_projects(&self, g: &Game, pid: usize, cid: u32) -> Vec<Item> {
        let loyal = Self::loyalty_is_safe(g, &g.cities[&cid]);
        // Cost and label taken once per candidate: the comparator used to
        // re-derive both, and its tiebreak built two Debug strings for
        // every comparison the sort made.
        let mut ranked: Vec<(bool, bool, f64, String, Item)> = g
            .rules
            .projects
            .iter()
            .filter(|(project, spec)| {
                spec.repeatable
                    && spec.consumes_buildings.is_empty()
                    && !matches!(
                        project.as_str(),
                        "lagrange_laser_station"
                            | "terrestrial_laser_station"
                            | "cothon_capital_move"
                    )
                    // Nobody has priced a leader's own project.
                    && spec.leader.is_none()
                    // When Diplomatic Victory is off (e.g. CPL tournament
                    // rules), never pick `carbon_recapture`, pure DVP
                    // competition projects (`send_aid`, military aid, Climate
                    // Accords), or off-lane World Games / Space Station
                    // projects in fallback — they pay zero victory value and
                    // would otherwise steal dozens of late-game core builds.
                    && (g.victory_conditions.diplomatic || project.as_str() != "carbon_recapture")
                    && (g.victory_conditions.diplomatic
                        || !spec.requires_host_competition()
                        || spec.host_competition_kinds().any(|kind| match kind {
                            "EMERGENCY_SEND_AID"
                            | "EMERGENCY_SEND_MILITARY_AID"
                            | "EMERGENCY_CLIMATE_ACCORDS" => false,
                            "EMERGENCY_WORLD_GAMES" => {
                                self.goal_project == Some("theater_square_festival")
                            }
                            "EMERGENCY_SPACE_STATION" => {
                                self.goal_project == Some("campus_research_grants")
                            }
                            _ => true,
                        }))
            })
            .filter(|(project, _)| !self.nuclear_project_barred(project.as_str()))
            .map(|(project, _)| (*project, Item::Project { project: *project }))
            .filter(|(_, item)| g.can_produce(pid, cid, item))
            // Cheaper than a district project late in the game, so a plant
            // changed fuel turn after turn. See `reactor_fuel.rs`.
            .filter(|(project, item)| {
                AdvancedAi::reactor_switch_target(project.as_str()).is_none_or(|fuel| {
                    !AdvancedAi::reactor_switch_gains_nothing(g, pid, &g.cities[&cid], item, fuel)
                })
            })
            .map(|(project, item)| {
                let idle = loyal && project == "bread_and_circuses";
                let off_goal = self.goal_project != Some(project.as_str());
                let cost = g.item_cost_for(pid, &item);
                (idle, off_goal, cost, format!("{item:?}"), item)
            })
            .collect();
        ranked.sort_by_shared(|a, b| {
            a.0.cmp(&b.0)
                .then_with(|| a.1.cmp(&b.1))
                .then_with(|| a.2.total_cmp(&b.2))
                .then_with(|| a.3.cmp(&b.3))
        });
        ranked.into_iter().map(|(.., item)| item).collect()
    }

    /// Whether `city` stands at full loyalty and is losing none, so that a
    /// project that adds loyalty has nothing to add.
    pub(super) fn loyalty_is_safe(g: &Game, city: &crate::game::City) -> bool {
        100.0 - city.loyalty < 5.0 && g.city_loyalty_per_turn(city) >= -f64::EPSILON
    }

    /// Every ordinary building `cid` can start, each with the price the
    /// cheapest-first fallback ranks it by.
    fn fallback_buildings(&self, g: &Game, pid: usize, cid: u32) -> Vec<(i64, Name)> {
        g.rules
            .buildings
            .iter()
            .filter(|(b, s)| {
                !self.fossil_power_excluded(&Item::Building { building: **b })
                    && g.can_produce(pid, cid, &Item::Building { building: **b })
                    && !Self::flood_barrier_saves_nothing(g, cid, s)
            })
            .map(|(b, s)| {
                // The table's 80 is a Flood Barrier's price for one tile at the
                // lowest sea: it stood ahead of a Library while costing 1,120.
                let cost = if Self::holds_back_the_sea(s) {
                    g.item_cost_for_city(pid, cid, &Item::Building { building: *b })
                } else {
                    s.cost
                };
                (cost as i64, *b)
            })
            .collect()
    }

    fn holds_back_the_sea(spec: &crate::rules::BuildingSpec) -> bool {
        spec.effects
            .get("protect_coastal_lowlands")
            .copied()
            .unwrap_or(0.0)
            > 0.0
    }

    /// A Flood Barrier with no District and no Wonder left to save.
    ///
    /// The sea takes neither the City Center nor a tile twice, and the barrier
    /// is charged for both, once to build and again every turn. All nine that
    /// CIVVIS seats finished in 64 live games guarded nothing: six stood in
    /// cities whose only dry lowland was the City Center (5,760 production and
    /// 8 Gold a turn for each tile), three guarded bare land.
    fn flood_barrier_saves_nothing(g: &Game, cid: u32, spec: &crate::rules::BuildingSpec) -> bool {
        let city = &g.cities[&cid];
        Self::holds_back_the_sea(spec)
            && !city.owned_tiles.iter().any(|pos| {
                *pos != city.pos
                    && g.map.get(*pos).is_some_and(|tile| {
                        tile.coastal_lowland > 0
                            && !tile.submerged
                            && (tile.district.is_some() || tile.wonder.is_some())
                    })
            })
    }

    fn culture_museum_digger(&self, g: &Game, pid: usize, cid: u32) -> Option<Item> {
        if !(self.digs_one_museum || self.dig_museums_wanted > 0)
            || self.minor
            || self.barb
            || self.plan_threatened_city == Some(cid)
            || g.at_war_with_a_major(pid)
        {
            return None;
        }
        // Reuse the physical-person planner's empty-slot, one-digger,
        // nearby-owned-land-site, local safety and production-budget checks.
        self.live_artifact_activation_digger(g, pid, cid)
    }

    /// A generic fallback has no strategic reason to walk the whole Wonder
    /// catalogue after Firaxis has already refused one in this city. The
    /// mirror's `blocked_wonders` feedback is live-only, so ordinary games
    /// retain their existing cheapest-legal-Wonder behavior.
    pub(super) fn fallback_wonder(g: &Game, pid: usize, cid: u32) -> Option<Item> {
        let host_refused_a_wonder_here = g
            .blocked_wonders
            .get(&cid)
            .is_some_and(|wonders| !wonders.is_empty());
        if host_refused_a_wonder_here {
            None
        } else {
            Self::cheapest_available_wonder(g, pid, cid)
        }
    }

    /// Delegated-seat fallback Wonder selection when an explicit goal project
    /// is active: skips dead religion-founding wonders (e.g. Stonehenge once we
    /// already founded a religion or all Prophets are claimed), dead Statue of
    /// Liberty when Diplomatic Victory is off, off-lane fallback Wonders for
    /// Science-goal seats (`campus_research_grants`), and (when
    /// `filter_religion_wonders` is lent on large No-Barbarians planning
    /// boards) off-lane Wonders for Religion-goal seats (`holy_site_prayers`)
    /// so idle Holy Site cities fall through to Faith prayers instead of
    /// building generic Wonders.
    pub(super) fn fallback_wonder_for_goal(
        g: &Game,
        pid: usize,
        cid: u32,
        goal_project: Option<&'static str>,
        filter_religion_wonders: bool,
    ) -> Option<Item> {
        let Some(goal) = goal_project else {
            return Self::fallback_wonder(g, pid, cid);
        };
        let host_refused_a_wonder_here = g
            .blocked_wonders
            .get(&cid)
            .is_some_and(|wonders| !wonders.is_empty());
        if host_refused_a_wonder_here {
            return None;
        }
        let prophets_closed =
            g.players[pid].religion.is_some() || g.religions_founded() >= g.max_religions();
        let science_goal = goal == "campus_research_grants";
        let religion_goal = filter_religion_wonders && goal == "holy_site_prayers";
        let late_religion_prayers_focus = religion_goal
            && g.players[pid].religion.is_some()
            && g.players[pid].civics.contains(&crate::name!("theology"))
            && g.world_era >= 4;
        Self::available_wonders(g, pid, cid)
            .into_iter()
            .filter(|item| {
                let Item::Wonder { wonder, .. } = item else {
                    return false;
                };
                let Some(spec) = g.rules.wonders.get(wonder) else {
                    return false;
                };
                if prophets_closed
                    && spec
                        .effects
                        .get("religion_founding_site")
                        .is_some_and(|v| *v > 0.0)
                {
                    return false;
                }
                if !g.victory_conditions.diplomatic && *wonder == "statue_of_liberty" {
                    return false;
                }
                if religion_goal {
                    let core_religion_multiplier = spec.effects.iter().any(|(k, v)| {
                        *v > 0.0
                            && matches!(
                                k.as_str(),
                                "religious_spread_charges"
                                    | "apostles"
                                    | "guru_adjacent_religious_strength"
                            )
                    });
                    if late_religion_prayers_focus {
                        return core_religion_multiplier;
                    }
                    return core_religion_multiplier
                        || spec.effects.iter().any(|(k, v)| {
                            *v > 0.0
                                && matches!(
                                    k.as_str(),
                                    "religion_founding_site"
                                        | "gurus"
                                        | "regional_faith"
                                        | "city_faith_pct"
                                        | "suzerain_type_city_bonus_pct"
                                        | "suzerain_type_empire_bonus_pct"
                                        | "wildcard_policy_slots"
                                        | "economic_policy_slots"
                                        | "diplomatic_policy_slots"
                                )
                        });
                }
                if !science_goal {
                    return true;
                }
                spec.yields.science > 0.0
                    || spec.amenity >= 2.0
                    || spec.effects.iter().any(|(k, v)| {
                        *v > 0.0
                            && matches!(
                                k.as_str(),
                                "city_science_pct"
                                    | "empire_science_pct"
                                    | "city_production_pct"
                                    | "empire_production_pct"
                                    | "city_mine_quarry_production"
                                    | "space_race_production"
                                    | "space_race_production_pct"
                                    | "free_random_techs"
                                    | "suzerain_type_city_bonus_pct"
                                    | "suzerain_type_empire_bonus_pct"
                                    | "wildcard_policy_slots"
                                    | "economic_policy_slots"
                                    | "great_engineer_charges"
                                    | "builder_charges"
                                    | "free_builder"
                            )
                    })
            })
            .min_by(|left, right| {
                g.item_cost_for_city(pid, cid, left)
                    .total_cmp(&g.item_cost_for_city(pid, cid, right))
                    .then_with(|| format!("{left:?}").cmp(&format!("{right:?}")))
            })
    }

    /// See `campus_before_harbor`: this city's first Campus at its best site,
    /// when the empire can build one here, the city holds none and none is
    /// already queued in it, and the city would finish it within
    /// [`Self::FIRST_CAMPUS_MAX_TURNS`]. `None` otherwise.
    pub(crate) fn first_campus_item(g: &Game, pid: usize, cid: u32) -> Option<Item> {
        Self::first_campus_item_with_budget(g, pid, cid, Self::FIRST_CAMPUS_MAX_TURNS)
    }

    /// First Campus with an explicit build-time budget. Other district
    /// callers retain their existing fifteen-turn limit.
    pub(crate) fn first_campus_item_with_budget(
        g: &Game,
        pid: usize,
        cid: u32,
        max_turns: f64,
    ) -> Option<Item> {
        Self::first_district_item_with_budget(g, pid, cid, "campus", max_turns)
    }

    /// See `prophet_race_takes_a_district_slot`: `item` unless it is a Campus
    /// or a Theater Square while the race is open, a slot is left, and no
    /// city of the empire holds or is building a Holy Site; then this city's
    /// Holy Site, where one is buildable within `FIRST_CAMPUS_MAX_TURNS`.
    pub(crate) fn race_takes_the_district_slot(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        item: Item,
    ) -> Item {
        let specialty = matches!(
            &item,
            Item::District { district, .. }
                if matches!(g.district_family(*district).as_str(), "campus" | "theater_square")
        );
        if !specialty
            || !self.prophet_race_takes_a_district_slot
            || !self.race_open_without_a_site(g, pid)
        {
            return item;
        }
        match Self::first_district_item(g, pid, cid, "holy_site") {
            Some(holy_site) => {
                think!(self.journal, Cities, Decision,
                       "{} opens a Holy Site in its {} slot", g.cities[&cid].name,
                       match &item {
                           Item::District { district, .. } => plain(district.as_str()),
                           _ => String::new(),
                       };
                       "the Great Prophet race is open with {} of {} religions founded, \
                        and the empire holds no Holy Site",
                       g.religions_founded(), g.max_religions());
                holy_site
            }
            None => item,
        }
    }

    /// Whether the Great Prophet race is open to this seat
    /// (`enter-the-prophet-race-2`), a slot is left, and no city of the
    /// empire holds or is building a Holy Site.
    fn race_open_without_a_site(&self, g: &Game, pid: usize) -> bool {
        self.enter_prophet_race
            && !self.skip_prophet_race
            && g.players[pid].religion.is_none()
            && g.religions_founded() < g.max_religions()
            && !g.cities.values().any(|other| {
                other.owner == pid
                    && (g.city_has_district_family(other, crate::name!("holy_site"))
                        || matches!(
                            other.queue.first(),
                            Some(Item::District { district, .. })
                                if g.district_family(*district) == "holy_site"
                        ))
            })
    }

    /// `prophet-race-takes-a-district-slot-2`: while the race is open
    /// without a site, the city of the empire that builds its Holy Site in
    /// the fewest turns, with that site; ties go to the lower city id.
    /// `None` when the race is closed or no city can build one within
    /// `FIRST_CAMPUS_MAX_TURNS`.
    pub(super) fn race_site_city(&self, g: &Game, pid: usize) -> Option<(u32, Item)> {
        // One memo for the whole sweep; see `Game::query_memo`.
        let _memo = g.query_memo();
        if !self.race_open_without_a_site(g, pid) {
            return None;
        }
        g.player_city_ids(pid)
            .into_iter()
            .filter_map(|city| {
                let item = Self::first_district_item(g, pid, city, "holy_site")?;
                let turns = g.host_production_turns(city, &item).unwrap_or_else(|| {
                    g.item_cost_for(pid, &item) / g.city_yields(city).production.max(0.5)
                });
                Some((turns, city, item))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))
            .map(|(_, city, item)| (city, item))
    }

    /// See `front_weighted_floor`: turns for `cid` to build `unit` and walk it
    /// to `objective` in a straight line at the unit's speed.
    fn front_arrival_turns(g: &Game, pid: usize, cid: u32, unit: &str, objective: Pos) -> f64 {
        let moves = g
            .rules
            .units
            .get(&Name::new(unit))
            .map_or(2.0, |spec| spec.moves)
            + Self::land_movement_bonus(g, pid);
        Self::unit_build_turns(g, pid, cid, unit)
            + g.wdist(g.cities[&cid].pos, objective) as f64 / moves.max(1.0)
    }

    /// The movement our land soldiers carry beyond their spec, read from the
    /// standing army (`Game::unit_max_moves`, the host's own figure on the
    /// live board): the least extra any land military unit on land shows,
    /// so a road or a promotion on one unit does not inflate it. Gran
    /// Colombia's Ejército Patriota reads +1. Zero with no such unit.
    fn land_movement_bonus(g: &Game, pid: usize) -> f64 {
        g.player_unit_ids(pid)
            .into_iter()
            .filter_map(|uid| {
                let unit = &g.units[&uid];
                let spec = g.rules.units.get(&unit.kind)?;
                (spec.class == "military"
                    && spec.domain.as_deref().is_none_or(|domain| domain == "land")
                    && !g
                        .map
                        .get(unit.pos)
                        .is_some_and(|tile| g.rules.is_water(tile)))
                .then(|| (g.unit_max_moves(uid) - spec.moves).max(0.0))
            })
            .min_by(|a, b| a.partial_cmp(b).unwrap())
            .unwrap_or(0.0)
            .min(2.0)
    }

    /// See `front_weighted_floor`: whether another city of ours that can build
    /// `unit` would put it at `objective` at least `FRONT_ARRIVAL_MARGIN`
    /// standard turns before `cid` would.
    pub(crate) fn another_city_arrives_sooner(
        g: &Game,
        pid: usize,
        cid: u32,
        unit: &str,
        objective: Pos,
    ) -> bool {
        let item = Item::Unit {
            unit: Name::new(unit),
        };
        let ours = Self::front_arrival_turns(g, pid, cid, unit, objective);
        let margin = g.standard_duration(FRONT_ARRIVAL_MARGIN) as f64;
        g.player_city_ids(pid).into_iter().any(|other| {
            other != cid
                && g.can_produce(pid, other, &item)
                && Self::front_arrival_turns(g, pid, other, unit, objective) + margin < ours
        })
    }

    /// A lobby of four or more majors with Diplomatic Victory open is won there,
    /// around turn 180 at Online speed and before Science can pay: 93 in 100 of
    /// its wins over 6,668 games. `campus_before_the_army_2` stands aside in
    /// one. Over 202,588 games it cost a seat 1.19 points of win rate there
    /// (z -8.7) and earned 0.4 with Diplomacy closed.
    pub(crate) fn diplomacy_settles_the_game(g: &Game) -> bool {
        g.victory_conditions.diplomatic
            && g.players.iter().filter(|player| player.is_major()).count() >= 4
    }

    /// See `campus_before_the_army`: this city's first Campus, else the
    /// Library of the Campus it holds, from three cities on and while fewer
    /// than one city in two has a Campus or a Library first in its queue, so
    /// the floor keeps the other half.
    pub(crate) fn campus_before_the_army_item(
        g: &Game,
        pid: usize,
        cid: u32,
        n_cities: usize,
        chain: bool,
    ) -> Option<Item> {
        if n_cities < Self::CAPITAL_CAMPUS_MIN_CITIES {
            return None;
        }
        let in_flight = g
            .player_city_ids(pid)
            .iter()
            .filter(|city| match g.cities[city].queue.first() {
                Some(Item::District { district, .. }) => g.district_family(*district) == "campus",
                Some(Item::Building { building }) => {
                    g.rules.buildings.get(building).is_some_and(|spec| {
                        (chain || spec.requires.is_empty())
                            && spec
                                .district
                                .is_some_and(|district| g.district_family(district) == "campus")
                    })
                }
                _ => false,
            })
            .count();
        if in_flight >= n_cities.div_ceil(2) {
            return None;
        }
        Self::first_campus_item(g, pid, cid)
            .or_else(|| Self::campus_library_item(g, pid, cid))
            .or_else(|| chain.then(|| Self::campus_tier_item(g, pid, cid)).flatten())
    }

    /// The slowest a city may build a Workshop or Factory under
    /// `industry_before_the_army`: a Workshop is 195 production, three times
    /// a first Campus's price on the live board.
    const INDUSTRY_BUILDING_MAX_TURNS: f64 = 20.0;

    /// Net Gold a turn below which `industry_before_the_army_2` leaves the
    /// chain alone: a zone and its Workshop cost two Gold a turn in upkeep,
    /// a Factory two more.
    pub(super) const INDUSTRY_MIN_GOLD_PER_TURN: f64 = 5.0;

    /// The next building of the Industrial Zone this city holds: its
    /// Workshop, else its Factory where no standing own Factory already
    /// reaches the city, each within `INDUSTRY_BUILDING_MAX_TURNS`. `None`
    /// for a city without a zone.
    pub(crate) fn industry_building_item(g: &Game, pid: usize, cid: u32) -> Option<Item> {
        let city = g.cities.get(&cid)?;
        if !g.city_has_district_family(city, crate::name!("industrial_zone")) {
            return None;
        }
        let within = |item: &Item| {
            g.host_production_turns(cid, item).unwrap_or_else(|| {
                g.item_cost_for(pid, item) / g.city_yields(cid).production.max(0.5)
            }) <= Self::INDUSTRY_BUILDING_MAX_TURNS
        };
        if let Some(workshop) = Self::civ_building(g, pid, cid, "workshop") {
            return within(&workshop).then_some(workshop);
        }
        let factory = Self::civ_building(g, pid, cid, "factory")?;
        let reached = g.cities.values().any(|other| {
            other.owner == pid
                && other.buildings.iter().any(|building| {
                    g.rules.buildings.get(building).is_some_and(|spec| {
                        spec.regional_range > 0
                            && spec.replaces.unwrap_or(*building) == "factory"
                            && g.wdist(other.pos, city.pos) <= spec.regional_range
                    })
                })
        });
        (!reached && within(&factory)).then_some(factory)
    }

    /// Whether `exclude_fossil_power` refuses this item: a Coal or Oil Power
    /// Plant while the flag stands. The Nuclear plant emits nothing.
    pub(crate) fn fossil_power_excluded(&self, item: &Item) -> bool {
        self.exclude_fossil_power
            && matches!(item, Item::Building { building }
                if matches!(building.as_str(), "coal_power_plant" | "oil_power_plant"))
    }

    /// The fewest own cities an `industrial_hub` zone must reach.
    pub(super) const INDUSTRIAL_HUB_MIN_REACH: usize = 3;

    /// The slowest the hub city may build its zone or a hub building.
    const INDUSTRIAL_HUB_MAX_TURNS: f64 = 25.0;

    /// Fuel a power plant burns, in the order `industrial_hub` tries them,
    /// and the stockpile that must stand before one is built.
    const INDUSTRIAL_HUB_PLANTS: [(&'static str, &'static str); 3] = [
        ("coal_power_plant", "coal"),
        ("oil_power_plant", "oil"),
        ("nuclear_power_plant", "uranium"),
    ];
    const INDUSTRIAL_HUB_MIN_FUEL: f64 = 5.0;

    /// See `industrial_hub`: the hub city's next item. The hub is the own
    /// city whose standing zone reaches the most own cities; with none
    /// reaching `INDUSTRIAL_HUB_MIN_REACH`, the city whose best zone site
    /// would reach the most (then the more productive) opens one there.
    pub(crate) fn industrial_hub_item(g: &Game, pid: usize, cid: u32) -> Option<Item> {
        // One memo for the whole sweep; see `Game::query_memo`.
        let _memo = g.query_memo();
        let range = g
            .rules
            .buildings
            .get(&crate::name!("factory"))
            .map_or(6, |spec| spec.regional_range);
        let own: Vec<&crate::game::City> = g.cities.values().filter(|c| c.owner == pid).collect();
        if own.len() < Self::INDUSTRIAL_HUB_MIN_REACH {
            return None;
        }
        let reach = |pos: Pos| own.iter().filter(|c| g.wdist(pos, c.pos) <= range).count();
        let zone_of = |city: &crate::game::City| {
            city.districts
                .iter()
                .find(|(district, _)| g.district_family(**district) == "industrial_zone")
                .map(|(_, pos)| *pos)
        };
        let production = |city: &crate::game::City| g.city_yields(city.id).production;
        let within = |item: &Item| {
            g.host_production_turns(cid, item).unwrap_or_else(|| {
                g.item_cost_for(pid, item) / g.city_yields(cid).production.max(0.5)
            }) <= Self::INDUSTRIAL_HUB_MAX_TURNS
        };
        let hub = own
            .iter()
            .filter_map(|city| zone_of(city).map(|pos| (*city, reach(pos))))
            .filter(|(_, reached)| *reached >= Self::INDUSTRIAL_HUB_MIN_REACH)
            .max_by(|a, b| {
                a.1.cmp(&b.1)
                    .then(production(a.0).total_cmp(&production(b.0)))
                    .then(b.0.id.cmp(&a.0.id))
            })
            .map(|(city, _)| city.id);
        if let Some(hub) = hub {
            if hub != cid {
                return None;
            }
            if let Some(workshop) = Self::civ_building(g, pid, cid, "workshop") {
                return within(&workshop).then_some(workshop);
            }
            if g.players[pid].gold_per_turn < 0.0 {
                return None;
            }
            if let Some(factory) = Self::civ_building(g, pid, cid, "factory") {
                return within(&factory).then_some(factory);
            }
            return Self::INDUSTRIAL_HUB_PLANTS
                .iter()
                .find_map(|(plant, fuel)| {
                    if g.strategic_stockpile(pid, Name::new(fuel)) < Self::INDUSTRIAL_HUB_MIN_FUEL {
                        return None;
                    }
                    Self::civ_building(g, pid, cid, plant).filter(within)
                });
        }
        // No hub yet: the city whose best site reaches the most opens one.
        let zone = Self::civ_district(g, pid, "industrial_zone");
        let spec = g.rules.districts.get(&zone)?;
        let unlocked = spec
            .tech
            .as_ref()
            .is_none_or(|tech| g.players[pid].techs.contains(tech))
            && spec
                .civic
                .as_ref()
                .is_none_or(|civic| g.players[pid].civics.contains(civic));
        if !unlocked {
            return None;
        }
        let best_site = |city: &crate::game::City| {
            g.district_sites(city.id, Name::new(zone.as_str()))
                .into_iter()
                .map(|pos| (pos, reach(pos), g.district_yields(zone, pos).production))
                .max_by(|a, b| a.1.cmp(&b.1).then(a.2.total_cmp(&b.2)).then(b.0.cmp(&a.0)))
        };
        let (designated, pos, reached) = own
            .iter()
            .filter_map(|city| best_site(city).map(|(pos, reached, _)| (*city, pos, reached)))
            .max_by(|a, b| {
                a.2.cmp(&b.2)
                    .then(production(a.0).total_cmp(&production(b.0)))
                    .then(b.0.id.cmp(&a.0.id))
            })?;
        if designated.id != cid || reached < Self::INDUSTRIAL_HUB_MIN_REACH {
            return None;
        }
        let item = Item::District {
            district: zone,
            pos,
        };
        (g.can_produce(pid, cid, &item) && within(&item)).then_some(item)
    }

    /// See `industry_before_the_army`: this city's Workshop, else its Factory
    /// where no standing Factory reaches it, else its first Industrial Zone,
    /// from three cities on and while fewer than one city in three has the
    /// zone's family first in its queue.
    pub(crate) fn industry_before_the_army_item(
        g: &Game,
        pid: usize,
        cid: u32,
        n_cities: usize,
        reserve: bool,
    ) -> Option<Item> {
        if n_cities < Self::CAPITAL_CAMPUS_MIN_CITIES
            || (reserve && g.players[pid].gold_per_turn < Self::INDUSTRY_MIN_GOLD_PER_TURN)
        {
            return None;
        }
        let industrial = |district: Name| g.district_family(district) == "industrial_zone";
        let in_flight = g
            .player_city_ids(pid)
            .iter()
            .filter(|city| match g.cities[city].queue.first() {
                Some(Item::District { district, .. }) => industrial(*district),
                Some(Item::Building { building }) => g
                    .rules
                    .buildings
                    .get(building)
                    .is_some_and(|spec| spec.district.is_some_and(industrial)),
                _ => false,
            })
            .count();
        if in_flight >= n_cities.div_ceil(3) {
            return None;
        }
        let city = g.cities.get(&cid)?;
        let within = |item: &Item, cap: f64| {
            g.host_production_turns(cid, item).unwrap_or_else(|| {
                g.item_cost_for(pid, item) / g.city_yields(cid).production.max(0.5)
            }) <= cap
        };
        if g.city_has_district_family(city, crate::name!("industrial_zone")) {
            return Self::industry_building_item(g, pid, cid);
        }
        // The Campus comes first: a city that can open one and has not
        // leaves its next district to `campus_before_the_army_2`.
        if Self::first_campus_item(g, pid, cid).is_some() {
            return None;
        }
        // Version 2: and a city without its Theater keeps a slot for one.
        if reserve && !g.city_has_district_family(city, crate::name!("theater_square")) {
            let built = city
                .districts
                .keys()
                .filter(|district| g.rules.districts[district].specialty)
                .count()
                + city
                    .owned_tiles
                    .iter()
                    .filter_map(|position| g.map.tiles[position].district_foundation.as_ref())
                    .filter(|foundation| g.rules.districts[foundation.district].specialty)
                    .count();
            if g.city_specialty_district_capacity(city) < built + 2 {
                return None;
            }
        }
        let dname = Self::civ_district(g, pid, "industrial_zone");
        let spec = g.rules.districts.get(&dname)?;
        let unlocked = spec
            .tech
            .as_ref()
            .is_none_or(|tech| g.players[pid].techs.contains(tech))
            && spec
                .civic
                .as_ref()
                .is_none_or(|civic| g.players[pid].civics.contains(civic));
        if !unlocked {
            return None;
        }
        let (pos, adjacency) = g
            .district_sites(cid, Name::new(dname.as_str()))
            .into_iter()
            .map(|pos| (pos, g.district_yields(dname, pos).production))
            .max_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)))?;
        if adjacency < 1.0 {
            return None;
        }
        let item = Item::District {
            district: dname,
            pos,
        };
        (g.can_produce(pid, cid, &item) && within(&item, Self::FIRST_CAMPUS_MAX_TURNS))
            .then_some(item)
    }

    /// See `campus_before_the_army_3`: the University, else the Research Lab,
    /// of the Campus this city holds (its civilization's replacement where it
    /// has one), when the city would finish it within
    /// `FIRST_CAMPUS_MAX_TURNS`.
    pub(crate) fn campus_tier_item(g: &Game, pid: usize, cid: u32) -> Option<Item> {
        if !g.city_has_district_family(g.cities.get(&cid)?, crate::name!("campus")) {
            return None;
        }
        ["university", "research_lab"]
            .into_iter()
            .find_map(|family| {
                let item = Self::civ_building(g, pid, cid, family)?;
                let turns = g.host_production_turns(cid, &item).unwrap_or_else(|| {
                    g.item_cost_for(pid, &item) / g.city_yields(cid).production.max(0.5)
                });
                (turns <= Self::FIRST_CAMPUS_MAX_TURNS).then_some(item)
            })
    }

    /// See `capital_library_first`: the Library of a Campus this city holds,
    /// when the city would finish it within `FIRST_CAMPUS_MAX_TURNS`.
    pub(crate) fn campus_library_item(g: &Game, pid: usize, cid: u32) -> Option<Item> {
        if !g.city_has_district_family(g.cities.get(&cid)?, crate::name!("campus")) {
            return None;
        }
        let item = Self::civ_building(g, pid, cid, "library")?;
        let turns = g.host_production_turns(cid, &item).unwrap_or_else(|| {
            g.item_cost_for(pid, &item) / g.city_yields(cid).production.max(0.5)
        });
        (turns <= Self::FIRST_CAMPUS_MAX_TURNS).then_some(item)
    }

    /// Cities founded or on the road before `monument_first` lets the capital
    /// stop for its Monument: the capital is the land grab's settler pump,
    /// and cities held at turn 60 drive the rest of the game.
    const MONUMENT_CAPITAL_MIN_CITIES: usize = 3;

    /// A seat's Culture a turn: what its cities make, plus the host's
    /// correction for that seat. On the live board a rival's cities are
    /// rebuilt from what the seat has seen, so they alone would read every
    /// rival at about zero: the public Culture figure is taken as the host
    /// told it (`Game::told_yields`), less what no city makes. Empty on a
    /// native board.
    pub(crate) fn seat_culture_per_turn(g: &Game, seat: usize) -> f64 {
        if let Some(told) = g.told_yields(seat).and_then(|told| told.culture) {
            return told - g.player_yield_extras(seat).culture;
        }
        // One memo for the whole sweep; see `Game::query_memo`.
        let _memo = g.query_memo();
        g.player_city_ids(seat)
            .into_iter()
            .map(|city| g.city_yields(city).culture)
            .sum::<f64>()
            + g.yield_correction(seat)
                .map_or(0.0, |adjustment| adjustment.culture)
    }

    /// See `builder_before_the_army`: a Builder while the empire holds (or
    /// has queued) fewer than its quota, there is land to improve, and this
    /// city finishes one within `LENT_FLOOR_MAX_BUILD_TURNS`. The quota is
    /// the genome's `builder_per_city`, at most one per two cities, and at
    /// least one once the empire holds two cities.
    pub(crate) fn builder_before_the_army_item(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        n_cities: usize,
        builders: usize,
    ) -> Option<Item> {
        if n_cities < 2 {
            return None;
        }
        let quota = if self.builder_before_the_army_2 {
            1
        } else {
            ((self.w.builder_per_city * n_cities as f64).ceil() as usize)
                .min(n_cities.div_ceil(2))
                .max(1)
        };
        if builders >= quota || !Self::has_builder_work(g, pid) {
            return None;
        }
        let builder = Item::Unit {
            unit: crate::name!("builder"),
        };
        if !g.can_produce(pid, cid, &builder)
            || Self::unit_build_turns(g, pid, cid, "builder")
                > g.standard_duration(LENT_FLOOR_MAX_BUILD_TURNS) as f64
        {
            return None;
        }
        Some(builder)
    }

    pub(crate) fn housing_reserve_item(g: &Game, pid: usize, cid: u32) -> Option<Item> {
        let city = &g.cities[&cid];
        if (city.pop as f64) + 1.0 < g.city_housing(city) {
            return None;
        }
        if let Some(granary) = Self::civ_building(g, pid, cid, "granary") {
            return Some(granary);
        }
        if g.city_has_district_family(city, crate::name!("aqueduct")) {
            return None;
        }
        let aqueduct = Self::civ_district(g, pid, "aqueduct");
        let pos = g.district_sites(cid, aqueduct).into_iter().min()?;
        let item = Item::District {
            district: aqueduct,
            pos,
        };
        g.can_produce(pid, cid, &item).then_some(item)
    }

    /// `housing-bound-city-builds-its-granary`: the city's next build when it
    /// is housing-bound or short of Amenities. In order: its Granary while its
    /// population is within one of its housing (the board's own figure, the
    /// host's on a live seat); then, while its Amenity surplus is negative, the
    /// quickest Amenity building it finishes within `FIRST_CAMPUS_MAX_TURNS`,
    /// or a Builder for a luxury the empire lacks (see `luxury_builder_item`).
    /// `None` in a city the plan names threatened (`plan_threatened_city`) or
    /// that was attacked within four turns, the test the Advanced Amenity
    /// handoffs use, and in a city holding a Settler more than half built.
    pub(super) fn housing_bound_granary_step(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        n_cities: usize,
        builders: usize,
    ) -> Option<Item> {
        let city = &g.cities[&cid];
        let threatened = self.plan_threatened_city == Some(cid)
            || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4);
        if threatened || Self::settler_half_built(g, pid, cid) {
            return None;
        }
        let housing = g.city_housing(city);
        if (city.pop as f64) + 1.0 >= housing {
            if let Some(granary) = Self::civ_building(g, pid, cid, "granary") {
                think!(self.journal, Cities, Detail,
                       "{} builds its Granary at its housing", city.name;
                       "population {} against housing {housing:.0}: the city grows before it \
                        builds anything else", city.pop);
                return Some(granary);
            }
        }
        let surplus = g.city_amenity_surplus(city);
        if surplus >= 0 {
            return None;
        }
        if let Some(building) = Self::cheap_amenity_building(g, pid, cid) {
            think!(self.journal, Cities, Detail,
                   "{} builds an Amenity", city.name;
                   "{} short of Amenities: {}", -surplus,
                   crate::reasoning::plain(&format!("{building:?}")));
            return Some(building);
        }
        let builder = Self::luxury_builder_item(g, pid, cid, n_cities, builders)?;
        think!(self.journal, Cities, Detail,
               "{} trains a Builder for a luxury", city.name;
               "{} short of Amenities, and a luxury the empire lacks lies unimproved on our \
                ground with {builders} Builders held", -surplus);
        Some(builder)
    }

    /// The longest an Aqueduct may take under `housing-cap-builds-the-aqueduct`.
    /// A city at its housing grows at a quarter to a half of its rate, so the
    /// district pays for its own turns there; the cap keeps a tiny city from
    /// spending half the game on it.
    pub(super) const HOUSING_CAP_AQUEDUCT_MAX_TURNS: f64 = 25.0;
    /// The smallest city `housing-cap-builds-the-aqueduct` builds for: a
    /// newly founded one reaches its housing on its first improvements.
    const HOUSING_CAP_AQUEDUCT_MIN_POP: i32 = 3;

    /// `housing-cap-builds-the-aqueduct`: the Aqueduct (Rome's Bath) of a city
    /// within one of its housing whose Granary already stands or cannot be
    /// built, on the legal site `housing_reserve_item` uses, when it finishes
    /// within `HOUSING_CAP_AQUEDUCT_MAX_TURNS`. `None` in a city the plan
    /// names threatened, a city attacked within four turns, a city holding a
    /// Settler past half its price, a city under
    /// `HOUSING_CAP_AQUEDUCT_MIN_POP`, and a city that already has one.
    pub(super) fn housing_cap_aqueduct_step(&self, g: &Game, pid: usize, cid: u32) -> Option<Item> {
        let city = &g.cities[&cid];
        let threatened = self.plan_threatened_city == Some(cid)
            || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4);
        if threatened
            || Self::settler_half_built(g, pid, cid)
            || city.pop < Self::HOUSING_CAP_AQUEDUCT_MIN_POP
        {
            return None;
        }
        let housing = g.city_housing(city);
        if (city.pop as f64) + 1.0 < housing
            || Self::civ_building(g, pid, cid, "granary").is_some()
            || g.city_has_district_family(city, crate::name!("aqueduct"))
        {
            return None;
        }
        let aqueduct = Self::civ_district(g, pid, "aqueduct");
        let pos = g.district_sites(cid, aqueduct).into_iter().min()?;
        let item = Item::District {
            district: aqueduct,
            pos,
        };
        if !g.can_produce(pid, cid, &item) {
            return None;
        }
        let turns = g.host_production_turns(cid, &item).unwrap_or_else(|| {
            g.item_cost_for(pid, &item) / g.city_yields(cid).production.max(0.5)
        });
        if turns > Self::HOUSING_CAP_AQUEDUCT_MAX_TURNS {
            return None;
        }
        think!(self.journal, Cities, Detail,
               "{} builds its Aqueduct at its housing", city.name;
               "population {} against housing {housing:.0} with its Granary built: the Aqueduct \
                takes no district slot and lifts the water housing, about {turns:.0} turns",
               city.pop);
        Some(item)
    }

    /// See `builders_cover_the_worked_backlog`: the share of the unimproved
    /// worked tiles the charges in hand (and the Builders queued) must cover
    /// before no further Builder is wanted.
    pub(super) const WORKED_BACKLOG_COVER: f64 = 0.6;
    /// See `builders_cover_the_worked_backlog`: no Builder for a backlog
    /// smaller than this many unimproved worked tiles.
    pub(super) const WORKED_BACKLOG_MIN_TILES: usize = 4;
    /// See `builders_cover_the_worked_backlog`: the slowest Builder this step
    /// orders, in standard turns, so only a city that delivers one promptly
    /// spends its queue on it.
    pub(super) const WORKED_BACKLOG_BUILDER_MAX_TURNS: u32 = 8;

    /// See `worked_backlog_builder`: the Builder, journalled.
    fn worked_backlog_builder_step(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        n_cities: usize,
        builders: usize,
    ) -> Option<Item> {
        let (backlog, cover, turns) =
            self.worked_backlog_builder(g, pid, cid, n_cities, builders)?;
        think!(self.journal, Cities, Detail,
               "{} trains a Builder for the worked backlog", g.cities[&cid].name;
               "{backlog} worked tiles stand unimproved against {cover} Builder charges in hand \
                and queued, under {:.0}% cover; about {turns:.0} turns",
               Self::WORKED_BACKLOG_COVER * 100.0);
        if let Some(note) = self.production_tile_quota_note(g, pid) {
            think!(self.journal, Cities, Detail,
                   "{}'s Builder answers the production ground", g.cities[&cid].name; "{note}");
        }
        Some(Item::Unit {
            unit: crate::name!("builder"),
        })
    }

    /// `delegated-settler-asks-the-walker`: the Settler count below which
    /// the lent site gate admits one more from `cid`, while the strategic
    /// controller delegates. `None` outside that call, with the gene off, or
    /// for a city that was not lent a cap.
    pub(crate) fn settler_seat_cap(&self, cid: u32) -> Option<usize> {
        self.settler_seat_caps
            .as_ref()
            .and_then(|caps| caps.get(&cid).copied())
    }

    /// Whether a Settler started in `cid` with `settlers` already alive or
    /// queued would have a seat the walker takes. Always `true` with no cap
    /// lent: every Settler arm then reads only its own gates.
    pub(crate) fn settler_seat_admits(&self, cid: u32, settlers: usize) -> bool {
        self.settler_seat_cap(cid).is_none_or(|cap| settlers < cap)
    }

    /// Whether `cid` holds production for a Settler past half its price.
    fn settler_half_built(g: &Game, pid: usize, cid: u32) -> bool {
        let settler = Item::Unit {
            unit: crate::name!("settler"),
        };
        let cost = g.item_cost_for_city(pid, cid, &settler);
        cost > 0.0 && g.item_invested_production(cid, &settler) > 0.5 * cost
    }

    /// The quickest building with an Amenity that `cid` can produce within
    /// `FIRST_CAMPUS_MAX_TURNS` (an Arena in a standing Entertainment
    /// Complex, a Stupa, ...); ties to the name.
    fn cheap_amenity_building(g: &Game, pid: usize, cid: u32) -> Option<Item> {
        // One memo for the whole sweep; see `Game::query_memo`.
        let _memo = g.query_memo();
        g.rules
            .buildings
            .iter()
            .filter(|(_, spec)| spec.amenity > 0.0)
            .map(|(name, _)| Item::Building { building: *name })
            .filter(|item| g.can_produce(pid, cid, item))
            .map(|item| {
                let turns = g.host_production_turns(cid, &item).unwrap_or_else(|| {
                    g.item_cost_for(pid, &item) / g.city_yields(cid).production.max(0.5)
                });
                (turns, format!("{item:?}"), item)
            })
            .filter(|(turns, _, _)| *turns <= Self::FIRST_CAMPUS_MAX_TURNS)
            .min_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)))
            .map(|(_, _, item)| item)
    }

    /// A Builder while the empire holds (or has queued) fewer than the
    /// distinct luxuries it lacks that lie unimproved on its own ground with an
    /// improvement it can already build there -- each one an Amenity in four
    /// cities -- capped at one per two cities, from a city that finishes one
    /// within `LENT_FLOOR_MAX_BUILD_TURNS`.
    pub(super) fn luxury_builder_item(
        g: &Game,
        pid: usize,
        cid: u32,
        n_cities: usize,
        builders: usize,
    ) -> Option<Item> {
        let mut missing: BTreeSet<Name> = BTreeSet::new();
        for city in g.player_city_ids(pid) {
            for pos in &g.cities[&city].owned_tiles {
                let Some(tile) = g.map.get(*pos) else {
                    continue;
                };
                let Some(resource) = tile.resource else {
                    continue;
                };
                if tile.improvement.is_some()
                    || missing.contains(&resource)
                    || !g
                        .rules
                        .resources
                        .get(&resource)
                        .is_some_and(|spec| spec.class == "luxury")
                    || g.resource_access_count(pid, resource.as_str()) > 0
                {
                    continue;
                }
                let connectable = g.valid_improvements(pid, *pos).iter().any(|improvement| {
                    let spec = &g.rules.improvements[improvement];
                    spec.builder_buildable && spec.resources.contains(&resource)
                });
                if connectable {
                    missing.insert(resource);
                }
            }
        }
        if builders >= missing.len().min(n_cities.div_ceil(2)) {
            return None;
        }
        let builder = Item::Unit {
            unit: crate::name!("builder"),
        };
        (g.can_produce(pid, cid, &builder)
            && Self::unit_build_turns(g, pid, cid, "builder")
                <= g.standard_duration(LENT_FLOOR_MAX_BUILD_TURNS) as f64)
            .then_some(builder)
    }

    /// Whether no city of ours holds a Government
    /// Plaza or has one first in its queue.
    pub(crate) fn plaza_absent(g: &Game, pid: usize) -> bool {
        !g.cities.values().any(|other| {
            other.owner == pid
                && (g.city_has_district_family(other, crate::name!("government_plaza"))
                    || matches!(
                        other.queue.first(),
                        Some(Item::District { district, .. })
                            if g.district_family(*district) == "government_plaza"
                    ))
        })
    }

    /// Whether the empire has entered a Prophet race without starting a Holy
    /// Site for it yet: that goes ahead of the Plaza.
    pub(crate) fn plaza_prophet_race_open(&self, g: &Game, pid: usize) -> bool {
        self.enter_prophet_race
            && !self.skip_prophet_race
            && g.players[pid].religion.is_none()
            && !g.cities.values().any(|other| {
                other.owner == pid
                    && (g.city_has_district_family(other, crate::name!("holy_site"))
                        || matches!(
                            other.queue.first(),
                            Some(Item::District { district, .. })
                                if g.district_family(*district) == "holy_site"
                        ))
            })
    }

    /// The Plaza pays its neighboring districts.
    /// Use those yields and the land the city would lose to break site ties.
    pub(crate) fn plaza_site_item(g: &Game, pid: usize, cid: u32) -> Option<Item> {
        let plaza = Self::civ_district(g, pid, "government_plaza");
        let sites = g.district_sites(cid, plaza);
        let (_, first) = sites
            .iter()
            .copied()
            .map(|pos| (g.district_yields(plaza, pos).total(), pos))
            .max_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)))?;
        let item = |pos| Item::District {
            district: plaza,
            pos,
        };
        if !g.can_produce(pid, cid, &item(first)) {
            return None;
        }
        let pos = plaza_neighbors::better_site(g, pid, cid, plaza, first, &sites).unwrap_or(first);
        Some(item(pos))
    }

    /// The next Government Plaza building for a
    /// city that holds the Plaza -- the Warlord's Throne (the conquest tier:
    /// production in captured cities), then the Grand Master's Chapel (Faith
    /// buys land units). A Plaza with another tier-one building goes straight
    /// to the Chapel; one with both, or a tier the host has not unlocked,
    /// offers nothing.
    ///
    /// The stock tier list's entry point, kept for the tests that pin it; the
    /// decider calls [`Self::plaza_building_item_for`].
    #[cfg(test)]
    pub(crate) fn plaza_building_item(g: &Game, pid: usize, cid: u32) -> Option<Item> {
        Self::plaza_building_item_for(g, pid, cid, false)
    }

    /// [`Self::plaza_building_item`], and under `plaza-serves-the-scientist`
    /// (`science`) the Ancestral Hall, then the Intelligence Agency.
    ///
    /// The conquest tiers serve a seat that takes cities: the Warlord's Throne
    /// pays only on a capture (+20% Production for 5 turns) and a Science seat
    /// captured almost none at Deity (live 2026-11-04/05: 9 of 17 games past
    /// turn 130 built the Throne and the Chapel, none ever the Agency). The
    /// Ancestral Hall has no drawback and serves the expansion gap (+50%
    /// Production toward Settlers in the Plaza's city, a free Builder for every
    /// new city); the Intelligence Agency grants a Spy and a Spy slot and makes
    /// every operation likelier (`BUILDING_GOV_SPIES`, `GovernmentTierRequirement`
    /// Tier2 like the Chapel), worth stolen
    /// Eurekas. The Audience Chamber was passed over: its -2 Loyalty in every
    /// city without a Governor is a real risk where loyalty flips already cost
    /// cities. A Plaza already holding another tier-one building goes straight
    /// to the Agency, as the stock list goes to the Chapel.
    pub(crate) fn plaza_building_item_for(
        g: &Game,
        pid: usize,
        cid: u32,
        science: bool,
    ) -> Option<Item> {
        let tiers = if science {
            ["ancestral_hall", "intelligence_agency"]
        } else {
            ["warlords_throne", "grand_masters_chapel"]
        };
        Self::plaza_tier_from(g, pid, cid, tiers)
    }

    /// The first of `tiers` that `cid` can build in the Government Plaza it
    /// holds; `None` in a city without one.
    pub(crate) fn plaza_tier_from(
        g: &Game,
        pid: usize,
        cid: u32,
        tiers: [&str; 2],
    ) -> Option<Item> {
        if !g.city_has_district_family(&g.cities[&cid], crate::name!("government_plaza")) {
            return None;
        }
        // EXPERIMENT: the hall by coin. See `game/exp_gifts.rs`.
        let hall = g.players[pid].counters.contains_key("exp_hall");
        tiers
            .into_iter()
            .map(|building| match building {
                "ancestral_hall" | "warlords_throne" if hall => "audience_chamber",
                _ => building,
            })
            .find_map(|building| Self::civ_building(g, pid, cid, building))
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod campus_yields_to_diplomacy_tests;

#[cfg(test)]
mod loyal_city_project_tests;

#[cfg(test)]
mod flood_barrier_tests;

#[cfg(test)]
mod goal_project_tests;
