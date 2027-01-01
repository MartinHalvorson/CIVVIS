//! Board-aware Governor placement and payoff relocation for Amani, Curator
//! Pingala, and Vertical Integration Magnus.
//!
//! - **Amani** (`DLC/Expansion1/Data/Expansion1_Governors.xml:70,142`): scores
//!   City-States by whether her +2 Envoys (or x2 with Puppeteer) flip or guard
//!   a contested Suzerainty — plus Kilwa Kisiwani category synergy — rather than
//!   stacking her onto an already-locked lead, and relocates her once her
//!   current City-State no longer needs her when a live Suzerain flip opens.
//! - **Pingala (Curator)** (`src/game/tourism.rs:2212-2235`): scores and
//!   relocates Pingala toward cities housing Writing, Art, and Music Great Works
//!   where Curator's +100% Great Work Tourism compounds.
//! - **Magnus (Vertical Integration)** (`DLC/Expansion1/Data/Expansion1_Governors.xml:156`,
//!   `src/game/amenities.rs:1632`): scores and relocates Magnus toward Spaceport
//!   cities in range of overlapping Factory/Power Plant Industrial Zones.

use super::*;
use std::collections::BTreeMap;

pub(super) type HousedGreatWorks = BTreeMap<u32, BTreeMap<String, usize>>;

impl AdvancedAi {
    pub(super) fn governor_payoff_placement_on(&self) -> bool {
        self.plays_planning_rules() && !self.base.minor && !self.base.barb
    }

    pub(super) fn city_curator_great_works(
        housed_works: Option<&HousedGreatWorks>,
        city_id: u32,
    ) -> usize {
        let Some(works) = housed_works.and_then(|map| map.get(&city_id)) else {
            return 0;
        };
        works
            .iter()
            .filter(|(kind, _)| {
                matches!(
                    kind.as_str(),
                    "writing" | "art" | "religious_art" | "music" | "any"
                )
            })
            .map(|(_, count)| *count)
            .sum()
    }

    pub(super) fn pingala_curator_placement_bonus(
        &self,
        g: &Game,
        housed_works: Option<&HousedGreatWorks>,
        city_id: u32,
        has_curator: bool,
        strategy: GrandStrategy,
    ) -> f64 {
        if !self.governor_payoff_placement_on() {
            return 0.0;
        }
        let works = Self::city_curator_great_works(housed_works, city_id);
        let mut bonus = if has_curator {
            works as f64 * 240.0
        } else if strategy == GrandStrategy::Culture
            || self.active_victory_target(g) == Some(VictoryTarget::Culture)
        {
            works as f64 * 90.0
        } else {
            0.0
        };
        if let Some(city) = g.cities.get(&city_id) {
            let pid = city.owner;
            // Eleanor Court of Love (`src/game/leader_reach.rs:34`): each Great
            // Work exerts -1 Loyalty/turn on foreign cities within 10 tiles,
            // peacefully flipping border cities directly into Eleanor's empire.
            if works > 0 && Self::eleanor_border_loyalty_reach(g, pid, city.pos) {
                bonus += works as f64 * 180.0;
            }
            // Seondeok Hwarang: +3% Science and +3% Culture per Governor title
            // in the assigned city, including the initial appointment title.
            if g.has_ability(pid, "three_kingdoms")
                && g.observed_leader_types
                    .get(&pid)
                    .is_none_or(|leader| leader == "LEADER_SEONDEOK")
            {
                let gov = Self::curator_governor(g);
                let titles = g.players[pid]
                    .governor_roster
                    .get(gov)
                    .map_or(1, |state| 1 + state.promotions.len());
                let yields = g.city_yields(city_id);
                bonus += titles as f64 * 0.03 * (yields.science + yields.culture) * 20.0;
            }
        }
        bonus
    }

    fn eleanor_border_loyalty_reach(g: &Game, pid: usize, pos: Pos) -> bool {
        g.observed_leader_types.get(&pid).is_some_and(|leader| {
            matches!(
                leader.as_str(),
                "LEADER_ELEANOR_ENGLAND" | "LEADER_ELEANOR_FRANCE"
            )
        }) && g.cities.values().any(|other| {
            other.owner != pid
                && g.players
                    .get(other.owner)
                    .is_some_and(|p| p.alive && p.is_major())
                && !g.same_team(pid, other.owner)
                && g.players[pid].explored.contains(&other.pos)
                && g.wdist_capped(pos, other.pos, 10) <= 10
        })
    }

