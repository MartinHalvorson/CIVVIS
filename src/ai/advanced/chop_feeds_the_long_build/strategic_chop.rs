//! All-lane strategic feature clearing and resource harvesting.
//!
//! Live Series 3 logs showed only 6 `REMOVE_FEATURE` and 2 `HARVEST_RESOURCE`
//! orders across nine full empires (~1,700 turns) because existing chop errands
//! were gated behind off-by-default single-lane opt-in flags. Conversely, naive
//! chopping of worked tiles hurts the mid-game economy by stripping permanent
//! per-turn yields from small cities.
//!
//! Under `self.plays_planning_rules()`, this module unlocks disciplined,
//! all-lane strategic chopping that spares currently worked tiles except during
//! existential city defense (Emergency Walls) or game-closing endgame sprints
//! (Space Race and Diplomatic Victory point wonders):
//!
//! 1. **Space Race** (any lane): Spaceports and space projects within radius 6.
//! 2. **Emergency Walls**: Ancient/Medieval/Renaissance/Tsikhe Walls in
//!    threatened or war-front cities within radius 4.
//! 3. **Settlers**: Unworked Production features within radius 3 saving >= 1.5
//!    turns (>= 1.0 turn with Magnus).
//! 4. **Wonders**: Unworked Production features within radius 4 for long
//!    wonders (worked tiles also allowed for Diplomatic Victory point wonders).
//! 5. **Core Districts**: Unworked Production features on Hills (which remain
//!    minable), outer-ring tiles, or Magnus-governed cities for slow core
//!    specialty districts.

use super::super::chop_for_expansion::CHOP_OPERATIONS;
use super::{AdvancedAi, Game, GrandStrategy, Item, Pos, SPACE_RACE_RADIUS};
use crate::game::Action;
use crate::name::Name;
use crate::reasoning::plain;
use crate::think;
use std::collections::BTreeSet;

/// Priority order of strategic chop errands (higher wins).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum StrategicChopKind {
    CoreDistrict = 0,
    Wonder = 1,
    Settler = 2,
    EmergencyWalls = 3,
    SpaceRace = 4,
}

#[derive(Clone, Copy, Debug)]
struct StrategicBuild {
    kind: StrategicChopKind,
    remaining: f64,
    per_turn: f64,
    radius: i32,
    allow_worked: bool,
    min_turns_saved: f64,
    has_magnus: bool,
}

#[derive(Clone, Copy, Debug)]
struct StrategicChopCandidate {
    pos: Pos,
    kind: StrategicChopKind,
    payout: f64,
    turns_saved: f64,
    improvement_value: f64,
    distance: i32,
}

fn is_wall_building(name: &str) -> bool {
    matches!(
        name,
        "walls" | "medieval_walls" | "renaissance_walls" | "tsikhe"
    )
}

fn is_core_specialty_district(name: &str) -> bool {
    matches!(
        name,
        "campus"
            | "theater"
            | "commercial_hub"
            | "harbor"
            | "industrial_zone"
            | "holy_site"
            | "encampment"
            | "government"
    )
}

