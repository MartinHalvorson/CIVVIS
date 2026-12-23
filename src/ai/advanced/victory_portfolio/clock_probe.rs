//! What the victory clocks read off a board, laid out for fitting them to how
//! recorded games really ended. Developer tools only: `clock_export` writes
//! these readings beside each game's real ending.
//!
//! The feature only ever adds a whole public function, so that a build with
//! it stands in for one without (`tools/test_ci_gate.py`). Each function here
//! therefore brings its own imports, and the module holds nothing else.

use crate::ai::AdvancedAi;

#[cfg(feature = "developer-tools")]
pub fn rounded(value: f64, places: i32) -> f64 {
    if !value.is_finite() {
        return value;
    }
    let scale = libm::pow(10.0, f64::from(places));
    libm::round(value * scale) / scale
}

impl AdvancedAi {
    /// One seat's readings for one turn: cheap enough to take every turn, so
    /// that a fit can read how fast each of them has been rising.
    ///
    /// In order: science, culture, production, faith, gold and food a turn;
    /// tourism a turn; foreign and domestic tourists; Diplomatic Victory
    /// Points; technologies; civics; cities; citizens; score; military power;
    /// Science launches finished; capitals held; the most domestic tourists
    /// any living rival has; and our faith's cities short of a majority in
    /// the rivals holding out, those rivals, and its cities anywhere (each
    /// -1 with no religion founded).
    #[cfg(feature = "developer-tools")]
    pub fn victory_clock_pulse(g: &crate::game::Game, pid: usize) -> Vec<f64> {
        use super::empire_yields;
        use super::learned_clock::{culture_bar, rivals, FaithTally};
        use rounded as round;
        let _memo = g.query_memo();
        let player = &g.players[pid];
        let yields = empire_yields(g, pid);
        let cities = g.player_city_ids(pid);
        let citizens: i32 = cities.iter().map(|cid| g.cities[cid].pop).sum();
        let capitals = g
            .cities
            .values()
            .filter(|city| {
                city.is_capital
                    && city.owner == pid
                    && !g.players[city.original_owner].is_minor
                    && !g.players[city.original_owner].is_barbarian
            })
            .count();
        let faith = FaithTally::read(g, pid, &rivals(g, pid));
        let faith =
            |read: fn(&FaithTally) -> i64| faith.as_ref().map_or(-1.0, |tally| read(tally) as f64);
        vec![
            round(yields.science, 2),
            round(yields.culture, 2),
            round(yields.production, 2),
            round(yields.faith, 2),
            round(yields.gold, 2),
            round(yields.food, 2),
            round(g.tourism_per_turn(pid), 2),
            g.foreign_tourists(pid) as f64,
            g.domestic_tourists(pid) as f64,
            player.dvp as f64,
            player.techs.len() as f64,
            player.civics.len() as f64,
            cities.len() as f64,
            f64::from(citizens),
            g.score(pid) as f64,
            round(g.military_power(pid), 1),
            player.science_projects.len() as f64,
            capitals as f64,
            culture_bar(g, pid) as f64,
            faith(|tally| tally.missing),
            faith(|tally| tally.holdouts),
            faith(|tally| tally.following),
        ]
    }

    /// Everything a clock is built from, for one seat on one turn: the parts
    /// of each road before any growth or calibration is applied, the clocks
    /// as the planner reads them (today's pace held) and as published.
    #[cfg(feature = "developer-tools")]
    pub fn victory_clock_probe(g: &crate::game::Game, pid: usize) -> serde_json::Value {
        use super::learned_clock::{self, rivals, Seat};
        use super::{empire_yields, growth_origin, opponents, VictoryTarget, YieldGrowth};
        use rounded as round;
        use serde_json::{json, Value};
        let _memo = g.query_memo();
        let player = &g.players[pid];
        let yields = empire_yields(g, pid);
        let now = f64::from(g.turn);
        let leading_score = g
            .players
            .iter()
            .filter(|p| !p.is_minor && !p.is_barbarian)
            .map(|p| g.team_score_rank_key(p.id).0)
            .max()
            .unwrap_or(0);
        let races = g.victory_races(pid, leading_score);
        let clocks = |growth: YieldGrowth| -> Value {
            Self::forecast_portfolio(g, pid, growth)
                .into_iter()
                .map(|forecast| {
                    json!([
                        forecast.target.as_str(),
                        forecast.finish_turn.map(|turn| round(turn - now, 2)),
                        forecast.bottleneck,
                    ])
                })
                .collect()
        };
        let met = opponents(g, pid);
        let rivals = rivals(g, pid);
        let period = g.standard_duration(30).max(1);
        let roads = [
            VictoryTarget::Science,
            VictoryTarget::Culture,
            VictoryTarget::Religion,
            VictoryTarget::Diplomacy,
        ];
        let seat = Seat::read(g, pid);
        let readings: Vec<Value> = roads
            .into_iter()
            .filter_map(|target| learned_clock::readings(g, pid, target, yields, &seat))
            .map(|readings| json!([readings.regime.name(), readings.values]))
            .collect();
        let fitted: Vec<Value> = roads
            .into_iter()
            .map(|target| {
                json!([
                    target.as_str(),
                    learned_clock::turns_left(g, pid, target, yields, &seat)
                        .map(|turns| round(turns, 2)),
                ])
            })
            .collect();
        json!({
            "pid": pid,
            "alive": player.alive,
            "origin": growth_origin(g),
            "races": [
                round(races.science, 1), round(races.culture, 1), round(races.religious, 1),
                round(races.diplomatic, 1), round(races.domination, 1), round(races.score, 1),
            ],
            "met": met.len(),
            "rivals": rivals.len(),
            "readings": readings,
            "fitted": fitted,
            "science": probe_science(g, pid, yields.science),
            "culture": probe_culture(g, pid, &met, &rivals),
            "religion": probe_religion(g, pid, &rivals, yields.faith),
            "domination": probe_domination(g, pid),
            "score": [
                g.team_score_rank_key(pid).0,
                rivals.iter().map(|other| g.team_score_rank_key(*other).0).max().unwrap_or(0),
            ],
            "diplomacy": {
                "favor": round(player.diplomatic_favor, 1),
                "rival": rivals.iter().map(|other| g.players[*other].dvp).max().unwrap_or(0),
                "congress": g.world_era >= 2,
                "to_session": period - g.turn % period,
                "period": period,
                "sources": player
                    .counters
                    .iter()
                    .filter_map(|(key, points)| {
                        key.strip_prefix("dvp:").map(|source| (source.to_string(), *points))
                    })
                    .collect::<std::collections::BTreeMap<String, i64>>(),
            },
            "flat": clocks(YieldGrowth::FLAT),
            "published": clocks(YieldGrowth::EXPECTED),
        })
    }

