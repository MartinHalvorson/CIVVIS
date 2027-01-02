//! `threatened-city-buys-its-defender`: the plan's threatened city, with a
//! hostile land soldier of a player at war with us (or a barbarian) within
//! [`THREATENED_PURCHASE_REACH`] tiles, buys the strongest land defender its
//! purchase menu offers for Gold above the purchase upkeep floor. It buys
//! before the city takes damage, while the menu still sells one. At most one
//! purchase per city every [`THREATENED_PURCHASE_COOLDOWN`] standard turns,
//! as the turn's city-saving purchase.
//!
//! **Why (live Emperor, civvis-20261018T045526Z).** Cali was the plan's
//! threatened city from turn 35. Its menu sold a Warrior for 80 Gold and an
//! Archer for 120 at turns 38-40, while the treasury held 151-172 Gold and
//! the city built a nine-turn Archer. `emergency_city_defense_purchase` buys
//! only for a city already damaged (`besieged_city_item`), and
//! `imminent_major_war_defense_purchase` needs `siege-preempts-the-queue`,
//! which the live seat does not arm. By turn 41, when Cali was damaged, a
//! unit stood in it and the host's menu no longer sold a land soldier. Cali
//! fell at 43, and Bogotá, Guayaquil and Popayán followed by turn 108.
//! Across the 164 retained Emperor runs of 10-16/18, 37 lost a city by turn
//! 100.
//!
//! An already-armed native seat can buy the frontier's first local shooter
//! during peace when two observed siege units and a land capturer are in
//! range. Tawdenni had an affordable Archer while a French siege formed, but
//! the wartime-only purchase fired after France declared. The prepaid Settler
//! need not lose its queue to prepare the front. Off, nothing runs.

use super::frontier_walls_before_the_surprise::{MASSING_SOLDIERS, MASSING_TILES};
use super::*;

mod faith;

/// How near a hostile land soldier must stand to the threatened city.
pub(super) const THREATENED_PURCHASE_REACH: i32 = 3;

/// Standard turns between two defenders bought for one city.
pub(super) const THREATENED_PURCHASE_COOLDOWN: u32 = 4;

/// `threatened-city-buys-its-defender-2`: the least share of the strongest
/// land defender the city could train that a bought defender must reach.
/// Version 1 buys the strongest body the reserve reaches. Across 119 live
/// Emperor runs (2026-10-15..19) it bought 2.6 a game for 296 Gold: 121
/// Warriors, 67 Heavy Chariots, 54 Archers, 52 Horsemen and 5 Men-at-Arms,
/// 50 of the Warriors and 58 of the Heavy Chariots after turn 50 -- 20-28
/// strength bodies that cannot trade with a city's attackers and then sit in
/// the field army as the melee a siege cannot use. A 160-game live-shaped
/// screen read v1 at -17.3 pp (z -2.55). Short of the bar the Gold is kept
/// for the next purchase or the queue.
pub(super) const DEFENDER_ERA_SHARE: f64 = 0.8;

const WARNING_GUN_REACH: i32 = 4;
const WARNING_CAPTURE_REACH: i32 = 3;
const WARNING_SHOOTER_REACH: i32 = 2;
const WARNING_POWER_RATIO: f64 = 2.0;

enum DefenderNeed {
    Immediate,
    Siege,
    Opening { min_power: f64 },
}

