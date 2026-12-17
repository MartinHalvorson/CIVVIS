//! Shared tactical finishing pass used by native and externally executed players.
use crate::game::Action;
use crate::shared_sort::SharedSort;
use std::collections::BTreeSet;

/// The same opening tactical policy for every engine adapter. Unit IDs in
/// `mapped` are executable actors, not additional intelligence about enemies.
pub fn begin_player_turn(
    ai: &mut crate::ai::AdvancedAi,
    game: &mut crate::game::Game,
    pid: usize,
    mapped: &std::collections::BTreeMap<u32, i64>,
) -> WarFinishingVolley {
    ai.observe_turn_start_hostiles(game, pid);
    if mapped.is_empty() || !has_wounded_war_target(game, pid) {
        return WarFinishingVolley::default();
    }
    let guards = ai.bound_settler_guards(game, pid);
    finish_live_war_units_excluding(game, pid, mapped, &guards, ai)
}

fn has_wounded_war_target(game: &crate::game::Game, pid: usize) -> bool {
    let war_mask = game.war_mask_cached(pid);
    if war_mask == Some(0) {
        return false;
    }
    let by_owner = game.units.by_owner_arc();
    match war_mask {
        Some(mut mask) => {
            while mask != 0 {
                let owner = mask.trailing_zeros() as usize;
                mask &= mask - 1;
                if owner == pid {
                    continue;
                }
                if let Some(ids) = by_owner.get(owner) {
                    for &uid in ids {
                        if let Some(unit) = game.units.get(&uid) {
                            if unit.hp < 100 && game.rules.units[unit.kind].class == "military" {
                                return true;
                            }
                        }
                    }
                }
            }
            false
        }
        None => {
            let mut war = crate::ai::WarMemo::new(game, pid);
            for (owner, ids) in by_owner.iter().enumerate() {
                if owner == pid || ids.is_empty() || !war.at_war_with(owner) {
                    continue;
                }
                for &uid in ids {
                    if let Some(unit) = game.units.get(&uid) {
                        if unit.hp < 100 && game.rules.units[unit.kind].class == "military" {
                            return true;
                        }
                    }
                }
            }
            false
        }
    }
}

#[derive(Default)]
pub struct WarFinishingVolley {
    /// Wounded military enemies at war that the exact planning model removed
    /// before ordinary movement.
    pub targets: usize,
    /// Direct attacks to send from the exported frame, including one reserve
    /// attacker when Firaxis may leave a modelled kill alive.
    pub actions: Vec<Action>,
    /// Native execution expands host MOVE_TO into its proven steps and checks
    /// target survival before each primary or conditional reserve line.
    pub execution: Vec<(u32, Vec<Action>)>,
    pub reserves: usize,
    pub survival_rejections: usize,
    pub roll_rejections: usize,
    /// `ranged-finish-on-the-mean`: ranged-only lines the floor refused and
    /// the centre roll committed. Zero with the gene off.
    pub mean_finishes: usize,
}

#[derive(Clone)]
pub struct FinishingCandidate {
    pub unit: u32,
    /// Exact CIVVIS actions used to prove and score the line.
    pub simulation: Vec<Action>,
    /// One order the host can execute from its exported frame. A melee order
    /// may collapse approach moves plus the final attack into MOVE_TO(enemy).
    pub order: Action,
    pub kills: bool,
    pub ranged: bool,
    pub damage: i32,
    pub attacker_loss: i32,
}

/// Never pull a melee garrison out of a threatened City Center during the
/// turn-start finishing volley when another visible enemy military unit at war
/// stands within 3 tiles of that city and either can threaten/capture the city
/// (melee-capable or siege) or the city has already taken damage. Ranged
/// garrisons fire without moving, and clearing the last lone raider near an
/// undamaged city remains allowed.
fn vacates_threatened_city_centre(
    g: &crate::game::Game,
    pid: usize,
    target: u32,
    candidate: &FinishingCandidate,
) -> bool {
    if candidate.ranged {
        return false;
    }
    let Some(striker) = g.units.get(&candidate.unit) else {
        return false;
    };
    let Some(cid) = g.city_at(striker.pos) else {
        return false;
    };
    let city = &g.cities[&cid];
    if city.owner != pid {
        return false;
    }
    let wall_max = g.city_max_wall_hp(city).max(0);
    let city_damaged = city.hp < 200 || (wall_max > 0 && city.wall_hp < wall_max);
    g.wdisk(city.pos, 3).into_iter().any(|tile| {
        g.unit_ids_at(tile).iter().any(|&uid| {
            uid != target
                && g.units.get(&uid).is_some_and(|other| {
                    let spec = &g.rules.units[other.kind];
                    other.owner != pid
                        && other.hp > 0
                        && g.is_at_war(pid, other.owner)
                        && spec.class == "military"
                        && (city_damaged || spec.is_melee_capable() || spec.siege)
                        && g.unit_visible_to(uid, pid)
                })
        })
    })
}

