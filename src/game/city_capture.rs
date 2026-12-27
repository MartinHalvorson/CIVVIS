//! City capture: taking a city, handing it over, and what becomes of it.
//!
//! `capture_city`, the pending capture a conqueror decides on, and the
//! capture rewards; keeping, razing or liberating a city
//! (`do_keep_city`, `do_raze_city`, `do_liberate_city`); and the grievances
//! each fate incurs, including those for eliminating a city-state or a
//! civilization and the relief a liberation brings.
//!
//! Moved verbatim out of the main `impl Game` block in `game.rs`
//! (2026-11-05). Methods the rest of `game` calls are `pub(super)`; public
//! and `pub(crate)` methods are unchanged; the code is otherwise unchanged.

use super::*;

/// What passes to a city's new owner, and what does not. See `city_capture/handover.rs`.
mod handover;
mod league;

impl Game {
    /// Begin a military conquest. Ownership changes immediately so the melee
    /// unit can enter, but victory and elimination are deferred until the
    /// conqueror chooses the city's fate.
    pub(super) fn capture_city(&mut self, cid: u32, new_owner: usize) {
        let old = self.cities[&cid].owner;
        self.tally_city_lost(old, new_owner);
        self.transfer_city(cid, new_owner, true);
        self.win_emergency_by_capture(cid, old, new_owner);
        // A battlefield puts no verdict to the captor. There is no reason to
        // raze the objective and nobody to liberate it for, so the city is
        // kept the moment it falls and the battle goes on — or ends, if that
        // was the other side's last stand — without "Keep city?" ever
        // stopping the turn.
        if self.is_arena() {
            let _ = self.do_keep_city(new_owner, cid);
        }
    }

    /// Experiment hook for the `price-*` levers (`ai/advanced/priced_levers.rs`);
    /// no order in the game does this. The city `cid` falls to `new_owner`
    /// and is kept, with all that a conquest leaves behind. False when it is
    /// already theirs or the engine does not let them keep it.
    pub fn priced_lever_takes_city(&mut self, cid: u32, new_owner: usize) -> bool {
        if self
            .cities
            .get(&cid)
            .is_none_or(|city| city.owner == new_owner)
        {
            return false;
        }
        self.capture_city(cid, new_owner);
        self.do_keep_city(new_owner, cid).is_ok()
    }

    /// Experiment hook for the `price-*` levers (`ai/advanced/priced_levers.rs`);
    /// no order in the game does this. `pid` sees the ground within `radius`
    /// of `pos` as a unit of theirs standing there would.
    pub fn priced_lever_sees(&mut self, pid: usize, pos: Pos, radius: i32) {
        self.reveal(pid, pos, radius);
    }

    /// A Military, Nuclear or Betrayal Emergency asks its members to capture
    /// the city, whatever they do with it then (`GoalTrigger` `EMERGENCY_TRIGGER_TAKE_CITY`,
    /// `LOC_EMERGENCY_GOAL_CAPTURE_SPECIFIC_CITY`). The City-State Emergency
    /// asks for its freedom, so that one waits for `do_liberate_city`.
    fn win_emergency_by_capture(&mut self, cid: u32, target: usize, captor: usize) {
        let won: Vec<u32> = self
            .active_emergencies
            .iter_mut()
            .filter(|emergency| {
                emergency.arms_its_members()
                    && emergency.city == cid
                    && emergency.target == target
                    && emergency.members.contains(&captor)
            })
            .map(|emergency| {
                *emergency.contributions.entry(captor).or_insert(0) += 1;
                emergency.id
            })
            .collect();
        for emergency in won {
            self.resolve_emergency(emergency, true);
        }
    }

