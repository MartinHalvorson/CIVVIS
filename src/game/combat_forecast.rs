//! What a blow would do, before it is struck.
//!
//! Every attack in a 4X is a decision about two numbers, and until this the
//! player had to make it blind: the strengths existed only inside the resolver.
//! This reads the same exchange the resolver will use
//! (`melee_exchange_strengths`, `ranged_strike_strengths`,
//! `city_melee_exchange_strengths`, `ranged_city_strengths`, the two of an
//! Encampment, and `city_unit_strike_strengths` and
//! `district_unit_strike_strengths` for what a city fires itself) and centres it
//! the same way (`expected_damage`), so a forecast cannot drift from the blow.
//!
//! It answers only for a strike `legal_actions` offers the seat right now. That
//! is what keeps it from reading a unit through the fog: the enumeration has
//! already asked about war, range, line of sight and visibility.

use super::*;

/// One blow, as the player should expect it. The roll lands 19% either
/// side of the centre at most (`damage`), which is what `low`/`high` report.
#[derive(Clone, Debug, PartialEq)]
pub struct CombatForecast {
    pub ranged: bool,
    pub attacker_strength: f64,
    pub defender_strength: f64,
    /// The unit type or city name standing in the way.
    pub defender_name: String,
    pub defender_is_city: bool,
    /// An Encampment, or another district with a garrison of its own. One whose
    /// garrison is gone (`defender_hp` 0) takes no blow: a melee unit walks in
    /// and pillages it, and a shot does nothing.
    pub defender_is_fort: bool,
    pub defender_hp: i32,
    /// Outer defenses still standing, for a city or an Encampment, and what they
    /// stand at when whole.
    pub defender_walls: i32,
    pub defender_walls_max: i32,
    /// The share of a roll the walls lose: 15% to a sword, half to an arrow,
    /// all of it to a siege gun or beside a Battering Ram.
    pub walls_share: f64,
    /// Beside a Siege Tower the blow lands on the city as if it had no walls.
    pub past_the_walls: bool,
    /// The blow itself, before any walls. What the defender loses is
    /// [`Self::health_lost`].
    pub damage_dealt: f64,
    /// Zero for a shot: nothing answers one.
    pub damage_taken: f64,
}

impl CombatForecast {
    /// The lowest and highest a centre can roll, as `damage` rounds them.
    pub fn roll_range(mean: f64, parameters: &Parameters) -> (i32, i32) {
        if mean <= 0.0 {
            return (0, 0);
        }
        let centre = parameters.blow_mean();
        (
            ((mean * (parameters.blow_low() / centre)).round() as i32).clamp(1, 100),
            ((mean * (parameters.blow_high() / centre)).round() as i32).clamp(1, 100),
        )
    }

    /// The lowest, middle and highest this blow can roll.
    fn rolls(&self, parameters: &Parameters) -> [i32; 3] {
        if self.damage_dealt <= 0.0 {
            return [0; 3];
        }
        let cap = if self.defender_is_city {
            CITY_BLOW_CAP
        } else {
            100
        };
        let centre = parameters.blow_mean();
        [parameters.blow_low(), centre, parameters.blow_high()]
            .map(|roll| ((self.damage_dealt * (roll / centre)).round() as i32).clamp(1, cap))
    }

    /// What the defender's health loses at the lowest, middle and highest
    /// roll. Standing walls hold back their share of a blow on a city, by the
    /// rule the blow itself follows ([`Game::city_damage_through_walls`]).
    pub fn health_lost(&self, parameters: &Parameters) -> [i32; 3] {
        self.rolls(parameters).map(|roll| {
            if self.past_the_walls {
                roll
            } else {
                Game::city_damage_through_walls(roll, self.defender_walls, self.defender_walls_max)
            }
        })
    }

    /// What the walls lose at the lowest, middle and highest roll.
    pub fn walls_lost(&self, parameters: &Parameters) -> [i32; 3] {
        self.rolls(parameters)
            .map(|roll| Game::wall_loss(roll, self.walls_share).min(self.defender_walls))
    }
}

impl Game {
    /// Unrounded centre for planners that scale a blow before rounding.
    #[inline]
    pub(crate) fn combat_centre(&self, att: f64, def: f64) -> f64 {
        if self.base_ruleset.uses_bbg() {
            self.rules.parameters.blow_mean() * blow_scale(att, def)
        } else {
            blow_centre(att, def)
        }
    }

