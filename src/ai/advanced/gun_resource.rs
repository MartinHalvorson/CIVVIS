//! `siege-buys-the-gun-resource`: the strategic resource our better siege gun
//! waits on, bought from a rival's trade screen.
//!
//! Live Emperor civvis-20261007T111017Z (game 343) stood before Angkor Thom's
//! 400 walls at turns 176-177 with `breakers-match-the-walls` holding: "our
//! best gun hits 2.3 a shot against 109; 6 guns cannot breach 400 walls". The
//! best gun was the Trebuchet (45). Metal Casting, Steel and Military Science
//! were all researched, but the seat owned no Niter or Oil tile: the Bombard
//! needs 20 Niter a gun up front and the Artillery 1 Oil and 1 a turn. That
//! same turn the Zulu offered 82 Niter on their trade screen and Arabia 70.
//! At turn 150 of 101 Emperor runs of October 6-7, 92 lacked Niter or Oil and
//! 53 had a met rival offering one they lacked; the offers
//! (`StateRival::tradeable_strategics`, exported since #3792) had no consumer.
//! -d8 measured 1,000 walled infinite siege-turns of 10-06/07: 22% were
//! resource-blocked (Oil 13%, Niter 9%), and in those the tech-best gun hits
//! a median 9.4 a shot against 4.1 for the buildable best.
//!
//! The want is sized two ways (-d8). An up-front resource (Niter) is bought
//! for the guns the better gun's blow needs: `breakers-match-the-walls`'
//! count at that blow when the gene is on, the shipped breaker count
//! otherwise, times the gun's cost. A fuel (Oil) is per-turn upkeep, so the
//! purchase carries [`GUN_RESOURCE_FUEL_TURNS`] of it, and the want comes back
//! as a renewal once the guns fielded or queued hold fewer than
//! [`GUN_RESOURCE_FUEL_LOW_TURNS`] turns of it with no income to cover them.
//! The bridge (`append_gun_resource_buy_order` in `civvis_orders`) chooses the
//! seller and the price.

use super::siege_production::{matched_guns, BREAKER_MATCH_DEFAULT_TURNS, BREAKER_MATCH_MIN_HIT};
use super::*;
use crate::game::expected_damage;
use crate::shared_sort::SharedSort;

/// A shortfall that our own income makes up for one gun within this many
/// turns is not bought.
pub(crate) const GUN_RESOURCE_WAIT_TURNS: f64 = 5.0;
/// The turns of fuel a purchase carries for each gun it is sized to.
pub(crate) const GUN_RESOURCE_FUEL_TURNS: f64 = 10.0;
/// The turns of fuel under which the fielded and queued guns ask again, and
/// the fuel the smallest worthwhile block carries.
pub(crate) const GUN_RESOURCE_FUEL_LOW_TURNS: f64 = 3.0;

/// One strategic purchase the campaign's siege guns ask for.
#[derive(Clone, Debug, PartialEq)]
pub struct GunResourceWant {
    /// The resource as the host names it on a trade screen, `RESOURCE_NITER`.
    pub resource: String,
    /// The resource as CIVVIS names it, `niter`.
    pub resource_id: String,
    /// How much of it to buy.
    pub amount: u32,
    /// The smallest block worth a deal: one gun's cost, and
    /// [`GUN_RESOURCE_FUEL_LOW_TURNS`] of its fuel.
    pub minimum: u32,
    /// The gun it unlocks or keeps firing (CIVVIS id).
    pub unit: String,
    /// The guns the block is sized to.
    pub guns: usize,
    /// The gun's expected blow against the campaign target.
    pub hit: f64,
    /// Whether this renews the fuel of guns already fielded or queued.
    pub renewal: bool,
}

/// The most technologies the Bomber may still be away for its metal to be
/// bought ahead of it.
pub(crate) const AIR_WING_RESOURCE_TECHS: usize = 3;

/// The stock of a strategic kept back from any barter beyond what our units
/// need: power plants and the next build burn it too.
pub(crate) const BARTER_STRATEGIC_RESERVE: f64 = 10.0;

