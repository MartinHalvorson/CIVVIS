//! `plaza-serves-the-scientist-2`: a Science seat's Plaza city builds its next
//! tier building (the Ancestral Hall, then the Intelligence Agency) as soon as
//! it can, ahead of routine work.
//!
//! ## Why
//!
//! Version 1 (`plaza-serves-the-scientist`) chose WHICH tier buildings a
//! Science seat's Plaza takes; nothing made it take them soon. The tier claim of
//! the day (since removed) waited for the Plaza city's queue to stand empty, and on the live seat it rarely does: Builders for the backlog,
//! Settlers and the production hints fill it first. The Intelligence Agency
//! (+1 Spy slot, every offensive operation one level likelier; plaza
//! buildings cannot be bought) stood buildable in the Plaza city and was never
//! built in 4 of 12 Deity Korea science games of 2026-11-05 after version 1
//! was armed (civvis-20261105T131016Z: buildable from turn 88, never queued in
//! 120 turns), and took a median 18 turns where it was. The one Deity win of
//! the lane (civvis-20261105T122513Z) had it at turn 93, 16 turns after it
//! became buildable, and stole 14 Eurekas.
//!
//! ## What the gene does
//!
//! Inert off, and off a Science aim. On, once a turn: the city holding a
//! Government Plaza whose next tier building
//! (`BasicAi::plaza_building_item_for`, the Science list) is buildable and not
//! already queued takes it at the head of its queue, when the head is routine
//! work (`spy_displaces`: no defensive building,
//! military unit, Settler, Spy, Wonder or project) and the city is neither the
//! plan's threatened city nor attacked in the last [`PLAZA_TIER_ATTACK_MEMORY`]
//! turns. Version 2 carries version 1: either reads the Science tier list.
//! `Kind::OptIn`. Counter `plaza_tier_claims`.
//!
//! ## Version 3: the Plaza itself
//!
//! `plaza-serves-the-scientist-3` (carries versions 1 and 2) claims the
//! Government Plaza district too. The district's own claim
//! (since removed) likewise waited for an idle queue, and on the
//! live Indonesia seat of 2026-11-05 none came: of seven full games from
//! 15:19Z, the Plaza stood by turn 54 in two, at turn 177 in one, and never in
//! four (civvis-20261105T165539Z: buildable from turn 37; the capital built
//! Archers, its Campus and Library, a Settler, an Industrial Zone and a
//! Diplomatic Quarter by turn 80, and no Plaza in 174 turns), so neither tier
//! building, nor the Intelligence Agency's Spy slot, ever came. Version 3:
//! once a turn, on a Science aim, with no Plaza standing or at the head of a
//! queue and no Prophet race open, the capital (once its Campus stands; the
//! Campus comes first) takes the Plaza at the head of its queue under the
//! same displacement rule, else the most productive city with a Plaza site
//! and routine work at its head. Counter `plaza_district_claims`.
//!
//! A city whose head is its first Campus is not that other city
//! ([`AdvancedAi::plaza_city_owes_its_first_campus`], the tier building's rule
//! below): live, the district claim put the Plaza over a claimed first Campus
//! in a city with one district slot (replayed `civvis-t7-20261123T081624Z`
//! t30 with `science-campus-and-library-pass-the-claims` on: Puteoli's
//! Campus, claimed by `campus-claims-the-free-slot` the same frame, went
//! behind the Plaza; across the 38 Science-lane games of
//! 2026-11-23..28 a Government Plaza took the slot of a Campus already on the
//! host's menu 17 times).
//!
//! ## The tier building waits for its city's first Campus
//!
//! The displacement rule calls every district routine work, a first Campus
//! included, so in the Plaza city `campus-claims-the-free-slot` put the Campus
//! at the head and this claim put the Ancestral Hall or the Intelligence
//! Agency back over it in the same frame, turn after turn. Live Deity Rome
//! (6-player Continents, Online, the nine Science-target games of 2026-11-13
//! from 15:57Z): seven games journalled "the Plaza's next tier building goes
//! ahead of campus", 60 city-turns in all, and in the seven cities where the
//! Campus was claimed before it was placed it was placed 9, 14, 24, 25, 26,
//! 30 and 32 turns after its first claim. In `civvis-20261113T164001Z` Antium,
//! the second city, claimed its Campus at t34 and placed it at t58; in
//! `161411Z` the Hall went ahead of the capital's own Campus (claimed t33,
//! placed t47). The Plaza district already waits for the capital's Campus
//! ("the Campus comes first"); the tier building now waits the same way: a
//! Campus district at the head of a city that holds no Campus keeps its
//! queue ([`AdvancedAi::plaza_city_owes_its_first_campus`]). Once the Campus
//! stands, or with anything else at the head, nothing changes.
//!
//! ## A Diplomatic seat's Plaza
//!
//! Version 3 also serves a seat aiming at the Diplomatic Victory, with its own
//! second tier: the Ancestral Hall, then the Foreign Ministry
//! ([`DIPLOMAT_PLAZA_TIERS`]). The Ministry pays 3 Diplomatic Favor a turn
//! (`Expansion2_Buildings.xml`, `BUILDING_GOV_CITYSTATES`; the live favor
//! breakdown reads it as "extra Diplomatic Favor"), and the Plaza and each
//! tier building award a Governor title.
//!
//! No rule built that Plaza. In the live six-player games of 2026-12-04..22 on
//! Emperor and above that ran past turn 90, 99 of 114 Science seats held one by
//! turn 70, against 2 of 11 Diplomatic seats. Six of those 11 never built one,
//! though the host offered it from a median turn 35. Deity
//! `civvis-t11-20261222T211604Z` (won t132) had it on the menu from t24, at one
//! turn's work at best, and never built it. One of the 11 built the Ministry,
//! at t145.
//!
//! Every rule above holds for this seat too: the capital's Campus first, no
//! first Campus displaced, only routine work displaced (never the Statue of
//! Liberty or any other wonder), and never in a threatened or lately attacked
//! city.
//!
//! ## Culture, Religion, Score, and Adaptive lanes
//!
//! Version 3 also builds the Government Plaza and lane-appropriate tier
//! buildings (`DLC/Expansion1/Data/Expansion1_Buildings.xml`:
//! `BUILDING_GOV_WIDE` Ancestral Hall, `BUILDING_GOV_FAITH` Grand Master's
//! Chapel, `BUILDING_GOV_SPIES` Intelligence Agency, `BUILDING_GOV_CITYSTATES`
//! Foreign Ministry) for peaceful and broad-plan lanes that previously never
//! claimed a Plaza after the old idle-queue claim was removed:
//!
//! - **Culture** (`Ancestral Hall` -> `Grand Master's Chapel`): waits for the
//!   capital's Theater Square (or Campus) before placing the Plaza there,
//!   protects Theater Square districts and buildings from displacement, and
//!   yields to Sweden's Queen's Bibliotheque claim (`kristina_builds_here`).
//! - **Religion** (`Ancestral Hall` -> `Grand Master's Chapel`): stands aside
//!   while the Great Prophet race is still open and the seat has no religion,
//!   waits for the capital's Holy Site, and protects Holy Site districts,
//!   buildings, and Prayers from displacement.
//! - **Score / Adaptive (`None`)** (`Ancestral Hall` -> `Intelligence Agency`):
//!   waits for the capital's Campus and matches Science's espionage second tier.
//! - **Domination** keeps its military queues untouched (but see the next
//!   section).
//!
//! To avoid delaying 2nd/3rd-city openings or wartime survival, the Plaza
//! *district* claim on these new lanes requires at least
//! [`NEW_LANE_PLAZA_MIN_CITIES`] cities and peace with majors, while tier
//! buildings still build in an existing Plaza at peace or war (Ancestral Hall
//! and Grand Master's Chapel both pay off during defense).
//!
//! ## `every-plaza-seats-the-ministry`: the Foreign Ministry on every lane
//!
//! Only the Diplomatic seat's Plaza took the Ministry. The Congress decides
//! the game for every lane, though: of 174 games our seats won on 288 Quick
//! tables of six, 116 were Diplomatic victories, 75 of them won by a seat
//! that aims at something else. Favor buys the votes, and filmed seats earn
//! about 4 a turn at turn 125; the Ministry alone pays 3. Of the first 12
//! filmed Series 3 seats, 5 took the Chapel, 2 the Agency and 3 the Ministry.
//!
//! With the gene on and the Diplomatic victory open, the second tier is the
//! Foreign Ministry on every lane, and a Domination seat claims a Plaza by
//! the rule of the other new lanes: at least [`NEW_LANE_PLAZA_MIN_CITIES`]
//! cities and peace with every major. A Plaza that already holds another
//! second-tier building keeps it. With the Diplomatic victory closed, or the
//! gene off, nothing changes.
//!
//! Measured on 576 Quick tables with the filmed seats' votes: 343 wins to 358
//! (95 gained, 80 lost), Favor a turn +2.9 from turn 150, and Science,
//! Culture and cities within 1% at every mark.

