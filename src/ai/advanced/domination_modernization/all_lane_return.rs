//! General army and naval upgrade return across every victory lane: walks
//! obsolete land and naval combat units back into friendly territory when Gold,
//! strategic resources, and city-lift or strength thresholds are met.

use super::super::one_upgrade_lifts_every_city::CityLift;
use super::super::*;

/// Minimum combat-strength jump required to divert a non-city-lifting combat
/// unit back into friendly territory for an upgrade. Ten covers every standard
/// mid- and late-game infantry/siege step (Swordsman -> Man-at-Arms ->
/// Musketman -> Line Infantry, Catapult -> Trebuchet -> Bombard).
const ALL_LANE_UPGRADE_MIN_GAIN: f64 = 10.0;
/// Maximum hex/route detour for a peacetime land unit stepping home to upgrade.
const PEACETIME_LAND_RETURN_RADIUS: i32 = 6;
/// Maximum hex/route detour for a wartime or Conquest land unit.
const WARTIME_LAND_RETURN_RADIUS: i32 = 12;
/// Maximum hex/route detour for a naval combat ship returning to owned water.
const NAVAL_RETURN_RADIUS: i32 = 8;

/// What a unit sent home will take from the treasury when it upgrades. The
/// next unit to ask leaves that much alone.
#[derive(Clone, Copy)]
pub(in crate::ai::advanced) struct UpgradeReturnBill {
    /// The turn it last walked. A unit under way asks again every turn, so a
    /// bill older than last turn's is void.
    turn: u32,
    /// Its kind when it left: an upgraded unit has paid.
    kind: Name,
    gold: f64,
    material: Option<(Name, f64)>,
    lifts_cities: bool,
}

impl AdvancedAi {
    /// The bills of our units on their way home to upgrade.
    fn upgrade_returns_under_way(&self, g: &Game, pid: usize) -> Vec<UpgradeReturnBill> {
        self.upgrade_returns
            .iter()
            .filter(|(uid, bill)| {
                bill.turn + 1 >= g.turn
                    && g.units
                        .get(*uid)
                        .is_some_and(|unit| unit.owner == pid && unit.kind == bill.kind)
            })
            .map(|(_, bill)| *bill)
            .collect()
    }

