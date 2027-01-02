//! `no-city-limit`: the empire has no city target of its own. It settles
//! every seat it can hold for as long as the city founded there is expected
//! to earn more than the same Production spent at home, and it trains
//! several Settlers at once to get there.
//!
//! ## Why
//!
//! Operator, 2026-11-11: *"Remove the civvis city limit. We should build
//! cities whenever there is good land to settle and we expect the value
//! produced by the city to exceed whatever the opportunity cost is. Try to
//! build 15-20 cities per game + whatever cities we can take. Go wide and
//! really push the benefits to going wide to the extremes."*
//!
//! Three constants made the limit. [`SHARED_CITY_TARGET_FLOOR`] is the
//! ceiling in practice under `rapid-city-expansion-2`: 208 of 242 live Deity
//! boards at the cap read exactly ten wanted (2026-11-08/09).
//! `good-land-lifts-the-city-target` stops at twelve, and the Science
//! contract at twelve. Behind the target, the Settler claims
//! (`early-settler-floor`, `holdable-land-keeps-settling`) train one Settler
//! at a time, none at all while any city is threatened or any major is at
//! war with us, and the opening floor stops at six cities: the live Deity
//! seat held 5.7 cities at turn 100 against 8.9 for the best rival it had
//! met, and a city trained a Settler on 29 of the 80 turns from 21 to 100.
//!
//! ## The test: does the city pay
//!
//! A Settler is worth training when the city it founds is expected to add
//! more Science and Culture before the game ends than the same Production
//! would add spent on the cities the empire already holds
//! ([`AdvancedAi::settler_pay_floor`]). Every figure is from the site's own
//! worlds (4 majors, Prince, Online, the deployment genome; 2026-11-11), where
//! two majors played a first cut of this gene with a looser test and two
//! played stock:
//!
//! - **The alternative.** Each Online turn, a Settler's Production spent at
//!   home returns [`NO_CITY_LIMIT_ALTERNATIVE_RETURN`] of itself (4%) in
//!   Science or Culture: a University is 125 Production for about 5 Science.
//!   The wide majors trained eleven more Settlers by turn 150 and their five
//!   oldest cities made 17.7 Science each against 34.6 for the stock majors'
//!   (7.4 buildings against 12.3): about 85 Science a turn, the eleven
//!   Settlers' Production at that rate.
//! - **The city.** It adds nothing for
//!   [`NO_CITY_LIMIT_DELAY_STANDARD_TURNS`] standard turns and then
//!   [`NO_CITY_LIMIT_YIELD_SLOPE`] more each standard turn (half a yield a
//!   turn, each Online turn). A stock major's sixth to tenth city made 5
//!   Science at age 30 and 23 at age 80; the wide majors' sixteenth and later
//!   cities, founded after turn 125, made 3 by turn 150 and 70% of them were
//!   short of Amenities.
//! - **The seat.** A seat worth nothing earns
//!   [`NO_CITY_LIMIT_BARE_SHARE`] of that slope and one worth
//!   [`NO_CITY_LIMIT_PAR_WORTH`] all of it, to
//!   [`NO_CITY_LIMIT_WORTH_CAP`].
//! - **The risk and the road.** [`NO_CITY_LIMIT_FOUNDS`] of Settlers found
//!   their city (5.35 of 6.4 born in the live Deity games), and it stands
//!   [`NO_CITY_LIMIT_LEAD_STANDARD_TURNS`] standard turns after the decision.
//!   The citizen the Settler takes costs [`NO_CITY_LIMIT_CITIZEN_YIELD`] a
//!   turn for [`NO_CITY_LIMIT_CITIZEN_STANDARD_TURNS`] standard turns.
//! - **The horizon.** The game is expected to end at
//!   [`NO_CITY_LIMIT_EXPECTED_END_SHARE`] of its turn limit.
//!
//! The test has no city count in it. The limit it leaves is the one Civ VI
//! sets: every Settler costs more than the last, so each city must be founded
//! sooner than the one before, on a better seat, or with cheaper Settlers.
//! At Online speed the sixth Settler (115 Production) pays on any seat the
//! ordinary gate accepts until turn 125, the eleventh (190) until turn 107
//! and the sixteenth (265) until turn 90, and none pays from turns 135, 120
//! and 110. Colonization or the Ancestral Hall makes a Settler half again
//! cheaper and moves each of those fifteen to twenty turns later. The first cut paid for nine cities a game after turn 100 and
//! its majors won 5 of 16 worlds against the stock pair.
//!
//! ## What the gene does
//!
//! 1. **Target.** After `assess` settles the plan's own target,
//!    [`AdvancedAi::note_no_city_limit_target`] counts the free seats that
//!    pay: on the Settler gates' site list from every city we hold, worth the
//!    gate floor and the pay floor, acceptable to the walker, clear of every
//!    charted rival city by the holdable-land distance, inside the walker's
//!    own Loyalty forecast, [`SETTLEMENT_SPACING`] apart. The settlement
//!    target every Settler path reads (`settlement_target`) becomes the
//!    cities held, plus walking Settlers, plus those seats: never below the
//!    plan's target and with no ceiling.
//! 2. **The plan keeps its own number.** `plan.desired_cities` is unchanged,
//!    so the grand strategy leaves its expansion half when it did before and
//!    a war lane goes to war on time; the Settlers keep coming from the
//!    claims below under whatever strategy is in force.
//! 3. **Pipeline.** [`AdvancedAi::no_city_limit_width`] Settlers may be
//!    walking or in production at once: one, plus one for every
//!    [`NO_CITY_LIMIT_CITIES_PER_SETTLER`] cities while the empire fields a
//!    soldier for every city, to at most [`NO_CITY_LIMIT_MAX_WIDTH`]. Both
//!    Settler claims and the ordinary pipeline read it.
//! 4. **The claims stay open.** The opening floor fills to the whole target
//!    instead of six. The mid-game claim runs from the first turn it has a
//!    paying seat and passes over only the threatened city and the cities
//!    within [`NO_CITY_LIMIT_FRONT_TILES`] of it rather than the whole
//!    empire. A barbarian raider in a city's home ring stops its Settler
//!    only while the city has no garrison
//!    ([`AdvancedAi::no_city_limit_raider_holds`]): in the live Deity games
//!    a raider in the ring was the top reason a city trained no Settler
//!    before turn 60. Recovery still stops every claim.
//! 5. **Through a war.** The claims keep training while the army has a
//!    soldier for every city, in the cities with no visible enemy soldier
//!    within [`NO_CITY_LIMIT_WAR_CITY_TILES`], for seats no enemy soldier
//!    stands near. A Settler trained beside the front would only shelter in
//!    its city (`settler-shelters-from-the-war`): in the first paired games
//!    two front-line cities held sheltering Settlers for 891 unit-turns.
//!    Recovery is treated as a war like any other. At Deity the plan reads
//!    Recovery whenever a rival at war with us is a quarter stronger, which
//!    is most wars: in 69 live games it stopped every Settler in 584 of
//!    1,823 mid-game checks, most of them with no city threatened.
//! 5b. **Seats past the young cities.** A city with no seat left inside the
//!    ordinary radius trains for one within
//!    [`NO_CITY_LIMIT_FAR_SEAT_RADIUS`]; the site list already prices the
//!    longer walk. In those live games the cities able to train a Settler
//!    were the old ones, the free seats lay beside the young ones, and "no
//!    holdable seat" passed a city over 565 times; a Settler was in
//!    production on 8% of city-turns from turn 61 to 100.
//!
//! 6. **The Ancestral Hall.** While seats that pay are free, the Government
//!    Plaza and the Ancestral Hall are priced as `expansion-hall` and
//!    `expansion-hall-district` price them for a land grab: the Hall's +50%
//!    toward Settlers in its own city moves every bar above fifteen to
//!    twenty turns later for the Settlers trained there, and its free
//!    Builder in each new city is what a young city lacks.
//!
//! A calibrated chair (`rival-pace`, `--seat-pace`) keeps its curve: the lift
//! is not asked there.
//!
//! ## Where it plays
//!
//! Since 2026-12-05 every Civ AI Agent on the deployment chassis
//! (`strategies::DEPLOYMENT_CHASSIS_GENES`). Operator: *"we should not force
//! most strats to cap at 10 cities. should be much more flexible. should do
//! whatever is optimal."* Before that only ForwardSettle carried it. The
//! other six deployment agents settled to the shared contract's ten and
//! stopped. The live Civilization VI seat (its force-on list) and the site's
//! house player (`SITE_EXPERIMENT_GENES`) carry it as well. It stays an opt-in
//! in the registry and the ledger, so `gene_screen` still prices it and the
//! Stock reference agent that pins the Elo scale never plays it.
//!
//! Off (the registry default) nothing here runs.
use super::holdable_land_keeps_settling::HOLDABLE_LAND_RIVAL_CITY_TILES;
use super::settler_admission_journal::SETTLER_ADMISSION_JOURNAL_STRIDE;
use super::*;
use crate::shared_sort::SharedSort;

