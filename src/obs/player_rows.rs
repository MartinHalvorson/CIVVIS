//! The row an observation gives each civilization.

use super::units_and_cities::CityMetrics;
use super::*;
use crate::game::{Player, ProductionRates};

/// The units a civilization fields, and those of them that fight.
#[derive(Clone, Copy, Default)]
struct UnitCount {
    all: usize,
    military: usize,
}

/// What one civilization's cities average. Each is `None` with no city to
/// average, or none whose inside the viewer may see.
#[derive(Default)]
struct CityAverages {
    loyalty_per_turn: Option<f64>,
    housing_surplus: Option<f64>,
    amenity_surplus: Option<f64>,
    /// The city at the tenth percentile, and its reading there.
    p10_happiness: Option<(u32, f64)>,
    /// What its cities make, and what they make whatever they build and put
    /// into the builds at hand.
    production: Option<(f64, ProductionRates)>,
}

/// The player rows of a spectator observation, built only for the seats a
/// debugger condition or search objective reads. Their shared counts and
/// each row live just for this one reading of the world.
pub(crate) struct SpectatorRows<'a> {
    standings: Standings<'a>,
    rows: Vec<Option<Value>>,
}

impl<'a> SpectatorRows<'a> {
    pub(crate) fn new(g: &'a Game, pid: usize) -> Self {
        Self {
            // No city list has been written. city_averages reads the same
            // three values directly for the requested civilization.
            standings: Standings::new(g, pid, true, CityMetrics::default()),
            rows: vec![None; g.players.len()],
        }
    }

    pub(crate) fn get(&mut self, seat: usize) -> Option<&Value> {
        let player = self.standings.g.players.get(seat)?;
        Some(self.rows[seat].get_or_insert_with(|| self.standings.row(player)))
    }
}

/// What each row is read against, worked out once for all of them.
pub(super) struct Standings<'a> {
    g: &'a Game,
    pid: usize,
    omniscient: bool,
    city_metrics: CityMetrics,
    /// Each civilization's cities, by its id. So are the lists below.
    cities: Vec<Vec<&'a City>>,
    units: Vec<UnitCount>,
    /// What each has made over the game so far, for the standings to set
    /// beside what it makes a turn.
    totals: Vec<[f64; 5]>,
    /// The Suzerain of each city-state.
    suzerains: Vec<Option<usize>>,
    /// How many living city-states each is Suzerain of.
    suzerain_counts: Vec<usize>,
    leading_score: i64,
    /// What the Domination meter fills against: every city on the map, a
    /// city-state's and a free city's included. A host's public count stands in
    /// for a rival whose cities a mirrored board cannot all see, and an empire
    /// the seat has not met is on no ledger, this one included.
    city_total: usize,
    /// The living civilizations and city-states this seat has not met. Each
    /// holds a city or more that `city_total` leaves out.
    unmet: usize,
    /// The religion count is global, even in a host's fogged view. Only
    /// pair it with the city total when that ledger covers the whole map.
    religious_city_total: Option<usize>,
}

