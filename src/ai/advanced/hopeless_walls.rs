//! Walls that nothing we field or can build will open. Read by
//! `endgame-army-takes-the-queue` and `hopeless-duel-plays-for-score`.
//!
//! **The reading** ([`AdvancedAi::walls_nothing_breaches`]): a city of
//! another player whose walls stand and that neither path takes:
//! - **guns**: our best land gun, fielded or buildable, cannot breach and
//!   take it even with `siege_production::BREAKER_MATCH_MAX` guns within
//!   `siege_production::BREAKER_MATCH_MAX_TURNS` turns at the city's
//!   strength (`siege_production::matched_guns`, the
//!   `breakers-match-the-walls` arithmetic at its most generous budget), or
//!   we have no land gun at all. Guns that take the city to 0 health need no
//!   strong taker: the engine lets any melee unit walk into a city at 0
//!   health without a blow (`Game::do_attack`);
//! - **Ram or Tower**: no Battering Ram or Siege Tower of ours (fielded or
//!   buildable) works on those walls (`Game::city_allows_siege_support`), or
//!   one does but the city's return blow removes our best land melee taker,
//!   fielded or buildable (non-siege, non-ranged, cavalry included), at full
//!   health: its strength stands `outclassed_siege::ONE_BLOW_GAP` or more
//!   over the taker's, the gap at which a blow's upper roll removes a
//!   full-health unit. A taker that dies attacking leaves the city at 1
//!   health and never captures (`Game::do_attack`). Live Deity
//!   civvis-20261112T043248Z t85-103 stood before Smolensk's Ancient Walls
//!   with a Ram in hand at a city strength of 67 against our best melee of
//!   35-36 and took nothing in 40 turns of war.

use super::outclassed_siege::ONE_BLOW_GAP;
use super::siege_production::{matched_guns, BREAKER_MATCH_MAX, BREAKER_MATCH_MAX_TURNS};
use super::*;
use crate::game::expected_damage;

/// Why a city's walls cannot be opened by anything we field or can build.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct HopelessWalls {
    /// The walled city.
    pub(crate) city: u32,
    /// Its standing and full wall hit points.
    pub(crate) walls: i32,
    pub(crate) max_walls: i32,
    /// The city's defensive strength the blow is read against.
    pub(crate) defense: f64,
    /// Our best land gun's expected blow, fielded or buildable; `None` with
    /// no land gun at all.
    pub(crate) hit: Option<f64>,
    /// Whether a Ram or Tower of ours (fielded or buildable) works on the
    /// walls; it opens them only for a taker that survives its blow.
    pub(crate) breach_support: bool,
    /// Our best land melee taker's strength, fielded or buildable; `None`
    /// with no melee unit at all.
    pub(crate) taker: Option<f64>,
}

impl HopelessWalls {
    /// The reading as a journal detail.
    pub(crate) fn describe(&self) -> String {
        let guns = match self.hit {
            Some(hit) => format!(
                "our best gun hits {hit:.1} a shot against {:.0}, and {BREAKER_MATCH_MAX} \
                 cannot breach and take the city within {BREAKER_MATCH_MAX_TURNS:.0} turns",
                self.defense
            ),
            None => "no land gun fielded or buildable".to_string(),
        };
        let support = if !self.breach_support {
            "no Ram or Tower of ours works on them".to_string()
        } else {
            match self.taker {
                Some(taker) => format!(
                    "a Ram or Tower works on them, but the city's strength {:.0} stands \
                     {ONE_BLOW_GAP:.0} or more over our best melee taker's {taker:.0}, so its \
                     return blow removes the taker",
                    self.defense
                ),
                None => "a Ram or Tower works on them, but we field and can build no melee \
                         taker"
                    .to_string(),
            }
        };
        format!("walls {}/{}: {guns}; {support}", self.walls, self.max_walls)
    }
}

/// A land siege gun: the units `breakers-match-the-walls` reads.
fn land_gun(spec: &crate::rules::UnitSpec) -> bool {
    spec.class == "military"
        && spec.siege
        && spec.has_ranged_attack()
        && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
}

/// An air bomber capable of shelling city walls directly.
fn air_bomber(spec: &crate::rules::UnitSpec) -> bool {
    spec.class == "military"
        && spec.siege
        && spec.has_ranged_attack()
        && spec.domain.as_deref() == Some("air")
}