    /// The outer defenses of a city that has just changed hands, which could hold
    /// `old_max`. An owner with Steel takes the damage over: 100 of 100 becomes 100
    /// of 400, and a city that never had Walls stands at 400. For any other owner
    /// the Walls are as new, if a conquest did not take them down.
    fn hand_over_outer_defenses(&mut self, cid: u32, old_max: i32) {
        // What the host showed was its last owner's.
        if self.observed_city_max_wall_hp.contains_key(&cid) {
            Arc::make_mut(&mut self.observed_city_max_wall_hp).remove(&cid);
        }
        let city = &self.cities[&cid];
        let max = self.city_max_wall_hp(city);
        let steel = self.tree_effect(city.owner, crate::name!("urban_defenses")) > 0.0;
        let handed_over = |wall_hp: i32| {
            if steel {
                (max - (old_max - wall_hp).max(0)).max(0)
            } else {
                max
            }
        };
        let districts: Vec<_> = self.defending_districts(city).collect();
        let city = self.cities.get_mut(&cid).unwrap();
        city.wall_hp = handed_over(city.wall_hp);
        for mut state in districts {
            state.wall_hp = if state.pillaged && !steel {
                state.wall_hp.min(max)
            } else {
                handed_over(state.wall_hp)
            };
            self.set_defending_district_state(cid, state);
        }
    }

    /// The plots whose units share the fate of the city `cid`: its Center, and
    /// its Encampment and Aerodrome.
    fn garrisoned_plots(&self, cid: u32) -> BTreeSet<Pos> {
        let city = &self.cities[&cid];
        let bases = city.districts.iter().filter(|(district, _)| {
            matches!(
                self.district_family(**district).as_str(),
                "encampment" | "aerodrome"
            )
        });
        std::iter::once(city.pos)
            .chain(bases.map(|(_, position)| *position))
            .collect()
    }

    /// The soldiers, ships and support units in the city `cid` that are not its
    /// new owner's now stand outside it, unhurt, and aircraft fly to another
    /// base. Civilians and religious units stay where they are
    /// (docs/FIDELITY.md, "Who stays in a city that changes hands").
    ///
    /// `positions` are its [`Self::garrisoned_plots`] before it changed hands: a
    /// new owner without the technology loses the district, not the aircraft.
    fn turn_out_the_garrison(&mut self, cid: u32, positions: &BTreeSet<Pos>) {
        let owner = self.cities[&cid].owner;
        for position in positions {
            for uid in self.units_at(*position) {
                let leaves = |uid: u32| {
                    let spec = &self.rules.units[self.units[&uid].kind];
                    matches!(spec.class.as_str(), "military" | "support")
                        && spec.domain.as_deref() != Some("air")
                };
                // Gone with its Carrier.
                let Some(unit) = self.units.get(&uid) else {
                    continue;
                };
                if unit.owner == owner || !leaves(uid) || self.may_stay_put(uid) {
                    continue;
                }
                if unit.linked_to.is_some_and(|peer| !leaves(peer)) {
                    self.unlink(uid);
                }
                match self.turned_out_destination(uid) {
                    Some(outside) => {
                        for member in self.company_of(uid) {
                            self.relocate(member, outside);
                        }
                    }
                    None => self.remove_unit(uid),
                }
            }
            self.scatter_aircraft_from(*position);
        }
    }

    fn pending_city_capture(&self, pid: usize, cid: u32) -> Result<usize, String> {
        let city = self
            .cities
            .get(&cid)
            .ok_or_else(|| "no such captured city".to_string())?;
        if city.owner != pid {
            return Err("not your captured city".into());
        }
        city.captured_from
            .ok_or_else(|| "that city's fate is already resolved".to_string())
    }

    /// What the war charges `conqueror` for taking `city` from `defeated`, or `None` if
    /// it charges nothing (`docs/FIDELITY.md`, "What a taken city costs").
    fn war_profile_for(
        &self,
        conqueror: usize,
        defeated: usize,
        city: &City,
        razed: bool,
    ) -> Option<CasusBelliProfile> {
        let formal = casus_belli_profile("formal_war").unwrap();
        let founded = city.original_owner == conqueror;
        let record = self
            .war_sides(conqueror, defeated)
            .and_then(|(first, second)| self.wars.get(&pair(first, second)));
        let declared = record.and_then(|war| {
            let named = |player: usize| player == war.declarer || player == war.target;
            let casus = war.casus_belli.as_deref()?;
            // Whoever a Defensive Pact, a Suzerain or an Emergency brought in fights
            // a war of that kind and not the one that was declared.
            (casus == "joint_war" || named(conqueror) && named(defeated))
                .then(|| casus_belli_profile(casus))
                .flatten()
        });
        match declared {
            None if founded && !razed => None,
            None => Some(formal),
            Some(war) if war.id == "reconquest_war" => (!founded).then_some(formal),
            // Its own row asks for 600 percent for razing, and the game reads that row
            // only while the city is still its founder's.
            Some(war) if war.id == "liberation_war" => Some(formal),
            Some(war) => Some(war),
        }
    }