impl<'a> Standings<'a> {
    pub(super) fn new(
        g: &'a Game,
        pid: usize,
        omniscient: bool,
        city_metrics: CityMetrics,
    ) -> Self {
        let mut cities: Vec<Vec<&City>> = vec![Vec::new(); g.players.len()];
        for city in g.cities.values() {
            if let Some(owned) = cities.get_mut(city.owner) {
                owned.push(city);
            }
        }
        let city_total = g
            .players
            .iter()
            .filter(|player| omniscient || g.has_met(pid, player.id))
            .map(|player| {
                g.observed_public_empire_stats
                    .get(&player.id)
                    .and_then(|stats| stats.city_count)
                    .unwrap_or(cities[player.id].len())
            })
            .sum();
        let unmet = g
            .players
            .iter()
            .filter(|player| player.alive && !omniscient && !g.has_met(pid, player.id))
            .count();
        let knows_everyone = omniscient
            || g.players
                .iter()
                .all(|player| !player.alive || g.has_met(pid, player.id));
        let mut suzerains = vec![None; g.players.len()];
        let mut suzerain_counts = vec![0; g.players.len()];
        for minor in g.players.iter().filter(|player| player.is_city_state()) {
            let suzerain = g.suzerain_of(minor.id);
            suzerains[minor.id] = suzerain;
            if let Some(count) = suzerain
                .filter(|_| minor.alive)
                .and_then(|patron| suzerain_counts.get_mut(patron))
            {
                *count += 1;
            }
        }
        Self {
            g,
            pid,
            omniscient,
            city_metrics,
            units: count_units(g),
            totals: yield_totals(g),
            suzerains,
            suzerain_counts,
            leading_score: g
                .players
                .iter()
                .filter(|player| player.is_major())
                .map(|player| g.team_score_rank_key(player.id).0)
                .max()
                .unwrap_or(0),
            city_total,
            unmet,
            religious_city_total: knows_everyone.then_some(city_total),
            cities,
        }
    }

    pub(super) fn rows(&self) -> Vec<Value> {
        self.g
            .players
            .iter()
            .map(|o| {
                if self.omniscient || self.g.has_met(self.pid, o.id) {
                    self.row(o)
                } else {
                    unmet_row(o)
                }
            })
            .collect()
    }

