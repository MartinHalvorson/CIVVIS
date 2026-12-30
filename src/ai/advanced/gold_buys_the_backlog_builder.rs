//! `gold-buys-the-backlog-builder` (opt-in): past the opening, while the
//! empire holds fewer Builders than its unimproved worked tiles call for, the
//! treasury buys one.
//!
//! **Why (live, 38 Emperor/Immortal games on 2026-11-02).**
//! - Of the worked land tiles, 71% stood unimproved at t40, 64% at t60, 48%
//!   at t80 and 36% at t100. Per game, 4.7, 6.5 and 6.3 of them could take an
//!   improvement now (a resource, hills, flat farmland) at t40, t60 and t80,
//!   against 1.0, 1.6 and 2.3 Builders afield.
//! - `builder_backlog_item` (`builder-before-the-army-3`, armed) asks for one
//!   Builder per three of those tiles, at most one per two cities. In 17 of
//!   38 games at t40 and 13 at t60 the Builders afield plus those training
//!   fell short of that quota; its one-per-two-cities cap bound in only 5-8.
//!   The queues were on Campus (`campus-unlock-every-lane`), Granary, Walls
//!   and Settler claims, each of which the backlog step sits behind.
//! - Gold does not compete with those queues. A displaced soldier costs
//!   cities at Immortal (`first-campus-takes-a-filler`, parked), so the
//!   Builder is bought rather than moved up the queue.
//!
//! **The rule.** In the purchase phase, after the opening Builder
//! (`gold-buys-the-opening-builder`) and the idle route's Trader, at peace
//! with every major, with no city threatened, before standard turn 225 (live
//! t150), with two or more cities: when Builders afield plus those in any
//! queue are below `builder_backlog_item`'s quota, buy one Builder above the
//! purchase upkeep floor. The city is the one owning the most unimproved
//! worked tiles; on a tie one at or one short of its housing (an improvement
//! there pays half a Housing besides its yield: 54% of our Lv 7 cities were
//! capped at t60 with a median 0 housing improvements), then the weakest
//! producer (Gold is worth most where Production is scarce), then the
//! cheapest. A city whose slotted cards
//! already speed a Builder (Ilkum, Public Works) trains its own and is
//! skipped, as is one attacked within four turns or with a barbarian raider
//! in its home ring. One purchase a turn. Off, nothing runs.

//! **Monumentality Golden/Heroic Age Faith purchases.** When the empire holds
//! the `monumentality` dedication (`COMMEMORATION_INFRASTRUCTURE` in
//! `DLC/Expansion2/Data/Expansion1_Moments.xml`:
//! `COMMEMORATION_INFRASTRUCTURE_GA_PURCHASE_CIVILIAN`, 30% Faith/Gold
//! discounts for Settlers and Builders, and `+2` Builder movement), surplus
//! Faith above all active Faith reserves (`culture_band_bank`,
//! `religion_seat_apostle_reserve`, `inquisition_faith_reserve`,
//! `counterweight_bank_held`, and a 300-Faith reserve for a founded Religion
//! seat) buys one high-tempo civilian per turn before Gold spends: an
//! idle-slot Trader first, then an expansion Settler (preferring a Magnus
//! Provision city with zero population loss, then housing-capped populous
//! cities), then a backlog or repair Builder (preferring a Liang city for
//! extra charges, then the largest tile backlog). When `war-faith-buys-the-army`
//! is active at war, military Faith keeps priority.

use super::*;

/// The window, in standard turns: 225 standard turns is live turn 150 at the
/// seat's Online speed. The unimproved share of worked land falls to about
/// a fifth by then.
pub(crate) const BACKLOG_BUILDER_END_STANDARD: u32 = 225;

/// A city attacked within this many turns is not where the Builder is bought.
const BACKLOG_BUILDER_ATTACK_MEMORY: u32 = 4;

/// Maximum Settlers already walking before Monumentality pauses buying more.
const MONUMENTALITY_MAX_SETTLERS_AFIELD: usize = 3;

/// Faith kept in reserve by a Religion seat that has already founded its
/// religion so Monumentality only spends genuine surplus above its spreaders.
const MONUMENTALITY_RELIGION_RESERVE_STANDARD: f64 = 300.0;

