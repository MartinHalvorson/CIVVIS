//! Healing: how fast a unit heals, where, and from what.
//!
//! `unit_heal_rate` (and its `_at`/`_for` forms), healing locations and the
//! stamp that caches them, and Holy Waters' heal.
//!
//! Moved verbatim out of the main `impl Game` block in `game.rs`
//! (2026-11-05). Methods the rest of `game` calls are `pub(super)`; public
//! methods stay public; the code is otherwise unchanged.

use std::sync::OnceLock;

use super::*;

struct HealingNames {
    holy_site: Name,
    holy_site_heal: Name,
    holy_waters_heal: Name,
    unit_heal_full: Name,
    religious_unit_heal_full: Name,
    monastery: Name,
    adjacent_heal: Name,
    heal_enemy_territory: Name,
    heal_neutral_territory: Name,
}

impl HealingNames {
    #[inline]
    fn get() -> &'static Self {
        static NAMES: OnceLock<HealingNames> = OnceLock::new();
        NAMES.get_or_init(|| Self {
            holy_site: crate::name!("holy_site"),
            holy_site_heal: crate::name!("holy_site_heal"),
            holy_waters_heal: crate::name!("holy_waters_heal"),
            unit_heal_full: crate::name!("unit_heal_full"),
            religious_unit_heal_full: crate::name!("religious_unit_heal_full"),
            monastery: crate::name!("monastery"),
            adjacent_heal: crate::name!("adjacent_heal"),
            heal_enemy_territory: crate::name!("heal_enemy_territory"),
            heal_neutral_territory: crate::name!("heal_neutral_territory"),
        })
    }
}

/// Gathering Storm's `STRATEGIC_RESOURCE_MINIMUM_FOR_UNIT_HEALING`: the
/// amount of the required resource that permits passive recovery.
pub(crate) const MIN_STOCKPILE_FOR_UNIT_HEALING: f64 = 1.0;

impl Game {
    /// Classify a tile from a unit owner's perspective for passive healing.
    /// Only a City Center has a rate of its own (`COMBAT_HEAL_CITY_GARRISON`); any other
    /// district is ground like the rest. Any foreign civilization's territory is
    /// rival territory even when Open Borders or peace applies.
    pub fn healing_location(&self, owner: usize, pos: Pos) -> HealingLocation {
        let Some(index) = self.map.tiles.index_of(pos) else {
            return if self.city_at(pos).is_some() {
                HealingLocation::CityCenter
            } else {
                HealingLocation::NeutralTerritory
            };
        };
        let tile = &self.map.tiles.values().as_slice()[index];
        let Some(cid) = tile.owner_city else {
            return HealingLocation::NeutralTerritory;
        };
        let Some(city) = self.cities.get(&cid) else {
            return HealingLocation::NeutralTerritory;
        };
        if !self.heals_as_at_home(owner, city.owner) {
            HealingLocation::EnemyTerritory
        } else if self.city_by_pos.get_index(index).is_some() {
            HealingLocation::CityCenter
        } else {
            HealingLocation::FriendlyTerritory
        }
    }

    /// Whether `land`'s territory is friendly to `owner`: its own, an ally's,
    /// or that of a city-state it is Suzerain of.
    fn heals_as_at_home(&self, owner: usize, land: usize) -> bool {
        if land == owner {
            return true;
        }
        match self.players.get(land) {
            Some(seat) if seat.is_minor => self.suzerain_of(land) == Some(owner),
            Some(_) => self.are_allied(owner, land),
            None => false,
        }
    }

    /// Generations for every mutable input to the cached safe-healing target
    /// scan, plus the small diplomacy state that has no mutation wrapper.
    ///
    /// The caller keeps the three direct generations separate, avoiding a
    /// needless hash collision across them. `at_war`, the arena mode, and the
    /// barbarian seat all affect `is_at_war`; the latter two are static for a
    /// game, but retaining them makes the cache's complete input explicit.
    pub(crate) fn healing_target_stamp(&self) -> (u64, u64, u64, u64) {
        let mut wars = vision_key(&[self.at_war.len() as u64]);
        for &(a, b) in &self.at_war {
            wars = vision_key(&[wars, a as u64, b as u64]);
        }
        (
            self.map.tiles.epoch(),
            self.cities.generation(),
            self.players.epoch(),
            vision_key(&[
                wars,
                self.barb_pid.map_or(u64::MAX, |pid| pid as u64),
                self.is_arena() as u64,
            ]),
        )
    }

