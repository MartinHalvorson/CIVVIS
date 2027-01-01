//! Combat actions: attacking, ranged and air strikes, WMDs, city strikes,
//! and pillaging.
//!
//! `do_attack` and `do_ranged` with the exchange strengths they resolve
//! (melee and ranged), the matchup, flanking and support bonuses, the GDR
//! and siege-support effects, capture odds, and kill rewards. The
//! Encampment's melee, ranged and strike actions. Air rebase, strike,
//! pillage and patrol, with interceptions. WMD strikes, their launch
//! platforms and the nuclear announcement. `do_city_strike`, `do_pillage`,
//! and entering a tile after a win.
//!
//! Moved verbatim out of the `impl Game` block in `game/actions.rs`
//! (2026-11-05). Methods the rest of the action layer calls are
//! `pub(super)`; methods the rest of `game` calls keep that reach as
//! `pub(in crate::game)`; public ones stay public. The code is otherwise
//! unchanged.

use super::*;
use crate::game::air_combat::air_strike_strength;
use crate::game::combat_ledger::EdgeBlow;
use crate::game::strength_reach::Reach;
use crate::shared_sort::SharedSort;

/// `ERA_INFORMATION`, counted from the Ancient Era.
const INFORMATION_ERA: usize = 7;

/// `CLASS_ANTI_AIR`. The Giant Death Robot shoots at aircraft too, but its one
/// tag is its own.
fn is_anti_air(spec: &crate::rules::UnitSpec) -> bool {
    spec.anti_air_strength > 0.0 && spec.promotion_class != "giant_death_robot"
}

impl Game {
    /// The two strengths `do_attack` resolves a melee blow with, `(attacker,
    /// defender)`, each already through [`strength_in_a_blow`]. `None` when
    /// either unit is gone.
    ///
    /// ★★★★ THIS IS THE ENGINE'S OWN ARITHMETIC, EXPOSED — NOT A COPY OF IT.
    /// `do_attack` calls it, so a controller that prices a melee exchange
    /// *before* it happens cannot drift from the exchange the engine will
    /// actually resolve. That matters here more than for an attack scan,
    /// because the terms this function carries and a strength-only estimate
    /// does not — matchup, flanking, the amphibious and river penalties,
    /// terrain, adjacent support, and fortification — are exactly the ones
    /// that decide whether standing still beats swinging. See
    /// `ranged_order_is_legal` for the same argument about the predicates.
    ///
    /// Feed both halves to [`expected_damage`] to get the two blows of one
    /// melee round at the engine's unrandomized centre: the defender takes
    /// `expected_damage(att, def)` and the attacker takes
    /// `expected_damage(def, att)`.
    ///
    /// `pub`, not `pub(crate)`: this is the engine's own arithmetic, exposed
    /// for planners and for the divergence instrument
    /// (`live_divergence::combat_pairs`) so that nothing outside the crate
    /// re-derives a melee exchange from two bare strengths.
    /// `ADJUST_UNIT_IGNORE_RIVERS`: waives the +5 river-crossing defence bonus
    /// granted to a melee defender across a river edge (Amphibious promotion or
    /// any runtime `ignore_rivers` modifier).
    #[inline]
    fn unit_ignores_river_combat_penalty(&self, unit: &Unit) -> bool {
        self.promotion_effect(unit, crate::name!("amphibious")) > 0.0
            || self.promotion_effect(unit, crate::name!("ignore_rivers")) > 0.0
            || self.unit_ignores_rivers_from_modifiers(unit)
    }

    pub fn melee_exchange_strengths(&self, uid: u32, did: u32) -> Option<(f64, f64)> {
        let attacker = self.units.get(&uid)?;
        let defender = self.units.get(&did)?;
        let target = defender.pos;
        let unamphibious = self.promotion_effect(attacker, crate::name!("amphibious")) == 0.0;
        let ignores_river = self.unit_ignores_river_combat_penalty(attacker);
        let mut att_base = self.unit_unembarked_strength(attacker)
            + self.matchup_bonus(uid, defender, true)
            + self.flanking_bonus(uid, target)
            + self.ground_strength(attacker, target)
            + self.vs_bonus(attacker, defender.owner);
        if self.is_embarked(attacker) && unamphibious {
            // All 230 recorded landings with an amphibious penalty had
            // salt water beside the target, including eight from a lake.
            // Inland, the turn 90 Pike and Shot Corps kept its +10 vs
            // cavalry on top of the era's 50 and its +10 formation.
            // Swap only the base so the usual attack modifiers still apply.
            let inland_landing = self
                .map
                .get(attacker.pos)
                .is_some_and(|tile| tile.terrain == crate::name!("lake"))
                && self
                    .map
                    .get(target)
                    .is_some_and(|tile| !self.rules.is_water(tile))
                && !self.plot_borders(target, |tile| self.makes_a_coast(tile));
            if inland_landing {
                att_base += self.embarked_strength_of(attacker.owner)
                    - self.rules.units[attacker.kind].strength.max(1.0);
            } else {
                att_base -= 10.0;
            }
        }
        let mut def_base = self.unit_strength(defender, true)
            + self.matchup_bonus(did, attacker, false)
            + self.tile_defense_bonus(target)
            + self.support_bonus(defender)
            + self.ability_struck_in_melee(defender)
            + self.vs_bonus(defender, attacker.owner);
        if self.crosses_river(attacker.pos, target) && !ignores_river {
            def_base += 5.0;
        }
        Some((
            strength_in_a_blow(att_base, attacker.hp),
            strength_in_a_blow(def_base, defender.hp),
        ))
    }

    /// BBG's Crouching Tiger fires harder at an adjacent unit. The distance
    /// belongs to this shot, so a new firing position needs a fresh reading.
    #[inline]
    pub(crate) fn adjacent_unit_shot_bonus(&self, shooter: &Unit) -> f64 {
        if self.base_ruleset.uses_bbg() && shooter.kind == crate::name!("crouching_tiger") {
            self.unit_effect(shooter, "adjacent_unit_shot")
        } else {
            0.0
        }
    }

    /// The two strengths `do_ranged` resolves a shot with, `(shooter,
    /// defender)`, each already through [`strength_in_a_blow`]. `target` is
    /// the tile fired at, which is the defender's own tile except for an air
    /// unit answered on patrol. `None` when either unit is gone.
    ///
    /// The companion of [`melee_exchange_strengths`], and the asymmetry
    /// between them is the whole point: a shot returns *nothing*. There is no
    /// second blow in `do_ranged` for a controller to price, which is why
    /// standing under one is a straight loss and standing under a melee
    /// attack need not be.
    ///
    /// `pub` for the same reason as [`melee_exchange_strengths`]: the
    /// engine's own arithmetic, exposed for planners and the divergence
    /// instrument rather than copied by them.
    pub fn ranged_strike_strengths(&self, uid: u32, did: u32, target: Pos) -> Option<(f64, f64)> {
        let shooter = self.units.get(&uid)?;
        let defender = self.units.get(&did)?;
        let spec = &self.rules.units[shooter.kind];
        if spec.domain.as_deref() == Some("air") {
            return Some(self.air_strike_strengths(shooter, defender, target, shooter.hp));
        }
        let defender_spec = &self.rules.units[defender.kind];
        let defender_is_sea = defender_spec.domain.as_deref() == Some("sea");
        let adjacent = self.adjacent_unit_shot_bonus(shooter);
        let mut att_base = self.unit_ranged_attack_strength(shooter)
            + if adjacent != 0.0 && self.wdist(shooter.pos, target) == 1 {
                adjacent
            } else {
                0.0
            }
            + self.matchup_bonus(uid, defender, true)
            + if shooter.promotions.is_empty() {
                0.0
            } else if defender_is_sea {
                self.promotion_effect(shooter, crate::name!("ranged_vs_units"))
                    + self.promotion_effect(shooter, crate::name!("ranged_vs_naval"))
                    + self.promotion_effect(shooter, crate::name!("siege_vs_naval"))
            } else {
                self.promotion_effect(shooter, crate::name!("ranged_vs_land"))
                    + self.promotion_effect(shooter, crate::name!("ranged_vs_units"))
                    + self.promotion_effect(shooter, crate::name!("siege_vs_land"))
            }
            + self.ground_strength(shooter, target)
            + self.vs_bonus(shooter, defender.owner);
        if (spec.bombard_strength > 0.0 && !defender_is_sea)
            || (spec.ranged_strength > 0.0
                && spec.domain.as_deref() != Some("sea")
                && defender_is_sea)
        {
            att_base -= 17.0;
        }
        Some((
            strength_in_a_blow(att_base, shooter.hp),
            self.ranged_defender_strength(defender, target, shooter),
        ))
    }

    /// [`Game::ranged_strike_strengths`] for an aircraft over a unit. Both have
    /// all they bring to any other fight; what differs is here.
    ///
    /// A unit with Anti-Air Strength defends with that, and has nothing from
    /// its ground or its works (0 of 253 logged strikes). Promotions against
    /// `COMBAT_RANGED` (Tortoise, Barding, Reinforced Hull) are not for this.
    /// `took_off_with` is the aircraft's hit points before anyone fired at it.
    pub(in crate::game) fn air_strike_strengths(
        &self,
        aircraft: &Unit,
        defender: &Unit,
        target: Pos,
        took_off_with: i32,
    ) -> (f64, f64) {
        let attack = self.air_strike_unit_strength(aircraft, defender)
            + self.matchup_bonus(aircraft.id, defender, true)
            + self.ground_strength(aircraft, target)
            + self.vs_bonus(aircraft, defender.owner);
        let attack = air_strike_strength(attack, took_off_with, aircraft.hp);
        let spec = &self.rules.units[defender.kind];
        let own = if spec.anti_air_strength > 0.0 {
            self.anti_air_defense(defender, target)
        } else {
            self.unit_strength(defender, true) + self.tile_defense_bonus(target)
        };
        let defense = own
            + self.matchup_bonus(defender.id, aircraft, false)
            + self.vs_bonus(defender, aircraft.owner)
            + self.promotion_effect(defender, crate::name!("defend_air"));
        (attack, strength_in_a_blow(defense, defender.hp))
    }

    /// What `shooter` fires with, from `base`, as wounded as it is now.
    pub(crate) fn shot_strength(&self, shooter: &Unit, base: f64) -> f64 {
        if self.rules.units[shooter.kind].domain.as_deref() == Some("air") {
            air_strike_strength(base, shooter.hp, shooter.hp)
        } else {
            strength_in_a_blow(base, shooter.hp)
        }
    }

    /// `GDR_ARMOR_DEFENSES`: for a robot under attack, by anything but aircraft.
    pub(in crate::game) fn gdr_armor_bonus(&self, unit: &Unit) -> f64 {
        if unit.kind == "giant_death_robot"
            && self.unit_modifier_grants_promotion(unit, "gdr_armor_upgrade")
        {
            self.tree_effect(unit.owner, crate::name!("gdr_armor"))
                .max(10.0)
        } else {
            0.0
        }
    }

    /// Advanced Power Cells fits the Giant Death Robot with the Particle Beam
    /// Siege Cannon: +30 against cities and Encampments, in melee as in a shot
    /// (`docs/FIDELITY.md`, "The Giant Death Robot's own class"). Its shots are
    /// fully effective against walls rather than half.
    pub(in crate::game) fn gdr_siege_bonus(&self, unit: &Unit) -> f64 {
        if unit.kind == "giant_death_robot"
            && self.unit_modifier_grants_promotion(unit, "gdr_siege_laser")
        {
            self.tree_effect(unit.owner, "gdr_ranged_vs_district")
                .max(30.0)
        } else {
            0.0
        }
    }

    /// What a shot at a city or an Encampment has beside its promotions: the
    /// robot's cannon, the Ottomans' `GREAT_TURKISH_BOMBARD_STRENGTH` for Siege
    /// units, and the shooter's own ability, less an enemy's beside it.
    pub(in crate::game) fn siege_trait_bonus(&self, unit: &Unit) -> f64 {
        self.gdr_siege_bonus(unit)
            + self.turkish_bombard_strength(unit)
            + self.ability_against_district(unit)
            - self.enemy_beside_penalty(unit)
    }

    fn turkish_bombard_strength(&self, unit: &Unit) -> f64 {
        if self.rules.units[unit.kind].promotion_class == "siege"
            && self.owns_civ_unique(unit.owner, "Ottomans")
        {
            self.rules.abilities.great_turkish_bombard_strength
        } else {
            0.0
        }
    }