    pub(super) fn city_fate_grievances(
        &self,
        conqueror: usize,
        defeated: usize,
        cid: u32,
        razed: bool,
    ) -> f64 {
        let Some(city) = self.cities.get(&cid) else {
            return 0.0;
        };
        let Some(profile) = self.war_profile_for(conqueror, defeated, city, razed) else {
            return 0.0;
        };
        self.city_taking_grievances(
            cid,
            if razed {
                CITY_RAZE_GRIEVANCES * profile.raze_multiplier
            } else {
                CITY_CAPTURE_GRIEVANCES * profile.capture_multiplier
            },
        )
    }

    /// The capture charge of a Formal War, 50 at the most.
    pub(super) fn city_capture_base_grievances(&self, cid: u32) -> f64 {
        self.city_taking_grievances(cid, CITY_CAPTURE_GRIEVANCES)
    }

    /// `full` for a city with the average population of all the cities of the
    /// civilizations still in the game, and in proportion less for a smaller one.
    /// Captures call this after the standard conquest population loss, matching the
    /// population that actually changes hands. The game counts in whole numbers.
    fn city_taking_grievances(&self, cid: u32, full: f64) -> f64 {
        let Some(city) = self.cities.get(&cid) else {
            return 0.0;
        };
        let (mut people, mut cities) = (0, 0);
        for other in self.cities.values() {
            if self.players[other.owner].is_major() {
                people += i64::from(other.pop);
                cities += 1;
            }
        }
        let average = people / cities.max(1);
        let full = (full + 1e-9).floor();
        let missing = average - i64::from(city.pop);
        if missing <= 0 {
            return full;
        }
        full - (full * missing as f64 / average as f64).floor()
    }

    pub(super) fn capture_rewards(
        &mut self,
        conqueror: usize,
        defeated: usize,
        cid: u32,
        razed: bool,
    ) -> f64 {
        let grievances = self.city_fate_grievances(conqueror, defeated, cid, razed);
        bump(&mut self.players[conqueror], "captures");
        if self.players[defeated].is_major()
            && !self.cities.values().any(|other| other.owner == defeated)
        {
            self.first_historic_moment(
                conqueror,
                &format!("civilization_defeated:{defeated}"),
                Some("MOMENT_CITY_TRANSFERRED_PLAYER_DEFEATED"),
                None,
            );
        }
        // The last city is charged with every major instead, once its owner has
        // fallen: `last_city_grievances`.
        let last_city = !self.cities.values().any(|other| other.owner == defeated);
        if defeated != conqueror && self.players[defeated].is_major() && !last_city {
            // `SHARE_WAR_GRIEVANCES_DEFENSIVE_PERCENT`, for one who holds Grievances
            // against the loser.
            self.add_war_grievances(defeated, conqueror, grievances, |balance| balance <= -1.0);
        }
        let duration = self
            .cities
            .values()
            .filter(|city| city.owner == conqueror)
            .map(|city| self.city_building_effect(city, crate::name!("capture_city_duration")))
            .fold(0.0, f64::max) as i64;
        if duration > 0 {
            self.players[conqueror].counters.insert(
                "warlords_throne_until".to_string(),
                self.turn as i64 + duration,
            );
        }
        grievances
    }

    fn city_state_elimination_grievances(
        &mut self,
        defeated: usize,
        conqueror: usize,
        razed: bool,
    ) {
        if !self.players[defeated].is_city_state() || self.players[defeated].alive {
            return;
        }
        for observer in 0..self.players.len() {
            if observer == conqueror
                || !self.players[observer].is_major()
                || !self.players[observer].alive
                || !self.has_met(observer, defeated)
            {
                continue;
            }
            self.add_direct_grievances(
                observer,
                conqueror,
                if razed {
                    CITY_STATE_RAZE_GRIEVANCES
                } else {
                    CITY_STATE_CONQUEST_GRIEVANCES
                },
            );
        }
    }

