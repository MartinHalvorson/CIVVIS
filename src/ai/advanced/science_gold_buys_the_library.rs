//! `science-gold-buys-the-library`: on a Science seat the treasury buys a
//! standing Campus's next building (the Library, else the University, else
//! the Research Lab, or the civilization's replacement) the turn the host
//! sells it, keeping the defence floors in the bank (the upkeep and war
//! floors, a deficit's cover, the threatened-city and watched-capital
//! reserves, and one emergency defender while a major is at war with us).
//! One purchase a turn.
//!
//! **Why (live Deity, 6-player Continents, Online, the 38 Science-lane games
//! of 2026-11-23..28 with full event logs).** Gold bought 202 Traders, 82
//! Water Mills, 81 Monuments, 76 Builders, 45 Sewers, 38 Amphitheaters, 28
//! Granaries and about 90 soldiers, and 22 Campus buildings (17 Libraries,
//! 4 Universities, 1 Research Lab). The host offered a Library the treasury
//! could pay for on 1,189 city-turns, a University on 459 and a Research
//! Lab on 64 (the state frame's `purchasable` list holds only what the
//! treasury can buy now). A Library sells for 180 Gold at Online, a
//! University for 500 and a Research Lab for 880. The treasury held a median
//! 166 Gold at t100, 316 at t125 and 486 at t150. The ordinary purchase pass
//! (`advanced_gold_spending`) keeps a reserve of 250 Gold plus 50 (Science)
//! or 75 (Expansion) a city, more than the seat holds before t150 with eight
//! cities, so it never reached the Campus buildings; what bought was the
//! targeted lanes (the idle route's Trader, the backlog Builder, the young
//! empire's Monument, the production tile), which keep only the upkeep floor
//! and the watched capital's reserve. Replayed on 16 boards where a Library
//! or University was for sale and the treasury held 450 Gold or more, a first
//! build of this gene that also kept one emergency defender's price at peace
//! (360 Gold by the Medieval era) bought nothing: the production tile spent
//! the Gold below it. With the floor below, replayed on 20 boards (each
//! game's first board from t40 with a Library or University for sale and 250
//! Gold or more) it bought a Library on 10, keeping 75 to 133 Gold
//! (`docs/gene_screens/fires/science-gold-buys-the-library.action-pairs.json`).
//!
//! **The rule.** While the active victory target is Science, no city of ours
//! is the plan's threatened city and no city-saving or surprise-defence
//! purchase took the turn (the caller runs inside that guard): of every city
//! of ours not attacked within [`SCIENCE_LIBRARY_ATTACK_MEMORY`] turns whose
//! standing Campus can build its next building, the treasury buys the one
//! of lowest rank (Library, University, Research Lab), then the one its city
//! would take longest to build, then the lowest id, at the host's quote, when
//! it leaves at least [`AdvancedAi::science_library_gold_floor`] in the bank:
//! `DEFICIT_COVER_TURNS` turns of a deficit, plus one emergency defender at
//! today's price while a major is at war with us (the `treasury-at-work-2`
//! reserve), never below the held upgrade bills
//! (`purchase_upkeep_floor`) or the threatened-city reserve,
//! plus the watched capital's missing defenders. The city-saving lanes run
//! before it and can spend all of it. A building its city
//! finishes within [`SCIENCE_LIBRARY_MIN_TURNS`] turns is left to the city.
//! The bought building's production progress is cleared as the host does.
//! Gold only: Faith buys no Campus building in these logs (the frames'
//! Faith prices name Rock Bands, Walls, Monuments, Granaries, Sewers, Water
//! Mills, Builders and Naturalists).
//!
//! It runs in the purchase phase after the city-saving purchases, the
//! breakers and the opening Builder, and ahead of the production tile, the
//! idle route's Trader and the backlog Builder, so those spend what it
//! leaves. Off, nothing runs.
//!
//! Grep the journal for `science-gold-buys-the-library:`.

use super::campus_building_claims_the_queue::campus_building_rank;
use super::gold_and_cards::{working_treasury_reserve_from, FALLBACK_DEFENDER_PRICE};
use super::*;

/// A city attacked within this many turns is not where Gold goes into
/// science: its defenders are what it needs.
pub(crate) const SCIENCE_LIBRARY_ATTACK_MEMORY: u32 = 4;

/// A Campus building its own city finishes within this many turns is not
/// bought: the Gold would buy a turn or two.
pub(crate) const SCIENCE_LIBRARY_MIN_TURNS: f64 = 2.0;

/// A candidate: (rank, turns left as a negative key, city), the building,
/// its price and the turns its city would take.
type LibraryPick = ((u8, i64, u32), Name, f64, f64);

