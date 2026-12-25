//! `defend-force-holds-the-city`: every threatened city of ours is held on
//! posts. A shooter takes the City Center, melee soldiers block the ring
//! tiles the enemy's melee can reach, the other shooters stand where that
//! melee cannot reach, and every soldier strikes from its post.
//!
//! **Why (live Deity Gran Colombia, 62 games of 2026-11-12, 100 cities lost;
//! the census of #5198).**
//! - At the fall, the Defend force was in Engage rather than Hold at 53 of
//!   the 62 lost cities that had one. Its objective is the nearest hostile
//!   within eight tiles of the city (`project_forces`), so it marched out,
//!   and its readiness was 40% or less on 42.
//! - 9 cities fell with plenty of force nearby but not at the walls. In
//!   civvis-20261112T070705Z, 23 soldiers were within 8 tiles of Maracaibo
//!   and one Trebuchet was in the city.
//! - 16 fell with the centre held and a comparable local force.
//! - The Anvil forms only around the single `plan.threatened_city`. Its
//!   spared posts lay 4+ tiles from the city on 357 of 446.
//! - #5198 (since removed) kept the centre but forbade its
//!   melee every blow. Its paired 60-seed read was neutral (whole-game
//!   cities lost 1.42 -> 1.80, z +1.2), and on posed boards enemy kills fell
//!   65 -> 50.
//!
//! **Scope.** A city of ours is held when it has a Defend row on the
//! objective board, or when a visible enemy land soldier at war stands within
//! [`CENTRE_THREAT_REACH`] of it (`centre_threatened`). The cities are taken
//! nearest-threat first. Each takes as its candidates the land members of
//! its Defend and Relieve task forces, and our other land soldiers within
//! [`HOLD_RADIUS`]. Excluded are soldiers the battle planner ordered this
//! turn, siege members, a settler's guard, a civilian's escort, and any unit
//! another pass of this turn claimed (air assault, falling-city takers,
//! raiders, hunters, the pre-kill withdrawal). A unit holds one city at most.
//!
//! **Posts,** drawn once a turn just before the unit loop, after every other
//! claim:
//! 1. **Centre.** A shooter keeps it. A melee occupant swaps with an adjacent
//!    shooter (`Action::Swap`). An empty centre takes the nearest shooter that
//!    can reach it this turn, else the strongest melee that can.
//! 2. **Ring.** An enemy takes a city only with a melee unit beside the
//!    centre. So every ring tile that a visible enemy melee unit can reach
//!    next turn (`threat_reach`), or already stands beside, gets a melee or
//!    anti-cavalry soldier, nearest-threat first, the strongest that can reach
//!    it. Cavalry fills in after them.
//!    A post's expected cost is the sum, over the enemy melee that reach
//!    it, of the fitted host's chance to strike
//!    (`fight_model::host_enemy::strike_probability`, #5197: by its class,
//!    owner, health, home ground, the strength edge over the post's holder,
//!    and whether it strikes without moving, which alone multiplies the odds
//!    about six-fold) times the expected blow. A soldier is not posted where
//!    that sum meets its health.
//! 3. **Shooters.** The others stand within two tiles of the centre, on the
//!    tile with the least such cost: off the enemy melee's reach first, then
//!    nearest the city.
//! 4. **The rest** march to the city: candidates out of reach of every post
//!    go to the cheapest free tile within two, instead of the Engage march.
//!
//! **Blows,** in each unit's own step, from its post. Targets beside the city
//! come first, then a kill, then the most damage.
//! - A shooter fires from where it stands.
//! - A ring soldier strikes an adjacent enemy when it survives the reply at
//!   the top of the roll. A kill carries it forward, which the doctrine allows
//!   because the blow kills and it lives.
//! - The centre's melee strikes only a blow that cannot kill even at the top
//!   of the roll (no advance) and that it survives, or a surviving kill when
//!   another candidate of the same city can step into the emptied centre this
//!   turn. That candidate is moved in at once.
//! - A marching soldier strikes only a kill it survives.
//!
//! **Who wins where.**
//! - A posted unit's step returns before the siege step (and the Anvil within
//!   it), the attack scan and the Engage march. So the hold decides each posted unit once.
//! - The Anvil stands down at a held city (`anvil_defense_city` returns
//!   `None`), and its add-on (`anvil-spares-the-one-blow`) with it.
//! - The battle planner and the kill prepass run first. Their units are not
//!   posted. The hold's own step then grants the centre the blows described
//!   above.
//! - Unposted soldiers keep their ordinary step.
//!
//! One journal line a city a turn names the posts. Off, nothing changes: the
//! plan is cleared and every reading returns before it looks at the board.
//!
//! **Version two (`defend-force-holds-the-city-2`).** Version one read
//! neutral to worse in the paired 60-seed whole-game sim:
//! - cities lost 1.42 -> 1.62, units lost 20.95 -> 23.20, lost to barbarians
//!   3.13 -> 3.90, civilians lost 3.10 -> 3.78, kill:loss 5.86 -> 3.51;
//! - 491 lost units were last ordered by its posts, 435 of them within two
//!   tiles of a hostile;
//! - the battle planner's positions plan crossed its posts 250 times.
//!
//! Version two carries version one's reads, and the versions exclude each
//! other. It changes five things:
//! 1. **Capturers only.** Barbarians and the Free Cities form no hold. A city
//!    is held for a visible land soldier of a major or a city-state at war
//!    within [`CENTRE_THREAT_REACH`], or for a Defend row with one within
//!    [`HOLD_ENEMY_RADIUS`]. Where no capturer can strike the city or its
//!    ring next turn (the plan's `quiet` cities), a posted soldier off the
//!    centre may leave its post for a raider it kills and survives
//!    (`hold_raider_kill`). A soldier stacked with one of our civilians off a
//!    city keeps guarding it and is not posted.
//! 2. **The ring only when blocking matters:** a melee capturer beside the
//!    centre, or the capturers' blows that can land on the city over
//!    [`CAPTURE_TURNS`] enemy turns meeting its health and walls.
//!    Otherwise melee and the extra shooters stand ready within two tiles on
//!    the tile with the lowest death chance before our next turn
//!    (`dice::death_chance`, each visible enemy that can strike the
//!    tile landing at the fitted host's odds). The centre rule is version
//!    one's.
//! 3. **Outclassed:** when the strongest visible enemy within
//!    [`OUTCLASSED_RADIUS`] is at least [`OUTCLASSED_EDGE`] stronger than
//!    our strongest candidate, a ring post needs a death chance under
//!    [`OUTCLASSED_RING_DEATH_LIMIT`]; otherwise under [`RING_DEATH_LIMIT`].
//!    A soldier that dies to one blow blocks little. The exception is a full
//!    ring: when enough ring soldiers can reach the threatened tiles to fill
//!    them all, none is refused for its odds, because a full ring stops a
//!    capture this turn (each blocker absorbs a blow, and a killer that
//!    advances has spent its attack). The live Rome census motivates this:
//!    Puteoli fell from full health in one enemy turn to two Cuirassiers
//!    while eight Heavy Chariots stood within eight tiles.
//! 4. **The positions plan leaves the posts alone.** The soldiers this
//!    turn's posts may take are read before the battle planner
//!    (`preview_hold_members`) and left out of its positions plan.
//! 5. Its journal line says whether the city can fall, whether we are
//!    outclassed, and whether it is quiet.
//! 6. An unwalled city exposed to a nearby ship can keep its own garrison
//!    even when it has no land defence plan. This includes cities founded
//!    later in the same turn. No other soldiers are drawn into the defence.

use super::city_centre::CENTRE_THREAT_REACH;
use super::fight_model::host_enemy::{strike_probability, HostClass, Owner, StrikeFeatures};
use super::objective_board::ObjectiveKey;
use super::*;
use crate::game::expected_damage;
use crate::shared_sort::SharedSort;

/// Our land soldiers this close to a held city join its posts (its Defend
/// and Relieve task force members join from anywhere).
pub(crate) const HOLD_RADIUS: i32 = 3;
/// Visible enemy soldiers this close to a held city shape its ring.
pub(crate) const HOLD_ENEMY_RADIUS: i32 = 6;
/// Version two: the ring is not posted where the post's death chance before
/// our next turn (`dice::death_chance`) reaches this.
pub(crate) const RING_DEATH_LIMIT: f64 = 0.5;
/// Version two: the same limit when the defenders are outclassed.
pub(crate) const OUTCLASSED_RING_DEATH_LIMIT: f64 = 0.15;
/// Version two: the defenders are outclassed when the strongest visible
/// enemy within [`OUTCLASSED_RADIUS`] of the city is at least this much
/// stronger than our strongest candidate.
pub(crate) const OUTCLASSED_EDGE: f64 = 15.0;
pub(crate) const OUTCLASSED_RADIUS: i32 = 4;
/// Version two: a city is about to fall when the visible capturers' blows
/// that can land on it over this many enemy turns meet its health and walls.
pub(crate) const CAPTURE_TURNS: f64 = 2.0;
/// Version two: minimum hit points for a melee blocker stepped onto a ring-1
/// capture-approach tile ahead of an imminent wall breach.
pub(crate) const BREACH_BLOCKER_MIN_HP: i32 = 50;
/// Version two: damaged outer wall HP ceiling below which walls forecast to
/// drop within two enemy turns trigger preemptive breach ring-blocking.
const BREACH_WALL_HP_CEILING: i32 = 55;
/// Version two: static thin-wall HP and ratio thresholds aligned with
/// `battle_planner::wall_breach_imminent`.
const BREACH_STATIC_WALL_HP: i32 = 40;
const BREACH_STATIC_WALL_RATIO_DEN: i32 = 3;

/// What a post is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum HoldRole {
    Centre,
    Ring,
    Shooter,
    March,
}

/// One unit's post this turn.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct HoldPost {
    pub city: u32,
    pub at: Pos,
    pub role: HoldRole,
}

/// This turn's posts, drawn once before the unit loop.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct HoldPlan {
    pub turn: u32,
    pub posts: BTreeMap<u32, HoldPost>,
    /// The held cities, nearest threat first.
    pub cities: Vec<u32>,
    /// Version two: held cities no capturer can reach next turn, where a
    /// posted soldier may leave its post to kill a raider it survives.
    pub quiet: BTreeSet<u32>,
}

impl HoldPlan {
    pub(crate) fn holds(&self, cid: u32) -> bool {
        self.cities.contains(&cid)
    }
}

fn is_shooter(g: &Game, uid: u32) -> bool {
    g.units
        .get(&uid)
        .is_some_and(|unit| g.rules.units[unit.kind].has_ranged_attack())
}

/// A ring soldier: melee-capable without a ranged attack; melee and
/// anti-cavalry before cavalry.
fn ring_rank(g: &Game, uid: u32) -> Option<u8> {
    let unit = g.units.get(&uid)?;
    let spec = &g.rules.units[unit.kind];
    if !spec.is_melee_capable() || spec.has_ranged_attack() {
        return None;
    }
    Some(match spec.promotion_class.as_str() {
        "melee" | "anti_cavalry" => 0,
        _ => 1,
    })
}

/// A tile one of our soldiers may be posted on: passable land, no enemy on
/// it, and none of our soldiers but `uid`.
fn open_for(g: &Game, pid: usize, uid: u32, pos: Pos) -> bool {
    g.map
        .get(pos)
        .is_some_and(|tile| g.rules.is_passable(tile) && !g.rules.is_water(tile))
        && g.unit_ids_at(pos).iter().all(|id| {
            let other = &g.units[id];
            *id == uid || (other.owner == pid && g.rules.units[other.kind].class != "military")
        })
}

fn can_reach(g: &Game, uid: u32, pos: Pos) -> bool {
    g.units.get(&uid).is_some_and(|unit| unit.pos == pos) || g.reachable(uid).contains(&pos)
}

