//! `royal-society-feeds-the-launch`: claims the Government Plaza chain through
//! the Royal Society for any Science-committed seat, reserves Builder project
//! charges for Space Race launches and Laser Stations, and feeds the Spaceport
//! with Gold-bought and nearby-trained Builders.
//!
//! **Why (768-game calibrated baseline, 64 Deity Science games).** On Deity
//! Science, Rocketry lands at median t140, Spaceport at t151, Moon Landing at
//! t164, Mars Colony at t174, Exoplanet Expedition at t186, and landing at
//! t196 (56 turns from Rocketry to landing, vs rivals winning at t185). Even
//! 13 of 44 losses already launched Exoplanet at median t186 and lost in
//! flight. Meanwhile the existing `claim_native_royal_society` runs ONLY on
//! live mirrored Deity 6-player boards with an idle plaza city and 2+ Builders
//! already standing beside the pad, leaving the Royal Society (+2% Space Race
//! project progress per Builder charge = +10% per 5-charge Builder, once per
//! city per turn) unused across every simulator rung and most live seats.
//!
//! **Design.** Active when `royal-society-feeds-the-launch` is enabled and
//! `science_endgame_lane_committed` holds (serving both Science and adaptive
//! `civvis` seats once they commit to the Science endgame):
//! 1. **Plaza-to-Royal-Society claim (`claim_royal_society_chain`)**: once
//!    `chemistry` or `rocketry` is researched and `royal_society` is not yet
//!    built, claims the next legal step in our Government Plaza city
//!    (`royal_society`, else `intelligence_agency`/`foreign_ministry`, else
//!    `audience_chamber`/`ancestral_hall`, or a `government_plaza` if none
//!    stands yet) in a safe non-launch city within [`ROYAL_SOCIETY_MAX_TURNS`].
//! 2. **Space-crew Builder reservation (`royal_society_reserves_space_crew`)**:
//!    restricts `Action::ContributeProject` to Space Race launches and Laser
//!    Stations so Royal Society Builders never spend charges on Campus Research
//!    Grants or routine district projects.
//! 3. **Builder supply (`buy_royal_society_builder` and
//!    `claim_royal_society_builder`)**: once `royal_society` stands and an
//!    active Spaceport is launching or ready, measures staged crew by total
//!    remaining Builder charges (`< ROYAL_SOCIETY_TARGET_CHARGES`) so 1-charge
//!    stragglers do not mask a shortage, prefers Monumentality Faith buys
//!    (above [`ROYAL_SOCIETY_FAITH_RESERVE`]) before surplus Gold (above upkeep
//!    floor + [`ROYAL_SOCIETY_GOLD_RESERVE`]), prefers Liang's established city
//!    (`+1` Builder charge) within [`ROYAL_SOCIETY_SUPPORT_CITY_RADIUS`], and
//!    trains a fast (`<= 5` turns) Builder in a safe nearby non-pad city when
//!    staged + queued charges remain below target.
//!
//! Exact no-op when off.

use super::*;

/// Target remaining Builder charges staged near a Spaceport (at 2% per charge,
/// 12 charges = +24% launch acceleration).
const ROYAL_SOCIETY_TARGET_CHARGES: i32 = 12;

/// Higher staged charge target on planning seats once a late Space Race project
/// (Mars Colony, Exoplanet Expedition, or Laser Station) is underway so nearby
/// cities keep feeding +10%/turn Builder waves into every active pad.
const ROYAL_SOCIETY_LATE_TARGET_CHARGES: i32 = 18;

/// Faith floor kept when buying Monumentality Royal Society Builders.
const ROYAL_SOCIETY_FAITH_RESERVE: f64 = 100.0;

/// Maximum turns to finish a claimed Government Plaza / Royal Society step.
const ROYAL_SOCIETY_MAX_TURNS: f64 = 24.0;