    /// What a unit standing in nuclear fallout loses at the start of its turn.
    ///
    /// The shipped WMDs table carries the blast radius, the ICBM range and how
    /// long the fallout lasts; what standing in it costs is Civ VI's
    /// `PLOT_CONTAMINATION_DAMAGE_BASE`, 50 (the Civilopedia: units "take 50
    /// damage each turn" in contaminated tiles).
    pub const FALLOUT_UNIT_DAMAGE: i32 = 50;

    /// God of Healing: `GOD_OF_HEALING_UNIT_HEALING_MODIFIER`,
    /// `MODIFIER_PLAYER_UNITS_ADJUST_HEAL_PER_TURN` with `Amount 30` and
    /// `Type ALL`, over `PLOT_ADJACENT_INCLUDE_HOLY_SITE`
    /// (`REQUIREMENT_PLOT_ADJACENT_DISTRICT_TYPE_MATCHES`, `DISTRICT_HOLY_SITE`,
    /// `MinRange 0`): the Holy Site's own plot counts as well as the ring around
    /// it, and every class heals, religious units included.
    ///
    /// The text says "in your Holy Site district". The test itself, read in the
    /// game's library, wants a finished Holy Site that is not pillaged and does
    /// not ask whose it is.
    fn pantheon_holy_site_heal_at(&self, owner: usize, pos: Pos) -> i32 {
        let names = HealingNames::get();
        let amount = self.pantheon_effect(owner, names.holy_site_heal);
        if amount == 0.0 {
            return 0;
        }
        let beside_a_holy_site = std::iter::once(pos).chain(self.nbrs(pos)).any(|position| {
            self.map.get(position).is_some_and(|tile| {
                tile.working_district()
                    .is_some_and(|district| self.district_is_family(district, names.holy_site))
            })
        });
        if beside_a_holy_site {
            amount.round() as i32
        } else {
            0
        }
    }

    /// Holy Waters: `HOLY_WATERS_HEALING` attaches a +10 healing modifier to
    /// every Holy Site in a city following the religion, and
    /// `MODIFIER_ALL_UNITS_ADJUST_HEAL_RELIGION_PER_TURN` applies it to that
    /// religion's units on the district's own plot or its adjacent ring.
    fn holy_waters_heal_at(&self, unit: &Unit, pos: Pos) -> i32 {
        if self.rules.units[unit.kind].class != "religious" {
            return 0;
        }
        let Some(religion) = unit.religion.as_deref() else {
            return 0;
        };
        let names = HealingNames::get();
        let amount = self.religion_belief_effect(religion, names.holy_waters_heal);
        if amount == 0.0 {
            return 0;
        }
        let beside_a_qualifying_holy_site =
            std::iter::once(pos).chain(self.nbrs(pos)).any(|position| {
                self.map.get(position).is_some_and(|tile| {
                    tile.district
                        .is_some_and(|district| self.district_is_family(district, names.holy_site))
                        && tile
                            .owner_city
                            .and_then(|city_id| self.cities.get(&city_id))
                            .is_some_and(|city| {
                                self.city_religion(city) == Some(religion)
                                    && !self.holy_site_beliefs_wait(city)
                            })
                })
            });
        if beside_a_qualifying_holy_site {
            amount.round() as i32
        } else {
            0
        }
    }

