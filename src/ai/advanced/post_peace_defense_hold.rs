//! Ten-turn post-peace defense hold after a routed or outmatched peace treaty
//! with a stronger neighbor: while army power lags nearby non-allied majors,
//! pause risky extra Settlers (`city_count >= 3`) and prioritize finishing
//! Ancient Walls and garrison defenders before expanding again.
//!
//! **Why (#9069 follow-up on `rhai-5-live`).** Calibrated peace tribute lifted
//! `rhai-5-live` survival at t80 (`+8.3 pp`) and t100 (`+4.2 pp`), but saved
//! seats immediately spent the ten-turn peace treaty (`DIPLOMACY_PEACE_MIN_TURNS`
//! = 10, `Base/Assets/Gameplay/Data/GlobalParameters.xml:248`) queuing new
//! Settlers for undefended 4th-6th cities because war-front wall claims turn
//! off at peace and `border-cities-wall-against-the-stronger` explicitly skips
//! rivals under a peace treaty. A second neighbor (or the original aggressor
//! once the treaty expires) then captures those unwalled cities at t100-t120.
//!
//! **Scope & safety.**
//! - Gated on `battlefront_observation` so frozen `legacy()` / `advanced_v1`
//!   stays untouched.
//! - Opens only when a war against a stronger major (or routed peace rival)
//!   transitions to peace, or while an active engine peace treaty holds with a
//!   stronger non-allied major. Never fires in peaceful games or after wars we
//!   won from military superiority.
//! - Releases immediately once the ten-turn window expires OR once our army
//!   reaches [`POST_PEACE_SAFE_RATIO`] (`85%`) of the strongest threatening
//!   neighbor's power.
//! - Never pauses Settlers below [`POST_PEACE_SETTLER_MIN_CITIES`] (`3`) cities
//!   so a 1-2 city survivor can still establish its core.

use super::*;
use crate::shared_sort::SharedSort;

/// Turns the post-peace defense hold lasts after a routed/outmatched peace.
#[allow(non_snake_case)]
#[inline(always)]
pub(crate) fn POST_PEACE_DEFENSE_HOLD_TURNS() -> u32 { crate::ai::knobs::u(1222, 10) }

/// Minimum city count before extra Settlers are paused during the hold.
#[allow(non_snake_case)]
#[inline(always)]
pub(crate) fn POST_PEACE_SETTLER_MIN_CITIES() -> usize { crate::ai::knobs::z(1236, 3) }

/// Maximum distance to a threatening neighbor's city counted during the hold.
#[allow(non_snake_case)]
#[inline(always)]
pub(crate) fn POST_PEACE_NEIGHBOR_TILES() -> i32 { crate::ai::knobs::i(1234, 12) }

/// Maximum distance to a threatening neighbor's visible land soldier.
#[allow(non_snake_case)]
#[inline(always)]
pub(crate) fn POST_PEACE_SOLDIER_TILES() -> i32 { crate::ai::knobs::i(1237, 8) }

/// Military power ratio against the strongest threatening neighbor at which
/// the hold considers the seat safe and releases early.
#[allow(non_snake_case)]
#[inline(always)]
pub(crate) fn POST_PEACE_SAFE_RATIO() -> f64 { crate::ai::knobs::f(1235, 0.85) }

/// Longest uninvested Ancient Walls build queued by the hold (in standard
/// turns: 18 Standard / 12 Online).
#[allow(non_snake_case)]
#[inline(always)]
fn POST_PEACE_MAX_WALL_STANDARD_TURNS() -> u32 { crate::ai::knobs::u(1228, 18) }

/// Longest garrison defender build queued by the hold (in standard turns).
#[allow(non_snake_case)]
#[inline(always)]
fn POST_PEACE_MAX_DEFENDER_STANDARD_TURNS() -> u32 { crate::ai::knobs::u(1226, 18) }

/// Maximum concurrent Ancient Walls builds started by the hold.
#[allow(non_snake_case)]
#[inline(always)]
fn POST_PEACE_WALLS_AT_ONCE() -> usize { crate::ai::knobs::z(1238, 2) }

/// Maximum concurrent land defenders in training under the hold.
#[allow(non_snake_case)]
#[inline(always)]
fn POST_PEACE_DEFENDERS_AT_ONCE() -> usize { crate::ai::knobs::z(1220, 2) }

/// Rival-to-us power ratio at which an active post-peace defense hold
/// escalates walled capital/frontier cities from Ancient Walls to Medieval
/// Walls once `castles` is known and standing army readiness is met.
#[allow(non_snake_case)]
#[inline(always)]
pub(crate) fn POST_PEACE_MEDIEVAL_WALLS_RATIO() -> f64 { crate::ai::knobs::f(1233, 1.5) }

