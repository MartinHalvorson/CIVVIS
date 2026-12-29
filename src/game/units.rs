//! Units: creating them, removing them, and moving them between owners and
//! tiles outside an ordinary move.
//!
//! Creating a unit (`spawn_unit`, and `spawn_test_unit` for fixtures) with
//! its builder charges; removing one (`remove_unit`, a combined unit's
//! parts, `remove_unit_recording_lifetime` with the lifetime stats it
//! records) and the accounting cost a unit carries; setting its formation;
//! handing it to another owner (`transfer_unit_owner`); and placing it on a
//! tile it did not walk to (`relocate`, `force_retreat`).
//!
//! Moved verbatim out of the main `impl Game` block in `game.rs`
//! (2026-11-05). Methods the rest of `game` calls are `pub(super)`; public
//! and `pub(crate)` methods are unchanged; the code is otherwise unchanged.

use super::*;

/// Turns of fortification a unit gets at once for standing on an improvement
/// or a Wonder (`GrantFortification`), by the id of its name.
pub(crate) struct ImpFortificationTable {
    fort_by_id: Vec<i32>,
}

impl ImpFortificationTable {
    fn build(rules: &crate::rules::Rules) -> Self {
        let grant = "grant_fortification";
        let improvements = rules
            .improvements
            .iter()
            .filter_map(|(&name, spec)| Some((name, *spec.effects.get(grant)?)));
        let wonders = rules
            .wonders
            .iter()
            .filter_map(|(&name, spec)| Some((name, *spec.effects.get(grant)?)));
        let mut fort_by_id = Vec::new();
        for (name, turns) in improvements.chain(wonders) {
            let id = name.id() as usize;
            if id >= fort_by_id.len() {
                fort_by_id.resize(id + 1, 0);
            }
            fort_by_id[id] = turns.round().clamp(0.0, 2.0) as i32;
        }
        Self { fort_by_id }
    }
}

/// `CLASS_RELIGIOUS_SPREAD`: Missionaries, Apostles and Inquisitors, whose
/// charges a Mosque, Hagia Sophia and Exodus of the Evangelists add to. An
/// Inquisitor spreads nothing, but its Remove Heresy spends the same charge.
pub(super) fn carries_spread_charges(spec: &crate::rules::UnitSpec, kind: &str) -> bool {
    spec.religious_spread > 0.0 || kind == "inquisitor"
}

/// Turns of fortification `tile` gives the unit standing on it. Pillaging takes
/// them from an improvement; a Wonder is never pillaged.
#[inline]
pub(super) fn tile_fortification(rules: &Rules, tile: &crate::world::Tile) -> i32 {
    let improvement = tile.improvement.filter(|_| !tile.pillaged);
    let Some(name) = improvement.or(tile.wonder) else {
        return 0;
    };
    rules
        .imp_fortification_table
        .get_or_init(|| ImpFortificationTable::build(rules))
        .fort_by_id
        .get(name.id() as usize)
        .copied()
        .unwrap_or(0)
}

impl Game {
    /// Give the units on `pos` the fortification of what stands there now. A
    /// unit that walks onto the tile gets it from [`Game::relocate`].
    pub(super) fn shelter_units_at(&mut self, pos: Pos) {
        let turns = tile_fortification(&self.rules, &self.map.tiles[&pos]);
        if turns == 0 {
            return;
        }
        for uid in self.unit_ids_at(pos).to_vec() {
            self.units.update_in_place(&uid, |unit| {
                unit.fortify_turns = unit.fortify_turns.max(turns);
            });
        }
    }

