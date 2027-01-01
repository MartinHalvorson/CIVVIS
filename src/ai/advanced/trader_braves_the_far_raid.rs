//! `trader-braves-the-far-raid`: the Trader for an empty trade route slot
//! (`trader-fills-the-idle-route`'s claim and `gold-buys-the-idle-trader`'s
//! purchase) reads only the barbarians that can reach its origin city this
//! turn, not the whole home ring.
//!
//! ## What held the slot (live T11, Lv 8, 2026-12-05/06)
//!
//! - Foreign Trade opens the first route slot at a median turn 19 and the
//!   first route starts at a median turn 47. Before that route, 103 games
//!   stood a median 26 turns (q3 50) with a slot empty and no Trader
//!   anywhere: on the field, or in training. On 91% of the empty-slot turns
//!   to t100 we owned no Trader to send.
//! - It was not the queue. On 80% of those turns some city could finish a
//!   Trader in 3 turns (the host's quote; it costs 23 Production at Online)
//!   with an idle or deferrable head, yet `trader-fills-the-idle-route`
//!   claimed on 156 of about 2,700.
//! - A diagnostic build replayed 19 of those boards. On 11 the origin test,
//!   `BasicAi::safe_trade_origin_for_controller`, refused every city that
//!   could otherwise claim (on 8, every city): its local barbarian alarm (a
//!   camp within [`crate::ai::BARBARIAN_TRADE_RISK_RADIUS`] tiles, or a
//!   raider within [`crate::ai::HOME_THREAT_RADIUS`]) or its pressure (a
//!   raider within six or a camp within nine). Each refused city had a route
//!   destination and a Trader in 2 to 10 turns. Two claimed, two had no
//!   empty slot by the mirror's count, and the rest were held by a kept head
//!   (a Granary, Walls, the early Settler floor). What tripped the alarm, in
//!   the state frames: two barbarian Scouts 3 to 6 tiles out (`113752Z` t28;
//!   the mirror never fills the simulator's Scout table,
//!   `Game::barb_scout_homes`, so a live Scout counts as a raider), a
//!   Quadrireme 6 tiles out at sea (`081625Z` Paris t50), camps 5 to 9 tiles
//!   away (`174336Z` t52, `113752Z`). `062200Z` held its slot empty from t12
//!   to t154 and never claimed a Trader once.
//! - A route of the time pays its origin about 3 Food and Production
//!   (domestic, median) or about 6 Gold and more (foreign) every turn, and
//!   lays a road. The journals of these games record no plundered route.
//!
//! ## What the gene does
//!
//! For those two writers only, an origin is safe unless a barbarian soldier
//! that is not recon stands within [`FAR_RAID_UNIT_TILES`] tiles of it or a
//! barbarian camp within [`FAR_RAID_CAMP_TILES`] tiles. It must still be our
//! city with a route to lay. A barbarian Scout reports to its camp and does
//! not raid, so it counts only when it is adjacent. The unit pass already
//! starts a route from a Trader standing in its origin whatever the alarm
//! (`advanced/units.rs`, `BasicAi::trader_step`), so a Trader trained or
//! bought there leaves on its route the turn it appears. The other Trader
//! writers (`BasicAi::pick_item`, the solvency reservation, the Commercial
//! Hub's Trader) keep the old test.
//!
//! A real raid still holds the slot. In `165523Z` t29, Beijing had a
//! Warrior two tiles away and an Archer at three, and Handan an Archer and
//! two Warriors at two; neither city trains a Trader under the gene. Off,
//! both writers ask the old test.
//!
//! Grep the journal for `trader-braves-the-far-raid:`.

use super::*;

/// A barbarian soldier this close to the origin holds its Trader: it can
/// reach the city and the first tiles of any route next turn.
pub(crate) const FAR_RAID_UNIT_TILES: i32 = 3;

/// A barbarian camp this close holds the Trader too: a raider it spawns is
/// at the gates in a turn.
pub(crate) const FAR_RAID_CAMP_TILES: i32 = 3;

/// A barbarian Scout counts only when it stands next to the city.
const FAR_RAID_SCOUT_TILES: i32 = 1;

impl AdvancedAi {
    /// Whether `cid` may train or buy the Trader for an empty route slot.
    /// Off: `BasicAi::safe_trade_origin_for_controller`, unchanged. On: our
    /// city, a route to lay, and no barbarian soldier or camp in reach (see
    /// the module).
    pub(super) fn idle_route_origin_safe(&self, g: &Game, pid: usize, cid: u32) -> bool {
        if !self.trader_braves_the_far_raid {
            return self.base.safe_trade_origin_for_controller(g, pid, cid);
        }
        let Some(city) = g.cities.get(&cid).filter(|city| city.owner == pid) else {
            return false;
        };
        if g.trade_route_destinations(pid, cid).next().is_none() {
            return false;
        }
        if self.plays_planning_rules()
            && Self::war_army_holds_the_trader(g, pid, city.pos).is_some()
        {
            return false;
        }
        if g.barb_pid.is_none() {
            return true;
        }
        Self::far_raid_holds_the_trader(g, city.pos).is_none()
    }

