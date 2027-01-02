//! `purchases-and-founds-go-once-a-turn`: a later frame of a host turn does
//! not spend Gold its board has not yet subtracted, nor send again a
//! FOUND_CITY an earlier frame of the turn sent for the same Settler on the
//! same site.
//!
//! A host turn has up to five frames (`CivvisFrames`: a strike or newly
//! revealed ground opens the next), and each frame's board is exported a few
//! hundred milliseconds after the last frame's orders went out, before the
//! host has applied them. A Gold purchase is a request the host applies later
//! (`Base/Assets/UI/StrategicView_MapPlacement.lua`:218
//! `CityManager.CanStartCommand( pSelectedCity, CityCommandTypes.PURCHASE,
//! tParameters, true);`, :242 `CityManager.RequestCommand(pSelectedCity,
//! CityCommandTypes.PURCHASE, tParameters);`, the pair the mod sends for
//! `buy_plot`), and so is founding (`Base/Assets/UI/Panels/UnitPanel.lua`:2636
//! `UnitManager.RequestOperation( pSelectedUnit, UnitOperationTypes.FOUND_CITY
//! );`). The next frame's board still shows the Gold from before the purchase,
//! or the Settler on its site and no city, and the decider decides again from
//! it.
//!
//! **Why (every CIVVIS hot seat seat-game in `~/civvis-civ6-runs/hotseat/`
//! with a `decisions.jsonl`, 283, 2026-11-28; `findings/orders2-log.md`).**
//! - Gold. 46 Gold purchases, all `buy_plot`, were sent in a later frame of a
//!   turn an earlier frame of which had bought. 32 were sent from a board that
//!   showed no less Gold than the board of the last frame that bought: 19
//!   failed `plot_not_owned` (19 of the corpus's 20), 8 bought the same plot
//!   again (graded verified only because the first request had bought it), 2
//!   bought another plot the treasury happened to cover, 3 were never graded.
//!   The 14 sent from a board that showed the Gold spent all took. The owner's
//!   duel `duel-dev-20261129T0248Z` seat p1, turn 13: frame 0 bought (18,11)
//!   for 35 of 39 Gold; frames 1 and 2, opened by a Warrior's strike, read 39
//!   Gold again and each sent `buy_plot (15,8)` for 35; both failed
//!   `plot_not_owned` (`decisions.jsonl`:23-25, `events.jsonl`:520, 548, 564,
//!   610, 615).
//! - FOUND_CITY. 45 of 424 FOUND_CITYs were sent again in a later frame for
//!   the Settler and site an earlier frame of the turn had sent, every one
//!   after the mod had placed that first FOUND (its `found` record). 35 were
//!   refused (`found_refused`, 35 of the corpus's 37), each on the site of the
//!   city the first FOUND founded, and a refusal enters `blocked_city_sites`
//!   for the rest of the game. None founded anything: each Settler was
//!   already spent. The same duel, turn 2: FOUND placed at 03:01:52.693Z,
//!   frame 1's board (.706Z) still `cities: []` with the Settler on (15,11),
//!   FOUND sent again, `found_refused can_start=false` at .732Z
//!   (`events.jsonl`:72, 78, 85).
//!
//! **The rule.** Each frame, after every other filter:
//! - Gold (`buy_plot`, `purchase`): the memory keeps the Gold shown on the
//!   board of the last frame that bought. A later frame whose board shows no
//!   less Gold predates that purchase (none has left the treasury since), and
//!   sends no Gold purchase (`purchase_on_unpaid_board=`); a board that shows
//!   Gold spent buys as it chooses. A purchase the host refuses leaves the
//!   Gold where it was, so the rest of that turn buys nothing and the next
//!   turn's board decides again. The price is not read: a quoted price is
//!   not always what the host takes (`selfplay-duel-20261127T0808Z` p1 turn
//!   75: a Monument quoted 120 Gold, and the treasury fell 95). Faith
//!   purchases (`purchase_faith`) are left alone: one can cost nothing (a
//!   Mosque quoted and bought for 0 Faith, `selfplay-duel-20261127T0654Z` p1
//!   turns 97 and 102, each followed in a later frame by a Builder bought for
//!   Faith that took), so an unchanged stockpile does not say the board
//!   predates a purchase.
//! - FOUND_CITY: dropped when an earlier frame of the turn sent one for the
//!   same Settler on the same site (`attack_once_a_turn`'s memory, a second
//!   one for this verb; `found_sent_this_turn=`). Another site or another
//!   Settler is a new order.
//! - MOVE_TO: the city can appear one frame before its Settler disappears.
//!   In activation-odd5-p5 turn 2, frame 0 founded at (28,26) and frame 1
//!   tried to walk 65536 to (27,26). The host refused it as unit_gone.
//!   Wait for the transition from an empty site to our city before
//!   suppressing the old unit's walk. An unanswered FOUND alone proves nothing.
//!
//! A frame the mod asks twice is the same frame. A new host turn starts both
//! memories again. Off, nothing is read or kept.

use super::*;

