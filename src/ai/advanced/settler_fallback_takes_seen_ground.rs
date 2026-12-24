//! `settler-fallback-takes-seen-ground`: when the preferred site search
//! finds nothing, the Settler's wider fallback takes seen ground before it
//! walks toward a plot the seat has never seen.
//!
//! ## What the live runs say (110 Deity runs, 2026-11-19 12:00Z to 11-20)
//!
//! - `settler-never-idles`' exhaustion fallback ("Settler takes a site the
//!   preferred search refused") named 626 sites in 94 of the 110 runs. 217 of
//!   them (35%) ended at the Settler's next change of destination as "the old
//!   site is water" (187) or "impassable" (30): plots the board marked
//!   `unknown` when they were named, which no seen plot can be. The walks
//!   toward them lasted 643 turns in all, about three each.
//! - Its ranked list is the advanced scan, which values an unknown plot from
//!   its seen neighbours, so a fog plot on a coast can outrank every seen
//!   site. `settler-keeps-its-named-site` already refuses unknown plots in the
//!   ranked pick (of 141 such plots later revealed, 79 were Coast or Ocean and
//!   5 Mountains, and 15 of 153 were ever founded), but its header says the
//!   exhaustion fallbacks still look into the fog, as before.
//! - Run civvis-20261120T071206Z (Mali, Lv 8 Deity): the Settler built on t10
//!   was sent by this fallback to three plots across the map seam that it had
//!   never seen, (-13, 27), (-15, 30) and (-15, 31), worth 15 to 21; each was
//!   set aside the turn after as water, water, impassable, then (-11, 24) as
//!   water on t15. Only then did the legal-site tier name the seen (53, 25),
//!   worth 160.8, seven tiles the other way.
//!
//! ## What the gene does
//!
//! Inside `settler_exhaustion_target` (`advanced/settler_never_idles.rs`):
//!
//! 1. The ranked tier (tier 2) asks its seen sites first, with the same
//!    filters, reachability and Loyalty forecast as before.
//! 2. If none passes, the legal-site tier (tier 3) is asked over seen plots
//!    only, with its own safety, Loyalty and route checks unchanged.
//! 3. Only then are the ranked tier's unseen plots asked, in its order, and
//!    after them tier 3 over every plot. If the native expansion fallback
//!    names fog facing open water, try a nearby continuation of land first.
//!
//! A seen site taken while an unseen plot ranked above it is journalled as
//! "Settler takes seen ground before the fog", naming both plots.
//!
//! ## Measured (2026-11-20, PR #5570)
//!
//! Paired one-frame `civvis_orders` replays of 480 live frames from 88 of
//! those runs (each turn whose live fallback named a site later dropped: 209
//! as water or impassable, 271 for another reason), off against on, with the
//! run's own genome. Archive:
//! `docs/eval/2026-11-20-settler-fallback-takes-seen-ground.native-queries.tar.xz`.
//!
//! - The off arm's fallback named an unseen plot in 321 frames, the on arm
//!   in 75 (no seen site passed either tier there).
//! - A Settler's destination changed in 267 frames. In 273 the on arm passed
//!   over an unseen plot: 223 times through the seen legal-site tier, 50
//!   through the ranked tier. The seen site was worth a median 103.1 (the
//!   same after visible threats) against the unseen plot's 36.0, both a
//!   median 7 tiles away, and was worth more in 228 of the 273.
//! - Mali t10: the on arm marches to (53, 25), worth 195.8, six tiles away.
//!   The ranked search refused it because it lies six tiles from Geneva,
//!   inside `CITY_STATE_SETTLEMENT_BUFFER`, which the legal-site tier does
//!   not apply. That refusal is deliberate and left as it is.
//! - ⚠ The same holds broadly: 216 of the 223 legal-site picks lie within six
//!   tiles of a city-state centre the seat has seen (136 at exactly four).
//!   Off, the Settler walks toward the fog first and the legal-site tier
//!   names such a site only once the fog plots are spent; on, it names it at
//!   once. An unseen plot's own distance to a city-state is unknown.
//!
//! No frame is played forward: the founding turn is not measured here.
//!
//! ## What is untouched
//!
//! The preferred search, the step-risk drop and the capture and
//! hostile-reach holds; the stranded Settler's frontier step toward unseen
//! land (`settler_stranded`, `settler_frontier_step`), which runs only when
//! both tiers return nothing; every filter of both tiers. With no unknown
//! plot in the ranked list (every native board, and most live frames) the
//! order is the historical one.
//!
//! The same order is native Deity Online Continents policy after turn 60.
//! In Ramses `152815Z`, the exhausted fallback twice named a plot later
//! revealed as water. At t95, the confirmed-land search names Sais, the
//! actual later founding tile, instead of renewing the opposite march.
//! Fog stays eligible after confirmed land has failed the existing gates.

