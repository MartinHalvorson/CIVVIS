//! `district-planning`: the city plans its districts, sites and tile buys
//! together.
//!
//! Opt-in (`Kind::OptIn` in `genes.rs`), ships off, priced by `gene_screen`
//! before any promotion question is asked — see `docs/GENE_SCREEN.md` and
//! `docs/DISTRICT_PLANNING.md`. It lives in its own file because
//! `src/ai/advanced.rs` is the most contended file in the repository.
//!
//! Three shipped answers this plan replaces, and why each is the weak form:
//!
//! - **Which site.** `producible_items` offers each district's top TWO fresh
//!   sites ranked by *unweighted* `Yields::total()` (`src/game.rs`), so a
//!   Campus plot worth +3 Science loses its menu seat to one worth +1
//!   Science +3 Food, and the lane never gets to disagree. The plan prices
//!   every legal site at the lane's own weights and puts its choice on the
//!   menu directly — `can_produce` accepts any site `district_sites` allows,
//!   the shortlist was never the law.
//! - **Which plot belongs to whom.** Districts claim plots independently:
//!   the Commercial Hub that orders first takes the river-mountain hex the
//!   Campus wanted, because nothing reserves ground across districts. The
//!   plan assigns plots **once**, best marginal value first, and charges
//!   every site the worked tile it destroys.
//! - **Which tile to buy.** The best legal owned Campus plot measured ≤ +2
//!   across three seeds while plots at adjacency ≥ 4 are under 1% of the
//!   map (`campus_adjacency_threshold`'s survey): the ground worth planning
//!   for is almost never owned ground. `plot_purchase_cost` quotes rings
//!   1–3 (50/50/75 Gold, ×(1+4·progress)), and a bought plot is immediately
//!   `district_sites`-legal — but no shipped path buys FOR a district. The
//!   plan names the plot its most valuable site sits on and buys it when
//!   the site clears a raw-adjacency bar, beats the best owned alternative
//!   by a margin, and pays the Gold floor every other purchase pays.
//!
//! Early cities need no special case: a young city owns little beyond rings
//! 1–2, so its legal sites are rings 1–2, and ring-3 ground enters the plan
//! only through a purchase that actually clears.
//!
//! Off, every touched path is unchanged.

use super::{AdvancedAi, EmpireCounts, GrandStrategy, StrategicPlan, VictoryTarget};
use crate::ai::BasicAi;
use crate::game::adjacency::PlanAssumption;
use crate::game::{Game, Item};
use crate::name::Name;
use crate::rules::Yields;
use crate::shared_sort::SharedSort;
use crate::think;
use crate::world::DistrictFoundation;
use crate::Pos;

/// What a District would clear off a tile: its improvement, its feature, and whether the
/// improvement is pillaged.
pub(super) type Improved = (Option<Name>, Option<Name>, bool);
use std::collections::BTreeMap;

/// A purchased site must carry at least this much raw adjacency — Gold buys
/// ground for very valuable districts only, and plots at or above this bar
/// are under a few percent of any map.
pub(super) const PLAN_BUY_MIN_ADJACENCY: f64 = 3.0;
/// …and beat the best owned site for the same district by at least this
/// much raw adjacency, so a near-equal owned plot is used instead of Gold.
pub(super) const PLAN_BUY_MIN_EDGE: f64 = 2.0;
/// `districts-price-the-improvement`: how much raw district yield a clean
/// site may give up against the bulldozing one it replaces — a Farm or Mine
/// pays about one yield a turn for the rest of the game, and its builder
/// charge besides. Industrial Zones and Campuses (Seowons) get none: their
/// adjacency compounds with every building in them (a peaceful paired read
/// at the Deity seat read production at t100 −4.6 with a flat 1.0).
pub(super) const RESITE_ADJACENCY_SLACK: f64 = 1.0;
/// The floor every Gold purchase in `advanced_gold_spending` clears.
pub(super) const PLAN_BUY_SCORE_FLOOR: f64 = 120.0;
/// The share of the district's production value a plot purchase may claim —
/// the discount `gold_plot_score` applies to a site a plot exposes.
pub(super) const PLAN_BUY_SITE_SHARE: f64 = 0.35;
/// Score charged per Gold of plot price, matching the shipped plot scorer.
pub(super) const PLAN_BUY_COST_CHARGE: f64 = 0.70;
/// How strongly an unowned plot's price counts against it while plots are
/// being assigned (lane yield-points per Gold): enough that free ground
/// wins a near-tie, small enough that a real adjacency edge survives.
pub(super) const PLAN_PURCHASE_WEIGHT: f64 = 0.04;

/// A standing Industrial Zone is not enough: its productive adjacency is
/// often deliberately created by an Aqueduct, Dam, or Canal.  This is the
/// lane-priced marginal yield at a Zone site after a support district is
/// reserved. It keeps a zero-yield Aqueduct from being treated as a filler
/// when it is actually the first half of a +2/+4 cluster.
const PLAN_INDUSTRIAL_SUPPORT_MULTIPLIER: f64 = 1.0;
/// The standing-city planner must carry an Industrial Zone even on lanes
/// whose settlement wishlist is dominated by another district.  Production
/// is the common input to every lane; this small foundation value breaks a
/// tie against an otherwise equivalent generic district without displacing a
/// strong Campus site.
const PLAN_INDUSTRIAL_FOUNDATION_VALUE: f64 = 0.75;
/// Two friendly cities can place touching ring-3 districts whenever their
/// centers stand at most `3 + 3 + 1 = 7` hexes apart.
const PLAN_CLUSTER_MAX_DIST: i32 = 7;
/// Cap connected multi-city cluster solves so large late-game empires stay
/// strictly bounded per planning pass.
const PLAN_CLUSTER_MAX_CITIES: usize = 8;
/// Tiny interior symmetry breaker (1/20th of one raw yield) nudging cluster
/// districts (`industrial_zone`, `aqueduct`, `dam`, `canal`, `commercial_hub`,
/// `government_plaza`) toward tiles within 4 hexes of a sibling city center
/// when direct yields tie, so adjacent cities meet in their shared valley.
const PLAN_INTERCITY_CONVERGENCE_BONUS: f64 = 0.05;

/// Reversible snapshot of one temporary foundation laid on a shared planning board.
struct SavedPlanTile {
    pos: Pos,
    pushed_owned: bool,
    owner_city: Option<u32>,
    foundation: Option<DistrictFoundation>,
    improvement: Option<Name>,
    pillaged: bool,
    feature: Option<Name>,
}

/// Precomputed original-board city context reused across multi-city passes.
struct CityOriginContext {
    families: Vec<(PlannedFamily, Name)>,
    worked_tiles: Vec<Pos>,
    best_idle: Option<f64>,
}

/// Final (turn-normalized) score floors applied after the ordinary production
/// evaluator.  They order a safe, idle city through its coordinated plan:
/// Campus first, the Industrial Zone's legal support before the Zone, then
/// the remaining core.  Emergency production remains much larger than these
/// floors and is never displaced by this helper.
const PLAN_CAMPUS_SCORE_FLOOR: f64 = 90.0;
const PLAN_INDUSTRIAL_SUPPORT_SCORE_FLOOR: f64 = 84.0;
const PLAN_INDUSTRIAL_ZONE_SCORE_FLOOR: f64 = 78.0;
const PLAN_CORE_SCORE_FLOOR: f64 = 66.0;
/// A low-priority specialty district must not consume the last slot that the
/// coordinated core has already reserved.  This is a refusal sentinel in the
/// same scale as the production picker, not merely a small preference.
const PLAN_RESERVED_SPECIALTY_VETO: f64 = -10_000.0;
/// A serious Amenity collapse is a real exception to a development layout.
/// A city one or two Amenities short keeps its Campus/Industrial slots; a
/// city at this deficit may still take an Entertainment Complex to recover.
const PLAN_SEVERE_AMENITY_DEFICIT: i64 = -3;

/// Core districts score their direct lane output. Industrial support scores
/// the Zone adjacency it creates; the Hansa's Commercial Hub is a partner of
/// the latter kind even though it still consumes a specialty slot. Capacity
/// always comes from the district rule rather than this planning label.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum PlannedDistrictRole {
    Core,
    IndustrialSupport,
    IndustrialPartner,
}