/// Maximum turns for a planning Plaza city to preempt routine economy buildings
/// directly for the Royal Society once Rocketry is known.
const ROYAL_SOCIETY_DIRECT_PREEMPT_MAX_TURNS: f64 = 16.0;

/// Maximum turns for a nearby support city to train a Royal Society Builder.
const ROYAL_SOCIETY_BUILDER_MAX_TURNS: f64 = 5.0;

/// Extended Builder build window for planning seats while an active Space Race
/// project or Laser Station is running.
const ROYAL_SOCIETY_ACTIVE_BUILDER_MAX_TURNS: f64 = 8.0;

/// Gold buffer kept above the army upkeep floor when buying launch Builders.
const ROYAL_SOCIETY_GOLD_RESERVE: f64 = 300.0;

/// Distance from the Spaceport within which Builders count toward its crew.
const ROYAL_SOCIETY_CREW_RADIUS: i32 = 10;

/// Maximum distance of a support city that buys or trains Builders for the pad.
const ROYAL_SOCIETY_SUPPORT_CITY_RADIUS: i32 = 8;

/// Effective distance advantage granted to Liang's established city (+1 charge).
const LIANG_BUILDER_DISTANCE_BONUS: i32 = 4;

/// Distance within which an at-war major's military unit holds non-defensive
/// Royal Society claims/purchases for that city.
const ROYAL_SOCIETY_THREAT_RADIUS: i32 = 6;

fn is_space_project_head(item: Option<&Item>) -> bool {
    matches!(item, Some(Item::Project { project }) if Game::is_space_race_project(project.as_str()))
}

fn is_late_space_project_head(item: Option<&Item>) -> bool {
    matches!(
        item,
        Some(Item::Project { project })
            if matches!(
                project.as_str(),
                "launch_mars_colony"
                    | "launch_mars_habitation"
                    | "launch_mars_hydroponics"
                    | "launch_mars_reactor"
                    | "exoplanet_expedition"
                    | "lagrange_laser_station"
                    | "terrestrial_laser_station"
            )
    )
}

fn is_protected_head_for_royal_society(
    g: &Game,
    pid: usize,
    cid: u32,
    head: &Item,
    direct_royal_society: bool,
) -> bool {
    if is_space_project_head(Some(head)) {
        return true;
    }
    match head {
        Item::Unit { unit } if *unit == "spy" => true,
        Item::District { district, .. }
            if matches!(
                g.district_family(*district).as_str(),
                "spaceport" | "campus" | "industrial_zone" | "government_plaza"
            ) =>
        {
            true
        }
        Item::Building { building } => {
            g.rules.is_wall(*building)
                || *building == "royal_society"
                || *building == "research_lab"
                || (!direct_royal_society
                    && matches!(
                        building.as_str(),
                        "library"
                            | "university"
                            | "workshop"
                            | "factory"
                            | "coal_power_plant"
                            | "oil_power_plant"
                            | "nuclear_power_plant"
                    ))
        }
        Item::Repair { .. } | Item::Wonder { .. } => true,
        Item::Project { project } if *project == "repair_outer_defenses" => true,
        _ => {
            let prod = g.city_yields(cid).production.max(0.5);
            let rem = g.item_remaining_cost_for_city(pid, cid, head);
            rem <= prod + f64::EPSILON
        }
    }
}

fn is_protected_head(g: &Game, pid: usize, cid: u32, head: &Item) -> bool {
    is_protected_head_for_royal_society(g, pid, cid, head, false)
}

fn city_safe_for_royal_society(g: &Game, pid: usize, cid: u32, plan: &StrategicPlan) -> bool {
    let Some(city) = g.cities.get(&cid) else {
        return false;
    };
    if city.owner != pid
        || plan.threatened_city == Some(cid)
        || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4)
    {
        return false;
    }
    let visible = g.player_vision_frame(pid);
    !g.units.values().any(|unit| {
        unit.owner != pid
            && g.players[unit.owner].is_major()
            && g.is_at_war(pid, unit.owner)
            && g.sees(&visible, unit.pos)
            && g.unit_visible_to(unit.id, pid)
            && g.rules.units[unit.kind].class == "military"
            && g.wdist(unit.pos, city.pos) <= ROYAL_SOCIETY_THREAT_RADIUS
    })
}