/// A short counterattack is part of the defense. A charge into the outer
/// field from a damaged original capital must leave the defender alive.
/// In the Firaxis Deity Gaul loss at t100, the Knight went from one tile
/// outside Aduatuca to a wounded Man-at-Arms five tiles away, killed it,
/// took 44 damage, and was immediately killed by Line Infantry.
fn leaves_damaged_capital(
    g: &crate::game::Game,
    pid: usize,
    target: u32,
    candidate: &FinishingCandidate,
) -> bool {
    if candidate.ranged {
        return false;
    }
    let (Some(victim), Some(striker)) = (g.units.get(&target), g.units.get(&candidate.unit)) else {
        return false;
    };
    let rival = &g.players[victim.owner];
    if rival.is_minor || rival.is_barbarian || rival.is_free_city {
        return false;
    }
    g.player_city_ids(pid).into_iter().any(|cid| {
        let city = &g.cities[&cid];
        if !city.is_capital
            || city.original_owner != pid
            || g.wdist(city.pos, striker.pos) > 2
            || g.wdist(city.pos, victim.pos) <= 3
        {
            return false;
        }
        let walls = g.city_max_wall_hp(city);
        city.hp <= 150 || (walls > 0 && city.wall_hp <= walls / 2)
    })
}

struct ScoredFinishingCandidate {
    candidate: FinishingCandidate,
    after: Option<crate::game::Game>,
}

struct MinStepCostEntry {
    rules_ptr: usize,
    rules_weak: std::sync::Weak<crate::rules::Rules>,
    grid: crate::world::TileGridWeak,
    rules_sub_one: bool,
    max_road: u8,
    max_road_pos: Option<crate::Pos>,
    has_ggb: bool,
    ggb_pos: Option<crate::Pos>,
    min_cost: f64,
}

#[inline]
fn finishing_min_cost_from_state(rules_sub_one: bool, has_ggb: bool, max_road: u8) -> f64 {
    if rules_sub_one || max_road >= 5 {
        0.25
    } else if max_road == 4 || has_ggb {
        0.5
    } else if max_road == 3 {
        0.75
    } else {
        1.0
    }
}

pub(super) fn cached_min_step_cost_info(game: &crate::game::Game) -> (f64, bool) {
    let ggb = crate::name!("golden_gate_bridge");
    let compute_full = || -> (bool, u8, Option<crate::Pos>, bool, Option<crate::Pos>, f64) {
        let rules_sub_one = game
            .rules
            .terrains
            .values()
            .any(|spec| spec.move_cost < 1.0);
        if rules_sub_one {
            return (true, 0, None, false, None, 0.25);
        }
        let mut max_road = 0u8;
        let mut max_road_pos = None;
        let mut has_ggb = false;
        let mut ggb_pos = None;
        for tile in game.map.tiles.values().as_slice() {
            if tile.road > max_road {
                max_road = tile.road;
                max_road_pos = Some(tile.pos);
                if max_road >= 5 {
                    break;
                }
            }
            if !has_ggb && tile.wonder == Some(ggb) {
                has_ggb = true;
                ggb_pos = Some(tile.pos);
            }
        }
        let min_cost = finishing_min_cost_from_state(false, has_ggb, max_road);
        (false, max_road, max_road_pos, has_ggb, ggb_pos, min_cost)
    };
    let state_id = game.map.tiles.state_id();
    if state_id == 0 {
        let (rules_sub_one, _, _, has_ggb, _, min_cost) = compute_full();
        return (min_cost, !rules_sub_one && !has_ggb);
    }
    let rules_ptr = std::sync::Arc::as_ptr(&game.rules) as usize;
    thread_local! {
        static CACHE: std::cell::RefCell<[Option<MinStepCostEntry>; 16]> =
            const { std::cell::RefCell::new([const { None }; 16]) };
    }
    CACHE.with(|cell| {
        let mut slots = cell.borrow_mut();
        if let Some(pos) = slots.iter().position(|slot| {
            slot.as_ref().is_some_and(|e| {
                e.rules_ptr == rules_ptr
                    && e.grid.matches(&game.map.tiles)
                    && e.rules_weak.strong_count() > 0
            })
        }) {
            let e = slots[pos].as_ref().unwrap();
            let val = (e.min_cost, !e.rules_sub_one && !e.has_ggb);
            if pos != 0 {
                slots[..=pos].rotate_right(1);
            }
            return val;
        }
        // Tier-2 incremental reconciliation via TileGrid's single-tile write log
        // avoids rescanning all map tiles after routine border/improvement/unit writes.
        for pos in 0..slots.len() {
            let Some(e) = slots[pos].as_ref() else {
                continue;
            };
            if e.rules_ptr != rules_ptr
                || !e.grid.same_shape(&game.map.tiles)
                || e.rules_weak.strong_count() == 0
            {
                continue;
            }
            if e.rules_sub_one {
                let updated = MinStepCostEntry {
                    rules_ptr,
                    rules_weak: std::sync::Arc::downgrade(&game.rules),
                    grid: game.map.tiles.weak_token(),
                    rules_sub_one: true,
                    max_road: 0,
                    max_road_pos: None,
                    has_ggb: false,
                    ggb_pos: None,
                    min_cost: 0.25,
                };
                slots[pos] = Some(updated);
                if pos != 0 {
                    slots[..=pos].rotate_right(1);
                }
                return (0.25, false);
            }
            let Some(writes) = game.map.tiles.single_writes_since_state(e.grid.state_id()) else {
                continue;
            };
            if writes.len() > 64 {
                continue;
            }
            let mut max_road = e.max_road;
            let mut max_road_pos = e.max_road_pos;
            let mut has_ggb = e.has_ggb;
            let mut ggb_pos = e.ggb_pos;
            let mut exact = true;
            for &(_, _, pos_opt) in writes {
                let Some(wpos) = pos_opt else {
                    exact = false;
                    break;
                };
                let Some(tile) = game.map.get(wpos) else {
                    exact = false;
                    break;
                };
                if max_road_pos == Some(wpos) && tile.road < max_road {
                    exact = false;
                    break;
                }
                if ggb_pos == Some(wpos) && tile.wonder != Some(ggb) {
                    exact = false;
                    break;
                }
                if tile.road > max_road {
                    max_road = tile.road;
                    max_road_pos = Some(wpos);
                }
                if !has_ggb && tile.wonder == Some(ggb) {
                    has_ggb = true;
                    ggb_pos = Some(wpos);
                }
            }
            if exact {
                let min_cost = finishing_min_cost_from_state(false, has_ggb, max_road);
                slots[pos] = Some(MinStepCostEntry {
                    rules_ptr,
                    rules_weak: std::sync::Arc::downgrade(&game.rules),
                    grid: game.map.tiles.weak_token(),
                    rules_sub_one: false,
                    max_road,
                    max_road_pos,
                    has_ggb,
                    ggb_pos,
                    min_cost,
                });
                if pos != 0 {
                    slots[..=pos].rotate_right(1);
                }
                return (min_cost, !has_ggb);
            }
        }
        let (rules_sub_one, max_road, max_road_pos, has_ggb, ggb_pos, min_cost) = compute_full();
        slots.rotate_right(1);
        slots[0] = Some(MinStepCostEntry {
            rules_ptr,
            rules_weak: std::sync::Arc::downgrade(&game.rules),
            grid: game.map.tiles.weak_token(),
            rules_sub_one,
            max_road,
            max_road_pos,
            has_ggb,
            ggb_pos,
            min_cost,
        });
        (min_cost, !rules_sub_one && !has_ggb)
    })
}