    /// What `unit` is struck at by the shot of a city of `owner`'s, or of an
    /// Encampment. It has all that asks only whose the enemy is, and all that
    /// asks only for `OPPONENT_IS_DISTRICT`, which is no matter of who shoots
    /// (`docs/FIDELITY.md`, "What a unit brings under a city's fire").
    pub(in crate::game) fn strength_under_city_fire(
        &self,
        unit: &Unit,
        owner: usize,
        from_the_center: bool,
    ) -> f64 {
        let base = self.unit_strength(unit, true)
            + self.ranged_defense_bonus(unit, from_the_center)
            + self.vs_bonus(unit, owner)
            + self.matchup_bonus_against_player(unit.owner, owner)
            + self.gdr_siege_bonus(unit)
            + self.turkish_bombard_strength(unit)
            + self.ability_facing_district(unit)
            + self.shells_strength(unit)
            - self.enemy_beside_penalty(unit);
        strength_in_a_blow(base, unit.hp) + self.tile_defense_bonus(unit.pos)
    }

    /// `SHELLS_BONUS_VS_DISTRICTS`. The other promotions with this effect are
    /// for attacks (`PLAYER_IS_ATTACKER_REQUIREMENTS`).
    fn shells_strength(&self, unit: &Unit) -> f64 {
        if !unit.promotions.is_empty() && self.rules.units[unit.kind].promotion_class == "siege" {
            self.promotion_effect(unit, crate::name!("ranged_vs_district"))
        } else {
            0.0
        }
    }

    /// The 17 a land unit's Ranged Strength loses against a city or an
    /// Encampment (`GDR_SIEGE_LASER` ignores it). Bombard Strength and a ship's
    /// guns lose nothing.
    pub(in crate::game) fn ranged_district_penalty(&self, unit: &Unit) -> f64 {
        let spec = &self.rules.units[unit.kind];
        if spec.ranged_strength > 0.0
            && spec.domain.as_deref() != Some("sea")
            && !self.gdr_full_wall_damage(unit)
        {
            17.0
        } else {
            0.0
        }
    }

    /// Which part of a shot's damage an outer wall takes: all of a Siege
    /// unit's and of the robot's siege cannon's, half of any other.
    pub(in crate::game) fn ranged_wall_share(&self, unit: &Unit) -> f64 {
        if self.rules.units[unit.kind].siege || self.gdr_full_wall_damage(unit) {
            1.0
        } else {
            0.5
        }
    }

    /// Whether the robot has the Particle Beam Siege Cannon, whose shots at
    /// cities and Encampments are fully effective.
    pub(in crate::game) fn gdr_full_wall_damage(&self, unit: &Unit) -> bool {
        unit.kind == "giant_death_robot"
            && self.unit_modifier_grants_promotion(unit, "gdr_siege_laser")
            && (self.tree_effect(unit.owner, "gdr_full_wall_damage") > 0.0
                || !self.players[unit.owner].attached_modifiers.is_empty())
    }

    /// The part of [`Game::matchup_bonus`] that asks only whose the opponent
    /// is, so a unit has it against a city and an Encampment as well
    /// (`docs/FIDELITY.md`, "What a unit brings against a city").
    ///
    /// Expansion2/Data/Expansion1_Leaders.xml:781-788: the major-civilization
    /// unit modifier is Amount=3 with DeltaWithOpponent=true. It applies on
    /// defense against a ranged shot too, before the wound penalty.
    pub(in crate::game) fn matchup_bonus_against_player(
        &self,
        owner: usize,
        opponent: usize,
    ) -> f64 {
        let mut bonus = 0.0;
        bonus += self.betrayal_strength_against(owner, opponent);
        bonus += self.visibility_combat_bonus(owner, opponent);
        bonus += self.wars_of_religion_strength(owner, opponent);
        bonus
    }

    pub(in crate::game) fn matchup_bonus(&self, uid: u32, opponent: &Unit, attacking: bool) -> f64 {
        let u = &self.units[&uid];
        let spec = &self.rules.units[u.kind];
        let other = &self.rules.units[opponent.kind];
        // `CYBER_WARFARE_INFO_FUTURE_BUFF` asks the era of the unit it meets, not
        // of its owner, and a city or an Encampment has none.
        let cyber = if self.unit_era(opponent.kind.as_str()) >= INFORMATION_ERA
            && self.reaches(Reach::SurfaceCard, u)
        {
            self.policy_effect(u.owner, crate::name!("combat_vs_information_era"))
        } else {
            0.0
        };
        let mut bonus = cyber
            + self.gaesatae_unit_bonus(u, opponent.kind)
            + self.matchup_bonus_against_player(u.owner, opponent.owner)
            + self.emergency_strength_against_units(u.owner, opponent.owner);
        // BBG 7.5.1 removes GREAT_TURKISH_BOMBARD_STRENGTH's district
        // requirement. District fights already include it on either side.
        if self.base_ruleset.uses_bbg() {
            bonus += self.turkish_bombard_strength(u);
            if self.base_ruleset == BaseRuleset::CplPractice {
                bonus += self.expanded_matchup(u, opponent, attacking);
            }
        }
        // `ANTI_CAVALRY_OPPONENT_REQUIREMENTS`: light, heavy and ranged cavalry.
        // A War Cart has none of the three tags.
        let mounted = (matches!(
            other.promotion_class.as_str(),
            "light_cavalry" | "heavy_cavalry"
        ) || (other.cavalry && other.promotion_class == "ranged"))
            && opponent.kind != "war_cart";
        if spec.promotion_class == "anti_cavalry" && mounted {
            bonus += 10.0;
        }
        if spec.promotion_class == "melee" && other.promotion_class == "anti_cavalry" {
            bonus += self.rules.abilities.anti_spear;
        }
        if u.kind == "nihang" && other.promotion_class == "anti_cavalry" {
            bonus += 5.0;
        }
        if u.kind == "hoplite"
            && self.nbrs(u.pos).into_iter().any(|p| {
                self.unit_ids_at(p).iter().any(|id| {
                    *id != uid
                        && self.units[id].kind == "hoplite"
                        && self.is_friendly_player(u.owner, self.units[id].owner)
                })
            })
        {
            bonus += self.rules.abilities.hoplite_neighbor_combat_modifier;
        }
        bonus += self.leader_strength_against_unit(u, opponent, attacking)
            + self.ability_matchup(u, opponent, attacking);
        if attacking {
            bonus += self.attack_card_strength(u) + self.cyrus_attack_strength(u.owner);
        }
        bonus -= self.enemy_beside_penalty(u);
        // These promotions name an opponent and no side
        // (`UnitPromotionModifiers`), so they count on defense too.
        if !u.promotions.is_empty() {
            let naval = other.domain.as_deref() == Some("sea");
            let land = !naval && other.domain.as_deref() != Some("air");
            if other.promotion_class == "melee" {
                bonus += self.promotion_effect(u, crate::name!("vs_melee"));
            }
            if other.promotion_class == "anti_cavalry" {
                bonus += self.promotion_effect(u, crate::name!("vs_anti_cavalry"));
            }
            if matches!(
                other.promotion_class.as_str(),
                "light_cavalry" | "heavy_cavalry"
            ) {
                bonus += self.promotion_effect(u, crate::name!("vs_cavalry"));
            }
            if other.promotion_class == "heavy_cavalry" {
                bonus += self.promotion_effect(u, crate::name!("vs_heavy_cavalry"));
            }
            if other.promotion_class == "naval_raider" {
                bonus += self.promotion_effect(u, crate::name!("vs_naval_raider"));
            }
            if naval {
                bonus += self.promotion_effect(u, crate::name!("vs_naval"));
            }
            // A unit that strikes has left its works.
            if attacking && opponent.fortify_turns > 0 {
                bonus += self.promotion_effect(u, crate::name!("vs_fortified"));
            }
            // On attack this is in the shooter's own arithmetic.
            if land && !attacking {
                bonus += self.promotion_effect(u, crate::name!("siege_vs_land"));
            }
            // Homing Torpedoes; Line of Battle, the other card with this
            // effect, is for attacks.
            if naval && !attacking && spec.promotion_class == "naval_raider" {
                bonus += self.promotion_effect(u, crate::name!("ranged_vs_naval"));
            }
            if attacking {
                // BATTLECRY_OPPONENT_REQUIREMENTS has three stock classes.
                // BBG adds three more in Base/Units.sql and Base/Beliefs.sql.
                if matches!(
                    other.promotion_class.as_str(),
                    "melee" | "ranged" | "anti_cavalry"
                ) || (self.base_ruleset.uses_bbg()
                    && matches!(
                        other.promotion_class.as_str(),
                        "recon" | "warrior_monk" | "nihang"
                    ))
                {
                    bonus += self.promotion_effect(u, crate::name!("attack_vs_melee_ranged"));
                }
                if matches!(other.promotion_class.as_str(), "ranged" | "siege") {
                    bonus += self.promotion_effect(u, crate::name!("attack_vs_ranged_siege"));
                }
                if other.promotion_class == "siege" {
                    bonus += self.promotion_effect(u, crate::name!("vs_siege"));
                }
                if opponent.hp < 100 {
                    bonus += self.promotion_effect(u, crate::name!("vs_damaged"));
                }
                if self.is_urban_ground(opponent.pos) {
                    bonus += self.promotion_effect(u, crate::name!("vs_unit_in_district"));
                    bonus += self.promotion_effect(u, crate::name!("district_melee"));
                }
            } else {
                if other.promotion_class == "melee" {
                    bonus += self.promotion_effect(u, crate::name!("defend_melee"));
                }
                if matches!(
                    other.promotion_class.as_str(),
                    "heavy_cavalry" | "anti_cavalry"
                ) {
                    bonus += self.promotion_effect(u, crate::name!("defend_heavy_anti"));
                }
                // Urban Warfare is for melee, and a unit that can shoot only shoots.
                let shot = other.ranged_strength > 0.0 || other.bombard_strength > 0.0;
                if !shot && self.is_urban_ground(u.pos) {
                    bonus += self.promotion_effect(u, crate::name!("district_melee"));
                }
            }
        }
        if mounted {
            bonus += self
                .nbrs(u.pos)
                .into_iter()
                .flat_map(|pos| self.unit_ids_at(pos))
                .filter(|id| {
                    let ally = &self.units[id];
                    !ally.promotions.is_empty()
                        && ally.owner == u.owner
                        && self.rules.units[ally.kind].promotion_class != spec.promotion_class
                })
                .map(|id| {
                    self.promotion_effect(&self.units[id], crate::name!("adjacent_vs_cavalry"))
                })
                .sum::<f64>();
        }
        bonus
    }

    /// The share of a melee blow that reaches a wall, a city's or an
    /// Encampment's: 15%, or all of it beside a Battering Ram, for Basil's
    /// cavalry at a city of its own faith and for Akkad's Suzerain. The game
    /// compares the religion Basil founded with the one the city follows
    /// (`GameCore_XP2.dll` 0xad4ed4), so before Basil has one a city without any
    /// counts too.
    pub(in crate::game) fn melee_wall_damage(
        &self,
        pid: usize,
        spec: &crate::rules::UnitSpec,
        cid: u32,
        ram: bool,
    ) -> f64 {
        let basil_cavalry = || {
            self.byzantium_uses_basil_kit(pid)
                && spec.cavalry
                && self.players[pid].religion.as_deref() == self.city_religion(&self.cities[&cid])
        };
        let akkad = || {
            // XP2/new_bbg_citystates_xp2.sql attaches two more promotion
            // classes to the Suzerain. PROMOTION_CLASS_MONK is warrior_monk.
            let eligible = match spec.promotion_class.as_str() {
                "melee" | "anti_cavalry" => true,
                "nihang" | "warrior_monk" => self.base_ruleset.uses_bbg(),
                _ => false,
            };
            eligible && self.grants_city_state_unique_bonus(pid, "Akkad")
        };
        if ram || basil_cavalry() || akkad() {
            1.0
        } else {
            0.15
        }
    }