/// The share of the turn limit at which the game is expected to end: Online
/// turn 195 of 250. The site's worlds end near 193 and Deity rivals win near
/// 185.
pub(crate) const NO_CITY_LIMIT_EXPECTED_END_SHARE: f64 = 0.78;

/// Standard turns from the decision to the founding: training the Settler and
/// walking it, 12 turns at Online.
pub(crate) const NO_CITY_LIMIT_LEAD_STANDARD_TURNS: f64 = 18.0;

/// Standard turns a founded city takes before it adds Science or Culture: 15
/// at Online.
pub(crate) const NO_CITY_LIMIT_DELAY_STANDARD_TURNS: f64 = 22.0;

/// What a city on a seat worth [`NO_CITY_LIMIT_PAR_WORTH`] adds to its
/// Science and Culture a turn, each standard turn after the delay: half a
/// yield a turn each Online turn.
pub(crate) const NO_CITY_LIMIT_YIELD_SLOPE: f64 = 0.5 / 2.25;

/// The seat worth the slope is measured at.
pub(crate) const NO_CITY_LIMIT_PAR_WORTH: f64 = 60.0;

/// The share of the slope a seat worth nothing still earns; the rest scales
/// with the seat's worth against [`NO_CITY_LIMIT_PAR_WORTH`].
pub(crate) const NO_CITY_LIMIT_BARE_SHARE: f64 = 0.75;

/// Seat worth past this adds nothing more.
pub(crate) const NO_CITY_LIMIT_WORTH_CAP: f64 = 120.0;

/// The share of Settlers that found their city.
pub(crate) const NO_CITY_LIMIT_FOUNDS: f64 = 0.8;

/// What a Settler's Production returns in Science or Culture each standard
/// turn, as a share of itself, when spent on the cities the empire already
/// holds: 4% each Online turn.
pub(crate) const NO_CITY_LIMIT_ALTERNATIVE_RETURN: f64 = 0.04 / 1.5;

/// The Science and Culture a turn of the citizen a Settler takes.
pub(crate) const NO_CITY_LIMIT_CITIZEN_YIELD: f64 = 2.0;

/// Standard turns the training city takes to grow the citizen back.
pub(crate) const NO_CITY_LIMIT_CITIZEN_STANDARD_TURNS: f64 = 12.0;

/// Cities held for each Settler in flight past the first.
pub(crate) const NO_CITY_LIMIT_CITIES_PER_SETTLER: usize = 2;

/// The most Settlers walking or in production at once.
pub(crate) const NO_CITY_LIMIT_MAX_WIDTH: usize = 6;

/// A city this near the plan's threatened city keeps its queue.
pub(crate) const NO_CITY_LIMIT_FRONT_TILES: i32 = 6;

/// At war, a city with a visible enemy soldier this near trains no Settler:
/// the walker would shelter inside it (`settler-shelters-from-the-war` holds
/// a Settler within six tiles of one) instead of walking.
pub(crate) const NO_CITY_LIMIT_WAR_CITY_TILES: i32 = 9;

/// A soldier of ours this near a city's centre is its garrison: a barbarian
/// raider in the home ring then no longer stops the city training a Settler.
pub(crate) const NO_CITY_LIMIT_GARRISON_TILES: i32 = 1;

/// The site-list radius, the one `settler_site_gate` and
/// `holdable-land-keeps-settling` read.
const NO_CITY_LIMIT_SITE_RADIUS: i32 = 11;

/// How far from itself a city with no seat inside the ordinary radius still
/// trains a Settler for: the empire's capable cities are its old ones, and
/// the free seats lie past its young ones.
pub(crate) const NO_CITY_LIMIT_FAR_SEAT_RADIUS: i32 = 18;

/// The most free seats counted: the scan stops there.
const NO_CITY_LIMIT_SEATS_COUNTED: usize = 24;

/// Turns a count of free seats stands before the board is scanned again,
/// while the empire's cities and walking Settlers are unchanged.
const NO_CITY_LIMIT_RECOUNT_TURNS: u32 = 3;

/// `no-city-limit-2` expected game end share on BBG or 8+ major tables:
/// Online turn 140 of 250.
pub(crate) const NO_CITY_LIMIT_V2_COMPETITIVE_END_SHARE: f64 = 0.56;

