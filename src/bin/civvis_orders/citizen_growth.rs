//! Native governor growth recovery, using host food and allocation quotes.
//!
//! `Base/Assets/UI/Panels/CityPanel.lua:445-458` favors a yield with SET_FOCUS,
//! flags 0, PARAM_YIELD_TYPE and PARAM_DATA0=1; zero releases that preference.
//! The host still allocates citizens. A request is verified only by readback.

use civvis::{hex, mirror};

use super::{IssuedOrder, Verdict};

#[path = "citizen_growth/housing.rs"]
mod housing;

/// `food-focus-grows-the-small-city`: the largest city the widened request
/// reaches, and the largest Food surplus a turn at which it is made. See
/// `src/ai/advanced/food_focus_grows_the_small_city.rs`.
pub(super) const WIDE_MAX_POP: i32 = 5;
pub(super) const WIDE_MAX_SURPLUS: f64 = 2.0;
/// `food-focus-grows-the-small-city` v3: the last turn on which the capital
/// is the settler pump whatever it is training. Live Online-speed games aim
/// at a floor of six cities before turn 60.
pub(super) const CAPITAL_PUMP_UNTIL: u32 = 60;
/// `settler-pump-leans-on-production`: the smallest Food surplus and the
/// largest Production at which a city training a Settler asks for a
/// Production focus. See
/// `src/ai/advanced/settler_pump_leans_on_production.rs`.
pub(super) const SETTLER_PUMP_MIN_FOOD: f64 = 4.0;
pub(super) const SETTLER_PUMP_MAX_PRODUCTION: f64 = 5.0;
/// `space-city-leans-on-production`: the launch site and the launches, by
/// their host type names: the Spaceport district, every launch project (the
/// base game's three Mars parts and Gathering Storm's Mars base included) and
/// the Gathering Storm laser stations that speed the Exoplanet Expedition. The
/// control mod holds the same list (`CivvisProductionFocus.SPACE_BUILDS`).
pub(super) const SPACE_BUILDS: [&str; 10] = [
    "DISTRICT_SPACEPORT",
    "PROJECT_LAUNCH_EARTH_SATELLITE",
    "PROJECT_LAUNCH_MOON_LANDING",
    "PROJECT_LAUNCH_MARS_BASE",
    "PROJECT_LAUNCH_MARS_REACTOR",
    "PROJECT_LAUNCH_MARS_HABITATION",
    "PROJECT_LAUNCH_MARS_HYDROPONICS",
    "PROJECT_LAUNCH_EXOPLANET_EXPEDITION",
    "PROJECT_TERRESTRIAL_LASER",
    "PROJECT_ORBITAL_LASER",
];
/// `space-city-leans-on-production`: the smallest Food surplus at which a
/// city building one of [`SPACE_BUILDS`] asks for a Production focus. See
/// `src/ai/advanced/space_city_leans_on_production.rs`.
pub(super) const SPACE_CITY_MIN_FOOD: f64 = 2.0;
/// `diplo-wonder-leans-on-production`: the wonders that pay Diplomatic
/// Victory points (Statue of Liberty 4, Mahabodhi Temple 2, Potala Palace 1),
/// by their host `BuildingType`, and the smallest Food surplus at which a
/// city building one asks for a Production focus. The control mod holds the
/// same list (`CivvisProductionFocus.DIPLO_WONDERS`). See
/// `src/ai/advanced/diplo_wonder_leans_on_production.rs`.
pub(super) const DIPLO_WONDERS: [&str; 3] = [
    "BUILDING_STATUE_LIBERTY",
    "BUILDING_MAHABODHI_TEMPLE",
    "BUILDING_POTALA_PALACE",
];
pub(super) const DIPLO_WONDER_MIN_FOOD: f64 = 2.0;
/// `capped-city-leans-on-production`: the smallest Food surplus at which a
/// city with no Housing to spare (citizens at or over Housing, growth at a
/// quarter) asks for a Production focus, and the Housing room at which that
/// focus is released, where growth runs at full speed again. See
/// `src/ai/advanced/capped_city_leans_on_production.rs`.
pub(super) const CAPPED_CITY_MIN_FOOD: f64 = 4.0;
pub(super) const CAPPED_CITY_RELEASE_ROOM: f64 = 2.0;