/// Something of ours the gun-resource purchase may put on our side of the
/// deal instead of Gold: a spare copy of a luxury (never the last), or a
/// strategic held above what our units need.
#[derive(Clone, Debug, PartialEq)]
pub struct BarterSpare {
    /// The resource as the host names it, `RESOURCE_SILK`.
    pub resource: String,
    /// The resource as CIVVIS names it, `silk`.
    pub resource_id: String,
    /// How much of it may go.
    pub amount: u32,
    /// Whether it is a luxury (one copy a deal).
    pub luxury: bool,
}

/// A land siege gun, as `breakers_matched_to_walls` reads one.
pub(super) fn land_gun(spec: &crate::rules::UnitSpec) -> bool {
    spec.class == "military"
        && spec.siege
        && spec.has_ranged_attack()
        && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
}

impl AdvancedAi {
    /// `siege-buys-the-gun-resource`: the strategic resources, as the host
    /// names them (`RESOURCE_NITER`), that no sale may give away: each live
    /// want's in `wants` (`siege_gun_resource_wants`), and the resource of
    /// every land siege gun and Bomber we field or queue (the Bombard's
    /// Niter, the Artillery's Oil, the Bomber's Aluminum), and the Bomber's
    /// metal while the air wing wants Bombers. Shared with army upgrade
    /// materials. The planner's surplus sale reads a stockpile as
    /// surplus once it holds more than a block, so a purchase would otherwise
    /// go back out as the next sale. `guns-keep-the-oil` adds the next gun's
    /// fuel before the first is fielded (`siege_gun_fuel`). Empty when every
    /// one of those policies is off.
    pub fn siege_gun_resources_held(
        &self,
        g: &Game,
        pid: usize,
        wants: &[GunResourceWant],
    ) -> BTreeSet<String> {
        if !self.siege_buys_the_gun_resource
            && !self.army_upgrade_materials
            && !self.guns_keep_the_oil
        {
            return BTreeSet::new();
        }
        let fielded = g
            .units
            .values()
            .filter(|unit| unit.owner == pid)
            .map(|unit| unit.kind);
        let queued = g
            .cities
            .values()
            .filter(|city| city.owner == pid)
            .flat_map(|city| city.queue.iter())
            .filter_map(|item| match item {
                Item::Unit { unit } => Some(*unit),
                _ => None,
            });
        fielded
            .chain(queued)
            .filter_map(|kind| {
                let spec = g.rules.units.get_interned(kind)?;
                (land_gun(spec) || spec.promotion_class == "air_bomber")
                    .then_some(spec.requires_resource)
                    .flatten()
            })
            // The wing's metal while it wants Bombers, before the first flies.
            .chain(
                self.air_wing_wants_bombers(g, pid)
                    .then(|| Self::air_surge_bomber(g, pid))
                    .flatten()
                    .and_then(|bomber| g.rules.units[bomber].requires_resource),
            )
            // `guns-keep-the-oil`: the next gun's fuel, fielded or not.
            .chain(self.siege_gun_fuel(g, pid).map(|(fuel, _, _)| fuel))
            .map(|resource| format!("RESOURCE_{}", resource.as_str().to_ascii_uppercase()))
            .chain(wants.iter().map(|want| want.resource.clone()))
            .collect()
    }

    /// `siege-buys-the-gun-resource`: what we may barter for the guns'
    /// resource, luxuries first. -d8 read the treasury on the blocked turns
    /// of 10-06/07: a median 115 Gold with Niter blocked and 118 with Oil,
    /// none at the 641 a gun's 20 Niter books at, so a Gold-only ask holds on
    /// nearly every one; game 343 sat on Coal 24, Horses 25 and Iron 23 with
    /// income at turn 150. A luxury is spare above its first connected copy
    /// (the surplus sale's rule: a second copy gives no Amenity). A strategic
    /// is spare above what our queued units cost, what our fielded units'
    /// upgrades cost, [`GUN_RESOURCE_FUEL_TURNS`] of their fuel, and
    /// [`BARTER_STRATEGIC_RESERVE`]. Nothing in `held` (the guns' own,
    /// `siege_gun_resources_held`) is ever spare. Empty when both resource policies are off.
    pub fn siege_barter_spares(
        &self,
        g: &Game,
        pid: usize,
        held: &BTreeSet<String>,
    ) -> Vec<BarterSpare> {
        if !self.siege_buys_the_gun_resource && !self.army_upgrade_materials {
            return Vec::new();
        }
        Self::barter_spares(g, pid, held)
    }