fn empire_has_royal_society(g: &Game, pid: usize) -> bool {
    let rs = crate::name!("royal_society");
    g.player_city_ids(pid)
        .into_iter()
        .any(|cid| g.cities[&cid].buildings.contains(&rs))
}

fn liang_established_city(g: &Game, pid: usize) -> Option<u32> {
    let liang = crate::name!("liang");
    let state = g.players[pid].governor_roster.get_interned(liang)?;
    let cid = state.city?;
    if g.turn < state.disabled_until {
        return None;
    }
    let establish = g.rules.governors.get_interned(liang)?.establish_turns;
    (g.turn.saturating_sub(state.assigned_turn) >= establish).then_some(cid)
}

fn active_spaceport_cities(g: &Game, pid: usize) -> Vec<(u32, Pos, bool, i64)> {
    let pad = crate::name!("spaceport");
    let mut pads = Vec::new();
    for cid in g.player_city_ids(pid) {
        let city = &g.cities[&cid];
        let Some(pos) = g.city_district_family_position(city, pad) else {
            continue;
        };
        if g.map.tiles.get(&pos).is_some_and(|tile| tile.pillaged) {
            continue;
        }
        let running = is_space_project_head(city.queue.first());
        let prod = (g.city_yields(cid).production * 100.0).round() as i64;
        pads.push((cid, pos, running, prod));
    }
    pads
}

fn active_spaceport_city(g: &Game, pid: usize) -> Option<(u32, Pos)> {
    active_spaceport_cities(g, pid)
        .into_iter()
        .min_by_key(|&(cid, _, running, prod)| (!running, -prod, cid))
        .map(|(cid, pos, _, _)| (cid, pos))
}

/// On planning empires running parallel launches/lasers across multiple
/// Spaceports, pick the active Spaceport whose nearby Builder crew is most
/// below its target (ties broken by highest production), rather than feeding
/// only one pad while pads #2-#4 run empty.
fn neediest_spaceport_city(g: &Game, pid: usize, planning: bool) -> Option<(u32, Pos, i32, i32)> {
    if !planning {
        let (cid, pos) = active_spaceport_city(g, pid)?;
        let charges = builder_charges_near_pad(g, pid, pos);
        return Some((cid, pos, charges, ROYAL_SOCIETY_TARGET_CHARGES));
    }
    let pads = active_spaceport_cities(g, pid);
    let any_running = pads.iter().any(|&(_, _, running, _)| running);
    let rocketry = g.players[pid].techs.contains(&crate::name!("rocketry"));
    let mut best_key: Option<(i32, i64, u32)> = None;
    let mut best_pad: Option<(u32, Pos, i32, i32)> = None;
    for (cid, pos, running, prod) in pads {
        if any_running && !running {
            continue;
        }
        if !running && !rocketry {
            continue;
        }
        let target = if is_late_space_project_head(g.cities[&cid].queue.first()) {
            ROYAL_SOCIETY_LATE_TARGET_CHARGES
        } else {
            ROYAL_SOCIETY_TARGET_CHARGES
        };
        let charges = builder_charges_near_pad(g, pid, pos);
        if charges >= target {
            continue;
        }
        let key = (charges, -prod, cid);
        if best_key.is_none_or(|old_key| key < old_key) {
            best_key = Some(key);
            best_pad = Some((cid, pos, charges, target));
        }
    }
    best_pad
}

#[cfg(test)]
fn builders_near_pad(g: &Game, pid: usize, pad_pos: Pos) -> usize {
    g.units
        .values()
        .filter(|u| {
            u.owner == pid
                && u.kind == "builder"
                && u.charges > 0
                && u.hp >= 50
                && !g.is_embarked(u)
                && g.wdist(u.pos, pad_pos) <= ROYAL_SOCIETY_CREW_RADIUS
        })
        .count()
}