    /// Nanoseconds one seat's readings take: what its roads share, then the
    /// Science, Culture, Religion and Diplomacy roads' own. For counting what
    /// a published clock costs; call it under the caller's query memo.
    #[cfg(feature = "developer-tools")]
    pub fn victory_clock_reading_costs(g: &crate::game::Game, pid: usize) -> [u128; 5] {
        use super::learned_clock::{self, Seat};
        use super::{empire_yields, VictoryTarget};
        let mut costs = [0; 5];
        let yields = empire_yields(g, pid);
        let start = std::time::Instant::now();
        let seat = Seat::read(g, pid);
        costs[0] = start.elapsed().as_nanos();
        for (slot, target) in [
            VictoryTarget::Science,
            VictoryTarget::Culture,
            VictoryTarget::Religion,
            VictoryTarget::Diplomacy,
        ]
        .into_iter()
        .enumerate()
        {
            let start = std::time::Instant::now();
            std::hint::black_box(learned_clock::readings(g, pid, target, yields, &seat));
            costs[slot + 1] = start.elapsed().as_nanos();
        }
        costs
    }

    /// The names of every regime's readings, in the order a probe lists
    /// their values.
    #[cfg(feature = "developer-tools")]
    pub fn victory_clock_reading_names() -> serde_json::Value {
        use super::learned_clock::Regime;
        use serde_json::{json, Value};
        Regime::ALL
            .iter()
            .map(|regime| (regime.name().to_string(), json!(regime.readings())))
            .collect::<serde_json::Map<String, Value>>()
            .into()
    }
}

/// The Science road's parts: for every stage still to build, the science
/// its technologies still cost and the turns its production takes at
/// today's pace. A clock for any growth can be rebuilt from these.
#[cfg(feature = "developer-tools")]
pub fn probe_science(g: &crate::game::Game, pid: usize, science: f64) -> serde_json::Value {
    use super::learned_clock::ScienceParts;
    use rounded as round;
    use serde_json::json;
    let read = ScienceParts::read(g, pid, science);
    let mut parts = json!({
        "science": round(read.science, 2),
        "needed": read.needed,
        "tree": round(read.tree, 0),
        "known": round(read.known, 0),
        "done": read.done,
    });
    if let Some((distance, speed)) = read.flying {
        parts["flying"] = json!([round(distance, 2), round(speed, 3)]);
        return parts;
    }
    let Some(production) = read.launch_production else {
        return parts;
    };
    parts["launch_production"] = json!(round(production, 2));
    if production <= 0.0 || science <= 0.0 {
        return parts;
    }
    parts["pad"] = json!(read.pad);
    if read.no_site {
        parts["no_site"] = json!(true);
        return parts;
    }
    if !read.stages.is_empty() {
        parts["stages"] = read
            .stages
            .iter()
            .map(|(work, build)| json!([round(*work, 1), round(*build, 3)]))
            .collect();
    }
    parts
}

