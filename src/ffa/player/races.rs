//! Keep the slope of the *gap* on the public culture scoreboard. A rise in
//! foreign tourists alone is meaningless if the domestic bar rises faster.
use super::{Action, Game, Order};
use civvis::game::{ActionFamilies, Item, VictoryRaces};
use std::collections::{BTreeMap, VecDeque};

#[derive(Default)]
pub(super) struct Trends(BTreeMap<usize, VecDeque<(u32, i64)>>);

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Finish {
    pub tourism: bool,
    pub visitor_turns: Option<u32>,
    pub flight_turns: Option<u32>,
    pub domestic_bar: i64,
    pub space: bool,
    pub converts: bool,
    pub soon: bool,
    pub closing: bool,
}

fn culture_eta(turn: u32, gap: i64, history: &mut VecDeque<(u32, i64)>) -> Option<u32> {
    while history
        .front()
        .is_some_and(|(t, _)| turn.saturating_sub(*t) > 10)
    {
        history.pop_front();
    }
    if history.back().is_some_and(|(t, _)| *t == turn) {
        history.pop_back();
    }
    history.push_back((turn, gap));
    let (then, prior) = *history.front()?;
    let elapsed = turn.saturating_sub(then);
    if elapsed < 4 || gap < 0 || prior <= gap {
        return None;
    }
    Some(((gap as f64 * elapsed as f64) / (prior - gap) as f64).ceil() as u32)
}

impl Trends {
    pub fn read(&mut self, v: &Game, pid: usize) -> BTreeMap<usize, Finish> {
        let mut table = BTreeMap::new();
        for p in v
            .players
            .iter()
            .filter(|p| p.is_major() && p.alive && (p.id == pid || v.has_met(pid, p.id)))
        {
            let r = v.victory_races(p.id, 0);
            let estimate = culture_eta(
                v.turn,
                r.culture_target - r.foreign_tourists,
                self.0.entry(p.id).or_default(),
            );
            table.insert(p.id, forecast(v, &r, estimate));
        }
        table
    }
}

fn forecast(v: &Game, r: &VictoryRaces, estimate: Option<u32>) -> Finish {
    let enabled = v.effective_victory_conditions();
    let tourism = enabled.culture
        && r.foreign_tourists >= 3
        && (r.culture >= 75. || r.culture >= 35. && estimate.is_some_and(|t| t <= 22));
    let space = enabled.science && r.science >= 65.;
    let converts =
        enabled.religious && r.religious_target >= 3 && r.converted_civs + 1 >= r.religious_target;
    let closing = tourism
        || space
        || converts
        || enabled.diplomatic && r.diplomatic >= 85.
        || enabled.domination && r.domination >= 80.;
    let soon = tourism && (r.culture >= 90. || estimate.is_some_and(|t| t <= 9))
        || space
            && r.exoplanet_speed > 0.
            && r.exoplanet_distance + 10. * r.exoplanet_speed >= r.exoplanet_distance_target
        || converts
        || enabled.diplomatic && r.diplomatic >= 95.;
    Finish {
        tourism,
        visitor_turns: estimate.filter(|_| enabled.culture && r.foreign_tourists >= 3),
        flight_turns: (enabled.science && r.exoplanet_speed > 0.).then(|| {
            ((r.exoplanet_distance_target - r.exoplanet_distance) / r.exoplanet_speed).ceil() as u32
        }),
        domestic_bar: r.culture_target.saturating_sub(1),
        space,
        converts,
        soon,
        closing,
    }
}

/// Moonshot can leave for Culture at 30% of the Online clock. Ten
/// players make an outright lead unlikely. Keep the Science target
/// and the industrial plan when we have no comparable cultural base.
/// Decide once. The ordinary responses to other players' wins stay on.
pub(super) fn stay_with_industry(v: &Game, pid: usize, table: &BTreeMap<usize, Finish>) -> bool {
    if v.turn != 75
        || !v.effective_victory_conditions().science
        || v.at_war_with_a_major(pid)
        || table.values().any(|f| f.soon)
        || table.get(&pid).is_none_or(|f| f.closing)
    {
        return false;
    }
    let us = v.empire_reading(pid);
    us.culture < 1.2 * us.science
        && v.player_city_ids(pid)
            .iter()
            .filter(|id| v.city_has_district_family(&v.cities[id], civvis::name!("theater_square")))
            .take(2)
            .count()
            < 2
}