fn builder_charges_near_pad(g: &Game, pid: usize, pad_pos: Pos) -> i32 {
    g.units
        .values()
        .filter(|u| {
            u.owner == pid
                && u.kind == "builder"
                && u.charges > 0
                && u.hp >= 50
                && !g.is_embarked(u)
                && g.wdist(u.pos, pad_pos) <= ROYAL_SOCIETY_CREW_RADIUS
        })
        .map(|u| u.charges)
        .sum()
}

fn expected_new_builder_charges(g: &Game, pid: usize) -> i32 {
    let mut charges = 3;
    if g.has_policy(pid, "serfdom") || g.has_policy(pid, "public_works") {
        charges += 2;
    }
    charges
}

fn best_royal_society_buy_city(
    g: &Game,
    pid: usize,
    pad_pos: Pos,
    plan: &StrategicPlan,
    currency: &str,
    reserve: f64,
) -> Option<(i32, u32, f64)> {
    let bank = if currency == "faith" {
        g.players[pid].faith
    } else {
        g.players[pid].gold
    };
    if bank <= reserve {
        return None;
    }
    let liang_cid = liang_established_city(g, pid);
    let builder = Item::Unit {
        unit: crate::name!("builder"),
    };
    let mut best: Option<(i32, i32, i64, u32, f64)> = None;
    for cid in g.player_city_ids(pid) {
        if !city_safe_for_royal_society(g, pid, cid, plan) {
            continue;
        }
        let dist = g.wdist(g.cities[&cid].pos, pad_pos);
        if dist > ROYAL_SOCIETY_SUPPORT_CITY_RADIUS
            || g.purchase_is_blocked(cid, &builder)
            || !g.can_produce(pid, cid, &builder)
        {
            continue;
        }
        let Some(price) = g.unit_purchase_cost(pid, cid, "builder", currency) else {
            continue;
        };
        if !price.is_finite() || bank - price + f64::EPSILON < reserve {
            continue;
        }
        let eff_dist = dist
            - if liang_cid == Some(cid) {
                LIANG_BUILDER_DISTANCE_BONUS
            } else {
                0
            };
        let key = (eff_dist, dist, (price * 100.0).round() as i64, cid);
        if best
            .as_ref()
            .is_none_or(|(oe, od, op, oc, _)| key < (*oe, *od, *op, *oc))
        {
            best = Some((eff_dist, dist, (price * 100.0).round() as i64, cid, price));
        }
    }
    best.map(|(_, dist, _, cid, price)| (dist, cid, price))
}

impl AdvancedAi {
    /// Whether `royal-society-feeds-the-launch` is active for `pid`.
    pub(super) fn royal_society_launch_active(&self, g: &Game, pid: usize) -> bool {
        (self.royal_society_feeds_the_launch || self.large_no_barbarians_planning_game(g))
            && g.victory_conditions.science
            && self.science_endgame_lane_committed(g, pid)
            && (g.players[pid].techs.contains(&crate::name!("chemistry"))
                || g.players[pid].techs.contains(&crate::name!("rocketry")))
    }

    /// Reserve Builder `ContributeProject` exclusively for Space Race launches
    /// and Laser Stations so Royal Society Builders never burn charges on
    /// routine projects.
    pub(in crate::ai::advanced) fn royal_society_reserves_space_crew(
        &self,
        g: &Game,
        pid: usize,
    ) -> bool {
        (self.royal_society_feeds_the_launch || self.large_no_barbarians_planning_game(g))
            && g.victory_conditions.science
            && self.science_endgame_lane_committed(g, pid)
            && (empire_has_royal_society(g, pid)
                || g.player_city_ids(pid).iter().any(|cid| {
                    g.city_has_district_family(&g.cities[cid], crate::name!("spaceport"))
                }))
    }

