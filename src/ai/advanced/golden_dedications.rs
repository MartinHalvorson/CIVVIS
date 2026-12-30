//! Choose board- and lane-optimal Golden and Heroic Age dedications across
//! all planning seats (`plays_planning_rules`).
//!
//! Under `DedicationChoice::Banking`, Normal and Dark Ages (and Georgia's
//! Strength in Unity) rank dedications by projected Era Score, while Golden
//! and Heroic Ages do not rank at all and fall back to alphabetical order.
//! Without `golden-dedication-serves-the-conquest`, Science, Culture,
//! Diplomacy, and Adaptive seats took `exodus_of_the_evangelists` (zero value
//! without a religion) in Classical–Renaissance Golden Ages — never unlocking
//! Monumentality Faith purchases, Free Inquiry Science, or Pen, Brush and
//! Voice Culture — and took `automaton_warfare` in Atomic–Information Golden
//! Ages instead of `wish_you_were_here` (+100% National Park Tourism and +50%
//! Wonder Tourism for Culture) or `sky_and_stars` (+2 Aluminum/turn and free
//! late-era Eurekas for Science).
//!
//! **The first two BBG ages are priced in yields.** BBG offers the same four
//! dedications in the Classical and Medieval eras, and its Exodus is Drums of
//! War: military Production and nothing for a religion. The lane scores put it
//! first for every seat at war with a major. In Series 5, Games 1-4
//! (2026-12-29, ten players), seven Heroic Ages took it. Four of those seats
//! were not after Domination, and each of them left out Free Inquiry or Pen,
//! Brush and Voice. With eight specialty districts Pen, Brush and Voice is +16
//! Culture and +8 Gold, on a base near 20 Culture. Game 5's Brazil took Free
//! Inquiry, Monumentality and Pen, Brush and Voice on turn 55 and went from 32
//! to 71 Science and from 28 to 51 Culture in a turn. [`EarlyAge::worth`] adds
//! up what each one pays.

use super::*;
use crate::shared_sort::SharedSort;

/// Turns a Golden Age lasts at Online speed, for spending a Faith bank.
const AGE_TURNS: f64 = 22.0;

/// Faith that buys one Production of a civilian unit.
const FAITH_A_PRODUCTION: f64 = 2.0;

/// What one dedication of BBG's Classical and Medieval ages depends on.
pub(super) struct EarlyAge {
    pub(super) specialty_districts: usize,
    /// Gold adjacency of the Commercial Hubs and Harbors.
    pub(super) trade_adjacency: f64,
    /// Faith in the bank and fifteen turns' income.
    pub(super) faith: f64,
    pub(super) expanding: bool,
    pub(super) unimproved: usize,
    pub(super) science: bool,
    pub(super) conquest: bool,
    pub(super) major_war: bool,
}

impl EarlyAge {
    /// The yields a turn that `dedication` pays, or `None` for one that
    /// belongs to a later BBG age.
    pub(super) fn worth(&self, dedication: &str) -> Option<f64> {
        let when = |held: bool, worth: f64| if held { worth } else { 0.0 };
        match dedication {
            // +2 Culture and +1 Gold a specialty district.
            "pen_brush_and_voice" => Some(2.5 * self.specialty_districts as f64),
            // The adjacency as Science, and a tenth more from each Eureka.
            "free_inquiry" => {
                Some(3.0 + self.trade_adjacency * if self.science { 1.3 } else { 1.0 })
            }
            // Civilian units for Faith; the discount is 10%, not 30%.
            "monumentality" => Some(
                2.0 + self.faith / (FAITH_A_PRODUCTION * AGE_TURNS)
                    + when(self.expanding, 1.0)
                    + when(self.unimproved >= 4, 1.0),
            ),
            // Drums of War: +15% Production toward military units.
            "exodus_of_the_evangelists" => {
                Some(3.0 + when(self.conquest, 8.0) + when(self.major_war, 5.0))
            }
            _ => None,
        }
    }
}

impl AdvancedAi {
    fn planning_golden_dedication_banks(g: &Game, pid: usize) -> bool {
        !matches!(g.players[pid].age.as_str(), "golden" | "heroic")
            || g.civ_effect(pid, "golden_dedication_era_score") > 0.0
    }