/// How a blow from a post ranks: killing an enemy beside the city,
/// killing or striking a siege engine threatening standing walls, killing any
/// enemy in range, enemies beside the city, damage, then the tile.
type BlowKey = (bool, bool, bool, bool, bool, i64, std::cmp::Reverse<Pos>);

/// Effective combat strength of `unit` defending on `tile`: drops current
/// fortification when stepping off `unit.pos` and adds `tile`'s terrain
/// defence modifier.
fn defence_at_tile(g: &Game, unit: &crate::game::Unit, tile: Pos, unfortified: bool) -> f64 {
    let mut defence = g.unit_strength(unit, true);
    if unfortified || tile != unit.pos {
        defence -= 3.0 * unit.fortify_turns.clamp(0, 2) as f64;
    }
    defence + g.tile_defense_bonus(tile)
}

/// River-crossing defence bonus (+5) when a melee `threat` can only strike
/// `tile` across a river edge.
fn river_defence_against(g: &Game, threat: &Threat, tile: Pos) -> f64 {
    if !threat.melee {
        return 0.0;
    }
    if g.wdist(threat.pos, tile) == 1 {
        return if g.map.has_river_edge(threat.pos, tile) {
            super::napoleon_maxims::RIVER_CROSSING_DEFENCE
        } else {
            0.0
        };
    }
    let mut has_adjacent_reach = false;
    for reached in &threat.reach {
        if g.wdist(*reached, tile) == 1 {
            has_adjacent_reach = true;
            if !g.map.has_river_edge(*reached, tile) {
                return 0.0;
            }
        }
    }
    if has_adjacent_reach {
        super::napoleon_maxims::RIVER_CROSSING_DEFENCE
    } else {
        0.0
    }
}

/// Whether `at` borders at least one water tile and can therefore be attacked
/// directly by naval melee ships or besieged from the sea.
fn city_is_coastal(g: &Game, at: Pos) -> bool {
    g.nbrs(at)
        .into_iter()
        .any(|tile| g.map.get(tile).is_some_and(|t| g.rules.is_water(t)))
}

/// A visible enemy soldier near a held city, and its reach next turn.
struct Threat {
    uid: u32,
    pos: Pos,
    melee: bool,
    sea: bool,
    strength: f64,
    reach: BTreeSet<Pos>,
    /// What the fitted host's strike decision reads about the unit.
    hp: i32,
    class: HostClass,
    owner: Owner,
    home: bool,
    /// Version two: a civilization that can take the city (a major or a
    /// city-state), not barbarians or the Free Cities.
    capturer: bool,
    /// Its blow: melee strength, or its ranged attack for a shooter.
    attack: f64,
    /// Its strike range: 1 for melee.
    range: i32,
}

impl AdvancedAi {
    /// The held cities' posts, read by the unit step. Empty with the gene off.
    pub(super) fn defend_hold_holds(&self, cid: u32) -> bool {
        self.defend_hold_on() && self.defend_hold_plan.holds(cid)
    }

    /// Either version of the family plays (version two carries version
    /// one's reads).
    pub(super) fn defend_hold_on(&self) -> bool {
        self.defend_force_holds_the_city_2
    }

    /// Visible enemy soldiers at war within [`HOLD_ENEMY_RADIUS`] of `at`.
    /// `all_reach` (version two) reads every one's reach, not only melee's.
    /// Coastal cities also track naval threats so garrisoning and city-fall
    /// checks see warships that can bombard or capture over water.
    fn hold_threats(&self, g: &Game, pid: usize, at: Pos, all_reach: bool) -> Vec<Threat> {
        let coastal = city_is_coastal(g, at);
        let mut out = Vec::new();
        for tile in g.wdisk(at, HOLD_ENEMY_RADIUS) {
            for id in g.unit_ids_at(tile) {
                let Some(enemy) = g.units.get(id) else {
                    continue;
                };
                let spec = &g.rules.units[enemy.kind];
                let sea = spec.domain.as_deref() == Some("sea");
                if enemy.owner == pid
                    || enemy.hp <= 0
                    || spec.class != "military"
                    || spec.domain.as_deref() == Some("air")
                    || (sea && !coastal)
                    || !g.is_at_war(pid, enemy.owner)
                    || !self.battlefront_unit_visible(g, pid, *id)
                {
                    continue;
                }
                let melee = spec.is_melee_capable() && !spec.has_ranged_attack();
                out.push(Threat {
                    uid: *id,
                    pos: enemy.pos,
                    melee,
                    sea,
                    strength: g.unit_strength(enemy, false),
                    hp: enemy.hp,
                    class: match spec.promotion_class.as_str() {
                        "light_cavalry" | "heavy_cavalry" => HostClass::Cavalry,
                        _ if spec.siege => HostClass::Siege,
                        _ if spec.has_ranged_attack() => HostClass::Ranged,
                        _ => HostClass::Melee,
                    },
                    owner: {
                        // The Free Cities count as a city-state.
                        let player = &g.players[enemy.owner];
                        if player.is_minor || player.is_free_city {
                            Owner::CityState
                        } else if player.is_barbarian {
                            Owner::Barbarian
                        } else {
                            Owner::Major
                        }
                    },
                    home: std::iter::once(enemy.pos)
                        .chain(g.nbrs(enemy.pos))
                        .any(|tile| {
                            g.city_at(tile)
                                .is_some_and(|cid| g.cities[&cid].owner == enemy.owner)
                        }),
                    reach: if melee || all_reach {
                        g.threat_reach(*id).into_iter().collect()
                    } else {
                        BTreeSet::new()
                    },
                    capturer: {
                        let player = &g.players[enemy.owner];
                        !player.is_barbarian && !player.is_free_city
                    },
                    attack: if spec.has_ranged_attack() {
                        spec.ranged_attack_strength().max(spec.bombard_strength)
                    } else {
                        g.unit_strength(enemy, false)
                    },
                    range: if spec.has_ranged_attack() {
                        g.unit_attack_range(*id).max(1)
                    } else {
                        1
                    },
                });
            }
        }
        out.sort_by_key_shared(|threat| threat.uid);
        out
    }

    /// What a post at `tile` is expected to cost `uid` in health this coming
    /// enemy turn: each enemy melee that reaches it, at the fitted host's
    /// odds, times its expected blow.
    fn hold_post_cost(g: &Game, uid: u32, tile: Pos, threats: &[Threat]) -> f64 {
        let Some(unit) = g.units.get(&uid) else {
            return f64::INFINITY;
        };
        let base_defence = defence_at_tile(g, unit, tile, false);
        threats
            .iter()
            .filter(|threat| threat.melee && !threat.sea)
            .filter_map(|threat| {
                let still = g.wdist(threat.pos, tile) <= 1;
                if !still
                    && !threat
                        .reach
                        .iter()
                        .any(|reached| g.wdist(*reached, tile) <= 1)
                {
                    return None;
                }
                let defence = base_defence + river_defence_against(g, threat, tile);
                let held = crate::game::effective_strength(defence, unit.hp);
                let edge = crate::game::effective_strength(threat.strength, threat.hp) - held;
                let odds = f64::from(strike_probability(&StrikeFeatures {
                    class: threat.class,
                    owner: threat.owner,
                    hp: threat.hp.clamp(0, 100) as i16,
                    home: threat.home,
                    edge: edge as f32,
                    targets: 1,
                    still,
                }));
                Some(odds * expected_damage(threat.strength, defence))
            })
            .sum()
    }

    /// A land soldier this turn's other claims leave to the hold.
    /// Experiment only (`rule-early`): before the battle is planned, the
    /// soldier that makes a threatened city strongest goes into it, or stays,
    /// when that is worth five points. Returns the soldiers to leave there.
    pub(super) fn strongest_soldier_goes_in(&mut self, g: &mut Game, pid: usize) -> Vec<u32> {
        let mut keepers = Vec::new();
        let mild = crate::game::experiment_gift() == "rule-mild";
        if !(mild || crate::game::experiment_gift() == "rule-early")
            || !self.defend_force_holds_the_city_2
        {
            return keepers;
        }
        let none = BTreeSet::new();
        let floor = g.players[pid]
            .counters
            .get("strongest_unit_built")
            .map_or(10.0, |best| (*best as f64 - 10.0).max(10.0));
        for cid in g.player_city_ids(pid) {
            let at = g.cities[&cid].pos;
            if !self.capturer_within(g, pid, at, CENTRE_THREAT_REACH) {
                continue;
            }
            let worth = |g: &Game, uid: u32| {
                let unit = &g.units[&uid];
                crate::game::effective_strength(g.rules.units[unit.kind].strength, unit.hp)
                    .max(floor)
            };
            let occupant = g
                .unit_ids_at(at)
                .iter()
                .copied()
                .find(|id| Self::centre_soldier(g, pid, *id));
            if occupant.is_some_and(|id| self.step_out_guard(g, id)) {
                continue;
            }
            // The mild version never takes a shooter out of the city.
            if mild && occupant.is_some_and(|id| is_shooter(g, id)) {
                continue;
            }
            let mut near: Vec<u32> = g
                .player_unit_ids(pid)
                .into_iter()
                .filter(|uid| !keepers.contains(uid))
                .filter(|uid| g.wdist(g.units[uid].pos, at) <= 2)
                .filter(|uid| self.hold_candidate(g, pid, *uid, &none))
                .filter(|uid| !Self::guards_a_civilian(g, pid, *uid))
                .collect();
            near.sort_by(|a, b| worth(g, *b).total_cmp(&worth(g, *a)).then(a.cmp(b)));
            let now = occupant.map_or(floor, |id| worth(g, id));
            // The strongest stands there already: it stays while the next one
            // would leave the city five points weaker.
            if let Some(holder) = occupant {
                let next = near
                    .iter()
                    .copied()
                    .filter(|uid| *uid != holder && is_shooter(g, *uid))
                    .map(|uid| worth(g, uid))
                    .fold(floor, f64::max);
                if !is_shooter(g, holder) && near.first() == Some(&holder) && now >= next + 5.0 {
                    keepers.push(holder);
                    continue;
                }
            }
            for uid in near {
                if Some(uid) == occupant || worth(g, uid) < now + 5.0 {
                    continue;
                }
                let kind = g.units[&uid].kind.to_string();
                let gain = worth(g, uid) - now;
                let was = occupant.map(|id| g.units[&id].kind.to_string());
                let went = match occupant {
                    None => {
                        can_reach(g, uid, at)
                            && g.apply(pid, &Action::MoveTo { unit: uid, to: at }).is_ok()
                    }
                    Some(other) => {
                        if g.wdist(g.units[&uid].pos, at) > 1 {
                            let reach = g.reachable(uid);
                            let step = g.nbrs(at).into_iter().find(|tile| {
                                reach.contains(tile) && g.unit_ids_at(*tile).is_empty()
                            });
                            if let Some(to) = step {
                                let _ = g.apply(pid, &Action::MoveTo { unit: uid, to });
                            }
                        }
                        g.wdist(g.units[&uid].pos, at) == 1
                            && g.apply(pid, &Action::Swap { unit: uid, other }).is_ok()
                    }
                };
                if went && g.units.get(&uid).is_some_and(|unit| unit.pos == at) {
                    eprintln!("INSIDE t{} {kind} +{gain:.0} for {was:?}", g.turn);
                    keepers.push(uid);
                    self.force_groups_dirty = true;
                    break;
                }
            }
        }
        keepers
    }

    fn hold_candidate(&self, g: &Game, pid: usize, uid: u32, claimed: &BTreeSet<u32>) -> bool {
        Self::centre_soldier(g, pid, uid)
            && !claimed.contains(&uid)
            && !self.battle_planner_claims(uid)
            && !self.builder_guard_reserved(uid)
            && !self.guard_is_bound_to_any_settler(uid)
            && !self.guard_is_reserved_for_civilian(uid)
            && !self.unit_is_reserved(uid)
            && !self.active_siege_member(g, pid, uid)
            && !self.staging_siege_member(g, pid, uid)
    }

