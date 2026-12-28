//! Combat modifier classes in Better Balanced Game's Base/Units.sql.
//! Promotion class is not always the ability tag: a War Cart promotes on
//! Heavy Cavalry but has no CLASS_HEAVY_CAVALRY, and some Recon are ranged.
use super::*;

impl Game {
    /// These opponent requirements can apply on either side of a fight.
    pub(super) fn league_matchup(&self, u: &Unit, foe: &Unit) -> f64 {
        if u.kind == "war_cart" {
            return if self.players[foe.owner].is_barbarian {
                4.0
            } else {
                0.0
            };
        }
        // OPPONENT_IS_STRONGER compares printed melee strengths as for Gaesatae.
        if u.kind == "okihtcitaw"
            && self.rules.units[foe.kind].strength > self.rules.units[u.kind].strength
        {
            return 5.0;
        }
        // BBG_HEAVY_CAVALRY_VS_MELEE_REQSET is TEST_ANY.
        if self.rules.units[u.kind].promotion_class == "heavy_cavalry"
            && matches!(
                self.rules.units[foe.kind].promotion_class.as_str(),
                "melee" | "warrior_monk" | "nihang"
            )
        {
            3.0
        } else {
            0.0
        }
    }

    /// CLASS_MALUS_CITY_CENTER is an explicit list. The Slinger and Spearman
    /// are Ancient too but have no tag. The era test is on the player.
    pub(super) fn early_district_penalty(&self, u: &Unit) -> f64 {
        if matches!(
            u.kind.as_str(),
            "archer"
                | "bireme"
                | "dogsled_hunter"
                | "eagle_warrior"
                | "gaesatae"
                | "galley"
                | "heavy_chariot"
                | "hulche"
                | "macana"
                | "maryannu_chariot_archer"
                | "okihtcitaw"
                | "pitati_archer"
                | "sabum_kibittum"
                | "scout"
                | "viking_longship"
                | "war_cart"
                | "warrior"
        ) && self.player_era(u.owner) == 0
        {
            5.0
        } else {
            0.0
        }
    }

    /// BBG Base/LoadLast.sql raises the printed strengths. Its active
    /// BBG_OLIGARCHY_UNIT_BASE_STRENGTH_REDUCER cancels four in combat until
    /// the owner earns the civic, regardless of the government they choose.
    /// The Nihang and Macana have CLASS_MELEE despite their promotion paths.
    pub(super) fn before_political_philosophy(&self, u: &Unit) -> f64 {
        if (Self::oligarchy_applies(&self.rules.units[u.kind])
            || u.kind == "nihang"
            || u.kind == "macana")
            && !self.players[u.owner]
                .civics
                .contains(&crate::name!("political_philosophy"))
        {
            -4.0
        } else {
            0.0
        }
    }

    /// BBG_NO_SUPPORT_BONUS_MODIFIER removes 100 percentage points from
    /// ordinary support. Naval Melee additionally has a separate flat +2
    /// per adjacent friendly FORMATION_CLASS_NAVAL on melee defense.
    pub(in crate::game) fn league_support_adjustment(&self, unit: &Unit, adjacent: usize) -> f64 {
        let class = self.rules.units[unit.kind].promotion_class.as_str();
        let ships = match class {
            "naval_melee" => self
                .nbrs(unit.pos)
                .into_iter()
                .flat_map(|p| self.unit_ids_at(p))
                .filter(|id| {
                    let neighbor = &self.units[id];
                    let row = &self.rules.units[neighbor.kind];
                    row.domain.as_deref() == Some("sea")
                        && row.class == "military"
                        && self.is_friendly_player(unit.owner, neighbor.owner)
                })
                .count(),
            "ranged" | "siege" | "naval_raider" | "naval_ranged" => 0,
            "recon" if matches!(unit.kind.as_str(), "ranger" | "warakaq" | "grenzer") => 0,
            _ => return 0.0,
        };
        2.0 * (ships as f64 - adjacent as f64)
    }
}

#[cfg(test)]
mod tests;