    /// Order Fortify for every soldier of `pid` that ends its turn with
    /// nothing done, as a player does with a unit it wants to stay. The game
    /// digs in only a unit that was told to; the controllers were written
    /// while the simulator did it for an idle one.
    ///
    /// It is the last thing before the turn ends: a Fortify takes the unit's
    /// Movement, so a plan that may still change is left alone, and so is a
    /// mirrored board, whose orders go to the host.
    pub(crate) fn fortify_idle_soldiers(&mut self, pid: usize) {
        if self.planning_role == PlanningRole::Seat || !self.host_observed.is_empty() {
            return;
        }
        for uid in self.player_unit_ids(pid) {
            let unit = &self.units[&uid];
            let idle = !unit.fortified && !unit.acted && unit.moves_left > 0.0;
            if idle && self.unit_can_fortify(unit) {
                let _ = self.apply(pid, &Action::Fortify { unit: uid });
            }
        }
    }
}

impl Player {
    /// Remember a unit its cities defend and strike with, if it is one:
    /// `strength` for the defence, and its own ranged strength with the
    /// `formation` bonus for the strike.
    pub(super) fn arm_cities(
        &mut self,
        spec: &crate::rules::UnitSpec,
        strength: f64,
        formation: f64,
    ) {
        if !spec.arms_cities() {
            return;
        }
        let mut remember = |counter: &str, strength: f64| {
            let best = self.counters.entry(counter.to_string()).or_insert(0);
            *best = (*best).max(strength.round() as i64);
        };
        remember("strongest_unit_built", strength);
        if spec.ranged_strength > 0.0 {
            remember("strongest_ranged_built", spec.ranged_strength + formation);
        }
    }
}

impl Game {
    /// Run `arrive`, whose units arm none of `pid`'s cities. The game remembers a
    /// unit's Strength where a city makes it, where a Great Person brings it and
    /// where it is upgraded (library `a2c6c8`, `a2cc54`), and nowhere else: not
    /// those a player starts with, nor a prisoner.
    pub(super) fn arming_no_city<T>(
        &mut self,
        pid: usize,
        arrive: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let (melee, ranged) = self.start_strengths(pid);
        let records = [
            ("strongest_unit_built", melee),
            ("strongest_ranged_built", ranged),
        ]
        .map(|(record, start)| {
            let counters = &self.players[pid].counters;
            let known = counters.get(record).copied();
            (record, known.unwrap_or(start as i64))
        });
        let arrived = arrive(self);
        for (record, strength) in records {
            let counters = &mut self.players[pid].counters;
            counters.insert(record.to_string(), strength);
        }
        arrived
    }
}

impl Game {
    /// Charges a Builder trained by this player would carry today: the
    /// ruleset base plus building, wonder, policy and Dynastic Cycle
    /// bonuses. `spawn_unit` applies exactly this sum, so a production
    /// valuation can price the Builder it is deciding whether to train by
    /// the number of jobs that Builder will actually be able to do. The
    /// governor placement bonus (Liang) is applied at spawn position and is
    /// deliberately absent here — production does not know where the unit
    /// will stand.
    pub fn builder_charges(&self, owner: usize) -> i32 {
        let mut charges = self.rules.units["builder"].charges;
        charges += self.empire_wonder_effect(owner, crate::name!("builder_charges")) as i32;
        // PUBLICWORKS_BUILDERCHARGES succeeds SERFDOM_BUILDERCHARGES.
        // A deck in transition may still list the retired card. Read the
        // successor first so a single grant never pays twice.
        if let Some(card) = ["public_works", "serfdom"]
            .into_iter()
            .find(|card| self.has_policy(owner, card))
            .and_then(|card| self.rules.policies.get(card))
        {
            charges += card
                .effects
                .get_name(crate::name!("builder_charges"))
                .unwrap_or(0.0) as i32;
        }
        if self.led_by_the_first_emperor(owner) {
            charges += 1;
        }
        charges
    }

    /// `ADJUST_UNIT_GRANT_EXPERIENCE` at -1 on the unit's own ability: a Nau, an
    /// Okihtcitaw, a Hetairoi and a Janissary come with the experience for their
    /// next promotion, trained or upgraded into.
    pub(super) fn kind_starts_promoted(&self, kind: &str) -> bool {
        self.rules.units[kind]
            .effects
            .get_name(crate::name!("free_promotion"))
            .is_some_and(|free| free > 0.0)
    }