use super::*;

/// The Plaza tier buildings of a seat aiming at the Diplomatic Victory, in
/// order. The Hall has no drawback; the Ministry is 3 Favor a turn.
const DIPLOMAT_PLAZA_TIERS: [&str; 2] = ["ancestral_hall", "foreign_ministry"];
const SCIENCE_PLAZA_TIERS: [&str; 2] = ["ancestral_hall", "intelligence_agency"];
const FAITH_PLAZA_TIERS: [&str; 2] = ["ancestral_hall", "grand_masters_chapel"];

/// The Ministry as the journal names it.
const MINISTRY_DESC: &str = "Foreign Ministry (3 Diplomatic Favor a turn)";

/// Minimum city count before non-Science/non-Diplomacy lanes claim the
/// Government Plaza district, matching the opening-expansion floor so 1-2 city
/// starts do not delay their third city.
const NEW_LANE_PLAZA_MIN_CITIES: usize = 3;

/// Turns since a city was last attacked under which it keeps its queue.
const PLAZA_TIER_ATTACK_MEMORY: u32 = 4;

#[derive(Clone, Copy)]
struct PlazaLanePlan {
    lane: &'static str,
    tiers: [&'static str; 2],
    second_tier_desc: &'static str,
    wait_for_theater: bool,
    wait_for_holy_site: bool,
    keep_theater_chain: bool,
    keep_holy_chain: bool,
}

impl AdvancedAi {
    pub fn x_set_key(&mut self, key: u64) {
        self.base.x_key = Some(key);
    }