    /// Bring an obsolete land or naval combat unit back to owned territory so
    /// the next turn's upgrade pass can modernize it across every victory lane.
    ///
    /// Preserves all safety and role boundaries: never diverts during a home
    /// city threat, active combat, settler escort, siege assignment (except a
    /// stalled Stage taker), or when treasury/resource/solvency/lake rules
    /// would decline the upgrade on arrival. Inert on legacy and frozen rival
    /// chairs (`!self.plays_planning_rules()`).
    pub(super) fn all_lane_upgrade_return_step(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        plan: &StrategicPlan,
    ) -> Option<bool> {
        if !self.plays_planning_rules()
            || !g.players[pid].is_major()
            || g.players[pid].is_barbarian
            || plan.threatened_city.is_some()
            || self.guard_is_bound_to_any_settler(uid)
        {
            return None;
        }
        let unit = g.units.get(&uid)?;
        let from = &g.rules.units[unit.kind];
        let is_sea = from.domain.as_deref() == Some("sea");
        let is_friendly_territory = |g: &Game, pos: Pos| {
            g.map
                .get(pos)
                .and_then(|tile| tile.owner_city)
                .and_then(|cid| g.cities.get(&cid))
                .map(|city| city.owner)
                .is_some_and(|owner| {
                    owner == pid
                        || g.suzerain_of(owner) == Some(pid)
                        || g.players[pid]
                            .alliances
                            .get(&owner)
                            .is_some_and(|alliance| alliance.ends > g.turn)
                })
        };
        if unit.owner != pid
            || unit.moves_left <= 0.0
            || unit.linked_to.is_some()
            || from.class != "military"
            || from.promotion_class == "recon"
            || from.promotion_class == "naval_carrier"
            || from.domain.as_deref() == Some("air")
            || (!is_sea && g.is_embarked(unit))
            || is_friendly_territory(g, unit.pos)
            || !matches!(
                g.unit_gold_upgrade_detail(pid, uid),
                Err("foreign territory" | "neutral territory")
            )
        {
            return None;
        }
        let here = unit.pos;
        // Its own bill of last turn is asked for again below.
        self.upgrade_returns.remove(&uid);
        let under_way = self.upgrade_returns_under_way(g, pid);
        // Read the host's authoritative successor and bill when observed, then
        // verify cash, strategic resources, and solvency independently before
        // spending a single movement point.
        let host = g
            .host_unit_facts
            .get(&uid)
            .and_then(|facts| facts.upgrade.as_ref());
        let target = host
            .and_then(|offer| offer.to)
            .or_else(|| g.unit_upgrade_target(pid, unit.kind))?;
        if is_sea && Self::native_quiet_lake_holds_upgrade(g, pid, uid, target) {
            return None;
        }
        let to = &g.rules.units[target];
        let gain = to.strength.max(to.ranged_attack_strength())
            - from.strength.max(from.ranged_attack_strength());
        // One unit lifts the cities. With it on its way, the next is ordinary.
        let lifts_cities = self.one_upgrade_lifts_every_city
            && !under_way.iter().any(|bill| bill.lifts_cities)
            && !g.player_city_ids(pid).is_empty()
            && {
                let (melee, ranged) = Self::city_lift_basis(g, pid);
                CityLift::of(g, uid, target, melee, ranged).qualifies()
            };
        if !lifts_cities && gain < ALL_LANE_UPGRADE_MIN_GAIN {
            return None;
        }

        let gold = host.and_then(|offer| offer.cost).or_else(|| {
            g.unit_upgrade_price_in_formation(pid, unit.kind, target, unit.formation)
                .map(|quote| quote.0)
        })?;
        let resources = g.unit_upgrade_resource_price(pid, uid, target)?;

        let at_war_major = g.at_war_with_a_major(pid);
        let conquest_planned = plan.target_player.is_some_and(|target_pid| {
            g.players.get(target_pid).is_some_and(|p| {
                p.alive
                    && p.is_major()
                    && (plan.strategy == GrandStrategy::Conquest || g.is_at_war(pid, target_pid))
            })
        });
        let urgent = at_war_major || BasicAi::barbarian_military_gap(g, pid);
        let wartime_or_urgent = urgent || conquest_planned;
        // The upgrade passes at home go down to the wartime floor for a war or
        // a barbarian gap. For a war only planned, `fund_domination_upgrades`
        // alone does, and it upgrades a Domination seat's land units.
        let wartime_floor = urgent
            || (conquest_planned
                && !is_sea
                && self.active_victory_target(g) == Some(VictoryTarget::Domination));
        let gpt = g.players[pid].gold_per_turn;
        let floor = if lifts_cities && gpt >= 0.0 {
            0.0
        } else {
            let base = if wartime_floor {
                WARTIME_UPGRADE_FLOOR
            } else {
                120.0
            } + (-gpt).max(0.0);
            self.upgrade_treasury_floor(g, pid, base)
        };
        if self.solvent_or_hold {
            let delta = Self::upgrade_upkeep_delta(g, uid, target);
            if delta > 0.0 && gpt - delta < 0.0 {
                return None;
            }
        }
        let promised_gold: f64 = under_way.iter().map(|bill| bill.gold).sum();
        let promised = |resource: Name| -> f64 {
            under_way
                .iter()
                .filter_map(|bill| bill.material)
                .filter(|(kind, _)| *kind == resource)
                .map(|(_, amount)| amount)
                .sum()
        };
        let material = to.requires_resource.map(|resource| (resource, resources));
        if !gold.is_finite()
            || gold < 0.0
            || g.players[pid].gold - promised_gold - gold < floor
            || material.is_some_and(|(resource, amount)| {
                g.strategic_stockpile(pid, resource) - promised(resource) + f64::EPSILON < amount
            })
            || !self.air_resource_upgrade_preserves_wing(g, pid, uid, target, resources)
        {
            return None;
        }

        let domain = if is_sea {
            ForceDomain::Sea
        } else {
            ForceDomain::Land
        };
        let assigned_siege = (self.siege_train || self.siege_positive_damage_budget)
            && self.force_groups.iter().any(|group| {
                group.domain == domain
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
        if Self::upgrade_return_near_combat(g, pid, here) {
            return None;
        }

        let max_dist = if is_sea {
            NAVAL_RETURN_RADIUS
        } else if wartime_or_urgent {
            WARTIME_LAND_RETURN_RADIUS
        } else {
            PEACETIME_LAND_RETURN_RADIUS
        };
        let has_cartography = g.players[pid].techs.contains(&crate::name!("cartography"));
        let mut homes: Vec<_> =
            g.wdisk(here, max_dist)
                .into_iter()
                .filter_map(|pos| {
                    let tile = g.map.get(pos)?;
                    if pos == here || !is_friendly_territory(g, pos) || !g.rules.is_passable(tile) {
                        return None;
                    }
                    let domain_ok = if is_sea {
                        (g.rules.is_water(tile) && (tile.terrain != "ocean" || has_cartography))
                            || g.city_at(pos).is_some_and(|cid| {
                                g.cities[&cid].owner == pid && BasicAi::city_is_coastal(g, cid)
                            })
                    } else {
                        !g.rules.is_water(tile)
                    };
                    if !domain_ok {
                        return None;
                    }
                    let open = g.unit_ids_at(pos).iter().all(|id| {
                        *id == uid || g.rules.units[g.units[id].kind].class != "military"
                    });
                    open.then_some((g.wdist(here, pos), pos))
                })
                .collect();
        homes.sort_unstable();
        let (home, mut next) = homes.into_iter().take(8).find_map(|(_, home)| {
            let distance = g.route_distance(uid, home, 0)?;
            if distance == 0 || distance > max_dist as usize {
                return None;
            }
            g.route_step(uid, home, 0)
                .filter(|step| {
                    g.can_move(uid, *step) && !Self::upgrade_return_near_combat(g, pid, *step)
                })
                .map(|step| (home, step))
        })?;

        let mut acted = false;
        for _ in 0..max_dist {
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
            let bill = UpgradeReturnBill {
                turn: g.turn,
                kind: g.units[&uid].kind,
                gold,
                material,
                lifts_cities,
            };
            self.upgrade_returns.insert(uid, bill);
            // Arriving with movement left must not let the ordinary fallback
            // walk straight back out before the next turn's upgrade pass runs.
            self.base.fortify_or_stop(g, pid, uid);
            let role = if is_sea { "ship" } else { "unit" };
            let reason = if lifts_cities {
                "lifts empire city defense/strike"
            } else {
                "material and Gold are ready"
            };
            think!(self.journal(), Military, Decision,
                "Returning an obsolete {role} to friendly territory for upgrade";
                "a +{gain:.0}-strength upgrade costs {gold:.0} Gold ({reason}), and the bounded route avoids nearby combat";
                next);
        }
        Some(acted)
    }
}