    /// The league's Holy Waters: what a unit of the religion's founder heals on the
    /// land of any city that follows it (`REQUIREMENT_NEAR_RELIGIOUS_CITY`, as Just
    /// War's, and whoever owns the city).
    fn holy_ground_heal(&self, owner: usize, city: Option<&City>) -> i32 {
        let Some(religion) = self.players[owner].religion.as_deref() else {
            return 0;
        };
        let heal = self.religion_belief_effect(religion, crate::name!("holy_waters_unit_heal"));
        if heal != 0.0 && city.is_some_and(|city| self.city_religion(city) == Some(religion)) {
            heal as i32
        } else {
            0
        }
    }

    /// The Gathering Storm host restored a resting Knight and Man-at-Arms
    /// on one shared Iron at zero income. Removing it stopped recovery until
    /// the turn after the first mine delivery. An absent live reading or
    /// another player's private stock cannot establish a shortage.
    pub(super) fn lacks_iron_for_healing(&self, pid: usize) -> bool {
        self.base_ruleset == BaseRuleset::Civ6
            && !self.is_arena()
            && self.observed_by.is_none_or(|seat| seat == pid)
            && self.players[pid]
                .strategic_resources
                .get(&crate::name!("iron"))
                .is_some_and(|stock| *stock < MIN_STOCKPILE_FOR_UNIT_HEALING)
    }

    pub(super) fn needs_iron_for_healing(&self, unit: &Unit) -> bool {
        let spec = &self.rules.units[unit.kind];
        spec.requires_resource == Some(crate::name!("iron"))
            && spec.resource_cost > 0.0
            && spec.resource_maintenance <= 0.0
            && !unit.free_upkeep
            && !self.units_need_no_resource(unit.owner)
    }

    /// Whether a shortage of the required strategic resource prevents
    /// passive recovery. This check never charges the resource.
    ///
    /// Gathering Storm's `GlobalParameters.xml` sets
    /// `STRATEGIC_RESOURCE_MINIMUM_FOR_UNIT_HEALING` to 1. On the live host
    /// across the 2026-12-11/12 games, a damaged fuel-burning unit that stood
    /// still with no order healed on 13 of 1,167 turns when the stockpile it
    /// burns read below 1 after upkeep, and on 360 of 552 turns when it read
    /// 1 or more. Domination duel civvis-t12-20261212T191501Z ran its Oil to
    /// 0 at turn 204, and four Rocket Artillery sat at 37-57 hp in our cities
    /// to the score loss at 251 while the Siege of Istanbul waited for a fit
    /// gun. The Strength an unpaid bill costs is modelled separately in
    /// `process_strategic_resources`.
    pub(crate) fn unit_fuel_starved(&self, unit: &Unit) -> bool {
        let spec = &self.rules.units[unit.kind];
        if spec.resource_maintenance <= 0.0
            && !self.rules.parameters.strategic_resources_are_sources
        {
            return self.needs_iron_for_healing(unit) && self.lacks_iron_for_healing(unit.owner);
        }
        if unit.free_upkeep || self.units_need_no_resource(unit.owner) {
            return false;
        }
        spec.requires_resource.is_some_and(|resource| {
            self.strategic_stockpile(unit.owner, resource) < MIN_STOCKPILE_FOR_UNIT_HEALING
        })
    }

    pub fn unit_heal_rate(&self, uid: u32) -> i32 {
        let unit = &self.units[&uid];
        self.unit_heal_rate_for_at(unit, unit.pos)
    }

    /// Evaluate a recovery destination without moving the live unit. The
    /// projected position controls embarkation, territory and nearby support.
    pub(crate) fn unit_heal_rate_at(&self, uid: u32, pos: Pos) -> i32 {
        self.unit_heal_rate_for_at(&self.units[&uid], pos)
    }

