//! What meets an aircraft or a nuclear device on its way, and what a strike
//! from the air does when it gets there.
//!
//! One fighter on patrol and one gun with Anti-Air Strength over the target tile
//! or beside it fire at an aircraft. All blows of a mission are worked out before
//! any of them is dealt, so an aircraft that is shot down has struck all the same.
//! `docs/FIDELITY.md`, "An air strike always lands", has the logs and the
//! functions of the installed game this follows.

use super::*;

#[cfg(test)]
mod tests;

/// `COMBAT_AIR_SUPPORT_BONUS` and `COMBAT_ANTI_AIR_SUPPORT_BONUS`: for each other
/// fighter or gun of the same player beside the target, by the share of health it
/// has left.
const SUPPORT_BONUS: f64 = 5.0;

/// `COMBAT_MIN_HEALTH_PERCENT_TO_AIR_PILLAGE`, which also goes for a bomber or a
/// submarine with a nuclear device, before it leaves and after it was fired at.
const HEALTH_TO_DELIVER: i32 = 50;

/// `COMBAT_MIN_CIVILIAN_DAMAGE_PERCENT`, a blow against something without any
/// Strength.
const BLOW_AGAINST_THE_UNARMED: i32 = 65;

/// The six headings from a tile in the order the game walks them: north-east,
/// east, south-east, south-west, west, north-west.
const HEADINGS: [usize; 6] = [1, 0, 5, 4, 3, 2];

/// Who fires at a mission, and what the shots will do.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(in crate::game) struct Interception {
    pub fighter: Option<u32>,
    pub gun: Option<u32>,
    pub from_fighter: i32,
    pub from_gun: i32,
    /// What the aircraft does to the fighter meanwhile.
    pub to_fighter: i32,
}

impl Interception {
    fn damage(&self) -> i32 {
        self.from_fighter + self.from_gun
    }
}

/// What an aircraft strikes with. It pays for its wounds twice: for those it
/// took off with, and for those it has once anti-air guns and fighters have
/// fired at it, which are the same wounds again when nobody did
/// (`docs/FIDELITY.md`, "A wounded aircraft pays for its wounds twice"). `hp`
/// falls below zero for an aircraft that will not come back.
pub(in crate::game) fn air_strike_strength(base: f64, took_off_with: i32, hp: i32) -> f64 {
    base - wounds_cost(100 - took_off_with) - wounds_cost(100 - hp)
}

impl Game {
    /// The one of several units on a tile that a blow falls on: the highest Combat
    /// Strength, as a Corps or an Army or afloat, before wounds, ground and
    /// promotions. The first of equals.
    pub(super) fn who_is_struck(&self, units: impl IntoIterator<Item = u32>) -> Option<u32> {
        let mut best: Option<(f64, u32)> = None;
        for uid in units {
            let strength = self.strength_as_built(&self.units[&uid]);
            if best.is_none_or(|(most, _)| strength > most) {
                best = Some((strength, uid));
            }
        }
        best.map(|(_, uid)| uid)
    }

    /// The Combat Strength `unit` has of itself: its kind's, or its era's afloat,
    /// and what a Corps or an Army adds.
    pub(super) fn strength_as_built(&self, unit: &Unit) -> f64 {
        let base = if self.is_embarked(unit) {
            self.embarked_strength_of(unit.owner)
        } else {
            self.rules.units[unit.kind].strength
        };
        base + self.unit_formation_bonus(unit)
    }

    /// Whether `unit` has a Combat, Ranged or Bombard Strength.
    pub(super) fn can_fight(&self, unit: &Unit) -> bool {
        let spec = &self.rules.units[unit.kind];
        spec.strength > 0.0 || spec.ranged_strength > 0.0 || spec.bombard_strength > 0.0
    }

    fn is_patrolling_fighter(&self, unit: &Unit) -> bool {
        unit.air_patrol
            && unit.air_patrol_pos.is_some()
            && self.rules.units[unit.kind].promotion_class == "air_fighter"
    }

