//! Keeps a Domination army current: walks obsolete land units back to upgrade
//! ground and funds the cheapest resource-ready upgrades.

use super::*;
use crate::shared_sort::SharedSort;

mod all_lane_return;
pub(super) use all_lane_return::UpgradeReturnBill;

/// The cards that cheapen an upgrade, the latest first. The middle one is the league's.
const UPGRADE_CARDS: [&str; 3] = [
    "force_modernization",
    "military_standardization",
    "professional_army",
];
const DUEL_EMERGENCY_UPGRADE_CITY_DAMAGE: i32 = 60;
const DUEL_EMERGENCY_UPGRADE_CITY_RADIUS: i32 = 2;
const DUEL_CAPITAL_COLUMN_UPGRADE_RADIUS: i32 = 3;
const DUEL_EMERGENCY_UPGRADE_MIN_RANGED_GAIN: f64 = 10.0;

impl AdvancedAi {
    /// Bring an obsolete, otherwise available combat unit back to upgrade
    /// ground before its ordinary march takes it farther away. This prepares
    /// a future offer; it never overrides a host refusal or upgrades after
    /// moving. Escorts, ready assaults and nearby combat keep priority.
    pub(super) fn domination_upgrade_return_step(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        plan: &StrategicPlan,
    ) -> Option<bool> {
        if self.plays_planning_rules() {
            return self.all_lane_upgrade_return_step(g, pid, uid, plan);
        }
        if self.active_victory_target(g) != Some(VictoryTarget::Domination)
            || plan.threatened_city.is_some()
            || self.guard_is_bound_to_any_settler(uid)
            || !(plan.target_player.is_some_and(|target| {
                g.players.get(target).is_some_and(|p| {
                    p.alive
                        && p.is_major()
                        && (plan.strategy == GrandStrategy::Conquest || g.is_at_war(pid, target))
                })
            }) || g
                .players
                .iter()
                .enumerate()
                .any(|(target, p)| p.alive && p.is_major() && g.is_at_war(pid, target)))
        {
            return None;
        }
        let unit = g.units.get(&uid)?;
        let from = &g.rules.units[unit.kind];
        if unit.owner != pid
            || unit.moves_left <= 0.0
            || unit.linked_to.is_some()
            || from.class != "military"
            || from.promotion_class == "recon"
            || matches!(from.domain.as_deref(), Some("sea" | "air"))
            || g.is_embarked(unit)
            || g.map.get(unit.pos).is_some_and(|tile| {
                tile.owner_city
                    .and_then(|cid| g.cities.get(&cid))
                    .is_some_and(|city| city.owner == pid)
            })
            || !matches!(
                g.unit_gold_upgrade_detail(pid, uid),
                Err("foreign territory" | "neutral territory")
            )
        {
            return None;
        }
        let here = unit.pos;
        // The territory refusal can hide a second failure. Read the exact
        // native successor and bill when present, then check cash and material
        // independently before committing even one movement point.
        let host = g
            .host_unit_facts
            .get(&uid)
            .and_then(|facts| facts.upgrade.as_ref());
        let target = host
            .and_then(|offer| offer.to)
            .or_else(|| g.unit_upgrade_target(pid, unit.kind))?;
        let to = &g.rules.units[target];
        let gain = to.strength.max(to.ranged_attack_strength())
            - from.strength.max(from.ranged_attack_strength());
        let min_gain = if self.timing_push_upgrade_wave {
            10.0
        } else {
            15.0
        };
        if gain < min_gain {
            return None;
        }
        let gold = host.and_then(|offer| offer.cost).or_else(|| {
            g.unit_upgrade_price_in_formation(pid, unit.kind, target, unit.formation)
                .map(|quote| quote.0)
        })?;
        let resources = g.unit_upgrade_resource_price(pid, uid, target)?;
        let floor = 30.0 + (-g.players[pid].gold_per_turn).max(0.0);
        if !gold.is_finite()
            || gold < 0.0
            || g.players[pid].gold - gold < floor
            || to.requires_resource.is_some_and(|resource| {
                g.strategic_stockpile(pid, resource) + f64::EPSILON < resources
            })
            || !self.air_resource_upgrade_preserves_wing(g, pid, uid, target, resources)
        {
            return None;
        }
        // A stalled, unready Stage reservation can otherwise keep its obsolete
        // finisher waiting forever. Ready assaults and other reservations retain it.
        let assigned_siege = (self.siege_train || self.siege_positive_damage_budget)
            && self.force_groups.iter().any(|group| {
                group.domain == ForceDomain::Land
                    && group.units.contains(&uid)
                    && g.city_at(group.objective).is_some_and(|cid| {
                        g.cities[&cid].owner != pid && g.is_at_war(pid, g.cities[&cid].owner)
                    })
            });
        if (self.unit_is_reserved(uid) || assigned_siege)
            && !self.upgrade_return_stalled_taker(g, pid, uid)
        {
            return None;
        }
        // Keep active combat, adjacent civilian pickups and hostile ranged
        // fortifications ahead of this preparation. Remembered units count too.
        if Self::upgrade_return_near_combat(g, pid, here) {
            return None;
        }
        // The nearest border is enough; marching all the way into a City
        // Center adds time and can deadlock behind a garrison. Bound both the
        // number of route searches and the actual route length, so a short
        // geometric distance cannot send this unit around a closed frontier.
        let mut homes: Vec<_> = g
            .map
            .tiles
            .iter()
            .filter_map(|(pos, tile)| {
                (tile
                    .owner_city
                    .and_then(|cid| g.cities.get(&cid))
                    .is_some_and(|city| city.owner == pid)
                    && !g.rules.is_water(tile)
                    && g.rules.is_passable(tile)
                    && g.wdist(here, *pos) <= 12)
                    .then_some((g.wdist(here, *pos), *pos))
            })
            .collect();
        homes.sort_unstable();
        let (home, mut next) = homes.into_iter().take(8).find_map(|(_, home)| {
            let distance = g.route_distance(uid, home, 0)?;
            if distance == 0 || distance > 12 {
                return None;
            }
            g.route_step(uid, home, 0)
                .filter(|next| {
                    g.can_move(uid, *next) && !Self::upgrade_return_near_combat(g, pid, *next)
                })
                .map(|next| (home, next))
        })?;
        let mut acted = false;
        for _ in 0..12 {
            if g.apply(
                pid,
                &Action::Move {
                    unit: uid,
                    to: next,
                },
            )
            .is_err()
            {
                break;
            }
            acted = true;
            if next == home {
                break;
            }
            let Some(step) = g.route_step(uid, home, 0).filter(|step| {
                g.can_move(uid, *step) && !Self::upgrade_return_near_combat(g, pid, *step)
            }) else {
                break;
            };
            next = step;
        }
        if acted {
            // Arriving with movement left must not let the ordinary campaign
            // fallback march straight back out. Upgrading needs a fresh turn.
            self.base.fortify_or_stop(g, pid, uid);
            think!(self.journal(), Military, Decision,
                "Returning an obsolete unit to upgrade ground";
                "a {gain:.0}-strength upgrade costs {gold:.0} Gold, material is ready, and the bounded return route avoids nearby combat";
                next);
        }
        Some(acted)
    }