/// `no-city-limit-2` expected game end share on Standard 6-player tables:
/// Online turn 162.5 of 250.
pub(crate) const NO_CITY_LIMIT_V2_STANDARD_END_SHARE: f64 = 0.65;

/// `no-city-limit-2` bare-site share of [`NO_CITY_LIMIT_YIELD_SLOPE`]:
/// worth-0 snow does not earn 75% of a par-60 seat.
pub(crate) const NO_CITY_LIMIT_V2_BARE_SHARE: f64 = 0.45;

/// `no-city-limit-2` home return per standard turn (4% per Online turn,
/// matching [`NO_CITY_LIMIT_ALTERNATIVE_RETURN`] against the mode-aware
/// horizon).
pub(crate) const NO_CITY_LIMIT_V2_ALTERNATIVE_RETURN: f64 = NO_CITY_LIMIT_ALTERNATIVE_RETURN;

/// Minimum owned cities before empire-wide Amenity strain taxes 0-luxury seats.
pub(crate) const NO_CITY_LIMIT_V2_AMENITY_MIN_CITIES: usize = 6;

/// Negative-Amenity cities that mark the empire's Amenity margin as strained.
pub(crate) const NO_CITY_LIMIT_V2_AMENITY_MIN_NEGATIVE_CITIES: usize = 2;

/// Ring radius around a candidate site checked for a new unowned luxury.
pub(crate) const NO_CITY_LIMIT_V2_AMENITY_LUXURY_RING: i32 = 2;

/// Standard-turn yield drag added to `alternative` under Amenity strain when a
/// candidate site connects no new luxury resource.
pub(crate) const NO_CITY_LIMIT_V2_AMENITY_DRAG: f64 = 0.75;

/// Minimum cities before `no-city-limit-2` opens a 2-wide parallel pipeline.
pub(crate) const NO_CITY_LIMIT_V2_PARALLEL_MIN_CITIES: usize = 4;

/// Peaceful parallel Settler width under `no-city-limit-2` without Ancestral Hall.
pub(crate) const NO_CITY_LIMIT_V2_PEACE_WIDTH: usize = 2;

/// Peaceful parallel Settler width under `no-city-limit-2` with Ancestral Hall.
pub(crate) const NO_CITY_LIMIT_V2_HALL_WIDTH: usize = 3;

/// Invested production share above which `no-city-limit-2` refuses to displace
/// an in-progress District, Wonder, or Win-Condition Project.
pub(crate) const NO_CITY_LIMIT_V2_PROTECTED_QUEUE_SHARE: f64 = 0.25;

/// Remaining standard-turn closure cap once a met rival lands on the Moon or
/// finishes two Space Race projects.
const NO_CITY_LIMIT_V2_MOON_CLOSURE_STD_TURNS: u32 = 30;

/// Remaining standard-turn closure cap once a met rival launches Exoplanet.
const NO_CITY_LIMIT_V2_EXOPLANET_CLOSURE_STD_TURNS: u32 = 15;

/// Remaining standard-turn closure cap once a met rival reaches 80% of its
/// Culture Victory tourist target.
const NO_CITY_LIMIT_V2_CULTURE_CLOSURE_STD_TURNS: u32 = 24;

/// Minimum Culture Victory tourist target before the 80% closure cap applies.
const NO_CITY_LIMIT_V2_MIN_CULTURE_TARGET: i64 = 15;

/// Emperor's place on `Game::seat_cheat_level` (2 of 6, matching
/// `adaptive_early_victory::LAUNCH_BONUS_LEVEL`): seats explicitly granted
/// Emperor+ handicap bonuses retain version 1's pre-target wide expansion.
pub(crate) const NO_CITY_LIMIT_V2_BONUS_CHEAT_LEVEL: usize = 2;

/// The lifted settlement target, with the turn it was noted on, and the
/// count of free seats behind it with the board that count was taken on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct NoCityLimitTarget {
    pub(crate) turn: u32,
    pub(crate) wanted: usize,
    pub(crate) cities: usize,
    pub(crate) v2_fair: bool,
    counted_turn: u32,
    counted_held: usize,
    counted_walkers: usize,
    counted_end_tenth: u32,
    counted_strained: bool,
    free: usize,
}

impl AdvancedAi {
    /// The least a seat may be worth for the city founded on it to out-earn
    /// the Settler's Production spent at home: `turns_left` game turns to the
    /// expected end, `standard_per_turn` standard turns in each of them, and
    /// a Settler costing `cost` Production after the city's own modifiers.
    /// Infinite when no seat pays. See the module.
    pub(super) fn settler_pay_floor(turns_left: f64, standard_per_turn: f64, cost: f64) -> f64 {
        if turns_left <= 0.0 || standard_per_turn <= 0.0 {
            return f64::INFINITY;
        }
        let left = turns_left * standard_per_turn;
        // Standard turns the city spends earning before the end.
        let earning = left - NO_CITY_LIMIT_LEAD_STANDARD_TURNS - NO_CITY_LIMIT_DELAY_STANDARD_TURNS;
        if earning <= 0.0 {
            return f64::INFINITY;
        }
        // What a city on a par seat earns in all: yields that climb in a
        // line from nothing.
        let par = NO_CITY_LIMIT_FOUNDS * 0.5 * NO_CITY_LIMIT_YIELD_SLOPE * earning * earning;
        let alternative = cost.max(0.0) * NO_CITY_LIMIT_ALTERNATIVE_RETURN * left;
        let citizen = NO_CITY_LIMIT_CITIZEN_YIELD * NO_CITY_LIMIT_CITIZEN_STANDARD_TURNS.min(left);
        // The share of the par slope the seat must earn.
        let needed = (alternative + citizen) / par;
        let best = NO_CITY_LIMIT_BARE_SHARE
            + (1.0 - NO_CITY_LIMIT_BARE_SHARE) * NO_CITY_LIMIT_WORTH_CAP / NO_CITY_LIMIT_PAR_WORTH;
        if needed > best {
            f64::INFINITY
        } else {
            ((needed - NO_CITY_LIMIT_BARE_SHARE) / (1.0 - NO_CITY_LIMIT_BARE_SHARE)
                * NO_CITY_LIMIT_PAR_WORTH)
                .max(0.0)
        }
    }

