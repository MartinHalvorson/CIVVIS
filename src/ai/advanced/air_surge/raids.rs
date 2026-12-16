//! Cavalry raiders behind the wing: spare surge cavalry pillage the enemy's
//! districts and improvements while the Bombers empty the objective.
//!
//! ★★★ THE CAVALRY ONLY EVER WAITED. Live King 20260930T211803Z carried six
//! surge cavalry against a four-body quota through the Edirne campaign and
//! issued 18 PILLAGE orders in 248 turns, every one of them a unit spending
//! leftover movement on the tile it already stood on. The game was lost to a
//! rival's Technology victory at turn 248. A pillaged Campus stops that
//! rival's science until a Builder repairs it and pays us its plunder;
//! a Commercial Hub, a mine or a lumber mill pays Gold into a treasury that
//! read -30 a turn at turn 150. Cavalry are the units that can walk onto the
//! tile and still have the movement to pillage it.
//!
//! **Bounded on purpose.** Only an `air-surge-2` Domination surge at war with
//! its target raids, and only with cavalry the capture does not need: the
//! nearest [`AIR_SURGE_LAUNCH_BODIES`] healthy land melee bodies to the
//! objective are never sent. A raid is simulated on a board clone first (the
//! walk, the pillage and the danger the raider is left in), so the plunder it
//! is valued by is the engine's own, era scaling included, and a raid that
//! would leave the raider in reach of more than half its health in blows is
//! never ordered.

use super::*;
use crate::ai::advanced::{GrandStrategy, StrategicPlan};
use crate::shared_sort::SharedSort;
use std::collections::BTreeSet;

/// A raider stays at least this healthy.
const RAID_MIN_HP: i32 = 60;
/// How much of its health a raider may be left exposed to after pillaging.
const RAID_DANGER_SHARE: f64 = 0.5;
/// What one point of each plunder is worth to a Domination seat. Science is
/// priced above Gold because the same pillage also stops a rival's Campus.
const RAID_SCIENCE: f64 = 2.0;
const RAID_GOLD: f64 = 1.0;
const RAID_CULTURE: f64 = 1.2;
const RAID_FAITH: f64 = 0.6;
/// Health restored to a wounded raider, per point.
const RAID_HEAL: f64 = 0.8;
/// The denial worth of taking a district's yields away from its owner, on
/// top of its plunder, and the smaller worth of a pillaged improvement.
const RAID_DISTRICT_DENIAL: f64 = 40.0;
/// `raids-cut-tourism`: what pillaging a Theater Square of the rival whose
/// culture clock the campaign is countering adds, on top of the district
/// denial. Its Great Works yield no Tourism while the district stands
/// pillaged. Live King civvis-20261003T115745Z (game 35) was at war with
/// Hungary, the eventual culture winner, from turn 67 to its victory at
/// 200 and pillaged five tiles, none a Theater Square; game 36 pillaged
/// nothing in 93 turns at war with the Ottomans, who won on culture at 193.
const RAID_TOURISM_DENIAL: f64 = 120.0;
/// Denial bonus for pillaging an enemy Spaceport: halts Space Race projects
/// immediately until repaired, matching `war-raids-the-pads`.
const RAID_SPACEPORT_DENIAL: f64 = 240.0;
/// Extra denial bonus for pillaging a Campus of a rival science leader.
const RAID_SCIENCE_CAMPUS_DENIAL: f64 = 80.0;
/// Tighter survival threshold for cross-lane wartime raids and coastal raids so
/// economic disruption never trades away the raider.
const WARTIME_RAID_DANGER_SHARE: f64 = 0.45;
const RAID_IMPROVEMENT_DENIAL: f64 = 8.0;
/// Each tile of distance from the objective costs this much: a raider that
/// stays near the city is a capture body again next turn.
const RAID_DISTANCE_COST: f64 = 4.0;
/// Reachable tiles a raider simulates, nearest the objective first.
const RAID_TILES: usize = 16;
/// A land siege's ring: bodies this close to its city stay on it.
const RAID_RING: i32 = 2;