    /// `pub(crate)` for `oracle.rs`, which places units directly the same way
    /// `relocate` was widened for it. Nothing outside the crate can reach it.
    pub fn spawn_unit(&mut self, kind: &str, owner: usize, pos: Pos) -> u32 {
        let spec = &self.rules.units[kind];
        self.players[owner].arm_cities(spec, spec.strength, 0.0);
        let mut charges = if kind == "builder" {
            self.builder_charges(owner)
        } else {
            spec.charges
        };
        // TRAIT_ADJUST_MILITARY_ENGINEER_BUILDCHARGES.
        if kind == "military_engineer" && self.players[owner].civ == "England" {
            charges += 2;
        }
        if carries_spread_charges(spec, kind) {
            charges +=
                self.empire_wonder_effect(owner, crate::name!("religious_spread_charges")) as i32;
            if let Some(city_id) = self.city_at(pos) {
                if self.cities[&city_id].owner == owner {
                    charges += self.city_building_effect(
                        &self.cities[&city_id],
                        crate::name!("religious_unit_spread_charges"),
                    ) as i32;
                }
            }
            if self.dedication_active(owner, "exodus_of_the_evangelists") {
                charges += 2;
            }
            charges += self.leader_spread_charges(owner, kind);
        }
        charges += self.leader_inquisitor_charges(owner, kind);
        let religion = if spec.class == "religious" {
            // Stock rule: purchased religious units belong to the majority
            // religion of their city, which is how civilizations that never
            // founded a religion still field Missionaries of an adopted
            // faith. Only the owner's own city majority applies (purchases
            // happen at home); the founder fallback covers spawns outside a
            // majority city (a fresh Holy City, scripted spawns).
            self.city_at(pos)
                .map(|city_id| &self.cities[&city_id])
                .filter(|city| city.owner == owner)
                .and_then(|city| self.city_religion(city))
                .or_else(|| self.religion_or_majority_of(owner))
                .map(str::to_string)
        } else if kind == "warrior_monk" {
            self.faith_of_new_monks(owner, pos).map(str::to_string)
        } else {
            None
        };
        let mut u = Unit {
            id: self.next_id,
            kind: Name::new(kind),
            owner,
            pos,
            hp: 100,
            damage_dealt: 0,
            production_cost: spec.cost,
            moves_left: spec.moves + self.civ_effect(owner, crate::name!("unit_movement")),
            charges,
            xp: 0,
            album_sales: 0,
            level: 1,
            promotions: BTreeSet::new(),
            extra_first_promotion: false,
            free_upkeep: false,
            formation: 0,
            linked_to: None,
            religion,
            attacks_left: 1,
            moved: false,
            fortified: false,
            fortify_turns: 0,
            acted: false,
            zoc_stopped: false,
            escorted_zoc: false,
            host_embarked: None,
            started_turn_in_zoc: false,
            air_patrol: false,
            air_patrol_pos: None,
            bonus_moves: 0.0,
            wonder_lore: 0,
            home_museum: None,
            xp_bonus_pct: 0.0,
            levied_from: None,
            levied_until: 0,
            shared_beliefs: Vec::new(),
        };
        if matches!(kind, "apostle" | "rock_band") {
            // Apostles and Rock Bands choose one promotion immediately after
            // purchase instead of first earning combat experience.
            u.xp = Self::promotion_threshold(1);
        }
        if self.kind_starts_promoted(kind) {
            u.xp = u.xp.max(Self::promotion_threshold(u.level));
        }
        if spec.class == "military"
            && !spec.promotion_class.is_empty()
            && self.alliance_partner(owner, "military", 3).is_some()
        {
            u.xp = u.xp.max(Self::promotion_threshold(u.level));
        }
        if kind == "apostle" && self.unit_modifier_grants_promotion(&u, "martyr") {
            u.promotions.insert(crate::name!("martyr"));
        }
        self.next_id += 1;
        let id = u.id;
        let sight = spec.sight;
        self.occ.push(&self.map.tiles, pos, id);
        self.units.insert(id, u);
        self.share_beliefs_with_new_unit(id);
        self.visit_wonders(id);
        self.reveal(owner, pos, sight);
        self.note_unit_created_moments(owner, kind);
        self.quest_is_met(owner, "train_unit_type", kind);
        id
    }