    /// Every fighter on patrol within a tile of `target`, with its distance.
    fn patrols_near(&self, target: Pos) -> Vec<(i32, u32)> {
        if self.air_patrols().is_empty() {
            return Vec::new();
        }
        self.units
            .iter()
            .filter(|(_, unit)| self.is_patrolling_fighter(unit))
            .filter_map(|(uid, unit)| {
                let distance = self.wdist(unit.air_patrol_pos?, target);
                (distance <= 1).then_some((distance, *uid))
            })
            .collect()
    }

    fn has_a_gun(&self, unit: &Unit) -> bool {
        let spec = &self.rules.units[unit.kind];
        spec.domain.as_deref() != Some("air")
            && spec.anti_air_strength > 0.0
            && !self.is_embarked(unit)
    }

    fn support_of(&self, unit: &Unit) -> f64 {
        SUPPORT_BONUS * f64::from(unit.hp.clamp(0, 100)) / 100.0
    }

    /// What `fighter` has from others of its player on patrol beside `target`.
    fn patrols_beside(&self, fighter: &Unit, target: Pos) -> f64 {
        self.patrols_near(target)
            .into_iter()
            .filter(|(distance, uid)| *distance == 1 && *uid != fighter.id)
            .map(|(_, uid)| &self.units[&uid])
            .filter(|other| other.owner == fighter.owner)
            .map(|other| self.support_of(other))
            .sum()
    }

    /// What `gun` has from others of its player beside `target`.
    fn guns_beside(&self, gun: &Unit, target: Pos) -> f64 {
        self.nbrs(target)
            .into_iter()
            .flat_map(|tile| self.unit_ids_at(tile).iter().copied())
            .filter(|uid| *uid != gun.id)
            .map(|uid| &self.units[&uid])
            .filter(|other| other.owner == gun.owner && self.has_a_gun(other))
            .map(|other| self.support_of(other))
            .sum()
    }

    /// Air Defense Initiative: 25 for whoever defends a tile of the Governor's city
    /// against aircraft, wherever they stand themselves.
    fn governor_air_defense(&self, owner: usize, target: Pos) -> f64 {
        self.map
            .get(target)
            .and_then(|tile| tile.owner_city)
            .filter(|cid| self.cities.get(cid).is_some_and(|city| city.owner == owner))
            .map_or(0.0, |cid| {
                self.governor_effect(owner, cid, crate::name!("air_defense"))
            })
    }

    /// Anti-Air Strength against an aircraft over `target`, before wounds: what
    /// `gun` has by itself, the guns beside the target and Victor.
    pub(super) fn anti_air_defense(&self, gun: &Unit, target: Pos) -> f64 {
        self.unit_anti_air_strength(gun)
            + self.guns_beside(gun, target)
            + self.governor_air_defense(gun.owner, target)
    }

    /// What `gun` has against this `aircraft` in particular.
    fn anti_air_matchup(&self, gun: &Unit, aircraft: &Unit) -> f64 {
        self.vs_bonus(gun, aircraft.owner)
            + self.promotion_effect(gun, crate::name!("defend_air"))
            + if self.rules.units[gun.kind].class == "military" {
                self.matchup_bonus(gun.id, aircraft, false)
            } else {
                0.0
            }
    }

    /// What `one` aircraft fights `other` with over `target`, before wounds. No
    /// promotion for this asks who struck, so it does for both blows.
    pub(super) fn dogfight_strength(
        &self,
        one: &Unit,
        other: &Unit,
        target: Pos,
        striking: bool,
    ) -> f64 {
        let escort = if self.rules.units[other.kind].promotion_class == "air_fighter" {
            self.promotion_effect(one, crate::name!("defend_air_fighter"))
        } else {
            0.0
        };
        self.unit_unembarked_strength(one)
            + self.ground_strength(one, target)
            + self.air_matchup_bonus(one, other)
            + self.matchup_bonus(one.id, other, striking)
            + self.vs_bonus(one, other.owner)
            + escort
    }