/// Longest uninvested Medieval Walls build queued during a post-peace hold.
#[allow(non_snake_case)]
#[inline(always)]
fn POST_PEACE_MAX_MEDIEVAL_WALL_TURNS() -> f64 { crate::ai::knobs::f(1227, 10.0) }

/// Maximum concurrent uninvested Medieval Walls builds started during a
/// post-peace hold so tier-2 upgrades reinforce the capital/frontline without
/// freezing empire-wide economy or victory production.
#[allow(non_snake_case)]
#[inline(always)]
fn POST_PEACE_MEDIEVAL_WALLS_AT_ONCE() -> usize { crate::ai::knobs::z(1232, 1) }

/// Maximum distance to a threatening neighbor's city for tier-2 Medieval Walls
/// escalation during a post-peace defense hold (matches `BORDER_TILES`).
#[allow(non_snake_case)]
#[inline(always)]
fn POST_PEACE_MEDIEVAL_FRONTIER_TILES() -> i32 { crate::ai::knobs::i(1229, 9) }

/// Highest own tech era in which a post-peace hold actively escalates cities
/// to Medieval Walls (Ancient..Renaissance; from Industrial on, `Steel` Urban
/// Defenses and late economy/victory buildings govern queues).
#[allow(non_snake_case)]
#[inline(always)]
fn POST_PEACE_MEDIEVAL_MAX_PLAYER_ERA() -> usize { crate::ai::knobs::z(1231, 3) }

/// Turns remaining under which an existing defender or small-empire Settler
/// keeps its queue ahead of post-peace Walls.
#[allow(non_snake_case)]
#[inline(always)]
fn POST_PEACE_KEEP_TURNS() -> f64 { crate::ai::knobs::f(1225, 2.0) }

/// Turns remaining under which an existing city build keeps its queue ahead of
/// post-peace Tier-2 Medieval Walls (since Ancient Walls already stand).
#[allow(non_snake_case)]
#[inline(always)]
fn POST_PEACE_MEDIEVAL_KEEP_TURNS() -> f64 { crate::ai::knobs::f(1230, 3.0) }

/// Minimum rival-to-us power ratio during an active post-peace defense hold
/// at which peacetime discretionary Gold buys reserve defender Gold while
/// land soldiers trail city count.
#[allow(non_snake_case)]
#[inline(always)]
fn POST_PEACE_GOLD_RESERVE_RATIO() -> f64 { crate::ai::knobs::f(1224, 2.0) }

/// Cap on the number of missing garrison defenders reserved in Gold during an
/// outmatched post-peace defense hold.
#[allow(non_snake_case)]
#[inline(always)]
fn POST_PEACE_GOLD_RESERVE_MAX_DEFENDERS() -> usize { crate::ai::knobs::z(1223, 2) }

/// Fallback Gold-per-Production unit purchase rate when the host quotes none
/// because a soldier occupies the City Center.
#[allow(non_snake_case)]
#[inline(always)]
fn POST_PEACE_DEFENDER_GOLD_PER_PROD() -> f64 { crate::ai::knobs::f(1221, 4.0) }

impl AdvancedAi {
    /// Start-of-turn observation: open a ten-turn post-peace hold whenever a
    /// war against a stronger or routed major ends in peace, and track ongoing
    /// wars where the rival exceeds our military power. Exact no-op on frozen
    /// `legacy()` controllers.
    pub(super) fn observe_post_peace_defense_hold(&mut self, g: &Game, pid: usize) {
        if !self.battlefront_observation || self.base.minor || self.base.barb {
            return;
        }
        let my_power = g.military_power(pid);
        let tracked: Vec<usize> = self.post_peace_stronger_wars.iter().copied().collect();
        for other in tracked {
            let alive_major = g
                .players
                .get(other)
                .is_some_and(|player| player.alive && player.is_major());
            if alive_major && !g.is_at_war(pid, other) {
                let mut until = g.turn.saturating_add(POST_PEACE_DEFENSE_HOLD_TURNS());
                if let Some(treaty_until) = g.peace_treaty_until(pid, other) {
                    until = until.max(treaty_until);
                }
                self.post_peace_hold_until = self.post_peace_hold_until.max(until);
                think!(
                    self.journal(),
                    Military,
                    Decision,
                    "Post-peace defense hold opened after peace with {}",
                    g.players[other].civ;
                    "holding extra Settlers (>= {} cities) and prioritizing walls/garrisons through turn {until} while army power lags neighbors",
                    POST_PEACE_SETTLER_MIN_CITIES()
                );
            }
        }
        self.post_peace_stronger_wars.retain(|other| {
            g.players.get(*other).is_some_and(|p| p.alive) && g.is_at_war(pid, *other)
        });
        for other in &g.players {
            if other.id != pid
                && other.alive
                && other.is_major()
                && g.has_met(pid, other.id)
                && g.is_at_war(pid, other.id)
                && g.military_power(other.id) > my_power
            {
                self.post_peace_stronger_wars.insert(other.id);
            }
        }
    }