impl AdvancedAi {
    /// Whether `pid` currently holds the Monumentality Golden/Heroic Age
    /// dedication (`COMMEMORATION_INFRASTRUCTURE`), which allows purchasing
    /// civilian units with Faith and discounts Settlers and Builders by 30%.
    pub(super) fn monumentality_active(g: &Game, pid: usize) -> bool {
        matches!(g.players[pid].age.as_str(), "golden" | "heroic")
            && g.players[pid].dedications.contains("monumentality")
    }

    /// Faith that Monumentality civilian purchases must leave untouched for
    /// Rock Bands, Apostles, Inquisitors, counterweight spreaders, or an
    /// active Religion seat's missionary campaign.
    fn monumentality_faith_reserve(&self, g: &Game, pid: usize) -> f64 {
        let mut reserve = self.culture_band_bank(g, pid)
            + self.religion_seat_apostle_reserve(g, pid)
            + self.inquisition_faith_reserve(g, pid)
            + self.counterweight_bank_held(g, pid);
        if self.active_victory_target(g) == Some(VictoryTarget::Religion)
            && g.players[pid].religion.is_some()
        {
            reserve = reserve.max(g.game_speed.scale(MONUMENTALITY_RELIGION_RESERVE_STANDARD));
        }
        reserve
    }

    /// Whether `cid` is clear of recent attacks, local visible barbarian
    /// raiders, and nearby visible wartime hostile soldiers.
    fn monumentality_city_safe(g: &Game, pid: usize, cid: u32, plan: &StrategicPlan) -> bool {
        if plan.threatened_city == Some(cid) {
            return false;
        }
        let city = &g.cities[&cid];
        if city.last_attacked > 0
            && g.turn.saturating_sub(city.last_attacked) <= BACKLOG_BUILDER_ATTACK_MEMORY
        {
            return false;
        }
        let visible = g.player_vision_frame(pid);
        !g.units.values().any(|unit| {
            unit.owner != pid
                && g.sees(&visible, unit.pos)
                && g.unit_visible_to(unit.id, pid)
                && g.rules.units[unit.kind].class == "military"
                && g.wdist(unit.pos, city.pos) <= crate::ai::HOME_THREAT_RADIUS
                && (BasicAi::is_barbarian_raider(g, unit) || g.is_at_war(pid, unit.owner))
        })
    }