    /// What `aircraft` or a submarine with a device has against `gun`.
    fn strength_under_fire(&self, aircraft: &Unit, gun: &Unit, target: Pos) -> f64 {
        let evasion = if self.rules.units[gun.kind].promotion_class == "giant_death_robot" {
            0.0
        } else {
            self.promotion_effect(aircraft, crate::name!("defend_anti_air"))
        };
        self.unit_unembarked_strength(aircraft)
            + self.ground_strength(aircraft, target)
            + self.matchup_bonus(aircraft.id, gun, true)
            + self.vs_bonus(aircraft, gun.owner)
            + evasion
    }

    /// The fighter and the gun that fire at `attacker` over `target`: the
    /// strongest of each with its wounds, before what others beside the target
    /// add. The first in the game's order of tiles among equals, and never
    /// `struck`, the unit the strike is for.
    pub(super) fn air_defenders(
        &self,
        attacker: &Unit,
        target: Pos,
        struck: Option<u32>,
    ) -> (Option<u32>, Option<u32>) {
        let flies = self.rules.units[attacker.kind].domain.as_deref() == Some("air");
        let patrols = if flies {
            self.patrols_near(target)
        } else {
            Vec::new()
        };
        let hostile = |unit: &Unit| {
            unit.owner != attacker.owner
                && Some(unit.id) != struck
                && self.is_at_war(attacker.owner, unit.owner)
        };
        let mut fighter: Option<(f64, u32)> = None;
        let mut gun: Option<(f64, u32)> = None;
        let beside = HEADINGS
            .into_iter()
            .filter_map(|heading| self.map.step(target, heading));
        for tile in std::iter::once(target).chain(beside) {
            for (_, uid) in &patrols {
                let unit = &self.units[uid];
                if unit.air_patrol_pos != Some(tile) || !hostile(unit) {
                    continue;
                }
                let strength = strength_in_a_blow(
                    self.dogfight_strength(unit, attacker, target, false),
                    unit.hp,
                );
                if fighter.is_none_or(|(most, _)| strength > most) {
                    fighter = Some((strength, *uid));
                }
            }
            for uid in self.unit_ids_at(tile).iter() {
                let unit = &self.units[uid];
                if !self.has_a_gun(unit) || !hostile(unit) {
                    continue;
                }
                let strength = strength_in_a_blow(
                    self.unit_anti_air_strength(unit) + self.anti_air_matchup(unit, attacker),
                    unit.hp,
                );
                if gun.is_none_or(|(most, _)| strength > most) {
                    gun = Some((strength, *uid));
                }
            }
        }
        (fighter.map(|(_, uid)| uid), gun.map(|(_, uid)| uid))
    }

    /// The stronger of the fighter and the gun that would meet `attacker`.
    #[cfg(test)]
    pub(super) fn air_interception_strength(&self, attacker: &Unit, target: Pos) -> f64 {
        let (fighter, gun) = self.air_defenders(attacker, target, None);
        let fighter = fighter.map_or(0.0, |uid| {
            let unit = &self.units[&uid];
            self.dogfight_strength(unit, attacker, target, false)
                + self.patrols_beside(unit, target)
        });
        let gun = gun.map_or(0.0, |uid| {
            let unit = &self.units[&uid];
            self.anti_air_defense(unit, target) + self.anti_air_matchup(unit, attacker)
        });
        fighter.max(gun)
    }