    /// [`Self::siege_barter_spares`] without its policy gate: what may go in
    /// a barter, luxuries first, whichever lane asks.
    pub(super) fn barter_spares(g: &Game, pid: usize, held: &BTreeSet<String>) -> Vec<BarterSpare> {
        let mut need: BTreeMap<Name, f64> = BTreeMap::new();
        for unit in g.units.values().filter(|unit| unit.owner == pid) {
            let spec = &g.rules.units[unit.kind];
            if let Some(resource) = spec.requires_resource {
                *need.entry(resource).or_default() +=
                    spec.resource_maintenance.max(0.0) * GUN_RESOURCE_FUEL_TURNS;
            }
            // A host successor can skip an obsolete type. Reserve its bill
            // even where this unit cannot currently issue the command.
            let Some(target) = g
                .host_unit_facts
                .get(&unit.id)
                .and_then(|facts| facts.upgrade.as_ref()?.to)
                .or_else(|| g.unit_upgrade_target(pid, unit.kind))
            else {
                continue;
            };
            let successor = &g.rules.units[target];
            if let Some(resource) = successor.requires_resource {
                let bill = g
                    .unit_upgrade_resource_price(pid, unit.id, target)
                    .unwrap_or_else(|| {
                        // A jump without a usable host price has no direct
                        // upgrade edge. Keep enough to supply every member.
                        let members = 1 + unit.formation.min(2);
                        g.unit_resource_base_cost(successor) * f64::from(members)
                    });
                *need.entry(resource).or_default() += bill;
            }
        }
        for city in g.cities.values().filter(|city| city.owner == pid) {
            // One paid order can cover only one matching queue entry.
            let mut committed = city.strategic_resource_commitments.clone();
            for item in &city.queue {
                let (Item::Unit { unit } | Item::Formation { unit, .. }) = item else {
                    continue;
                };
                let Some(resource) = g
                    .rules
                    .units
                    .get_interned(*unit)
                    .and_then(|s| s.requires_resource)
                else {
                    continue;
                };
                let bill = g.unit_resource_cost(city.id, item);
                if !committed.is_empty()
                    && committed
                        .remove(&Game::item_progress_key(item))
                        .is_some_and(|paid| paid >= bill)
                {
                    continue;
                }
                *need.entry(resource).or_default() += bill;
            }
        }
        let mut spares: Vec<BarterSpare> = g
            .rules
            .resources
            .iter()
            .filter_map(|(id, spec)| {
                let resource = format!("RESOURCE_{}", id.as_str().to_ascii_uppercase());
                if held.contains(&resource) {
                    return None;
                }
                let (amount, luxury) = match spec.class.as_str() {
                    "luxury" => (g.connected_resource_count(pid, id.as_str()) - 1, true),
                    "strategic" => {
                        let spare = g.strategic_stockpile(pid, *id)
                            - need.get(id).copied().unwrap_or(0.0)
                            - BARTER_STRATEGIC_RESERVE;
                        (spare.floor().clamp(0.0, f64::from(i32::MAX)) as i32, false)
                    }
                    _ => return None,
                };
                (amount > 0).then(|| BarterSpare {
                    resource,
                    resource_id: id.as_str().to_string(),
                    amount: amount as u32,
                    luxury,
                })
            })
            .collect();
        spares.sort_by_shared(|left, right| {
            right
                .luxury
                .cmp(&left.luxury)
                .then_with(|| left.resource.cmp(&right.resource))
        });
        spares
    }