fn protect_culture(v: &Game, pid: usize, table: &BTreeMap<usize, Finish>) -> Option<Order> {
    let p = &v.players[pid];
    if p.gold < 130. || p.gold_per_turn < 0. {
        return None;
    }
    // A visitor must beat the single largest domestic pool. Even a free
    // monument cannot raise the bar while another defender is far ahead.
    // Give ourselves ten turns at today's rate, ignoring losses abroad
    // and further growth of the leader. The model grants one per 100.
    let reach = v.domestic_tourists(pid)
        + (v.empire_reading(pid).culture.max(0.) * 10. / 100.).ceil() as i64;
    if !table
        .iter()
        .any(|(&i, f)| i != pid && f.tourism && f.domestic_bar <= reach)
    {
        return None;
    }
    let mut best = 0.;
    let mut choice = None;
    for id in v.player_city_ids(pid) {
        let c = &v.cities[&id];
        if c.loyalty < 70. || c.hp < 165 {
            continue;
        }
        for key in ["broadcast_center", "art_museum", "amphitheater", "monument"] {
            let Some((&building, spec)) = v.rules.buildings.get_key_value(key) else {
                continue;
            };
            let Some(cost) = v.building_purchase_cost(pid, id, key, "gold") else {
                continue;
            };
            if cost > p.gold - 65. || cost <= 0. {
                continue;
            }
            let score = spec.yields.culture / cost;
            if score > best {
                best = score;
                choice = Some(Order::new(
                    Action::BuyBuilding {
                        city: id,
                        building,
                        currency: "gold".to_owned(),
                    },
                    "defend_tourism",
                ));
            }
        }
    }
    choice
}

fn launch(v: &Game, pid: usize) -> Option<Order> {
    let cities = v.player_city_ids(pid);
    // Give only the serial launches an early order. Let the regular
    // planner coordinate laser stations across ports, available Power,
    // aluminum, existing investment and urgent repairs.
    for &key in v.rules.space_race() {
        let item = Item::Project {
            project: civvis::name::Name::new(key),
        };
        if !v.rules.projects.contains_key(key)
            || cities.iter().any(|id| v.cities[id].queue.contains(&item))
        {
            continue;
        }
        let rate = |city| v.city_yields(city).production * v.item_prod_mult(pid, city, Some(&item));
        let fastest = cities
            .iter()
            .filter(|&&city| {
                let c = &v.cities[&city];
                c.queue.is_empty() && c.hp >= 180 && v.can_produce(pid, city, &item)
            })
            .max_by(|&&a, &&b| rate(a).total_cmp(&rate(b)));
        if let Some(&city) = fastest {
            return Some(Order::new(Action::Produce { city, item }, "finish_space"));
        }
    }
    None
}

// Count the travel window before leaving an assignment. Once the last
// flight is in space, disrupting a port cannot reverse distance already
// travelled. The Online host usually needs four turns to complete the
// operation. An incumbent is worth more than a duplicate assignment.
fn priority(r: &VictoryRaces, posted: bool) -> Option<i64> {
    if r.science_projects < 1 || r.science < 25. {
        return None;
    }
    let lead = if r.exoplanet_speed > 0. {
        let remaining = (r.exoplanet_distance_target - r.exoplanet_distance).max(0.);
        let turns = (remaining / r.exoplanet_speed).ceil();
        if turns <= if posted { 4. } else { 7. } {
            return None;
        }
        (100. - turns).clamp(0., 99.) as i64
    } else {
        0
    };
    Some(r.science_projects as i64 * 100 + lead)
}

fn preposition(v: &Game, pid: usize, table: &BTreeMap<usize, Finish>) -> Option<Order> {
    if v.spy_agents(pid) == 0 || !v.effective_victory_conditions().science {
        return None;
    }
    let runners = table
        .keys()
        .filter(|&&i| i != pid && v.has_met(pid, i))
        .filter_map(|&i| {
            let r = v.victory_races(i, 0);
            priority(&r, true).map(|_| (i, r))
        })
        .collect::<BTreeMap<_, _>>();
    if runners.is_empty() {
        return None;
    }
    let mut best = None;
    let mut high = 0;
    for action in v.legal_actions_within(pid, ActionFamilies::CORE) {
        let (city, posted) = match &action {
            Action::SpyMission {
                target, mission, ..
            } if mission == "disrupt_rocketry" => {
                let Some(id) = v.map.get(*target).and_then(|t| t.owner_city) else {
                    continue;
                };
                (id, true)
            }
            Action::AssignSpy { city, spy } => {
                // A Spy posted to a known launch city can attempt a more
                // useful mission later. Do not shuttle it between targets.
                let on_duty = v
                    .spies
                    .get(spy)
                    .and_then(|a| a.city)
                    .and_then(|id| v.cities.get(&id))
                    .is_some_and(|city| {
                        v.city_has_district_family(city, civvis::name!("spaceport"))
                    });
                if on_duty
                    || v.spies
                        .values()
                        .any(|s| s.owner == pid && s.city == Some(*city))
                {
                    continue;
                }
                (*city, false)
            }
            _ => continue,
        };
        let Some(home) = v.cities.get(&city) else {
            continue;
        };
        let Some(race) = runners.get(&home.owner) else {
            continue;
        };
        if !v.city_has_district_family(home, civvis::name!("spaceport")) {
            continue;
        }
        let Some(score) = priority(race, posted) else {
            continue;
        };
        let value = if posted { score + 1000 } else { score };
        if value > high {
            high = value;
            best = Some(Order::new(
                action,
                if posted {
                    "disrupt_launch"
                } else {
                    "cover_launch_site"
                },
            ));
        }
    }
    best
}