    pub(super) fn regional_iz_sources_in_range(g: &Game, pid: usize, city_id: u32) -> usize {
        let Some(target) = g.cities.get(&city_id) else {
            return 0;
        };
        g.player_city_ids(pid)
            .into_iter()
            .filter(|&other_id| {
                let other = &g.cities[&other_id];
                let Some(&iz_pos) = other
                    .districts
                    .iter()
                    .find(|(d, _)| g.district_family(**d) == "industrial_zone")
                    .map(|(_, pos)| pos)
                else {
                    return false;
                };
                if g.map.get(iz_pos).is_some_and(|t| t.pillaged) {
                    return false;
                }
                let has_regional = other.buildings.iter().any(|b| {
                    matches!(
                        b.as_str(),
                        "factory" | "coal_power_plant" | "oil_power_plant" | "nuclear_power_plant"
                    ) && !other.pillaged_buildings.contains(b)
                });
                has_regional && g.wdist_capped(target.pos, iz_pos, 6) <= 6
            })
            .count()
    }

    pub(super) fn magnus_vertical_integration_bonus(
        &self,
        g: &Game,
        pid: usize,
        city_id: u32,
        has_vi: bool,
    ) -> f64 {
        if !self.governor_payoff_placement_on() || !has_vi {
            return 0.0;
        }
        let izs = Self::regional_iz_sources_in_range(g, pid, city_id);
        let sp = g.cities[&city_id]
            .districts
            .keys()
            .any(|d| g.district_family(*d) == "spaceport") as i32 as f64
            * 300.0;
        izs as f64 * 180.0 + sp
    }

    pub(super) fn amani_suzerain_terms(
        g: &Game,
        pid: usize,
        minor: usize,
        has_puppeteer: bool,
    ) -> (i64, i64, bool, bool) {
        let raw = g.players[pid]
            .envoys
            .iter()
            .find(|&&(m, _)| m == minor)
            .map_or(0, |&(_, n)| n);
        let mult = if has_puppeteer { 2.0 } else { 1.0 };
        let with_amani = ((raw as f64 + 2.0) * mult).round() as i64;
        let best_rival = g
            .players
            .iter()
            .filter(|other| other.alive && other.is_major() && other.id != pid)
            .map(|other| g.envoys_at(other.id, minor))
            .max()
            .unwrap_or(0);
        let suz_without = raw >= 3 && raw > best_rival;
        let suz_with = with_amani >= 3 && with_amani > best_rival;
        (raw, best_rival, suz_without, suz_with)
    }

    pub(super) fn amani_city_state_placement_score(
        &self,
        g: &Game,
        pid: usize,
        minor: usize,
        has_puppeteer: bool,
        strategy: GrandStrategy,
    ) -> f64 {
        if !self.governor_payoff_placement_on() {
            return 600.0 + g.envoys_at(pid, minor) as f64 * 55.0;
        }
        Self::amani_city_state_score(g, pid, minor, has_puppeteer, strategy)
    }

