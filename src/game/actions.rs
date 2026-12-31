//! The action layer: every legal action a seat may take, and what taking it
//! does.
//!
//! Carved verbatim out of the `action layer` section of the single
//! `impl Game` in `game.rs`.  `legal_actions`, `legal_actions_within` and the
//! per-family enumerators; `apply` and every `do_*` handler behind it --
//! movement, combat, air missions, WMDs, purchases, production, promotions,
//! diplomacy, deals, espionage and the trade routes.
//!
//! This is the same inherent `impl Game`, in a child module: nothing about
//! the rules moved, only the text.  See `docs/VERSION_CONTROL.md`.

use super::emissions::Burner;
use super::experience::MAX_LEVEL;
use super::*;
use crate::per_rules::PerRules;
use crate::shared_sort::SharedSort;
use std::rc::Rc;

/// Taking an action. See `game/actions/apply.rs`.
mod apply;
/// Combat actions: attack, ranged, air, WMD and city strikes, pillage. See
/// `game/actions/combat.rs`.
mod combat;
/// Diplomacy actions: war and peace, denouncing, deals, and the turn's
/// diplomacy. See `game/actions/diplomacy.rs`.
mod diplomacy;
/// Legal actions: every action a seat may take, and the deal and payment
/// quotes enumeration needs. See `game/actions/legal.rs`.
mod legal;
/// Whose yields an action leaves standing. See `game/actions/reach.rs`.
mod reach;
/// What a city sells its owner, and at what price. See `game/actions/shop.rs`.
mod shop;
pub(in crate::game) use shop::Currency;
use shop::{Buyer, Shop};

/// What a Coastal Raid meets on the tile it goes for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RaidPrize {
    /// An unarmed unit of an enemy's, which draws the raid off everything else.
    Unit(u32),
    Village,
    Plunder,
}

pub(crate) struct BuildingDistrictLookup {
    /// `building.id()` -> `Some(Some(district))` for non-`city_center` hosts,
    /// `Some(None)` for city-center or districtless buildings, `None` if unknown.
    building_district: Vec<Option<Option<Name>>>,
    /// `district.id()` -> canonical root family `Name`.
    district_family: Vec<Option<Name>>,
    /// `family.id()` -> whether any distinct district in the ruleset resolves to this family.
    family_has_replacement: Vec<bool>,
}

impl BuildingDistrictLookup {
    fn build(rules: &crate::rules::Rules) -> Self {
        let city_center = crate::name!("city_center");
        let mut building_district: Vec<Option<Option<Name>>> = Vec::new();
        for (&bname, bspec) in &rules.buildings {
            let id = bname.id() as usize;
            if id >= building_district.len() {
                building_district.resize(id + 1, None);
            }
            building_district[id] = Some(bspec.district.filter(|&d| d != city_center));
        }
        let mut district_family: Vec<Option<Name>> = Vec::new();
        let mut family_has_replacement: Vec<bool> = Vec::new();
        for (&dname, _) in &rules.districts {
            let mut current = dname;
            for _ in 0..rules.districts.len() {
                let Some(parent) = rules
                    .districts
                    .get_interned(current)
                    .and_then(|spec| spec.replaces)
                else {
                    break;
                };
                current = parent;
            }
            let id = dname.id() as usize;
            if id >= district_family.len() {
                district_family.resize(id + 1, None);
            }
            district_family[id] = Some(current);
            if current != dname {
                let fid = current.id() as usize;
                if fid >= family_has_replacement.len() {
                    family_has_replacement.resize(fid + 1, false);
                }
                family_has_replacement[fid] = true;
            }
        }
        Self {
            building_district,
            district_family,
            family_has_replacement,
        }
    }

    #[inline]
    fn building_host(&self, building: Name) -> Option<Option<Name>> {
        self.building_district
            .get(building.id() as usize)
            .copied()
            .flatten()
    }

    #[inline]
    fn district_family_of(&self, district: Name) -> Name {
        self.district_family
            .get(district.id() as usize)
            .copied()
            .flatten()
            .unwrap_or(district)
    }

    #[inline]
    fn has_replacement(&self, family: Name) -> bool {
        self.family_has_replacement
            .get(family.id() as usize)
            .copied()
            .unwrap_or(false)
    }
}

#[inline]
fn with_building_district_lookup<R>(
    rules: &crate::rules::Rules,
    f: impl FnOnce(&BuildingDistrictLookup) -> R,
) -> R {
    let table = rules
        .building_district_lookup
        .get_or_init(|| BuildingDistrictLookup::build(rules));
    f(table)
}

/// One band's concert at one venue, as a plan reads it before performing.
struct RockConcertRead {
    host: usize,
    base: f64,
    expected_multiplier: f64,
    survival: f64,
    nearby_factor: f64,
}

/// `(career Tourism multiple, concerts)` for a band of `rock_band_level`
/// 1..=4 (rows) playing venues that add 0..=3 levels (columns), from a Monte
/// Carlo of the stock performance tables (level-ups included, fifteen further
/// concerts at most, no album sales yet). Live, a band that stays on venues
/// worth two levels earns about six times the band that plays any stage.
const ROCK_BAND_STAGE_FUTURE: [[(f64, f64); 4]; 4] = [
    [(8.0, 2.5), (19.9, 3.7), (48.9, 5.9), (82.9, 8.4)],
    [(17.0, 3.5), (40.3, 5.5), (82.9, 8.4), (108.8, 10.2)],
    [(29.7, 4.9), (62.0, 7.3), (108.8, 10.2), (120.7, 11.0)],
    [(38.9, 5.9), (73.4, 8.3), (120.7, 11.0), (120.7, 11.0)],
];

/// What a concert in the band's remaining career pays per multiple. A typical
/// venue is a mix of a thousand-Tourism wonder and 250-750 Tourism buildings.
const ROCK_BAND_STAGE_FUTURE_BASE: f64 = 700.0;

impl Game {
    // ------------------------------------------------------- action layer

    #[inline]
    pub(super) fn has_pending_city_capture(&self, pid: usize) -> bool {
        let mut pending = false;
        self.cities.with_ids_for_owner(pid, |cids| {
            pending = cids
                .iter()
                .any(|cid| self.cities[cid].captured_from.is_some());
        });
        pending
    }

    pub(super) fn pending_city_capture_actions(&self, pid: usize) -> Vec<Action> {
        let mut actions = Vec::new();
        self.cities.with_ids_for_owner(pid, |cids| {
            for cid in cids {
                let city = &self.cities[cid];
                if city.captured_from.is_none() {
                    continue;
                }
                let can_raze = self.city_can_be_razed_by(pid, city);
                if (!self.players[pid].is_minor || !can_raze)
                    && !self.league_requires_raze(pid, city)
                {
                    actions.push(Action::KeepCity { city: city.id });
                }
                if can_raze {
                    actions.push(Action::RazeCity { city: city.id });
                }
                let [founder, holder] = self.liberation_offers(pid, city);
                if founder.is_some() {
                    actions.push(Action::LiberateCity { city: city.id });
                }
                if holder.is_some() {
                    actions.push(Action::RestoreCity { city: city.id });
                }
            }
        });
        actions
    }

    /// The game's own `CanRaze` (`af0d1c`) of a city just taken: not a major's original
    /// Capital, and not a city that `pid` or an ally of theirs founded or held before the
    /// occupation. A city-state's only city can go.
    pub(super) fn city_can_be_razed_by(&self, pid: usize, city: &City) -> bool {
        self.razable(pid, city, city.held_before)
    }

    /// The same of a city `pid` has yet to take.
    pub(crate) fn city_could_be_razed_by(&self, pid: usize, city: &City) -> bool {
        self.razable(pid, city, city.occupied_from.or(Some(city.owner)))
    }

    fn razable(&self, pid: usize, city: &City, held_before: Option<usize>) -> bool {
        let founder = city.original_owner;
        let ours = |player: usize| player == pid || self.are_allied(pid, player);
        !(city.is_capital && self.players[founder].is_major())
            && !ours(founder)
            && !held_before.is_some_and(ours)
    }

    /// Whether a unit we are at peace with spares this plot from a blow.
    ///
    /// The host resolves a blow at the soldier we are at war with, whoever
    /// else stands there: in the live games of August 24 to October 15, 2026
    /// ours fell some 200 times on a plot that a peaceful Trader, Builder or
    /// religious unit shared with one, and no bystander lost a hit point or
    /// brought its owner into a war. So
    /// such a unit spares a plot only where no enemy soldier stands. A
    /// peaceful soldier always does: which of the two the host would pick is
    /// not known.
    pub(crate) fn peaceful_foreign_unit_at(&self, pid: usize, pos: Pos) -> bool {
        let (mut bystander, mut enemy_soldier) = (false, false);
        for oid in self.unit_ids_at(pos) {
            let unit = &self.units[oid];
            if unit.owner == pid {
                continue;
            }
            let spec = &self.rules.units[unit.kind];
            let soldier = spec.class == "military" && spec.domain.as_deref() != Some("air");
            if self.is_at_war(pid, unit.owner) {
                enemy_soldier |= soldier;
            } else if soldier {
                return true;
            } else {
                bystander = true;
            }
        }
        bystander && !enemy_soldier
    }

    pub(super) fn enemy_combat_target_at(&self, pid: usize, pos: Pos) -> bool {
        // The veto covers the unit scan only. A city or an Encampment on the
        // plot is always its own defender — an attack on one cannot be
        // resolved against a bystander standing in it — so the two branches
        // below stay reachable with a peaceful unit on the tile.
        if !self.peaceful_foreign_unit_at(pid, pos) {
            for oid in self.unit_ids_at(pos) {
                let unit = &self.units[oid];
                if unit.owner != pid
                    && self.is_at_war(pid, unit.owner)
                    && self.rules.units[unit.kind].class == "military"
                    && self.rules.units[unit.kind].domain.as_deref() != Some("air")
                {
                    return true;
                }
            }
        }
        if let Some(cid) = self.city_at(pos) {
            let owner = self.cities[&cid].owner;
            return owner != pid && self.is_at_war(pid, owner);
        }
        if let Some(cid) = self.defending_district_at(pos) {
            let owner = self.cities[&cid].owner;
            return owner != pid && self.is_at_war(pid, owner);
        }
        false
    }

    pub(super) fn unit_has_priority_target(&self, unit: &Unit) -> bool {
        // `ABILITY_BYPASS_COMBAT_UNIT`: `CLASS_AIRCRAFT` and `CLASS_SNIPER`.
        unit.kind == crate::name!("spec_ops")
            || self.rules.units[unit.kind].domain.as_deref() == Some("air")
    }

    /// CPL Premier League, Banned Exploits, "Priority targeting anti-air
    /// units". In the simulator an active gun always returns at least one
    /// damage, even when destroyed (`strike_unit_from_the_air`). An embarked
    /// gun cannot fire. A live Civ VI board cannot guarantee return fire.
    pub(crate) fn league_air_priority_blocked(
        &self,
        pid: usize,
        attacker: u32,
        defender: u32,
    ) -> bool {
        self.league_team_seat(pid)
            && self.units.get(&attacker).is_some_and(|u| {
                u.owner == pid && self.rules.units[u.kind].domain.as_deref() == Some("air")
            })
            && self.rules.units[self.units[&defender].kind].anti_air_strength > 0.0
            && (!self.host_observed.is_empty() || !self.has_a_gun(&self.units[&defender]))
    }

    /// Preserve the game's choice of support unit. Skipping a forbidden
    /// defender and picking a different one would change the order.
    /// The order names a tile. In a practice match a different support
    /// unit can be there by the time simultaneous orders are committed.
    fn priority_target_for(&self, pid: usize, uid: u32, pos: Pos) -> Option<u32> {
        self.priority_support_target_at(pid, pos)
            .filter(|&defender| {
                (self.planning_role != PlanningRole::Seat
                    && self.base_ruleset != crate::setup::BaseRuleset::CplPractice)
                    || !self.league_air_priority_blocked(pid, uid, defender)
            })
    }

    pub(crate) fn priority_support_target_at(&self, pid: usize, pos: Pos) -> Option<u32> {
        let mut supports: Vec<u32> = self
            .unit_ids_at(pos)
            .iter()
            .filter(|unit| {
                let unit = &self.units[unit];
                unit.owner != pid
                    && self.is_at_war(pid, unit.owner)
                    && self.rules.units[unit.kind].class == "support"
            })
            .copied()
            .collect();
        supports.sort_unstable();
        supports.into_iter().find(|support| {
            let owner = self.units[support].owner;
            self.unit_ids_at(pos).iter().any(|escort| {
                let escort = &self.units[escort];
                escort.owner == owner
                    && self.rules.units[escort.kind].class == "military"
                    && self.rules.units[escort.kind].domain.as_deref() != Some("air")
            })
        })
    }

    pub(super) fn enemy_air_strike_target_at(&self, pid: usize, uid: u32, pos: Pos) -> bool {
        if self.enemy_combat_target_at(pid, pos) {
            return true;
        }
        // Same plot, same veto: `enemy_combat_target_at` has already refused
        // the ground scan, and a support unit or a fighter's patrol station
        // does not make the bystander underneath it any safer to hit.
        if self.peaceful_foreign_unit_at(pid, pos) {
            return false;
        }
        if self.unit_ids_at(pos).iter().any(|oid| {
            let unit = &self.units[oid];
            unit.owner != pid
                && self.is_at_war(pid, unit.owner)
                && self.rules.units[unit.kind].class == "support"
        }) {
            return true;
        }
        // A patrol alone is a target for a fighter, and never for a bomber.
        if !self.strikes_patrols(&self.units[&uid]) {
            return false;
        }
        let patrols = self.air_patrols();
        !patrols.is_empty()
            && patrols
                .iter()
                .any(|&(owner, at)| at == pos && owner != pid && self.is_at_war(pid, owner))
            && self.units.values().any(|unit| {
                unit.air_patrol
                    && unit.air_patrol_pos == Some(pos)
                    && unit.owner != pid
                    && self.is_at_war(pid, unit.owner)
                    && self.rules.units[unit.kind].promotion_class == "air_fighter"
            })
    }

    pub(super) fn enemy_ranged_target_at(&self, pid: usize, pos: Pos) -> bool {
        if self.enemy_combat_target_at(pid, pos) {
            return true;
        }
        // An enemy fighter's patrol station is not a reason to shell the
        // plot it covers when someone we are at peace with is standing
        // on it: the host resolves the shot against the ground unit.
        let patrols = self.air_patrols();
        !patrols.is_empty()
            && !self.peaceful_foreign_unit_at(pid, pos)
            && patrols
                .iter()
                .any(|&(owner, at)| at == pos && owner != pid && self.is_at_war(pid, owner))
            && self.units.values().any(|unit| {
                unit.air_patrol
                    && unit.air_patrol_pos == Some(pos)
                    && unit.owner != pid
                    && self.is_at_war(pid, unit.owner)
                    && self.rules.units[unit.kind].promotion_class == "air_fighter"
            })
    }

    /// Whether the engine will accept `Ranged { unit: uid, target }` right
    /// now. These are the predicates `legal_actions_within` applies before it
    /// enumerates a Ranged order and `do_ranged` re-applies before executing
    /// one — asked here in `do_ranged`'s own order, not re-derived, so the
    /// answer cannot drift from the refusal.
    ///
    /// A controller that proposes ranged candidates on distance alone is
    /// proposing orders the engine will refuse: a census of one 150-turn
    /// six-player deployment game (seed 7700000, 2026-08-18) counted 503
    /// authoritative Ranged refusals, every one from `BasicAi::military_step`
    /// — 281 "target is not visible", 195 "line of sight blocked", 26
    /// "nothing to attack" — and each refused winner also shadowed whatever
    /// legal shot came second. `AdvancedAi`'s tactical picker asks the same
    /// predicates inline for the same reason.
    ///
    /// ⚠ The caller hoists `player_vision_now` and `visibility_viewers` once
    /// per unit and passes them in. The convenience path rebuilds a whole
    /// `TileBits` per call and measured **+6.43%** when a picker paid it per
    /// candidate tile (see `combat_target_visible`'s note).
    pub(crate) fn ranged_order_is_legal(
        &self,
        pid: usize,
        uid: u32,
        target: Pos,
        visible: &TileBits,
        viewers: &BTreeSet<usize>,
    ) -> bool {
        let Some(unit) = self.units.get(&uid) else {
            return false;
        };
        let spec = &self.rules.units[unit.kind];
        spec.domain.as_deref() != Some("air")
            && spec.has_ranged_attack()
            && !self.is_embarked(unit)
            && (!spec.sets_up() || !unit.moved || self.siege_may_attack_after_moving(unit))
            && !self.shooter_stacked_in_city(uid)
            && unit.moves_left > 0.0
            && unit.attacks_left > 0
            && self.wdist(unit.pos, target) <= self.unit_attack_range(uid)
            && self.enemy_ranged_target_at(pid, target)
            && self.combat_target_visible_at(pid, target, visible, viewers)
            && self.unit_has_line_of_sight(uid, target)
            && !self.strike_blocked(uid, target)
    }

    /// A City Center has a land and a naval combat slot. Both occupants
    /// can fire, as in the two hits on a Frigate in the turn 83 port test.
    /// Keep the block when either slot is overfull, even if the shooter
    /// itself is alone in its slot. Based aircraft have their own capacity.
    pub fn shooter_stacked_in_city(&self, uid: u32) -> bool {
        let Some(unit) = self.units.get(&uid) else {
            return false;
        };
        if self.city_at(unit.pos).is_none() {
            return false;
        }
        let mut other_layer_occupied = false;
        for &other in self.unit_ids_at(unit.pos) {
            if other == uid {
                continue;
            }
            let peer = &self.units[&other];
            let spec = &self.rules.units[peer.kind];
            if peer.owner != unit.owner
                || spec.strength <= 0.0
                || spec.domain.as_deref() == Some("air")
            {
                continue;
            }
            if other_layer_occupied || self.shares_stacking_layer(unit.kind, peer.kind) {
                return true;
            }
            other_layer_occupied = true;
        }
        false
    }

    /// Whether the host refused exactly this strike earlier in the current
    /// turn. See `Game::blocked_strikes`: one refusal is enough — the host has
    /// already answered this (unit, target) pair for this turn, and asking it
    /// again in a later frame can only be refused again.
    /// League team planners avoid captures when they cannot ensure a required raze.
    pub fn strike_blocked(&self, uid: u32, target: Pos) -> bool {
        (!self.blocked_strikes.is_empty() && self.blocked_strikes.contains(&(uid, target)))
            || (self.planning_role == PlanningRole::Seat
                && self.base_ruleset.uses_bbg()
                && self.league_city_state_strike_spent(uid, target))
    }

    /// The host's own simulation of `uid` striking `target` this turn, if a
    /// `preview` order asked for it: `(attacker_strength, defender_strength,
    /// damage_to_attacker, damage_to_defender)`. `ranged` picks the
    /// RANGE_ATTACK answer over the melee one. See `Game::host_previews`.
    pub fn host_preview(
        &self,
        uid: u32,
        target: Pos,
        ranged: bool,
    ) -> Option<(f64, f64, i32, i32)> {
        let preview = self.host_previews.get(&(uid, target, ranged))?;
        Some((
            preview.attacker_strength,
            preview.defender_strength,
            preview.damage_to_attacker,
            preview.damage_to_defender,
        ))
    }

    fn ranged_defender_strength(&self, defender: &Unit, target: Pos, shooter: &Unit) -> f64 {
        let def_base = self.unit_strength(defender, true)
            + self.matchup_bonus(defender.id, shooter, false)
            + self.shot_defense_bonus(defender, shooter)
            + if self.rules.units[defender.kind].domain.as_deref() == Some("air") {
                0.0
            } else {
                self.tile_defense_bonus(target)
            }
            + self.vs_bonus(defender, shooter.owner);
        strength_in_a_blow(def_base, defender.hp)
    }

    /// A ranged target must be in current shared vision, and a stealthed unit
    /// on that tile must be detected by at least one of the direct viewers.
    /// Range-three indirect fire ignores terrain along the shooter's ray, but
    /// still requires a friendly spotter exactly as in Civ VI.
    /// Whether `pid` may legally fire at `pos` at all, against visibility
    /// frames the caller already holds. `do_ranged`, `do_attack` and
    /// `do_city_strike` each apply exactly this before a shot, so a controller
    /// that proposes a target without asking is proposing an order the engine
    /// will refuse. Hoist `player_vision_frame` and `visibility_viewers` once per
    /// unit and pass them in; the frames cannot move while no action is applied.
    pub(crate) fn combat_target_visible_at(
        &self,
        pid: usize,
        pos: Pos,
        visible: &TileBits,
        viewers: &BTreeSet<usize>,
    ) -> bool {
        self.target_visible_at(pid, pos, visible, viewers, &["military"])
    }

    /// [`Self::combat_target_visible_at`] for an air strike or a Priority Target, which a
    /// support unit can be the target of.
    pub(crate) fn strike_target_visible_at(
        &self,
        pid: usize,
        pos: Pos,
        visible: &TileBits,
        viewers: &BTreeSet<usize>,
    ) -> bool {
        self.target_visible_at(pid, pos, visible, viewers, &["military", "support"])
    }

    /// Whether `pid` sees `pos` and, on it, a city it is at war with or an enemy unit of one
    /// of the `classes` that can be the target. A Builder in plain sight is none: over a
    /// hidden Privateer it had a shot offered that nobody could fire, and gave the ship
    /// away (2026-12-27).
    fn target_visible_at(
        &self,
        pid: usize,
        pos: Pos,
        visible: &TileBits,
        viewers: &BTreeSet<usize>,
        classes: &[&str],
    ) -> bool {
        if !self.sees(visible, pos) {
            return false;
        }
        let hostile_city = self
            .city_at(pos)
            .or_else(|| self.defending_district_at(pos))
            .is_some_and(|city| {
                let owner = self.cities[&city].owner;
                owner != pid && self.is_at_war(pid, owner)
            });
        hostile_city
            || self.units.values().any(|unit| {
                let observed_pos = unit.air_patrol_pos.unwrap_or(unit.pos);
                observed_pos == pos
                    && unit.owner != pid
                    && self.is_at_war(pid, unit.owner)
                    && classes.contains(&self.rules.units[unit.kind].class.as_str())
                    && viewers
                        .iter()
                        .any(|viewer| self.unit_visible_to(unit.id, *viewer))
            })
    }

    pub(super) fn unit_currently_visible_to(&self, uid: u32, pid: usize) -> bool {
        let Some(unit) = self.units.get(&uid) else {
            return false;
        };
        let pos = unit.air_patrol_pos.unwrap_or(unit.pos);
        self.player_can_see(pid, pos)
            && self
                .visibility_viewers(pid)
                .iter()
                .any(|viewer| self.unit_visible_to(uid, *viewer))
    }

    #[inline]
    pub(super) fn own_unit_ref(&self, pid: usize, uid: u32) -> Result<&Unit, String> {
        match self.units.get(&uid) {
            Some(u) if u.owner == pid => Ok(u),
            _ => Err("not your unit".into()),
        }
    }

    pub(super) fn own_unit(&self, pid: usize, uid: u32) -> Result<Unit, String> {
        self.own_unit_ref(pid, uid).cloned()
    }

    pub(super) fn do_move(&mut self, pid: usize, uid: u32, to: Pos) -> Result<(), String> {
        self.do_move_step(pid, uid, to, true)
    }

    /// One hex of movement. `stopping` says whether the unit is arriving here
    /// or merely crossing on its way further along a path; see
    /// [`Game::can_move_step`]. Everything else about the step — cost, zone of
    /// control, carriers, linked escorts, capture — is identical either way.
    pub(super) fn do_move_step(
        &mut self,
        pid: usize,
        uid: u32,
        to: Pos,
        stopping: bool,
    ) -> Result<(), String> {
        let (moves_left, from, linked_to, kind) = {
            let u = self.own_unit_ref(pid, uid)?;
            (u.moves_left, u.pos, u.linked_to, u.kind)
        };
        if moves_left <= 0.0 {
            return Err("no moves left".into());
        }
        if self.formation_movement_locked_by_zoc(uid) {
            return Err("stopped by zone of control".into());
        }
        if self.wdist(from, to) > 1
            && !self.tunnels_join(&self.units[&uid], from, to)
            && self.airlift_destinations(pid, uid).contains(&to)
        {
            self.do_airlift(uid, to);
            return Ok(());
        }
        let Some(step_cost) = self.can_move_step_with_cost(uid, to, stopping, true) else {
            return Err("invalid move".into());
        };
        let cost = if self.unit_ids_at(to).is_empty() {
            step_cost
        } else {
            self.resolve_entered_units(uid, to);
            self.unit_step_cost(uid, from, to)
        };
        let passengers = if linked_to.is_some() && self.is_linked_leader(uid) {
            self.formation_of(uid).split_off(1)
        } else {
            Vec::new()
        };
        let carrier_aircraft: Vec<u32> = if kind == crate::name!("aircraft_carrier") {
            self.unit_ids_at(from)
                .iter()
                .filter(|other| {
                    **other != uid
                        && self.units[other].owner == pid
                        && self.rules.units[self.units[other].kind].domain.as_deref() == Some("air")
                })
                .copied()
                .collect()
        } else {
            Vec::new()
        };
        let was_embarked = self.is_embarked(&self.units[&uid]);
        let passengers: Vec<(u32, bool)> = passengers
            .into_iter()
            .map(|peer| (peer, self.is_embarked(&self.units[&peer])))
            .collect();
        let old_unit_sight = (pid == super::MIRRORED_SEAT
            && self.observed_by == Some(pid)
            && !self.host_observed.is_empty())
        .then(|| self.unit_visible_tiles(uid));
        self.units.update_in_place(&uid, |mu| {
            mu.fortified = false;
            mu.fortify_turns = 0;
            mu.acted = true;
            mu.moved = true;
        });
        self.relocate(uid, to);
        for aircraft in carrier_aircraft {
            self.relocate(aircraft, to);
        }
        for &(peer, peer_was_embarked) in &passengers {
            self.units.update_in_place(&peer, |passenger| {
                passenger.fortified = false;
                passenger.fortify_turns = 0;
            });
            self.relocate(peer, to);
            self.note_escorted_zone_entry(peer);
            let escort_speed = self.unit_shares_escort_movement(&self.units[&uid]);
            let peer_cost = if escort_speed {
                cost
            } else {
                self.unit_step_cost(peer, from, to)
            };
            let peer_now_embarked = self.is_embarked(&self.units[&peer]);
            let peer_preclamp = peer_was_embarked != peer_now_embarked
                && !self.unit_ignores_embark_disembark_cost(&self.units[&peer]);
            let peer_moves = if peer_preclamp {
                let dest_max = self.unit_max_moves(peer);
                (self.units[&peer].moves_left.min(dest_max) - peer_cost).max(0.0)
            } else {
                let peer_rem = (self.units[&peer].moves_left - peer_cost).max(0.0);
                if peer_rem > 0.0 || !self.unit_max_moves_positive_fast(peer) {
                    peer_rem.min(self.unit_max_moves(peer))
                } else {
                    0.0
                }
            };
            self.units.update_in_place(&peer, |passenger| {
                passenger.moves_left = peer_moves;
                passenger.acted = true;
                passenger.moved = true;
            });
        }
        if let Some(old_sight) = old_unit_sight {
            // `host_observed` holds the frame-opening `IsVisible` union. Once a
            // unit sails or marches away from ground only it was spotting (e.g.
            // a Battleship moving from dist 1 to dist 3 with BaseSightRange=2,
            // `Base/Assets/Gameplay/Data/Units.xml`), those tiles fall back into
            // fog of war and cannot remain valid ranged targets in this frame.
            let new_sight = self.unit_visible_tiles(uid);
            let candidates: Vec<Pos> = old_sight
                .into_iter()
                .filter(|pos| !new_sight.contains(pos) && self.host_observed.contains(pos))
                .collect();
            if !candidates.is_empty() {
                let derived = self.with_tls_height_field(None, |heights| {
                    self.with_visibility_viewers(pid, |viewers| {
                        let mut iter = viewers.iter().copied();
                        let Some(first) = iter.next() else {
                            return TileBits::with_capacity(self.map.tiles.len());
                        };
                        let mut vis = self.base_player_visibility(heights, first);
                        for viewer in iter {
                            self.union_base_player_visibility(&mut vis, heights, viewer);
                        }
                        vis
                    })
                });
                let lost: Vec<Pos> = candidates
                    .into_iter()
                    .filter(|pos| {
                        self.map
                            .tiles
                            .index_of(*pos)
                            .is_none_or(|idx| !derived.contains(idx))
                    })
                    .collect();
                if !lost.is_empty() {
                    let observed = Arc::make_mut(&mut self.host_observed);
                    // Keep the unit's current tile in `host_observed` so live-board
                    // checks (`!g.host_observed.is_empty()`) never flip to false.
                    observed.insert(to);
                    for pos in lost {
                        if pos != to {
                            observed.remove(&pos);
                        }
                    }
                }
            }
        }
        let now_embarked = self.is_embarked(&self.units[&uid]);
        let preclamp_embark = was_embarked != now_embarked
            && !self.unit_ignores_embark_disembark_cost(&self.units[&uid]);
        let new_moves = if preclamp_embark {
            // Civ VI clamps a unit's remaining movement to the destination
            // domain's max allowance before deducting embark/disembark cost
            // (measured 327/327 embarks, 274/278 disembarks across 5 live games;
            // `GlobalParameters.xml:402` `MOVEMENT_EMBARK_COST = 2`).
            let dest_max = self.unit_max_moves(uid);
            (self.units[&uid].moves_left.min(dest_max) - cost).max(0.0)
        } else {
            let rem = (self.units[&uid].moves_left - cost).max(0.0);
            if rem > 0.0 || !self.unit_max_moves_positive_fast(uid) {
                rem.min(self.unit_max_moves(uid))
            } else {
                0.0
            }
        };
        self.units.update_in_place(&uid, |mu| {
            mu.moves_left = new_moves;
        });
        if self.formation_enters_enemy_zoc(uid, to) {
            // A linked formation stops when any member is affected. Apply
            // class-specific movement loss to all of them so a passenger
            // cannot unlink and act after being dragged into ZOC.
            self.stop_unit_by_zoc(uid);
            for &(peer, _) in &passengers {
                self.stop_unit_by_zoc(peer);
            }
        }
        self.maybe_clear_camp(uid);
        self.maybe_goody_hut(uid);
        self.collect_pilgrim_charges(uid);
        self.record_move_step_adjacent(pid, uid, from, to);
        self.leave_the_triangle(uid);
        Ok(())
    }

    /// Pilgrim: "Gains 3 extra spreads when moving adjacent to a natural
    /// wonder for the first time." Until then the promotion is worth nothing.
    fn collect_pilgrim_charges(&mut self, uid: u32) {
        let Some(unit) = self
            .units
            .get(&uid)
            .filter(|unit| unit.religion.is_some() && !unit.promotions.is_empty())
        else {
            return;
        };
        let charges = self.promotion_effect(unit, crate::name!("natural_wonder_charges"));
        if charges <= 0.0
            || !self
                .nbrs(unit.pos)
                .into_iter()
                .filter_map(|pos| self.map.get(pos))
                .any(|tile| self.tile_is_natural_wonder(tile))
        {
            return;
        }
        let (owner, key) = (unit.owner, format!("pilgrim_charges:{uid}"));
        if self.players[owner].counters.insert(key, 1).is_none() {
            self.units.get_mut(&uid).unwrap().charges += charges as i32;
        }
    }

    /// Chain one executed step onto the walked-route ledger. Consecutive steps
    /// of one unit in one turn extend a single trail, so a whole `MoveTo`
    /// reads as one route however many `do_move` calls carried it out.
    pub(super) fn record_move_step(&mut self, pid: usize, uid: u32, from: Pos, to: Pos) {
        // Only a walked, adjacent hop belongs on a route. `do_move`'s airlift
        // branch returns before recording, and this keeps any future
        // teleport-style relocation from drawing as a march across the map.
        if self.wdist(from, to) != 1 {
            return;
        }
        self.record_move_step_adjacent(pid, uid, from, to);
    }

    fn record_move_step_adjacent(&mut self, pid: usize, uid: u32, from: Pos, to: Pos) {
        if self.planning_role == PlanningRole::Seat {
            return;
        }
        let trails = self.chronicle.unit_move_trails_mut();
        if let Some(last) = trails.last_mut() {
            if last.unit == uid && last.turn == self.turn && last.path.last() == Some(&from) {
                last.path.push(to);
                return;
            }
        }
        trails.push(UnitMoveTrail {
            unit: uid,
            owner: pid,
            turn: self.turn,
            path: vec![from, to],
        });
        // A client draws the last few turns of this list; the whole walking
        // history of a long game is not worth carrying in every frame.
        const TRAILS_KEPT: usize = 512;
        while trails.len() > TRAILS_KEPT {
            trails.pop_front();
        }
    }

