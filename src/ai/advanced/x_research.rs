//! EXPERIMENT, never merged. Every planning seat draws one level of each factor, level 0
//! being the rule of the day, so one batch of games prices them all. A seat's draws follow
//! from the game's seed and the seat alone (`civvis-runs/s5/dread.py` works them out again).
//!
//! In the filmed ten-player games 8 of 48 seats knew Chemistry by turn 125. From their 26th
//! technology on the others spent about 60% of their Science on technologies that do not
//! lead to it: the war upgrades past Ballistics, Advanced Flight, and fillers.

use super::*;

pub(crate) const X_FACTORS: &[&[&str]] = &[
    // The Research Lab's technology first, once Universities stand: at once unless a city
    // is threatened, after Industrialization, or at once whatever happens.
    &["labs_now", "labs_after_factories", "labs_always"],
    // No Advanced Flight for the wing while the seat plays for Science.
    &["no_wing"],
    // Upgrades for an army at war only when one technology away.
    &["short_upgrades"],
    // Envoys: priced by the buildings to come, a Scientific city-state three times as dear,
    // or every Scientific city-state to six before any other.
    &["env_future", "env_sci3", "env_sci_first"],
    // A ceiling, not a rule: the seat has met every city-state by turn 40.
    &["meet_all"],
    // Until the last launch technology is known, cities with nothing vital to build run
    // Campus Research Grants: from Rocketry in place of buildings, districts and other
    // projects; the same and in place of units where no enemy is near; or from Chemistry.
    &["sprint_rocketry", "sprint_units", "sprint_chemistry"],
    // A ceiling, not a rule: every Eureka the seat has not had by turn 60. And two rules
    // that exist and are off at this table: Spies that wait for a launch steal Eurekas, and
    // the road to Rocketry is walked in the order its Eurekas land.
    &["boost_all", "spies_steal", "road_order"],
    // Religious Orders (+50% on every spread abroad) keeps a seat from the first spreader
    // on. It adds no yield, so the review of the deck prices it at nothing: the filmed
    // Religion seats held it on 17 of 49, 24 of 86 and 30 of 76 turns.
    &["orders_hold"],
    // A spare spreader widens a majority already won only once every rival is won. In Game
    // 11 of Series 5 30% of the charges went to rivals already led, and the seat ended one
    // city short of Japan and seven short of India.
    // Harmful: Religion wins 29.7 -> 22.7 of 100 (z -3.1, 1,440 games).
    &["widen_last"],
    // The opposite: spare spreaders widen a won majority in cities that ask up to 12
    // charges, not 5. The seat holds 80 unused charges at turn 100 and 120 at turn 125.
    &["widen_more"],
    // Drawn in `game/x_merge.rs`, which holds the finished Mars launch.
    &["mars_waits_smart", "mars_waits_offworld"],
    // The repair of a Spaceport goes before everything while the seat's ship flies or its
    // laser stations are open: BBG stops the ship while the pad is pillaged.
    &["pad_first"],
    // Factor 12 is drawn in `game/x_merge.rs`: cities that cannot fall.
    &["unbreakable"],
    // The war on a space racer opens after its Expedition too: under BBG its pads still
    // carry the ship.
    &["war_on_a_ship"],
    // A rival that runs away with the game may still be our friend: only an alliance and
    // Open Borders bring it tourists. On film the Culture rule refused to renew 15
    // friendships and 9 of those 13 empires were at war with us within thirty turns,
    // against 11 of 92 that were renewed.
    &["friends_with_leaders"],
    // The Plaza of a seat that does not play for Religion takes the Grand Master's Chapel
    // and not the Intelligence Agency, and its Faith buys soldiers once it is at war or
    // has a launch behind it. In Games 11 and 12 such seats held 2,300 to 4,300 Faith at
    // turn 150, when the wars on their ships began, and up to 5,700 at the end.
    &["chapel"],
];
/// The factors that `--turns 260` to 266 draw, and no others. Factor 7 is the rule of the
/// day since #13420 and nobody draws it.
pub(crate) const X_WIDEN: usize = 8;
pub(crate) const X_WIDEN_MORE: usize = 9;
pub(crate) const X_PAD_FIRST: usize = 11;
pub(crate) const X_WAR_ON_A_SHIP: usize = 13;
pub(crate) const X_FRIENDS: usize = 14;
pub(crate) const X_CHAPEL: usize = 15;

impl AdvancedAi {
    pub fn x_set_key(&mut self, key: u64, turns: u32) {
        self.base.x_key = Some(key);
        self.base.x_only = match turns {
            259 | 263 => Some(&[]),
            260 | 261 => Some(&[X_WIDEN]),
            262 => Some(&[X_WIDEN_MORE]),
            264 => Some(&[X_PAD_FIRST, X_WAR_ON_A_SHIP]),
            265 => Some(&[X_PAD_FIRST, X_WAR_ON_A_SHIP, X_FRIENDS]),
            266 => Some(&[X_WIDEN_MORE, X_CHAPEL]),
            _ => None,
        };
        if self.x_set("spies_steal") {
            self.enable_racer_spies_steal_while_they_wait();
        }
        if self.x_set("road_order") {
            self.enable_science_road_earns_its_eurekas();
        }
    }

