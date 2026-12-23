//! `sites-keep-their-distance`: a new city is worth less the nearer it stands
//! to a city of a major at least as strong as we are, out to
//! [`SITE_DISTANCE_REACH`] tiles.
//!
//! **Why (82 live games at Emperor and up against RHAI, 2026-12-16..22).** The
//! risk of losing a city falls with its distance to the nearest known rival
//! city, a long way past the six tiles the site value reads:
//!
//! | Distance, tiles | Lost per 1,000 city-turns from t60 |
//! |---|---|
//! | under 5 | 16.6 |
//! | 5-7 | 9.0 |
//! | 7-9 | 5.6 |
//! | 9-12 | 3.4 |
//! | 12-16 | 2.2 |
//! | 16 and over | 0 in 1,033 |
//!
//! Among our own cities on the same turn, five tiles farther halves the odds
//! of being the one that falls (z -3.5). Of 265 cities founded from t25 on,
//! the median stood 8 tiles from a rival city and 26% stood 12 or more away;
//! for 61% there was free ground we had seen 12 or more away, within 8 tiles
//! of our own cities. Cities founded 12 or more away were lost within 60 turns
//! 10% of the time, nearer ones 31-43%.
//!
//! **What it does.** [`SITE_DISTANCE_PRICE`] comes off a site's value for each
//! tile it stands inside the reach of the nearest such city. An ordinary site
//! is worth about 100, so ground 8 tiles from a strong rival gives way to
//! ground 14 away that is up to 24 poorer. Nothing is forbidden, and a rival
//! weaker than us costs nothing.
//!
//! Only cities this seat knows count (`settlement_reads_city`). Off, no value
//! changes.

use super::*;

/// How far, in tiles, a strong rival's city makes a site worth less.
pub(super) const SITE_DISTANCE_REACH: i32 = 14;

/// What each tile inside the reach takes off a site's value.
pub(super) const SITE_DISTANCE_PRICE: f64 = 4.0;

impl AdvancedAi {
    /// The known cities of every major that fields at least our military
    /// power. Empty with the gene off.
    pub(super) fn strong_rival_cities(&self, g: &Game, pid: usize) -> Vec<Pos> {
        if !self.sites_keep_their_distance {
            return Vec::new();
        }
        let ours = g.military_power(pid);
        let strong: Vec<bool> = g
            .players
            .iter()
            .enumerate()
            .map(|(other, player)| {
                other != pid
                    && player.alive
                    && !player.is_minor
                    && !player.is_barbarian
                    && !player.is_free_city
                    && g.military_power(other) >= ours
            })
            .collect();
        g.cities
            .values()
            .filter(|city| strong[city.owner] && self.settlement_reads_city(g, pid, city))
            .map(|city| city.pos)
            .collect()
    }

    /// What standing this near to the nearest of `cities` takes off a site.
    pub(super) fn site_distance_price(g: &Game, pos: Pos, cities: &[Pos]) -> f64 {
        cities
            .iter()
            .map(|&city| g.wdist_capped(pos, city, SITE_DISTANCE_REACH))
            .min()
            .map_or(0.0, |away| {
                SITE_DISTANCE_PRICE * f64::from((SITE_DISTANCE_REACH - away).max(0))
            })
    }
}

#[cfg(test)]
mod tests;