    /// Everything a defeated unit pays its killer.
    ///
    /// ⚠ Named for promotions and never only about them — the policy card
    /// `earlier_era_kill_gold_pct` and the building `heal_on_unit_kill` were
    /// already here — and God of War makes the pantheon the third source, so
    /// the name is now what the function does.
    pub(in crate::game) fn kill_rewards(&mut self, attacker: &Unit, defeated: &Unit) {
        let defeated_spec = &self.rules.units[defeated.kind];
        let defeated_era = defeated_spec
            .tech
            .as_ref()
            .and_then(|node| self.rules.techs.get(node).map(|spec| spec.era))
            .or_else(|| {
                defeated_spec
                    .civic
                    .as_ref()
                    .and_then(|node| self.rules.civics.get(node).map(|spec| spec.era))
            })
            .unwrap_or(0);
        let strength = self.strength_a_kill_pays_on(defeated);
        if self.player_era(attacker.owner) > defeated_era {
            let pct = self.policy_effect(attacker.owner, crate::name!("earlier_era_kill_gold_pct"));
            self.players[attacker.owner].gold += self.one_time_yield(strength * pct / 100.0);
        }
        let faith_pct = self.promotion_effect(attacker, crate::name!("faith_on_kill_strength_pct"));
        if faith_pct > 0.0 {
            self.players[attacker.owner].faith += self.one_time_yield(strength * faith_pct / 100.0);
        }
        // God of War: GOD_OF_WAR_FAITH_KILLS_MODIFIER,
        // `MODIFIER_PLAYER_UNITS_ADJUST_POST_COMBAT_YIELD` with
        // `PercentDefeatedStrength 50` and `YieldType YIELD_FAITH`, over
        // `PLOT_EIGHT_INCLUDE_HOLY_SITE`. The same arithmetic as the promotion
        // above — a percentage of the dead unit's Combat Strength — with a plot
        // test instead of a promotion, so the two share this shape rather than
        // each inventing one. Not in `Expansion2_RemoveData.xml`.
        //
        // ⚠ Two things the shipped rows say that a reading from memory does
        // not. The requirement names no owner, and the text agrees by omission
        // — "within 8 tiles of a Holy Site district" — so a rival's Holy Site
        // pays as well as our own. And the text ends "(on Standard Speed)",
        // Civilization VI's marker for a one-off yield that scales with the
        // game speed, which `Game::one_time_yield` is.
        let war_pct = self.pantheon_effect(
            attacker.owner,
            crate::name!("faith_on_kill_near_holy_site_pct"),
        );
        if war_pct > 0.0 && defeated_spec.class == "military" {
            let near_a_holy_site = self
                .wdisk(defeated.pos, GOD_OF_WAR_HOLY_SITE_RANGE)
                .into_iter()
                .any(|position| {
                    self.map.get(position).is_some_and(|tile| {
                        tile.working_district().is_some_and(|district| {
                            self.district_is_family(district, crate::name!("holy_site"))
                        })
                    })
                });
            if near_a_holy_site {
                self.players[attacker.owner].faith +=
                    self.one_time_yield(strength * war_pct / 100.0);
            }
        }
        self.pay_varangian_kill(attacker, strength);
        if self.rules.units[defeated.kind].domain.as_deref() == Some("sea") {
            let pct = self.promotion_effect(attacker, crate::name!("gold_from_naval_kill_pct"));
            if pct > 0.0 {
                self.players[attacker.owner].gold += self.one_time_yield(strength * pct / 100.0);
            }
        }
        let heal = self
            .cities
            .values()
            .filter(|city| city.owner == attacker.owner)
            .map(|city| self.city_building_effect(city, crate::name!("heal_on_unit_kill")))
            .sum::<f64>() as i32;
        if heal > 0 {
            if let Some(unit) = self.units.get_mut(&attacker.id) {
                unit.hp = (unit.hp + heal).min(100);
            }
        }
        self.shake_city_with_a_kill(attacker.owner, defeated.pos);
        let pressure = self.promotion_effect(attacker, crate::name!("religious_pressure_on_kill"));
        if pressure > 0.0 {
            if let Some(religion) = attacker.religion.as_ref() {
                let cities: Vec<u32> = self
                    .cities
                    .values()
                    .filter(|city| self.wdist(city.pos, defeated.pos) <= 6)
                    .map(|city| city.id)
                    .collect();
                for cid in cities {
                    *self
                        .cities
                        .get_mut(&cid)
                        .unwrap()
                        .pressure
                        .entry(religion.clone())
                        .or_insert(0.0) += pressure;
                }
            }
        }
        self.ability_kill_yields(attacker, defeated.pos, strength);
        if self.base_ruleset == BaseRuleset::CplPractice {
            self.expanded_kill_yield(attacker, strength);
        }
        if self.drums_of_war(attacker.owner) {
            // PercentDefeatedStrength 80 on Standard, 40 on Online.
            self.players[attacker.owner].civic_overflow += self.one_time_yield(strength * 0.8);
        }
        self.pay_leader_for_a_kill(attacker.owner, strength);
        // Runtime contextual `player_units` attachments carrying
        // `ADJUST_UNIT_POST_COMBAT_YIELD` keys (separate from static unit,
        // promotion, policy, and leader trait sources so nothing double-counts).
        let runtime_gold = self.unit_modifier_effect(attacker, "gold_on_kill_strength_pct");
        if runtime_gold > 0.0 {
            self.players[attacker.owner].gold +=
                self.one_time_yield(strength * runtime_gold / 100.0);
        }
        let runtime_faith = self.unit_modifier_effect(attacker, "faith_on_kill_strength_pct");
        if runtime_faith > 0.0 {
            self.players[attacker.owner].faith +=
                self.one_time_yield(strength * runtime_faith / 100.0);
        }
    }

    /// The Combat Strength `ADJUST_POST_COMBAT_YIELD` takes its percentage of:
    /// the base strength the host shows for the dead unit in that fight. A
    /// Corps or Army counts its 10 or 17, and a land unit killed at sea its
    /// era's embarked strength. Terrain, wounds and promotions do not count.
    pub(in crate::game) fn strength_a_kill_pays_on(&self, defeated: &Unit) -> f64 {
        let base = if self.is_embarked(defeated) {
            crate::game::UnitPowerTable::get(&self.rules).era_embarked_strength
                [self.player_era(defeated.owner).min(8)]
        } else {
            self.rules.units[defeated.kind].strength
        };
        base + match defeated.formation {
            0 => 0.0,
            1 => 10.0,
            _ => 17.0,
        }
    }

    /// A one-off yield at this game's speed, in whole points: 75 Gold is 37 on
    /// Online, and half of a Galley's 30 Strength is 7.
    pub(in crate::game) fn one_time_yield(&self, standard: f64) -> f64 {
        self.game_speed.scale(standard).floor()
    }

    /// Military Tradition. Barbarians and city-states have it once half the
    /// major civilizations do. A live board or a planning view does not know
    /// the civics of a player its seat has not met, so those are left out of
    /// the half: that is the host's answer for 337 of 367 logged blows on
    /// Barbarians and 38 of 45 on city-states.
    pub(in crate::game) fn flanking_support_unlocked(&self, owner: usize) -> bool {
        let has = |player: usize| self.tree_effect(player, "flanking_support") > 0.0;
        if self.players[owner].is_major() {
            return has(owner);
        }
        let (mut known, mut with) = (0, 0);
        for major in &self.players {
            if major.is_major() && !major.civics.is_empty() {
                known += 1;
                with += usize::from(has(major.id));
            }
        }
        known > 0 && 2 * with >= known
    }

    /// +2 for each other fighter of the attacker's side beside the target,
    /// ashore or a ship. A river between them does not matter: with Military
    /// Tradition, 399 of 401 logged blows with one there count so.
    pub(in crate::game) fn flanking_bonus(&self, uid: u32, target: Pos) -> f64 {
        let owner = self.units[&uid].owner;
        let additional = self
            .nbrs(target)
            .into_iter()
            .flat_map(|p| self.unit_ids_at(p))
            .filter(|id| **id != uid)
            .filter(|id| {
                let u = &self.units[id];
                u.owner == owner
                    && self.rules.units[u.kind].class == "military"
                    && !self.is_embarked(u)
            })
            .count();
        if !self.flanking_support_unlocked(owner) {
            return 0.0;
        }
        // Every percentage goes into one number on the unit (`cb4930`), so a
        // promotion's, a Great Person's and a leader's add up.
        let multiplier =
            self.percent_multiplier(&self.units[&uid], crate::name!("flanking_multiplier"));
        // Horatio Nelson's ships and Georgy Zhukov's land units.
        let taught = match self.rules.units[self.units[&uid].kind].domain.as_deref() {
            Some("sea") => self.great_person_bonus(owner, "great_person:naval_flanking_bonus_pct"),
            Some("air") => 0.0,
            _ => self.great_person_bonus(owner, "great_person:land_flanking_bonus_pct"),
        };
        let more = (taught + self.leader_company_pct(owner)) / 100.0;
        2.0 * additional as f64 * (multiplier + more)
    }

    pub(in crate::game) fn support_bonus(&self, defender: &Unit) -> f64 {
        if !self.flanking_support_unlocked(defender.owner) {
            return 0.0;
        }
        let adjacent = self
            .nbrs(defender.pos)
            .into_iter()
            .flat_map(|p| self.unit_ids_at(p))
            .filter(|id| {
                let u = &self.units[id];
                u.owner == defender.owner && self.rules.units[u.kind].class == "military"
            })
            .count();
        let multiplier = self.percent_multiplier(defender, crate::name!("support_multiplier"))
            + self.leader_company_pct(defender.owner) / 100.0;
        let support = 2.0 * adjacent as f64 * multiplier;
        if self.base_ruleset.uses_bbg() {
            support + self.league_support_adjustment(defender, adjacent)
        } else {
            support
        }
    }

    pub(in crate::game) fn consume_melee_attack(&mut self, uid: u32, target: Pos) {
        let cost = self.unit_step_cost(uid, self.units[&uid].pos, target);
        let remaining = (self.units[&uid].moves_left - cost).max(0.0);
        self.units.get_mut(&uid).unwrap().moves_left = remaining;
        self.consume_unit_attack(uid);
    }

    pub(in crate::game) fn pillage_encampment(&mut self, uid: u32, cid: u32, target: Pos) {
        let defender = self.cities[&cid].owner;
        let attacker = self.units[&uid].owner;
        // A levied garrison is its Suzerain's, and falls with the fort too, if the
        // attacker is at war with that Suzerain.
        let garrison: Vec<(u32, usize)> = self
            .unit_ids_at(target)
            .iter()
            .map(|id| (*id, &self.units[id]))
            .filter(|(_, unit)| {
                (unit.owner == defender
                    || unit.levied_from == Some(defender) && self.is_at_war(attacker, unit.owner))
                    && self.rules.units[unit.kind].class == "military"
            })
            .map(|(id, unit)| (id, unit.owner))
            .collect();
        for (id, owner) in garrison {
            self.tally_combat_death(attacker, id);
            self.remove_unit(id);
            self.on_unit_lost(owner);
        }
        let mut state = self.defending_district_state(cid, target).unwrap();
        state.hp = 0;
        state.wall_hp = 0;
        state.pillaged = true;
        self.set_defending_district_state(cid, state);
        self.map.tiles.get_mut(&target).unwrap().pillaged = true;
        self.pillage_every_building(cid, state.kind, target);
        // As after any fight: a unit we are at peace with may hold the tile, and so may
        // another enemy's soldier, who can walk into a fort while it lies pillaged.
        if !self.a_soldier_holds(target) && self.can_stop(uid, target) {
            self.enter_tile(uid, target);
        }
    }

    /// Whether a soldier or a warship of anybody's stands on `pos`.
    pub(in crate::game) fn a_soldier_holds(&self, pos: Pos) -> bool {
        self.unit_ids_at(pos).iter().any(|id| {
            let spec = &self.rules.units[self.units[id].kind];
            spec.class == "military" && spec.domain.as_deref() != Some("air")
        })
    }

    pub(in crate::game) fn do_encampment_melee(
        &mut self,
        pid: usize,
        uid: u32,
        cid: u32,
        target: Pos,
        embarked: bool,
    ) -> Result<(), String> {
        let defender = self.cities[&cid].owner;
        let participant = self.units[&uid].clone();
        self.record_war_unit_participation(&participant, defender);
        if self.defending_district_state(cid, target).unwrap().hp <= 0 {
            self.consume_melee_attack(uid, target);
            self.pillage_encampment(uid, cid, target);
            return Ok(());
        }
        self.leave_a_battle(target, pid, defender, false);
        let attacker = self.units[&uid].clone();
        let spec = self.rules.units[attacker.kind].clone();
        let (attack, defense) =
            self.encampment_melee_exchange_strengths(&attacker, cid, target, embarked);
        let received = damage(defense, attack, &self.rules.parameters, &mut self.rng);
        let dealt = self.blow_on_an_encampment(attack, defense);
        let (ram, tower) = self.siege_support_effects(pid, cid, target, &spec.promotion_class);
        self.a_free_city_was_hurt(cid, pid);
        self.defending_district_take_damage(
            cid,
            target,
            dealt,
            self.melee_wall_damage(pid, &spec, cid, ram),
            tower,
        );
        self.units.get_mut(&uid).unwrap().hp -= received;
        self.consume_melee_attack(uid, target);
        if self.units[&uid].hp <= 0 {
            self.tally_combat_death(defender, uid);
            self.remove_unit(uid);
            self.on_unit_lost(pid);
            let mut state = self.defending_district_state(cid, target).unwrap();
            state.hp = state.hp.max(1);
            self.set_defending_district_state(cid, state);
            return Ok(());
        }
        if self.defending_district_state(cid, target).unwrap().hp <= 0 {
            self.award_initiated_combat_xp(uid, defender, 10.0);
            self.tally_kill_with(pid, attacker.kind.as_str());
            self.pillage_encampment(uid, cid, target);
        } else {
            self.award_initiated_combat_xp(uid, defender, 3.0);
        }
        Ok(())
    }

