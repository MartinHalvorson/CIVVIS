//! `recovery-holds-the-muster`: while the plan reads Recovery ("at war and
//! losing ground at home"), the Objective Board raises no Siege row for a
//! city our siege train has not yet invested, and the train musters for no
//! such city. The army the muster held stays free for the Defend and
//! Relieve rows at home.
//!
//! **The finding (Indefinite Benchmarking Tourney, 2026-11-26).** The
//! reviewer named the same mistake in 8 of 40 Lv 8 games. In
//! `civvis-t8-20261126T122815Z` "Task force will muster for Siege Brisbane"
//! ran 87 times from t41 to t81, while "Defend Cairo" ran t30-t80, "Defend
//! Baghdad" t35-t117 and the plan kept reading "recovery | at war and losing
//! ground at home" at 219 power against 519. The siege itself read "nothing
//! to open the walls, so the train holds outside the city's reach; muster
//! holds" and "6 guns cannot breach 300 walls"; the peace gate in the same
//! turns said "no siege of ours against them is feasible". Cairo fell at
//! t81. In `civvis-t8-20261126T154251Z` "muster for Siege Novgorod" ran 367
//! times (t85-t187) beside Defend rows for six of our cities; Novgorod was
//! never taken, and Alamata (t130) and the capital (t186) fell.
//!
//! The existing stand-downs did not catch it: `siege-at-the-walls-dies-first`
//! holds Siege rows only on the turns a gun or a taker stands at our walls,
//! so the row came back between assaults; `outclassed-siege-stands-down`
//! reads a one-blow era gap the stagers did not face; and Recovery itself
//! changes production and research weights, not the board.
//!
//! **The gene.** An assessment under Recovery notes its turn. For
//! [`HOLD_TURNS`] turns from that note (the plan flips Recovery and the
//! lane strategy from one assessment to the next while the war lasts), a
//! Siege row stands down unless the train has invested the city (stage
//! Invest, Reduce or Take) or the city is falling (walls gone, at most half
//! its health). A stood-down city still covers its neighbourhood against
//! Destroy rows, as the other stand-downs do. An arena is never held.
//! `Kind::OptIn`; with the gene off nothing is read or remembered.
use super::siege_train::SiegeStage;
use super::{AdvancedAi, GrandStrategy, StrategicPlan};
use crate::game::{Action, Game, Item};
use crate::think;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// Turns a Recovery reading holds the muster: the reading's own turn and
/// the next two, so a plan that flips to its lane for a turn or two between
/// Recovery readings does not send the army back out.
pub(crate) const HOLD_TURNS: u32 = 3;

/// A falling city's health ceiling: walls gone and at most half of its 200.
const FALLING_CITY_HP: i32 = 100;

pub(super) type HeldProduction = Arc<BTreeMap<u32, BTreeSet<String>>>;

