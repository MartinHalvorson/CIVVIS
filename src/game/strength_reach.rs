//! Which units a Strength bonus reaches, and the two cards that ask where a
//! blow falls.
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

    /// Gifts for the Tlatoani, `ADJUST_PER_LUXURY_ATTACK_MODIFIER`: for attacks.
    pub(super) fn tlatoani_strength(&self, u: &Unit) -> f64 {
        if self.has_ability(u.owner, "gifts_for_the_tlatoani") && self.reaches(Reach::OlderTrait, u)
        {
            self.empire_luxuries(u.owner) as f64
        } else {
            0.0
        }
    }

    /// Finest Hour and Global Coalition, for a blow struck on `ground`.
    #[inline]
    pub(super) fn territory_card_strength(&self, u: &Unit, ground: Pos) -> f64 {
        let finest_hour = self.policy_effect(u.owner, crate::name!("friendly_combat"));
        let coalition = self.policy_effect(u.owner, crate::name!("friendly_land_combat"));
        if finest_hour == 0.0 && coalition == 0.0 {
            0.0
        } else {
            self.territory_card_strength_over(u, ground, finest_hour, coalition)
        }
    }

    #[cold]
    #[inline(never)]
    fn territory_card_strength_over(
        &self,
        u: &Unit,
        ground: Pos,
        finest_hour: f64,
        coalition: f64,
    ) -> f64 {
        // The strength of an embarked unit under attack is its own ladder's.
        if ground == u.pos && self.is_embarked(u) {
            return 0.0;
        }
        let mut strength = 0.0;
        if finest_hour != 0.0
            && self.reaches(Reach::Card, u)
            && self.fights_in_or_beside_home(u, ground)
        {
            strength += finest_hour;
        }
        if coalition != 0.0
            && self.reaches(Reach::SurfaceCard, u)
            && self.land_holder(ground).is_some_and(|holder| {
                holder == u.owner || self.suzerain_of(holder) == Some(u.owner)
            })
        {
            strength += coalition;
        }
        strength
    }

    fn land_holder(&self, pos: Pos) -> Option<usize> {
        self.map
            .get(pos)
            .and_then(|tile| tile.owner_city)
            .and_then(|city| self.cities.owner_of(city))
    }

    /// `COSSACK_PLOT_IS_OWNER_OR_ADJACENT_REQUIREMENTS`, Finest Hour's and the
    /// Cossack's: the unit fights in its owner's land or beside it.
    ///
    /// ⚠ "Beside" is for the unit under attack. One that attacks has the bonus
    /// when its target stands in the land itself (8 of 8 logged blows), and not
    /// when it stands beside it (0 of 4).
    pub(super) fn fights_in_or_beside_home(&self, u: &Unit, ground: Pos) -> bool {
        let home = |pos: Pos| self.land_holder(pos) == Some(u.owner);
        home(ground) || (ground == u.pos && self.nbrs(ground).into_iter().any(home))
    }
}

#[cfg(test)]
mod tests;