    /// Whether `item` at the head of `cid` is a Royal Society (or prerequisite
    /// plaza building) kept by this gene.
    pub(super) fn keep_royal_society_launch_item(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        item: &Item,
    ) -> bool {
        if !self.royal_society_launch_active(g, pid) || empire_has_royal_society(g, pid) {
            return false;
        }
        matches!(
            item,
            Item::Building { building }
                if matches!(
                    building.as_str(),
                    "royal_society"
                        | "intelligence_agency"
                        | "grand_masters_chapel"
                        | "foreign_ministry"
                        | "audience_chamber"
                        | "ancestral_hall"
                        | "warlords_throne"
                )
        ) && g.cities.get(&cid).is_some_and(|city| {
            city.owner == pid
                && city.queue.first() == Some(item)
                && g.city_has_district_family(city, crate::name!("government_plaza"))
        })
    }

    /// Claim the next Government Plaza / Royal Society step, or (once Royal
    /// Society stands) a fast Builder in a nearby support city when crew is low.
    pub(in crate::ai::advanced) fn claim_royal_society_launch(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) {
        if !self.royal_society_launch_active(g, pid) {
            return;
        }
        if !empire_has_royal_society(g, pid) {
            self.claim_royal_society_plaza_step(g, pid, plan);
            return;
        }
        self.claim_royal_society_support_builder(g, pid, plan);
    }