    fn unit_heal_rate_for_at(&self, unit: &Unit, pos: Pos) -> i32 {
        let spec = &self.rules.units[unit.kind];
        let owner = unit.owner;
        let player = &self.players[owner];
        // Barbarian units never recover passively in Civ VI. They can still
        // receive an immediate healing plunder reward, such as from a Farm.
        if player.is_barbarian {
            return 0;
        }
        // Nothing recovers on an arena. A Tactics game is one engagement, not
        // a campaign: there is no friendly territory to fall back into and no
        // city to garrison, so every hex heals at the same neutral rate and
        // both sides can always afford to break contact. Measured with
        // healing on, two even armies ground each other down to about half
        // and then stalled for four hundred turns — each side pulling a
        // damaged unit out, standing it still until it was whole again, and
        // walking it back — so the mode's own victory condition, last army
        // standing, was never reached. Permanent damage is also what makes
        // the tactics matter: a trade you win stays won, and focusing fire on
        // one defender is worth doing. A board that asks for a campaign
        // (`TacticsRules::heal`) gets the neutral rate everywhere instead.
        if self.is_arena() && !self.tactics.heal {
            return 0;
        }
        // Nothing recovers in fallout. A blast that only cost yields would make
        // ground zero the safest place on the map to park a wounded army.
        if self.fallout_at(pos) {
            return 0;
        }
        let domain = spec.domain.as_deref();
        if domain == Some("air") && self.air_capacity_at(owner, pos) <= 0 {
            return 0;
        }
        // Check the owner's available stock before any recovery bonuses.
        if self.unit_fuel_starved(unit) {
            return 0;
        }
        // Bound once, below the guards that mean "cannot recover at all" — a
        // barbarian, an arena, fallout, a grounded aircraft — because a
        // healing modifier lifts a rate, it does not create one.
        let names = HealingNames::get();
        let holy_site_heal = self.pantheon_holy_site_heal_at(unit.owner, pos);
        let holy_waters_heal = self.holy_waters_heal_at(unit, pos);
        let tile = self.map.get(pos);
        let owner_city = tile
            .and_then(|tile| tile.owner_city)
            .and_then(|city_id| self.cities.get(&city_id));
        let holy_ground_heal = self.holy_ground_heal(owner, owner_city);
        // Twilight Valor: nothing its owner has heals outside the owner's own
        // territory, not even beside a Medic.
        if owner_city.is_none_or(|city| city.owner != owner)
            && self.policy_effect(owner, crate::name!("no_healing_abroad")) > 0.0
        {
            return 0;
        }
        // Laying on of Hands; Rise and Fall's was for religious units alone.
        let heals_fully = |effect: Name| {
            owner_city.is_some_and(|city| {
                city.owner == owner && self.governor_effect(owner, city.id, effect) > 0.0
            })
        };
        if !player.governor_roster.is_empty()
            && (heals_fully(names.unit_heal_full)
                || (spec.class == "religious" && heals_fully(names.religious_unit_heal_full)))
        {
            return 100;
        }
        if self.dead_sea_heals(unit, pos) {
            return 100;
        }
        if spec.class == "religious" {
            let mut best: f64 = 0.0;
            if tile.is_some_and(|tile| tile.improvement == Some(names.monastery) && !tile.pillaged)
            {
                best = best.max(
                    self.rules.improvements[names.monastery]
                        .effects
                        .get("religious_unit_heal_rate")
                        .copied()
                        .unwrap_or(0.0),
                );
            }
            for position in std::iter::once(pos).chain(self.nbrs(pos)) {
                let Some(tile) = self.map.get(position) else {
                    continue;
                };
                // One in ruins heals nobody, and a building in ruins adds nothing
                // (`4e4098`, `4e43f4` in the installed library).
                let Some(district) = tile.working_district() else {
                    continue;
                };
                if !self.district_is_family(district, names.holy_site) {
                    continue;
                }
                let Some(city) = tile.owner_city.and_then(|cid| self.cities.get(&cid)) else {
                    continue;
                };
                if city.owner != owner {
                    continue;
                }
                let mut faith = self.district_yields(district, position).faith;
                faith += city
                    .buildings
                    .iter()
                    .filter(|name| !city.pillaged_buildings.contains(*name))
                    .filter_map(|name| {
                        let building = &self.rules.buildings[name];
                        building
                            .district
                            .is_some_and(|district| {
                                self.district_is_family(district, names.holy_site)
                            })
                            .then_some(building.yields.faith)
                    })
                    .sum::<f64>();
                best = best.max(3.0 * faith);
            }
            let chaplain = std::iter::once(pos)
                .chain(self.nbrs(pos))
                .flat_map(|position| self.unit_ids_at(position).iter().copied())
                .filter(|other| self.units[other].owner == owner)
                .map(|other| self.promotion_effect(&self.units[&other], names.adjacent_heal))
                .fold(0.0, f64::max);
            best = best.max(chaplain);
            return best.round() as i32 + holy_site_heal + holy_waters_heal + holy_ground_heal;
        }
        if domain == Some("sea")
            && owner_city.is_some_and(|city| {
                city.owner == owner && self.city_district_effect(city, "naval_heal_full") > 0.0
            })
        {
            return 100;
        }
        let emergency_heal = if spec.class == "military" && !player.counters.is_empty() {
            owner_city
                .and_then(|city| {
                    use std::io::Write;
                    let mut buf = [0u8; 40];
                    let mut cursor = std::io::Cursor::new(&mut buf[..]);
                    let _ = write!(cursor, "emergency_heal_in:{}", city.owner);
                    let len = cursor.position() as usize;
                    let key = std::str::from_utf8(&buf[..len]).ok()?;
                    player.counters.get(key)
                })
                .copied()
                .unwrap_or(0) as i32
        } else {
            0
        };
        let location = self.healing_location(owner, pos);
        let naval_or_embarked = domain == Some("sea") || self.unit_is_embarked_at(unit, pos);
        let support_heal = if spec.class == "military" {
            self.adjacent_support_effect_at(owner, pos, "adjacent_heal")
                .round() as i32
        } else {
            0
        };
        // Abu al-Qasim al-Zahrawi: 5 for every wounded land unit, anywhere.
        let physician = if domain.is_none() && player.counters.has_healer_rules() {
            self.great_person_bonus(owner, "great_person:land_unit_heal") as i32
        } else {
            0
        };
        // Battlefield Medicine, a card of the league's rules: its two rows name
        // enemy and neutral ground, as a ship's promotions do.
        let abroad = matches!(
            location,
            HealingLocation::EnemyTerritory | HealingLocation::NeutralTerritory
        );
        let field_medicine = if abroad {
            self.policy_effect(owner, crate::name!("foreign_land_heal")) as i32
        } else {
            0
        };
        let support_heal = support_heal + physician + field_medicine + holy_ground_heal;
        if naval_or_embarked {
            let friendly = owner_city.is_some_and(|city| self.heals_as_at_home(owner, city.owner));
            if friendly {
                // A land unit at sea heals as on land, on a Harbor too: 15 in
                // 1,254 logged turns at home, and 20 in 94 with al-Zahrawi's 5.
                let rate = if domain == Some("sea") {
                    20
                } else {
                    HealingLocation::FriendlyTerritory.rate()
                };
                rate + emergency_heal + support_heal + holy_site_heal + unit.water_of_life()
            } else {
                // Auxiliary Ships, Supply Fleet and Supercarrier do not heal a
                // ship as if it were home: they pay 5 in enemy territory and
                // 10 in neutral.
                let promoted = if unit.promotions.is_empty() {
                    0
                } else {
                    match location {
                        HealingLocation::EnemyTerritory => {
                            self.promotion_effect(unit, names.heal_enemy_territory) as i32
                        }
                        HealingLocation::NeutralTerritory => {
                            self.promotion_effect(unit, names.heal_neutral_territory) as i32
                        }
                        _ => 0,
                    }
                };
                // `MELEE_SHIP_HEAL_NEUTRAL`: Norway's melee ships, 10.
                let knarr = if location == HealingLocation::NeutralTerritory
                    && spec.promotion_class == "naval_melee"
                    && self.has_ability(owner, "knarr")
                {
                    10
                } else {
                    0
                };
                promoted
                    + knarr
                    + emergency_heal
                    + support_heal
                    + holy_site_heal
                    + unit.water_of_life()
            }
        } else {
            location.rate() + emergency_heal + support_heal + holy_site_heal + unit.water_of_life()
        }
    }
}

#[cfg(test)]
mod tests;