    /// `siege-buys-the-gun-resource`: the strategic purchases the Domination
    /// campaign's walled target asks for, strongest gun first. Empty with the
    /// gene off, off a Domination seat, or without a walled campaign target
    /// whose owner we fight or the plan names.
    ///
    /// A gun asks when our tech unlocks it, it out-hits every land siege gun
    /// we can build or field now, its blow can take the city (the
    /// `breakers-match-the-walls` model), and its resource neither stands in
    /// the stockpile nor arrives within [`GUN_RESOURCE_WAIT_TURNS`] of income.
    /// A fuel-burning gun we field or queue asks again when its fuel runs
    /// under [`GUN_RESOURCE_FUEL_LOW_TURNS`] turns of upkeep. The air wing's
    /// metal (`air_wing_resource_want`) comes last, target or none.
    pub fn siege_gun_resource_wants(&self, g: &Game, pid: usize) -> Vec<GunResourceWant> {
        let mut wants = self.siege_gun_wants_for_target(g, pid);
        if let Some(want) = self.air_wing_resource_want(g, pid) {
            if wants.iter().all(|other| other.resource != want.resource) {
                wants.push(want);
            }
        }
        wants
    }

    /// `siege-buys-the-gun-resource`: the Bomber's metal (Aluminum) the air
    /// wing waits on. -d8, 85 Emperor games reaching Advanced Flight: 22 (26%)
    /// had no Aluminum income or stock five turns after it, and those flew a
    /// median 0 Bombers thirty turns on (10 of 13 none) against 3 with it; a
    /// met rival offered Aluminum in 15 of the 22. Live G356 took Advanced
    /// Flight at turn 135 with an Aerodrome from 127, and the surge appointed
    /// "raise an aerodrome and 0 bombers", `air_surge_bomber_goal` capped by
    /// an income of none. Asked while the surge or Domination air readiness
    /// wants Bombers, the Bomber is at most [`AIR_WING_RESOURCE_TECHS`] away,
    /// and the goal cannot field the launch wing; the block is the stock that
    /// lifts the goal to it ([`AdvancedAi::air_surge_launch_stock`]), all of
    /// it or nothing.
    ///
    /// `bombers-fly-on-a-small-stock`: the ask is the small stock that trains
    /// the launch wing and fuels it
    /// [`super::air_surge::AIR_WING_SMALL_STOCK_TURNS`] turns (never under one
    /// Bomber and a turn of the wing's upkeep), and it stops once the seat's
    /// goal fields the launch wing. Live Emperor 10-08/09: a rival at peace
    /// offered Aluminum on 361 wait-turns, under the asked block on 224
    /// (median 14 against 30), so the all-or-nothing want held "no_seller";
    /// and of the Aluminum asks a rival answered, 0 of 28 above 15 were
    /// accepted against 2 of 8 at 15 or less.
    fn air_wing_resource_want(&self, g: &Game, pid: usize) -> Option<GunResourceWant> {
        let small_stock = self.bombers_fly_on_a_small_stock;
        if !self.siege_buys_the_gun_resource
            || Self::air_surge_missing_techs(g, pid) > AIR_WING_RESOURCE_TECHS
            || Self::air_surge_bomber_goal_after_spending(g, pid, 0.0, 0.0, small_stock)
                >= super::air_surge::AIR_SURGE_LAUNCH_BOMBERS
            || !self.air_wing_wants_bombers(g, pid)
        {
            return None;
        }
        let bomber = Self::air_surge_bomber(g, pid)?;
        let (resource, needed) = Self::air_surge_launch_stock(g, pid, small_stock)?;
        let stock = g.strategic_stockpile(pid, resource);
        let mut amount = (needed - stock).ceil();
        if small_stock {
            let spec = &g.rules.units[bomber];
            let floor = spec.resource_cost
                + super::air_surge::AIR_SURGE_LAUNCH_BOMBERS as f64 * spec.resource_maintenance;
            amount = amount.max(floor.ceil());
        }
        if amount < 1.0 || stock + amount > g.strategic_stockpile_capacity(pid) {
            return None;
        }
        think!(self.journal(), Military, Detail,
            "Air wing: the {} waits on {}", bomber, resource;
            "{} {} trains and keeps {} Bombers through the {}; the goal reads {} now",
            amount, resource, super::air_surge::AIR_SURGE_LAUNCH_BOMBERS,
            if small_stock { "first turns of the wing" } else { "grace window" },
            self.air_wing_bomber_goal(g, pid));
        Some(GunResourceWant {
            resource: format!("RESOURCE_{}", resource.as_str().to_ascii_uppercase()),
            resource_id: resource.as_str().to_string(),
            amount: amount as u32,
            minimum: amount as u32,
            unit: bomber.as_str().to_string(),
            guns: super::air_surge::AIR_SURGE_LAUNCH_BOMBERS,
            hit: 0.0,
            renewal: false,
        })
    }

