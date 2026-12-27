//! `gold-buys-early-settlers`: general Civ VI tournament early/mid expansion
//! Settler purchases with surplus Gold across every victory lane.
//!
//! **Why (Series 3 live telemetry + Civ VI tournament fundamentals).**
//! - At Turn 50 on Quick speed across both the simulator and live Series 3
//!   filmed games, CIVVIS averages ~3.3 cities against Emperor RHAI's ~5.5
//!   cities — our widest structural gap across every victory lane.
//! - Yet zero Gold Settler purchases exist anywhere in the codebase:
//!   `monumentality_faith_purchase` in `gold_buys_the_backlog_builder.rs`
//!   only buys Settlers with **Faith** during a Monumentality Golden Age,
//!   leaving surplus Gold (from tribal villages, barbarian camps, luxury
//!   sales, trade routes, Mali Sugubas, or Monumentality's -30% Gold discount)
//!   sitting below `advanced_gold_spending`'s high reserve or buying lower-ROI
//!   items while cities take 8-15 turns to hard-build Settlers.
//! - In competitive Civ VI play, turning surplus peacetime Gold into an early
//!   Settler — especially out of a **Magnus Provision** city (zero population
//!   loss) or a housing-capped high-population city — is one of the highest
//!   compounding moves in the game.
//!
//! **The rule (100% Civ VI tournament-legal, respects defense & upgrade floors).**
//! - Runs inside `backlog_builder_purchase` right after
//!   `monumentality_faith_purchase` and ahead of the Gold backlog Builder (so
//!   defense purchases, the opening Builder, Library/Trade buys, production
//!   tiles, and the idle Trader all keep priority).
//! - Fires only at peace with every major (`!g.at_war_with_a_major(pid)`), with
//!   no threatened city (`plan.threatened_city.is_none()`), when the opening
//!   Builder window is closed, before standard turn 180 (Quick t120, Online
//!   t90), while `cities.len() < 8`, `settlers_afield < 2`,
//!   `cities.len() + settlers_afield + settlers_queued < plan.desired_cities`,
//!   and `self.base.has_practical_settle_site(g, pid)`.
//! - Military floor: requires at least as many military units as cities
//!   (`military >= cities.len()`) so an undefended empire never spends Gold on
//!   a Settler instead of holding Gold for defenders.
//! - Budget strictly above `self.science_library_gold_floor(g, pid, plan)`
//!   (leaving upkeep bills, deficit cover, upgrade bills, threatened-city
//!   reserves, and watched-capital defender reserves 100% untouched).
//! - Picks the best safe city (`monumentality_city_safe`, `pop >= 2`,
//!   `can_produce(settler)`, `!purchase_is_blocked`), prioritizing:
//!   1. Magnus `provision` (`!g.settler_consumes_population(pid, cid)`)
//!   2. `pop >= 3` (avoid dropping a pop-2 frontier town to pop 1 when a
//!      larger city can supply the Settler)
//!   3. Housing-capped (`housing - pop < 2.0`)
//!   4. Highest `city.pop`
//!   5. Lowest Gold price (naturally favors Suguba / Monumentality discounts)
//!   6. Lowest `cid` (deterministic tie-break).
//! - One purchase per turn. Exact no-op when off.
//!
//! Opt-in (`Kind::OptIn`, off by default in both `AdvancedAi::new()` and
//! `AdvancedAi::legacy()`).

use super::*;

/// Standard-speed horizon for Gold Settler expansion (180 standard = Quick
/// t120, Online t90).
const EARLY_SETTLER_GOLD_END_STANDARD: u32 = 180;

/// Stop buying Gold Settlers once the empire has reached an 8-city core.
const EARLY_SETTLER_GOLD_MAX_CITIES: usize = 8;

/// Never pile up more than two unescorted Settlers afield via Gold.
const EARLY_SETTLER_GOLD_MAX_AFIELD: usize = 2;