    fn row(&self, o: &Player) -> Value {
        let (g, pid) = (self.g, self.pid);
        let p = &g.players[pid];
        let owner_cities = &self.cities[o.id];
        let public_stats = g.observed_public_empire_stats.get(&o.id);
        // Civ VI's diplomacy ribbon keeps every major's broad empire
        // output visible.  These are aggregate public indicators rather
        // than hidden city details, and make spectator comparisons useful.
        let output = empire_output(g, o.id);
        let city_count = public_stats
            .and_then(|stats| stats.city_count)
            .unwrap_or(owner_cities.len());
        let total_population = public_stats
            .and_then(|stats| stats.population)
            .unwrap_or_else(|| owner_cities.iter().map(|city| city.pop).sum());
        // How many units this civilization fields, and how many of them
        // fight. A native world counts its own roster. A mirrored board
        // holds only the rival units the seat can see, so there the host's
        // count of the whole roster is the figure, and an export from
        // before the host sent one leaves the cell empty rather than
        // passing a fogged count off as an army.
        let (unit_count, military_unit_count) = match public_stats {
            Some(stats) => (stats.unit_count, stats.military_unit_count),
            None => {
                let count = self.units[o.id];
                (Some(count.all), Some(count.military))
            }
        };
        // Four per-city averages for the standings (operator 2026-11-26:
        // "to the right of city let's track avg loyalty. to the right of
        // pop, lets track avg housing surplus. . to the right of food,
        // lets track avg happiness", then "lets change food to avg food
        // surplus"). Food surplus is what the cities grow less the two
        // Food each citizen eats, Civ VI's Food Surplus before growth
        // modifiers, read off the same public figures FOOD always was, so
        // a mirrored rival has it too. Loyalty, spare housing and
        // amenities over need (happiness) are city details Civ VI shows
        // only to the city's owner: a seat reads its own, the spectator
        // reads everyone's, and a mirrored board, whose host does not send
        // them, leaves the cells empty rather than averaging a fogged one.
        let avg_food_surplus = (city_count > 0)
            .then(|| round1((output.food - 2.0 * f64::from(total_population)) / city_count as f64));
        let averages = self.city_averages(o.id);
        // CIVVIS: "split prod into base prod and effective prod" (operator
        // 2026-12-30). Both carry what the empire makes beside its cities.
        // What a city builds is not for a rival to read, so there both are
        // empty and the page falls back on the public figure.
        let production = averages.production.map(|(cities, rates)| {
            let beside = output.production - cities;
            (rates.base + beside, rates.effective + beside)
        });
        let mission_to_them = g.diplomatic_mission_to(pid, o.id);
        let mission_to_me = g.diplomatic_mission_to(o.id, pid);
        // A finished device is an empire-scale fact of the same kind as
        // military strength, and it goes on the public ledger for the same
        // reason: the standings ribbon compares empires somebody has met.
        // The two classes are reported apart because they are two different
        // weapons — one blast ring against two, and a maintenance bill to
        // match — and the browser adds them for the one figure it shows.
        let devices = |key: &str| o.counters.get(key).copied().unwrap_or(0).max(0);
        json!({
            "id": o.id, "civ": o.civ,
            "met": true,
            "leader": leader_name(g, o),
            "leader_type": g.observed_leader_types.get(&o.id),
            // A leader's agenda is public knowledge in Civ VI once you
            // have met them, and so is roughly how they feel about you.
            "agenda": g.agenda_of(o.id).map(|agenda| json!({
                "name": agenda.name,
                "description": agenda.description,
            })),
            "opinion_of_me": round1(g.agenda_opinion(o.id, pid)),
            "relationship_opinion_of_me": round1(g.relationship_opinion(o.id, pid)),
            "alive": o.alive,
            "is_minor": o.is_minor,
            "is_barbarian": o.is_barbarian,
            "is_free_city": o.is_free_city,
            "cs_type": if o.is_city_state() {
                Some(g.cs_type(&o.civ))
            } else {
                None
            },
            "suzerain": self.suzerains[o.id],
            "my_envoys": g.envoys_at(pid, o.id),
            "rival_envoys": rival_envoys(g, pid, o),
            "dvp": o.dvp,
            "domestic_tourists": g.domestic_tourists(o.id),
            "foreign_tourists": g.foreign_tourists(o.id),
            "science_projects": o.science_projects,
            // Lagrange Laser Stations this civilization has put up to
            // hurry its expedition. The project is repeatable, so it is a
            // count and no row of `science_projects`, and the viewer
            // launches one rocket for each it sees added. A Terrestrial
            // Laser Station is not counted: it is built where it stands
            // and nothing leaves the ground.
            "laser_stations": devices("project:lagrange_laser_station"),
            "exoplanet_distance": round1(g.science_victory_points(o.id)),
            "government": o.government,
            "anarchy_turns": o.anarchy_turns,
            "age": o.age,
            "score": g.score(o.id),
            "cities": city_count,
            "population": total_population,
            "avg_loyalty_per_turn": averages.loyalty_per_turn,
            "avg_housing_surplus": averages.housing_surplus,
            "avg_food_surplus": avg_food_surplus,
            "avg_amenity_surplus": averages.amenity_surplus,
            "p10_amenity_surplus": averages.p10_happiness.map(|(_, surplus)| surplus),
            "p10_amenity_city": averages.p10_happiness.map(|(city, _)| city),
            "suzerain_count": public_stats
                .and_then(|stats| stats.suzerain_count)
                .unwrap_or(self.suzerain_counts[o.id]),
            "wonder_count": public_stats
                .and_then(|stats| stats.wonder_count)
                .unwrap_or_else(|| owner_cities.iter()
                    .map(|city| city.wonders.len())
                    .sum::<usize>()),
            "victories": if o.is_major() {
                Some(victory_progress_json(
                    g,
                    o.id,
                    self.leading_score,
                    city_count,
                    self.city_total,
                    self.unmet,
                    self.religious_city_total,
                ))
            } else {
                None
            },
            "gold": round1(o.gold),
            "gold_per_turn": round1(o.gold_per_turn),
            "bankruptcy_amenity_penalty": o.bankruptcy_amenity_penalty,
            "faith": round1(o.faith),
            // The FPT asterisk marks every civilization that founded a
            // religion. It used to require a city that still follows the
            // faith, and in a mirrored game the seat cannot see a fogged
            // rival city's religion: G235353Z at t149 marked Portugal (our
            // own cities are Catholic) and missed Nubia's Islam and Hungary's
            // Confucianism. Founding is public history, so the host's founder
            // list (`apply_player_religion`) is the whole answer. The key
            // keeps its name for recorded replays.
            "founded_religion_exists": o.religion.is_some(),
            "yields": tenths(&output),
            "production_base": production.map(|(base, _)| round1(base)),
            "production_effective": production.map(|(_, effective)| round1(effective)),
            // The yields added up over the turns this world has played.
            // A mirrored board's rivals are read from the host, which
            // keeps no such record, so they have none.
            "totals": (public_stats.is_none() && o.is_major())
                .then(|| totals_json(&self.totals[o.id])),
            "tourism_per_turn": round1(public_stats
                .and_then(|stats| stats.tourism_per_turn)
                .unwrap_or_else(|| g.tourism_per_turn(o.id))),
            "military": g.military_power(o.id).round() as i64,
            "unit_count": unit_count,
            "military_unit_count": military_unit_count,
            "nuclear_devices": public_stats
                .and_then(|stats| stats.nuclear_devices)
                .unwrap_or_else(|| devices("project_effect:nuclear_devices")),
            "thermonuclear_devices": public_stats
                .and_then(|stats| stats.thermonuclear_devices)
                .unwrap_or_else(|| devices("project_effect:thermonuclear_devices")),
            // ⚠ WHAT THE HOST SAID, kept apart from what CIVVIS MODELS.
            // `military` above is `military_power`, which is deliberately
            // `max(observed, our own strength sum)` — so for our OWN seat,
            // where we can see every unit, our sum can win the max and the
            // figure legitimately exceeds the host's. For a RIVAL the sum is
            // fog-limited, so the host's number wins.
            //
            // That makes `military` the wrong thing for `civ6_mirror_check`
            // to compare: it reported `seat 0 military Civ6=520 CIVVIS=545`
            // as a DISAGREEMENT when the mapping was perfect and only the
            // model differed. A check that cries wolf gets ignored.
            //
            // This is the mapped value alone, so the checker can verify the
            // BRIDGE (did the export land?) rather than the MODEL.
            "observed_military": g
                .observed_military_power
                .get(&o.id)
                .copied()
                .map(|value| value.round() as i64),
            // The domination lane's own number on the shipped overview:
            // the army without the treasury, where `military` folds Gold in.
            "military_no_treasury": public_stats
                .and_then(|stats| stats.military_no_treasury)
                .map(|value| value.round() as i64),
            "team": o.team,
            "teammate": g.same_team(pid, o.id),
            "at_war_with_me": g.is_at_war(pid, o.id),
            "grievances_against_me": o.grievances.get(&pid).copied().unwrap_or(0.0),
            "my_grievances": p.grievances.get(&o.id).copied().unwrap_or(0.0),
            "friend": g.are_friends(pid, o.id),
            "allied": g.are_allied(pid, o.id),
            "alliance": g.alliance_with(pid, o.id),
            "relationship": g.relationship_state(pid, o.id),
            "their_relationship": g.relationship_state(o.id, pid),
            // Keep the old delegation-named fields for API consumers,
            // but publish neutral names too: an Embassy replaces a
            // Delegation and is not a second kind of delegation.
            "mission_to_them": mission_to_them,
            "mission_to_me": mission_to_me,
            "delegation_to_them": mission_to_them,
            "delegation_to_me": mission_to_me,
            "diplomatic_visibility": round1(g.diplomatic_visibility(pid, o.id)),
            "open_borders_to_me": g.has_open_borders(pid, o.id),
            "my_open_borders_to_them": g.has_open_borders(o.id, pid),
        })
    }

