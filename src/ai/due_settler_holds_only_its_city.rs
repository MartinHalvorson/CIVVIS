//! `due-settler-holds-only-its-city`: a due Settler keeps the queue of the
//! one city that will train it, not of every city that could.
//!
//! The worked-backlog Builder (`builders-cover-the-worked-backlog`, its claim
//! `backlog-builder-takes-the-queue` and `the-worked-backlog-gets-its-builder-first`)
//! stands aside in a city where a Settler is due (`BasicAi::settler_due`). That
//! reads whether the city *could* start a Settler: the empire is short of its
//! city target, no Settler is in flight, the city has two citizens and a site
//! is open. It does not ask which city will train it. While the empire is
//! expanding it is true in every city of two or more citizens, so no city
//! takes the backlog Builder, even the ones that go on to build Walls, a
//! Monument or a soldier instead.
//!
//! **Why (live T11 Deity, 2026-12-05/06).**
//! - In 62 six-player Deity games the seat had no Builder with a charge on 52%
//!   of turns t15-29, 34% of t30-44 and 29% of t45-59. In half of the turns
//!   from t15 to t59 it held fewer than one Builder, in hand or queued, for
//!   every two cities.
//! - It built a median of 9 improvements by t60 across 5 cities, so its cities
//!   had about one Farm, Pasture or Plantation each. 50% of our city-turns from
//!   t40 grew at half speed or less for want of housing, and our cities averaged
//!   4.8 citizens at t75 against the leading rival's 8.0.
//! - `the-worked-backlog-gets-its-builder-first` first fired at a median t44
//!   (quartiles t38-55). A diagnostic build over 20 of those no-Builder turns
//!   (t21-40, at least two cities) found the claim refused on 18. On 6 of them
//!   a Settler was "due" in every city, while one city trained it and the other
//!   built Walls, a Monument, a Gaesatae or nothing: `20261205T214439Z` t37
//!   Kumbi Saleh trains the Settler while Niani (11 Production) stands idle;
//!   `20261206T013347Z` t33 Durocorteron builds Walls; `20261205T073425Z` t25
//!   Thessalonica builds a Monument at 1 Production.
//!
//! **What it does.** With the gene on, a due Settler still holds:
//! - a city whose queue head is a Settler;
//! - and, when no other city has a Settler at its head, the city where it is
//!   due that would finish one first (its current item's turns left plus the
//!   Settler's, for every other city; ties to the lower city id).
//!
//! Every other city is spared: its backlog Builder passes this gate, and every
//! other gate (a siege, a barbarian defender, war, the early Settler floor,
//! the quota, the build-turn cap) still applies. Off, nothing changes.
//!
//! **The trade.** Under a land grab the pipeline can want two walkers at
//! once, and a second city may then be "due" while the first trains its
//! Settler. The gene spares that second city too: it trains at most one
//! backlog Builder (the claim takes one queue a turn and stops once the
//! charges cover the backlog) before a Settler can follow. On the boards
//! above that second city built Walls, a Monument, a Shrine or a soldier, not
//! the second Settler.

use super::*;

impl BasicAi {
    /// Whether a Settler due in `cid` leaves its queue to the backlog Builder:
    /// another city already trains a Settler, or would train the due one
    /// sooner. Always false with the gene off and for a city training one.
    pub(crate) fn due_settler_spares_the_city(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        n_cities: usize,
        settlers: usize,
    ) -> bool {
        if !self.due_settler_holds_only_its_city {
            return false;
        }
        let trains_settler = |city: u32| {
            g.cities.get(&city).is_some_and(|c| {
                matches!(c.queue.first(), Some(Item::Unit { unit }) if *unit == "settler")
            })
        };
        if trains_settler(cid) {
            return false;
        }
        let others: Vec<u32> = g
            .player_city_ids(pid)
            .into_iter()
            .filter(|other| *other != cid)
            .collect();
        if others.iter().any(|other| trains_settler(*other)) {
            return true;
        }
        let settler = Item::Unit {
            unit: crate::name!("settler"),
        };
        let mine = (Self::unit_build_turns(g, pid, cid, "settler"), cid);
        others.into_iter().any(|other| {
            self.settler_due(g, pid, other, n_cities, settlers)
                && g.can_produce(pid, other, &settler)
                && (
                    Self::head_turns_left(g, pid, other)
                        + Self::unit_build_turns(g, pid, other, "settler"),
                    other,
                ) < mine
        })
    }

    /// Turns `cid` still needs to finish its queue head; 0 for an idle
    /// queue. Read from the host's own count when the export carried it.
    fn head_turns_left(g: &Game, pid: usize, cid: u32) -> f64 {
        let Some(item) = g.cities.get(&cid).and_then(|city| city.queue.first()) else {
            return 0.0;
        };
        g.host_production_turns(cid, item)
            .unwrap_or_else(|| {
                (g.item_cost_for_city(pid, cid, item) - g.item_invested_production(cid, item))
                    .max(0.0)
                    / g.city_yields(cid).production.max(0.5)
            })
            .ceil()
            .max(0.0)
    }
}

#[cfg(test)]
#[path = "due_settler_holds_only_its_city_tests.rs"]
mod tests;