    pub(super) fn amani_city_state_score(
        g: &Game,
        pid: usize,
        minor: usize,
        has_puppeteer: bool,
        strategy: GrandStrategy,
    ) -> f64 {
        let (raw, best_rival, suz_without, suz_with) =
            Self::amani_suzerain_terms(g, pid, minor, has_puppeteer);
        let cs_type = g.cs_type(&g.players[minor].civ);
        let mut type_w = match (strategy, cs_type) {
            (GrandStrategy::Science | GrandStrategy::Expansion, "scientific") => 1.35,
            (GrandStrategy::Culture, "cultural") => 1.35,
            (GrandStrategy::Religion, "religious") => 1.35,
            (_, "industrial") => 1.20,
            (_, "trade") => 1.10,
            _ => 1.0,
        };
        let kilwa = crate::name!("kilwa_kisiwani");
        if g.player_city_ids(pid)
            .into_iter()
            .any(|cid| g.cities[&cid].wonders.contains_key(&kilwa))
        {
            let same_type_suz = g
                .players
                .iter()
                .filter(|other| {
                    other.alive
                        && other.is_city_state()
                        && other.id != minor
                        && g.cs_type(&other.civ) == cs_type
                        && g.suzerain_of(other.id) == Some(pid)
                })
                .count();
            if same_type_suz <= 1 {
                type_w *= 1.45;
            }
        }
        if !suz_without && suz_with {
            let steal_bonus = if best_rival >= 3 { 250.0 } else { 0.0 };
            1200.0 * type_w + steal_bonus
        } else if suz_without && raw <= best_rival + 1 {
            750.0 * type_w
        } else if !suz_without {
            let mult = if has_puppeteer { 2.0 } else { 1.0 };
            let with_amani = ((raw as f64 + 2.0) * mult).round() as i64;
            let tiers = [1i64, 3, 6]
                .into_iter()
                .filter(|&t| raw < t && with_amani >= t)
                .count() as f64;
            300.0 + tiers * 120.0 * type_w
        } else {
            200.0 + (raw - best_rival).min(2) as f64 * 10.0
        }
    }

    pub(super) fn relocate_governors_for_payoff(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) {
        if !self.governor_payoff_placement_on() {
            return;
        }
        let mut occupied: BTreeSet<u32> = g.players[pid]
            .governor_roster
            .values()
            .filter_map(|state| state.city)
            .collect();
        self.relocate_amani_for_suzerain_flip(g, pid, plan.strategy, &mut occupied);
        self.relocate_curator_pingala(g, pid, plan, &mut occupied);
        self.relocate_vertical_integration_magnus(g, pid, plan, &mut occupied);
    }

    fn relocate_amani_for_suzerain_flip(
        &self,
        g: &mut Game,
        pid: usize,
        strategy: GrandStrategy,
        occupied: &mut BTreeSet<u32>,
    ) {
        let Some(state) = g.players[pid].governor_roster.get("amani").cloned() else {
            return;
        };
        let Some(cur_city) = state.city else {
            return;
        };
        if state.disabled_until > g.turn
            || !self.governor_can_move_after(g, pid, "amani", 10)
            || !g.cities.get(&cur_city).is_some_and(|c| c.owner != pid)
        {
            return;
        }
        let cur_minor = g.cities[&cur_city].owner;
        let has_puppeteer = state.promotions.contains("puppeteer");
        let (raw, best_rival, suz_without, suz_with) =
            Self::amani_suzerain_terms(g, pid, cur_minor, has_puppeteer);
        if (!suz_without && suz_with) || (suz_without && raw <= best_rival + 1) {
            return;
        }
        // advanced_envoys has already spent on the disposable live board.
        // The bridge may defer or withhold that order. Wait for a host read
        // before relying on the lead at either end of Amani's move.
        let mut pending = BTreeSet::new();
        if self.live_governor_assignment_adapter {
            for (seat, action) in g.log.iter().rev() {
                match action {
                    Action::EndTurn => break,
                    Action::SendEnvoy { player } if *seat == pid => {
                        pending.insert(*player);
                    }
                    _ => {}
                }
            }
            if pending.contains(&cur_minor) {
                return;
            }
        }
        let best_flip = g
            .players
            .iter()
            .filter(|p| {
                p.alive && p.is_city_state() && p.id != cur_minor && !pending.contains(&p.id)
            })
            .flat_map(|p| g.player_city_ids(p.id))
            .filter(|cid| {
                !occupied.contains(cid) && g.may_post_governor(pid, crate::name!("amani"), *cid)
            })
            .filter_map(|cid| {
                let minor = g.cities[&cid].owner;
                let (_, _, sw0, sw1) = Self::amani_suzerain_terms(g, pid, minor, has_puppeteer);
                (!sw0 && sw1).then(|| {
                    (
                        cid,
                        Self::amani_city_state_score(g, pid, minor, has_puppeteer, strategy),
                    )
                })
            })
            .max_by(|a, b| {
                a.1.partial_cmp(&b.1)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then_with(|| b.0.cmp(&a.0))
            })
            .map(|(cid, _)| cid);
        if let Some(target_city) = best_flip {
            if g.apply(
                pid,
                &Action::ReassignGovernor {
                    governor: crate::name!("amani"),
                    city: target_city,
                },
            )
            .is_ok()
            {
                occupied.remove(&cur_city);
                occupied.insert(target_city);
            }
        }
    }