    /// EXPERIMENT: the drawn wonder goes first in the city that finishes it soonest.
    pub(super) fn x_claim_wonder(&self, g: &mut Game, pid: usize, plan: &StrategicPlan) {
        self.x_fill_land(g, pid, plan);
        self.x_plaza_soon(g, pid, plan);
        for name in crate::ai::X_WONDERS {
            if self.base.x_set(name) && g.turn <= 135 {
                self.x_claim_one_wonder(g, pid, plan, name);
                if std::env::var_os("X_LOG").is_some()
                    && g.cities.values().any(|city| {
                        city.owner == pid
                            && city.wonders.iter().any(|(own, _)| own.as_str() == *name)
                    })
                {
                    eprintln!("XHAS {pid} {name} {}", g.turn);
                }
            }
        }
    }

    /// EXPERIMENT: the Government Plaza takes a queue as soon as it may.
    fn x_plaza_soon(&self, g: &mut Game, pid: usize, plan: &StrategicPlan) {
        let capital_only = self.base.x_set("plaza_capital");
        if !capital_only && !self.base.x_set("plaza_fastest") || g.turn > 80 || self.base.minor {
            return;
        }
        let is_plaza = |item: &Item| matches!(item, Item::District { district, .. } if g.district_family(*district).as_str() == "government_plaza");
        let cities = g.player_city_ids(pid);
        if cities.len() < 3
            || cities.iter().any(|cid| {
                g.cities[cid].queue.first().is_some_and(is_plaza)
                    || g.city_has_district_family(&g.cities[cid], crate::name!("government_plaza"))
            })
        {
            return;
        }
        let mut best: Option<(f64, u32, Item)> = None;
        for cid in cities {
            let city = &g.cities[&cid];
            if capital_only && !city.is_capital
                || plan.threatened_city == Some(cid)
                || city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4
                || Self::early_settler_raider_near(g, pid, city.pos)
            {
                continue;
            }
            let made = g.city_yields(cid).production.max(0.5);
            if let Some(head) = city.queue.first() {
                let left =
                    g.item_cost_for_city(pid, cid, head) - g.item_invested_production(cid, head);
                if left <= 2.0 * made || matches!(head, Item::Unit { unit } if *unit == "settler") {
                    continue;
                }
            }
            let plots: Vec<Item> = g
                .producible_items(pid, cid)
                .into_iter()
                .filter(is_plaza)
                .collect();
            if plots.is_empty() {
                continue;
            }
            let counts = self.counts_without_city_queue(g, pid, cid);
            let worths = self.production_values(g, pid, cid, &plots, plan, counts);
            let Some((plot, _)) =
                plots
                    .into_iter()
                    .zip(worths)
                    .reduce(|a, b| if b.1 > a.1 { b } else { a })
            else {
                continue;
            };
            let turns = g.item_remaining_cost_for_city(pid, cid, &plot)
                / (made * g.item_prod_mult(pid, cid, Some(&plot)).max(0.1));
            if turns <= 14.0 && best.as_ref().is_none_or(|(least, ..)| turns < *least) {
                best = Some((turns, cid, plot));
            }
        }
        let Some((turns, city, item)) = best else {
            return;
        };
        if !self.x_rolling && std::env::var_os("X_LOG").is_some() {
            eprintln!("XPLA {pid} {} {turns:.1}", g.turn);
        }
        let _ = g.apply(pid, &Action::Produce { city, item });
    }

