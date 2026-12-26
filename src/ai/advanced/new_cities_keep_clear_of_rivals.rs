//! `new-cities-keep-clear-of-rivals`: a site within seven tiles of a rival
//! major's city is worth less to a Settler.
//!
//! **Why.** A rival declares war on a seat whose city stands near one of its
//! own. The declaration model fitted on 68 live games and 119 wars
//! (`src/rival_war_pace.rs`, PR #4344, AUC 0.83) gives "their city within 7
//! tiles of ours" a weight of +1.53 on the logit, 4.6 times the odds of a
//! declaration in any ten turns; a city 8 to 10 tiles away weighs +0.24, and
//! the ratio of the two powers hardly anything. The site score knew nothing
//! of that line: it holds a rival's city against a site only nearer than six
//! tiles, six points a tile, where a good seat is worth 100 to 150.
//!
//! Simulated whole Deity games against the live RHAI field (2026-12-26, 1,200
//! games, seeds 941000000..599 and 942000000..599, every victory on): the
//! first rival city came within seven tiles of ours by turn 30 in 382 games,
//! and those seats were at war by turn 45 in 66% of games and eliminated in
//! 68%, against 42% and 44% when it happened on turns 31 to 50. In 219 of the
//! 1,200 our own second or third city made that first near pair, on the turn
//! it was founded (median turns 18 and 27).
//!
//! **What it does.** With the gene on a site loses [`WAR_LINE_SITE_PENALTY`]
//! when a rival major's city the seat may read stands within
//! [`WAR_LINE_TILES`] of it. That is enough to move a city a tile or two
//! across the line and not enough to give up a clearly better seat, so a
//! crowded seat still founds. City-states do not count: the model is of
//! majors. Off, nothing here runs.

use super::AdvancedAi;
use crate::game::Game;
use crate::Pos;

/// A rival major's city this near to a city of ours is what the live AI
/// declares over. The site atlas forgets its values as far from a city that
/// came or went (`SITE_READS_RIVAL_CITIES_WITHIN`).
pub(super) const WAR_LINE_TILES: i32 = 7;

/// What a site inside the line loses: twice fresh water's housing term, a
/// fifth of a good seat.
pub(super) const WAR_LINE_SITE_PENALTY: f64 = 24.0;

impl AdvancedAi {
    /// The gene's charge for founding at `pos`, given the cities of others
    /// the seat may read. Zero with the gene off, and when no rival major's
    /// city stands within [`WAR_LINE_TILES`].
    pub(super) fn rival_war_line_site_penalty(
        &self,
        g: &Game,
        pid: usize,
        pos: Pos,
        other_cities: &[Pos],
    ) -> f64 {
        if !self.new_cities_keep_clear_of_rivals || other_cities.is_empty() {
            return 0.0;
        }
        let ruler = g.map.ruler(pos);
        let inside = other_cities.iter().any(|&city| {
            ruler.reaches(city, WAR_LINE_TILES)
                && g.city_at(city)
                    .and_then(|cid| g.cities.get(&cid))
                    .is_some_and(|rival| rival.owner != pid && g.players[rival.owner].is_major())
        });
        if inside {
            WAR_LINE_SITE_PENALTY
        } else {
            0.0
        }
    }
}

#[cfg(test)]
mod tests;
