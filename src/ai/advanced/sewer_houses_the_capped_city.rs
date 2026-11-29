//! `sewer-houses-the-capped-city`: after Sanitation, every city of ours that
//! grows at half its rate or worse for want of housing (headroom under 2),
//! still has the Food to grow (a surplus of [`CAPPED_SEWER_MIN_SURPLUS`] or
//! more, so the housing turns into citizens), holds
//! [`CAPPED_SEWER_MIN_POP`] or more citizens and has no Sewer, puts its legal
//! Sewer (+2 Housing in the City Center) at the head of its queue, over an
//! idle queue or a deferrable head, when it finishes within
//! [`CAPPED_SEWER_MAX_STANDARD`] standard turns. Every such city claims in
//! the same turn, Campus cities first, then the most capped: the Sewer is the
//! cheapest housing left in the game and takes no district slot. A threatened
//! or freshly attacked city, an idle city with a Settler due, the early
//! Settler floor's city and a treasury in recovery keep their queues, and so
//! does any head `capped_aqueduct_may_defer` keeps (the Campus, Library,
//! University, Holy Site, Theater Square, Industrial Zone, Walls, Granary,
//! Monument, Amphitheater, a wonder, a project, a Settler, Builder or Trader,
//! a soldier at war with a major, anything finishing this turn), any other
//! Campus building (a Research Lab, a civilization's own), a power plant (it
//! powers the Research Labs) and a Spaceport (the Campus and launch lanes'
//! own order), or another claim holds (the Granary, the deterrent, the
//! Trader, the backlog Builder, the Aqueduct, the Neighborhood, a queued wall
//! breaker). The displaced item keeps its progress.
//!
//! **Why (GROWTH lane, 38 live Deity science-lane games of 2026-11-22..28,
//! their `events.jsonl` state frames).** From turn 50 to 150 the seat's
//! cities grew at half rate or worse for want of housing on 13,262 of about
//! 28,000 city-turns past their first ten; on those turns the median Food
//! surplus was 5 (8 at turns 100-150), so the cap, not the Food, held them.
//! Re-simulated from each board's own surplus and multipliers, the housing
//! cap alone costs a median 9 citizens at turn 100 and 16 at turn 150 (the
//! empire held 57 and 92). At turns 100-150 the Sewer was in the host's
//! `buildable` list on 4,169 of the 8,231 capped city-turns (51%) and in
//! production on 28 of them; of 327 cities that first could build one while
//! capped, 189 never did (a median 59 turns of game left). The three cities
//! with the most Science were capped on 54% of their boards at turn 125 and
//! the Sewer was buildable in 53% of them, built in 5%; at turn 150 their
//! median city held 12 citizens against housing 13, short of the 15 that
//! switch Rationalism's Campus bonus on. Nothing claims it: the generic
//! scorer prices housing at `22 + 18 x need` a point, under any Campus or
//! commerce building, and no claim names the Sewer
//! (`aqueduct-claims-the-capped-queue` and
//! `neighborhood-houses-the-capped-city` are the only housing claims).
//!
//! The claim runs right after `neighborhood-houses-the-capped-city`, so the
//! Settler, the Granary, the deterrent, the Trader, the backlog Builder, the
//! Aqueduct and the Neighborhood keep their order. The routine claims after
//! it (the Campus building claim among them) may still put their own item
//! over a claimed Sewer; the delegated governor's rescoring leaves it alone
//! ([`AdvancedAi::capped_sewer_holds`]). Off, nothing runs.

use super::*;
use crate::shared_sort::SharedSort;

/// The longest the claimed Sewer may take, in standard turns (12 at Online):
/// it costs 200 standard Production, about four turns in a city of 25.
pub(crate) const CAPPED_SEWER_MAX_STANDARD: u32 = 24;

/// The smallest city the claim builds for: below it the city's next citizens
/// come from its first improvements, not from its City Center.
pub(crate) const CAPPED_SEWER_MIN_POP: i32 = 4;