    /// EXPERIMENT: from turn 40 to 110 train Settlers while a free site is worth one.
    fn x_fill_land(&self, g: &mut Game, pid: usize, plan: &StrategicPlan) {
        let width = if self.base.x_set("fill1") {
            1
        } else if self.base.x_set("fill2") {
            2
        } else if self.base.x_set("fill3") {
            3
        } else {
            return;
        };
        if !(40..=110).contains(&g.turn) || self.base.minor {
            return;
        }
        let settler = Item::Unit {
            unit: crate::name!("settler"),
        };
        for _ in 0..width {
            let cities = g.player_city_ids(pid);
            let (walkers, queued) = Self::early_settler_census(g, pid);
            let in_flight = walkers + queued;
            if cities.len() < 3 || in_flight >= width {
                return;
            }
            let mut best: Option<(f64, u32)> = None;
            for cid in cities {
                let city = &g.cities[&cid];
                if city.pop < 3
                    || plan.threatened_city == Some(cid)
                    || city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4
                    || Self::early_settler_raider_near(g, pid, city.pos)
                    || !g.can_produce(pid, cid, &settler)
                {
                    continue;
                }
                let made = g.city_yields(cid).production.max(0.5);
                if let Some(head) = city.queue.first() {
                    let left = g.item_cost_for_city(pid, cid, head)
                        - g.item_invested_production(cid, head);
                    if left <= 2.0 * made
                        || matches!(head, Item::Unit { unit } if *unit == "settler")
                    {
                        continue;
                    }
                }
                let turns = g.item_remaining_cost_for_city(pid, cid, &settler)
                    / (made * g.item_prod_mult(pid, cid, Some(&settler)).max(0.1));
                if turns > 10.0 || best.is_some_and(|(least, _)| least <= turns) {
                    continue;
                }
                if self.settler_site_gate(g, pid, city.pos, in_flight).is_ok() {
                    best = Some((turns, cid));
                }
            }
            let Some((_, city)) = best else {
                return;
            };
            if std::env::var_os("X_LOG").is_some() {
                eprintln!("XFIL {pid} {} {}", g.turn, g.player_city_ids(pid).len());
            }
            let item = settler.clone();
            if g.apply(pid, &Action::Produce { city, item }).is_err() {
                return;
            }
        }
    }