    /// Whether this city's defenses permit a support kind's breach effect.
    /// Shared by combat and AI equipment selection, including unique walls.
    pub(crate) fn city_allows_siege_support(&self, cid: u32, kind: &str) -> bool {
        let city = &self.cities[&cid];
        if self.has_urban_defenses(city) {
            return false;
        }
        let immunity = match kind {
            "battering_ram" => "battering_ram_immunity",
            "siege_tower" => "siege_support_immunity",
            _ => return false,
        };
        // `breach-support-reads-the-wall-tier`: a mirrored city shows its wall
        // pool, not its buildings. Each tier adds 100 to the pool (Ancient,
        // Medieval, Renaissance), so a pool of 200 stands behind Medieval
        // Walls, which a ram cannot work on, and 300 behind Renaissance Walls,
        // which a tower cannot. Live King civvis-20261005T152615Z (game 139)
        // sent a Siege Tower to Mikisiw-Wacihk's 300/300 walls six times.
        if self.observed_wall_tier_rules {
            if let Some(max) = self.observed_city_max_wall_hp.get(&cid) {
                let immune_from = if kind == "battering_ram" { 200 } else { 300 };
                if *max >= immune_from {
                    return false;
                }
            }
        }
        self.city_building_effect(city, immunity) <= 0.0
    }

    /// Active Battering Ram and Siege Tower effects against a City Center or
    /// Encampment. Their wall-era limits also apply to replacement buildings,
    /// and both support units are ineffective against Steel's Urban Defenses.
    pub(crate) fn siege_support_effects(
        &self,
        attacker: usize,
        cid: u32,
        target: Pos,
        promotion_class: &str,
    ) -> (bool, bool) {
        if !matches!(promotion_class, "melee" | "anti_cavalry") {
            return (false, false);
        }
        let adjacent_support = |kind: &str| {
            self.nbrs(target).into_iter().any(|position| {
                self.unit_ids_at(position)
                    .iter()
                    .any(|id| self.units[id].owner == attacker && self.units[id].kind == kind)
            })
        };
        let ram = adjacent_support("battering_ram")
            && self.city_allows_siege_support(cid, "battering_ram");
        let tower =
            adjacent_support("siege_tower") && self.city_allows_siege_support(cid, "siege_tower");
        (ram, tower)
    }

    pub(in crate::game) fn do_encampment_ranged(
        &mut self,
        uid: u32,
        cid: u32,
        target: Pos,
    ) -> Result<(), String> {
        let defender = self.cities[&cid].owner;
        let participant = self.units[&uid].clone();
        self.record_war_unit_participation(&participant, defender);
        if self.defending_district_state(cid, target).unwrap().hp <= 0 {
            self.consume_unit_attack(uid);
            self.set_defending_district_hp(cid, target, 0);
            return Ok(());
        }
        self.leave_a_battle(target, participant.owner, defender, false);
        let attacker = self.units[&uid].clone();
        let spec = self.rules.units[attacker.kind].clone();
        let (attack, defense) = self.ranged_encampment_strengths(&attacker, cid, target);
        let dealt = self.blow_on_an_encampment(attack, defense);
        let share = self.ranged_wall_share(&attacker);
        self.a_free_city_was_hurt(cid, attacker.owner);
        self.defending_district_take_damage(cid, target, dealt, share, false);
        self.consume_unit_attack(uid);
        if self.defending_district_state(cid, target).unwrap().hp <= 0 {
            if spec.siege {
                self.set_defending_district_hp(cid, target, 0);
                self.award_shot_at_district_xp(uid, defender, target, 10.0);
            } else {
                self.set_defending_district_hp(cid, target, 1);
                self.award_shot_at_district_xp(uid, defender, target, 3.0);
            }
        } else {
            self.award_shot_at_district_xp(uid, defender, target, 3.0);
        }
        Ok(())
    }

    /// Write what a blow left of `struck` into the picture its attacker's seat
    /// has of this turn, before the attacker, which fell, takes its sight along.
    /// With nobody else to see it the picture kept the health of before the
    /// blow: a Warrior at 49 was drawn at 71. Only what a seat is shown reads it.
    fn picture_the_struck(&mut self, pid: usize, struck: u32) {
        if !self.players[pid].turn_units.contains_key(&struck) {
            return;
        }
        if let Some(unit) = self.units.get(&struck).cloned() {
            let memory = self.players.sight_mut(pid).memory();
            memory.turn_units.insert(struck, unit);
        }
    }

    pub(in crate::game) fn do_attack(
        &mut self,
        pid: usize,
        uid: u32,
        target: Pos,
    ) -> Result<(), String> {
        let u = self.own_unit(pid, uid)?;
        let spec = self.rules.units[u.kind].clone();
        if !spec.is_melee_capable() {
            return Err("unit cannot melee attack".into());
        }
        if self.strike_blocked(uid, target) {
            return Err("the host refused this strike this turn".into());
        }
        let amphibious = self.is_embarked(&u);
        if u.moves_left <= 0.0 || u.attacks_left <= 0 {
            return Err("no moves left".into());
        }
        if self.wdist(u.pos, target) != 1 {
            return Err("target not adjacent".into());
        }
        if !self.unit_can_melee_target_domain(uid, target) {
            return Err("unit cannot attack into that domain".into());
        }
        if !self.melee_target_territory_open(&u, target) {
            return Err("cannot melee attack across closed borders".into());
        }
        if !self.can_pay_melee_entry(uid, target) {
            return Err("not enough movement to attack".into());
        }
        if amphibious
            && self
                .map
                .get(target)
                .map(|t| self.rules.is_water(t))
                .unwrap_or(true)
        {
            return Err("embarked units can only attack onto land".into());
        }
        if let Some(cid) = self.defending_district_at(target) {
            let owner = self.cities[&cid].owner;
            if owner != pid && self.is_at_war(pid, owner) {
                return self.do_encampment_melee(pid, uid, cid, target, amphibious);
            }
        }
        let enemy_ids: Vec<u32> = self
            .unit_ids_at(target)
            .iter()
            .filter(|id| {
                let owner = self.units[id].owner;
                owner != pid && self.is_at_war(pid, owner)
            })
            .copied()
            .collect();
        let mut city_id = self.city_at(target);
        if let Some(cid) = city_id {
            let owner = self.cities[&cid].owner;
            if owner == pid || !self.is_at_war(pid, owner) {
                city_id = None;
            }
        }
        if self.turn == 125 && pid == 1 && target == (25, 25) {
            crate::game::DIAG.lock().unwrap().push_str(&format!(
                "AT ATTACK city {:?} of {:?}; {}",
                self.city_at(target),
                self.city_at(target).map(|cid| self.cities[&cid].owner),
                self.diag_state()
            ));
        }
        // See `peaceful_foreign_unit_at`. The enumeration above no longer
        // offers this plot; refuse it here too so a hand-written order — or a
        // replay of one the host already mangled — cannot take the same shot.
        // A city is its own defender, so only the unit fight is vetoed.
        if city_id.is_none() && self.peaceful_foreign_unit_at(pid, target) {
            return Err("a unit we are at peace with stands there".into());
        }
        if enemy_ids.is_empty() && city_id.is_none() {
            return Err("nothing to attack".into());
        }
        let military: Vec<u32> = enemy_ids
            .iter()
            .cloned()
            .filter(|id| {
                let spec = &self.rules.units[self.units[id].kind];
                spec.class == "military" && spec.domain.as_deref() != Some("air")
            })
            .collect();
        if military.is_empty() && city_id.is_none() {
            return Err("no combat target".into());
        }
        // A unit garrisoned in a City Center cannot be targeted directly;
        // attacks hit the city and the garrison only affects its strength.
        if city_id.is_none() && !military.is_empty() {
            let did = self.who_is_struck(military).unwrap();
            // The strengths live in `melee_exchange_strengths` so a controller
            // can price this exact exchange before choosing to take it. They
            // are read before the attack is paid for, because a Carolean
            // fights by the Movement it still has.
            let (att, ds) = self
                .melee_exchange_strengths(uid, did)
                .expect("both combatants exist at the blow");
            self.consume_melee_attack(uid, target);
            let d = self.units[&did].clone();
            let attacker = self.units[&uid].clone();
            self.record_war_unit_participation(&attacker, d.owner);
            self.record_war_unit_participation(&d, attacker.owner);
            let dmg_out = damage(att, ds, &self.rules.parameters, &mut self.rng);
            let dmg_in = if self.strikes_back(&d) {
                damage(ds, att, &self.rules.parameters, &mut self.rng)
            } else {
                0
            };
            let (dmg_out, dmg_in) = settle_melee(dmg_out, d.hp, dmg_in, attacker.hp);
            self.apply_unit_damage(uid, did, dmg_out);
            self.apply_unit_damage(did, uid, dmg_in);
            let d_dead = self.units[&did].hp <= 0;
            let downer = self.units[&did].owner;
            self.record_emergency_combat(pid, downer, d_dead);
            let one_fell = d_dead || self.units[&uid].hp <= 0;
            self.leave_a_battle(target, pid, downer, one_fell);
            if d_dead && self.has_ability(pid, "killer_of_cyrus") {
                if let Some(mu) = self.units.get_mut(&uid) {
                    mu.hp = (mu.hp + 30).min(100); // Tomyris
                }
            }
            let attacker_dead = self.units[&uid].hp <= 0;
            // Observes only: the edge ledger (`game/combat_ledger.rs`).
            self.tally_edge_blow(EdgeBlow {
                attacker: &attacker,
                defender: &d,
                attacker_strength: att,
                defender_strength: ds,
                damage_to_defender: dmg_out,
                damage_to_attacker: dmg_in,
                defender_killed: d_dead,
                attacker_killed: attacker_dead,
            });
            if attacker_dead && !d_dead && self.has_ability(downer, "killer_of_cyrus") {
                if let Some(defender) = self.units.get_mut(&did) {
                    defender.hp = (defender.hp + 30).min(100);
                }
            }
            if !attacker_dead {
                self.award_unit_combat_xp(uid, &d, false, true, d_dead);
            }
            if !d_dead {
                self.award_unit_combat_xp(did, &attacker, false, false, attacker_dead);
            }
            // A survivor a Winged Hussar did more damage to than it took is pushed off its
            // tile, and the Hussar follows onto it. Cornered, it is struck once more as by
            // a stronger Hussar, and what that does beyond the first blow is added. The
            // Hussar then stays where it is, even if the unit falls (`374c4c`).
            let mut cornered = false;
            if !d_dead
                && !attacker_dead
                && dmg_out > dmg_in
                && self.rules.units[attacker.kind]
                    .effects
                    .get("force_retreat")
                    .copied()
                    .unwrap_or(0.0)
                    > 0.0
            {
                cornered = !self.force_retreat(did, attacker.pos);
                if cornered {
                    let att = att + FORCED_RETREAT_BLOCKED_STRENGTH;
                    let again = damage(att, ds, &self.rules.parameters, &mut self.rng);
                    self.apply_unit_damage(uid, did, again - dmg_out);
                } else if self.can_stop(uid, target) {
                    self.winner_goes_in(pid, uid, target);
                }
            }
            let d_dead = self.units[&did].hp <= 0;
            let prisoner = (d_dead && !attacker_dead)
                .then(|| self.takes_prisoner(&attacker, &d))
                .flatten();
            if d_dead {
                self.note_kill_moment(pid, &attacker, &d);
                self.record_kill(pid, Some(&attacker.kind), &d);
                self.note_barbarian_kill(uid);
                self.kill_rewards(&attacker, &d);
                self.remove_unit(did);
                self.on_unit_lost(downer);
                if let Some(kind) = prisoner {
                    self.place_prisoner(pid, kind, target);
                }
            }
            if attacker_dead {
                if self.units.contains_key(&uid) {
                    self.record_kill(downer, Some(&d.kind), &attacker);
                    self.picture_the_struck(pid, did);
                    self.remove_unit(uid);
                    self.on_unit_lost(pid);
                }
                return Ok(());
            }
            if d_dead {
                let enemy_military_left = self.unit_ids_at(target).iter().any(|id| {
                    let o = &self.units[id];
                    o.owner != pid && self.rules.units[o.kind].class == "military"
                });
                if !enemy_military_left && !cornered {
                    let city_blocks = match city_id {
                        Some(cid) => self.cities.get(&cid).map(|c| c.hp > 0).unwrap_or(false),
                        None => false,
                    };
                    // A unit we are at peace with may still hold the tile: the
                    // winner stays where it struck from.
                    if !city_blocks && self.can_stop(uid, target) {
                        self.winner_goes_in(pid, uid, target);
                    }
                }
            }
        } else if let Some(cid) = city_id {
            let strengths = (self.cities[&cid].hp > 0)
                .then(|| self.city_melee_exchange_strengths(uid, cid).unwrap());
            self.consume_melee_attack(uid, target);
            if let Some((att, cs)) = strengths {
                let attacker = self.units[&uid].clone();
                let defender = self.cities[&cid].owner;
                self.record_war_unit_participation(&attacker, defender);
                self.record_war_city_garrison_participation(cid, attacker.owner);
                self.record_emergency_attack_on_city(pid, defender);
                self.leave_a_battle(target, pid, defender, false);
                let dmg_in = damage(cs, att, &self.rules.parameters, &mut self.rng);
                let dmg_out = blow_on_a_city(att, cs, &self.rules.parameters, &mut self.rng);
                // battering ram: full melee damage vs ancient walls;
                // siege tower: only melee/anti-cavalry pour through the walls
                let (ram, tower) =
                    self.siege_support_effects(pid, cid, target, &spec.promotion_class);
                let mult = self.melee_wall_damage(pid, &spec, cid, ram);
                self.city_take_damage(pid, cid, dmg_out, mult, tower);
                self.units.get_mut(&uid).unwrap().hp -= dmg_in;
                if self.units[&uid].hp <= 0 {
                    self.tally_combat_death(defender, uid);
                    self.remove_unit(uid);
                    self.on_unit_lost(pid);
                    let c = self.cities.get_mut(&cid).unwrap();
                    c.hp = c.hp.max(1);
                    return Ok(());
                }
                if self.cities[&cid].hp <= 0 {
                    if self.players[pid].is_barbarian {
                        self.award_initiated_combat_xp(uid, defender, 3.0);
                        self.cities.get_mut(&cid).unwrap().hp = 1;
                    } else {
                        self.award_initiated_combat_xp(uid, defender, 10.0);
                        self.tally_kill_with(pid, attacker.kind.as_str());
                        self.capture_city(cid, pid);
                        self.apply_capture_formation_upgrade(pid, uid);
                        self.winner_goes_in(pid, uid, target);
                    }
                } else {
                    self.award_initiated_combat_xp(uid, defender, 3.0);
                }
            } else if self.players[pid].is_barbarian {
                self.cities.get_mut(&cid).unwrap().hp = 1;
            } else {
                // A previous ranged attack may have depleted the garrison
                // health. The melee unit captures it but earns no XP for an
                // attack made after the city was already at 0 HP.
                self.capture_city(cid, pid);
                self.apply_capture_formation_upgrade(pid, uid);
                self.winner_goes_in(pid, uid, target);
            }
        }
        Ok(())
    }