    pub(crate) fn tile_defense_bonus(&self, pos: Pos) -> f64 {
        struct TileDefenseRules {
            feature: Vec<f64>,
            wonder: Vec<f64>,
            improvement: Vec<f64>,
        }
        thread_local! {
            static TABLES: PerRules<Rc<TileDefenseRules>> = const { PerRules::new() };
        }
        /// What each name adds, by its id, as far as the last that adds any.
        fn by_id(defenses: impl Iterator<Item = (Name, f64)>) -> Vec<f64> {
            let mut table = Vec::new();
            for (name, defense) in defenses.filter(|(_, defense)| *defense != 0.0) {
                let id = name.id() as usize;
                if id >= table.len() {
                    table.resize(id + 1, 0.0);
                }
                table[id] = defense;
            }
            table
        }
        let t = &self.map.tiles[&pos];
        let mut bonus = if t.hills { 3.0 } else { 0.0 };
        let imp = if t.pillaged { None } else { t.improvement };
        if t.feature.is_some() || t.wonder.is_some() || imp.is_some() {
            let table =
                TABLES.with(|kept| {
                    kept.get(&self.rules, |rules| {
                        let wonder = crate::name!("defense");
                        Rc::new(TileDefenseRules {
                            feature: by_id(rules.features.iter().map(|(n, s)| (*n, s.defense))),
                            wonder: by_id(
                                rules
                                    .wonders
                                    .iter()
                                    .map(|(n, s)| (*n, s.effects.get_name(wonder).unwrap_or(0.0))),
                            ),
                            improvement: by_id(rules.improvements.iter().map(|(n, s)| {
                                (*n, s.effects.get("defense").copied().unwrap_or(0.0))
                            })),
                        })
                    })
                });
            let of = |table: &[f64], name: Option<Name>| {
                name.and_then(|name| table.get(name.id() as usize).copied())
                    .unwrap_or(0.0)
            };
            bonus += of(&table.feature, t.feature);
            // The Alhambra and Mont St. Michel serve as Forts.
            bonus += of(&table.wonder, t.wonder);
            bonus += of(&table.improvement, imp);
        }
        #[cfg(debug_assertions)]
        {
            let mut expected = 0.0;
            if t.hills {
                expected += 3.0;
            }
            expected += t
                .feature
                .and_then(|feature| self.rules.features.get_interned(feature))
                .map(|spec| spec.defense)
                .unwrap_or(0.0);
            expected += t
                .wonder
                .and_then(|wonder| {
                    self.rules.wonders[wonder]
                        .effects
                        .get_name(crate::name!("defense"))
                })
                .unwrap_or(0.0);
            if !t.pillaged {
                expected += t
                    .improvement
                    .as_deref()
                    .and_then(|improvement| self.rules.improvements.get(improvement))
                    .and_then(|improvement| improvement.effects.get("defense"))
                    .copied()
                    .unwrap_or(0.0);
            }
            debug_assert_eq!(bonus.to_bits(), expected.to_bits());
        }
        bonus
    }

    /// What an edge in Diplomatic Visibility is worth in a fight: 3 a level.
    ///
    /// Between major civilizations only: in 2,292 logged blows on barbarians,
    /// Free Cities and city-states the host named it in none.
    pub(in crate::game) fn visibility_combat_bonus(&self, owner: usize, opponent: usize) -> f64 {
        let major = |pid: usize| {
            let player = &self.players[pid];
            player.is_major()
        };
        if !major(owner) || !major(opponent) {
            return 0.0;
        }
        // Expansion1_Civilizations_Major.xml:186-187,636-643: Ortoo adds
        // another Amount=3, DeltaWithOpponent=true modifier to the major
        // civilization's ordinary +3. It belongs to Mongolia, including
        // Kublai, rather than to Genghis's cavalry-only leader ability.
        let per_level = if self.owns_civ_unique(owner, "Mongolia") {
            6.0
        } else {
            3.0
        };
        per_level
            * (self.diplomatic_visibility(owner, opponent)
                - self.diplomatic_visibility(opponent, owner))
            .max(0.0)
    }

    /// Melee attacks pay the movement cost of entering the defender's tile.
    /// As with ordinary movement, a unit that has all of its Movement may
    /// always perform one attack even when the terrain costs more than its
    /// maximum Movement.
    /// This is also the exact movement preflight for an `AdvancedAi` melee
    /// candidate, so its tactical evaluator does not price a strike the game
    /// will reject for an expensive terrain or river entry.
    pub(crate) fn can_pay_melee_entry(&self, uid: u32, target: Pos) -> bool {
        let u = &self.units[&uid];
        if !self.map.tiles.contains_key(&target) {
            return false;
        }
        if !self.unit_can_cross_cliff(uid, u.pos, target) {
            return false;
        }
        u.moves_left >= self.unit_max_moves(uid)
            || u.moves_left >= self.unit_step_cost(uid, u.pos, target)
    }

    /// Whether `unit` may enter `target`'s political borders to execute a
    /// melee strike.
    ///
    /// Civ VI (`Base/Assets/UI/Civ6Common.lua:152-163`) resolves melee combat
    /// through `UNITOPERATION_MOVE_TO` with `UnitOperationMoveModifiers.ATTACK`,
    /// so a military unit cannot melee-attack a hostile third party (such as a
    /// Barbarian ship) standing inside closed neutral borders without Open
    /// Borders or a border-ignoring capability. At war with the plot's owner,
    /// `unit_has_territory_access` returns `true`.
    pub(crate) fn melee_target_territory_open(&self, unit: &Unit, target: Pos) -> bool {
        let Some(tile) = self.map.get(target) else {
            return false;
        };
        match tile.owner_city.and_then(|cid| self.cities.owner_of(cid)) {
            Some(owner) => owner == unit.owner || self.unit_has_territory_access(unit, owner),
            None => {
                !(self.closed_borders_bind(unit.owner)
                    && self.closed_borders.contains(&target)
                    && !self.unit_ignores_closed_borders(unit))
            }
        }
    }

    pub(super) fn consume_unit_attack(&mut self, uid: u32) {
        let move_after = self.moves_after_attacking(&self.units[&uid]);
        let unit = self.units.get_mut(&uid).unwrap();
        unit.attacks_left = (unit.attacks_left - 1).max(0);
        if unit.attacks_left == 0 && !move_after {
            unit.moves_left = 0.0;
        }
        unit.fortified = false;
        unit.fortify_turns = 0;
        unit.acted = true;
    }

    /// Apply one unit's damage to another and credit only health really lost.
    ///
    /// Combat rolls are allowed to exceed the target's remaining health so
    /// the existing death checks can continue to read `hp <= 0`. Lifetime
    /// output is an economic measurement, though, and must not count that
    /// overkill. Keeping the subtraction and the credit in one helper also
    /// prevents melee counter-damage, interceptions, and ranged attacks from
    /// drifting into different definitions of "damage dealt".
    pub(super) fn apply_unit_damage(&mut self, attacker: u32, defender: u32, rolled: i32) {
        let rolled = rolled.max(0);
        let actual = self.units[&defender].hp.max(0).min(rolled) as u64;
        self.units.get_mut(&defender).unwrap().hp -= rolled;
        if let Some(unit) = self.units.get_mut(&attacker) {
            unit.damage_dealt = unit.damage_dealt.saturating_add(actual);
        }
    }

    /// Shipped Civ VI `Units.xml` / `Expansion2_Units.xml`: civilians carrying
    /// `CanRetreatWhenCaptured="True"` (`UNIT_ROCK_BAND`, `UNIT_ARCHAEOLOGIST`,
    /// `UNIT_NATURALIST`) retreat to their owner's nearest friendly city rather
    /// than being captured or destroyed when a hostile military unit enters
    /// their tile.
    pub(super) fn unit_retreats_when_captured(kind: &str) -> bool {
        matches!(
            kind,
            "rock_band"
                | "archaeologist"
                | "naturalist"
                | "great_general"
                | "great_admiral"
                | "great_diplomat"
                | "comandante_general"
        )
    }

    /// Nearest friendly city center (or open adjacent plot around a friendly
    /// city when every friendly center's civilian layer is full) for a
    /// `CanRetreatWhenCaptured` civilian pushed off `captor_pos`.
    fn retreat_destination_for_captured_unit(&self, uid: u32, captor_pos: Pos) -> Option<Pos> {
        let unit = self.units.get(&uid)?;
        let owner = unit.owner;
        let can_land = |pos: Pos| -> bool {
            if pos == captor_pos
                || !self.map.tiles.contains_key(&pos)
                || !self.unit_can_traverse(uid, pos)
            {
                return false;
            }
            if self
                .city_at(pos)
                .is_some_and(|cid| self.cities[&cid].owner != owner)
                || self
                    .defending_district_at(pos)
                    .is_some_and(|cid| self.cities[&cid].owner != owner)
            {
                return false;
            }
            if self.great_person_plots.contains_key(&pos) {
                return false;
            }
            self.unit_ids_at(pos).iter().all(|&other_id| {
                if other_id == uid {
                    return true;
                }
                let other = &self.units[&other_id];
                let other_spec = &self.rules.units[other.kind];
                if other_spec.domain.as_deref() == Some("air") || other_spec.class == "religious" {
                    return true;
                }
                if other.owner != owner {
                    return false;
                }
                !self.shares_stacking_layer(unit.kind, other.kind)
            })
        };
        let mut friendly_cities: Vec<(i32, u32, Pos)> = self
            .cities
            .values()
            .filter(|city| city.owner == owner)
            .map(|city| (self.wdist(captor_pos, city.pos), city.id, city.pos))
            .collect();
        friendly_cities.sort_unstable();
        for &(_, _, city_pos) in &friendly_cities {
            if can_land(city_pos) {
                return Some(city_pos);
            }
        }
        for &(_, _, city_pos) in &friendly_cities {
            let mut candidates: Vec<(u8, i32, Pos)> = self
                .nbrs(city_pos)
                .into_iter()
                .filter(|&pos| {
                    let territory = self.territory_owner_at(pos);
                    territory.is_none_or(|t| t == owner || !self.is_at_war(owner, t))
                        && can_land(pos)
                })
                .map(|pos| {
                    let rank = match self.territory_owner_at(pos) {
                        Some(t) if t == owner => 0,
                        None => 1,
                        Some(_) => 2,
                    };
                    (rank, self.wdist(captor_pos, pos), pos)
                })
                .collect();
            candidates.sort_unstable();
            if let Some(&(_, _, dest)) = candidates.first() {
                return Some(dest);
            }
        }
        None
    }

    /// Send a civilian that `CanRetreatWhenCaptured` home from `captor_pos`, its
    /// turn over. False for any other unit, and when it has nowhere to go.
    pub(super) fn retreats_from_captor(&mut self, uid: u32, captor_pos: Pos) -> bool {
        if !Self::unit_retreats_when_captured(self.units[&uid].kind.as_str()) {
            return false;
        }
        let Some(dest) = self.retreat_destination_for_captured_unit(uid, captor_pos) else {
            return false;
        };
        self.unlink(uid);
        self.relocate(uid, dest);
        self.units.update_in_place(&uid, |unit| {
            unit.moves_left = 0.0;
            unit.acted = true;
            unit.moved = true;
            unit.fortified = false;
            unit.fortify_turns = 0;
        });
        true
    }

    /// `UnitCaptures` names two units: a Settler and a Builder change sides.
    fn unit_is_taken_alive(kind: &str) -> bool {
        matches!(kind, "builder" | "settler")
    }

    /// Whether what `owner` takes belongs on the barbarians' raid ledger. Free Cities
    /// carry `is_barbarian` too, and only the true barbarian seat's takings do.
    fn takes_for_the_camps(&self, owner: usize) -> bool {
        self.players[owner].is_barbarian && !self.players[owner].is_free_city
    }

    /// The Settler or Builder `oid` changes sides to `owner`. It has no Movement left:
    /// 467 of 470 logged ones seen on the turn they were taken had none (`36b514`).
    fn take_alive(&mut self, owner: usize, oid: u32) {
        let (old, kind) = (self.units[&oid].owner, self.units[&oid].kind);
        if self.takes_for_the_camps(owner) {
            bump(&mut self.players[old], "civilians_lost_to_barbarians");
            // `lost_to_barbarians:settler` / `:builder`: the live ladder's
            // `settlers_captured` column, counted natively, so a screen can be set beside
            // the live seat's 0.61 settlers a Deity game (2026-12).
            bump(
                &mut self.players[old],
                &format!("lost_to_barbarians:{kind}"),
            );
        }
        // `captured:settler` / `captured:builder`: how many of each this seat has taken
        // from a rival by entering their tile; `rescued:*` is the same take from a
        // barbarian that had taken it first. An evaluator row can say whether a raid ever
        // paid, not only that it was declared.
        let key = if self.players[old].is_barbarian {
            "rescued"
        } else {
            "captured"
        };
        bump(&mut self.players[owner], &format!("{key}:{kind}"));
        self.tally_combat_death(owner, oid);
        self.transfer_unit_owner(oid, owner);
        self.units.update_in_place(&oid, |unit| {
            unit.moves_left = 0.0;
            unit.acted = true;
        });
    }

    /// `oid`, unarmed, is destroyed by a unit of `owner`'s that came upon it.
    fn lose_to_captor(&mut self, owner: usize, oid: u32) {
        let old = self.units[&oid].owner;
        if self.takes_for_the_camps(owner) {
            bump(&mut self.players[old], "civilians_lost_to_barbarians");
        }
        self.tally_combat_death(owner, oid);
        self.remove_unit(oid);
    }

    /// Resolve undefended units when a combat unit enters their tile.
    /// Settlers and Builders are captured; `CanRetreatWhenCaptured` civilians
    /// (`UNIT_ROCK_BAND`, `UNIT_ARCHAEOLOGIST`, `UNIT_NATURALIST`) retreat to
    /// their owner's nearest friendly city; Traders and support units are
    /// destroyed. Religious units are neither automatically captured nor
    /// destroyed (they use theological combat/Condemn Heretic instead).
    /// Only units we are at war with are taken: a peaceful one may be crossed,
    /// and a peaceful Trader's tile shared.
    pub(super) fn resolve_entered_units(&mut self, uid: u32, pos: Pos) {
        if self.unit_ids_at(pos).is_empty() {
            return;
        }
        let unit = &self.units[&uid];
        let owner = unit.owner;
        let mover_spec = &self.rules.units[unit.kind];
        if mover_spec.class != "military" {
            return;
        }
        if !self
            .unit_ids_at(pos)
            .iter()
            .any(|&oid| oid != uid && self.units[&oid].owner != owner)
        {
            return;
        }
        // An embarked unit takes nobody. A Giant Death Robot never embarks.
        if self.unit_is_embarked_at(unit, pos) {
            return;
        }
        let mut affected_owners = BTreeSet::new();
        for oid in self.units_at(pos) {
            if oid == uid || !self.is_at_war(owner, self.units[&oid].owner) {
                continue;
            }
            let kind = self.units[&oid].kind;
            let class = self.rules.units[kind].class.as_str();
            let old = self.units[&oid].owner;
            if Self::unit_is_taken_alive(kind.as_str()) {
                affected_owners.insert(old);
                self.take_alive(owner, oid);
            } else if matches!(class, "civilian" | "support")
                && !self.retreats_from_captor(oid, pos)
            {
                affected_owners.insert(old);
                self.lose_to_captor(owner, oid);
            }
        }
        for old in affected_owners {
            self.on_unit_lost(old);
        }
    }

    pub(super) fn do_found_city(&mut self, pid: usize, uid: u32) -> Result<(), String> {
        let u = self.own_unit(pid, uid)?;
        if u.kind != "settler" {
            return Err("only settlers found cities".into());
        }
        // Nobody founds a city on a battlefield. No Tactics seat is dropped
        // in with a Settler, so this is the rule stated where it can be
        // relied on rather than left as a property of the opening roster: a
        // Settler that reached an arena some other way still does not turn
        // the battle into a Civ game.
        if self.is_arena() {
            return Err("no cities are founded on a battlefield".into());
        }
        if self.players[pid].is_barbarian {
            return Err("barbarians do not found cities".into());
        }
        if self.players[pid].is_minor {
            return Err("city-states do not found cities".into());
        }
        // Civilization VI refuses FOUND_CITY from a Settler with no movement
        // left, the same rule `do_improve` applies to a Builder. Every live
        // `found_refused` with `moves: 0` is this: a step that cost the whole
        // allowance (hills, a river crossing) and a found planned behind it on
        // the same turn (open3-fortify p3 t16, queue1-floor p1 t23, 2026-11-28).
        // `can_found_city` stays a question about the plot.
        if u.moves_left <= 0.0 {
            return Err("a Settler with no movement left cannot found".into());
        }
        if !self.can_found_city(uid) {
            return Err("cannot found city here".into());
        }
        if self.policy_effect(pid, crate::name!("no_settling")) > 0.0 {
            return Err("Isolationism forbids settling new cities".into());
        }
        let cid = self.found_city_for(pid, u.pos, None);
        self.note_league_settlement(cid);
        self.break_promises_on_settlement(pid, self.cities[&cid].pos);
        if self.empire_building_sum(pid, |building| {
            building
                .effects
                .get("free_builder_new_city")
                .copied()
                .unwrap_or(0.0)
        }) > 0.0
        {
            self.place_new_unit("builder", pid, self.cities[&cid].pos);
        }
        self.new_city_gifts(pid, cid);
        self.remove_unit(uid);
        self.start_units_with_a_city(pid, self.cities[&cid].pos);
        self.grant_nihithaw_trader(pid);
        Ok(())
    }

    pub(super) fn feature_removal_unlocked(&self, pid: usize, feature: &str) -> bool {
        match feature {
            "forest" => self.tree_effect(pid, "chop_woods") > 0.0,
            "jungle" => self.tree_effect(pid, "chop_rainforest") > 0.0,
            "marsh" => self.tree_effect(pid, "clear_marsh") > 0.0,
            _ => true,
        }
    }

    pub(crate) fn builder_operations(&self, pid: usize, pos: Pos) -> Vec<String> {
        if self.blocked_improvement_sites.contains(&pos) {
            return vec![];
        }
        let Some(tile) = self.map.get(pos) else {
            return vec![];
        };
        if tile
            .owner_city
            .and_then(|cid| self.cities.get(&cid))
            .is_none_or(|city| city.owner != pid)
            || tile.district.is_some()
            || tile.is_a_building_site()
            || tile.wonder.is_some()
            || self.city_at(pos).is_some()
            // The host will not clear or harvest under an improvement. Across
            // 70 live logs (2026-11-10), all 81 orders to chop or clear an
            // improved tile failed (43 of them forests under Lumber Mills),
            // as did 32 of 33 harvests. Each one spent a planned Builder turn.
            || tile.improvement.is_some()
        {
            return vec![];
        }
        let mut operations = Vec::new();
        match tile.feature.as_deref() {
            Some("forest")
                if self.tree_effect(pid, "chop_woods") > 0.0
                    && !self.congress_effect_active("deforestation_treaty", "A", "forest") =>
            {
                operations.push("chop_woods".to_string())
            }
            Some("jungle")
                if self.tree_effect(pid, "chop_rainforest") > 0.0
                    && !self.congress_effect_active("deforestation_treaty", "A", "jungle") =>
            {
                operations.push("chop_rainforest".to_string())
            }
            Some("marsh")
                if self.tree_effect(pid, "clear_marsh") > 0.0
                    && !self.congress_effect_active("deforestation_treaty", "A", "marsh") =>
            {
                operations.push("clear_marsh".to_string())
            }
            _ => {}
        }
        if let Some(resource) = tile.resource.as_deref() {
            // Only the resources with a shipped Resource_Harvests row can be
            // harvested, each from its own technology on.
            if let Some(harvest) = self
                .rules
                .resources
                .get(resource)
                .and_then(|spec| spec.harvest.as_ref())
            {
                if harvest
                    .tech
                    .as_deref()
                    .is_none_or(|tech| self.players[pid].techs.contains(&Name::new(tech)))
                    // Mana: `TRAIT_MAORI_PREVENT_HARVEST`.
                    && !self.has_ability(pid, "mana")
                {
                    operations.push("harvest_resource".to_string());
                }
            }
        }
        if tile.feature.is_none()
            && tile.resource.is_none()
            && matches!(tile.terrain.as_str(), "grassland" | "plains" | "tundra")
            && self.knows_how_to_plant_woods(pid)
        {
            operations.push("plant_woods".to_string());
        }
        // Clearing uses Action::Improve too. Respect the same host exclusions
        // as ordinary improvements, before a planner spends the unit's turn.
        if let Some(refused) = self.blocked_improvements.get(&pos) {
            operations.retain(|operation| !refused.contains(&Name::new(operation)));
        }
        operations
    }

    /// Conservation, or `TRAIT_PLANT_MEDIEVAL_WOODS` with Medieval Faires. The game asks
    /// the same before it adds the Appeal of old-growth Woods (`Features.AddCivic`).
    pub(in crate::game) fn knows_how_to_plant_woods(&self, pid: usize) -> bool {
        self.tree_effect(pid, "plant_woods") > 0.0
            || (self.has_ability(pid, "nine_dragon_river_delta")
                && self.players[pid]
                    .civics
                    .contains(&crate::name!("medieval_faires")))
    }

    /// What a feature removal or a harvest of `base` pays before any bonus: ten times
    /// as much with a whole tree known as with none, cut to a whole number before and
    /// after the game speed.
    ///
    /// The tree is the farther advanced of the two, as for a district's price. Where the
    /// two rules part, 27 of our logged clearings in 700 games fit this one and none
    /// the combined share of both trees that stood here until 2026-12-26.
    pub(crate) fn builder_harvest_base(&self, pid: usize, base: f64) -> f64 {
        let grown = (base * (100.0 + 9.0 * self.game_progress_percent(pid)) / 100.0).floor();
        self.game_speed.scale(grown).floor()
    }

    /// What [`Self::do_builder_operation`] would pay for `operation` on `pos`,
    /// as `(yield type, amount)` rows.
    ///
    /// The executor calls this, so an agent that prices a chop before ordering
    /// one reads the number it is actually going to be paid. Keeping the two
    /// on one function is the point: a separate estimate in the controller is
    /// free to drift from the rule, and would drift silently.
    ///
    /// Shipped bases: `Feature_Removes` (Forest 20 Production, Jungle 10
    /// Production + 10 Food, Marsh 20 Food) and `Resource_Harvests`, both read
    /// out of `data/*.json`. They grow by [`Self::builder_harvest_base`],
    /// Magnus' `harvest_pct` applies to removals and harvests alike, Production
    /// takes the production bonus of the item the owning city is building,
    /// and the host rounds the result down.
    pub(crate) fn builder_operation_payout(
        &self,
        pid: usize,
        pos: Pos,
        operation: &str,
    ) -> Vec<(String, f64)> {
        let Some(tile) = self.map.get(pos) else {
            return Vec::new();
        };
        let Some(cid) = tile.owner_city else {
            return Vec::new();
        };
        let governor = 1.0 + self.governor_effect(pid, cid, crate::name!("harvest_pct")) / 100.0;
        // The host pays a clearing's Production at the production bonus of
        // whatever the owning city is building. Measured on live Deity games,
        // 2026-11-09/10: with no card a Forest paid exactly the plain rule (5
        // of 5), and a Forest cleared into a Settler under Colonization paid
        // 27 to 30 where the plain rule gives 19 to 20. Food and Gold carry no
        // such bonus.
        let item_bonus = self
            .cities
            .get(&cid)
            .map_or(1.0, |city| {
                self.item_prod_mult(pid, cid, city.queue.first())
            })
            .max(0.0);
        let pay = |yield_type: &str, base: f64| {
            let bonus = if yield_type == "production" {
                item_bonus
            } else {
                1.0
            };
            (self.builder_harvest_base(pid, base) * governor * bonus).floor()
        };
        let mut paid = match operation {
            // "No yield from removing second-growth": the tile remembers a planting.
            "chop_woods" | "chop_rainforest" | "clear_marsh" if tile.second_growth => Vec::new(),
            "chop_woods" | "chop_rainforest" | "clear_marsh" => tile
                .feature
                .as_deref()
                .and_then(|feature| self.rules.features.get(feature))
                .map(|spec| {
                    spec.chop
                        .iter()
                        .map(|(yield_type, base)| (yield_type.clone(), pay(yield_type, *base)))
                        .collect()
                })
                .unwrap_or_default(),
            "harvest_resource" => tile
                .resource
                .as_deref()
                .and_then(|resource| self.rules.resources.get(resource))
                .and_then(|spec| spec.harvest.as_ref())
                .map(|harvest| {
                    vec![(
                        harvest.yield_type.clone(),
                        pay(&harvest.yield_type, harvest.amount),
                    )]
                })
                .unwrap_or_default(),
            _ => Vec::new(),
        };
        // Goddess of the Harvest, before Gathering Storm: as much Faith again.
        let faith_pct = self.pantheon_effect(pid, crate::name!("harvest_faith_pct"));
        if faith_pct != 0.0 && !paid.is_empty() {
            let total: f64 = paid.iter().map(|(_, amount)| amount).sum();
            paid.push(("faith".to_string(), (total * faith_pct / 100.0).floor()));
        }
        paid
    }

    pub(super) fn do_builder_operation(
        &mut self,
        pid: usize,
        uid: u32,
        operation: &str,
    ) -> Result<(), String> {
        let unit = self.own_unit(pid, uid)?;
        let offered = self.land_operations(pid, &unit);
        if !offered.iter().any(|candidate| candidate == operation) {
            return Err("the unit cannot perform that operation".into());
        }
        let cid = self.map.tiles[&unit.pos].owner_city.unwrap();
        let removed_feature = self.map.tiles[&unit.pos].feature;
        // ⭐ ONE RULE, TWO READERS. The payout is computed by the same
        // function an agent prices the operation with, so a controller that
        // chooses to chop cannot be reading a different number from the one
        // this pays. See `builder_operation_payout`.
        let payouts = self.builder_operation_payout(pid, unit.pos, operation);
        match operation {
            "chop_woods" | "chop_rainforest" | "clear_marsh" => {
                if removed_feature.is_none() {
                    return Err("no feature to clear".into());
                }
                self.map.tiles.get_mut(&unit.pos).unwrap().feature = None;
            }
            "plant_woods" => {
                let tile = self.map.tiles.get_mut(&unit.pos).unwrap();
                tile.feature = Some(crate::name!("forest"));
                tile.second_growth = true;
            }
            "harvest_resource" => {
                // `builder_operations` only offers this on a resource with a
                // shipped `Resource_Harvests` row whose technology is in hand,
                // and the gate above proves this operation came from it.
                self.map.tiles.get_mut(&unit.pos).unwrap().resource = None;
            }
            _ => return Err("unknown builder operation".into()),
        }
        let payouts_total: f64 = payouts.iter().map(|(_, amount)| *amount).sum();
        // EXPERIMENT: the Production clearings paid into each space project.
        if let Some(Item::Project { project }) = self.cities[&cid].queue.first() {
            let paid = (payouts.iter())
                .filter(|(kind, _)| kind == "production")
                .map(|(_, amount)| *amount as i64)
                .sum::<i64>();
            let told = format!("exp_chopped_{project}");
            *self.players[pid].counters.entry(told).or_insert(0) += paid;
        }
        for (yield_type, amount) in payouts {
            match yield_type.as_str() {
                "production" => self.cities.get_mut(&cid).unwrap().production += amount,
                "gold" => self.players[pid].gold += amount,
                "faith" => self.players[pid].faith += amount,
                _ => self.bank_city_food(cid, amount),
            }
        }
        if removed_feature.as_deref().is_some_and(|feature| {
            self.congress_effect_active("deforestation_treaty", "B", feature)
        }) && matches!(operation, "chop_woods" | "chop_rainforest" | "clear_marsh")
        {
            self.players[pid].gold += payouts_total;
        }
        let builder = self.units.get_mut(&uid).unwrap();
        builder.charges -= 1;
        builder.moves_left = 0.0;
        builder.acted = true;
        if builder.charges <= 0 && self.rules.units[&unit.kind].class != "military" {
            self.remove_unit(uid);
        }
        Ok(())
    }

    pub(super) fn do_improve(&mut self, pid: usize, uid: u32, imp: &str) -> Result<(), String> {
        if matches!(
            imp,
            "chop_woods" | "chop_rainforest" | "clear_marsh" | "harvest_resource" | "plant_woods"
        ) {
            return self.do_builder_operation(pid, uid, imp);
        }
        let Some(spec) = self.rules.improvements.get(imp) else {
            return Err("no such improvement".into());
        };
        if spec.build_on_adjacent_plot {
            return Err("that improvement is built from an adjacent tile".into());
        }
        let at = self.own_unit(pid, uid)?.pos;
        self.build_improvement_at(pid, uid, imp, at)
    }

    /// `BuildOnAdjacentPlot`: the unit works the peak from a tile beside it.
    pub(super) fn do_improve_beside(
        &mut self,
        pid: usize,
        uid: u32,
        improvement: Name,
        pos: Pos,
    ) -> Result<(), String> {
        let from = self.own_unit(pid, uid)?.pos;
        if !self
            .rules
            .improvements
            .get_interned(improvement)
            .is_some_and(|spec| spec.build_on_adjacent_plot)
        {
            return Err("that improvement is built on the unit's own tile".into());
        }
        if self.wdist(from, pos) != 1 {
            return Err("the unit must stand beside the tile".into());
        }
        self.build_improvement_at(pid, uid, improvement.as_str(), pos)
    }

    /// BBG moved Nalanda's reward from the suzerain to a permanent,
    /// once-per-player GameModifier. Its trigger is owning a Mahavihara,
    /// including one gained with the land. Losing the last one, even across
    /// a save and reload, does not reset it. The host pays its own grants.
    pub(super) fn first_mahavihara_technology(&mut self, pid: usize, at: Pos) {
        if self.base_ruleset.uses_bbg()
            && (!self.players[pid].is_major()
                || !self.host_observed.is_empty()
                || self.players[pid]
                    .counters
                    .insert("first_mahavihara".to_owned(), 1)
                    .is_some())
        {
            return;
        }
        let technologies = self.rules.improvements["mahavihara"]
            .effects
            .get("first_build_random_tech")
            .copied()
            .unwrap_or(0.0) as usize;
        if technologies > 0 {
            self.complete_random_nodes(pid, technologies, true);
            self.note(
                pid,
                "Science",
                "Nalanda's first Mahavihara granted a random technology",
                Some(at),
            );
        }
    }

    fn build_improvement_at(
        &mut self,
        pid: usize,
        uid: u32,
        imp: &str,
        at: Pos,
    ) -> Result<(), String> {
        let u = self.own_unit(pid, uid)?;
        let can_build = (u.kind == "builder" && self.rules.improvements[imp].builder_buildable)
            || self.rules.units[u.kind]
                .builds
                .iter()
                .any(|built| built == imp);
        if !can_build || u.charges <= 0 {
            return Err("unit cannot build that improvement".into());
        }
        // ⚠⚠ THE ENUMERATION IS NOT THE ONLY WAY AN IMPROVEMENT IS ORDERED.
        //
        // #1107 added this rule to `legal_actions_within`, and live testing on
        // run `civvis-20260804T173018Z` showed it had NOT taken: all three
        // `improve_refused` events still had `moves == 0`, the exact pattern the
        // gate was meant to stop. The reason is that `builder_step` computes
        // `valid_improvements` itself and calls `apply` DIRECTLY, never touching
        // the enumeration — the same shape as the purchase block in #1105, where
        // the gold buyers bypassed the layer the gate lived in.
        //
        // So the rule belongs HERE, in the one function every path reaches:
        // `legal_actions_within`, `builder_step`, `naturalist_step`,
        // `archaeologist_step` and anything added later.
        //
        // Civilization VI refuses BUILD_IMPROVEMENT from a unit with no movement,
        // and completing one spends all of it — which is why a builder that has
        // already improved a tile this turn cannot improve another.
        if u.moves_left <= 0.0 {
            return Err("unit has no movement left to build".into());
        }
        if !self.valid_improvements(pid, at).iter().any(|i| i == imp) {
            return Err("invalid improvement here".into());
        }
        let national_park = (imp == "national_park")
            .then(|| self.national_park_site_at(pid, at))
            .flatten();
        if imp == "national_park" && national_park.is_none() {
            return Err("no valid four-tile National Park here".into());
        }
        let first_mahavihara = imp == "mahavihara"
            && !self
                .cities
                .values()
                .filter(|city| city.owner == pid)
                .flat_map(|city| city.owned_tiles.iter())
                .any(|position| {
                    self.map.tiles[position].improvement.as_deref() == Some("mahavihara")
                });
        let removes = self.rules.improvements[imp].removes_feature;
        let excavates_artifact = matches!(imp, "archaeological_dig" | "shipwreck_excavation");
        let improvement_position = at;
        let ground = &self.map.tiles[&improvement_position];
        let improved_disaster_fertility = ground.disaster_food > 0.0
            || ground.disaster_production > 0.0
            || ground.disaster_science > 0
            || ground.disaster_culture > 0;
        if let Some(positions) = national_park {
            for position in positions {
                let tile = self.map.tiles.get_mut(&position).unwrap();
                tile.improvement = Some(crate::name!("national_park"));
                tile.improvement_owner = Some(pid);
                tile.pillaged = false;
            }
            bump(&mut self.players[pid], "national_park");
            self.repeatable_world_first_moment(
                pid,
                "national_park_created",
                "MOMENT_NATIONAL_PARK_CREATED",
                "MOMENT_NATIONAL_PARK_CREATED_FIRST_IN_WORLD",
            );
        } else {
            let t = self.map.tiles.get_mut(&at).unwrap();
            // Excavation consumes the Antiquity Site/Shipwreck and immediately
            // transfers its Artifact to an active compatible Great Work slot. It
            // is an Archaeologist action, not a persistent tile improvement.
            if excavates_artifact {
                t.resource = None;
            } else {
                t.jahazi_boats = imp == "fishing_boats" && self.units[&uid].kind == "jahazi";
                t.improvement = Some(Name::new(imp));
                t.improvement_owner = Some(pid);
                t.pillaged = false;
            }
            if removes {
                t.feature = None;
            }
            if !excavates_artifact {
                self.shelter_units_at(at);
                self.note_improved_abroad(pid, at);
            }
            self.note_built_on_resource(pid, Name::new(imp), at);
        }
        let mu = self.units.get_mut(&uid).unwrap();
        mu.charges -= 1;
        mu.moves_left = 0.0;
        mu.acted = true;
        if self.leader_claims_land_around(pid, imp) {
            let city = self.map.tiles[&improvement_position].owner_city;
            if let Some(cid) = city.filter(|cid| self.cities[cid].owner == pid) {
                self.culture_bomb(cid, improvement_position, imp != "mine");
            }
        }
        if first_mahavihara {
            self.first_mahavihara_technology(pid, improvement_position);
        }
        if excavates_artifact {
            let (era, origin) = self.dig_up(pid, improvement_position);
            self.grant_great_work(pid, "artifact", era, &origin);
            self.break_promises_on_excavating(pid, improvement_position);
            // The first shipwreck's Moment takes the place of the plain one (`60d650`).
            let wrecks = "historic_moment:shipwreck_excavated";
            if imp == "shipwreck_excavation" && !self.players[pid].counters.contains_key(wrecks) {
                self.first_historic_moment(
                    pid,
                    "shipwreck_excavated",
                    Some("MOMENT_ARTIFACT_EXTRACTED_SHIPWRECK_FIRST"),
                    Some("MOMENT_ARTIFACT_EXTRACTED_SHIPWRECK_FIRST_IN_WORLD"),
                );
            } else {
                self.add_historic_moment(pid, "MOMENT_ARTIFACT_EXTRACTED");
            }
            self.dedication_trigger(pid, "artifact", 1);
        } else if national_park.is_none() {
            if self.rules.improvements[imp]
                .unique_to
                .as_deref()
                .is_some_and(|civilization| self.owns_civ_unique(pid, civilization))
            {
                self.first_historic_moment(
                    pid,
                    &format!("unique_improvement:{imp}"),
                    Some("MOMENT_IMPROVEMENT_CONSTRUCTED_FIRST_UNIQUE"),
                    None,
                );
            }
            match imp {
                "mountain_tunnel" => {
                    self.first_historic_moment(
                        pid,
                        "mountain_tunnel",
                        Some("MOMENT_IMPROVEMENT_CONSTRUCTED_MOUNTAIN_TUNNEL_FIRST"),
                        Some("MOMENT_IMPROVEMENT_CONSTRUCTED_MOUNTAIN_TUNNEL_FIRST_IN_WORLD"),
                    );
                }
                "seaside_resort" => {
                    self.first_historic_moment(
                        pid,
                        "seaside_resort",
                        Some("MOMENT_IMPROVEMENT_CONSTRUCTED_SEASIDE_RESORT_FIRST"),
                        Some("MOMENT_IMPROVEMENT_CONSTRUCTED_SEASIDE_RESORT_FIRST_IN_WORLD"),
                    );
                }
                "wind_farm" | "solar_farm" | "offshore_wind_farm" | "geothermal_plant" => {
                    self.first_historic_moment(
                        pid,
                        "renewable_improvement",
                        Some("MOMENT_IMPROVEMENT_CONSTRUCTED_RENEWABLE_ENERGY_FIRST"),
                        Some("MOMENT_IMPROVEMENT_CONSTRUCTED_RENEWABLE_ENERGY_FIRST_IN_WORLD"),
                    );
                }
                _ => {}
            }
            if improved_disaster_fertility {
                self.first_historic_moment(
                    pid,
                    "disaster_fertility_improved",
                    Some("MOMENT_IMPROVEMENT_CONSTRUCTED_ON_DISASTER_YIELD_TILE_FIRST"),
                    None,
                );
            }
            if imp == "industry" {
                self.first_historic_moment(
                    pid,
                    "first_industry",
                    Some("MOMENT_FIRST_INDUSTRY"),
                    Some("MOMENT_FIRST_INDUSTRY_IN_WORLD"),
                );
            }
        }
        // A Legion or Toa spends its construction charge and remains a combat
        // unit. Civilian and support builders are consumed when depleted.
        if self.units[&uid].charges <= 0
            && self.rules.units[&self.units[&uid].kind].class != "military"
        {
            self.remove_unit(uid);
        }
        Ok(())
    }

