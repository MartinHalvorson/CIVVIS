//! What six Natural Wonders teach a unit that visits them, and what the Dead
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
//! - **Bermuda Triangle**, `ABILITY_MYSTERIOUS_CURRENTS`: a ship that enters it
//!   has 1 Movement more. Every unit that enters is sent far away
//!   (`wonder_visits/triangle.rs`).
//! - **Dead Sea**, `DEAD_SEA_ADJACENT_UNITS_ADJUST_HEAL_PER_TURN`: a land unit
//!   that rests beside it heals fully.
//!
//! The first six are `Permanent`: a unit keeps them when it leaves. The
//! Fountain's and the Triangle's are for a unit on them, the others for one on
//! a tile beside.
//! `docs/FIDELITY.md`, "What Natural Wonders give the units that visit them",
//! has what the logged games showed.

use std::sync::OnceLock;

use super::*;

mod triangle;
pub(super) use triangle::closed_to_routes;

/// The bits of [`Unit::wonder_lore`]. The three from `1 << 5` on are Comandante
/// Generals' (`game/comandantes.rs`).
const ALPINE: u16 = 1 << 0;
const ALTITUDE: u16 = 1 << 1;
const FIONN: u16 = 1 << 2;
const WATER_OF_LIFE: u16 = 1 << 3;
const LYSEFJORD: u16 = 1 << 4;
const CURRENTS: u16 = 1 << 8;

const WATER_OF_LIFE_HEAL: i32 = 10;
/// `MYSTERIOUS_CURRENTS_MOVEMENT`.
const CURRENTS_MOVEMENT: f64 = 1.0;
const STOCK_SPEAR_OF_FIONN_STRENGTH: f64 = 5.0;

struct VisitNames {
    matterhorn: Name,
    everest: Name,
    causeway: Name,
    fountain: Name,
    lysefjord: Name,
    dead_sea: Name,
    triangle: Name,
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
            triangle: crate::name!("bermuda_triangle"),
        })
    }
}

fn wonder_ability_bit(ability: &str) -> u16 {
    match ability {
        "alpine_training" => ALPINE,
        "altitude_training" => ALTITUDE,
        "spear_of_fionn" => FIONN,
        _ => 0,
    }
}

impl Game {
    /// `uid` has come to the tile it stands on, by a step or by being made
    /// there.
    pub(super) fn visit_wonders(&mut self, uid: u32) {
        let names = VisitNames::get();
        let pos = self.units[&uid].pos;
        let mut offered = 0;
        let mut contextual_offered = 0;
        for beside in self.nbrs(pos) {
            let Some(feature) = self.map.get(beside).and_then(|tile| tile.feature) else {
                continue;
            };
            if self
                .rules
                .features
                .get_interned(feature)
                .is_some_and(|spec| !spec.contextual_modifiers.is_empty())
            {
                contextual_offered |= self.feature_granted_wonder_bits(uid, feature);
            } else if feature == names.matterhorn {
                offered |= ALPINE;
            } else if feature == names.everest {
                offered |= ALTITUDE;
            } else if feature == names.causeway {
                offered |= FIONN;
            } else if feature == names.lysefjord {
                offered |= LYSEFJORD;
            }
        }
        if let Some(feature) = self.map.get(pos).and_then(|tile| tile.feature) {
            if feature == names.fountain {
                offered |= WATER_OF_LIFE;
            } else if feature == names.triangle {
                offered |= CURRENTS;
            }
        }
        if contextual_offered != 0 {
            let unit = self.units.get_mut(&uid).unwrap();
            unit.wonder_lore |= contextual_offered;
        }
        if offered != 0 {
            self.learn_from_wonders(uid, offered);
        }
    }

    #[cold]
    #[inline(never)]
    fn feature_granted_wonder_bits(&self, uid: u32, feature: Name) -> u16 {
        let Some(spec) = self.rules.features.get_interned(feature) else {
            return 0;
        };
        let unit = &self.units[&uid];
        let mut context = self.unit_modifier_context(unit);
        context.plot_adjacent_feature = Some(feature.as_str());
        let mut granted = 0u16;
        for bundle_name in &spec.contextual_modifiers {
            let Some(bundle) = self.rules.modifiers.get(bundle_name) else {
                continue;
            };
            if bundle.collection != ModifierCollection::AllUnits
                || !bundle.requirements.matches(&context)
            {
                continue;
            }
            for (key, value) in &bundle.effects {
                if *value > 0.0 {
                    if let Some(ability) =
                        key.strip_prefix(crate::rules::GRANT_ABILITY_EFFECT_PREFIX)
                    {
                        granted |= wonder_ability_bit(ability);
                    }
                }
            }
        }
        granted
    }