    /// The winner of a fight takes the tile, if it still serves `pid`. Taking a city can
    /// finish a city-state's quest, and the Envoy that pays may end the levy the winner
    /// serves under: it has gone home by now, or is no more.
    fn winner_goes_in(&mut self, pid: usize, uid: u32, target: Pos) {
        if self.units.get(&uid).is_some_and(|unit| unit.owner == pid) {
            self.enter_tile(uid, target);
        }
    }

    pub(in crate::game) fn enter_tile(&mut self, uid: u32, pos: Pos) {
        let mut linked = if self.is_linked_leader(uid) {
            self.formation_of(uid).split_off(1)
        } else {
            Vec::new()
        };
        self.resolve_entered_units(uid, pos);
        // A civilian taken here fills the place of one that came along. The
        // winner goes in all the same: all 22 with a unit linked to them did in
        // 598 live games. The other stays behind, and the link ends.
        for &peer in &linked {
            // Premier League Season 6, link/unlink to bypass ZoC. After
            // detaching and relinking, a stopped passenger cannot ride a
            // winning advance past the same lock that forbids a walk.
            let passenger = &self.units[&peer];
            if (passenger.escorted_zoc && passenger.zoc_stopped) || !self.can_stop(peer, pos) {
                self.unlink(peer);
            }
        }
        self.relocate(uid, pos);
        linked.retain(|peer| {
            let owner = self.units.get(&uid).map(|unit| unit.owner);
            self.units
                .get(peer)
                .is_some_and(|unit| unit.linked_to == Some(uid) && Some(unit.owner) == owner)
        });
        for &peer in &linked {
            self.relocate(peer, pos);
            self.note_escorted_zone_entry(peer);
            let peer_max = self.unit_max_moves(peer);
            self.units.get_mut(&peer).unwrap().moves_left =
                self.units[&peer].moves_left.min(peer_max);
        }
        let unit_max = self.unit_max_moves(uid);
        self.units.get_mut(&uid).unwrap().moves_left = self.units[&uid].moves_left.min(unit_max);
        if self.formation_enters_enemy_zoc(uid, pos) {
            self.stop_unit_by_zoc(uid);
            for peer in linked {
                self.stop_unit_by_zoc(peer);
            }
        }
        self.maybe_clear_camp(uid);
        self.maybe_goody_hut(uid);
    }

    pub(in crate::game) fn do_ranged(
        &mut self,
        pid: usize,
        uid: u32,
        target: Pos,
    ) -> Result<(), String> {
        let u = self.own_unit(pid, uid)?;
        let spec = self.rules.units[u.kind].clone();
        // Civ6Common.lua:139-148 routes DOMAIN_AIR through AIR_ATTACK;
        // RANGE_ATTACK belongs to the land/naval branch. Exact planning must
        // not accept a ground shot that bypasses the air-strike rules and
        // translates into an operation the native aircraft cannot perform.
        if spec.domain.as_deref() == Some("air") {
            return Err("aircraft must use an air strike".into());
        }
        if !spec.has_ranged_attack() {
            return Err("unit has no ranged attack".into());
        }
        if self.strike_blocked(uid, target) {
            return Err("the host refused this strike this turn".into());
        }
        if self.is_embarked(&u) {
            return Err("cannot attack while embarked".into());
        }
        if spec.sets_up() && u.moved && !self.siege_may_attack_after_moving(&u) {
            return Err("siege units cannot move and attack in the same turn".into());
        }
        if self.shooter_stacked_in_city(uid) {
            return Err("a unit stacked on a City Center cannot fire".into());
        }
        if u.moves_left <= 0.0 || u.attacks_left <= 0 {
            return Err("no moves left".into());
        }
        let range = self.unit_attack_range(uid);
        if self.wdist(u.pos, target) > range {
            return Err("out of range".into());
        }
        let visible = self.player_vision_frame(pid);
        let viewers = self.visibility_viewers(pid);
        if !self.combat_target_visible_at(pid, target, visible.as_ref(), &viewers) {
            return Err("target is not visible".into());
        }
        if !self.unit_has_line_of_sight(uid, target) {
            return Err("line of sight blocked".into());
        }
        if let Some(cid) = self.defending_district_at(target) {
            let owner = self.cities[&cid].owner;
            if owner != pid && self.is_at_war(pid, owner) {
                return self.do_encampment_ranged(uid, cid, target);
            }
        }
        let mut enemy_ids: Vec<u32> = self
            .unit_ids_at(target)
            .iter()
            .filter(|id| {
                let owner = self.units[id].owner;
                owner != pid
                    && self.is_at_war(pid, owner)
                    && self.unit_currently_visible_to(**id, pid)
            })
            .copied()
            .collect();
        enemy_ids.extend(self.units.values().filter_map(|unit| {
            (unit.air_patrol
                && unit.air_patrol_pos == Some(target)
                && unit.owner != pid
                && self.is_at_war(pid, unit.owner)
                && self.rules.units[unit.kind].promotion_class == "air_fighter")
                .then_some(unit.id)
                .filter(|unit| self.unit_currently_visible_to(*unit, pid))
        }));
        enemy_ids.sort_unstable();
        enemy_ids.dedup();
        let mut city_id = self.city_at(target);
        if let Some(cid) = city_id {
            let owner = self.cities[&cid].owner;
            if owner == pid || !self.is_at_war(pid, owner) {
                city_id = None;
            }
        }
        // See `peaceful_foreign_unit_at`, and `do_attack` for why the city
        // branch stays open.
        if city_id.is_none() && self.peaceful_foreign_unit_at(pid, target) {
            return Err("a unit we are at peace with stands there".into());
        }
        let military: Vec<u32> = enemy_ids
            .iter()
            .cloned()
            .filter(|id| {
                let spec = &self.rules.units[self.units[id].kind];
                spec.class == "military"
                    && (spec.domain.as_deref() != Some("air")
                        || self.units[id].air_patrol_pos == Some(target))
            })
            .collect();
        if military.is_empty() && city_id.is_none() {
            return Err("nothing to attack".into());
        }
        self.consume_unit_attack(uid);
        // City Center garrisons are protected while the city stands.
        if city_id.is_none() && !military.is_empty() {
            let did = self.who_is_struck(military).unwrap();
            let defender = self.units[&did].clone();
            let attacker = self.units[&uid].clone();
            let downer = defender.owner;
            self.record_war_unit_participation(&attacker, downer);
            self.record_war_unit_participation(&defender, attacker.owner);
            // As in `do_attack`: the strengths are stated once, in
            // `ranged_strike_strengths`, so a controller deciding whether to
            // stand under this shot prices the shot the engine will fire.
            let (att, ds) = self
                .ranged_strike_strengths(uid, did, target)
                .expect("both combatants exist at the shot");
            let dmg = damage(att, ds, &self.rules.parameters, &mut self.rng);
            self.apply_unit_damage(uid, did, dmg);
            let defender_dead = self.units[&did].hp <= 0;
            // Observes only: the edge ledger (`game/combat_ledger.rs`).
            self.tally_edge_blow(EdgeBlow {
                attacker: &attacker,
                defender: &defender,
                attacker_strength: att,
                defender_strength: ds,
                damage_to_defender: dmg,
                damage_to_attacker: 0,
                defender_killed: defender_dead,
                attacker_killed: false,
            });
            self.record_emergency_combat(pid, downer, defender_dead);
            self.leave_a_battle(target, pid, downer, defender_dead);
            self.award_unit_combat_xp(uid, &defender, true, true, defender_dead);
            if !defender_dead {
                self.award_unit_combat_xp(did, &attacker, true, false, false);
            }
            if defender_dead {
                self.note_kill_moment(pid, &attacker, &defender);
                self.record_kill(pid, Some(&attacker.kind), &defender);
                self.note_barbarian_kill(uid);
                self.kill_rewards(&attacker, &defender);
                if self.has_ability(pid, "killer_of_cyrus") {
                    if let Some(attacker) = self.units.get_mut(&uid) {
                        attacker.hp = (attacker.hp + 30).min(100);
                    }
                }
                let downer = self.units[&did].owner;
                let prisoner = self.takes_prisoner(&attacker, &defender);
                self.remove_unit(did);
                self.on_unit_lost(downer);
                if let Some(kind) = prisoner {
                    self.place_prisoner(pid, kind, target);
                }
            }
        } else if let Some(cid) = city_id {
            let starting_hp = self.cities[&cid].hp;
            let defender = self.cities[&cid].owner;
            let attacker = self.units[&uid].clone();
            self.record_war_unit_participation(&attacker, defender);
            self.record_war_city_garrison_participation(cid, attacker.owner);
            self.record_emergency_attack_on_city(pid, defender);
            self.leave_a_battle(target, pid, defender, false);
            let (att, cs) = self.ranged_city_strengths(uid, cid).unwrap();
            let dmg = blow_on_a_city(att, cs, &self.rules.parameters, &mut self.rng);
            let mult = self.ranged_wall_share(&self.units[&uid]);
            self.city_take_damage(pid, cid, dmg, mult, false);
            if starting_hp <= 0 {
                // Shots after a Bombard attack has depleted the garrison
                // grant no XP and must not revive the city.
                self.cities.get_mut(&cid).unwrap().hp = 0;
            } else if self.cities[&cid].hp <= 0 && spec.siege {
                // Bombard-class shots may deplete a city, but still cannot
                // capture it. The depleting shot earns the city final-blow XP.
                self.cities.get_mut(&cid).unwrap().hp = 0;
                self.chronicle.siege.left_depleted += 1;
                let city_pos = self.cities[&cid].pos;
                let taker_ready = self.units.values().any(|unit| {
                    unit.owner == pid
                        && unit.moves_left > 0.0
                        && self.wdist(unit.pos, city_pos) <= 1
                        && self.rules.units[unit.kind].is_melee_capable()
                });
                if taker_ready {
                    self.chronicle.siege.depleted_with_a_taker_ready += 1;
                }
                self.award_shot_at_district_xp(uid, defender, target, 10.0);
            } else {
                // Ordinary ranged attacks cannot reduce Garrison Health
                // below 1 and earn the normal city-attack XP.
                self.cities.get_mut(&cid).unwrap().hp = self.cities[&cid].hp.max(1);
                self.award_shot_at_district_xp(uid, defender, target, 3.0);
            }
        }
        Ok(())
    }