    fn x_claim_one_wonder(&self, g: &mut Game, pid: usize, plan: &StrategicPlan, name: &str) {
        let cities = g.player_city_ids(pid);
        if cities.len() < 3 && g.turn < 40 || plan.threatened_city.is_some() || self.base.minor {
            return;
        }
        if cities.iter().any(|cid| matches!(g.cities[cid].queue.first(), Some(Item::Wonder { wonder, .. }) if wonder.as_str() == name)) {
            return;
        }
        let best_production = cities
            .iter()
            .map(|cid| g.city_yields(*cid).production)
            .fold(0.0_f64, f64::max);
        let mut best: Option<(f64, u32, Item)> = None;
        for cid in cities {
            let production = g.city_yields(cid).production;
            if production < 0.4 * best_production {
                continue;
            }
            if let Some(head) = g.cities[&cid].queue.first() {
                let cost = g.item_cost_for_city(pid, cid, head);
                let paid = g.item_invested_production(cid, head);
                let military =
                    matches!(head, Item::Unit { unit } if g.rules.units[*unit].class == "military");
                if military
                    || cost - paid <= production
                    || (matches!(head, Item::Unit { unit } if *unit == "settler")
                        && paid > 0.25 * cost)
                {
                    continue;
                }
            }
            let Some(pos) = g.wonder_sites(cid, name).into_iter().find(|pos| {
                g.can_produce(
                    pid,
                    cid,
                    &Item::Wonder {
                        wonder: Name::new(name),
                        pos: *pos,
                    },
                )
            }) else {
                continue;
            };
            let item = Item::Wonder {
                wonder: Name::new(name),
                pos,
            };
            let turns = g.item_remaining_cost_for_city(pid, cid, &item) / production.max(0.5);
            if turns <= 16.0 && best.as_ref().is_none_or(|b| turns < b.0) {
                best = Some((turns, cid, item));
            }
        }
        if let Some((_, city, item)) = best {
            if std::env::var_os("X_LOG").is_some() {
                eprintln!("XWON {pid} {name} {}", g.turn);
            }
            let _ = g.apply(pid, &Action::Produce { city, item });
        }
    }
    /// Whether the Science tier list is in force: either version on, on a
    /// Science aim.
    pub(super) fn plaza_serves_science_on(&self) -> bool {
        self.plaza_serves_the_scientist_3 && self.victory_target == Some(VictoryTarget::Science)
    }

    /// Whether the claims below run for a seat aiming at the Diplomatic
    /// Victory. See the module's last section.
    pub(super) fn plaza_serves_the_diplomat_on(&self) -> bool {
        self.plaza_serves_the_scientist_3 && self.victory_target == Some(VictoryTarget::Diplomacy)
    }

    /// `every-plaza-seats-the-ministry`: whether every lane's second tier is
    /// the Foreign Ministry. See the module's last section.
    fn ministry_serves_every_lane(&self, g: &Game) -> bool {
        self.every_plaza_seats_the_ministry && g.victory_conditions.diplomatic
    }

    fn plaza_lane_plan(&self, g: &Game, pid: usize, is_district: bool) -> Option<PlazaLanePlan> {
        let own = self
            .plaza_lane_plan_of_its_own(g, pid, is_district)
            .map(|mut lane| {
                if self.base.x_set("audience_chamber") {
                    lane.tiers[0] = "audience_chamber";
                }
                lane
            });
        if !self.ministry_serves_every_lane(g) {
            return own;
        }
        own.map(|lane| PlazaLanePlan {
            tiers: DIPLOMAT_PLAZA_TIERS,
            second_tier_desc: MINISTRY_DESC,
            ..lane
        })
    }