impl AdvancedAi {
    /// See the module. True when a defender was bought. Exact no-op with the
    /// gene off.
    pub(super) fn threatened_city_defender_purchase(
        &mut self,
        g: &mut Game,
        pid: usize,
        threatened_city: Option<u32>,
    ) -> bool {
        if !self.threatened_city_buys_its_defender_2 {
            return false;
        }
        let native_menu = pid == crate::game::MIRRORED_SEAT
            && !g.host_observed.is_empty()
            && !g.host_purchasable.is_empty();
        if threatened_city.is_none() && !native_menu {
            return false;
        }
        let visible = g.player_vision_frame(pid);
        let immediate = threatened_city.filter(|cid| {
            g.cities.get(cid).is_some_and(|city| {
                city.owner == pid
                    && g.units.values().any(|unit| {
                        let spec = &g.rules.units[unit.kind];
                        unit.owner != pid
                            && (g.barb_pid == Some(unit.owner) || g.is_at_war(pid, unit.owner))
                            && Self::defender_is_land_military(spec)
                            && g.wdist(unit.pos, city.pos) <= THREATENED_PURCHASE_REACH
                            && g.sees(&visible, unit.pos)
                    })
            })
        });
        let immediate = immediate.or_else(|| {
            native_menu
                .then(|| self.native_unguarded_frontier(g, pid, &visible))
                .flatten()
        });
        let budget = g.players[pid].gold - self.purchase_upkeep_floor(g, pid, 0.0);
        let target = immediate
            .map(|city| (city, DefenderNeed::Immediate))
            .or_else(|| {
                if !native_menu || budget <= 0.0 {
                    return None;
                }
                self.native_prewar_shooter_city(g, pid, &visible, budget)
                    .map(|city| (city, DefenderNeed::Siege))
                    .or_else(|| self.opening_purchase_frontier(g, pid, budget))
            });
        let Some((cid, need)) = target else {
            return false;
        };
        let city_name = g.cities[&cid].name.clone();
        let turn = g.turn;
        if self.defender_purchase_on_cooldown(g, cid) {
            return false;
        }
        let era_floor = match need {
            DefenderNeed::Opening { min_power } => min_power,
            _ => DEFENDER_ERA_SHARE * Self::best_land_defender_power(g, pid, cid),
        };
        let candidate = g
            .legal_purchase_actions_for_city(pid, cid)
            .0
            .into_iter()
            .filter_map(|action| {
                let Action::Buy {
                    city: buyer,
                    unit,
                    formation,
                    currency,
                } = &action
                else {
                    return None;
                };
                if *buyer != cid || *formation != 0 || currency != "gold" {
                    return None;
                }
                let spec = g.rules.units.get(unit)?;
                if spec.class != "military"
                    || spec.siege
                    || spec.promotion_class == "recon"
                    || matches!(spec.domain.as_deref(), Some("sea" | "air"))
                {
                    return None;
                }
                let price = g.unit_purchase_cost(pid, cid, unit.as_str(), "gold")?;
                if !price.is_finite() || price <= 0.0 || price > budget + 1e-9 {
                    return None;
                }
                if matches!(need, DefenderNeed::Siege) && spec.ranged_attack_strength() < 25.0 {
                    return None;
                }
                let power = spec.strength.max(spec.ranged_attack_strength());
                if power + 1e-9 < era_floor {
                    return None;
                }
                Some((power, price, unit.to_string(), action.clone()))
            })
            // The strongest; the cheaper on a tie; then the name, so the pick
            // is deterministic.
            .max_by(|left, right| {
                left.0
                    .total_cmp(&right.0)
                    .then_with(|| right.1.total_cmp(&left.1))
                    .then_with(|| right.2.cmp(&left.2))
            });
        let Some((_, price, unit, action)) = candidate else {
            return false;
        };
        let gold = g.players[pid].gold;
        if g.apply(pid, &action).is_err() {
            return false;
        }
        self.threatened_defender_bought.insert(cid, turn);
        if matches!(need, DefenderNeed::Opening { .. }) {
            think!(self.journal(), Military, Decision,
                "{city_name} buys a {} before the invasion", plain(&unit);
                "threatened-city-buys-its-defender: visible column, no guard or quick build, {price:.0} of {gold:.0} Gold");
        } else if matches!(need, DefenderNeed::Siege) {
            think!(self.journal(), Military, Decision,
                   "{city_name} buys a {} before the siege can declare", plain(&unit);
                   "two observed siege units and a capturer of the same major are close; {price:.0} of {gold:.0} Gold and no production queue displaced");
        } else {
            think!(self.journal(), Military, Decision,
                   "{city_name} buys a {} while the threat is still at its door", plain(&unit);
                   "threatened-city-buys-its-defender: a hostile land soldier within {THREATENED_PURCHASE_REACH} tiles; {price:.0} of {gold:.0} Gold, before the city's menu stops selling one");
        }
        true
    }