    /// The Movement `unit` pays to pillage, before what it has at most is asked.
    /// Firaxis GlobalParameters.xml: PILLAGE_MOVEMENT_COST (3) and
    /// PILLAGE_ADVANCED_MOVEMENT_COST (1), the second with Depredation or as a
    /// Malón Raider.
    pub(crate) fn pillage_price(&self, unit: &Unit) -> f64 {
        let cheaply = crate::name!("pillage_cost");
        let of_its_kind = self.rules.units[unit.kind].effects.get_name(cheaply);
        if of_its_kind.unwrap_or(0.0) > 0.0 || self.promotion_effect(unit, cheaply) > 0.0 {
            1.0
        } else {
            3.0
        }
    }

    /// What a pillage takes from `unit` now. The game asks for the full price
    /// before the action: "3 Movement Points, or all your movement (if you have
    /// Movement Points of less than 3)" (Civilopedia_Concepts_Text.xml). So a
    /// Warrior pillages at 2 of 2, and Rocket Artillery at 2.5 of 3 is refused.
    fn ground_pillage_cost(&self, unit: &Unit) -> Option<f64> {
        let spec = &self.rules.units[unit.kind];
        if spec.class != "military"
            || spec.domain.as_deref() == Some("air")
            || self.is_embarked(unit)
            || unit.moves_left <= 0.0
        {
            return None;
        }
        let due = self.pillage_price(unit).min(self.unit_max_moves(unit.id));
        if unit.moves_left + 1e-9 >= due {
            return Some(due.min(unit.moves_left));
        }
        // The model also uses this action to clear a camp already under the
        // unit. That is distinct from spending movement on a native pillage.
        self.map
            .get(unit.pos)
            .is_some_and(|tile| tile.improvement.as_deref() == Some("barbarian_camp"))
            .then_some(unit.moves_left)
    }

    pub(crate) fn can_unit_pillage(&self, pid: usize, unit: &Unit) -> bool {
        unit.owner == pid
            && self.ground_pillage_cost(unit).is_some()
            && self.pillageable_at(pid, unit.pos)
    }

    /// `UNITOPERATION_PILLAGE_ROUTE` (`bd3ad0`): any unit that pillages wrecks a road too,
    /// for the same Movement: an enemy's or nobody's, and none that a district stands on.
    pub(in crate::game) fn can_pillage_road(&self, pid: usize, unit: &Unit) -> bool {
        let tile = &self.map.tiles[&unit.pos];
        let spec = &self.rules.units[unit.kind];
        let price = self.pillage_price(unit).min(self.unit_max_moves(unit.id));
        unit.owner == pid
            && spec.class == "military"
            && spec.domain.as_deref() != Some("air")
            && !self.is_embarked(unit)
            && unit.moves_left > 0.0
            && unit.moves_left + 1e-9 >= price
            && tile.road > 0
            && tile.district.is_none()
            && !tile.owner_city.is_some_and(|id| {
                self.league_pillage_spent(pid, id) && self.cities.contains_key(&id)
            })
            && self.city_at(unit.pos).is_none()
            && (self.territory_owner_at(unit.pos))
                .is_none_or(|owner| owner != pid && self.is_at_war(pid, owner))
    }

    /// It brings no loot, and the road is there to be repaired (`bd3c58`).
    pub(in crate::game) fn do_pillage_road(&mut self, pid: usize, uid: u32) -> Result<(), String> {
        let unit = self.own_unit(pid, uid)?;
        if !self.can_pillage_road(pid, &unit) {
            return Err("the unit cannot pillage a road here".into());
        }
        let price = self.pillage_price(&unit);
        self.map.tiles.get_mut(&unit.pos).unwrap().pillage_road();
        self.note_league_pillage(pid, unit.pos);
        let unit = self.units.get_mut(&uid).unwrap();
        unit.moves_left = (unit.moves_left - price).max(0.0);
        unit.acted = true;
        Ok(())
    }

    pub(in crate::game) fn do_pillage(&mut self, pid: usize, uid: u32) -> Result<(), String> {
        let unit = self.own_unit(pid, uid)?;
        let cost = self
            .ground_pillage_cost(&unit)
            .ok_or_else(|| "unit cannot pillage".to_string())?;
        self.pillage_tile(pid, uid, unit.pos, false, true)?;
        self.note_barbarian_pillage(uid);
        let unit = self.units.get_mut(&uid).unwrap();
        unit.moves_left -= cost;
        unit.acted = true;
        Ok(())
    }

    pub(in crate::game) fn do_air_rebase(
        &mut self,
        pid: usize,
        uid: u32,
        to: Pos,
    ) -> Result<(), String> {
        let unit = self.own_unit(pid, uid)?;
        let spec = &self.rules.units[unit.kind];
        if spec.domain.as_deref() != Some("air")
            || unit.moves_left <= 0.0
            || unit.pos == to
            || self.wdist(unit.pos, to) > self.air_rebase_range(uid)
            || !self.can_air_base_at(pid, to, Some(uid))
        {
            return Err("aircraft cannot rebase there".into());
        }
        self.relocate(uid, to);
        let aircraft = self.units.get_mut(&uid).unwrap();
        aircraft.moves_left = 0.0;
        aircraft.attacks_left = 0;
        aircraft.acted = true;
        aircraft.air_patrol = false;
        aircraft.air_patrol_pos = None;
        Ok(())
    }

    pub(in crate::game) fn air_strike_unit_bonus(&self, attacker: &Unit, defender: &Unit) -> f64 {
        let attacker_spec = &self.rules.units[attacker.kind];
        let defender_spec = &self.rules.units[defender.kind];
        let mut bonus = self.air_matchup_bonus(attacker, defender);
        // Cockpit Armor and Evasive Maneuvers name the opponent and no side.
        if attacker_spec.domain.as_deref() == Some("air") && is_anti_air(defender_spec) {
            bonus += self.promotion_effect(attacker, crate::name!("defend_anti_air"));
        }
        if defender_spec.domain.as_deref() == Some("sea") {
            bonus += self.promotion_effect(attacker, crate::name!("air_vs_naval"));
        } else if defender_spec.domain.as_deref() != Some("air") {
            bonus += self.promotion_effect(attacker, crate::name!("air_vs_land"));
        }
        // Tank Buster, for the rest, is in `matchup_bonus`.
        if attacker_spec.promotion_class == "air_fighter"
            && !matches!(
                defender_spec.promotion_class.as_str(),
                "light_cavalry" | "heavy_cavalry"
            )
            && defender_spec.domain.as_deref() != Some("air")
        {
            bonus += self.promotion_effect(attacker, crate::name!("vs_non_cavalry"));
        }
        bonus
    }

    pub(in crate::game) fn air_strike_unit_strength(
        &self,
        attacker: &Unit,
        defender: &Unit,
    ) -> f64 {
        let attacker_spec = &self.rules.units[attacker.kind];
        let defender_spec = &self.rules.units[defender.kind];
        self.unit_ranged_attack_strength(attacker) + self.air_strike_unit_bonus(attacker, defender)
            - if (attacker_spec.bombard_strength > 0.0
                && defender_spec.domain.as_deref() != Some("sea"))
                || (attacker_spec.ranged_strength > 0.0
                    && defender_spec.domain.as_deref() == Some("sea"))
            {
                17.0
            } else {
                0.0
            }
    }

    pub(in crate::game) fn do_air_patrol(
        &mut self,
        pid: usize,
        uid: u32,
        to: Pos,
    ) -> Result<(), String> {
        let unit = self.own_unit(pid, uid)?;
        let spec = &self.rules.units[unit.kind];
        if spec.domain.as_deref() != Some("air")
            || spec.siege
            || unit.moves_left <= 0.0
            || unit.attacks_left <= 0
            || self.map.get(to).is_none()
            || !self.can_deploy_fighter(&unit, to)
        {
            return Err("aircraft cannot patrol".into());
        }
        let unit = self.units.get_mut(&uid).unwrap();
        unit.air_patrol = true;
        unit.air_patrol_pos = Some(to);
        unit.moves_left = 0.0;
        unit.attacks_left = 0;
        unit.acted = true;
        self.reveal(pid, to, spec.sight);
        Ok(())
    }

    /// Isibongo upgrades the unit which actually takes a city to the highest
    /// formation tier Shaka's current civics permit.
    pub(in crate::game) fn apply_capture_formation_upgrade(&mut self, pid: usize, uid: u32) {
        if self.civ_effect(pid, crate::name!("capture_formation_upgrade")) <= 0.0 {
            return;
        }
        let Some(unit) = self.units.get(&uid) else {
            return;
        };
        let spec = &self.rules.units[unit.kind];
        if spec.class != "military" || spec.domain.as_deref() == Some("air") || !spec.can_formations
        {
            return;
        }
        let target = if self.formation_unlocked(pid, &unit.kind, 2) {
            2
        } else if self.formation_unlocked(pid, &unit.kind, 1) {
            1
        } else {
            0
        };
        let old = unit.formation;
        if target > old {
            self.set_unit_formation(uid, target);
            if old == 0 && target == 1 {
                bump(&mut self.players[pid], "corps");
            }
            self.note_formation_moment(pid, uid);
        }
    }

    /// Every unit able to deliver a device this turn: its id, where it would
    /// launch from, and how far it reaches.
    ///
    /// Civilization VI's rule, from the shipped Civilopedia
    /// (`LOC_PEDIA_CONCEPTS_PAGE_NUKES_1_CHAPTER_CONTENT_PARA_1`): a device "can
    /// then be used by any unit or improvement capable of deploying it on the
    /// map. This includes bomber aircraft, Nuclear Submarines, and the Missile
    /// Silo." The carriers are the `Units.WMDCapable` rows. A Nuclear Submarine
    /// launches at the device's own strike range. An aircraft drops the device
    /// and so reaches only as far as it can fly. One with less than half its health
    /// may not launch.
    pub(crate) fn wmd_carriers(&self, pid: usize, thermonuclear: bool) -> Vec<(u32, Pos, i32)> {
        let device_range = self.wmd_spec(thermonuclear).icbm_strike_range;
        self.units
            .iter()
            .filter(|(_, unit)| {
                unit.owner == pid
                    && unit.attacks_left > 0
                    && unit.moves_left > 0.0
                    && self.rules.units[unit.kind].wmd_capable
                    && self.healthy_enough_to_deliver(unit, unit.hp)
            })
            .map(|(uid, unit)| {
                let flies = self.rules.units[unit.kind].domain.as_deref() == Some("air");
                let reach = if flies {
                    self.unit_attack_range(*uid)
                } else {
                    device_range
                };
                (*uid, self.air_operation_origin(*uid), reach)
            })
            .collect()
    }

    fn wmd_spec(&self, thermonuclear: bool) -> &crate::rules::WmdSpec {
        &self.rules.wmds[if thermonuclear {
            "thermonuclear_device"
        } else {
            "nuclear_device"
        }]
    }

    /// Every way this civilization can put a device on `target` this turn,
    /// best first. `city` limits the silos to that city's; carriers answer to
    /// the empire, so they are offered either way.
    ///
    /// A silo goes first because a launch costs it nothing, where a carrier
    /// spends its attack. A city center is not a launch site: the only city
    /// launch the shipped game has is `CityManager.RequestCommand(fromCity,
    /// CityCommandTypes.WMD_STRIKE, …)` aimed from a silo's plot
    /// (`Base/Assets/UI/WorldInput.lua:2264-2272`), and the banner that offers
    /// it is `BANNERTYPE_MISSILE_SILO`.
    pub fn wmd_platforms(
        &self,
        pid: usize,
        city: Option<u32>,
        target: Pos,
        thermonuclear: bool,
    ) -> Vec<WmdPlatform> {
        let spec = self.wmd_spec(thermonuclear);
        let device_range = spec.icbm_strike_range;
        // Nothing launches from inside its own blast (`be7d98`, `2c9f1c`).
        let too_near = spec.blast_radius;
        let mut platforms = Vec::new();
        for owned in self
            .cities
            .values()
            .filter(|owned| owned.owner == pid && city.is_none_or(|named| named == owned.id))
        {
            let silos = owned.owned_tiles.iter();
            for position in silos.filter(|position| self.has_a_working_silo(**position)) {
                let distance = self.wdist(*position, target);
                if distance > too_near && distance <= device_range {
                    platforms.push(WmdPlatform {
                        kind: crate::name!("missile_silo"),
                        from: *position,
                        unit: None,
                        distance,
                    });
                }
            }
        }
        for (uid, from, reach) in self.wmd_carriers(pid, thermonuclear) {
            let distance = self.wdist(from, target);
            if distance > too_near && distance <= reach {
                platforms.push(WmdPlatform {
                    kind: self.units[&uid].kind,
                    from,
                    unit: Some(uid),
                    distance,
                });
            }
        }
        platforms.sort_by_key_shared(|platform| {
            (
                platform.unit.is_some(),
                platform.distance,
                platform.from.0,
                platform.from.1,
                platform.unit,
            )
        });
        platforms
    }