    /// A working Missile Silo for a nuclear test. It stands on the city's own
    /// tile so that the distances a fixture already measured still hold.
    #[cfg(test)]
    pub(crate) fn install_test_silo(&mut self, city: u32) {
        let position = self.cities[&city].pos;
        let tile = self.map.tiles.get_mut(&position).expect("the city's tile");
        tile.improvement = Some(crate::name!("missile_silo"));
        tile.pillaged = false;
        let owned = &mut self.cities.get_mut(&city).expect("the city").owned_tiles;
        if !owned.contains(&position) {
            owned.push(position);
        }
    }

    #[cfg(test)]
    pub(crate) fn spawn_test_unit(&mut self, kind: &str, owner: usize, pos: Pos) -> u32 {
        self.spawn_unit(kind, owner, pos)
    }

    pub(crate) fn remove_unit(&mut self, uid: u32) {
        self.remove_unit_recording_lifetime(uid, true);
    }

    /// Remove a constituent whose identity continues in a combined formation.
    /// Its damage and Production are transferred to the surviving unit first,
    /// so recording a second completed life here would count the same
    /// investment twice.
    pub(super) fn remove_combined_unit(&mut self, uid: u32) {
        self.remove_unit_recording_lifetime(uid, false);
    }

    pub(super) fn unit_accounting_cost(&self, unit: &Unit) -> f64 {
        if unit.production_cost > 0.0 {
            return unit.production_cost;
        }
        // Saves written before lifetime accounting have no stored investment.
        // Reconstruct the nominal value rather than turning all of their
        // surviving units into zero-cost infinite returns.
        self.rules.units[unit.kind].cost
            * match unit.formation {
                0 => 1.0,
                1 => 1.5,
                _ => 2.0,
            }
    }

    pub(super) fn set_unit_formation(&mut self, uid: u32, formation: u8) {
        let kind = self.units[&uid].kind;
        let cost = self.rules.units[kind].cost
            * match formation {
                0 => 1.0,
                1 => 1.5,
                _ => 2.0,
            };
        let unit = self.units.get_mut(&uid).unwrap();
        unit.formation = formation;
        unit.production_cost = cost;
    }

    fn remove_unit_recording_lifetime(&mut self, uid: u32, record_lifetime: bool) {
        let carried_aircraft = self.clear_unit_from_field(uid, record_lifetime);
        self.units.remove(&uid);
        for aircraft in carried_aircraft {
            self.remove_unit(aircraft);
        }
    }

    /// Take many units off a board that only answers questions, such as one a
    /// seat plans on. The roster is indexed again once, not once a unit, and
    /// nobody's record of lives is written.
    pub(super) fn leave_out_units(&mut self, uids: Vec<u32>) {
        let mut gone = BTreeSet::new();
        let mut left = uids;
        while let Some(uid) = left.pop() {
            if gone.insert(uid) {
                left.extend(self.clear_unit_from_field(uid, false));
            }
        }
        if !gone.is_empty() {
            self.units.retain(|uid, _| !gone.contains(uid));
        }
    }