    /// Nuri had 102 Gold, an 80 Gold Warrior and 40 turns of walls
    /// left. Four Brazilian Warriors were visible. The capital spent
    /// 100 on a Builder instead, two turns before war. A slow queue
    /// cannot substitute for a defender the city can buy immediately.
    fn opening_purchase_frontier(
        &self,
        g: &Game,
        pid: usize,
        budget: f64,
    ) -> Option<(u32, DefenderNeed)> {
        if !self.plays_planning_rules()
            || !Self::early_archers_window_open(g, pid)
            || g.at_war_with_a_major(pid)
        {
            return None;
        }
        let mut best = None;
        for cid in g.player_city_ids(pid) {
            let city = &g.cities[&cid];
            if !Self::frontier_watch_city(g, pid, cid)
                || city.original_owner != pid
                || self.defender_purchase_on_cooldown(g, cid)
                || Self::capital_garrison(g, pid, cid) != 0
            {
                continue;
            }
            let Some(offers) = g.host_purchasable.get(&cid) else {
                continue;
            };
            let affordable = offers
                .iter()
                .filter_map(|(key, offer)| {
                    let price = offer.gold?;
                    let spec = g.rules.units.get(key.strip_prefix("unit:")?)?;
                    (price > 0.0 && price <= budget && spec.is_land_soldier() && !spec.siege)
                        .then(|| spec.strength.max(spec.ranged_attack_strength()))
                })
                .fold(0.0, f64::max);
            if affordable == 0.0 {
                continue;
            }
            let mut columns = BTreeMap::<usize, (u32, i32, f64)>::new();
            for u in Self::capital_watch_seen(g, pid, city.pos, MASSING_TILES) {
                let spec = &g.rules.units[u.kind];
                if spec.siege
                    || !spec.is_melee_capable()
                    || u.hp < 50
                    || g.is_embarked(u)
                    || !g.host_observed.contains(&u.pos)
                    || !self.opening_invasion_rival(g, pid, u.owner)
                {
                    continue;
                }
                let entry = columns.entry(u.owner).or_insert((0, MASSING_TILES, 0.0));
                entry.0 += 1;
                entry.1 = entry.1.min(g.wdist(u.pos, city.pos));
                entry.2 = entry.2.max(spec.strength);
            }
            // Compare with the approaching army when training is too
            // slow. A Slinger (15) can contest Warriors (20), but cannot
            // justify emptying the treasury against Swordsmen.
            let Some((_, nearest, strongest)) = columns
                .values()
                .copied()
                .filter(|(count, _, _)| *count >= MASSING_SOLDIERS)
                .min_by_key(|&(_, distance, _)| distance)
            else {
                continue;
            };
            let min_power = (strongest * 0.75).max(15.0);
            if affordable < min_power {
                continue;
            }
            // Require actual evidence of slow production. Withdraw this
            // exception if any available wall or defender lacks a quote.
            let mut slow = false;
            for item in g.producible_items(pid, cid) {
                if !Self::active_queue_answers_siege(g, &item) {
                    continue;
                }
                slow = g
                    .host_production_turns(cid, &item)
                    .is_some_and(|t| t.is_finite() && t > 3.0);
                if !slow {
                    break;
                }
            }
            if slow && best.is_none_or(|(old, _)| (nearest, cid) < old) {
                best = Some(((nearest, cid), min_power));
            }
        }
        best.map(|((_, cid), min_power)| (cid, DefenderNeed::Opening { min_power }))
    }

    fn defender_is_land_military(spec: &crate::rules::UnitSpec) -> bool {
        spec.class == "military" && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
    }

    fn defender_purchase_on_cooldown(&self, g: &Game, cid: u32) -> bool {
        self.threatened_defender_bought
            .get(&cid)
            .is_some_and(|bought| {
                g.turn.saturating_sub(*bought) < g.standard_duration(THREATENED_PURCHASE_COOLDOWN)
            })
    }