    fn planning_golden_dedication_score(&self, g: &Game, pid: usize, dedication: &str) -> f64 {
        if dedication == "heartbeat_of_steam" && self.base.x_set("no_heartbeat")
            || dedication == "bodyguard_of_lies" && self.base.x_set("no_bodyguard")
        {
            return -10_000.0;
        }
        let target = self.active_victory_target(g);
        let strategy = self.plan.as_ref().map(|plan| plan.strategy);
        let is_culture =
            target == Some(VictoryTarget::Culture) || strategy == Some(GrandStrategy::Culture);
        let is_science =
            target == Some(VictoryTarget::Science) || strategy == Some(GrandStrategy::Science);
        let is_religion =
            target == Some(VictoryTarget::Religion) || strategy == Some(GrandStrategy::Religion);
        let is_domination = target == Some(VictoryTarget::Domination)
            || matches!(
                strategy,
                Some(GrandStrategy::Conquest | GrandStrategy::Recovery)
            );
        let is_diplomacy =
            target == Some(VictoryTarget::Diplomacy) || strategy == Some(GrandStrategy::Diplomacy);

        let _memo = g.query_memo();
        let cids = g.player_city_ids(pid);
        let at_major_war = g.at_war_with_a_major(pid);
        let player = &g.players[pid];
        let has_religion = player.religion.is_some();
        let faith_pt: f64 = cids
            .iter()
            .map(|&cid| g.city_yields(cid).faith)
            .sum::<f64>()
            + g.player_yield_extras(pid).faith;
        let faith_horizon = player.faith + 15.0 * faith_pt.max(0.0);

        let campus_family = crate::name!("campus");
        let ch_family = crate::name!("commercial_hub");
        let harbor_family = crate::name!("harbor");
        let mut campus_adj = 0.0;
        let mut trade_adj = 0.0;
        let mut specialty_districts = 0usize;
        let mut coastal_cities = 0usize;
        for &cid in &cids {
            let city = &g.cities[&cid];
            if self.base.naval_city_can_launch(g, cid) {
                coastal_cities += 1;
            }
            for (&district, &pos) in &city.districts {
                if g.map.get(pos).is_some_and(|tile| tile.pillaged) {
                    continue;
                }
                let spec = &g.rules.districts[&district];
                if spec.specialty {
                    specialty_districts += 1;
                }
                let family = g.district_family(district);
                if family == campus_family {
                    let total = g.district_yields(district, pos).science;
                    campus_adj += (total - spec.yields.science).max(0.0);
                } else if family == ch_family || family == harbor_family {
                    let total = g.district_yields(district, pos).gold;
                    trade_adj += (total - spec.yields.gold).max(0.0);
                }
            }
        }

        let desired_cities = self.plan.as_ref().map_or(8, |plan| plan.desired_cities);
        let expanding = cids.len() < desired_cities;
        let unimproved = BasicAi::unimproved_worked_tiles(g, pid);
        let routes = g.active_routes(pid).max(g.trade_capacity(pid)).max(0) as f64;
        let park_tiles: usize = cids
            .iter()
            .flat_map(|cid| g.cities[cid].owned_tiles.iter())
            .filter(|pos| {
                g.map
                    .get(**pos)
                    .is_some_and(|tile| tile.improvement == Some(crate::name!("national_park")))
            })
            .count();
        let parks = park_tiles / 4;
        let wonders: usize = cids.iter().map(|cid| g.cities[cid].wonders.len()).sum();

        let bbg = g.base_ruleset.uses_bbg();
        if bbg {
            let conquest = target == Some(VictoryTarget::Domination)
                || strategy == Some(GrandStrategy::Conquest);
            let large_nobarb = self.large_no_barbarians_planning_game(g);
            let early = EarlyAge {
                specialty_districts,
                trade_adjacency: trade_adj,
                faith: faith_horizon,
                expanding,
                unimproved,
                science: is_science,
                conquest,
                major_war: at_major_war && (!large_nobarb || conquest),
            };
            if let Some(mut worth) = early.worth(dedication) {
                if large_nobarb && dedication == "monumentality" && expanding {
                    // On large No-Barbarians BBG boards, Faith-bought Settlers
                    // and Builders compound across every remaining turn rather
                    // than paying a one-off linear yield, while Drums of War's
                    // wartime bump should stay with Domination/Conquest seats.
                    worth += if faith_horizon >= 160.0 { 14.0 } else { 6.0 };
                }
                return 10.0 * worth;
            }
        }
        match dedication {
            "monumentality" => {
                // Monumentality (-30% Builder/Settler Gold+Faith cost, +2
                // Builder movement, Faith-buy civilians) leads
                // Classical-Medieval when Faith or expansion is active.
                let faith_bonus = if faith_horizon >= 160.0 {
                    ((faith_horizon - 160.0) / 15.0).min(80.0)
                } else {
                    0.0
                };
                let expansion_bonus =
                    if expanding { 35.0 } else { 0.0 } + if unimproved >= 4 { 20.0 } else { 0.0 };
                300.0 + faith_bonus + expansion_bonus
            }
            "free_inquiry" => {
                if is_science && faith_horizon < 160.0 && trade_adj >= 10.0 {
                    340.0 + trade_adj * 14.0
                } else if is_science {
                    180.0 + trade_adj * 12.0
                } else {
                    110.0 + trade_adj * 9.0
                }
            }
            "pen_brush_and_voice" => {
                if is_culture {
                    200.0 + specialty_districts as f64 * 10.0
                } else {
                    85.0 + specialty_districts as f64 * 8.0
                }
            }
            "exodus_of_the_evangelists" => {
                if is_religion && (has_religion || self.prophet_race_open_for(g, pid)) {
                    450.0
                } else if has_religion && g.victory_conditions.religious {
                    40.0
                } else {
                    -100.0
                }
            }
            "heartbeat_of_steam" => {
                // BBG moves Heartbeat of Steam to Renaissance and adds +25%
                // Production toward all projects (`Other_XP1_or_XP2.sql:212-218`).
                let project_bonus = if bbg { 50.0 } else { 0.0 };
                let qualifies = campus_adj >= 18.0
                    || (campus_adj >= 8.0 && !at_major_war)
                    || (is_science && campus_adj >= 5.0 && !at_major_war);
                if qualifies {
                    380.0 + project_bonus + campus_adj * 15.0
                } else if is_science {
                    160.0 + project_bonus + campus_adj * 14.0
                } else {
                    90.0 + project_bonus + campus_adj * 12.0
                }
            }
            "reform_the_coinage" => {
                if is_diplomacy && !at_major_war && routes >= 6.0 {
                    330.0 + routes * 18.0
                } else if is_diplomacy {
                    180.0 + routes * 16.0
                } else {
                    80.0 + routes * 14.0
                }
            }
            "hic_sunt_dracones" => {
                // BBG Hic Sunt Dracones works on ALL newly settled cities (+3
                // Pop, +2 Settler movement, +100% Production on first 2
                // districts; `Other_XP1_or_XP2.sql:220-243`).
                if bbg {
                    180.0
                        + if expanding { 170.0 } else { 0.0 }
                        + if coastal_cities >= 2 { 25.0 } else { 0.0 }
                } else {
                    70.0 + if expanding { 40.0 } else { 0.0 }
                        + if coastal_cities >= 2 { 30.0 } else { 0.0 }
                }
            }
            "to_arms" => {
                let war_bonus = if at_major_war { 60.0 } else { 0.0 };
                let bbg_combat = if bbg && (is_domination || at_major_war) {
                    40.0
                } else {
                    0.0
                };
                let lane_base = if is_domination {
                    330.0
                } else if is_diplomacy && !at_major_war {
                    240.0
                } else {
                    310.0
                };
                lane_base + war_bonus + bbg_combat
            }
            "wish_you_were_here" => {
                // In GS: +100% National Park Tourism and +50% Wonder Tourism.
                // In BBG (Industrial+): +50% Wonder Tourism, +2 Great Musician
                // points/city (+4 with Broadcast Center), and +1 Appeal in Park
                // cities (`Other_XP1_or_XP2.sql:247-269`).
                if bbg && is_culture {
                    360.0 + cids.len() as f64 * 12.0 + wonders as f64 * 15.0 + parks as f64 * 25.0
                } else if is_culture && (parks >= 1 || wonders >= 4) {
                    440.0 + parks as f64 * 40.0 + wonders as f64 * 15.0
                } else if is_culture {
                    160.0 + wonders as f64 * 25.0
                } else {
                    50.0
                }
            }
            "sky_and_stars" => {
                if is_science {
                    400.0
                } else if is_domination {
                    370.0
                } else {
                    350.0
                }
            }
            "bodyguard_of_lies" => {
                if is_diplomacy && !at_major_war {
                    380.0
                } else if is_culture || is_science {
                    240.0
                } else {
                    140.0
                }
            }
            "automaton_warfare" => {
                if is_domination && at_major_war {
                    410.0
                } else if is_domination || at_major_war {
                    330.0
                } else {
                    110.0
                }
            }
            _ => 0.0,
        }
    }