    /// All of a unit's removal but the roster entry itself, which the caller
    /// takes out next. Returns the aircraft that go down with a carrier.
    fn clear_unit_from_field(&mut self, uid: u32, record_lifetime: bool) -> Vec<u32> {
        self.note_barbarian_loss(uid);
        self.barb_scout_homes.remove(&uid);
        self.barb_raider_homes.remove(&uid);
        self.barb_scout_targets.remove(&uid);
        self.barb_camp_guards.retain(|_, guard| *guard != uid);
        let carried_aircraft: Vec<u32> = self
            .units
            .get(&uid)
            .filter(|unit| unit.kind == "aircraft_carrier")
            .map(|carrier| {
                self.unit_ids_at(carrier.pos)
                    .iter()
                    .filter(|other| {
                        **other != uid
                            && self.units[other].owner == carrier.owner
                            && self.rules.units[self.units[other].kind].domain.as_deref()
                                == Some("air")
                    })
                    .copied()
                    .collect()
            })
            .unwrap_or_default();
        if record_lifetime && !self.visibility_suppressed && self.planning_role == PlanningRole::Off
        {
            if let Some(unit) = self
                .units
                .get(&uid)
                .filter(|unit| self.rules.units[unit.kind].class == "military")
                .cloned()
            {
                let cost = self.unit_accounting_cost(&unit);
                self.players[unit.owner]
                    .unit_lifetimes
                    .entry(unit.kind)
                    .or_default()
                    .observe(&unit, cost);
            }
        }
        if let Some(pos) = self.units.get(&uid).map(|unit| unit.pos) {
            self.unlink(uid);
            self.occ.remove(&self.map.tiles, pos, uid);
            if !self.great_commanders.is_empty() {
                self.commander_stands_at(uid, None);
            }
        }
        carried_aircraft
    }

    /// Combat return by military unit kind for one civilization, including
    /// completed lives and every unit still on the field at this instant.
    ///
    /// At a Tactics result this is the full roster: defeated units came
    /// through `remove_unit`, and survivors are added here at their final
    /// accumulated damage. During a live battle the survivor rows are useful
    /// but naturally still growing.
    pub fn unit_lifetime_stats(&self, pid: usize) -> BTreeMap<Name, UnitLifetimeStats> {
        let mut stats = self
            .players
            .get(pid)
            .map(|player| player.unit_lifetimes.clone())
            .unwrap_or_default();
        for unit in self
            .units
            .values()
            .filter(|unit| unit.owner == pid && self.rules.units[unit.kind].class == "military")
        {
            let cost = self.unit_accounting_cost(unit);
            stats.entry(unit.kind).or_default().observe(unit, cost);
        }
        stats
    }

    /// Change control of a unit without leaving an escort formation spanning
    /// two owners. Levies, captures and conversions can all transfer only one
    /// member of a formation; every formation consumer assumes that all
    /// members still belong to the same player.
    pub(super) fn transfer_unit_owner(&mut self, uid: u32, owner: usize) {
        if self.units[&uid].owner == owner {
            return;
        }
        self.unlink(uid);
        let unit = self.units.get_mut(&uid).unwrap();
        unit.owner = owner;
        let kind = unit.kind;
        // The game makes the new owner a new unit (`6c0b1c` in the installed
        // library), and a quest for one of its kind is done by any that appears.
        self.quest_is_met(owner, "train_unit_type", kind.as_str());
    }