#[derive(Clone, Copy)]
struct EligibleFriendly {
    uid: u32,
    pos: crate::Pos,
    /// Upper bound on hex distance to any target this unit can legally strike
    /// this turn (max of ranged attack range and melee approach + attack).
    max_reach: i32,
    /// Upper bound on hex distance for a melee approach + attack (0 if not melee-capable).
    melee_bound: i32,
}

#[inline]
fn exact_melee_bound(
    game: &crate::game::Game,
    pos: crate::Pos,
    moves_left: f64,
    min_cost: f64,
    non_road_at_least_one: bool,
) -> i32 {
    if moves_left <= 0.0 {
        return 0;
    }
    if min_cost <= 0.0 {
        return i32::MAX;
    }
    // Exact dyadic Civ VI step costs (0.25, 0.5, 0.75, 1.0): to take `k` steps
    // and still have `moves_left > 0.0` for `do_attack`, `k * step < moves_left`,
    // so `distance = k + 1 <= ceil(moves_left / step)`.
    let is_dyadic = non_road_at_least_one && matches!(min_cost, 0.25 | 0.5 | 0.75 | 1.0);
    if !is_dyadic {
        return ((moves_left / min_cost).floor() as i32 + 2).max(1);
    }
    if min_cost < 1.0 && game.map.get(pos).is_some_and(|t| t.road == 0) {
        if moves_left <= 1.0 {
            return 1;
        }
        let any_nbr_road = game
            .nbrs(pos)
            .into_iter()
            .any(|nb| game.map.get(nb).is_some_and(|t| t.road > 0));
        if !any_nbr_road {
            if moves_left <= 2.0 {
                return 2;
            }
            return 2 + ((moves_left - 2.0) / min_cost).ceil() as i32;
        }
        return 1 + ((moves_left - 1.0) / min_cost).ceil() as i32;
    }
    ((moves_left / min_cost).ceil() as i32).max(1)
}

#[derive(Default)]
struct FinishingBoardCache {
    eligible_friendlies: Option<Vec<EligibleFriendly>>,
    vision_and_viewers: Option<(std::sync::Arc<crate::world::TileBits>, BTreeSet<usize>)>,
    reachable: crate::fast_map::FastMap<u32, (i32, crate::world::TileBits)>,
    min_step_cost: Option<(f64, bool)>,
}

impl FinishingBoardCache {
    fn clear(&mut self) {
        self.eligible_friendlies = None;
        self.vision_and_viewers = None;
        self.reachable.clear();
        self.min_step_cost = None;
    }

    fn min_step_cost_info(&mut self, game: &crate::game::Game) -> (f64, bool) {
        *self
            .min_step_cost
            .get_or_insert_with(|| cached_min_step_cost_info(game))
    }