    pub(super) fn x_set(&self, name: &str) -> bool {
        (0..X_FACTORS.len()).any(|factor| self.x_level(factor) == Some(name))
    }

    /// [`Self::culture_leader_bars_pact`] for a friendship with no alliance on it.
    pub(super) fn x_leader_bars_a_friend(&self, g: &Game, pid: usize, rival: usize) -> bool {
        self.culture_leader_bars_pact(g, pid, rival) && !self.x_set("friends_with_leaders")
    }

    /// Factor 15: whether this seat's Plaza takes the Chapel.
    pub(super) fn x_chapel(&self) -> bool {
        self.x_set("chapel") && self.victory_target != Some(VictoryTarget::Religion)
    }

    /// Factor 15: whether its Faith buys soldiers on any plan this turn.
    pub(super) fn x_faith_arms(&self, g: &Game, pid: usize) -> bool {
        self.x_chapel()
            && (g.at_war_with_a_major(pid) || !g.players[pid].science_projects.is_empty())
    }

    /// Factor 11: whether `item` repairs a Spaceport the seat's ship or its laser stations
    /// stand on, in at most four turns.
    pub(super) fn x_pad_first(&self, g: &Game, pid: usize, cid: u32, item: &Item) -> bool {
        let Item::Repair { repair, pos } = item else {
            return false;
        };
        let seat = &g.players[pid];
        *repair == "district"
            && self.x_set("pad_first")
            && (seat.science_projects.contains("exoplanet_expedition")
                || seat.techs.contains(&crate::name!("offworld_mission")))
            && g.map
                .tiles
                .get(pos)
                .and_then(|tile| tile.district)
                .is_some_and(|district| g.district_family(district) == "spaceport")
            && g.item_cost_for_city(pid, cid, item) - g.item_invested_production(cid, item)
                <= 4.0 * g.city_yields(cid).production.max(1.0)
    }