    /// Draw and walk this turn's posts: see the module. `claimed` holds the
    /// units this turn's other passes took. Nothing with the gene off.
    pub(super) fn hold_the_cities(&mut self, g: &mut Game, pid: usize, claimed: &BTreeSet<u32>) {
        self.defend_hold_plan = HoldPlan::default();
        if !self.defend_hold_on() {
            return;
        }
        self.defend_hold_plan.turn = g.turn;
        if self.defend_force_holds_the_city_2 {
            self.hold_the_cities_v2(g, pid, claimed);
            return;
        }
        let board_rows: BTreeSet<u32> = if self.objective_board {
            self.objective_board_state
                .rows
                .iter()
                .filter_map(|row| match row.key {
                    ObjectiveKey::Defend(cid) => Some(cid),
                    _ => None,
                })
                .collect()
        } else {
            BTreeSet::new()
        };
        let mut cities: Vec<(i32, u32, Pos)> = g
            .player_city_ids(pid)
            .into_iter()
            .filter_map(|cid| {
                let at = g.cities[&cid].pos;
                if !board_rows.contains(&cid) && !self.centre_threatened(g, pid, at) {
                    return None;
                }
                let nearest = g
                    .wdisk(at, HOLD_ENEMY_RADIUS)
                    .into_iter()
                    .filter(|tile| {
                        g.unit_ids_at(*tile).iter().any(|id| {
                            let enemy = &g.units[id];
                            enemy.owner != pid
                                && g.rules.units[enemy.kind].class == "military"
                                && g.is_at_war(pid, enemy.owner)
                                && self.battlefront_unit_visible(g, pid, *id)
                        })
                    })
                    .map(|tile| g.wdist(tile, at))
                    .min()
                    .unwrap_or(HOLD_ENEMY_RADIUS + 1);
                Some((nearest, cid, at))
            })
            .collect();
        cities.sort();
        let mut taken: BTreeSet<u32> = BTreeSet::new();
        for (_, cid, at) in cities {
            self.defend_hold_plan.cities.push(cid);
            self.hold_one_city(g, pid, cid, at, claimed, &mut taken);
        }
    }

    /// The centre post (step 1 of the module), pushed onto `posts`: a
    /// shooter keeps it, a melee occupant swaps with an adjacent shooter, an
    /// empty centre takes the nearest shooter in reach, else the strongest
    /// melee.
    fn hold_the_centre(
        g: &mut Game,
        pid: usize,
        cid: u32,
        at: Pos,
        candidates: &[u32],
        posts: &mut Vec<(u32, HoldPost)>,
    ) {
        let post = |at_tile: Pos, role: HoldRole| HoldPost {
            city: cid,
            at: at_tile,
            role,
        };
        let occupant = g.unit_ids_at(at).iter().copied().find(|id| {
            let unit = &g.units[id];
            let spec = &g.rules.units[unit.kind];
            unit.owner == pid
                && spec.class == "military"
                && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
        });
        let occupant_ours = occupant.filter(|id| candidates.contains(id));
        // Experiment only: the soldier that makes the city strongest goes in,
        // when that is worth five points over whoever holds it now.
        if crate::game::experiment_gift() == "rule-inside" {
            let floor = g.players[pid]
                .counters
                .get("strongest_unit_built")
                .map_or(10.0, |best| (*best as f64 - 10.0).max(10.0));
            let worth = |uid: u32| {
                let unit = &g.units[&uid];
                crate::game::effective_strength(g.rules.units[unit.kind].strength, unit.hp)
                    .max(floor)
            };
            let now = occupant.map_or(floor, worth);
            let best = candidates
                .iter()
                .copied()
                .filter(|uid| Some(*uid) != occupant && worth(*uid) >= now + 5.0)
                .filter(|uid| match occupant {
                    Some(_) => occupant_ours.is_some() && g.wdist(g.units[uid].pos, at) == 1,
                    None => can_reach(g, *uid, at),
                })
                .max_by(|a, b| worth(*a).total_cmp(&worth(*b)).then(b.cmp(a)));
            if let Some(best) = best {
                let (kind, gain) = (g.units[&best].kind.to_string(), worth(best) - now);
                let was = occupant.map(|id| g.units[&id].kind.to_string());
                let order = match occupant_ours {
                    Some(other) => Action::Swap { unit: best, other },
                    None => Action::MoveTo { unit: best, to: at },
                };
                if g.apply(pid, &order).is_ok()
                    && g.units.get(&best).is_some_and(|unit| unit.pos == at)
                {
                    eprintln!("INSIDE t{} {kind} +{gain:.0} for {was:?}", g.turn);
                    posts.push((best, post(at, HoldRole::Centre)));
                    return;
                }
            } else if occupant_ours.is_some() && now >= floor + 5.0 {
                // The strongest already stands there: no shooter takes its place.
                posts.push((occupant_ours.unwrap(), post(at, HoldRole::Centre)));
                return;
            }
        }
        match occupant {
            Some(holder) if is_shooter(g, holder) => {
                if occupant_ours.is_some() {
                    posts.push((holder, post(at, HoldRole::Centre)));
                }
            }
            _ => {
                let shooter = candidates
                    .iter()
                    .copied()
                    .filter(|uid| Some(*uid) != occupant && is_shooter(g, *uid))
                    .filter(|uid| {
                        let pos = g.units[uid].pos;
                        match occupant {
                            Some(_) => occupant_ours.is_some() && g.wdist(pos, at) == 1,
                            None => can_reach(g, *uid, at),
                        }
                    })
                    .min_by_key(|uid| {
                        let unit = &g.units[uid];
                        (
                            g.wdist(unit.pos, at),
                            g.rules.units[unit.kind].siege,
                            std::cmp::Reverse((g.unit_strength(unit, true) * 100.0) as i64),
                            *uid,
                        )
                    });
                let mut filled = false;
                if let Some(shooter) = shooter {
                    let from = g.units[&shooter].pos;
                    match occupant_ours {
                        Some(melee) => {
                            if g.apply(
                                pid,
                                &Action::Swap {
                                    unit: shooter,
                                    other: melee,
                                },
                            )
                            .is_ok()
                                && g.units.get(&shooter).is_some_and(|unit| unit.pos == at)
                            {
                                posts.push((shooter, post(at, HoldRole::Centre)));
                                posts.push((melee, post(from, HoldRole::Ring)));
                                filled = true;
                            }
                        }
                        None => {
                            if from == at
                                || (g
                                    .apply(
                                        pid,
                                        &Action::MoveTo {
                                            unit: shooter,
                                            to: at,
                                        },
                                    )
                                    .is_ok()
                                    && g.units.get(&shooter).is_some_and(|unit| unit.pos == at))
                            {
                                posts.push((shooter, post(at, HoldRole::Centre)));
                                filled = true;
                            }
                        }
                    }
                }
                if !filled {
                    if let Some(holder) = occupant_ours {
                        posts.push((holder, post(at, HoldRole::Centre)));
                    } else if occupant.is_none() {
                        let melee = candidates
                            .iter()
                            .copied()
                            .filter(|uid| ring_rank(g, *uid).is_some() && can_reach(g, *uid, at))
                            .max_by_key(|uid| {
                                let unit = &g.units[uid];
                                (
                                    (crate::game::effective_strength(
                                        g.unit_strength(unit, true),
                                        unit.hp,
                                    ) * 100.0) as i64,
                                    std::cmp::Reverse(*uid),
                                )
                            });
                        if let Some(melee) = melee {
                            let arrived = g.units[&melee].pos == at
                                || (g
                                    .apply(
                                        pid,
                                        &Action::MoveTo {
                                            unit: melee,
                                            to: at,
                                        },
                                    )
                                    .is_ok()
                                    && g.units.get(&melee).is_some_and(|unit| unit.pos == at));
                            if arrived {
                                posts.push((melee, post(at, HoldRole::Centre)));
                            }
                        }
                    }
                }
            }
        }
    }