    fn claim_royal_society_plaza_step(&self, g: &mut Game, pid: usize, plan: &StrategicPlan) {
        let plaza_family = crate::name!("government_plaza");
        let city_ids = g.player_city_ids(pid);

        // 1. If a city already has the Government Plaza, claim the highest
        //    unlocked building leading to Royal Society.
        if let Some(plaza_cid) = city_ids
            .iter()
            .copied()
            .find(|cid| g.city_has_district_family(&g.cities[cid], plaza_family))
        {
            if !city_safe_for_royal_society(g, pid, plaza_cid, plan)
                || (self.plays_planning_rules()
                    && (self.pillaged_repair_item(g, pid, plaza_cid).is_some()
                        || self
                            .paused_district_finish_item(g, pid, plaza_cid)
                            .is_some()))
            {
                return;
            }
            let city = &g.cities[&plaza_cid];
            let prod = g.city_yields(plaza_cid).production.max(0.5);
            let rs_item = Item::Building {
                building: crate::name!("royal_society"),
            };
            let direct_royal_society = self.plays_planning_rules()
                && g.players[pid].techs.contains(&crate::name!("rocketry"))
                && g.can_produce(pid, plaza_cid, &rs_item)
                && g.host_production_turns(plaza_cid, &rs_item)
                    .unwrap_or_else(|| {
                        g.item_remaining_cost_for_city(pid, plaza_cid, &rs_item) / prod
                    })
                    <= ROYAL_SOCIETY_DIRECT_PREEMPT_MAX_TURNS;
            if city.queue.first().is_some_and(|head| {
                is_protected_head_for_royal_society(g, pid, plaza_cid, head, direct_royal_society)
                    || (self.plays_planning_rules()
                        && (self.near_done_head_holds(g, pid, plaza_cid, plan, head)
                            || self.capital_door_defender_holds(g, pid, plaza_cid, head)
                            || self.post_peace_defender_holds(g, pid, head)))
            }) {
                return;
            }
            let bbg_dom_throne = self.plays_planning_rules()
                && g.base_ruleset.uses_bbg()
                && self.active_victory_target(g) == Some(VictoryTarget::Domination);
            let plaza_steps: &[&str] = if bbg_dom_throne {
                &[
                    "royal_society",
                    "intelligence_agency",
                    "foreign_ministry",
                    "warlords_throne",
                    "audience_chamber",
                    "ancestral_hall",
                ]
            } else {
                &[
                    "royal_society",
                    "intelligence_agency",
                    "foreign_ministry",
                    "audience_chamber",
                    "ancestral_hall",
                ]
            };
            for &building_name in plaza_steps {
                let building_name = match building_name {
                    "intelligence_agency" if self.x_chapel() => "grand_masters_chapel",
                    other => other,
                };
                let item = Item::Building {
                    building: Name::new(building_name),
                };
                if city.queue.first() == Some(&item) {
                    return;
                }
                if !g.can_produce(pid, plaza_cid, &item) {
                    continue;
                }
                let turns = g
                    .host_production_turns(plaza_cid, &item)
                    .unwrap_or_else(|| {
                        g.item_remaining_cost_for_city(pid, plaza_cid, &item) / prod
                    });
                if turns <= ROYAL_SOCIETY_MAX_TURNS
                    && g.apply(
                        pid,
                        &Action::Produce {
                            city: plaza_cid,
                            item: item.clone(),
                        },
                    )
                    .is_ok()
                {
                    think!(self.journal(), Economy, Decision,
                        "{} builds {} for Royal Society Space Race support",
                        g.cities[&plaza_cid].name, building_name;
                        "royal-society-feeds-the-launch: {turns:.1} turns");
                }
                return;
            }
            return;
        }

        // 2. No Government Plaza stands yet; check if one is already queued.
        let plaza_queued = city_ids.iter().any(|cid| {
            g.cities[cid].queue.iter().any(|item| {
                matches!(item, Item::District { district, .. }
                    if g.district_family(*district) == "government_plaza")
            })
        });
        if plaza_queued {
            return;
        }

        // Pick the fastest safe non-Spaceport city to place the Government Plaza.
        // If no Spaceport stands or is queued yet, reserve our highest-production
        // city for the Spaceport so the Plaza never delays our first launch pad.
        let has_spaceport = city_ids.iter().any(|cid| {
            let c = &g.cities[cid];
            g.city_has_district_family(c, crate::name!("spaceport"))
                || c.queue.iter().any(|item| {
                    matches!(item, Item::District { district, .. }
                        if g.district_family(*district) == "spaceport")
                })
        });
        let top_prod_cid = (!has_spaceport)
            .then(|| {
                city_ids.iter().copied().max_by(|a, b| {
                    g.city_yields(*a)
                        .production
                        .total_cmp(&g.city_yields(*b).production)
                        .then_with(|| b.cmp(a))
                })
            })
            .flatten();
        let mut best: Option<(f64, u32, Item)> = None;
        for cid in city_ids {
            if top_prod_cid == Some(cid)
                || !city_safe_for_royal_society(g, pid, cid, plan)
                || (self.plays_planning_rules()
                    && (self.pillaged_repair_item(g, pid, cid).is_some()
                        || self.paused_district_finish_item(g, pid, cid).is_some()))
            {
                continue;
            }
            let city = &g.cities[&cid];
            if g.city_has_district_family(city, crate::name!("spaceport"))
                || city.queue.first().is_some_and(|head| {
                    is_protected_head(g, pid, cid, head)
                        || (self.plays_planning_rules()
                            && (self.near_done_head_holds(g, pid, cid, plan, head)
                                || self.capital_door_defender_holds(g, pid, cid, head)
                                || self.post_peace_defender_holds(g, pid, head)))
                })
            {
                continue;
            }
            let prod = g.city_yields(cid).production.max(0.5);
            let Some(item) = g.producible_items(pid, cid).into_iter().find(|item| {
                matches!(item, Item::District { district, .. }
                    if g.district_family(*district) == "government_plaza")
            }) else {
                continue;
            };
            let turns = g
                .host_production_turns(cid, &item)
                .unwrap_or_else(|| g.item_remaining_cost_for_city(pid, cid, &item) / prod);
            if turns <= ROYAL_SOCIETY_MAX_TURNS
                && best
                    .as_ref()
                    .is_none_or(|(bt, bc, _)| (turns.to_bits(), cid) < (bt.to_bits(), *bc))
            {
                best = Some((turns, cid, item));
            }
        }
        if let Some((turns, cid, item)) = best {
            if g.apply(pid, &Action::Produce { city: cid, item }).is_ok() {
                think!(self.journal(), Economy, Decision,
                    "{} places a Government Plaza for the Royal Society",
                    g.cities[&cid].name;
                    "royal-society-feeds-the-launch: {turns:.1} turns");
            }
        }
    }