    fn ensure_friendlies_filtered(
        &mut self,
        game: &crate::game::Game,
        pid: usize,
        mapped: &std::collections::BTreeMap<u32, i64>,
        excluded: Option<&BTreeSet<u32>>,
        withdrawing: Option<&BTreeSet<u32>>,
    ) -> &[EligibleFriendly] {
        if self.eligible_friendlies.is_none() {
            if mapped.is_empty() {
                self.eligible_friendlies = Some(Vec::new());
                return &[];
            }
            let by_owner = game.units.by_owner_arc();
            let list = match by_owner.get(pid) {
                None => Vec::new(),
                Some(ids) => {
                    let mut out = Vec::new();
                    for &uid in ids {
                        if !mapped.contains_key(&uid)
                            || excluded.is_some_and(|set| set.contains(&uid))
                            || withdrawing.is_some_and(|set| set.contains(&uid))
                        {
                            continue;
                        }
                        let Some(friendly) = game.units.get(&uid) else {
                            continue;
                        };
                        if friendly.moves_left <= 0.0 || friendly.attacks_left <= 0 {
                            continue;
                        }
                        let spec = &game.rules.units[friendly.kind];
                        if spec.class != "military" {
                            continue;
                        }
                        if friendly
                            .linked_to
                            .and_then(|peer| game.units.get(&peer))
                            .is_some_and(|peer| game.rules.units[peer.kind].class != "military")
                        {
                            continue;
                        }
                        let mut max_reach = 0i32;
                        let mut melee_bound = 0i32;
                        if spec.has_ranged_attack() && spec.domain.as_deref() != Some("air") {
                            max_reach = max_reach.max(game.unit_attack_range(uid));
                        }
                        if spec.is_melee_capable() {
                            let (min_cost, non_road_at_least_one) = self.min_step_cost_info(game);
                            melee_bound = exact_melee_bound(
                                game,
                                friendly.pos,
                                friendly.moves_left,
                                min_cost,
                                non_road_at_least_one,
                            );
                            max_reach = max_reach.max(melee_bound);
                        }
                        out.push(EligibleFriendly {
                            uid,
                            pos: friendly.pos,
                            max_reach,
                            melee_bound,
                        });
                    }
                    out
                }
            };
            self.eligible_friendlies = Some(list);
        }
        self.eligible_friendlies.as_deref().unwrap_or(&[])
    }
}

/// Legal attacks a mapped unit can make on `target` from the exported frame.
///
/// Geometry alone is not enough here: line of sight, siege setup, remaining
/// attacks and promotions can all make an apparently direct shot illegal. Each
/// candidate therefore has to survive the engine's own `apply` on a private
/// board before it can pre-empt the unit's ordinary movement order.
pub fn live_finishing_candidates(
    game: &crate::game::Game,
    pid: usize,
    target: u32,
    mapped: &std::collections::BTreeMap<u32, i64>,
    committed: &std::collections::BTreeSet<u32>,
) -> Vec<FinishingCandidate> {
    let mut cache = FinishingBoardCache::default();
    live_finishing_candidates_scored(
        game, pid, target, mapped, None, None, committed, &mut cache, false,
    )
    .into_iter()
    .map(|scored| scored.candidate)
    .collect()
}