/// Which Production focus rules are on, one per gene.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct ProductionLeans {
    /// `settler-pump-leans-on-production`.
    pub settler_pump: bool,
    /// `space-city-leans-on-production`.
    pub space_city: bool,
    /// `diplo-wonder-leans-on-production`.
    pub diplo_wonder: bool,
    /// `capped-city-leans-on-production`.
    pub capped_city: bool,
}

impl ProductionLeans {
    /// Whether any Production focus rule is on.
    pub(super) fn any(self) -> bool {
        self.settler_pump || self.space_city || self.diplo_wonder || self.capped_city
    }
}

pub(super) struct Choice {
    pub city: i64,
    pub verb: &'static str,
}

/// The governor chooses the workers. Only ask for extra Food near a
/// deadline if at least one better-fed assignment can keep the schedule.
fn production_to_spare(city: &mirror::StateCity) -> Option<f64> {
    if city.food_surplus <= 1e-6 {
        return None;
    }
    // A citizen due this turn cannot arrive any sooner.
    if city.growth_turns == 1.0 {
        return Some(0.0);
    }
    let left = city.production_cost - city.production_progress;
    if city.production_turns == 1.0
        && city.producing.is_some()
        && city.production_progress >= 0.0
        && left.is_finite()
        && left > 0.0
        && city.production.is_finite()
        && city.production > 0.0
    {
        // A build modifier may be what puts the finish in reach. Count
        // only spare Production visible in the city's own reading.
        return Some((city.production - left).max(0.0));
    }
    None
}

/// `unpaid`: only a tile that costs the city no Production will do.
fn richer_unworked_food(
    snapshot: &mirror::Snapshot,
    city: &mirror::StateCity,
    turn: u32,
    rescue_for: Option<i32>,
    unpaid: bool,
) -> bool {
    let Some(worked) = &city.worked else {
        return false;
    };
    let workers = || {
        worked
            .iter()
            .filter(|plot| (plot.x, plot.y) != (city.x, city.y))
            .filter_map(|plot| plot.yields.as_ref())
            .filter(|y| y.food.is_finite() && y.food >= 0.0)
    };
    let Some(lowest) = workers().map(|y| y.food).min_by(f64::total_cmp) else {
        return false;
    };
    let spare = if unpaid {
        Some(0.0)
    } else {
        production_to_spare(city)
    };
    let center = hex::offset_to_axial(city.x, city.y);
    // Search only the 37 positions in the city's working radius. For a
    // rescue the replacement must cover the whole shortfall in one swap.
    let gain = (-city.food_surplus).max(1.0);
    hex::disk(center, 3).into_iter().any(|(q, r)| {
        let pos = hex::axial_to_offset(q, r);
        !worked.iter().any(|plot| (plot.x, plot.y) == pos)
            && snapshot.plot_observed_since(pos, turn).is_some_and(|plot| {
                plot.oc == Some(city.id)
                    && !plot.i
                    && !plot.p
                    && plot.d.is_none()
                    && rescue_for.is_none_or(|owner| {
                        owner >= 0
                            && plot.o == owner
                            && plot.vis
                            && !plot.w
                            && plot.wo.is_none()
                            && plot.flooded != Some(true)
                            && plot.submerged != Some(true)
                    })
                    && plot.host_yields().is_some_and(|yields| {
                        yields.food.is_finite()
                            && yields.food >= lowest + gain
                            && spare.is_none_or(|margin| {
                                // Compare both yields for the same worker.
                                yields.production >= 0.0
                                    && workers().any(|held| {
                                        yields.food >= held.food + 1.0
                                            && held.production >= 0.0
                                            && yields.production + margin >= held.production
                                    })
                            })
                    })
            })
    })
}

/// A surplus of -1 is also the control mod's failed-read sentinel. Require
/// the city's independent GetYield(FOOD) to confirm the native deficit using
/// GlobalParameters.CITY_FOOD_CONSUMPTION_PER_POPULATION (2). An older
/// bridge cannot hold a rescue across multiple planning frames.
fn imminent_loss(city: &mirror::StateCity) -> bool {
    city.pop >= 2
        && city.food_focus_release_blocked == Some(false)
        && city.production_favored == Some(false)
        && city.production_disfavored == Some(false)
        && city.production_focus_managed == Some(false)
        && !is_space_build(city.producing.as_deref())
        && !city
            .producing
            .as_deref()
            .is_some_and(|p| DIPLO_WONDERS.contains(&p))
        && city.food >= 0.0
        && city.food + city.food_surplus < -1e-6
        && city.growth_threshold.is_finite()
        && city.growth_threshold > 0.0
        && city.growth_turns.is_finite()
        && city.growth_turns < 0.0
        && food_balance_confirmed(city)
}