impl AdvancedAi {
    /// Keep the city's fresh breach-equipment choices consistent with the
    /// military board. Delegated production otherwise sees the same enemy
    /// walls and queues a Ram even though the only useful siege stood down.
    /// The native turn-80 Jenne order did this while both home cities fought.
    /// This does not clear any existing queue or withhold defensive units.
    pub(super) fn reserve_recovery_breach_production(
        &mut self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> Option<HeldProduction> {
        if !self.recovery_muster_held(g, plan) {
            return None;
        }
        let mut keys = Vec::new();
        for unit in [crate::name!("battering_ram"), crate::name!("siege_tower")] {
            let mut has_paused_target = false;
            let mut has_active_target = false;
            for city in g.cities.values().filter(|city| {
                city.owner != pid && city.wall_hp > 0 && g.is_at_war(pid, city.owner)
            }) {
                if !g.city_allows_siege_support(city.id, unit.as_str()) {
                    continue;
                }
                if self.recovery_holds_the_siege(g, city.id) {
                    has_paused_target = true;
                } else {
                    has_active_target = true;
                    break;
                }
            }
            if has_paused_target && !has_active_target {
                keys.push(Game::production_block_key(&Item::Unit { unit }));
            }
        }
        if keys.is_empty() {
            return None;
        }
        let previous = Arc::clone(&g.blocked_production);
        let mut blocked = (*previous).clone();
        for city in g.player_city_ids(pid) {
            let current_breach = g.cities[&city]
                .queue
                .first()
                .filter(|item| {
                    matches!(item, Item::Unit { unit }
                    if matches!(unit.as_str(), "battering_ram" | "siege_tower"))
                })
                .map(Game::production_block_key);
            blocked.entry(city).or_default().extend(
                keys.iter()
                    .filter(|key| Some(*key) != current_breach.as_ref())
                    .cloned(),
            );
        }
        g.replace_blocked_production(blocked);
        think!(self.journal(), Military, Detail, "Breach production stands down";
            "recovery-holds-the-muster: no current eligible offensive siege for {}", keys.join(", "));
        Some(previous)
    }

    /// Could a short defender finish and act before our original capital's
    /// latest native damage trend takes it? Keep one extra turn in hand for
    /// a new build, when choosing it costs this turn's existing alternative.
    /// The stress factor leaves room for a worsening siege, not a promise
    /// that the capital lives this long.
    fn recovery_capital_defender_can_arrive(
        &self,
        g: &Game,
        cid: u32,
        plan: &StrategicPlan,
        contact: i32,
        turns: f64,
        paid: bool,
    ) -> bool {
        let city = &g.cities[&cid];
        if plan.threatened_city != Some(cid)
            || city.original_owner != city.owner
            || !city.is_capital
            || contact > 2
            || (!paid && city.wall_hp <= 0)
        {
            return false;
        }
        let Some(rate) = self.observed_city_damage_since_last_turn(g, cid) else {
            return false;
        };
        let runway = f64::from(city.hp.max(0) + city.wall_hp.max(0)) / (1.5 * rate);
        turns + if paid { 0.0 } else { 1.0 } < runway
    }

    /// The native Jenne replay fell through from the held Ram to a Campus,
    /// even though a two-turn Archer was legal and the enemy was at the
    /// gates. The held breach budget can start one locally useful shooter.
    /// A paid shooter one turn from finishing keeps that same defensive
    /// handoff while the threat remains. Athens verified its Crossbowman
    /// after turn 74, but the next assessment switched to a six-turn
    /// Industrial Zone with just one host-quoted turn left on the defender.
    /// Angkor Thom's three-turn Crossbowman was normally one turn too slow
    /// for this picker, even though it still had time to field it before
    /// choosing a Campus. Under current native fire at a standing original
    /// capital, admit one more turn if the observed siege still has runway.
    /// A later urgent repair or fortification still retains the handoff.
    pub(super) fn claim_recovery_breach_defender(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
        only: Option<u32>,
    ) -> Option<(u32, Item)> {
        self.claim_recovery_breach_defender_in(g, pid, plan, only, false)
    }

    /// A paid shooter in another city does not consume the threatened
    /// capital's production. The Khmer replay retained Nagara Jayasri's
    /// one-turn Crossbowman, which left Angkor Thom on a Campus despite its
    /// independently feasible defender. Confirm both without widening the
    /// ordinary pool of new claims.
    pub(super) fn claim_recovery_capital_beside_a_defender(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
        other: Option<&(u32, Item)>,
    ) -> Option<(u32, Item)> {
        let (other, _) = other?;
        let capital = plan.threatened_city?;
        if capital == *other {
            return None;
        }
        self.claim_recovery_breach_defender_in(g, pid, plan, Some(capital), true)
    }

    /// Whether `city` already holds enough local or empire-wide land shooters
    /// that `recovery-holds-the-muster` should not queue another emergency
    /// shooter ahead of walls, repairs, districts, or melee/cavalry counters
    /// (Series 3 `211101Z-p1` queued 24 Crossbowmen across 10 cities via
    /// repeated breach-defender claims, clogging city rings with stacked
    /// units). Always returns `false` while the city or its walls are damaged
    /// or while nearby wartime enemies outgun local defenders.
    fn recovery_shooters_saturated(&self, g: &Game, pid: usize, cid: u32) -> bool {
        if !self.plays_planning_rules() {
            return false;
        }
        let city = &g.cities[&cid];
        let max_wall = g.city_max_wall_hp(city);
        if city.hp < city.max_hp || (max_wall > 0 && city.wall_hp < max_wall) {
            return false;
        }
        let is_land_shooter = |unit: &crate::game::Unit| {
            let spec = &g.rules.units[unit.kind];
            spec.class == "military"
                && spec.domain.as_deref().is_none_or(|domain| domain == "land")
                && !spec.siege
                && spec.promotion_class != "recon"
                && spec.has_ranged_attack()
        };
        let mut local_shooters = 0usize;
        let mut local_defenders = 0usize;
        let mut local_friendly_power = 0.0_f64;
        let mut total_shooters = 0usize;
        for uid in g.player_unit_ids(pid) {
            let unit = &g.units[&uid];
            let spec = &g.rules.units[unit.kind];
            if spec.class != "military"
                || !spec.domain.as_deref().is_none_or(|domain| domain == "land")
            {
                continue;
            }
            let shooter = is_land_shooter(unit);
            if shooter {
                total_shooters += 1;
            }
            if g.wdist(city.pos, unit.pos) <= 4 {
                local_defenders += 1;
                if shooter {
                    local_shooters += 1;
                }
                let base = spec.strength.max(spec.ranged_attack_strength());
                local_friendly_power += crate::game::effective_strength(base, unit.hp);
            }
        }
        let mut local_enemy_power = 0.0_f64;
        for enemy in Self::capital_watch_seen(g, pid, city.pos, 4)
            .filter(|unit| g.is_at_war(pid, unit.owner))
        {
            let spec = &g.rules.units[enemy.kind];
            let base = spec.strength.max(spec.ranged_attack_strength());
            local_enemy_power += crate::game::effective_strength(base, enemy.hp);
        }
        if local_shooters >= 3 && local_friendly_power >= 1.5 * local_enemy_power {
            return true;
        }
        let empire_cap = (g.player_city_ids(pid).len() + 4).max(6);
        total_shooters >= empire_cap
            && local_defenders >= 1
            && local_friendly_power >= local_enemy_power
    }

    fn claim_recovery_breach_defender_in(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
        only: Option<u32>,
        require_capital_runway: bool,
    ) -> Option<(u32, Item)> {
        if plan.strategy != GrandStrategy::Recovery || g.host_observed.is_empty() {
            return None;
        }
        let deadline = g.game_speed.scale(4.0).ceil().max(1.0);
        let shooter_strength = |unit| {
            let spec = g.rules.units.get(unit)?;
            (spec.class == "military"
                && spec.domain.as_deref().is_none_or(|domain| domain == "land")
                && !spec.siege
                && spec.promotion_class != "recon"
                && spec.has_ranged_attack())
            .then(|| spec.ranged_attack_strength())
        };
        let choice = g
            .player_city_ids(pid)
            .into_iter()
            .filter(|&cid| only.is_none_or(|city| city == cid))
            .filter_map(|cid| {
                let city = &g.cities[&cid];
                if self.plays_planning_rules()
                    && self.paused_district_finish_item(g, pid, cid).is_some()
                {
                    return None;
                }
                let incoming = Self::capital_watch_seen(g, pid, city.pos, 3)
                    .filter(|unit| g.is_at_war(pid, unit.owner))
                    .map(|unit| g.wdist(city.pos, unit.pos))
                    .min()?;
                let capital_runway = |turns, paid| {
                    self.recovery_capital_defender_can_arrive(g, cid, plan, incoming, turns, paid)
                };
                if let Some(head) = city.queue.first() {
                    let Item::Unit { unit } = *head else {
                        return None;
                    };
                    shooter_strength(unit)?;
                    let turns = g.host_production_turns(cid, head)?;
                    let finish_soon = if !require_capital_runway && turns <= 1.0 {
                        true
                    } else {
                        turns <= deadline && capital_runway(turns, true)
                    };
                    return (turns > 0.0
                        && g.item_invested_production(cid, head) > 0.0
                        && finish_soon
                        && g.can_produce(pid, cid, head))
                    .then(|| (true, incoming, cid, turns, head.clone()));
                }
                if self.plays_planning_rules() {
                    let repair_walls = Item::Project {
                        project: crate::name!("repair_outer_defenses"),
                    };
                    let repair_center = Item::Repair {
                        repair: crate::name!("district"),
                        pos: city.pos,
                    };
                    if g.can_produce(pid, cid, &repair_walls)
                        || g.can_produce(pid, cid, &repair_center)
                        || self.recovery_shooters_saturated(g, pid, cid)
                    {
                        return None;
                    }
                }
                let can_train = self.plays_planning_rules().then(|| g.can_train(pid, cid));
                let obsolete_ranged_shooter = |unit| {
                    let Some(can_train) = can_train.as_ref() else {
                        return false;
                    };
                    let Some(spec) = g.rules.units.get(unit) else {
                        return false;
                    };
                    let power = spec.strength.max(spec.ranged_attack_strength());
                    let best_role_power = g
                        .rules
                        .units
                        .iter()
                        .filter(|(name, candidate)| {
                            candidate.class == "military"
                                && candidate.domain == spec.domain
                                && candidate.has_ranged_attack() == spec.has_ranged_attack()
                                && can_train(**name)
                        })
                        .map(|(_, candidate)| {
                            candidate.strength.max(candidate.ranged_attack_strength())
                        })
                        .fold(0.0_f64, f64::max);
                    power + 5.0 < best_role_power
                };
                let shot = g
                    .rules
                    .units
                    .keys()
                    .filter_map(|&unit| {
                        let strength = shooter_strength(unit)?;
                        let item = Item::Unit { unit };
                        let turns = g.host_production_turns(cid, &item)?;
                        let can_arrive = if !require_capital_runway && turns <= deadline {
                            true
                        } else {
                            turns <= deadline + 1.0 && capital_runway(turns, false)
                        };
                        (turns > 0.0
                            && can_arrive
                            && !obsolete_ranged_shooter(unit)
                            && g.can_produce(pid, cid, &item))
                        .then_some((strength, turns, unit, item))
                    })
                    .max_by(|a, b| {
                        a.0.total_cmp(&b.0)
                            .then_with(|| b.1.total_cmp(&a.1))
                            .then_with(|| b.2.cmp(&a.2))
                    })?;
                Some((false, incoming, cid, shot.1, shot.3))
            })
            .min_by(|a, b| {
                b.0.cmp(&a.0)
                    .then(a.1.cmp(&b.1))
                    .then(a.3.total_cmp(&b.3))
                    .then(a.2.cmp(&b.2))
            });
        let (already_building, range, city, turns, item) = choice?;
        let unit = Self::plain_item(&item);
        if already_building {
            think!(self.journal(), Military, Decision,
                "{} keeps its nearly finished {}", g.cities[&city].name, unit;
                "recovery-holds-the-muster: a host-quoted {turns:.0}-turn defender is already paid in part and a hostile is {range} tiles away");
            return Some((city, item));
        }
        g.apply(
            pid,
            &Action::Produce {
                city,
                item: item.clone(),
            },
        )
        .ok()?;
        think!(self.journal(), Military, Decision,
            "{} queues {} while the siege waits", g.cities[&city].name, unit;
            "recovery-holds-the-muster: enemy land soldier {range} tiles away and a host-quoted {turns:.0}-turn defender");
        Some((city, item))
    }

    pub(super) fn restore_recovery_breach_production(g: &mut Game, held: Option<HeldProduction>) {
        if let Some(held) = held {
            g.replace_blocked_production((*held).clone());
        }
    }

    /// `recovery-holds-the-muster`: note this assessment's plan and return
    /// whether the muster is held this turn. False with the gene off and on
    /// an arena.
    pub(super) fn recovery_muster_held(&mut self, g: &Game, plan: &StrategicPlan) -> bool {
        if !self.recovery_holds_the_muster || g.is_arena() {
            return false;
        }
        if plan.strategy == GrandStrategy::Recovery {
            self.recovery_muster_held_turn = Some(g.turn);
        }
        self.recovery_muster_holds(g)
    }

    /// Whether a Recovery reading within [`HOLD_TURNS`] holds the muster.
    fn recovery_muster_holds(&self, g: &Game) -> bool {
        self.recovery_holds_the_muster
            && !g.is_arena()
            && self
                .recovery_muster_held_turn
                .is_some_and(|turn| g.turn >= turn && g.turn - turn < HOLD_TURNS)
    }

    /// Whether the siege of `cid` is held this turn: the muster is held and
    /// the train has not invested the city, which is not falling. False with
    /// the gene off.
    pub(super) fn recovery_holds_the_siege(&self, g: &Game, cid: u32) -> bool {
        if !self.recovery_muster_holds(g) {
            return false;
        }
        let Some(city) = g.cities.get(&cid) else {
            return false;
        };
        if city.wall_hp <= 0 && city.hp <= FALLING_CITY_HP {
            return false;
        }
        !matches!(
            self.sieges.get(&cid).map(|siege| siege.stage),
            Some(SiegeStage::Invest | SiegeStage::Reduce | SiegeStage::Take)
        )
    }

    /// Whether the train has invested a city of an enemy. Recovery does not
    /// call such a siege off, so what it needs is still built.
    pub(super) fn a_siege_goes_on(&self, g: &Game, pid: usize) -> bool {
        self.sieges.iter().any(|(cid, siege)| {
            matches!(
                siege.stage,
                SiegeStage::Invest | SiegeStage::Reduce | SiegeStage::Take
            ) && g
                .cities
                .get(cid)
                .is_some_and(|city| city.owner != pid && g.is_at_war(pid, city.owner))
        })
    }
}

#[cfg(test)]
mod tests;