    fn upgrade_return_stalled_taker(&self, g: &Game, pid: usize, uid: u32) -> bool {
        self.sieges.iter().any(|(cid, siege)| {
            siege.taker == Some(uid)
                && siege.stage == super::siege_train::SiegeStage::Stage
                && g.turn.saturating_sub(siege.entered) >= 4
                && g.turn.saturating_sub(siege.assessed) <= 1
                && self.force_groups.iter().any(|group| {
                    group.domain == ForceDomain::Land
                        && group.units.contains(&uid)
                        && g.city_at(group.objective) == Some(*cid)
                        && !self.conversion_siege_ready(g, pid, *cid, &group.units)
                })
        })
    }

    fn upgrade_return_near_combat(g: &Game, pid: usize, pos: Pos) -> bool {
        let visible = g.player_vision_frame(pid);
        let explored = &g.players[pid].explored;
        g.units.values().any(|other| {
            g.is_at_war(pid, other.owner)
                && g.sees(&visible, other.pos)
                && g.unit_visible_to(other.id, pid)
                && (g.wdist(pos, other.pos) <= 1
                    || (g.rules.units[other.kind].class == "military"
                        && g.wdist(pos, other.pos) <= 6))
        }) || g.cities.values().any(|city| {
            g.is_at_war(pid, city.owner)
                && explored.contains(&city.pos)
                && g.wdist(pos, city.pos) <= 3
        }) || g.map.tiles.values().any(|tile| {
            tile.district == Some(crate::name!("encampment"))
                && explored.contains(&tile.pos)
                && g.wdist(pos, tile.pos) <= 3
                && tile
                    .owner_city
                    .and_then(|cid| g.cities.get(&cid))
                    .is_some_and(|city| g.is_at_war(pid, city.owner))
        })
    }