    fn relocate_curator_pingala(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
        occupied: &mut BTreeSet<u32>,
    ) {
        let gov = Self::curator_governor(g);
        let gov_name = Name::new(gov);
        let Some(state) = g.players[pid].governor_roster.get(gov).cloned() else {
            return;
        };
        let Some(cur_city) = state.city else {
            return;
        };
        let Some(old) = g.cities.get(&cur_city) else {
            return;
        };
        if state.disabled_until > g.turn
            || old.owner != pid
            || !self.governor_can_move_after(g, pid, gov, 12)
            || !state.promotions.contains("curator")
            || !self.governor_dividend_safe_city(g, pid, cur_city, plan)
            // Curator and Space Initiative can both be active. Do not
            // trade an established launch bonus for a larger collection.
            || (state.promotions.contains("space_initiative")
                && old.districts.keys().any(|d| g.district_family(*d) == "spaceport"))
        {
            return;
        }
        let housed = g.housed_great_works(pid);
        let cur_gw = Self::city_curator_great_works(Some(&housed), cur_city);
        let best = g
            .player_city_ids(pid)
            .into_iter()
            .filter(|cid| {
                *cid != cur_city
                    && !occupied.contains(cid)
                    && g.may_post_governor(pid, gov_name, *cid)
            })
            .map(|cid| (cid, Self::city_curator_great_works(Some(&housed), cid)))
            .filter(|(_, gw)| *gw >= cur_gw + 3 && *gw >= 3)
            .filter(|(cid, _)| self.governor_dividend_safe_city(g, pid, *cid, plan))
            .max_by_key(|&(cid, gw)| (gw, std::cmp::Reverse(cid)))
            .map(|(cid, _)| cid);
        if let Some(target_city) = best {
            if g.apply(
                pid,
                &Action::ReassignGovernor {
                    governor: gov_name,
                    city: target_city,
                },
            )
            .is_ok()
            {
                occupied.remove(&cur_city);
                occupied.insert(target_city);
            }
        }
    }

    fn relocate_vertical_integration_magnus(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
        occupied: &mut BTreeSet<u32>,
    ) {
        let Some(state) = g.players[pid].governor_roster.get("magnus").cloned() else {
            return;
        };
        let Some(cur_city) = state.city else {
            return;
        };
        if state.disabled_until > g.turn
            || !self.governor_can_move_after(g, pid, "magnus", 12)
            || !state.promotions.contains("vertical_integration")
            || !self.governor_dividend_safe_city(g, pid, cur_city, plan)
            || !g.cities.get(&cur_city).is_some_and(|c| {
                c.owner == pid
                    && !matches!(c.queue.first(), Some(Item::Unit { unit }) if unit == "settler")
            })
        {
            return;
        }
        let cur_iz = Self::regional_iz_sources_in_range(g, pid, cur_city);
        let best = g
            .player_city_ids(pid)
            .into_iter()
            .filter(|cid| {
                *cid != cur_city
                    && !occupied.contains(cid)
                    && g.cities[cid]
                        .districts
                        .keys()
                        .any(|d| g.district_family(*d) == "spaceport")
                    && g.may_post_governor(pid, crate::name!("magnus"), *cid)
                    && self.governor_dividend_safe_city(g, pid, *cid, plan)
            })
            .map(|cid| (cid, Self::regional_iz_sources_in_range(g, pid, cid)))
            .filter(|(_, iz)| *iz >= cur_iz + 2 && *iz >= 2)
            .max_by_key(|&(cid, iz)| (iz, std::cmp::Reverse(cid)))
            .map(|(cid, _)| cid);
        if let Some(target_city) = best {
            if g.apply(
                pid,
                &Action::ReassignGovernor {
                    governor: crate::name!("magnus"),
                    city: target_city,
                },
            )
            .is_ok()
            {
                occupied.remove(&cur_city);
                occupied.insert(target_city);
            }
        }
    }
}

#[cfg(test)]
#[path = "governor_placement_tests.rs"]
mod tests;