impl AdvancedAi {
    /// Plan and apply this turn's raids. Returns the raiders, which the
    /// ordinary unit loop must leave alone.
    pub(crate) fn plan_air_surge_raids(
        &mut self,
        g: &mut Game,
        pid: usize,
        strategic: &StrategicPlan,
        reserved: &BTreeSet<u32>,
    ) -> BTreeSet<u32> {
        let mut raiders = BTreeSet::new();
        if !self.air_surge_2
            || self.active_victory_target(g) != Some(VictoryTarget::Domination)
            || self.threatened_city(g, pid).is_some()
            // The lifecycle hands the army to a more urgent rival. Leave its
            // cavalry available to that campaign instead of the old wing.
            || self.air_surge_status.denial_elsewhere
        {
            return raiders;
        }
        // The surge's own objective while it fights; otherwise the land
        // campaign's, when a Domination war is on. Game seven of the live
        // King series sat at war with Norway from turn 45 at two and a half
        // times its power on 25 science a turn: a Campus pillaged pays
        // Science, a Commercial Hub or a mine pays Gold, and the cavalry that
        // can walk onto the tile were otherwise waiting on the siege.
        let surge_objective = self
            .air_surge_plan
            .as_ref()
            .filter(|plan| {
                plan.phase == AirSurgePhase::Exploit && g.is_at_war(pid, plan.target_player)
            })
            .map(|plan| plan.objective_pos);
        let campaign_objective = || {
            let city = strategic.target_city.and_then(|cid| g.cities.get(&cid))?;
            (strategic.strategy == GrandStrategy::Conquest
                && city.owner != pid
                && g.is_at_war(pid, city.owner)
                && g.players
                    .get(city.owner)
                    .is_some_and(|owner| !owner.is_minor))
            .then_some(city.pos)
        };
        let Some(objective) = surge_objective.or_else(campaign_objective) else {
            return raiders;
        };
        // A land siege keeps the bodies already standing on its ring.
        let staged = surge_objective.is_none();
        let mut bodies: Vec<u32> = g
            .player_unit_ids(pid)
            .into_iter()
            .filter(|uid| {
                let unit = &g.units[uid];
                let spec = &g.rules.units[unit.kind];
                spec.class == "military"
                    && spec.is_melee_capable()
                    && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
                    && !reserved.contains(uid)
            })
            .collect();
        bodies.sort_by_key_shared(|uid| (g.wdist(g.units[uid].pos, objective), *uid));
        // The capture needs its nearest bodies where they are.
        let takers: BTreeSet<u32> = bodies
            .iter()
            .copied()
            .take(AIR_SURGE_LAUNCH_BODIES)
            .collect();
        let candidates: Vec<u32> = bodies
            .into_iter()
            .filter(|uid| {
                let unit = &g.units[uid];
                let spec = &g.rules.units[unit.kind];
                !takers.contains(uid)
                    && !(staged && g.wdist(unit.pos, objective) <= RAID_RING)
                    && spec.cavalry
                    && unit.hp >= RAID_MIN_HP
                    && unit.moves_left > 0.0
                    && !unit.acted
                    && unit.linked_to.is_none()
                    && !g.is_embarked(unit)
                    // `invest-keeps-its-cavalry`: see `siege_needs_the_unit`.
                    && !(self.invest_keeps_its_cavalry && self.siege_needs_the_unit(g, pid, *uid))
            })
            .collect();
        for uid in candidates {
            let Some((value, target, actions)) = self.air_surge_best_raid(g, pid, uid, objective)
            else {
                continue;
            };
            // ★★ THE HOST PILLAGES WHERE THE UNIT STANDS WHEN THE ORDER RUNS.
            // Live King 20261001T000033Z and 010043Z: 35 of 42 PILLAGE orders
            // failed `not_pillaged`, nearly every one queued behind the walk
            // that was to bring the raider onto its tile, and game six's
            // raiders re-raided the same Neighborhood four turns running. A
            // raid that has to walk only walks on this frame; the raider is
            // still reserved, and the next frame (or turn) finds it on the
            // tile and pillages from there.
            let walking = actions
                .iter()
                .any(|action| matches!(action, Action::MoveTo { .. }));
            let issued: Vec<Action> = if walking {
                actions
                    .into_iter()
                    .filter(|action| matches!(action, Action::MoveTo { .. }))
                    .collect()
            } else {
                actions
            };
            if issued.is_empty() {
                // Already on its prize but still short of movement. Keep the
                // unit here for a funded raid, not an order the host refuses.
                self.base.fortify_or_stop(g, pid, uid);
                raiders.insert(uid);
                continue;
            }
            if !issued.iter().all(|action| g.apply(pid, action).is_ok()) {
                continue;
            }
            raiders.insert(uid);
            if walking {
                think!(self.journal(), Military, Decision,
                       "{} rides out to raid behind the wing", plain(g.units[&uid].kind.as_str());
                       "{} is worth {value:.0} when the raider has the movement to pillage; the capture keeps its {} nearest bodies",
                       Self::raid_label(g, target), AIR_SURGE_LAUNCH_BODIES; target);
            } else {
                Self::raid_count(g, pid);
                think!(self.journal(), Military, Decision,
                       "{} raids behind the wing", plain(g.units[&uid].kind.as_str());
                       "pillages {} for {value:.0}; the capture keeps its {} nearest bodies",
                       Self::raid_label(g, target), AIR_SURGE_LAUNCH_BODIES; target);
            }
        }
        raiders
    }