    /// District tile on which a Builder may spend Royal Society charges for
    /// this city's current project. Keeping the target query separate lets AI
    /// players route Builders there without enumerating the global action set.
    pub(crate) fn project_contribution_target(&self, pid: usize, cid: u32) -> Option<Pos> {
        let city = self.cities.get(&cid)?;
        if city.owner != pid {
            return None;
        }
        // The city's own queue first: it is almost never a project, and the
        // Royal Society test below walks every building in the empire.
        let Some(Item::Project { project }) = city.queue.first() else {
            return None;
        };
        if project.starts_with("repair_")
            || self.empire_building_sum(pid, |building| {
                building
                    .effects
                    .get("builder_charge_space_project_pct")
                    .copied()
                    .unwrap_or(0.0)
            }) <= 0.0
            || self.players[pid]
                .counters
                .get(&format!("royal_society_city:{cid}"))
                .is_some_and(|last_turn| *last_turn == self.turn as i64)
        {
            return None;
        }
        let spec = &self.rules.projects[project];
        let district = spec.district?;
        std::iter::once(district)
            .chain(
                spec.alternate_districts
                    .iter()
                    .map(|name| Name::new(name.as_str())),
            )
            .find_map(|family| self.city_active_district_family_position(city, family))
    }

    pub(crate) fn can_contribute_project(&self, pid: usize, uid: u32, cid: u32) -> bool {
        let Some(unit) = self.units.get(&uid) else {
            return false;
        };
        unit.owner == pid
            && unit.kind == "builder"
            && unit.charges > 0
            && unit.moves_left > 0.0
            && self.project_contribution_target(pid, cid) == Some(unit.pos)
    }

    /// Royal Society consumes every remaining Builder charge to advance the
    /// district project beneath it. Each charge contributes the data-defined
    /// percentage of that project's base cost, and each city may receive the
    /// contribution only once per turn.
    pub(super) fn do_contribute_project(
        &mut self,
        pid: usize,
        uid: u32,
        cid: u32,
    ) -> Result<(), String> {
        if !self.can_contribute_project(pid, uid, cid) {
            return Err("builder cannot contribute to that project".into());
        }
        let charges = self.units[&uid].charges as f64;
        let item = self.cities[&cid].queue[0].clone();
        let percent = self.empire_building_sum(pid, |building| {
            building
                .effects
                .get("builder_charge_space_project_pct")
                .copied()
                .unwrap_or(0.0)
        });
        let cost = self.item_cost_for_city(pid, cid, &item);
        self.cities.get_mut(&cid).unwrap().production += cost * percent * charges / 100.0;
        self.players[pid]
            .counters
            .insert(format!("royal_society_city:{cid}"), self.turn as i64);
        self.remove_unit(uid);

        if self.cities[&cid].production + f64::EPSILON >= cost
            && self.complete_item(pid, cid, &item)
        {
            let city = self.cities.get_mut(&cid).unwrap();
            city.production = (city.production - cost).max(0.0);
            if city.queue.first() == Some(&item) {
                city.queue.remove(0);
            }
        }
        Ok(())
    }

    /// A host repair repeats the original district's type and plot in the
    /// production queue. Only a new foundation can receive a build charge.
    fn contribution_foundation(&self, cid: u32, district: Name, pos: Pos) -> Option<Pos> {
        let tile = self.map.get(pos)?;
        (tile.owner_city == Some(cid)
            && !self.cities[&cid].districts.contains_key(district)
            && !tile.pillaged
            && !tile.submerged)
            .then_some(pos)
    }

    /// Tile on which a Military Engineer may accelerate the city's current
    /// work: an engineering district (`District_BuildChargeProductions`), or
    /// its Flood Barrier (`Building_BuildChargeProductions`) from the City
    /// Center. District foundations are represented by the queued item until
    /// completion, so the position comes from that item.
    pub(crate) fn district_contribution_target(&self, pid: usize, cid: u32) -> Option<Pos> {
        let city = self.cities.get(&cid)?;
        if city.owner != pid {
            return None;
        }
        match city.queue.first()? {
            Item::District { district, pos } => match self.district_family(*district).as_str() {
                "aqueduct" | "canal" | "dam" => self.contribution_foundation(cid, *district, *pos),
                _ => None,
            },
            Item::Building { building } if *building == crate::name!("flood_barrier") => {
                (!city.buildings.contains(building)).then_some(city.pos)
            }
            _ => None,
        }
    }

    /// Legend of the Five Suns applies to the active district foundation,
    /// not a building, project, completed district, or a paused queue entry.
    pub(crate) fn aztec_district_contribution_target(&self, pid: usize, cid: u32) -> Option<Pos> {
        if !self.owns_civ_unique(pid, "Aztec") {
            return None;
        }
        let city = self.cities.get(&cid).filter(|city| city.owner == pid)?;
        let Some(Item::District { district, pos }) = city.queue.first() else {
            return None;
        };
        self.contribution_foundation(cid, *district, *pos)
    }

    /// One unit of each material in Route_ResourceCosts per tile. The league
    /// removes Coal, including its carbon emissions and the AI's reserve check.
    fn railroad_materials(&self) -> impl Iterator<Item = Name> {
        std::iter::once(crate::name!("iron"))
            .chain((!self.rules.railroad_iron_only()).then(|| crate::name!("coal")))
    }

    pub(crate) fn has_railroad_materials(&self, pid: usize, reserve: f64) -> bool {
        self.railroad_materials()
            .all(|material| self.strategic_stockpile(pid, material) >= reserve + 1.0)
    }

    pub(crate) fn can_build_railroad(&self, pid: usize, uid: u32) -> bool {
        let Some(unit) = self.units.get(&uid) else {
            return false;
        };
        let tile = &self.map.tiles[&unit.pos];
        unit.owner == pid
            && unit.kind == "military_engineer"
            && unit.moves_left > 0.0
            && self.players[pid]
                .techs
                .contains(&self.rules.railroad_tech())
            && !self.rules.is_water(tile)
            && tile.road.max(tile.pillaged_road) < 5
            && self.has_railroad_materials(pid, 0.)
    }

    /// Gathering Storm Railroads: engineer-built only (BuildOnlyWithUnit),
    /// gated on Steam Power or BBG's Scientific Theory (Routes_XP2), free of build charges
    /// (BuildWithUnitChargeCost 0), and costing 1 Iron and, outside BBG, 1 Coal
    /// (Route_ResourceCosts).
    pub(super) fn has_railroad_city_connection(&self, pid: usize) -> bool {
        let city_positions: BTreeSet<Pos> = self
            .cities
            .values()
            .filter(|city| city.owner == pid && self.map.tiles[&city.pos].road >= 5)
            .map(|city| city.pos)
            .collect();
        for start in &city_positions {
            let mut seen = BTreeSet::from([*start]);
            let mut queue = VecDeque::from([*start]);
            while let Some(position) = queue.pop_front() {
                if position != *start && city_positions.contains(&position) {
                    return true;
                }
                for neighbor in self.nbrs(position) {
                    if self.map.tiles[&neighbor].road >= 5 && seen.insert(neighbor) {
                        queue.push_back(neighbor);
                    }
                }
            }
        }
        false
    }

    pub(super) fn do_build_railroad(&mut self, pid: usize, uid: u32) -> Result<(), String> {
        if !self.can_build_railroad(pid, uid) {
            return Err("cannot lay a railroad here".to_string());
        }
        for resource in self.railroad_materials() {
            if let Some(stock) = self.players[pid].strategic_resources.get_mut(&resource) {
                *stock -= 1.0;
            }
            self.give_off_carbon(pid, resource, 1.0, Burner::Railroad);
        }
        let pos = self.units[&uid].pos;
        self.map.tiles.get_mut(&pos).unwrap().build_road(5);
        self.units.get_mut(&uid).unwrap().moves_left = 0.0;
        if self.has_railroad_city_connection(pid) {
            self.first_historic_moment(
                pid,
                "railroad_city_connection",
                Some("MOMENT_ROUTE_CREATED_RAILROAD_CONNECTS_TWO_CITIES"),
                Some("MOMENT_ROUTE_CREATED_RAILROAD_CONNECTS_TWO_CITIES_FIRST_IN_WORLD"),
            );
        }
        Ok(())
    }

    /// `UNITOPERATION_BUILD_ROUTE` (`fbe248`) lays the best route there is and nothing
    /// worse, so an Engineer with Railroads unlocked lays Railroads alone. A road
    /// as good that is only pillaged stays as it is, to be repaired.
    pub(crate) fn can_build_road(&self, pid: usize, uid: u32) -> bool {
        self.units.get(&uid).is_some_and(|unit| {
            let tile = &self.map.tiles[&unit.pos];
            unit.owner == pid
                && unit.kind == "military_engineer"
                && unit.charges > 0
                && unit.moves_left > 0.0
                && !self.players[pid]
                    .techs
                    .contains(&self.rules.railroad_tech())
                && !self.rules.is_water(tile)
                && tile.road.max(tile.pillaged_road) < self.road_level_at(pid, unit.pos)
        })
    }

    /// Lays the road for a charge (`Routes_XP2.BuildWithUnitChargeCost` 1) and all the
    /// Movement the Engineer has left.
    pub(super) fn do_build_road(&mut self, pid: usize, uid: u32) -> Result<(), String> {
        if !self.can_build_road(pid, uid) {
            return Err("cannot lay a road here".to_string());
        }
        let engineer = self.units.get_mut(&uid).unwrap();
        engineer.charges -= 1;
        engineer.moves_left = 0.0;
        let (pos, spent) = (engineer.pos, engineer.charges <= 0);
        self.lay_road(pos, self.road_level_at(pid, pos));
        if spent {
            self.remove_unit(uid);
        }
        Ok(())
    }

    pub(crate) fn can_contribute_district(&self, pid: usize, uid: u32, cid: u32) -> bool {
        let Some(unit) = self.units.get(&uid) else {
            return false;
        };
        if unit.owner != pid
            || unit.charges <= 0
            || unit.moves_left <= 0.0
            || unit.linked_to.is_some()
        {
            return false;
        }
        let target = match unit.kind.as_str() {
            "military_engineer" => self.district_contribution_target(pid, cid),
            "builder" => self
                .aztec_district_contribution_target(pid, cid)
                .or_else(|| self.first_emperor_site(pid, cid)),
            _ => None,
        };
        target == Some(unit.pos)
    }

    /// One Builder charge adds 20% to an active Aztec district, or 15% to an
    /// early Wonder of Qin's (`first_emperor_site`). A Military Engineer's adds
    /// 20% to an engineering district or a standard Flood Barrier, and
    /// 50% to a league Flood Barrier. An eligible
    /// contribution can complete the work immediately.
    pub(super) fn do_contribute_district(
        &mut self,
        pid: usize,
        uid: u32,
        cid: u32,
    ) -> Result<(), String> {
        if !self.can_contribute_district(pid, uid, cid) {
            return Err("unit cannot contribute to that active district".into());
        }
        let item = self.cities[&cid].queue[0].clone();
        let cost = self.item_cost_for_city(pid, cid, &item);
        let percent = match item {
            Item::Wonder { .. } => leader_remainders::FIRST_EMPEROR_PCT,
            Item::Building { building }
                if self.base_ruleset.uses_bbg() && building == crate::name!("flood_barrier") =>
            {
                50.0
            }
            _ => 20.0,
        };
        self.cities.get_mut(&cid).unwrap().production += cost * percent / 100.0;
        {
            let engineer = self.units.get_mut(&uid).unwrap();
            engineer.charges -= 1;
            engineer.moves_left = 0.0;
            engineer.acted = true;
            engineer.moved = true;
        }

        if self.cities[&cid].production + f64::EPSILON >= cost
            && self.complete_item(pid, cid, &item)
        {
            let city = self.cities.get_mut(&cid).unwrap();
            city.production = (city.production - cost).max(0.0);
            if city.queue.first() == Some(&item) {
                city.queue.remove(0);
            }
        }
        if self.units.get(&uid).is_some_and(|unit| unit.charges <= 0) {
            self.remove_unit(uid);
        }
        Ok(())
    }

    #[inline]
    fn band_already_played_at(&self, pid: usize, uid: u32, position: Pos) -> bool {
        use std::fmt::Write as _;
        struct StackBuf {
            buf: [u8; 64],
            len: usize,
        }
        impl std::fmt::Write for StackBuf {
            #[inline]
            fn write_str(&mut self, s: &str) -> std::fmt::Result {
                let bytes = s.as_bytes();
                if self.len + bytes.len() > self.buf.len() {
                    return Err(std::fmt::Error);
                }
                self.buf[self.len..self.len + bytes.len()].copy_from_slice(bytes);
                self.len += bytes.len();
                Ok(())
            }
        }
        let counters = &self.players[pid].counters;
        if counters.is_empty() {
            return false;
        }
        let mut key = StackBuf {
            buf: [0u8; 64],
            len: 0,
        };
        if write!(key, "rock_concert:{uid}:{},{}", position.0, position.1).is_ok() {
            let s = std::str::from_utf8(&key.buf[..key.len]).unwrap();
            counters.get(s).copied().unwrap_or(0) > 0
        } else {
            counters
                .get(&format!("rock_concert:{uid}:{},{}", position.0, position.1))
                .copied()
                .unwrap_or(0)
                > 0
        }
    }

    pub(super) fn rock_concert_venue_details(
        &self,
        pid: usize,
        band: Option<&Unit>,
        position: Pos,
    ) -> Option<(f64, i32, u32)> {
        let native_plots = band
            .and_then(|unit| self.host_unit_facts.get(&unit.id))
            .and_then(|facts| facts.concert_plots.as_ref());
        if native_plots.is_some_and(|plots| !plots.contains(&position)) {
            return None;
        }
        let tile = self.map.get(position)?;
        let city = tile
            .owner_city
            .and_then(|city_id| self.cities.get(&city_id))?;
        // Another major's land, at war or not (docs/FIDELITY.md, "What a concert pays").
        if city.owner == pid || self.players[city.owner].is_minor {
            return None;
        }
        let effect = |name: &str| band.map_or(0.0, |unit| self.promotion_effect(unit, name));
        // `effect` of `prefix` and `place` together. A band looks at every
        // farm and mine abroad and has a handful of effects, so they are
        // compared as they stand and no key is written out to look up.
        let effect_on = |prefix: &str, place: &str| -> f64 {
            band.map_or(0.0, |unit| {
                unit.promotions
                    .iter()
                    .filter_map(|&held| self.rules.promotions.get_interned(held))
                    .flat_map(|spec| spec.effects.iter())
                    .filter(|(key, _)| key.strip_prefix(prefix) == Some(place))
                    .map(|(_, &value)| value)
                    .sum()
            })
        };
        // ★ A band plays a venue once. Resolve whether the tile is even a valid
        // venue before checking the seat's per-venue counter: most foreign city
        // tiles hold no wonder, resort, park, or concert district at all, so
        // deferring the counter probe (and formatting the key on the stack)
        // skips both the heap allocation and the B-tree lookup on ~95% of
        // scanned foreign tiles.
        //
        // Everything on the tile adds up, in Tourism and in levels: a Broadcast
        // Center plays for its own 750 and the Amphitheater's 250 (`af22c0` and
        // `af3810` in the shipped library).
        let mut tourism = 0.0;
        let mut levels = 0.0;
        if tile.wonder.is_some() {
            tourism += 1_000.0;
            levels += effect_on(crate::rules::ROCK_BAND_LEVEL_DISTRICT_PREFIX, "wonder");
        }
        if effect("rock_nature_venue") > 0.0 {
            let natural_wonder = tile.feature.as_ref().is_some_and(|feature| {
                self.rules
                    .features
                    .get(feature)
                    .is_some_and(|spec| spec.natural_wonder)
            });
            let park = tile.improvement.as_deref() == Some("national_park");
            for _ in [natural_wonder, park].into_iter().filter(|&here| here) {
                tourism += 1_000.0;
                levels += effect("rock_nature_levels");
            }
        }
        if let Some(improvement) = tile.improvement.filter(|_| !tile.pillaged) {
            let bomb = effect_on(
                crate::rules::TOURISM_BOMB_IMPROVEMENT_PREFIX,
                improvement.as_str(),
            );
            if bomb > 0.0 {
                tourism += bomb;
                levels += effect_on(
                    crate::rules::ROCK_BAND_LEVEL_IMPROVEMENT_PREFIX,
                    improvement.as_str(),
                );
            }
        }
        if let Some(district) = tile.district.filter(|_| !tile.pillaged) {
            let family = self.district_family(district);
            // A decision view holds no rival buildings, but the seat can read
            // them off any district it has revealed.
            let (mut buildings, mut open) = self.concert_building_tourism(city, district);
            if let Some(&seen) = self.concert_halls.get(&position) {
                buildings = buildings.max(seen);
                open |= seen > 0.0;
            }
            // SelectedUnit_Expansion2.lua:65-70 uses the RockBand component's
            // activation highlights. An affirmative native venue remains usable
            // when public foreign-city data omits its buildings. Estimate its
            // unknown tier with the least valuable compatible modeled building;
            // do not invent buildings or discard a known higher-tier value.
            if buildings <= 0.0 && native_plots.is_some() {
                buildings = self
                    .rules
                    .buildings
                    .values()
                    .filter(|spec| {
                        spec.district
                            .is_some_and(|required| self.district_is_family(district, required))
                    })
                    .filter_map(|spec| spec.effects.get("rock_concert_tourism").copied())
                    .filter(|value| value.is_finite() && *value > 0.0)
                    .min_by(f64::total_cmp)
                    .unwrap_or(0.0);
                open = buildings > 0.0;
            }
            // Civ VI emits one row per concrete district and replacement
            // (e.g. Entertainment Complex, Street Carnival, Hippodrome), so
            // read the exact district first and fall back to its family
            // only when the exact key is absent.
            let district_bonus = |prefix: &str| {
                let exact = effect_on(prefix, district.as_str());
                if exact != 0.0 || district == family {
                    exact
                } else {
                    effect_on(prefix, family.as_str())
                }
            };
            let bomb = district_bonus(crate::rules::TOURISM_BOMB_DISTRICT_PREFIX);
            if open || bomb > 0.0 {
                tourism += buildings + bomb;
                levels += district_bonus(crate::rules::ROCK_BAND_LEVEL_DISTRICT_PREFIX);
            }
        }
        if tourism <= 0.0 {
            return None;
        }
        let venue = (tourism, levels as i32, city.id);
        if let Some(unit) = band {
            if self.band_already_played_at(pid, unit.id, position) {
                return None;
            }
        }
        Some(venue)
    }

    pub(super) fn rock_performance_weights(effective_level: i32) -> [f64; 6] {
        match effective_level.clamp(1, 6) {
            1 => [18.4, 26.5, 26.5, 18.4, 8.2, 2.0],
            2 => [12.1, 22.3, 26.2, 22.3, 12.1, 4.9],
            3 => [7.6, 17.0, 24.5, 24.5, 17.0, 9.4],
            4 => [4.2, 11.6, 21.4, 25.1, 21.4, 16.3],
            5 => [1.9, 7.4, 16.7, 24.1, 24.1, 25.9],
            _ => [0.5, 4.2, 11.6, 21.3, 25.0, 37.5],
        }
    }

    pub(super) fn rock_performance_tier_for_roll(effective_level: i32, roll: f64) -> u8 {
        let mut cumulative = 0.0;
        for (index, weight) in Self::rock_performance_weights(effective_level)
            .into_iter()
            .enumerate()
        {
            cumulative += weight;
            if roll < cumulative {
                return index as u8 + 1;
            }
        }
        6
    }

    /// Native Bands expose performance level independently of promotion level.
    /// Older exports and headless games retain the existing unit-level rule.
    pub(crate) fn rock_band_performance_level(&self, band: &Unit, venue_levels: i32) -> i32 {
        let level = self
            .host_unit_facts
            .get(&band.id)
            .and_then(|facts| facts.rock_band_level)
            .unwrap_or(band.level);
        level.saturating_add(venue_levels).clamp(1, 6)
    }

    /// The performance level this band would play `position` at (its Rock
    /// Band level plus the venue's matching-promotion levels), or `None` where
    /// it has no concert. `band-plays-at-level-three` reads it.
    pub(crate) fn rock_concert_performance_level(
        &self,
        pid: usize,
        uid: u32,
        position: Pos,
    ) -> Option<i32> {
        let unit = self.units.get(&uid)?;
        let (_, venue_levels, _) = self.rock_concert_venue_details(pid, Some(unit), position)?;
        Some(self.rock_band_performance_level(unit, venue_levels))
    }

    /// Whether this band could play at `position` at all.
    pub(crate) fn rock_concert_has_venue(&self, pid: usize, uid: u32, position: Pos) -> bool {
        self.units.get(&uid).is_some_and(|unit| {
            unit.owner == pid
                && unit.kind == "rock_band"
                && !unit.promotions.is_empty()
                && self
                    .rock_concert_venue_details(pid, Some(unit), position)
                    .is_some()
        })
    }

    /// The cities `pid` knows of whose owner might hear a concert of its bands,
    /// as `(owner, plot)` and in the order of the owners.
    fn concert_audience(&self, pid: usize) -> ConcertAudience {
        self.memo.concert_audience.remembered(pid, || {
            let known = &self.players[pid].explored;
            let hears = |owner: usize| {
                let player = &self.players[owner];
                owner != pid && player.alive && player.is_major() && self.has_met(pid, owner)
            };
            let cities = self.cities.values();
            let mut audience: Vec<(usize, Pos)> = cities
                .filter(|city| hears(city.owner) && known.contains(&city.pos))
                .map(|city| (city.owner, city.pos))
                .collect();
            audience.sort_unstable();
            audience.into()
        })
    }

    /// The band's concert reading at this venue: venue Tourism, the expected
    /// result and album multiplier, survival odds and the Goes To 11 audience.
    fn rock_concert_read(&self, pid: usize, unit: &Unit, position: Pos) -> Option<RockConcertRead> {
        let (base, venue_levels, host_city) =
            self.rock_concert_venue_details(pid, Some(unit), position)?;
        let effective_level = self.rock_band_performance_level(unit, venue_levels);
        let bombs = [-25.0, 100.0, -25.0, 150.0, 0.0, 200.0];
        let weights = Self::rock_performance_weights(effective_level);
        let album_multiplier = unit.album_sales as f64 / 100.0;
        let expected_multiplier = weights
            .iter()
            .zip(bombs)
            .map(|(probability, bomb)| {
                probability / 100.0 * (1.0 + bomb / 100.0 + album_multiplier)
            })
            .sum::<f64>();
        let survival = 1.0 - (weights[0] + weights[1]) / 100.0;
        // Goes to 11 adds Tourism to each distinct nearby civilization. Price
        // the known audience, as the concert below already does for its actual
        // recipients; unrevealed cities must not inform an AI's venue choice.
        let nearby_pct =
            self.promotion_effect(unit, crate::name!("rock_nearby_tourism_pct")) / 100.0;
        let host = self.cities[&host_city].owner;
        let nearby = if nearby_pct > 0.0 {
            self.concert_audience(pid)
                .chunk_by(|city, next| city.0 == next.0)
                .filter(|cities| cities[0].0 != host)
                .filter(|cities| {
                    let mut plots = cities.iter().map(|&(_, plot)| plot);
                    plots.any(|plot| self.wdist(position, plot) <= 10)
                })
                .count()
        } else {
            0
        };
        Some(RockConcertRead {
            host,
            base,
            expected_multiplier,
            survival,
            nearby_factor: 1.0 + nearby_pct * nearby as f64,
        })
    }

    pub(crate) fn rock_concert_ai_value(&self, pid: usize, uid: u32, position: Pos) -> Option<f64> {
        let unit = self.units.get(&uid)?;
        if unit.owner != pid || unit.kind != "rock_band" || unit.promotions.is_empty() {
            return None;
        }
        let read = self.rock_concert_read(pid, unit, position)?;
        Some(read.base * (read.expected_multiplier * read.nearby_factor + 2.0 * read.survival))
    }

    /// `band-plays-its-stage`: the concert's expected Tourism plus the rest of
    /// the band's career, which only the survivors get. See
    /// [`rock_band_stage_future`](Self::rock_band_stage_future).
    pub(crate) fn rock_concert_stage_value(
        &self,
        pid: usize,
        uid: u32,
        position: Pos,
    ) -> Option<f64> {
        let unit = self.units.get(&uid)?;
        if unit.owner != pid || unit.kind != "rock_band" || unit.promotions.is_empty() {
            return None;
        }
        let read = self.rock_concert_read(pid, unit, position)?;
        Some(
            (read.base * read.expected_multiplier * read.nearby_factor
                + read.survival * self.rock_band_stage_future(unit))
                * self.rock_concert_race_factor(pid, read.host),
        )
    }

    /// `bands-draw-from-the-bar`: the concert and the rest of the band's
    /// career, as `rock_concert_stage_value` prices them, weighted by
    /// [`rock_concert_bar_factor`](Self::rock_concert_bar_factor) instead of
    /// the host's share of the bar. The career is weighted too because a band
    /// tours where it stands: live 20261109T190910Z played all ten of its
    /// concerts in the bar holder's land, 20261110T120557Z its first four in
    /// Canada's.
    pub(crate) fn rock_concert_bar_value(
        &self,
        pid: usize,
        uid: u32,
        position: Pos,
    ) -> Option<f64> {
        let unit = self.units.get(&uid)?;
        if unit.owner != pid || unit.kind != "rock_band" || unit.promotions.is_empty() {
            return None;
        }
        let read = self.rock_concert_read(pid, unit, position)?;
        Some(
            (read.base * read.expected_multiplier * read.nearby_factor
                + read.survival * self.rock_band_stage_future(unit))
                * self.rock_concert_bar_factor(pid, read.host),
        )
    }

    /// What a visitor from `host` is worth to our Culture race, from 1 to 2.
    /// The bar is the largest domestic count among our living rival majors,
    /// and a visitor comes out of its host's domestic count. Drawn from a
    /// rival that binds the bar it lowers the bar as well as raising our
    /// count: 2. Drawn from any other rival it only raises our count until the
    /// rivals above it have been drawn down to its level, which takes
    /// `depth` = the sum of (D - D_host) over the rivals above it. So a host
    /// within `max(10, 5% of the bar)` of binding is 2, a host at or below
    /// our own visitors is 1, and between them `1 + (1 - depth / (bar - V))`
    /// clamped to 1..2, V being our visitors. With no bar left to close,
    /// every host is 1. For a lone rival above, this is `1 + (D - V) / (bar -
    /// V)`; with several above, a far rival reads close to 1 where
    /// `band-plays-its-stage`'s `1 + D / bar` read it at up to 2.
    pub(crate) fn rock_concert_bar_factor(&self, pid: usize, host: usize) -> f64 {
        if host == pid || !self.players[host].is_major() {
            return 1.0;
        }
        let domestic: Vec<f64> = self
            .players
            .iter()
            .filter(|rival| rival.id != pid && rival.alive && rival.is_major())
            .map(|rival| self.domestic_tourists(rival.id).max(0) as f64)
            .collect();
        let bar = domestic.iter().copied().fold(0.0, f64::max);
        let ours = self.foreign_tourists(pid).max(0) as f64;
        let here = self.domestic_tourists(host).max(0) as f64;
        if bar <= ours || here <= ours {
            return 1.0;
        }
        let depth: f64 = domestic
            .iter()
            .filter(|other| **other > here)
            .map(|other| other - here)
            .sum();
        if depth <= (0.05 * bar).max(10.0) {
            return 2.0;
        }
        1.0 + (1.0 - depth / (bar - ours)).clamp(0.0, 1.0)
    }

    /// A visitor always adds one to our count. Taken from the civilization
    /// holding the Culture bar, it also comes out of that rival's domestic
    /// tourists, so the same concert closes the gap twice. Live, one game drew
    /// 180 of its 226 visitors from a rival far below the bar.
    fn rock_concert_race_factor(&self, pid: usize, host: usize) -> f64 {
        let bar = self
            .players
            .iter()
            .filter(|rival| rival.id != pid && rival.alive && rival.is_major())
            .map(|rival| self.domestic_tourists(rival.id))
            .max()
            .unwrap_or(0);
        if bar <= 0 {
            return 1.0;
        }
        1.0 + (self.domestic_tourists(host).max(0) as f64 / bar as f64).clamp(0.0, 1.0)
    }

    /// The Tourism this band can still earn. A concert adds the band's album
    /// sales straight onto its result, and Tier 5-6 concerts raise the band's
    /// level, so a surviving band's future is far larger than the concert in
    /// front of it. `ROCK_BAND_STAGE_FUTURE` is a Monte Carlo table of the
    /// stock performance tables, capped at fifteen further concerts.
    pub(crate) fn rock_band_stage_future(&self, unit: &Unit) -> f64 {
        let level = self
            .host_unit_facts
            .get(&unit.id)
            .and_then(|facts| facts.rock_band_level)
            .unwrap_or(unit.level)
            .clamp(1, 4) as usize;
        let bonus = unit
            .promotions
            .iter()
            .filter_map(|held| self.rules.promotions.get_interned(*held))
            .flat_map(|spec| spec.effects.iter())
            .filter(|(effect, _)| {
                effect.as_str() == "rock_nature_levels"
                    || effect.starts_with(crate::rules::ROCK_BAND_LEVEL_DISTRICT_PREFIX)
                    || effect.starts_with(crate::rules::ROCK_BAND_LEVEL_IMPROVEMENT_PREFIX)
            })
            .map(|(_, &amount)| amount)
            .fold(0.0_f64, f64::max)
            .clamp(0.0, 3.0) as usize;
        let (lifetime, concerts) = Self::rock_band_stage_multiple(level, bonus);
        (lifetime + unit.album_sales as f64 / 100.0 * concerts) * ROCK_BAND_STAGE_FUTURE_BASE
    }

    /// Row `level` (1..=4) and column `bonus` (0..=3) of the career table: the
    /// Tourism multiple of a band that plays such venues, and its concerts.
    pub(crate) fn rock_band_stage_multiple(level: usize, bonus: usize) -> (f64, f64) {
        ROCK_BAND_STAGE_FUTURE[level.clamp(1, 4) - 1][bonus.min(3)]
    }

    /// Tourism toward one civilization outside the turn's own, from a concert or a Court
    /// Festival. It joins the running total as it is (`8e89e0` in the shipped library):
    /// open borders, trade routes and governments change what a turn sends and not this.
    pub(super) fn add_targeted_tourism(&mut self, pid: usize, target: usize, tourism: f64) {
        if tourism <= 0.0 || pid == target {
            return;
        }
        let met = self.has_met(pid, target);
        let pressure = self.tourism_pressure_against(pid, target) + tourism;
        let player = &mut self.players[pid];
        player.tourism_lifetime += tourism;
        *player.targeted_tourism.entry(target).or_insert(0.0) += tourism;
        if met {
            player.tourism_pressure.insert(target, pressure);
        } else {
            player.pre_contact_tourism_pressure.insert(target, pressure);
        }
    }