#[allow(clippy::too_many_arguments)]
fn live_finishing_candidates_scored(
    game: &crate::game::Game,
    pid: usize,
    target: u32,
    mapped: &std::collections::BTreeMap<u32, i64>,
    excluded: Option<&BTreeSet<u32>>,
    withdrawing: Option<&BTreeSet<u32>>,
    committed: &std::collections::BTreeSet<u32>,
    cache: &mut FinishingBoardCache,
    retain_after: bool,
) -> Vec<ScoredFinishingCandidate> {
    let Some(defender) = game.units.get(&target) else {
        return Vec::new();
    };
    let target_pos = defender.pos;
    let friendlies = cache.ensure_friendlies_filtered(game, pid, mapped, excluded, withdrawing);
    if friendlies.is_empty() {
        return Vec::new();
    }
    let any_in_reach = friendlies
        .iter()
        .any(|f| !committed.contains(&f.uid) && game.wdist(f.pos, target_pos) <= f.max_reach);
    if !any_in_reach {
        return Vec::new();
    }
    let target_idx = game.map.tiles.index_of(target_pos);
    let target_hp = defender.hp;
    let target_is_water = game
        .map
        .get(target_pos)
        .is_none_or(|tile| game.rules.is_water(tile));
    let _memo = game.query_memo();
    let _move_memo = game.movement_query_memo();
    let mut candidates: Vec<ScoredFinishingCandidate> = Vec::new();
    let friendly_count = cache.eligible_friendlies.as_ref().map_or(0, Vec::len);

    for idx in 0..friendly_count {
        let entry = cache.eligible_friendlies.as_ref().unwrap()[idx];
        let unit = entry.uid;
        if committed.contains(&unit) {
            continue;
        }
        let distance = game.wdist(entry.pos, target_pos);
        if distance > entry.max_reach {
            continue;
        }
        let Some(friendly) = game.units.get(&unit) else {
            continue;
        };
        let spec = &game.rules.units[friendly.kind];
        let mut modes: Vec<(bool, Vec<Action>, Action, Option<crate::game::Game>)> = Vec::new();
        if spec.has_ranged_attack()
            && spec.domain.as_deref() != Some("air")
            && distance <= game.unit_attack_range(unit)
            && !game.strike_blocked(unit, target_pos)
            && !game.is_embarked(friendly)
            && (!spec.siege || !friendly.moved || game.siege_may_attack_after_moving(friendly))
            && !game.shooter_stacked_in_city(unit)
            && game.unit_has_line_of_sight(unit, target_pos)
        {
            let (visible, viewers) = cache.vision_and_viewers.get_or_insert_with(|| {
                (game.player_vision_frame(pid), game.visibility_viewers(pid))
            });
            if game.combat_target_visible_at(pid, target_pos, visible.as_ref(), viewers) {
                let order = Action::Ranged {
                    unit,
                    target: target_pos,
                };
                modes.push((true, vec![order.clone()], order, None));
            }
        }
        if spec.is_melee_capable() && distance == 1 {
            if !game.strike_blocked(unit, target_pos)
                && game.unit_can_melee_target_domain(unit, target_pos)
                && game.can_pay_melee_entry(unit, target_pos)
                && !(game.is_embarked(friendly) && target_is_water)
            {
                let order = Action::Attack {
                    unit,
                    target: target_pos,
                };
                modes.push((false, vec![order.clone()], order, None));
            }
        } else if spec.is_melee_capable()
            && distance > 1
            && distance <= entry.melee_bound
            && !game.strike_blocked(unit, target_pos)
            && game.unit_can_melee_target_domain(unit, target_pos)
            // The approach below clones the whole game and searches a route
            // per step. A unit whose movement cannot end beside the target
            // this turn walks part of the way, stops, and yields no line;
            // when at most one move step fits before attacking (`melee_bound == 2`),
            // check the 1–2 common neighbors directly; otherwise one flood
            // of its movement settles it before the clone is paid for.
            && if distance == 2 && entry.melee_bound == 2 && !cache.reachable.contains_key(&unit) {
                game.nbrs(friendly.pos).into_iter().any(|nb| {
                    game.wdist_capped(nb, target_pos, 1) == 1 && game.can_move(unit, nb)
                })
            } else {
                let (max_reach_dist, reach_bits) =
                    cache.reachable.entry(unit).or_insert_with(|| {
                        let tiles = game.reachable(unit);
                        let mut bits =
                            crate::world::TileBits::with_capacity(game.map.tiles.len());
                        let mut max_d = 0i32;
                        for &p in &tiles {
                            let d = game.wdist(friendly.pos, p);
                            if d > max_d {
                                max_d = d;
                            }
                            if let Some(ti) = game.map.tiles.index_of(p) {
                                bits.insert(ti);
                            }
                        }
                        (max_d, bits)
                    });
                distance <= *max_reach_dist + 1
                    && match target_idx {
                        Some(ti) => {
                            reach_bits.contains(ti) || {
                                let fallback_nbrs;
                                let nbrs = match game.map.cached_neighbor_indices() {
                                    Some(adj) => adj[ti].as_slice(),
                                    None => {
                                        fallback_nbrs = game.map.neighbor_indices(ti);
                                        fallback_nbrs.as_slice()
                                    }
                                };
                                nbrs.iter().any(|&ni| reach_bits.contains(ni as usize))
                            }
                        }
                        None => false,
                    }
            }
        {
            // Civ VI resolves melee through MOVE_TO on the occupied tile, so
            // one host order can cover an approach and its blow. Prove the
            // corresponding line with CIVVIS's own pathfinder first; a route
            // stopped by terrain, stacking, ZOC or exhausted movement never
            // becomes a host order.
            // A read-and-discard branch: nothing reads its explored ground,
            // contacts or fog memory, so it need not publish sight after
            // every simulated step (`Game::speculative_clone`).
            let mut approach = game.speculative_clone();
            approach.adopt_routing_zones_of(game);
            let mut simulation = Vec::new();
            for _ in 0..game.map.tiles.len() {
                if approach.wdist(approach.units[&unit].pos, target_pos) <= 1 {
                    break;
                }
                let Some(next) = approach.route_step(unit, target_pos, 1) else {
                    break;
                };
                let step = Action::Move { unit, to: next };
                if approach.apply(pid, &step).is_err() {
                    break;
                }
                simulation.push(step);
            }
            if approach.wdist(approach.units[&unit].pos, target_pos) == 1 {
                let attack = Action::Attack {
                    unit,
                    target: target_pos,
                };
                if approach.apply(pid, &attack).is_ok() {
                    simulation.push(attack);
                    modes.push((
                        false,
                        simulation,
                        Action::Attack {
                            unit,
                            target: target_pos,
                        },
                        Some(approach),
                    ));
                }
            }
        }

        for (ranged, simulation, order, pre_simulated) in modes {
            let attacker_hp = friendly.hp;
            let after = if let Some(after) = pre_simulated {
                after
            } else {
                let mut after = game.speculative_clone();
                let mut legal = true;
                for action in &simulation {
                    if after.apply(pid, action).is_err() {
                        legal = false;
                        break;
                    }
                }
                if !legal {
                    continue;
                }
                after
            };
            if !after.units.contains_key(&unit) {
                continue;
            }
            let remaining = after.units.get(&target).map(|unit| unit.hp).unwrap_or(0);
            let damage = (target_hp - remaining).max(0);
            if damage == 0 {
                continue;
            }
            let attacker_loss = attacker_hp - after.units[&unit].hp;
            let kills = !after.units.contains_key(&target);
            candidates.push(ScoredFinishingCandidate {
                candidate: FinishingCandidate {
                    unit,
                    simulation,
                    order,
                    kills,
                    ranged,
                    damage,
                    attacker_loss,
                },
                after: retain_after.then_some(after),
            });
        }
    }

    if candidates.len() > 1 {
        // A certain kill first; otherwise make the shortest volley. Ranged fire
        // breaks a tie without risking a melee body, then damage and retaliation
        // distinguish otherwise equivalent blows.
        candidates.sort_by_shared(|left, right| {
            right
                .candidate
                .kills
                .cmp(&left.candidate.kills)
                .then_with(|| right.candidate.ranged.cmp(&left.candidate.ranged))
                .then_with(|| right.candidate.damage.cmp(&left.candidate.damage))
                .then_with(|| {
                    left.candidate
                        .attacker_loss
                        .cmp(&right.candidate.attacker_loss)
                })
                .then_with(|| left.candidate.unit.cmp(&right.candidate.unit))
        });
        // A unit with both attack modes still contributes only one seat to the
        // volley. The preferred mode is first after the ordering above.
        let mut seen = std::collections::BTreeSet::new();
        candidates.retain(|scored| seen.insert(scored.candidate.unit));
    }
    candidates
}

