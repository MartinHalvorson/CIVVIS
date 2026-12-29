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
        let own = self.plaza_lane_plan_of_its_own(g, pid, is_district);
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
            Some(VictoryTarget::Science) => Some(PlazaLanePlan {
                lane: "Science",
                tiers: SCIENCE_PLAZA_TIERS,
                second_tier_desc: "Intelligence Agency (a Spy slot and a level on every operation)",
                wait_for_theater: false,
                wait_for_holy_site: false,
                keep_theater_chain: false,
                keep_holy_chain: false,
            }),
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
            Some(VictoryTarget::Domination) => (self.ministry_serves_every_lane(g)
                && !skip_new_district)
                .then_some(PlazaLanePlan {
                    lane: "Domination",
                    tiers: DIPLOMAT_PLAZA_TIERS,
                    second_tier_desc: MINISTRY_DESC,
                    wait_for_theater: false,
                    wait_for_holy_site: false,
                    keep_theater_chain: false,
                    keep_holy_chain: false,
                }),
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
        // EXPERIMENT ONLY: `CIVVIS_EXP_TIER` lets a standing Plaza's next building go ahead of
        // more. 1: also of soldiers while at peace, of projects and of held routine work.
        // 2: also of a Settler.
        static TIER_MODE: std::sync::OnceLock<u8> = std::sync::OnceLock::new();
        let tier_mode = *TIER_MODE.get_or_init(|| std::env::var("CIVVIS_EXP_TIER").ok().and_then(|m| m.parse().ok()).unwrap_or(0));
        if tier_mode > 0
            && self.plays_planning_rules()
            && plan.threatened_city != Some(cid)
            && plan.strategy != GrandStrategy::Recovery
            && !attacked
            && g.city_has_district_family(city, crate::name!("government_plaza"))
            && !city.queue.first().is_some_and(&near_done_head)
            && city.queue.first().is_none_or(|head| match head {
                Item::Building { building } => !g.rules.is_wall(*building),
                Item::Unit { unit } if *unit == "settler" => tier_mode >= 2,
                Item::Unit { unit } if g.rules.units.get(unit).is_some_and(|u| u.class == "military") => !g.at_war_with_a_major(pid),
                Item::Unit { unit } => *unit != "spy",
                Item::District { .. } | Item::Project { .. } => true,
                _ => false,
            })
        {
            return true;
        }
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
        // EXPERIMENT ONLY, never to be committed: `CIVVIS_EXP_PLAZA` keeps the Plaza out of weak
        // cities. 1: only a city with at least half the Production of the best city that has a
        // site, the capital counted, takes it. 2: the capital is left out of both sides.
        // 3: as 1, and the capital may take it before its Campus stands.
        static PLAZA_MODE: std::sync::OnceLock<u8> = std::sync::OnceLock::new();
        let plaza_mode = if self.plays_planning_rules() {
            *PLAZA_MODE.get_or_init(|| std::env::var("CIVVIS_EXP_PLAZA").ok().and_then(|m| m.parse().ok()).unwrap_or(0))
        } else {
            0
        };
        let floor = if plaza_mode == 0 {
            0.0
        } else {
            city_ids
                .iter()
                .copied()
                .filter(|cid| plaza_mode != 2 || Some(*cid) != capital)
                .filter(|cid| BasicAi::plaza_site_item(g, pid, *cid).is_some())
                .map(|cid| g.city_yields(cid).production)
                .fold(0.0, f64::max)
                * 0.5
        };
        let at_capital = at_capital.or_else(|| {
            capital
                .filter(|cid| plaza_mode == 3 && self.plaza_may_claim(g, pid, plan, *cid, lane_plan) && !Self::plaza_city_owes_its_first_campus(g, *cid))
                .and_then(|cid| BasicAi::plaza_site_item(g, pid, cid).map(|item| (cid, item)))
        });
        let claim = at_capital.or_else(|| {
            city_ids
                .iter()
                .copied()
                .filter(|cid| {
                    Some(*cid) != capital && self.plaza_may_claim(g, pid, plan, *cid, lane_plan)
                })
                .filter(|cid| g.city_yields(*cid).production >= floor)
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
            if std::env::var_os("CIVVIS_EXP_LEADER_LOG").is_some() && self.plays_planning_rules() {
                let mut by: Vec<f64> = city_ids.iter().map(|c| g.city_yields(*c).production).collect();
                by.sort_by(|a, b| b.total_cmp(a));
                eprintln!("PLAZADIAG {{\"pid\":{pid},\"turn\":{},\"prod\":{:.0},\"cities\":{:.0?},\"capital\":{},\"over\":\"{displaced}\"}}", g.turn, g.city_yields(city).production, by, Some(city) == capital);
            }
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
        if std::env::var_os("CIVVIS_EXP_LEADER_LOG").is_some() && self.plays_planning_rules() {
            if let Some((cid, item)) = g.player_city_ids(pid).into_iter().find_map(|cid| Some((cid, BasicAi::plaza_tier_from(g, pid, cid, lane_plan.tiers)?))) {
                let city = &g.cities[&cid];
                eprintln!("TIERDIAG {{\"pid\":{pid},\"turn\":{},\"want\":\"{}\",\"head\":\"{}\",\"kind\":\"{}\",\"prod\":{:.0},\"left\":{:.0},\"may\":{},\"threat\":{},\"attacked\":{},\"recovery\":{},\"war\":{},\"stage\":\"{}\"}}", g.turn, Self::plain_item(&item),
                    city.queue.first().map(Self::plain_item).unwrap_or_default(),
                    match city.queue.first() { None => "none", Some(Item::Building { .. }) => "building", Some(Item::District { .. }) => "district", Some(Item::Unit { unit }) if *unit == "settler" => "settler", Some(Item::Unit { unit }) if g.rules.units.get(unit).is_some_and(|u| u.class == "military") => "military", Some(Item::Unit { .. }) => "civilian", Some(Item::Project { .. }) => "project", Some(Item::Wonder { .. }) => "wonder", _ => "other" },
                    g.city_yields(cid).production, self.production_build_turns(g, pid, cid, &item), self.plaza_may_claim(g, pid, plan, cid, lane_plan),
                    plan.threatened_city == Some(cid), city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= PLAZA_TIER_ATTACK_MEMORY, plan.strategy == GrandStrategy::Recovery, g.at_war_with_a_major(pid), Self::plain_item(&item));
            }
        }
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
