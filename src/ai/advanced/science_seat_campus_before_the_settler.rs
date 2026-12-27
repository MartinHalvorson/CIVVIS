//! `science-seat-campus-before-the-settler`: a Science seat's first Campus
//! goes ahead of the early Settler floor's Settler once two cities stand, on
//! `first-campus-before-the-settler`'s terms.
//!
//! **Why (live T6/T7 Civ VI, 1 CIVVIS seat + 5 Firaxis AI, Online, the 44
//! Emperor, Immortal and Deity Science-seat games of 2026-11-21 20:38Z to
//! 2026-11-23 05:50Z).** Writing landed at a median t31, the first Campus
//! (Seowon and Observatory counted) was placed a median 9.5 turns later and
//! finished 4.5 turns after that, so the wait sat in the claim, not in the
//! build. In 15 of the 44 the first Campus came more than 15 turns after
//! Writing (t54 to t92); those 15 won none, the other 24 won 8 (confounded:
//! the slow 15 also stood at 4 cities at t60 against 6). Over the 1,319
//! city-turns `campus-claims-the-free-slot` journalled a postponed first
//! Campus, the early Settler floor held 542, the most of any claim (backlog
//! Builder 219, bound Granary 195, deterrence 159). It held the first Campus
//! in 39 of the 44 games, a median 9 turns from its first hold to the Campus
//! placed (18 to 57 turns in 12 games), and in 352 of its 563 holds the
//! Campus was 7 turns or less from done.
//!
//! `first-campus-before-the-settler` already answers exactly that hold, but
//! only for a Domination or Score seat; `science-campus-before-repeat-settler`
//! covers the Science seat only while another Settler is already walking and
//! the Campus quotes 5 turns or less against a longer Settler, and it never
//! fired in those 44 games.
//!
//! **The gene.** With the active victory target Science (and the Science
//! victory on), `AdvancedAi::first_campus_before_the_settler_safe` passes
//! as it does for a Domination seat, so the same release and the same hold
//! apply unchanged: no Campus standing, founded or queued anywhere, two
//! cities, no war with a major, no rush, threat, raider or fresh attack, a
//! Campus within 7 Online turns (cost-scaled at other speeds) on the best
//! first-Campus site of the empire, and the Settler keeps its progress. The
//! committed Campus keeps its queue against both Settler claims until a
//! Campus stands. It rides `campus-claims-the-free-slot` (or `-2`).
//!
//! **What it costs.** One Settler, once a game, delayed by at most the
//! Campus's own build (7 Online turns, a median 5), about a third of a city
//! at t60, less when another city trains the Settler meanwhile.
//!
//! **Return to the paid work.** Native Deity Hungary
//! `civvis-t7-20261129T140054Z` put Buda's first Campus down on t42 and
//! correctly released it for a deterrent Archer. On t45 the Archer was
//! finished, Buda already had 9 Production on a five-turn Campus, and
//! a six-turn Settler held the queue. Treat the paid site as the same first
//! Campus, not as proof the empire has one working. It can take back only a
//! slower Settler in a four-city empire. Emergency and finish-now queues
//! keep their priority, and paid Settler work is never thrown away.
//!
//! Grep the journal for `science-seat-campus-before-the-settler:`.

use super::*;

impl AdvancedAi {
    /// Whether this gene lets a Science seat pass
    /// `first_campus_before_the_settler_safe`'s seat test.
    /// Always false with the gene off.
    pub(super) fn science_seat_takes_the_first_campus(&self, g: &Game) -> bool {
        self.science_seat_campus_before_the_settler
            && g.victory_conditions.science
            && self.active_victory_target(g) == Some(VictoryTarget::Science)
    }

    /// The peaceful first-Campus pass may resume its actual paid foundation
    /// after the threat has cleared. This is called only for a Settler head.
    pub(super) fn science_seat_resumes_the_first_campus(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        campus: &Item,
    ) -> bool {
        if !self.science_seat_takes_the_first_campus(g) || !g.can_produce(pid, cid, campus) {
            return false;
        }
        let Item::District { district, pos } = campus else {
            return false;
        };
        let invested = g.item_invested_production(cid, campus);
        if g.district_family(*district) != "campus"
            || !g.map.get(*pos).is_some_and(|tile| {
                tile.owner_city == Some(cid)
                    && tile
                        .district_foundation
                        .is_some_and(|foundation| foundation.district == *district)
            })
            || !invested.is_finite()
            || invested <= 0.0
        {
            return false;
        }
        let cities = g.player_city_ids(pid);
        if cities.len() < 4
            || cities.iter().any(|other| {
                let city = &g.cities[other];
                g.city_has_district_family(city, crate::name!("campus"))
                    || city.queue.iter().any(|item| {
                        (*other != cid || item != campus)
                            && matches!(item, Item::District { district, .. }
                                if g.district_family(*district) == "campus")
                    })
                    || city.owned_tiles.iter().any(|other_pos| {
                        other_pos != pos
                            && g.map.get(*other_pos).is_some_and(|tile| {
                                tile.district_foundation.is_some_and(|foundation| {
                                    g.district_family(foundation.district) == "campus"
                                })
                            })
                    })
            })
        {
            return false;
        }
        let remaining = |item: &Item| {
            g.host_production_turns(cid, item)
                .or_else(|| {
                    // A native menu must quote both items. The simulator
                    // can read its own bank and the item's production rate.
                    if !g.host_observed.is_empty() {
                        return None;
                    }
                    let work = g.item_cost_for_city(pid, cid, item)
                        - g.item_invested_production(cid, item);
                    let rate = g.city_production_for_item(cid, item)
                        * g.item_prod_mult(pid, cid, Some(item));
                    (rate > 0.0).then(|| (work / rate).ceil())
                })
                .filter(|turns| turns.is_finite() && *turns > 0.0)
        };
        let max_finish = 5.0 * g.game_speed.cost_percent() as f64
            / crate::setup::GameSpeed::Online.cost_percent() as f64;
        remaining(campus).is_some_and(|turns| {
            turns <= max_finish
                && remaining(&Self::early_settler_item())
                    .is_some_and(|settler| settler > 2.0 && settler > turns)
        })
    }
}

#[cfg(test)]
mod tests;
