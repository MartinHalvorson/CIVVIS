//! `faith-war-at-match-point-2`: standalone defensive faith war at match point
//! and pre-flip veto, universal heretic hunt with pursuit, converter pact
//! guard, and emergency home condemner recruitment.
//!
//! Version 1 (`faith-war-at-match-point`) shipped in the deployment genome and
//! live force-on list, but gated both its trigger and its caller on
//! `faith-war-before-the-flip-2` (which is off in both), waited for a city of
//! ours to flip before declaring, excluded founders whose own majority was
//! being overwhelmed, and left non-Domination lanes without `plan_heretic_hunt`
//! once the war opened. As a result, a dedicated religious founder walked
//! Apostles through peaceful empires and converted their last holdout in one
//! to three turns.
//!
//! Under version 2 (carrying version 1's match-point war without requiring
//! `faith-war-before-the-flip-2`):
//! 1. **Standalone match-point declaration**: opens a non-front defensive
//!    faith war on any lane (sparing a Religion lane whose own majority is not
//!    yet endangered) when a founder stands at true match point against us
//!    (`we_are_the_last_holdout` or `faith_at_match_point`) with visible
//!    spreaders within six tiles of our cities — without waiting for a city to
//!    flip first when we are the last holdout. Earlier, defend a home
//!    majority already under active conversion when a visible wave can
//!    finish it and a home soldier can condemn a spreader this turn.
//! 2. **Universal heretic hunt and pursuit**: runs `plan_heretic_hunt` on every
//!    lane (with a zero-allocation early exit when no condemnable spreader is
//!    present), honours peacetime World Congress `world_religion` option B
//!    condemnations, and dispatches the nearest free home land military unit to
//!    pursue an uncondemned threatening spreader inside or near our borders.
//! 3. **Converter pact guard**: refuses to offer, renew, or accept a declared
//!    friendship or alliance with a founder whose religion is at match point
//!    or threatening our home majority (any rival founder in a duel),
//!    so the defensive war is never locked behind a pact.
//! 4. **Emergency home condemner**: when a founder stands at match point with
//!    visible spreaders near our cities and we hold fewer than
//!    [`V2_MIN_HOME_CONDEMNERS`] healthy land military units near home, buys or
//!    queues a fast/cheap land military unit in the nearest city so the empire
//!    can condemn the wave.
//!
//! Off: exact no-op.

use super::faith_war_at_match_point::MatchPoint;
use super::faith_war_before_the_flip::{FaithWar, FAITH_WAR_CLEAR_TURNS};
use super::religious_interception::visible_home_spreaders;
use super::*;
use crate::shared_sort::SharedSort;

/// Minimum healthy land military units near our cities when facing visible
/// match-point spreaders before emergency condemner recruitment triggers.
pub(crate) const V2_MIN_HOME_CONDEMNERS: usize = 2;

/// Distance from any of our cities within which a home military unit counts as
/// available to condemn approaching spreaders.
const V2_HOME_CONDEMNER_RADIUS: i32 = 6;

/// Minimum HP for a home military unit to count as fit to hunt spreaders.
const V2_HOME_CONDEMNER_MIN_HP: i32 = 30;

/// Threat weight of one visible enemy spreader toward flipping our remaining
/// veto margin: an Apostle carries heavier spread charges than a Missionary.
fn spreader_flip_threat(kind: &str) -> usize {
    if kind == "apostle" {
        2
    } else {
        1
    }
}