    fn claim_royal_society_support_builder(&self, g: &mut Game, pid: usize, plan: &StrategicPlan) {
        let planning = self.plays_planning_rules();
        let Some((pad_cid, pad_pos, charges, target_charges)) =
            neediest_spaceport_city(g, pid, planning)
        else {
            return;
        };
        let pad_head = g.cities[&pad_cid].queue.first();
        let launching = is_space_project_head(pad_head);
        let ready_to_stage = planning && g.players[pid].techs.contains(&crate::name!("rocketry"));
        if !launching && !ready_to_stage {
            return;
        }
        let max_turns = if planning && launching {
            ROYAL_SOCIETY_ACTIVE_BUILDER_MAX_TURNS
        } else {
            ROYAL_SOCIETY_BUILDER_MAX_TURNS
        };
        if charges >= target_charges {
            return;
        }
        let builder = Item::Unit {
            unit: crate::name!("builder"),
        };
        let liang_cid = liang_established_city(g, pid);
        let new_charges = expected_new_builder_charges(g, pid);
        let queued_charges: i32 = g
            .player_city_ids(pid)
            .into_iter()
            .filter(|cid| {
                g.cities[cid].queue.first() == Some(&builder)
                    && g.wdist(g.cities[cid].pos, pad_pos) <= ROYAL_SOCIETY_SUPPORT_CITY_RADIUS
            })
            .map(|cid| new_charges + i32::from(liang_cid == Some(cid)))
            .sum();
        if charges + queued_charges >= target_charges {
            return;
        }
        let mut best: Option<(i32, i32, u64, u32)> = None;
        for cid in g.player_city_ids(pid) {
            if cid == pad_cid
                || !city_safe_for_royal_society(g, pid, cid, plan)
                || (self.plays_planning_rules()
                    && (self.pillaged_repair_item(g, pid, cid).is_some()
                        || self.paused_district_finish_item(g, pid, cid).is_some()))
            {
                continue;
            }
            let city = &g.cities[&cid];
            let dist = g.wdist(city.pos, pad_pos);
            if dist > ROYAL_SOCIETY_SUPPORT_CITY_RADIUS
                || city.queue.first().is_some_and(|head| {
                    is_protected_head(g, pid, cid, head)
                        || head == &builder
                        || (self.plays_planning_rules()
                            && (self.near_done_head_holds(g, pid, cid, plan, head)
                                || self.diplo_competition_holds(g, pid, cid, plan, head)
                                || self.capital_door_defender_holds(g, pid, cid, head)
                                || self.post_peace_defender_holds(g, pid, head)))
                })
                || !g.can_produce(pid, cid, &builder)
            {
                continue;
            }
            let prod = g.city_yields(cid).production.max(0.5);
            let turns = g
                .host_production_turns(cid, &builder)
                .unwrap_or_else(|| g.item_remaining_cost_for_city(pid, cid, &builder) / prod);
            if turns <= max_turns {
                let eff_dist = dist
                    - if liang_cid == Some(cid) {
                        LIANG_BUILDER_DISTANCE_BONUS
                    } else {
                        0
                    };
                let key = (eff_dist, dist, turns.to_bits(), cid);
                if best.as_ref().is_none_or(|old| key < *old) {
                    best = Some(key);
                }
            }
        }
        if let Some((_, dist, _, cid)) = best {
            if g.apply(
                pid,
                &Action::Produce {
                    city: cid,
                    item: builder,
                },
            )
            .is_ok()
            {
                think!(self.journal(), Economy, Decision,
                    "{} trains a Royal Society launch Builder", g.cities[&cid].name;
                    "royal-society-feeds-the-launch: {dist} tiles from pad ({charges}/{target_charges} charges staged)");
            }
        }
    }