    fn plaza_lane_plan_of_its_own(
        &self,
        g: &Game,
        pid: usize,
        is_district: bool,
    ) -> Option<PlazaLanePlan> {
        if !self.plaza_serves_the_scientist_3 || self.base.minor || self.base.barb {
            return None;
        }
        let target = self.active_victory_target(g);
        let skip_new_district = is_district
            && (g.at_war_with_a_major(pid)
                || g.player_city_ids(pid).len() < NEW_LANE_PLAZA_MIN_CITIES);
        match target {
            Some(VictoryTarget::Science) => {
                if self.large_no_barbarians_planning_game(g) && skip_new_district {
                    return None;
                }
                Some(PlazaLanePlan {
                    lane: "Science",
                    tiers: SCIENCE_PLAZA_TIERS,
                    second_tier_desc:
                        "Intelligence Agency (a Spy slot and a level on every operation)",
                    wait_for_theater: false,
                    wait_for_holy_site: false,
                    keep_theater_chain: false,
                    keep_holy_chain: false,
                })
            }
            Some(VictoryTarget::Diplomacy) => Some(PlazaLanePlan {
                lane: "Diplomatic",
                tiers: DIPLOMAT_PLAZA_TIERS,
                second_tier_desc: MINISTRY_DESC,
                wait_for_theater: false,
                wait_for_holy_site: false,
                keep_theater_chain: false,
                keep_holy_chain: false,
            }),
            Some(VictoryTarget::Culture) => {
                if skip_new_district || self.base.kristina_builds_here(g, pid) {
                    return None;
                }
                Some(PlazaLanePlan {
                    lane: "Culture",
                    tiers: FAITH_PLAZA_TIERS,
                    second_tier_desc: "Grand Master's Chapel (Faith and Faith-bought land defense)",
                    wait_for_theater: true,
                    wait_for_holy_site: false,
                    keep_theater_chain: true,
                    keep_holy_chain: false,
                })
            }
            Some(VictoryTarget::Religion) => {
                if skip_new_district || self.base.kristina_builds_here(g, pid) {
                    return None;
                }
                if self.prophet_race_open_for(g, pid) && g.players[pid].religion.is_none() {
                    return None;
                }
                Some(PlazaLanePlan {
                    lane: "Religion",
                    tiers: FAITH_PLAZA_TIERS,
                    second_tier_desc: "Grand Master's Chapel (Faith and Faith-bought land defense)",
                    wait_for_theater: false,
                    wait_for_holy_site: true,
                    keep_theater_chain: false,
                    keep_holy_chain: true,
                })
            }
            Some(VictoryTarget::Score) | None => {
                if skip_new_district || self.base.kristina_builds_here(g, pid) {
                    return None;
                }
                Some(PlazaLanePlan {
                    lane: if target.is_some() { "Score" } else { "Empire" },
                    tiers: SCIENCE_PLAZA_TIERS,
                    second_tier_desc:
                        "Intelligence Agency (a Spy slot and a level on every operation)",
                    wait_for_theater: false,
                    wait_for_holy_site: false,
                    keep_theater_chain: false,
                    keep_holy_chain: false,
                })
            }
            Some(VictoryTarget::Domination) => {
                if self.ministry_serves_every_lane(g) && !skip_new_district {
                    Some(PlazaLanePlan {
                        lane: "Domination",
                        tiers: DIPLOMAT_PLAZA_TIERS,
                        second_tier_desc: MINISTRY_DESC,
                        wait_for_theater: false,
                        wait_for_holy_site: false,
                        keep_theater_chain: false,
                        keep_holy_chain: false,
                    })
                } else if self.large_no_barbarians_planning_game(g)
                    && !g.victory_conditions.diplomatic
                    && !skip_new_district
                    && !self.base.kristina_builds_here(g, pid)
                {
                    Some(PlazaLanePlan {
                        lane: "Domination",
                        tiers: SCIENCE_PLAZA_TIERS,
                        second_tier_desc:
                            "Intelligence Agency (a Spy slot and a level on every operation)",
                        wait_for_theater: false,
                        wait_for_holy_site: false,
                        keep_theater_chain: false,
                        keep_holy_chain: false,
                    })
                } else {
                    None
                }
            }
        }
    }

    fn plaza_protected_lane_head(g: &Game, item: &Item, lane: PlazaLanePlan) -> bool {
        if lane.keep_theater_chain {
            let theater = match item {
                Item::District { district, .. } => g.district_family(*district) == "theater_square",
                Item::Building { building } => [
                    crate::name!("amphitheater"),
                    crate::name!("art_museum"),
                    crate::name!("archaeological_museum"),
                    crate::name!("broadcast_center"),
                ]
                .into_iter()
                .any(|family| g.building_is_family(*building, family)),
                _ => false,
            };
            if theater {
                return true;
            }
        }
        if lane.keep_holy_chain {
            let holy = match item {
                Item::District { district, .. } => g.district_family(*district) == "holy_site",
                Item::Building { building } => g
                    .rules
                    .buildings
                    .get(building)
                    .and_then(|spec| spec.district)
                    .is_some_and(|district| g.district_family(district) == "holy_site"),
                Item::Project { project } => *project == "holy_site_prayers",
                _ => false,
            };
            if holy {
                return true;
            }
        }
        false
    }

