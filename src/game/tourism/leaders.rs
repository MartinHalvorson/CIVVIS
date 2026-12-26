//! Tourism a civilization or its leader has of its own, and the Diplomatic
//! Favor one of them makes of it.
//!
//! Each rule is a trait of the shipped database. `docs/FIDELITY.md`, "Tourism
//! of a civilization's own", has what the logged games showed.

use super::*;

/// `REQUIREMENT_PLOT_NEAR_CAPITAL` of `PLAYER_HAS_BAKUHAN_REUIREMENTS`.
const BAKUHAN_REACH: i32 = 6;

impl Game {
    /// `TRAIT_WONDER_DOUBLETOURISM`, Grand Tour: France's Wonders of any era
    /// pay double.
    #[inline]
    pub(super) fn wonder_tourism_factor(&self, pid: usize) -> f64 {
        if self.owns_civ_unique(pid, "France") {
            2.0
        } else {
            1.0
        }
    }

    /// Japan has two leaders and Hojo plays by default, so Tokugawa is only
    /// ever one the host named.
    #[inline]
    fn is_tokugawa(&self, pid: usize) -> bool {
        self.owns_civ_unique(pid, "Japan")
            && self
                .observed_leader_types
                .get(&pid)
                .is_some_and(|leader| leader == "LEADER_TOKUGAWA")
    }

    /// `TRAIT_TOKUGAWA_LOYALTY_NEAR_CAPITAL`: his cities within six tiles of the
    /// Capital, and the Capital, are always loyal.
    pub(in crate::game) fn bakuhan_holds(&self, pid: usize, at: Pos) -> bool {
        self.is_tokugawa(pid)
            && self.home_capital(pid).is_none_or(|capital| {
                self.wdist_capped(capital.pos, at, BAKUHAN_REACH) <= BAKUHAN_REACH
            })
    }

    /// `TOKUGAWA_TOURISM_DISTRICTS`: with Flight, every district within six
    /// tiles of the Capital pays 1, a City Center and a Wonder as much as any
    /// other, pillaged or not. Lists the tiles that pay, each with its city.
    pub(super) fn bakuhan_tourism_sites(&self, pid: usize) -> Vec<(u32, Pos)> {
        if !self.is_tokugawa(pid) || !self.players[pid].techs.contains(&crate::name!("flight")) {
            return Vec::new();
        }
        let ours = || self.cities.values().filter(|city| city.owner == pid);
        let Some(capital) = ours().find(|city| self.city_has_palace(city)) else {
            return Vec::new();
        };
        ours()
            .flat_map(|city| {
                city.districts
                    .iter()
                    .map(|(_, &at)| at)
                    .chain(city.wonders.values().copied())
                    .filter(|&at| at != city.pos)
                    .chain(std::iter::once(city.pos))
                    .map(|at| (city.id, at))
            })
            .filter(|&(_, at)| self.wdist_capped(capital.pos, at, BAKUHAN_REACH) <= BAKUHAN_REACH)
            .collect()
    }

    /// `TOKUGAWA_NEGATIVE_INTERNATIONAL_TOURISM`: what a Trade Route to a
    /// civilization adds to the Tourism against it, over everyone else's 25.
    #[inline]
    pub(super) fn leader_route_tourism_pct(&self, pid: usize) -> f64 {
        if self.is_tokugawa(pid) {
            -25.0
        } else {
            0.0
        }
    }

    /// `TRAIT_TOURISM_INTO_FAVOR`, Four Faces of Peace: Canada gets a
    /// Diplomatic Favor a turn for every whole 100 Tourism a turn.
    pub(in crate::game) fn tourism_favor(&self, pid: usize) -> f64 {
        if self.owns_civ_unique(pid, "Canada") {
            (self.tourism_per_turn(pid) / 100.0).floor()
        } else {
            0.0
        }
    }
}

#[cfg(test)]
mod tests;