    pub(super) fn do_perform_concert(&mut self, pid: usize, uid: u32) -> Result<(), String> {
        let band = self
            .units
            .get(&uid)
            .filter(|unit| {
                unit.owner == pid
                    && unit.kind == "rock_band"
                    && !unit.promotions.is_empty()
                    && unit.moves_left > 0.0
            })
            .cloned()
            .ok_or_else(|| "rock band cannot perform now".to_string())?;
        let position = band.pos;
        let (venue_tourism, venue_levels, host_city) = self
            .rock_concert_venue_details(pid, Some(&band), position)
            .ok_or_else(|| "rock band has no valid concert venue here".to_string())?;
        let host = self.cities[&host_city].owner;
        let effective_level = self.rock_band_performance_level(&band, venue_levels);
        let tier =
            Self::rock_performance_tier_for_roll(effective_level, self.rng.uniform(0.0, 100.0));
        let (tourism_bomb, album_sales, promotes, retires) = match tier {
            1 => (-25.0, 0, false, true),
            2 => (100.0, 0, false, true),
            3 => (-25.0, 50, false, false),
            4 => (150.0, 100, false, false),
            5 => (0.0, 150, true, false),
            _ => (200.0, 200, true, false),
        };
        let mut tourism = (venue_tourism
            * (1.0 + tourism_bomb / 100.0 + band.album_sales as f64 / 100.0))
            .floor();
        // Flower Power, `EFFECT_ADJUST_UNIT_ROCK_BAND_TOURISM_BOMB_VALUE_PEACE`:
        // half as much again from a host at war with nobody, a city-state included
        // (`91de90` in the shipped library). The card's text promises 100% and
        // "all Civilizations not currently at war"; the row and the game pay 50,
        // and pay it where the band plays.
        let peace_pct = self.policy_effect(pid, crate::name!("rock_band_concert_tourism_pct"));
        if peace_pct > 0.0 && !self.at_war_with_somebody(host) {
            tourism = (tourism * (1.0 + peace_pct / 100.0)).floor();
        }
        let per_visitor = self.tourism_per_visitor();
        let visitors = self.visiting_tourists_from(pid, host, per_visitor);
        self.add_targeted_tourism(pid, host, tourism);
        let drawn = self.visiting_tourists_from(pid, host, per_visitor) - visitors;
        self.players[pid].counters.insert(
            format!("rock_concert:{uid}:{},{}", position.0, position.1),
            1,
        );
        self.players[pid]
            .counters
            .insert(format!("rock_concert_tier:{uid}"), tier as i64);
        self.first_historic_moment(
            pid,
            "rock_concert",
            Some("MOMENT_UNIT_TOURISM_BOMB"),
            Some("MOMENT_UNIT_TOURISM_BOMB_FIRST_IN_WORLD"),
        );

        let nearby_pct =
            self.promotion_effect(&band, crate::name!("rock_nearby_tourism_pct")) / 100.0;
        if nearby_pct > 0.0 {
            let nearby: BTreeSet<usize> = self
                .cities
                .values()
                .filter(|city| {
                    city.owner != pid
                        && city.owner != host
                        && self.players[city.owner].alive
                        && self.players[city.owner].is_major()
                        && self.wdist(position, city.pos) <= 10
                })
                .map(|city| city.owner)
                .collect();
            for target in nearby {
                self.add_targeted_tourism(pid, target, (tourism * nearby_pct).floor());
            }
        }
        self.players[pid].gold +=
            tourism * self.promotion_effect(&band, crate::name!("rock_gold_pct")) / 100.0;
        let loyalty_loss = self.promotion_effect(&band, crate::name!("rock_loyalty_loss"));
        if loyalty_loss > 0.0 {
            let loyalty = (self.cities[&host_city].loyalty - loyalty_loss).max(0.0);
            self.cities.get_mut(&host_city).unwrap().loyalty = loyalty;
        }
        let converts_religion =
            self.promotion_effect(&band, crate::name!("rock_convert_city")) > 0.0;
        if converts_religion {
            if let Some(religion) = self.players[pid].religion.clone() {
                self.convert_city_outright(host_city, &religion, 1);
            }
        }
        if converts_religion {
            self.check_religious_victory();
        }

        let gains_a_level = promotes && band.level < 4;
        self.announce_concert(
            [pid, host],
            &self.cities[&host_city].name.clone(),
            position,
            [tourism as i64, drawn],
            if retires {
                "The band broke up".to_string()
            } else if gains_a_level {
                format!("{album_sales} albums sold, and the band went up a level")
            } else {
                format!("{album_sales} albums sold")
            },
        );
        if retires {
            self.remove_unit(uid);
        } else {
            let unit = self.units.get_mut(&uid).unwrap();
            unit.album_sales += album_sales;
            unit.moves_left = 0.0;
            unit.acted = true;
            if gains_a_level {
                unit.level += 1;
                unit.xp = Self::promotion_threshold(unit.level);
            }
        }
        Ok(())
    }

    /// Tell a band's owner and its host how a concert went. Civilization VI
    /// shows the owner a card with the Tourism, the albums sold and whether the
    /// band is lost, and the others read of it as gossip. A Culture victory won
    /// by concerts shows in no figure of Tourism a turn, so the host is told
    /// how many of its citizens the band has just turned into tourists.
    fn announce_concert(
        &mut self,
        [player, host]: [usize; 2],
        city: &str,
        position: Pos,
        [tourism, drawn]: [i64; 2],
        band: String,
    ) {
        let [player_civ, host_civ] = [player, host].map(|pid| self.civ_name(pid));
        let tourists = match drawn {
            ..=0 => format!("no new tourist from {host_civ}"),
            1 => format!("1 more tourist from {host_civ}"),
            _ => format!("{drawn} more tourists from {host_civ}"),
        };
        let text = format!(
            "{player_civ} played a concert in {city}: {tourism} Tourism, {tourists}. {band}"
        );
        for reader in [player, host] {
            self.note(reader, "Culture", text.clone(), Some(position));
        }
    }

    pub(crate) fn pillageable_at(&self, pid: usize, pos: Pos) -> bool {
        self.pillageable_at_with(pid, pos, true)
    }

    /// `pillageable_at` with the state of war assumed: what a declaration on
    /// the tile's owner would put on the table. The advanced controller's
    /// opportunistic war prices a surprise war on this before opening it.
    pub(crate) fn pillageable_after_declaring(&self, pid: usize, pos: Pos) -> bool {
        self.pillageable_at_with(pid, pos, false)
    }

    pub(super) fn pillageable_at_with(&self, pid: usize, pos: Pos, require_war: bool) -> bool {
        let Some(tile) = self.map.get(pos) else {
            return false;
        };
        if tile.improvement.as_deref() == Some("barbarian_camp") {
            return Some(pid) != self.barb_pid;
        }
        let Some(city) = tile.owner_city.and_then(|cid| self.cities.get(&cid)) else {
            // Nobody's land: a Fort, or what a razed city left behind (`fbfae4`).
            return tile.improvement.is_some_and(|improvement| {
                !matches!(improvement.as_str(), "goody_hut" | "meteor_goody")
                    && self.rules.improvements[improvement].unit_pillageable
                    && !tile.pillaged
                    && tile.improvement_owner != Some(pid)
            });
        };
        if city.owner == pid
            || (require_war && !self.is_at_war(pid, city.owner))
            || self.city_at(pos).is_some()
            || self.league_pillage_spent(pid, city.id)
        {
            return false;
        }
        if let Some(improvement) = tile.improvement.as_deref() {
            return !tile.pillaged
                && self
                    .rules
                    .improvements
                    .get(improvement)
                    .is_some_and(|spec| spec.unit_pillageable);
        }
        let Some(district) = tile.district else {
            return false;
        };
        if self.district_is_family(district, crate::name!("encampment"))
            || self.unit_ids_at(pos).iter().any(|id| {
                self.units[id].owner == city.owner
                    && self.rules.units[self.units[id].kind].class == "military"
                    && self.rules.units[self.units[id].kind].domain.as_deref() != Some("air")
            })
        {
            return false;
        }
        // Its buildings go first and the district last. Once it is pillaged, a building
        // that was repaired inside it is safe.
        !tile.pillaged
    }

    /// Strategic bombing additionally requires an unoccupied land target:
    /// shipped Civilopedia_Concepts_Text.xml:1041 says "if no land unit
    /// currently occupies the target location". Unlike ground pillage's
    /// district garrison check, this includes civilians/support, all owners,
    /// and improvements too. Barbarian camps still require entering the tile.
    pub(super) fn air_pillageable_at(&self, pid: usize, pos: Pos) -> bool {
        self.map
            .get(pos)
            .is_some_and(|tile| tile.improvement.as_deref() != Some("barbarian_camp"))
            && self.pillageable_at(pid, pos)
            && !self.unit_ids_at(pos).iter().any(|id| {
                matches!(
                    self.rules.units[self.units[id].kind].domain.as_deref(),
                    None | Some("land")
                )
            })
    }

    /// What a raid pays `pid` where the row says `base`: more the further the raider has
    /// come in the technologies or the civics, whichever is further (`adbec8`, `adbd68` and
    /// `adc028` in the library; 36 of 36 logged raids).
    pub(crate) fn scaled_pillage_amount(&self, pid: usize, yield_type: &str, base: f64) -> f64 {
        if yield_type == "heal" {
            return base;
        }
        // `GAME_COST_ESCALATION` 1000: ten times the base with either tree finished.
        let grown = (base * (100.0 + 9.0 * self.game_progress_percent(pid)) / 100.0).floor();
        let card = 100.0 + self.policy_effect(pid, crate::name!("pillage_yield_pct"));
        (self.game_speed.scale(grown).floor() * card / 100.0).floor()
    }

    pub(super) fn grant_pillage_yield(
        &mut self,
        pid: usize,
        uid: u32,
        yield_type: &str,
        base: f64,
    ) {
        let amount = self.scaled_pillage_amount(pid, yield_type, base);
        if yield_type == "heal" {
            if let Some(unit) = self.units.get_mut(&uid) {
                unit.hp = (unit.hp + amount.round() as i32).min(100);
            }
        } else {
            self.credit_plunder(pid, yield_type, amount);
        }
    }

    /// What was pillaged goes to `pid`. Healing is the pillaging unit's alone.
    pub(super) fn credit_plunder(&mut self, pid: usize, yield_type: &str, amount: f64) {
        match yield_type {
            "" | "none" | "heal" => {}
            "science" => self.players[pid].research_overflow += amount,
            "faith" => self.players[pid].faith += amount,
            "culture" => self.players[pid].civic_overflow += amount,
            "gold" => self.players[pid].gold += amount,
            unknown => panic!("unknown pillage yield {unknown:?}"),
        }
    }

    /// The yield and the amount of it that pillaging this improvement or
    /// district pays.
    fn plunder_of(&self, source: &str, improvement: bool) -> (String, f64) {
        if improvement {
            let spec = &self.rules.improvements[source];
            return (
                spec.plunder_type.clone().unwrap_or_default(),
                spec.plunder_amount,
            );
        }
        // An Oppidum pays nothing where its Industrial Zone would.
        let source = Name::new(source);
        let own = &self.rules.districts[source];
        let spec = if own.plunder_type.is_some() {
            own
        } else {
            &self.rules.districts[self.district_family(source)]
        };
        (
            spec.plunder_type.clone().unwrap_or_default(),
            spec.plunder_amount,
        )
    }

    pub(super) fn grant_pillage_reward(
        &mut self,
        pid: usize,
        uid: u32,
        source: &str,
        improvement: bool,
        coastal: bool,
    ) {
        let (yield_type, base) = self.plunder_of(source, improvement);
        let bonuses = if improvement {
            self.rules.improvements[source].bonus_pillage.clone()
        } else {
            BTreeMap::new()
        };
        self.grant_pillage_yield(pid, uid, &yield_type, base);
        for (ability, bonus) in bonuses {
            if self.has_ability(pid, &ability)
                && (ability != "knarr" || self.has_thunderbolt_raids(pid))
            {
                self.grant_pillage_yield(pid, uid, &bonus.yield_type, bonus.amount);
            }
        }

        let chapel_effect = if improvement {
            "pillage_improvement_faith"
        } else {
            "pillage_district_faith"
        };
        let chapel_faith = self
            .cities
            .values()
            .filter(|city| city.owner == pid)
            .map(|city| self.city_building_effect(city, chapel_effect))
            .sum::<f64>();
        if chapel_faith > 0.0 {
            self.grant_pillage_yield(pid, uid, "faith", chapel_faith);
        }

        if coastal {
            self.pay_for_loot(pid, uid);
        }
    }

    /// Loot is a flat Standard-speed +50 Gold from every Coastal Raid that plunders
    /// something; it is not a percentage of a Gold reward and also applies to heal raids.
    fn pay_for_loot(&mut self, pid: usize, uid: u32) {
        let loot = self.promotion_effect(&self.units[&uid], crate::name!("coastal_raid_gold"));
        self.players[pid].gold += self.game_speed.scale(loot);
    }

    pub(super) fn pillage_tile(
        &mut self,
        pid: usize,
        uid: u32,
        pos: Pos,
        coastal: bool,
        award_spoils: bool,
    ) -> Result<(), String> {
        if !self.pillageable_at(pid, pos) {
            return Err("nothing pillageable there".into());
        }
        // `pillages`: tiles and district layers this seat has pillaged,
        // barbarian camps included. The same evaluator reading as the
        // capture counters above.
        bump(&mut self.players[pid], "pillages");
        let enemy = self.map.tiles[&pos]
            .owner_city
            .and_then(|city| self.cities.get(&city))
            .map(|city| city.owner);
        if let Some(enemy) = enemy {
            let participant = self.units[&uid].clone();
            self.record_war_unit_participation(&participant, enemy);
        }
        if self.map.tiles[&pos].improvement.as_deref() == Some("barbarian_camp") {
            return self
                .clear_barbarian_camp(uid, pos, coastal && award_spoils)
                .then_some(())
                .ok_or_else(|| "barbarian camp is no longer active".to_string());
        }
        let (source, improvement) = if let Some(improvement) = self.map.tiles[&pos].improvement {
            self.map.tiles.get_mut(&pos).unwrap().pillaged = true;
            (improvement, true)
        } else {
            let district = self.map.tiles[&pos].district.unwrap();
            let cid = self.map.tiles[&pos].owner_city.unwrap();
            let building = self.next_building_to_fall(&self.cities[&cid], district, pos);
            if let Some(building) = building {
                self.pillage_buildings(cid, [building]);
                (district, false)
            } else if !self.map.tiles[&pos].pillaged {
                self.map.tiles.get_mut(&pos).unwrap().pillaged = true;
                (district, false)
            } else {
                return Err("district is already fully pillaged".to_string());
            }
        };
        self.note_league_pillage(pid, pos);
        // A raid from the sea leaves nobody on the tile to strike back at.
        if let Some(city) = self.map.tiles[&pos].owner_city.filter(|_| !coastal) {
            self.a_free_city_was_hurt(city, pid);
        }
        self.scatter_aircraft_from(pos);
        if award_spoils {
            self.grant_pillage_reward(pid, uid, &source, improvement, coastal);
            if let Some(enemy) = enemy {
                let (yield_type, base) = self.plunder_of(&source, improvement);
                let amount = self.scaled_pillage_amount(pid, &yield_type, base);
                self.share_plunder(pid, enemy, &yield_type, amount);
            }
        }
        Ok(())
    }

    pub(crate) fn repairable_improvement_owner(&self, position: Pos) -> Option<usize> {
        (self.territory_owner_at(position)).filter(|_| self.improvement_is_repairable(position))
    }

    fn improvement_is_repairable(&self, position: Pos) -> bool {
        let Some(tile) = self.map.get(position) else {
            return false;
        };
        // Coastal inundation is separate from ordinary pillage. A Builder
        // cannot repair the improvement while the lowland is still flooded.
        // A later fishery on submerged coast is not itself flooded.
        let Some(improvement) = tile.improvement else {
            return false;
        };
        if !tile.pillaged || tile.flooded {
            return false;
        }
        // Respect host-refused REPAIR on this plot (e.g., an active drought
        // omitted from the live plot export) before planning spends the turn.
        if self
            .blocked_improvements
            .get(&position)
            .is_some_and(|refused| refused.contains(&Name::new("repair")))
        {
            return false;
        }
        // "This improvement cannot be repaired while a drought is in progress."
        !tile.drought
            || (self.what_a_drought_plunders()).is_none_or(|names| !names.contains(&improvement))
    }

    /// The units whose charges build. Those of a Missionary or a Medic do other things.
    fn has_a_build_charge(unit: &Unit) -> bool {
        let builds = matches!(
            unit.kind.as_str(),
            "builder"
                | "military_engineer"
                | "legion"
                | "toa"
                | "nau"
                | "dogsled_hunter"
                | "jahazi"
        );
        builds && unit.charges > 0
    }

    /// What `unit` may do to the land under it. To clear a feature the game asks for a
    /// build charge and not for a kind of unit (`bd6c74`), so a Legion or a Military
    /// Engineer cuts Woods too. A harvest and planting are for civilians (`bccd04`,
    /// `bd3dc4`).
    pub(super) fn land_operations(&self, pid: usize, unit: &Unit) -> Vec<String> {
        if !Self::has_a_build_charge(unit) || unit.moves_left <= 0.0 {
            return Vec::new();
        }
        let mut operations = self.builder_operations(pid, unit.pos);
        if unit.kind != "builder" {
            let clears = |operation: &String| {
                matches!(
                    operation.as_str(),
                    "chop_woods" | "chop_rainforest" | "clear_marsh"
                )
            };
            operations.retain(clears);
        }
        operations
    }

    /// Whatever still has a build charge repairs any improvement, whoever may build it,
    /// and keeps the charge (`fc0880`: `ValidRepairOnly` is 0 in every row): a Legion or
    /// a Military Engineer as well as a Builder, and on nobody's land too.
    pub(super) fn can_repair_improvement(&self, pid: usize, uid: u32) -> bool {
        self.units.get(&uid).is_some_and(|unit| {
            unit.owner == pid
                && Self::has_a_build_charge(unit)
                && unit.moves_left > 0.0
                && self.improvement_is_repairable(unit.pos)
                && (self.territory_owner_at(unit.pos))
                    .is_none_or(|owner| self.builder_may_improve_territory(pid, owner))
        })
    }

    pub(super) fn do_repair_improvement(&mut self, pid: usize, uid: u32) -> Result<(), String> {
        if !self.can_repair_improvement(pid, uid) {
            return Err("the unit cannot repair this improvement".into());
        }
        let position = self.units[&uid].pos;
        self.map.tiles.get_mut(&position).unwrap().pillaged = false;
        self.forget_the_temple_of_artemis(position);
        let builder = self.units.get_mut(&uid).unwrap();
        builder.moves_left = 0.0;
        builder.acted = true;
        Ok(())
    }

    /// `UNITOPERATION_REPAIR_ROUTE` (`bd8ed8`): a build charge, Movement and a pillaged
    /// road, on anybody's land.
    pub(super) fn can_repair_road(&self, pid: usize, unit: &Unit) -> bool {
        let tile = &self.map.tiles[&unit.pos];
        unit.owner == pid
            && Self::has_a_build_charge(unit)
            && unit.moves_left > 0.0
            && tile.pillaged_road > 0
    }

    pub(super) fn do_repair_road(&mut self, pid: usize, uid: u32) -> Result<(), String> {
        let unit = self.own_unit(pid, uid)?;
        if !self.can_repair_road(pid, &unit) {
            return Err("the unit cannot repair a road here".into());
        }
        let tile = self.map.tiles.get_mut(&unit.pos).unwrap();
        tile.build_road(tile.pillaged_road);
        self.ends_its_turn_at_work(uid);
        Ok(())
    }

    /// `UNITOPERATION_REMOVE_IMPROVEMENT` (`fc05d8`): a build charge, Movement and an
    /// improvement that may go, on land its owner may build on or where the improvement is
    /// its own. Not on contaminated or flooded ground.
    pub(super) fn can_remove_improvement(&self, pid: usize, unit: &Unit) -> bool {
        let tile = &self.map.tiles[&unit.pos];
        let may_go = |improvement: Name| improvement.as_str() != "feitoria";
        unit.owner == pid
            && Self::has_a_build_charge(unit)
            && unit.moves_left > 0.0
            && tile.improvement.is_some_and(may_go)
            && !tile.flooded
            && !self.fallout_at(unit.pos)
            && (tile.improvement_owner == Some(pid)
                || (self.territory_owner_at(unit.pos))
                    .is_some_and(|owner| self.builder_may_improve_territory(pid, owner)))
    }

    /// The land under it is bare again. No charge is spent (`bd7f70`).
    pub(super) fn do_remove_improvement(&mut self, pid: usize, uid: u32) -> Result<(), String> {
        let unit = self.own_unit(pid, uid)?;
        if !self.can_remove_improvement(pid, &unit) {
            return Err("the unit cannot remove an improvement here".into());
        }
        let tile = self.map.tiles.get_mut(&unit.pos).unwrap();
        tile.improvement = None;
        tile.jahazi_boats = false;
        tile.improvement_owner = None;
        tile.pillaged = false;
        self.ends_its_turn_at_work(uid);
        Ok(())
    }

    fn ends_its_turn_at_work(&mut self, uid: u32) {
        let unit = self.units.get_mut(&uid).unwrap();
        unit.moves_left = 0.0;
        unit.acted = true;
    }

    /// `UNITOPERATION_CLEAR_CONTAMINATION`: "Nuclear contamination can be
    /// cleaned from affected tiles by Builder and Military Engineer units.
    /// Cleaning a contaminated tile takes 1 build charge."
    pub(crate) fn can_clear_contamination(&self, pid: usize, uid: u32) -> bool {
        self.units.get(&uid).is_some_and(|unit| {
            unit.owner == pid
                && matches!(
                    unit.kind.as_str(),
                    "builder" | "military_engineer" | "legion"
                )
                && unit.charges > 0
                && unit.moves_left > 0.0
                && self.fallout_at(unit.pos)
        })
    }

    pub(super) fn do_clear_contamination(&mut self, pid: usize, uid: u32) -> Result<(), String> {
        if !self.can_clear_contamination(pid, uid) {
            return Err("unit cannot clear contamination here".into());
        }
        let position = self.units[&uid].pos;
        self.map.tiles.get_mut(&position).unwrap().fallout_until = 0;
        let unit = self.units.get_mut(&uid).unwrap();
        unit.charges -= 1;
        unit.moves_left = 0.0;
        unit.acted = true;
        // A Legion out of charges is still a Legion.
        let spent = unit.charges <= 0 && self.rules.units[unit.kind].class != "military";
        if spent {
            self.remove_unit(uid);
        }
        Ok(())
    }

    pub(super) fn do_coastal_raid(
        &mut self,
        pid: usize,
        uid: u32,
        target: Pos,
    ) -> Result<(), String> {
        let unit = self.own_unit(pid, uid)?;
        let Some(prize) = self.coastal_raid_prize(pid, &unit, target) else {
            return Err("unit cannot coastal raid that tile".into());
        };
        match prize {
            RaidPrize::Unit(met) => self.raid_a_unit(uid, met),
            RaidPrize::Village => {
                self.claim_village(uid, target);
                self.pay_for_loot(pid, uid);
            }
            RaidPrize::Plunder => {
                self.pillage_tile(pid, uid, target, true, true)?;
                self.note_barbarian_pillage(uid);
            }
        }
        // The raid is the ship's last act of the turn (`fbecd0`), unless raids cost it
        // nothing: a Barbary Corsair keeps what it has.
        let sails_on = self.raids_at_no_cost(&unit);
        if let Some(unit) = self.units.get_mut(&uid) {
            if !sails_on {
                unit.moves_left = 0.0;
            }
            unit.acted = true;
        }
        Ok(())
    }

    /// `CORSAIR_LESS_MOVEMENT_RAID`, `COASTAL_RAID_ADVANCED_MOVEMENT_COST` 0.
    pub(crate) fn raids_at_no_cost(&self, unit: &Unit) -> bool {
        let raids = crate::name!("advanced_coastal_raid");
        (self.rules.units[unit.kind].effects.get_name(raids)).is_some_and(|free| free > 0.0)
    }

    /// The tiles `unit` may raid from where it is.
    pub(super) fn coastal_raid_targets(&self, pid: usize, unit: &Unit) -> Vec<Pos> {
        if !self.can_coastal_raid(pid, unit) {
            return Vec::new();
        }
        let mut targets = self.nbrs(unit.pos).to_vec();
        targets.retain(|target| self.coastal_raid_prize(pid, unit, *target).is_some());
        targets
    }

    /// Whether a Coastal Raid of `unit` on `target` is allowed and would plunder it.
    pub(crate) fn raid_would_plunder(&self, pid: usize, unit: &Unit, target: Pos) -> bool {
        self.coastal_raid_prize(pid, unit, target) == Some(RaidPrize::Plunder)
    }

    /// What a Coastal Raid of `unit` on `target` would meet, if the raid is allowed
    /// (`fbf354` and `bc8740` in the library). The ship is at sea and has its whole
    /// Movement or the price of a pillage; the land is nobody's or an enemy's; and no
    /// armed unit and nobody the raider is at peace with stands there.
    fn coastal_raid_prize(&self, pid: usize, unit: &Unit, target: Pos) -> Option<RaidPrize> {
        let afloat = |pos: Pos| {
            let tile = self.map.get(pos);
            tile.is_some_and(|tile| self.rules.is_water(tile))
        };
        let has_the_movement = self.raids_at_no_cost(unit)
            || unit.moves_left + 1e-9 >= self.pillage_price(unit).min(self.unit_max_moves(unit.id));
        let tile = self.map.get(target)?;
        if !self.can_coastal_raid(pid, unit)
            || !has_the_movement
            || !afloat(unit.pos)
            || afloat(target)
            || !self.rules.is_passable(tile)
            || self.wdist(unit.pos, target) != 1
            || self.city_at(target).is_some()
            || (self.territory_owner_at(target)).is_some_and(|owner| !self.is_at_war(pid, owner))
        {
            return None;
        }
        // Whoever is met first is what the raid goes for. A religious unit alone does
        // not make a raid, and yet draws one off what stands on its tile.
        let (mut met, mut worth_it) = (None, false);
        for id in self.unit_ids_at(target) {
            let other = &self.units[id];
            let spec = &self.rules.units[other.kind];
            if spec.domain.as_deref() == Some("air") {
                continue;
            }
            if self.can_fight(other) || !self.is_at_war(pid, other.owner) {
                return None;
            }
            met = met.or(Some(*id));
            worth_it |= spec.class != "religious";
        }
        let village =
            tile.improvement.as_deref() == Some("goody_hut") && !self.players[pid].is_barbarian;
        let ours = tile.improvement.is_some() && tile.improvement_owner == Some(pid);
        let plunder = !ours && self.pillageable_at(pid, target);
        if !worth_it && !village && !plunder {
            return None;
        }
        Some(match met {
            Some(met) => RaidPrize::Unit(met),
            None if village => RaidPrize::Village,
            None => RaidPrize::Plunder,
        })
    }

    /// A Coastal Raid met the unarmed `met`. A Settler or a Builder is taken aboard,
    /// one that can retreats, a support unit is destroyed, and nobody else minds.
    /// A ship that escorts somebody takes no prisoner.
    fn raid_a_unit(&mut self, uid: u32, met: u32) {
        let (raider, victim) = (&self.units[&uid], &self.units[&met]);
        let (owner, deck, escorts) = (raider.owner, raider.pos, raider.linked_to.is_some());
        let (old, kind, ashore) = (victim.owner, victim.kind, victim.pos);
        if Self::unit_is_taken_alive(kind.as_str()) {
            if escorts {
                return;
            }
            self.take_alive(owner, met);
            let same_layer = |id: &u32| self.shares_stacking_layer(self.units[id].kind, kind);
            if !self.unit_ids_at(deck).iter().any(same_layer) {
                self.relocate(met, deck);
            }
        } else if self.rules.units[kind].class == "support" {
            self.lose_to_captor(owner, met);
        } else {
            self.retreats_from_captor(met, ashore);
            return;
        }
        self.on_unit_lost(old);
    }

    pub(super) fn can_coastal_raid(&self, pid: usize, unit: &Unit) -> bool {
        let spec = &self.rules.units[unit.kind];
        spec.promotion_class == "naval_raider"
            || (spec.promotion_class == "naval_melee" && self.has_thunderbolt_raids(pid))
    }

    pub(crate) fn air_capacity_at(&self, pid: usize, pos: Pos) -> i32 {
        let mut capacity = 0;
        if let Some(cid) = self.city_at(pos) {
            let city = &self.cities[&cid];
            if city.owner == pid && !city.center_pillaged {
                capacity += 1;
            }
        }
        if let Some(tile) = self.map.get(pos) {
            if let Some(city) = tile.owner_city.and_then(|cid| self.cities.get(&cid)) {
                if city.owner == pid {
                    if let Some(district) = tile.district {
                        if self.district_is_family(district, crate::name!("aerodrome"))
                            && !tile.pillaged
                        {
                            capacity += self.rules.districts[district].air_slots;
                            // Marina Raskova.
                            capacity += i32::from(city.keepsakes.air_slots);
                            capacity += city
                                .buildings
                                .iter()
                                .filter(|building| {
                                    !city.pillaged_buildings.contains(*building)
                                        && self.building_district_is_active(city, building)
                                })
                                .map(|building| {
                                    self.rules.buildings[building]
                                        .effects
                                        .get("air_slots")
                                        .copied()
                                        .unwrap_or(0.0) as i32
                                })
                                .sum::<i32>();
                        }
                    }
                }
            }
            let owner = match tile.owner_city {
                Some(cid) => self.cities.get(&cid).map(|city| city.owner),
                None => tile.improvement_owner,
            };
            if owner == Some(pid)
                && tile.improvement.as_deref() == Some("airstrip")
                && !tile.pillaged
            {
                capacity += self.rules.improvements["airstrip"]
                    .effects
                    .get("air_slots")
                    .copied()
                    .unwrap_or(3.0) as i32;
            }
        }
        capacity += self
            .unit_ids_at(pos)
            .iter()
            .filter(|id| self.units[id].owner == pid && self.units[id].kind == "aircraft_carrier")
            .map(|id| {
                2 + self.promotion_effect(&self.units[id], crate::name!("aircraft_slots")) as i32
            })
            .sum::<i32>();
        capacity
    }

    pub(super) fn air_units_at(&self, pid: usize, pos: Pos) -> i32 {
        self.unit_ids_at(pos)
            .iter()
            .filter(|id| {
                self.units[id].owner == pid
                    && self.rules.units[self.units[id].kind].domain.as_deref() == Some("air")
            })
            .count() as i32
    }

    pub(super) fn can_air_base_at(&self, pid: usize, pos: Pos, moving: Option<u32>) -> bool {
        let occupied = self.air_units_at(pid, pos)
            - moving
                .and_then(|uid| self.units.get(&uid))
                .is_some_and(|unit| unit.pos == pos) as i32;
        self.air_capacity_at(pid, pos) > occupied && !self.enemy_holds(pid, pos)
    }

    /// The Anti-Air Strength a unit brings to a fight by itself. A soldier has all
    /// that adds to its Combat Strength, but nothing from its ground, its works or
    /// its formation, whose tiers add a flat 7 here.
    pub(super) fn unit_anti_air_strength(&self, unit: &Unit) -> f64 {
        let spec = &self.rules.units[unit.kind];
        let guns = self.anti_air_guns(unit);
        if spec.class != "military" {
            return guns + self.unpaid_fuel_strength(unit);
        }
        guns + self.unit_strength(unit, true)
            - spec.strength.max(1.0)
            - self.unit_formation_bonus(unit)
            - self.rules.parameters.fortification(unit.fortify_turns)
            - self.gdr_armor_bonus(unit)
    }

    /// Anti-Air Strength itself, before what a unit has of its player.
    pub(super) fn anti_air_guns(&self, unit: &Unit) -> f64 {
        let spec = &self.rules.units[unit.kind];
        // Since the Maya & Gran Colombia update, both formation tiers add a
        // flat +7 Anti-Air Strength rather than their +10/+17 combat bonus.
        spec.anti_air_strength
            + if unit.formation > 0 { 7.0 } else { 0.0 }
            + if unit.kind == "giant_death_robot"
                && self.tree_effect(unit.owner, "gdr_air_defense") > 0.0
                && self.unit_modifier_grants_promotion(unit, "gdr_aa_defense")
            {
                // The promotion can also be attached without researching Advanced AI.
                // Read its amount once from the selected ruleset in either case.
                self.rules
                    .techs
                    .get("advanced_ai")
                    .and_then(|tech| tech.effects.get("gdr_anti_air_strength"))
                    .copied()
                    .unwrap_or(40.0)
            } else {
                0.0
            }
    }

    pub(super) fn air_matchup_bonus(&self, unit: &Unit, opponent: &Unit) -> f64 {
        match self.rules.units[opponent.kind].promotion_class.as_str() {
            "air_fighter" => {
                self.promotion_effect(unit, crate::name!("vs_air_fighter"))
                    + self.ability_against_fighter(unit)
            }
            "air_bomber" => self.promotion_effect(unit, crate::name!("vs_air_bomber")),
            _ => 0.0,
        }
    }

    pub(super) fn priority_damage_support(&mut self, pid: usize, uid: u32, defender_id: u32) {
        let attacker = self.units[&uid].clone();
        let defender = self.units[&defender_id].clone();
        self.record_war_unit_participation(&attacker, defender.owner);
        self.record_war_unit_participation(&defender, attacker.owner);
        self.apply_unit_damage(uid, defender_id, 65);
        let killed = self.units[&defender_id].hp <= 0;
        self.record_emergency_combat(pid, defender.owner, killed);
        self.leave_a_battle(defender.pos, pid, defender.owner, killed);
        self.award_unit_combat_xp(uid, &defender, true, true, killed);
        if killed {
            bump(&mut self.players[pid], "kills");
            self.tally_combat_death(pid, defender_id);
            self.remove_unit(defender_id);
            self.on_unit_lost(defender.owner);
        }
    }