    /// `aluminum-buys-the-tile`: whether the empire wants Aluminum it draws
    /// none of: revealed to us, no income, and either a unit we have the
    /// technology for needs it (`strategic_deposits_wanted`) or the air wing
    /// wants Bombers at most [`AIR_WING_RESOURCE_TECHS`] technologies away.
    fn aluminum_tile_wanted(&self, g: &Game, pid: usize) -> bool {
        let aluminum = crate::name!("aluminum");
        let player = &g.players[pid];
        let revealed = g.rules.resources.get(&aluminum).is_some_and(|spec| {
            spec.tech
                .as_ref()
                .is_none_or(|tech| player.techs.contains(tech))
        });
        revealed
            && g.strategic_resource_rate(pid, aluminum.as_str()) <= 0.0
            && (self.strategic_deposits_wanted(g, pid).contains(&aluminum)
                || (Self::air_surge_missing_techs(g, pid) <= AIR_WING_RESOURCE_TECHS
                    && self.air_wing_wants_bombers(g, pid)))
    }

    /// `aluminum-tile-spends-the-war-chest`: the reserve the Aluminum tile buy
    /// keeps, given the purchase pass's `reserve`: one and a half turns of the
    /// army's upkeep and a threatened city's emergency defender, never more
    /// than `reserve`. The purchase pass's base, war-treasury and Settler-fund
    /// terms exist to keep Gold for the war; the tile is what the war's
    /// Bombers wait on. `reserve` itself with the gene off.
    ///
    /// Live Immortal civvis-20261026T070741Z led the Production table from
    /// turn 100 to 150 and landed Advanced Flight at 124. From then on it
    /// held a 135-Gold Aluminum tile 22 times, "would leave less than the
    /// 1669 reserve", drew no Aluminum until 170, flew no Bomber, kept every
    /// siege staged against 400 walls, and lost on Culture at 178. Of the 13
    /// retained games of October 22-26 with the hold, four held it 7-46 turns
    /// against reserves of 560-1,669 for 100-135-Gold tiles.
    ///
    /// Every buy reads the live treasury, so this and the other bypasses
    /// (`age-closer-spends-the-reserve`'s deficit floor) never spend the same
    /// Gold twice; `launcher-war-skips-the-reserve` spends none.
    pub(super) fn aluminum_tile_reserve(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
        reserve: f64,
    ) -> f64 {
        if !self.aluminum_tile_spends_the_war_chest {
            return reserve;
        }
        let upkeep = super::gold_and_cards::upgrade_floor_from(0.0, g.unit_gold_maintenance(pid));
        self.reserve_for_the_threatened_city(g, pid, plan, upkeep)
            .min(reserve)
    }