fn food_balance_confirmed(city: &mirror::StateCity) -> bool {
    city.yields.as_ref().is_some_and(|yields| {
        let net = yields.food - 2.0 * f64::from(city.pop);
        yields.food >= 0.0 && (net - city.food_surplus).abs() <= 0.001
    })
}

/// The focus requests for this frame. `widened` (the gene
/// `food-focus-grows-the-small-city`) also favours Food in a city of up to
/// [`WIDE_MAX_POP`] growing at no more than [`WIDE_MAX_SURPLUS`] a turn, not
/// only in one stalled at zero, unless it is training a Settler or is the
/// capital through turn [`CAPITAL_PUMP_UNTIL`]; and it releases a growing
/// city's focus when a Settler starts or while it is that capital, once a
/// focus taken at zero surplus has brought its citizen.
pub(super) fn choices(
    snapshot: &mirror::Snapshot,
    state: &mirror::StateSnapshot,
    widened: bool,
) -> Vec<Choice> {
    let mut choices = Vec::new();
    for city in &state.cities {
        let (Some(favored), Some(disfavored), Some(managed)) = (
            city.food_favored,
            city.food_disfavored,
            city.food_focus_managed,
        ) else {
            continue;
        };
        let Some(headroom) = city
            .housing
            .filter(|housing| housing.is_finite() && *housing >= 0.0)
            .map(|housing| housing - f64::from(city.pop))
        else {
            continue;
        };
        let threatened = city.damage > 0.0 || city.wall_damage > 0.0;
        // `food-focus-grows-the-small-city`: a city training a Settler is the
        // settler pump, and the focus costs it about a sixth of its
        // Production. Live #4190 v1: the capital held the focus 19-50 of its
        // first 60 turns in 5 of 8 seated games, 6-32 of them on a Settler,
        // and the empire stood at 4 cities at t60 against 5.
        // v3: the capital is that pump for the whole opening. Russia Deity
        // 115325Z took the focus at t1, was refused its release 22 times
        // (the host's own allocation ran -2 Food at the housing cap, so the
        // agent restored the focus), made 5 Production a turn where the
        // released frames show 11, and ordered its first Settler at t44.
        let settler_pump = city.producing.as_deref() == Some("UNIT_SETTLER")
            || (city.capital && state.turn <= CAPITAL_PUMP_UNTIL);
        // v4: a surplus above zero under a focus taken at zero is the focus at
        // work. Released on it, the city's own allocation stalls again: 199
        // such releases on 77 of 485 live capitals moved the surplus
        // 0.14 -> 2.70 -> 0.45, and 13% of them brought a citizen.
        let awaits_citizen = city
            .food_focus_stalled_pop
            .is_some_and(|pop| city.pop <= pop);
        let verb = if managed {
            // A release can span exports. The mod owns it until the final
            // end-turn safety check, including any necessary restoration.
            let release = match city.food_focus_rescue_turn {
                Some(turn) => state.turn > turn,
                None => {
                    headroom < 2.0
                        || city.pop >= 6
                        || state.turn >= 130
                        || threatened
                        || (widened && settler_pump && city.food_surplus > 1e-6 && !awaits_citizen)
                }
            };
            (favored && !disfavored && city.food_focus_release_blocked != Some(true) && release)
                .then_some("RELEASE_FOOD")
        } else if !favored
            && !disfavored
            && city.damage == 0.0
            && city.wall_damage == 0.0
            && city.food_surplus.is_finite()
            && city.overall_growth_mult.is_finite()
            && city.overall_growth_mult > 0.0
            && snapshot.turn <= state.turn
        {
            // The tiles of a starving, stalled or slow city also arrive in a
            // turn-start delta between sweeps. This leaves snapshot.turn
            // behind, so require the plot's own turn above. Between sweeps a
            // slow city, unlike a stalled one, asks only for a free trade.
            let stalled = city.food_surplus.abs() <= 1e-6;
            let grow = state.turn <= 100
                && (1..=if widened { WIDE_MAX_POP } else { 4 }).contains(&city.pop)
                && headroom >= 2.0
                && (stalled
                    || (widened
                        && !settler_pump
                        && (0.0..=WIDE_MAX_SURPLUS).contains(&city.food_surplus)));
            let rescue = city.food_surplus < -1e-6
                && !settler_pump
                && headroom >= 0.0
                && imminent_loss(city);
            ((grow || rescue)
                && richer_unworked_food(
                    snapshot,
                    city,
                    state.turn,
                    rescue.then_some(state.seat.local_player),
                    grow && !stalled && snapshot.turn != state.turn,
                ))
            .then_some("FAVOR_FOOD")
        } else {
            None
        };
        if let Some(verb) = verb {
            choices.push(Choice {
                city: city.id,
                verb,
            });
        }
    }
    choices
}