    pub(super) fn do_priority_target(
        &mut self,
        pid: usize,
        uid: u32,
        target: Pos,
    ) -> Result<(), String> {
        let attacker = self.own_unit(pid, uid)?;
        let spec = &self.rules.units[attacker.kind];
        let air = spec.domain.as_deref() == Some("air");
        if !self.unit_has_priority_target(&attacker)
            || attacker.moves_left <= 0.0
            || attacker.attacks_left <= 0
            || (!air && self.is_embarked(&attacker))
            || self.wdist(
                if air {
                    self.air_operation_origin(uid)
                } else {
                    attacker.pos
                },
                target,
            ) > self.unit_attack_range(uid)
            || (!air && !self.unit_has_line_of_sight(uid, target))
        {
            return Err("unit cannot priority target there".into());
        }
        let visible = self.player_vision_frame(pid);
        let viewers = self.visibility_viewers(pid);
        if !self.strike_target_visible_at(pid, target, visible.as_ref(), &viewers) {
            return Err("unit cannot priority target there".into());
        }
        let Some(defender_id) = self.priority_target_for(pid, uid, target) else {
            return Err("no escorted support unit to priority target".into());
        };

        if air {
            self.do_priority_air_strike(pid, uid, defender_id, target);
        } else {
            self.priority_damage_support(pid, uid, defender_id);
            self.consume_unit_attack(uid);
        }
        Ok(())
    }

    /// ★ Whether a district or wonder built on `pos` keeps the feature there
    /// (`FeatureSpec::stays_under_districts`: Floodplains and Volcanic Soil).
    /// Every district and wonder used to clear it, so no flood ever reached a
    /// district and a Dam protected nothing that stood on its river.
    pub(super) fn feature_stays_under_districts(&self, pos: Pos) -> bool {
        self.map
            .get(pos)
            .and_then(|tile| tile.feature.as_deref())
            .and_then(|feature| self.rules.features.get(feature))
            .is_some_and(|spec| spec.stays_under_districts)
    }

    /// Clears `pos` for a district or a wonder: the improvement goes, a feature
    /// that neither stays under buildings nor is `kept`, and a Bonus resource,
    /// which `Resource_Harvests` has a row for. Any other resource stays.
    pub(super) fn clear_for_building(&mut self, pos: Pos, kept: bool) {
        let keeps_feature = kept || self.feature_stays_under_districts(pos);
        let harvested = self.map.tiles[&pos]
            .resource
            .and_then(|resource| self.rules.resources.get_interned(resource))
            .is_some_and(|resource| resource.harvest.is_some());
        let tile = self.map.tiles.get_mut(&pos).unwrap();
        tile.improvement = None;
        tile.pillaged = false;
        if !keeps_feature {
            tile.feature = None;
        }
        if harvested {
            tile.resource = None;
        }
    }

    /// Premier League season 6, Public Transport gold. This also covers
    /// simultaneous BBG teams that predate the dedicated CPL profile.
    pub(super) fn league_protects_farms(&self, pid: usize, district: Name) -> bool {
        (self.base_ruleset == crate::setup::BaseRuleset::CplPractice || self.league_team_seat(pid))
            && self.district_is_family(district, crate::name!("neighborhood"))
            && self.has_policy(pid, "public_transport")
    }

    /// PUBLICTRANSPORT_FARMREPLACEGOLD applies when the district replaces
    /// the Farm. A purchased district can skip the foundation. A queued
    /// district clears the Farm here once and has none left at completion.
    pub(super) fn clear_for_district(
        &mut self,
        pid: usize,
        district: Name,
        pos: Pos,
        kept: bool,
    ) -> bool {
        if self.base_ruleset.uses_bbg()
            && self.map.tiles[&pos].improvement == Some(crate::name!("farm"))
            && self.district_is_family(district, crate::name!("neighborhood"))
            && self.has_policy(pid, "public_transport")
        {
            if self.base_ruleset == crate::setup::BaseRuleset::CplPractice
                || self.league_team_seat(pid)
            {
                return false;
            }
            let amount = self.policy_effect(pid, crate::name!("farm_replacement_gold_per_appeal"));
            if amount != 0.0 {
                self.players[pid].gold += amount * f64::from(self.tile_appeal(pos).max(0));
            }
        }
        self.clear_for_building(pos, kept);
        true
    }

    pub(super) fn place_district_foundation(
        &mut self,
        pid: usize,
        cid: u32,
        district: &str,
        pos: Pos,
    ) -> bool {
        if self.map.get(pos).is_some_and(|tile| {
            tile.district_foundation
                .as_ref()
                .is_some_and(|foundation| foundation.district == district)
        }) {
            return true;
        }
        let district = Name::new(district);
        if !self.district_sites(cid, district).contains(&pos) {
            return false;
        }
        // Freeze the same quote the city used to choose this site. In a
        // mirror the host may already be offering a different discount.
        let cost = self.item_cost_for_city(pid, cid, &Item::District { district, pos });
        let spec = &self.rules.districts[district];
        let specialty = spec.specialty;
        let kept = self.players[pid].civ == "Vietnam" && specialty;
        if !self.clear_for_district(pid, district, pos, kept) {
            return false;
        }
        let tile = self.map.tiles.get_mut(&pos).unwrap();
        tile.district_foundation = Some(DistrictFoundation { district, cost });
        if specialty {
            self.compare_district_family(pid, self.district_family(district));
        }
        true
    }

    pub(super) fn do_produce(&mut self, pid: usize, cid: u32, item: &Item) -> Result<(), String> {
        match self.cities.get(&cid) {
            Some(c) if c.owner == pid => {}
            _ => return Err("not your city".into()),
        }
        if !self.can_produce(pid, cid, item) {
            return Err("cannot produce that".into());
        }
        if let Some(better) = self.exp_setup_item(pid, cid, item) {
            if self.can_produce(pid, cid, &better) {
                self.exp_count(pid, "exp_setups_moved", 1);
                return self.do_produce(pid, cid, &better);
            }
        }
        if let Item::District { district, pos } = item {
            if !self.place_district_foundation(pid, cid, district, *pos) {
                return Err("district placement failed".into());
            }
        }
        if let Item::Wonder { wonder, pos } = item {
            if !self.begin_wonder(cid, *wonder, *pos) {
                return Err("wonder placement failed".into());
            }
        }
        let old = self.cities[&cid].queue.first().cloned();
        if old.as_ref() == Some(item) {
            return Ok(());
        }
        if !self.commit_unit_resource(pid, cid, item) {
            return Err("insufficient strategic resources".into());
        }
        let city = self.cities.get_mut(&cid).unwrap();
        if let Some(old_item) = old {
            // The same wonder on another plot keeps the work it has: a
            // city's wonder work is not tied to its plot (see
            // `Game::saved_item_progress`).
            if !Self::same_item_work(&old_item, item) {
                let old_key = Self::item_progress_key(&old_item);
                let leftover = Self::leftover_production(city);
                let paid = city.production - leftover;
                city.production_progress.insert(old_key, paid);
                city.production = leftover;
            }
            city.production += Self::take_saved_item_progress(city, item);
        } else {
            let overflow = city.production;
            city.production = Self::take_saved_item_progress(city, item) + overflow;
        }
        city.queue = vec![item.clone()];
        Ok(())
    }

    /// What a Delegation or an Embassy costs at this game's speed, in fives.
    pub(crate) fn diplomatic_mission_gold(&self, standard: f64) -> f64 {
        Self::round_purchase_cost(self.game_speed.scale(standard))
    }

    /// `GlobalParameters.PURCHASE_DIVISOR = 5`: unit purchases round down to
    /// a multiple of five after conversion and discounts.
    pub(super) fn round_purchase_cost(cost: f64) -> f64 {
        (cost / 5.0 + 1e-9).floor() * 5.0
    }

    #[cfg(test)]
    pub(super) fn rock_band_purchase_cost(&self, pid: usize) -> f64 {
        let base = self.item_cost_for(
            pid,
            &Item::Unit {
                unit: crate::name!("rock_band"),
            },
        );
        Self::round_purchase_cost(base * 2.0)
    }

    pub(crate) fn naturalist_purchase_cost(&self, pid: usize) -> f64 {
        let base = self.item_cost_for(
            pid,
            &Item::Unit {
                unit: crate::name!("naturalist"),
            },
        );
        Self::round_purchase_cost(base * 2.0)
    }

    /// What the city asks its owner for the unit, or `None` where it does not sell it so.
    /// Kept for the life of one [`QueryMemo`] guard, the span in which nothing the price
    /// reads (units on their tiles, the head of the queue) can change.
    pub(super) fn unit_purchase_cost_for_formation(
        &self,
        pid: usize,
        cid: u32,
        unit: &str,
        formation: u8,
        currency: &str,
    ) -> Option<f64> {
        let currency = Currency::named(currency)?;
        let (&unit, _) = self.rules.units.get_key_value(unit)?;
        let key = (pid, cid, unit, formation, currency);
        self.memo.purchase_price.remembered(key, || {
            self.players.get(pid)?;
            Shop::of(&Buyer::of(self, pid), cid)?.unit_price(unit, formation, currency)
        })
    }

    /// Gitarja (Indonesia's only leader): every naval military unit may be
    /// bought with Faith. Shipped `TRAIT_LEADER_EXALTED_GODDESS`
    /// ("Naval units can be purchased with Faith"); live Indonesia games
    /// export Faith prices for Galleys, Quadriremes, Caravels, Privateers and
    /// Ironclads that the model used to refuse.
    pub(crate) fn exalted_goddess_naval(player: &Player, spec: &crate::rules::UnitSpec) -> bool {
        player.civ == "Indonesia"
            && spec.class == "military"
            && matches!(spec.domain.as_deref(), Some("sea"))
    }

    /// Aksumite Legacy: Ethiopia buys Archaeologists with Faith
    /// (`TRAIT_FAITH_ARCHAEOLOGIST`).
    pub(crate) fn aksumite_archaeologist(player: &Player, unit: &str) -> bool {
        player.civ == "Ethiopia" && unit == "archaeologist"
    }

    /// Aksumite Legacy: and Archaeological Museums
    /// (`TRAIT_FAITH_MUSEUM_ARTIFACT`).
    pub(crate) fn aksumite_museums(player: &Player) -> bool {
        player.civ == "Ethiopia"
    }

    /// Whether `pid` may buy land soldiers with Faith. In Gathering Storm that
    /// is the Grand Master's Chapel's alone: `GOV_FAITH_PURCHASE_*` hang on
    /// `BUILDING_GOV_FAITH`, and `Expansion2_RemoveData.xml` deletes the
    /// `THEOCRACY_FAITH_PURCHASE_*` rows Theocracy had in the base game. What
    /// Theocracy keeps is 15% off every Faith purchase.
    pub(crate) fn faith_buys_land_soldiers(&self, pid: usize) -> bool {
        let source = crate::name!("faith_purchase_land_units");
        self.cities
            .values()
            .any(|city| city.owner == pid && self.city_building_effect(city, source) > 0.0)
    }

    /// What a purchase would be charged this moment, for a client to print
    /// beside the offer. It reads the derivations `apply` charges from and
    /// decides nothing: applying the action always recomputes the price.
    pub fn purchase_quote(&self, pid: usize, action: &Action) -> Option<f64> {
        match action {
            Action::Buy {
                city,
                unit,
                formation,
                currency,
            } => self.unit_purchase_cost_for_formation(pid, *city, unit, *formation, currency),
            Action::BuyBuilding {
                city,
                building,
                currency,
            } => self.building_price(pid, *city, building, Currency::named(currency)?),
            Action::BuyDistrict {
                city,
                district,
                pos,
                currency,
            } => self.district_price(pid, *city, *district, *pos, Currency::named(currency)?),
            Action::BuyPlot { cost, .. } => Some(*cost),
            _ => None,
        }
    }

    #[cfg(test)]
    pub(super) fn do_buy(
        &mut self,
        pid: usize,
        cid: u32,
        unit: &str,
        currency: &str,
    ) -> Result<(), String> {
        self.do_buy_formation(pid, cid, unit, 0, currency)
    }

    /// Buy a unit where the city sells it ([`Shop::unit_price`]). A purchase the host refused
    /// lately has no price either: live run civvis-20260811T230324Z sent one refused
    /// `UNIT_MISSIONARY` purchase on 177 turns in a row.
    pub(super) fn do_buy_formation(
        &mut self,
        pid: usize,
        cid: u32,
        unit: &str,
        formation: u8,
        currency: &str,
    ) -> Result<(), String> {
        if self.cities.get(&cid).is_none_or(|city| city.owner != pid) {
            return Err("not your city".into());
        }
        let price = self.unit_purchase_cost_for_formation(pid, cid, unit, formation, currency);
        let Some((currency, cost)) = Currency::named(currency).zip(price) else {
            return Err("unit cannot be purchased that way".into());
        };
        if currency.held_by(&self.players[pid]) + f64::EPSILON < cost {
            return Err("cannot afford".into());
        }
        let unit = Name::new(unit);
        let strategic_payment = self.purchase_resource(cid, unit, formation);
        if !self.has_purchase_resource(cid, unit, formation) {
            return Err("insufficient strategic resources".into());
        }
        if unit == crate::name!("spy") {
            *currency.purse_of(&mut self.players[pid]) -= cost;
            self.grant_spy(pid, cid);
            return Ok(());
        }
        let placed = self
            .place_bought_unit(cid, unit)
            .ok_or_else(|| "no space to place unit".to_string())?;

        self.finish_new_unit(pid, cid, placed, formation);
        // The live purchase forecast and every seat in private FFA start
        // with the unit on the board, able to defend but out of movement.
        // Preserve charges, attacks and formation eligibility. See
        // docs/CPL_FFA_MOVEMENT.md for the same-turn host observations.
        if self.duel_trades == Some(DuelTrades::CplFfa)
            || (pid == MIRRORED_SEAT && !self.host_observed.is_empty())
        {
            self.units.get_mut(&placed).unwrap().moves_left = 0.0;
        }
        if unit == crate::name!("warrior_monk") {
            // In India a city sells them for a religion that is not its own.
            let faith = self.faith_of_new_monks(pid, self.cities[&cid].pos);
            self.units.get_mut(&placed).unwrap().religion = faith.map(str::to_string);
        } else if self.rules.units[unit].class == "religious" {
            self.units.get_mut(&placed).unwrap().religion =
                self.city_religion(&self.cities[&cid]).map(str::to_string);
        }

        *currency.purse_of(&mut self.players[pid]) -= cost;
        if let Some((resource, amount)) = strategic_payment {
            self.spend_strategic_resource(pid, resource, amount);
            self.give_off_carbon(pid, resource, amount, Burner::Unit);
        }
        if unit == crate::name!("rock_band") || unit == crate::name!("naturalist") {
            bump(&mut self.players[pid], &format!("purchased:{unit}"));
        }
        Ok(())
    }

    /// The strategic resource that `cid` charges for a bought unit beside its price, and how
    /// much of it.
    pub(super) fn purchase_resource(
        &self,
        cid: u32,
        unit: Name,
        formation: u8,
    ) -> Option<(Name, f64)> {
        let item = match formation {
            0 => Item::Unit { unit },
            _ => Item::Formation { unit, formation },
        };
        self.rules.units[unit]
            .requires_resource
            .map(|resource| (resource, self.unit_resource_cost(cid, &item)))
            .filter(|(_, amount)| *amount > 0.0)
    }

    /// Whether the owner of `cid` holds the resource it charges for the unit. What a paused
    /// build of the same unit has set aside pays for that build alone.
    pub(super) fn has_purchase_resource(&self, cid: u32, unit: Name, formation: u8) -> bool {
        let owner = self.cities[&cid].owner;
        self.purchase_resource(cid, unit, formation)
            .is_none_or(|(resource, amount)| {
                self.strategic_stockpile(owner, resource) + f64::EPSILON >= amount
            })
    }

    /// Whether a unit bought in `cid` finds a tile to stand on.
    pub(super) fn has_room_for_purchase(&self, cid: u32, unit: Name) -> bool {
        let religious = self.rules.units[unit].class == "religious";
        (religious && self.open_holy_site(cid).is_some())
            || self.city_unit_start(&self.cities[&cid], unit).is_some()
    }

    /// Put a bought unit on the map: a religious one on the city's Holy Site while that has
    /// room, anything else where the city starts its kind.
    fn place_bought_unit(&mut self, cid: u32, unit: Name) -> Option<u32> {
        if self.rules.units[unit].class != "religious" {
            return self.place_city_unit(cid, unit);
        }
        let owner = self.cities[&cid].owner;
        let placed = match self.open_holy_site(cid) {
            Some(site) => self.spawn_unit(unit.as_str(), owner, site),
            None => self.place_city_unit(cid, unit)?,
        };
        self.give_spread_charges_of(cid, placed);
        Some(placed)
    }

    /// The city's working Holy Site, unless a religious or a foreign unit stands on it.
    fn open_holy_site(&self, cid: u32) -> Option<Pos> {
        let city = &self.cities[&cid];
        city.districts.iter().find_map(|(district, position)| {
            (self.district_is_family(district, crate::name!("holy_site"))
                && self.district_is_active(city, district, *position)
                && self
                    .map
                    .get(*position)
                    .is_some_and(|tile| self.rules.is_passable(tile) && !self.rules.is_water(tile))
                && self.unit_ids_at(*position).iter().all(|uid| {
                    let other = &self.units[uid];
                    other.owner == city.owner && self.rules.units[other.kind].class != "religious"
                }))
            .then_some(*position)
        })
    }

    /// The spread charges that `cid`'s buildings add go with the unit it sold. `spawn_unit`
    /// has given it those of the city it stands in, which may be another of its owner's or none.
    pub(super) fn give_spread_charges_of(&mut self, cid: u32, uid: u32) {
        let unit = &self.units[&uid];
        if !units::carries_spread_charges(&self.rules.units[unit.kind], unit.kind.as_str()) {
            return;
        }
        let bonus = |cid: u32| {
            let effect = crate::name!("religious_unit_spread_charges");
            self.city_building_effect(&self.cities[&cid], effect) as i32
        };
        let change = bonus(cid) - self.city_at(unit.pos).map_or(0, bonus);
        self.units.get_mut(&uid).unwrap().charges += change;
    }

    pub(super) fn do_buy_building(
        &mut self,
        pid: usize,
        cid: u32,
        building: &str,
        currency: &str,
    ) -> Result<(), String> {
        if self.cities.get(&cid).is_none_or(|city| city.owner != pid) {
            return Err("not your city".into());
        }
        let item = Item::Building {
            building: Name::new(building),
        };
        if !self.rules.buildings.contains_key(building) {
            return Err("no such building".into());
        }
        if self.congress_forbids_building(Name::new(building)) {
            return Err("World Congress prohibits that building".into());
        }
        if self.cities[&cid]
            .buildings
            .iter()
            .any(|owned| owned == building)
        {
            return Err("building cannot be purchased that way".into());
        }
        let Some(currency) = Currency::named(currency) else {
            return Err("building cannot be purchased that way".into());
        };
        let price = self.building_price(pid, cid, building, currency);
        let cost = price.ok_or_else(|| match currency {
            Currency::Gold => "building cannot be purchased with Gold".to_string(),
            Currency::Faith => "building cannot be purchased with Faith".to_string(),
        })?;
        if currency.held_by(&self.players[pid]) + f64::EPSILON < cost {
            return Err("cannot afford".into());
        }
        if !self.complete_item(pid, cid, &item) {
            return Err("building purchase failed".into());
        }
        *currency.purse_of(&mut self.players[pid]) -= cost;
        self.finish_purchased_building(cid, &item);
        Ok(())
    }

    /// What the city asks its owner for the building, or `None` where it does not sell it
    /// so ([`Shop::building_price`]).
    fn building_price(
        &self,
        pid: usize,
        cid: u32,
        building: &str,
        currency: Currency,
    ) -> Option<f64> {
        self.players.get(pid)?;
        let (&building, _) = self.rules.buildings.get_key_value(building)?;
        Shop::of(&Buyer::of(self, pid), cid)?.building_price(building, currency)
    }

    pub(crate) fn building_faith_purchase_cost(
        &self,
        pid: usize,
        cid: u32,
        building: &str,
    ) -> Option<f64> {
        self.building_price(pid, cid, building, Currency::Faith)
    }

    pub(crate) fn building_gold_purchase_cost(
        &self,
        pid: usize,
        cid: u32,
        building: &str,
    ) -> Option<f64> {
        self.building_price(pid, cid, building, Currency::Gold)
    }

    pub(super) fn finish_purchased_building(&mut self, cid: u32, item: &Item) {
        let key = Self::item_progress_key(item);
        let city = self.cities.get_mut(&cid).unwrap();
        let was_active = city.queue.first() == Some(item);
        city.queue.retain(|queued| queued != item);
        city.production_progress.remove(&key);
        if was_active {
            city.production = 0.0;
        }
    }

    /// What the city asks its owner for the district on `pos`, or `None` where it does not
    /// sell it so ([`Shop::district_price`]).
    fn district_price(
        &self,
        pid: usize,
        cid: u32,
        district: Name,
        pos: Pos,
        currency: Currency,
    ) -> Option<f64> {
        self.players.get(pid)?;
        Shop::of(&Buyer::of(self, pid), cid)?.district_price(district, pos, currency)
    }

    pub(super) fn do_buy_district(
        &mut self,
        pid: usize,
        cid: u32,
        district: &str,
        pos: Pos,
        currency: &str,
    ) -> Result<(), String> {
        if self.cities.get(&cid).is_none_or(|city| city.owner != pid) {
            return Err("not your city".into());
        }
        let district = Name::new(district);
        let price = Currency::named(currency).and_then(|currency| {
            let price = self.district_price(pid, cid, district, pos, currency)?;
            Some((currency, price))
        });
        let Some((currency, cost)) = price else {
            return Err("district cannot be purchased that way".into());
        };
        if currency.held_by(&self.players[pid]) + f64::EPSILON < cost {
            return Err("cannot afford".into());
        }
        if !self.complete_item(pid, cid, &Item::District { district, pos }) {
            return Err("district placement failed".into());
        }
        *currency.purse_of(&mut self.players[pid]) -= cost;
        Ok(())
    }

    pub(super) fn do_buy_plot(&mut self, pid: usize, cid: u32, pos: Pos) -> Result<(), String> {
        let cost = self
            .plot_purchase_cost(pid, cid, pos)
            .ok_or_else(|| "plot cannot be purchased by that city".to_string())?;
        if self.players[pid].gold + f64::EPSILON < cost {
            return Err("cannot afford".into());
        }
        self.players[pid].gold -= cost;
        let bought = self.map.tiles.get_mut(&pos).unwrap();
        bought.change_hands(Some(cid));
        let city = self.cities.get_mut(&cid).unwrap();
        if !city.owned_tiles.contains(&pos) {
            city.owned_tiles.push(pos);
        }
        self.take_sites_inside(cid, &[pos]);
        Ok(())
    }

    /// Remove one of `pid`'s own units, as the host's Delete button does.
    /// The host refuses to disband a wounded unit. Across 70 live logs
    /// (2026-11-10), 82 of 83 orders to delete a wounded unit were refused and
    /// all 28 for a unit at full health went through.
    ///
    /// Nor does it disband a unit that is only levied (`b7ec04`), nor a Great Prophet,
    /// who is no unit here.
    pub(crate) fn unit_can_be_disbanded(&self, unit: u32) -> bool {
        self.units
            .get(&unit)
            .is_some_and(|unit| unit.hp >= 100 && unit.levied_from.is_none())
    }

    pub(super) fn do_disband_unit(&mut self, pid: usize, unit: u32) -> Result<(), String> {
        if self.units.get(&unit).is_none_or(|u| u.owner != pid) {
            return Err("not your unit".into());
        }
        if !self.unit_can_be_disbanded(unit) {
            return Err("a wounded or a levied unit cannot be disbanded".into());
        }
        self.remove_unit(unit);
        self.on_unit_lost(pid);
        Ok(())
    }

    pub(super) fn do_research(&mut self, pid: usize, tech: &str) -> Result<(), String> {
        // Not a seat's decision on an arena: the tree is climbed the same
        // way by both sides, cheapest technology first, and nobody is asked
        // — see `arena_auto_research`.
        if self.is_arena() {
            return Err("an arena researches on its own".into());
        }
        let current = self.players[pid].research.as_deref().map(Name::new);
        if current.is_some() && self.host_research_quotes.contains_key(&pid) {
            return self.switch_host_research(pid, tech);
        }
        if current.is_some_and(|current| current == tech) {
            return Err("already researching this technology".into());
        }
        if !self.available_techs(pid).iter().any(|t| t == tech) {
            return Err("tech unavailable".into());
        }
        if let Some(current) = current {
            // "Any research progress on a technology is not lost": it waits on
            // the node (TechTree.lua:1114 reads GetResearchProgress for each).
            let player = &mut self.players[pid];
            let worked = std::mem::take(&mut player.research_progress);
            player.banked_eurekas.insert(current, worked);
        }
        self.begin_research(pid, tech);
        Ok(())
    }

    /// Put a technology under study: banked overflow and any eureka the
    /// side has earned go on the new node. The caller has banked what was
    /// under study and checked that the technology is open.
    pub(super) fn begin_research(&mut self, pid: usize, tech: &str) {
        let node = Name::new(tech);
        // TechTree.lua:1114 includes both partial research and earned
        // Eurekas, even when no node is currently under study.
        let progress = self
            .host_research_progress(pid, node)
            .unwrap_or_else(|| self.banked_science(pid, node));
        let p = &mut self.players[pid];
        p.banked_eurekas.remove(&node);
        p.research = Some(tech.to_string());
        p.research_progress = progress;
        self.study_with_science(pid, 0.0);
    }

    pub(super) fn do_civic(&mut self, pid: usize, civic: &str) -> Result<(), String> {
        // An arena pays no Culture and has no civics tree to spend it on.
        if self.is_arena() {
            return Err("an arena has no civics tree".into());
        }
        let current = self.players[pid].civic.as_deref().map(Name::new);
        if current.is_some_and(|current| current == civic) {
            return Err("already working on this civic".into());
        }
        if !self.available_civics(pid).iter().any(|c| c == civic) {
            return Err("civic unavailable".into());
        }
        if let Some(current) = current {
            // CivicsTree.lua:1289 reads GetCulturalProgress for each node.
            let player = &mut self.players[pid];
            let worked = std::mem::take(&mut player.civic_progress);
            player.banked_inspirations.insert(current, worked);
        }
        let node = Name::new(civic);
        let progress = self.banked_culture(pid, node);
        let p = &mut self.players[pid];
        p.banked_inspirations.remove(&node);
        p.civic = Some(civic.to_string());
        p.civic_progress = progress;
        self.study_with_culture(pid, 0.0);
        Ok(())
    }

    /// UnitPanel.lua:544-548 exposes operations only with movement left.
    /// Keep the historical zero-movement exceptions outside private FFA,
    /// including stationary Traders in the live bridge: its board carries the
    /// lobby's `duel_trades` too, and reports every waiting Trader with no
    /// movement, so the profile alone grounded all of them.
    pub(super) fn ffa_operation_lacks_movement(&self, unit: &Unit) -> bool {
        self.simulated_cpl_ffa() && unit.moves_left <= 0.0
    }

    pub(super) fn do_fortify(&mut self, pid: usize, uid: u32) -> Result<(), String> {
        let u = self.own_unit_ref(pid, uid)?;
        if self.ffa_operation_lacks_movement(u) {
            return Err("fortifying needs movement left".into());
        }
        if !self.unit_can_fortify(u) {
            return Err("only unembarked land military units can fortify".into());
        }
        if u.fortified {
            return Err("unit is already fortified".into());
        }
        self.units.update_in_place(&uid, |mu| {
            mu.fortified = true;
            if !mu.acted {
                mu.fortify_turns = mu.fortify_turns.max(1);
            }
            mu.moves_left = 0.0;
        });
        Ok(())
    }

    /// Units whose same-turn actions in `planned` (from `since` onward) spent
    /// all movement or replaced/consumed the unit before `Action::Fortify`.
    /// Used only by the live bridge to suppress `FORTIFY` orders Civ VI refuses
    /// at `moves == 0`, keeping simulator `do_fortify` semantics intact.
    pub fn unit_moves_exhausted_before_fortify(
        &self,
        planned: &Game,
        since: usize,
    ) -> BTreeSet<u32> {
        let mut exhausted = BTreeSet::new();
        let mut sim_moves: BTreeMap<u32, f64> = BTreeMap::new();
        let mut sim_pos: BTreeMap<u32, Pos> = BTreeMap::new();
        let mut consumed_hops: BTreeMap<u32, usize> = BTreeMap::new();
        let promote_keeps_moves = self.civ_effect(0, crate::name!("promote_no_finish_moves")) > 0.0;
        for (seat, action) in planned.log.since(since) {
            if *seat != 0 {
                continue;
            }
            match action {
                Action::MoveTo { unit, to } | Action::Move { unit, to } => {
                    let Some(u) = self.units.get(unit) else {
                        continue;
                    };
                    let hops: Vec<Pos> = planned
                        .chronicle
                        .unit_move_trails
                        .iter()
                        .filter(|trail| trail.unit == *unit && trail.turn == planned.turn)
                        .flat_map(|trail| trail.path.iter().skip(1).copied())
                        .collect();
                    let done = consumed_hops.entry(*unit).or_insert(0);
                    let steps: Vec<Pos> = if matches!(action, Action::MoveTo { .. }) {
                        if let Some(reached) = hops.iter().skip(*done).position(|hex| *hex == *to) {
                            let s = hops[*done..*done + reached].to_vec();
                            *done += reached + 1;
                            s
                        } else {
                            Vec::new()
                        }
                    } else {
                        if hops.get(*done) == Some(to) {
                            *done += 1;
                        }
                        Vec::new()
                    };
                    let mut cur = *sim_pos.entry(*unit).or_insert(u.pos);
                    let mut rem = *sim_moves.entry(*unit).or_insert(u.moves_left);
                    for next in steps.into_iter().chain(std::iter::once(*to)) {
                        if next != cur {
                            let cost = self.unit_step_cost(*unit, cur, next);
                            rem = (rem - cost).max(0.0);
                            cur = next;
                        }
                    }
                    sim_pos.insert(*unit, cur);
                    sim_moves.insert(*unit, rem);
                }
                Action::Swap { unit, other } => {
                    if let (Some(u), Some(o)) = (self.units.get(unit), self.units.get(other)) {
                        let from = *sim_pos.entry(*unit).or_insert(u.pos);
                        let to = *sim_pos.entry(*other).or_insert(o.pos);
                        let cost_u = self.unit_step_cost(*unit, from, to);
                        let cost_o = self.unit_step_cost(*other, to, from);
                        let rem_u =
                            (*sim_moves.entry(*unit).or_insert(u.moves_left) - cost_u).max(0.0);
                        let rem_o =
                            (*sim_moves.entry(*other).or_insert(o.moves_left) - cost_o).max(0.0);
                        sim_pos.insert(*unit, to);
                        sim_pos.insert(*other, from);
                        sim_moves.insert(*unit, rem_u);
                        sim_moves.insert(*other, rem_o);
                    }
                }
                Action::Pillage { unit } => {
                    if let Some(u) = self.units.get(unit) {
                        let pillage_cost = self.pillage_price(u);
                        let rem = (*sim_moves.entry(*unit).or_insert(u.moves_left) - pillage_cost)
                            .max(0.0);
                        sim_moves.insert(*unit, rem);
                    }
                }
                Action::Attack { unit, .. } | Action::Ranged { unit, .. } => {
                    if let Some(u) = self.units.get(unit) {
                        if !self.moves_after_attacking(u) {
                            sim_moves.insert(*unit, 0.0);
                        }
                    }
                }
                Action::Promote { unit, .. } => {
                    if !promote_keeps_moves {
                        sim_moves.insert(*unit, 0.0);
                    }
                }
                Action::UpgradeUnit { unit }
                | Action::DisbandUnit { unit }
                | Action::CondemnHeretic { unit, .. }
                | Action::PlunderTradeRoute { unit }
                | Action::AirRebase { unit, .. }
                | Action::Paradrop { unit, .. }
                | Action::Jump { unit, .. }
                | Action::AirPatrol { unit, .. } => {
                    sim_moves.insert(*unit, 0.0);
                }
                Action::CombineUnits { unit, with } => {
                    sim_moves.insert(*unit, 0.0);
                    sim_moves.insert(*with, 0.0);
                }
                Action::Fortify { unit } if sim_moves.get(unit).is_some_and(|&rem| rem <= 0.0) => {
                    exhausted.insert(*unit);
                }
                _ => {}
            }
        }
        exhausted
    }

    pub(super) fn do_promote(
        &mut self,
        pid: usize,
        uid: u32,
        promotion: &str,
    ) -> Result<(), String> {
        let (moves_left, unit_kind) = {
            let unit = self.own_unit_ref(pid, uid)?;
            (unit.moves_left, unit.kind)
        };
        if moves_left <= 0.0 {
            return Err("unit has no movement left".into());
        }
        if !self
            .available_promotions(uid)
            .iter()
            .any(|name| name == promotion)
        {
            return Err("promotion unavailable".into());
        }
        let extra_charges = self.rules.promotions[promotion]
            .effects
            .get("religious_charges")
            .copied()
            .unwrap_or(0.0);
        let rock_band = unit_kind == crate::name!("rock_band");
        let promotion_keeps_moves =
            self.civ_effect(pid, crate::name!("promote_no_finish_moves")) > 0.0;
        let class = self.rules.units[unit_kind].promotion_class.as_str();
        if matches!(class, "rock_band" | "religious_apostle") {
            self.players[pid]
                .promotions_taken
                .insert(Name::new(promotion));
        }
        let fights = self.can_fight(&self.units[&uid]);
        let distinguished = {
            let unit = self.units.get_mut(&uid).unwrap();
            let extra_first_promotion = unit.extra_first_promotion;
            unit.extra_first_promotion = false;
            unit.promotions.insert(Name::new(promotion));
            unit.charges += extra_charges as i32;
            if rock_band {
                // Concert outcomes raise Cultural Communicator level before the
                // newly earned promotion is chosen. Consuming the choice must not
                // raise it a second time; the initial promotion likewise leaves a
                // new band at level 1.
                unit.xp = 0;
            } else {
                unit.level = (unit.level + 1).min(MAX_LEVEL);
                if extra_first_promotion {
                    unit.xp = unit.xp.max(Self::promotion_threshold(unit.level));
                }
            }
            // `EXPERIENCE_PROMOTE_HEALED`: not for an Apostle or a Rock Band, which
            // have no Strength to fight a soldier with.
            if fights {
                unit.hp = (unit.hp + 50).min(100);
            }
            if !promotion_keeps_moves {
                unit.moves_left = 0.0;
                unit.attacks_left = 0;
            }
            unit.acted = true;
            unit.fortified = false;
            unit.fortify_turns = 0;
            // The fourth promotion makes level 5: 13 of 13 logged ones paid, and 0 of 69 thirds.
            !rock_band && unit.level == 5
        };
        if distinguished {
            let counter = self.players[pid]
                .counters
                .entry("distinguished_units".to_string())
                .or_insert(0);
            let first = *counter == 0;
            *counter += 1;
            self.add_historic_moment(
                pid,
                if first {
                    "MOMENT_UNIT_HIGH_LEVEL_FIRST"
                } else {
                    "MOMENT_UNIT_HIGH_LEVEL"
                },
            );
        }
        Ok(())
    }