#[derive(Clone, Copy, Debug)]
struct PlannedFamily {
    family: Name,
    weight: f64,
    role: PlannedDistrictRole,
}

/// One planned district for one city.
#[derive(Clone, Debug)]
pub(super) struct PlannedDistrict {
    /// The civ's own variant (`seowon` for Korea's `campus`).
    pub district: Name,
    /// The base family the wishlist asked for.
    pub family: Name,
    /// The plot the plan reserved for it.
    pub pos: Pos,
    /// `true` for an Aqueduct, Dam, Canal, or Hansa Commercial Hub whose
    /// purpose is to lift the linked Industrial Zone's eventual adjacency.
    /// The capacity check still reads the district's own specialty flag.
    pub support: bool,
    /// The coordinated construction order. An Aqueduct can have lower direct
    /// yield than the Zone it enables, yet has to stand first for the Zone to
    /// receive its adjacency.
    pub order: usize,
    /// `Some(cost)` when `pos` is unowned and the engine quotes a price.
    pub purchase: Option<f64>,
    /// The best owned site left to this district after every reservation,
    /// so an unbought head still leaves the menu a real candidate.
    pub owned_fallback: Option<Pos>,
}

/// Per-city plans memoized across one `advanced_gold_spending` pass, the
/// way `PlotPurchaseCache` memoizes the purchase facts.
#[derive(Default)]
pub(super) struct DistrictPlanCache {
    pub(super) cities: BTreeMap<u32, Vec<PlannedDistrict>>,
}

impl AdvancedAi {
    /// `districts-price-the-improvement`: whether a district site bulldozes
    /// a tile worth pricing even though no citizen works it this turn — an
    /// improvement (a builder's charge and its yield bonus) or a bonus
    /// resource, which a district removes for good. The live seat put 372 of
    /// 773 districts on improved tiles (42 games, 11-04): the planner only
    /// priced the tile a citizen happened to work that turn, so an idle Farm
    /// read as free ground. Off, nothing is priced beyond the worked tile.
    /// `districts-price-the-improvement`: record, at the start of the turn,
    /// every owned tile a District could bulldoze — an improvement or a bonus
    /// resource on ground with no district or foundation yet — so a placement
    /// made on one this turn can be undone. A foundation already standing at
    /// the start of the turn was placed on an earlier turn and is never
    /// touched.
    /// Whether `districts-price-the-improvement` is on, for the observed
    /// seat's frame executor (`ai/player.rs`).
    pub(crate) fn districts_price_the_improvement_on(&self) -> bool {
        self.districts_price_the_improvement
    }

    pub(super) fn snapshot_bulldoze_sites(&mut self, g: &Game, pid: usize) {
        self.bulldoze_snapshot.clear();
        if !self.districts_price_the_improvement {
            return;
        }
        for cid in g.player_city_ids(pid) {
            for pos in &g.cities[&cid].owned_tiles {
                if let Some(tile) = g.map.get(*pos) {
                    if tile.district.is_none()
                        && tile.district_foundation.is_none()
                        && (tile.improvement.is_some() || tile.resource.is_some())
                    {
                        self.bulldoze_snapshot
                            .push((*pos, (tile.improvement, tile.feature, tile.pillaged)));
                    }
                }
            }
        }
        self.bulldoze_snapshot
            .sort_unstable_by_key_shared(|(pos, _)| *pos);
    }

    /// What [`Self::snapshot_bulldoze_sites`] saw on the tile.
    fn bulldoze_site(&self, pos: Pos) -> Option<Improved> {
        let sites = &self.bulldoze_snapshot;
        let at = sites.binary_search_by_key(&pos, |(site, _)| *site).ok()?;
        Some(sites[at].1)
    }

    /// `districts-price-the-improvement`, the catch-all: just before the
    /// turn ends, a District placed THIS turn on a tile it bulldozed (one in
    /// the turn's snapshot), with nothing invested, moves to the best clean
    /// site within [`RESITE_ADJACENCY_SLACK`] of its raw district yield, and
    /// the bulldozed tile gets its improvement and feature back. The
    /// planner's charge reaches only the plans it makes; the Aqueduct
    /// (`ai.rs`, the lowest legal position) and the BasicAi fallback (`max_by`
    /// yield total) never look at the tile, and they put 24 Aqueducts on Farms
    /// in 40 live games. The live bridge sends the host only each city's last
    /// Produce of a batch, so the host never places the first site; the
    /// observed seat's executor does the same under the gene
    /// (`ai/player.rs`).
    pub(super) fn resite_bulldozing_districts(&self, g: &mut Game, pid: usize) {
        if !self.districts_price_the_improvement || self.bulldoze_snapshot.is_empty() {
            return;
        }
        for cid in g.player_city_ids(pid) {
            let Some(city) = g.cities.get(&cid) else {
                continue;
            };
            let Some(Item::District { district, pos }) = city.queue.first().cloned() else {
                continue;
            };
            let Some((improvement, feature, pillaged)) = self.bulldoze_site(pos) else {
                continue;
            };
            if city.production >= 1.0 {
                continue;
            }
            let here = Self::projected_district_yields(g, district, pos).total();
            // An Industrial Zone or a Campus keeps its placement: see
            // `compounding_district`.
            if Self::compounding_district(g, district) {
                continue;
            }
            // `encampment-seals-the-pass`: an Encampment sited on a frontier
            // pass keeps its gate tile rather than moving to a clean non-pass
            // plot.
            if self.encampment_seal_bonus(g, pid, g.district_family(district).as_str(), pos) > 0.0 {
                continue;
            }
            let slack = RESITE_ADJACENCY_SLACK;
            // Undo the placement on the board, then read the clean sites
            // with the foundation gone.
            let restore = |g: &mut Game, improvement, feature, pillaged| {
                if let Some(tile) = g.map.tiles.get_mut(&pos) {
                    tile.district_foundation = None;
                    tile.improvement = improvement;
                    tile.feature = feature;
                    tile.pillaged = pillaged;
                }
            };
            restore(g, improvement, feature, pillaged);
            let clean = g
                .district_sites(cid, district)
                .into_iter()
                .filter(|site| {
                    *site != pos
                        && self.bulldoze_site(*site).is_none()
                        && !self.site_bulldozes_a_tile(g, *site)
                })
                .map(|site| {
                    (
                        site,
                        Self::projected_district_yields(g, district, site).total(),
                    )
                })
                .filter(|(_, value)| *value >= here - slack)
                .filter(|(site, _)| Self::keeps_the_coast_credit(g, pid, district, pos, *site))
                .filter(|(site, _)| Self::keeps_dry_ground(g, cid, pos, *site))
                .max_by(|left, right| {
                    left.1
                        .total_cmp(&right.1)
                        .then_with(|| {
                            Self::site_lowland_risk(g, right.0)
                                .cmp(&Self::site_lowland_risk(g, left.0))
                        })
                        .then_with(|| right.0.cmp(&left.0))
                });
            let moved = clean.is_some_and(|(site, _)| {
                let item = Item::District {
                    district,
                    pos: site,
                };
                g.can_produce(pid, cid, &item)
                    && g.apply(pid, &crate::game::Action::Produce { city: cid, item })
                        .is_ok()
            });
            if let (true, Some((site, value))) = (moved, clean) {
                let name = g
                    .cities
                    .get(&cid)
                    .map_or_else(String::new, |city| city.name.clone());
                think!(self.journal(), Cities, Decision,
                       "{name} moves its {district} off the {} at {pos:?} to {site:?}",
                       improvement.map_or_else(|| "bonus resource".to_string(), |i| i.to_string());
                       "districts-price-the-improvement: the fresh site would bulldoze it; \
                        the clean plot reads {value:.1} against {here:.1} (slack {slack:.1})");
            }
            if !moved {
                // No better ground: the original placement stands, exactly
                // as it was.
                let item = Item::District { district, pos };
                let _ = g.apply(pid, &crate::game::Action::Produce { city: cid, item });
            }
        }
    }