    fn x_level(&self, factor: usize) -> Option<&'static str> {
        self.base.x_level(factor)
    }

    /// Chemistry, when this seat drew it and can use it.
    pub(super) fn x_labs_first(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> Option<&'static str> {
        let known = |tech: Name| g.players[pid].techs.contains(&tech);
        let due = if self.x_set("labs_now") {
            plan.threatened_city.is_none()
        } else if self.x_set("labs_after_factories") {
            plan.threatened_city.is_none() && known(crate::name!("industrialization"))
        } else {
            self.x_set("labs_always")
        };
        (due && self.victory_target != Some(VictoryTarget::Religion)
            && known(crate::name!("education"))
            && !known(crate::name!("chemistry"))
            && Self::science_drive_universities(g, pid) >= 1)
            .then_some("chemistry")
    }

    /// What the next Envoy at this city-state is worth to this seat, against `score`, the
    /// rule of the day's answer, which counts the buildings that stand now.
    pub(super) fn x_envoy_score(&self, g: &Game, pid: usize, minor: usize, score: i64) -> i64 {
        if self.base.x_key.is_none() || self.victory_target == Some(VictoryTarget::Religion) {
            return score;
        }
        let kind = g.cs_type(&g.players[minor].civ);
        let mine = g.envoys_at(pid, minor);
        if mine >= 6 {
            return score;
        }
        if self.x_set("env_sci_first") {
            return if kind == "scientific" {
                // The nearest tier first.
                let step = [1, 3, 6].into_iter().find(|&tier| tier > mine).unwrap_or(6);
                10_000 - 100 * (step - mine) + mine
            } else {
                score
            };
        }
        let culture = self.victory_target == Some(VictoryTarget::Culture);
        let (times, shares) = if self.x_set("env_future") {
            let shares = match kind {
                "scientific" => [0.7, 0.7, 0.35],
                "industrial" => [0.65, 0.55, 0.25],
                "trade" => [0.5, 0.35, 0.15],
                "cultural" if culture => [0.7, 0.5, 0.2],
                "cultural" => [0.3, 0.15, 0.05],
                _ => [0.1, 0.05, 0.0],
            };
            (1.0, shares)
        } else if self.x_set("env_sci3") && kind == "scientific" {
            (3.0, [0.4, 0.3, 0.1])
        } else {
            return score;
        };
        let cities = g.player_city_ids(pid).len().max(6) as f64;
        let scale = if kind == "trade" { 2.0 } else { 1.0 };
        let pays = |envoys: i64| {
            let mut sum = 0.0;
            for (tier, (share, each)) in [1, 3, 6]
                .into_iter()
                .zip(shares.into_iter().zip([1.0, 2.0, 3.0]))
            {
                if envoys >= tier {
                    sum += share * cities * each * scale;
                }
            }
            sum
        };
        let lane = if culture {
            GrandStrategy::Culture
        } else {
            GrandStrategy::Science
        };
        let best = [1, 3, 6]
            .into_iter()
            .filter(|&tier| tier > mine)
            .map(|tier| {
                let gain = pays(tier) - pays(mine);
                let mut yields = Yields::default();
                match kind {
                    "scientific" => yields.science = gain,
                    "cultural" => yields.culture = gain,
                    "religious" => yields.faith = gain,
                    "militaristic" | "industrial" => yields.production = gain,
                    _ => yields.gold = gain,
                }
                (self.yield_value(yields, lane) * 14.0 * times / (tier - mine) as f64) as i64
            })
            .max()
            .unwrap_or(0);
        score.max(best)
    }

    /// The race to space waits for research, not for Production: in the two filmed games a
    /// CIVVIS seat won this way every launch began as its technology came in, and the last
    /// one (Offworld Mission) came four turns before the end. Meanwhile 70% of the seat's
    /// Production went to soldiers, Stadiums, Theater Squares and Stock Exchanges.
    pub(super) fn x_sprint(&self, g: &mut Game, pid: usize, plan: &StrategicPlan) {
        let units = self.x_set("sprint_units");
        let start = if units || self.x_set("sprint_rocketry") {
            crate::name!("rocketry")
        } else if self.x_set("sprint_chemistry") {
            crate::name!("chemistry")
        } else {
            return;
        };
        let techs = &g.players[pid].techs;
        if self.base.minor
            || self.base.barb
            || self.victory_target == Some(VictoryTarget::Religion)
            || !g.victory_conditions.science
            || plan.strategy == GrandStrategy::Recovery
            || !techs.contains(&start)
            || techs.contains(&crate::name!("offworld_mission"))
        {
            return;
        }
        let grants = Item::Project {
            project: crate::name!("campus_research_grants"),
        };
        for cid in g.player_city_ids(pid) {
            let city = &g.cities[&cid];
            if plan.threatened_city == Some(cid)
                || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4)
                || !g.city_has_district_family(city, crate::name!("campus"))
            {
                continue;
            }
            let head = city.queue.first().cloned();
            if let Some(head) = &head {
                let serves = |district: Name| {
                    let family = g.district_family(district);
                    family == crate::name!("campus") || family == crate::name!("spaceport")
                };
                let gives_way = match head {
                    Item::Building { building } => {
                        !g.rules.is_wall(*building)
                            && !building.as_str().contains("power_plant")
                            && g.rules.buildings.get(building).is_none_or(|spec| {
                                spec.district.is_none_or(|district| !serves(district))
                            })
                    }
                    Item::District { district, .. } => !serves(*district),
                    Item::Wonder { .. } => true,
                    Item::Project { project } => {
                        *head != grants
                            && *project != "repair_outer_defenses"
                            && g.rules.projects.get(*project).is_some_and(|spec| {
                                spec.repeatable
                                    && spec.tech != Some(crate::name!("offworld_mission"))
                            })
                    }
                    Item::Unit { unit } => {
                        units && *unit != "settler" && !self.hint_city_in_reach_of_war(g, pid, cid)
                    }
                    _ => false,
                };
                // Work that is more than half paid is finished.
                let paid = g.item_invested_production(cid, head);
                if !gives_way || paid > 0.5 * g.item_cost_for_city(pid, cid, head) {
                    continue;
                }
            }
            let owed = Self::first_owed_campus_building(g, pid, cid)
                .map(|building| Item::Building { building });
            let item = owed
                .filter(|item| g.can_produce(pid, cid, item))
                .unwrap_or_else(|| grants.clone());
            if g.can_produce(pid, cid, &item)
                && g.apply(pid, &Action::Produce { city: cid, item }).is_ok()
            {
                *g.players[pid]
                    .counters
                    .entry("x_sprint".to_string())
                    .or_insert(0) += 1;
            }
        }
    }

    /// Whether an upgrade this seat's army wants is too many technologies away.
    pub(super) fn x_upgrade_waits(&self, missing: usize) -> bool {
        missing > 1
            && self.x_set("short_upgrades")
            && self.victory_target != Some(VictoryTarget::Religion)
    }
}

impl BasicAi {
    pub(crate) fn x_level(&self, factor: usize) -> Option<&'static str> {
        if self.x_only.is_some_and(|drawn| !drawn.contains(&factor)) {
            return None;
        }
        let mut h = self.x_key? ^ 0x51_7C_C1_B7;
        for byte in format!("fac{factor}").bytes() {
            h = (h ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01B3);
        }
        h ^= h >> 31;
        h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
        h ^= h >> 29;
        let levels = X_FACTORS[factor];
        let drawn = ((h >> 16) & 0xFFFF_FFFF) % (levels.len() as u64 + 1);
        (drawn > 0).then(|| levels[drawn as usize - 1])
    }
}