    fn hold_one_city(
        &mut self,
        g: &mut Game,
        pid: usize,
        cid: u32,
        at: Pos,
        claimed: &BTreeSet<u32>,
        taken: &mut BTreeSet<u32>,
    ) {
        let threats = self.hold_threats(g, pid, at, false);
        let members: BTreeSet<u32> = self
            .objective_board_state
            .forces
            .iter()
            .filter(|force| {
                force.domain == ForceDomain::Land
                    && matches!(
                        force.objective_key,
                        ObjectiveKey::Defend(id) | ObjectiveKey::Relieve(id) if id == cid
                    )
            })
            .flat_map(|force| force.units.iter().copied())
            .collect();
        let mut candidates: Vec<u32> = g
            .player_unit_ids(pid)
            .into_iter()
            .filter(|uid| !taken.contains(uid))
            .filter(|uid| {
                members.contains(uid)
                    || g.units
                        .get(uid)
                        .is_some_and(|unit| g.wdist(unit.pos, at) <= HOLD_RADIUS)
            })
            .filter(|uid| self.hold_candidate(g, pid, *uid, claimed))
            .collect();
        candidates.sort_unstable();
        let mut posts: Vec<(u32, HoldPost)> = Vec::new();
        let post = |at_tile: Pos, role: HoldRole| HoldPost {
            city: cid,
            at: at_tile,
            role,
        };

        // 1. The centre.
        Self::hold_the_centre(g, pid, cid, at, &candidates, &mut posts);
        let mut posted: BTreeSet<u32> = posts.iter().map(|(uid, _)| *uid).collect();

        // 2. The ring tiles the enemy melee can take the city from.
        let mut ring: Vec<(i32, Pos)> = g
            .nbrs(at)
            .into_iter()
            .filter(|tile| {
                g.map
                    .get(*tile)
                    .is_some_and(|t| g.rules.is_passable(t) && !g.rules.is_water(t))
                    && !g
                        .unit_ids_at(*tile)
                        .iter()
                        .any(|id| g.units[id].owner != pid)
            })
            .filter_map(|tile| {
                let nearest = threats
                    .iter()
                    .filter(|threat| {
                        threat.melee
                            && (g.wdist(threat.pos, tile) <= 1 || threat.reach.contains(&tile))
                    })
                    .map(|threat| g.wdist(threat.pos, tile))
                    .min()?;
                Some((nearest, tile))
            })
            .collect();
        ring.sort();
        let threatened = ring.len();
        let mut blocked = 0usize;
        for (_, tile) in ring {
            // Already held by a soldier of ours: a candidate keeps it as its
            // post; anyone else blocks it anyway.
            if let Some(holder) = g.unit_ids_at(tile).iter().copied().find(|id| {
                let unit = &g.units[id];
                unit.owner == pid && g.rules.units[unit.kind].class == "military"
            }) {
                blocked += 1;
                if candidates.contains(&holder) && !posted.contains(&holder) {
                    posted.insert(holder);
                    posts.push((holder, post(tile, HoldRole::Ring)));
                }
                continue;
            }
            let pick = candidates
                .iter()
                .copied()
                .filter(|uid| !posted.contains(uid))
                .filter_map(|uid| ring_rank(g, uid).map(|rank| (uid, rank)))
                .filter(|(uid, _)| {
                    f64::from(g.units[uid].hp) > Self::hold_post_cost(g, *uid, tile, &threats)
                })
                .filter(|(uid, _)| open_for(g, pid, *uid, tile) && can_reach(g, *uid, tile))
                .min_by_key(|(uid, rank)| {
                    let unit = &g.units[uid];
                    (
                        *rank,
                        std::cmp::Reverse(
                            (crate::game::effective_strength(g.unit_strength(unit, true), unit.hp)
                                * 100.0) as i64,
                        ),
                        g.wdist(unit.pos, tile),
                        *uid,
                    )
                })
                .map(|(uid, _)| uid);
            let Some(pick) = pick else {
                continue;
            };
            let arrived = g.units[&pick].pos == tile
                || (g
                    .apply(
                        pid,
                        &Action::MoveTo {
                            unit: pick,
                            to: tile,
                        },
                    )
                    .is_ok()
                    && g.units.get(&pick).is_some_and(|unit| unit.pos == tile));
            if arrived {
                blocked += 1;
                posted.insert(pick);
                posts.push((pick, post(tile, HoldRole::Ring)));
            }
        }

        // 3. Shooters, and 4. everyone else, on the cheapest free tile within
        //    two of the centre.
        let rest: Vec<u32> = candidates
            .iter()
            .copied()
            .filter(|uid| !posted.contains(uid))
            .collect();
        for uid in rest {
            let shooter = is_shooter(g, uid);
            let role = if shooter {
                HoldRole::Shooter
            } else {
                HoldRole::March
            };
            let here = g.units[&uid].pos;
            let reach: BTreeSet<Pos> = g.reachable(uid).into_iter().collect();
            let melee_reach = |tile: Pos| {
                threats.iter().any(|threat| {
                    threat.melee
                        && !threat.sea
                        && (g.wdist(threat.pos, tile) <= 1
                            || threat
                                .reach
                                .iter()
                                .any(|reached| g.wdist(*reached, tile) <= 1))
                })
            };
            let range = if shooter {
                g.unit_attack_range(uid).max(1)
            } else {
                1
            };
            // A shooter's tile covers the approach: an enemy soldier within a
            // step of its range.
            let covers = |tile: Pos| {
                !shooter
                    || threats
                        .iter()
                        .any(|threat| g.wdist(threat.pos, tile) <= range + 1)
            };
            let best = g
                .wdisk(at, 2)
                .into_iter()
                .filter(|tile| *tile != at && open_for(g, pid, uid, *tile))
                .filter(|tile| *tile == here || reach.contains(tile))
                .min_by(|a, b| {
                    let key = |tile: &Pos| {
                        (
                            melee_reach(*tile),
                            !covers(*tile),
                            Self::hold_post_cost(g, uid, *tile, &threats),
                            g.wdist(*tile, at),
                            g.wdist(*tile, here),
                            *tile,
                        )
                    };
                    let (ka, kb) = (key(a), key(b));
                    ka.0.cmp(&kb.0)
                        .then(ka.1.cmp(&kb.1))
                        .then(ka.2.total_cmp(&kb.2))
                        .then(ka.3.cmp(&kb.3))
                        .then(ka.4.cmp(&kb.4))
                        .then(ka.5.cmp(&kb.5))
                });
            match best {
                Some(tile) => {
                    if tile != here {
                        let _ = g.apply(
                            pid,
                            &Action::MoveTo {
                                unit: uid,
                                to: tile,
                            },
                        );
                    }
                    let now = g.units.get(&uid).map(|unit| unit.pos).unwrap_or(here);
                    posts.push((uid, post(now, role)));
                }
                None => {
                    // Out of reach of every tile near the city this turn.
                    self.hold_march(g, pid, uid, at);
                    let now = g.units.get(&uid).map(|unit| unit.pos).unwrap_or(here);
                    posts.push((uid, post(now, HoldRole::March)));
                }
            }
            posted.insert(uid);
        }
        if !posts.is_empty() {
            self.force_groups_dirty = true;
        }
        if self.journal().wants(crate::reasoning::Level::Decision) {
            let name = g.cities[&cid].name.clone();
            let of = |role: HoldRole| -> Vec<String> {
                posts
                    .iter()
                    .filter(|(_, p)| p.role == role)
                    .filter_map(|(uid, p)| {
                        g.units
                            .get(uid)
                            .map(|unit| format!("{} {:?}", plain(unit.kind.as_str()), p.at))
                    })
                    .collect()
            };
            let centre = of(HoldRole::Centre);
            let ring_posts = of(HoldRole::Ring);
            let shooters = of(HoldRole::Shooter);
            let marching = of(HoldRole::March);
            think!(self.journal(), Military, Decision,
                "Hold at {}: centre {}, ring {} of {} threatened tile(s) blocked",
                name,
                if centre.is_empty() { "nobody".to_string() } else { centre.join(", ") },
                blocked,
                threatened;
                "defend-force-holds-the-city: ring [{}]; shooters [{}]; marching [{}]; {} visible enemy soldier(s) within {}",
                ring_posts.join(", "),
                shooters.join(", "),
                marching.join(", "),
                threats.len(),
                HOLD_ENEMY_RADIUS);
        }
        for (uid, p) in posts {
            taken.insert(uid);
            self.defend_hold_plan.posts.insert(uid, p);
        }
    }

    /// The land plan was drawn before the settlers moved. In live Deity
    /// 20261215T205415Z Korea founded Gongju next to a Quadrireme on turn
    /// 53 and immediately sent its Heavy Chariot away. The city took 46
    /// damage that turn and was gone by 56. Check the centre again when
    /// its occupant acts, and use the normal rules for firing and refilling
    /// the centre. A lone ship never calls a ring of land reinforcements.
    fn coastal_garrison_post(&self, g: &Game, pid: usize, uid: u32) -> Option<HoldPost> {
        if !self.defend_force_holds_the_city_2 {
            return None;
        }
        let at = g.units.get(&uid)?.pos;
        let cid = g.city_at(at)?;
        let city = &g.cities[&cid];
        if city.owner != pid
            || city.wall_hp > 0
            || !Self::centre_soldier(g, pid, uid)
            // Settler bindings can outlive the Settler until turn cleanup.
            // Leave a living civilian's escort alone.
            || self.builder_guard_reserved(uid)
            || self.settler_guards.iter().chain(&self.settler_sea_guards)
                .any(|(settler, guard)| *guard == uid && g.units.contains_key(settler))
            || self.unit_is_reserved(uid)
        {
            return None;
        }
        let threatened = g.wdisk(at, CENTRE_THREAT_REACH).into_iter().any(|tile| {
            // A fresh city has no damage to reveal a threat. Keep it only
            // under immediate fire. A damaged city also watches the approach.
            g.unit_ids_at(tile).iter().any(|id| {
                let Some(enemy) = g.units.get(id) else {
                    return false;
                };
                if enemy.owner == pid || enemy.hp <= 0 {
                    return false;
                }
                let spec = &g.rules.units[enemy.kind];
                spec.domain.as_deref() == Some("sea")
                    && spec.class == "military"
                    && g.is_at_war(pid, enemy.owner)
                    && (city.hp < CITY_MAX_HP
                        || g.wdist(at, tile) <= g.unit_attack_range(*id).max(1))
                    && self.battlefront_unit_visible(g, pid, *id)
                    && (g.attack_reach(*id).binary_search(&at).is_ok()
                        // A galley that can close up to a badly damaged
                        // centre is reason to stay even when the garrison's
                        // zone of control stops its last step. Mbamba was
                        // at 41 HP in 20261215T102448Z and gone next turn.
                        || (city.hp <= CITY_MAX_HP / 2
                            && spec.is_melee_capable()
                            && g.threat_reach_arc(*id).iter().any(|p| {
                                g.wdist(*p, at) == 1 && g.rules.is_water(&g.map.tiles[p])
                            })))
            })
        });
        threatened.then_some(HoldPost {
            city: cid,
            at,
            role: HoldRole::Centre,
        })
    }

    /// A posted unit's step: walk on to its post if it is not there, strike
    /// from it (see the module), fortify. `None` with the gene off, or for a
    /// unit with no post this turn.
    pub(super) fn defend_hold_step(&mut self, g: &mut Game, pid: usize, uid: u32) -> Option<bool> {
        if !self.defend_hold_on() || self.defend_hold_plan.turn != g.turn {
            return None;
        }
        let post = self.defend_hold_plan.posts.get(&uid).cloned().or_else(|| {
            let post = self.coastal_garrison_post(g, pid, uid)?;
            think!(self.journal(), Military, Decision,
                "The garrison holds {}", g.cities[&post.city].name;
                "defend-force-holds-the-city-2 sees a ship threatening the exposed City Center";
                post.at);
            Some(post)
        })?;
        let unit = g.units.get(&uid)?;
        let centre = g
            .cities
            .get(&post.city)
            .filter(|city| city.owner == pid)?
            .pos;
        // A unit standing in the centre holds it, whatever it was posted as
        // (a refill moved it in).
        let role = if unit.pos == centre {
            HoldRole::Centre
        } else {
            post.role
        };
        // Walk on to the post, but never back to it after a blow carried the
        // unit forward.
        if role != HoldRole::Centre
            && unit.pos != post.at
            && unit.moves_left > 0.0
            && unit.attacks_left > 0
        {
            let _ = g.apply(
                pid,
                &Action::MoveTo {
                    unit: uid,
                    to: post.at,
                },
            );
        }
        if let Some(acted) = self.hold_blow(g, pid, uid, role, &post, centre) {
            return Some(acted);
        }
        // Version two: with no capturer able to reach the city next turn, a
        // soldier off the centre may leave its post for a raider it kills
        // and survives.
        if self.defend_force_holds_the_city_2
            && role != HoldRole::Centre
            && self.defend_hold_plan.quiet.contains(&post.city)
            && self.hold_raider_kill(g, pid, uid)
        {
            return Some(true);
        }
        if g.units.contains_key(&uid) {
            self.base.fortify_or_stop(g, pid, uid);
        }
        Some(false)
    }

    /// Walk a soldier that cannot reach the city this turn towards it, as far
    /// as this turn's movement goes, until it stands within two tiles.
    ///
    /// ⚠ `Action::MoveTo` takes only a tile the unit can finish on this turn
    /// (`Game::path_to`). Until 2026-12-22 the march asked it for a tile beside
    /// the city, was refused, and the hold then fortified the soldier where it
    /// stood, every turn. In 40 live games replayed to turn 75, 24 had such
    /// soldiers: 1,109 soldier-turns.
    fn hold_march(&self, g: &mut Game, pid: usize, uid: u32, at: Pos) {
        // No unit has this many moves; the bound only stops a loop.
        for _ in 0..8 {
            let walking = g
                .units
                .get(&uid)
                .is_some_and(|unit| unit.moves_left > 0.0 && g.wdist(unit.pos, at) > 2);
            if !walking || !self.base.step_toward_range(g, pid, uid, at, 2) {
                return;
            }
        }
    }