    /// Project the die without drawing it. The league's one face is certain
    /// down to the last hit point, including the resolver's rounding. Leave
    /// ordinary plans at their continuous centre between the twelve faces.
    #[inline]
    pub(crate) fn planned_blow(&self, att: f64, def: f64) -> f64 {
        let centre = self.combat_centre(att, def);
        if self.base_ruleset.uses_bbg() && self.rules.parameters.blow_faces() == 1 {
            centre.round()
        } else {
            centre
        }
    }

    #[inline]
    pub(crate) fn expected_damage(&self, att: f64, def: f64) -> f64 {
        self.planned_blow(att, def).clamp(1.0, 100.0)
    }

    /// The league's certain blow can take a whole city. Ordinary heuristics
    /// keep their historical 100 HP cap.
    #[inline]
    pub(crate) fn expected_city_damage(&self, att: f64, def: f64) -> f64 {
        if self.base_ruleset.uses_bbg() {
            self.planned_blow(att, def)
                .clamp(1.0, f64::from(CITY_BLOW_CAP))
        } else {
            expected_damage(att, def)
        }
    }

    #[inline]
    pub(crate) fn combat_roll_max(&self) -> f64 {
        if self.base_ruleset.uses_bbg() {
            let p = &self.rules.parameters;
            p.blow_high() / p.blow_mean()
        } else {
            BLOW_HIGH_SHARE
        }
    }

    #[inline]
    pub(crate) fn combat_roll_min(&self) -> f64 {
        if self.base_ruleset.uses_bbg() {
            let p = &self.rules.parameters;
            p.blow_low() / p.blow_mean()
        } else {
            BLOW_LOW_SHARE
        }
    }

    /// [`expected_damage`] with the die of this game's own rules, for a blow
    /// that takes `cap` at most.
    fn mean_damage(&self, att: f64, def: f64, cap: i32) -> f64 {
        (self.rules.parameters.blow_mean() * blow_scale(att, def)).clamp(1.0, f64::from(cap))
    }

    pub fn combat_forecast(
        &self,
        pid: usize,
        uid: u32,
        target: Pos,
        ranged: bool,
    ) -> Option<CombatForecast> {
        let offered = self.legal_actions(pid).iter().any(|action| match action {
            Action::Attack { unit, target: to } => !ranged && *unit == uid && *to == target,
            Action::Ranged { unit, target: to } => ranged && *unit == uid && *to == target,
            _ => false,
        });
        if !offered {
            return None;
        }
        if let Some(cid) = self.defending_district_at(target) {
            return self.fort_forecast(uid, cid, target, ranged);
        }
        // A garrison cannot be targeted: the blow hits the city.
        let city = self.city_at(target).filter(|cid| {
            let owner = self.cities[cid].owner;
            owner != pid && self.is_at_war(pid, owner)
        });
        if let Some(cid) = city {
            return self.city_forecast(uid, cid, ranged);
        }
        // One of the units there takes the blow, as `do_attack` picks one.
        let military = self.unit_ids_at(target).iter().copied().filter(|id| {
            self.units.get(id).is_some_and(|unit| {
                let spec = &self.rules.units[unit.kind];
                unit.owner != pid
                    && self.is_at_war(pid, unit.owner)
                    && spec.class == "military"
                    && spec.domain.as_deref() != Some("air")
                    && (!ranged || self.unit_currently_visible_to(unit.id, pid))
            })
        });
        let defender = &self.units[&self.who_is_struck(military)?];
        let (attacker_strength, defender_strength) = if ranged {
            self.ranged_strike_strengths(uid, defender.id, target)?
        } else {
            self.melee_exchange_strengths(uid, defender.id)?
        };
        Some(CombatForecast {
            ranged,
            attacker_strength,
            defender_strength,
            defender_name: defender.kind.to_string(),
            defender_is_city: false,
            defender_is_fort: false,
            defender_hp: defender.hp,
            defender_walls: 0,
            defender_walls_max: 0,
            walls_share: 0.0,
            past_the_walls: false,
            damage_dealt: self.mean_damage(attacker_strength, defender_strength, 100),
            damage_taken: if ranged || !self.strikes_back(defender) {
                0.0
            } else {
                self.mean_damage(defender_strength, attacker_strength, 100)
            },
        })
    }