/// A land melee unit that can take a city: not a siege gun or a shooter,
/// cavalry included.
fn melee_taker(spec: &crate::rules::UnitSpec) -> bool {
    spec.class == "military"
        && !spec.siege
        && spec.is_melee_capable()
        && !spec.has_ranged_attack()
        && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
}

impl AdvancedAi {
    /// Whether `pid` can lay `kind` down in any of its cities. A unit whose
    /// tech is unknown is skipped before the per-city menu is asked.
    fn hopeless_army_buildable(g: &Game, pid: usize, kind: Name) -> bool {
        let Some(spec) = g.rules.units.get(&kind) else {
            return false;
        };
        spec.buildable
            && spec
                .tech
                .as_ref()
                .is_none_or(|tech| g.players[pid].techs.contains(tech))
            && g.player_city_ids(pid)
                .into_iter()
                .any(|cid| g.can_produce(pid, cid, &Item::Unit { unit: kind }))
    }

    /// Our best land melee taker's attack strength: the strongest land
    /// melee unit (not a siege gun, not a shooter, cavalry included) we field
    /// unembarked (`Game::unit_strength`) or can build (its listed strength).
    /// `None` with neither.
    pub(crate) fn best_melee_taker(g: &Game, pid: usize) -> Option<f64> {
        let fielded = g
            .units
            .values()
            .filter(|unit| {
                unit.owner == pid && melee_taker(&g.rules.units[unit.kind]) && !g.is_embarked(unit)
            })
            .map(|unit| g.unit_strength(unit, false));
        let buildable = g
            .rules
            .units
            .iter()
            .filter(|(kind, spec)| {
                melee_taker(spec) && Self::hopeless_army_buildable(g, pid, **kind)
            })
            .map(|(_, spec)| spec.strength);
        fielded.chain(buildable).reduce(f64::max)
    }

    /// See the module: `cid`'s standing walls, when nothing `pid` fields or
    /// can build takes it. `None` for a city of ours, a city with no wall
    /// standing, walls a Ram or Tower opens for a taker that survives the
    /// city's blow, or a matched gun count that takes it.
    /// Ungated; callers check [`Self::hopeless_army_active`].
    pub(crate) fn walls_nothing_breaches(g: &Game, pid: usize, cid: u32) -> Option<HopelessWalls> {
        let city = g.cities.get(&cid)?;
        if city.owner == pid || city.wall_hp <= 0 {
            return None;
        }
        let defense = g.city_strength(cid);
        let breach_support = ["battering_ram", "siege_tower"].into_iter().any(|kind| {
            let name = Name::new(kind);
            g.rules.units.contains_key(&name)
                && g.city_allows_siege_support(cid, kind)
                && (g
                    .units
                    .values()
                    .any(|unit| unit.owner == pid && unit.kind == name)
                    || Self::hopeless_army_buildable(g, pid, name))
        });
        let taker = if breach_support {
            Self::best_melee_taker(g, pid)
        } else {
            None
        };
        if taker.is_some_and(|taker| defense < taker + ONE_BLOW_GAP) {
            return None;
        }
        let fielded = g
            .units
            .values()
            .filter(|unit| {
                if unit.owner != pid {
                    return false;
                }
                let spec = &g.rules.units[unit.kind];
                land_gun(spec) || air_bomber(spec)
            })
            .map(|unit| {
                g.unit_bombard_strength(unit)
                    .max(g.unit_ranged_strength(unit))
            });
        let buildable = g
            .rules
            .units
            .iter()
            .filter(|(kind, spec)| {
                (land_gun(spec) || air_bomber(spec))
                    && Self::hopeless_army_buildable(g, pid, **kind)
            })
            .map(|(_, spec)| spec.ranged_attack_strength());
        let attack = fielded.chain(buildable).reduce(f64::max);
        let hit = attack.map(|attack| expected_damage(attack, defense));
        if let Some(hit) = hit {
            let walls = f64::from(city.wall_hp);
            let health = f64::from(city.hp.max(0));
            if matched_guns(hit, walls, health, BREAKER_MATCH_MAX_TURNS).is_some() {
                return None;
            }
        }
        Some(HopelessWalls {
            city: cid,
            walls: city.wall_hp,
            max_walls: g.city_max_wall_hp(city),
            defense,
            hit,
            breach_support,
            taker,
        })
    }
}

#[cfg(test)]
mod tests;