    /// Where a defender forced out of its tile can go, if anywhere.
    ///
    /// ★★★★★ POLAND'S WINGED HUSSAR HAD ITS ABILITY IN THE DATA AND NOWHERE
    /// ELSE. `data/units.json` gives the unit `force_retreat: 1`, the engine
    /// read the key nowhere, and the audit that would have said so
    /// (`tools/civvis_inert.py`) was never wired into CI. So the replacement
    /// for a Cuirassier was a Cuirassier: same strength, same movement, no
    /// unique. This is the missing half.
    ///
    /// Civilization VI pushes a unit that took more damage than it gave
    /// (`LOC_ABILITY_PUSHBACK_DESCRIPTION`) directly away from its attacker, else to
    /// that tile's neighbour clockwise, else to the other one (`374c4c` in the installed
    /// library, with its tables at `138e368` and `138e380`), and damages it further when
    /// it can go to none of them. A unit linked to it has to find room there too.
    ///
    /// It takes nobody on its way: a tile with an enemy on it is no room, though a soldier
    /// at war could walk in and capture a Builder there. No logged push had one there, so that
    /// is our reading; without it the two stood on one tile (2026-12-27).
    fn forced_retreat_tile(&self, defender: u32, party: &[u32], attacker_at: Pos) -> Option<Pos> {
        let from = self.units.get(&defender)?.pos;
        let standing = self.wdist(attacker_at, from);
        let toward = self.map.direction_to(from, attacker_at)?;
        let sides = match self.map.sphere() {
            Some(_) => self.map.neighbors(from).len(),
            None => 6,
        };
        let away = toward + sides / 2;
        // A heading grows anticlockwise.
        [away, away + sides - 1, away + 1]
            .into_iter()
            .filter_map(|heading| self.map.step(from, heading))
            .filter(|pos| self.wdist(attacker_at, *pos) > standing)
            .find(|pos| {
                let owner = self.units[&defender].owner;
                let mut there = self.unit_ids_at(*pos).iter();
                let enemy = there.any(|other| self.is_at_war(owner, self.units[other].owner));
                !enemy && party.iter().all(|unit| self.can_enter(*unit, from, *pos))
            })
    }

    /// Push `defender` off its tile, away from `attacker_at`, with the units linked to
    /// it. False when they have nowhere to go.
    pub(super) fn force_retreat(&mut self, defender: u32, attacker_at: Pos) -> bool {
        let Some(unit) = self.units.get(&defender) else {
            return false;
        };
        let here = unit.pos;
        let mut party = self.formation_of(defender);
        party.retain(|unit| self.units[unit].pos == here);
        let Some(to) = self.forced_retreat_tile(defender, &party, attacker_at) else {
            return false;
        };
        for unit in party {
            self.relocate(unit, to);
        }
        true
    }

    /// Move a unit and keep the occupancy index and revealed ground with it.
    ///
    /// Crate-visible because `oracle.rs` places units directly. Writing
    /// `unit.pos` instead leaves `occ` holding the unit at its old tile, and
    /// `units_at` then hands out an id that `units` no longer contains — the
    /// panic surfaces much later, in whatever next reads a neighbouring tile.
    pub(crate) fn relocate(&mut self, uid: u32, pos: Pos) {
        let fortification = self
            .map
            .tiles
            .index_of(pos)
            .map(|idx| &self.map.tiles.values().as_slice()[idx])
            .map_or(0, |tile| tile_fortification(&self.rules, tile));
        let (old, owner) = self
            .units
            .update_in_place(&uid, |unit| {
                let old = unit.pos;
                let owner = unit.owner;
                unit.pos = pos;
                unit.fortify_turns = unit.fortify_turns.max(fortification);
                (old, owner)
            })
            .unwrap();
        self.occ.remove(&self.map.tiles, old, uid);
        self.occ.push(&self.map.tiles, pos, uid);
        if !self.great_commanders.is_empty() {
            self.commander_stands_at(uid, Some(pos));
        }
        self.visit_wonders(uid);
        if !self.visibility_suppressed {
            let sight = self.unit_sight(uid);
            self.reveal(owner, pos, sight);
        }
        // Taking the ENEMY's flag decides a capture-the-flag battle on the
        // spot. Every way a unit changes tiles — a march, a melee advance,
        // an airlift, a retreat — funnels through here, so this is the one
        // place the objective needs to be watched from. A side standing on
        // its own flag has captured nothing; that is a garrison, and it is
        // how a flag gets defended.
        if !self.arena_flags.is_empty()
            && self
                .arena_flag_holder(pos)
                .is_some_and(|held| !self.same_side(held, owner))
        {
            self.set_winner(owner, FLAG_VICTORY);
        }
    }
}

#[cfg(test)]
mod builder_policy_tests;