    /// `aluminum-buys-the-tile`: buy the cheapest unowned Aluminum tile one
    /// of our cities can buy, while the empire wants Aluminum and draws none,
    /// leaving `reserve` (the purchase pass's, `purchases-keep-the-upkeep-
    /// reserve` included) in the treasury. True when bought. Over 10-13/14,
    /// 34 of 67 Immortal runs past Radio owned no Aluminum fifteen turns on,
    /// the air wing journalled "waits on aluminum" in every strong run, and 6
    /// of the dry runs had an unowned deposit within 3 tiles of a city.
    pub(super) fn aluminum_tile_purchase(&self, g: &mut Game, pid: usize, reserve: f64) -> bool {
        if !self.aluminum_buys_the_tile || !self.aluminum_tile_wanted(g, pid) {
            return false;
        }
        let aluminum = crate::name!("aluminum");
        let best = self
            .legal_purchase_actions(g, pid)
            .into_iter()
            .filter_map(|action| match action {
                Action::BuyPlot { city, pos, cost }
                    if g.map.get(pos).is_some_and(|tile| {
                        tile.resource.as_ref() == Some(&aluminum) && tile.owner_city.is_none()
                    }) =>
                {
                    Some((cost, city, pos, action))
                }
                _ => None,
            })
            .min_by(|left, right| left.0.total_cmp(&right.0).then(left.2.cmp(&right.2)));
        let Some((cost, city, pos, action)) = best else {
            return false;
        };
        if g.players[pid].gold + f64::EPSILON < reserve + cost {
            think!(self.journal(), Economy, Detail,
                   "The Aluminum tile waits on the treasury";
                   "aluminum-buys-the-tile: {cost:.0} Gold for the tile at {pos:?} would leave less than the {reserve:.0} reserve";
                   pos);
            return false;
        }
        if g.apply(pid, &action).is_err() {
            return false;
        }
        let name = g
            .cities
            .get(&city)
            .map(|c| c.name.clone())
            .unwrap_or_default();
        think!(self.journal(), Economy, Decision,
               "{} buys the Aluminum tile", name;
               "aluminum-buys-the-tile: {cost:.0} Gold; the empire wants Aluminum and draws none";
               pos);
        true
    }