    /// What every other major will hold against `conqueror` for `defeated`'s
    /// last city: the city's own charge, twice it when the city is kept
    /// (`RazeCity_Expansion2.lua:74`), and less for a leader at war with the
    /// fallen one or who had denounced it. Read before the fall ends both.
    fn last_city_grievances(
        &self,
        defeated: usize,
        conqueror: usize,
        charge: f64,
        razed: bool,
    ) -> Vec<(usize, f64)> {
        if !self.players[defeated].is_major() {
            return Vec::new();
        }
        let charge = if razed {
            charge
        } else {
            charge * LAST_CITY_MULTIPLIER
        };
        self.players
            .iter()
            .filter(|observer| {
                observer.id != conqueror
                    && observer.id != defeated
                    && observer.is_major()
                    && observer.alive
            })
            .map(|observer| {
                let left = if self.is_at_war(observer.id, defeated) {
                    LAST_CITY_LEFT_AT_WAR
                } else if self.denounced_active(observer.id, defeated) {
                    LAST_CITY_LEFT_DENOUNCED
                } else {
                    1.0
                };
                (observer.id, charge * left)
            })
            .collect()
    }

    fn civilization_elimination_grievances(
        &mut self,
        defeated: usize,
        conqueror: usize,
        charges: Vec<(usize, f64)>,
    ) {
        if self.players[defeated].alive {
            return;
        }
        for (observer, charge) in charges {
            self.add_direct_grievances(observer, conqueror, charge);
        }
    }

    /// Note that `captor` has not kept a city of `former`'s, for the peace
    /// between them to give the charge back.
    fn owe_capture_refund(&mut self, former: usize, captor: usize, amount: f64) {
        if !self.is_at_war(former, captor) {
            return;
        }
        if let Some((war, _, _)) = self.war_ledger(captor, former) {
            war.capture_refunds.push(CaptureRefund {
                former,
                captor,
                amount,
            });
        }
    }

    pub(super) fn do_keep_city(&mut self, pid: usize, cid: u32) -> Result<(), String> {
        let asked = |city: &City| city.owner == pid && city.asks_to_join;
        if self.cities.get(&cid).is_some_and(asked) {
            self.welcome_city(pid, cid);
            return Ok(());
        }
        let defeated = self.pending_city_capture(pid, cid)?;
        if self.players[pid].is_minor && self.city_can_be_razed_by(pid, &self.cities[&cid]) {
            return Err("city-states must raze captured cities when possible".into());
        }
        self.note_league_city_state_keep(pid, cid, defeated);
        let city = self.cities.get_mut(&cid).unwrap();
        city.captured_from = None;
        city.held_before = None;
        let grievances = self.capture_rewards(pid, defeated, cid, false);
        self.cities.get_mut(&cid).unwrap().occupation_grievance = Some(grievances);
        self.request_city_capture_emergency(pid, cid, defeated);
        let charges = self.last_city_grievances(defeated, pid, grievances, false);
        self.check_last_city(defeated);
        self.city_state_elimination_grievances(defeated, pid, false);
        self.civilization_elimination_grievances(defeated, pid, charges);
        self.check_domination();
        Ok(())
    }

