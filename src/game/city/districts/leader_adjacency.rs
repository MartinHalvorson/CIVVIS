//! The adjacency six civilizations have of their own: what the shipped
//! `MODIFIER_PLAYER_CITIES_*_ADJACENCY` rows of their traits pay, with the
//! ordinary rules `ExcludedAdjacencies` takes away from them.
//!
//! One table, read twice: a standing district adds the difference in
//! `Game::add_leader_adjacency`, and the settlement scan folds the same rule
//! into its per-civilization table (`LeaderAdjacency::fold_into`). Gaul's
//! mines are older and live in `Game::add_gaul_mine_adjacency`.

use super::*;

/// Every civilization with a row in [`LeaderAdjacency::of`].
pub(in crate::game) const LEADER_ADJACENCY_CIVS: [&str; 6] = [
    "Brazil",
    "Indonesia",
    "Japan",
    "Khmer",
    "Netherlands",
    "Poland",
];

/// What the ordinary rule pays for each tile where one of these replaces it.
const REPLACED: f64 = 0.5;

/// One rule: `amount` for each tile of `kind`, whole points only.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::game) struct LeaderAdjacency {
    kind: AdjacencyCount,
    amount: f64,
    /// In place of the ordinary half point for the same tile, not beside it.
    replaces: bool,
}

impl LeaderAdjacency {
    /// The rule `civ` has for districts of `family`. No civilization has two
    /// for the same family.
    #[inline]
    pub(in crate::game) fn of(civ: &str, family: Name, names: &AdjacencyNames) -> Option<Self> {
        if !LEADER_ADJACENCY_CIVS.contains(&civ) {
            return None;
        }
        Self::of_listed(civ, family, names)
    }

    #[cold]
    #[inline(never)]
    fn of_listed(civ: &str, family: Name, names: &AdjacencyNames) -> Option<Self> {
        let campus = family == names.campus;
        let holy_site = family == names.holy_site;
        let hub = family == names.commercial_hub;
        let harbor = family == names.harbor;
        let theater = family == names.theater_square;
        let industry = family == names.industrial_zone;
        let (applies, kind, amount, replaces) = match civ {
            // Meiji Restoration: a whole point for each district beside it.
            "Japan" => (
                campus || holy_site || hub || harbor || theater || industry,
                AdjacencyCount::District,
                1.0,
                true,
            ),
            // Lithuanian Union.
            "Poland" => (holy_site, AdjacencyCount::District, 1.0, true),
            // Amazon. Only the Campus had a rainforest rule to replace.
            "Brazil" => (
                campus || holy_site || hub || theater,
                AdjacencyCount::Jungle,
                1.0,
                campus,
            ),
            // Grote Rivieren.
            "Netherlands" => (
                campus || theater || industry,
                AdjacencyCount::River,
                2.0,
                false,
            ),
            // Monasteries of the King.
            "Khmer" => (holy_site, AdjacencyCount::River, 2.0, false),
            // Great Nusantara: a point for every two.
            "Indonesia" => (
                campus || holy_site || theater || industry,
                AdjacencyCount::Coast,
                0.5,
                false,
            ),
            _ => return None,
        };
        applies.then_some(Self {
            kind,
            amount,
            replaces,
        })
    }

    /// `amount` of what a district of `family` earns.
    fn yields(family: Name, amount: f64, names: &AdjacencyNames) -> Yields {
        let mut paid = Yields::default();
        if family == names.campus {
            paid.science = amount;
        } else if family == names.holy_site {
            paid.faith = amount;
        } else if family == names.theater_square {
            paid.culture = amount;
        } else if family == names.industrial_zone {
            paid.production = amount;
        } else {
            paid.gold = amount;
        }
        paid
    }

    /// Put this rule into one district's list for the settlement scan.
    pub(in crate::game) fn fold_into(
        self,
        family: Name,
        names: &AdjacencyNames,
        rules: &mut Vec<CompactAdjacencyRule>,
        from: usize,
        multi: &mut Vec<Yields>,
    ) {
        let own = CompactAdjacencyRule::from_bonus(
            self.kind,
            Self::yields(family, self.amount, names),
            multi,
        );
        match rules[from..]
            .iter_mut()
            .find(|rule| self.replaces && rule.kind == self.kind)
        {
            Some(ordinary) => *ordinary = own,
            None => rules.push(own),
        }
    }
}

impl Game {
    /// Add what `rule` pays a standing district over the ordinary rules.
    #[cold]
    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn add_leader_adjacency(
        &self,
        rule: LeaderAdjacency,
        tile: &crate::world::Tile,
        neighbors: &[Option<&crate::world::Tile>; 6],
        summary: &NeighborAdjacencySummary,
        owner: Option<usize>,
        assume: Option<&crate::game::adjacency::PlanAssumption>,
        nearby: Option<NeighborDistricts>,
        city_centers: Option<usize>,
        family: Name,
        names: &AdjacencyNames,
        cache: Option<&CachedDistrictAdj>,
        detail: Option<&mut Vec<AdjacencySource>>,
        adj: &mut Yields,
    ) {
        let count = self.count_adjacency_kind(
            tile,
            neighbors,
            summary,
            owner,
            assume,
            nearby,
            city_centers,
            rule.kind,
            cache,
        );
        let n = count as f64;
        let ordinary = if rule.replaces { REPLACED } else { 0.0 };
        let gained = (n * rule.amount).trunc() - (n * ordinary).trunc();
        if gained == 0.0 {
            return;
        }
        let paid = LeaderAdjacency::yields(family, gained, names);
        adj.add(paid);
        if let Some(detail) = detail {
            detail.push(AdjacencySource {
                source: "leader_adjacency".to_string(),
                count,
                percent: 0.0,
                yields: paid,
                raw: LeaderAdjacency::yields(family, n * (rule.amount - ordinary), names),
            });
        }
    }
}

#[cfg(test)]
mod tests;