    pub(in crate::game) fn has_a_working_silo(&self, position: Pos) -> bool {
        let silo = Some(crate::name!("missile_silo"));
        let tile = self.map.tiles.get(&position);
        tile.is_some_and(|tile| tile.improvement == silo && !tile.pillaged)
    }

    /// Every place this civilization can launch a device from this turn, and how far it goes
    /// from there: the working silos, then the carriers.
    pub(crate) fn wmd_launchers(&self, pid: usize, thermonuclear: bool) -> Vec<(Pos, i32)> {
        let range = self.wmd_spec(thermonuclear).icbm_strike_range;
        let own = self.cities.values().filter(|city| city.owner == pid);
        let tiles = own.flat_map(|city| city.owned_tiles.iter().copied());
        let silos = tiles.filter(|position| self.has_a_working_silo(*position));
        let carriers = self.wmd_carriers(pid, thermonuclear).into_iter();
        silos
            .map(|position| (position, range))
            .chain(carriers.map(|(_, from, reach)| (from, reach)))
            .collect()
    }

    /// Whether a device from one of [`Self::wmd_launchers`] gets to `target`.
    pub(crate) fn wmd_can_reach(
        &self,
        launchers: &[(Pos, i32)],
        target: Pos,
        thermonuclear: bool,
    ) -> bool {
        // Nothing launches from inside its own blast.
        let too_near = self.wmd_spec(thermonuclear).blast_radius;
        launchers.iter().any(|&(from, reach)| {
            let distance = self.wdist(from, target);
            distance > too_near && distance <= reach
        })
    }

    /// Whom a device of `pid`'s going off on `blast` would hit that `pid` is at peace with:
    /// by their units, their cities or their empty land (`adc710`, asked of every tile).
    fn peaceful_under_the_blast(&self, pid: usize, blast: &[Pos]) -> BTreeSet<usize> {
        let peaceful = |owner: &usize| {
            *owner != pid && !self.players[*owner].is_barbarian && !self.is_at_war(pid, *owner)
        };
        blast
            .iter()
            .flat_map(|pos| {
                let units = self.unit_ids_at(*pos).iter();
                units
                    .map(|uid| self.units[uid].owner)
                    .chain(self.territory_owner_at(*pos))
            })
            .filter(peaceful)
            .collect()
    }

    /// Whether a device of `pid`'s going off on `blast` hits nobody it is at peace with.
    /// The menu offers those strikes alone, so nobody starts a war by picking from a list.
    pub(in crate::game) fn blast_spares_the_peaceful(&self, pid: usize, blast: &[Pos]) -> bool {
        self.peaceful_under_the_blast(pid, blast).is_empty()
    }

    /// Launch a stockpiled device. Range, blast radius and fallout duration
    /// are the shipped WMDs rows; the per-ring unit damage is the one number
    /// the database does not carry.
    pub(in crate::game) fn do_wmd_strike(
        &mut self,
        pid: usize,
        cid: u32,
        target: Pos,
        thermonuclear: bool,
    ) -> Result<(), String> {
        if self
            .cities
            .get(&cid)
            .filter(|city| city.owner == pid)
            .is_none()
        {
            return Err("launch city must be yours".into());
        }
        let device_key = if thermonuclear {
            "project_effect:thermonuclear_devices"
        } else {
            "project_effect:nuclear_devices"
        };
        if self.players[pid]
            .counters
            .get(device_key)
            .copied()
            .unwrap_or(0)
            <= 0
        {
            return Err("no device of that type in the stockpile".into());
        }
        let spec = self.rules.wmds[if thermonuclear {
            "thermonuclear_device"
        } else {
            "nuclear_device"
        }]
        .clone();
        if !self.map.tiles.contains_key(&target) {
            return Err("no such tile".into());
        }
        if !self.players[pid].explored.contains(&target) {
            return Err("target tile is unrevealed".into());
        }
        let carrier = self
            .wmd_platforms(pid, Some(cid), target, thermonuclear)
            .into_iter()
            .next()
            .ok_or_else(|| "target out of ICBM range".to_string())?;
        let platform = carrier.kind.to_string();
        let launched_from = carrier.from;
        // A strike on somebody at peace goes ahead where a surprise war could be declared,
        // and its launch declares it: the game's confirmation of that war runs the strike
        // and no declaration of its own (`Base/Assets/UI/WorldInput.lua:2143`,
        // `DeclareWarPopup.lua:94`). Every one of them is asked about before anything is
        // spent, so a refused strike leaves the world as it was.
        let blast: Vec<Pos> = self.wdisk(target, spec.blast_radius);
        let peaceful = self.peaceful_under_the_blast(pid, &blast);
        for owner in &peaceful {
            self.may_open_a_surprise_war(pid, *owner).map_err(|why| {
                format!("cannot nuke a civilization you are at peace with: {why}")
            })?;
        }
        let mut targeted_owners = BTreeSet::new();
        for position in &blast {
            let victims = self
                .unit_ids_at(*position)
                .iter()
                .map(|uid| self.units[uid].owner)
                .chain(self.city_at(*position).map(|c| self.cities[&c].owner))
                .chain(
                    self.defending_district_at(*position)
                        .map(|c| self.cities[&c].owner),
                );
            for owner in victims {
                if owner != pid && !self.players[owner].is_barbarian {
                    targeted_owners.insert(owner);
                }
            }
        }
        let fallout_until = self.turn.saturating_add(spec.fallout_duration);
        *self.players[pid]
            .counters
            .entry(device_key.to_string())
            .or_insert(0) -= 1;
        let launch_unit = carrier.unit.and_then(|uid| self.units.get(&uid).cloned());
        // Before the flight: guns and fighters fire only at whom they are at war with.
        // `apply` read whom the blow is struck at when there was no war, and found nobody.
        let struck_in_peace = self.blow_at(pid, target).is_none();
        for owner in &peaceful {
            // An ally of the last one declared on may be in the war already.
            if !self.is_at_war(pid, *owner) {
                self.do_declare_war(pid, *owner)?;
            }
        }
        let first_blow = self.blow_at(pid, target).filter(|_| struck_in_peace);
        if !self.device_gets_through(pid, carrier.unit, launched_from, target) {
            self.announce_lost_device(pid, target, thermonuclear, &targeted_owners);
            self.weary_of_launch(pid, first_blow);
            self.weary_of_being_struck(pid, first_blow);
            return Ok(());
        }
        bump(&mut self.players[pid], "wmd_strikes");
        let mut aggrieved: BTreeSet<usize> = BTreeSet::new();
        // The cities under the blast, named for the war ledger before the
        // detonation halves them.
        let struck_cities: Vec<(u32, usize, String)> = blast
            .iter()
            .filter_map(|position| self.city_at(*position))
            .filter_map(|cid| self.cities.get(&cid).map(|city| (cid, city)))
            .filter(|(_, city)| city.owner != pid)
            .map(|(cid, city)| (cid, city.owner, city.name.clone()))
            .collect();
        // Everything standing in the radius before the blast, so the record can
        // report what the device actually killed rather than what it aimed at.
        let exposed: Vec<u32> = blast
            .iter()
            .flat_map(|position| self.units_at(*position))
            .collect();
        let stood = self.owners_of(&exposed);
        let exposed_military = exposed
            .iter()
            .filter_map(|unit| self.units.get(unit))
            .filter(|unit| unit.owner != pid && self.rules.units[unit.kind].class == "military")
            .cloned()
            .collect::<Vec<_>>();
        for defender in &exposed_military {
            self.record_war_unit_participation(defender, pid);
        }
        for position in blast.iter().copied() {
            if let Some(owner) = self
                .map
                .get(position)
                .and_then(|tile| tile.owner_city)
                .and_then(|c| self.cities.get(&c))
                .map(|c| c.owner)
            {
                if owner != pid {
                    aggrieved.insert(owner);
                }
            }
        }
        self.detonate(&blast, fallout_until, Some(pid));
        // A detonation belongs in the account of the war it was used in — on
        // the city it hit where it hit one, and otherwise on the front whose
        // land took it.
        let mut struck_owners: BTreeSet<usize> = BTreeSet::new();
        let mut struck_names: Vec<String> = Vec::new();
        for (_, owner, name) in struck_cities {
            struck_owners.insert(owner);
            struck_names.push(name.clone());
            self.record_war_moment(pid, owner, "nuclear_strike", Some(name), Some(target));
        }
        for owner in &aggrieved {
            if !struck_owners.contains(owner) {
                self.record_war_moment(pid, *owner, "nuclear_strike", None, Some(target));
            }
        }
        let units_destroyed = exposed
            .into_iter()
            .filter(|uid| !self.units.contains_key(uid))
            .count() as u32;
        let victims: BTreeSet<usize> = targeted_owners
            .union(&aggrieved)
            .copied()
            .filter(|owner| *owner != pid)
            .collect();
        if let Some(launcher) = &launch_unit {
            for owner in &victims {
                self.record_war_unit_participation(launcher, *owner);
            }
        }
        let strike = NuclearStrike {
            id: self.allocate_conflict_id(),
            turn: self.turn,
            attacker: pid,
            target,
            thermonuclear,
            platform,
            launched_from,
            blast_radius: spec.blast_radius,
            fallout_until,
            victims: victims.clone(),
            cities: struck_names.clone(),
            units_destroyed,
        };
        self.announce_nuclear_strike(&strike, &struck_names);
        if !struck_names.is_empty() {
            self.call_nuclear_emergency(pid);
        }
        self.chronicle.nuclear_strikes_mut().push(strike);
        // A client animates the tail of this list and a log describes it; the
        // full history of a long nuclear war is not worth carrying in every
        // frame forever.
        const STRIKES_KEPT: usize = 32;
        if self.chronicle.nuclear_strikes.len() > STRIKES_KEPT {
            let excess = self.chronicle.nuclear_strikes.len() - STRIKES_KEPT;
            self.chronicle.nuclear_strikes_mut().drain(..excess);
        }
        self.weary_of_launch(pid, first_blow);
        self.weary_of_being_struck(pid, first_blow);
        // After the strike is on record: it may be what ends the world.
        self.lost_among(stood);
        Ok(())
    }

    /// Tell the world. A detonation is not private news: the launcher's own
    /// log, every civilization that lost something to it, and every other
    /// living major all get an entry, and all three are marked important so a
    /// log scrolling at speed holds them instead of letting the largest event
    /// in the game slide past between two city-growth notices.
    pub(in crate::game) fn announce_nuclear_strike(
        &mut self,
        strike: &NuclearStrike,
        struck_names: &[String],
    ) {
        let attacker = strike.attacker;
        let weapon = if strike.thermonuclear {
            "thermonuclear device"
        } else {
            "nuclear device"
        };
        // Name the place it landed on: the city if it hit one, otherwise the
        // civilization whose ground took it, otherwise bare coordinates.
        let place = struck_names.first().cloned().or_else(|| {
            strike
                .victims
                .iter()
                .next()
                .map(|victim| format!("{} territory", self.civ_name(*victim)))
        });
        let where_it_landed = match &place {
            Some(place) => format!(" on {place}"),
            None => String::new(),
        };
        let toll = match strike.units_destroyed {
            0 => String::new(),
            1 => " · 1 unit lost".to_string(),
            count => format!(" · {count} units lost"),
        };
        let from = match strike.platform.as_str() {
            "missile_silo" => " from a Missile Silo",
            "nuclear_submarine" => " from a Nuclear Submarine",
            "bomber" => " from a Bomber",
            "jet_bomber" => " from a Jet Bomber",
            _ => "",
        };
        self.note_important(
            attacker,
            "Nuclear",
            format!("detonated a {weapon}{where_it_landed}{from}{toll}"),
            Some(strike.target),
        );
        let aggressor = self.civ_name(attacker);
        for victim in strike.victims.iter().copied() {
            // A device that lands on open ground has no city to name, and
            // "…: was struck" is not a sentence. Name the ground instead.
            let hit = match struck_names.first() {
                Some(city) => format!("{city} was struck"),
                None => format!("{} territory was struck", self.civ_name(victim)),
            };
            self.note_important(
                victim,
                "Nuclear",
                format!("{aggressor} detonated a {weapon}: {hit}{toll}"),
                Some(strike.target),
            );
        }
        // Nobody misses a mushroom cloud, whatever the fog says.
        let bystanders: Vec<usize> = self
            .players
            .iter()
            .filter(|player| {
                player.alive
                    && player.is_major()
                    && player.id != attacker
                    && !strike.victims.contains(&player.id)
            })
            .map(|player| player.id)
            .collect();
        for bystander in bystanders {
            self.note_important(
                bystander,
                "Nuclear",
                format!("{aggressor} detonated a {weapon}{where_it_landed}"),
                Some(strike.target),
            );
        }
    }

