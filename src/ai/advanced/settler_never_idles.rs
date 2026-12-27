//! `settler-never-idles`: a Settler always has somewhere to go, and a hold
//! is a bounded, named exception rather than the default.
//!
//! Operator, 2026-08-27: *"our settlers often just sit around in the capital
//! or other cities. this is a huge mistake. investigate how this was allowed
//! to happen and fix the behavior so this can't happen."*
//!
//! ## How it was allowed to happen
//!
//! `advanced_settler_step` grew, one live anecdote at a time, more than a
//! dozen branches that leave a Settler exactly where it stands: a Loyalty
//! forecast that refuses a site, a fog guess (`beyond_loyalty_reach`) that
//! refuses every frontier site while any plot within nine tiles is
//! unexplored, a safe-step guard that refuses every neighbour, a guard that
//! has not arrived, a raider's reach it will not enter. Each hold was right
//! for the run that motivated it, and none was ever charged for the turns
//! it costs, because every one of the holds that matter is gated on a
//! host-only gene (`frontier-loyalty`, `live-formationless-settler-shadow`)
//! or on `loyalty-rate-alarm` (since removed), and the screen cannot price host-only genes
//! (`docs/AI_GAPS.md`, "the settler-idling lane cannot be screened at all").
//! Worst of all, when every preferred site is refused the code *held*
//! (`return false`) instead of asking a wider question — and every refused
//! site was retired for thirty standard turns, so the refusals compounded
//! into a permanent "no target".
//!
//! `settler_idle_census` (`src/ai/advanced/settler_idle_census.rs`) put
//! numbers on it, 6-player 60×38 Online, four maps each:
//!
//! | genome on a native board | settler-turns idle | idle on an own city tile | settlers idle ≥10 turns in a city | never moved |
//! |---|---|---|---|---|
//! | deployment (`enable_engine_repairs`) | 24.9% | 6.0% of all settler-turns | 4.0% | 11 of 151 |
//! | live seat (`enable_live_bridge`) | **87.0%** | **32.7%** of all settler-turns | **27.5%** | 76 of 389 |
//!
//! On the live seat's genome 62.5% of the idle turns were "no target" —
//! the search returned nothing and the code held; the five worst Settlers
//! stood in the city that built them for 149–185 turns and never moved.
//!
//! ## What the gene does
//!
//! 1. **Exhaustion never holds.** When the preferred search (every filter,
//!    the Loyalty verdict included) returns nothing, the Settler asks two
//!    wider questions before it stands still: the advanced ranking with the
//!    same retired-site, threat-deferral and peer-reservation guards, refusing
//!    only a *concrete* revolt inside [`STRANDED_SITE_MIN_HOLD_TURNS`] (twenty)
//!    (`settler_exhaustion_target`, tier 2). An explicit Science lane keeps the
//!    full growth-horizon Loyalty guard instead of accepting that compromise.
//!    Then any legal reachable site at all, nearest first (tier 3). Failing
//!    both it asks the explored frontier for a safe reveal step after its idle
//!    patience. It founds where it stands only if the engine allows, and
//!    otherwise says so in the journal — a Settler that holds is never silent.
//! 2. **A watchdog bounds every other hold.** A Settler that has stood on
//!    the same tile for [`SETTLER_IDLE_PATIENCE`] turns stops trusting the
//!    branch that held it and marches on one rule only: never end the turn
//!    on a tile a visible hostile can reach next turn (`civilian_safe_at`
//!    over the barbarian reach, plus the hex-distance reach of every visible
//!    at-war major unit). That is the rule `civilian-out-of-reach` already
//!    plays and the screen priced at +29/+20/+31 wins per 10,000 seats; a
//!    softer risk score, a guard that has not come, a forecast about fogged
//!    ground — none of those may hold a Settler past its patience.
//! 3. **The guard wait returns the turn.** Under the gene the live seat's
//!    "waits for its guard" no longer reports the turn as spent, so the
//!    watchdog can see it.
//!
//! Off, every touched path is byte-identical to before.

use super::civilian_safety::{BarbarianReach, REACH_SCAN_RADIUS};
use super::settler_fallback_takes_seen_ground::Ground;
use super::settling::SettlerDecisionCache;
use super::{
    AdvancedAi, SettlerWalkCosts, SiteForecast, VictoryTarget, EARLY_SETTLER_HOME_RADIUS,
    SETTLEMENT_GLOBAL_PREFILTER_LIMIT, SETTLER_STEP_RISK_LIMIT,
};
use crate::ai::BasicAi;
use crate::game::{Action, Game};
use crate::shared_sort::SharedSort;
use crate::think;
use crate::world::TileBits;
use crate::Pos;
use std::collections::HashSet;

/// Turns a Settler may stand on one tile before the watchdog marches it on
/// the exact-reach rule alone. Two: one turn is the ordinary weather of a
/// guard arriving or a raider passing; the census's idle-in-city streaks
/// run to 185.
pub(super) const SETTLER_IDLE_PATIENCE: u32 = 2;
/// A site the engine's own Loyalty calculation says would revolt inside
/// this many turns is doomed however stranded the Settler is; anything
/// slower is a city for a while, which beats a Settler for ever. Half the
/// forty-turn growth horizon the preferred verdict uses
/// (`SETTLE_TARGET_LOYALTY_RISK_TURNS`): a city that holds twenty turns has
/// grown and built before it is lost, and it is only ever chosen when no
/// site passes the preferred verdict at all.
pub(super) const STRANDED_SITE_MIN_HOLD_TURNS: f64 = 20.0;
/// How far a stranded Settler looks for any legal site before Shipbuilding.
const STRANDED_SITE_RADIUS: i32 = 14;
/// The bounded reveal radius used when no legal city target survives. Reusing
/// the exhaustion radius keeps the recovery cheap and ensures it can expose
/// the same nearby ground the next search will price.
const STRANDED_FRONTIER_RADIUS: i32 = STRANDED_SITE_RADIUS;
/// How many forecast refusals the exhaustion search pays before it stops
/// asking the forecast; each is a speculative founding on a cloned board.
const STRANDED_FORECAST_RETRIES: usize = 4;
/// Turns a Settler found stranded on a tile waits before the exhaustion
/// search is asked again from that tile. The board that stranded it changes
/// slowly — a razed rival city, a border that recedes — and the search is
/// the dearest thing a Settler does; a Settler that moves is asked at once.
pub(super) const STRANDED_RECHECK_TURNS: u32 = 5;

impl AdvancedAi {
    /// Advance this Settler's idle streak, once per turn, and return it.
    /// Zero the turn it appears and every turn it stands somewhere new.
    pub(super) fn note_settler_idle(&mut self, g: &Game, uid: u32) -> u32 {
        let pos = g.units[&uid].pos;
        let turn = g.turn;
        self.settler_idle_streak
            .retain(|other, _| g.units.contains_key(other));
        let entry = self
            .settler_idle_streak
            .entry(uid)
            .or_insert((pos, turn, 0));
        if entry.1 != turn {
            let streak = if entry.0 == pos { entry.2 + 1 } else { 0 };
            *entry = (pos, turn, streak);
        }
        entry.2
    }