impl AdvancedAi {
    fn strategic_chop_build(&self, g: &Game, pid: usize, cid: u32) -> Option<StrategicBuild> {
        let city = g.cities.get(&cid)?;
        if city.owner != pid {
            return None;
        }
        let item = city.queue.first()?;
        let per_turn = g.city_yields(cid).production.max(1.0);
        let remaining = g.item_cost_for_city(pid, cid, item) - city.production;
        if remaining <= per_turn {
            return None;
        }
        // Honor live host turn quotes when bonuses would finish the item next turn.
        if g.host_production_turns(cid, item)
            .is_some_and(|turns| turns.is_finite() && turns <= 1.0)
        {
            return None;
        }
        let has_magnus = g.governor_effect(pid, cid, crate::name!("harvest_pct")) > 0.0;

        match item {
            Item::Project { project } if Game::is_space_project(project.as_str()) => {
                Some(StrategicBuild {
                    kind: StrategicChopKind::SpaceRace,
                    remaining,
                    per_turn,
                    radius: SPACE_RACE_RADIUS,
                    allow_worked: true,
                    min_turns_saved: 0.5,
                    has_magnus,
                })
            }
            Item::District { district, .. } if district.as_str() == "spaceport" => {
                Some(StrategicBuild {
                    kind: StrategicChopKind::SpaceRace,
                    remaining,
                    per_turn,
                    radius: SPACE_RACE_RADIUS,
                    allow_worked: true,
                    min_turns_saved: 0.5,
                    has_magnus,
                })
            }
            Item::Building { building } if is_wall_building(building.as_str()) => {
                let any_war = (0..g.players.len()).any(|other| g.is_at_war(pid, other));
                if !any_war && city.hp >= 200 {
                    return None;
                }
                let nearest_enemy_unit = g
                    .units
                    .values()
                    .filter(|u| {
                        g.is_at_war(pid, u.owner)
                            && g.rules.units[u.kind].class == "military"
                            && g.players[pid].turn_visible.contains(&u.pos)
                    })
                    .map(|u| g.wdist(u.pos, city.pos))
                    .min()
                    .unwrap_or(99);
                let nearest_enemy_city = g
                    .cities
                    .values()
                    .filter(|c| g.is_at_war(pid, c.owner))
                    .map(|c| g.wdist(c.pos, city.pos))
                    .min()
                    .unwrap_or(99);
                let under_siege = city.hp < 200 || nearest_enemy_unit <= 4;
                let threatened_front =
                    under_siege || nearest_enemy_unit <= 7 || nearest_enemy_city <= 10;
                if !threatened_front {
                    return None;
                }
                Some(StrategicBuild {
                    kind: StrategicChopKind::EmergencyWalls,
                    remaining,
                    per_turn,
                    radius: 4,
                    allow_worked: under_siege,
                    min_turns_saved: 1.0,
                    has_magnus,
                })
            }
            Item::Unit { unit } if unit.as_str() == "settler" => {
                if remaining < 1.5 * per_turn {
                    return None;
                }
                Some(StrategicBuild {
                    kind: StrategicChopKind::Settler,
                    remaining,
                    per_turn,
                    radius: 3,
                    allow_worked: false,
                    min_turns_saved: if has_magnus { 1.0 } else { 1.5 },
                    has_magnus,
                })
            }
            Item::Wonder { .. } => {
                let diplo_wonder = g.victory_conditions.diplomatic
                    && super::super::diplo_wonder_claim::diplomatic_points(g, item) > 0.0;
                let min_remaining = if diplo_wonder { 4.0 } else { 6.0 };
                if remaining < min_remaining * per_turn {
                    return None;
                }
                Some(StrategicBuild {
                    kind: StrategicChopKind::Wonder,
                    remaining,
                    per_turn,
                    radius: if diplo_wonder { SPACE_RACE_RADIUS } else { 4 },
                    allow_worked: diplo_wonder,
                    min_turns_saved: if diplo_wonder || has_magnus { 1.0 } else { 1.5 },
                    has_magnus,
                })
            }
            Item::District { district, .. } if is_core_specialty_district(district.as_str()) => {
                if remaining < 6.0 * per_turn {
                    return None;
                }
                Some(StrategicBuild {
                    kind: StrategicChopKind::CoreDistrict,
                    remaining,
                    per_turn,
                    radius: 3,
                    allow_worked: false,
                    min_turns_saved: if has_magnus { 1.5 } else { 2.0 },
                    has_magnus,
                })
            }
            _ => None,
        }
    }

    fn strategic_chop_payout(g: &Game, pid: usize, pos: Pos, operation: &str) -> f64 {
        g.builder_operation_payout(pid, pos, operation)
            .into_iter()
            .filter(|(yield_type, _)| yield_type == "production")
            .map(|(_, amount)| amount)
            .sum()
    }