use super::settling::SettlerDecisionCache;
use super::{AdvancedAi, Game};
use crate::setup::{GameSpeed, MapScript};
use crate::think;
use crate::Pos;

#[derive(Clone, Copy)]
pub(super) enum Ground {
    Seen,
    LandEdge,
    Any,
}

impl Ground {
    pub(super) fn accepts(self, g: &Game, pos: Pos) -> bool {
        match self {
            Self::Any => true,
            Self::Seen => !AdvancedAi::plot_is_unseen(g, pos),
            Self::LandEdge => {
                if !AdvancedAi::plot_is_unseen(g, pos) {
                    return false;
                }
                let mut land = false;
                for n in g.map.neighbors(pos) {
                    let Some(tile) = g.map.get(n) else { continue };
                    if g.rules.is_unknown(tile) {
                        continue;
                    }
                    if g.rules.is_water(tile) {
                        return false;
                    }
                    land |= g.rules.is_passable(tile);
                }
                land
            }
        }
    }
}

impl AdvancedAi {
    pub(super) fn exhaustion_prefers_seen_ground(&self, g: &Game, pid: usize) -> bool {
        self.settler_fallback_takes_seen_ground
            || (pid == crate::game::MIRRORED_SEAT
                && !g.host_observed.is_empty()
                && g.game_speed == GameSpeed::Online
                && g.map_script == MapScript::Continents
                && g.difficulty == "deity"
                && g.turn >= 60)
    }

    /// Whether the board marks `pos` unknown: ground this seat has never seen.
    pub(super) fn plot_is_unseen(g: &Game, pos: Pos) -> bool {
        g.map.get(pos).is_some_and(|tile| g.rules.is_unknown(tile))
    }

    /// Two stretches of Coast without any known land also suggest water.
    fn faces_open_water(g: &Game, pos: Pos) -> bool {
        let mut coast = 0;
        let mut land = false;
        for n in g.map.neighbors(pos) {
            let Some(tile) = g.map.get(n) else { continue };
            if g.rules.is_unknown(tile) {
                continue;
            }
            if tile.terrain == "ocean" {
                return true;
            }
            if tile.terrain == "coast" {
                coast += 1;
            } else if !g.rules.is_water(tile) {
                land = true;
            }
        }
        coast >= 2 && !land
    }

    /// Unknown plots are routes for exploration. A charted Ocean beside
    /// the unseen site is a poor prospect for founding a city.
    /// Search the land frontier no more than two tiles
    /// farther away. Keep every safety and reservation check and retain
    /// the original trip if the frontier offers nothing.
    pub(super) fn reconsider_ocean_site(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        site: Pos,
        avoided: Option<Pos>,
        cache: &mut SettlerDecisionCache,
    ) -> Pos {
        if pid != crate::game::MIRRORED_SEAT
            || g.host_observed.is_empty()
            || !self.exhaustion_prefers_seen_ground(g, pid)
            || !Self::plot_is_unseen(g, site)
            || !g.cities.values().any(|c| c.owner == pid)
            || !Self::faces_open_water(g, site)
        {
            return site;
        }
        let radius = (g.wdist(g.units[&uid].pos, site) + 2).min(14);
        let Some(edge) = self.exhaustion_legal_site_with_cache(
            g,
            pid,
            uid,
            radius,
            avoided,
            Ground::LandEdge,
            cache,
        ) else {
            return site;
        };
        if self.settler_capture_scars.contains_key(&edge)
            || self.fresh_war_holds_the_ground(edge)
            || self.lens_refuses_the_march(g, pid, uid, edge)
        {
            return site;
        }
        think!(self.journal(), Expansion, Decision, "Settler follows the land frontier";
            "settler-fallback-takes-seen-ground: {site:?} faces open water and {edge:?} continues known land"; edge);
        edge
    }