    /// One blow from the post, if the doctrine allows one; `Some(true)` when
    /// it landed.
    fn hold_blow(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        role: HoldRole,
        post: &HoldPost,
        centre: Pos,
    ) -> Option<bool> {
        let unit = g.units.get(&uid)?;
        if unit.attacks_left <= 0 || unit.moves_left <= 0.0 {
            return None;
        }
        let spec = &g.rules.units[unit.kind];
        let here = unit.pos;
        let hp = f64::from(unit.hp);
        let roll = crate::ai::COMBAT_ROLL_MAX;
        let enemy_on = |tile: Pos| -> Option<u32> {
            g.unit_ids_at(tile)
                .iter()
                .copied()
                .filter(|id| {
                    let enemy = &g.units[id];
                    let espec = &g.rules.units[enemy.kind];
                    enemy.owner != pid
                        && g.is_at_war(pid, enemy.owner)
                        && espec.class == "military"
                        && espec.domain.as_deref() != Some("air")
                })
                .max_by(|a, b| {
                    let reading = |id: &u32| {
                        let enemy = &g.units[id];
                        crate::game::effective_strength(g.unit_strength(enemy, true), enemy.hp)
                    };
                    reading(a).total_cmp(&reading(b))
                })
        };
        let city_has_walls = g
            .cities
            .get(&post.city)
            .is_some_and(|city| city.wall_hp > 0);
        // Lazily compute local threats only when v2 needs to verify post-strike
        // survival for a Ring melee attack.
        let mut ring_threats: Option<Vec<Threat>> = None;
        let mut best: Option<(BlowKey, Action, bool)> = None;
        let mut consider = |key: BlowKey, action: Action, advances: bool| {
            if best.as_ref().is_none_or(|(k, _, _)| key > *k) {
                best = Some((key, action, advances));
            }
        };
        if spec.has_ranged_attack() {
            let frame = g.player_vision_frame(pid);
            let viewers = g.visibility_viewers(pid);
            for tile in g.wdisk(here, g.unit_attack_range(uid)) {
                if g.city_at(tile).is_some()
                    || !g.ranged_order_is_legal(pid, uid, tile, frame.as_ref(), &viewers)
                {
                    continue;
                }
                let Some(did) = enemy_on(tile) else {
                    continue;
                };
                let Some((att, def)) = g.ranged_strike_strengths(uid, did, tile) else {
                    continue;
                };
                let dealt = expected_damage(att, def);
                let kills = dealt >= f64::from(g.units[&did].hp);
                let beside = g.wdist(tile, centre) <= 1;
                let wall_siege = city_has_walls && g.rules.units[g.units[&did].kind].siege;
                consider(
                    (
                        beside && kills,
                        wall_siege && kills,
                        wall_siege,
                        kills,
                        beside,
                        (dealt * 100.0) as i64,
                        std::cmp::Reverse(tile),
                    ),
                    Action::Ranged {
                        unit: uid,
                        target: tile,
                    },
                    false,
                );
            }
        } else if spec.is_melee_capable() {
            for tile in g.nbrs(here) {
                if g.city_at(tile).is_some() || !g.melee_order_is_legal(pid, uid, tile) {
                    continue;
                }
                let Some(did) = enemy_on(tile) else {
                    continue;
                };
                let Some((att, def)) = g.melee_exchange_strengths(uid, did) else {
                    continue;
                };
                let target_hp = f64::from(g.units[&did].hp);
                let target_spec = &g.rules.units[g.units[&did].kind];
                let dealt = expected_damage(att, def);
                let taken = expected_damage(def, att);
                let survives = taken * roll < hp;
                let kills = dealt >= target_hp;
                let may_kill = dealt * roll >= target_hp;
                let mut allowed = match role {
                    // The centre's melee: a blow that cannot carry it out,
                    // or a kill with the centre refilled (checked below).
                    HoldRole::Centre => survives,
                    HoldRole::Ring => survives,
                    HoldRole::Shooter | HoldRole::March => survives && kills,
                };
                // Under v2, keep Ring defenders from advancing off the ring
                // (`wdist > 1`) into lethal crossfire on a killing blow.
                if allowed
                    && self.defend_force_holds_the_city_2
                    && role == HoldRole::Ring
                    && may_kill
                    && g.wdist(tile, centre) > 1
                {
                    let hp_after = (unit.hp - taken.ceil() as i32).max(1);
                    let threats =
                        ring_threats.get_or_insert_with(|| self.hold_threats(g, pid, centre, true));
                    if post_death_chance_at_hp(g, uid, tile, hp_after, Some(did), threats, true)
                        >= 0.25
                    {
                        allowed = false;
                    }
                }
                if !allowed {
                    continue;
                }
                let beside = g.wdist(tile, centre) <= 1;
                let wall_siege = city_has_walls && target_spec.siege;
                consider(
                    (
                        beside && kills,
                        wall_siege && kills,
                        wall_siege,
                        kills,
                        beside,
                        (dealt * 100.0) as i64,
                        std::cmp::Reverse(tile),
                    ),
                    Action::Attack {
                        unit: uid,
                        target: tile,
                    },
                    may_kill,
                );
            }
        }
        let (_, action, may_advance) = best?;
        // The centre's melee leaves the centre only when another candidate
        // of this city steps into it this same turn.
        let refill = if role == HoldRole::Centre && may_advance {
            let mut after = g.speculative_clone();
            if after.apply(pid, &action).is_err() {
                return None;
            }
            let left = after.units.get(&uid).is_none_or(|unit| unit.pos != centre);
            if left {
                Some(
                    self.defend_hold_plan
                        .posts
                        .iter()
                        .filter(|(other, other_post)| {
                            **other != uid
                                && other_post.city == post.city
                                && matches!(other_post.role, HoldRole::Shooter | HoldRole::March)
                        })
                        .map(|(other, _)| *other)
                        .find(|other| {
                            after
                                .units
                                .get(other)
                                .is_some_and(|unit| unit.moves_left > 0.0 && unit.attacks_left > 0)
                                && after.reachable(*other).contains(&centre)
                        })?,
                )
            } else {
                None
            }
        } else {
            None
        };
        if g.apply(pid, &action).is_err() {
            return None;
        }
        self.force_groups_dirty = true;
        if let Some(other) = refill {
            if g.units.get(&uid).is_none_or(|unit| unit.pos != centre) {
                let _ = g.apply(
                    pid,
                    &Action::MoveTo {
                        unit: other,
                        to: centre,
                    },
                );
            }
        }
        Some(true)
    }
}

/// Whether `threat` can land a blow on `tile` next turn, and whether without
/// moving.
fn threat_strikes(g: &Game, threat: &Threat, tile: Pos) -> Option<bool> {
    if threat.sea
        && threat.melee
        && g.city_at(tile).is_none()
        && g.map.get(tile).is_some_and(|t| !g.rules.is_water(t))
    {
        return None;
    }
    let still = g.wdist(threat.pos, tile) <= threat.range;
    (still
        || threat
            .reach
            .iter()
            .any(|reached| g.wdist(*reached, tile) <= threat.range))
    .then_some(still)
}

/// Version two: the chance `uid` standing on `tile` is dead before our next
/// turn, each visible enemy that can strike it landing its blow at the fitted
/// host's odds (`dice::death_chance`), incorporating `tile`'s terrain
/// defence, fortification loss on moving, and river-crossing defence against
/// melee threats.
fn post_death_chance(g: &Game, uid: u32, tile: Pos, threats: &[Threat]) -> f64 {
    let Some(unit) = g.units.get(&uid) else {
        return 1.0;
    };
    post_death_chance_at_hp(g, uid, tile, unit.hp, None, threats, false)
}

fn post_death_chance_at_hp(
    g: &Game,
    uid: u32,
    tile: Pos,
    hp: i32,
    ignore_threat: Option<u32>,
    threats: &[Threat],
    unfortified: bool,
) -> f64 {
    let Some(unit) = g.units.get(&uid) else {
        return 1.0;
    };
    let base_defence = defence_at_tile(g, unit, tile, unfortified);
    let blows: Vec<(f32, f32, f64)> = threats
        .iter()
        .filter(|threat| Some(threat.uid) != ignore_threat)
        .filter_map(|threat| {
            let still = threat_strikes(g, threat, tile)?;
            let defence = base_defence + river_defence_against(g, threat, tile);
            let held = crate::game::effective_strength(defence, hp);
            let edge = crate::game::effective_strength(threat.attack, threat.hp) - held;
            let p = f64::from(strike_probability(&StrikeFeatures {
                class: threat.class,
                owner: threat.owner,
                hp: threat.hp.clamp(0, 100) as i16,
                home: threat.home,
                edge: edge as f32,
                targets: 1,
                still,
            }));
            Some((threat.attack as f32, defence as f32, p))
        })
        .collect();
    super::fight_model::dice::death_chance(hp, 0.0, &blows)
}

impl AdvancedAi {
    /// Version two: a soldier stacked with one of our civilians off a city
    /// keeps protecting it.
    fn guards_a_civilian(g: &Game, pid: usize, uid: u32) -> bool {
        let Some(unit) = g.units.get(&uid) else {
            return false;
        };
        g.city_at(unit.pos).is_none()
            && g.unit_ids_at(unit.pos).iter().any(|id| {
                let other = &g.units[id];
                *id != uid && other.owner == pid && g.rules.units[other.kind].class != "military"
            })
    }

    /// Version two: a visible land soldier — or, for a coastal city, a
    /// warship that can reach or bombard the City Center — of a civilization
    /// that can take the city (a major or a city-state at war with us) within
    /// `radius`.
    fn capturer_within(&self, g: &Game, pid: usize, at: Pos, radius: i32) -> bool {
        let coastal = city_is_coastal(g, at);
        g.wdisk(at, radius).into_iter().any(|tile| {
            g.unit_ids_at(tile).iter().any(|id| {
                g.units.get(id).is_some_and(|enemy| {
                    let spec = &g.rules.units[enemy.kind];
                    let player = &g.players[enemy.owner];
                    if enemy.owner == pid
                        || enemy.hp <= 0
                        || spec.class != "military"
                        || spec.domain.as_deref() == Some("air")
                        || player.is_barbarian
                        || player.is_free_city
                        || !g.is_at_war(pid, enemy.owner)
                        || !self.battlefront_unit_visible(g, pid, *id)
                    {
                        return false;
                    }
                    if spec.domain.as_deref() != Some("sea") {
                        return true;
                    }
                    if !coastal {
                        return false;
                    }
                    let naval_melee_threat = spec.is_melee_capable()
                        && (g.wdist(tile, at) <= 1
                            || g.threat_reach_arc(*id).iter().any(|p| {
                                g.wdist(*p, at) == 1
                                    && g.map.get(*p).is_some_and(|t| g.rules.is_water(t))
                            }));
                    let naval_bombard_threat =
                        spec.has_ranged_attack() && g.attack_reach(*id).binary_search(&at).is_ok();
                    naval_melee_threat || naval_bombard_threat
                })
            })
        })
    }

    /// Version two's held cities: a capturer within [`CENTRE_THREAT_REACH`],
    /// or a Defend row with a capturer within [`HOLD_ENEMY_RADIUS`]. Nearest
    /// capturer first.
    fn held_cities_v2(&self, g: &Game, pid: usize) -> Vec<(u32, Pos)> {
        let board_rows: BTreeSet<u32> = if self.objective_board {
            self.objective_board_state
                .rows
                .iter()
                .filter_map(|row| match row.key {
                    ObjectiveKey::Defend(cid) => Some(cid),
                    _ => None,
                })
                .collect()
        } else {
            BTreeSet::new()
        };
        let mut cities: Vec<(i32, u32, Pos)> = g
            .player_city_ids(pid)
            .into_iter()
            .filter_map(|cid| {
                let at = g.cities[&cid].pos;
                let near = self.capturer_within(g, pid, at, CENTRE_THREAT_REACH);
                if !near
                    && !(board_rows.contains(&cid)
                        && self.capturer_within(g, pid, at, HOLD_ENEMY_RADIUS))
                {
                    return None;
                }
                let nearest = (1..=HOLD_ENEMY_RADIUS)
                    .find(|radius| self.capturer_within(g, pid, at, *radius))
                    .unwrap_or(HOLD_ENEMY_RADIUS + 1);
                Some((nearest, cid, at))
            })
            .collect();
        cities.sort();
        cities.into_iter().map(|(_, cid, at)| (cid, at)).collect()
    }

    /// The land members of `cid`'s Defend and Relieve task forces.
    fn hold_force_members(&self, cid: u32) -> BTreeSet<u32> {
        self.objective_board_state
            .forces
            .iter()
            .filter(|force| {
                force.domain == ForceDomain::Land
                    && matches!(
                        force.objective_key,
                        ObjectiveKey::Defend(id) | ObjectiveKey::Relieve(id) if id == cid
                    )
            })
            .flat_map(|force| force.units.iter().copied())
            .collect()
    }