    /// [`Self::settler_pay_floor`] under `no-city-limit-2`: tighter bare-land
    /// yield share, 4%/Online-turn home alternative over the mode-aware
    /// closure horizon, and optional per-standard-turn Amenity deficit drag.
    pub(super) fn settler_pay_floor_v2(
        turns_left: f64,
        standard_per_turn: f64,
        cost: f64,
        amenity_drag_per_std_turn: f64,
    ) -> f64 {
        if turns_left <= 0.0 || standard_per_turn <= 0.0 {
            return f64::INFINITY;
        }
        let left = turns_left * standard_per_turn;
        let earning = left - NO_CITY_LIMIT_LEAD_STANDARD_TURNS - NO_CITY_LIMIT_DELAY_STANDARD_TURNS;
        if earning <= 0.0 {
            return f64::INFINITY;
        }
        let par = NO_CITY_LIMIT_FOUNDS * 0.5 * NO_CITY_LIMIT_YIELD_SLOPE * earning * earning;
        let alternative = (cost.max(0.0) * NO_CITY_LIMIT_V2_ALTERNATIVE_RETURN
            + amenity_drag_per_std_turn.max(0.0))
            * left;
        let citizen = NO_CITY_LIMIT_CITIZEN_YIELD * NO_CITY_LIMIT_CITIZEN_STANDARD_TURNS.min(left);
        let needed = (alternative + citizen) / par;
        let best = NO_CITY_LIMIT_V2_BARE_SHARE
            + (1.0 - NO_CITY_LIMIT_V2_BARE_SHARE) * NO_CITY_LIMIT_WORTH_CAP
                / NO_CITY_LIMIT_PAR_WORTH;
        if needed > best {
            f64::INFINITY
        } else {
            ((needed - NO_CITY_LIMIT_V2_BARE_SHARE) / (1.0 - NO_CITY_LIMIT_V2_BARE_SHARE)
                * NO_CITY_LIMIT_PAR_WORTH)
                .max(0.0)
        }
    }

    /// Expected game end turn for Settler payback: fixed `0.78 * max_turns`
    /// under version 1, or mode-aware (`0.56` on BBG / 8+ majors, `0.65` on
    /// Standard 6-player tables) capped by met rivals' public Space and
    /// Tourism closure clocks under `no-city-limit-2`.
    pub(super) fn no_city_limit_expected_end_turn(&self, g: &Game, pid: usize) -> f64 {
        if !self.v2_no_city_limit_for(g, pid) {
            return f64::from(g.max_turns) * NO_CITY_LIMIT_EXPECTED_END_SHARE;
        }
        let majors = g.players.iter().filter(|p| p.is_major()).count();
        let share = if g.base_ruleset.uses_bbg() || majors >= 8 {
            NO_CITY_LIMIT_V2_COMPETITIVE_END_SHARE
        } else {
            NO_CITY_LIMIT_V2_STANDARD_END_SHARE
        };
        let mut end = f64::from(g.max_turns) * share;
        let victories = g.effective_victory_conditions();
        let now = f64::from(g.turn);
        for rival in g.players.iter().filter(|p| {
            p.id != pid
                && p.alive
                && p.is_major()
                && !g.shares_the_win(pid, p.id)
                && g.has_met(pid, p.id)
        }) {
            if victories.science {
                if rival.science_projects.contains("exoplanet_expedition") {
                    end = end.min(
                        now + f64::from(
                            g.standard_duration(NO_CITY_LIMIT_V2_EXOPLANET_CLOSURE_STD_TURNS),
                        ),
                    );
                } else if rival.science_projects.contains("launch_moon_landing")
                    || rival.science_projects.len() >= 2
                {
                    end = end.min(
                        now + f64::from(
                            g.standard_duration(NO_CITY_LIMIT_V2_MOON_CLOSURE_STD_TURNS),
                        ),
                    );
                }
            }
            if victories.culture {
                let target = g.culture_visitors_needed(rival.id);
                let visitors = g.foreign_tourists(rival.id);
                if target >= NO_CITY_LIMIT_V2_MIN_CULTURE_TARGET && visitors * 5 >= target * 4 {
                    end = end.min(
                        now + f64::from(
                            g.standard_duration(NO_CITY_LIMIT_V2_CULTURE_CLOSURE_STD_TURNS),
                        ),
                    );
                }
            }
        }
        end
    }

    /// Whether `pid`'s owned cities have a strained Amenity margin: at least
    /// [`NO_CITY_LIMIT_V2_AMENITY_MIN_CITIES`] cities and either two or more
    /// negative-Amenity cities or a non-positive empire-wide mean surplus.
    pub(super) fn no_city_limit_amenity_strained(g: &Game, pid: usize) -> bool {
        let city_ids = g.player_city_ids(pid);
        if city_ids.len() < NO_CITY_LIMIT_V2_AMENITY_MIN_CITIES {
            return false;
        }
        let mut negative = 0_usize;
        let mut total = 0_i64;
        for cid in city_ids {
            let surplus = g.city_amenity_surplus(&g.cities[&cid]);
            if surplus < 0 {
                negative += 1;
            }
            total += surplus;
        }
        negative >= NO_CITY_LIMIT_V2_AMENITY_MIN_NEGATIVE_CITIES || total <= 0
    }

    /// Whether `site`'s 2-tile ring holds an explored, visible luxury resource
    /// not yet connected or acquired by `pid`.
    pub(super) fn no_city_limit_site_connects_new_luxury(g: &Game, pid: usize, site: Pos) -> bool {
        let Some(seat) = g.players.get(pid) else {
            return false;
        };
        for pos in g.wdisk(site, NO_CITY_LIMIT_V2_AMENITY_LUXURY_RING) {
            if !seat.explored.contains(&pos) {
                continue;
            }
            let Some(tile) = g.map.tiles.get(&pos) else {
                continue;
            };
            let Some(resource) = tile.resource else {
                continue;
            };
            if !g.resource_visible_to(pid, resource) {
                continue;
            }
            if g.cities.values().any(|city| {
                city.owner != pid
                    && seat.explored.contains(&city.pos)
                    && city.owned_tiles.contains(&pos)
            }) {
                continue;
            }
            if g.rules
                .resources
                .get_interned(resource)
                .is_some_and(|spec| spec.class == "luxury")
                && g.resource_access_count(pid, resource.as_str()) == 0
            {
                return true;
            }
        }
        false
    }

    fn no_city_limit_city_pay_floor_with_drag(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        amenity_drag: f64,
    ) -> f64 {
        if !g.cities.get(&cid).is_some_and(|city| city.owner == pid) {
            return f64::INFINITY;
        }
        let settler = Self::early_settler_item();
        let cost = g.item_cost_for_city(pid, cid, &settler)
            / g.item_prod_mult(pid, cid, Some(&settler)).max(0.1);
        let end = self.no_city_limit_expected_end_turn(g, pid);
        let standard_per_turn = 90.0 / f64::from(g.standard_duration(90).max(1));
        Self::settler_pay_floor_v2(
            end - f64::from(g.turn),
            standard_per_turn,
            cost,
            amenity_drag,
        )
    }