    fn best_strategic_chop(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        from: Pos,
        strategy: GrandStrategy,
    ) -> Option<StrategicChopCandidate> {
        let claimed: BTreeSet<Pos> = self
            .builder_targets
            .iter()
            .filter(|(other, _)| **other != uid)
            .map(|(_, pos)| *pos)
            .collect();

        let mut best: Option<StrategicChopCandidate> = None;
        for cid in g.player_city_ids(pid) {
            let Some(build) = self.strategic_chop_build(g, pid, cid) else {
                continue;
            };
            let city = &g.cities[&cid];
            let worked = if build.allow_worked {
                None
            } else {
                Some(g.city_citizen_plan(cid).worked_tiles)
            };
            for &pos in &city.owned_tiles {
                let distance = g.wdist(from, pos);
                if distance > build.radius
                    || claimed.contains(&pos)
                    || self.conversion_preserves_woods(g, pos)
                {
                    continue;
                }
                if worked.as_ref().is_some_and(|w| w.contains(&pos)) {
                    continue;
                }
                if build.kind == StrategicChopKind::CoreDistrict && !build.has_magnus {
                    let is_hill = g.map.get(pos).is_some_and(|t| t.hills);
                    let outer_ring = g.wdist(city.pos, pos) >= 2;
                    if !is_hill && !outer_ring {
                        continue;
                    }
                }
                let payout = g
                    .builder_operations(pid, pos)
                    .into_iter()
                    .filter(|op| CHOP_OPERATIONS.contains(&op.as_str()))
                    .map(|op| Self::strategic_chop_payout(g, pid, pos, &op))
                    .fold(0.0_f64, f64::max);
                if payout <= 0.0 {
                    continue;
                }
                let turns_saved = payout.min(build.remaining) / build.per_turn;
                if turns_saved < build.min_turns_saved {
                    continue;
                }
                let improvement_value = self
                    .worthwhile_improvements(g, pid, pos, strategy)
                    .into_iter()
                    .map(|imp| {
                        self.production_foundation_improvement_value(
                            g, pid, pos, &imp, strategy, 0.0,
                        )
                    })
                    .fold(0.0_f64, f64::max);
                let cand = StrategicChopCandidate {
                    pos,
                    kind: build.kind,
                    payout,
                    turns_saved,
                    improvement_value,
                    distance,
                };
                let is_better = best.is_none_or(|prev| {
                    cand.kind
                        .cmp(&prev.kind)
                        .then_with(|| cand.turns_saved.total_cmp(&prev.turns_saved))
                        .then_with(|| prev.improvement_value.total_cmp(&cand.improvement_value))
                        .then_with(|| prev.distance.cmp(&cand.distance))
                        .then_with(|| prev.pos.cmp(&cand.pos))
                        .is_gt()
                });
                if is_better {
                    best = Some(cand);
                }
            }
        }
        best
    }

    /// All-lane strategic Builder chopping guarded on `self.plays_planning_rules()`.
    pub(in crate::ai::advanced) fn strategic_chop_step(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        strategy: GrandStrategy,
    ) -> Option<bool> {
        if !self.plays_planning_rules() {
            return None;
        }
        // Respect any Builder already reserved by the scoped native space chop.
        if self.native_space_chop_is_scoped(g, pid)
            && self
                .native_space_chop
                .as_ref()
                .and_then(|observed| observed.pick.as_ref())
                .is_some_and(|(picked, _, _)| *picked == uid)
        {
            return None;
        }
        let from = g.units.get(&uid)?.pos;
        let best = self.best_strategic_chop(g, pid, uid, from, strategy)?;
        if best.pos == from {
            let operation = g
                .builder_operations(pid, from)
                .into_iter()
                .filter(|op| CHOP_OPERATIONS.contains(&op.as_str()))
                .max_by(|left, right| {
                    Self::strategic_chop_payout(g, pid, from, left)
                        .total_cmp(&Self::strategic_chop_payout(g, pid, from, right))
                        .then(right.cmp(left))
                })?;
            let purpose = match best.kind {
                StrategicChopKind::SpaceRace => "the space race",
                StrategicChopKind::EmergencyWalls => "emergency walls",
                StrategicChopKind::Settler => "a Settler",
                StrategicChopKind::Wonder => "a Wonder",
                StrategicChopKind::CoreDistrict => "a core district",
            };
            think!(self.journal(), Economy, Decision,
                   "Strategic chop: {} at {from:?} for {purpose}", plain(&operation);
                   "pays {:.0} production ({:.1} turns saved)",
                   best.payout, best.turns_saved; from);
            let acted = g
                .apply(
                    pid,
                    &Action::Improve {
                        unit: uid,
                        improvement: Name::new(&operation),
                    },
                )
                .is_ok();
            if acted {
                self.builder_targets.remove(&uid);
            }
            return Some(acted);
        }
        self.builder_targets.insert(uid, best.pos);
        let stepped = if self.builder_reach_safety_on() {
            self.builder_step_out_of_reach(g, pid, uid, best.pos)
        } else {
            self.builder_step_toward_barbarian_safe(g, pid, uid, best.pos)
        };
        if stepped {
            Some(true)
        } else {
            self.builder_targets.remove(&uid);
            None
        }
    }
}