    /// Existing land combat units with an unlocked, materially stronger direct
    /// successor. This is a funding need, so an empty treasury or a march away
    /// from friendly territory must not hide it. Actual purchases still use
    /// the authoritative per-unit offer below.
    fn domination_upgrade_need(&self, g: &Game, pid: usize) -> Vec<(u32, f64)> {
        if self.active_victory_target(g) != Some(VictoryTarget::Domination) {
            return Vec::new();
        }
        g.player_unit_ids(pid)
            .into_iter()
            .filter_map(|uid| {
                let unit = &g.units[&uid];
                let from = &g.rules.units[unit.kind];
                if from.class != "military"
                    || from.promotion_class == "recon"
                    || matches!(from.domain.as_deref(), Some("sea" | "air"))
                {
                    return None;
                }
                let target = g.unit_upgrade_target(pid, unit.kind)?;
                let to = &g.rules.units[target];
                let resources = g.unit_upgrade_resource_price(pid, uid, target)?;
                if !self.air_resource_upgrade_preserves_wing(g, pid, uid, target, resources) {
                    return None;
                }
                if to.requires_resource.is_some_and(|resource| {
                    g.strategic_stockpile(pid, resource) + f64::EPSILON < resources
                }) {
                    return None;
                }
                let gain = to.strength.max(to.ranged_attack_strength())
                    - from.strength.max(from.ranged_attack_strength());
                (gain >= 5.0).then_some((uid, gain * unit.hp.clamp(0, 100) as f64 / 100.0))
            })
            .collect()
    }

    /// Positive income can still leave a named offensive's cohort obsolete.
    /// Fund the two cheapest resource-ready upgrades within four turns, plus
    /// the same emergency floor used by the actual purchase pass. A host's
    /// price takes precedence, but never grants permission to upgrade here.
    pub(super) fn domination_upgrade_funding_shortfall(&self, g: &Game, pid: usize) -> bool {
        let discount = g.unit_maintenance_discount(pid);
        let saves_upkeep = g.player_unit_ids(pid).into_iter().any(|uid| {
            let unit = &g.units[&uid];
            let bill = g
                .host_unit_facts
                .get(&uid)
                .and_then(|facts| facts.maintenance)
                .unwrap_or(g.rules.units[unit.kind].maintenance);
            Game::upkeep_after(bill, discount) > 0.0
        });
        if !saves_upkeep {
            return false;
        }
        let mut prices: Vec<f64> = self
            .domination_upgrade_need(g, pid)
            .into_iter()
            .filter_map(|(uid, _)| {
                let unit = &g.units[&uid];
                let target = g.unit_upgrade_target(pid, unit.kind)?;
                let modeled = g
                    .unit_upgrade_price_in_formation(pid, unit.kind, target, unit.formation)?
                    .0;
                Some(
                    g.host_unit_facts
                        .get(&uid)
                        .and_then(|facts| facts.upgrade.as_ref())
                        .and_then(|offer| offer.cost)
                        .unwrap_or(modeled),
                )
            })
            .collect();
        if prices.len() < 2 {
            return false;
        }
        prices.sort_by_shared(f64::total_cmp);
        let income = g.players[pid].gold_per_turn;
        let needed = prices[0] + prices[1] + 30.0 + (-income).max(0.0);
        g.players[pid].gold + 4.0 * income.max(0.0) < needed
    }