    /// Version two, before the battle planner: the soldiers this turn's
    /// posts may take, so the positions plan leaves them alone. Empty with
    /// version two off.
    pub(super) fn preview_hold_members(&mut self, g: &Game, pid: usize) {
        self.defend_hold_members.clear();
        if !self.defend_force_holds_the_city_2 {
            return;
        }
        let none = BTreeSet::new();
        for (cid, at) in self.held_cities_v2(g, pid) {
            let threats = self.hold_threats(g, pid, at, true);
            let sea_only = !threats.is_empty() && threats.iter().all(|threat| threat.sea);
            let members = self.hold_force_members(cid);
            for uid in g.player_unit_ids(pid) {
                let unit_dist = g.units.get(&uid).map(|unit| g.wdist(unit.pos, at));
                let near = if sea_only {
                    unit_dist.is_some_and(|dist| {
                        dist <= 2 || (is_shooter(g, uid) && dist <= HOLD_RADIUS)
                    })
                } else {
                    members.contains(&uid) || unit_dist.is_some_and(|dist| dist <= HOLD_RADIUS)
                };
                if near
                    && self.hold_candidate(g, pid, uid, &none)
                    && !Self::guards_a_civilian(g, pid, uid)
                {
                    self.defend_hold_members.insert(uid);
                }
            }
        }
    }

    /// The hold draws its posts on a planning board, and not every order on
    /// it reaches the real one: `ai::player::take_turn` executes a frame's
    /// orders only until a result goes stale and plans the next frame from
    /// there.
    /// A soldier whose move was not carried over stands where it started, not
    /// on its post. Keep only the posts whose soldier stands on `real` where
    /// it stood on `planned`, so the plan names no post the turn did not take.
    ///
    /// Board 203 of `paired_posed_defences_four_arms` (2026-12-13, under the
    /// 10,000-game batch's genome): version two posted a warrior on its Ring
    /// tile on the view, the frame's execution stopped before its move, and
    /// the plan still listed the post with the warrior a tile away.
    pub(crate) fn snapshot_planned_post_positions(&self, planned: &Game) -> Vec<(u32, Pos)> {
        if self.defend_hold_plan.posts.is_empty() {
            return Vec::new();
        }
        self.defend_hold_plan
            .posts
            .keys()
            .filter_map(|&uid| planned.units.get(&uid).map(|u| (uid, u.pos)))
            .collect()
    }

    pub(crate) fn drop_unheld_posts_from_snapshot(
        &mut self,
        planned_positions: &[(u32, Pos)],
        real: &Game,
    ) {
        if self.defend_hold_plan.posts.is_empty() {
            return;
        }
        self.defend_hold_plan.posts.retain(|uid, _| {
            let planned_pos = planned_positions
                .iter()
                .find(|&&(id, _)| id == *uid)
                .map(|&(_, pos)| pos);
            match (planned_pos, real.units.get(uid)) {
                (Some(planned), Some(real)) => planned == real.pos,
                _ => false,
            }
        });
    }

    #[cfg(test)]
    pub(crate) fn drop_unheld_posts(&mut self, planned: &Game, real: &Game) {
        self.defend_hold_plan.posts.retain(|uid, _| {
            match (planned.units.get(uid), real.units.get(uid)) {
                (Some(planned), Some(real)) => planned.pos == real.pos,
                _ => false,
            }
        });
    }

    /// Version two: a soldier the positions plan leaves to this turn's posts.
    /// Always false with version two off.
    pub(super) fn defend_hold_member_v2(&self, uid: u32) -> bool {
        self.defend_force_holds_the_city_2 && self.defend_hold_members.contains(&uid)
    }

    fn hold_the_cities_v2(&mut self, g: &mut Game, pid: usize, claimed: &BTreeSet<u32>) {
        let mut taken: BTreeSet<u32> = BTreeSet::new();
        for (cid, at) in self.held_cities_v2(g, pid) {
            self.defend_hold_plan.cities.push(cid);
            self.hold_one_city_v2(g, pid, cid, at, claimed, &mut taken);
        }
    }

    /// Version two: whether the visible capturers can take the city within
    /// [`CAPTURE_TURNS`] enemy turns: a melee capturer already beside the
    /// centre, or their blows that can land on it meeting its health and
    /// walls (and a melee capturer near enough to walk in).
    fn capture_soon(g: &Game, cid: u32, at: Pos, threats: &[Threat]) -> bool {
        let capturers: Vec<&Threat> = threats.iter().filter(|threat| threat.capturer).collect();
        if capturers
            .iter()
            .any(|threat| threat.melee && g.wdist(threat.pos, at) <= 1)
        {
            return true;
        }
        if !capturers.iter().any(|threat| threat.melee) {
            return false;
        }
        let city = &g.cities[&cid];
        let defence = g.city_strength(cid);
        let per_turn: f64 = capturers
            .iter()
            .filter(|threat| threat_strikes(g, threat, at).is_some())
            .map(|threat| expected_damage(threat.attack, defence))
            .sum();
        CAPTURE_TURNS * per_turn >= f64::from(city.hp.max(0) + city.wall_hp.max(0))
    }

    /// Version two: whether a walled city's outer defense is breach-imminent
    /// (able to fall within 1–2 enemy turns to visible besiegers, or already
    /// thin/breached with city HP threatened) while an approaching land melee
    /// capturer can reach ring 1 to walk in. Never triggers on unwalled cities
    /// or healthy full walls that cannot collapse in one turn.
    fn wall_breach_imminent_v2(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        at: Pos,
        threats: &[Threat],
    ) -> bool {
        let city = &g.cities[&cid];
        let max_wall_hp = g.city_max_wall_hp(city).max(city.wall_hp);
        if max_wall_hp <= 0 {
            return false;
        }
        let melee_taker_ready = threats.iter().any(|threat| {
            threat.capturer
                && threat.melee
                && !threat.sea
                && (g.wdist(threat.pos, at) <= 2
                    || threat.reach.iter().any(|p| g.wdist(*p, at) == 1))
        });
        if !melee_taker_ready {
            return false;
        }
        if city.wall_hp <= 0 {
            return city.hp <= 170;
        }
        let wall_thin = city.wall_hp <= BREACH_STATIC_WALL_HP
            || city.wall_hp.saturating_mul(BREACH_STATIC_WALL_RATIO_DEN) <= max_wall_hp;
        if (city.wall_hp <= 25 && city.hp <= 170) || (wall_thin && city.hp <= 150) {
            return true;
        }
        let support_near = |owner: usize, kind: &str| {
            g.city_allows_siege_support(cid, kind)
                && g.units.values().any(|u| {
                    u.owner == owner
                        && u.hp > 0
                        && u.kind == kind
                        && g.wdist(u.pos, at) <= 2
                        && self.battlefront_unit_visible(g, pid, u.id)
                })
        };
        let mut wall_dmg_per_turn = 0.0;
        let mut tower_city_dmg_per_turn = 0.0;
        for threat in threats {
            if !threat.capturer || threat_strikes(g, threat, at).is_none() {
                continue;
            }
            let Some(unit) = g.units.get(&threat.uid) else {
                continue;
            };
            let spec = &g.rules.units[unit.kind];
            if spec.has_ranged_attack() {
                if let Some((att, def)) = g.ranged_city_strengths(threat.uid, cid) {
                    let dmg = expected_damage(att, def);
                    let mult = if spec.siege { 1.0 } else { 0.5 };
                    wall_dmg_per_turn += dmg * mult;
                }
            } else if threat.melee {
                if let Some((att, def)) = g.city_melee_exchange_strengths(threat.uid, cid) {
                    let dmg = expected_damage(att, def);
                    let melee_support_class =
                        matches!(spec.promotion_class.as_str(), "melee" | "anti_cavalry");
                    let ram = melee_support_class && support_near(unit.owner, "battering_ram");
                    let tower = melee_support_class && support_near(unit.owner, "siege_tower");
                    let basil = g.byzantium_uses_basil_kit(unit.owner)
                        && spec.cavalry
                        && g.players[unit.owner]
                            .religion
                            .as_deref()
                            .is_some_and(|rel| g.city_religion(city) == Some(rel));
                    let akkad = melee_support_class
                        && g.players.iter().any(|p| {
                            p.alive
                                && p.is_minor
                                && p.civ == "Akkad"
                                && g.suzerain_of(p.id) == Some(unit.owner)
                        });
                    let mult = if ram || basil || akkad { 1.0 } else { 0.15 };
                    wall_dmg_per_turn += dmg * mult;
                    if tower {
                        tower_city_dmg_per_turn += dmg;
                    }
                }
            }
        }
        let one_turn_wall_drop = wall_dmg_per_turn >= f64::from(city.wall_hp);
        let two_turn_wall_drop = city.wall_hp < max_wall_hp
            && (city.wall_hp <= BREACH_WALL_HP_CEILING
                || city.wall_hp.saturating_mul(5) <= max_wall_hp.saturating_mul(3))
            && CAPTURE_TURNS * wall_dmg_per_turn >= f64::from(city.wall_hp);
        let tower_breach = CAPTURE_TURNS * tower_city_dmg_per_turn >= f64::from(city.hp.max(0));
        one_turn_wall_drop || two_turn_wall_drop || tower_breach
    }

    /// Whether the visible capturers can take our city `cid` within
    /// [`CAPTURE_TURNS`] enemy turns, read as version two reads it for its
    /// ring posts (`capture_soon` over `hold_threats` with every reach).
    /// `safe-capital-yields-the-falling-city` asks it of the board's Defend
    /// rows; it reads nothing the hold does not.
    pub(super) fn city_capture_soon(&self, g: &Game, pid: usize, cid: u32) -> bool {
        let Some(at) = g.cities.get(&cid).map(|city| city.pos) else {
            return false;
        };
        let threats = self.hold_threats(g, pid, at, true);
        Self::capture_soon(g, cid, at, &threats)
    }