    /// Record an accepted peace treaty with a stronger or tracked rival
    /// immediately inside `advanced_diplomacy`.
    pub(super) fn note_post_peace_treaty(&mut self, g: &Game, pid: usize, other: usize) {
        if !self.battlefront_observation || self.base.minor || self.base.barb {
            return;
        }
        let tracked = self.post_peace_stronger_wars.remove(&other);
        if tracked || g.military_power(other) > g.military_power(pid) {
            let mut until = g.turn.saturating_add(POST_PEACE_DEFENSE_HOLD_TURNS());
            if let Some(treaty_until) = g.peace_treaty_until(pid, other) {
                until = until.max(treaty_until);
            }
            self.post_peace_hold_until = self.post_peace_hold_until.max(until);
        }
    }

    fn post_peace_non_allied_major(g: &Game, pid: usize, other: usize) -> bool {
        g.players.get(other).is_some_and(|player| {
            other != pid
                && player.alive
                && player.is_major()
                && g.has_met(pid, other)
                && !g.same_team(pid, other)
                && !g.are_friends(pid, other)
                && g.alliance_with(pid, other).is_none()
        })
    }

    /// Whether a ten-turn post-peace defense hold is currently active,
    /// returning the strongest threatening neighbor and its military power.
    /// Returns `None` outside the window, on frozen `legacy()` controllers, or
    /// once our army power reaches [`POST_PEACE_SAFE_RATIO`] of the strongest
    /// threatening neighbor.
    pub(crate) fn post_peace_defense_hold_threat(
        &self,
        g: &Game,
        pid: usize,
    ) -> Option<(usize, f64)> {
        if !self.battlefront_observation || self.base.minor || self.base.barb {
            return None;
        }
        let our_cities: Vec<Pos> = g
            .player_city_ids(pid)
            .into_iter()
            .map(|cid| g.cities[&cid].pos)
            .collect();
        if our_cities.is_empty() {
            return None;
        }
        let my_power = g.military_power(pid);
        let active_stronger_treaty = g.players.iter().any(|other| {
            Self::post_peace_non_allied_major(g, pid, other.id)
                && !g.is_at_war(pid, other.id)
                && g.peace_treaty_until(pid, other.id).is_some()
                && g.military_power(other.id) > my_power
        });
        if g.turn >= self.post_peace_hold_until && !active_stronger_treaty {
            return None;
        }
        let visible = g.player_vision_frame(pid);
        let strongest = g
            .players
            .iter()
            .filter(|other| Self::post_peace_non_allied_major(g, pid, other.id))
            .filter(|other| {
                g.peace_treaty_until(pid, other.id).is_some()
                    || g.cities.values().any(|city| {
                        city.owner == other.id
                            && our_cities
                                .iter()
                                .any(|home| g.wdist(*home, city.pos) <= POST_PEACE_NEIGHBOR_TILES())
                    })
                    || g.players[pid].remembered_cities.values().any(|remembered| {
                        remembered.owner == other.id
                            && our_cities.iter().any(|home| {
                                g.wdist(*home, remembered.pos) <= POST_PEACE_NEIGHBOR_TILES()
                            })
                    })
                    || g.units.values().any(|unit| {
                        unit.owner == other.id
                            && g.sees(&visible, unit.pos)
                            && g.unit_visible_to(unit.id, pid)
                            && g.rules.units.get(unit.kind).is_some_and(|spec| {
                                spec.class == "military"
                                    && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
                            })
                            && our_cities
                                .iter()
                                .any(|home| g.wdist(*home, unit.pos) <= POST_PEACE_SOLDIER_TILES())
                    })
            })
            .map(|other| (other.id, g.military_power(other.id)))
            .max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0)))?;
        (my_power < strongest.1 * POST_PEACE_SAFE_RATIO()).then_some(strongest)
    }

    /// Whether the post-peace defense hold pauses new Settlers right now:
    /// active hold window while army lags neighbors and we already hold at
    /// least [`POST_PEACE_SETTLER_MIN_CITIES`] (`3`) cities.
    pub(crate) fn post_peace_holds_extra_settlers(&self, g: &Game, pid: usize) -> bool {
        g.player_city_ids(pid).len() >= POST_PEACE_SETTLER_MIN_CITIES()
            && self.post_peace_defense_hold_threat(g, pid).is_some()
    }

    /// Whether `item` is a land defender queued during an active 10-turn
    /// post-peace defense hold (`claim_post_peace_defense_hold` Pass 2).
    /// Planning-seat peacetime claims check this so Builder, Granary, Plaza,
    /// Shrine, Campus, and Royal Society passes do not evict garrison
    /// defenders while a stronger neighbor sits under a 10-turn peace treaty
    /// (Game 2 `p1` Puteoli t231 25x ping-pong; Game 3 `p2` Cairo t50-51 &
    /// t76-77 vs Khmer). Legacy and frozen rivals stay bit-identical.
    pub(super) fn post_peace_defender_holds(&self, g: &Game, pid: usize, item: &Item) -> bool {
        self.plays_planning_rules()
            && matches!(item, Item::Unit { unit } if Self::deterrence_land_unit(g, unit))
            && self.post_peace_defense_hold_threat(g, pid).is_some()
    }

    /// Gold kept ahead of peacetime discretionary buyers (idle-route Trader,
    /// border tile, backlog Builder, Campus library) while an active 10-turn
    /// post-peace defense hold faces a `>= 2x` stronger neighbor and land
    /// soldiers trail our city count. Prevents routed survivors from spending
    /// their last defender treasury on peacetime investments right before the
    /// peace treaty expires (Series 3 Game 5 `p4` Handan t163: 205 Gold spent
    /// on a Trader at 19 vs 1,511 power with zero garrison, eliminated t171).
    /// Zero on frozen/legacy seats (`!plays_planning_rules()`), at war, once
    /// every city has garrison cover, or when power is not outgunned 2:1.
    pub(in crate::ai::advanced) fn post_peace_defender_gold_reserve(
        &self,
        g: &Game,
        pid: usize,
    ) -> f64 {
        if !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
            || g.at_war_with_a_major(pid)
        {
            return 0.0;
        }
        let Some((_, threat_power)) = self.post_peace_defense_hold_threat(g, pid) else {
            return 0.0;
        };
        let my_power = g.military_power(pid);
        if threat_power < my_power.max(1.0) * POST_PEACE_GOLD_RESERVE_RATIO() {
            return 0.0;
        }
        let cities = g.player_city_ids(pid);
        if cities.is_empty() {
            return 0.0;
        }
        let land_soldiers = g
            .player_unit_ids(pid)
            .into_iter()
            .filter(|uid| {
                g.rules
                    .units
                    .get(g.units[uid].kind)
                    .is_some_and(crate::rules::UnitSpec::is_land_soldier)
            })
            .count();
        let missing = cities.len().saturating_sub(land_soldiers);
        if missing == 0 {
            return 0.0;
        }
        let cheapest = cities
            .iter()
            .flat_map(|&cid| {
                g.rules
                    .units
                    .keys()
                    .filter(move |name| Self::capital_defender_kind(g, pid, cid, **name))
                    .map(move |name| {
                        g.unit_purchase_cost(pid, cid, name.as_str(), "gold")
                            .unwrap_or_else(|| {
                                POST_PEACE_DEFENDER_GOLD_PER_PROD()
                                    * g.item_cost_for(pid, &Item::Unit { unit: *name })
                            })
                    })
            })
            .filter(|price| price.is_finite() && *price > 0.0)
            .min_by(f64::total_cmp);
        cheapest.map_or(0.0, |price| {
            price * missing.min(POST_PEACE_GOLD_RESERVE_MAX_DEFENDERS()) as f64
        })
    }

    /// Whether a seat in an active post-peace defense hold against a stronger
    /// neighbor still lacks `masonry` while holding at least one unwalled city,
    /// so Ancient-era survivors prioritize unlocking Ancient Walls before the
    /// 10-turn peace treaty expires. Stands down while another major war is
    /// active (leaving wartime research continuity in charge), outside the
    /// hold, once Masonry is known, or on frozen `legacy()`.
    pub(crate) fn post_peace_masonry_research(&self, g: &Game, pid: usize) -> Option<Name> {
        let masonry = crate::name!("masonry");
        if g.players[pid].techs.contains(&masonry)
            || g.max_turns.saturating_sub(g.turn) <= 10
            || g.at_war_with_a_major(pid)
        {
            return None;
        }
        self.post_peace_defense_hold_threat(g, pid)?;
        let has_unwalled = g
            .player_city_ids(pid)
            .into_iter()
            .any(|cid| g.city_max_wall_hp(&g.cities[&cid]) == 0);
        has_unwalled.then_some(masonry)
    }

    /// Journal reason for [`Self::post_peace_masonry_research`].
    pub(crate) fn post_peace_masonry_research_reason(
        &self,
        g: &Game,
        pid: usize,
    ) -> Option<String> {
        self.post_peace_masonry_research(g, pid)?;
        let (rival, theirs) = self.post_peace_defense_hold_threat(g, pid)?;
        Some(format!(
            "post-peace-masonry: unlock Masonry for Ancient Walls during the 10-turn post-peace defense hold; {} fields {theirs:.0} power vs our {:.0}",
            g.players[rival].civ,
            g.military_power(pid)
        ))
    }

    /// Switch non-essential in-progress research (banking its progress) to the
    /// next legal step toward `masonry` when a post-peace defense hold opens
    /// without Masonry yet, so Ancient Walls can finish before the peace treaty
    /// expires. Never interrupts Archery / essential opening military,
    /// Masonry's prerequisite (`mining`), or a tech finishing within two turns.
    pub(crate) fn post_peace_masonry_research_switch(&self, g: &Game, pid: usize) -> Option<Name> {
        let masonry = self.post_peace_masonry_research(g, pid)?;
        let current = g.players[pid].research.as_deref()?;
        if current == masonry.as_str()
            || self.tech_leads_to(g, current, masonry.as_str())
            || current == "archery"
            || (current == "animal_husbandry"
                && !g.players[pid].techs.contains(&crate::name!("archery")))
            || self.capital_archers_research_goal(g, pid).is_some()
            || self.opening_archery_goal(g, pid).is_some()
        {
            return None;
        }
        let science = Self::war_science_per_turn(g, pid);
        let left = g
            .host_remaining_research_cost(pid, Name::new(current))
            .unwrap_or_else(|| (g.tech_cost(current) - g.players[pid].research_progress).max(0.0));
        if left <= science * POST_PEACE_KEEP_TURNS() {
            return None;
        }
        let step = if g.players[pid].techs.contains(&crate::name!("mining")) {
            masonry
        } else {
            crate::name!("mining")
        };
        if !g.available_techs(pid).contains(&step) {
            return None;
        }
        if g.host_research_quotes.contains_key(&pid)
            && (!g.host_research_prerequisites_revealed(step)
                || g.host_can_research(pid, step) != Some(true)
                || g.host_remaining_research_cost(pid, Name::new(current))
                    .is_none()
                || g.host_remaining_research_cost(pid, step).is_none())
        {
            return None;
        }
        Some(step)
    }

    fn post_peace_head_keeps_over_walls(
        g: &Game,
        pid: usize,
        cid: u32,
        head: &Item,
        n_cities: usize,
    ) -> bool {
        let production = g.city_yields(cid).production.max(0.1);
        let remaining = g.item_remaining_cost_for_city(pid, cid, head);
        if remaining <= production + f64::EPSILON {
            return true;
        }
        let turns = g
            .host_production_turns(cid, head)
            .filter(|t| t.is_finite() && *t > 0.0)
            .unwrap_or(remaining / production);
        match head {
            Item::Building { building } => g.rules.is_wall(*building),
            Item::Unit { unit } if unit == "settler" => {
                n_cities < POST_PEACE_SETTLER_MIN_CITIES() && turns <= POST_PEACE_KEEP_TURNS()
            }
            _ => Self::war_front_defender(g, head) && turns <= POST_PEACE_KEEP_TURNS(),
        }
    }

    fn post_peace_head_keeps_over_defender(
        g: &Game,
        pid: usize,
        cid: u32,
        head: &Item,
        n_cities: usize,
    ) -> bool {
        let production = g.city_yields(cid).production.max(0.1);
        let cost = g.item_cost_for_city(pid, cid, head);
        let invested = g.item_invested_production(cid, head);
        let remaining = (cost - invested).max(0.0);
        if remaining <= production * POST_PEACE_KEEP_TURNS() + f64::EPSILON {
            return true;
        }
        match head {
            Item::Building { building } => {
                g.rules.is_wall(*building) || (cost > 0.0 && invested >= 0.5 * cost)
            }
            Item::District { .. } => cost > 0.0 && invested >= 0.5 * cost,
            Item::Unit { unit } if unit == "settler" => n_cities < POST_PEACE_SETTLER_MIN_CITIES(),
            Item::Unit { unit } => Self::deterrence_land_unit(g, unit),
            _ => false,
        }
    }

    fn post_peace_head_keeps_over_medieval_walls(
        g: &Game,
        pid: usize,
        cid: u32,
        head: &Item,
        n_cities: usize,
    ) -> bool {
        if Self::post_peace_head_keeps_over_walls(g, pid, cid, head, n_cities) {
            return true;
        }
        let prod = g.city_yields(cid).production.max(0.1);
        let mult = g.item_prod_mult(pid, cid, Some(head)).max(0.1);
        let cost = g.item_cost_for_city(pid, cid, head);
        let invested = g.item_invested_production(cid, head);
        let remaining = (cost - invested).max(0.0);
        let turns = g
            .host_production_turns(cid, head)
            .filter(|t| t.is_finite() && *t > 0.0)
            .unwrap_or(remaining / (prod * mult));
        if turns <= POST_PEACE_MEDIEVAL_KEEP_TURNS() + f64::EPSILON {
            return true;
        }
        // Ancient Walls already stand, so never discard substantial invested
        // progress or displace military, economy-critical, or victory builds.
        if cost > 0.0 && invested >= 0.25 * cost {
            return true;
        }
        match head {
            Item::Project { .. } => true,
            Item::District { district, .. } => matches!(
                g.district_family(*district).as_str(),
                "campus"
                    | "theater_square"
                    | "industrial_zone"
                    | "commercial_hub"
                    | "harbor"
                    | "spaceport"
            ),
            Item::Building { building } => matches!(
                building.as_str(),
                "university"
                    | "research_lab"
                    | "art_museum"
                    | "archaeological_museum"
                    | "broadcast_center"
                    | "factory"
                    | "coal_power_plant"
                    | "oil_power_plant"
                    | "nuclear_power_plant"
                    | "stock_exchange"
                    | "seaport"
            ),
            Item::Unit { unit } => {
                Self::deterrence_land_unit(g, unit)
                    || matches!(
                        unit.as_str(),
                        "trader" | "builder" | "archaeologist" | "rock_band" | "naturalist"
                    )
                    || (*unit == "settler" && n_cities < POST_PEACE_SETTLER_MIN_CITIES())
            }
            _ => false,
        }
    }

    /// During an active post-peace defense hold, prioritize finishing Ancient
    /// Walls in unwalled cities, training garrison defenders while our army
    /// lags nearby neighbors, and escalating walled capital/frontier cities to
    /// Medieval Walls once `castles` is known and standing army readiness is
    /// met. Exact no-op outside the hold or on `legacy()`.
    pub(super) fn claim_post_peace_defense_hold(&self, g: &mut Game, pid: usize) {
        let Some((rival, theirs)) = self.post_peace_defense_hold_threat(g, pid) else {
            return;
        };
        let city_ids = g.player_city_ids(pid);
        let n_cities = city_ids.len();
        if n_cities == 0 {
            return;
        }
        let threat_cities: Vec<Pos> = g
            .cities
            .values()
            .filter(|city| {
                city.owner != pid && Self::post_peace_non_allied_major(g, pid, city.owner)
            })
            .map(|city| city.pos)
            .chain(
                g.players[pid]
                    .remembered_cities
                    .values()
                    .filter(|c| Self::post_peace_non_allied_major(g, pid, c.owner))
                    .map(|c| c.pos),
            )
            .collect();

        // Pass 1: Ancient Walls on unwalled cities (capital and frontier first).
        let walls = Item::Building {
            building: crate::name!("walls"),
        };
        let mut wall_builds = city_ids
            .iter()
            .filter(|cid| g.cities[*cid].queue.first() == Some(&walls))
            .count();
        struct WallPick {
            order: (bool, i32, i32, u32),
            invested: bool,
            cid: u32,
        }
        let mut wall_picks: Vec<WallPick> = Vec::new();
        let max_wall_turns = g.standard_duration(POST_PEACE_MAX_WALL_STANDARD_TURNS()) as f64;
        for &cid in &city_ids {
            let city = &g.cities[&cid];
            if g.city_max_wall_hp(city) > 0
                || city.queue.first() == Some(&walls)
                || !g.can_produce(pid, cid, &walls)
            {
                continue;
            }
            let invested = g.item_invested_production(cid, &walls) > 0.0;
            let turns = g
                .host_production_turns(cid, &walls)
                .filter(|t| t.is_finite() && *t > 0.0)
                .unwrap_or_else(|| {
                    g.item_remaining_cost_for_city(pid, cid, &walls)
                        / g.city_yields(cid).production.max(0.1)
                });
            if !invested && turns > max_wall_turns {
                continue;
            }
            if city.queue.first().is_some_and(|head| {
                Self::post_peace_head_keeps_over_walls(g, pid, cid, head, n_cities)
            }) {
                continue;
            }
            let nearest = threat_cities
                .iter()
                .map(|pos| g.wdist(city.pos, *pos))
                .min()
                .unwrap_or(i32::MAX);
            wall_picks.push(WallPick {
                order: (!city.is_capital, nearest, -city.pop, cid),
                invested,
                cid,
            });
        }
        wall_picks.sort_by_key_shared(|pick| pick.order);
        for WallPick { invested, cid, .. } in wall_picks {
            if !invested && wall_builds >= POST_PEACE_WALLS_AT_ONCE() {
                continue;
            }
            let name = g.cities[&cid].name.clone();
            if g.apply(
                pid,
                &Action::Produce {
                    city: cid,
                    item: walls.clone(),
                },
            )
            .is_ok()
            {
                wall_builds += 1;
                think!(
                    self.journal(),
                    Military,
                    Decision,
                    "{name} starts Ancient Walls during post-peace defense hold";
                    "post-peace-defense-hold: {} fields {theirs:.0} power vs our {:.0}; securing walls before expanding",
                    g.players[rival].civ,
                    g.military_power(pid)
                );
            }
        }

        // Pass 2: Garrison / land defenders while army count is below a
        // garrison-per-city plus reserve floor.
        let counts = self.counts(g, pid);
        let garrison_target = n_cities.saturating_add(1);
        if counts.military < garrison_target {
            let mut queued_defenders = city_ids
                .iter()
                .filter(|cid| {
                    matches!(
                        g.cities[*cid].queue.first(),
                        Some(Item::Unit { unit }) if Self::deterrence_land_unit(g, unit)
                    )
                })
                .count();
            if queued_defenders < POST_PEACE_DEFENDERS_AT_ONCE() {
                let max_turns = g.standard_duration(POST_PEACE_MAX_DEFENDER_STANDARD_TURNS()) as f64;
                let discount = g.unit_maintenance_discount(pid);
                let mut defender_picks: Vec<(bool, f64, u32, Item)> = Vec::new();
                for &cid in &city_ids {
                    let city = &g.cities[&cid];
                    if city.queue.first().is_some_and(|head| {
                        Self::post_peace_head_keeps_over_defender(g, pid, cid, head, n_cities)
                    }) {
                        continue;
                    }
                    let has_local_shooter = g.units.values().any(|unit| {
                        unit.owner == pid
                            && g.wdist(unit.pos, city.pos) <= 2
                            && g.rules.units.get(unit.kind).is_some_and(|spec| {
                                spec.class == "military" && spec.has_ranged_attack() && !spec.siege
                            })
                    });
                    let pick = if !has_local_shooter || counts.ranged <= counts.melee {
                        Self::garrison_shooter_for(g, pid, cid)
                            .map(|u| u.to_string())
                            .or_else(|| {
                                self.base.combined_arms_unit(
                                    g,
                                    pid,
                                    cid,
                                    counts.melee,
                                    counts.ranged,
                                )
                            })
                    } else {
                        self.base
                            .combined_arms_unit(g, pid, cid, counts.melee, counts.ranged)
                            .or_else(|| self.base.best_military(g, pid, cid, Some(false)))
                    };
                    let Some(unit) = pick.filter(|u| Self::deterrence_land_unit(g, &Name::new(u)))
                    else {
                        continue;
                    };
                    let item = Item::Unit {
                        unit: Name::new(&unit),
                    };
                    if !g.can_produce(pid, cid, &item) {
                        continue;
                    }
                    let base_upkeep = g
                        .rules
                        .units
                        .get(Name::new(&unit))
                        .map_or(0.0, |spec| spec.maintenance);
                    let net_upkeep = Game::upkeep_after(base_upkeep, discount);
                    if net_upkeep > 0.0
                        && (self.drained(g, pid)
                            || (g.players[pid].gold_per_turn < net_upkeep
                                && g.players[pid].gold < 40.0))
                    {
                        continue;
                    }
                    let turns = g
                        .host_production_turns(cid, &item)
                        .filter(|t| t.is_finite() && *t > 0.0)
                        .unwrap_or_else(|| {
                            g.item_remaining_cost_for_city(pid, cid, &item)
                                / g.city_yields(cid).production.max(0.1)
                        });
                    if turns > max_turns {
                        continue;
                    }
                    defender_picks.push((has_local_shooter, turns, cid, item));
                }
                defender_picks.sort_by_shared(|a, b| {
                    a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.2.cmp(&b.2))
                });
                for (_, turns, cid, item) in defender_picks {
                    if queued_defenders >= POST_PEACE_DEFENDERS_AT_ONCE() {
                        break;
                    }
                    let name = g.cities[&cid].name.clone();
                    if g.apply(
                        pid,
                        &Action::Produce {
                            city: cid,
                            item: item.clone(),
                        },
                    )
                    .is_ok()
                    {
                        queued_defenders += 1;
                        think!(
                            self.journal(),
                            Military,
                            Decision,
                            "{name} trains {} during post-peace defense hold",
                            Self::plain_item(&item);
                            "post-peace-defense-hold: {} fields {theirs:.0} power vs our {:.0}; rebuilding garrisons ({turns:.1} turns)",
                            g.players[rival].civ,
                            g.military_power(pid)
                        );
                    }
                }
            }
            return;
        }

        // Pass 3: Tier-2 Walls (`medieval_walls`) escalation on the capital or
        // directly exposed frontier (non-capital cities only when no second
        // major war is active) once solvent, before `rifling` / Modern era
        // (`Steel` Urban Defenses), `castles` is known, Ancient Walls already
        // stand, standing army readiness is met (`counts.military >=
        // garrison_target`), and the post-peace neighbor holds >= 1.5x power.
        let my_power = g.military_power(pid).max(1.0);
        let own_tech_era = g.players[pid]
            .techs
            .iter()
            .filter_map(|t| g.rules.techs.get(t))
            .map(|spec| spec.era)
            .max()
            .unwrap_or(0);
        if self.drained(g, pid)
            || own_tech_era > POST_PEACE_MEDIEVAL_MAX_PLAYER_ERA()
            || g.players[pid].techs.contains(&crate::name!("rifling"))
            || !g.players[pid].techs.contains(&crate::name!("castles"))
            || theirs < my_power * POST_PEACE_MEDIEVAL_WALLS_RATIO()
        {
            return;
        }
        let at_major_war = g.at_war_with_a_major(pid);
        let medieval_walls = Item::Building {
            building: crate::name!("medieval_walls"),
        };
        let mut tier2_builds = city_ids
            .iter()
            .filter(|cid| g.cities[*cid].queue.first() == Some(&medieval_walls))
            .count();
        let visible = g.player_vision_frame(pid);
        let threat_soldiers: Vec<Pos> = g
            .units
            .values()
            .filter(|unit| {
                unit.owner != pid
                    && Self::post_peace_non_allied_major(g, pid, unit.owner)
                    && g.sees(&visible, unit.pos)
                    && g.unit_visible_to(unit.id, pid)
                    && g.rules.units.get(unit.kind).is_some_and(|spec| {
                        spec.class == "military"
                            && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
                    })
            })
            .map(|unit| unit.pos)
            .collect();
        struct MedievalWallPick {
            order: (bool, i32, i32, u32),
            invested: bool,
            turns: f64,
            cid: u32,
        }
        let mut medieval_picks: Vec<MedievalWallPick> = Vec::new();
        for &cid in &city_ids {
            let city = &g.cities[&cid];
            if !city.buildings.contains(&crate::name!("walls"))
                || city.buildings.contains(&crate::name!("medieval_walls"))
                || city.buildings.contains(&crate::name!("renaissance_walls"))
                || city.queue.first() == Some(&medieval_walls)
                || !g.can_produce(pid, cid, &medieval_walls)
            {
                continue;
            }
            if at_major_war && !city.is_capital {
                continue;
            }
            let nearest = threat_cities
                .iter()
                .map(|pos| g.wdist(city.pos, *pos))
                .min()
                .unwrap_or(i32::MAX);
            let soldier_near = threat_soldiers
                .iter()
                .any(|pos| g.wdist(city.pos, *pos) <= POST_PEACE_SOLDIER_TILES());
            if !city.is_capital && nearest > POST_PEACE_MEDIEVAL_FRONTIER_TILES() && !soldier_near {
                continue;
            }
            let invested = g.item_invested_production(cid, &medieval_walls) > 0.0;
            let turns = g
                .host_production_turns(cid, &medieval_walls)
                .filter(|t| t.is_finite() && *t > 0.0)
                .unwrap_or_else(|| {
                    g.item_remaining_cost_for_city(pid, cid, &medieval_walls)
                        / g.city_yields(cid).production.max(0.1)
                });
            if !invested && turns > POST_PEACE_MAX_MEDIEVAL_WALL_TURNS() {
                continue;
            }
            if city.queue.first().is_some_and(|head| {
                Self::post_peace_head_keeps_over_medieval_walls(g, pid, cid, head, n_cities)
            }) {
                continue;
            }
            medieval_picks.push(MedievalWallPick {
                order: (!city.is_capital, nearest, -city.pop, cid),
                invested,
                turns,
                cid,
            });
        }
        medieval_picks.sort_by_key_shared(|pick| pick.order);
        for MedievalWallPick {
            invested,
            turns,
            cid,
            ..
        } in medieval_picks
        {
            if !invested
                && (tier2_builds >= POST_PEACE_MEDIEVAL_WALLS_AT_ONCE()
                    || wall_builds + tier2_builds >= POST_PEACE_WALLS_AT_ONCE())
            {
                continue;
            }
            let name = g.cities[&cid].name.clone();
            if g.apply(
                pid,
                &Action::Produce {
                    city: cid,
                    item: medieval_walls.clone(),
                },
            )
            .is_ok()
            {
                tier2_builds += 1;
                think!(
                    self.journal(),
                    Military,
                    Decision,
                    "{name} escalates to Medieval Walls during post-peace defense hold";
                    "post-peace-medieval-walls: {} fields {theirs:.0} power ({:.1}x our {:.0}); reinforcing walled frontier ({turns:.1} turns)",
                    g.players[rival].civ,
                    theirs / my_power,
                    g.military_power(pid)
                );
            }
        }
    }
}

#[cfg(test)]
mod tests;