    pub(super) fn domination_upgrade_civic_goal(
        &self,
        g: &Game,
        pid: usize,
    ) -> Option<&'static str> {
        if !g.players[pid]
            .civics
            .contains(&crate::name!("political_philosophy"))
            || g.players[pid].civics.contains(&crate::name!("mercenaries"))
            || g.players[pid]
                .civics
                .contains(&crate::name!("urbanization"))
            || self.domination_upgrade_need(g, pid).len() < 2
        {
            return None;
        }
        Some("mercenaries")
    }

    pub(super) fn domination_upgrade_policy(&self, g: &Game, pid: usize) -> Option<&'static str> {
        let need = self.domination_upgrade_need(g, pid).len();
        let held = g.players[pid]
            .policies
            .iter()
            .any(|card| UPGRADE_CARDS.contains(&card.as_str()));
        if need < 2 && !(held && need > 0) {
            return None;
        }
        let available = g.available_policies(pid);
        UPGRADE_CARDS.into_iter().find(|card| {
            available.contains(&Name::new(card))
                || g.players[pid].policies.contains(&Name::new(card))
        })
    }

    /// Upgrade discount card (one of `UPGRADE_CARDS`)
    /// across every victory lane. Domination delegates directly to
    /// `domination_upgrade_policy`; other lanes slot the card whenever they
    /// have standing combat units ready to upgrade and the Gold to capture
    /// the 50% Gold (and for Force Modernization, 50% strategic-resource)
    /// discount without idling a Military slot while broke at peace.
    pub(super) fn all_lane_upgrade_policy(&self, g: &Game, pid: usize) -> Option<&'static str> {
        if self.active_victory_target(g) == Some(VictoryTarget::Domination) {
            return self.domination_upgrade_policy(g, pid);
        }
        if !self.plays_planning_rules() || !g.players[pid].is_major() {
            return None;
        }
        let available = g.available_policies(pid);
        let card = UPGRADE_CARDS.into_iter().find(|c| {
            let name = Name::new(c);
            available.contains(&name) || g.players[pid].policies.contains(&name)
        })?;
        let discount = g.rules.policies[card]
            .effects
            .get("upgrade_gold_discount_pct")
            .copied()
            .unwrap_or(0.0);
        let held = g.players[pid].policies.contains(&Name::new(card));
        let is_force_mod = card == "force_modernization";

        let mut offers: Vec<(f64, f64, f64)> = Vec::new();
        for uid in g.player_unit_ids(pid) {
            let unit = &g.units[&uid];
            let from = &g.rules.units[unit.kind];
            if from.class != "military"
                || from.promotion_class == "recon"
                || from.domain.as_deref() == Some("air")
            {
                continue;
            }
            let Some(target) = g.unit_upgrade_target(pid, unit.kind) else {
                continue;
            };
            let to = &g.rules.units[target];
            let gain = to.strength.max(to.ranged_attack_strength())
                - from.strength.max(from.ranged_attack_strength());
            if gain < 5.0 {
                continue;
            }
            let Some(raw_res) = g.unit_upgrade_resource_price(pid, uid, target) else {
                continue;
            };
            // Force Modernization halves the strategic resource bill as well as
            // the Gold bill (Expansion2_Policies.xml:187,288,292).
            let effective_res = if is_force_mod && !held {
                (raw_res * 0.5).floor()
            } else {
                raw_res
            };
            if !self.air_resource_upgrade_preserves_wing(g, pid, uid, target, effective_res) {
                continue;
            }
            if to.requires_resource.is_some_and(|resource| {
                g.strategic_stockpile(pid, resource) + f64::EPSILON < effective_res
            }) {
                continue;
            }
            let Some(modeled) = g
                .unit_upgrade_price_in_formation(pid, unit.kind, target, unit.formation)
                .map(|(gold, _)| gold)
            else {
                continue;
            };
            let current_gold = g
                .host_unit_facts
                .get(&uid)
                .and_then(|facts| facts.upgrade.as_ref())
                .and_then(|offer| offer.cost)
                .unwrap_or(modeled);
            if !current_gold.is_finite() || current_gold <= 0.0 {
                continue;
            }
            let (discounted_gold, gold_saving) = if held {
                (current_gold, current_gold)
            } else {
                let d = (current_gold * (1.0 - discount / 100.0)).max(5.0);
                (d, current_gold - d)
            };
            let res_saving = if is_force_mod && !held {
                (raw_res - effective_res).max(0.0)
            } else {
                0.0
            };
            offers.push((discounted_gold, gold_saving, res_saving));
        }
        if offers.is_empty() {
            return None;
        }
        offers.sort_by_shared(|a, b| a.0.total_cmp(&b.0));
        let cheapest = offers[0].0;
        let total_gold_saving: f64 = offers.iter().map(|o| o.1).sum();
        let total_res_saving: f64 = offers.iter().map(|o| o.2).sum();

        let gold = g.players[pid].gold;
        let income = g.players[pid].gold_per_turn;
        let floor = WARTIME_UPGRADE_FLOOR + (-income).max(0.0);

        if held {
            let funded_soon = gold + 2.0 * income.max(0.0) >= cheapest + floor || gold >= cheapest;
            funded_soon.then_some(card)
        } else {
            // Slotting an upgrade card locks the Military slot until the next
            // civic completes, so require an immediate affordable wave whose
            // discount clearly pays for the slot.
            let savings_bar = if self.timing_push_upgrade_wave {
                g.game_speed.scale(100.0)
            } else {
                100.0
            };
            let affordable_now = gold >= cheapest + floor;
            let strong_wave = offers.len() >= 2
                && affordable_now
                && (total_gold_saving >= savings_bar || total_res_saving >= 10.0);
            strong_wave.then_some(card)
        }
    }

    /// Spend the emergency reserve on a host-legal shooter who can help a
    /// fresh breach or a visible army closing on the original capital. The
    /// upkeep margin and normal campaign pass stay unchanged.
    pub(super) fn fund_native_duel_emergency_ranged_upgrade(
        &mut self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> bool {
        let v = &g.victory_conditions;
        let duel_profile = g.game_speed == crate::setup::GameSpeed::Online
            && v.domination
            && v.score
            && !v.science
            && !v.culture
            && !v.diplomatic
            && !v.religious
            && crate::mirror::modeled_major_player_count(g) == 2;
        let general = self.plays_planning_rules();
        if pid != crate::game::MIRRORED_SEAT
            || self.native_duel_emergency_upgrade_turn == Some(g.turn)
            || g.host_observed.is_empty()
            || (!general && !duel_profile)
        {
            return false;
        }
        let wartime_plan = plan.target_player.is_some_and(|enemy| {
            g.players
                .get(enemy)
                .is_some_and(|rival| rival.alive && rival.is_major() && g.is_at_war(pid, enemy))
        });
        use super::capital_crossbow_watch::CapitalCrossbowThreat;
        let capital_column = self
            .native_capital_crossbow_watch(g, pid)
            .filter(|(_, threat)| match threat {
                CapitalCrossbowThreat::Siege => {
                    if general {
                        g.at_war_with_a_major(pid)
                    } else {
                        g.is_at_war(pid, 1)
                    }
                }
                CapitalCrossbowThreat::FieldArmy => {
                    if general {
                        !g.at_war_with_a_major(pid)
                    } else {
                        !g.is_at_war(pid, 1)
                    }
                }
                CapitalCrossbowThreat::HoldBill => false,
            });
        if !wartime_plan && capital_column.is_none() {
            return false;
        }
        let emergencies: Vec<_> = g
            .player_city_ids(pid)
            .into_iter()
            .filter_map(|cid| {
                let city = &g.cities[&cid];
                let original_capital = city.is_capital && city.original_owner == pid;
                let breached = wartime_plan
                    && (original_capital || plan.threatened_city == Some(cid))
                    && g.observed_city_max_wall_hp.contains_key(&cid)
                    && city.last_attacked == g.turn
                    && city.wall_hp == 0
                    && city.hp > 0
                    && CITY_MAX_HP - city.hp >= DUEL_EMERGENCY_UPGRADE_CITY_DAMAGE;
                let column =
                    capital_column.and_then(|(capital, threat)| (capital == cid).then_some(threat));
                (breached || column.is_some()).then_some((cid, breached, column))
            })
            .collect();
        if emergencies.is_empty() {
            return false;
        }
        let upkeep = g.unit_gold_maintenance(pid);
        let best = g
            .player_unit_ids(pid)
            .into_iter()
            .filter_map(|uid| {
                let unit = &g.units[&uid];
                let from = &g.rules.units[unit.kind];
                if unit.hp < 60 || g.is_embarked(unit) || !Self::emergency_duel_ground_shooter(from)
                {
                    return None;
                }
                let (capital, distance, cid, before_breach) = emergencies
                    .iter()
                    .filter_map(|&(cid, breached, column)| {
                        let city = &g.cities[&cid];
                        let radius = if column.is_some()
                            && unit.kind == Self::native_duel_archer_kind(g, pid)
                        {
                            DUEL_CAPITAL_COLUMN_UPGRADE_RADIUS
                        } else if breached {
                            DUEL_EMERGENCY_UPGRADE_CITY_RADIUS
                        } else {
                            return None;
                        };
                        let distance = g.wdist_capped(unit.pos, city.pos, radius);
                        (distance <= radius).then_some((
                            city.is_capital && city.original_owner == pid,
                            distance,
                            cid,
                            if breached { None } else { column },
                        ))
                    })
                    .min_by_key(|&(capital, distance, cid, _)| (!capital, distance, cid))?;
                let quoted = g.host_unit_facts.get(&uid)?.upgrade.as_ref()?;
                let (target, gold, material) = g.unit_gold_upgrade_offer(pid, uid)?;
                let bill = quoted.resources.as_ref()?;
                if quoted.to != Some(target)
                    || quoted.cost != Some(gold)
                    || !gold.is_finite()
                    || gold <= 0.0
                    || bill.resource.is_some()
                    || bill.cost != 0.0
                    || material != 0.0
                {
                    return None;
                }
                let to = &g.rules.units[target];
                let gain = to.ranged_attack_strength() - from.ranged_attack_strength();
                let delta = Self::upgrade_upkeep_delta(g, uid, target).max(0.0);
                let balance = g.players[pid].gold - gold;
                let keep = super::gold_and_cards::upgrade_floor_from(0.0, upkeep + delta);
                (Self::emergency_duel_ground_shooter(to)
                    && gain >= DUEL_EMERGENCY_UPGRADE_MIN_RANGED_GAIN
                    && (before_breach.is_none()
                        || target == g.player_unit_replacement(pid, crate::name!("crossbowman")))
                    && balance >= keep
                    && (before_breach == Some(CapitalCrossbowThreat::FieldArmy)
                        || balance < WARTIME_UPGRADE_FLOOR)
                    && g.players[pid].gold_per_turn >= delta)
                    .then_some((
                        !capital,
                        distance,
                        gain * f64::from(unit.hp),
                        uid,
                        cid,
                        gold,
                        before_breach,
                    ))
            })
            .min_by(|a, b| {
                (a.0, a.1)
                    .cmp(&(b.0, b.1))
                    .then_with(|| b.2.total_cmp(&a.2))
                    .then_with(|| a.3.cmp(&b.3))
            });
        let Some((_, _, _, uid, cid, gold, before_breach)) = best else {
            return false;
        };
        if g.apply(pid, &Action::UpgradeUnit { unit: uid }).is_err() {
            return false;
        }
        self.native_duel_emergency_upgrade_turn = Some(g.turn);
        let why = match before_breach {
            Some(CapitalCrossbowThreat::FieldArmy) => {
                "an unfriendly field army is in range before the declaration"
            }
            Some(_) => "a visible siege gun and capital taker are in range",
            None => "the host saw damage on this turn and the walls are down",
        };
        think!(self.journal(), Military, Decision,
            "{} spends {gold:.0} Gold on a local ranged upgrade", g.cities[&cid].name;
            "native-duel-emergency-upgrade: {why}, and {:.0} Gold stays available for upkeep", g.players[pid].gold);
        true
    }

    fn emergency_duel_ground_shooter(spec: &crate::rules::UnitSpec) -> bool {
        spec.class == "military"
            && spec.has_ranged_attack()
            && !spec.siege
            && spec.promotion_class != "recon"
            && matches!(spec.domain.as_deref(), None | Some("land"))
    }

    /// A named Domination offensive uses the same small cash floor as a war,
    /// plus one turn of any current deficit. The old 120-Gold peacetime floor
    /// could keep the army obsolete while its declaration waited for strength.
    /// City-saving purchases run before this pass. Neither legal offers nor
    /// host prices are relaxed.
    pub(super) fn fund_domination_upgrades(&self, g: &mut Game, pid: usize, plan: &StrategicPlan) {
        if !plan.target_player.is_some_and(|target| {
            g.players.get(target).is_some_and(|p| {
                p.alive
                    && p.is_major()
                    && (plan.strategy == GrandStrategy::Conquest || g.is_at_war(pid, target))
            })
        }) {
            return;
        }
        // The ordinary policy pass follows discretionary spending. Seat a
        // newly useful discount now; an already-held card needs no extra pass.
        // A mirrored host quote remains authoritative until the next frame,
        // even when the local policy swap projects a cheaper upgrade.
        if self
            .domination_upgrade_policy(g, pid)
            .is_some_and(|card| !g.players[pid].policies.contains(&Name::new(card)))
        {
            self.strategic_policies(g, pid, self.policy_lane(plan));
        }
        let mut floor = WARTIME_UPGRADE_FLOOR + (-g.players[pid].gold_per_turn).max(0.0);
        // `solvent-or-hold`: the upkeep-reserve floor, and no upgrade whose
        // added upkeep takes income below zero. See `advanced/solvency.rs`.
        let solvency = self.solvent_or_hold;
        if solvency {
            floor = super::gold_and_cards::upgrade_floor_from(floor, g.unit_gold_maintenance(pid));
        }
        let mut income = g.players[pid].gold_per_turn;
        let mut held = 0usize;
        loop {
            let best = self
                .domination_upgrade_need(g, pid)
                .into_iter()
                .filter_map(|(uid, gain)| {
                    let (target, gold, _) = g.unit_gold_upgrade_offer(pid, uid)?;
                    let delta = Self::upgrade_upkeep_delta(g, uid, target);
                    if solvency && delta > 0.0 && income - delta < 0.0 {
                        return None;
                    }
                    // `siege-train-upgrades-first`: the units of the train
                    // bound for the objective or an active siege come first,
                    // ranked as ever among themselves. Auto-armed on large
                    // No-Barbarians planning boards. See
                    // `siege_train::upgrade_for_the_train`.
                    let front = (self.siege_train_upgrades_first
                        || self.large_no_barbarians_planning_game(g))
                        && self.upgrade_for_the_train(g, pid, uid, plan);
                    (g.players[pid].gold - gold >= floor).then_some((
                        front,
                        gain / gold.max(1.0),
                        uid,
                    ))
                })
                .max_by(|a, b| {
                    a.0.cmp(&b.0)
                        .then_with(|| a.1.total_cmp(&b.1))
                        .then_with(|| b.2.cmp(&a.2))
                });
            let Some((_, _, uid)) = best else { break };
            let delta = g
                .unit_gold_upgrade_offer(pid, uid)
                .map_or(0.0, |(target, _, _)| {
                    Self::upgrade_upkeep_delta(g, uid, target)
                });
            if g.apply(pid, &Action::UpgradeUnit { unit: uid }).is_err() {
                break;
            }
            income -= delta;
            think!(self.journal(), Military, Decision,
                "Modernizing a standing Domination unit";
                "the named offensive needs stronger bodies before it can stage; keep {floor:.0} Gold for emergencies and current maintenance");
        }
        if solvency {
            held = self
                .domination_upgrade_need(g, pid)
                .into_iter()
                .filter(|(uid, _)| {
                    g.unit_gold_upgrade_offer(pid, *uid)
                        .is_some_and(|(target, gold, _)| {
                            let delta = Self::upgrade_upkeep_delta(g, *uid, target);
                            g.players[pid].gold - gold >= floor
                                && delta > 0.0
                                && income - delta < 0.0
                        })
                })
                .count();
        }
        if held > 0 {
            think!(self.journal(), Military, Decision,
                "Holding {held} Domination upgrade(s) the income cannot carry";
                "solvent-or-hold: income {income:+.1} a turn; each would add upkeep and take it below zero");
        }
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod return_tests;