    /// Spend surplus Faith during a Monumentality Golden/Heroic Age on
    /// high-tempo civilian units: an idle-slot Trader first, then an expansion
    /// Settler (preferring Magnus Provision and housing-capped populous cities),
    /// then a backlog Builder (preferring Liang and cities with unimproved or
    /// pillaged tiles). One purchase per turn so Gold stays free for upgrades
    /// and emergencies while Faith reserves remain protected.
    pub(super) fn monumentality_faith_purchase(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> bool {
        // EXPERIMENT: a Religion seat's Faith buys no Builder, Settler or Trader.
        if self.victory_target == Some(VictoryTarget::Religion) && self.base.x_set("rel_nobuilder")
        {
            return false;
        }
        if !self.victory_planning
            || self.base.minor
            || self.base.barb
            || !Self::monumentality_active(g, pid)
        {
            return false;
        }
        let at_major_war = g.at_war_with_a_major(pid);
        if at_major_war && self.war_faith_buys_the_army_now(g, pid, plan) {
            return false;
        }
        let reserve = self.monumentality_faith_reserve(g, pid);
        let budget = g.players[pid].faith - reserve;
        if budget <= 0.0 {
            return false;
        }
        let cities = g.player_city_ids(pid);
        if cities.is_empty() {
            return false;
        }

        // 1. Idle trade route slot -> Trader for Faith.
        let capacity = g.trade_capacity(pid);
        let traders_afield = g
            .player_unit_ids(pid)
            .into_iter()
            .filter(|uid| g.units[uid].kind == "trader")
            .count() as i64;
        let traders_queued: i64 = cities
            .iter()
            .map(|cid| {
                g.cities[cid]
                    .queue
                    .iter()
                    .filter(|item| matches!(item, Item::Unit { unit } if *unit == "trader"))
                    .count() as i64
            })
            .sum();
        if capacity - g.active_routes(pid) - traders_afield - traders_queued > 0 {
            let trader = Item::Unit {
                unit: crate::name!("trader"),
            };
            let mut candidates: Vec<(bool, i64, u32)> = Vec::new();
            for &cid in &cities {
                if !Self::monumentality_city_safe(g, pid, cid, plan)
                    || !self.idle_route_origin_safe(g, pid, cid)
                    || !g.can_produce(pid, cid, &trader)
                    || g.purchase_is_blocked(cid, &trader)
                {
                    continue;
                }
                let Some(price) = g.unit_purchase_cost(pid, cid, "trader", "faith") else {
                    continue;
                };
                if price > budget + 1e-9 {
                    continue;
                }
                let training = g.cities[&cid]
                    .queue
                    .iter()
                    .any(|item| matches!(item, Item::Unit { unit } if *unit == "trader"));
                candidates.push((!training, (price * 100.0).round() as i64, cid));
            }
            candidates.sort_unstable();
            for (_, price, cid) in candidates {
                if g.apply(
                    pid,
                    &Action::Buy {
                        city: cid,
                        unit: crate::name!("trader"),
                        formation: 0,
                        currency: "faith".into(),
                    },
                )
                .is_ok()
                {
                    think!(self.journal(), Economy, Decision,
                        "{} buys a Trader with Faith under Monumentality", g.cities[&cid].name;
                        "monumentality-faith-civilians: {} slot(s), {} route(s), {} Trader(s) afield; {:.0} Faith of a {:.0} budget",
                        capacity, g.active_routes(pid), traders_afield, price as f64 / 100.0, budget);
                    return true;
                }
            }
        }

        // 2. Expansion Settler -> 30% discounted Faith Settler.
        let settlers_afield = g
            .player_unit_ids(pid)
            .into_iter()
            .filter(|uid| g.units[uid].kind == "settler")
            .count();
        let settlers_queued: usize = cities
            .iter()
            .map(|cid| {
                g.cities[cid]
                    .queue
                    .iter()
                    .filter(|item| matches!(item, Item::Unit { unit } if *unit == "settler"))
                    .count()
            })
            .sum();
        let settler_war_ok = if !at_major_war {
            true
        } else {
            let my_power = g.military_power(pid);
            let max_enemy = g
                .players
                .iter()
                .filter(|other| other.is_major() && other.id != pid && g.is_at_war(pid, other.id))
                .map(|other| g.military_power(other.id))
                .fold(0.0_f64, f64::max);
            // Against higher-difficulty rivals, military_power rarely exceeds
            // the enemy's even when a distant war poses no threat to our rear
            // cities. When no city is threatened and the army holds at least
            // one military unit per city, allow safe rear cities clear of
            // visible enemy soldiers to buy discounted Monumentality Settlers.
            my_power >= max_enemy
                || (self.plays_planning_rules()
                    && plan.threatened_city.is_none()
                    && self.counts(g, pid).military >= cities.len())
        };
        let war_enemies: Vec<Pos> = if at_major_war {
            let visible = g.player_vision_frame(pid);
            g.units
                .values()
                .filter(|unit| {
                    unit.owner != pid
                        && g.is_at_war(pid, unit.owner)
                        && g.rules.units[unit.kind].class == "military"
                        && g.sees(&visible, unit.pos)
                        && g.unit_visible_to(unit.id, pid)
                })
                .map(|unit| unit.pos)
                .collect()
        } else {
            Vec::new()
        };
        if plan.threatened_city.is_none()
            && settler_war_ok
            && settlers_afield < MONUMENTALITY_MAX_SETTLERS_AFIELD
            && cities.len() + settlers_afield + settlers_queued < plan.desired_cities
            && self.base.has_practical_settle_site(g, pid)
        {
            let settler = Item::Unit {
                unit: crate::name!("settler"),
            };
            let mut candidates = Vec::new();
            {
                let _memo = g.query_memo();
                for &cid in &cities {
                    let city = &g.cities[&cid];
                    if !Self::monumentality_city_safe(g, pid, cid, plan)
                        || war_enemies.iter().any(|pos| g.wdist(*pos, city.pos) <= 9)
                        || !g.can_produce(pid, cid, &settler)
                        || g.purchase_is_blocked(cid, &settler)
                    {
                        continue;
                    }
                    let Some(price) = g.unit_purchase_cost(pid, cid, "settler", "faith") else {
                        continue;
                    };
                    if price > budget + 1e-9 {
                        continue;
                    }
                    let no_pop_loss = !g.settler_consumes_population(pid, cid);
                    let pop_safe = city.pop >= 3;
                    let housing_capped =
                        pop_safe && g.city_housing(city) - f64::from(city.pop) < 2.0;
                    candidates.push((
                        !no_pop_loss,
                        !pop_safe,
                        !housing_capped,
                        std::cmp::Reverse(city.pop),
                        (price * 100.0).round() as i64,
                        cid,
                    ));
                }
            }
            candidates.sort_unstable();
            for (_, _, _, _, price, cid) in candidates {
                if g.apply(
                    pid,
                    &Action::Buy {
                        city: cid,
                        unit: crate::name!("settler"),
                        formation: 0,
                        currency: "faith".into(),
                    },
                )
                .is_ok()
                {
                    think!(self.journal(), Economy, Decision,
                        "{} buys a Settler with Faith under Monumentality", g.cities[&cid].name;
                        "monumentality-faith-civilians: {} cities and {} Settlers against {} wanted; {:.0} Faith of a {:.0} budget",
                        cities.len(), settlers_afield + settlers_queued, plan.desired_cities, price as f64 / 100.0, budget);
                    return true;
                }
            }
        }

        // 3. Backlog / repair Builder -> 30% discounted +2 MP Faith Builder.
        let unimproved_total = BasicAi::unimproved_worked_tiles(g, pid);
        let repair_tiles: usize = cities
            .iter()
            .map(|cid| {
                g.cities[cid]
                    .owned_tiles
                    .iter()
                    .filter(|pos| g.repairable_improvement_owner(**pos) == Some(pid))
                    .count()
            })
            .sum();
        let work_tiles = unimproved_total + repair_tiles;
        if work_tiles > 0 {
            let builders_afield = g
                .player_unit_ids(pid)
                .into_iter()
                .filter(|uid| g.units[uid].kind == "builder")
                .count();
            let builders_queued: usize = cities
                .iter()
                .map(|cid| {
                    g.cities[cid]
                        .queue
                        .iter()
                        .filter(|item| matches!(item, Item::Unit { unit } if *unit == "builder"))
                        .count()
                })
                .sum();
            let quota = work_tiles.div_ceil(3).min(cities.len().div_ceil(2)).max(1);
            if builders_afield + builders_queued < quota {
                let builder = Item::Unit {
                    unit: crate::name!("builder"),
                };
                let mut candidates = Vec::new();
                {
                    let _memo = g.query_memo();
                    for &cid in &cities {
                        if !Self::monumentality_city_safe(g, pid, cid, plan)
                            || !g.can_produce(pid, cid, &builder)
                            || g.purchase_is_blocked(cid, &builder)
                        {
                            continue;
                        }
                        let own_unimproved = BasicAi::unimproved_worked_tiles_in(g, pid, cid);
                        let own_repairs = g.cities[&cid]
                            .owned_tiles
                            .iter()
                            .filter(|pos| g.repairable_improvement_owner(**pos) == Some(pid))
                            .count();
                        let own_work = own_unimproved + own_repairs;
                        let extra_charges =
                            g.governor_effect(pid, cid, crate::name!("builder_charges")) as i32;
                        if own_work == 0 && extra_charges <= 0 {
                            continue;
                        }
                        let Some(price) = g.unit_purchase_cost(pid, cid, "builder", "faith") else {
                            continue;
                        };
                        if price > budget + 1e-9 {
                            continue;
                        }
                        let city = &g.cities[&cid];
                        let production = g.city_yields(cid).production;
                        let capped = g.city_housing(city) - f64::from(city.pop) < 2.0;
                        candidates.push((
                            std::cmp::Reverse(extra_charges),
                            std::cmp::Reverse(own_work),
                            !capped,
                            (production * 100.0).round() as i64,
                            (price * 100.0).round() as i64,
                            cid,
                        ));
                    }
                }
                candidates.sort_unstable();
                for (_, std::cmp::Reverse(own_work), _, _, price, cid) in candidates {
                    if g.apply(
                        pid,
                        &Action::Buy {
                            city: cid,
                            unit: crate::name!("builder"),
                            formation: 0,
                            currency: "faith".into(),
                        },
                    )
                    .is_ok()
                    {
                        think!(self.journal(), Economy, Decision,
                            "{} buys a Builder with Faith under Monumentality", g.cities[&cid].name;
                            "monumentality-faith-civilians: {} Builders held/training against {quota} wanted; city has {own_work} tiles to improve/repair; {:.0} Faith of a {:.0} budget",
                            builders_afield + builders_queued, price as f64 / 100.0, budget);
                        return true;
                    }
                }
            }
        }

        false
    }

    /// The Builders `builder_backlog_item` asks for and the ones the empire
    /// holds or trains, when the window is open. `None` with the gene off.
    pub(super) fn backlog_builder_shortfall(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> Option<(usize, usize)> {
        if !self.gold_buys_the_backlog_builder
            || self.base.minor
            || self.base.barb
            || plan.threatened_city.is_some()
            || g.turn >= g.standard_duration(BACKLOG_BUILDER_END_STANDARD)
            || self.opening_builder_purchase_open(g, pid, plan)
        {
            return None;
        }
        let cities = g.player_city_ids(pid);
        if cities.len() < 2 {
            return None;
        }
        let at_major_war = g.at_war_with_a_major(pid);
        if at_major_war {
            return None;
        }
        let afield = g
            .player_unit_ids(pid)
            .into_iter()
            .filter(|uid| g.units[uid].kind == "builder")
            .count();
        let training: usize = cities
            .iter()
            .map(|cid| {
                g.cities[cid]
                    .queue
                    .iter()
                    .filter(|item| matches!(item, Item::Unit { unit } if *unit == "builder"))
                    .count()
            })
            .sum();
        let held = afield + training;
        let most = cities.len().div_ceil(2);
        if held >= most {
            return None;
        }
        let quota = BasicAi::unimproved_worked_tiles(g, pid)
            .div_ceil(3)
            .min(most);
        (held < quota).then_some((quota, held))
    }

    pub(in crate::ai::advanced) fn backlog_builder_purchase(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> bool {
        let faith_bought = self.monumentality_faith_purchase(g, pid, plan);
        // `watched-capital-keeps-its-defender-gold`: the capital's missing
        // defenders keep their price in the bank. Zero with the gene off.
        let budget = g.players[pid].gold
            - self.purchase_upkeep_floor(g, pid, 0.0)
            - self.watched_capital_defender_reserve(g, pid);
        let price_in = |g: &Game, cid| g.unit_purchase_cost(pid, cid, "builder", "gold");
        let affords = |cid| price_in(g, cid).is_some_and(|price| price <= budget + 1e-9);
        if budget <= 0.0 || !g.player_city_ids(pid).into_iter().any(affords) {
            return faith_bought;
        }
        let Some((quota, held)) = self.backlog_builder_shortfall(g, pid, plan) else {
            return faith_bought;
        };
        let builder = Item::Unit {
            unit: crate::name!("builder"),
        };
        // Most unimproved worked tiles first, then a city at (or one short
        // of) its housing, then the weakest producer, then the cheapest
        // price, then the lowest id.
        let mut best: Option<(std::cmp::Reverse<usize>, bool, i64, i64, u32)> = None;
        {
            let _memo = g.query_memo();
            let visible = g.player_vision_frame(pid);
            for cid in g.player_city_ids(pid) {
                let city = &g.cities[&cid];
                let attacked = city.last_attacked > 0
                    && g.turn.saturating_sub(city.last_attacked) <= BACKLOG_BUILDER_ATTACK_MEMORY;
                let raided = g.units.values().any(|unit| {
                    BasicAi::is_barbarian_raider(g, unit)
                        && g.sees(&visible, unit.pos)
                        && g.unit_visible_to(unit.id, pid)
                        && g.wdist(unit.pos, city.pos) <= crate::ai::HOME_THREAT_RADIUS
                });
                if attacked
                    || raided
                    || !g.can_produce(pid, cid, &builder)
                    || g.purchase_is_blocked(cid, &builder)
                    || g.item_prod_mult(pid, cid, Some(&builder)) > 1.0 + 1e-9
                {
                    continue;
                }
                let own = BasicAi::unimproved_worked_tiles_in(g, pid, cid);
                if own == 0 {
                    continue;
                }
                let Some(price) = price_in(g, cid) else {
                    continue;
                };
                if price > budget + 1e-9 {
                    continue;
                }
                let production = g.city_yields(cid).production;
                let capped = g.city_housing(city) - f64::from(city.pop) < 2.0;
                let key = (
                    std::cmp::Reverse(own),
                    !capped,
                    (production * 100.0).round() as i64,
                    (price * 100.0).round() as i64,
                    cid,
                );
                if best.as_ref().is_none_or(|old| key < *old) {
                    best = Some(key);
                }
            }
        }
        let Some((std::cmp::Reverse(own), _, _, price, cid)) = best else {
            return faith_bought;
        };
        if g.apply(
            pid,
            &Action::Buy {
                city: cid,
                unit: crate::name!("builder"),
                formation: 0,
                currency: "gold".into(),
            },
        )
        .is_err()
        {
            return faith_bought;
        }
        think!(self.journal(), Economy, Decision,
            "{} buys a Builder for its unimproved worked tiles", g.cities[&cid].name;
            "gold-buys-the-backlog-builder: {held} Builders held or training against {quota} wanted; this city works {own} unimproved tiles; {:.0} Gold of a {:.0} budget",
            price as f64 / 100.0, budget);
        true
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod wartime_rear_monumentality_tests {
    use super::*;

    #[test]
    fn monumentality_buys_settler_in_safe_rear_city_during_distant_war() {
        let mut g = Game::new_full(2, 32, 20, 936_230, 250, 0, false);
        let settler = g
            .player_unit_ids(0)
            .into_iter()
            .find(|uid| g.units[uid].kind == "settler")
            .unwrap();
        g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
        let cap = g.player_city_ids(0)[0];
        let cap_pos = g.cities[&cap].pos;
        g.cities.get_mut(&cap).unwrap().pop = 4;
        g.players[0].age = "golden".to_string();
        g.players[0].dedications.insert("monumentality".to_string());
        g.players[0].faith = 600.0;
        // Fill the free trade route slot so Settler is the active buy.
        g.spawn_unit("trader", 0, cap_pos);
        // One garrison unit meets the 1-unit-per-city safety floor.
        g.spawn_unit("warrior", 0, cap_pos);

        // Declare a distant war against a stronger rival whose units are far away.
        g.at_war.insert((0, 1));
        g.players[0].met.insert(1);
        g.players[1].met.insert(0);
        let far = g
            .map
            .tiles
            .keys()
            .copied()
            .filter(|pos| !g.rules.is_water(&g.map.tiles[pos]) && g.wdist(*pos, cap_pos) >= 12)
            .take(4)
            .collect::<Vec<_>>();
        for pos in far {
            g.spawn_test_unit("swordsman", 1, pos);
        }
        assert!(g.military_power(1) > g.military_power(0));

        let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
        ai.enable_gold_buys_the_backlog_builder();
        let mut plan = ai.assess(&g, 0);
        plan.threatened_city = None;
        plan.desired_cities = 6;
        assert!(
            ai.monumentality_faith_purchase(&mut g, 0, &plan),
            "safe rear city with garrison buys Monumentality Faith Settler during distant war"
        );
        let settlers = g
            .player_unit_ids(0)
            .into_iter()
            .filter(|uid| g.units[uid].kind == "settler")
            .count();
        assert_eq!(settlers, 1);
    }
}