    #[cold]
    #[inline(never)]
    fn wonder_ability_effect(
        &self,
        unit: &Unit,
        feature: Name,
        effect: &str,
        plot_is_hills: Option<bool>,
    ) -> f64 {
        let mut abilities = [""; 3];
        let mut count = 0usize;
        if unit.wonder_lore & ALPINE != 0 {
            abilities[count] = "alpine_training";
            count += 1;
        }
        if unit.wonder_lore & ALTITUDE != 0 {
            abilities[count] = "altitude_training";
            count += 1;
        }
        if unit.wonder_lore & FIONN != 0 {
            abilities[count] = "spear_of_fionn";
            count += 1;
        }
        if count == 0 {
            return 0.0;
        }
        let Some(spec) = self.rules.features.get_interned(feature) else {
            return 0.0;
        };
        let mut context = self.unit_modifier_context(unit);
        context.unit_abilities = Some(&abilities[..count]);
        context.plot_is_hills = plot_is_hills;
        spec.contextual_modifiers
            .iter()
            .filter_map(|name| self.rules.modifiers.get(name))
            .filter(|bundle| bundle.collection == ModifierCollection::AllUnits)
            .filter(|bundle| bundle.requirements.matches(&context))
            .filter_map(|bundle| bundle.effects.get(effect))
            .sum()
    }

    /// Hills movement waiver from Matterhorn (`ABILITY_ALPINE_TRAINING`) or
    /// Mount Everest (`ABILITY_ALTITUDE_TRAINING`), read directly from the
    /// imported `data/modifiers.json` bundles on `data/features.json`.
    #[inline]
    pub(super) fn wonder_hills_move_cost(&self, u: &Unit) -> f64 {
        if u.wonder_lore & (ALPINE | ALTITUDE) == 0 {
            return 0.0;
        }
        let names = VisitNames::get();
        let mut total = 0.0;
        if u.wonder_lore & ALPINE != 0 {
            total += self.wonder_ability_effect(u, names.matterhorn, "hills_move_cost", None);
        }
        if u.wonder_lore & ALTITUDE != 0 {
            total += self.wonder_ability_effect(u, names.everest, "hills_move_cost", None);
        }
        total
    }

    #[cold]
    #[inline(never)]
    fn learn_from_wonders(&mut self, uid: u32, offered: u16) {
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
        if taught & CURRENTS != 0 {
            unit.bonus_moves += CURRENTS_MOVEMENT;
        }
    }

    /// Which of them this kind of unit can learn: the `UnitDomain` of the row
    /// and the classes `TypeTags` gives the ability to.
    fn wonders_teach(&self, kind: Name) -> u16 {
        let spec = &self.rules.units[kind];
        match (spec.domain.as_deref(), spec.class.as_str()) {
            (Some("sea"), _) => LYSEFJORD | CURRENTS,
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

    /// Keep the Giant's Causeway separate from permanent general bonuses.
    /// BBG limits only the former to attacks.
    #[inline]
    pub(super) fn fionn_strength(&self, u: &Unit) -> f64 {
        if u.wonder_lore & FIONN != 0 {
            let override_val = self.rules.abilities.spear_of_fionn_adjust_combat_strength;
            if (override_val - STOCK_SPEAR_OF_FIONN_STRENGTH).abs() > f64::EPSILON {
                override_val
            } else {
                let imported = self.wonder_ability_effect(
                    u,
                    VisitNames::get().causeway,
                    "combat_strength",
                    None,
                );
                if imported != 0.0 {
                    imported
                } else {
                    override_val
                }
            }
        } else {
            0.0
        }
    }

    /// Attack-side strength from the Giant's Causeway and Comandante Generals.
    #[inline]
    pub(super) fn wonder_strength(&self, u: &Unit) -> f64 {
        let fionn = self.fionn_strength(u);
        if u.wonder_lore & comandantes::ANYWHERE != 0 {
            fionn + Self::comandante_strength(u)
        } else {
            fionn
        }
    }

    /// What `u` has of the Matterhorn, from the tile under attack.
    #[inline]
    pub(super) fn wonder_ground_strength(&self, u: &Unit, ground: Pos) -> f64 {
        if u.wonder_lore & ALPINE == 0 {
            return 0.0;
        }
        let is_hills = self.map.get(ground).is_some_and(|tile| tile.hills);
        self.wonder_ability_effect(
            u,
            VisitNames::get().matterhorn,
            "hills_combat_strength",
            Some(is_hills),
        )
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
