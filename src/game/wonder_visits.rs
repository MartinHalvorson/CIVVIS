//! What five Natural Wonders teach a unit that visits them, and what the Dead
//! Sea heals. All are `GameModifiers`, so they are anybody's.
//!
//! - **Matterhorn**, `ABILITY_ALPINE_TRAINING`: 3 Strength on Hills, and Hills
//!   cost no extra Movement.
//! - **Mount Everest**, `ABILITY_ALTITUDE_TRAINING`: Hills cost a religious unit
//!   no extra Movement.
//! - **Giant's Causeway**, `ABILITY_SPEAR_OF_FIONN`: Strength.
//! - **Fountain of Youth**, `ABILITY_WATER_OF_LIFE`: a unit that enters it heals
//!   10 more a turn, wherever it rests.
//! - **Lysefjord**, `LYSEFJORDEN_GRANT_NAVAL_UNIT_EXPERIENCE`: a ship has the
//!   experience for its next promotion, once.
//! - **Dead Sea**, `DEAD_SEA_ADJACENT_UNITS_ADJUST_HEAL_PER_TURN`: a land unit
//!   that rests beside it heals fully.
//!
//! The first five are `Permanent`: a unit keeps them when it leaves. The
//! Fountain's is for a unit on it, the others for one on a tile beside.
//! `docs/FIDELITY.md`, "What Natural Wonders give the units that visit them",
//! has what the logged games showed.

use std::sync::OnceLock;

use super::*;

/// The bits of [`Unit::wonder_lore`]. The upper three are Comandante Generals'
/// (`game/comandantes.rs`).
const ALPINE: u8 = 1 << 0;
const ALTITUDE: u8 = 1 << 1;
const FIONN: u8 = 1 << 2;
const WATER_OF_LIFE: u8 = 1 << 3;
const LYSEFJORD: u8 = 1 << 4;

const ALPINE_STRENGTH: f64 = 3.0;
const WATER_OF_LIFE_HEAL: i32 = 10;

struct VisitNames {
    matterhorn: Name,
    everest: Name,
    causeway: Name,
    fountain: Name,
    lysefjord: Name,
    dead_sea: Name,
}

impl VisitNames {
    #[inline]
    fn get() -> &'static Self {
        static NAMES: OnceLock<VisitNames> = OnceLock::new();
        NAMES.get_or_init(|| Self {
            matterhorn: crate::name!("matterhorn"),
            everest: crate::name!("mount_everest"),
            causeway: crate::name!("giants_causeway"),
            fountain: crate::name!("fountain_of_youth"),
            lysefjord: crate::name!("lysefjord"),
            dead_sea: crate::name!("dead_sea"),
        })
    }
}

impl Game {
    /// `uid` has come to the tile it stands on, by a step or by being made
    /// there.
    pub(super) fn visit_wonders(&mut self, uid: u32) {
        let names = VisitNames::get();
        let pos = self.units[&uid].pos;
        let mut offered = 0;
        for beside in self.nbrs(pos) {
            let Some(feature) = self.map.get(beside).and_then(|tile| tile.feature) else {
                continue;
            };
            if feature == names.matterhorn {
                offered |= ALPINE;
            } else if feature == names.everest {
                offered |= ALTITUDE;
            } else if feature == names.causeway {
                offered |= FIONN;
            } else if feature == names.lysefjord {
                offered |= LYSEFJORD;
            }
        }
        if self
            .map
            .get(pos)
            .is_some_and(|tile| tile.feature == Some(names.fountain))
        {
            offered |= WATER_OF_LIFE;
        }
        if offered != 0 {
            self.learn_from_wonders(uid, offered);
        }
    }

    #[cold]
    #[inline(never)]
    fn learn_from_wonders(&mut self, uid: u32, offered: u8) {
        let unit = &self.units[&uid];
        let taught = self.wonders_teach(unit.kind) & offered & !unit.wonder_lore;
        if taught == 0 {
            return;
        }
        let unit = self.units.get_mut(&uid).unwrap();
        unit.wonder_lore |= taught;
        if taught & LYSEFJORD != 0 {
            unit.xp = unit.xp.max(Self::promotion_threshold(unit.level));
        }
    }

    /// Which of them this kind of unit can learn: the `UnitDomain` of the row
    /// and the classes `TypeTags` gives the ability to.
    fn wonders_teach(&self, kind: Name) -> u8 {
        let spec = &self.rules.units[kind];
        match (spec.domain.as_deref(), spec.class.as_str()) {
            (Some("sea"), _) => LYSEFJORD,
            (Some("air"), _) => 0,
            (_, "religious") => ALTITUDE,
            (_, "military") => {
                WATER_OF_LIFE
                    | match spec.promotion_class.as_str() {
                        "melee" | "anti_cavalry" | "light_cavalry" | "heavy_cavalry" | "ranged"
                        | "recon" | "siege" => ALPINE | FIONN,
                        "warrior_monk" => FIONN,
                        _ => 0,
                    }
            }
            _ => 0,
        }
    }

    /// What `u` has of the Giant's Causeway, and of a Comandante General,
    /// wherever it fights.
    #[inline]
    pub(super) fn wonder_strength(&self, u: &Unit) -> f64 {
        let fionn = if u.wonder_lore & FIONN != 0 {
            self.rules.abilities.spear_of_fionn_adjust_combat_strength
        } else {
            0.0
        };
        if u.wonder_lore & comandantes::ANYWHERE != 0 {
            fionn + Self::comandante_strength(u)
        } else {
            fionn
        }
    }

    /// What `u` has of the Matterhorn, from the tile under attack.
    #[inline]
    pub(super) fn wonder_ground_strength(&self, u: &Unit, ground: Pos) -> f64 {
        if u.wonder_lore & ALPINE != 0 && self.map.get(ground).is_some_and(|tile| tile.hills) {
            ALPINE_STRENGTH
        } else {
            0.0
        }
    }

    /// The Dead Sea, for a land unit that rests at `pos`.
    pub(super) fn dead_sea_heals(&self, u: &Unit, pos: Pos) -> bool {
        !matches!(
            self.rules.units[u.kind].domain.as_deref(),
            Some("sea" | "air")
        ) && {
            let dead_sea = VisitNames::get().dead_sea;
            self.nbrs(pos).into_iter().any(|beside| {
                self.map
                    .get(beside)
                    .is_some_and(|tile| tile.feature == Some(dead_sea))
            })
        }
    }
}

impl Unit {
    #[inline]
    pub(super) fn climbs_hills_freely(&self) -> bool {
        self.wonder_lore & (ALPINE | ALTITUDE) != 0
    }

    #[inline]
    pub(super) fn water_of_life(&self) -> i32 {
        if self.wonder_lore & WATER_OF_LIFE != 0 {
            WATER_OF_LIFE_HEAL
        } else {
            0
        }
    }
}

#[cfg(test)]
mod tests;
