//! Choose board- and lane-optimal Golden, Heroic, Normal, and Dark Age
//! dedications across all planning seats (`plays_planning_rules`).
//!
//! Under `DedicationChoice::Banking`, Normal and Dark Ages (and Georgia's
//! Strength in Unity) rank dedications by projected Era Score, while Golden
//! and Heroic Ages do not rank at all and fall back to alphabetical order.
//! Moreover, `mirror/dedication_history.rs` recovers only research and
//! construction counts on native boards, leaving `great_person`, `trade_route`,
//! `spy_success`, `corps_kill`, `army_kill`, `artifact`, `robot_kill`, and
//! `city_converted` at zero — so live Normal and Dark Ages tied at zero and
//! picked alphabetical `bodyguard_of_lies` (with zero Spies) or
//! `automaton_warfare` (with zero Giant Death Robots) instead of
//! `sky_and_stars` or `reform_the_coinage`. Even in the simulator, last era's
//! tally scores zero for newly unlocked eras (`heartbeat_of_steam` entering
//! Industrial, `monumentality` entering Classical) and over-credits Ancient
//! Monument completions that will not repeat in Classical. Projecting expected
//! Era Score directly from the live board resolves both.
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
    fn planning_golden_dedication_score(&self, g: &Game, pid: usize, dedication: &str) -> f64 {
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
        let mut under_two_specialty_cities = 0usize;
        let mut coastal_cities = 0usize;
        for &cid in &cids {
            let city = &g.cities[&cid];
            if self.base.naval_city_can_launch(g, cid) {
                coastal_cities += 1;
            }
            let mut city_specialties = 0usize;
            for (&district, &pos) in &city.districts {
                let spec = &g.rules.districts[&district];
                if spec.specialty {
                    city_specialties += 1;
                }
                if g.map.get(pos).is_some_and(|tile| tile.pillaged) {
                    continue;
                }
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
            if city_specialties < 2 {
                under_two_specialty_cities += 1;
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
                // districts; `Other_XP1_or_XP2.sql:220-243`). At peace, value
                // underdeveloped cities (<2 specialty districts) above idle
                // peacetime To Arms (`170`) while staying below wartime To Arms
                // (`410`) and qualifying Heartbeat of Steam (`505+`).
                if bbg {
                    160.0
                        + if expanding { 180.0 } else { 0.0 }
                        + if !at_major_war {
                            (under_two_specialty_cities as f64 * 18.0).min(108.0)
                        } else {
                            0.0
                        }
                        + if coastal_cities >= 2 { 30.0 } else { 0.0 }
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
                } else if at_major_war {
                    310.0
                } else if is_diplomacy {
                    240.0
                } else {
                    170.0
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

    /// Estimate the Era Score that `dedication` will bank over the coming era
    /// in a Normal or Dark Age (or under Georgia's Strength in Unity), reading
    /// each trigger from the live board and blending observed history when
    /// available so native boards without trigger tallies and newly unlocked
    /// eras never collapse to zero-score alphabetical fallbacks.
    fn planning_banking_dedication_score(&self, g: &Game, pid: usize, dedication: &str) -> f64 {
        let Some(spec) = g.rules.dedications.get(dedication) else {
            return 0.0;
        };
        let target = self.active_victory_target(g);
        let strategy = self.plan.as_ref().map(|plan| plan.strategy);
        let is_culture =
            target == Some(VictoryTarget::Culture) || strategy == Some(GrandStrategy::Culture);
        let is_science =
            target == Some(VictoryTarget::Science) || strategy == Some(GrandStrategy::Science);
        let is_religion =
            target == Some(VictoryTarget::Religion) || strategy == Some(GrandStrategy::Religion);
        let is_domination = target == Some(VictoryTarget::Domination)
            || strategy == Some(GrandStrategy::Conquest);

        let _memo = g.query_memo();
        let cids = g.player_city_ids(pid);
        let player = &g.players[pid];
        let at_major_war = g.at_war_with_a_major(pid);
        let desired_cities = self.plan.as_ref().map_or(8, |plan| plan.desired_cities);
        let expanding = cids.len() < desired_cities;
        let new_cities = if expanding {
            (desired_cities - cids.len()).min(3) as f64
        } else {
            0.0
        };

        let building_era = |bspec: &crate::rules::BuildingSpec| -> usize {
            bspec
                .tech
                .and_then(|tech| g.rules.techs.get(&tech))
                .map(|tech| tech.era)
                .or_else(|| {
                    bspec
                        .civic
                        .and_then(|civic| g.rules.civics.get(&civic))
                        .map(|civic| civic.era)
                })
                .unwrap_or(0)
        };
        let building_unlocked_soon = |bspec: &crate::rules::BuildingSpec, max_era: usize| -> bool {
            let tech_ok = bspec.tech.is_none_or(|tech| {
                player.techs.contains(&tech)
                    || g.rules.techs.get(&tech).is_some_and(|t| t.era <= max_era)
            });
            let civic_ok = bspec.civic.is_none_or(|civic| {
                player.civics.contains(&civic)
                    || g.rules.civics.get(&civic).is_some_and(|c| c.era <= max_era)
            });
            tech_ok && civic_ok
        };
        let city_can_host_building =
            |city: &crate::game::City, bname: Name, bspec: &crate::rules::BuildingSpec| -> bool {
                if !bspec.buildable || bspec.government_tier > 0 {
                    return false;
                }
                if bspec.is_wall() && g.tree_effect(pid, crate::name!("urban_defenses")) > 0.0 {
                    return false;
                }
                if let Some(belief) = bspec.worship_belief {
                    let has_worship = city.buildings.iter().any(|&held| {
                        g.rules
                            .buildings
                            .get(held)
                            .is_some_and(|s| s.worship_belief.is_some())
                    });
                    let belief_held = !has_worship
                        && g.city_religion(city).is_some_and(|rel| {
                            g.players.iter().any(|p| {
                                p.religion
                                    .as_deref()
                                    .is_some_and(|r| r.eq_ignore_ascii_case(rel))
                                    && p.religion_beliefs.contains(&belief)
                            })
                        });
                    if !belief_held {
                        return false;
                    }
                }
                if bspec
                    .unique_to
                    .as_deref()
                    .is_some_and(|civ| civ != player.civ.as_str())
                {
                    return false;
                }
                if bspec.replaces.is_none()
                    && g.rules.buildings.values().any(|other| {
                        other.replaces == Some(bname)
                            && other.unique_to.as_deref() == Some(player.civ.as_str())
                    })
                {
                    return false;
                }
                let base_family = bspec.replaces.unwrap_or(bname);
                if city
                    .buildings
                    .iter()
                    .any(|&held| g.building_is_family(held, base_family))
                {
                    return false;
                }
                if bspec
                    .excludes
                    .iter()
                    .any(|&ex| city.buildings.iter().any(|&held| g.building_is_family(held, ex)))
                {
                    return false;
                }
                if !bspec.requires.iter().all(|&req| {
                    city.buildings
                        .iter()
                        .any(|&held| g.building_is_family(held, req))
                }) {
                    return false;
                }
                if !bspec.requires_any.is_empty()
                    && !bspec.requires_any.iter().any(|&req| {
                        city.buildings
                            .iter()
                            .any(|&held| g.building_is_family(held, req))
                    })
                {
                    return false;
                }
                match bspec.district {
                    None => true,
                    Some(dfam) if dfam == "city_center" => true,
                    Some(dfam) => {
                        g.city_has_district_family(city, dfam)
                            || city.queue.first().is_some_and(|item| {
                                matches!(item, Item::District { district, .. } if g.district_family(district) == dfam)
                            })
                    }
                }
            };

        let city_center = crate::name!("city_center");
        let campus_fam = crate::name!("campus");
        let gov_plaza = crate::name!("government_plaza");
        let diplo_quarter = crate::name!("diplomatic_quarter");
        let aqueduct_fam = crate::name!("aqueduct");
        let monument_prod = g.gov_effects(pid).monument_yields.production > 0.0;

        let mut total = 0.0;
        for (trigger, &weight) in &spec.triggers {
            if weight <= 0 {
                continue;
            }
            let points = weight as f64;
            let last = player.last_era_triggers.get(trigger).copied().unwrap_or(0) as f64;
            let expected_count = match trigger.as_str() {
                "district" => {
                    // `PER_DISTRICT_CONSTRUCTED` counts every completed
                    // non-City-Center district. In Classical (`world_era == 1`),
                    // Series 5 seats complete ~4.16 districts on average versus
                    // ~7.52 in Medieval+ once Production scales up.
                    let mut open_slots = 0usize;
                    let mut queued = 0usize;
                    let mut has_plaza = false;
                    let mut has_dq = false;
                    for &cid in &cids {
                        let city = &g.cities[&cid];
                        let cap = (1 + (city.pop as i32 - 1).max(0) / 3) as usize;
                        let built = city
                            .districts
                            .keys()
                            .filter(|d| g.rules.districts.get(*d).is_some_and(|s| s.specialty))
                            .count();
                        open_slots += cap.saturating_sub(built).min(2);
                        if g.city_has_district_family(city, gov_plaza) {
                            has_plaza = true;
                        }
                        if g.city_has_district_family(city, diplo_quarter) {
                            has_dq = true;
                        }
                        if city
                            .queue
                            .first()
                            .is_some_and(|item| matches!(item, Item::District { .. }))
                        {
                            queued += 1;
                        }
                    }
                    let slot_rate = if g.world_era <= 1 { 0.45 } else { 0.68 };
                    let new_city_rate = if g.world_era <= 1 { 0.45 } else { 0.75 };
                    let mut non_specialty = 0.0;
                    if !has_plaza && cids.len() >= 3 {
                        non_specialty += 0.55;
                    }
                    if !has_dq && cids.len() >= 4 && g.world_era >= 2 {
                        non_specialty += 0.40;
                    }
                    let _ = aqueduct_fam;
                    let board_est = queued as f64 * 0.45
                        + (open_slots.min(cids.len() + 2) as f64 * slot_rate)
                        + non_specialty
                        + new_cities * new_city_rate;
                    if last > 0.0 && g.world_era >= 2 {
                        0.70 * last + 0.30 * board_est
                    } else {
                        board_est.max(last)
                    }
                }
                "eureka" => {
                    let open_techs = g
                        .rules
                        .techs
                        .iter()
                        .filter(|(name, tspec)| {
                            !player.techs.contains(*name)
                                && !player.boosted_techs.contains(*name)
                                && tspec.era <= g.world_era + 1
                                && tspec.era + 1 >= g.world_era
                        })
                        .count();
                    let rate = if is_science { 0.46 } else { 0.38 };
                    let board_est = (open_techs as f64 * rate).clamp(1.0, 6.0);
                    if last > 0.0 && g.world_era >= 2 {
                        0.75 * last + 0.25 * board_est
                    } else if last > 0.0 {
                        0.45 * last + 0.55 * board_est
                    } else {
                        board_est
                    }
                }
                "science_building" => {
                    let writing_open =
                        player.techs.contains(&crate::name!("writing")) || g.world_era >= 1;
                    let mut avail_now = 0.0;
                    for &cid in &cids {
                        let city = &g.cities[&cid];
                        let mut city_blds = 0.0_f64;
                        for (&bname, bspec) in g.rules.buildings.iter() {
                            if bspec.yields.science <= 0.0
                                || !city_can_host_building(city, bname, bspec)
                            {
                                continue;
                            }
                            if building_unlocked_soon(bspec, g.world_era) {
                                city_blds += 0.85;
                            } else if building_unlocked_soon(bspec, g.world_era + 1) {
                                city_blds += 0.45;
                            }
                        }
                        if city_blds == 0.0
                            && g.world_era <= 2
                            && writing_open
                            && !g.city_has_district_family(city, campus_fam)
                        {
                            let cap = (1 + (city.pop as i32 - 1).max(0) / 3) as usize;
                            let built = city
                                .districts
                                .keys()
                                .filter(|d| g.rules.districts.get(*d).is_some_and(|s| s.specialty))
                                .count();
                            if built < cap {
                                city_blds += if is_science { 0.45 } else { 0.22 };
                            }
                        }
                        avail_now += city_blds.min(1.2);
                    }
                    if g.world_era <= 2 && is_science {
                        avail_now += new_cities * 0.35;
                    }
                    if last > 0.0 && g.world_era >= 2 {
                        0.65 * last + 0.35 * avail_now
                    } else {
                        avail_now
                    }
                }
                "inspiration" => {
                    let open_civics = g
                        .rules
                        .civics
                        .iter()
                        .filter(|(name, cspec)| {
                            !player.civics.contains(*name)
                                && !player.boosted_civics.contains(*name)
                                && cspec.era <= g.world_era + 1
                                && cspec.era + 1 >= g.world_era
                        })
                        .count();
                    let rate = if is_culture { 0.38 } else { 0.22 };
                    let board_est = (open_civics as f64 * rate).clamp(0.6, 4.5);
                    if last > 0.0 && g.world_era >= 2 {
                        0.75 * last + 0.25 * board_est
                    } else if last > 0.0 {
                        0.35 * last + 0.65 * board_est
                    } else {
                        board_est
                    }
                }
                "culture_building" => {
                    // Ancient Monument completions do not repeat in cities that
                    // already hold a Monument; count only actually unbuilt
                    // Monuments and hosted Theater Square / Entertainment
                    // buildings whose prerequisites already stand.
                    let monument_wt = if is_culture || monument_prod {
                        0.55
                    } else {
                        0.35
                    };
                    let mut avail_now = new_cities * if is_culture || monument_prod {
                        0.45
                    } else {
                        0.30
                    };
                    for &cid in &cids {
                        let city = &g.cities[&cid];
                        let mut city_blds = 0.0_f64;
                        for (&bname, bspec) in g.rules.buildings.iter() {
                            if bspec.yields.culture <= 0.0
                                || !city_can_host_building(city, bname, bspec)
                            {
                                continue;
                            }
                            let is_center = bspec.district == Some(city_center);
                            if building_unlocked_soon(bspec, g.world_era) {
                                city_blds += if is_center { monument_wt } else { 0.85 };
                            } else if building_unlocked_soon(bspec, g.world_era + 1) {
                                city_blds += 0.40;
                            }
                        }
                        avail_now += city_blds.min(1.2);
                    }
                    if last > 0.0 && g.world_era >= 2 {
                        0.65 * last + 0.35 * avail_now
                    } else {
                        avail_now
                    }
                }
                "city_converted" => {
                    let can_convert = player.religion.is_some()
                        || player.prophet_pending
                        || (is_religion && self.prophet_race_open_for(g, pid));
                    if !can_convert {
                        0.0
                    } else {
                        let faith_pt: f64 = cids
                            .iter()
                            .map(|&cid| g.city_yields(cid).faith)
                            .sum::<f64>()
                            + g.player_yield_extras(pid).faith;
                        let faith_horizon = player.faith + 18.0 * faith_pt.max(0.0);
                        let own_unconverted = match player.religion.as_deref() {
                            Some(rel) => cids
                                .iter()
                                .filter(|&&cid| g.city_religion(&g.cities[&cid]) != Some(rel))
                                .count() as f64,
                            None => cids.len() as f64 * 0.7,
                        };
                        let faith_per_conversion =
                            (110.0 * (g.max_turns.max(125) as f64 / 500.0)).max(45.0);
                        let spread_budget =
                            (faith_horizon / faith_per_conversion).clamp(0.5, 8.0);
                        let board_est = (own_unconverted * 0.70 + spread_budget * 0.75).min(9.0);
                        if last > 0.0 {
                            (0.75 * last + 0.25 * board_est).max(board_est * 0.85)
                        } else {
                            board_est
                        }
                    }
                }
                "great_person" => {
                    let rates = g.great_person_points_per_turn(pid);
                    let mut expected_gp = 0.0;
                    for (kind, rate) in rates {
                        if rate <= 0.0 {
                            continue;
                        }
                        if kind == "prophet"
                            && (player.religion.is_some()
                                || player.prophet_pending
                                || !self.prophet_race_open_for(g, pid))
                        {
                            continue;
                        }
                        let cost = g.gp_cost(pid, &kind).max(1.0);
                        let banked = player.gpp.get(&kind).copied().unwrap_or(0.0).min(cost);
                        expected_gp += ((banked + AGE_TURNS * rate) / cost).min(3.0);
                    }
                    let base_floor = if !cids.is_empty() { 0.35 } else { 0.0 };
                    let board_est = expected_gp + base_floor;
                    if last > 0.0 {
                        (0.75 * last + 0.25 * board_est).max(board_est * 0.75)
                    } else {
                        board_est
                    }
                }
                "aerodrome_building" => {
                    let aerodrome = crate::name!("aerodrome");
                    let mut aero_est = 0.0_f64;
                    for &cid in &cids {
                        let city = &g.cities[&cid];
                        if g.city_has_district_family(city, aerodrome) {
                            for (&bname, bspec) in g.rules.buildings.iter() {
                                if bspec.district == Some(aerodrome)
                                    && city_can_host_building(city, bname, bspec)
                                    && building_unlocked_soon(bspec, g.world_era + 1)
                                {
                                    aero_est += 0.75;
                                }
                            }
                        } else if city.queue.first().is_some_and(|item| {
                            matches!(item, Item::District { district, .. } if g.district_family(district) == aerodrome)
                        }) {
                            aero_est += 0.85;
                        }
                    }
                    aero_est.max(last)
                }
                "trade_route" => {
                    let active = g.active_routes(pid).max(0) as f64;
                    let cap = g.trade_capacity(pid).max(0) as f64;
                    let effective_routes = active.max(cap * 0.85);
                    let speed_scale = (250.0 / g.max_turns.max(125) as f64).clamp(0.6, 1.4);
                    let board_est = effective_routes * 1.20 * speed_scale;
                    if last > 0.0 {
                        0.75 * last + 0.25 * board_est
                    } else {
                        board_est
                    }
                }
                "industrial_building" => {
                    // In BBG Renaissance (`world_era == 3`), Era-4+ buildings
                    // belong to the next era unless already unlocked; in
                    // Era 4+ (`world_era >= 4`), hosted Industrial+ buildings
                    // whose prerequisites stand are buildable now.
                    let mut ind_est = 0.0;
                    for &cid in &cids {
                        let city = &g.cities[&cid];
                        let mut city_ind = 0.0_f64;
                        for (&bname, bspec) in g.rules.buildings.iter() {
                            if building_era(bspec) < 4
                                || !city_can_host_building(city, bname, bspec)
                            {
                                continue;
                            }
                            let known = bspec.tech.is_none_or(|t| player.techs.contains(&t))
                                && bspec.civic.is_none_or(|c| player.civics.contains(&c));
                            if known {
                                city_ind += 0.90;
                            } else if g.world_era >= 4 && building_unlocked_soon(bspec, g.world_era)
                            {
                                city_ind += 0.70;
                            } else if g.world_era >= 4
                                && building_unlocked_soon(bspec, g.world_era + 1)
                            {
                                city_ind += 0.30;
                            } else if g.world_era == 3 && building_unlocked_soon(bspec, 4) {
                                city_ind += 0.15;
                            }
                        }
                        ind_est += city_ind.min(1.3);
                    }
                    if last > 0.0 {
                        0.70 * last + 0.30 * ind_est
                    } else {
                        ind_est
                    }
                }
                "corps_kill" => {
                    let mut corps_or_armies = 0usize;
                    for u in g.units.values().filter(|u| u.owner == pid) {
                        if u.formation >= 1 && g.rules.units[u.kind].strength > 0.0 {
                            corps_or_armies += 1;
                        }
                    }
                    let can_form = player.civics.contains(&crate::name!("nationalism"))
                        || corps_or_armies > 0;
                    let board_est = if (at_major_war || is_domination) && can_form {
                        (corps_or_armies.max(if at_major_war { 2 } else { 1 }) as f64 * 0.75)
                            .min(6.0)
                    } else {
                        0.0
                    };
                    if last > 0.0 && (at_major_war || is_domination) {
                        0.40 * last + 0.60 * board_est
                    } else {
                        board_est
                    }
                }
                "army_kill" => {
                    let armies = g
                        .units
                        .values()
                        .filter(|u| {
                            u.owner == pid
                                && u.formation >= 2
                                && g.rules.units[u.kind].strength > 0.0
                        })
                        .count();
                    let can_form =
                        player.civics.contains(&crate::name!("mobilization")) || armies > 0;
                    let board_est = if (at_major_war || is_domination) && can_form {
                        (armies.max(1) as f64 * 0.65).min(4.0)
                    } else {
                        0.0
                    };
                    if last > 0.0 && (at_major_war || is_domination) {
                        0.40 * last + 0.60 * board_est
                    } else {
                        board_est
                    }
                }
                "continent_or_wonder" => {
                    let coastal = cids
                        .iter()
                        .any(|&cid| self.base.naval_city_can_launch(g, cid));
                    if g.world_era <= 3 && coastal {
                        0.25
                    } else {
                        0.0
                    }
                }
                "naval_kill" => {
                    if !at_major_war && !is_domination {
                        0.0
                    } else {
                        let ships = g
                            .units
                            .values()
                            .filter(|u| {
                                u.owner == pid
                                    && g.rules.units[u.kind].domain.as_deref() == Some("sea")
                                    && g.rules.units[u.kind].strength > 0.0
                            })
                            .count();
                        (ships as f64 * 0.50).min(4.0).max(0.4 * last)
                    }
                }
                "spy_success" => {
                    let sim_spies = g.spies.values().filter(|s| s.owner == pid).count();
                    let unit_spies = g
                        .units
                        .values()
                        .filter(|u| u.owner == pid && u.kind == "spy")
                        .count();
                    let travelling = g.observed_spies_travelling.unwrap_or(0).max(0) as usize;
                    let queued_spies = cids
                        .iter()
                        .filter(|&&cid| {
                            g.cities[&cid].queue.first().is_some_and(|item| match item {
                                Item::Unit { unit } => unit.as_str() == "spy",
                                Item::Building { building } => {
                                    building.as_str() == "intelligence_agency"
                                }
                                _ => false,
                            })
                        })
                        .count();
                    let total_spies = sim_spies.max(unit_spies + travelling) as f64
                        + queued_spies as f64 * 0.5;
                    let board_est = total_spies * 1.15;
                    if last > 0.0 && total_spies > 0.0 {
                        0.40 * last + 0.60 * board_est
                    } else {
                        board_est
                    }
                }
                "artifact" => {
                    let arch_units = g
                        .units
                        .values()
                        .filter(|u| u.owner == pid && u.kind == "archaeologist")
                        .count() as f64;
                    let arch_museums = cids
                        .iter()
                        .filter(|&&cid| {
                            g.cities[&cid]
                                .buildings
                                .iter()
                                .any(|&b| b == "archaeological_museum")
                        })
                        .count() as f64;
                    let board_est = (arch_units * 1.8 + arch_museums * 0.9).min(6.0);
                    board_est.max(0.5 * last)
                }
                "robot_kill" => {
                    let gdrs = g
                        .units
                        .values()
                        .filter(|u| u.owner == pid && u.kind == "giant_death_robot")
                        .count()
                        + cids
                            .iter()
                            .filter(|&&cid| {
                                g.cities[&cid].queue.first().is_some_and(|item| {
                                    matches!(item, Item::Unit { unit } if unit.as_str() == "giant_death_robot")
                                })
                            })
                            .count();
                    if gdrs > 0 && (at_major_war || is_domination) {
                        (gdrs as f64 * 2.5).max(last)
                    } else {
                        0.0
                    }
                }
                _ => last,
            };
            total += points * expected_count;
        }
        // Small deterministic tie-break against dead unit-dependent quests so an
        // empire with zero Spies, Robots, Archaeologists, or Religion never
        // defaults alphabetically into a zero-scoring Dedication.
        if total <= 0.01 {
            match dedication {
                "automaton_warfare" | "exodus_of_the_evangelists" => -0.5,
                "bodyguard_of_lies" | "wish_you_were_here" | "hic_sunt_dracones" | "to_arms" => {
                    -0.25
                }
                _ => total,
            }
        } else {
            total
        }
    }

    /// Pick Golden, Heroic, Normal, or Dark Age dedications by live board and
    /// lane value instead of alphabetical or empty-history fallback. Returns
    /// `true` when it handled the choice; `false` for frozen/non-planning seats
    /// or non-`Banking` test overrides so the caller runs `choose_dedications`.
    pub(super) fn choose_planning_golden_dedications(&mut self, g: &mut Game, pid: usize) -> bool {
        if !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
            || pid >= g.players.len()
        {
            return false;
        }
        let is_golden = matches!(g.players[pid].age.as_str(), "golden" | "heroic");
        let banks_in_golden = is_golden && g.civ_effect(pid, "golden_dedication_era_score") > 0.0;
        let pure_banking = !is_golden;
        if pure_banking && self.base.w.dedication_choice != crate::ai::DedicationChoice::Banking {
            return false;
        }
        let age = g.players[pid].age.clone();
        let is_religion = self.active_victory_target(g) == Some(VictoryTarget::Religion)
            || self
                .plan
                .as_ref()
                .is_some_and(|plan| plan.strategy == GrandStrategy::Religion);
        loop {
            let mut offered = g.available_dedications(pid);
            if offered.is_empty() {
                return true;
            }
            let max_sim_projected = if pure_banking && g.host_observed.is_empty() {
                offered
                    .iter()
                    .map(|d| g.projected_dedication_score(pid, d.as_str()))
                    .max()
                    .unwrap_or(0)
            } else {
                0
            };
            // In headless simulations `last_era_triggers` already records all
            // 14 trigger types, whereas native boards only recover research and
            // building counts. Keep non-zero simulator trigger tallies outside
            // Era-1 non-Religion Monument mirages (using board projection to
            // break ties), while using full board projection on all native
            // boards, all zero-score ties, Era-1 non-Religion openings, and
            // Georgia's Golden Age.
            let use_sim_tally =
                max_sim_projected > 0 && (g.world_era >= 2 || is_religion);
            let mut scored: Vec<(f64, Name)> = offered
                .drain(..)
                .map(|dedication| {
                    let name = dedication.as_str();
                    let score = if pure_banking {
                        let board_proj = self.planning_banking_dedication_score(g, pid, name);
                        if use_sim_tally {
                            g.projected_dedication_score(pid, name) as f64
                                + 0.01 * board_proj.max(0.0)
                        } else {
                            board_proj
                        }
                    } else if banks_in_golden {
                        self.planning_golden_dedication_score(g, pid, name)
                            + 18.0 * self.planning_banking_dedication_score(g, pid, name).max(0.0)
                    } else {
                        self.planning_golden_dedication_score(g, pid, name)
                    };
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
            if pure_banking {
                think!(self.journal(), Diplomacy, Decision,
                       "Dedicating the {age} age to {}", dedication.as_str();
                       "board-projected banking dedication: projected {score:.1} Era Score \
                        on the live board");
            } else {
                think!(self.journal(), Diplomacy, Decision,
                       "Dedicating the {age} age to {}", dedication.as_str();
                       "all-lane golden dedication: scored {score:.0} on the live board, \
                        ahead of alphabetical fallback");
            }
        }
    }
}