    /// While the plan watched Aigai, a Warrior was already beside
    /// Alexandroupoli with two more Ethiopians close. Both cities and the
    /// capital offered an Archer for 120 Gold. Pella bought it five tiles
    /// away. Only fill an unclaimed emergency slot, using the usual local
    /// price, strength, reserve and cooldown checks above.
    fn native_unguarded_frontier(&self, g: &Game, pid: usize, visible: &TileBits) -> Option<u32> {
        if !g
            .players
            .iter()
            .any(|p| p.id != pid && p.alive && p.is_major() && g.is_at_war(pid, p.id))
        {
            return None;
        }
        let capital = Self::capital_watch_city(g, pid)?;
        let center = g.cities[&capital].pos;
        let reach = THREATENED_PURCHASE_REACH;
        let mut invading = Vec::new();
        for u in g.units.values() {
            if u.owner == pid
                || !g.is_at_war(pid, u.owner)
                || !g.host_observed.contains(&u.pos)
                || !g.sees(visible, u.pos)
                || !Self::defender_is_land_military(&g.rules.units[u.kind])
                || !g.unit_visible_to(u.id, pid)
            {
                continue;
            }
            if g.wdist_capped(center, u.pos, reach) <= reach {
                return None;
            }
            if !g.is_embarked(u) && Self::capital_watch_suspect(g, pid, u.owner) {
                invading.push(u);
            }
        }
        if invading.len() < 2 {
            return None;
        }
        g.player_city_ids(pid)
            .into_iter()
            .filter_map(|cid| {
                let city = &g.cities[&cid];
                if city.is_capital
                    || city.original_owner != pid
                    || !g.host_purchasable.contains_key(&cid)
                    || self.defender_purchase_on_cooldown(g, cid)
                    || Self::capital_garrison(g, pid, cid) != 0
                {
                    return None;
                }
                let mut groups = BTreeMap::<usize, (u32, u32)>::new();
                for u in &invading {
                    let distance = g.wdist_capped(city.pos, u.pos, reach);
                    if distance <= reach {
                        let (adjacent, total) = groups.entry(u.owner).or_default();
                        let spec = &g.rules.units[u.kind];
                        *adjacent +=
                            u32::from(distance == 1 && !spec.siege && spec.is_melee_capable());
                        *total += 1;
                    }
                }
                let pressure = groups
                    .into_values()
                    .filter(|&(adjacent, total)| adjacent > 0 && total >= 2)
                    .max()?;
                Some((pressure, std::cmp::Reverse(cid)))
            })
            .max()
            .map(|(_, std::cmp::Reverse(cid))| cid)
    }