    pub(super) fn do_upgrade(
        &mut self,
        pid: usize,
        uid: u32,
        requested: &str,
    ) -> Result<(), String> {
        let (target, _, _) = self
            .unit_gold_upgrade_offer(pid, uid)
            .ok_or_else(|| "unit cannot upgrade here or the cost is unaffordable".to_string())?;
        if target != requested {
            return Err(format!("unit upgrades to {target}, not {requested}"));
        }
        self.do_upgrade_unit(pid, uid)
    }

    /// Return the resulting formation size if these two units may combine.
    pub(crate) fn can_combine_units(&self, pid: usize, a: u32, b: u32) -> Option<u8> {
        let (a, b) = (self.units.get(&a)?, self.units.get(&b)?);
        // Two combat units on one plot have to unstack before they combine: the
        // live archive has 112 refusals there and no combine.
        if a.owner != pid
            || b.owner != pid
            || a.id == b.id
            || a.kind != b.kind
            || self.players[pid].is_minor
            || a.levied_from.is_some()
            || b.levied_from.is_some()
            || a.linked_to.is_some()
            || b.linked_to.is_some()
            // Only the unit that gives the order needs Movement (`b819cc`, `af4204`).
            || a.moves_left <= 0.0
            || self.wdist(a.pos, b.pos) != 1
            || self.rules.units[a.kind].class != "military"
            || self.rules.units[a.kind].domain.as_deref() == Some("air")
            || !self.rules.units[a.kind].can_formations
            || !self.rules.units[a.kind].can_combine
        {
            return None;
        }
        match (a.formation, b.formation) {
            (0, 0) if self.formation_unlocked(pid, &a.kind, 1) => Some(1),
            (0, 1) | (1, 0) if self.formation_unlocked(pid, &a.kind, 2) => Some(2),
            _ => None,
        }
    }

    pub(super) fn do_combine_units(&mut self, pid: usize, a: u32, b: u32) -> Result<(), String> {
        let formation = self
            .can_combine_units(pid, a, b)
            .ok_or_else(|| "units cannot form a Corps or Army".to_string())?;
        let ua = self.units[&a].clone();
        let ub = self.units[&b].clone();
        // On all 473 archived Corps and Army combines of live games with two
        // distinct starting plots and no movement callback, the command's actor
        // stayed on its own plot, also when the consumed partner had more XP.
        // All 453 same-turn readbacks average the two current HP values, not
        // the constituents', and round a half upward.
        let (survivor, consumed) = (a, b);
        let hp = (ua.hp + ub.hp + 1) / 2;
        let promotions = ua.promotions.union(&ub.promotions).cloned().collect();
        let xp_bonus_pct = ua.xp_bonus_pct.max(ub.xp_bonus_pct);
        let damage_dealt = ua.damage_dealt.saturating_add(ub.damage_dealt);
        let production_cost = self.unit_accounting_cost(&ua) + self.unit_accounting_cost(&ub);
        self.remove_combined_unit(consumed);
        let unit = self.units.get_mut(&survivor).unwrap();
        unit.formation = formation;
        // Veteran experience transfers even though the actor's ID lives on.
        unit.xp = ua.xp.max(ub.xp);
        unit.level = ua.level.max(ub.level);
        unit.damage_dealt = damage_dealt;
        unit.production_cost = production_cost;
        unit.hp = hp;
        unit.promotions = promotions;
        unit.xp_bonus_pct = xp_bonus_pct;
        unit.moves_left = 0.0;
        unit.attacks_left = 0;
        unit.acted = true;
        if formation == 1 {
            bump(&mut self.players[pid], "corps");
        }
        self.note_formation_moment(pid, survivor);
        Ok(())
    }

    pub(super) fn can_link_units(&self, pid: usize, a: u32, b: u32) -> bool {
        self.formation_with(pid, a, b).is_some()
    }

    pub(super) fn do_link_units(&mut self, pid: usize, a: u32, b: u32) -> Result<(), String> {
        let Some(party) = self.formation_with(pid, a, b) else {
            return Err("units cannot form a linked formation".into());
        };
        if party.last() == Some(&a) {
            self.unlink(a);
        }
        self.bind_formation(&party);
        Ok(())
    }

    pub(super) fn do_unlink_units(&mut self, pid: usize, uid: u32) -> Result<(), String> {
        if self.own_unit_ref(pid, uid)?.linked_to.is_none() {
            return Err("unit is not linked".to_string());
        }
        self.unlink(uid);
        Ok(())
    }

    /// Adopt a form of government. Civ 6 charges nothing for a form the
    /// civilization has never run — "your people are enthusiastic to try this
    /// new form of government" — and charges Anarchy for going back to one
    /// they have already lived under. Anarchy is `GOVERNMENT_BASE_ANARCHY_TURNS`
    /// turns without a government at all: no Science, Culture, Gold or Faith,
    /// no policy slots, and no second change until it ends.
    pub(super) fn do_government(&mut self, pid: usize, g: &str) -> Result<(), String> {
        let spec = self
            .rules
            .governments
            .get(g)
            .ok_or_else(|| "government unavailable".to_string())?;
        let p = &self.players[pid];
        if let Some(c) = &spec.civic {
            if !p.civics.contains(c) {
                return Err("government unavailable".into());
            }
        }
        if p.anarchy_turns > 0 {
            return Err("the empire is in Anarchy".into());
        }
        if p.government.as_deref() == Some(g) {
            return Err("already that government".into());
        }
        let past = p.past_governments.contains(g);
        let Some(price) = self.government_change_cost(pid) else {
            return Err("a government changes on a turn a civic is completed".into());
        };
        if price > 0.0 {
            self.open_policy_deck(pid)?;
        }
        self.players[pid].policy_clock.governed = Some(self.turn);
        if past {
            self.players[pid].anarchy_turns = GOVERNMENT_BASE_ANARCHY_TURNS;
            self.players[pid].pending_government = Some(g.to_string());
            self.players[pid].government = None;
            self.note(
                pid,
                "General",
                format!("fell into Anarchy on the way back to {}", pretty(g)),
                None,
            );
            return Ok(());
        }
        self.install_government(pid, g);
        Ok(())
    }

    /// Seat a government and reseat the cards under its slot layout.
    pub(super) fn install_government(&mut self, pid: usize, g: &str) {
        self.players[pid].government = Some(g.to_string());
        self.players[pid].past_governments.insert(g.to_string());
        self.remember_government_of_tier(pid, g);
        self.note_government_tier_moment(pid, g);
        self.players[pid].pending_government = None;
        self.players[pid].anarchy_turns = 0;
        self.prune_policies_to_government(pid);
        self.note(pid, "General", format!("adopted {}", pretty(g)), None);
    }

    /// Is this civilization between governments? Anarchy suspends the
    /// government's own bonus, its policy slots and the empire's Science,
    /// Culture, Gold and Faith until the new government takes power.
    pub fn in_anarchy(&self, pid: usize) -> bool {
        self.players
            .get(pid)
            .is_some_and(|player| player.anarchy_turns > 0)
    }

    /// Serve a turn of Anarchy, seating the waiting government when the last
    /// one is served.
    pub(super) fn process_anarchy(&mut self, pid: usize) {
        if self.players[pid].anarchy_turns == 0 {
            return;
        }
        self.players[pid].anarchy_turns -= 1;
        if self.players[pid].anarchy_turns > 0 {
            return;
        }
        if let Some(government) = self.players[pid].pending_government.clone() {
            self.install_government(pid, &government);
        }
    }

    pub(super) fn do_slot_policy(&mut self, pid: usize, policy: Name) -> Result<(), String> {
        if !self.policy_available(pid, policy) {
            return Err("policy unavailable".into());
        }
        if self.host_policy_change_blocked(pid) {
            return Err("host policy change window closed".into());
        }
        let mut next = self.players[pid].policies.clone();
        next.insert(policy);
        if !self.policies_fit(pid, &next) {
            return Err("no free slot for that card".into());
        }
        self.open_policy_deck(pid)?;
        self.players[pid].policies = next;
        Ok(())
    }

    pub(super) fn do_unslot_policy(&mut self, pid: usize, policy: &str) -> Result<(), String> {
        let policy = Name::new(policy);
        if !self.players[pid].policies.contains(&policy) {
            return Err("policy not slotted".into());
        }
        if self.host_policy_change_blocked(pid) {
            return Err("host policy change window closed".into());
        }
        self.open_policy_deck(pid)?;
        self.players[pid].policies.remove(&policy);
        Ok(())
    }

    pub(super) fn do_defending_district_strike(
        &mut self,
        pid: usize,
        cid: u32,
        position: Pos,
        target: Pos,
    ) -> Result<(), String> {
        let city = self
            .cities
            .get(&cid)
            .filter(|city| city.owner == pid)
            .ok_or_else(|| "not your city".to_string())?;
        let mut district = self
            .defending_district_state(cid, position)
            .ok_or_else(|| "city has no defending district at source".to_string())?;
        if !self.defending_district_can_strike(city, &district) {
            return Err("defending district cannot strike".into());
        }
        if self.wdist(position, target) > 2 || !self.has_line_of_sight(position, target, true) {
            return Err("target out of range or sight".into());
        }
        let visible = self.player_vision_frame(pid);
        let viewers = self.visibility_viewers(pid);
        if !self.combat_target_visible_at(pid, target, visible.as_ref(), &viewers) {
            return Err("target is not visible".into());
        }
        if self.city_at(target).is_some() || self.defending_district_at(target).is_some() {
            return Err("defensible districts cannot target each other".into());
        }
        // See `peaceful_foreign_unit_at`.
        if self.peaceful_foreign_unit_at(pid, target) {
            return Err("a unit we are at peace with stands there".into());
        }
        let military = self.units_at(target).into_iter().filter(|id| {
            let unit = &self.units[id];
            unit.owner != pid
                && self.is_at_war(pid, unit.owner)
                && self.rules.units[unit.kind].class == "military"
                && self.unit_currently_visible_to(*id, pid)
        });
        let defender_id = self
            .who_is_struck(military)
            .ok_or_else(|| "no enemy military target".to_string())?;
        let defender = self.units[&defender_id].clone();
        self.record_war_unit_participation(&defender, pid);
        let (attack, defense) = self.district_unit_strike_strengths(cid, &district, &defender);
        let dealt = damage(attack, defense, &self.rules.parameters, &mut self.rng);
        self.units.get_mut(&defender_id).unwrap().hp -= dealt;
        let defender_dead = self.units[&defender_id].hp <= 0;
        self.record_emergency_combat(pid, defender.owner, defender_dead);
        self.leave_a_battle(target, pid, defender.owner, defender_dead);
        if !defender_dead {
            self.award_district_fire_xp(defender_id, pid);
        } else {
            self.record_kill(pid, None, &defender);
            let owner = self.units[&defender_id].owner;
            self.remove_unit(defender_id);
            self.on_unit_lost(owner);
        }
        if district.struck {
            district.extra_strikes_used += 1;
        }
        district.struck = true;
        self.set_defending_district_state(cid, district);
        Ok(())
    }

    pub fn are_friends(&self, first: usize, second: usize) -> bool {
        self.same_team(first, second)
            || (first < self.players.len()
                && second < self.players.len()
                && self.players[first]
                    .friends_until
                    .get(&second)
                    .is_some_and(|until| *until > self.turn))
    }

    pub fn alliance_with(&self, first: usize, second: usize) -> Option<&AllianceState> {
        self.players
            .get(first)?
            .alliances
            .get(&second)
            .filter(|alliance| alliance.ends > self.turn)
    }

    /// Typed diplomatic alliances expire and level; a pre-game team is an
    /// untyped permanent alliance. Callers that only need allied/not-allied
    /// semantics should use this predicate.
    pub fn are_allied(&self, first: usize, second: usize) -> bool {
        self.same_team(first, second) || self.alliance_with(first, second).is_some()
    }

    /// An outgoing delegation/embassy has one visibility level.  The precise
    /// mission kind remains observable because an Embassy replaces, rather
    /// than stacks with, the earlier Delegation.
    pub fn diplomatic_mission_to(
        &self,
        source: usize,
        target: usize,
    ) -> Option<&DiplomaticMission> {
        self.players.get(source)?.diplomatic_missions.get(&target)
    }

    /// A relationship-facing attitude that joins the persistent diplomatic
    /// ledger to the leader's agenda.  `agenda_opinion` intentionally stays a
    /// narrow leader-preference score for backwards-compatible AI callers;
    /// this is the wider state a diplomacy screen needs.
    pub fn relationship_opinion(&self, observer: usize, subject: usize) -> f64 {
        self.relationship_opinion_reading(observer, subject, &mut |pid, measure| {
            self.agenda_measure(pid, measure)
        })
    }

    fn relationship_opinion_reading(
        &self,
        observer: usize,
        subject: usize,
        read: &mut dyn FnMut(usize, &str) -> f64,
    ) -> f64 {
        if observer == subject || observer >= self.players.len() || subject >= self.players.len() {
            return 0.0;
        }
        let mut opinion = self.agenda_opinion_reading(observer, subject, read);
        opinion -= self.players[observer]
            .grievances
            .get(&subject)
            .copied()
            .unwrap_or(0.0)
            .min(100.0);
        if self.players[observer]
            .denounced_until
            .get(&subject)
            .is_some_and(|until| *until > self.turn)
        {
            opinion -= 50.0;
        }
        if self.is_at_war(observer, subject) {
            opinion -= 100.0;
        } else if self.are_allied(observer, subject) {
            opinion += 50.0;
        } else if self.are_friends(observer, subject) {
            opinion += 30.0;
        }
        // A delegation/embassy is sent *to* the observer.  It improves the
        // recipient's attitude towards its sender; it does not make the
        // sender automatically like the recipient in return.
        if self.diplomatic_mission_to(subject, observer).is_some() {
            opinion += 5.0;
        }
        opinion.clamp(-100.0, 100.0)
    }

