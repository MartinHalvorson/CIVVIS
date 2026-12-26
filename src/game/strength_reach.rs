//! Which units a Strength bonus reaches.
//!
//! A card, a government or a leader's trait that "gives units Combat Strength"
//! grants them an ability, and the shipped `TypeTags` say which classes of unit
//! have it. Few abilities name them all: the Giant Death Robot has a class of
//! its own that most leave out, and so has the Warrior Monk.
//!
//! `docs/FIDELITY.md`, "Which units a Strength bonus reaches", has what the
//! logged previews named.

use super::*;
use crate::rules::UnitSpec;

/// The units an ability's tags name, by those they leave out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Reach {
    /// Fascism and its card, Digital Democracy, Finest Hour, the Raven King's
    /// levies: no robot, Warrior Monk or Aircraft Carrier.
    Card,
    /// Global Coalition and Cyber Warfare: `Card`, less aircraft.
    SurfaceCard,
    /// Taxis: robots and Monks too, but no aircraft or Aircraft Carrier.
    Taxis,
    /// Lady Six Sky: no Warrior Monk or Aircraft Carrier.
    Mutal,
    /// Gorgo and Tomyris: no robot, Warrior Monk or War Cart.
    Trait,
    /// Montezuma, Philip II, Theodore Roosevelt, Hojo Tokimune: `Trait`, less
    /// cavalry that shoots.
    OlderTrait,
}

impl Reach {
    pub(super) fn covers(self, kind: Name, spec: &UnitSpec) -> bool {
        let class = spec.promotion_class.as_str();
        let robot = class == "giant_death_robot";
        let monk = class == "warrior_monk";
        let carrier = class == "naval_carrier";
        let aircraft = matches!(class, "air_bomber" | "air_fighter");
        let tagged = !(robot || monk || kind == "war_cart");
        match self {
            Self::Card => !(robot || monk || carrier),
            Self::SurfaceCard => !(robot || monk || carrier || aircraft),
            Self::Taxis => !(carrier || aircraft),
            Self::Mutal => !(monk || carrier),
            Self::Trait => tagged,
            Self::OlderTrait => tagged && !(spec.cavalry && class == "ranged"),
        }
    }
}

impl Game {
    #[inline]
    pub(super) fn reaches(&self, by: Reach, u: &Unit) -> bool {
        by.covers(u.kind, &self.rules.units[u.kind])
    }

    /// `ABILITY_BYZANTIUM_COMBAT_UNITS`.
    pub(super) fn taxis_strength(&self, u: &Unit) -> f64 {
        let strength = self.taxis_holy_city_strength(u.owner);
        if strength != 0.0 && self.reaches(Reach::Taxis, u) {
            strength
        } else {
            0.0
        }
    }

    /// Gifts for the Tlatoani, `ADJUST_PER_LUXURY_ATTACK_MODIFIER`: for attacks, 1 for each
    /// luxury of his own. In 46 logged games "Per Luxury Attack Bonus" was that number on 4,405
    /// of 4,485 readings where he had others as well, and the number of them all on 31.
    pub(super) fn tlatoani_strength(&self, u: &Unit) -> f64 {
        if self.has_ability(u.owner, "gifts_for_the_tlatoani")
            && self.reaches(Reach::OlderTrait, u)
            && (self.rules.abilities.montezuma_aircraft > 0.0
                || self.rules.units[u.kind].domain.as_deref() != Some("air"))
        {
            self.luxuries_of_their_own(u.owner).len() as f64
        } else {
            0.0
        }
    }
}

#[cfg(test)]
mod tests;