    /// How long this Settler has stood on its tile, as last noted.
    pub(super) fn settler_idle_streak(&self, uid: u32) -> u32 {
        self.settler_idle_streak
            .get(&uid)
            .map_or(0, |(_, _, streak)| *streak)
    }

    /// Whether this Settler was found stranded on its current tile inside
    /// the last [`STRANDED_RECHECK_TURNS`] turns, so the exhaustion search
    /// need not be paid again yet.
    pub(super) fn settler_stranded_recently(&self, g: &Game, uid: u32) -> bool {
        self.settler_stranded_at
            .get(&uid)
            .is_some_and(|(pos, turn)| {
                g.units.get(&uid).is_some_and(|unit| unit.pos == *pos)
                    && g.turn < turn.saturating_add(STRANDED_RECHECK_TURNS)
            })
    }

    /// The arrival verdict for a site the exhaustion search chose: broad fog
    /// guesses had their say when the walk began, but a newly revealed major
    /// border with no visible city is concrete evidence the forecast cannot
    /// price. Otherwise use the same [`STRANDED_SITE_MIN_HOLD_TURNS`] floor
    /// the choice used.
    /// Without this a relaxed target was refused on arrival by the strict
    /// verdict, retired, chosen again by the next exhaustion search, walked
    /// to again — 1,062 idle turns of that loop in eight live-genome games.
    pub(super) fn relaxed_arrival_verdict(
        &self,
        g: &Game,
        pid: usize,
        site: Pos,
    ) -> Option<String> {
        if let Some(why) = self.exhaustion_site_unpriceable(g, pid, site) {
            return Some(why.to_string());
        }
        self.exhaustion_site_hold_verdict(g, pid, site, true)
    }

    /// An explicit Science lane cannot spend a Settler on a city that is
    /// already forecast to revolt. Other lanes retain the never-idles
    /// contract's bounded twenty-turn exception: a colony that holds for a
    /// while can still be better than a Settler standing still forever.
    fn science_targeted(&self, g: &Game) -> bool {
        self.active_victory_target(g) == Some(VictoryTarget::Science)
    }

    /// Apply the exhaustion lane's Loyalty floor, with the stricter Science
    /// contract. `settle_site_forecast_revolt` already limits the result to
    /// the ordinary forty-turn growth horizon, so Science refuses every
    /// forecasted revolt while other lanes only refuse the urgent half.
    fn exhaustion_site_revolt_with(
        &self,
        g: &Game,
        pid: usize,
        site: Pos,
        forecast: &SiteForecast,
    ) -> Option<(f64, f64)> {
        Self::site_forecast_revolt(g, pid, site, forecast)
            .filter(|(_, turns)| self.science_targeted(g) || *turns < STRANDED_SITE_MIN_HOLD_TURNS)
            // `pressed-site-sends-the-governor`: less a revolt the Governor we
            // can send would stop. Unchanged with the gene off.
            .filter(|(rate, _)| !self.base.pressed_site_held_by_a_governor(g, pid, *rate))
    }

    /// The countdown case belongs to every fallback (including nearest-legal),
    /// or a plot refused by the ordinary search can still be founded here.
    /// Only price the reachable shortlist, never every site in the legal scan.
    fn exhaustion_site_hold_verdict(
        &self,
        g: &Game,
        pid: usize,
        site: Pos,
        price_present: bool,
    ) -> Option<String> {
        self.exhaustion_site_hold_verdict_with(g, pid, site, price_present, &SiteForecast::new())
    }

    fn exhaustion_site_hold_verdict_with(
        &self,
        g: &Game,
        pid: usize,
        site: Pos,
        price_present: bool,
        forecast: &SiteForecast,
    ) -> Option<String> {
        if price_present {
            if let Some((rate, turns)) = self.exhaustion_site_revolt_with(g, pid, site, forecast) {
                return Some(format!(
                    "the city would lose {:.1} Loyalty a turn and revolt in about {:.0} turns",
                    -rate,
                    turns.ceil()
                ));
            }
        }
        self.native_settlement_risk_verdict(g, pid, site)
    }