    /// The directional diplomatic state that a leader presents to one other
    /// leader.  Friendly/Neutral/Unfriendly are inferred from the live
    /// relationship ledger; the named treaty and conflict states take
    /// precedence exactly as they do in the Civ VI ribbon.
    pub fn relationship_state(&self, observer: usize, subject: usize) -> &'static str {
        self.relationship_state_reading(observer, subject, &mut |pid, measure| {
            self.agenda_measure(pid, measure)
        })
    }

    /// `relationship_state` from each of `civs` toward each of them, in order.
    /// Agendas compare a civilization with the whole world, so scoring every
    /// pair directly would be cubic in civilizations; each comparison's raw
    /// measure is worked out once here instead.
    pub fn relationship_states_among(&self, civs: &[usize]) -> Vec<Vec<&'static str>> {
        let mut measured: Vec<(String, Vec<Option<f64>>)> = Vec::new();
        let mut read = |pid: usize, measure: &str| {
            let index = measured
                .iter()
                .position(|(name, _)| name == measure)
                .unwrap_or_else(|| {
                    measured.push((measure.to_string(), vec![None; self.players.len()]));
                    measured.len() - 1
                });
            *measured[index].1[pid].get_or_insert_with(|| self.agenda_measure(pid, measure))
        };
        civs.iter()
            .map(|&observer| {
                civs.iter()
                    .map(|&subject| self.relationship_state_reading(observer, subject, &mut read))
                    .collect()
            })
            .collect()
    }

    fn relationship_state_reading(
        &self,
        observer: usize,
        subject: usize,
        read: &mut dyn FnMut(usize, &str) -> f64,
    ) -> &'static str {
        if self.is_at_war(observer, subject) {
            "war"
        } else if self.are_allied(observer, subject) {
            "allied"
        } else if self.are_friends(observer, subject) {
            "declared_friend"
        } else if self.players.get(observer).is_some_and(|player| {
            player
                .denounced_until
                .get(&subject)
                .is_some_and(|until| *until > self.turn)
        }) {
            "denounced"
        } else {
            let opinion = self.relationship_opinion_reading(observer, subject, read);
            if opinion >= 15.0 {
                "friendly"
            } else if opinion <= -15.0 {
                "unfriendly"
            } else {
                "neutral"
            }
        }
    }

    /// A denouncement ends on the denouncer's own turn, so whoever moves before
    /// them sees it for one turn more (`iPlayerOrderAdjustment`,
    /// `DiplomacyActionView.lua:1489-1500`).
    pub(crate) fn denounced_active(&self, denouncer: usize, target: usize) -> bool {
        self.players
            .get(denouncer)
            .and_then(|player| player.denounced_until.get(&target))
            .is_some_and(|until| {
                *until > self.turn || (*until == self.turn && denouncer > self.current)
            })
    }

    pub(super) fn valid_promise_kind(kind: &str) -> bool {
        matches!(
            kind,
            "no_settling" | "no_conversion" | "no_spying" | "no_excavating"
        )
    }

    /// Record conduct that makes a Discuss promise available to the affected
    /// leader.  Incidents are deliberately directional: a city converted for
    /// America is not a reason for England to request a promise from the
    /// converter, unless England was itself affected by a later action.
    pub(super) fn record_diplomatic_incident(
        &mut self,
        affected: usize,
        offender: usize,
        kind: &str,
    ) {
        let major = |player: usize| {
            self.players
                .get(player)
                .is_some_and(|leader| leader.alive && leader.is_major())
        };
        if affected == offender
            || !major(affected)
            || !major(offender)
            || !Self::valid_promise_kind(kind)
            // None of 84 cities founded within 8 hexes of an enemy cost anything.
            || self.is_at_war(affected, offender)
        {
            return;
        }
        let refused_until = self.promise_refused_until(offender, affected, kind);
        self.players[affected]
            .diplomatic_incidents
            .entry(offender)
            .or_default()
            .insert(
                kind.to_string(),
                DiplomaticIncident {
                    occurred: self.turn,
                    // A new incident is a fresh reason to Discuss, even if
                    // an older request was recently refused.
                    requestable_at: self.turn,
                    refused_until,
                },
            );
        if refused_until > self.turn {
            self.add_direct_grievances(
                affected,
                offender,
                PROMISE_REFUSED_AND_CONTINUED_GRIEVANCES,
            );
        }
    }

    /// The turn `offender`'s refusal to promise `affected` this runs out, 0 if
    /// it has not refused.
    pub(super) fn promise_refused_until(
        &self,
        offender: usize,
        affected: usize,
        kind: &str,
    ) -> u32 {
        self.players[affected]
            .diplomatic_incidents
            .get(&offender)
            .and_then(|incidents| incidents.get(kind))
            .map_or(0, |incident| incident.refused_until)
    }

    pub(super) fn promise_request_incident_exists(
        &self,
        requester: usize,
        promisor: usize,
        kind: &str,
    ) -> bool {
        Self::valid_promise_kind(kind)
            && self
                .players
                .get(requester)
                .and_then(|player| player.diplomatic_incidents.get(&promisor))
                .is_some_and(|incidents| incidents.contains_key(kind))
    }

    /// Whether the Discuss panel should offer this promise right now. A
    /// promise must be grounded in a prior incident, not generated as a
    /// generic pre-emptive diplomatic action; pending, active, and recently
    /// refused requests stay out until their normal thirty-turn cadence ends.
    pub(super) fn promise_request_available(
        &self,
        requester: usize,
        promisor: usize,
        kind: &str,
    ) -> bool {
        self.major_diplomatic_counterpart(requester, promisor)
            && !self.is_at_war(requester, promisor)
            && self.players[requester].diplomatic_favor >= PROMISE_REQUEST_FAVOR
            && self.promise_request_incident_exists(requester, promisor, kind)
            && self.players[requester]
                .diplomatic_incidents
                .get(&promisor)
                .and_then(|incidents| incidents.get(kind))
                .is_some_and(|incident| incident.requestable_at <= self.turn)
            && !self.promise_active(promisor, requester, kind)
            && !self.pending_deals.iter().any(|deal| {
                deal.from == requester
                    && deal.to == promisor
                    && deal.promise.as_deref() == Some(kind)
                    && deal.expires >= self.turn
            })
    }

    pub(super) fn reserve_promise_request(
        &mut self,
        requester: usize,
        promisor: usize,
        kind: &str,
    ) {
        let requestable_at = self.turn + PROMISE_TURNS;
        if let Some(incident) = self.players[requester]
            .diplomatic_incidents
            .get_mut(&promisor)
            .and_then(|incidents| incidents.get_mut(kind))
        {
            incident.requestable_at = requestable_at;
        }
    }

    /// Demands are available only once the relationship has become openly
    /// hostile, or after either leader has denounced the other. Unlike an
    /// ordinary offer, the demanded Gold is not required to be mutually
    /// valued; the target may still refuse and create grievances.
    pub(super) fn demand_available(&self, demander: usize, target: usize) -> bool {
        !self.duel_bars_gold()
            && self.major_diplomatic_counterpart(demander, target)
            && !self.is_at_war(demander, target)
            && (self.relationship_state(demander, target) == "unfriendly"
                || self.relationship_state(target, demander) == "unfriendly"
                || self.denounced_active(demander, target)
                || self.denounced_active(target, demander))
    }

    /// Democracy's route package is limited to allied civilizations and
    /// city-states whose Suzerain owns the route. Both endpoint cities use
    /// this same predicate so their yields cannot drift apart.
    pub(super) fn government_trade_partner(
        &self,
        route_owner: usize,
        destination_owner: usize,
    ) -> bool {
        self.are_allied(route_owner, destination_owner)
            || self.players.get(destination_owner).is_some_and(|player| {
                player.is_city_state() && self.suzerain_of(destination_owner) == Some(route_owner)
            })
    }

    pub(super) fn alliance_partner(
        &self,
        pid: usize,
        kind: &str,
        minimum_level: i32,
    ) -> Option<usize> {
        self.players[pid]
            .alliances
            .iter()
            .find(|(_, alliance)| {
                alliance.ends > self.turn
                    && alliance.kind == kind
                    && alliance.level >= minimum_level
            })
            .map(|(partner, _)| *partner)
    }

    pub(super) fn religious_alliance_blocks_pressure(&self, city: &City, incoming: &str) -> bool {
        let Some(dominant) = self.city_religion(city) else {
            return false;
        };
        let Some(dominant_founder) = self.religion_founder(dominant) else {
            return false;
        };
        let Some(incoming_founder) = self.religion_founder(incoming) else {
            return false;
        };
        dominant_founder != incoming_founder
            && self
                .alliance_with(dominant_founder, incoming_founder)
                .is_some_and(|alliance| alliance.kind == "religious")
    }

    pub(super) fn religious_alliance_combat_bonus(
        &self,
        pid: usize,
        opposing_religion: &str,
    ) -> f64 {
        let Some(partner) = self.alliance_partner(pid, "religious", 2) else {
            return 0.0;
        };
        let own = self.players[pid].religion.as_deref();
        let allied = self.players[partner].religion.as_deref();
        if Some(opposing_religion) != own && Some(opposing_religion) != allied {
            10.0
        } else {
            0.0
        }
    }

    /// Book one ledger entry without spreading it to the rest of the world.
    /// Denouncements and promises are such: only what a war does is shared
    /// (`SHARE_WAR_GRIEVANCES_*`). Explicit global consequences (eliminating a
    /// civilization or city-state) use this boundary too, so their
    /// already-enumerated observers do not multiply the same event a second
    /// time through relationship propagation.
    pub(super) fn add_direct_grievances(&mut self, aggrieved: usize, offender: usize, amount: f64) {
        if aggrieved == offender
            || aggrieved >= self.players.len()
            || offender >= self.players.len()
            || amount <= 0.0
        {
            return;
        }
        let target = |player: usize| player.to_string();
        let touches_target = |outcome| {
            self.congress_effect_active("public_relations", outcome, &target(aggrieved))
                || self.congress_effect_active("public_relations", outcome, &target(offender))
        };
        let multiplier = if touches_target("A") {
            2.0
        } else if touches_target("B") {
            0.5
        } else {
            1.0
        };
        // A Civ VI grievance ledger is one balance for each pair, not two
        // independent piles of anger.  A retaliation first spends the
        // offender's existing balance, only becoming a new grievance in the
        // opposite direction once it crosses neutral.  Normalizing legacy
        // saves here also means a pre-state save that happened to contain both
        // directional entries recovers the same single-balance invariant on
        // its next diplomatic event.
        let adjusted = amount * multiplier;
        let forward = self.players[aggrieved]
            .grievances
            .remove(&offender)
            .unwrap_or(0.0)
            .max(0.0);
        let reverse = self.players[offender]
            .grievances
            .remove(&aggrieved)
            .unwrap_or(0.0)
            .max(0.0);
        let balance = forward + adjusted - reverse;
        if balance > 0.0 {
            self.players[aggrieved].grievances.insert(offender, balance);
        } else if balance < 0.0 {
            self.players[offender]
                .grievances
                .insert(aggrieved, -balance);
        }
    }

    /// Apply goodwill to one ledger entry without creating an artificial
    /// reverse grievance. Returning or liberating a city reduces the amount a
    /// leader already holds against its benefactor; it never makes that leader
    /// newly aggrieved by being helped.
    pub(super) fn relieve_direct_grievances(
        &mut self,
        aggrieved: usize,
        benefactor: usize,
        amount: f64,
    ) {
        if aggrieved == benefactor
            || aggrieved >= self.players.len()
            || benefactor >= self.players.len()
            || amount <= 0.0
        {
            return;
        }
        let target = |player: usize| player.to_string();
        let touches_target = |outcome| {
            self.congress_effect_active("public_relations", outcome, &target(aggrieved))
                || self.congress_effect_active("public_relations", outcome, &target(benefactor))
        };
        let multiplier = if touches_target("A") {
            2.0
        } else if touches_target("B") {
            0.5
        } else {
            1.0
        };
        let remaining = self.players[aggrieved]
            .grievances
            .remove(&benefactor)
            .unwrap_or(0.0)
            - amount * multiplier;
        if remaining > 0.0 {
            self.players[aggrieved]
                .grievances
                .insert(benefactor, remaining);
        }
    }

    /// Add the direct grievance of an act of war and the diplomatic spillover it
    /// causes.
    ///
    /// Gathering Storm records grievances pair-by-pair, but a leader's allies
    /// and declared friends also take a fixed share when they know both sides.
    /// The shares are computed from the relationship *before* any rows are
    /// written, and then booked directly, so a friend of a friend never turns
    /// a single offence into an accidental cascade.
    pub(super) fn add_grievances(&mut self, aggrieved: usize, offender: usize, amount: f64) {
        self.add_war_grievances(aggrieved, offender, amount, |_| false);
    }

    /// [`Self::add_grievances`], where the friends and allies feel only
    /// `PROVOKED_GRIEVANCE_PART` of their share if `provoked` says so of what the
    /// aggrieved holds against the offender (below 0 for the other way round).
    ///
    /// The game asks one player after the other, and the aggrieved one's own charge is
    /// booked at its turn. So who comes before it is asked about the balance as it was,
    /// and who comes after it about the balance with the charge
    /// (`docs/FIDELITY.md`, "What a taken city costs"). Returns what each was charged.
    pub(super) fn add_war_grievances(
        &mut self,
        aggrieved: usize,
        offender: usize,
        amount: f64,
        provoked: impl Fn(f64) -> bool,
    ) -> BTreeMap<usize, f64> {
        let mut booked = BTreeMap::new();
        if aggrieved == offender
            || aggrieved >= self.players.len()
            || offender >= self.players.len()
            || amount <= 0.0
        {
            return booked;
        }
        let observers: Vec<(usize, f64)> = self
            .players
            .iter()
            .filter(|observer| {
                observer.id != aggrieved
                    && observer.id != offender
                    && observer.alive
                    && observer.is_major()
                    && self.has_met(observer.id, aggrieved)
                    && self.has_met(observer.id, offender)
            })
            .filter_map(|observer| {
                if self.are_allied(observer.id, aggrieved) {
                    Some((observer.id, ALLIED_GRIEVANCE_SHARE))
                } else if self.are_friends(observer.id, aggrieved) {
                    Some((observer.id, FRIEND_GRIEVANCE_SHARE))
                } else {
                    None
                }
            })
            .collect();
        let before = provoked(self.grievance_balance(aggrieved, offender));
        self.add_direct_grievances(aggrieved, offender, amount);
        booked.insert(aggrieved, amount);
        let after = provoked(self.grievance_balance(aggrieved, offender));
        for (observer, share) in observers {
            let felt = if observer < aggrieved { before } else { after };
            let amount = if felt {
                (amount * PROVOKED_GRIEVANCE_PART).floor()
            } else {
                amount
            };
            let amount = (amount * share).floor();
            self.add_direct_grievances(observer, offender, amount);
            booked.insert(observer, amount);
        }
        booked
    }

    /// What `holder` holds against `against`, less what that one holds against it.
    fn grievance_balance(&self, holder: usize, against: usize) -> f64 {
        let held =
            |by: usize, of: usize| self.players[by].grievances.get(&of).copied().unwrap_or(0.0);
        held(holder, against) - held(against, holder)
    }

    /// The turn a peace treaty between two civilizations expires, while one
    /// is still in force. A city-state answers for its Suzerain here too: the
    /// treaty its patron signed is the one that binds it.
    pub fn peace_treaty_until(&self, a: usize, b: usize) -> Option<u32> {
        let principals = |player: usize| {
            let mut seats = vec![player];
            if self.players[player].is_city_state() {
                seats.extend(self.suzerain_of(player));
            }
            seats
        };
        principals(a)
            .into_iter()
            .flat_map(|first| {
                principals(b)
                    .into_iter()
                    .filter_map(move |second| (first != second).then_some(pair(first, second)))
            })
            .filter_map(|key| self.peace_treaties.get(&key).copied())
            .filter(|until| *until > self.turn)
            .max()
    }

    pub(super) fn major_diplomatic_counterpart(&self, pid: usize, other: usize) -> bool {
        pid != other
            && pid < self.players.len()
            && other < self.players.len()
            && self.players[pid].alive
            && self.players[other].alive
            && !self.players[pid].is_minor
            && !self.players[other].is_minor
            && !self.players[pid].is_barbarian
            && !self.players[other].is_barbarian
            && self.has_met(pid, other)
    }

    pub(super) fn queue_special_diplomatic_deal(
        &mut self,
        from: usize,
        to: usize,
        joint_war_target: Option<usize>,
        promise: Option<String>,
        demand_gold: Option<f64>,
    ) {
        let id = self.next_deal_id;
        self.next_deal_id = self.next_deal_id.saturating_add(1);
        self.pending_deals.push(DiplomaticDeal {
            id,
            from,
            to,
            give_gold: 0.0,
            give_gpt: 0.0,
            request_gold: demand_gold.unwrap_or(0.0),
            request_gpt: 0.0,
            open_borders: false,
            friendship: false,
            peace: false,
            alliance: None,
            joint_war_target,
            promise,
            demand: demand_gold.is_some(),
            trade: None,
            expires: self.turn + self.standard_duration(10),
        });
    }

    /// Whether `pid` may send `other` a mission of `kind` by its civics and by
    /// what the two make of each other. Diplomatic Service puts the Resident
    /// Embassy in the Delegation's place (`InitiatorPrereqCivic` of the one,
    /// `InitiatorObsoleteCivic` of the other), and `DiplomaticStateActions` has
    /// neither while one of the two has denounced the other.
    pub(super) fn diplomatic_mission_open(&self, pid: usize, other: usize, kind: &str) -> bool {
        let service = self.players[pid]
            .civics
            .contains(&crate::name!("diplomatic_service"));
        service == (kind == "embassy")
            && !self.denounced_active(pid, other)
            && !self.denounced_active(other, pid)
    }

    /// Diplomatic Service calls a civilization's own Delegations home. It is
    /// without a mission there until it pays for an Embassy.
    pub(super) fn recall_delegations(&mut self, pid: usize) {
        self.players[pid]
            .diplomatic_missions
            .retain(|_, mission| mission.kind != "delegation");
    }

    /// What a mission of `kind` to `other` costs `pid`, if it can be sent there now.
    fn mission_price(&self, pid: usize, other: usize, kind: &str) -> Result<f64, String> {
        if !self.major_diplomatic_counterpart(pid, other) || self.is_at_war(pid, other) {
            return Err("cannot establish a diplomatic mission with that player".into());
        }
        let cost = match kind {
            "delegation" => self.diplomatic_mission_gold(DELEGATION_GOLD),
            "embassy" => self.diplomatic_mission_gold(EMBASSY_GOLD),
            _ => return Err("unknown diplomatic mission".into()),
        };
        if !self.diplomatic_mission_open(pid, other, kind) {
            return Err("that diplomatic mission is not open now".into());
        }
        if self.players[pid].gold + f64::EPSILON < cost {
            return Err("not enough gold for that diplomatic mission".into());
        }
        if let Some(mission) = self.players[pid].diplomatic_missions.get(&other) {
            // An Embassy deliberately replaces a Delegation, but an existing
            // Embassy cannot be downgraded by replaying an older delegation
            // action. The legal-action surface already hides both cases;
            // retain the invariant at the direct handler boundary too.
            if mission.kind == kind || kind == "delegation" {
                return Err("that diplomatic mission is already established".into());
            }
        }
        Ok(cost)
    }

    /// A computer player takes a mission in at once. A person is asked first, and nothing
    /// is paid until they agree.
    pub(super) fn do_send_diplomatic_mission(
        &mut self,
        pid: usize,
        other: usize,
        kind: &str,
    ) -> Result<(), String> {
        let cost = self.mission_price(pid, other, kind)?;
        if !self.is_human_seat(other) {
            self.open_mission(pid, other, kind, cost);
            return Ok(());
        }
        if self.waits_for_an_answer(pid, other, true) {
            return Err("they have not answered your last mission".into());
        }
        self.offer_mission(pid, other, kind, cost);
        Ok(())
    }

    fn mission_name(kind: &str) -> &'static str {
        if kind == "embassy" {
            "Resident Embassy"
        } else {
            "Delegation"
        }
    }

    /// "The recipient's Capital will be revealed"
    /// (`LOC_DIPLOACTION_RESIDENT_EMBASSY_DESCRIPTION`): the city and the six
    /// tiles around it. A Delegation shows nothing. Of 120 live Embassies to a
    /// host whose capital we had not seen, 115 put it on the map that turn.
    fn show_the_hosts_capital(&mut self, pid: usize, host: usize) {
        if let Some(capital) = self.home_capital(host).map(|city| city.pos) {
            self.reveal(pid, capital, 1);
        }
    }

    fn open_mission(&mut self, pid: usize, other: usize, kind: &str, cost: f64) {
        self.players[pid].gold -= cost;
        self.players[other].gold += cost;
        self.players[pid].diplomatic_missions.insert(
            other,
            DiplomaticMission {
                kind: kind.to_string(),
                sent: self.turn,
            },
        );
        if kind == "embassy" {
            self.show_the_hosts_capital(pid, other);
        }
        let message = format!(
            "{} sent a {} to {}",
            self.civ_name(pid),
            Self::mission_name(kind),
            self.civ_name(other)
        );
        self.note(pid, "Diplomacy", message.clone(), None);
        self.note(other, "Diplomacy", message, None);
    }

    pub(super) fn do_send_delegation(&mut self, pid: usize, other: usize) -> Result<(), String> {
        self.do_send_diplomatic_mission(pid, other, "delegation")
    }

    pub(super) fn do_send_embassy(&mut self, pid: usize, other: usize) -> Result<(), String> {
        self.do_send_diplomatic_mission(pid, other, "embassy")
    }

    /// Whether `first` and `second` may agree to fight `target`: a Joint War
    /// when both are at peace with it, and `DIPLOACTION_THIRD_PARTY_WAR`, "Join
    /// Ongoing War", when one of them is fighting it already. Neither has a row
    /// in `DiplomaticStateActions` for a pair that is denounced or at war.
    pub(super) fn joint_war_available(&self, first: usize, second: usize, target: usize) -> bool {
        first != second
            && first != target
            && second != target
            && self.major_diplomatic_counterpart(first, second)
            && self.major_diplomatic_counterpart(first, target)
            && self.players[first]
                .civics
                .contains(&crate::name!("foreign_trade"))
            && self
                .host_joint_war(first, second, target)
                .unwrap_or_else(|| {
                    self.major_diplomatic_counterpart(second, target)
                        && self.players[second]
                            .civics
                            .contains(&crate::name!("foreign_trade"))
                })
            && !self.is_at_war(first, second)
            && !self.denounced_active(first, second)
            && !self.denounced_active(second, first)
            && !(self.is_at_war(first, target) && self.is_at_war(second, target))
            && !self.pact_bars_war(first, target)
            && !self.pact_bars_war(second, target)
            && !self.emergency_coalition_pair(first, target)
            && !self.emergency_coalition_pair(second, target)
            && self.peace_treaty_until(first, target).is_none()
            && self.peace_treaty_until(second, target).is_none()
    }

    pub(super) fn do_propose_joint_war(
        &mut self,
        pid: usize,
        partner: usize,
        target: usize,
    ) -> Result<(), String> {
        if !self.joint_war_available(pid, partner, target) {
            return Err("a Joint War is unavailable".into());
        }
        self.queue_special_diplomatic_deal(pid, partner, Some(target), None, None);
        Ok(())
    }

    pub(super) fn do_request_promise(
        &mut self,
        pid: usize,
        other: usize,
        promise: &str,
    ) -> Result<(), String> {
        if !self.promise_request_available(pid, other, promise) {
            return Err("that diplomatic promise is unavailable".into());
        }
        self.reserve_promise_request(pid, other, promise);
        self.players[pid].diplomatic_favor -= PROMISE_REQUEST_FAVOR;
        self.queue_special_diplomatic_deal(pid, other, None, Some(promise.to_string()), None);
        Ok(())
    }

    pub(super) fn do_demand_gold(
        &mut self,
        pid: usize,
        other: usize,
        gold: f64,
    ) -> Result<(), String> {
        if !self.demand_available(pid, other)
            || !gold.is_finite()
            || gold <= 0.0
            || gold > self.players[other].gold
        {
            return Err("that demand is unavailable".into());
        }
        self.queue_special_diplomatic_deal(pid, other, None, None, Some(gold));
        Ok(())
    }

    pub(super) fn promise_active(&self, promisor: usize, requester: usize, kind: &str) -> bool {
        self.players
            .get(promisor)
            .and_then(|player| player.promises.get(&requester))
            .and_then(|promises| promises.get(kind))
            .is_some_and(|until| *until > self.turn)
    }

    /// End one promise at its first violation and retain the victim's
    /// Retribution window.  The promise itself is removed before grievances
    /// are booked, so repeatedly performing the same forbidden action cannot
    /// farm an unlimited casus belli out of a single pledge.
    pub(super) fn break_promise(&mut self, promisor: usize, requester: usize, kind: &str) -> bool {
        if !self.promise_active(promisor, requester, kind) {
            return false;
        }
        let empty = {
            let promises = self.players[promisor]
                .promises
                .get_mut(&requester)
                .expect("active promise has an owner bucket");
            promises.remove(kind);
            promises.is_empty()
        };
        if empty {
            self.players[promisor].promises.remove(&requester);
        }
        // "Within the past 30 turns."
        let retribution_until = self.turn + PROMISE_TURNS;
        self.players[promisor]
            .broken_promises_until
            .insert(requester, retribution_until);
        self.add_direct_grievances(requester, promisor, PROMISE_BROKEN_GRIEVANCES);
        let message = format!(
            "{} broke its promise of {} to {}",
            self.civ_name(promisor),
            pretty(kind),
            self.civ_name(requester)
        );
        self.note(promisor, "Diplomacy", message.clone(), None);
        self.note(requester, "Diplomacy", message, None);
        true
    }

    pub(super) fn break_promises_on_settlement(&mut self, founder: usize, position: Pos) {
        let requesters: Vec<usize> = self
            .players
            .iter()
            .filter(|player| {
                player.id != founder
                    && player.alive
                    && player.is_major()
                    && self.has_met(player.id, founder)
            })
            .filter(|player| {
                self.player_city_ids(player.id).into_iter().any(|city| {
                    self.wdist(self.cities[&city].pos, position) <= SETTLING_INCURSION_DISTANCE
                })
            })
            .map(|player| player.id)
            .collect();
        for requester in requesters {
            self.record_diplomatic_incident(requester, founder, "no_settling");
            self.break_promise(founder, requester, "no_settling");
        }
    }

    pub(super) fn break_promises_on_conversion(&mut self, converter: usize, city_owner: usize) {
        if converter != city_owner {
            self.record_diplomatic_incident(city_owner, converter, "no_conversion");
            self.break_promise(converter, city_owner, "no_conversion");
        }
    }

    /// A Spy caught or killed. Of 211 of ours in live games 117 drew a request
    /// at once, and of 150 that got away 2 did.
    pub(super) fn break_promises_on_spying(&mut self, spy_owner: usize, city_owner: usize) {
        if spy_owner != city_owner {
            self.record_diplomatic_incident(city_owner, spy_owner, "no_spying");
            self.break_promise(spy_owner, city_owner, "no_spying");
        }
    }

    /// `RequiresArchaeologyIntrusion`: an Artifact dug up on another's land.
    pub(super) fn break_promises_on_excavating(&mut self, digger: usize, position: Pos) {
        let landlord = self.map.tiles[&position]
            .owner_city
            .and_then(|cid| self.cities.get(&cid))
            .map(|city| city.owner);
        let landlord =
            landlord.filter(|landlord| *landlord != digger && !self.is_at_war(digger, *landlord));
        if let Some(landlord) = landlord {
            self.record_diplomatic_incident(landlord, digger, "no_excavating");
            self.break_promise(digger, landlord, "no_excavating");
        }
    }

    /// Civ VI charges each unit its own upkeep. Corps/Fleets cost 150% of a
    /// base unit and Armies/Armadas cost 200%; policy reductions then apply
    /// once because each formation is a single unit on the map.
    pub(super) fn unit_gold_maintenance_cost(&self, pid: usize, unit: &Unit) -> f64 {
        // The suzerain pays for the levy up front. The host still quotes a
        // price for the unit's type and formation, but its treasury omits
        // that charge (and any saving on it) until the unit is returned.
        if unit.levied_from.is_some() {
            return 0.0;
        }
        // An arena has no empire behind it — no cities, no income, no
        // treasury — so an army on one costs nothing to keep. Charged the
        // ordinary upkeep, a Tactics side would run a deficit it could never
        // close and bankruptcy would disband the very units the mode exists
        // to fight with, one every ten turns, before either army reached the
        // other.
        if self.is_arena() {
            return 0.0;
        }
        let spec = &self.rules.units[unit.kind];
        let discount = self.unit_maintenance_discount(pid);
        self.unit_gold_maintenance_cost_with_policies(unit, spec, discount)
    }

    /// The Gold a unit of `spec` costs a turn in this formation, before any
    /// discount: 1.5 times one unit's for a Corps and twice for an Army. The
    /// host charges a half as a whole Gold: 5 for a Corps of 3 Gold units, 8
    /// for one of 5 (all 1,278 rows of a Corps with a half, 13 logged games).
    pub(crate) fn formation_upkeep(spec: &crate::rules::UnitSpec, formation: u8) -> f64 {
        match formation {
            0 => spec.maintenance,
            1 => (spec.maintenance * 1.5).ceil(),
            _ => spec.maintenance * 2.0,
        }
    }

    #[inline]
    fn unit_gold_maintenance_cost_with_policies(
        &self,
        unit: &Unit,
        spec: &crate::rules::UnitSpec,
        discount: f64,
    ) -> f64 {
        if unit.levied_from.is_some() {
            return 0.0;
        }
        // The host's own per-type bill for this unit (`GetUnitMaintenance`
        // by formation, `ReportScreen.lua:314-334`) in place of the ruleset's
        // `maintenance × formation`; the discount stays the board's, exactly
        // as that screen subtracts `GetMaintDiscountPerUnit` afterwards.
        // Absent in a native game and on an older mod.
        let base = match self
            .host_unit_facts
            .get(&unit.id)
            .and_then(|facts| facts.maintenance)
        {
            Some(bill) => bill.max(0.0),
            None => Self::formation_upkeep(spec, unit.formation),
        };
        Self::upkeep_after(base, discount)
    }

    pub(crate) fn unit_gold_maintenance(&self, pid: usize) -> f64 {
        // The treasury's own unit bill (`PlayerTreasury:GetUnitMaintenance`,
        // `ToolTipHelper_PlayerYields.lua:26`) when an authoritative host
        // exported it: every discount, every Spy, every formation as the host
        // charges them. The sum below is the board's model of that figure and
        // is what a native game, or an older mod, still pays.
        if let Some(total) = self.host_maintenance.get(&pid).and_then(|bill| bill.units) {
            return total.max(0.0);
        }
        self.modeled_unit_maintenance(pid)
    }

    /// Reprice each formation under the board's current policies. The host
    /// quotes each unit before discounts (ReportScreen.lua:306-334), but
    /// its treasury total already includes the deck it actually played.
    /// That total cannot answer what a different deck would cost.
    pub(crate) fn modeled_unit_maintenance(&self, pid: usize) -> f64 {
        if self.is_arena() {
            return 0.0;
        }
        let by_owner = self.units.by_owner_arc();
        let uids = by_owner.get(pid).map(Vec::as_slice).unwrap_or(&[]);
        let agents = self.off_map_spy_count(pid);
        if uids.is_empty() && agents == 0 {
            return 0.0;
        }
        let discount = self.unit_maintenance_discount(pid);
        let units = uids
            .iter()
            .map(|uid| {
                let unit = &self.units[uid];
                if unit.levied_from.is_some() {
                    return 0.0;
                }
                let spec = &self.rules.units[unit.kind];
                self.unit_gold_maintenance_cost_with_policies(unit, spec, discount)
            })
            .sum::<f64>();
        if agents == 0 {
            return units;
        }
        units
            + agents as f64
                * Self::upkeep_after(self.rules.units[crate::name!("spy")].maintenance, discount)
    }

    // A trained Spy has only a mission record. The live mirror also has
    // a map unit of the same id (seat_live_spies), charged with the roster.
    fn off_map_spy_count(&self, pid: usize) -> usize {
        self.spies
            .values()
            .filter(|spy| {
                spy.owner == pid
                    && !self
                        .units
                        .get(&spy.id)
                        .is_some_and(|unit| unit.owner == pid && unit.kind == "spy")
            })
            .count()
    }

    /// Has `city` the district this building needs? That one being pillaged says nothing
    /// about the building: each has its own mark, and only its own stops a building
    /// (`docs/FIDELITY.md`, "A building renamed by its new owner stands whole").
    #[inline]
    pub(super) fn building_district_is_active(&self, city: &City, building: impl AsName) -> bool {
        let building = building.as_name();
        with_building_district_lookup(&self.rules, |table| {
            let own = || self.rules.buildings[building].district;
            let host = table.building_host(building).unwrap_or_else(own);
            let Some(family) = host.filter(|family| *family != crate::name!("city_center")) else {
                return true;
            };
            let districts = &city.districts.0;
            if districts.iter().any(|(kind, _)| *kind == family) {
                return true;
            }
            let wanted = table.district_family_of(family);
            (family != wanted || table.has_replacement(wanted))
                && districts
                    .iter()
                    .any(|(kind, _)| table.district_family_of(*kind) == wanted)
        })
    }

    /// Pillaged districts and buildings are disabled and stop charging upkeep.
    /// Flood Barriers use their base 1 Gold multiplied by exposed lowlands and
    /// the current whole-meter sea-level multiplier.
    pub(super) fn city_infrastructure_gold_maintenance(&self, city: &City) -> f64 {
        let mut districts = 0.0;
        if !city.districts.0.is_empty() {
            let map_tiles = self.map.tiles.values().as_slice();
            let encampment = crate::name!("encampment");
            for &(district, ref positions) in &city.districts.0 {
                if city.encampment_pillaged && self.district_is_family(district, encampment) {
                    continue;
                }
                let maint = self.rules.districts[district].maintenance;
                if maint == 0.0 {
                    continue;
                }
                for &position in positions {
                    let pillaged = match self.map.tiles.index_of(position) {
                        Some(idx) => map_tiles[idx].pillaged,
                        None => self.map.tiles[&position].pillaged,
                    };
                    if !pillaged {
                        districts += maint;
                    }
                }
            }
        }
        let flood_barrier = crate::name!("flood_barrier");
        let buildings = city
            .buildings
            .iter()
            // A pillaged building is still paid for and a pillaged district is
            // not: 318 of 318 and 207 of 207 logged turns.
            .map(|building| {
                let base = self.rules.buildings[building].maintenance;
                if *building == flood_barrier {
                    base * self.flood_barrier_units(city)
                } else {
                    base
                }
            })
            .sum::<f64>();
        districts + buildings
    }

    pub(crate) fn infrastructure_gold_maintenance(&self, pid: usize) -> f64 {
        // `GetBuildingMaintenance` + `GetDistrictMaintenance`
        // (`ToolTipHelper_PlayerYields.lua:22-24`) when both crossed; the
        // per-city sum otherwise.
        if let Some(bill) = self.host_maintenance.get(&pid) {
            if let (Some(buildings), Some(districts)) = (bill.buildings, bill.districts) {
                return (buildings + districts).max(0.0);
            }
        }
        self.cities.with_ids_for_owner(pid, |cids| {
            cids.iter()
                .map(|cid| self.city_infrastructure_gold_maintenance(&self.cities[cid]))
                .sum()
        })
    }

    /// Snapshot the per-city infrastructure answers before a completion that
    /// may have empire-wide effects. Wonders are rare, so the defensive
    /// snapshot is cheaper than making ordinary upkeep derivation carry a
    /// global mutation ledger through every completion path.
    pub(super) fn city_upkeep_snapshot(&self, pid: usize) -> BTreeMap<u32, f64> {
        self.cities.with_ids_for_owner(pid, |cids| {
            cids.iter()
                .map(|cid| {
                    let city = &self.cities[cid];
                    (city.id, self.city_infrastructure_gold_maintenance(city))
                })
                .collect()
        })
    }

    pub(super) fn nuclear_gold_maintenance(&self, pid: usize) -> f64 {
        let player = &self.players[pid];
        let nuclear = player
            .counters
            .get("project_effect:nuclear_devices")
            .copied()
            .unwrap_or(0)
            .max(0) as f64;
        let thermonuclear = player
            .counters
            .get("project_effect:thermonuclear_devices")
            .copied()
            .unwrap_or(0)
            .max(0) as f64;
        (self.rules.wmds["nuclear_device"].maintenance * nuclear
            + self.rules.wmds["thermonuclear_device"].maintenance * thermonuclear)
            * (1.0
                - self.policy_effect(pid, crate::name!("nuclear_maintenance_discount_pct")) / 100.0)
    }

    /// What the deals `pid` is in bring it next turn, less what they take.
    pub(super) fn contracted_gold_per_turn(&self, pid: usize) -> f64 {
        self.net_deal_gold(pid, |deal| deal.ends > self.turn)
    }

    /// What they bring this turn. The first instalment comes the turn after the
    /// signing and the thirtieth on the turn the deal ends (`docs/FIDELITY.md`,
    /// "What a deal may hold").
    pub(super) fn deal_instalments(&self, pid: usize) -> f64 {
        self.net_deal_gold(pid, |deal| {
            deal.started < self.turn && deal.ends >= self.turn
        })
    }

    fn net_deal_gold(&self, pid: usize, counts: impl Fn(&ActiveTradeDeal) -> bool) -> f64 {
        self.active_trade_deals
            .iter()
            .filter(|deal| counts(deal))
            .map(|deal| {
                let outgoing = if deal.from == pid {
                    deal.offer.gold_per_turn
                } else if deal.to == pid {
                    deal.request.gold_per_turn
                } else {
                    0.0
                };
                let incoming = if deal.to == pid {
                    deal.offer.gold_per_turn
                } else if deal.from == pid {
                    deal.request.gold_per_turn
                } else {
                    0.0
                };
                incoming - outgoing
            })
            .sum()
    }

    /// Apply the recurring budget after city income and maintenance have been
    /// calculated. Civ VI never stores a negative treasury: what the treasury
    /// cannot pay is the shortfall, a whole number, and the two penalties start
    /// on different lines of it. `GOLD_NEGATIVE_BALANCE_AMENITY_LOSS_LINE` is
    /// **0**, so an empire in the red loses an Amenity everywhere at once and
    /// one more every -10 (`..._SUBSEQUENT_AMENITY_LOSS`), while
    /// `GOLD_NEGATIVE_BALANCE_DISBAND_UNIT_LINE` is **-10** and no unit is
    /// disbanded until then (docs/FIDELITY.md, "An empty treasury").
    pub(super) fn settle_gold_budget(&mut self, pid: usize, local_gold: f64) {
        let budget = local_gold + self.contracted_gold_per_turn(pid);
        // The treasury pays what it can first; only what it cannot counts.
        let balance = self.players[pid].gold + local_gold + self.deal_instalments(pid);
        let treasury = balance.max(0.0);
        let deficit = if self.players[pid].is_barbarian {
            0.0
        } else {
            (-balance.floor()).max(0.0)
        };
        let penalty = if deficit > 0.0 {
            1 + (deficit / 10.0).floor() as i64
        } else {
            0
        };
        {
            let player = &mut self.players[pid];
            player.gold = treasury;
            player.gold_per_turn = budget;
            player.bankruptcy_amenity_penalty = penalty;
        }
        // One unit a turn, however deep the debt: the game counts one for every -10 and
        // picks the same one each time.
        if deficit >= 10.0 {
            if let Some(unit) = self.unit_the_treasury_drops(pid) {
                self.remove_unit(unit);
            }
        }
    }

    /// The unit `pid` loses to an empty treasury (`a54224` in the library): of those that
    /// cost Gold to keep, whatever they cost, the last in the order they were made to have
    /// fewer promotions, or fewer units under escort, than every one before it. It names
    /// 188 of 253 logged losses, the dearest unit 24.
    fn unit_the_treasury_drops(&self, pid: usize) -> Option<u32> {
        let mut dropped = None;
        let (mut fewest_escorted, mut fewest_promotions) = (usize::MAX, usize::MAX);
        for uid in self.player_unit_ids(pid) {
            let unit = &self.units[&uid];
            if self.unit_gold_maintenance_cost(pid, unit) <= 0.0 {
                continue;
            }
            let escorted = self.formation_of(uid).len() - 1;
            if escorted < fewest_escorted || unit.promotions.len() < fewest_promotions {
                dropped = Some(uid);
            }
            fewest_escorted = fewest_escorted.min(escorted);
            fewest_promotions = fewest_promotions.min(unit.promotions.len());
        }
        dropped
    }

    pub(super) fn primary_resource_value(&self, pid: usize, resource: &str) -> f64 {
        let Some(spec) = self.rules.resources.get(resource) else {
            return 0.0;
        };
        match spec.class.as_str() {
            "luxury" => {
                // One unique Luxury can serve four cities (six for Aztec), so
                // larger empires value a missing type more without a costly
                // full Amenity-allocation simulation inside every quote.
                let cities = self.player_city_ids(pid).len() as f64;
                135.0 + 10.0 * cities.min(8.0)
            }
            "strategic" => {
                let useful_units = self
                    .rules
                    .units
                    .values()
                    .filter(|unit| unit.requires_resource.as_deref() == Some(resource))
                    .filter(|unit| self.unlocked(pid, &unit.tech, &unit.civic))
                    .count() as f64;
                70.0 + 18.0 * useful_units.min(5.0) + 5.0 * self.player_era(pid) as f64
            }
            _ => 0.0,
        }
    }

    /// Whether `resource` is a luxury or strategic one whose worth goes by how much
    /// a player needs it (`game/fair_trade.rs`). Where a strategic resource is its
    /// sources there is no stock to be short of.
    fn goods_go_by_need(&self, resource: &str) -> bool {
        self.settles_fair_prices()
            && self
                .rules
                .resources
                .get(resource)
                .is_some_and(|spec| match spec.class.as_str() {
                    "luxury" => true,
                    "strategic" => !self.rules.parameters.strategic_resources_are_sources,
                    _ => false,
                })
    }

    pub(super) fn resource_receive_value(&self, pid: usize, resource: &str, amount: i32) -> f64 {
        if amount <= 0 {
            return 0.0;
        }
        if self.goods_go_by_need(resource) {
            let kind = Name::new(resource);
            if !self.is_luxury(kind) {
                return self.strategic_gain(pid, kind, f64::from(amount));
            }
            let first = self.resource_access_count(pid, resource) == 0;
            let effect = if first {
                self.luxury_effect(pid, kind, true)
            } else {
                0.0
            };
            return effect + SPARE_LUXURY * f64::from(amount);
        }
        let first = self.resource_access_count(pid, resource) == 0;
        let primary = self.primary_resource_value(pid, resource);
        let duplicate = match self.rules.resources[resource].class.as_str() {
            "luxury" => 8.0,
            "strategic" => 24.0,
            _ => 0.0,
        };
        if first {
            primary + duplicate * (amount - 1).max(0) as f64
        } else {
            duplicate * amount as f64
        }
    }

    pub(super) fn resource_give_cost(&self, pid: usize, resource: &str, amount: i32) -> f64 {
        let available = self.resource_access_count(pid, resource);
        if amount <= 0 || available < amount {
            return f64::INFINITY;
        }
        if self.goods_go_by_need(resource) {
            let kind = Name::new(resource);
            if !self.is_luxury(kind) {
                return self.strategic_loss(pid, kind, f64::from(amount));
            }
            let last = available == amount;
            let effect = if last {
                self.luxury_effect(pid, kind, false)
            } else {
                0.0
            };
            return effect + SPARE_LUXURY * f64::from(amount);
        }
        let surplus_cost = match self.rules.resources[resource].class.as_str() {
            "luxury" => 24.0,
            "strategic" => 20.0,
            _ => return f64::INFINITY,
        };
        if available - amount > 0 {
            surplus_cost * amount as f64
        } else {
            self.primary_resource_value(pid, resource) * 1.05
        }
    }

    pub(super) fn favor_unit_value(&self, pid: usize) -> f64 {
        if self.settles_fair_prices() {
            return self.favor_by_need(pid);
        }
        1.1 + 0.14 * self.world_era as f64 + 0.07 * self.players[pid].dvp.max(0) as f64
    }

    /// What one point of Diplomatic Favor is worth to `pid` in Gold by this
    /// engine's own book: the live seat's floor for a favor sale, which used
    /// to be a flat Gold a point.
    pub fn favor_gold_value(&self, pid: usize) -> f64 {
        self.favor_unit_value(pid)
    }

    /// What passage through another empire's territory is worth to
    /// `receiver` in Gold by this engine's book, read as if it were not yet
    /// open — a mirrored board can carry the very passage the live seat is
    /// about to buy. The live seat's ceiling for a passage purchase, which
    /// used to be whatever the treasury held.
    pub fn passage_gold_value(&self, receiver: usize) -> f64 {
        let tourism = (self.players[receiver].tourism_lifetime
            / self.turn.saturating_sub(1).max(1) as f64)
            .min(80.0);
        28.0 + tourism * 0.35
    }

    /// What `amount` of the strategic `resource` (a CIVVIS id, `niter`) is
    /// worth to `receiver` in Gold by this engine's book: the live seat's
    /// ceiling for a strategic purchase (`siege-buys-the-gun-resource`).
    /// `0` for an unknown or non-strategic resource.
    pub fn strategic_gold_value(&self, receiver: usize, resource: &str, amount: u32) -> f64 {
        if self
            .rules
            .resources
            .get(resource)
            .is_none_or(|spec| spec.class != "strategic")
        {
            return 0.0;
        }
        self.resource_receive_value(receiver, resource, amount.min(i32::MAX as u32) as i32)
    }

    /// What `amount` of a luxury or strategic `resource` (a CIVVIS id) is
    /// worth to `receiver` in Gold by this engine's book: the live seat's
    /// reading of what a barter item puts on a rival's side of the scale
    /// (`siege-buys-the-gun-resource`). `0` for any other resource.
    pub fn resource_gold_value(&self, receiver: usize, resource: &str, amount: u32) -> f64 {
        if self
            .rules
            .resources
            .get(resource)
            .is_none_or(|spec| spec.class != "strategic" && spec.class != "luxury")
            || receiver >= self.players.len()
        {
            return 0.0;
        }
        self.resource_receive_value(receiver, resource, amount.min(i32::MAX as u32) as i32)
    }

    pub(super) fn open_borders_receive_value(&self, receiver: usize, grantor: usize) -> f64 {
        if self.has_open_borders(receiver, grantor) {
            return 0.0;
        }
        let tourism = (self.players[receiver].tourism_lifetime
            / self.turn.saturating_sub(1).max(1) as f64)
            .min(80.0);
        28.0 + tourism * 0.35
    }

    pub(super) fn open_borders_give_cost(&self, grantor: usize, receiver: usize) -> f64 {
        if self.has_open_borders(receiver, grantor) {
            return 0.0;
        }
        let own_power = self.military_power(grantor).max(1.0);
        let threat = (self.military_power(receiver) / own_power).clamp(0.0, 3.0);
        9.0 + 8.0 * threat
    }

    pub(super) fn tradable_great_work_kind(kind: &str) -> bool {
        matches!(
            kind,
            "writing" | "art" | "religious_art" | "artifact" | "music" | "relic"
        )
    }

    pub(super) fn great_work_inventory(&self, pid: usize, kind: &str) -> i32 {
        self.players[pid]
            .counters
            .get(&format!("great_work:{kind}"))
            .copied()
            .unwrap_or(0)
            .max(0) as i32
    }

    pub(super) fn housed_great_work_count(&self, pid: usize, kind: &str) -> i32 {
        self.housed_great_works(pid)
            .values()
            .map(|works| works.get(kind).copied().unwrap_or(0))
            .sum::<usize>() as i32
    }

    pub(super) fn great_work_receive_value(&self, pid: usize, kind: &str) -> f64 {
        if !matches!(
            kind,
            "writing" | "art" | "religious_art" | "artifact" | "music" | "relic"
        ) {
            return 0.0;
        }
        let tourism = self.great_work_tourism(pid, kind);
        let rate = self.rules.parameters.great_work(kind);
        // Permanent culture assets are valued over a substantial share of a
        // Standard-speed game. Player-specific Tourism modifiers (notably
        // Printing) make mutually useful transfers possible without assigning
        // every civilization the same fixed price.
        60.0 + 32.0 * tourism + 18.0 * rate.culture + 12.0 * rate.faith
    }

    pub(super) fn great_work_give_cost(&self, pid: usize, kind: &str) -> f64 {
        let scarcity = if self.great_work_inventory(pid, kind) <= 1 {
            1.10
        } else {
            0.90
        };
        self.great_work_receive_value(pid, kind) * scarcity
    }

    pub(super) fn captured_spy_receive_value(&self, pid: usize, spy_id: u32) -> f64 {
        self.spies.get(&spy_id).map_or(0.0, |spy| {
            if spy.owner != pid || spy.captured_by.is_none() {
                0.0
            } else {
                // Recovery turns an occupied but unusable capacity slot back
                // into a productive operative.
                325.0 + 70.0 * spy.level.max(0) as f64 + 35.0 * spy.promotions.len() as f64
            }
        })
    }

    pub(super) fn captured_spy_give_cost(&self, captor: usize, spy_id: u32) -> f64 {
        self.spies.get(&spy_id).map_or(f64::INFINITY, |spy| {
            if spy.captured_by != Some(captor) {
                f64::INFINITY
            } else {
                // A captive has bargaining value but cannot work for the
                // captor, so release is substantially cheaper than recovery.
                90.0 + 30.0 * spy.level.max(0) as f64 + 15.0 * spy.promotions.len() as f64
            }
        })
    }

    /// Stable equivalent-Gold value for a permanent city transfer. The
    /// valuation deliberately follows live infrastructure and yields rather
    /// than population alone, so a developed small city is not priced like a
    /// fresh settlement and multi-city terms compose additively.
    pub(super) fn city_trade_base_value(&self, city_id: u32) -> f64 {
        let Some(city) = self.cities.get(&city_id) else {
            return 0.0;
        };
        let yields = self.city_yields(city_id);
        let recurring = yields.food
            + yields.production * 1.5
            + yields.gold
            + yields.science * 1.4
            + yields.culture * 1.4
            + yields.faith * 0.8;
        450.0
            + city.pop.max(1) as f64 * 105.0
            + city.owned_tiles.len() as f64 * 8.0
            + city.districts.len() as f64 * 150.0
            + city.buildings.len() as f64 * 65.0
            + city.wonders.len() as f64 * 350.0
            + city.products.len() as f64 * 100.0
            + recurring * 18.0
    }

    pub(super) fn city_trade_receive_value(&self, receiver: usize, city_id: u32) -> f64 {
        let Some(city) = self.cities.get(&city_id) else {
            return 0.0;
        };
        let nearest = self
            .player_city_ids(receiver)
            .into_iter()
            .map(|owned| self.wdist(self.cities[&owned].pos, city.pos))
            .min()
            .unwrap_or(12);
        let distance_factor = (1.08 - nearest.min(24) as f64 * 0.006).clamp(0.90, 1.05);
        self.city_trade_base_value(city_id) * distance_factor
    }

    pub(super) fn city_trade_give_cost(&self, city_id: u32) -> f64 {
        // A modest liquidity discount leaves room for a genuinely beneficial
        // purchase without making automatic city dumping attractive.
        self.city_trade_base_value(city_id) * 0.88
    }

    /// Whether the receiver can house the post-trade inventory. Typed slots
    /// are exclusive except that Art and Religious Art share museum slots;
    /// universal slots absorb only the remaining overflow, artifacts excepted
    /// (`GreatWork_ValidSubTypes`).
    pub(super) fn great_work_receipts_fit(
        &self,
        receiver: usize,
        incoming: &DealItems,
        outgoing: &DealItems,
    ) -> bool {
        let adjusted = |kind: &str| {
            self.great_work_inventory(receiver, kind)
                + incoming.great_works.get(kind).copied().unwrap_or(0)
                - outgoing.great_works.get(kind).copied().unwrap_or(0)
        };
        let mut typed = BTreeMap::<String, i32>::new();
        let mut any = 0;
        for (_, slot) in self.great_work_slots(receiver) {
            if slot == "any" {
                any += 1;
            } else {
                *typed.entry(slot).or_insert(0) += 1;
            }
        }
        let art = adjusted("art") + adjusted("religious_art");
        if art < 0 {
            return false;
        }
        let art_slots = typed.get("art").copied().unwrap_or(0)
            + typed.get("religious_art").copied().unwrap_or(0);
        let mut overflow = (art - art_slots).max(0);
        for kind in ["writing", "artifact", "music", "relic"] {
            let count = adjusted(kind);
            if count < 0 {
                return false;
            }
            let over = (count - typed.get(kind).copied().unwrap_or(0)).max(0);
            if kind == "artifact" && over > 0 {
                return false;
            }
            overflow += over;
        }
        overflow <= any
    }

    pub(super) fn receive_items_value(&self, pid: usize, other: usize, items: &DealItems) -> f64 {
        let resources = items
            .resources
            .iter()
            .map(|(resource, amount)| self.resource_receive_value(pid, resource, *amount))
            .sum::<f64>();
        let great_works = items
            .great_works
            .iter()
            .map(|(kind, amount)| self.great_work_receive_value(pid, kind) * *amount as f64)
            .sum::<f64>();
        let captured_spies = items
            .captured_spies
            .iter()
            .map(|spy| self.captured_spy_receive_value(pid, *spy))
            .sum::<f64>();
        let cities = items
            .cities
            .iter()
            .map(|city| self.city_trade_receive_value(pid, *city))
            .sum::<f64>();
        items.gold
            + 25.0 * items.gold_per_turn
            + self.favor_unit_value(pid) * items.diplomatic_favor
            + resources
            + great_works
            + captured_spies
            + cities
            + if items.open_borders {
                self.open_borders_receive_value(pid, other)
            } else {
                0.0
            }
    }

    pub(super) fn give_items_cost(&self, pid: usize, other: usize, items: &DealItems) -> f64 {
        let resources = items
            .resources
            .iter()
            .map(|(resource, amount)| self.resource_give_cost(pid, resource, *amount))
            .sum::<f64>();
        let great_works = items
            .great_works
            .iter()
            .map(|(kind, amount)| self.great_work_give_cost(pid, kind) * *amount as f64)
            .sum::<f64>();
        let captured_spies = items
            .captured_spies
            .iter()
            .map(|spy| self.captured_spy_give_cost(pid, *spy))
            .sum::<f64>();
        let cities = items
            .cities
            .iter()
            .map(|city| self.city_trade_give_cost(*city))
            .sum::<f64>();
        let wariness = if self.settles_fair_prices() {
            self.favor_wariness(other)
        } else {
            1.0
        };
        items.gold
            + 25.0 * items.gold_per_turn
            + self.favor_unit_value(pid) * wariness * items.diplomatic_favor
            + resources
            + great_works
            + captured_spies
            + cities
            + if items.open_borders {
                self.open_borders_give_cost(pid, other)
            } else {
                0.0
            }
    }

    /// Net equivalent-Gold utility to `(from, to)`. Every executable trade
    /// must remain strictly favorable to both parties at the moment it closes.
    pub fn trade_utilities(
        &self,
        from: usize,
        to: usize,
        offer: &DealItems,
        request: &DealItems,
    ) -> (f64, f64) {
        if let Some(quoted) = self.quoted_trade_utilities(from, to, offer, request) {
            return quoted;
        }
        // A luxury is weighed by the mood of every city, which reads how the empire's
        // luxuries are split between them.
        let _memo = self.query_memo();
        (
            self.receive_items_value(from, to, request) - self.give_items_cost(from, to, offer),
            self.receive_items_value(to, from, offer) - self.give_items_cost(to, from, request),
        )
    }

    pub(super) fn items_are_valid(&self, owner: usize, items: &DealItems) -> bool {
        let finite_nonnegative = |value: f64| value.is_finite() && value >= 0.0;
        if !finite_nonnegative(items.gold)
            || !finite_nonnegative(items.gold_per_turn)
            || !finite_nonnegative(items.diplomatic_favor)
            || items.gold > self.players[owner].gold
            || items.gold_per_turn > self.available_deal_gpt(owner) + 1e-9
            || items.diplomatic_favor > self.players[owner].diplomatic_favor
        {
            return false;
        }
        let unique_spies = items
            .captured_spies
            .iter()
            .copied()
            .collect::<BTreeSet<_>>();
        let unique_cities = items.cities.iter().copied().collect::<BTreeSet<_>>();
        // A leased or city-state luxury supplies Amenities. It gives us
        // no copy of our own to pledge to a third party.
        let exports = (self.duel_trades == Some(DuelTrades::CplFfa) && !items.resources.is_empty())
            .then(|| self.exportable_luxuries(owner));
        items.resources.iter().all(|(resource, amount)| {
            *amount > 0
                && self.rules.resources.get(resource).is_some_and(|spec| {
                    matches!(spec.class.as_str(), "luxury" | "strategic")
                        && exports
                            .as_ref()
                            .is_none_or(|own| own.of(Name::new(resource)) >= *amount)
                        && self.resource_visible_to(owner, resource)
                        && self.resource_access_count(owner, resource) >= *amount
                })
        }) && items.great_works.iter().all(|(kind, amount)| {
            *amount > 0
                && Self::tradable_great_work_kind(kind)
                && self.great_work_inventory(owner, kind) >= *amount
                && self.housed_great_work_count(owner, kind) >= *amount
        }) && unique_spies.len() == items.captured_spies.len()
            && items.captured_spies.iter().all(|spy| {
                self.spies
                    .get(spy)
                    .is_some_and(|agent| agent.captured_by == Some(owner))
            })
            && unique_cities.len() == items.cities.len()
            && (items.cities.is_empty()
                || (items.cities.len() < self.player_city_ids(owner).len()
                    && items.cities.iter().all(|city_id| {
                        self.cities.get(city_id).is_some_and(|city| {
                            city.owner == owner
                                && !self.city_is_kept_out_of_deals(city)
                                && city.captured_from.is_none()
                        })
                    })))
    }

    /// Whether `receiver` may be handed the strategic resources among `items`: a
    /// stock below its cap takes the whole of it, and what is over the cap goes
    /// when the turn's income is counted (`424d98` and `a14530` in the library).
    pub(super) fn strategic_receipts_fit(&self, receiver: usize, items: &DealItems) -> bool {
        items.resources.keys().all(|resource| {
            self.rules.resources.get(resource).is_none_or(|spec| {
                spec.class != "strategic"
                    || self.strategic_stockpile(receiver, Name::new(resource))
                        < self.strategic_stockpile_capacity(receiver)
            })
        })
    }

    /// Whether `receiver` may be handed the cities among `items`: one held by occupation
    /// goes only to the civilization it was taken from (`41f05c`).
    fn cities_may_go(&self, receiver: usize, items: &DealItems) -> bool {
        items.cities.iter().all(|city| {
            let loser = self.cities[city].occupied_from;
            loser.is_none_or(|loser| loser == receiver)
        })
    }

    /// Whether `city` is a seat no deal moves: a civilization's first Capital (`41ecd8`), or
    /// the city with the Palace (`41f05c`). One held by occupation may go back.
    pub(super) fn city_is_kept_out_of_deals(&self, city: &City) -> bool {
        let first_capital = city.is_capital && self.players[city.original_owner].is_major();
        city.occupied_from.is_none() && (first_capital || self.city_has_palace(city))
    }

    pub(super) fn city_bears_damage(&self, city: &City) -> bool {
        let walls = self.city_max_wall_hp(city);
        city.hp < 200
            || city.wall_hp < walls
            || self
                .defending_districts(city)
                .any(|district| district.hp < 100 || district.wall_hp < walls)
    }

    pub(super) fn validate_trade(
        &self,
        from: usize,
        to: usize,
        offer: &DealItems,
        request: &DealItems,
    ) -> Result<(f64, f64), String> {
        // Recheck even a stored price. A fogged planning board may have
        // received that quote before the planner chose its payment terms.
        self.check_league_terms(from, offer, request)?;
        if let Some(quoted) = self.quoted_trade_utilities(from, to, offer, request) {
            // The view cannot check the rival's side of the exchange; the
            // board that quoted it has.
            return if quoted.0 > 0.25
                && quoted.1 > 0.25
                && self.shares_the_gain(from, to, offer, request, quoted)
            {
                Ok(quoted)
            } else {
                Err("both civilizations must benefit from the trade".into())
            };
        }
        self.trade_can_be_carried_out(from, to, offer, request)?;
        let utilities = self.trade_utilities(from, to, offer, request);
        // ★ A GIFT IS LEGAL, AND THIS ENGINE PRICES IT AT NOTHING. A one-sided
        // deal that only GIVES proposes and the recipient accepts. Civilization
        // VI pays for it: `Leaders.xml` STANDARD_DIPLOMATIC_ONE_SIDED_TRADES
        // gives one opinion point per 10 value of a deal in the AI's favour,
        // up to 20, fading a point every two turns (live 222639Z t115: 80
        // Gold, -3 to +7). `relationship_opinion` has no such term, a known
        // gap, so a screen cannot price `tribute-buys-the-friendship`. Until
        // 2026-08-24 the engine refused the gift outright, which was stricter
        // than the game it mirrors and hid the question the live seat
        // actually faces. An
        // exchange must still pay both sides; the AI never gives without
        // receiving (`gifts_given` is the counter that says so).
        let gift = request.is_empty();
        // What the goods are worth to a person is for them to say, as it is
        // when a rival asks them (`trade_still_stands`).
        let content = gift || utilities.0 > 0.25 || self.is_human_seat(from);
        if utilities.1 <= 0.25 || !content {
            return Err("both civilizations must benefit from the trade".into());
        }
        if !self.shares_the_gain(from, to, offer, request, utilities) {
            return Err("one side would get next to nothing out of the trade".into());
        }
        Ok(utilities)
    }

    /// Whether the two could make a trade, whatever it is worth to them. One that only TAKES
    /// is a demand, and a demand is `Action::DemandGold`: refusable, with a grievance.
    pub(super) fn trade_can_be_carried_out(
        &self,
        from: usize,
        to: usize,
        offer: &DealItems,
        request: &DealItems,
    ) -> Result<(), String> {
        if offer.is_empty() || (to < self.players.len() && self.is_at_war(from, to)) {
            return Err("invalid trade terms".into());
        }
        let bears_damage = |city: &u32| self.city_bears_damage(&self.cities[city]);
        self.goods_can_change_hands(from, to, offer, request)?;
        // "Not offered": only a peace moves a damaged city, or one whose loser gets it back.
        let whole = |items: &DealItems| {
            (items.cities.iter())
                .all(|city| self.cities[city].occupied_from.is_some() || !bears_damage(city))
        };
        if !whole(offer) || !whole(request) {
            return Err("a damaged city changes hands in no trade".into());
        }
        Ok(())
    }

    /// Whether each of the two has what it would give and could take what it would get.
    pub(super) fn goods_can_change_hands(
        &self,
        from: usize,
        to: usize,
        offer: &DealItems,
        request: &DealItems,
    ) -> Result<(), String> {
        // A simulated FFA recipient knows its own contacts. The sender's
        // list was removed from this view, even for a pending peace offer.
        let (viewer, other) = if self.duel_trades == Some(DuelTrades::CplFfa)
            && self.observed_by == Some(to)
            && self.host_observed.is_empty()
        {
            (to, from)
        } else {
            (from, to)
        };
        if from == to
            || to >= self.players.len()
            || !self.players[from].alive
            || !self.players[to].alive
            || !self.has_met(viewer, other)
            || self.players[from].is_minor
            || self.players[to].is_minor
            || self.players[from].is_barbarian
            || self.players[to].is_barbarian
            || (offer.is_empty() && request.is_empty())
            || !self.items_are_valid(from, offer)
            || !self.items_are_valid(to, request)
            || offer
                .captured_spies
                .iter()
                .any(|spy| self.spies.get(spy).is_none_or(|agent| agent.owner != to))
            || request
                .captured_spies
                .iter()
                .any(|spy| self.spies.get(spy).is_none_or(|agent| agent.owner != from))
            || !self.strategic_receipts_fit(to, offer)
            || !self.strategic_receipts_fit(from, request)
            || !self.cities_may_go(to, offer)
            || !self.cities_may_go(from, request)
            || !self.great_work_receipts_fit(to, offer, request)
            || !self.great_work_receipts_fit(from, request, offer)
            || (offer.gold > 0.0 && request.gold > 0.0)
            || (offer.gold_per_turn > 0.0 && request.gold_per_turn > 0.0)
            || !self.league_income_fits(from, to, offer.gold_per_turn, request.gold_per_turn)
            || (offer.diplomatic_favor > 0.0 && request.diplomatic_favor > 0.0)
            || offer
                .resources
                .keys()
                .any(|resource| request.resources.contains_key(resource))
            || offer
                .great_works
                .keys()
                .any(|kind| request.great_works.contains_key(kind))
            || offer
                .captured_spies
                .iter()
                .any(|spy| request.captured_spies.contains(spy))
            || offer
                .cities
                .iter()
                .any(|city| request.cities.contains(city))
            // Great Works housed in a traded city already follow that city.
            // Keeping explicit Great Work terms separate prevents the same
            // work from being counted once as housed cargo and again by kind.
            || ((!offer.cities.is_empty() || !request.cities.is_empty())
                && (!offer.great_works.is_empty() || !request.great_works.is_empty()))
        {
            return Err("invalid trade terms".into());
        }
        if (offer.open_borders || request.open_borders)
            && (self.tree_effect(from, crate::name!("open_borders")) <= 0.0
                || self.tree_effect(to, crate::name!("open_borders")) <= 0.0)
        {
            return Err("Open Borders requires Early Empire for both civilizations".into());
        }
        Ok(())
    }

    pub(super) fn transfer_gold(&mut self, payer: usize, receiver: usize, amount: f64) {
        let paid = amount.min(self.players[payer].gold).max(0.0);
        self.players[payer].gold -= paid;
        self.players[receiver].gold += paid;
    }

    pub(super) fn transfer_strategic_items(
        &mut self,
        payer: usize,
        receiver: usize,
        items: &DealItems,
    ) {
        for (resource, amount) in &items.resources {
            if self.rules.resources[resource].class != "strategic" {
                continue;
            }
            let quantity = *amount as f64;
            let payer_stock = self.strategic_stockpile(payer, Name::new(resource));
            let receiver_stock = self.strategic_stockpile(receiver, Name::new(resource));
            self.players[payer]
                .strategic_resources
                .insert(Name::new(resource), payer_stock - quantity);
            self.players[receiver]
                .strategic_resources
                .insert(Name::new(resource), receiver_stock + quantity);
        }
    }

    pub(super) fn transfer_great_work_items(
        &mut self,
        payer: usize,
        receiver: usize,
        items: &DealItems,
    ) {
        for (kind, amount) in &items.great_works {
            for _ in 0..*amount {
                self.move_great_work(payer, receiver, kind, None);
            }
        }
    }

    pub(super) fn transfer_captured_spies(
        &mut self,
        captor: usize,
        owner: usize,
        items: &DealItems,
    ) {
        let home = self.spy_home_city(owner);
        for spy_id in &items.captured_spies {
            let Some(spy) = self.spies.get_mut(spy_id) else {
                continue;
            };
            if spy.captured_by != Some(captor) || spy.owner != owner {
                continue;
            }
            spy.captured_by = None;
            spy.city = home;
            spy.ready_turn = self.turn;
            spy.mission = None;
            spy.sources_city = None;
            spy.sources_until = 0;
        }
    }

    pub(super) fn peaceful_city_transfer_destination(
        &self,
        unit_id: u32,
        transferred_city: u32,
    ) -> Option<Pos> {
        let unit = self.units.get(&unit_id)?;
        let spec = &self.rules.units[unit.kind];
        if spec.domain.as_deref() == Some("air") {
            return self
                .map
                .tiles
                .keys()
                .copied()
                .filter(|position| {
                    self.map.tiles[position].owner_city != Some(transferred_city)
                        && self.can_air_base_at(unit.owner, *position, Some(unit_id))
                })
                .min_by_key(|position| (self.wdist(unit.pos, *position), *position));
        }

        let want_sea = spec.domain.as_deref() == Some("sea");
        self.map
            .tiles
            .iter()
            .filter(|(position, tile)| {
                if tile.owner_city == Some(transferred_city)
                    || !self.rules.is_passable(tile)
                    || self.rules.is_water(tile) != want_sea
                {
                    return false;
                }
                let territory_owner = tile
                    .owner_city
                    .and_then(|city| self.cities.get(&city))
                    .map(|city| city.owner);
                if territory_owner.is_some_and(|owner| owner != unit.owner) {
                    return false;
                }
                self.unit_ids_at(**position).iter().all(|other_id| {
                    *other_id == unit_id
                        || (self.units[other_id].owner == unit.owner
                            && self.rules.units[self.units[other_id].kind].class != spec.class)
                })
            })
            .map(|(position, tile)| {
                let friendly = tile
                    .owner_city
                    .and_then(|city| self.cities.get(&city))
                    .is_some_and(|city| city.owner == unit.owner);
                (
                    (!friendly) as u8,
                    self.wdist(unit.pos, *position),
                    *position,
                )
            })
            .min()
            .map(|(_, _, position)| position)
    }

    pub(super) fn evacuate_peaceful_city_transfer(&mut self, city_id: u32, owner: usize) {
        let Some(city) = self.cities.get(&city_id) else {
            return;
        };
        let city_tiles = city.owned_tiles.iter().copied().collect::<BTreeSet<_>>();
        let mut units: Vec<u32> = self
            .units
            .values()
            .filter(|unit| unit.owner == owner && city_tiles.contains(&unit.pos))
            .map(|unit| unit.id)
            .collect();
        // Move carriers and other bases before their aircraft so the latter
        // can select the newly relocated carrier as a valid destination.
        units.sort_by_key_shared(|unit| {
            (
                self.rules.units[self.units[unit].kind].domain.as_deref() == Some("air"),
                *unit,
            )
        });
        for &unit_id in &units {
            if let Some(destination) = self.peaceful_city_transfer_destination(unit_id, city_id) {
                self.relocate(unit_id, destination);
            } else {
                // A malformed scenario with no legal remaining base must not
                // hand the seller's unit to the buyer.
                self.remove_unit(unit_id);
            }
        }
        // Each goes to the nearest tile that takes it, which need not be the
        // same one for a soldier and the unit linked to it.
        for unit_id in units {
            let parted = self.units.get(&unit_id).is_some_and(|unit| {
                let peer = unit.linked_to.and_then(|peer| self.units.get(&peer));
                peer.is_some_and(|peer| peer.pos != unit.pos)
            });
            if parted {
                self.unlink(unit_id);
            }
        }
    }

    pub(super) fn transfer_city_items(&mut self, owner: usize, receiver: usize, items: &DealItems) {
        for city_id in &items.cities {
            let theirs = |city: &&City| city.owner == owner;
            let Some(city) = self.cities.get(city_id).filter(theirs) else {
                continue;
            };
            let charges = city.occupation_charges.clone();
            self.evacuate_peaceful_city_transfer(*city_id, owner);
            self.transfer_city(*city_id, receiver, false);
            self.refund_occupation(*city_id, owner, charges);
        }
    }

    pub(super) fn do_trade(
        &mut self,
        from: usize,
        to: usize,
        offer: &DealItems,
        request: &DealItems,
    ) -> Result<(), String> {
        if self.simulated_cpl_ffa()
            && (!offer.resources.is_empty() || !request.resources.is_empty())
        {
            if self.observed_by == Some(from) {
                return self.plan_ffa_swap(from, to, offer, request);
            }
            // A configured sale refusal was withheld from the advertised
            // inventory. Enforce it here when resolving the request.
            if self.ai_luxury_sale_pct.is_some()
                && !self
                    .quick_deals(from)
                    .iter()
                    .any(|q| q.partner == to && q.offer == *offer && q.request == *request)
            {
                return Err("luxury exchange declined".into());
            }
        }
        let answer = self.validate_trade(from, to, offer, request);
        self.exp_note_the_answer(from, to, offer, request, answer.is_err());
        answer?;

        // A mirrored Trade is a request to the host, not a settled exchange.
        // Keep the action in apply's log for export, but wait for the next
        // observed board before spending its proceeds or using its passage.
        // The simulator still settles its own validated exchanges below.
        if from == MIRRORED_SEAT && !self.host_observed.is_empty() {
            return Ok(());
        }
        // A computer player signs what pays it. A person is asked.
        if self.is_human_seat(to) {
            return self.offer_trade(from, to, offer, request);
        }
        self.carry_out_trade(from, to, offer, request);
        Ok(())
    }

    /// Hand over both sides of a trade that both have agreed to.
    pub(super) fn carry_out_trade(
        &mut self,
        from: usize,
        to: usize,
        offer: &DealItems,
        request: &DealItems,
    ) {
        self.hand_over_goods(from, to, offer, request);
        bump(&mut self.players[from], "trades_completed");
        bump(&mut self.players[to], "trades_completed");
        if request.is_empty() {
            self.record_gift(from, to);
            self.score_aid_gift(from, to, offer.gold);
        }
    }

    /// Move what both sides give, at once or by the turn.
    pub(super) fn hand_over_goods(
        &mut self,
        from: usize,
        to: usize,
        offer: &DealItems,
        request: &DealItems,
    ) {
        self.drop_spent_deal_quotes(from, to, offer, request);

        self.transfer_gold(from, to, offer.gold);
        self.transfer_gold(to, from, request.gold);
        self.players[from].diplomatic_favor -= offer.diplomatic_favor;
        self.players[to].diplomatic_favor += offer.diplomatic_favor;
        self.players[to].diplomatic_favor -= request.diplomatic_favor;
        self.players[from].diplomatic_favor += request.diplomatic_favor;

        self.transfer_strategic_items(from, to, offer);
        self.transfer_strategic_items(to, from, request);
        self.transfer_great_work_items(from, to, offer);
        self.transfer_great_work_items(to, from, request);
        self.transfer_captured_spies(from, to, offer);
        self.transfer_captured_spies(to, from, request);
        self.transfer_city_items(from, to, offer);
        self.transfer_city_items(to, from, request);

        let mut timed_offer = offer.clone();
        timed_offer
            .resources
            .retain(|resource, _| self.rules.resources[resource].class == "luxury");
        timed_offer.great_works.clear();
        timed_offer.captured_spies.clear();
        timed_offer.cities.clear();
        let mut timed_request = request.clone();
        timed_request
            .resources
            .retain(|resource, _| self.rules.resources[resource].class == "luxury");
        timed_request.great_works.clear();
        timed_request.captured_spies.clear();
        timed_request.cities.clear();

        let timed = timed_offer.gold_per_turn > 0.0
            || timed_request.gold_per_turn > 0.0
            || !timed_offer.resources.is_empty()
            || !timed_request.resources.is_empty()
            || offer.open_borders
            || request.open_borders;
        if timed {
            let id = self.next_deal_id;
            self.next_deal_id = self.next_deal_id.saturating_add(1);
            self.active_trade_deals.push(ActiveTradeDeal {
                id,
                from,
                to,
                offer: timed_offer,
                request: timed_request,
                started: self.turn,
                ends: self.turn + self.diplomatic_deal_turns(),
            });
        }
    }

    /// The gift ledger: what a seat gave for nothing, and what it was given.
    /// This is not relationship credit. An eligible Aid Request can separately
    /// award competition score for the Gold actually transferred.
    pub(super) fn record_gift(&mut self, from: usize, to: usize) {
        bump(&mut self.players[from], "gifts_given");
        bump(&mut self.players[to], "gifts_received");
    }

    /// Price one cancellable asset at the buyer's own walk-away, settled
    /// entirely in lump Gold.
    ///
    /// `quoted_payment` splits a price down the middle and pays part of it as
    /// Gold per turn, which is the right shape for a contract both sides mean
    /// to keep. Neither half is right on the eve of a declaration: the
    /// instalments would be cancelled along with everything else, and the
    /// seller is parting with something the war hands straight back. The only
    /// question left is how much lump Gold the buyer will pay before its own
    /// valuation says no.
    ///
    /// The Gold-per-turn rider covers a buyer richer than the asset is worth to
    /// it. Twenty-five Gold of promised income lifts the buyer's ceiling by 25
    /// and the seller's stated cost by the same 25, so it buys no free margin;
    /// what it does is reach a treasury the asset alone could not.
    pub(super) fn war_eve_quote(
        &self,
        viewer: usize,
        target: usize,
        category: &str,
        item: &str,
        asset: DealItems,
        rider_cap: f64,
    ) -> Option<QuickDeal> {
        let cost = self.give_items_cost(viewer, target, &asset);
        let value = self.receive_items_value(target, viewer, &asset);
        // Two Gold of headroom, not one: the price is floored to a whole Gold
        // below the buyer's ceiling, and a margin thinner than the rounding
        // cannot survive it.
        if !cost.is_finite() || value <= cost + 2.0 {
            return None;
        }
        let reserve = (self.players[target].gold * 0.30).min(40.0);
        let spendable = (self.players[target].gold - reserve).max(0.0).floor();
        if spendable <= cost + 2.0 {
            return None;
        }
        // Round the rider *down* to the tenth `quoted_payment` already quotes
        // in. Rounding up would ask for a ceiling above the buyer's treasury
        // and cost more in stated value than the extra reach is worth; rounding
        // down leaves at most 2.5 Gold on the table and can never eat a margin
        // the checks above have already proved.
        let reach = if spendable > value - 1.0 {
            (spendable - value + 1.0) / 25.0
        } else {
            0.0
        };
        let rider = ((reach.min(rider_cap) * 10.0).floor() / 10.0).max(0.0);
        let mut offer = asset;
        offer.gold_per_turn = rider;
        // A computer player pays no more than leaves it a fair part of the gain.
        let most = if self.settles_fair_prices() && !self.is_human_seat(target) {
            value - LEAST_SHARE * (value - cost)
        } else {
            value - 1.0
        };
        let price = spendable.min(most + 25.0 * rider).floor();
        if price <= cost + 25.0 * rider {
            return None;
        }
        let request = DealItems {
            gold: price,
            ..DealItems::default()
        };
        let (my_value, partner_value) =
            self.validate_trade(viewer, target, &offer, &request).ok()?;
        Some(QuickDeal {
            partner: target,
            category: category.to_string(),
            item: item.to_string(),
            direction: "sell".to_string(),
            offer,
            request,
            my_value,
            partner_value,
        })
    }

    /// Every quote that hands `target` only a commitment the coming
    /// declaration voids, and takes back only value that has already settled
    /// when it lands.
    ///
    /// A luxury copy, Open Borders, and Gold per turn all run for
    /// `STANDARD_DEAL_TURNS`, and `end_bilateral_relations_for_war` cancels
    /// every live contract between two civilizations that go to war — the
    /// seller's resource access is restored on the spot and the remaining
    /// instalments are never paid. Lump Gold, by contrast, `do_trade` pays into
    /// the treasury immediately and the war cannot reach it. Selling the first
    /// for the second on the turn a war opens is an ordinary Civ VI line, and
    /// the part worth stating is that it is not a gamble: `validate_trade`
    /// still requires both empires to profit at the price quoted here, so a
    /// declaration that never comes leaves a plain good trade behind.
    ///
    /// Strategic resources, Great Works, captured Spies, cities, and Favor are
    /// deliberately absent from the offer side. `do_trade` transfers all of
    /// them the moment the contract closes, so a war would not bring them back.
    ///
    /// Quotes are independent of one another and every one of them assumes the
    /// buyer's whole spendable treasury and this empire's whole uncommitted
    /// income. Execute one, then ask again.
    pub fn war_eve_deals(&self, viewer: usize, target: usize) -> Vec<QuickDeal> {
        // These sales deliberately count on a declaration cancelling the
        // goods and future payments. Use the ordinary market in league play.
        if viewer >= self.players.len()
            || self.duel_bars_gold()
            || self.league_trade_limits(viewer)
            || target >= self.players.len()
            || viewer == target
            || !self.players[viewer].alive
            || !self.players[target].alive
            || !self.players[viewer].is_major()
            || !self.players[target].is_major()
            || !self.has_met(viewer, target)
            || self.is_at_war(viewer, target)
        {
            return Vec::new();
        }
        // A rider is only income this empire both earns and has not already
        // promised elsewhere.
        let rider_cap = self.available_deal_gpt(viewer);
        let mut deals = Vec::new();
        // The Luxuries this empire enjoys, its Suzerain's and Amani's among
        // them. A copy it merely leases in prices out as a last copy anyway.
        for resource in self.empire_luxury_names(viewer) {
            if !self.resource_visible_to(viewer, &resource)
                || !self.resource_visible_to(target, &resource)
            {
                continue;
            }
            let mut asset = DealItems::default();
            asset.resources.insert(resource.to_string(), 1);
            if let Some(deal) =
                self.war_eve_quote(viewer, target, "luxury", &resource, asset, rider_cap)
            {
                deals.push(deal);
            }
        }
        if self.tree_effect(viewer, crate::name!("open_borders")) > 0.0
            && self.tree_effect(target, crate::name!("open_borders")) > 0.0
            && !self.has_open_borders(target, viewer)
        {
            let borders = DealItems {
                open_borders: true,
                ..DealItems::default()
            };
            if let Some(deal) = self.war_eve_quote(
                viewer,
                target,
                "agreement",
                "open_borders",
                borders,
                rider_cap,
            ) {
                deals.push(deal);
            }
        }
        deals.sort_by_shared(|left, right| {
            Self::war_eve_net_gold(right)
                .partial_cmp(&Self::war_eve_net_gold(left))
                .unwrap()
                .then_with(|| left.item.cmp(&right.item))
        });
        deals
    }

    /// What a war-eve quote is actually worth once the declaration lands: the
    /// lump payment. The first instalment would come next turn, and the war
    /// cancels them all.
    pub fn war_eve_net_gold(deal: &QuickDeal) -> f64 {
        deal.request.gold
    }

    /// Drop the deals that have run out. What they hold lapses on the turn they
    /// end, and each seat still counts their last instalment on that turn
    /// ([`Game::deal_instalments`]), so they are kept until it is over.
    pub(super) fn process_trade_deals(&mut self) {
        self.active_trade_deals.retain(|deal| {
            deal.ends >= self.turn
                && self.players.get(deal.from).is_some_and(|p| p.alive)
                && self.players.get(deal.to).is_some_and(|p| p.alive)
        });
    }

    pub(super) fn process_influence(&mut self, pid: usize) {
        if !self.players[pid].is_major() {
            return;
        }
        let Some(government) = self.players[pid]
            .government
            .as_deref()
            .and_then(|government| self.rules.governments.get(government))
        else {
            return;
        };
        let base_influence = government.influence_per_turn;
        let threshold = self.influence_threshold(government);
        let envoys_per_threshold = government.envoys_per_threshold;
        let building_effect = |effect: &str| {
            self.cities
                .values()
                .filter(|city| city.owner == pid)
                .map(|city| self.city_building_effect(city, effect))
                .sum::<f64>()
        };
        let economic_alliance_influence = self
            .alliance_partner(pid, "economic", 2)
            .map(|partner| {
                self.players
                    .iter()
                    .filter(|minor| minor.alive && minor.is_city_state())
                    .filter(|minor| self.suzerain_of(minor.id) == Some(partner))
                    .count() as f64
            })
            .unwrap_or(0.0);
        let mut influence = (base_influence
            + economic_alliance_influence
            + self.policy_effect(pid, crate::name!("influence_per_turn"))
            + self
                .rules
                .abilities
                .bbg_sumer_influence_point_per_alliance_level
                * self.gilgamesh_alliance_level(pid)
            + building_effect("influence_points")
            + self.leader_influence(pid)
            + self.amani_plaza_bonus(pid, crate::name!("influence_per_plaza_tier")))
            * (1.0 + self.gov_effects(pid).influence_pct / 100.0);
        // Rogue State: ROGUESTATE_DISABLE_INFLUENCE — no points, no Envoys.
        if self.policy_effect(pid, crate::name!("no_influence")) > 0.0 {
            influence = 0.0;
        }
        let player = &mut self.players[pid];
        player.influence += influence;
        while threshold > 0.0
            && envoys_per_threshold > 0
            && player.influence + f64::EPSILON >= threshold
        {
            player.influence -= threshold;
            player.envoys_free += envoys_per_threshold;
        }
    }

    /// Whether `pid`'s territory is closed to foreign units at all. Early
    /// Empire is what turns a border on — the shipped civic "unlocks the
    /// abilities to enforce borders and grant Open Borders" — and before it
    /// anyone may walk through. A live mirror answers from the host's own
    /// civic list ([`Player::borders_enforced`]) because it does not model a
    /// rival's civics; a native game reads the seat's tree.
    pub fn enforces_borders(&self, pid: usize) -> bool {
        self.players
            .get(pid)
            .and_then(|player| player.borders_enforced)
            .unwrap_or_else(|| self.tree_effect(pid, crate::name!("open_borders")) > 0.0)
    }

    /// Whether `mover` may enter `territory_owner`'s peaceful territory.
    /// Before Early Empire borders are open; Alliances and directional trade
    /// grants also qualify.
    pub fn has_open_borders(&self, mover: usize, territory_owner: usize) -> bool {
        if mover == territory_owner
            || self.same_team(mover, territory_owner)
            || !self.enforces_borders(territory_owner)
            || (self.players[territory_owner].is_minor
                && (self.suzerain_of(territory_owner) == Some(mover)
                    || self.policy_effect(mover, crate::name!("open_city_state_borders")) > 0.0
                    // João III's Porta do Cerco is folded into Portugal's
                    // modeled Casa da Índia ability record.
                    || self.has_ability(mover, "casa_da_india")))
            || self.players[mover]
                .alliances
                .get(&territory_owner)
                .is_some_and(|alliance| alliance.ends > self.turn)
            || self.players[territory_owner]
                .open_borders_until
                .get(&mover)
                .is_some_and(|until| *until > self.turn)
        {
            return true;
        }
        self.active_trade_deals
            .iter()
            .filter(|deal| deal.ends > self.turn)
            .any(|deal| {
                (deal.from == territory_owner && deal.to == mover && deal.offer.open_borders)
                    || (deal.to == territory_owner
                        && deal.from == mover
                        && deal.request.open_borders)
            })
    }
}

#[cfg(test)]
mod air_domain_tests;
#[cfg(test)]
mod raid_tests;

#[cfg(test)]
mod faith_soldiers_tests;

#[cfg(test)]
mod ffa_movement_tests;

#[cfg(test)]
#[path = "air_pillage_refusal_tests.rs"]
mod air_pillage_refusal_tests;

#[cfg(test)]
#[path = "neutral_airstrip_tests.rs"]
mod neutral_airstrip_tests;

#[cfg(test)]
#[path = "gran_colombia_promotions_tests.rs"]
mod gran_colombia_promotions_tests;

#[cfg(test)]
mod ranged_visibility_tests;

#[cfg(test)]
#[path = "builder_operation_refusal_tests.rs"]
mod builder_operation_refusal_tests;

#[cfg(test)]
#[path = "found_city_movement_tests.rs"]
mod found_city_movement_tests;

#[cfg(test)]
mod native_formation_actor_tests;

#[cfg(test)]
mod building_district_tests;

#[cfg(test)]
mod ordinary_concert_tests;

#[cfg(test)]
mod capture_retreat_tests;