pub(super) fn respond(v: &Game, pid: usize, table: &BTreeMap<usize, Finish>) -> Option<Order> {
    let own = table.get(&pid)?;
    let rival = |test: fn(&Finish) -> bool| table.iter().any(|(&i, f)| i != pid && test(f));
    if own.space && own.soon {
        if let Some(move_now) = launch(v, pid) {
            return Some(move_now);
        }
    }
    if let Some(counter) = preposition(v, pid, table) {
        return Some(counter);
    }
    if own.tourism && !v.at_war_with_a_major(pid) {
        // Use only the player's Faith purse and a quoted civilian purchase.
        if !v
            .player_unit_ids(pid)
            .iter()
            .any(|uid| v.units[uid].kind == "rock_band")
        {
            for city in v.player_city_ids(pid) {
                if v.unit_purchase_cost(pid, city, "rock_band", "faith")
                    .is_some_and(|q| q <= v.players[pid].faith)
                {
                    return Some(Order::new(
                        Action::Buy {
                            city,
                            unit: civvis::name!("rock_band"),
                            formation: 0,
                            currency: "faith".into(),
                        },
                        "concerts",
                    ));
                }
            }
        }
    }
    if rival(|f| f.tourism) && !v.at_war_with_a_major(pid) {
        if let Some(defense) = protect_culture(v, pid, table) {
            return Some(defense);
        }
    }
    if own.space
        || v.players[pid]
            .science_projects
            .contains("launch_earth_satellite")
    {
        return launch(v, pid);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tourist_tally_must_close_the_gap_across_several_distinct_turns() {
        let mut history = VecDeque::new();
        assert_eq!(culture_eta(80, 30, &mut history), None);
        assert_eq!(culture_eta(83, 21, &mut history), None);
        assert_eq!(culture_eta(84, 20, &mut history), Some(8));
        assert_eq!(culture_eta(84, 32, &mut history), None);
        assert_eq!(culture_eta(103, 12, &mut history), None);
    }
}

#[cfg(test)]
mod scoring {
    use super::*;
    #[test]
    fn dispatch_before_the_last_rocket_and_account_for_travel() {
        let g = Game::new_full(3, 42, 28, 713035, 250, 0, false);
        let mut race = g.victory_races(0, 0);
        assert!(priority(&race, true).is_none());
        race.science = 25.;
        race.science_projects = 1;
        let first = priority(&race, false).unwrap();
        race.science = 75.;
        race.science_projects = 4;
        race.exoplanet_speed = 2.;
        race.exoplanet_distance_target = 25.;
        race.exoplanet_distance = 10.;
        assert!(priority(&race, false).unwrap() > first);
        race.exoplanet_distance = 13.;
        assert!(priority(&race, false).is_none());
        assert!(priority(&race, true).is_some());
        race.exoplanet_distance = 17.;
        assert!(priority(&race, true).is_none());
    }

    #[test]
    fn watch_science_religion_and_culture_even_when_we_are_ahead() {
        let g = Game::new_full(3, 42, 28, 713035, 250, 0, false);
        let mut race = g.victory_races(0, 0);
        race.religious_target = 10;
        race.converted_civs = 8;
        race.foreign_tourists = 80;
        race.culture = 60.;
        assert!(!forecast(&g, &race, None).closing);
        assert!(forecast(&g, &race, Some(14)).tourism);
        assert!(!forecast(&g, &race, Some(14)).soon);
        assert!(forecast(&g, &race, Some(9)).soon);
        race.converted_civs = 9;
        assert!(forecast(&g, &race, None).converts);
        race.converted_civs = 0;
        race.exoplanet_distance_target = 50.;
        race.science = 86.;
        race.exoplanet_distance = 29.;
        race.exoplanet_speed = 2.;
        assert!(forecast(&g, &race, None).space);
        assert!(!forecast(&g, &race, None).soon);
        race.exoplanet_distance += 1.;
        assert!(forecast(&g, &race, None).soon);
    }
}