    /// City Center strengths against a selected military target. The action
    /// still owns visibility, legality and target selection.
    pub(crate) fn city_unit_strike_strengths(&self, cid: u32, uid: u32) -> Option<(f64, f64)> {
        let city = self.cities.get(&cid)?;
        let d = self.units.get(&uid)?;
        let def = self.strength_under_city_fire(d, city.owner, true);
        let emergency_bonus = self.players[city.owner]
            .counters
            .get(&format!("emergency_city_strike_vs:{}", d.owner))
            .copied()
            .unwrap_or(0) as f64;
        let att = self.city_ranged_strength(cid) + emergency_bonus;
        Some((att, def))
    }

    pub(in crate::game) fn do_city_strike(
        &mut self,
        pid: usize,
        cid: u32,
        target: Pos,
    ) -> Result<(), String> {
        match self.cities.get(&cid) {
            Some(c) if c.owner == pid => {}
            _ => return Err("not your city".into()),
        }
        if !self.city_can_strike(&self.cities[&cid]) {
            return Err("city cannot strike".into());
        }
        if self.wdist(self.cities[&cid].pos, target) > 2 {
            return Err("out of range".into());
        }
        if self.city_at(target).is_some() || self.defending_district_at(target).is_some() {
            return Err("cities cannot strike defensible districts".into());
        }
        let visible = self.player_vision_frame(pid);
        let viewers = self.visibility_viewers(pid);
        if !self.combat_target_visible_at(pid, target, visible.as_ref(), &viewers) {
            return Err("target is not visible".into());
        }
        if !self.has_line_of_sight(self.cities[&cid].pos, target, true) {
            return Err("line of sight blocked".into());
        }
        // See `peaceful_foreign_unit_at`. The scan below is existential and
        // would happily name the barbarian standing beside a rival's Trader.
        if self.peaceful_foreign_unit_at(pid, target) {
            return Err("a unit we are at peace with stands there".into());
        }
        let enemies: Vec<u32> = self
            .unit_ids_at(target)
            .iter()
            .filter(|id| {
                let o = &self.units[id];
                o.owner != pid
                    && self.is_at_war(pid, o.owner)
                    && self.unit_currently_visible_to(**id, pid)
            })
            .copied()
            .collect();
        if enemies.is_empty() {
            return Err("no enemy target".into());
        }
        let military: Vec<u32> = enemies
            .iter()
            .cloned()
            .filter(|id| self.rules.units[self.units[id].kind].class == "military")
            .collect();
        if military.is_empty() {
            return Err("no enemy military target".into());
        }
        let did = self.who_is_struck(military).unwrap();
        let d = self.units[&did].clone();
        self.record_war_unit_participation(&d, pid);
        let (att, ds) = self.city_unit_strike_strengths(cid, did).unwrap();
        let dmg = damage(att, ds, &self.rules.parameters, &mut self.rng);
        self.units.get_mut(&did).unwrap().hp -= dmg;
        let defender_dead = self.units[&did].hp <= 0;
        self.record_emergency_combat(pid, d.owner, defender_dead);
        self.leave_a_battle(target, pid, d.owner, defender_dead);
        if !defender_dead {
            self.award_district_fire_xp(did, pid);
        } else {
            self.record_kill(pid, None, &d);
            let downer = self.units[&did].owner;
            self.remove_unit(did);
            self.on_unit_lost(downer);
        }
        let city = self.cities.get_mut(&cid).unwrap();
        if city.struck {
            city.extra_strikes_used += 1;
        }
        city.struck = true;
        Ok(())
    }

    pub(in crate::game) fn do_encampment_strike(
        &mut self,
        pid: usize,
        cid: u32,
        target: Pos,
    ) -> Result<(), String> {
        let city = self
            .cities
            .get(&cid)
            .filter(|city| city.owner == pid)
            .ok_or_else(|| "not your city".to_string())?;
        let position = self
            .city_district_family_position(city, crate::name!("encampment"))
            .ok_or_else(|| "city has no Encampment".to_string())?;
        self.do_defending_district_strike(pid, cid, position, target)
    }

    /// The two strengths a shot at a city resolves with, `(shooter, city)`,
    /// shared by `do_ranged` and the combat forecast.
    pub fn ranged_city_strengths(&self, uid: u32, cid: u32) -> Option<(f64, f64)> {
        let shooter = self.units.get(&uid)?;
        let city = self.cities.get(&cid)?;
        let attack = self.unit_ranged_attack_strength(shooter)
            + self.promotion_effect(shooter, crate::name!("ranged_vs_district"))
            + self.siege_trait_bonus(shooter)
            + self.ground_strength(shooter, city.pos)
            + self.vs_bonus(shooter, city.owner)
            + self.matchup_bonus_against_player(shooter.owner, city.owner)
            - self.ranged_district_penalty(shooter);
        Some((self.shot_strength(shooter, attack), self.city_strength(cid)))
    }

    /// [`Self::ranged_city_strengths`] for a shot at the Encampment, or another
    /// district with a garrison, that stands at `target`.
    pub(in crate::game) fn ranged_encampment_strengths(
        &self,
        shooter: &Unit,
        cid: u32,
        target: Pos,
    ) -> (f64, f64) {
        let defender = self.cities[&cid].owner;
        let attack = self.unit_ranged_attack_strength(shooter)
            + self.ground_strength(shooter, target)
            + self.vs_bonus(shooter, defender)
            + self.matchup_bonus_against_player(shooter.owner, defender)
            + self.promotion_effect(shooter, crate::name!("ranged_vs_district"))
            + self.siege_trait_bonus(shooter)
            - self.ranged_district_penalty(shooter);
        (
            strength_in_a_blow(attack, shooter.hp),
            self.defending_district_strength(cid, target),
        )
    }

    /// [`Self::city_melee_exchange_strengths`] for a district with a garrison.
    pub(in crate::game) fn encampment_melee_exchange_strengths(
        &self,
        attacker: &Unit,
        cid: u32,
        target: Pos,
        embarked: bool,
    ) -> (f64, f64) {
        let defender = self.cities[&cid].owner;
        let mut attack = self.melee_strength_against_district(attacker, defender, target);
        if embarked && self.promotion_effect(attacker, crate::name!("amphibious")) == 0.0 {
            attack -= 10.0;
        }
        let mut defense = self.defending_district_strength(cid, target);
        if self.crosses_river(attacker.pos, target)
            && !self.unit_ignores_river_combat_penalty(attacker)
        {
            defense += 5.0;
        }
        (strength_in_a_blow(attack, attacker.hp), defense)
    }

    /// [`Self::city_unit_strike_strengths`] for a district that strikes by its
    /// own walls and not by the city's.
    pub(in crate::game) fn district_unit_strike_strengths(
        &self,
        cid: u32,
        district: &DefendingDistrict,
        defender: &Unit,
    ) -> (f64, f64) {
        let city = &self.cities[&cid];
        let defense = self.strength_under_city_fire(defender, city.owner, false);
        let emergency_bonus = self.players[city.owner]
            .counters
            .get(&format!("emergency_city_strike_vs:{}", defender.owner))
            .copied()
            .unwrap_or(0) as f64;
        let walls = self.city_max_wall_hp(city);
        let attack = self.strike_from_behind_walls(cid, district.pos, district.wall_hp, walls)
            + emergency_bonus;
        (attack, defense)
    }

    /// City melee strengths shared by the resolver and capture estimates.
    /// Embarked units attack with their land strength and a landing penalty;
    /// their embarked defensive strength is not an attack strength.
    pub fn city_melee_exchange_strengths(&self, uid: u32, cid: u32) -> Option<(f64, f64)> {
        let attacker = self.units.get(&uid)?;
        let city = self.cities.get(&cid)?;
        let unamphibious = self.promotion_effect(attacker, crate::name!("amphibious")) == 0.0;
        let ignores_river = self.unit_ignores_river_combat_penalty(attacker);
        let mut attack = self.melee_strength_against_district(attacker, city.owner, city.pos);
        if self.is_embarked(attacker) && unamphibious {
            attack -= 10.0;
        }
        let defense = self.city_strength(cid)
            + if self.crosses_river(attacker.pos, city.pos) && !ignores_river {
                5.0
            } else {
                0.0
            };
        Some((strength_in_a_blow(attack, attacker.hp), defense))
    }
}

#[cfg(test)]
mod lake_landing_tests;

#[cfg(test)]
mod closed_border_and_stack_combat_tests {
    use super::*;

    pub(super) fn flat_combat_game(players: usize) -> Game {
        let mut game = Game::new_full(players, 24, 18, 19, 250, 0, true);
        for uid in game.units.keys().copied().collect::<Vec<_>>() {
            game.remove_unit(uid);
        }
        game.map.clear_rivers();
        for tile in game.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.hills = false;
            tile.feature = None;
            tile.owner_city = None;
            tile.district = None;
            tile.road = 0;
            tile.cliff_edges = [false; 6];
        }
        game.current = 0;
        game
    }

    #[test]
    fn melee_attack_refuses_hostile_in_closed_neutral_borders_and_allows_open_or_war() {
        let mut game = flat_combat_game(2);
        let barb = game.players.iter().find(|p| p.is_barbarian).unwrap().id;
        let rival_city = crate::hex::offset_to_axial(10, 8);
        let rival_coast = crate::hex::offset_to_axial(9, 8);
        let open_coast = crate::hex::offset_to_axial(8, 8);
        game.map.tiles.get_mut(&rival_coast).unwrap().terrain = crate::name!("coast");
        game.map.tiles.get_mut(&open_coast).unwrap().terrain = crate::name!("coast");
        let cid = game.place_city(1, rival_city, Some("Neutral".into()));
        game.map.tiles.get_mut(&rival_coast).unwrap().owner_city = Some(cid);

        let ironclad = game.spawn_test_unit("ironclad", 0, open_coast);
        let _barb_galley = game.spawn_test_unit("galley", barb, rival_coast);

        // Before Early Empire, neutral borders are still open.
        assert!(game.melee_order_is_legal(0, ironclad, rival_coast));

        // Once the border owner unlocks Early Empire, borders are enforced.
        game.players[1].civics.insert(crate::name!("early_empire"));
        assert!(
            !game.melee_order_is_legal(0, ironclad, rival_coast),
            "Ironclad must not melee-attack a Barbarian inside closed neutral Coast"
        );
        assert!(
            game.apply(
                0,
                &Action::Attack {
                    unit: ironclad,
                    target: rival_coast,
                },
            )
            .is_err(),
            "do_attack must reject melee strike across closed neutral borders"
        );

        // With Open Borders from the plot owner, melee onto the Barbarian is legal.
        game.players[1].open_borders_until.insert(0, game.turn + 30);
        assert!(
            game.melee_order_is_legal(0, ironclad, rival_coast),
            "Open Borders lets Ironclad melee-attack the Barbarian on neutral Coast"
        );

        // Without Open Borders, fogged closed_borders marker also blocks melee.
        game.players[1].open_borders_until.remove(&0);
        game.map.tiles.get_mut(&rival_coast).unwrap().owner_city = None;
        game.closed_borders.insert(rival_coast);
        assert!(
            !game.melee_order_is_legal(0, ironclad, rival_coast),
            "closed_borders marker blocks melee strike into unseen neutral border"
        );

        // At war with the plot owner, melee is legal.
        game.closed_borders.clear();
        game.map.tiles.get_mut(&rival_coast).unwrap().owner_city = Some(cid);
        game.at_war.insert(pair(0, 1));
        assert!(
            game.melee_order_is_legal(0, ironclad, rival_coast),
            "at war with plot owner, melee attack onto the plot is legal"
        );
    }

    /// The wounds it took off with and those it has over the target: 156 of 170
    /// logged strikes with anti-air fire on the way.
    #[test]
    fn anti_air_fire_counts_once_and_older_wounds_twice() {
        assert_eq!(air_strike_strength(100.0, 100, 100), 100.0);
        let left = |took_off_with: i32, hp: i32| air_strike_strength(100.0, took_off_with, hp);
        assert_eq!(left(100, 70), 100.0 - wounded_penalty(70));
        assert_eq!(left(90, 50), 95.0 - wounded_penalty(90));
        assert_eq!(left(80, 80), 100.0 - 2.0 * wounded_penalty(80));
        // One that will not come back is past its last hit point.
        assert_eq!(left(100, -50), 85.0);
    }
}