    /// Visible hostile non-barbarian major/minor military units within 1-turn
    /// interception reach of `at` (`FAR_RAID_UNIT_TILES` for fighters,
    /// `FAR_RAID_SCOUT_TILES` for recon) hold idle-slot Trader training/buying
    /// in besieged frontline cities so a safe rear city supplies the Trader.
    pub(super) fn war_army_holds_the_trader(g: &Game, pid: usize, at: Pos) -> Option<String> {
        g.units
            .values()
            .filter(|unit| {
                unit.owner != pid
                    && unit.hp > 0
                    && Some(unit.owner) != g.barb_pid
                    && g.players
                        .get(unit.owner)
                        .is_some_and(|p| p.alive && !p.is_free_city)
                    && g.is_at_war(pid, unit.owner)
                    && g.unit_visible_to(unit.id, pid)
            })
            .filter_map(|unit| {
                let spec = g.rules.units.get(unit.kind)?;
                if spec.class != "military"
                    || !spec.domain.as_deref().is_none_or(|d| d == "land")
                    || g.is_embarked(unit)
                {
                    return None;
                }
                let reach = if spec.promotion_class == "recon" {
                    FAR_RAID_SCOUT_TILES
                } else {
                    FAR_RAID_UNIT_TILES
                };
                let distance = g.wdist(unit.pos, at);
                (distance <= reach).then_some((distance, unit.id, unit.kind))
            })
            .min_by_key(|(distance, id, _)| (*distance, *id))
            .map(|(distance, _, kind)| {
                format!(
                    "an enemy {} {distance} tiles away",
                    crate::reasoning::plain(kind.as_str())
                )
            })
    }

    /// The nearest barbarian threat that holds a Trader at `at`, as the
    /// journal names it: a camp within [`FAR_RAID_CAMP_TILES`], a soldier
    /// within [`FAR_RAID_UNIT_TILES`], a Scout next to the city. `None` when
    /// the origin is clear.
    pub(super) fn far_raid_holds_the_trader(g: &Game, at: Pos) -> Option<String> {
        if let Some(camp) = g
            .barb_camps
            .keys()
            .filter(|camp| g.wdist(**camp, at) <= FAR_RAID_CAMP_TILES)
            .min_by_key(|camp| (g.wdist(**camp, at), **camp))
        {
            return Some(format!("a camp {} tiles away", g.wdist(*camp, at)));
        }
        g.units
            .values()
            .filter(|unit| Some(unit.owner) == g.barb_pid && unit.hp > 0)
            .filter_map(|unit| {
                let spec = g.rules.units.get(unit.kind)?;
                if spec.class != "military" {
                    return None;
                }
                let reach = if spec.promotion_class == "recon" {
                    FAR_RAID_SCOUT_TILES
                } else {
                    FAR_RAID_UNIT_TILES
                };
                let distance = g.wdist(unit.pos, at);
                (distance <= reach).then_some((distance, unit.id, unit.kind))
            })
            .min_by_key(|(distance, id, _)| (*distance, *id))
            .map(|(distance, _, kind)| {
                format!(
                    "a {} {distance} tiles away",
                    crate::reasoning::plain(kind.as_str())
                )
            })
    }

    /// Journal a Trader the gene let `cid` train or buy: one the old origin
    /// test would have refused. Nothing with the gene off or when the old
    /// test agrees.
    pub(super) fn explain_far_raid_trader(&self, g: &Game, pid: usize, cid: u32, how: &str) {
        if !self.trader_braves_the_far_raid
            || self.base.safe_trade_origin_for_controller(g, pid, cid)
        {
            return;
        }
        let Some(city) = g.cities.get(&cid) else {
            return;
        };
        let camps = g
            .barb_camps
            .keys()
            .filter(|camp| g.wdist(**camp, city.pos) <= crate::ai::HOME_CAMP_RADIUS)
            .count();
        let raiders = g
            .units
            .values()
            .filter(|unit| {
                Some(unit.owner) == g.barb_pid
                    && unit.hp > 0
                    && g.rules
                        .units
                        .get(unit.kind)
                        .is_some_and(|spec| spec.class == "military")
                    && g.wdist(unit.pos, city.pos) <= crate::ai::HOME_THREAT_RADIUS
            })
            .count();
        think!(self.journal(), Economy, Decision,
            "{} {how} a Trader past the far raid", city.name;
            "trader-braves-the-far-raid: the home ring holds {raiders} barbarian soldier(s) within \
             {} tiles and {camps} camp(s) within {}, none within {FAR_RAID_UNIT_TILES}",
            crate::ai::HOME_THREAT_RADIUS, crate::ai::HOME_CAMP_RADIUS);
    }
}