    fn raid_count(g: &mut Game, pid: usize) {
        *g.players[pid]
            .counters
            .entry("air_surge:raid_pillages".to_string())
            .or_insert(0) += 1;
    }

    fn raid_label(g: &Game, pos: Pos) -> String {
        g.map
            .get(pos)
            .and_then(|tile| {
                tile.improvement
                    .map(|improvement| plain(improvement.as_str()))
                    .or_else(|| tile.district.map(|district| plain(district.as_str())))
            })
            .unwrap_or_else(|| "a tile".to_string())
    }

    /// The most valuable raid position this unit can reach this turn.
    fn air_surge_best_raid(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        objective: Pos,
    ) -> Option<(f64, Pos, Vec<Action>)> {
        let origin = g.units.get(&uid)?.pos;
        let mut tiles: Vec<Pos> = g
            .reachable(uid)
            .into_iter()
            .chain(std::iter::once(origin))
            .filter(|pos| g.pillageable_at(pid, *pos))
            .collect();
        tiles.sort_by_key_shared(|pos| (g.wdist(*pos, objective), *pos));
        tiles.dedup();
        let mut best: Option<(f64, Pos, Vec<Action>)> = None;
        for tile in tiles.into_iter().take(RAID_TILES) {
            let mut board = g.speculative_clone();
            let mut actions = Vec::new();
            if tile != origin {
                let step = Action::MoveTo {
                    unit: uid,
                    to: tile,
                };
                if board.apply(pid, &step).is_err()
                    || board.units.get(&uid).is_none_or(|unit| unit.pos != tile)
                {
                    continue;
                }
                actions.push(step);
            }
            let ready = board.can_unit_pillage(pid, &board.units[&uid]);
            if !ready {
                // Price the prize with a fresh movement allowance without
                // issuing that future action. Its healing and damage cannot
                // protect the raider while it waits on this board.
                if battle_planner_strike_danger(&board, pid, tile, uid)
                    >= f64::from(board.units[&uid].hp) * RAID_DANGER_SHARE
                {
                    continue;
                }
                let fresh = board.unit_max_moves(uid);
                board.units.get_mut(&uid).unwrap().moves_left = fresh;
            }
            let district = board
                .map
                .get(tile)
                .is_some_and(|t| t.improvement.is_none() && t.district.is_some());
            // See `RAID_TOURISM_DENIAL`, `RAID_SPACEPORT_DENIAL`, and
            // `RAID_SCIENCE_CAMPUS_DENIAL`.
            let strategic_denial = self.raid_strategic_denial_bonus(g, pid, tile);
            let before = (
                board.players[pid].gold,
                board.players[pid].research_overflow,
                board.players[pid].civic_overflow,
                board.players[pid].faith,
                board.units[&uid].hp,
            );
            let pillage = Action::Pillage { unit: uid };
            if board.apply(pid, &pillage).is_err() {
                continue;
            }
            if ready {
                actions.push(pillage);
            }
            let Some(raider) = board.units.get(&uid) else {
                continue;
            };
            if battle_planner_strike_danger(&board, pid, tile, uid)
                >= f64::from(raider.hp) * RAID_DANGER_SHARE
            {
                continue;
            }
            let player = &board.players[pid];
            let value = (player.gold - before.0) * RAID_GOLD
                + (player.research_overflow - before.1) * RAID_SCIENCE
                + (player.civic_overflow - before.2) * RAID_CULTURE
                + (player.faith - before.3) * RAID_FAITH
                + f64::from(raider.hp - before.4) * RAID_HEAL
                + if district {
                    RAID_DISTRICT_DENIAL
                } else {
                    RAID_IMPROVEMENT_DENIAL
                }
                + strategic_denial
                - f64::from(g.wdist(tile, objective)) * RAID_DISTANCE_COST;
            if value > 0.0
                && best.as_ref().is_none_or(|(old, old_tile, _)| {
                    value > *old || (value == *old && tile < *old_tile)
                })
            {
                best = Some((value, tile, actions));
            }
        }
        best
    }
}