    /// Per-city Settler payback floor for `cid` without Amenity drag: prices
    /// `cid`'s own Settler cost and production multiplier so an Ancestral Hall
    /// city's discount never leaks to unboosted cities under `no-city-limit-2`.
    pub(super) fn no_city_limit_city_pay_floor(&self, g: &Game, pid: usize, cid: u32) -> f64 {
        if self.v1_no_city_limit_for(g, pid) {
            return self.no_city_limit_pay_floor(g, pid);
        }
        if !self.v2_no_city_limit_for(g, pid) {
            return 0.0;
        }
        self.no_city_limit_city_pay_floor_with_drag(g, pid, cid, 0.0)
    }

    /// Per-city and per-site Settler payback floor for `cid` settling `site`,
    /// including the marginal Amenity deficit drag when the empire's Amenity
    /// margin is strained and `site` connects no new luxury resource.
    pub(super) fn no_city_limit_site_pay_floor_for_city(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        site: Pos,
    ) -> f64 {
        if self.v1_no_city_limit_for(g, pid) {
            return self.no_city_limit_pay_floor(g, pid);
        }
        if !self.v2_no_city_limit_for(g, pid) {
            return 0.0;
        }
        let drag = if Self::no_city_limit_amenity_strained(g, pid)
            && !Self::no_city_limit_site_connects_new_luxury(g, pid, site)
        {
            NO_CITY_LIMIT_V2_AMENITY_DRAG
        } else {
            0.0
        };
        self.no_city_limit_city_pay_floor_with_drag(g, pid, cid, drag)
    }

    /// [`Self::settler_pay_floor`] on this board for the next Settler `pid`
    /// trains: its cost, after the city's Settler modifiers, where it is
    /// cheapest. Zero with the gene family off.
    pub(super) fn no_city_limit_pay_floor(&self, g: &Game, pid: usize) -> f64 {
        if self.v2_no_city_limit_for(g, pid) {
            return g
                .player_city_ids(pid)
                .into_iter()
                .map(|cid| self.no_city_limit_city_pay_floor(g, pid, cid))
                .min_by(|a, b| a.total_cmp(b))
                .unwrap_or(f64::INFINITY);
        }
        if !self.v1_no_city_limit_for(g, pid) {
            return 0.0;
        }
        let settler = Self::early_settler_item();
        // The Production a city really spends: Colonization, the Ancestral
        // Hall and the like make every point count for more.
        let Some(cost) = g
            .player_city_ids(pid)
            .into_iter()
            .map(|cid| {
                g.item_cost_for_city(pid, cid, &settler)
                    / g.item_prod_mult(pid, cid, Some(&settler)).max(0.1)
            })
            .min_by(|a, b| a.total_cmp(b))
        else {
            return f64::INFINITY;
        };
        let end = f64::from(g.max_turns) * NO_CITY_LIMIT_EXPECTED_END_SHARE;
        let standard_per_turn = 90.0 / f64::from(g.standard_duration(90).max(1));
        Self::settler_pay_floor(end - f64::from(g.turn), standard_per_turn, cost)
    }

    /// Whether either `no-city-limit` version is active on this planner.
    #[inline]
    pub(super) fn any_no_city_limit(&self) -> bool {
        self.no_city_limit || self.no_city_limit_2
    }

    /// Whether `pid` plays version 1's wide expansion curve on this board:
    /// either `no-city-limit` is on, or `no-city-limit-2` is on for a seat
    /// explicitly granted Emperor+ handicap bonuses (`seat_cheat_level >= 2`).
    #[inline]
    pub(super) fn v1_no_city_limit_for(&self, g: &Game, pid: usize) -> bool {
        self.no_city_limit
            || (self.no_city_limit_2
                && g.seat_cheat_level(pid)
                    .is_some_and(|level| level >= NO_CITY_LIMIT_V2_BONUS_CHEAT_LEVEL))
    }

    /// Whether `pid` plays `no-city-limit-2`'s fair-play post-target payback
    /// discipline (`seat_cheat_level < 2` or `None`).
    #[inline]
    pub(super) fn v2_no_city_limit_for(&self, g: &Game, pid: usize) -> bool {
        self.no_city_limit_2
            && !g
                .seat_cheat_level(pid)
                .is_some_and(|level| level >= NO_CITY_LIMIT_V2_BONUS_CHEAT_LEVEL)
    }

    /// Whether this agent settles by the payback test: every seat it can
    /// hold whose city out-earns its Settler, with no city count of its own.
    /// See the module.
    pub fn plays_no_city_limit(&self) -> bool {
        self.no_city_limit || self.no_city_limit_2
    }

    /// Whether `pid` holds an unpillaged Ancestral Hall in any owned city.
    pub(super) fn player_holds_ancestral_hall(g: &Game, pid: usize) -> bool {
        let hall = crate::name!("ancestral_hall");
        g.player_city_ids(pid).into_iter().any(|cid| {
            let city = &g.cities[&cid];
            city.buildings.contains(&hall) && !city.pillaged_buildings.contains(&hall)
        })
    }

    /// Whether `pid` is at war with a living major rival whose public military
    /// strength exceeds `pid`'s.
    pub(super) fn no_city_limit_2_outgunned_war(g: &Game, pid: usize) -> bool {
        if !g.at_war_with_a_major(pid) {
            return false;
        }
        let own = g.military_power(pid);
        g.players.iter().any(|other| {
            other.id != pid
                && other.alive
                && other.is_major()
                && g.is_at_war(pid, other.id)
                && g.military_power(other.id) > own
        })
    }

    /// Whether `no-city-limit-2` pauses extra expansion on this turn: in
    /// Recovery, while a city is threatened, or in an outgunned major war.
    pub(super) fn no_city_limit_2_paused(
        &self,
        g: &Game,
        pid: usize,
        strategy: GrandStrategy,
        threatened_city: Option<u32>,
    ) -> bool {
        self.v2_no_city_limit_for(g, pid)
            && (strategy == GrandStrategy::Recovery
                || threatened_city.is_some()
                || Self::no_city_limit_2_outgunned_war(g, pid))
    }