    /// Buy a Builder with Monumentality Faith (preferred) or surplus Gold in
    /// or near the active Spaceport once Royal Society stands and staged
    /// Builder charges remain below target. On planning seats during an active
    /// Space Race launch or Laser Station, buys up to two Builders per turn
    /// across distinct nearby cities when surplus treasury allows. Exact no-op
    /// when off.
    pub(super) fn buy_royal_society_builder(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> bool {
        let first = self.buy_royal_society_builder_once(g, pid, plan);
        if first && self.plays_planning_rules() {
            let active_pads = active_spaceport_cities(g, pid)
                .into_iter()
                .filter(|&(_, _, running, _)| running)
                .count();
            let extra_buys = active_pads.min(2);
            for _ in 0..extra_buys {
                if !self.buy_royal_society_builder_once(g, pid, plan) {
                    break;
                }
            }
        }
        first
    }

    fn buy_royal_society_builder_once(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> bool {
        if !self.royal_society_launch_active(g, pid) || !empire_has_royal_society(g, pid) {
            return false;
        }
        let planning = self.plays_planning_rules();
        let Some((pad_cid, pad_pos, charges, target_charges)) =
            neediest_spaceport_city(g, pid, planning)
        else {
            return false;
        };
        let pad_head = g.cities[&pad_cid].queue.first();
        let active_or_ready = is_space_project_head(pad_head)
            || g.players[pid].techs.contains(&crate::name!("rocketry"));
        if !active_or_ready || charges >= target_charges {
            return false;
        }
        // 1. Prefer Monumentality Faith first so Science seats spend idle Faith
        //    before drawing down Gold reserves.
        let faith_bank = g.players[pid].faith;
        if let Some((dist, cid, price)) =
            best_royal_society_buy_city(g, pid, pad_pos, plan, "faith", ROYAL_SOCIETY_FAITH_RESERVE)
        {
            if g.apply(
                pid,
                &Action::Buy {
                    city: cid,
                    unit: crate::name!("builder"),
                    formation: 0,
                    currency: "faith".to_string(),
                },
            )
            .is_ok()
            {
                think!(self.journal(), Economy, Decision,
                    "{} buys a Builder with Faith for Royal Society launch acceleration",
                    g.cities[&cid].name;
                    "royal-society-feeds-the-launch: {price:.0} of {faith_bank:.0} Faith ({dist} tiles from pad)");
                return true;
            }
        }

        // 2. Fall back to surplus Gold above upkeep/defense floor.
        if g.players[pid].gold_per_turn < 0.0 {
            return false;
        }
        let reserve = self.purchase_upkeep_floor(
            g,
            pid,
            self.base
                .reserve_floor
                .max(self.threatened_city_gold_floor(g, pid, plan)),
        ) + ROYAL_SOCIETY_GOLD_RESERVE;
        let bank = g.players[pid].gold;
        let Some((dist, cid, price)) =
            best_royal_society_buy_city(g, pid, pad_pos, plan, "gold", reserve)
        else {
            return false;
        };
        if g.apply(
            pid,
            &Action::Buy {
                city: cid,
                unit: crate::name!("builder"),
                formation: 0,
                currency: "gold".to_string(),
            },
        )
        .is_err()
        {
            return false;
        }
        think!(self.journal(), Economy, Decision,
            "{} buys a Builder for Royal Society launch acceleration", g.cities[&cid].name;
            "royal-society-feeds-the-launch: {price:.0} of {bank:.0} Gold ({dist} tiles from pad)");
        true
    }
}

#[cfg(test)]
mod tests;