    /// Read actual native contact, plot visibility and purchase quotes. A
    /// friend, peace treaty, ally, a lone gun or a settlement convoy without
    /// siege is not evidence that a city needs to spend its reserve.
    fn native_prewar_shooter_city(
        &self,
        g: &Game,
        pid: usize,
        visible: &TileBits,
        budget: f64,
    ) -> Option<u32> {
        let majors: BTreeSet<usize> = g
            .players
            .iter()
            .filter(|r| r.id != pid && r.alive && r.is_major() && !g.same_team(pid, r.id))
            .map(|r| r.id)
            .collect();
        if majors.iter().any(|&rival| g.is_at_war(pid, rival)) {
            // Reserve the only emergency purchase for an existing war.
            return None;
        }
        let power = g.military_power(pid).max(1.0);
        let eligible: BTreeSet<_> = majors
            .into_iter()
            .filter(|&rival| {
                g.has_met(pid, rival)
                    && !g.are_friends(pid, rival)
                    && !g.are_allied(pid, rival)
                    && g.peace_treaty_until(pid, rival).is_none()
                    && g.military_power(rival) >= WARNING_POWER_RATIO * power
            })
            .collect();
        if eligible.is_empty() {
            return None;
        }
        let foreign: Vec<_> = g
            .units
            .values()
            .filter(|u| {
                eligible.contains(&u.owner)
                    && u.hp >= 60
                    && !g.is_embarked(u)
                    && g.host_observed.contains(&u.pos)
                    && g.sees(visible, u.pos)
                    && Self::defender_is_land_military(&g.rules.units[u.kind])
            })
            .collect();
        if foreign.len() < 3 {
            return None;
        }
        g.player_city_ids(pid).into_iter().filter_map(|cid| {
            let city = &g.cities[&cid];
            if city.is_capital || city.original_owner != pid || self.defender_purchase_on_cooldown(g,cid) {
                return None;
            }
            let offers_shooter = g.host_purchasable.get(&cid)?.iter().any(|(key, entry)| {
                entry.gold.is_some_and(|price| price.is_finite() && price > 0.0 && price <= budget)
                    && key.strip_prefix("unit:")
                        .and_then(|unit| g.rules.units.get(unit))
                        .is_some_and(|spec| Self::defender_is_land_military(spec)
                            && !spec.siege && spec.promotion_class != "recon"
                            && spec.ranged_attack_strength() >= 25.0)
            });
            if !offers_shooter {
                return None;
            }
            let at = city.pos;
            let mut groups = BTreeMap::<usize,(u32,u32,u32)>::new();
            for unit in &foreign {
                let spec = &g.rules.units[unit.kind];
                let distance = g.wdist_capped(at, unit.pos, WARNING_GUN_REACH);
                if distance > WARNING_GUN_REACH {
                    continue;
                }
                let (guns, close, takers) = groups.entry(unit.owner).or_default();
                if spec.siege {
                    *guns += 1;
                    *close += u32::from(distance <= WARNING_CAPTURE_REACH);
                } else if distance <= WARNING_CAPTURE_REACH && spec.is_melee_capable() {
                    *takers += 1;
                }
            }
            let pressure = groups.values().filter(|(guns, close, takers)| *guns >= 2 && *close > 0 && *takers > 0)
                .map(|(guns, close, takers)| (*close,*guns,*takers)).max()?;
            let local_shooter = g.units.values().any(|u| {
                if u.owner != pid || u.hp < 50 || g.is_embarked(u) || u.linked_to.is_some()
                    || g.wdist_capped(at,u.pos,WARNING_SHOOTER_REACH) > WARNING_SHOOTER_REACH
                {
                    return false;
                }
                let spec = &g.rules.units[u.kind];
                Self::defender_is_land_military(spec) && !spec.siege
                    && spec.promotion_class != "recon" && spec.ranged_attack_strength() >= 25.0
            });
            let imminent_shooter = city.queue.first().is_some_and(|head| {
                matches!(head, Item::Unit { unit } if g.rules.units.get(unit).is_some_and(|spec|
                    Self::defender_is_land_military(spec) && !spec.siege && spec.promotion_class != "recon"
                        && spec.ranged_attack_strength() >= 25.0))
                    && g.host_production_turns(cid,head)
                        .is_some_and(|turns| turns.is_finite() && turns > 0.0 && turns <= 1.0)
            });
            (!local_shooter && !imminent_shooter)
                .then_some((pressure, std::cmp::Reverse(cid)))
        }).max().map(|(_,std::cmp::Reverse(cid))| cid)
    }
}

impl AdvancedAi {
    /// The strongest land defender `cid` could train now, by the same
    /// `max(strength, ranged attack)` the purchase ranks on, whatever the
    /// treasury holds. Zero when it can train none.
    fn best_land_defender_power(g: &Game, pid: usize, cid: u32) -> f64 {
        g.rules
            .units
            .iter()
            .filter(|(_, spec)| {
                spec.class == "military"
                    && !spec.siege
                    && spec.promotion_class != "recon"
                    && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
            })
            .filter(|(unit, _)| g.can_produce(pid, cid, &Item::Unit { unit: **unit }))
            .map(|(_, spec)| spec.strength.max(spec.ranged_attack_strength()))
            .fold(0.0, f64::max)
    }
}

#[cfg(test)]
mod tests;