    fn hold_one_city_v2(
        &mut self,
        g: &mut Game,
        pid: usize,
        cid: u32,
        at: Pos,
        claimed: &BTreeSet<u32>,
        taken: &mut BTreeSet<u32>,
    ) {
        let threats = self.hold_threats(g, pid, at, true);
        let members = self.hold_force_members(cid);
        let mut candidates: Vec<u32> = g
            .player_unit_ids(pid)
            .into_iter()
            .filter(|uid| !taken.contains(uid))
            .filter(|uid| {
                members.contains(uid)
                    || g.units
                        .get(uid)
                        .is_some_and(|unit| g.wdist(unit.pos, at) <= HOLD_RADIUS)
            })
            .filter(|uid| self.hold_candidate(g, pid, *uid, claimed))
            .filter(|uid| !Self::guards_a_civilian(g, pid, *uid))
            .collect();
        candidates.sort_unstable();
        let mut posts: Vec<(u32, HoldPost)> = Vec::new();
        let post = |at_tile: Pos, role: HoldRole| HoldPost {
            city: cid,
            at: at_tile,
            role,
        };
        // 1. The centre, as version one.
        Self::hold_the_centre(g, pid, cid, at, &candidates, &mut posts);
        let mut posted: BTreeSet<u32> = posts.iter().map(|(uid, _)| *uid).collect();

        // Whether blocking matters, and whether we are outclassed.
        let soon = Self::capture_soon(g, cid, at, &threats);
        let breach_imminent = !soon && self.wall_breach_imminent_v2(g, pid, cid, at, &threats);
        let ring_tiles: Vec<Pos> = g.nbrs(at).into_iter().collect();
        let quiet = !threats.iter().any(|threat| {
            threat.capturer
                && std::iter::once(at)
                    .chain(ring_tiles.iter().copied())
                    .any(|tile| threat_strikes(g, threat, tile).is_some())
        });
        if quiet {
            self.defend_hold_plan.quiet.insert(cid);
        }
        let strongest = |uid: &u32| -> f64 {
            g.units.get(uid).map_or(0.0, |unit| {
                let spec = &g.rules.units[unit.kind];
                g.unit_strength(unit, true)
                    .max(spec.ranged_attack_strength())
            })
        };
        let ours = candidates.iter().map(strongest).fold(0.0, f64::max);
        let theirs = threats
            .iter()
            .filter(|threat| g.wdist(threat.pos, at) <= OUTCLASSED_RADIUS)
            .map(|threat| threat.attack)
            .fold(0.0, f64::max);
        let outclassed = theirs >= ours + OUTCLASSED_EDGE;
        let mut limit = if outclassed {
            OUTCLASSED_RING_DEATH_LIMIT
        } else {
            RING_DEATH_LIMIT
        };
        let mut full_ring = false;

        // 2. The ring, only when blocking matters.
        let mut threatened = 0usize;
        let mut blocked = 0usize;
        if soon {
            let mut ring: Vec<(i32, std::cmp::Reverse<i64>, Pos)> = ring_tiles
                .iter()
                .copied()
                .filter(|tile| {
                    g.map
                        .get(*tile)
                        .is_some_and(|t| g.rules.is_passable(t) && !g.rules.is_water(t))
                        && !g
                            .unit_ids_at(*tile)
                            .iter()
                            .any(|id| g.units[id].owner != pid)
                })
                .filter_map(|tile| {
                    let nearest = threats
                        .iter()
                        .filter(|threat| {
                            threat.capturer
                                && threat.melee
                                && !threat.sea
                                && (g.wdist(threat.pos, tile) <= 1 || threat.reach.contains(&tile))
                        })
                        .map(|threat| g.wdist(threat.pos, tile))
                        .min()?;
                    let terrain = (g.tile_defense_bonus(tile) * 10.0).round() as i64;
                    Some((nearest, std::cmp::Reverse(terrain), tile))
                })
                .collect();
            ring.sort();
            threatened = ring.len();
            // A full ring stops a capture this turn whatever each blocker's
            // odds: a blocker absorbs a blow, and the killer that advances
            // into its tile has spent its attack. So when enough ring
            // soldiers can reach the threatened tiles to fill them all, no
            // post is refused for its death chance. (Live Rome
            // civvis-20261112T221330Z t120: Puteoli, unwalled and at full
            // health, fell in one enemy turn to two Cuirassiers while eight
            // Heavy Chariots stood within eight tiles; each would die to one
            // blow.)
            let fillers = candidates
                .iter()
                .filter(|uid| !posted.contains(*uid) && ring_rank(g, **uid).is_some())
                .filter(|uid| {
                    let here = g.units[*uid].pos;
                    let reach = g.reachable(**uid);
                    ring.iter()
                        .any(|(_, _, tile)| *tile == here || reach.contains(tile))
                })
                .count();
            full_ring = threatened > 0 && fillers >= threatened;
            if full_ring {
                limit = f64::INFINITY;
            }
            for (_, _, tile) in ring {
                if let Some(holder) = g.unit_ids_at(tile).iter().copied().find(|id| {
                    let unit = &g.units[id];
                    unit.owner == pid && g.rules.units[unit.kind].class == "military"
                }) {
                    // A candidate already on the tile holds it only under the
                    // death-chance limit; otherwise it stands back with the
                    // rest. A soldier not ours to post blocks it anyway.
                    if !candidates.contains(&holder) || posted.contains(&holder) {
                        blocked += 1;
                    } else if ring_rank(g, holder).is_some()
                        && post_death_chance(g, holder, tile, &threats) < limit
                    {
                        blocked += 1;
                        posted.insert(holder);
                        posts.push((holder, post(tile, HoldRole::Ring)));
                    }
                    continue;
                }
                let pick = candidates
                    .iter()
                    .copied()
                    .filter(|uid| !posted.contains(uid))
                    .filter_map(|uid| ring_rank(g, uid).map(|rank| (uid, rank)))
                    .filter(|(uid, _)| open_for(g, pid, *uid, tile) && can_reach(g, *uid, tile))
                    .filter(|(uid, _)| post_death_chance(g, *uid, tile, &threats) < limit)
                    .min_by_key(|(uid, rank)| {
                        let unit = &g.units[uid];
                        (
                            *rank,
                            std::cmp::Reverse(
                                (crate::game::effective_strength(
                                    defence_at_tile(g, unit, tile, false),
                                    unit.hp,
                                ) * 100.0) as i64,
                            ),
                            g.wdist(unit.pos, tile),
                            *uid,
                        )
                    })
                    .map(|(uid, _)| uid);
                let Some(pick) = pick else {
                    continue;
                };
                let arrived = g.units[&pick].pos == tile
                    || (g
                        .apply(
                            pid,
                            &Action::MoveTo {
                                unit: pick,
                                to: tile,
                            },
                        )
                        .is_ok()
                        && g.units.get(&pick).is_some_and(|unit| unit.pos == tile));
                if arrived {
                    blocked += 1;
                    posted.insert(pick);
                    posts.push((pick, post(tile, HoldRole::Ring)));
                }
            }
        } else if breach_imminent {
            // Outer walls are about to collapse with a melee capturer ready to
            // walk in: step one healthy, survivable melee blocker onto the best
            // ring-1 capture approach tile without committing to a full-ring
            // suicide screen or pulling shooters out of firing range.
            let melee_capturers: Vec<&Threat> = threats
                .iter()
                .filter(|threat| threat.capturer && threat.melee && !threat.sea)
                .collect();
            let approach_tiles: Vec<Pos> = ring_tiles
                .iter()
                .copied()
                .filter(|tile| {
                    g.map
                        .get(*tile)
                        .is_some_and(|t| g.rules.is_passable(t) && !g.rules.is_water(t))
                        && !g
                            .unit_ids_at(*tile)
                            .iter()
                            .any(|id| g.units[id].owner != pid)
                        && melee_capturers.iter().any(|threat| {
                            g.wdist(*tile, threat.pos) < g.wdist(at, threat.pos)
                                && (g.wdist(threat.pos, *tile) <= 1 || threat.reach.contains(tile))
                        })
                })
                .collect();
            threatened = approach_tiles.len();
            // Keep a healthy melee blocker already holding an approach tile
            // (preserving its fortification) rather than letting Step 3 pull it
            // off the breach line.
            for &tile in &approach_tiles {
                if let Some(holder) = g.unit_ids_at(tile).iter().copied().find(|id| {
                    let unit = &g.units[id];
                    unit.owner == pid && g.rules.units[unit.kind].class == "military"
                }) {
                    if !candidates.contains(&holder) || posted.contains(&holder) {
                        blocked += 1;
                    } else if ring_rank(g, holder).is_some()
                        && g.units[&holder].hp >= BREACH_BLOCKER_MIN_HP
                        && post_death_chance(g, holder, tile, &threats) < limit
                    {
                        blocked += 1;
                        posted.insert(holder);
                        posts.push((holder, post(tile, HoldRole::Ring)));
                        break;
                    }
                }
            }
            if blocked == 0 {
                #[derive(Clone, Copy)]
                struct BreachBlockerPick {
                    direct_entry_blocked: usize,
                    tile_def_tenths: i64,
                    blocked_count: usize,
                    rank: std::cmp::Reverse<u8>,
                    eff_def: i64,
                    death_bps: std::cmp::Reverse<i64>,
                    step_dist: std::cmp::Reverse<i32>,
                    tile_key: std::cmp::Reverse<Pos>,
                    uid_key: std::cmp::Reverse<u32>,
                    uid: u32,
                    tile: Pos,
                }
                impl BreachBlockerPick {
                    fn score_cmp(&self, other: &Self) -> std::cmp::Ordering {
                        self.direct_entry_blocked
                            .cmp(&other.direct_entry_blocked)
                            .then_with(|| self.tile_def_tenths.cmp(&other.tile_def_tenths))
                            .then_with(|| self.blocked_count.cmp(&other.blocked_count))
                            .then_with(|| self.rank.cmp(&other.rank))
                            .then_with(|| self.eff_def.cmp(&other.eff_def))
                            .then_with(|| self.death_bps.cmp(&other.death_bps))
                            .then_with(|| self.step_dist.cmp(&other.step_dist))
                            .then_with(|| self.tile_key.cmp(&other.tile_key))
                            .then_with(|| self.uid_key.cmp(&other.uid_key))
                    }
                }
                let mut best_blocker: Option<BreachBlockerPick> = None;
                for &tile in &approach_tiles {
                    let direct_entry_blocked = melee_capturers
                        .iter()
                        .filter(|threat| {
                            g.wdist(at, threat.pos) == 2 && g.wdist(tile, threat.pos) == 1
                        })
                        .count();
                    let blocked_count = melee_capturers
                        .iter()
                        .filter(|threat| g.wdist(tile, threat.pos) < g.wdist(at, threat.pos))
                        .count();
                    let mut tile_def = g.tile_defense_bonus(tile);
                    if let Some(facing) = melee_capturers
                        .iter()
                        .min_by_key(|threat| (g.wdist(tile, threat.pos), threat.pos))
                    {
                        if g.wdist(tile, facing.pos) == 1 && g.map.has_river_edge(tile, facing.pos)
                        {
                            tile_def += super::napoleon_maxims::RIVER_CROSSING_DEFENCE;
                        }
                    }
                    let tile_def_tenths = (tile_def * 10.0).round() as i64;
                    for &uid in &candidates {
                        if posted.contains(&uid) {
                            continue;
                        }
                        let Some(rank) = ring_rank(g, uid) else {
                            continue;
                        };
                        let unit = &g.units[&uid];
                        if unit.hp < BREACH_BLOCKER_MIN_HP
                            || !open_for(g, pid, uid, tile)
                            || !can_reach(g, uid, tile)
                        {
                            continue;
                        }
                        let death = post_death_chance(g, uid, tile, &threats);
                        if death >= limit {
                            continue;
                        }
                        let eff_def = (crate::game::effective_strength(
                            defence_at_tile(g, unit, tile, false),
                            unit.hp,
                        ) * 100.0)
                            .round() as i64;
                        let death_bps = (death * 10_000.0).round() as i64;
                        let cand = BreachBlockerPick {
                            direct_entry_blocked,
                            tile_def_tenths,
                            blocked_count,
                            rank: std::cmp::Reverse(rank),
                            eff_def,
                            death_bps: std::cmp::Reverse(death_bps),
                            step_dist: std::cmp::Reverse(g.wdist(unit.pos, tile)),
                            tile_key: std::cmp::Reverse(tile),
                            uid_key: std::cmp::Reverse(uid),
                            uid,
                            tile,
                        };
                        if best_blocker
                            .as_ref()
                            .is_none_or(|old| cand.score_cmp(old).is_gt())
                        {
                            best_blocker = Some(cand);
                        }
                    }
                }
                if let Some(BreachBlockerPick {
                    uid: pick, tile, ..
                }) = best_blocker
                {
                    let arrived = g.units[&pick].pos == tile
                        || (g
                            .apply(
                                pid,
                                &Action::MoveTo {
                                    unit: pick,
                                    to: tile,
                                },
                            )
                            .is_ok()
                            && g.units.get(&pick).is_some_and(|unit| unit.pos == tile));
                    if arrived {
                        blocked += 1;
                        posted.insert(pick);
                        posts.push((pick, post(tile, HoldRole::Ring)));
                    }
                }
            }
        }

        // 3. Everyone else stands ready within two tiles, where the enemy
        //    cannot strike next turn if such a tile is in reach. Under a
        //    sea-only threat, only shooters deploy to fire at the ships;
        //    land melee units outside the centre stay free for land fronts.
        let sea_only = !threats.is_empty() && threats.iter().all(|threat| threat.sea);
        let rest: Vec<u32> = candidates
            .iter()
            .copied()
            .filter(|uid| !posted.contains(uid))
            .collect();
        for uid in rest {
            let shooter = is_shooter(g, uid);
            if sea_only && !shooter {
                continue;
            }
            let role = if shooter {
                HoldRole::Shooter
            } else {
                HoldRole::March
            };
            let here = g.units[&uid].pos;
            let moves_left = g.units[&uid].moves_left;
            let can_attack = g.units[&uid].attacks_left > 0 && moves_left > 0.0;
            let reach: BTreeSet<Pos> = g.reachable(uid).into_iter().collect();
            let range = if shooter {
                g.unit_attack_range(uid).max(1)
            } else {
                1
            };
            let in_enemy_zoc = |tile: Pos| {
                threats
                    .iter()
                    .any(|threat| threat.melee && !threat.sea && g.wdist(threat.pos, tile) <= 1)
            };
            let here_in_zoc = shooter && in_enemy_zoc(here);
            // A shooter can still fire this turn after arriving on `tile` only
            // when it keeps movement (staying put, or a single step that does
            // not spend all remaining moves or cross enemy ZOC into enemy ZOC)
            // and has a visible enemy in range and line of sight from `tile`.
            let fires_this_turn = |tile: Pos| -> bool {
                if !shooter || !can_attack {
                    return false;
                }
                let keeps_moves = if tile == here {
                    true
                } else if g.wdist(here, tile) == 1 {
                    moves_left - g.step_cost_for(uid, here, tile) > 1e-9
                        && !(here_in_zoc && in_enemy_zoc(tile))
                } else {
                    moves_left > f64::from(g.wdist(here, tile)) + 1e-9 && !here_in_zoc
                };
                keeps_moves
                    && threats.iter().any(|threat| {
                        g.wdist(tile, threat.pos) <= range
                            && g.unit_has_line_of_sight_from(uid, tile, threat.pos)
                    })
            };
            let covers = |tile: Pos| {
                !shooter
                    || threats
                        .iter()
                        .any(|threat| g.wdist(threat.pos, tile) <= range + 1)
            };
            let best = g
                .wdisk(at, 2)
                .into_iter()
                .filter(|tile| *tile != at && open_for(g, pid, uid, *tile))
                .filter(|tile| *tile == here || reach.contains(tile))
                .map(|tile| {
                    (
                        tile,
                        post_death_chance(g, uid, tile, &threats),
                        (g.tile_defense_bonus(tile) * 10.0).round() as i64,
                        fires_this_turn(tile),
                    )
                })
                .min_by(|(a, da, defa, fa), (b, db, defb, fb)| {
                    if shooter {
                        let safe_a = *da < 0.05;
                        let safe_b = *db < 0.05;
                        (!safe_a)
                            .cmp(&(!safe_b))
                            .then_with(|| {
                                if safe_a && safe_b {
                                    (!*fa).cmp(&(!*fb)).then(da.total_cmp(db))
                                } else {
                                    da.total_cmp(db).then((!*fa).cmp(&(!*fb)))
                                }
                            })
                            .then((!covers(*a)).cmp(&!covers(*b)))
                            .then(defb.cmp(defa))
                            .then(g.wdist(*a, at).cmp(&g.wdist(*b, at)))
                            .then(g.wdist(*a, here).cmp(&g.wdist(*b, here)))
                            .then(a.cmp(b))
                    } else {
                        da.total_cmp(db)
                            .then((!covers(*a)).cmp(&!covers(*b)))
                            .then(defb.cmp(defa))
                            .then(g.wdist(*a, at).cmp(&g.wdist(*b, at)))
                            .then(g.wdist(*a, here).cmp(&g.wdist(*b, here)))
                            .then(a.cmp(b))
                    }
                })
                .map(|(tile, _, _, _)| tile);
            match best {
                Some(tile) => {
                    if tile != here {
                        let _ = g.apply(
                            pid,
                            &Action::MoveTo {
                                unit: uid,
                                to: tile,
                            },
                        );
                    }
                    let now = g.units.get(&uid).map(|unit| unit.pos).unwrap_or(here);
                    posts.push((uid, post(now, role)));
                }
                None => {
                    self.hold_march(g, pid, uid, at);
                    let now = g.units.get(&uid).map(|unit| unit.pos).unwrap_or(here);
                    posts.push((uid, post(now, HoldRole::March)));
                }
            }
            posted.insert(uid);
        }
        if !posts.is_empty() {
            self.force_groups_dirty = true;
        }
        if self.journal().wants(crate::reasoning::Level::Decision) {
            let name = g.cities[&cid].name.clone();
            let of = |role: HoldRole| -> Vec<String> {
                posts
                    .iter()
                    .filter(|(_, p)| p.role == role)
                    .filter_map(|(uid, p)| {
                        g.units
                            .get(uid)
                            .map(|unit| format!("{} {:?}", plain(unit.kind.as_str()), p.at))
                    })
                    .collect()
            };
            let centre = of(HoldRole::Centre);
            think!(self.journal(), Military, Decision,
                "Hold at {}: centre {}, ring {} of {} threatened tile(s) blocked",
                name,
                if centre.is_empty() { "nobody".to_string() } else { centre.join(", ") },
                blocked,
                threatened;
                "defend-force-holds-the-city-2: {}; {}{}; ring [{}]; ready [{}]; marching [{}]",
                if soon {
                    "the city can fall within two enemy turns"
                } else if breach_imminent && threatened > 0 {
                    "wall breach imminent, blocking the approach"
                } else {
                    "no fall within two enemy turns, so no ring posts"
                },
                match (outclassed, full_ring) {
                    (_, true) => "a full ring, so no post is refused for its odds, ",
                    (true, false) => "outclassed, ",
                    (false, false) => "",
                },
                if quiet { "no capturer reaches the city next turn" } else { "a capturer reaches the city next turn" },
                of(HoldRole::Ring).join(", "),
                of(HoldRole::Shooter).join(", "),
                of(HoldRole::March).join(", "));
        }
        for (uid, p) in posts {
            taken.insert(uid);
            self.defend_hold_plan.posts.insert(uid, p);
        }
    }