impl AdvancedAi {
    /// Whether `rival` is a living met major who founded a religion that is not
    /// ours, along with `(living_majors, majors_following_faith)`.
    fn faith_war_v2_rival_tally<'a>(
        &self,
        g: &'a Game,
        pid: usize,
        rival: usize,
    ) -> Option<(&'a str, usize, usize)> {
        if !g.victory_conditions.religious
            || rival == pid
            || !self.answers_the_faith_of(g, pid, rival)
        {
            return None;
        }
        let faith = Self::faith_war_faith(g, rival)?;
        if g.players.get(pid)?.religion.as_deref() == Some(faith) {
            return None;
        }
        let (converted, majors) = self.religious_conversion_tally(g, rival);
        Some((faith, majors, converted))
    }

    /// Whether a founder seat on our own side should skip opening a faith war
    /// because its own religion still safely dominates home cities.
    fn faith_war_v2_own_faith_safe(&self, g: &Game, pid: usize, rival_faith: &str) -> bool {
        let Some(own) = g.players.get(pid).and_then(|p| p.religion.as_deref()) else {
            return false;
        };
        let cities = g.player_city_ids(pid);
        if cities.is_empty() {
            return false;
        }
        let on_ours = cities
            .iter()
            .filter_map(|cid| g.cities.get(cid))
            .filter(|city| g.city_religion(city) == Some(own))
            .count();
        let leaning = Self::our_cities_on_the_faith(g, pid, rival_faith);
        let majority_safe = on_ours.saturating_sub(1) * 2 > cities.len();
        if self.active_victory_target(g) == Some(VictoryTarget::Religion) {
            // Religion lane keeps peace to preserve its own Missionaries unless
            // its own majority is literally one flip away from collapsing.
            return majority_safe || leaning == 0;
        }
        // Non-Religion founders with an active home religious defender (Apostle
        // or Inquisitor) near their cities wait until a city actually leans.
        let has_home_religious_defender = g.player_unit_ids(pid).into_iter().any(|uid| {
            let u = &g.units[&uid];
            matches!(u.kind.as_str(), "apostle" | "inquisitor")
                && u.religion.as_deref() == Some(own)
                && u.hp >= 40
                && cities
                    .iter()
                    .any(|cid| g.wdist(g.cities[cid].pos, u.pos) <= 6)
        });
        majority_safe && leaning == 0 && has_home_religious_defender
    }

    /// Whether `rival`'s religion stands at a version-2 match point against us
    /// (decoupled from `faith-war-before-the-flip-2` and pre-flip on last
    /// holdout). Returns `(MatchPoint, is_true_match_point)`.
    pub(crate) fn faith_war_v2_reading(
        &self,
        g: &Game,
        pid: usize,
        rival: usize,
    ) -> Option<(MatchPoint, bool)> {
        let (faith, majors, converted) = self.faith_war_v2_rival_tally(g, pid, rival)?;
        let cities = g.player_city_ids(pid).len();
        if cities == 0 {
            return None;
        }
        let last_holdout = Self::we_are_the_last_holdout(g, pid, rival);
        let at_match_point = last_holdout || self.faith_at_match_point(g, rival);
        let leaning = Self::our_cities_on_the_faith(g, pid, faith);
        let already_ours = g.civ_follows_religion(pid, faith);
        let race = 100 * converted / majors.max(1);
        let reading = MatchPoint {
            majors,
            race,
            leaning,
            cities,
        };

        if self.meets_the_converter_early(g, pid, rival)
            && Self::conversion_has_begun(g, pid, rival, faith)
        {
            return Some((reading, true));
        }
        if !at_match_point {
            return None;
        }
        if !(self.last_holdout_fights_at_once && last_holdout)
            && self.faith_war_v2_own_faith_safe(g, pid, faith)
        {
            return None;
        }
        // If our majority already flipped while another major is the last
        // holdout, only fight if we are within 1 city of regaining our veto
        // (so condemning spreaders can flip a borderline city back).
        if already_ours && !last_holdout {
            let our_converted = g
                .player_city_ids(pid)
                .iter()
                .filter_map(|cid| g.cities.get(cid))
                .filter(|city| g.city_religion(city) == Some(faith))
                .count();
            if our_converted * 2 > cities + 2 || leaning == 0 {
                return None;
            }
        }
        // Last holdout does NOT wait for `leaning > 0`: spreaders at our
        // cities can flip our majority in a single turn.
        if !last_holdout && leaning == 0 {
            return None;
        }
        Some((reading, true))
    }

    /// Count only units that can still spread and require war to remove.
    fn conversion_wave(&self, g: &Game, pid: usize, rival: usize, faith: &str) -> Vec<u32> {
        let mut wave = visible_home_spreaders(g, pid, rival, faith);
        wave.retain(|uid| {
            let u = &g.units[uid];
            u.charges > 0
                && g.rules.units[u.kind].religious_spread > 0.0
                && !self.world_religion_condemns(g, u)
        });
        wave
    }

    /// A founder can take our majority long before the world tally warns us.
    /// In civvis-t12-20261214T233129Z Russia still held 1/6 majors as
    /// Orthodoxy went from 0/7 to 3/7 here, then 5/7 two turns later.
    /// Keep this local reading separate from the global match point: it
    /// must never waive the counter-war floor or lock us into a losing war.
    fn local_conversion_wave(
        &self,
        g: &Game,
        pid: usize,
        rival: usize,
        faith: &str,
    ) -> Option<(MatchPoint, Vec<u32>)> {
        let cities = g.player_city_ids(pid);
        if cities.is_empty() || g.civ_follows_religion(pid, faith) {
            return None;
        }
        let leaning = Self::our_cities_on_the_faith(g, pid, faith);
        if leaning == 0 || self.faith_war_v2_own_faith_safe(g, pid, faith) {
            return None;
        }
        let wave = self.conversion_wave(g, pid, rival, faith);
        // Save early wars for a wave led by an Apostle. An ordinary
        // Missionary push can still trigger the global match-point response.
        if wave.len() < 2 || !wave.iter().any(|uid| g.units[uid].kind == "apostle") {
            return None;
        }
        let needed = cities.len() / 2 + 1;
        let converted = cities
            .iter()
            .filter(|cid| g.city_religion(&g.cities[cid]) == Some(faith))
            .count();
        // Early declarations can consume an entire research race. Demand
        // evidence of sustained pressure: a second city here, or another
        // converted civilization, as well as a real wave at our border.
        let (following, majors) = self.religious_conversion_tally(g, rival);
        if converted == 0 || (converted < 2 && following < 2) {
            return None;
        }
        let threat: usize = wave
            .iter()
            .map(|uid| {
                let u = &g.units[uid];
                spreader_flip_threat(u.kind.as_str()).min(u.charges as usize)
            })
            .sum();
        // Two visitors justify an early war only on the last flip. More
        // distant danger needs a larger wave, counted from actual converts.
        if converted + threat < needed || (converted + 1 < needed && wave.len() < 3) {
            return None;
        }
        // A rival founder that has not converted still blocks this victory,
        // even before it secures a majority for its own religion. Leave that
        // contest to religious units and Congress until global match point.
        if g.players.iter().any(|other| {
            other.id != pid
                && other.id != rival
                && g.has_met(pid, other.id)
                && Self::faith_war_faith(g, other.id)
                    .is_some_and(|own| own != faith && !g.civ_follows_religion(other.id, faith))
        }) {
            return None;
        }
        Some((
            MatchPoint {
                majors,
                race: 100 * following / majors.max(1),
                leaning,
                cities: cities.len(),
            },
            wave,
        ))
    }

    /// Only spend peace early for an immediate interception. Borders, terrain
    /// and movement left can all invalidate a hunter's nominal range. Probe
    /// the same move and condemnation as the hunt on a post-declaration board.
    fn can_intercept_wave(
        &self,
        g: &Game,
        pid: usize,
        spreaders: &[u32],
        opening: &Action,
    ) -> bool {
        if !self.one_war_enemies(g, pid).is_empty()
            || Self::our_cities_falling(g, pid)
            || self.threatened_city(g, pid).is_some()
        {
            return false;
        }
        let mut board = g.speculative_clone();
        if board.apply(pid, opening).is_err() {
            return false;
        }
        board.player_unit_ids(pid).into_iter().any(|uid| {
            let unit = &board.units[&uid];
            let spec = &board.rules.units[unit.kind];
            spec.class == "military"
                && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
                && unit.hp >= V2_HOME_CONDEMNER_MIN_HP
                && unit.moves_left > 0.0
                && !unit.acted
                && unit.linked_to.is_none()
                && !board.is_embarked(unit)
                && spreaders.iter().any(|id| {
                    let Some(target) = board.units.get(id) else {
                        return false;
                    };
                    board.wdist(unit.pos, target.pos) <= spec.moves.max(1.0) as i32
                        && !self.preserve_competing_faith(&board, pid, target)
                        && Self::hunt_actions(&board, pid, uid, *id, target.pos).is_some()
                })
        })
    }

    /// Whether `faith-war-at-match-point-2` bars offering, renewing, or
    /// accepting a Declaration of Friendship or Alliance with `rival`, so a
    /// pact never locks out our religious defense war.
    pub(crate) fn faith_war_v2_bars_pact(&self, g: &Game, pid: usize, rival: usize) -> bool {
        let Some((faith, majors, _converted)) = self.faith_war_v2_rival_tally(g, pid, rival) else {
            return false;
        };
        if majors <= 2 {
            // In a 2-major game, any rival religion puts us on immediate match
            // point for a Religious Victory.
            return true;
        }
        self.meets_the_converter_early(g, pid, rival)
            || (self.converter_gets_no_pact && Self::faith_is_on_the_march(g, pid, rival, faith))
            || (self.converter_gets_no_pact_2 && Self::faith_holds_fifths(g, rival, faith, 2))
            || (self.converter_gets_no_pact_3 && Self::faith_holds_a_third(g, rival, faith))
            || Self::we_are_the_last_holdout(g, pid, rival)
            || self.faith_at_match_point(g, rival)
            || self.local_conversion_wave(g, pid, rival, faith).is_some()
    }

    /// `converter-gets-no-alliance`: the same bar for the two offers that never
    /// asked it, the coalition's and the shield's. Of 34 simulated four-player
    /// games a Religion seat won, the last holdout was its ally at the end of
    /// 13, and in 11 of those it signed after the faith held two of the three.
    pub(super) fn converter_bars_alliance(&self, g: &Game, pid: usize, rival: usize) -> bool {
        self.converter_gets_no_alliance && self.faith_war_v2_bars_pact(g, pid, rival)
    }

    /// `converter-gets-no-pact`: whether `faith`, which `rival` founded, holds
    /// a third civilization or leans on a city of ours. A pact signed after
    /// that outlasts the conversions still missing: of 25 simulated six-player
    /// games a Religion seat won against five of ours that all answered it at
    /// match point, the last holdout was its declared friend in 23, with
    /// soldiers standing beside converters they had no right to condemn.
    fn faith_is_on_the_march(g: &Game, pid: usize, rival: usize, faith: &str) -> bool {
        Self::our_cities_on_the_faith(g, pid, faith) > 0
            || g.players.iter().any(|other| {
                other.alive
                    && other.is_major()
                    && other.id != pid
                    && other.id != rival
                    && g.civ_follows_religion(other.id, faith)
            })
    }

    /// Whether `faith` holds at least a third of the living majors other than
    /// its founder, ourselves among them: one of three, two of five, three of
    /// nine.
    fn faith_holds_a_third(g: &Game, founder: usize, faith: &str) -> bool {
        let (mut others, mut holds) = (0, 0);
        for other in &g.players {
            if other.alive && other.is_major() && other.id != founder {
                others += 1;
                holds += usize::from(g.civ_follows_religion(other.id, faith));
            }
        }
        holds > 0 && holds * 3 >= others
    }

    /// Whether `faith` holds at least `fifths` fifths of the living majors
    /// other than its founder, ourselves among them. In 238 simulated tables
    /// of six without a Religion seat a faith came to three of the five in 19.
    fn faith_holds_fifths(g: &Game, founder: usize, faith: &str, fifths: usize) -> bool {
        let (mut others, mut holds) = (0, 0);
        for other in &g.players {
            if other.alive && other.is_major() && other.id != founder {
                others += 1;
                holds += usize::from(g.civ_follows_religion(other.id, faith));
            }
        }
        holds > 0 && holds * 5 >= others * fifths
    }

    /// Whether a match-point founder's visible spreaders and leaning cities
    /// clear the veto-margin threshold to justify breaking peace (and any Open
    /// Borders / Rock Band stages) on this seat.
    fn faith_war_v2_veto_endangered(
        &self,
        g: &Game,
        pid: usize,
        rival: usize,
        faith: &str,
        reading: MatchPoint,
        home_spreaders: &[u32],
    ) -> bool {
        if !home_spreaders.is_empty() && self.meets_the_converter_early(g, pid, rival) {
            return true;
        }
        if self.last_holdout_fights_at_once
            && !home_spreaders.is_empty()
            && Self::we_are_the_last_holdout(g, pid, rival)
        {
            return true;
        }
        let needed_to_flip = reading.cities / 2 + 1;
        let our_converted = g
            .player_city_ids(pid)
            .iter()
            .filter_map(|cid| g.cities.get(cid))
            .filter(|city| g.city_religion(city) == Some(faith))
            .count();
        // Culture seats actively running Rock Bands (Cold War known) lose
        // concert stages and Open Borders when declaring war; wait until our
        // majority is genuinely on the brink (within 2 cities or leaning >= majority).
        let culture_rock_band_phase = self.active_victory_target(g) == Some(VictoryTarget::Culture)
            && g.players[pid].civics.contains(&crate::name!("cold_war"));
        if culture_rock_band_phase {
            return our_converted + 2 >= needed_to_flip || reading.leaning >= needed_to_flip;
        }
        if reading.cities <= 5 {
            // Small empires (including early-mid 2P) can lose their majority
            // to a single Apostle wave in 1-2 turns even from 0 leaning.
            let spreader_threat: usize = home_spreaders
                .iter()
                .map(|uid| spreader_flip_threat(g.units[uid].kind.as_str()))
                .sum();
            return reading.leaning + spreader_threat >= needed_to_flip;
        }
        // Larger empires (6+ cities): wait until at least one city is actually
        // leaning/converted AND leaning + spreaders reaches the flip majority
        // (or our converted cities are within 2 of flipping).
        (reading.leaning > 0 && reading.leaning + home_spreaders.len() >= needed_to_flip)
            || our_converted + 2 >= needed_to_flip
    }

    /// Standalone version-2 opening: declares the defensive faith war on the
    /// most urgent founder (global match point first) whose spreaders and leaning
    /// cities actually threaten our veto margin (`cities / 2 + 1`), or
    /// denounces if the host bars a Surprise War. Returns `true` when a
    /// declaration or denouncement was made.
    pub(super) fn faith_war_at_match_point_2_opening(&mut self, g: &mut Game, pid: usize) -> bool {
        if !self.fights_the_converter()
            || !g.victory_conditions.religious
            || self.faith_war_before_the_flip_war.is_some()
        {
            return false;
        }
        let mut candidates = Vec::new();
        for player in &g.players {
            let rival = player.id;
            if rival == pid || g.is_at_war(pid, rival) || !g.has_met(pid, rival) {
                continue;
            }
            // Asked here for both readings below: the local one has no other door.
            if self.is_our_tables_faith(g, rival) {
                continue;
            }
            let Some(faith) = Self::faith_war_faith(g, rival) else {
                continue;
            };
            if g.players[pid].religion.as_deref() == Some(faith) || g.same_team(pid, rival) {
                continue;
            }
            if let Some((reading, _)) = self.faith_war_v2_reading(g, pid, rival) {
                let wave = self.conversion_wave(g, pid, rival, faith);
                if !wave.is_empty()
                    && self.faith_war_v2_veto_endangered(g, pid, rival, faith, reading, &wave)
                {
                    candidates.push((true, reading, wave, rival));
                }
            } else if let Some((reading, wave)) = self.local_conversion_wave(g, pid, rival, faith) {
                candidates.push((false, reading, wave, rival));
            }
        }
        candidates.sort_by_shared(|a, b| {
            b.0.cmp(&a.0)
                .then(b.1.leaning.cmp(&a.1.leaning))
                .then(b.2.len().cmp(&a.2.len()))
                .then(a.3.cmp(&b.3))
        });
        for (global, reading, wave, rival) in candidates {
            let spreaders = wave.len();
            let danger = if global && self.meets_the_converter_early(g, pid, rival) {
                "has begun to turn the table"
            } else if global {
                "stands at match point"
            } else {
                "threatens our home majority"
            };
            if !self.campaign_target_legal(g, pid, rival) {
                continue;
            }
            let Some(opening) = self.faith_war_opening(g, pid, rival) else {
                if !global {
                    continue;
                }
                let why = format!(
                    "faith-war-at-match-point-2: {}'s faith stands at {}% of {} majors with {} spreader(s) at our cities; denouncing to open Formal War",
                    g.players[rival].civ, reading.race, reading.majors, spreaders
                );
                if self.faith_war_denounce(g, pid, rival, &why) {
                    return true;
                }
                continue;
            };
            if !global && !self.can_intercept_wave(g, pid, &wave, &opening) {
                continue;
            }
            if g.apply(pid, &opening).is_err() {
                continue;
            }
            self.faith_war_before_the_flip_war = Some(FaithWar {
                rival,
                opened: g.turn,
                spreader_seen: g.turn,
            });
            let civ = g.players[rival].civ.clone();
            let ours = g.military_power(pid);
            let steady = self.steady_rival_power(g, rival);
            think!(self.journal(), Military, Strategy,
                "Opening defensive faith war on {civ}";
                "faith-war-at-match-point-2: its faith {danger} ({}% of {} majors), {} of our {} cities lean to it and {spreaders} spreader(s) stand at our cities; defensive, no siege: our soldiers hunt and condemn its spreaders; {ours:.0} power against their steady {steady:.0}",
                reading.race, reading.majors, reading.leaning, reading.cities);
            return true;
        }
        false
    }

    /// Whether `faith-war-at-match-point-2` keeps the active defensive faith
    /// war open with `rival` (while the threat persists and a spreader was
    /// recently seen near our cities).
    pub(crate) fn faith_war_v2_keeps(&self, g: &Game, pid: usize, rival: usize) -> bool {
        if !self.fights_the_converter() {
            return false;
        }
        let Some(war) = self
            .faith_war_before_the_flip_war
            .filter(|war| war.rival == rival)
        else {
            return false;
        };
        let Some((_, true_mp)) = self.faith_war_v2_reading(g, pid, rival) else {
            return false;
        };
        if !true_mp && Self::our_cities_falling(g, pid) {
            return false;
        }
        let since = g.turn.saturating_sub(war.spreader_seen);
        since < g.standard_duration(FAITH_WAR_CLEAR_TURNS).max(1)
    }

    /// Whether `owner`'s spreaders warrant active Pass-2 pursuit by nearby home
    /// soldiers under `faith-war-at-match-point-2`.
    pub(crate) fn faith_war_v2_pursues(&self, g: &Game, pid: usize, owner: usize) -> bool {
        if !self.fights_the_converter() {
            return false;
        }
        if self
            .faith_war_before_the_flip_war
            .is_some_and(|war| war.rival == owner)
        {
            return true;
        }
        if self.faith_war_v2_reading(g, pid, owner).is_some() {
            return true;
        }
        Self::faith_war_faith(g, owner)
            .is_some_and(|faith| Self::our_cities_on_the_faith(g, pid, faith) > 0)
    }

    /// Finds the position of the nearest visible spreader belonging to a
    /// match-point founder when our empire has fewer than
    /// [`V2_MIN_HOME_CONDEMNERS`] healthy land military units near home.
    fn match_point_condemner_need(&self, g: &Game, pid: usize) -> Option<Pos> {
        if !self.fights_the_converter() || !g.victory_conditions.religious {
            return None;
        }
        let homes: Vec<Pos> = g
            .player_city_ids(pid)
            .into_iter()
            .map(|cid| g.cities[&cid].pos)
            .collect();
        if homes.is_empty() {
            return None;
        }
        let mut nearest_spreader: Option<(i32, Pos)> = None;
        // One soldier for each city against a converter met early.
        let mut wanted = V2_MIN_HOME_CONDEMNERS;
        for player in &g.players {
            let rival = player.id;
            if rival == pid || !g.has_met(pid, rival) {
                continue;
            }
            let Some((reading, true_mp)) = self.faith_war_v2_reading(g, pid, rival) else {
                continue;
            };
            if !true_mp {
                continue;
            }
            let Some(faith) = Self::faith_war_faith(g, rival) else {
                continue;
            };
            let home_spreaders = self.conversion_wave(g, pid, rival, faith);
            if home_spreaders.is_empty()
                || !self.faith_war_v2_veto_endangered(
                    g,
                    pid,
                    rival,
                    faith,
                    reading,
                    &home_spreaders,
                )
            {
                continue;
            }
            if self.meets_the_converter_early(g, pid, rival) {
                wanted = wanted.max(homes.len());
            }
            for uid in home_spreaders {
                let pos = g.units[&uid].pos;
                let dist = homes
                    .iter()
                    .map(|home| g.wdist(*home, pos))
                    .min()
                    .unwrap_or(i32::MAX);
                if nearest_spreader
                    .as_ref()
                    .is_none_or(|(best_d, best_p)| (dist, pos) < (*best_d, *best_p))
                {
                    nearest_spreader = Some((dist, pos));
                }
            }
        }
        let (_, spreader_pos) = nearest_spreader?;
        let home_condemners = g
            .player_unit_ids(pid)
            .into_iter()
            .filter(|uid| {
                let unit = &g.units[uid];
                let spec = &g.rules.units[unit.kind];
                spec.class == "military"
                    && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
                    && unit.hp >= V2_HOME_CONDEMNER_MIN_HP
                    && !g.is_embarked(unit)
                    && homes
                        .iter()
                        .any(|home| g.wdist(*home, unit.pos) <= V2_HOME_CONDEMNER_RADIUS)
            })
            .count();
        (home_condemners < wanted).then_some(spreader_pos)
    }

    /// Pick the fastest cheap land military unit kind available in `cid` for
    /// emergency heretic condemnation (prefers 3+ MP units like Light Cavalry
    /// or Recon, cheapest cost first within each speed tier).
    fn best_condemner_unit_for_city(
        g: &Game,
        pid: usize,
        cid: u32,
        gold_only: bool,
    ) -> Option<(Name, f64)> {
        let mut best: Option<(bool, i32, f64, Name)> = None;
        for (kind, spec) in &g.rules.units {
            if spec.class != "military"
                || matches!(spec.domain.as_deref(), Some("sea" | "air"))
                || spec.religious_spread > 0.0
                || spec.cost <= 0.0
            {
                continue;
            }
            let item = Item::Unit { unit: *kind };
            if !g.can_produce(pid, cid, &item) {
                continue;
            }
            let cost = if gold_only {
                if g.purchase_is_blocked(cid, &item) {
                    continue;
                }
                let Some(price) = g.unit_purchase_cost(pid, cid, kind.as_str(), "gold") else {
                    continue;
                };
                if price > g.players[pid].gold + 1e-9 {
                    continue;
                }
                price
            } else {
                spec.cost
            };
            // Prefer fast condemners (moves >= 3: light cavalry / recon) first,
            // then cheapest cost so it arrives immediately.
            let slow = spec.moves < 3.0;
            let cost_key = cost.round() as i32;
            let candidate = (slow, cost_key, cost, *kind);
            if best.as_ref().is_none_or(|old| {
                (candidate.0, candidate.1, candidate.3.as_str()) < (old.0, old.1, old.3.as_str())
            }) {
                best = Some(candidate);
            }
        }
        best.map(|(_, _, cost, kind)| (kind, cost))
    }

    /// Emergency Gold purchase of a fast/cheap land military condemner when a
    /// match-point founder's spreaders are at our cities and we lack home
    /// condemners. Exact no-op while `faith-war-at-match-point-2` is off.
    pub(super) fn buy_emergency_heretic_condemner(&mut self, g: &mut Game, pid: usize) -> bool {
        let Some(spreader_pos) = self.match_point_condemner_need(g, pid) else {
            return false;
        };
        let mut cities: Vec<(i32, u32)> = g
            .player_city_ids(pid)
            .into_iter()
            .map(|cid| (g.wdist(g.cities[&cid].pos, spreader_pos), cid))
            .collect();
        cities.sort_unstable();
        for (_, cid) in cities {
            let Some((kind, price)) = Self::best_condemner_unit_for_city(g, pid, cid, true) else {
                continue;
            };
            if g.apply(
                pid,
                &Action::Buy {
                    city: cid,
                    unit: kind,
                    formation: 0,
                    currency: "gold".into(),
                },
            )
            .is_ok()
            {
                think!(self.journal(), Military, Decision,
                    "{} buys a {} to condemn match-point spreaders",
                    g.cities[&cid].name, crate::reasoning::plain(kind.as_str());
                    "faith-war-at-match-point-2: fewer than {} home land military units beside match-point spreaders; bought for {:.0} Gold",
                    V2_MIN_HOME_CONDEMNERS, price);
                return true;
            }
        }
        false
    }

    /// Emergency queue claim for a cheap fast land military condemner when a
    /// match-point founder's spreaders are at our cities, we lack home
    /// condemners, and no city is already training a land military unit.
    pub(super) fn claim_emergency_heretic_condemner(&mut self, g: &mut Game, pid: usize) -> bool {
        let Some(spreader_pos) = self.match_point_condemner_need(g, pid) else {
            return false;
        };
        let already_training = g.player_city_ids(pid).into_iter().any(|cid| {
            matches!(
                g.cities[&cid].queue.first(),
                Some(Item::Unit { unit })
                    if g.rules.units.get(unit.as_str()).is_some_and(|spec| {
                        spec.class == "military"
                            && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
                    })
            )
        });
        if already_training {
            return false;
        }
        let mut cities: Vec<(bool, i32, u32)> = g
            .player_city_ids(pid)
            .into_iter()
            .map(|cid| {
                let busy = !g.cities[&cid].queue.is_empty();
                (busy, g.wdist(g.cities[&cid].pos, spreader_pos), cid)
            })
            .collect();
        cities.sort_unstable();
        for (busy, _, cid) in cities {
            // Only use an idle queue — never displace Spaceports, Theater
            // Squares, Wonders, or ongoing builds; Gold purchase covers urgent
            // mid-build need.
            if busy {
                continue;
            }
            let Some((kind, _)) = Self::best_condemner_unit_for_city(g, pid, cid, false) else {
                continue;
            };
            let item = Item::Unit { unit: kind };
            if g.apply(pid, &Action::Produce { city: cid, item }).is_ok() {
                think!(self.journal(), Military, Decision,
                    "{} trains a {} to condemn match-point spreaders",
                    g.cities[&cid].name, crate::reasoning::plain(kind.as_str());
                    "faith-war-at-match-point-2: fewer than {} home land military units beside match-point spreaders",
                    V2_MIN_HOME_CONDEMNERS);
                return true;
            }
        }
        false
    }
}

#[cfg(test)]
mod tests;