    /// Whether `project` advances or defends a victory condition.
    pub(super) fn is_win_condition_project(g: &Game, project: Name) -> bool {
        let id = project.as_str();
        g.rules.space_race().contains(&id)
            || matches!(
                id,
                "lagrange_laser_station"
                    | "terrestrial_laser_station"
                    | "train_astronauts"
                    | "send_aid"
                    | "train_athletes"
                    | "carbon_recapture"
                    | "manhattan_project"
                    | "operation_ivy"
                    | "build_nuclear_device"
                    | "build_thermonuclear_device"
                    | "court_festival"
                    | "theater_square_festival"
                    | "holy_site_prayers"
                    | "campus_research_grants"
            )
    }

    /// Whether `cid` is more than 25% through building a District, Wonder, or
    /// Win-Condition Project and must keep its queue under `no-city-limit-2`.
    pub(super) fn no_city_limit_2_queue_protected(g: &Game, pid: usize, cid: u32) -> bool {
        let Some(item) = g.cities.get(&cid).and_then(|city| city.queue.first()) else {
            return false;
        };
        let protected = match item {
            Item::District { .. } | Item::Wonder { .. } => true,
            Item::Project { project } => Self::is_win_condition_project(g, *project),
            _ => false,
        };
        if !protected {
            return false;
        }
        let cost = g.item_cost_for_city(pid, cid, item);
        let invested = g.item_invested_production(cid, item);
        cost > 0.0 && invested > NO_CITY_LIMIT_V2_PROTECTED_QUEUE_SHARE * cost
    }

    /// Parallel Settlers allowed under `no-city-limit-2`: capped at 2 in peace
    /// with at least four cities and a soldier per city (3 when holding the
    /// Ancestral Hall), and 1 at war, below four cities, or short of soldiers.
    pub(super) fn no_city_limit_2_width_for(
        cities: usize,
        soldiers: usize,
        at_major_war: bool,
        has_ancestral_hall: bool,
    ) -> usize {
        if at_major_war || cities < NO_CITY_LIMIT_V2_PARALLEL_MIN_CITIES || soldiers < cities {
            1
        } else if has_ancestral_hall {
            NO_CITY_LIMIT_V2_HALL_WIDTH
        } else {
            NO_CITY_LIMIT_V2_PEACE_WIDTH
        }
    }