    /// See the four averages in [`Self::row`].
    fn city_averages(&self, owner: usize) -> CityAverages {
        let g = self.g;
        let cities = &self.cities[owner];
        let inside_visible = (self.omniscient || owner == self.pid)
            && !g.observed_public_empire_stats.contains_key(&owner);
        if !inside_visible || cities.is_empty() {
            return CityAverages::default();
        }
        let mut loyalty_sum = 0.0_f64;
        let mut housing_sum = 0.0_f64;
        let mut amenity_sum = 0_i64;
        let mut happiness: Vec<(u32, i64)> = Vec::with_capacity(cities.len());
        let mut made = 0.0_f64;
        let mut production = ProductionRates::default();
        for city in cities {
            let metrics = self.city_metrics.get(&city.id).copied().unwrap_or_else(|| {
                let made = g.city_yields(city.id).production;
                CityObsMetrics {
                    housing_headroom: g.city_housing_headroom(city),
                    loyalty_per_turn: g.city_loyalty_per_turn(city),
                    amenity_surplus: g.city_amenity_surplus(city),
                    made,
                    production: g.city_production_rates(city, made),
                }
            });
            made += metrics.made;
            production.add(metrics.production);
            loyalty_sum += metrics.loyalty_per_turn;
            housing_sum += metrics.housing_headroom;
            amenity_sum += metrics.amenity_surplus;
            happiness.push((city.id, metrics.amenity_surplus));
        }
        let count = cities.len() as f64;
        CityAverages {
            loyalty_per_turn: Some(round1(loyalty_sum / count)),
            housing_surplus: Some(round1(housing_sum / count)),
            amenity_surplus: Some(round1(amenity_sum as f64 / count)),
            p10_happiness: tenth_percentile(happiness),
            production: Some((made, production)),
        }
    }
}