    /// Roll what a fighter and a gun do to `attacker` on its way to `target`, and
    /// what it does to the fighter. Nothing is dealt yet.
    pub(in crate::game) fn meet_air_defense(
        &mut self,
        uid: u32,
        target: Pos,
        struck: Option<u32>,
    ) -> Interception {
        let attacker = self.units[&uid].clone();
        let flies = self.rules.units[attacker.kind].domain.as_deref() == Some("air");
        let (fighter, gun) = self.air_defenders(&attacker, target, struck);
        let mut met = Interception {
            fighter,
            gun,
            ..Interception::default()
        };
        if let Some(fighter) = fighter.map(|uid| self.units[&uid].clone()) {
            self.record_war_unit_participation(&attacker, fighter.owner);
            self.record_war_unit_participation(&fighter, attacker.owner);
            let ours = strength_in_a_blow(
                self.dogfight_strength(&attacker, &fighter, target, true),
                attacker.hp,
            );
            let theirs = strength_in_a_blow(
                self.dogfight_strength(&fighter, &attacker, target, false)
                    + self.patrols_beside(&fighter, target),
                fighter.hp,
            );
            met.from_fighter = damage(theirs, ours, &self.rules.parameters, &mut self.rng);
            met.to_fighter = damage(ours, theirs, &self.rules.parameters, &mut self.rng);
        }
        if let Some(gun) = gun.map(|uid| self.units[&uid].clone()) {
            self.record_war_unit_participation(&attacker, gun.owner);
            self.record_war_unit_participation(&gun, attacker.owner);
            let ours = strength_in_a_blow(
                self.strength_under_fire(&attacker, &gun, target),
                attacker.hp,
            );
            // Other guns and Victor help against aircraft alone.
            let strength = if flies {
                self.anti_air_defense(&gun, target)
            } else {
                self.unit_anti_air_strength(&gun)
            };
            let theirs =
                strength_in_a_blow(strength + self.anti_air_matchup(&gun, &attacker), gun.hp);
            met.from_gun = damage(theirs, ours, &self.rules.parameters, &mut self.rng);
        }
        met
    }

    /// Deal what [`Self::meet_air_defense`] rolled, and `own_fire`, which `struck`
    /// gave the aircraft over the target. True if the aircraft is still there.
    fn settle_interception(
        &mut self,
        uid: u32,
        met: &Interception,
        struck: Option<&Unit>,
        own_fire: i32,
    ) -> bool {
        let took_off_with = self.units[&uid].hp;
        let attacker = self.units[&uid].clone();
        for (source, blow) in [
            (met.fighter, met.from_fighter),
            (met.gun, met.from_gun),
            (struck.map(|unit| unit.id), own_fire),
        ] {
            if let Some(source) = source.filter(|_| blow > 0) {
                self.apply_unit_damage(source, uid, blow);
            }
        }
        // Whoever would have done it alone, in the order they fired.
        let killer = if met.fighter.is_some() && met.from_fighter >= took_off_with {
            met.fighter
        } else if met.gun.is_some() && met.damage() >= took_off_with {
            met.gun
        } else {
            struck.map(|unit| unit.id)
        }
        .and_then(|killer| self.units.get(&killer).cloned());
        if let Some(fighter) = met.fighter {
            self.apply_unit_damage(uid, fighter, met.to_fighter);
            let interceptor = self.units[&fighter].clone();
            if interceptor.hp > 0 {
                self.units.get_mut(&fighter).unwrap().acted = true;
                self.award_unit_combat_xp(fighter, &attacker, false, false, false);
            } else {
                self.note_underdog_kill(attacker.owner, &attacker, &interceptor);
                self.record_kill(attacker.owner, Some(&attacker.kind), &interceptor);
                self.remove_unit(fighter);
                self.on_unit_lost(interceptor.owner);
            }
        }
        if self.units[&uid].hp > 0 {
            return true;
        }
        if let Some(killer) = killer {
            self.note_underdog_kill(killer.owner, &killer, &attacker);
            self.record_kill(killer.owner, Some(&killer.kind), &attacker);
        }
        self.remove_unit(uid);
        self.on_unit_lost(attacker.owner);
        false
    }

    /// The mission is over: the attack is spent and the aircraft off patrol.
    fn end_sortie(&mut self, uid: u32) {
        if !self.units.contains_key(&uid) {
            return;
        }
        self.consume_unit_attack(uid);
        let aircraft = self.units.get_mut(&uid).unwrap();
        aircraft.air_patrol = false;
        aircraft.air_patrol_pos = None;
    }