/// `space-city-leans-on-production`: whether a host queue head is one of
/// [`SPACE_BUILDS`].
pub(super) fn is_space_build(producing: Option<&str>) -> bool {
    producing.is_some_and(|item| SPACE_BUILDS.contains(&item))
}

/// The Production focus requests for this frame.
///
/// `settler_pump` (`settler-pump-leans-on-production`): a city whose queue
/// head is a Settler, on a Food surplus of at least [`SETTLER_PUMP_MIN_FOOD`]
/// and a Production of at most [`SETTLER_PUMP_MAX_PRODUCTION`], with no Food
/// preference and no Production preference, asks for `FAVOR_PRODUCTION`.
///
/// `space_city` (`space-city-leans-on-production`): a city whose queue head
/// is a Spaceport or a launch ([`is_space_build`]), undamaged, on a Food
/// surplus of at least [`SPACE_CITY_MIN_FOOD`], with no Food preference and
/// no Production preference, asks for `FAVOR_PRODUCTION`, whatever its
/// Production.
///
/// `diplo_wonder` (`diplo-wonder-leans-on-production`): a city whose queue
/// head is one of [`DIPLO_WONDERS`], on a Food surplus of at least
/// [`DIPLO_WONDER_MIN_FOOD`], with no Food preference and no Production
/// preference, asks for `FAVOR_PRODUCTION_WONDER`.
///
/// `capped_city` (`capped-city-leans-on-production`): a city with no Housing
/// to spare (citizens at or over its Housing) on a Food surplus of at least
/// [`CAPPED_CITY_MIN_FOOD`], with no Food preference and no Production
/// preference, asks for `FAVOR_PRODUCTION_CAPPED`, whatever it builds.
/// With at most one free Housing it may also ask for a shorter build via
/// `FAVOR_PRODUCTION_FINISH` when a current plot would save a turn. It
/// keeps the focus until its Housing room reaches
/// [`CAPPED_CITY_RELEASE_ROOM`].
///
/// A Production preference the export says is ours is kept while any on
/// rule still holds (its build heads the queue, or the city is still
/// capped) and the city does not starve, then released. Older hosts export
/// no Production preference and receive no request for it. With only
/// `settler_pump` on this is the settler pump's rule unchanged.
pub(super) fn production_focus_choices(
    snapshot: &mirror::Snapshot,
    state: &mirror::StateSnapshot,
    leans: ProductionLeans,
) -> Vec<Choice> {
    let ProductionLeans {
        settler_pump,
        space_city,
        diplo_wonder,
        capped_city,
    } = leans;
    let mut choices = Vec::new();
    for city in &state.cities {
        let (Some(favored), Some(disfavored), Some(managed)) = (
            city.production_favored,
            city.production_disfavored,
            city.production_focus_managed,
        ) else {
            continue;
        };
        let settler = settler_pump && city.producing.as_deref() == Some("UNIT_SETTLER");
        let space = space_city && is_space_build(city.producing.as_deref());
        let wonder = diplo_wonder
            && city
                .producing
                .as_deref()
                .is_some_and(|head| DIPLO_WONDERS.contains(&head));
        // `capped-city-leans-on-production`: the city's Housing room, when
        // the export reads it.
        let room = city
            .housing
            .filter(|housing| housing.is_finite() && *housing >= 0.0)
            .map(|housing| housing - f64::from(city.pop));
        let capped = capped_city && room.is_some_and(|room| room < CAPPED_CITY_RELEASE_ROOM);
        let verb = if managed && favored && !disfavored {
            let starving = city.food_surplus.is_finite() && city.food_surplus < 0.0;
            (!(settler || space || wonder || capped) || starving).then_some("RELEASE_PRODUCTION")
        } else {
            let unset = city.food_favored == Some(false)
                && city.food_disfavored == Some(false)
                && !favored
                && !disfavored
                && !managed;
            let pump = settler
                && city.food_surplus.is_finite()
                && city.food_surplus >= SETTLER_PUMP_MIN_FOOD
                && city.production.is_finite()
                && city.production >= 0.0
                && city.production <= SETTLER_PUMP_MAX_PRODUCTION;
            // A launch site or a launch converts spare Food into Production:
            // the race is decided by the build, not by the next citizen.
            let launch = space
                && city.food_surplus.is_finite()
                && city.food_surplus >= SPACE_CITY_MIN_FOOD
                && city.damage == 0.0;
            let lean_wonder = wonder
                && city.food_surplus.is_finite()
                && city.food_surplus >= DIPLO_WONDER_MIN_FOOD;
            // A city at its Housing grows at a quarter of its Food: the spare
            // Food buys almost nothing, the Production it could work instead
            // builds now.
            let lean_capped = capped
                && room.is_some_and(|room| room <= 0.0)
                && city.food_surplus.is_finite()
                && city.food_surplus >= CAPPED_CITY_MIN_FOOD;
            if !unset {
                None
            } else if pump || launch {
                Some("FAVOR_PRODUCTION")
            } else if lean_wonder {
                Some("FAVOR_PRODUCTION_WONDER")
            } else if lean_capped {
                Some("FAVOR_PRODUCTION_CAPPED")
            } else if capped
                && room.is_some_and(|room| room <= 1.0)
                && housing::can_finish_sooner(snapshot, state, city)
            {
                Some("FAVOR_PRODUCTION_FINISH")
            } else {
                None
            }
        };
        if let Some(verb) = verb {
            choices.push(Choice {
                city: city.id,
                verb,
            });
        }
    }
    choices
}