    /// Whether a city may give the head of its queue to the Plaza: not the
    /// plan's threatened city, not attacked lately, and routine work (or
    /// nothing) at the head.
    fn plaza_may_claim(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
        cid: u32,
        lane: PlazaLanePlan,
    ) -> bool {
        let city = &g.cities[&cid];
        let attacked = city.last_attacked > 0
            && g.turn.saturating_sub(city.last_attacked) <= PLAZA_TIER_ATTACK_MEMORY;
        let near_done_head = |head: &Item| {
            self.near_done_work_finishes
                && plan.strategy != GrandStrategy::Recovery
                && g.item_invested_production(cid, head) > 0.0
                && {
                    let rem_turns = self.production_build_turns(g, pid, cid, head);
                    rem_turns.is_finite()
                        && rem_turns <= super::near_done_work_finishes::NEAR_DONE_MAX_TURNS
                }
        };
        plan.threatened_city != Some(cid)
            && !(self.plays_planning_rules() && plan.strategy == GrandStrategy::Recovery)
            && !attacked
            && city.queue.first().is_none_or(|head| {
                Self::spy_displaces(g, head)
                    && !Self::plaza_protected_lane_head(g, head, lane)
                    && !self.chapel_claim_holds(g, pid, cid, plan, head)
                    && !self.campus_building_claim_holds(g, pid, cid, plan, head)
                    && !(self.plays_planning_rules()
                        && (self.idle_route_trader_holds(g, pid, cid, plan, head)
                            || self.stuck_trade_slot_market_holds(g, pid, cid, plan, head)
                            || self.paused_district_finish_item(g, pid, cid).is_some()
                            || self.pillaged_repair_item(g, pid, cid).is_some()
                            || self.bound_granary_holds(g, pid, cid, plan, head)
                            || self.trade_district_claim_holds(g, pid, cid, plan, head)
                            || self.culture_monument_holds(g, pid, cid, plan, head)
                            || self.capital_door_defender_holds(g, pid, cid, head)
                            || self.post_peace_defender_holds(g, pid, head)
                            || near_done_head(head)))
            })
    }