impl AdvancedAi {
    /// Extra strategic denial value for pillaging a high-value rival district:
    /// Spaceports halt Space Race projects, Theater Squares cut a Culture
    /// leader's Tourism, and Campuses slow a Science leader's tech clock.
    fn raid_strategic_denial_bonus(&self, g: &Game, pid: usize, tile: Pos) -> f64 {
        let Some(plot) = g.map.get(tile) else {
            return 0.0;
        };
        let Some(district) = plot.district else {
            return 0.0;
        };
        if plot.improvement.is_some() {
            return 0.0;
        }
        let family = g.district_family(district);
        let owner = plot
            .owner_city
            .and_then(|cid| g.cities.get(&cid))
            .map(|city| city.owner);
        if family == "spaceport" {
            return RAID_SPACEPORT_DENIAL;
        }
        if family == "theater_square"
            && self.raids_cut_tourism
            && owner.is_some_and(|rival| self.culture_clock_rival(g, rival))
        {
            return RAID_TOURISM_DENIAL;
        }
        if family == "campus" && owner.is_some_and(|rival| self.science_leader_rival(g, pid, rival))
        {
            return RAID_SCIENCE_CAMPUS_DENIAL;
        }
        0.0
    }

    /// Whether `rival` is a science leader worth prioritizing for Campus denial.
    fn science_leader_rival(&self, g: &Game, pid: usize, rival: usize) -> bool {
        let Some(player) = g.players.get(rival) else {
            return false;
        };
        if player.is_minor || player.is_barbarian || player.is_free_city {
            return false;
        }
        if !player.science_projects.is_empty()
            || self.decisive_space_racers(g, pid).contains(&rival)
        {
            return true;
        }
        let pressure = self.rival_victory_pressure(g, rival);
        pressure.strategy == GrandStrategy::Science
            || g.players[rival].techs.len() >= g.players[pid].techs.len().saturating_add(3)
    }

    /// Priority score for a coastal-raidable enemy land tile.
    fn coastal_raid_tile_score(&self, g: &Game, pid: usize, tile: Pos) -> f64 {
        let Some(plot) = g.map.get(tile) else {
            return 0.0;
        };
        let Some(owner) = plot
            .owner_city
            .and_then(|cid| g.cities.get(&cid))
            .map(|city| city.owner)
        else {
            return 0.0;
        };
        if owner == pid || !g.is_at_war(pid, owner) || g.players[owner].is_barbarian {
            return 0.0;
        }
        let major_bonus = if g.players[owner].is_minor { 0.0 } else { 20.0 };
        if plot.improvement.is_none() {
            if let Some(district) = plot.district {
                let family = g.district_family(district);
                let base = match family.as_str() {
                    "spaceport" => 320.0,
                    "theater_square" => {
                        if self.culture_clock_rival(g, owner) {
                            240.0
                        } else {
                            160.0
                        }
                    }
                    "campus" => {
                        if self.science_leader_rival(g, pid, owner) {
                            220.0
                        } else {
                            140.0
                        }
                    }
                    "industrial_zone" | "commercial_hub" | "harbor" => 100.0,
                    _ => 70.0,
                };
                return base + major_bonus;
            }
        }
        if plot.improvement.is_some() {
            return 30.0 + major_bonus;
        }
        0.0
    }