    /// The unit an aircraft over `target` strikes: a soldier, or for a fighter an
    /// enemy patrol too, and only then a support unit alone on the tile.
    fn unit_struck_from_the_air(&self, pid: usize, aircraft: &Unit, target: Pos) -> Option<u32> {
        let hostile = |unit: &Unit| unit.owner != pid && self.is_at_war(pid, unit.owner);
        let standing = self.unit_ids_at(target).iter().copied().filter(|uid| {
            let unit = &self.units[uid];
            let spec = &self.rules.units[unit.kind];
            hostile(unit)
                && spec.class == "military"
                && spec.domain.as_deref() != Some("air")
                && self.unit_currently_visible_to(*uid, pid)
        });
        let patrols = if self.strikes_patrols(aircraft) {
            self.patrols_near(target)
        } else {
            Vec::new()
        };
        let overhead = patrols
            .into_iter()
            .filter(|(distance, uid)| *distance == 0 && hostile(&self.units[uid]))
            .map(|(_, uid)| uid);
        self.who_is_struck(standing.chain(overhead)).or_else(|| {
            self.unit_ids_at(target).iter().copied().find(|uid| {
                let unit = &self.units[uid];
                hostile(unit)
                    && self.rules.units[unit.kind].class == "support"
                    && self.unit_currently_visible_to(*uid, pid)
            })
        })
    }

    /// Only an aircraft with at least as much Ranged as Bombard Strength may strike
    /// a patrol, so no bomber.
    pub(super) fn strikes_patrols(&self, aircraft: &Unit) -> bool {
        let spec = &self.rules.units[aircraft.kind];
        spec.ranged_strength >= spec.bombard_strength
    }

    pub(in crate::game) fn do_air_strike(
        &mut self,
        pid: usize,
        uid: u32,
        target: Pos,
    ) -> Result<(), String> {
        let attacker = self.own_unit(pid, uid)?;
        let spec = self.rules.units[attacker.kind].clone();
        if spec.domain.as_deref() != Some("air")
            || attacker.moves_left <= 0.0
            || attacker.attacks_left <= 0
            || self.strike_blocked(uid, target)
            || self.wdist(self.air_operation_origin(uid), target) > self.unit_attack_range(uid)
            || !self.enemy_air_strike_target_at(pid, uid, target)
        {
            return Err("invalid air strike".into());
        }
        let visible = self.player_vision_frame(pid);
        let viewers = self.visibility_viewers(pid);
        if !self.combat_target_visible_at(pid, target, visible.as_ref(), &viewers) {
            return Err("invalid air strike".into());
        }
        let city = self.city_at(target);
        let district = city.or_else(|| self.defending_district_at(target));
        if let Some(cid) = district {
            let owner = self.cities[&cid].owner;
            if owner == pid || !self.is_at_war(pid, owner) {
                self.end_sortie(uid);
                return Ok(());
            }
            let met = self.meet_air_defense(uid, target, None);
            let aircraft = &self.units[&uid];
            let strength = self.unit_ranged_attack_strength(aircraft)
                + self.vs_bonus(aircraft, owner)
                + self.matchup_bonus_against_player(pid, owner)
                + self.ground_strength(aircraft, target)
                - if spec.ranged_strength > 0.0 {
                    17.0
                } else {
                    0.0
                };
            let attack = air_strike_strength(strength, attacker.hp, attacker.hp - met.damage());
            let effectiveness = if spec.siege { 1.0 } else { 0.5 };
            self.record_war_unit_participation(&attacker, owner);
            self.leave_a_battle(target, pid, owner, false);
            if city.is_some() {
                self.record_war_city_garrison_participation(cid, pid);
                self.record_emergency_attack_on_city(pid, owner);
                let dealt = damage_to_city(
                    attack,
                    self.city_strength(cid),
                    &self.rules.parameters,
                    &mut self.rng,
                );
                self.city_take_damage(pid, cid, dealt, effectiveness, false);
                if self.cities[&cid].hp <= 0 {
                    self.cities.get_mut(&cid).unwrap().hp = 1;
                }
            } else {
                let dealt = damage(
                    attack,
                    self.defending_district_strength(cid, target),
                    &self.rules.parameters,
                    &mut self.rng,
                );
                self.defending_district_take_damage(cid, target, dealt, effectiveness, false);
                if self.defending_district_state(cid, target).unwrap().hp <= 0 {
                    self.set_defending_district_hp(cid, target, 1);
                }
            }
            if self.settle_interception(uid, &met, None, 0) {
                self.award_shot_at_district_xp(uid, owner, target, 3.0);
            }
        } else if let Some(struck) = self.unit_struck_from_the_air(pid, &attacker, target) {
            self.strike_unit_from_the_air(pid, uid, struck, target);
        }
        self.end_sortie(uid);
        Ok(())
    }