    /// Whether `no-city-limit-2` is actively expanding past `plan.desired_cities`:
    /// owned cities plus walking and queued Settlers have reached
    /// `plan.desired_cities`, and payback-positive free seats lift
    /// `settlement_target(plan)` strictly above `plan.desired_cities`.
    pub(super) fn no_city_limit_2_post_target(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> bool {
        if !self.v2_no_city_limit_for(g, pid) {
            return false;
        }
        let (walkers, queued) = Self::early_settler_census(g, pid);
        g.player_city_ids(pid).len() + walkers + queued >= plan.desired_cities
            && self.settlement_target(plan) > plan.desired_cities
    }

    /// Post-target parallel Settler width under `no-city-limit-2` on this board.
    pub(super) fn no_city_limit_2_width(&self, g: &Game, pid: usize) -> usize {
        let cities = g.player_city_ids(pid).len();
        let soldiers = self.counts(g, pid).military;
        let at_major_war = g.at_war_with_a_major(pid);
        let has_hall = Self::player_holds_ancestral_hall(g, pid);
        Self::no_city_limit_2_width_for(cities, soldiers, at_major_war, has_hall)
    }

    /// The Settlers that may be walking or in production at once for an
    /// empire of `cities` cities fielding `soldiers` soldiers. See the
    /// module.
    pub(super) fn no_city_limit_width_for(cities: usize, soldiers: usize) -> usize {
        if cities < 2 || soldiers < cities {
            1
        } else {
            (1 + cities / NO_CITY_LIMIT_CITIES_PER_SETTLER).min(NO_CITY_LIMIT_MAX_WIDTH)
        }
    }

    /// [`Self::no_city_limit_width_for`] (v1) or post-target
    /// [`Self::no_city_limit_2_width`] (v2, once `cities + walkers + queued`
    /// reaches `desired_cities` and payback-positive seats lift the target
    /// above it), `None` with the gene family off or while v2 is still below
    /// `desired_cities`.
    pub(super) fn no_city_limit_width(&self, g: &Game, pid: usize) -> Option<usize> {
        if self.v1_no_city_limit_for(g, pid) {
            let cities = g.player_city_ids(pid).len();
            let soldiers = self.counts(g, pid).military;
            Some(Self::no_city_limit_width_for(cities, soldiers))
        } else if self.v2_no_city_limit_for(g, pid) {
            let noted = self.no_city_limit_target.get();
            let (walkers, queued) = Self::early_settler_census(g, pid);
            let cities = g.player_city_ids(pid).len();
            if noted.turn == g.turn
                && noted.cities > noted.wanted
                && cities + walkers + queued >= noted.wanted
            {
                Some(self.no_city_limit_2_width(g, pid))
            } else {
                None
            }
        } else {
            None
        }
    }

    /// See the module: count the free seats that pay and note the lifted
    /// settlement target for this turn. `wanted` is the plan's own target and
    /// is returned to no caller changed. Exact no-op with the gene family off,
    /// and under `no-city-limit-2` notes `cities = 0` without scanning until
    /// `cities.len() + walkers + queued >= wanted`.
    pub(super) fn note_no_city_limit_target(
        &self,
        g: &Game,
        pid: usize,
        wanted: usize,
        cities: &[u32],
        strategy: GrandStrategy,
        threatened_city: Option<u32>,
    ) {
        if !self.any_no_city_limit() {
            return;
        }
        let v2_fair = self.v2_no_city_limit_for(g, pid);
        let last = self.no_city_limit_target.get();
        let mut noted = NoCityLimitTarget {
            turn: g.turn,
            wanted,
            cities: 0,
            v2_fair,
            ..last
        };
        if self.base.minor
            || self.base.barb
            || cities.is_empty()
            || self.rival_city_pace.is_some()
            || self.rival_city_cap.is_some()
            || self.seat_city_pace
        {
            self.no_city_limit_target.set(noted);
            return;
        }
        let (walkers, queued) = Self::early_settler_census(g, pid);
        if v2_fair
            && (cities.len() + walkers + queued < wanted
                || self.no_city_limit_2_paused(g, pid, strategy, threatened_city))
        {
            self.no_city_limit_target.set(NoCityLimitTarget {
                turn: g.turn,
                wanted,
                cities: 0,
                v2_fair,
                ..NoCityLimitTarget::default()
            });
            return;
        }
        let (end_tenth, strained) = if v2_fair {
            (
                (self.no_city_limit_expected_end_turn(g, pid) * 10.0).round() as u32,
                Self::no_city_limit_amenity_strained(g, pid),
            )
        } else {
            (0, false)
        };
        // The scan is the dear part of `assess`: a count stands for
        // `NO_CITY_LIMIT_RECOUNT_TURNS` while nothing was founded, lost or
        // trained (and under v2 while the expected horizon and Amenity strain
        // state are unchanged).
        let fresh = last.counted_turn > 0
            && g.turn >= last.counted_turn
            && g.turn < last.counted_turn + NO_CITY_LIMIT_RECOUNT_TURNS
            && last.v2_fair == v2_fair
            && last.counted_held == cities.len()
            && last.counted_walkers == walkers
            && last.counted_end_tenth == end_tenth
            && last.counted_strained == strained;
        let mut counted: Option<(f64, Option<(Pos, f64)>)> = None;
        if !fresh {
            let pay_floor = self.no_city_limit_pay_floor(g, pid);
            let gate_floor = Self::settler_site_gate_floor(cities.len());
            let floor = pay_floor.max(gate_floor);
            let (free, best) = if !floor.is_finite() {
                (0, None)
            } else if v2_fair {
                self.no_city_limit_free_seats_v2(g, pid, cities, gate_floor, strained, walkers)
            } else {
                let origins: Vec<Pos> = cities.iter().map(|cid| g.cities[cid].pos).collect();
                self.no_city_limit_free_seats(g, pid, &origins, floor, walkers)
            };
            noted.counted_turn = g.turn.max(1);
            noted.counted_held = cities.len();
            noted.counted_walkers = walkers;
            noted.counted_end_tenth = end_tenth;
            noted.counted_strained = strained;
            noted.free = free;
            counted = Some((floor, best));
        }
        let free = noted.free;
        let lifted = wanted.max(cities.len() + walkers + free);
        noted.cities = if v2_fair && lifted <= wanted {
            0
        } else {
            lifted
        };
        self.no_city_limit_target.set(noted);
        if let Some((floor, best)) = counted {
            if lifted > wanted
                && g.turn.is_multiple_of(SETTLER_ADMISSION_JOURNAL_STRIDE)
                && self.journal().wants(crate::reasoning::Level::Detail)
            {
                let best = best.map_or(String::new(), |(site, worth)| {
                    format!(", the best {site:?} worth {worth:.1}")
                });
                if v2_fair {
                    think!(self.journal(), Expansion, Detail,
                        "No city limit v2: {lifted} cities pay";
                        "no-city-limit-2: {} cities and {walkers} walking against {wanted} planned; \
                         {free} free holdable seat(s) worth {floor:.0} or more{best}",
                        cities.len());
                } else {
                    think!(self.journal(), Expansion, Detail,
                        "No city limit: {lifted} cities pay";
                        "no-city-limit: {} cities and {walkers} walking against {wanted} planned; \
                         {free} free seat(s) we can hold worth {floor:.0} or more, the least a \
                         city must be worth to out-earn its Settler{best}",
                        cities.len());
                }
            }
        }
    }

    /// Per-city free-seat scan for `no-city-limit-2`: each origin `cid` pairs
    /// strictly with sites meeting `cid`'s own [`Self::no_city_limit_city_pay_floor`]
    /// (and Amenity-strained floor unless the site connects a new luxury).
    fn no_city_limit_free_seats_v2(
        &self,
        g: &Game,
        pid: usize,
        cities: &[u32],
        gate_floor: f64,
        strained: bool,
        walkers: usize,
    ) -> (usize, Option<(Pos, f64)>) {
        let claimed: Vec<Pos> = self
            .settler_targets
            .iter()
            .filter(|(uid, _)| {
                g.units
                    .get(uid)
                    .is_some_and(|unit| unit.owner == pid && unit.kind == "settler")
            })
            .map(|(_, target)| *target)
            .collect();
        let unseated = walkers.saturating_sub(claimed.len());
        let rival_cities = Self::holdable_land_threats(g, pid).rival_cities;
        let settler = Self::early_settler_item();
        let mut worth_at: BTreeMap<Pos, f64> = BTreeMap::new();
        let mut score_cache = SettlementScores::default();
        let mut shared = SettlementScanShared::default();
        for &cid in cities {
            let plain_floor = self
                .no_city_limit_city_pay_floor(g, pid, cid)
                .max(gate_floor);
            if !plain_floor.is_finite() {
                continue;
            }
            let strained_floor = if strained {
                self.no_city_limit_city_pay_floor_with_drag(
                    g,
                    pid,
                    cid,
                    NO_CITY_LIMIT_V2_AMENITY_DRAG,
                )
                .max(gate_floor)
            } else {
                plain_floor
            };
            let origin = g.cities[&cid].pos;
            let mut matched_near = false;
            for (site, worth) in self.settle_sites_scanning_shared(
                g,
                pid,
                origin,
                NO_CITY_LIMIT_SITE_RADIUS,
                None,
                Some(&mut score_cache),
                false,
                false,
                Some(&mut shared),
            ) {
                if worth < plain_floor {
                    break;
                }
                if worth < strained_floor
                    && !Self::no_city_limit_site_connects_new_luxury(g, pid, site)
                {
                    continue;
                }
                matched_near = true;
                let entry = worth_at.entry(site).or_insert(worth);
                *entry = entry.max(worth);
            }
            if !matched_near && g.item_prod_mult(pid, cid, Some(&settler)) > 1.05 {
                for (site, worth) in self.settle_sites_scanning_shared(
                    g,
                    pid,
                    origin,
                    NO_CITY_LIMIT_FAR_SEAT_RADIUS,
                    None,
                    Some(&mut score_cache),
                    false,
                    false,
                    Some(&mut shared),
                ) {
                    if worth < plain_floor {
                        break;
                    }
                    if worth < strained_floor
                        && !Self::no_city_limit_site_connects_new_luxury(g, pid, site)
                    {
                        continue;
                    }
                    let entry = worth_at.entry(site).or_insert(worth);
                    *entry = entry.max(worth);
                }
            }
        }
        let mut sites: Vec<(Pos, f64)> = worth_at.into_iter().collect();
        sites.sort_by_shared(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        let mut seats: Vec<(Pos, f64)> = Vec::new();
        for (site, worth) in sites {
            if seats.len() >= NO_CITY_LIMIT_SEATS_COUNTED + unseated {
                break;
            }
            if claimed
                .iter()
                .chain(seats.iter().map(|(seat, _)| seat))
                .any(|taken| g.wdist(*taken, site) < SETTLEMENT_SPACING)
            {
                continue;
            }
            if rival_cities
                .iter()
                .any(|city| g.wdist(*city, site) < HOLDABLE_LAND_RIVAL_CITY_TILES)
                || self.exhaustion_site_unpriceable(g, pid, site).is_some()
                || Self::inside_rival_sphere(g, pid, site)
                || self.holdable_land_loyalty_refuses(g, pid, site)
            {
                continue;
            }
            seats.push((site, worth));
        }
        (seats.len().saturating_sub(unseated), seats.first().copied())
    }

    /// The free seats that pay within reach of `origins`, and the best of
    /// them: worth `floor` or more on the Settler gates' site list, clear of
    /// every charted rival city, acceptable to the walker and inside its
    /// Loyalty forecast, [`SETTLEMENT_SPACING`] from each other and from
    /// every target a live Settler holds, less one for each of the `walkers`
    /// still without a target. The dear tests run only on a site that would
    /// otherwise be seated, best-first, and the count stops at
    /// [`NO_CITY_LIMIT_SEATS_COUNTED`].
    pub(super) fn no_city_limit_free_seats(
        &self,
        g: &Game,
        pid: usize,
        origins: &[Pos],
        floor: f64,
        walkers: usize,
    ) -> (usize, Option<(Pos, f64)>) {
        let claimed: Vec<Pos> = self
            .settler_targets
            .iter()
            .filter(|(uid, _)| {
                g.units
                    .get(uid)
                    .is_some_and(|unit| unit.owner == pid && unit.kind == "settler")
            })
            .map(|(_, target)| *target)
            .collect();
        let unseated = walkers.saturating_sub(claimed.len());
        let rival_cities = Self::holdable_land_threats(g, pid).rival_cities;
        let mut worth_at: BTreeMap<Pos, f64> = BTreeMap::new();
        let mut score_cache = SettlementScores::default();
        let mut shared = SettlementScanShared::default();
        for origin in origins {
            for (site, worth) in self.settle_sites_scanning_shared(
                g,
                pid,
                *origin,
                NO_CITY_LIMIT_SITE_RADIUS,
                None,
                Some(&mut score_cache),
                false,
                false,
                Some(&mut shared),
            ) {
                if worth >= floor {
                    let entry = worth_at.entry(site).or_insert(worth);
                    *entry = entry.max(worth);
                }
            }
        }
        let mut sites: Vec<(Pos, f64)> = worth_at.into_iter().collect();
        sites.sort_by_shared(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        let mut seats: Vec<(Pos, f64)> = Vec::new();
        for (site, worth) in sites {
            if seats.len() >= NO_CITY_LIMIT_SEATS_COUNTED + unseated {
                break;
            }
            if claimed
                .iter()
                .chain(seats.iter().map(|(seat, _)| seat))
                .any(|taken| g.wdist(*taken, site) < SETTLEMENT_SPACING)
            {
                continue;
            }
            if rival_cities
                .iter()
                .any(|city| g.wdist(*city, site) < HOLDABLE_LAND_RIVAL_CITY_TILES)
                || self.exhaustion_site_unpriceable(g, pid, site).is_some()
                || Self::inside_rival_sphere(g, pid, site)
                || self.holdable_land_loyalty_refuses(g, pid, site)
            {
                continue;
            }
            seats.push((site, worth));
        }
        (seats.len().saturating_sub(unseated), seats.first().copied())
    }

    /// Whether a barbarian raider in `city`'s home ring holds its queue: only
    /// while no soldier of ours stands within
    /// [`NO_CITY_LIMIT_GARRISON_TILES`] of the centre. In the live Deity
    /// games a raider in the ring was the top reason a city trained no
    /// Settler before turn 60, and the Settler it would have trained was
    /// eight or more turns from leaving.
    pub(super) fn no_city_limit_raider_holds(g: &Game, pid: usize, city: Pos) -> bool {
        Self::early_settler_raider_near(g, pid, city)
            && !g.player_unit_ids(pid).into_iter().any(|uid| {
                let unit = &g.units[&uid];
                g.rules.units[unit.kind].is_land_soldier()
                    && g.wdist(unit.pos, city) <= NO_CITY_LIMIT_GARRISON_TILES
            })
    }

    /// Every visible land soldier of a major at war with `pid`.
    pub(in crate::ai) fn no_city_limit_war_soldiers(g: &Game, pid: usize) -> Vec<Pos> {
        let visible = g.player_vision_frame(pid);
        g.units
            .values()
            .filter(|unit| {
                g.players.get(unit.owner).is_some_and(|owner| {
                    owner.id != pid && owner.alive && owner.is_major() && g.is_at_war(pid, owner.id)
                }) && g.rules.units[unit.kind].is_land_soldier()
                    && g.sees(&visible, unit.pos)
                    && g.unit_visible_to(unit.id, pid)
            })
            .map(|unit| unit.pos)
            .collect()
    }

    /// Whether the war is at `city`'s gates: one of `war_soldiers` within
    /// [`NO_CITY_LIMIT_WAR_CITY_TILES`].
    pub(in crate::ai) fn no_city_limit_war_at_the_gates(
        g: &Game,
        war_soldiers: &[Pos],
        city: Pos,
    ) -> bool {
        war_soldiers
            .iter()
            .any(|soldier| g.wdist(*soldier, city) <= NO_CITY_LIMIT_WAR_CITY_TILES)
    }

    /// The city target a published plan report shows (`plan_report`, the
    /// site's "Cities N · wants M" row): the plan's own, or the lifted
    /// settlement target when the gene counted more on the plan's turn. No
    /// decision reads it; without it a major holding eighteen cities would
    /// read "wants 10".
    pub(super) fn reported_city_target(&self, plan: &StrategicPlan) -> usize {
        let noted = self.no_city_limit_target.get();
        if self.any_no_city_limit()
            && noted.turn == plan.assessed_turn
            && !(noted.v2_fair
                && (plan.strategy == GrandStrategy::Recovery || plan.threatened_city.is_some()))
        {
            plan.desired_cities.max(noted.cities)
        } else {
            plan.desired_cities
        }
    }

    /// Whether `cid` may train a Settler while the plan names a threatened
    /// city: not that city, and not one within
    /// [`NO_CITY_LIMIT_FRONT_TILES`] of it.
    pub(super) fn no_city_limit_city_is_clear(g: &Game, plan: &StrategicPlan, cid: u32) -> bool {
        let Some(threatened) = plan
            .threatened_city
            .and_then(|threatened| g.cities.get(&threatened))
        else {
            return true;
        };
        g.cities.get(&cid).is_some_and(|city| {
            city.id != threatened.id
                && g.wdist(city.pos, threatened.pos) > NO_CITY_LIMIT_FRONT_TILES
        })
    }
}

#[cfg(test)]
mod tests;