impl AdvancedAi {
    /// Buy one early/mid-game expansion Settler with surplus peacetime Gold
    /// above `science_library_gold_floor`, preferring Magnus Provision and
    /// populous / housing-capped safe cities. Returns `true` if a Settler was
    /// bought. Exact no-op when `gold-buys-early-settlers` is off.
    pub(super) fn gold_early_settler_purchase(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> bool {
        if !self.gold_buys_early_settlers
            || !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
            || g.at_war_with_a_major(pid)
            || plan.threatened_city.is_some()
            || g.turn >= g.standard_duration(EARLY_SETTLER_GOLD_END_STANDARD)
            || self.opening_builder_purchase_open(g, pid, plan)
        {
            return false;
        }
        let cities = g.player_city_ids(pid);
        if cities.is_empty() || cities.len() >= EARLY_SETTLER_GOLD_MAX_CITIES {
            return false;
        }
        let units = g.player_unit_ids(pid);
        let military_count = units
            .iter()
            .filter(|uid| g.rules.units[g.units[uid].kind].class == "military")
            .count();
        if military_count < cities.len() {
            return false;
        }
        let settlers_afield = units
            .iter()
            .filter(|uid| g.units[uid].kind == "settler")
            .count();
        if settlers_afield >= EARLY_SETTLER_GOLD_MAX_AFIELD {
            return false;
        }
        let settlers_queued: usize = cities
            .iter()
            .map(|cid| {
                g.cities[cid]
                    .queue
                    .iter()
                    .filter(|item| matches!(item, Item::Unit { unit } if *unit == "settler"))
                    .count()
            })
            .sum();
        if cities.len() + settlers_afield + settlers_queued >= plan.desired_cities {
            return false;
        }

        let budget = g.players[pid].gold - self.science_library_gold_floor(g, pid, plan);
        if budget <= 0.0 {
            return false;
        }
        if !self.base.has_practical_settle_site(g, pid) {
            return false;
        }

        let settler = Item::Unit {
            unit: crate::name!("settler"),
        };
        let mut candidates = Vec::new();
        {
            let _memo = g.query_memo();
            for &cid in &cities {
                let city = &g.cities[&cid];
                if city.pop < 2
                    || !Self::monumentality_city_safe(g, pid, cid, plan)
                    || !g.can_produce(pid, cid, &settler)
                    || g.purchase_is_blocked(cid, &settler)
                {
                    continue;
                }
                let Some(price) = g.unit_purchase_cost(pid, cid, "settler", "gold") else {
                    continue;
                };
                if price > budget + 1e-9 {
                    continue;
                }
                let no_pop_loss = !g.settler_consumes_population(pid, cid);
                let pop_safe = city.pop >= 3;
                let housing_capped = pop_safe && g.city_housing(city) - f64::from(city.pop) < 2.0;
                candidates.push((
                    !no_pop_loss,
                    !pop_safe,
                    !housing_capped,
                    std::cmp::Reverse(city.pop),
                    (price * 100.0).round() as i64,
                    cid,
                ));
            }
        }
        candidates.sort_unstable();
        for (_, _, _, _, price, cid) in candidates {
            if g.apply(
                pid,
                &Action::Buy {
                    city: cid,
                    unit: crate::name!("settler"),
                    formation: 0,
                    currency: "gold".into(),
                },
            )
            .is_ok()
            {
                think!(
                    self.journal(),
                    Economy,
                    Decision,
                    "{} buys an early Settler with surplus Gold",
                    g.cities[&cid].name;
                    "gold-buys-early-settlers: {} cities and {} Settlers against {} wanted; {:.0} Gold of a {:.0} budget",
                    cities.len(),
                    settlers_afield + settlers_queued,
                    plan.desired_cities,
                    price as f64 / 100.0,
                    budget
                );
                return true;
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn two_city_expansion_fixture(gold: f64) -> (Game, u32, u32) {
        let mut g = Game::new_full(2, 36, 24, 938_101, 200, 0, false);
        let settler = g
            .player_unit_ids(0)
            .into_iter()
            .find(|uid| g.units[uid].kind == "settler")
            .expect("starting settler");
        g.apply(0, &Action::FoundCity { unit: settler })
            .expect("found capital");
        let capital = g.player_city_ids(0)[0];
        let at = g.cities[&capital].pos;
        let second_pos = g
            .map
            .tiles
            .keys()
            .copied()
            .find(|&pos| {
                let d = g.wdist(pos, at);
                (4..=6).contains(&d) && g.can_settle_at(0, pos)
            })
            .expect("second city site");
        let second = g.place_city(0, second_pos, None);
        g.cities.get_mut(&capital).unwrap().pop = 4;
        g.cities.get_mut(&second).unwrap().pop = 3;
        g.turn = 35;
        g.players[0].gold = gold;
        g.players[0].gold_per_turn = 18.0;
        // Provide enough military units (>= 2 cities) + a Builder so the
        // opening Builder gate is closed and military safety floor is met.
        let cap_pos = g.cities[&capital].pos;
        let sec_pos = g.cities[&second].pos;
        g.spawn_unit("warrior", 0, cap_pos);
        g.spawn_unit("warrior", 0, sec_pos);
        g.spawn_unit("builder", 0, cap_pos);
        (g, capital, second)
    }

    #[test]
    fn off_by_default_buys_no_gold_settler() {
        let (mut g, _, _) = two_city_expansion_fixture(2_000.0);
        let ai = AdvancedAi::new();
        let mut plan = ai.assess(&g, 0);
        plan.desired_cities = 6;
        assert!(!ai.gold_early_settler_purchase(&mut g, 0, &plan));
        let settlers = g
            .player_unit_ids(0)
            .into_iter()
            .filter(|uid| g.units[uid].kind == "settler")
            .count();
        assert_eq!(settlers, 0);
    }

    #[test]
    fn buys_settler_with_surplus_gold_preferring_magnus_provision_city() {
        let (mut g, capital, second) = two_city_expansion_fixture(2_000.0);
        // Put Magnus with Provision in the smaller second city: it should be
        // chosen ahead of the pop-4 capital because Settlers there lose 0 pop.
        g.players[0].governor_roster.insert(
            "magnus".to_string(),
            crate::game::GovernorState {
                city: Some(second),
                assigned_turn: 0,
                disabled_until: 0,
                promotions: BTreeSet::from(["provision".to_string()]),
            },
        );
        g.players[0].governors.push(second);
        assert!(
            !g.settler_consumes_population(0, second),
            "fixture: Magnus Provision removes Settler population loss"
        );
        let mut ai = AdvancedAi::new();
        ai.enable_gold_buys_early_settlers();
        let mut plan = ai.assess(&g, 0);
        plan.desired_cities = 6;
        plan.threatened_city = None;

        assert!(ai.base.has_practical_settle_site(&g, 0));
        assert!(ai.gold_early_settler_purchase(&mut g, 0, &plan));
        let settlers: Vec<_> = g
            .player_unit_ids(0)
            .into_iter()
            .filter(|uid| g.units[uid].kind == "settler")
            .collect();
        assert_eq!(settlers.len(), 1);
        assert_eq!(
            g.units[&settlers[0]].pos, g.cities[&second].pos,
            "should buy in the Magnus Provision city before the larger capital"
        );
        assert_eq!(
            g.cities[&capital].pop, 4,
            "capital population stays untouched"
        );
    }

    #[test]
    fn skips_gold_settler_when_threatened_or_undefended() {
        let (mut threatened, capital, _) = two_city_expansion_fixture(2_000.0);
        let mut ai = AdvancedAi::new();
        ai.enable_gold_buys_early_settlers();
        let mut plan = ai.assess(&threatened, 0);
        plan.desired_cities = 6;
        plan.threatened_city = Some(capital);
        assert!(!ai.gold_early_settler_purchase(&mut threatened, 0, &plan));

        // Remove all military units so military_count < cities.len(): must hold Gold.
        let (mut undefended, _, _) = two_city_expansion_fixture(2_000.0);
        for uid in undefended.player_unit_ids(0) {
            if undefended.rules.units[undefended.units[&uid].kind].class == "military" {
                undefended.remove_unit(uid);
            }
        }
        let mut plan = ai.assess(&undefended, 0);
        plan.desired_cities = 6;
        plan.threatened_city = None;
        assert!(!ai.gold_early_settler_purchase(&mut undefended, 0, &plan));
    }
}