    /// Version two: a raider (barbarian or Free Cities) `uid` can kill this
    /// turn and survive, struck from where it stands or after a step: tried
    /// on an exact clone, then played. `true` when it struck.
    fn hold_raider_kill(&mut self, g: &mut Game, pid: usize, uid: u32) -> bool {
        let Some(unit) = g.units.get(&uid) else {
            return false;
        };
        if unit.attacks_left <= 0 || unit.moves_left <= 0.0 {
            return false;
        }
        let here = unit.pos;
        let spec = &g.rules.units[unit.kind];
        let range = if spec.has_ranged_attack() {
            g.unit_attack_range(uid).max(1)
        } else {
            1
        };
        let raiders: Vec<(u32, Pos)> = g
            .wdisk(here, 3 + range)
            .into_iter()
            .flat_map(|tile| g.unit_ids_at(tile).to_vec())
            .filter_map(|id| {
                let enemy = g.units.get(&id)?;
                let player = &g.players[enemy.owner];
                (enemy.owner != pid
                    && (player.is_barbarian || player.is_free_city)
                    && g.is_at_war(pid, enemy.owner)
                    && g.rules.units[enemy.kind].class == "military"
                    && self.battlefront_unit_visible(g, pid, id))
                .then_some((id, enemy.pos))
            })
            .collect();
        if raiders.is_empty() {
            return false;
        }
        let mut stands: Vec<Pos> = vec![here];
        stands.extend(g.reachable(uid));
        let ranged = spec.has_ranged_attack();
        let mut best: Option<(i32, Pos, Pos)> = None;
        for (raider, target) in raiders {
            for stand in stands.iter().copied() {
                if g.wdist(stand, target) > range
                    || (stand != here && !open_for(g, pid, uid, stand))
                {
                    continue;
                }
                let mut after = g.speculative_clone();
                if stand != here
                    && (after
                        .apply(
                            pid,
                            &Action::MoveTo {
                                unit: uid,
                                to: stand,
                            },
                        )
                        .is_err()
                        || after.units.get(&uid).is_none_or(|moved| moved.pos != stand))
                {
                    continue;
                }
                let blow = if ranged {
                    Action::Ranged { unit: uid, target }
                } else {
                    Action::Attack { unit: uid, target }
                };
                if after.apply(pid, &blow).is_err() || after.units.contains_key(&raider) {
                    continue;
                }
                let Some(left) = after.units.get(&uid).map(|survivor| survivor.hp) else {
                    continue;
                };
                if best.is_none_or(|(hp, _, _)| left > hp) {
                    best = Some((left, stand, target));
                }
            }
        }
        let Some((_, stand, target)) = best else {
            return false;
        };
        if stand != here {
            let _ = g.apply(
                pid,
                &Action::MoveTo {
                    unit: uid,
                    to: stand,
                },
            );
        }
        if g.units.get(&uid).is_none_or(|moved| moved.pos != stand) {
            return false;
        }
        let blow = if ranged {
            Action::Ranged { unit: uid, target }
        } else {
            Action::Attack { unit: uid, target }
        };
        let struck = g.apply(pid, &blow).is_ok();
        if struck {
            self.force_groups_dirty = true;
        }
        struck
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod coastal_hold_tests {
    use super::*;
    use crate::name;

    fn coastal_war_board() -> (Game, Pos, u32) {
        let centre = crate::hex::offset_to_axial(8, 8);
        let mut g = Game::new_full(2, 36, 22, 77_401, 1_000, 0, false);
        for unit in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(unit);
        }
        g.barb_camps.clear();
        g.barb_naval_camps.clear();
        for tile in g.map.tiles.values_mut() {
            tile.terrain = name!("grassland");
            tile.feature = None;
            tile.hills = false;
            tile.resource = None;
            tile.improvement = None;
        }
        let cid = g.found_city_for(0, centre, None);
        g.found_city_for(1, crate::hex::offset_to_axial(28, 8), None);
        for pid in 0..2 {
            g.players[pid].met.insert(1 - pid);
            g.players[pid].explored.extend(g.map.tiles.keys().copied());
        }
        g.at_war.clear();
        g.at_war.insert((0, 1));
        g.turn = 100;
        g.current = 0;
        (g, centre, cid)
    }

    fn spawn_ready(g: &mut Game, kind: &str, pid: usize, pos: Pos) -> u32 {
        let uid = g.spawn_test_unit(kind, pid, pos);
        let moves = g.unit_max_moves(uid);
        let unit = g.units.get_mut(&uid).unwrap();
        unit.moves_left = moves;
        unit.attacks_left = 1;
        uid
    }

    #[test]
    fn coastal_city_garrisons_centre_under_naval_siege_without_pulling_land_melee() {
        let (mut g, centre, cid) = coastal_war_board();
        let water_near = crate::hex::offset_to_axial(9, 8);
        let water_out = crate::hex::offset_to_axial(10, 8);
        for pos in [water_near, water_out] {
            g.map.tiles.get_mut(&pos).unwrap().terrain = name!("coast");
        }
        let archer = spawn_ready(&mut g, "archer", 0, crate::hex::offset_to_axial(7, 8));
        let distant_melee = spawn_ready(&mut g, "swordsman", 0, crate::hex::offset_to_axial(5, 8));
        spawn_ready(&mut g, "caravel", 1, water_out);

        let mut ai = AdvancedAi::new();
        ai.enable_defend_force_holds_the_city_2();
        ai.hold_the_cities(&mut g, 0, &BTreeSet::new());

        assert!(
            ai.defend_hold_plan.cities.contains(&cid),
            "approaching naval capturer should hold the coastal city"
        );
        assert_eq!(g.units[&archer].pos, centre);
        assert_eq!(ai.defend_hold_plan.posts[&archer].role, HoldRole::Centre);
        assert!(
            !ai.defend_hold_plan.posts.contains_key(&distant_melee),
            "sea-only threat must not pull distant land melee off land fronts"
        );

        // Moving the Caravel adjacent to the coastal centre triggers capture_soon.
        let mut g2 = g.clone();
        spawn_ready(&mut g2, "caravel", 1, water_near);
        assert!(ai.city_capture_soon(&g2, 0, cid));
    }

    #[test]
    fn inland_city_ignores_enemy_ships() {
        let (mut g, _centre, _cid) = coastal_war_board();
        let sea_tile = crate::hex::offset_to_axial(10, 8);
        g.map.tiles.get_mut(&sea_tile).unwrap().terrain = name!("coast");
        spawn_ready(&mut g, "caravel", 1, sea_tile);

        let mut ai = AdvancedAi::new();
        ai.enable_defend_force_holds_the_city_2();
        assert!(ai.held_cities_v2(&g, 0).is_empty());
    }
}