    pub(super) fn do_raze_city(&mut self, pid: usize, cid: u32) -> Result<(), String> {
        let defeated = self.pending_city_capture(pid, cid)?;
        let city = self.cities[&cid].clone();
        if !self.city_can_be_razed_by(pid, &city) {
            return Err("that captured city cannot be razed".into());
        }
        let grievances = self.capture_rewards(pid, defeated, cid, true);
        self.record_war_moment(
            pid,
            defeated,
            "city_razed",
            Some(city.name.clone()),
            Some(city.pos),
        );

        for wonder in city.wonders.keys() {
            self.lose_wonder(*wonder);
        }
        // Every tile that names the city, and not the city's own list of
        // them: a seat's view keeps a rival city it remembers with its
        // centre alone on that list (`player_view::public_city`), while the
        // tiles it saw still name the city. A tile left naming a city the
        // board no longer holds ends the game at the next `cities[&id]`.
        for tile in self.map.tiles.values_mut() {
            if tile.owner_city == Some(cid) {
                tile.change_hands(None);
                // Its improvements go with the city. Roads, features and
                // resources stay.
                tile.improvement = None;
                tile.improvement_owner = None;
                tile.pillaged = false;
            }
        }
        for (_, position) in city.districts.iter() {
            if let Some(tile) = self.map.tiles.get_mut(position) {
                tile.district = None;
                tile.pillaged = false;
            }
        }
        self.give_up_foundations(&city.owned_tiles);
        for position in city.wonders.values() {
            if let Some(tile) = self.map.tiles.get_mut(position) {
                tile.wonder = None;
                tile.pillaged = false;
            }
        }
        self.city_by_pos.remove(&self.map.tiles, city.pos);
        self.cities.remove(&cid);
        self.players[city.owner]
            .empty_roster_places
            .push(city.roster_place);
        // The ship that took the city cannot stay where its harbour was.
        for uid in self.units_at(city.pos) {
            let ship = self
                .units
                .get(&uid)
                .is_some_and(|unit| self.rules.units[unit.kind].domain.as_deref() == Some("sea"));
            if ship && !self.unit_can_traverse(uid, city.pos) {
                self.displace_unit_from_closed_border(uid, None);
            }
        }
        // The card in the place a Wonder here gave its conqueror goes too.
        if !city.wonders.is_empty() {
            self.trim_policies_to_slots(pid);
        }
        let charges = self.last_city_grievances(defeated, pid, grievances, true);
        self.check_last_city(defeated);
        self.city_state_elimination_grievances(defeated, pid, true);
        self.civilization_elimination_grievances(defeated, pid, charges);
        self.check_domination();
        Ok(())
    }

    /// Liberation creates a matching negative grievance with every living
    /// major leader. The pairwise ledger is intentionally aggregate, so the
    /// goodwill subtracts from that leader's current balance without ever
    /// crossing zero into a fabricated grievance against the liberator.
    fn relieve_liberation_grievances(&mut self, liberator: usize, relief: f64) {
        let observers: Vec<usize> = self
            .players
            .iter()
            .filter(|observer| observer.alive && observer.is_major() && observer.id != liberator)
            .map(|observer| observer.id)
            .collect();
        for observer in observers {
            self.relieve_direct_grievances(observer, liberator, relief);
        }
    }

    /// Whether the capture screen offers `pid` to give `city` back to `owner`.
    fn can_liberate_to(&self, pid: usize, city: &City, owner: usize) -> bool {
        !self.players[pid].is_minor
            && owner != pid
            && city.captured_from != Some(owner)
            && self
                .players
                .get(owner)
                .is_some_and(|owner| !owner.is_barbarian)
            && !self.stays_out(owner)
    }

    /// Whom each Liberate button would give `city` to: its founder, and whoever
    /// held it before the war if that is somebody else.
    pub(super) fn liberation_offers(&self, pid: usize, city: &City) -> [Option<usize>; 2] {
        let founder = city.original_owner;
        let holder = city.held_before.filter(|holder| *holder != founder);
        [Some(founder), holder]
            .map(|owner| owner.filter(|owner| self.can_liberate_to(pid, city, *owner)))
    }

    pub(super) fn do_liberate_city(&mut self, pid: usize, cid: u32) -> Result<(), String> {
        self.pending_city_capture(pid, cid)?;
        let [founder, _] = self.liberation_offers(pid, &self.cities[&cid]);
        let founder = founder.ok_or("this city cannot be liberated")?;
        self.give_city_back(pid, cid, founder)
    }

    pub(super) fn do_restore_city(&mut self, pid: usize, cid: u32) -> Result<(), String> {
        self.pending_city_capture(pid, cid)?;
        let [_, holder] = self.liberation_offers(pid, &self.cities[&cid]);
        let holder = holder.ok_or("nobody else held this city before the war")?;
        self.give_city_back(pid, cid, holder)
    }