impl AdvancedAi {
    /// The Gold the purchase leaves in the bank: a deficit's cover plus, while
    /// a major is at war with us, one emergency defender at today's price;
    /// never below the upkeep floor or the threatened-city reserve; plus the
    /// watched capital's missing defenders.
    pub(super) fn science_library_gold_floor(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> f64 {
        let at_major_war = g.at_war_with_a_major(pid);
        let defender = if at_major_war {
            self.emergency_defender_price(g, pid)
                .unwrap_or_else(|| g.game_speed.scale(FALLBACK_DEFENDER_PRICE))
        } else {
            0.0
        };
        let working = working_treasury_reserve_from(defender, g.players[pid].gold_per_turn);
        self.reserve_for_the_threatened_city(
            g,
            pid,
            plan,
            self.purchase_upkeep_floor(g, pid, working),
        ) + self.watched_capital_defender_reserve(g, pid)
    }

    /// The Campus building the gene would buy, its city and its price:
    /// `None` with the gene off, on another target, while a city of ours is
    /// threatened, or when nothing qualifies.
    pub(super) fn science_library_purchase_pick(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> Option<(u32, Name, f64, f64)> {
        let all_lanes = self.every_lane_gold_buys_key_buildings;
        if !self.science_gold_buys_the_library
            || self.base.minor
            || self.base.barb
            || (!all_lanes && self.active_victory_target(g) != Some(VictoryTarget::Science))
            || plan.threatened_city.is_some()
        {
            return None;
        }
        // One memo for the whole sweep; see `Game::query_memo`.
        let _memo = g.query_memo();
        let budget = g.players[pid].gold - self.science_library_gold_floor(g, pid, plan);
        if budget <= 0.0 {
            return None;
        }
        // (rank, turns left as a negative key, city) -> the lowest wins.
        let mut best: Option<LibraryPick> = None;
        let all_lane_ladder: &[(u8, &str)] = &[
            (0, "lighthouse"),
            (0, "market"),
            (1, "workshop"),
            (2, "library"),
            (3, "university"),
            (4, "research_lab"),
            (5, "factory"),
        ];
        for cid in g.player_city_ids(pid) {
            let city = &g.cities[&cid];
            if city.owner != pid
                || (city.last_attacked > 0
                    && g.turn.saturating_sub(city.last_attacked) <= SCIENCE_LIBRARY_ATTACK_MEMORY)
            {
                continue;
            }
            if all_lanes {
                for &(rank, family) in all_lane_ladder {
                    let Some(item) = BasicAi::civ_building(g, pid, cid, family) else {
                        continue;
                    };
                    let Item::Building { building } = &item else {
                        continue;
                    };
                    let building = *building;
                    let Some(price) = g.building_gold_purchase_cost(pid, cid, building.as_str())
                    else {
                        continue;
                    };
                    if !price.is_finite() || price <= 0.0 || price > budget + 1e-9 {
                        continue;
                    }
                    let remaining = g.item_cost_for_city(pid, cid, &item)
                        - g.item_invested_production(cid, &item);
                    let turns = remaining.max(0.0) / g.city_yields(cid).production.max(0.5);
                    if turns <= SCIENCE_LIBRARY_MIN_TURNS {
                        continue;
                    }
                    let key = (rank, -((turns * 100.0).round() as i64), cid);
                    if best.as_ref().is_none_or(|(old, ..)| key < *old) {
                        best = Some((key, building, price, turns));
                    }
                }
                continue;
            }
            if !g.city_has_district_family(city, crate::name!("campus")) {
                continue;
            }
            let Some(item) = ["library", "university", "research_lab"]
                .into_iter()
                .find_map(|family| BasicAi::civ_building(g, pid, cid, family))
            else {
                continue;
            };
            let Item::Building { building } = &item else {
                continue;
            };
            let building = *building;
            let Some(rank) = campus_building_rank(g, &item) else {
                continue;
            };
            let Some(price) = g.building_gold_purchase_cost(pid, cid, building.as_str()) else {
                continue;
            };
            if !price.is_finite() || price <= 0.0 || price > budget + 1e-9 {
                continue;
            }
            let remaining =
                g.item_cost_for_city(pid, cid, &item) - g.item_invested_production(cid, &item);
            let turns = remaining.max(0.0) / g.city_yields(cid).production.max(0.5);
            if turns <= SCIENCE_LIBRARY_MIN_TURNS {
                continue;
            }
            let key = (rank, -((turns * 100.0).round() as i64), cid);
            if best.as_ref().is_none_or(|(old, ..)| key < *old) {
                best = Some((key, building, price, turns));
            }
        }
        best.map(|((_, _, cid), building, price, turns)| (cid, building, price, turns))
    }

    /// See the module. True when a Campus building was bought. Exact no-op
    /// with the gene off.
    pub(in crate::ai::advanced) fn science_library_purchase(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> bool {
        let Some((cid, building, price, turns)) = self.science_library_purchase_pick(g, pid, plan)
        else {
            return false;
        };
        let bank = g.players[pid].gold;
        if g.apply(
            pid,
            &Action::BuyBuilding {
                city: cid,
                building,
                currency: "gold".into(),
            },
        )
        .is_err()
        {
            return false;
        }
        think!(self.journal(), Economy, Decision,
            "{} buys its {} with Gold", g.cities[&cid].name,
            Self::plain_item(&Item::Building { building });
            "science-gold-buys-the-library: {price:.0} of {bank:.0} Gold, {:.0} kept; \
             the city would take {turns:.1} turns to build it",
            g.players[pid].gold);
        true
    }
}

#[cfg(test)]
mod tests;
