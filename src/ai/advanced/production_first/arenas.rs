//! EXPERIMENT: a city builds the Entertainment Complex and its Arena as soon as
//! they pay for themselves sooner than anything else it could build.
//!
//! [`returns::cheer`] reads the Amenity levels of the standard game and counts the
//! two builds as three Amenities. Under the league's rules a happy city makes 8%
//! more and an ecstatic one 16%, and the two builds bring four, which lifts a city
//! with one or two Amenities to spare by both levels. Here the levels and the
//! Amenities are read off the game's own rules. At a league table of ten our seats
//! had an Arena in 2.2 of 9.2 cities at turn 80, and three Amenities more in every
//! city, given away, won 13.5 more of 100 games.
//!
//! By coin, see `game/exp_gifts.rs`.

use super::returns::{item_return, worth, Return, Works, LEARNING};
use super::ATTACK_MEMORY;
use crate::ai::advanced::{AdvancedAi, GrandStrategy, StrategicPlan};
use crate::ai::BasicAi;
use crate::game::{Action, Game, Item};
use crate::think;

/// The longest payback the two builds may have, in Online turns. City yields grow by
/// some 60% in the twenty turns after turn 80, so they are paid for sooner than that.
const PAID_WITHIN: f64 = 30.0;
/// The last turn they are begun: a league game ends near turn 150.
const LAST_START: u32 = 115;

/// What an Amenity district or building returns in `cid`, by the game's own levels.
/// `None` for any other build, and where no level is reached.
fn amenity_return(g: &Game, pid: usize, cid: u32, item: &Item, learning: f64) -> Option<Return> {
    let arena = crate::name!("arena");
    let (more, then) = match item {
        Item::District { district, pos }
            if g.district_family(*district) == crate::name!("entertainment_complex") =>
        {
            let next = Item::Building { building: arena };
            (
                g.district_amenity(*district, *pos) + g.rules.buildings[&arena].amenity,
                g.item_cost_for_city(pid, cid, &next),
            )
        }
        Item::Building { building } if *building == arena => {
            (g.rules.buildings[building].amenity, 0.0)
        }
        _ => return None,
    };
    let now = g.city_amenity_surplus(&g.cities[&cid]);
    let level = |surplus: i64| {
        let band = g.rules.parameters.happiness_at(surplus);
        band.yield_multiplier().max(0.1)
    };
    let mut yields = g.city_yields(cid);
    // Amenities move growth, not the Food a tile gives.
    yields.food = 0.0;
    let gain = worth(yields, learning) * (level(now + more as i64) / level(now) - 1.0);
    let cost = (g.item_remaining_cost_for_city(pid, cid, item) + then).max(1.0);
    (gain > 0.0).then_some(Return { gain, cost })
}

impl AdvancedAi {
    /// One city a turn, the one whose Complex or Arena pays soonest, idle or over a
    /// head that may wait and that would not pay sooner itself.
    pub(in crate::ai::advanced) fn claim_the_arenas(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) {
        if !g.players[pid].counters.contains_key("exp_arenas")
            || g.turn > LAST_START
            || plan.strategy == GrandStrategy::Recovery
        {
            return;
        }
        let learning = (self.production_first_learning(g, pid)).unwrap_or(LEARNING);
        let mut best: Option<(f64, u32, Item)> = None;
        {
            let _memo = g.query_memo();
            let works = Works::read(g, pid, learning);
            for cid in g.player_city_ids(pid) {
                let city = &g.cities[&cid];
                let hit = city.last_attacked;
                if plan.threatened_city == Some(cid)
                    || (hit > 0 && g.turn.saturating_sub(hit) <= ATTACK_MEMORY)
                {
                    continue;
                }
                let waits = city.queue.first().is_none_or(|head| match head {
                    Item::Project { .. } => true,
                    Item::Unit { unit } if *unit == "settler" => false,
                    // Its Complex or Arena is under way.
                    Item::District { district, .. }
                        if g.district_family(*district)
                            == crate::name!("entertainment_complex") =>
                    {
                        false
                    }
                    Item::Building { building } if *building == crate::name!("arena") => false,
                    _ => Self::duel_bargain_may_displace(g, pid, cid, head),
                });
                if !waits {
                    continue;
                }
                let arena = Item::Building {
                    building: crate::name!("arena"),
                };
                let ours = if g.can_produce(pid, cid, &arena) {
                    Some(arena)
                } else {
                    let family = "entertainment_complex";
                    BasicAi::first_district_item_with_budget(g, pid, cid, family, PAID_WITHIN)
                };
                let Some(ours) = ours else {
                    continue;
                };
                let made = g.city_yields(cid).production;
                let Some(paid) = amenity_return(g, pid, cid, &ours, learning) else {
                    continue;
                };
                let paid = paid.payback(made);
                if paid > PAID_WITHIN || best.as_ref().is_some_and(|(least, ..)| *least <= paid) {
                    continue;
                }
                let sooner = g.producible_items(pid, cid).into_iter().any(|item| {
                    amenity_return(g, pid, cid, &item, learning).is_none()
                        && item_return(g, pid, cid, &item, &works)
                            .is_some_and(|other| other.payback(made) < paid)
                });
                if !sooner {
                    best = Some((paid, cid, ours));
                }
            }
        }
        let Some((paid, city, item)) = best else {
            return;
        };
        let name = g.cities[&city].name.clone();
        let what = Self::plain_item(&item);
        if g.apply(pid, &Action::Produce { city, item }).is_ok() {
            *(g.players[pid].counters)
                .entry("exp_arenas_begun".to_string())
                .or_insert(0) += 1;
            think!(self.journal(), Cities, Decision,
                   "{name} starts {what}";
                   "its Amenities pay for it in {paid:.0} turns, sooner than any other build");
        }
    }
}