    /// The blow of `uid` at the unit `struck`, with everything that is fired at it.
    pub(super) fn strike_unit_from_the_air(
        &mut self,
        pid: usize,
        uid: u32,
        struck: u32,
        target: Pos,
    ) {
        let attacker = self.units[&uid].clone();
        let defender = self.units[&struck].clone();
        let met = self.meet_air_defense(uid, target, Some(struck));
        self.record_war_unit_participation(&attacker, defender.owner);
        self.record_war_unit_participation(&defender, attacker.owner);
        let patrol = self.rules.units[defender.kind].domain.as_deref() == Some("air");
        let fires_back = patrol || self.has_a_gun(&defender);
        let armed = fires_back || self.rules.units[defender.kind].strength > 0.0;
        let (dealt, own_fire) = if armed {
            let mut flown = attacker.clone();
            flown.hp -= met.damage();
            let (attack, defense) = if patrol {
                (
                    air_strike_strength(
                        self.dogfight_strength(&attacker, &defender, target, true),
                        attacker.hp,
                        flown.hp,
                    ),
                    strength_in_a_blow(
                        self.dogfight_strength(&defender, &attacker, target, false)
                            + self.patrols_beside(&defender, target),
                        defender.hp,
                    ),
                )
            } else {
                self.air_strike_strengths(&flown, &defender, target, attacker.hp)
            };
            let dealt = damage(attack, defense, &self.rules.parameters, &mut self.rng);
            let own_fire = if fires_back {
                damage(defense, attack, &self.rules.parameters, &mut self.rng)
            } else {
                0
            };
            (dealt, own_fire)
        } else {
            (BLOW_AGAINST_THE_UNARMED, 0)
        };
        self.apply_unit_damage(uid, struck, dealt);
        let killed = self.units[&struck].hp <= 0;
        self.record_emergency_combat(pid, defender.owner, killed);
        let back = self.settle_interception(uid, &met, Some(&defender), own_fire);
        self.leave_a_battle(target, pid, defender.owner, killed || !back);
        if back {
            self.award_unit_combat_xp(uid, &defender, true, true, killed);
        }
        if !killed {
            self.award_unit_combat_xp(struck, &attacker, true, false, false);
            return;
        }
        self.note_underdog_kill(pid, &attacker, &defender);
        self.note_great_person_assisted_kill(pid, &attacker);
        self.record_kill(pid, Some(&attacker.kind), &defender);
        self.note_barbarian_kill(uid);
        if self.rules.units[defender.kind].class == "military" {
            self.kill_rewards(&attacker, &defender);
            if self.has_ability(pid, "killer_of_cyrus") {
                if let Some(aircraft) = self.units.get_mut(&uid) {
                    aircraft.hp = (aircraft.hp + 30).min(100);
                }
            }
        }
        self.remove_unit(struck);
        self.on_unit_lost(defender.owner);
    }

    /// An aircraft picks the support unit out of a stack.
    pub(super) fn do_priority_air_strike(
        &mut self,
        pid: usize,
        uid: u32,
        struck: u32,
        target: Pos,
    ) {
        self.strike_unit_from_the_air(pid, uid, struck, target);
        self.end_sortie(uid);
    }

    /// Whether `unit` with this much health may pillage from the air, or launch.
    pub(super) fn healthy_enough_to_deliver(&self, unit: &Unit, hp: i32) -> bool {
        hp >= HEALTH_TO_DELIVER
            || (hp >= 1
                && self.promotion_effect(unit, crate::name!("air_pillage_at_low_health")) > 0.0)
    }