    /// Break an exact tie on the final native order. Chengdu (060847Z,
    /// turn 79) placed a +4 Campus on a worked 1 Food / 5 Production mill
    /// despite an unused +4 offer. A Campus can also replace a strong
    /// worked plot before its first Builder arrives. At turn 27 in
    /// civvis-t12-20261220T105534Z the +2 Campus covered a worked 2 Food,
    /// 2 Production forested hill. Deciding here keeps the planner's queue,
    /// other cities' production previews and the original board intact.
    pub fn native_worked_improvement_site(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        district: Name,
        from: Pos,
    ) -> Option<Pos> {
        if !self.districts_price_the_improvement
            || !matches!(district.as_str(), "campus" | "industrial_zone")
        {
            return None;
        }
        let city = g.cities.get(&cid)?;
        let tile = g.map.get(from)?;
        let worked = g.observed_city_worked_tiles.get(&cid)?;
        let menu = g.host_district_plots.get(&cid)?.get(&district)?;
        let available = |pos| {
            let item = Item::District { district, pos };
            menu.contains(&pos)
                && g.host_observed.contains(&pos)
                && g.item_invested_production(cid, &item) == 0.0
                && g.can_produce(pid, cid, &item)
        };
        if city.owner != pid
            || tile.owner_city != Some(cid)
            || (tile.improvement.is_none() && district != "campus")
            || tile.pillaged
            || !worked.contains(&from)
            || g.civ_district_variant(pid, district.as_str()) != district
            || g.city_has_district_family(city, district)
            || city.queue.iter().any(|item| {
                matches!(item,
                Item::District { district: queued, .. } if g.district_family(*queued) == district)
            })
            || city.owned_tiles.iter().any(|pos| {
                g.map
                    .get(*pos)
                    .and_then(|tile| tile.district_foundation)
                    .is_some_and(|foundation| g.district_family(foundation.district) == district)
            })
            || !available(from)
        {
            return None;
        }

        // Keep the same yield floor for worked ground with or without an improvement.
        let old = g.workable_tile_yields(from);
        if old.food + old.production < 4.0 {
            return None;
        }
        let now = g.district_yields(district, from);
        let planned = Self::projected_district_yields(g, district, from);
        menu.iter()
            .copied()
            .filter_map(|site| {
                let tile = g.map.get(site)?;
                if worked.contains(&site)
                    || tile.owner_city != Some(cid)
                    || tile.improvement.is_some()
                    || tile.resource.is_some()
                    || tile.district.is_some()
                    || tile.is_a_building_site()
                    || tile.wonder.is_some()
                    || tile.coastal_lowland != 0
                    || tile.flooded
                    || tile.submerged
                    // Do not undo the opening planner's volcano avoidance
                    // when choosing the final host order.
                    || (district == "campus"
                        && g.volcanoes_erupt()
                        && BasicAi::exposed_to_eruption(g, site))
                    || !available(site)
                {
                    return None;
                }
                let ground = g.workable_tile_yields(site);
                (ground.food + ground.production < old.food + old.production
                    && ground.total() < old.total()
                    && g.district_yields(district, site) == now
                    && Self::projected_district_yields(g, district, site) == planned
                    && Self::keeps_the_coast_credit(g, pid, district, from, site)
                    && Self::same_neighbor_yields(g, cid, district, from, site))
                .then_some((site, ground.total()))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)))
            .map(|(site, _)| site)
    }

    // A tie for the new district can still cost an adjacent Campus a
    // district pair or take a mine away from an existing Industrial Zone.
    // Compare the two layouts only after the cheap filters found a tie.
    fn same_neighbor_yields(g: &Game, cid: u32, district: Name, from: Pos, to: Pos) -> bool {
        let pid = g.cities[&cid].owner;
        let neighbors = g
            .nbrs(from)
            .into_iter()
            .chain(g.nbrs(to))
            .filter_map(|pos| {
                let tile = g.map.get(pos)?;
                let d = tile
                    .district
                    .or_else(|| tile.district_foundation.map(|f| f.district))?;
                (g.cities.get(&tile.owner_city?)?.owner == pid).then_some((pos, d))
            });
        let layout = |site| {
            let mut board = g.speculative_clone();
            Self::reserve_plan_foundation(&mut board, pid, cid, site, district);
            board
        };
        let mut layouts = None;
        for (pos, d) in neighbors {
            let (before, after) = layouts.get_or_insert_with(|| (layout(from), layout(to)));
            if Self::projected_district_yields(before, d, pos)
                != Self::projected_district_yields(after, d, pos)
            {
                return false;
            }
        }
        true
    }

    /// What a district placed at `site` yields there, with what it gives the
    /// owner's districts beside it: a Government Plaza has no yield but that.
    pub(super) fn placed_district_worth(g: &Game, cid: u32, district: Name, site: Pos) -> f64 {
        let pid = g.cities[&cid].owner;
        let mut placed = g.speculative_clone();
        Self::reserve_plan_foundation(&mut placed, pid, cid, site, district);
        let given: f64 = g
            .nbrs(site)
            .into_iter()
            .filter_map(|pos| {
                let tile = g.map.get(pos)?;
                let beside = tile
                    .district
                    .or_else(|| tile.district_foundation.map(|f| f.district))?;
                (g.cities.get(&tile.owner_city?)?.owner == pid).then(|| {
                    Self::projected_district_yields(&placed, beside, pos).total()
                        - Self::projected_district_yields(g, beside, pos).total()
                })
            })
            .sum();
        Self::projected_district_yields(&placed, district, site).total() + given
    }

    /// `districts-price-the-improvement`: flood-exposure rank of a tile
    /// (0 dry, 1 = 3m lowland, 2 = 2m lowland, 3 = 1m lowland, 4 flooded,
    /// 5 submerged).
    pub(super) fn site_lowland_risk(g: &Game, pos: Pos) -> u8 {
        let Some(tile) = g.map.get(pos) else {
            return 0;
        };
        if tile.submerged {
            5
        } else if tile.flooded {
            4
        } else if tile.coastal_lowland > 0 {
            4u8.saturating_sub(tile.coastal_lowland.min(3))
        } else {
            0
        }
    }

    /// `districts-price-the-improvement`: never re-site a fresh district from
    /// dry ground onto floodable coastal lowland (or to a worse flood band)
    /// while the city has no unpillaged Flood Barrier. In live Deity Science
    /// `civvis-t12-20261213T231830Z` (t140), `spaceport-above-the-sea` placed
    /// Tbilisi's Spaceport on dry inland `(52, 24)`, then
    /// `resite_bulldozing_districts` moved it off a Mahavihara onto 2m coastal
    /// lowland `(52, 27)` despite an equally clean dry plot `(53, 27)`; the
    /// completed Spaceport submerged at t170 right after Moon Landing.
    pub(super) fn keeps_dry_ground(g: &Game, cid: u32, from: Pos, to: Pos) -> bool {
        let barrier = crate::name!("flood_barrier");
        if g.cities.get(&cid).is_some_and(|city| {
            city.buildings.contains(&barrier) && !city.pillaged_buildings.contains(&barrier)
        }) {
            return true;
        }
        Self::site_lowland_risk(g, to) <= Self::site_lowland_risk(g, from)
    }

    /// `districts-price-the-improvement`, interim guard for Indonesia's Great
    /// Nusantara (+1 Campus, Holy Site, Industrial Zone and Theater adjacency
    /// per two adjacent Coast or Lake tiles on the host). A re-site never
    /// moves one of those districts to a plot with fewer Coast/Lake pairs
    /// than the one it leaves. Every other seat and district passes.
    pub(super) fn keeps_the_coast_credit(
        g: &Game,
        pid: usize,
        district: Name,
        from: Pos,
        to: Pos,
    ) -> bool {
        if g.players[pid].civ != "Indonesia" {
            return true;
        }
        let family = g.district_family(district);
        let nusantara = [
            crate::name!("campus"),
            crate::name!("holy_site"),
            crate::name!("industrial_zone"),
            crate::name!("theater_square"),
        ];
        if !nusantara.contains(&family) {
            return true;
        }
        Self::coast_pairs(g, to) >= Self::coast_pairs(g, from)
    }

    /// Adjacent Coast and Lake tiles, in Great Nusantara's pairs.
    pub(super) fn coast_pairs(g: &Game, pos: Pos) -> usize {
        crate::hex::neighbors(pos)
            .into_iter()
            .filter(|neighbour| {
                g.map.get(*neighbour).is_some_and(|tile| {
                    tile.terrain == crate::name!("coast") || tile.terrain == crate::name!("lake")
                })
            })
            .count()
            / 2
    }

    /// `districts-price-the-improvement`: an Industrial Zone or a Campus
    /// (Seowon) is never steered off improved ground. Their adjacency is
    /// Production or Science every building in them multiplies; the war-paced
    /// paired read at the Deity seat (4 pairs) read production at t100 −11.5
    /// (z −4.7) and science −6.1 while the planner charged them for Farms.
    fn compounding_district(g: &Game, district: Name) -> bool {
        let family = g.district_family(district);
        family == crate::name!("industrial_zone") || family == crate::name!("campus")
    }

    fn site_bulldozes_a_tile(&self, g: &Game, pos: Pos) -> bool {
        self.districts_price_the_improvement
            && g.map
                .get(pos)
                .is_some_and(|tile| tile.improvement.is_some() || tile.resource.is_some())
    }

    /// The families this city still wants, at the lane's weights: the
    /// settlement wishlist minus everything built, queued or already
    /// founded.  A city plan additionally carries an Industrial Zone as a
    /// production foundation on every lane, then adds only the districts that
    /// the civilization's actual Zone can turn into adjacency.
    ///
    /// That last distinction matters.  An Aqueduct does not appear on a
    /// normal lane wishlist because it has no raw yield, but it is not a
    /// generic filler when it makes a neighboring Industrial Zone +2
    /// Production.  Conversely, an unrelated Aqueduct stays out of the plan.
    fn city_missing_families(
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
        cid: u32,
    ) -> Vec<PlannedFamily> {
        let city = &g.cities[&cid];
        let missing = |family: Name| {
            !city
                .districts
                .keys()
                .any(|built| g.district_family(*built) == family)
                && !city.queue.iter().any(|item| {
                    matches!(item, Item::District { district, .. }
                        if g.district_family(*district) == family)
                })
                && !city.owned_tiles.iter().any(|pos| {
                    g.map.tiles[pos]
                        .district_foundation
                        .as_ref()
                        .is_some_and(|foundation| g.district_family(foundation.district) == family)
                })
        };
        let mut families: Vec<PlannedFamily> = Self::new_city_district_wishlist(plan.strategy)
            .into_iter()
            .filter(|(family, _)| missing(*family))
            .map(|(family, weight)| PlannedFamily {
                family,
                weight,
                role: PlannedDistrictRole::Core,
            })
            .collect();

        let industrial_zone = crate::name!("industrial_zone");
        // The lane table has an Industrial Zone in only some rows.  The
        // standing city must develop a production base on every route, so
        // insert a modest core request when the table did not.
        if missing(industrial_zone)
            && !families
                .iter()
                .any(|planned| planned.family == industrial_zone)
        {
            families.push(PlannedFamily {
                family: industrial_zone,
                weight: 0.65,
                role: PlannedDistrictRole::Core,
            });
        }

        let industrial_variant = g.civ_district_variant(pid, "industrial_zone");
        let industrial_present = !missing(industrial_zone);
        let industrial_planned = families
            .iter()
            .any(|planned| planned.family == industrial_zone);
        if !industrial_present && !industrial_planned {
            return families;
        }

        let industrial_spec = &g.rules.districts[industrial_variant];
        // Germany's Hansa pays +2 for its Commercial Hub. The Hub becomes an
        // adjacency partner even if the normal lane had already requested it:
        // it must be able to stand before the Hansa, not trail it as a plain
        // low-weight Gold district.
        if industrial_spec.adjacency.contains_key("commercial_hub")
            && missing(crate::name!("commercial_hub"))
        {
            if let Some(planned) = families
                .iter_mut()
                .find(|planned| planned.family == crate::name!("commercial_hub"))
            {
                planned.weight = planned.weight.max(0.60);
                planned.role = PlannedDistrictRole::IndustrialPartner;
            } else {
                families.push(PlannedFamily {
                    family: crate::name!("commercial_hub"),
                    weight: 0.60,
                    role: PlannedDistrictRole::IndustrialPartner,
                });
            }
        }

        for support in ["aqueduct", "dam", "canal"] {
            let family = Name::new(support);
            if industrial_spec.adjacency.contains_key(family.as_str()) && missing(family) {
                families.push(PlannedFamily {
                    family,
                    weight: 1.0,
                    role: PlannedDistrictRole::IndustrialSupport,
                });
            }
        }
        families
    }

    /// District yields with every foundation in the temporary city plan
    /// treated as its completed family.  Live yield calculations intentionally
    /// ignore unfinished districts; this is a planning-only counterfactual so
    /// the Aqueduct placed first can pay the Industrial Zone it unlocks.
    pub(super) fn projected_district_yields(g: &Game, district: Name, pos: Pos) -> Yields {
        let mut yields = g.rules.districts[district].yields;
        yields.add(g.district_adjacency_assuming(
            district,
            pos,
            Some(&PlanAssumption {
                city_center: None,
                foundations: true,
            }),
            None,
        ));
        yields
    }

    /// Reserve a foundation on the planner's private clone.  This follows the
    /// production placement path closely enough for every later adjacency
    /// calculation: a district displaces its improvement and, except for
    /// Vietnam's specialty districts, clears its removable feature.
    fn reserve_plan_foundation(g: &mut Game, pid: usize, cid: u32, pos: Pos, district: Name) {
        let _ = Self::reserve_plan_foundation_saved(g, pid, cid, pos, district);
    }

    /// Reserve a foundation on `g` and return a reversible [`SavedPlanTile`]
    /// so a multi-city coordinate-ascent pass can un-reserve one city's pins
    /// in place without cloning `Game` again.
    fn reserve_plan_foundation_saved(
        g: &mut Game,
        pid: usize,
        cid: u32,
        pos: Pos,
        district: Name,
    ) -> SavedPlanTile {
        let preserve_feature =
            g.players[pid].civ == "Vietnam" && g.rules.districts[district].specialty;
        // A purchased candidate is still unowned on the live board.  The
        // private board needs to treat it as owned, both so the city's
        // specialty-capacity accounting sees its foundation and so a later
        // district (or sibling city!) sees that the plot is already claimed.
        let city = g.cities.get_mut(&cid).expect("a planned city exists");
        let pushed_owned = if !city.owned_tiles.contains(&pos) {
            city.owned_tiles.push(pos);
            true
        } else {
            false
        };
        let tile = g
            .map
            .tiles
            .get_mut(&pos)
            .expect("a planned district site is on the map");
        let saved = SavedPlanTile {
            pos,
            pushed_owned,
            owner_city: tile.owner_city,
            foundation: tile.district_foundation,
            improvement: tile.improvement,
            pillaged: tile.pillaged,
            feature: tile.feature,
        };
        tile.owner_city = Some(cid);
        tile.district_foundation = Some(DistrictFoundation {
            district,
            cost: 0.0,
        });
        tile.improvement = None;
        tile.pillaged = false;
        if !preserve_feature {
            tile.feature = None;
        }
        saved
    }

    fn restore_plan_foundations(g: &mut Game, cid: u32, saved: Vec<SavedPlanTile>) {
        for entry in saved.into_iter().rev() {
            let tile = g
                .map
                .tiles
                .get_mut(&entry.pos)
                .expect("a saved planned district site is on the map");
            tile.owner_city = entry.owner_city;
            tile.district_foundation = entry.foundation;
            tile.improvement = entry.improvement;
            tile.pillaged = entry.pillaged;
            tile.feature = entry.feature;
            if entry.pushed_owned {
                let popped = g
                    .cities
                    .get_mut(&cid)
                    .expect("a planned city exists")
                    .owned_tiles
                    .pop();
                debug_assert_eq!(popped, Some(entry.pos));
            }
        }
    }

    /// Connected friendly cities around `seed_cid` whose 3-ring district
    /// envelopes can touch (`wdist <= 7`), capped and sorted deterministically.
    fn cluster_city_ids(g: &Game, pid: usize, seed_cid: u32) -> Vec<u32> {
        let all_cities = g.player_city_ids(pid);
        if all_cities.len() <= 1 || !g.cities.contains_key(&seed_cid) {
            return vec![seed_cid];
        }
        let mut cluster = vec![seed_cid];
        let mut cursor = 0usize;
        while cursor < cluster.len() && cluster.len() < PLAN_CLUSTER_MAX_CITIES {
            let current_pos = g.cities[&cluster[cursor]].pos;
            cursor += 1;
            for &other_cid in &all_cities {
                if cluster.contains(&other_cid) {
                    continue;
                }
                if g.wdist(current_pos, g.cities[&other_cid].pos) <= PLAN_CLUSTER_MAX_DIST {
                    cluster.push(other_cid);
                    if cluster.len() >= PLAN_CLUSTER_MAX_CITIES {
                        break;
                    }
                }
            }
        }
        cluster.sort_unstable();
        cluster
    }

    fn build_city_origin_context(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
        cid: u32,
    ) -> CityOriginContext {
        let city = &g.cities[&cid];
        let families: Vec<(PlannedFamily, Name)> = Self::city_missing_families(g, pid, plan, cid)
            .into_iter()
            .map(|requested| {
                let variant = g.civ_district_variant(pid, requested.family.as_str());
                (requested, variant)
            })
            .collect();
        if families.is_empty() {
            return CityOriginContext {
                families,
                worked_tiles: Vec::new(),
                best_idle: None,
            };
        }
        let citizens = g.city_citizen_plan(cid);
        let best_idle = city
            .owned_tiles
            .iter()
            .copied()
            .filter(|pos| {
                *pos != city.pos
                    && !citizens.worked_tiles.contains(pos)
                    && g.map.get(*pos).is_some_and(|tile| {
                        tile.district.is_none()
                            && !tile.is_a_building_site()
                            && tile.wonder.is_none()
                            && g.rules.is_passable(tile)
                    })
            })
            .map(|pos| self.yield_value(g.modeled_tile_yields(pos), plan.strategy))
            .max_by(f64::total_cmp);
        CityOriginContext {
            families,
            worked_tiles: citizens.worked_tiles,
            best_idle,
        }
    }

    /// Every Industrial Zone position that can still benefit from a support
    /// district or Hansa Commercial Hub partner: `cid`'s standing/started Zone
    /// and fresh legal candidates (`is_sibling == false`), plus standing or
    /// reserved Industrial Zones of nearby friendly cities (`is_sibling == true`),
    /// which receive full cross-border Aqueduct/Dam/Canal adjacency in Civ VI.
    fn industrial_zone_positions(
        g: &Game,
        pid: usize,
        cid: u32,
        variant: Name,
        purchasable_ring3: &[(Pos, f64)],
    ) -> Vec<(Pos, bool)> {
        let city = &g.cities[&cid];
        let industrial_zone = crate::name!("industrial_zone");
        let mut own_positions: Vec<Pos> = city
            .districts
            .iter()
            .filter_map(|(district, pos)| {
                (g.district_family(*district) == industrial_zone).then_some(*pos)
            })
            .chain(city.owned_tiles.iter().copied().filter(|pos| {
                g.map.tiles[pos]
                    .district_foundation
                    .as_ref()
                    .is_some_and(|foundation| {
                        g.district_family(foundation.district) == industrial_zone
                    })
            }))
            .collect();
        if g.city_accepts_new_district_site(city, variant) {
            own_positions.extend(
                g.district_sites(cid, variant)
                    .into_iter()
                    .filter(|pos| g.map.tiles[pos].district_foundation.is_none()),
            );
            // A purchased Industrial Zone is a real future destination for
            // an owned support or Hansa partner. Include only plots the engine
            // would sell and whose physical placement rule accepts, so a
            // support never chases fog or somebody else's land.
            own_positions.extend(
                purchasable_ring3
                    .iter()
                    .map(|&(pos, _)| pos)
                    .filter(|pos| g.plot_fits_placement(pid, variant, *pos, city.pos)),
            );
        }
        own_positions.sort();
        own_positions.dedup();

        let mut sibling_positions: Vec<Pos> = Vec::new();
        for (&other_cid, other_city) in &g.cities {
            if other_cid == cid
                || other_city.owner != pid
                || g.wdist(city.pos, other_city.pos) > PLAN_CLUSTER_MAX_DIST
            {
                continue;
            }
            for (district, pos) in &other_city.districts {
                if g.district_family(*district) == industrial_zone && !own_positions.contains(pos) {
                    sibling_positions.push(*pos);
                }
            }
            for &pos in &other_city.owned_tiles {
                if g.map.tiles[&pos]
                    .district_foundation
                    .as_ref()
                    .is_some_and(|foundation| {
                        g.district_family(foundation.district) == industrial_zone
                    })
                    && !own_positions.contains(&pos)
                {
                    sibling_positions.push(pos);
                }
            }
        }
        sibling_positions.sort();
        sibling_positions.dedup();

        let mut combined: Vec<(Pos, bool)> = own_positions
            .into_iter()
            .map(|pos| (pos, false))
            .chain(sibling_positions.into_iter().map(|pos| (pos, true)))
            .collect();
        combined.sort_by_key(|&(pos, is_sib)| (pos, is_sib));
        combined
    }

    /// What this support site adds to `cid`'s best Industrial Zone candidate
    /// PLUS every adjacent committed Industrial Zone of a sibling friendly
    /// city.  Within `cid`, at most one candidate Zone can be built (`max`),
    /// whereas an Aqueduct or Dam wedged between `cid`'s Zone and a sibling
    /// city's Zone boosts BOTH districts simultaneously (`own_best + sibling_sum`).
    #[allow(clippy::too_many_arguments)]
    fn industrial_support_value_in_place(
        &self,
        board: &mut Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
        iz_variant: Name,
        iz_before: &[(Pos, bool, f64)],
        support: Name,
        pos: Pos,
    ) -> f64 {
        // District adjacency only inspects direct hex neighbors (distance 1),
        // so placing a support foundation at `pos` cannot change any zone
        // farther away.
        let mut adjacent_zones = [((0, 0), false, 0.0_f64); 6];
        let mut adj_len = 0usize;
        for &(zone, is_sibling, before) in iz_before {
            if zone != pos && board.wdist(pos, zone) == 1 && adj_len < 6 {
                adjacent_zones[adj_len] = (zone, is_sibling, before);
                adj_len += 1;
            }
        }
        if adj_len == 0 {
            return 0.0;
        }
        let saved = Self::reserve_plan_foundation_saved(board, pid, cid, pos, support);
        let mut own_best_delta = 0.0_f64;
        let mut sibling_sum_delta = 0.0_f64;
        for &(zone, is_sibling, before) in &adjacent_zones[..adj_len] {
            let after = self.yield_value(
                Self::projected_district_yields(board, iz_variant, zone),
                plan.strategy,
            );
            let delta = (after - before).max(0.0);
            if is_sibling {
                sibling_sum_delta += delta;
            } else {
                own_best_delta = own_best_delta.max(delta);
            }
        }
        Self::restore_plan_foundations(board, cid, vec![saved]);
        (own_best_delta + sibling_sum_delta) * PLAN_INDUSTRIAL_SUPPORT_MULTIPLIER
    }

    /// Marginal lane-weighted adjacency lift that placing a Core district at
    /// `pos` grants to already-standing or already-reserved friendly neighbor
    /// districts: all friendly neighbors for `government_plaza` (which carries
    /// zero own adjacency and exists to buff neighboring districts), and
    /// cross-city friendly neighbors for other Core districts (completing
    /// inter-city minor pairs and diamonds).
    #[allow(clippy::too_many_arguments)]
    fn core_neighbor_lift_in_place(
        &self,
        board: &mut Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
        family: Name,
        variant: Name,
        pos: Pos,
    ) -> f64 {
        let is_gov_plaza = family == crate::name!("government_plaza");
        let mut neighbors = [((0, 0), variant, 0.0_f64); 6];
        let mut n_len = 0usize;
        for nbr in board.nbrs(pos) {
            let Some(tile) = board.map.get(nbr) else {
                continue;
            };
            if tile.pillaged {
                continue;
            }
            let Some(owner_cid) = tile.owner_city else {
                continue;
            };
            if (!is_gov_plaza && owner_cid == cid)
                || board.cities.get(&owner_cid).is_none_or(|c| c.owner != pid)
            {
                continue;
            }
            let Some(beside) = tile
                .district
                .or_else(|| tile.district_foundation.map(|f| f.district))
            else {
                continue;
            };
            let before = self.yield_value(
                Self::projected_district_yields(board, beside, nbr),
                plan.strategy,
            );
            neighbors[n_len] = (nbr, beside, before);
            n_len += 1;
        }
        if n_len == 0 {
            return 0.0;
        }
        let saved = Self::reserve_plan_foundation_saved(board, pid, cid, pos, variant);
        let mut lift = 0.0_f64;
        for &(nbr, beside, before) in &neighbors[..n_len] {
            let after = self.yield_value(
                Self::projected_district_yields(board, beside, nbr),
                plan.strategy,
            );
            lift += (after - before).max(0.0);
        }
        Self::restore_plan_foundations(board, cid, vec![saved]);
        lift
    }

    fn intercity_convergence_bonus(
        board: &Game,
        family: Name,
        pos: Pos,
        sibling_centers: &[Pos],
    ) -> f64 {
        if sibling_centers.is_empty()
            || !matches!(
                family.as_str(),
                "industrial_zone"
                    | "aqueduct"
                    | "dam"
                    | "canal"
                    | "commercial_hub"
                    | "government_plaza"
            )
        {
            return 0.0;
        }
        let near = sibling_centers
            .iter()
            .filter(|&&center| board.wdist(pos, center) <= 4)
            .count();
        near as f64 * PLAN_INTERCITY_CONVERGENCE_BONUS
    }

    fn assign_owned_fallbacks(
        &self,
        g: &Game,
        plan: &StrategicPlan,
        cid: u32,
        ctx: &CityOriginContext,
        reserved: &mut Vec<Pos>,
        plan_rows: &mut [PlannedDistrict],
    ) {
        for row in plan_rows {
            if row.purchase.is_none() {
                continue;
            }
            row.owned_fallback = g
                .district_sites(cid, row.district)
                .into_iter()
                .filter(|pos| {
                    g.map.tiles[pos].district_foundation.is_none() && !reserved.contains(pos)
                })
                .map(|pos| {
                    let lane = self.yield_value(
                        Self::projected_district_yields(g, row.district, pos),
                        plan.strategy,
                    );
                    let lost = if ctx.worked_tiles.contains(&pos)
                        || (self.site_bulldozes_a_tile(g, pos)
                            && !Self::compounding_district(g, row.district))
                    {
                        let tile = self.yield_value(g.modeled_tile_yields(pos), plan.strategy);
                        ctx.best_idle.map_or(tile, |idle| (tile - idle).max(0.0))
                    } else {
                        0.0
                    };
                    (pos, lane - lost)
                })
                .max_by(|left, right| {
                    left.1
                        .total_cmp(&right.1)
                        .then_with(|| right.0.cmp(&left.0))
                })
                .map(|(pos, _)| pos);
            if let Some(pos) = row.owned_fallback {
                reserved.push(pos);
            }
        }
    }

    /// Plan one city `cid` on either a lazy private clone (`shared_board == None`)
    /// or a multi-city shared planning board (`shared_board == Some(...)`),
    /// returning `(rows, saved_foundations_on_shared_board)`.
    #[allow(clippy::too_many_arguments)]
    fn plan_city_districts_core(
        &self,
        g: &Game,
        mut shared_board: Option<&mut Game>,
        pid: usize,
        plan: &StrategicPlan,
        cid: u32,
        ctx: &CityOriginContext,
        sibling_centers: &[Pos],
    ) -> (Vec<PlannedDistrict>, Vec<SavedPlanTile>) {
        let mut families = ctx.families.clone();
        if families.is_empty() {
            return (Vec::new(), Vec::new());
        }
        let science_campus_first = (plan.strategy == GrandStrategy::Science
            || self.active_victory_target(g) == Some(VictoryTarget::Science))
            && families
                .iter()
                .any(|(planned, _)| planned.family == crate::name!("campus"));
        let campus = crate::name!("campus");
        let industrial_zone = crate::name!("industrial_zone");
        let government_plaza = crate::name!("government_plaza");
        let iz_variant = g.civ_district_variant(pid, "industrial_zone");
        let mut private_game: Option<Game> = None;
        let mut saved_tiles: Vec<SavedPlanTile> = Vec::with_capacity(families.len());
        let mut plan_rows: Vec<PlannedDistrict> = Vec::with_capacity(families.len());

        while !families.is_empty() {
            let campus_due = science_campus_first
                && families.iter().any(|(planned, _)| planned.family == campus);
            let mut purchasable_ring3: Option<Vec<(Pos, f64)>> = None;
            let mut iz_before: Option<Vec<(Pos, bool, f64)>> = None;
            let mut best: Option<(usize, Name, Pos, f64, Option<f64>)> = None;
            for (index, &(requested, variant)) in families.iter().enumerate() {
                if campus_due && requested.family != campus {
                    continue;
                }
                let board: &Game = match shared_board.as_deref() {
                    Some(b) => b,
                    None => private_game.as_ref().unwrap_or(g),
                };
                let planning_city = &board.cities[&cid];
                if !board.city_accepts_new_district_site(planning_city, variant) {
                    continue;
                }
                let mut plots: Vec<(Pos, Option<f64>)> = board
                    .district_sites(cid, variant)
                    .into_iter()
                    .filter(|pos| board.map.tiles[pos].district_foundation.is_none())
                    .map(|pos| (pos, None))
                    .collect();
                if requested.role != PlannedDistrictRole::IndustrialSupport {
                    let ring3 = purchasable_ring3.get_or_insert_with(|| {
                        board
                            .wdisk(planning_city.pos, 3)
                            .into_iter()
                            .filter_map(|pos| {
                                board
                                    .plot_purchase_cost(pid, cid, pos)
                                    .map(|cost| (pos, cost))
                            })
                            .collect()
                    });
                    for &(pos, cost) in ring3.iter() {
                        if board.plot_fits_placement(pid, variant, pos, planning_city.pos) {
                            plots.push((pos, Some(cost)));
                        }
                    }
                }
                if plots.is_empty() {
                    continue;
                }
                let supports_industrial = matches!(
                    requested.role,
                    PlannedDistrictRole::IndustrialSupport | PlannedDistrictRole::IndustrialPartner
                );
                if supports_industrial && iz_before.is_none() {
                    let ring3 = purchasable_ring3.get_or_insert_with(|| {
                        board
                            .wdisk(planning_city.pos, 3)
                            .into_iter()
                            .filter_map(|pos| {
                                board
                                    .plot_purchase_cost(pid, cid, pos)
                                    .map(|cost| (pos, cost))
                            })
                            .collect()
                    });
                    let positions =
                        Self::industrial_zone_positions(board, pid, cid, iz_variant, ring3);
                    iz_before = Some(
                        positions
                            .into_iter()
                            .map(|(zone, is_sibling)| {
                                (
                                    zone,
                                    is_sibling,
                                    self.yield_value(
                                        Self::projected_district_yields(board, iz_variant, zone),
                                        plan.strategy,
                                    ),
                                )
                            })
                            .collect(),
                    );
                }
                for (pos, price) in plots {
                    let support_value = if supports_industrial {
                        let iz_slice = iz_before.as_deref().unwrap_or(&[]);
                        if iz_slice.is_empty() {
                            0.0
                        } else {
                            let board_mut: &mut Game = match shared_board.as_deref_mut() {
                                Some(b) => b,
                                None => private_game.get_or_insert_with(|| g.speculative_clone()),
                            };
                            self.industrial_support_value_in_place(
                                board_mut,
                                pid,
                                cid,
                                plan,
                                iz_variant,
                                iz_slice,
                                requested.family,
                                pos,
                            )
                        }
                    } else {
                        0.0
                    };
                    if supports_industrial && support_value <= f64::EPSILON {
                        continue;
                    }
                    let neighbor_lift = if !supports_industrial
                        && (requested.family == government_plaza || !sibling_centers.is_empty())
                    {
                        let has_qualifying_neighbor = {
                            let board_ref: &Game = match shared_board.as_deref() {
                                Some(b) => b,
                                None => private_game.as_ref().unwrap_or(g),
                            };
                            let is_gov = requested.family == government_plaza;
                            board_ref.nbrs(pos).into_iter().any(|nbr| {
                                board_ref.map.get(nbr).is_some_and(|t| {
                                    !t.pillaged
                                        && (t.district.is_some() || t.district_foundation.is_some())
                                        && t.owner_city.is_some_and(|ocid| {
                                            (is_gov || ocid != cid)
                                                && board_ref
                                                    .cities
                                                    .get(&ocid)
                                                    .is_some_and(|c| c.owner == pid)
                                        })
                                })
                            })
                        };
                        if has_qualifying_neighbor {
                            let board_mut: &mut Game = match shared_board.as_deref_mut() {
                                Some(b) => b,
                                None => private_game.get_or_insert_with(|| g.speculative_clone()),
                            };
                            self.core_neighbor_lift_in_place(
                                board_mut,
                                pid,
                                cid,
                                plan,
                                requested.family,
                                variant,
                                pos,
                            )
                        } else {
                            0.0
                        }
                    } else {
                        0.0
                    };
                    let board: &Game = match shared_board.as_deref() {
                        Some(b) => b,
                        None => private_game.as_ref().unwrap_or(g),
                    };
                    let lane = self.yield_value(
                        Self::projected_district_yields(board, variant, pos),
                        plan.strategy,
                    );
                    let lost = if ctx.worked_tiles.contains(&pos)
                        || (self.site_bulldozes_a_tile(g, pos)
                            && !Self::compounding_district(g, variant))
                    {
                        let tile = self.yield_value(g.modeled_tile_yields(pos), plan.strategy);
                        ctx.best_idle.map_or(tile, |idle| (tile - idle).max(0.0))
                    } else {
                        0.0
                    };
                    let industrial_foundation = if requested.family == industrial_zone {
                        PLAN_INDUSTRIAL_FOUNDATION_VALUE
                    } else {
                        0.0
                    };
                    let convergence = Self::intercity_convergence_bonus(
                        board,
                        requested.family,
                        pos,
                        sibling_centers,
                    );
                    let score = requested.weight * (lane - lost)
                        + support_value
                        + neighbor_lift
                        + industrial_foundation
                        + convergence
                        - self.seowon_site_loss_value(board, pid, variant, pos, plan.strategy)
                        - price.unwrap_or(0.0) * PLAN_PURCHASE_WEIGHT;
                    let replace =
                        best.as_ref()
                            .is_none_or(|(old_index, _, old_pos, old_score, _)| {
                                score > *old_score + f64::EPSILON
                                    || ((score - *old_score).abs() <= f64::EPSILON
                                        && (index, pos) < (*old_index, *old_pos))
                            });
                    if replace {
                        best = Some((index, variant, pos, score, price));
                    }
                }
            }
            let Some((index, district, pos, _value, purchase)) = best else {
                let unavailable = if campus_due {
                    families
                        .iter()
                        .position(|(planned, _)| planned.family == campus)
                        .expect("the due Campus is still requested")
                } else {
                    0
                };
                families.remove(unavailable);
                continue;
            };
            let (requested, _) = families.remove(index);
            let order = plan_rows.len();
            plan_rows.push(PlannedDistrict {
                district,
                family: requested.family,
                pos,
                support: matches!(
                    requested.role,
                    PlannedDistrictRole::IndustrialSupport | PlannedDistrictRole::IndustrialPartner
                ),
                order,
                purchase,
                owned_fallback: None,
            });
            match shared_board.as_deref_mut() {
                Some(b) => {
                    saved_tiles.push(Self::reserve_plan_foundation_saved(
                        b, pid, cid, pos, district,
                    ));
                }
                None if !families.is_empty() => {
                    let board_mut = private_game.get_or_insert_with(|| g.speculative_clone());
                    Self::reserve_plan_foundation(board_mut, pid, cid, pos, district);
                }
                None => {}
            }
        }
        (plan_rows, saved_tiles)
    }

    /// Joint 2-pass Gauss-Seidel district-cluster solver over a connected
    /// component of nearby friendly cities (`wdist <= 7`).
    ///
    /// - Single-city components run the direct 1-pass planner with zero extra
    ///   clones.
    /// - Multi-city components share one `planned_game`, preventing two sibling
    ///   cities from double-claiming the same unowned ring-3 border tile while
    ///   allowing Pass 1 + Pass 2 best-response refinement to assemble shared
    ///   inter-city Aqueduct + Dam + Industrial Zone + Government Plaza diamonds.
    pub(super) fn cluster_district_plans(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
        seed_cid: u32,
    ) -> BTreeMap<u32, Vec<PlannedDistrict>> {
        let cluster = Self::cluster_city_ids(g, pid, seed_cid);
        let mut out = BTreeMap::new();
        if cluster.len() <= 1 {
            let ctx = self.build_city_origin_context(g, pid, plan, seed_cid);
            let (mut rows, _) =
                self.plan_city_districts_core(g, None, pid, plan, seed_cid, &ctx, &[]);
            let mut reserved: Vec<Pos> = rows.iter().map(|row| row.pos).collect();
            self.assign_owned_fallbacks(g, plan, seed_cid, &ctx, &mut reserved, &mut rows);
            out.insert(seed_cid, rows);
            return out;
        }

        let contexts: Vec<(u32, CityOriginContext, Vec<Pos>)> = cluster
            .iter()
            .map(|&c| {
                let ctx = self.build_city_origin_context(g, pid, plan, c);
                let c_pos = g.cities[&c].pos;
                let siblings: Vec<Pos> = cluster
                    .iter()
                    .copied()
                    .filter(|&other| other != c)
                    .map(|other| g.cities[&other].pos)
                    .filter(|&other_pos| g.wdist(c_pos, other_pos) <= PLAN_CLUSTER_MAX_DIST)
                    .collect();
                (c, ctx, siblings)
            })
            .collect();

        if contexts.iter().all(|(_, ctx, _)| ctx.families.is_empty()) {
            for &c in &cluster {
                out.insert(c, Vec::new());
            }
            return out;
        }

        let mut shared_board = g.speculative_clone();
        let mut per_city: Vec<(Vec<PlannedDistrict>, Vec<SavedPlanTile>)> =
            Vec::with_capacity(cluster.len());

        // Pass 1: sequential joint reservation on `shared_board`.
        for (c, ctx, siblings) in &contexts {
            per_city.push(self.plan_city_districts_core(
                g,
                Some(&mut shared_board),
                pid,
                plan,
                *c,
                ctx,
                siblings,
            ));
        }

        // Pass 2: Gauss-Seidel best-response refinement. Each city un-reserves
        // its Pass-1 pins in place and re-optimizes seeing all sibling cities'
        // committed pins on `shared_board`.
        for (idx, (c, ctx, siblings)) in contexts.iter().enumerate() {
            let old_saved = std::mem::take(&mut per_city[idx].1);
            if !old_saved.is_empty() {
                Self::restore_plan_foundations(&mut shared_board, *c, old_saved);
            }
            per_city[idx] = self.plan_city_districts_core(
                g,
                Some(&mut shared_board),
                pid,
                plan,
                *c,
                ctx,
                siblings,
            );
        }

        let mut reserved: Vec<Pos> = per_city
            .iter()
            .flat_map(|(rows, _)| rows.iter().map(|row| row.pos))
            .collect();
        for ((c, ctx, _), (mut rows, _)) in contexts.into_iter().zip(per_city.into_iter()) {
            self.assign_owned_fallbacks(g, plan, c, &ctx, &mut reserved, &mut rows);
            out.insert(c, rows);
        }
        out
    }

    /// The plan is a coordinated construction board.  Isolated cities plan on
    /// a lazy private clone; cities within 7 hexes of a friendly sibling plan
    /// jointly across their shared border via [`Self::cluster_district_plans`].
    pub(super) fn city_district_plan(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
        cid: u32,
    ) -> Vec<PlannedDistrict> {
        self.cluster_district_plans(g, pid, plan, cid)
            .remove(&cid)
            .unwrap_or_default()
    }

    /// Menu shaping for `advanced_production`: the plan's sites join the
    /// menu, and a plot the plan reserved for one family is withdrawn from
    /// a rival district that still has a candidate of its own. The argmax
    /// and `production_value` are untouched — the plan only changes what
    /// they get to see.
    pub(super) fn district_plan_shape_menu(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
        cid: u32,
        items: &mut Vec<Item>,
    ) -> Vec<PlannedDistrict> {
        let planned = self.city_district_plan(g, pid, plan, cid);
        if planned.is_empty() {
            return planned;
        }
        let mut reserved: BTreeMap<Pos, Name> = BTreeMap::new();
        for row in &planned {
            reserved.insert(row.pos, row.family);
            if let Some(pos) = row.owned_fallback {
                reserved.insert(pos, row.family);
            }
            let site = if row.purchase.is_none() {
                Some(row.pos)
            } else {
                row.owned_fallback
            };
            if let Some(pos) = site {
                let item = Item::District {
                    district: row.district,
                    pos,
                };
                if !items.contains(&item) {
                    items.push(item);
                }
            }
        }
        let mut remaining: BTreeMap<Name, usize> = BTreeMap::new();
        for item in items.iter() {
            if let Item::District { district, .. } = item {
                *remaining.entry(*district).or_insert(0) += 1;
            }
        }
        items.retain(|item| {
            let Item::District { district, pos } = item else {
                return true;
            };
            // Committed ground (a laid foundation) is not re-litigated.
            if g.map.tiles[pos].district_foundation.is_some() {
                return true;
            }
            let held_for = reserved.get(pos);
            let squatting = held_for.is_some_and(|family| *family != g.district_family(*district));
            let seals_pass =
                self.encampment_seal_bonus(g, pid, g.district_family(*district).as_str(), *pos)
                    > 0.0;
            if squatting && !seals_pass && remaining[district] > 1 {
                *remaining.get_mut(district).expect("counted above") -= 1;
                return false;
            }
            true
        });
        planned
    }

    /// Let a coordinated plan influence the ordinary production ranking once
    /// the menu has been scored.  Site shaping alone stops a rival district
    /// from stealing a reserved hex, but it still leaves a cheap Entertainment
    /// Complex free to consume the last specialty slot ahead of the Campus or
    /// Industrial Zone.  These modest floors make an idle, safe city start the
    /// plan in construction order; its normal emergency, military, wonder and
    /// project scores remain authoritative whenever they are higher.
    pub(super) fn district_plan_adjust_menu_scores(
        &self,
        g: &Game,
        plan: &StrategicPlan,
        cid: u32,
        planned: &[PlannedDistrict],
        items: &[Item],
        scores: &mut [f64],
    ) {
        debug_assert_eq!(items.len(), scores.len());
        // A city under immediate pressure must retain every defensive option;
        // layout development resumes on the next peaceful production pass.
        if plan.threatened_city == Some(cid) {
            return;
        }
        if planned.is_empty() {
            return;
        }
        let city = &g.cities[&cid];
        let specialty_capacity = g.city_specialty_district_capacity(city);
        let used_specialty = city
            .districts
            .keys()
            .filter(|district| g.rules.districts[district].specialty)
            .count()
            + city
                .owned_tiles
                .iter()
                .filter_map(|pos| g.map.tiles[pos].district_foundation.as_ref())
                .filter(|foundation| g.rules.districts[foundation.district].specialty)
                .count();
        let planned_specialty = planned
            .iter()
            .filter(|row| {
                g.rules.districts[row.district].specialty
                    && (row.purchase.is_none() || row.owned_fallback.is_some())
            })
            .count();
        let reserve_specialty_slots =
            planned_specialty >= specialty_capacity.saturating_sub(used_specialty);
        // The whole menu is held against one board; see
        // `air_surge_status_frame`.
        let _air_surge = self.open_air_surge_status_frame();

        for (item, score) in items.iter().zip(scores.iter_mut()) {
            let Item::District { district, pos } = item else {
                continue;
            };
            // The economic floor must not spend the air plan's reserved
            // last slot after production_value has already refused it.
            if self.air_surge_reserves_field_slot(g, city.owner, cid, item) {
                *score = PLAN_RESERVED_SPECIALTY_VETO;
                continue;
            }
            let family = g.district_family(*district);
            let row = planned.iter().find(|row| {
                row.district == *district
                    && match row.purchase {
                        None => row.pos == *pos,
                        Some(_) => row.owned_fallback == Some(*pos),
                    }
            });
            if let Some(row) = row {
                let floor = if family == crate::name!("campus") {
                    PLAN_CAMPUS_SCORE_FLOOR
                } else if row.support {
                    PLAN_INDUSTRIAL_SUPPORT_SCORE_FLOOR
                } else if family == crate::name!("industrial_zone") {
                    PLAN_INDUSTRIAL_ZONE_SCORE_FLOOR
                } else {
                    PLAN_CORE_SCORE_FLOOR
                };
                // The family floor protects the type of infrastructure; this
                // tiny offset protects the sequence among equal types. It is
                // deliberately much smaller than the gap between Campus,
                // support, Zone, and other core floors.
                let order_offset = (row.order as f64 * 0.25).min(3.0);
                // Raising a planned item to its type's floor must not erase
                // the Science its site removes from neighboring Seowons.
                let seowon_charge =
                    self.seowon_site_loss_score(g, city.owner, cid, item, plan.strategy);
                *score = score.max(floor - order_offset - seowon_charge);
                continue;
            }
            // Encampments, Aerodromes, and Spaceports have tactical or
            // end-game duties outside this economic layout, so this narrow
            // specialty reservation deliberately leaves them available.
            let tactical_family =
                matches!(family.as_str(), "encampment" | "aerodrome" | "spaceport");
            if reserve_specialty_slots
                && g.rules.districts[*district].specialty
                && !tactical_family
                && g.city_amenity_surplus(city) > PLAN_SEVERE_AMENITY_DEFICIT
            {
                *score = PLAN_RESERVED_SPECIALTY_VETO;
            }
        }
    }

    /// The purchase: `Some(score)` when `pos` is the plot the plan wants
    /// bought for `city` and the buy clears the raw-adjacency bar, the edge
    /// over the best owned alternative, and the Gold floor every purchase
    /// clears. Priced as the share of the district's own production value
    /// the plot unlocks over its best owned site, less the Gold — the same
    /// scale `gold_purchase_score` floors at 120, so the buy competes as a
    /// strategic purchase, not a surplus one.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn district_plan_plot_score(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
        counts: &EmpireCounts,
        city: u32,
        pos: Pos,
        cost: f64,
        cache: &mut DistrictPlanCache,
    ) -> Option<f64> {
        // Version 3 only funds the first district the coordinated plan would
        // ask an idle city to start now. A purchased plot is useful only once
        // its district can enter the next production decision, and this
        // preserves the full ordinary reserve until then.
        if self.district_planning_3 && !g.cities[&city].queue.is_empty() {
            return None;
        }
        if !cache.cities.contains_key(&city) {
            for (solved_cid, rows) in self.cluster_district_plans(g, pid, plan, city) {
                cache.cities.entry(solved_cid).or_insert(rows);
            }
        }
        let planned = cache.cities.get(&city)?;
        let row_index = planned
            .iter()
            .position(|row| row.pos == pos && row.purchase.is_some())?;
        if self.district_planning_3 && row_index != 0 {
            return None;
        }
        let row = &planned[row_index];
        let variant = row.district;
        let (min_adjacency, min_edge) = (PLAN_BUY_MIN_ADJACENCY, PLAN_BUY_MIN_EDGE);
        let here = g
            .district_adjacency_assuming(variant, pos, None, None)
            .total();
        if here + f64::EPSILON < min_adjacency {
            return None;
        }
        let best_owned: Option<(Pos, f64)> = g
            .district_sites(city, variant)
            .into_iter()
            .filter(|site| g.map.tiles[site].district_foundation.is_none())
            .map(|site| {
                (
                    site,
                    g.district_adjacency_assuming(variant, site, None, None)
                        .total(),
                )
            })
            .max_by(|a, b| a.1.total_cmp(&b.1).then_with(|| b.0.cmp(&a.0)));
        if let Some((_, owned)) = best_owned {
            if here + f64::EPSILON < owned + min_edge {
                return None;
            }
        }
        let item = Item::District {
            district: variant,
            pos,
        };
        let unlocked = self.production_value(g, pid, city, &item, plan, counts);
        let already = best_owned
            .map(|(site, _)| {
                let owned_item = Item::District {
                    district: variant,
                    pos: site,
                };
                self.production_value(g, pid, city, &owned_item, plan, counts)
            })
            .unwrap_or(0.0)
            .max(0.0);
        // `production_value` is turns-normalized; un-normalize the marginal
        // the way `gold_purchase_score` prices what Gold buys, so the plot
        // competes on the same scale as every other strategic purchase.
        let production = g.city_yields(city).production.max(1.0);
        let turns = g.item_remaining_cost_for_city(pid, city, &item) / production;
        let positional = (unlocked - already) * (7.0 + turns.max(1.0));
        let score = PLAN_BUY_SITE_SHARE * positional - PLAN_BUY_COST_CHARGE * cost;
        (score >= PLAN_BUY_SCORE_FLOOR).then_some(score)
    }
}