/// The Food surplus (Food less two a citizen) under which the claim leaves
/// the city alone: there the city cannot use more housing soon, and its
/// queue is better spent on what it builds.
pub(crate) const CAPPED_SEWER_MIN_SURPLUS: f64 = 2.0;

/// Housing headroom under which the host halves growth or worse
/// (`Game::housing_growth_mult`: 2 or more grows at full rate).
const CAPPED_SEWER_HEADROOM: f64 = 2.0;

/// The Sewer a city would claim: the item, its turns, the city's housing
/// headroom, and whether it holds a Campus.
pub(crate) struct CappedSewer {
    pub item: Item,
    pub turns: f64,
    pub headroom: f64,
    pub campus: bool,
}

impl AdvancedAi {
    /// Whether `item` is a Sewer (or a civilization's own).
    fn is_sewer(g: &Game, item: &Item) -> bool {
        matches!(item, Item::Building { building }
            if g.building_is_family(building, crate::name!("sewer")))
    }

    /// Whether the claim may put the Sewer over `item`: what
    /// `capped_aqueduct_may_defer` allows, less any Campus building, power
    /// plant or Spaceport.
    fn capped_sewer_may_defer(
        g: &Game,
        pid: usize,
        cid: u32,
        item: &Item,
        at_major_war: bool,
    ) -> bool {
        let kept = match item {
            Item::Building { building } => {
                building.as_str().contains("power_plant")
                    || g.rules.buildings.get(building).is_some_and(|spec| {
                        spec.district.is_some_and(|district| {
                            g.district_family(district) == crate::name!("campus")
                        })
                    })
            }
            Item::District { district, .. } => {
                g.district_family(*district) == crate::name!("spaceport")
            }
            _ => false,
        };
        !kept && Self::capped_aqueduct_may_defer(g, pid, cid, item, at_major_war)
    }

    /// A treasury the governor would spend on recovery first: a deficit with
    /// under the recovery reserve in hand. The Sewer's upkeep waits.
    fn capped_sewer_treasury_short(g: &Game, pid: usize) -> bool {
        g.players[pid].gold_per_turn < -0.5
            && g.players[pid].gold < 100.0 + 25.0 * g.player_city_ids(pid).len() as f64
    }