    /// Why the exhaustion search may not take `site` under `frontier-loyalty`.
    /// A met major's border with no visible city is host evidence of pressure
    /// the mirrored forecast cannot price. Keep this narrow host-only floor
    /// even when the broader, screen-negative `exhaustion-loyalty-guard` is off.
    /// Native boards have no `unseen_major_borders`, so their search is unchanged.
    ///
    /// `hidden-border-yields-to-our-pressure`: a site our own cities already
    /// press yields here too, as it does in `settle_site_frontier_loyalty_verdict`
    /// (live Immortal civvis-20261030T171157Z logged sixteen refusals on this
    /// path and none on the verdict's). See `advanced/hidden_border_reach.rs`.
    pub(super) fn exhaustion_site_unpriceable(
        &self,
        g: &Game,
        pid: usize,
        site: Pos,
    ) -> Option<&'static str> {
        (self.frontier_loyalty
            && Self::beside_unresolved_major_border(g, site)
            && !self.hidden_border_yields(g, pid, site))
        .then_some("a rival border within five tiles may hide the city that would press it")
    }

    /// Whether `site` sits inside a rival major's Loyalty sphere: a visible
    /// rival-major city stands within the nine-tile pressure radius and no
    /// own city stands as near. A city founded there loses about twenty
    /// Loyalty a turn from turn one — run `civvis-20260829T050508Z` t56–t69
    /// forecast −22 on each of the five plots nearest a stranded Settler
    /// that had wandered between two Spanish cities, spent the forecast
    /// retries on them, and held fourteen turns while sites eight tiles
    /// nearer home would have passed. The forecast is the judge; this is the
    /// cheap sieve that keeps its retries for plots that can pass.
    pub(super) fn inside_rival_sphere(g: &Game, pid: usize, site: Pos) -> bool {
        let mut nearest_rival: Option<i32> = None;
        let mut nearest_own: Option<i32> = None;
        for city in g.cities.values() {
            let distance = g.wdist(city.pos, site);
            if city.owner == pid {
                nearest_own = Some(nearest_own.map_or(distance, |d| d.min(distance)));
            } else if g.players[city.owner].is_major() {
                nearest_rival = Some(nearest_rival.map_or(distance, |d| d.min(distance)));
            }
        }
        match (nearest_rival, nearest_own) {
            (Some(rival), Some(own)) => rival <= 9 && rival <= own,
            (Some(rival), None) => rival <= 9,
            _ => false,
        }
    }

    fn exhaustion_site_unpriceable_cached(
        &self,
        g: &Game,
        pid: usize,
        cache: &mut SettlerDecisionCache,
        site: Pos,
    ) -> Option<&'static str> {
        (self.frontier_loyalty
            && cache.beside_unresolved_major_border(g, site)
            && !self.hidden_border_yields(g, pid, site))
        .then_some("a rival border within five tiles may hide the city that would press it")
    }

    fn exhaustion_site_hold_verdict_cached(
        &self,
        g: &Game,
        pid: usize,
        cache: &mut SettlerDecisionCache,
        site: Pos,
        price_present: bool,
    ) -> Option<String> {
        let detail = self.journal().wants(crate::reasoning::Level::Detail);
        if price_present {
            let science_targeted = self.science_targeted(g);
            if !detail {
                let spare_gov = cache.has_spare_governor(&self.base, g, pid);
                let revolt =
                    if let Some(&cached) = cache.site_forecasts.get(&site) {
                        cached.is_some_and(|(rate, turns)| {
                            (science_targeted || turns < STRANDED_SITE_MIN_HOLD_TURNS)
                                && !(spare_gov && rate < 0.0 && rate + 8.0 >= 2.0)
                        })
                    } else {
                        let bounds = {
                            let ctx = cache.loyalty_ctx_for(g, pid);
                            g.speculative_settlement_loyalty_bounds(pid, site, ctx)
                        };
                        match bounds {
                            crate::game::SpeculativeLoyaltyBounds::LockedZero => {
                                cache.site_forecasts.insert(site, None);
                                false
                            }
                            crate::game::SpeculativeLoyaltyBounds::Range { base }
                                if base >= if science_targeted { 7.6 } else { 5.1 } =>
                            {
                                if base >= 7.6 {
                                    cache.site_forecasts.insert(site, None);
                                }
                                false
                            }
                            crate::game::SpeculativeLoyaltyBounds::Range { base }
                                if base
                                    <= if spare_gov {
                                        -12.1
                                    } else if science_targeted {
                                        -8.6
                                    } else {
                                        -11.1
                                    } =>
                            {
                                true
                            }
                            _ => cache.site_forecast_revolt(g, pid, site).is_some_and(
                                |(rate, turns)| {
                                    (science_targeted || turns < STRANDED_SITE_MIN_HOLD_TURNS)
                                        && !(spare_gov && rate < 0.0 && rate + 8.0 >= 2.0)
                                },
                            ),
                        }
                    };
                if revolt {
                    return Some(String::new());
                }
            } else if let Some((rate, turns)) = cache
                .site_forecast_revolt(g, pid, site)
                .filter(|(_, turns)| science_targeted || *turns < STRANDED_SITE_MIN_HOLD_TURNS)
                .filter(|(rate, _)| !self.base.pressed_site_held_by_a_governor(g, pid, *rate))
            {
                return Some(format!(
                    "the city would lose {:.1} Loyalty a turn and revolt in about {:.0} turns",
                    -rate,
                    turns.ceil()
                ));
            }
        }
        self.native_settlement_risk_verdict(g, pid, site)
    }

    fn set_aside_unpriceable_sites_cached(
        &self,
        g: &Game,
        pid: usize,
        cache: &mut SettlerDecisionCache,
        candidates: &mut Vec<(Pos, f64)>,
    ) {
        let before = candidates.len();
        candidates.retain(|(pos, _)| {
            self.exhaustion_site_unpriceable_cached(g, pid, cache, *pos)
                .is_none()
        });
        let unpriceable = before - candidates.len();
        if unpriceable > 0 {
            think!(self.journal(), Expansion, Detail,
                   "Stranded Settler sets aside {unpriceable} unpriceable site(s)";
                   "each lies within five tiles of a rival border whose city may be hidden; \
                    the forecast cannot price that Loyalty pressure, and the exhaustion \
                    search will not guess at a city it would hand to that rival");
        }
        if !self.science_targeted(g) {
            return;
        }
        let before = candidates.len();
        candidates.retain(|(pos, _)| !cache.inside_rival_sphere(g, pid, *pos));
        let in_sphere = before - candidates.len();
        if in_sphere > 0 {
            think!(self.journal(), Expansion, Detail,
                   "Stranded Settler sets aside {in_sphere} site(s) inside a rival's sphere";
                   "each stands nearer a visible rival major's city than any of ours, within \
                    its nine-tile Loyalty reach; the forecast's retries are kept for plots \
                    that can pass");
        }
    }

    /// The wider questions asked when the preferred search returns nothing.
    ///
    /// Tier 2: the advanced ranking over a stranded radius, with this
    /// Settler's retired sites, hysteresis avoidance, the empire's threat
    /// deferrals and the fog guesses set aside; a candidate is refused only
    /// when the engine's own Loyalty calculation of a city founded there
    /// revolts inside [`STRANDED_SITE_MIN_HOLD_TURNS`]. An explicit Science
    /// lane refuses every forecasted revolt in the normal growth horizon.
    /// Tier 3: any legal reachable site, nearest first, with the same
    /// per-Settler exclusions.
    /// `None` when the map holds nothing this Settler can reach.
    pub(super) fn settler_exhaustion_target(&self, g: &Game, pid: usize, uid: u32) -> Option<Pos> {
        self.settler_exhaustion_target_sharing(
            g,
            pid,
            uid,
            &mut SettlerWalkCosts::new(),
            &mut SettlerDecisionCache::default(),
        )
    }

    /// [`Self::settler_exhaustion_target`] for a Settler step that already
    /// flooded its walk and populated its decision cache on this board.
    pub(super) fn settler_exhaustion_target_sharing(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        walk_costs: &mut SettlerWalkCosts,
        cache: &mut SettlerDecisionCache,
    ) -> Option<Pos> {
        let from = g.units[&uid].pos;
        // The normal target picker receives this exception explicitly, but
        // the exhaustion fallback is also reached after a target was dropped
        // for an unsafe route step. Keep the same cooldown here or the
        // never-idles lane immediately resurrects the very site hysteresis
        // retired (the live t103-t111 `(13,31)` loop). Expiry is checked here
        // as well so direct watchdog/test callers do not inherit stale state.
        let avoided = self
            .settler_avoid
            .get(&uid)
            .and_then(|(position, until)| (*until > g.turn).then_some(*position));
        let radius = if g.players[pid].techs.contains(&crate::name!("shipbuilding")) {
            g.map.width + g.map.height
        } else {
            STRANDED_SITE_RADIUS
        };
        let mut ranked: Vec<(Pos, f64)> = self
            .settle_sites_scanned_in(
                g,
                pid,
                from,
                radius,
                Some(SETTLEMENT_GLOBAL_PREFILTER_LIMIT),
                cache,
            )
            .iter()
            .copied()
            .filter(|(pos, value)| {
                !g.blocked_city_sites.contains(pos)
                    && self.early_settler_site_allowed(g, pid, uid, *pos)
                    && !self.settler_site_is_dead(uid, *pos)
                    && Some(*pos) != avoided
                    && (!self.settler_routing_recovery_on()
                        || !self.settler_threat_deferrals.contains_key(pos))
                    && !self.settler_target_reserved_by_other(g, pid, uid, *pos)
                    // `settler-keeps-its-named-site`: not beside a sibling's site.
                    && !self.named_site_spaced_out(g, pid, uid, *pos)
                    // Exhaustion asks wider, not worse.
                    && self.settler_target_clears_floor(g, from, *pos, *value)
            })
            .collect();
        // Exhausting the preferred filters does not make travel free. Keep
        // the same turn price as the normal target search, including the
        // growing cost of leaving an older Settler without a city.
        let turn_price = self.settle_sooner_walk_price(g, uid);
        if let Some((_, moves)) = turn_price {
            let costs = Self::settler_walk_costs_cached(g, uid, radius, walk_costs);
            for (position, value) in &mut ranked {
                let movement_cost = costs
                    .get(g, *position)
                    .unwrap_or_else(|| g.wdist(from, *position) as f64 * moves.max(1.0) / 2.0);
                *value -= Self::settle_sooner_walk_cost(turn_price, movement_cost);
            }
            ranked.sort_by_shared(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        }
        self.set_aside_unpriceable_sites_cached(g, pid, cache, &mut ranked);
        // Unseen plots wait until no seen site passes either tier. Without
        // the native policy or opt-in, the order is the historical one. See
        // `advanced/settler_fallback_takes_seen_ground.rs`.
        let mut fog = self.exhaustion_fog_set_aside(g, pid, &mut ranked);
        if let Some((site, value)) =
            self.exhaustion_ranked_site_with_cache(g, pid, uid, &mut ranked, cache)
        {
            self.journal_fog_passed_over(g, pid, uid, site, Some(value), &fog);
            return Some(site);
        }
        if self.exhaustion_prefers_seen_ground(g, pid) {
            if let Some(site) = self.exhaustion_legal_site_with_cache(
                g,
                pid,
                uid,
                radius,
                avoided,
                Ground::Seen,
                cache,
            ) {
                self.journal_fog_passed_over(g, pid, uid, site, None, &fog);
                return Some(site);
            }
            if let Some((site, _)) =
                self.exhaustion_ranked_site_with_cache(g, pid, uid, &mut fog, cache)
            {
                return Some(site);
            }
        }
        let ground = if self.exhaustion_prefers_seen_ground(g, pid) {
            Ground::NotSea
        } else {
            Ground::Any
        };
        self.exhaustion_legal_site_with_cache(g, pid, uid, radius, avoided, ground, cache)
    }

    /// Tier 2 of [`Self::settler_exhaustion_target`]: the first reachable
    /// ranked site whose Loyalty forecast holds, paying at most
    /// [`STRANDED_FORECAST_RETRIES`] refusals. A refused site leaves `ranked`.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(super) fn exhaustion_ranked_site(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        ranked: &mut Vec<(Pos, f64)>,
    ) -> Option<(Pos, f64)> {
        self.exhaustion_ranked_site_with_cache(
            g,
            pid,
            uid,
            ranked,
            &mut SettlerDecisionCache::default(),
        )
    }

    fn exhaustion_ranked_site_with_cache(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        ranked: &mut Vec<(Pos, f64)>,
        cache: &mut SettlerDecisionCache,
    ) -> Option<(Pos, f64)> {
        for _ in 0..=STRANDED_FORECAST_RETRIES {
            let Some((site, value)) = cache.first_reachable_settle_site(g, uid, ranked) else {
                break;
            };
            match self.exhaustion_site_hold_verdict_cached(g, pid, cache, site, true) {
                Some(why) => {
                    think!(self.journal(), Expansion, Detail,
                           "Settler skips a doomed site at {site:?}";
                           "stranded, it would still take a site the forecast set aside, but {why}";
                           site);
                    ranked.retain(|(pos, _)| *pos != site);
                }
                _ => {
                    think!(self.journal(), Expansion, Detail,
                           "Settler takes a site the preferred search refused";
                           "nothing passed every filter, so {site:?} (worth {value:.1}) is taken \
                            rather than standing still"; site);
                    return Some((site, value));
                }
            }
        }
        None
    }

    /// Tier 3 of [`Self::settler_exhaustion_target`]: any legal reachable
    /// site. `seen_only` leaves out every plot the board marks unknown.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(super) fn exhaustion_legal_site(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        radius: i32,
        avoided: Option<Pos>,
        seen_only: bool,
    ) -> Option<Pos> {
        self.exhaustion_legal_site_with_cache(
            g,
            pid,
            uid,
            radius,
            avoided,
            if seen_only { Ground::Seen } else { Ground::Any },
            &mut SettlerDecisionCache::default(),
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn exhaustion_legal_site_with_cache(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        radius: i32,
        avoided: Option<Pos>,
        ground: Ground,
        cache: &mut SettlerDecisionCache,
    ) -> Option<Pos> {
        let from = g.units[&uid].pos;
        // Tier 3 normally asks for the nearest legal site.  The live bridge
        // has one additional failure mode: the nearest legal fallback can be
        // a visibly exposed, low-value plot even while a safer and more
        // defensible site is available.  That is exactly how a stranded
        // Settler was sent into the Gaul lane on t110 of the managed run.
        // Reuse the normal site value and route-risk model for the live-only
        // fallback, while keeping the historical nearest-site behavior for
        // native/evaluator controllers.
        let live_fallback_safety = self.live_settler_capture_lessons && self.settlement_safety;
        let science_targeted = self.science_targeted(g);
        let live_fallback_loyalty =
            science_targeted || (live_fallback_safety && self.frontier_loyalty);
        let detail_logging = self.journal().wants(crate::reasoning::Level::Detail);
        // Deferring `settle_site_loyalty_verdict` out of the full-map filter
        // pass into the sorted reachable loop avoids running hundreds of
        // speculative city foundings on unreachable or low-ranked sites while
        // returning the exact same reachable site. Keep eager filtering only
        // when Detail journaling is recording `set_aside_unpriceable_sites`
        // counts so journal detail messages stay byte-for-byte identical too.
        let defer_loyalty = live_fallback_loyalty && !detail_logging;
        let visible = live_fallback_safety.then(|| cache.visible_for(self, g, pid));
        let route_reachable = cache.route_reachable_for(g, uid);
        let prefilter_reachable = !detail_logging && route_reachable.is_some();
        // Precompute the city-founding exclusion ring once as a tile bitset so
        // full-map scans avoid an O(cities) `wdist_capped` loop per plot.
        // Reuse the standard radius-3 founding exclusion from the shared scan
        // cache whenever `min_city_dist` matches it.
        let min_dist = self.base.w.min_city_dist;
        let exclude_radius = if min_dist.is_finite() {
            min_dist.ceil() as i32 - 1
        } else {
            -1
        };
        let owned_city_exclusion = if exclude_radius == 3 && cache.shared.exclusions.is_some() {
            None
        } else {
            (exclude_radius >= 0 && !g.cities.is_empty()).then(|| {
                let mut bits = TileBits::with_capacity(g.map.tiles.len());
                let spacing = g.founding_spacing(min_dist);
                for city in g.cities.values() {
                    g.for_each_excluded_site(&spacing, city.pos, |index| {
                        bits.insert(index);
                    });
                }
                bits
            })
        };
        let city_exclusion: Option<&TileBits> = if exclude_radius == 3 {
            cache
                .shared
                .exclusions
                .as_ref()
                .map(|(cities, _)| cities)
                .or(owned_city_exclusion.as_ref())
        } else {
            owned_city_exclusion.as_ref()
        };
        let tiles = g.map.tiles.values().as_slice();
        let candidates: Vec<Pos> = g
            .wdisk(from, radius)
            .into_iter()
            .filter(|pos| {
                let valid = if let Some(index) = g.map.tiles.index_of(*pos) {
                    if prefilter_reachable
                        && *pos != from
                        && route_reachable
                            .as_ref()
                            .is_some_and(|bits| !bits.contains(index))
                    {
                        return false;
                    }
                    if city_exclusion.is_some_and(|bits| bits.contains(index)) {
                        false
                    } else {
                        let tile = &tiles[index];
                        !g.rules.is_water(tile)
                            && g.rules.is_passable(tile)
                            && !g.tile_is_natural_wonder(tile)
                            && tile.owner_city.is_none_or(|cid| {
                                g.cities.get(&cid).is_some_and(|city| city.owner == pid)
                            })
                    }
                } else if prefilter_reachable && *pos != from {
                    return false;
                } else {
                    self.base.valid_settle_site(g, pid, *pos)
                };
                valid
                    && !g.blocked_city_sites.contains(pos)
                    && self.early_settler_site_allowed(g, pid, uid, *pos)
                    && !self.settler_site_is_dead(uid, *pos)
                    && Some(*pos) != avoided
                    && (!self.settler_routing_recovery_on()
                        || !self.settler_threat_deferrals.contains_key(pos))
                    && !self.settler_target_reserved_by_other(g, pid, uid, *pos)
                    // `settler-keeps-its-named-site`: not beside a sibling's site.
                    && !self.named_site_spaced_out(g, pid, uid, *pos)
                    && ground.accepts(g, *pos)
            })
            .collect();
        if candidates.is_empty() {
            return None;
        }
        const PREFERRED_FALLBACK_ROUTE_STEPS: usize = 24;
        const HARD_MARATHON_ROUTE_STEPS: usize = 32;
        let mut legal: Vec<(Pos, f64)> = if !live_fallback_safety {
            let route_steps: Option<Vec<(Pos, Option<usize>)>> =
                self.settler_refuses_marathon_detours.then(|| {
                    let (paths, _) = cache.paths_and_scores_for(g, uid);
                    candidates
                        .iter()
                        .map(|&pos| (pos, paths.get(&pos).map(|p| p.len())))
                        .collect()
                });
            if let Some(step_list) = route_steps {
                let mut rows: Vec<(Pos, usize)> = step_list
                    .into_iter()
                    .filter_map(|(pos, steps)| {
                        if live_fallback_loyalty
                            && !defer_loyalty
                            && self.settle_site_loyalty_verdict(g, pid, pos).is_some()
                        {
                            return None;
                        }
                        let len = steps.unwrap_or_else(|| g.wdist(from, pos) as usize);
                        (len <= HARD_MARATHON_ROUTE_STEPS).then_some((pos, len))
                    })
                    .collect();
                if rows
                    .iter()
                    .any(|(_, len)| *len <= PREFERRED_FALLBACK_ROUTE_STEPS)
                {
                    rows.retain(|(_, len)| *len <= PREFERRED_FALLBACK_ROUTE_STEPS);
                }
                rows.into_iter()
                    .map(|(pos, len)| (pos, -(len as f64)))
                    .collect()
            } else {
                candidates
                    .into_iter()
                    .filter_map(|pos| {
                        if live_fallback_loyalty
                            && !defer_loyalty
                            && self.settle_site_loyalty_verdict(g, pid, pos).is_some()
                        {
                            return None;
                        }
                        Some((pos, -(g.wdist(from, pos) as f64)))
                    })
                    .collect()
            }
        } else {
            let visible = visible
                .as_ref()
                .expect("the live fallback owns a visibility frame");
            let threats = self.site_threats(g, pid, visible);
            let score_visible = self.settlement_scan_scorer(g, pid, visible);
            let distance_penalty = if radius > 12 { 0.78 } else { 1.25 };
            // Collect candidates that pass cheap risk/border sieves first so
            // `cache` can be borrowed freely for cached border/sphere checks.
            let mut risk_passed: Vec<Pos> = Vec::with_capacity(candidates.len());
            for pos in candidates {
                let tile_risk = self.settlement_tile_risk_with_threats(
                    g,
                    pid,
                    Some(uid),
                    pos,
                    visible,
                    &threats,
                    true,
                );
                if tile_risk <= SETTLER_STEP_RISK_LIMIT {
                    risk_passed.push(pos);
                }
            }
            if defer_loyalty {
                risk_passed.retain(|&pos| {
                    self.exhaustion_site_unpriceable_cached(g, pid, cache, pos)
                        .is_none()
                        && !(science_targeted && cache.inside_rival_sphere(g, pid, pos))
                });
            } else if live_fallback_loyalty {
                risk_passed.retain(|&pos| {
                    !self.settle_site_loyalty_verdict_is_some_cached(g, pid, pos, cache)
                });
            }
            let (paths, scores) = cache.paths_and_scores_for(g, uid);
            if self.settler_refuses_marathon_detours {
                risk_passed.retain(|pos| {
                    paths
                        .get(pos)
                        .is_none_or(|path| path.len() <= HARD_MARATHON_ROUTE_STEPS)
                });
                if risk_passed.iter().any(|pos| {
                    paths
                        .get(pos)
                        .is_some_and(|path| path.len() <= PREFERRED_FALLBACK_ROUTE_STEPS)
                }) {
                    risk_passed.retain(|pos| {
                        paths
                            .get(pos)
                            .is_none_or(|path| path.len() <= PREFERRED_FALLBACK_ROUTE_STEPS)
                    });
                }
            }
            risk_passed
                .into_iter()
                .map(|pos| {
                    let site_value = if let Some(&cached) = scores.get(&pos) {
                        cached
                    } else {
                        let value = score_visible(pos);
                        scores.insert(pos, value);
                        value
                    };
                    let route_penalty = paths
                        .get(&pos)
                        .map(|path| {
                            let (movement_cost, route_risk) = self
                                .settlement_route_risk_with_threats(
                                    g, pid, uid, path, visible, &threats,
                                );
                            movement_cost * 0.8 + route_risk
                        })
                        .unwrap_or(0.0);
                    (
                        pos,
                        site_value - distance_penalty * g.wdist(from, pos) as f64 - route_penalty,
                    )
                })
                .collect()
        };
        legal.sort_by_shared(|a, b| b.1.partial_cmp(&a.1).unwrap().then(a.0.cmp(&b.0)));
        if !(defer_loyalty && live_fallback_safety) {
            self.set_aside_unpriceable_sites_cached(g, pid, cache, &mut legal);
        }
        // The prior present-age forecast remains optional. Price the imminent
        // age on the nearest reachable shortlist even without that option.
        let price_present = science_targeted;
        let mut remaining = legal.as_slice();
        let mut retries = 0usize;
        while retries <= STRANDED_FORECAST_RETRIES {
            let (site, _) = if prefilter_reachable {
                *remaining.first()?
            } else {
                cache.first_reachable_settle_site(g, uid, remaining)?
            };
            let idx = if prefilter_reachable {
                0
            } else {
                remaining
                    .iter()
                    .position(|(pos, _)| *pos == site)
                    .expect("reachable site must belong to remaining slice")
            };
            remaining = &remaining[idx + 1..];
            if defer_loyalty && self.settle_site_loyalty_verdict_is_some_cached(g, pid, site, cache)
            {
                continue;
            }
            if let Some(why) =
                self.exhaustion_site_hold_verdict_cached(g, pid, cache, site, price_present)
            {
                think!(self.journal(), Expansion, Detail,
                       "Settler skips a doomed nearest site at {site:?}";
                       "no ranked site is reachable and the nearest legal one would be taken, but {why}";
                       site);
                retries += 1;
                continue;
            }
            if live_fallback_safety {
                think!(self.journal(), Expansion, Detail,
                       "Settler takes the safest reachable legal site";
                       "no ranked site is reachable; {site:?} is {} tiles away",
                       g.wdist(from, site); site);
            } else {
                think!(self.journal(), Expansion, Detail,
                       "Settler takes the nearest legal site at {site:?}";
                       "no ranked site is reachable; a city {} tiles away beats a \
                        Settler standing still", g.wdist(from, site); site);
            }
            return Some(site);
        }
        None
    }

    /// Nothing is reachable: found here if the engine allows and the city
    /// would hold, else say so. Never silent.
    pub(super) fn settler_stranded(&mut self, g: &mut Game, pid: usize, uid: u32) -> bool {
        let here = g.units[&uid].pos;
        if let Some(home) = self.early_settler_homeward_target(g, uid) {
            return self.return_early_settler_home(g, pid, uid, home);
        }
        let science_targeted = self.science_targeted(g);
        self.settler_targets.remove(&uid);
        self.settler_stalls.remove(&uid);
        self.settler_closest.remove(&uid);
        if self.early_settler_site_allowed(g, pid, uid, here)
            && g.can_found_city(uid)
            // `founding-waits-out-the-raiders`: never beside a barbarian
            // fleet. `false` with the gene off.
            && !self.raiders_refuse_the_fallback_founding(g, pid, uid, here)
            && self.exhaustion_site_unpriceable(g, pid, here).is_none()
            && !(science_targeted
                && Self::inside_rival_sphere(g, pid, here))
            && self
                .exhaustion_site_hold_verdict(g, pid, here, true)
                .is_none()
        {
            let worth = self.settle_value(g, pid, here);
            let founded = g.apply(pid, &Action::FoundCity { unit: uid }).is_ok();
            if founded {
                think!(self.journal(), Expansion, Decision,
                       "Founding where the stranded settler stands at {here:?}";
                       "no other legal site is reachable; the site is worth {worth:.1}"; here);
                return true;
            }
        }
        // `stranded-settler-leaves-the-corridor`: the early home corridor
        // (`EARLY_SETTLER_HOME_RADIUS` tiles from the one-city capital) binds
        // for the Settler's whole life. When every legal site inside it is
        // taken, wet or impassable, the exhausted search finds nothing and the
        // Settler holds the pipeline: live King civvis-20261005T203103Z
        // (game 160) stood its second Settler six tiles from Bogotá from turn
        // 29 to 66, twelve turns of them walking back into the corridor, and
        // the empire held two cities at turn 60. A stranded Settler is the
        // exhausted state, so the corridor drops here and the next turn's
        // search runs as any Settler's. The release is remembered: a Settler
        // released while it stands in the one-city capital would otherwise be
        // anchored again by `remember_early_settler_home` on the next turn
        // (live Immortal civvis-t1*-20261212T171044Z, turns 25 to 55).
        if self.stranded_settler_leaves_the_corridor
            && self.early_settler_homes.remove(&uid).is_some()
        {
            self.early_settler_released.insert(uid);
            think!(self.journal(), Expansion, Decision, "Settler leaves its early corridor at {here:?}";
                   "no legal site is reachable within {EARLY_SETTLER_HOME_RADIUS} tiles of its \
                    capital and none here; it searches as any Settler from next turn"; here);
            self.settler_stranded_at.insert(uid, (here, g.turn));
            return false;
        }
        think!(self.journal(), Expansion, Detail, "Settler is stranded at {here:?}";
               "no legal site is reachable and a city cannot be founded here; it holds until \
                the board changes"; here);
        self.settler_stranded_at.insert(uid, (here, g.turn));
        false
    }

    /// Reveal nearby dry frontier when no city target survived the exhausted
    /// search. `settler_stranded` is intentionally allowed to hold when the
    /// board has no legal city site, but that used to make the outer watchdog
    /// unreachable: it removes the target before returning, and the watchdog
    /// treated a missing target as a reason not to run. On the live bridge a
    /// fogged Loyalty horizon can therefore park several Settlers forever even
    /// though one safe movement would expose the next site.
    ///
    /// This is deliberately narrower than ordinary exploration. It is only
    /// reached by `settler-never-idles` after its patience expires, asks only
    /// for unexplored, land-traversable plots inside the exhaustion radius,
    /// respects each Settler's retired-site and blocked-plot memory, and uses
    /// the watchdog's exact visible-threat test before applying one step.
    /// Fully explored boards and boards where every frontier tile is retired
    /// remain a named stranded hold, preserving the existing safety behavior.
    pub(super) fn settler_frontier_step(&self, g: &mut Game, pid: usize, uid: u32) -> bool {
        let Some(unit) = g.units.get(&uid) else {
            return false;
        };
        if unit.moves_left <= 0.0 {
            return false;
        }
        let current = unit.pos;
        let goals: HashSet<Pos> = {
            let _memo = g.query_memo();
            g.wdisk(current, STRANDED_FRONTIER_RADIUS)
                .into_iter()
                .filter(|pos| {
                    !g.players[pid].explored.contains(pos)
                        && !g.blocked_city_sites.contains(pos)
                        && !self.settler_site_is_dead(uid, *pos)
                        && g.map.get(*pos).is_some_and(|tile| !g.rules.is_water(tile))
                        && g.unit_can_traverse(uid, *pos)
                })
                .collect()
        };
        // Fog behind the sea shows no site: look behind the land first.
        let goals = if self.exhaustion_prefers_seen_ground(g, pid) {
            let (sea, land): (HashSet<Pos>, HashSet<Pos>) =
                goals.into_iter().partition(|pos| Self::fog_is_sea(g, *pos));
            if land.is_empty() {
                sea
            } else {
                land
            }
        } else {
            goals
        };
        let Some(next) = g
            .route_step_to_any(uid, &goals)
            .filter(|next| g.can_move(uid, *next))
        else {
            return false;
        };
        let reach = self.barbarian_reach(g, pid, current, REACH_SCAN_RADIUS);
        if !self.watchdog_tile_is_safe(g, pid, uid, next, &reach) {
            if let Some((end, guard)) = self.stranded_inland_walk(g, pid, uid, &goals, &reach) {
                // Both walks were priced on the same board. Different
                // stacking layers can share the whole path.
                if self.base.path_walk_to(g, pid, uid, end) {
                    if let Some(guard) = guard {
                        self.base.path_walk_to(g, pid, guard, end);
                    }
                    think!(self.journal(), Expansion, Detail, "Stranded Settler steps inland";
                           "the frontier step at {next:?} is unsafe. The whole walk to {end:?} fits this turn"; end);
                    return true;
                }
            }
            think!(self.journal(), Expansion, Detail,
                   "Settler holds before exploring the frontier";
                   "the nearest unexplored land is unsafe to enter this turn; it keeps its \
                    current tile until the visible threat changes"; current);
            return false;
        }
        if !self.base.path_move(g, pid, uid, next) {
            return false;
        }
        think!(self.journal(), Expansion, Detail, "Settler explores the frontier";
               "no legal city site was reachable, so it steps toward unseen land at {next:?} \
                and will re-price sites after the next board reveal"; next);
        true
    }

    // A Settler can already be inside a Galley's reach with its first
    // frontier step on the water. A one-step retreat along the shore may
    // leave it just as exposed. Ask for a legal walk ending inland this
    // turn. A coastal intermediate tile is never the destination.
    fn stranded_inland_walk(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        goals: &HashSet<Pos>,
        reach: &BarbarianReach,
    ) -> Option<(Pos, Option<u32>)> {
        let unit = &g.units[&uid];
        let here = unit.pos;
        if g.host_observed.is_empty()
            || !self.settler_routing_recovery_on()
            || unit.kind != "settler"
            || unit.linked_to.is_some()
            || self.settler_targets.contains_key(&uid)
            || g.at_war_with_a_major(pid)
            || !reach.ships_only()
            || !reach.covers(g, here)
            || g.city_at(here).is_some()
            || g.map.get(here).is_none_or(|tile| g.rules.is_water(tile))
        {
            return None;
        }
        let guard = self.settler_guards.get(&uid).copied();
        if let Some(id) = guard {
            let escort = g.units.get(&id)?;
            if escort.owner != pid || escort.pos != here || escort.linked_to.is_some() {
                return None;
            }
        }
        let visible = self.battlefront_visibility(g, pid);
        let clean = |pos: Pos| {
            g.players[pid].explored.contains(&pos)
                && g.map.get(pos).is_some_and(|tile| !g.rules.is_water(tile))
                && !g.barb_camps.contains_key(&pos)
                && !self.settler_capture_scars.contains_key(&pos)
                && BasicAi::movement_hazard_damage(g, pid, pos) == 0.0
                && [Some(uid), guard].into_iter().flatten().all(|id| {
                    (!self.base.move_refusal_blocked(g, id)
                        || self.base.move_refusal_blocks[&id].0 != pos)
                        && self.base.path_step_allowed(g, id, here, pos, false)
                })
        };
        g.paths_to(uid)
            .into_iter()
            .filter(|(end, path)| {
                !path.is_empty()
                    && path.iter().copied().all(clean)
                    && !reach.covers(g, *end)
                    && self.watchdog_tile_is_safe(g, pid, uid, *end, reach)
                    && !g
                        .nbrs(*end)
                        .iter()
                        .any(|p| g.map.get(*p).is_some_and(|tile| g.rules.is_water(tile)))
                    && self.settlement_tile_risk_with_support(
                        g,
                        pid,
                        Some(uid),
                        *end,
                        &visible,
                        false,
                    ) <= SETTLER_STEP_RISK_LIMIT
                    && guard.is_none_or(|id| {
                        g.path_to(id, *end).as_ref() == Some(path)
                            && !self.guard_outmatched_at(g, pid, &g.units[&id], *end, &visible)
                    })
            })
            // With equal protection prefer the closest dry frontier.
            .min_by_key(|(end, path)| {
                (
                    goals.iter().map(|goal| g.wdist(*end, *goal)).min(),
                    path.len(),
                    *end,
                )
            })
            .map(|(end, _)| (end, guard))
    }

    /// The watchdog's one rule: a tile is safe to end the turn on when no
    /// visible hostile can reach it next turn — the barbarian reach flood,
    /// and the movement allowance of every visible at-war major unit.
    fn watchdog_tile_is_safe(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        tile: Pos,
        reach: &BarbarianReach,
    ) -> bool {
        if !self.civilian_safe_at(g, pid, uid, tile, reach) {
            return false;
        }
        if g.city_at(tile)
            .is_some_and(|cid| g.cities[&cid].owner == pid)
        {
            return true;
        }
        let visible = self.battlefront_visibility(g, pid);
        !g.units.values().any(|unit| {
            if unit.owner == pid
                || g.players[unit.owner].is_barbarian
                || !g.is_at_war(pid, unit.owner)
                || !g.sees(&visible, unit.pos)
                || !g.unit_visible_to(unit.id, pid)
            {
                return false;
            }
            let spec = &g.rules.units[unit.kind];
            spec.class == "military"
                && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
                && g.wdist(unit.pos, tile) <= spec.moves.ceil() as i32
        })
    }

    /// A Settler past its patience marches: toward its target if it holds a
    /// legal one, else toward what the exhaustion search finds, onto the
    /// first progressing tile the exact-reach rule allows. If no city target
    /// survives, the outer watchdog asks the bounded frontier recovery to
    /// reveal nearby land. Founds when it stands on its target. Returns
    /// whether it acted.
    /// Neighbours worth giving ground for, best first, when raiders already
    /// cover the tile the settler stands on. Empty whenever holding is not the
    /// losing move — nothing covers this tile, or nothing reachable beats it.
    ///
    /// Ordered by the fewest raiders that reach it, then the farthest from any
    /// of them. ⚠ It deliberately ignores PROGRESS, which every other step
    /// filter in this crate requires (`wdist(next, target) < distance` above,
    /// `regress <= 0` in `settler_step_out_of_reach`). Retreat is correct only
    /// here, because this is reached solely when standing still is losing.
    fn cornered_retreats(
        &self,
        g: &Game,
        uid: u32,
        current: Pos,
        reach: &BarbarianReach,
    ) -> Vec<Pos> {
        let here_covering = reach.raiders_covering(g, current);
        // Reach alone is not capture risk: an owned city or a surviving bound
        // guard protects this tile. Keep the normal safe-progress search above
        // this fallback, but never "escape" protection into an exposed neighbour.
        if here_covering == 0 || self.civilian_safe_at(g, g.units[&uid].owner, uid, current, reach)
        {
            return Vec::new();
        }
        let here_nearest = reach.nearest(g, current);
        let mut retreats: Vec<(usize, i32, Pos)> = g
            .nbrs(current)
            .into_iter()
            .filter(|next| g.map.get(*next).is_some() && g.can_move(uid, *next))
            .map(|next| {
                (
                    reach.raiders_covering(g, next),
                    reach.nearest(g, next),
                    next,
                )
            })
            .filter(|(covering, nearest, _)| {
                *covering < here_covering || (*covering == here_covering && *nearest > here_nearest)
            })
            .collect();
        retreats.sort_by_shared(|a, b| {
            a.0.cmp(&b.0)
                .then_with(|| b.1.cmp(&a.1))
                .then_with(|| a.2.cmp(&b.2))
        });
        retreats.into_iter().map(|(_, _, pos)| pos).collect()
    }

    pub(super) fn settler_watchdog_step(&mut self, g: &mut Game, pid: usize, uid: u32) -> bool {
        let current = g.units[&uid].pos;
        if g.units[&uid].moves_left <= 0.0 {
            return false;
        }
        if let Some(home) = self.early_settler_homeward_target(g, uid) {
            return self.return_early_settler_home(g, pid, uid, home);
        }
        let cached = self.settler_targets.get(&uid).copied().filter(|target| {
            self.early_settler_site_allowed(g, pid, uid, *target)
                && !self.settler_site_is_dead(uid, *target)
                && (!self.settler_routing_recovery_on()
                    || !self.settler_threat_deferrals.contains_key(target))
                && !self.settler_target_reserved_by_other(g, pid, uid, *target)
                && ((*target == current && g.can_found_city(uid))
                    || (*target != current
                        && self.base.valid_settle_site(g, pid, *target)
                        && !g.blocked_city_sites.contains(target)
                        && g.route_step(uid, *target, 0).is_some()))
        });
        let target = match cached {
            Some(target) => target,
            None => match self.settler_exhaustion_target(g, pid, uid) {
                Some(site) => {
                    self.settler_targets.insert(uid, site);
                    self.settler_relaxed_targets.insert(uid, site);
                    self.settler_stalls.remove(&uid);
                    self.settler_closest.remove(&uid);
                    site
                }
                None => return self.settler_stranded(g, pid, uid),
            },
        };
        if target == current {
            if !self.early_settler_site_allowed(g, pid, uid, current) {
                let home = self
                    .early_settler_homeward_target(g, uid)
                    .expect("an out-of-corridor watchdog target has an early home");
                return self.return_early_settler_home(g, pid, uid, home);
            }
            let refusal = if self.science_targeted(g) {
                self.settle_site_loyalty_verdict(g, pid, current)
            } else {
                self.native_settlement_risk_verdict(g, pid, current)
            };
            if let Some(why) = refusal {
                think!(self.journal(), Expansion, Detail,
                       "Settler abandons loyalty-doomed watchdog arrival at {current:?}";
                       "{why}, so it retires the site before founding"; current);
                self.retire_settler_site(g, uid, current);
                self.settler_targets.remove(&uid);
                self.settler_relaxed_targets.remove(&uid);
                return false;
            }
            // `founding-waits-out-the-raiders`: the watchdog's arrival waits
            // for a barbarian fleet like the targeted one. `false` with the
            // gene off.
            if self.founding_waits_out_the_raiders_holds(g, pid, uid, current) {
                return false;
            }
            let worth = self.settle_value(g, pid, current);
            self.settler_targets.remove(&uid);
            let founded = g.apply(pid, &Action::FoundCity { unit: uid }).is_ok();
            if founded {
                think!(self.journal(), Expansion, Decision,
                       "Founding a city at {current:?} after the watchdog's march";
                       "the site is worth {worth:.1}"; current);
            }
            return founded;
        }
        // A linked Settler has no Move action of its own; the formation
        // that was to carry it is the thing that has not moved.
        if g.units[&uid].linked_to.is_some() {
            let _ = g.apply(pid, &Action::UnlinkUnits { unit: uid });
        }
        let reach = self.barbarian_reach(g, pid, current, REACH_SCAN_RADIUS);
        let distance = g.wdist(current, target);
        let mut steps: Vec<Pos> = Vec::new();
        if let Some(next) = g.route_step(uid, target, 0) {
            steps.push(next);
        }
        let mut progressing: Vec<Pos> = g
            .nbrs(current)
            .into_iter()
            .filter(|next| !steps.contains(next) && g.wdist(*next, target) < distance)
            .collect();
        progressing.sort_by_key_shared(|next| (g.wdist(*next, target), *next));
        steps.extend(progressing);
        let streak = self.settler_idle_streak(uid);
        for next in steps {
            if !g.can_move(uid, next) || !self.watchdog_tile_is_safe(g, pid, uid, next, &reach) {
                continue;
            }
            if self.base.path_move(g, pid, uid, next) {
                think!(self.journal(), Expansion, Detail,
                       "Settler stops waiting and marches to {next:?}";
                       "it stood still {streak} turns; {target:?} is {distance} tiles away and \
                        nothing visible can reach {next:?} next turn"; next);
                self.settler_stalls.remove(&uid);
                return true;
            }
        }
        // ⚠⚠⚠ A HOLD IS NOT SAFETY WHEN THE TILE UNDER THE SETTLER IS ALREADY
        // COVERED. Every candidate above must both make PROGRESS
        // (`wdist(next, target) < distance`) and pass `watchdog_tile_is_safe`,
        // which is an absolute test. A settler that raiders have surrounded has
        // no such tile, so the watchdog refused "to walk it into a capture"
        // while it was standing in one — and the comparison it never made was
        // against staying.
        //
        // Live, run `civvis-20260830T095742Z`, settler 589826 — its own journal:
        //
        //     t36 settler holds inside a barbarian's reach | 3 raider(s) could
        //         take (14, 9) and no reachable tile is better
        //     t37 Settler holds at (13, 9) ... it has stood still 7 turns;
        //         the watchdog will not walk it into a capture
        //
        // It held from t34 to t47 — seventeen `settler_barbarian_combat_capture_hold`
        // events — and a horseman took it on t47. That game built EIGHT settlers
        // and finished turn 150 with ONE city, abandoned at 0.277 of the leader.
        //
        // So when raiders already cover this tile, give ground: the least-covered
        // neighbour that is STRICTLY better than here, progress or not. Bounded
        // by its own condition — coverage strictly decreases, so it cannot
        // oscillate, and once nothing covers the settler the ordinary march
        // resumes. ⚠ Retreat is exactly what the sidestep filters elsewhere
        // forbid (`regress <= 0`, `wdist < distance`); it is correct only
        // because this branch is reached solely when standing still is losing.
        let here_covering = reach.raiders_covering(g, current);
        for next in self.cornered_retreats(g, uid, current, &reach) {
            if self.base.path_move(g, pid, uid, next) {
                think!(self.journal(), Expansion, Detail,
                       "Settler gives ground rather than wait to be taken";
                       "it stood still {streak} turns and {here_covering} raider(s) already \
                        cover {current:?}; {next:?} is reached by fewer";
                       next);
                self.settler_stalls.remove(&uid);
                return true;
            }
        }
        think!(self.journal(), Expansion, Detail,
               "Settler holds at {current:?}: every step toward {target:?} is in a hostile's reach";
               "it has stood still {streak} turns; the watchdog will not walk it into a capture";
               current);
        false
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod frontier_tests;

#[cfg(test)]
mod walk_price_tests;