    /// Pick Golden or Heroic Age dedications by live board and lane value
    /// instead of alphabetical fallback. Returns `true` when it handled a
    /// non-banking Golden/Heroic Age; `false` otherwise so the caller runs
    /// `choose_dedications`.
    pub(super) fn choose_planning_golden_dedications(&mut self, g: &mut Game, pid: usize) -> bool {
        if !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
            || pid >= g.players.len()
            || Self::planning_golden_dedication_banks(g, pid)
        {
            return false;
        }
        let age = g.players[pid].age.clone();
        loop {
            let mut offered = g.available_dedications(pid);
            if offered.is_empty() {
                return true;
            }
            let mut scored: Vec<(f64, Name)> = offered
                .drain(..)
                .map(|dedication| {
                    let score = self.planning_golden_dedication_score(g, pid, dedication.as_str());
                    (score, dedication)
                })
                .collect();
            scored.sort_by_shared(|left, right| {
                right
                    .0
                    .total_cmp(&left.0)
                    .then_with(|| left.1.cmp(&right.1))
            });
            let mut chosen = None;
            for (score, dedication) in scored {
                if g.apply(pid, &Action::ChooseDedication { dedication })
                    .is_ok()
                {
                    chosen = Some((dedication, score));
                    break;
                }
            }
            let Some((dedication, score)) = chosen else {
                return true;
            };
            think!(self.journal(), Diplomacy, Decision,
                   "Dedicating the {age} age to {}", dedication.as_str();
                   "all-lane golden dedication: scored {score:.0} on the live board, \
                    ahead of alphabetical fallback");
        }
    }
}