    /// The Sewer `cid` would claim: an unthreatened city of
    /// [`CAPPED_SEWER_MIN_POP`] or more with housing headroom under 2, a Food
    /// surplus of [`CAPPED_SEWER_MIN_SURPLUS`] or more and a legal Sewer that
    /// finishes in time. `None` with the gene off.
    pub(super) fn capped_sewer_item(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
    ) -> Option<CappedSewer> {
        if !self.sewer_houses_the_capped_city {
            return None;
        }
        let city = g.cities.get(&cid)?;
        if city.owner != pid
            || plan.threatened_city == Some(cid)
            || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4)
            || city.pop < CAPPED_SEWER_MIN_POP
        {
            return None;
        }
        let headroom = g.city_housing_headroom(city);
        if headroom >= CAPPED_SEWER_HEADROOM {
            return None;
        }
        let surplus = g.city_yields(cid).food - 2.0 * city.pop as f64;
        if surplus < CAPPED_SEWER_MIN_SURPLUS {
            return None;
        }
        let item = BasicAi::civ_building(g, pid, cid, "sewer")?;
        let production = g.city_yields(cid).production;
        let turns = g.host_production_turns(cid, &item).unwrap_or_else(|| {
            let remaining =
                g.item_cost_for_city(pid, cid, &item) - g.item_invested_production(cid, &item);
            remaining.max(0.0) / production.max(0.5)
        });
        if turns > g.standard_duration(CAPPED_SEWER_MAX_STANDARD) as f64 {
            return None;
        }
        let campus = g.city_has_district_family(city, crate::name!("campus"));
        Some(CappedSewer {
            item,
            turns,
            headroom,
            campus,
        })
    }

    /// Whether `item` at the head of `cid` is a Sewer this gene would still
    /// claim there: the delegated governor's rescoring leaves it alone.
    /// Always false with the gene off.
    pub(super) fn capped_sewer_holds(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
        item: &Item,
    ) -> bool {
        Self::is_sewer(g, item)
            && self
                .capped_sewer_item(g, pid, cid, plan)
                .is_some_and(|claim| claim.item == *item)
    }

    /// See the module: every capped city with the Food to grow puts its Sewer
    /// at the head of its queue, idle or over a deferrable item, Campus
    /// cities first. Exact no-op with the gene off.
    pub(super) fn claim_capped_sewers(&self, g: &mut Game, pid: usize, plan: &StrategicPlan) {
        if !self.sewer_houses_the_capped_city || Self::capped_sewer_treasury_short(g, pid) {
            return;
        }
        let city_ids = g.player_city_ids(pid);
        let n_cities = city_ids.len();
        let at_major_war = g.players.iter().any(|other| {
            other.id != pid
                && other.alive
                && !other.is_barbarian
                && !other.is_minor
                && g.is_at_war(pid, other.id)
        });
        let settlers = self.counts(g, pid).settlers;
        let mut claims: Vec<(bool, f64, f64, u32, Item)> = Vec::new();
        for cid in city_ids {
            // `rear-cities-grow-through-the-war-hold`: under the war's hold,
            // only a rear city. Always open while the gene is off.
            if !self.claim_open_behind_the_front(cid) {
                continue;
            }
            let Some(claim) = self.capped_sewer_item(g, pid, cid, plan) else {
                continue;
            };
            if self.early_settler_floor_holds(g, pid, cid, plan) {
                continue;
            }
            match g.cities[&cid].queue.first() {
                Some(item) => {
                    if Self::is_sewer(g, item)
                        || self.deterrence_unit_holds(g, pid, item)
                        || self.bound_granary_holds(g, pid, cid, plan, item)
                        || self.idle_route_trader_holds(g, pid, cid, plan, item)
                        || self.backlog_builder_holds(g, pid, cid, plan, item)
                        || self.capped_aqueduct_holds(g, pid, cid, plan, item)
                        || self.capped_neighborhood_holds(g, pid, cid, plan, item)
                        || Self::queued_wall_breaker(g, item)
                        || !Self::capped_sewer_may_defer(g, pid, cid, item, at_major_war)
                    {
                        continue;
                    }
                }
                // An idle city with a Settler due leaves its queue to the
                // Settler step: the Settler relieves the housing too.
                None => {
                    if self.base.settler_due(g, pid, cid, n_cities, settlers) {
                        continue;
                    }
                }
            }
            claims.push((claim.campus, claim.headroom, claim.turns, cid, claim.item));
        }
        // Campus cities first (their citizens are Science, and fifteen of
        // them switch Rationalism on); then the most capped; then the
        // quickest; then the lowest id, so the order is deterministic.
        claims.sort_by_shared(|left, right| {
            right
                .0
                .cmp(&left.0)
                .then(left.1.total_cmp(&right.1))
                .then(left.2.total_cmp(&right.2))
                .then(left.3.cmp(&right.3))
        });
        for (campus, headroom, turns, cid, item) in claims {
            let head = g.cities[&cid].queue.first().cloned();
            let (name, pop, cap, surplus) = {
                let city = &g.cities[&cid];
                (
                    city.name.clone(),
                    city.pop,
                    g.city_housing(city),
                    g.city_yields(cid).food - 2.0 * city.pop as f64,
                )
            };
            if g.apply(pid, &Action::Produce { city: cid, item }).is_ok() {
                think!(self.journal(), Cities, Decision,
                       "{name} builds its Sewer";
                       "sewer-houses-the-capped-city: population {pop} against housing {cap:.0}, \
                        growth x{}, Food surplus {surplus:.0}{}; {turns:.1} turns, ahead of {}",
                       Game::housing_growth_mult(headroom),
                       if campus { ", a Campus city" } else { "" },
                       head.map_or_else(|| "an idle queue".to_string(), |item| format!(
                           "{} (it keeps its progress)", Self::plain_item(&item))));
            }
        }
    }
}

#[cfg(test)]
mod tests;