    /// Wartime naval coastal raiding: whenever we are at war with a major
    /// rival on any victory lane, naval raiders (and Norwegian `knarr` melee
    /// ships) actively hunt and raid enemy coastal Spaceports, Theater
    /// Squares, Campuses, and improvements via `Action::CoastalRaid` without
    /// stepping into dangerous return fire.
    pub(crate) fn plan_coastal_raids(
        &mut self,
        g: &mut Game,
        pid: usize,
        reserved: &BTreeSet<u32>,
    ) -> BTreeSet<u32> {
        let mut raiders = BTreeSet::new();
        if g.is_arena() {
            return raiders;
        }
        let at_major_war = g.players.iter().any(|rival| {
            rival.id != pid
                && rival.alive
                && !rival.is_minor
                && !rival.is_barbarian
                && !rival.is_free_city
                && g.is_at_war(pid, rival.id)
        });
        if !at_major_war {
            return raiders;
        }
        let has_knarr = g.has_ability(pid, "knarr");
        let naval_raiders: Vec<u32> = g
            .player_unit_ids(pid)
            .into_iter()
            .filter(|uid| {
                if reserved.contains(uid) {
                    return false;
                }
                let unit = &g.units[uid];
                let spec = &g.rules.units[unit.kind];
                let can_raid = spec.promotion_class == "naval_raider"
                    || (spec.promotion_class == "naval_melee" && has_knarr);
                can_raid
                    && unit.hp >= RAID_MIN_HP
                    && unit.moves_left > 0.0
                    && !unit.acted
                    && unit.linked_to.is_none()
            })
            .collect();
        if naval_raiders.is_empty() {
            return raiders;
        }
        let mut claimed_targets: BTreeSet<Pos> = BTreeSet::new();
        let mut danger: Option<super::super::battle_planner::DangerField> = None;
        for uid in naval_raiders {
            let Some(unit) = g.units.get(&uid) else {
                continue;
            };
            let origin = unit.pos;
            let hp = unit.hp;
            // Raid immediately if an adjacent enemy coastal plot is pillageable.
            let adjacent_best = g
                .nbrs(origin)
                .into_iter()
                .filter(|&target| {
                    g.map.get(target).is_some_and(|t| !g.rules.is_water(t))
                        && g.pillageable_at(pid, target)
                })
                .filter_map(|target| {
                    let score = self.coastal_raid_tile_score(g, pid, target);
                    (score > 0.0).then_some((score, target))
                })
                .max_by(|a, b| a.0.total_cmp(&b.0).then_with(|| b.1.cmp(&a.1)));
            if let Some((score, target)) = adjacent_best {
                if g.apply(pid, &Action::CoastalRaid { unit: uid, target })
                    .is_ok()
                {
                    Self::raid_count(g, pid);
                    claimed_targets.insert(target);
                    raiders.insert(uid);
                    think!(self.journal(), Military, Decision,
                           "{} coastal-raids {}", plain(g.units[&uid].kind.as_str()), Self::raid_label(g, target);
                           "wartime coastal raid scores {score:.0} against enemy coastal infrastructure";
                           target);
                    continue;
                }
            }
            // Otherwise move to a safe reachable water tile beside the best
            // unclaimed enemy coastal target.
            let mut best_move: Option<(f64, i32, Pos, Pos)> = None;
            for water_pos in g.reachable(uid) {
                if water_pos == origin {
                    continue;
                }
                let Some(tile) = g.map.get(water_pos) else {
                    continue;
                };
                if !g.rules.is_water(tile) {
                    continue;
                }
                let mut best_adj: Option<(f64, Pos)> = None;
                for target in g.nbrs(water_pos) {
                    if claimed_targets.contains(&target)
                        || !g.map.get(target).is_some_and(|t| !g.rules.is_water(t))
                        || !g.pillageable_at(pid, target)
                    {
                        continue;
                    }
                    let score = self.coastal_raid_tile_score(g, pid, target);
                    if score > 0.0
                        && best_adj.is_none_or(|(old, old_t)| {
                            score > old || (score == old && target < old_t)
                        })
                    {
                        best_adj = Some((score, target));
                    }
                }
                let Some((score, target)) = best_adj else {
                    continue;
                };
                let field = danger
                    .get_or_insert_with(|| super::super::battle_planner::DangerField::new(g, pid));
                if field.danger(water_pos, uid) >= f64::from(hp) * WARTIME_RAID_DANGER_SHARE {
                    continue;
                }
                let dist = g.wdist(origin, water_pos);
                let better = best_move.is_none_or(|(old_s, old_d, old_w, _)| {
                    score > old_s
                        || (score == old_s
                            && (dist < old_d || (dist == old_d && water_pos < old_w)))
                });
                if better {
                    best_move = Some((score, dist, water_pos, target));
                }
            }
            if let Some((score, _, water_pos, target)) = best_move {
                if g.apply(
                    pid,
                    &Action::MoveTo {
                        unit: uid,
                        to: water_pos,
                    },
                )
                .is_ok()
                {
                    danger = None;
                    claimed_targets.insert(target);
                    raiders.insert(uid);
                    think!(self.journal(), Military, Detail,
                           "{} sails into position to coastal-raid {}", plain(g.units[&uid].kind.as_str()), Self::raid_label(g, target);
                           "moves beside coastal target worth {score:.0} under safe return fire";
                           target);
                }
            }
        }
        raiders
    }

    /// `raids-cut-tourism`: whether `rival` is the culture clock a
    /// Domination campaign counters: its race projected to finish soon
    /// (`nearest_finish_culture_clock`), or its own best lane Culture at the
    /// counter's bar.
    pub(crate) fn culture_clock_rival(&self, g: &Game, rival: usize) -> bool {
        self.nearest_finish_culture_clock(g, rival).is_some() || {
            let pressure = self.rival_victory_pressure(g, rival);
            pressure.strategy == GrandStrategy::Culture
                && self.domination_counter_pressure(g, pressure)
        }
    }
}

fn battle_planner_strike_danger(g: &Game, pid: usize, tile: Pos, uid: u32) -> f64 {
    super::super::battle_planner::strike_danger(g, pid, tile, uid)
}

#[cfg(test)]
mod tests;