fn production_target(order: &IssuedOrder) -> Option<bool> {
    match order.verb.as_deref()? {
        "FAVOR_PRODUCTION"
        | "FAVOR_PRODUCTION_WONDER"
        | "FAVOR_PRODUCTION_CAPPED"
        | "FAVOR_PRODUCTION_FINISH" => Some(true),
        "RELEASE_PRODUCTION" => Some(false),
        _ => None,
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Focus {
    Production,
    Food,
}

fn focus_target(order: &IssuedOrder) -> Option<(Focus, bool)> {
    match order.verb.as_deref()? {
        "FAVOR_FOOD" => Some((Focus::Food, true)),
        "RELEASE_FOOD" => Some((Focus::Food, false)),
        _ => production_target(order).map(|target| (Focus::Production, target)),
    }
}

/// A Spaceport city leaned on Production, switched to a Spy, then released
/// the focus in a replan. Fukuoka did the same with Food and a Settler.
/// A later order alone says nothing about whether the first one landed.
pub(super) fn verify_turn(read: &super::Readback<'_>) -> Verdict {
    let verdict = verify(read.order, read.after);
    if matches!(verdict, Verdict::Failed(_)) {
        if let Some(observed) = observed_reversal(read) {
            return observed;
        }
    }
    verdict
}

fn observed_reversal(read: &super::Readback<'_>) -> Option<Verdict> {
    let (order, before, after) = (read.order, read.before, read.after);
    let (focus, target) = focus_target(order)?;
    let mut sent = read.later.frames.iter().flat_map(|frame| {
        frame.orders.iter().filter_map(move |other| {
            (other.kind == "city_focus" && other.subject == order.subject).then_some((frame, other))
        })
    });
    let (original, first) = sent.next()?;
    if first != order
        || original.turn != before.turn
        || original.frame != before.frame
        || before.turn.checked_add(1) != Some(after.turn)
    {
        return None;
    }
    let city = before.cities.iter().find(|c| Some(c.id) == order.subject)?;
    let same_city = |c: &mirror::StateCity| c.id == city.id && c.x == city.x && c.y == city.y;
    let later_board = |frame: &super::PendingOrders| {
        frame.turn == before.turn
            && frame.frame > before.frame
            && frame.before.turn == before.turn
            && frame.before.frame == frame.frame
            && frame.before.seat.local_player == before.seat.local_player
    };
    let shows = |state: &mirror::StateSnapshot, active| {
        state.seat.local_player == before.seat.local_player
            && state.cities.iter().any(|c| {
                same_city(c)
                    && match focus {
                        Focus::Production => {
                            c.production_favored == Some(active)
                                && c.production_focus_managed == Some(active)
                                && c.production_disfavored == Some(false)
                        }
                        Focus::Food => {
                            c.food_favored == Some(active)
                                && c.food_focus_managed == Some(active)
                                && c.food_disfavored == Some(false)
                                && c.food_focus_release_blocked == Some(false)
                        }
                    }
            })
    };
    if !shows(before, !target) || !shows(after, !target) {
        return None;
    }
    // A repeat, a second reversal or a missing frame is ambiguous.
    if let Some((later, reverse)) = sent.next() {
        return (sent.next().is_none()
            && focus_target(reverse) == Some((focus, !target))
            && later_board(later)
            && shows(&later.before, target))
        .then_some(Verdict::Verified);
    }
    // CivvisCitizenGrowth.read restores Food itself if the new allocation
    // would starve the city. The release was provisional, as in verify().
    (focus == Focus::Food
        && !target
        && read.later.frames.iter().any(|frame| {
            later_board(frame)
                && frame.before.cities.iter().any(|c| {
                    same_city(c)
                        && c.food_favored == Some(false)
                        && c.food_focus_managed == Some(true)
                        && c.food_disfavored == Some(false)
                        && c.food_focus_release_blocked == Some(true)
                        && c.food_surplus.is_finite()
                        && c.food_surplus < 0.0
                        && food_balance_confirmed(c)
                })
        }))
    .then_some(Verdict::Unverifiable)
}

pub(super) fn verify(order: &IssuedOrder, after: &mirror::StateSnapshot) -> Verdict {
    let Some(city) = after
        .cities
        .iter()
        .find(|city| Some(city.id) == order.subject)
    else {
        return Verdict::Failed("city_gone".into());
    };
    // `settler-pump-leans-on-production`: a Production focus is read back
    // from its own pair. An export without it comes from a mod that takes
    // no Production focus, which refused the order: a failure, so the
    // three-strike rule withholds the ask instead of repeating it every turn.
    if let Some(target) = production_target(order) {
        let (Some(favored), Some(managed)) =
            (city.production_favored, city.production_focus_managed)
        else {
            return Verdict::Failed("production_focus_not_exported".into());
        };
        return if favored == target && managed == target {
            Verdict::Verified
        } else {
            Verdict::Failed("production_focus_unchanged".into())
        };
    }
    let (Some(favored), Some(managed)) = (city.food_favored, city.food_focus_managed) else {
        return Verdict::Unverifiable;
    };
    match order.verb.as_deref() {
        Some("FAVOR_FOOD") if favored && managed => Verdict::Verified,
        Some("RELEASE_FOOD") if !favored && !managed => Verdict::Verified,
        // The final allocation check can still undo a provisional release.
        Some("RELEASE_FOOD") if managed && city.food_focus_release_blocked == Some(true) => {
            Verdict::Unverifiable
        }
        Some("FAVOR_FOOD" | "RELEASE_FOOD") => Verdict::Failed("food_focus_unchanged".into()),
        _ => Verdict::Failed("unknown_food_focus".into()),
    }
}

#[cfg(test)]
#[path = "citizen_growth_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "citizen_growth/finish_tests.rs"]
mod finish_tests;

#[cfg(test)]
#[path = "citizen_growth/rescue_tests.rs"]
mod rescue_tests;

#[cfg(test)]
#[path = "citizen_growth/housing_tests.rs"]
mod housing_tests;

#[cfg(test)]
#[path = "citizen_growth/replan_tests.rs"]
mod replan_tests;