/// A lower-roll estimate from the exported board, before any simulated
/// damage weakens the defender. The bridge's RNG is unrelated to Firaxis's:
/// one lucky native kill cannot prove that a live volley finishes its target.
/// This bounds native roll uncertainty, not differences in the host's rules.
pub fn live_finishing_damage_floor(
    game: &crate::game::Game,
    pid: usize,
    target: u32,
    candidate: &FinishingCandidate,
) -> Option<i32> {
    live_finishing_damage_at(game, pid, target, candidate, 0.8)
}

/// [`live_finishing_damage_floor`] at any roll: `game::damage` at `roll`
/// before rounding and clamping (0.8 the floor, 1.0 the centre).
pub fn live_finishing_damage_at(
    game: &crate::game::Game,
    pid: usize,
    target: u32,
    candidate: &FinishingCandidate,
    roll: f64,
) -> Option<i32> {
    if let Some(first) = candidate.simulation.first() {
        match first {
            Action::Attack { unit, .. } => {
                let strengths = game.melee_exchange_strengths(*unit, target)?;
                return Some(finishing_damage_at_strengths(strengths, roll));
            }
            Action::Ranged {
                unit,
                target: position,
            } => {
                let strengths = game.ranged_strike_strengths(*unit, target, *position)?;
                return Some(finishing_damage_at_strengths(strengths, roll));
            }
            Action::Move { .. } => {}
            _ => return None,
        }
    }
    let mut approach = game.speculative_clone();
    for action in &candidate.simulation {
        let strengths = match action {
            Action::Move { .. } => {
                approach.apply(pid, action).ok()?;
                continue;
            }
            Action::Attack { unit, .. } => approach.melee_exchange_strengths(*unit, target),
            Action::Ranged {
                unit,
                target: position,
            } => approach.ranged_strike_strengths(*unit, target, *position),
            _ => return None,
        }?;
        return Some(finishing_damage_at_strengths(strengths, roll));
    }
    None
}

fn finishing_damage_at_strengths((att, def): (f64, f64), roll: f64) -> i32 {
    // Roll before rounding and clamping, like `game::damage`. Scaling its
    // already-clamped mean turns some guaranteed kills into an 80-HP floor.
    let damage = 30.0 * ((att - def) / 25.0).exp() * roll;
    (damage.round() as i32).clamp(1, 100)
}

mod native_capital_wall_finish;

/// Finish exposed wounded enemies before their attackers receive campaign moves.
///
/// The old live-only repair rewrote every wounded barbarian to 100 HP on the
/// planning board. That kept a second defender from being released after a
/// simulated kill, but it also erased the decisive tactical fact: this unit is
/// one blow from death. The active run `civvis-20260815T095258Z` then showed
/// barbarians survive successive exported frames on 1, 3, 6, 8, 16 and 20 HP
/// while nearby units promoted or marched. The reserve was firing throughout.
///
/// Keep the exported HP. For every wounded military unit belonging to a player
/// we are currently at war with, prove a kill using only attacks legal *right
/// now*, apply that shortest volley before the normal AI turn, and reserve one
/// additional direct attacker when one is available. This covers barbarians,
/// rivals, city-states, and Free Cities without treating a visible peacetime
/// unit as a target. Damage-only opportunities remain the normal tactical
/// planner's decision.
///
/// The extra order preserves the host/model safety margin: if Firaxis leaves a
/// predicted kill alive it gets the second blow; if the first blow killed it, a
/// ranged order is refused and a melee order can only enter the cleared tile or
/// be blocked by the first attacker.
pub fn finish_live_war_units(
    planned_game: &mut crate::game::Game,
    pid: usize,
    mapped: &std::collections::BTreeMap<u32, i64>,
) -> WarFinishingVolley {
    finish_live_war_units_excluding(
        planned_game,
        pid,
        mapped,
        &std::collections::BTreeSet::new(),
        &crate::ai::AdvancedAi::new(),
    )
}

