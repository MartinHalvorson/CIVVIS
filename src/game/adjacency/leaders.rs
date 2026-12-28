//! The adjacency some civilizations have of their own: what the shipped
//! `MODIFIER_PLAYER_CITIES_*_ADJACENCY` rows of their traits pay, with the
//! ordinary rules `ExcludedAdjacencies` takes away from them.
//!
//! The host counts these rows with code of its own, and that code never asks
//! whether a neighbour is pillaged. The ordinary rows do. So a pillaged
//! district still pays Japan's Campus, and a pillaged Mine Gaul's.

use super::surroundings::{Kinds, Surroundings};
use super::tables::AdjacencyFamily;
use crate::game::city::LeaderYields;
use crate::game::{City, Game};

/// What the ordinary rule pays for each tile where one of these replaces it.
const REPLACED: f64 = 0.5;

/// `THEODORA_HOLY_SITE_ADJACENCY_FARM` and `THEODORA_HIPPODROME_ADJACENCY_FARM`.
const METANOIA_FARM_FAITH: f64 = 1.0;

/// What each Mine beside it pays a district of Gaul's.
pub(super) const GAUL_MINE: f64 = 0.5;

/// One rule: `amount` for each neighbour of `kind`, whole points only.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::game) struct LeaderAdjacency {
    pub(super) kind: Kinds,
    amount: f64,
    /// The kind whose ordinary half point this one stands in for.
    replaces: Kinds,
}

impl LeaderAdjacency {
    /// Whether this leader earns the adjacency that other leaders of the
    /// same civilization may lack. Settlement prices depend on this too.
    #[inline]
    pub(super) fn leader_bonus(game: &Game, pid: usize) -> bool {
        match game.players[pid].civ.as_str() {
            "England" => game.league_age_of_steam(pid),
            "Kongo" => {
                game.base_ruleset.uses_bbg()
                    && game.leader_yields(pid, LeaderYields::Nzinga).is_some()
            }
            "Poland" => game.led_by_default(pid, "Poland", "LEADER_JADWIGA"),
            "Japan" => {
                !game.base_ruleset.uses_bbg() || game.led_by_default(pid, "Japan", "LEADER_HOJO")
            }
            _ => false,
        }
    }

    /// Base/Japan.sql excludes River_Gold for both leaders.
    #[inline]
    pub(super) fn excludes_river_gold(
        game: &Game,
        pid: usize,
        family: Option<AdjacencyFamily>,
    ) -> bool {
        family == Some(AdjacencyFamily::CommercialHub)
            && game.base_ruleset.uses_bbg()
            && game.players[pid].civ == "Japan"
    }

    /// The rule this seat has for districts of `family`. No civilization has two
    /// for the same family.
    #[inline]
    pub(super) fn of(game: &Game, pid: usize, family: AdjacencyFamily) -> Option<Self> {
        let civ = game.players[pid].civ.as_str();
        use AdjacencyFamily::{Campus, CommercialHub, Harbor, HolySite};
        let more = |kind, amount| {
            let replaces = Kinds::NONE;
            Some(Self {
                kind,
                amount,
                replaces,
            })
        };
        let instead = |kind, replaces| {
            let amount = 1.0;
            Some(Self {
                kind,
                amount,
                replaces,
            })
        };
        match (civ, family) {
            ("England", AdjacencyFamily::IndustrialZone) if Self::leader_bonus(game, pid) => {
                more(Kinds::DOCKYARD, 1.0)
            }
            ("Kongo", CommercialHub | AdjacencyFamily::TheaterSquare)
                if Self::leader_bonus(game, pid) =>
            {
                more(Kinds::MBANZA, 2.0)
            }
            // Meiji Restoration: a whole point for each district beside it.
            // BBG moves the two Gold rules to Hojo. Tokugawa keeps the
            // ordinary half point for each unpillaged district.
            ("Japan", CommercialHub | Harbor) if !Self::leader_bonus(game, pid) => None,
            ("Japan", _) => instead(Kinds::ANY_DISTRICT, Kinds::DISTRICT),
            // Lithuanian Union.
            ("Poland", HolySite) if Self::leader_bonus(game, pid) => {
                instead(Kinds::ANY_DISTRICT, Kinds::DISTRICT)
            }
            // Amazon. Only the Campus had a rainforest rule to replace.
            ("Brazil", Campus) => instead(Kinds::JUNGLE, Kinds::JUNGLE),
            ("Brazil", Harbor | AdjacencyFamily::IndustrialZone) => None,
            ("Brazil", _) => more(Kinds::JUNGLE, 1.0),
            // Grote Rivieren.
            ("Netherlands", HolySite | CommercialHub | Harbor) => None,
            ("Netherlands", _) => more(Kinds::RIVER, 2.0),
            // Monasteries of the King.
            ("Khmer", HolySite) => more(Kinds::RIVER, 2.0),
            // Great Nusantara: a point for every two.
            ("Indonesia", CommercialHub | Harbor) => None,
            ("Indonesia", _) => more(Kinds::COAST, 0.5),
            _ => None,
        }
    }

    /// The neighbours that count, and what they are worth over the ordinary
    /// rules: in whole points, and before the rounding.
    pub(super) fn gained(&self, around: &Surroundings) -> (usize, f64, f64) {
        let count = around.count(self.kind);
        let own = count as f64 * self.amount;
        let ordinary = around.count(self.replaces) as f64 * REPLACED;
        (count, own.trunc() - ordinary.trunc(), own - ordinary)
    }
}

impl Game {
    /// The rule `pid` has for districts of `family`. Metanoia is Theodora's and
    /// not Basil's, so it is no row of [`LeaderAdjacency::of`].
    #[inline]
    pub(super) fn leader_adjacency(
        &self,
        pid: usize,
        family: AdjacencyFamily,
    ) -> Option<LeaderAdjacency> {
        let civ = &*self.players[pid].civ;
        if civ == "Byzantium" {
            return (family == AdjacencyFamily::HolySite
                && self.leader_yields(pid, LeaderYields::Theodora).is_some())
            .then_some(LeaderAdjacency {
                kind: Kinds::ANY_FARM,
                amount: METANOIA_FARM_FAITH,
                replaces: Kinds::NONE,
            });
        }
        LeaderAdjacency::of(self, pid, family)
    }

    /// Theodora's Faith for the Farms beside the city's Hippodromes. A
    /// Hippodrome has no adjacency of its own, and no card doubles this.
    pub(in crate::game) fn hippodrome_farm_faith(&self, city: &City) -> f64 {
        let hippodrome = crate::name!("hippodrome");
        let sites = city.districts.positions(hippodrome).iter();
        let farms: usize = sites
            .filter(|&&at| self.district_is_active(city, hippodrome, at))
            .map(|&at| self.surroundings(city.owner, at).count(Kinds::ANY_FARM))
            .sum();
        METANOIA_FARM_FAITH * farms as f64
    }
}

#[cfg(test)]
mod tests;