    fn give_city_back(
        &mut self,
        pid: usize,
        cid: u32,
        original_owner: usize,
    ) -> Result<(), String> {
        let defeated = self.pending_city_capture(pid, cid)?;
        let relief = if self.players[original_owner].is_minor {
            CITY_STATE_LIBERATION_RELIEF
        } else if self.players[defeated].is_free_city {
            0.0
        } else {
            LIBERATION_RELIEF
        };
        let emergency_ids: Vec<u32> = self
            .active_emergencies
            .iter_mut()
            .filter(|emergency| {
                emergency.is_a_war() && emergency.city == cid && emergency.target == defeated
            })
            .map(|emergency| {
                if emergency.members.contains(&pid) {
                    *emergency.contributions.entry(pid).or_insert(0) += 1;
                }
                emergency.id
            })
            .collect();
        let restored_to_game = !self.players[original_owner].alive;
        let had_palace = self.palace_before_handover(cid, original_owner);
        self.pass_to(cid, original_owner);
        let city = self.cities.get_mut(&cid).unwrap();
        city.freed_by = Some(pid);
        city.loyalty = 100.0;
        // Capture can grant a Steel-equipped conqueror a temporary
        // minimum outer defense even after the constructed Walls were
        // stripped. Liberation is a non-conquest ownership change, so
        // that defense must not follow the liberator to a founder who
        // may have no wall pool at all.
        city.wall_hp = 0;
        city.encampment_wall_hp = 0;
        for state in &mut city.defending_districts {
            state.wall_hp = 0;
        }
        self.palace_after_handover(cid, pid, had_palace);
        self.invalidate_routing_paths();
        // The liberator's own soldiers go too.
        self.turn_out_the_garrison(cid, &self.garrisoned_plots(cid));
        if !self.cities[&cid].wonders.is_empty() {
            self.trim_policies_to_slots(pid);
        }
        self.players[original_owner].alive = true;
        self.relieve_liberation_grievances(pid, relief);
        // Gathering Storm's `FAVOR_FOR_LIBERATE_CITY_STATE` and
        // `FAVOR_FOR_LIBERATE_PLAYER_CITY` are 100, and
        // `FAVOR_FOR_REVIVE_PLAYER` adds 200 the first time it brings that major
        // back into the game (`GetHasRevivedPlayer`, `RazeCity_Expansion2.lua:41`).
        let revives = restored_to_game && !self.players[original_owner].is_minor;
        let first_revival = revives && {
            let revived = format!("revived:{original_owner}");
            self.players[pid].counters.insert(revived, 1).is_none()
        };
        let favor = if first_revival { 100.0 + 200.0 } else { 100.0 };
        self.players[pid].diplomatic_favor += favor;
        self.players[pid]
            .counters
            .entry("cities_liberated".to_string())
            .and_modify(|count| *count += 1)
            .or_insert(1);
        self.add_historic_moment(pid, "MOMENT_CITY_TRANSFERRED_TO_ORIGINAL_OWNER");
        self.leader_freed_a_city(pid);
        if self.players[original_owner].is_minor {
            // Shipped `Eras_XP1.LiberatedEnvoys`, which is 2 in the Ancient
            // era rather than 3 and then climbs 3/3/6/6/9 through the rest.
            let liberation_envoys = ERA_NAMES
                .get(self.world_era)
                .and_then(|era| self.rules.eras.get(era))
                .map(|era| era.liberated_envoys as i64)
                .filter(|envoys| *envoys > 0)
                .unwrap_or(9);
            for other in (0..self.players.len()).filter(|&other| other != pid) {
                self.set_envoys(other, original_owner, 0);
            }
            self.set_envoys(pid, original_owner, liberation_envoys);
            for _ in 0..liberation_envoys {
                self.expand_borders(cid);
            }
        }
        self.check_last_city(defeated);
        self.check_domination();
        for emergency in emergency_ids {
            self.resolve_emergency(emergency, true);
        }
        Ok(())
    }
}

#[cfg(test)]
mod handover_tests;
#[cfg(test)]
mod liberation_tests;
#[cfg(test)]
mod lost_slot_tests;