    /// What a strike of `pid`'s own city, or of a district of it with walls,
    /// would do: `action` is one of the three such strikes `legal_actions` offers.
    pub fn city_strike_forecast(&self, pid: usize, action: &Action) -> Option<CombatForecast> {
        let (cid, target, from) = match *action {
            Action::CityStrike { city, target } => (city, target, None),
            Action::EncampmentStrike { city, target } => {
                let held = self.cities.get(&city)?;
                let from = self.city_district_family_position(held, crate::name!("encampment"))?;
                (city, target, Some(from))
            }
            Action::DistrictStrike {
                city,
                source,
                target,
            } => (city, target, Some(source)),
            _ => return None,
        };
        if !self.legal_actions(pid).contains(action) {
            return None;
        }
        let military = self.unit_ids_at(target).iter().copied().filter(|id| {
            self.units.get(id).is_some_and(|unit| {
                unit.owner != pid
                    && self.is_at_war(pid, unit.owner)
                    && self.rules.units[unit.kind].class == "military"
                    && self.unit_currently_visible_to(*id, pid)
            })
        });
        let defender = &self.units[&self.who_is_struck(military)?];
        let (attacker_strength, defender_strength) = match from {
            None => self.city_unit_strike_strengths(cid, defender.id)?,
            Some(from) => {
                let district = self.defending_district_state(cid, from)?;
                self.district_unit_strike_strengths(cid, &district, defender)
            }
        };
        Some(CombatForecast {
            ranged: true,
            attacker_strength,
            defender_strength,
            defender_name: defender.kind.to_string(),
            defender_is_city: false,
            defender_is_fort: false,
            defender_hp: defender.hp,
            defender_walls: 0,
            defender_walls_max: 0,
            walls_share: 0.0,
            past_the_walls: false,
            damage_dealt: self.mean_damage(attacker_strength, defender_strength, 100),
            damage_taken: 0.0,
        })
    }

    /// [`Self::city_forecast`] for an Encampment, as `do_encampment_melee` and
    /// `do_encampment_ranged` ask.
    fn fort_forecast(
        &self,
        uid: u32,
        cid: u32,
        target: Pos,
        ranged: bool,
    ) -> Option<CombatForecast> {
        let attacker = self.units.get(&uid)?;
        let fort = self.defending_district_state(cid, target)?;
        let ((attacker_strength, defender_strength), walls_share, past_the_walls) = if ranged {
            let strengths = self.ranged_encampment_strengths(attacker, cid, target);
            (strengths, self.ranged_wall_share(attacker), false)
        } else {
            let spec = &self.rules.units[attacker.kind];
            let (ram, tower) =
                self.siege_support_effects(attacker.owner, cid, target, &spec.promotion_class);
            let afloat = self.is_embarked(attacker);
            (
                self.encampment_melee_exchange_strengths(attacker, cid, target, afloat),
                self.melee_wall_damage(attacker.owner, spec, cid, ram),
                tower,
            )
        };
        let stands = fort.hp > 0;
        let mean = |blow: bool, attack: f64, defense: f64| {
            if blow {
                self.mean_damage(attack, defense, 100)
            } else {
                0.0
            }
        };
        Some(CombatForecast {
            ranged,
            attacker_strength,
            defender_strength,
            defender_name: fort.kind.to_string(),
            defender_is_city: false,
            defender_is_fort: true,
            defender_hp: fort.hp.max(0),
            defender_walls: fort.wall_hp,
            defender_walls_max: self.city_max_wall_hp(&self.cities[&cid]),
            walls_share,
            past_the_walls,
            damage_dealt: mean(stands, attacker_strength, defender_strength),
            damage_taken: mean(stands && !ranged, defender_strength, attacker_strength),
        })
    }

    fn city_forecast(&self, uid: u32, cid: u32, ranged: bool) -> Option<CombatForecast> {
        let city = self.cities.get(&cid)?;
        let (attacker_strength, defender_strength) = if ranged {
            self.ranged_city_strengths(uid, cid)?
        } else {
            self.city_melee_exchange_strengths(uid, cid)?
        };
        let attacker = self.units.get(&uid)?;
        // As `do_attack` and `do_ranged` ask, in the same words.
        let (walls_share, past_the_walls) = if ranged {
            (self.ranged_wall_share(attacker), false)
        } else {
            let spec = &self.rules.units[attacker.kind];
            let (ram, tower) =
                self.siege_support_effects(attacker.owner, cid, city.pos, &spec.promotion_class);
            (
                self.melee_wall_damage(attacker.owner, spec, cid, ram),
                tower,
            )
        };
        Some(CombatForecast {
            ranged,
            attacker_strength,
            defender_strength,
            defender_name: city.name.to_string(),
            defender_is_city: true,
            defender_is_fort: false,
            defender_hp: city.hp,
            defender_walls: city.wall_hp,
            defender_walls_max: self.city_max_wall_hp(city),
            walls_share,
            past_the_walls,
            damage_dealt: self.mean_damage(attacker_strength, defender_strength, CITY_BLOW_CAP),
            damage_taken: if ranged {
                0.0
            } else {
                self.mean_damage(defender_strength, attacker_strength, 100)
            },
        })
    }
}