    /// The siege guns' wants for the walled campaign target.
    fn siege_gun_wants_for_target(&self, g: &Game, pid: usize) -> Vec<GunResourceWant> {
        // `war-in-hand-buys-the-gun-resource`: a war in hand opens the want
        // under any victory target. Domination only with the gene off.
        if !self.siege_buys_the_gun_resource || !self.gun_resource_campaign_open(g, pid) {
            return Vec::new();
        }
        let Some(plan) = self.plan.as_ref() else {
            return Vec::new();
        };
        let Some((cid, city)) = plan
            .target_city
            .and_then(|cid| g.cities.get(&cid).map(|city| (cid, city)))
        else {
            return Vec::new();
        };
        if city.owner == pid
            || city.wall_hp <= 0
            || !(g.is_at_war(pid, city.owner) || plan.target_player == Some(city.owner))
        {
            return Vec::new();
        }
        // Our best gun now, read as `breakers_matched_to_walls` reads it.
        let buildable = g
            .player_city_ids(pid)
            .into_iter()
            .flat_map(|ours| g.producible_items(pid, ours))
            .filter_map(|item| match item {
                Item::Unit { unit } => {
                    let spec = &g.rules.units[&unit];
                    land_gun(spec).then(|| spec.ranged_attack_strength())
                }
                _ => None,
            });
        let fielded = g
            .units
            .values()
            .filter(|unit| unit.owner == pid && land_gun(&g.rules.units[unit.kind]))
            .map(|unit| g.rules.units[unit.kind].ranged_attack_strength());
        let best_now = buildable.chain(fielded).fold(0.0_f64, f64::max);
        let defense = g.city_strength(cid);
        let walls = f64::from(city.wall_hp);
        let health = f64::from(city.hp.max(0));
        let target_turns = self
            .breakers_matched_to_walls(g, pid, cid)
            .map_or(BREAKER_MATCH_DEFAULT_TURNS, |matched| matched.target_turns);
        let stock_guns = super::objective_board::breaker_guns_wanted(city);
        let player = &g.players[pid];
        let room = g.strategic_stockpile_capacity(pid);
        let mut wants = Vec::new();
        for (kind, spec) in g.rules.units.iter() {
            let Some(resource) = spec.requires_resource else {
                continue;
            };
            if !land_gun(spec)
                || !spec.buildable
                || spec.tech.is_some_and(|tech| !player.techs.contains(&tech))
                || spec
                    .civic
                    .is_some_and(|civic| !player.civics.contains(&civic))
                || spec
                    .unique_to
                    .as_deref()
                    .is_some_and(|civ| !g.owns_civ_unique(pid, civ))
                || g.player_unit_replacement(pid, *kind) != *kind
                || g.unit_is_obsolete(pid, *kind)
            {
                continue;
            }
            let hit = expected_damage(spec.ranged_attack_strength(), defense);
            let guns = if self.breakers_match_the_walls {
                matched_guns(hit, walls, health, target_turns).map(|(guns, _, _)| guns)
            } else {
                (hit > BREAKER_MATCH_MIN_HIT).then_some(stock_guns.max(1))
            };
            let Some(guns) = guns else {
                continue;
            };
            let stock = g.strategic_stockpile(pid, resource);
            let income = g.strategic_resource_rate(pid, resource.as_str());
            let cost = spec.resource_cost.max(0.0);
            let fuel = spec.resource_maintenance.max(0.0);
            let have = g
                .units
                .values()
                .filter(|unit| unit.owner == pid && unit.kind == *kind)
                .count()
                + g.cities
                    .values()
                    .filter(|ours| ours.owner == pid)
                    .flat_map(|ours| ours.queue.iter())
                    .filter(|item| matches!(item, Item::Unit { unit } if unit == kind))
                    .count();
            let upkeep = have as f64 * fuel;
            let (amount, minimum, renewal, sized) = if fuel > 0.0
                && have > 0
                && income < upkeep
                && stock < upkeep * GUN_RESOURCE_FUEL_LOW_TURNS
            {
                (
                    upkeep * GUN_RESOURCE_FUEL_TURNS - stock,
                    upkeep * GUN_RESOURCE_FUEL_LOW_TURNS - stock,
                    true,
                    have,
                )
            } else if spec.ranged_attack_strength() > best_now
                && stock + income * GUN_RESOURCE_WAIT_TURNS < cost.max(fuel)
            {
                let gun = cost + fuel * GUN_RESOURCE_FUEL_TURNS;
                (
                    guns as f64 * gun - stock,
                    cost + fuel * GUN_RESOURCE_FUEL_LOW_TURNS - stock,
                    false,
                    guns,
                )
            } else {
                continue;
            };
            let limit = (room - stock).max(0.0);
            let amount = amount.min(limit).ceil();
            let minimum = minimum.max(1.0).ceil();
            if amount < minimum {
                continue;
            }
            wants.push(GunResourceWant {
                resource: format!("RESOURCE_{}", resource.as_str().to_ascii_uppercase()),
                resource_id: resource.as_str().to_string(),
                amount: amount as u32,
                minimum: minimum as u32,
                unit: kind.as_str().to_string(),
                guns: sized,
                hit,
                renewal,
            });
        }
        wants.sort_by_shared(|left, right| {
            right
                .hit
                .partial_cmp(&left.hit)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| right.renewal.cmp(&left.renewal))
                .then_with(|| left.unit.cmp(&right.unit))
        });
        if let Some(want) = wants.first() {
            think!(self.journal(), Military, Detail,
                "Siege of {}: the {} waits on {}", city.name, want.unit, want.resource_id;
                "{} {} for {} gun(s) that hit {:.1} a shot against {:.0}, where our best gun now hits {:.1}{}",
                want.amount, want.resource_id, want.guns, want.hit, defense,
                expected_damage(best_now, defense),
                if want.renewal { "; the fielded guns' fuel runs low" } else { "" };
                city.pos);
        }
        wants
    }
}

#[cfg(test)]
mod tests;