    /// Version 3 (see the module): the Government Plaza district claims the
    /// capital's queue once its opening specialty district stands, else the
    /// most productive city with a site. Exact no-op with version 3 off.
    pub(super) fn claim_queue_for_the_plaza_district(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) {
        let Some(lane_plan) = self.plaza_lane_plan(g, pid, true) else {
            return;
        };
        if !BasicAi::plaza_absent(g, pid)
            || self.base.plaza_prophet_race_open(g, pid)
            || self.second_city_settler_due(g, pid, plan).is_some()
        {
            return;
        }
        let city_ids = g.player_city_ids(pid);
        let capital = city_ids.iter().copied().find(|cid| {
            let city = &g.cities[cid];
            city.is_capital && city.original_owner == pid
        });
        let opening_first = capital.is_some_and(|cid| {
            let city = &g.cities[&cid];
            if lane_plan.wait_for_theater {
                !g.city_has_district_family(city, crate::name!("theater_square"))
                    && !g.city_has_district_family(city, crate::name!("campus"))
            } else if lane_plan.wait_for_holy_site {
                !g.city_has_district_family(city, crate::name!("holy_site"))
            } else {
                !g.city_has_district_family(city, crate::name!("campus"))
                    || self.capital_builds_its_campus(g, cid)
            }
        });
        let at_capital = capital
            .filter(|cid| !opening_first && self.plaza_may_claim(g, pid, plan, *cid, lane_plan))
            .and_then(|cid| BasicAi::plaza_site_item(g, pid, cid).map(|item| (cid, item)));
        let claim = at_capital.or_else(|| {
            city_ids
                .iter()
                .copied()
                .filter(|cid| {
                    Some(*cid) != capital && self.plaza_may_claim(g, pid, plan, *cid, lane_plan)
                })
                // The city's first Campus at its head keeps it, as it does
                // against the tier building: the Plaza would take the slot.
                .filter(|cid| !Self::plaza_city_owes_its_first_campus(g, *cid))
                .filter_map(|cid| {
                    BasicAi::plaza_site_item(g, pid, cid)
                        .map(|item| (g.city_yields(cid).production, cid, item))
                })
                .max_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)))
                .map(|(_, cid, item)| (cid, item))
        });
        let Some((city, item)) = claim else {
            return;
        };
        // `plaza-waits-for-the-backlog-builder`: the chosen city's backlog
        // Builder goes first; the claim waits rather than move the Plaza to
        // another city. Always false with the gene off.
        if self.plaza_waits_for_the_backlog_builder(g, city, plan, &Self::plain_item(&item)) {
            return;
        }
        let displaced = g.cities[&city]
            .queue
            .first()
            .map(Self::plain_item)
            .unwrap_or_else(|| "nothing".to_string());
        if g.apply(
            pid,
            &Action::Produce {
                city,
                item: item.clone(),
            },
        )
        .is_ok()
        {
            *g.players[pid]
                .counters
                .entry("plaza_district_claims".to_string())
                .or_insert(0) += 1;
            think!(self.journal(), Economy, Decision,
                   "{} starts the Government Plaza for the {} plaza", g.cities[&city].name, lane_plan.lane;
                   "plaza-serves-the-scientist-3: the Plaza goes ahead of {displaced}; its \
                    {} and {} wait on it",
                   lane_plan.tiers[0], lane_plan.second_tier_desc);
        }
    }

    /// Whether the head of `cid`'s queue is the city's first Campus: a Campus
    /// district in a city that holds none. The tier building does not take
    /// its place; see the module.
    fn plaza_city_owes_its_first_campus(g: &Game, cid: u32) -> bool {
        let city = &g.cities[&cid];
        !g.city_has_district_family(city, crate::name!("campus"))
            && matches!(city.queue.first(), Some(Item::District { district, .. })
                if g.district_family(*district) == "campus")
    }

    /// Whether `item` at the head of `cid` is a Government Plaza or Plaza tier
    /// building claimed by `plaza-serves-the-scientist-2/3` that routine
    /// `advanced_production` rescoring should keep on safe cities outside
    /// `GrandStrategy::Recovery`. Always false for legacy / frozen rival chairs.
    pub(super) fn plaza_claim_holds(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
        item: &Item,
    ) -> bool {
        if !self.plays_planning_rules()
            || !self.plaza_serves_the_scientist_3
            || plan.strategy == GrandStrategy::Recovery
            || plan.threatened_city == Some(cid)
        {
            return false;
        }
        let Some(city) = g.cities.get(&cid) else {
            return false;
        };
        if city.owner != pid
            || (city.last_attacked > 0
                && g.turn.saturating_sub(city.last_attacked) <= PLAZA_TIER_ATTACK_MEMORY)
            || !g.can_produce(pid, cid, item)
        {
            return false;
        }
        match item {
            Item::Building { .. } => self.plaza_lane_plan(g, pid, false).is_some_and(|lane| {
                BasicAi::plaza_tier_from(g, pid, cid, lane.tiers).as_ref() == Some(item)
            }),
            Item::District { district, .. }
                if g.district_family(*district) == "government_plaza" =>
            {
                self.plaza_lane_plan(g, pid, true).is_some()
            }
            _ => false,
        }
    }

    /// See the module: the Plaza city's next tier building, from the lane's
    /// own list, claims its queue. Exact no-op with version 3 off.
    pub(super) fn claim_queue_for_the_plaza_tier(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) {
        let Some(lane_plan) = self.plaza_lane_plan(g, pid, false) else {
            return;
        };
        if self.second_city_settler_due(g, pid, plan).is_some() {
            return;
        }
        let claim = g.player_city_ids(pid).into_iter().find_map(|cid| {
            let item = BasicAi::plaza_tier_from(g, pid, cid, lane_plan.tiers)?;
            let city = &g.cities[&cid];
            (!city.queue.contains(&item)
                && !Self::plaza_city_owes_its_first_campus(g, cid)
                && self.plaza_may_claim(g, pid, plan, cid, lane_plan)
                && g.can_produce(pid, cid, &item))
            .then_some((cid, item))
        });
        let Some((city, item)) = claim else {
            return;
        };
        // `plaza-waits-for-the-backlog-builder`: the Plaza city's backlog
        // Builder goes first. Always false with the gene off.
        if self.plaza_waits_for_the_backlog_builder(g, city, plan, &Self::plain_item(&item)) {
            return;
        }
        let displaced = g.cities[&city]
            .queue
            .first()
            .map(Self::plain_item)
            .unwrap_or_else(|| "nothing".to_string());
        if g.apply(
            pid,
            &Action::Produce {
                city,
                item: item.clone(),
            },
        )
        .is_ok()
        {
            *g.players[pid]
                .counters
                .entry("plaza_tier_claims".to_string())
                .or_insert(0) += 1;
            think!(self.journal(), Economy, Decision,
                   "{} starts {} for the {} plaza", g.cities[&city].name, Self::plain_item(&item), lane_plan.lane;
                   "plaza-serves-the-scientist-2: the Plaza's next tier building goes ahead of {displaced}; \
                    a plaza building cannot be bought, and the second tier is the {}",
                   lane_plan.second_tier_desc);
        }
    }
}

#[cfg(test)]
mod tests;