    pub(in crate::game) fn do_air_pillage(
        &mut self,
        pid: usize,
        uid: u32,
        target: Pos,
    ) -> Result<(), String> {
        let bomber = self.own_unit(pid, uid)?;
        let spec = &self.rules.units[bomber.kind];
        if spec.domain.as_deref() != Some("air")
            || spec.promotion_class != "air_bomber"
            || bomber.moves_left <= 0.0
            || bomber.attacks_left <= 0
            || self.strike_blocked(uid, target)
            || !self.healthy_enough_to_deliver(&bomber, bomber.hp)
            || self.wdist(self.air_operation_origin(uid), target) > self.unit_attack_range(uid)
            || !self.player_can_see(pid, target)
            || !self.air_pillageable_at(pid, target)
        {
            return Err("invalid air pillage".into());
        }

        let met = self.meet_air_defense(uid, target, None);
        let gets_through = self.healthy_enough_to_deliver(&bomber, bomber.hp - met.damage());
        if !self.settle_interception(uid, &met, None, 0) {
            return Ok(());
        }
        if gets_through {
            // This applies exactly one normal pillage layer, including scattering
            // aircraft from a disabled Aerodrome, but Air Pillage awards no loot.
            self.pillage_tile(pid, uid, target, false, false)?;
        }
        self.end_sortie(uid);
        Ok(())
    }

    /// Whether a device launched by `carrier`, or from the silo at `from`, gets to
    /// `target`. A bomber is met as on any mission. A submarine's missile is fired
    /// at by the gun, as if the submarine were struck, which it is not. A silo's is
    /// fired at with what its city strikes with, and nothing without Walls. The
    /// carrier's own attack is spent here either way.
    pub(super) fn device_gets_through(
        &mut self,
        pid: usize,
        carrier: Option<u32>,
        from: Pos,
        target: Pos,
    ) -> bool {
        let Some(uid) = carrier else {
            return self.silo_missile_gets_through(pid, from, target);
        };
        let launcher = self.units[&uid].clone();
        let flies = self.rules.units[launcher.kind].domain.as_deref() == Some("air");
        let met = self.meet_air_defense(uid, target, None);
        let gets_through = self.healthy_enough_to_deliver(&launcher, launcher.hp - met.damage());
        if flies {
            self.settle_interception(uid, &met, None, 0);
        }
        self.end_sortie(uid);
        gets_through
    }

    /// Say that a device was shot down on its way.
    pub(super) fn announce_lost_device(
        &mut self,
        pid: usize,
        target: Pos,
        thermonuclear: bool,
        aimed_at: &BTreeSet<usize>,
    ) {
        let weapon = if thermonuclear {
            "thermonuclear device"
        } else {
            "nuclear device"
        };
        let ours = format!("lost a {weapon}: it was shot down before it reached its target");
        self.note_important(pid, "Nuclear", ours, Some(target));
        let theirs = format!(
            "{} launched a {weapon}: we shot it down",
            self.civ_name(pid)
        );
        for owner in aimed_at {
            self.note_important(*owner, "Nuclear", theirs.clone(), Some(target));
        }
    }

    fn silo_missile_gets_through(&mut self, pid: usize, from: Pos, target: Pos) -> bool {
        let around = std::iter::once(target).chain(
            HEADINGS
                .into_iter()
                .filter_map(|heading| self.map.step(target, heading)),
        );
        let mut gun: Option<&Unit> = None;
        for uid in around.flat_map(|tile| self.unit_ids_at(tile).iter().copied()) {
            let unit = &self.units[&uid];
            let printed = |unit: &Unit| self.rules.units[unit.kind].anti_air_strength;
            if unit.owner != pid
                && self.is_at_war(pid, unit.owner)
                && self.has_a_gun(unit)
                && gun.is_none_or(|best| printed(unit) > printed(best))
            {
                gun = Some(unit);
            }
        }
        let Some(gun) = gun else {
            return true;
        };
        let theirs = strength_in_a_blow(self.unit_anti_air_strength(gun), gun.hp);
        let ours = self
            .map
            .get(from)
            .and_then(|tile| tile.owner_city)
            .and_then(|cid| self.cities.get(&cid))
            .filter(|city| city.wall_hp > 0)
            .map(|city| self.city_ranged_strength(city.id));
        let blow = match ours {
            Some(ours) => damage(theirs, ours, &self.rules.parameters, &mut self.rng),
            None => BLOW_AGAINST_THE_UNARMED,
        };
        100 - blow >= HEALTH_TO_DELIVER
    }
}