/// The Culture road's parts: our visitors and what we draw a turn, and
/// every met rival's bar and how fast it rises.
#[cfg(feature = "developer-tools")]
pub fn probe_culture(
    g: &crate::game::Game,
    pid: usize,
    met: &[usize],
    everyone: &[usize],
) -> serde_json::Value {
    use super::empire_yields;
    use super::learned_clock::{bar_rise, culture_bar, visitor_rate};
    use rounded as round;
    use serde_json::json;
    json!({
        "visitors": g.foreign_tourists(pid),
        "domestic": g.domestic_tourists(pid),
        "tourism": round(g.tourism_per_turn(pid).max(0.0), 2),
        "rate": round(visitor_rate(g, pid, met), 4),
        "rate_all": round(visitor_rate(g, pid, everyone), 4),
        "bar": culture_bar(g, pid),
        "rise": round(bar_rise(g, everyone), 4),
        "rival_visitors": everyone.iter().map(|other| g.foreign_tourists(*other)).max().unwrap_or(0),
        "rivals": met
            .iter()
            .map(|other| json!([
                g.domestic_tourists(*other),
                round(empire_yields(g, *other).culture.max(0.0) / 100.0, 4),
            ]))
            .collect::<Vec<_>>(),
    })
}

/// The Religious road's parts: how many rivals still hold out, the cities
/// short of a majority in them, and the faith to pay for the charges.
#[cfg(feature = "developer-tools")]
pub fn probe_religion(
    g: &crate::game::Game,
    pid: usize,
    rivals: &[usize],
    faith_income: f64,
) -> serde_json::Value {
    use super::learned_clock::{holy_sites, rival_converted, FaithPurse, FaithTally};
    use rounded as round;
    use serde_json::json;
    let player = &g.players[pid];
    let (Some(faith), Some(tally)) = (player.religion.as_deref(), FaithTally::read(g, pid, rivals))
    else {
        return json!({
            "founded": false,
            "open": g.religions_founded() < g.max_religions(),
            "holy_sites": holy_sites(g, pid),
        });
    };
    let purse = FaithPurse::read(g, pid, faith, faith_income);
    json!({
        "founded": true,
        "holdouts": tally.holdouts,
        "missing": tally.missing,
        "largest": tally.largest,
        "nearest": tally.nearest,
        "farthest": tally.farthest,
        "following": tally.following,
        "rival_cities": tally.rival_cities,
        "home": g.civ_follows_religion(pid, faith),
        "units": purse.units,
        "charges": purse.charges,
        "price": purse.price.map(|price| round(price, 1)),
        "bank": round(purse.bank, 1),
        "income": round(purse.income, 2),
        "cities": g.cities.len(),
        "religions": g.religions_founded(),
        "rival_converted": rival_converted(g, rivals),
    })
}

/// The Domination road's parts: the capitals still standing against us,
/// how far off they are, and our army against the strongest of them.
#[cfg(feature = "developer-tools")]
pub fn probe_domination(g: &crate::game::Game, pid: usize) -> serde_json::Value {
    use rounded as round;
    use serde_json::json;
    let capitals: Vec<_> = g
        .cities
        .values()
        .filter(|city| {
            city.is_capital
                && !g.players[city.original_owner].is_minor
                && !g.players[city.original_owner].is_barbarian
        })
        .collect();
    let held = capitals
        .iter()
        .filter(|city| city.owner == pid || g.same_team(pid, city.owner))
        .count();
    let own = g.player_city_ids(pid);
    let mut travel = 0.0;
    let mut strongest: f64 = 0.0;
    let mut total_rival: f64 = 0.0;
    let mut remaining = 0usize;
    for city in capitals
        .iter()
        .filter(|city| city.owner != pid && !g.same_team(pid, city.owner))
    {
        let Some(distance) = own
            .iter()
            .map(|home| g.wdist(g.cities[home].pos, city.pos))
            .min()
        else {
            continue;
        };
        travel += f64::from(distance) / 2.0;
        strongest = strongest.max(g.military_power(city.owner));
        remaining += 1;
    }
    for other in g
        .players
        .iter()
        .filter(|p| p.id != pid && p.alive && !p.is_minor && !p.is_barbarian)
    {
        total_rival += g.military_power(other.id);
    }
    let units = g.player_unit_ids(pid);
    let wars = g
        .players
        .iter()
        .filter(|p| {
            p.id != pid && p.alive && !p.is_minor && !p.is_barbarian && g.is_at_war(pid, p.id)
        })
        .count();
    json!({
        "held": held,
        "capitals": capitals.len(),
        "majors": g.players.iter().filter(|p| !p.is_minor && !p.is_barbarian).count(),
        "alive": g.players.iter().filter(|p| !p.is_minor && !p.is_barbarian && p.alive).count(),
        "remaining": remaining,
        "travel": round(travel, 1),
        "power": round(g.military_power(pid), 1),
        "strongest": round(strongest, 1),
        "rival_power": round(total_rival, 1),
        "capture": units.iter().any(|uid| g.rules.units[&g.units[uid].kind].is_melee_capable()),
        "breach": units.iter().any(|uid| g.rules.units[&g.units[uid].kind].siege),
        "walls": capitals.iter().any(|city| city.owner != pid && g.city_can_strike(city)),
        "wars": wars,
        "taken": g.players[pid].counters.get("captures").copied().unwrap_or(0),
    })
}