/// Whether `order` spends Gold: a plot, or a unit, building or district
/// bought with Gold (a Faith purchase is `purchase_faith`).
fn spends_gold(order: &Order) -> bool {
    matches!(order.kind, "buy_plot" | "purchase")
}

/// How a dropped purchase is named in the reply's note.
fn named(order: &Order) -> String {
    let city = order
        .subject
        .map_or_else(|| "-".to_string(), |city| city.to_string());
    match (order.kind, order.pos) {
        ("buy_plot", Some((x, y))) => format!("buy_plot:{city}@{x},{y}"),
        _ => format!(
            "{}:{city}:{}",
            order.kind,
            order.verb.as_deref().unwrap_or("-")
        ),
    }
}

/// The Gold purchases of one host turn: the last frame that bought and the
/// Gold its board showed.
#[derive(Clone, Default)]
pub(super) struct Purchases {
    turn: Option<u32>,
    bought: Option<(u32, i64)>,
}

impl Purchases {
    /// Whether `state` is a later frame's board from before this turn's last Gold purchase.
    fn unpaid(&self, state: &civvis::mirror::StateSnapshot) -> bool {
        self.turn == Some(state.turn)
            && self
                .bought
                .is_some_and(|(frame, gold)| frame < state.frame && state.gold >= gold)
    }

    /// Drop from `orders` every Gold purchase when `state` is a later frame's
    /// board that shows no less Gold than the board of the last frame that
    /// bought; then, if this frame buys, remember its frame and Gold. Returns
    /// one name per dropped order.
    pub(super) fn keep_paid(
        &mut self,
        orders: &mut Vec<Order>,
        state: &civvis::mirror::StateSnapshot,
    ) -> Vec<String> {
        if self.turn != Some(state.turn) {
            self.turn = Some(state.turn);
            self.bought = None;
        }
        let mut dropped = Vec::new();
        if self.unpaid(state) {
            orders.retain(|order| {
                if !spends_gold(order) {
                    return true;
                }
                dropped.push(named(order));
                false
            });
        }
        if orders.iter().any(spends_gold) {
            self.bought = Some((state.frame, state.gold));
        }
        dropped
    }
}

/// What `purchases-and-founds-go-once-a-turn` remembers of one host turn.
#[derive(Clone, Default)]
pub(super) struct PurchasesAndFounds {
    purchases: Purchases,
    founds: attack_once_a_turn::Attacks,
    pending: Vec<Foundation>,
}

/// A FOUND_CITY sent on a board with no city at the site.
#[derive(Clone)]
struct Foundation {
    turn: u32,
    frame: u32,
    settler: i64,
    site: (i32, i32),
}

impl PurchasesAndFounds {
    /// Whether `keep` drops this frame's Gold purchases. Never with the gene off.
    pub(super) fn unpaid(&self, state: &civvis::mirror::StateSnapshot) -> bool {
        self.purchases.unpaid(state)
    }

    /// City and unit ids can coincide. Match the unit at its site and
    /// leave city orders (including the first production) alone.
    pub(super) fn drop_spent_settlers(
        &self,
        orders: &mut Vec<Order>,
        state: &civvis::mirror::StateSnapshot,
    ) -> Vec<String> {
        let mut dropped = Vec::new();
        for found in &self.pending {
            let (x, y) = found.site;
            if found.turn != state.turn
                || found.frame >= state.frame
                || !state.cities.iter().any(|c| (c.x, c.y) == found.site)
                || !state.units.iter().any(|u| {
                    u.id == found.settler && u.kind == "UNIT_SETTLER" && (u.x, u.y) == found.site
                })
            {
                continue;
            }
            orders.retain(|order| {
                let spent = order.kind == "unit"
                    && order.subject == Some(found.settler)
                    && order.verb.as_deref() == Some("MOVE_TO");
                if spent {
                    dropped.push(format!("{}@{x},{y}", found.settler));
                }
                !spent
            });
        }
        dropped
    }

    /// Apply both rules to one frame's `orders`. Returns the dropped Gold
    /// purchases and the dropped FOUND_CITYs (`settler@x,y`).
    pub(super) fn keep(
        &mut self,
        orders: &mut Vec<Order>,
        state: &civvis::mirror::StateSnapshot,
    ) -> (Vec<String>, Vec<String>) {
        let purchases = self.purchases.keep_paid(orders, state);
        let founds =
            self.founds
                .keep_once_of("FOUND_CITY", orders, state.turn, state.frame, |_| false);
        self.pending
            .retain(|f| f.turn == state.turn && f.frame != state.frame);
        for order in orders.iter() {
            let ("unit", Some("FOUND_CITY"), Some(settler), Some(site)) =
                (order.kind, order.verb.as_deref(), order.subject, order.pos)
            else {
                continue;
            };
            if !state.cities.iter().any(|c| (c.x, c.y) == site) {
                self.pending.push(Foundation {
                    turn: state.turn,
                    frame: state.frame,
                    settler,
                    site,
                });
            }
        }
        (purchases, founds)
    }
}

#[cfg(test)]
#[path = "purchases_and_founds_once_a_turn/tests.rs"]
mod tests;
