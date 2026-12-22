//! What the victory clocks read off a board, laid out for fitting them to how
//! recorded games really ended. Developer tools only: `clock_export` writes
//! these readings beside each game's real ending.

use super::{empire_yields, growth_origin, opponents, YieldGrowth};
use crate::ai::AdvancedAi;
use crate::game::{Game, Item};
use crate::name::Name;
use serde_json::{json, Value};

/// The four launches of the Science victory, in the order they are built.
const LAUNCHES: [&str; 4] = [
    "launch_earth_satellite",
    "launch_moon_landing",
    "launch_mars_colony",
    "exoplanet_expedition",
];

fn round(value: f64, places: i32) -> f64 {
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
    /// Science launches finished; capitals held.
    pub fn victory_clock_pulse(g: &Game, pid: usize) -> Vec<f64> {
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
        ]
    }

    /// Everything a clock is built from, for one seat on one turn: the parts
    /// of each road before any growth or calibration is applied, the clocks
    /// as the planner reads them (today's pace held) and as published.
    pub fn victory_clock_probe(g: &Game, pid: usize) -> Value {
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
        let rivals = opponents(g, pid);
        json!({
            "pid": pid,
            "alive": player.alive,
            "origin": growth_origin(g),
            "races": [
                round(races.science, 1), round(races.culture, 1), round(races.religious, 1),
                round(races.diplomatic, 1), round(races.domination, 1), round(races.score, 1),
            ],
            "met": rivals.len(),
            "science": Self::probe_science(g, pid, yields.science),
            "culture": Self::probe_culture(g, pid, &rivals),
            "religion": Self::probe_religion(g, pid, &rivals, yields.faith),
            "domination": Self::probe_domination(g, pid),
            "score": [
                g.team_score_rank_key(pid).0,
                rivals.iter().map(|other| g.team_score_rank_key(*other).0).max().unwrap_or(0),
            ],
            "favor": round(player.diplomatic_favor, 1),
            "flat": clocks(YieldGrowth::FLAT),
            "published": clocks(YieldGrowth::EXPECTED),
        })
    }

    /// The Science road's parts: for every stage still to build, the science
    /// its technologies still cost and the turns its production takes at
    /// today's pace. A clock for any growth can be rebuilt from these.
    fn probe_science(g: &Game, pid: usize, science: f64) -> Value {
        let player = &g.players[pid];
        let needed = g.science_victory_points_needed(pid);
        let tree: f64 = g.rules.techs.keys().map(|tech| g.tech_cost(tech)).sum();
        let known: f64 = player.techs.iter().map(|tech| g.tech_cost(tech)).sum();
        let mut parts = json!({
            "science": round(science, 2),
            "needed": needed,
            "tree": round(tree, 0),
            "known": round(known + player.research_progress, 0),
            "done": LAUNCHES.iter().filter(|name| player.science_projects.contains(**name)).count(),
        });
        if player.science_projects.contains("exoplanet_expedition") {
            parts["flying"] = json!([
                round((needed - g.science_victory_points(pid)).max(0.0), 2),
                round(g.exoplanet_speed(pid), 3),
            ]);
            return parts;
        }
        let Some(cid) = Self::science_drive_pick_launch_city_v2(g, pid) else {
            return parts;
        };
        let city = &g.cities[&cid];
        let production = g.city_yields(cid).production;
        parts["launch_production"] = json!(round(production, 2));
        if production <= 0.0 || science <= 0.0 {
            return parts;
        }
        let build = |item: &Item| {
            let bank = if city.queue.first() == Some(item) {
                city.production
            } else {
                0.0
            };
            (g.item_cost_for_city(pid, cid, item) - bank).max(0.0)
                / (production * g.item_prod_mult(pid, cid, Some(item))).max(0.1)
        };
        // Each stage as [science its technologies still cost, build turns].
        let mut stages: Vec<Value> = Vec::new();
        let pad = crate::name!("spaceport");
        parts["pad"] = json!(Self::city_has_spaceport(g, cid));
        if !Self::city_has_spaceport(g, cid) {
            let Some(pos) = city
                .queue
                .iter()
                .find_map(|item| match item {
                    Item::District { district, pos } if *district == pad => Some(*pos),
                    _ => None,
                })
                .or_else(|| g.district_sites(cid, pad).into_iter().next())
            else {
                parts["no_site"] = json!(true);
                return parts;
            };
            let item = Item::District { district: pad, pos };
            stages.push(json!([
                round(Self::tech_work(g, pid, crate::name!("rocketry")), 1),
                round(build(&item), 3),
            ]));
        }
        let mut goals = vec![crate::name!("rocketry")];
        for name in LAUNCHES {
            if player.science_projects.contains(name) {
                continue;
            }
            let Some(project) = g.rules.projects.get(name) else {
                break;
            };
            if let Some(tech) = project.tech {
                goals.push(tech);
            }
            let item = Item::Project {
                project: Name::new(name),
            };
            stages.push(json!([
                round(Self::tech_work_many(g, pid, &goals), 1),
                round(build(&item), 3),
            ]));
        }
        parts["stages"] = json!(stages);
        parts
    }

    /// The Culture road's parts: our visitors and what we draw a turn, and
    /// every met rival's bar and how fast it rises.
    fn probe_culture(g: &Game, pid: usize, rivals: &[usize]) -> Value {
        let tourism = g.tourism_per_turn(pid).max(0.0);
        let religious = g.religious_tourism_per_turn(pid).clamp(0.0, tourism);
        let starting = g
            .players
            .iter()
            .filter(|p| !p.is_minor && !p.is_barbarian)
            .count()
            .max(1);
        let rate = rivals
            .iter()
            .map(|other| {
                (tourism - religious) * g.international_tourism_multiplier(pid, *other, false)
                    + religious * g.international_tourism_multiplier(pid, *other, true)
            })
            .sum::<f64>()
            / (starting as f64 * crate::game::TOURISM_PER_VISITOR);
        json!({
            "visitors": g.foreign_tourists(pid),
            "domestic": g.domestic_tourists(pid),
            "tourism": round(tourism, 2),
            "rate": round(rate, 4),
            "rivals": rivals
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
    fn probe_religion(g: &Game, pid: usize, rivals: &[usize], faith_income: f64) -> Value {
        let player = &g.players[pid];
        let Some(faith) = player.religion.as_deref() else {
            return json!({
                "founded": false,
                "open": g.religions_founded() < g.max_religions(),
            });
        };
        let mut missing_cities = 0usize;
        let mut holdouts = 0usize;
        let mut farthest = 0i32;
        let own = g.player_city_ids(pid);
        for other in rivals.iter().copied().chain(std::iter::once(pid)) {
            if g.civ_follows_religion(other, faith) {
                continue;
            }
            holdouts += 1;
            let cities = g.player_city_ids(other);
            let majority = cities.len() / 2 + 1;
            let held = cities
                .iter()
                .filter(|cid| g.city_religion(&g.cities[cid]) == Some(faith))
                .count();
            missing_cities += majority.saturating_sub(held);
            for cid in cities {
                if let Some(distance) = own
                    .iter()
                    .map(|home| g.wdist(g.cities[home].pos, g.cities[&cid].pos))
                    .min()
                {
                    farthest = farthest.max(distance);
                }
            }
        }
        let charges: i32 = g
            .player_unit_ids(pid)
            .iter()
            .filter_map(|uid| {
                let unit = &g.units[uid];
                (unit.religion.as_deref() == Some(faith)
                    && g.rules.units[&unit.kind].religious_spread > 0.0)
                    .then_some(unit.charges)
            })
            .sum();
        let price = own
            .iter()
            .filter_map(|cid| {
                g.unit_purchase_cost(pid, *cid, "missionary", "faith")
                    .or_else(|| g.unit_purchase_cost(pid, *cid, "apostle", "faith"))
            })
            .min_by(f64::total_cmp);
        json!({
            "founded": true,
            "holdouts": holdouts,
            "missing": missing_cities,
            "farthest": farthest,
            "charges": charges,
            "price": price.map(|price| round(price, 1)),
            "bank": round(player.faith, 1),
            "income": round(faith_income, 2),
            "following": g.cities_following_religion(pid),
            "cities": g.cities.len(),
        })
    }

    /// The Domination road's parts: the capitals still standing against us,
    /// how far off they are, and our army against the strongest of them.
    fn probe_domination(g: &Game, pid: usize) -> Value {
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
}