    /// A march into fog is provisional. A colony seen along the way need
    /// not wait for the original destination to be disproven. Apply the
    /// same reachable, risk and loyalty filters as on the original pick.
    pub(super) fn revealed_alternative_to_fog(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        target: Pos,
        avoided: Option<Pos>,
        cache: &mut SettlerDecisionCache,
    ) -> Option<Pos> {
        if pid != crate::game::MIRRORED_SEAT
            || g.host_observed.is_empty()
            || !self.exhaustion_prefers_seen_ground(g, pid)
            || self.settler_relaxed_targets.get(&uid) != Some(&target)
            || !Self::plot_is_unseen(g, target)
        {
            return None;
        }
        let radius = (g.wdist(g.units.get(&uid)?.pos, target) + 2).min(6);
        let site = self.exhaustion_legal_site_with_cache(
            g,
            pid,
            uid,
            radius,
            avoided,
            Ground::Seen,
            cache,
        )?;
        if self.settler_capture_scars.contains_key(&site)
            || self.fresh_war_holds_the_ground(site)
            || self.lens_refuses_the_march(g, pid, uid, site)
        {
            return None;
        }
        Some(site)
    }

    /// Move the unseen plots out of the exhaustion fallback's ranked list and
    /// return them; both keep their ranked order. Outside the native policy
    /// and exploratory opt-in, `ranked` is untouched and the result is empty.
    pub(super) fn exhaustion_fog_set_aside(
        &self,
        g: &Game,
        pid: usize,
        ranked: &mut Vec<(Pos, f64)>,
    ) -> Vec<(Pos, f64)> {
        if !self.exhaustion_prefers_seen_ground(g, pid) {
            return Vec::new();
        }
        let (seen, fog): (Vec<_>, Vec<_>) = std::mem::take(ranked)
            .into_iter()
            .partition(|(pos, _)| !Self::plot_is_unseen(g, *pos));
        *ranked = seen;
        fog
    }

    /// Journal a seen site taken while an unseen plot ranked above it.
    /// `worth` is the ranked value of a tier-2 site; `None` is the tier-3
    /// legal-site search over seen plots, asked when no seen ranked site
    /// passed. Nothing is written when the ranked list held no unseen plot.
    pub(super) fn journal_fog_passed_over(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        site: Pos,
        worth: Option<f64>,
        fog: &[(Pos, f64)],
    ) {
        let Some(&(plot, plot_worth)) = fog.first() else {
            return;
        };
        if worth.is_some_and(|worth| worth >= plot_worth) {
            // The seen site ranked first anyway: nothing was passed over.
            return;
        }
        let from = g.units[&uid].pos;
        let tier = if worth.is_some() {
            "the wider ranking"
        } else {
            "the legal-site search"
        };
        let visible = self.battlefront_visibility(g, pid);
        think!(self.journal(), Expansion, Detail,
               "Settler takes seen ground before the fog";
               "settler-fallback-takes-seen-ground: {} unseen plot(s) ranked first, the best \
                {plot:?} (worth {plot_worth:.1}, {} tiles away); {tier} names {site:?}, seen, {} \
                tiles away, worth {:.1} ({:.1} after visible threats)",
               fog.len(), g.wdist(from, plot), g.wdist(from, site),
               self.settle_value(g, pid, site),
               self.settle_value_visible(g, pid, site, &visible); site);
    }
}

#[cfg(test)]
mod tests;