/// [`finish_live_war_units`] with `excluded` units left out of the volley
/// entirely — a settler's bound guard under
/// `AdvancedAi::settler_stack_discipline`, which stays out of this pre-pass
/// for the same reason.
pub fn finish_live_war_units_excluding(
    planned_game: &mut crate::game::Game,
    pid: usize,
    mapped: &std::collections::BTreeMap<u32, i64>,
    excluded: &std::collections::BTreeSet<u32>,
    ai: &crate::ai::AdvancedAi,
) -> WarFinishingVolley {
    let war_mask = planned_game.war_mask_cached(pid);
    if mapped.is_empty() || war_mask == Some(0) {
        return WarFinishingVolley::default();
    }
    let walled_cities: Vec<crate::Pos> = planned_game
        .player_city_ids(pid)
        .into_iter()
        .filter_map(|cid| {
            let city = &planned_game.cities[&cid];
            (city.wall_hp > 0).then_some(city.pos)
        })
        .collect();
    let target_key = |unit: &crate::game::Unit| {
        let spec = &planned_game.rules.units[unit.kind];
        let wall_siege = spec.siege
            && walled_cities
                .iter()
                .any(|&pos| planned_game.wdist(pos, unit.pos) <= 3);
        let threat = planned_game
            .unit_strength(unit, true)
            .max(spec.ranged_attack_strength())
            .max(spec.bombard_strength);
        (
            !wall_siege,
            unit.hp,
            std::cmp::Reverse((threat * 10.0).round() as i64),
            unit.pos,
            unit.id,
        )
    };
    let mut targets = Vec::new();
    {
        let by_owner = planned_game.units.by_owner_arc();
        match war_mask {
            Some(mut mask) => {
                while mask != 0 {
                    let owner = mask.trailing_zeros() as usize;
                    mask &= mask - 1;
                    if owner == pid {
                        continue;
                    }
                    if let Some(ids) = by_owner.get(owner) {
                        for &uid in ids {
                            if let Some(unit) = planned_game.units.get(&uid) {
                                if unit.hp < 100
                                    && planned_game.rules.units[unit.kind].class == "military"
                                {
                                    targets.push(target_key(unit));
                                }
                            }
                        }
                    }
                }
            }
            None => {
                let mut war = crate::ai::WarMemo::new(planned_game, pid);
                for (owner, ids) in by_owner.iter().enumerate() {
                    if owner == pid || ids.is_empty() || !war.at_war_with(owner) {
                        continue;
                    }
                    for &uid in ids {
                        if let Some(unit) = planned_game.units.get(&uid) {
                            if unit.hp < 100
                                && planned_game.rules.units[unit.kind].class == "military"
                            {
                                targets.push(target_key(unit));
                            }
                        }
                    }
                }
            }
        }
    }
    if targets.is_empty() {
        return WarFinishingVolley::default();
    }
    let excluded_opt = (!excluded.is_empty()).then_some(excluded);
    let mut result = WarFinishingVolley::default();
    let mut committed = std::collections::BTreeSet::new();
    let mut board_cache = FinishingBoardCache::default();
    // Check whether any eligible friendly can reach any wounded hostile before
    // paying for `live_wounded_unit_reservations` (which computes enemy attack
    // envelopes and refuge scans across the map).
    let (any_reachable_target, any_open_in_reach_friendly) = {
        let friendlies =
            board_cache.ensure_friendlies_filtered(planned_game, pid, mapped, excluded_opt, None);
        if friendlies.is_empty() {
            return result;
        }
        targets.retain(|&(_, _, _, target_pos, _)| {
            friendlies
                .iter()
                .any(|f| planned_game.wdist(f.pos, target_pos) <= f.max_reach)
        });
        if targets.is_empty() {
            return result;
        }
        let open_in_reach = friendlies.iter().any(|f| {
            planned_game.city_at(f.pos).is_none()
                && planned_game.defending_district_at(f.pos).is_none()
                && targets
                    .iter()
                    .any(|&(_, _, _, tpos, _)| planned_game.wdist(f.pos, tpos) <= f.max_reach)
        });
        (true, open_in_reach)
    };
    if !any_reachable_target {
        return result;
    }
    targets.sort_unstable();

    let withdrawing = if any_open_in_reach_friendly {
        ai.live_wounded_unit_reservations(planned_game, pid)
    } else {
        BTreeSet::new()
    };
    let withdrawing_opt = (!withdrawing.is_empty()).then_some(&withdrawing);
    if !withdrawing.is_empty() {
        if let Some(friendlies) = board_cache.eligible_friendlies.as_mut() {
            friendlies.retain(|f| !withdrawing.contains(&f.uid));
            if friendlies.is_empty() {
                return result;
            }
        }
    }
    for (_, _, _, _, target) in targets {
        if !planned_game.units.contains_key(&target) {
            continue;
        }
        let mut initial_scored = live_finishing_candidates_scored(
            planned_game,
            pid,
            target,
            mapped,
            excluded_opt,
            withdrawing_opt,
            &committed,
            &mut board_cache,
            true,
        );
        initial_scored.retain(|scored| {
            !vacates_threatened_city_centre(planned_game, pid, target, &scored.candidate)
        });
        if initial_scored.is_empty() {
            continue;
        }
        // A lone stationary blow that leaves the target alive cannot open any
        // new tile or reveal any second attacker, so the proof clone would
        // always leave `target` alive and discard the volley.
        if initial_scored.len() == 1
            && !initial_scored[0].candidate.kills
            && initial_scored[0].candidate.simulation.len() == 1
        {
            continue;
        }

        // Prove that a direct volley actually removes the target before taking
        // any unit away from the ordinary AI. If the top-ranked opener fails
        // the survival check, fall back to the next candidate openers (up to 3)
        // so a safe shooter behind an unsafe melee striker still completes the kill.
        let mut chosen_volley: Option<Vec<FinishingCandidate>> = None;
        for opener in initial_scored.iter_mut().take(3) {
            let Some(mut proof) = opener.after.take() else {
                continue;
            };
            let first = opener.candidate.clone();
            let first_unit = first.unit;
            let mut chosen = vec![first];
            if proof.units.contains_key(&target) {
                let mut proof_committed = committed.clone();
                proof_committed.insert(first_unit);
                let mut proof_cache = FinishingBoardCache::default();
                while proof.units.contains_key(&target) {
                    proof_cache.clear();
                    let Some(next_scored) = live_finishing_candidates_scored(
                        &proof,
                        pid,
                        target,
                        mapped,
                        excluded_opt,
                        withdrawing_opt,
                        &proof_committed,
                        &mut proof_cache,
                        true,
                    )
                    .into_iter()
                    .find(|scored| {
                        !vacates_threatened_city_centre(&proof, pid, target, &scored.candidate)
                    }) else {
                        break;
                    };
                    let Some(next_proof) = next_scored.after else {
                        break;
                    };
                    proof = next_proof;
                    proof_committed.insert(next_scored.candidate.unit);
                    chosen.push(next_scored.candidate);
                }
            }
            if proof.units.contains_key(&target) {
                continue;
            }
            let capital_guards: BTreeSet<_> = chosen
                .iter()
                .filter(|candidate| leaves_damaged_capital(planned_game, pid, target, candidate))
                .map(|candidate| candidate.unit)
                .collect();
            if !ai.live_finishing_actions_survive_with_guards(
                planned_game,
                pid,
                chosen.iter().flat_map(|candidate| &candidate.simulation),
                &capital_guards,
            ) {
                result.survival_rejections += 1;
                continue;
            }
            chosen_volley = Some(chosen);
            break;
        }
        let Some(chosen) = chosen_volley else {
            continue;
        };
        // Price each contribution against the original defender's health:
        // sampled earlier damage must not inflate later blows. A reserve can
        // cover a shortfall even when several primary attackers were chosen.
        let primary_floor = chosen.iter().try_fold(0i32, |sum, candidate| {
            Some(sum + live_finishing_damage_floor(planned_game, pid, target, candidate)?)
        });
        let needs_reserve = chosen.len() == 1
            || primary_floor.is_none_or(|damage| damage < planned_game.units[&target].hp);
        // The host issues a reserve only if the target remains alive. Check
        // its survival on the original board where that defender still exists.
        let backup = if needs_reserve {
            initial_scored
                .iter()
                .map(|scored| &scored.candidate)
                .filter(|candidate| !chosen.iter().any(|primary| primary.unit == candidate.unit))
                .find(|candidate| {
                    let mut capital_guards = BTreeSet::new();
                    if leaves_damaged_capital(planned_game, pid, target, candidate) {
                        capital_guards.insert(candidate.unit);
                    }
                    let safe = ai.live_finishing_actions_survive_with_guards(
                        planned_game,
                        pid,
                        &candidate.simulation,
                        &capital_guards,
                    );
                    if !safe {
                        result.survival_rejections += 1;
                    }
                    safe
                })
        } else {
            None
        };
        let damage_floor = primary_floor.and_then(|sum| match backup {
            Some(candidate) => {
                Some(sum + live_finishing_damage_floor(planned_game, pid, target, candidate)?)
            }
            None => Some(sum),
        });
        if damage_floor.is_none_or(|damage| damage < planned_game.units[&target].hp) {
            // `ranged-finish-on-the-mean`: a line of shooters only draws no
            // return damage, so its centre roll may commit it. See
            // `advanced/ranged_finish.rs`.
            let ranged_only = ai.ranged_finishes_on_the_mean()
                && chosen.iter().all(|candidate| candidate.ranged)
                && backup.is_none_or(|candidate| candidate.ranged);
            let mean = ranged_only
                .then(|| {
                    chosen
                        .iter()
                        .chain(backup)
                        .try_fold(0i32, |sum, candidate| {
                            Some(
                                sum + live_finishing_damage_at(
                                    planned_game,
                                    pid,
                                    target,
                                    candidate,
                                    1.0,
                                )?,
                            )
                        })
                })
                .flatten();
            if mean.is_none_or(|damage| damage < planned_game.units[&target].hp) {
                result.roll_rejections += 1;
                continue;
            }
            result.mean_finishes += 1;
        }

        // Preserve the selected kill, but don't spend a mobile defender's
        // health if a nearby wall gun can finish it on its own low roll.
        if let [primary] = chosen.as_slice() {
            if let Some(shot) = native_capital_wall_finish::native_capital_wall_finish(
                planned_game,
                pid,
                target,
                primary,
            ) {
                if planned_game.apply(pid, &shot).is_ok() {
                    board_cache.clear();
                    result.actions.push(shot.clone());
                    result.execution.push((target, vec![shot]));
                    if !planned_game.units.contains_key(&target) {
                        result.targets += 1;
                        continue;
                    }
                }
            }
        }

        for candidate in &chosen {
            let mut legal = true;
            for action in &candidate.simulation {
                if planned_game.apply(pid, action).is_err() {
                    legal = false;
                    break;
                }
                board_cache.clear();
            }
            if !legal {
                break;
            }
            committed.insert(candidate.unit);
            result.actions.push(candidate.order.clone());
            result
                .execution
                .push((target, candidate.simulation.clone()));
        }
        if planned_game.units.contains_key(&target) {
            continue;
        }
        result.targets += 1;

        // Keep the conditional reserve explicit rather than rewriting the
        // target's health or pretending its attack already landed.
        if let Some(backup) = backup {
            if !committed.contains(&backup.unit) {
                if let Some(unit) = planned_game.units.get_mut(&backup.unit) {
                    unit.moves_left = 0.0;
                    unit.attacks_left = 0;
                    board_cache.clear();
                }
                committed.insert(backup.unit);
                result.actions.push(backup.order.clone());
                result.execution.push((target, backup.simulation.clone()));
                result.reserves += 1;
            }
        }
    }
    result
}

#[cfg(test)]
mod mean_tests;

#[cfg(test)]
mod tests;