/// An empire nobody has met is not on anybody's ledger. Civ VI
/// keeps an unmet civilization off the diplomacy ribbon, the
/// victory tracker and the score list alike, so the whole
/// dashboard below is withheld until contact rather than merely
/// hidden by the client — an agent reading this protocol is owed
/// the same fog a browser is. What survives is the seat's
/// identity: its id and civ decide the jersey its cities fly, and
/// whether it is still standing is already told by `wars`, which
/// is deliberately reported whole. An omniscient spectator sees
/// everyone, as it always has.
fn unmet_row(o: &Player) -> Value {
    json!({
        "id": o.id,
        "civ": o.civ,
        "met": false,
        "alive": o.alive,
        "is_minor": o.is_minor,
        "is_barbarian": o.is_barbarian,
        "is_free_city": o.is_free_city,
        "team": o.team,
        "teammate": false,
    })
}

/// The most Envoys any other civilization has at the city-state `minor`: what
/// its Suzerain has, or how close the next one is when that is `pid`.
fn rival_envoys(g: &Game, pid: usize, minor: &Player) -> Option<i64> {
    minor.is_city_state().then(|| {
        g.players
            .iter()
            .filter(|other| other.is_major() && other.alive && other.id != pid)
            .map(|other| g.envoys_at(other.id, minor.id))
            .max()
            .unwrap_or(0)
    })
}

fn count_units(g: &Game) -> Vec<UnitCount> {
    let mut counts = vec![UnitCount::default(); g.players.len()];
    for unit in g.units.values() {
        if let Some(count) = counts.get_mut(unit.owner) {
            count.all += 1;
            let spec = g.rules.units.get_interned(unit.kind);
            count.military += usize::from(spec.is_some_and(|spec| spec.class == "military"));
        }
    }
    counts
}

/// The leader's name: of the one known to play this seat, else of the one the
/// rules give the civilization. A leader of no table here is spelled out from the
/// host's type.
fn leader_name(g: &Game, o: &Player) -> Option<String> {
    let Some(observed) = g.observed_leader_types.get(&o.id) else {
        return g.rules.civs.get(&o.civ).map(|civ| civ.leader.clone());
    };
    if let Some(leader) = crate::leaders::of_type(observed) {
        return Some(leader.name.to_string());
    }
    let name = observed
        .trim_start_matches("LEADER_")
        .replace('_', " ")
        .to_lowercase();
    let capitalized = |word: &str| {
        let mut chars = word.chars();
        let first = chars.next().into_iter().flat_map(char::to_uppercase);
        first.chain(chars.clone()).collect::<String>()
    };
    let words: Vec<String> = name.split_whitespace().map(capitalized).collect();
    Some(words.join(" "))
}
