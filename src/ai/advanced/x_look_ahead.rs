//! EXPERIMENT (never merged): an idle city's next build is chosen by playing
//! each choice forward on a copy of the seat's own view, the rivals standing
//! still, and reading what the position is then worth.

use super::*;
use crate::game::PlanningRole;
use std::sync::OnceLock;

struct Worth {
    turns: Vec<(u32, Vec<f64>)>,
}

/// The fits of `~/civvis-runs/s5/valfit.py`: `win`, the log-odds of winning,
/// and `later`, the log of Science and Production at turn 125.
const FITS: &str = include_str!("x_look_worth.json");

fn number(name: &str, otherwise: f64) -> f64 {
    std::env::var(name)
        .ok()
        .and_then(|text| text.parse().ok())
        .unwrap_or(otherwise)
}

fn worth(later: bool) -> &'static Worth {
    static WORTH: [OnceLock<Worth>; 2] = [OnceLock::new(), OnceLock::new()];
    WORTH[usize::from(later)].get_or_init(|| {
        let read: serde_json::Value = serde_json::from_str(FITS).unwrap();
        let kind = if later { "later" } else { "win" };
        let mut turns: Vec<(u32, Vec<f64>)> = read["turns"]
            .as_object()
            .unwrap()
            .iter()
            .map(|(turn, fits)| {
                let row = fits[kind].as_array().unwrap();
                (
                    turn.parse().unwrap(),
                    row.iter().map(|x| x.as_f64().unwrap()).collect(),
                )
            })
            .collect();
        turns.sort_by_key(|row| row.0);
        Worth { turns }
    })
}

/// The readings of the fit: Production, Science, Culture, Gold, Food, people,
/// cities, districts, technologies, civics, Faith.
fn readings(g: &Game, pid: usize) -> [f64; 11] {
    let cities = g.player_city_ids(pid);
    let mut yields = g.player_yield_extras(pid);
    let (mut people, mut districts) = (0.0, 0usize);
    for cid in &cities {
        yields.add(g.city_yields(*cid));
        people += f64::from(g.cities[cid].pop);
        districts += g.cities[cid].districts.len();
    }
    let player = &g.players[pid];
    [
        yields.production,
        yields.science,
        yields.culture,
        yields.gold,
        yields.food,
        people,
        cities.len() as f64,
        districts as f64,
        player.techs.len() as f64,
        player.civics.len() as f64,
        yields.faith,
    ]
}

/// What the seat's position is worth, by the fit of the nearest two turns.
fn position_worth(g: &Game, pid: usize, later: bool) -> f64 {
    if g.player_city_ids(pid).is_empty() {
        return -20.0;
    }
    let read = readings(g, pid);
    let of = |fit: &[f64]| {
        fit[0]
            + read
                .iter()
                .zip(&fit[1..])
                .map(|(x, w)| w * x.max(0.0).ln_1p())
                .sum::<f64>()
    };
    let turns = &worth(later).turns;
    let at = turns.partition_point(|row| row.0 <= g.turn);
    if at == 0 {
        return of(&turns[0].1);
    }
    if at == turns.len() {
        return of(&turns[at - 1].1);
    }
    let (low, high) = (&turns[at - 1], &turns[at]);
    let share = f64::from(g.turn - low.0) / f64::from(high.0 - low.0);
    of(&low.1) * (1.0 - share) + of(&high.1) * share
}

/// Up to `force` turns' worth of Food and Production more or less in every city,
/// and of Science and Gold in the empire.
fn shake(g: &mut Game, pid: usize, dice: &mut crate::rng::Rng, force: f64) {
    if force <= 0.0 {
        return;
    }
    let mut science = 0.0;
    for cid in g.player_city_ids(pid) {
        let made = g.city_yields(cid);
        science += made.science;
        if let Some(city) = g.cities.get_mut(&cid) {
            let food = force * (made.food - 2.0 * f64::from(city.pop)).max(1.0);
            city.food = (city.food + dice.uniform(-food, food)).max(0.0);
            let work = force * made.production.max(1.0);
            city.production = (city.production + dice.uniform(-work, work)).max(0.0);
        }
    }
    let player = &mut g.players[pid];
    player.gold = (player.gold + dice.uniform(-20.0, 20.0) * force).max(0.0);
    player.research_progress =
        (player.research_progress + dice.uniform(-science, science) * force).max(0.0);
}

fn quiet(g: &Game, item: &Item, settlers: bool) -> bool {
    match item {
        Item::Unit { unit } => {
            *unit == "builder" || *unit == "trader" || settlers && *unit == "settler"
        }
        Item::Building { building } => !building.as_str().contains("wall"),
        Item::District { district, .. } => g.district_family(*district).as_str() != "encampment",
        _ => false,
    }
}

impl AdvancedAi {
    pub(super) fn x_looks_ahead(&self) -> bool {
        !self.x_rolling
            && ["look", "look_long", "look_later"]
                .iter()
                .any(|name| self.base.x_set(name))
    }

    /// Keep each pinned build at the head of its city's queue until it stands.
    pub(super) fn x_hold_the_pins(&mut self, g: &mut Game, pid: usize, idle: &[u32]) {
        let turn = g.turn;
        let plaza_first = self.base.x_set("plaza_capital");
        self.x_pins.retain(|cid, (since, item)| {
            // The seat wants Walls or a soldier there: its defence goes first.
            let defends = g
                .cities
                .get(cid)
                .is_some_and(|city| match city.queue.first() {
                    Some(Item::Unit { unit }) => {
                        !matches!(unit.as_str(), "builder" | "trader" | "settler" | "scout")
                    }
                    Some(Item::Building { building }) => building.as_str().contains("wall"),
                    // `x_plaza_soon` took the capital's queue.
                    Some(Item::District { district, .. }) => {
                        plaza_first && g.district_family(*district).as_str() == "government_plaza"
                    }
                    _ => false,
                });
            !defends
                && (*since == turn || !idle.contains(cid))
                && turn <= *since + 25
                && g.cities.get(cid).is_some_and(|city| city.owner == pid)
                && g.can_produce(pid, *cid, item)
        });
        for (&cid, (_, item)) in &self.x_pins {
            if g.cities[&cid].queue.first() != Some(item) {
                let item = item.clone();
                let _ = g.apply(pid, &Action::Produce { city: cid, item });
            }
        }
    }

    pub(super) fn x_choose_by_looking(
        &mut self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
        idle: &[u32],
    ) {
        let settlers = true;
        if g.turn < 2
            || f64::from(g.turn)
                > if self.base.x_set("look_long") {
                    80.0
                } else {
                    number("X_LAST", 50.0)
                }
            || !self
                .active_victory_target(g)
                .is_none_or(|target| target != VictoryTarget::Religion)
        {
            return;
        }
        for &cid in idle {
            if self.x_pins.contains_key(&cid)
                || self.x_looked.get(&cid) == Some(&g.turn)
                || plan.threatened_city == Some(cid)
                || g.cities.get(&cid).is_none_or(|city| city.owner != pid)
            {
                continue;
            }
            let Some(ours) = g.cities[&cid].queue.first().cloned() else {
                continue;
            };
            if !quiet(g, &ours, settlers) {
                continue;
            }
            self.x_looked.insert(cid, g.turn);
            let counts = self.counts_without_city_queue(g, pid, cid);
            let items = g.producible_items(pid, cid);
            let scores = self.production_values(g, pid, cid, &items, plan, counts);
            let mut ranked: Vec<(Item, f64)> = items.into_iter().zip(scores).collect();
            ranked.sort_by_shared(|a, b| b.1.total_cmp(&a.1));
            let mut picked = vec![ours.clone()];
            let (mut buildings, mut districts) = (0, Vec::new());
            for (item, _) in ranked {
                if item == ours || !quiet(g, &item, settlers) || picked.len() >= 9 {
                    continue;
                }
                match &item {
                    Item::Building { .. } => {
                        if buildings == 3 {
                            continue;
                        }
                        buildings += 1;
                    }
                    Item::District { district, .. } => {
                        let family = g.district_family(*district);
                        if districts.contains(&family) || districts.len() == 3 {
                            continue;
                        }
                        districts.push(family);
                    }
                    _ => {}
                }
                picked.push(item);
            }
            let clock = std::time::Instant::now();
            let far = number("X_H", 30.0) as u32;
            let repeats = number("X_REP", 8.0) as u32;
            // Our rule's own choice is not held: it may change its mind there too. An
            // option clearly behind after two tries is tried no more.
            let mut tries: Vec<Vec<f64>> = Vec::new();
            let mut running = vec![true; picked.len()];
            let mean_of = |tries: &[Vec<f64>], at: usize| {
                tries.iter().map(|row| row[at]).sum::<f64>() / tries.len() as f64
            };
            for again in 0..repeats {
                let row = (0..picked.len())
                    .map(|at| {
                        if !running[at] {
                            return f64::NEG_INFINITY;
                        }
                        let held = (at > 0).then(|| &picked[at]);
                        self.x_roll(g, pid, cid, held, far, again)
                    })
                    .collect();
                tries.push(row);
                if again >= 1 {
                    let best = (0..picked.len())
                        .map(|at| mean_of(&tries, at))
                        .fold(f64::NEG_INFINITY, f64::max);
                    for at in 1..picked.len() {
                        running[at] = running[at] && mean_of(&tries, at) > best - 0.25;
                    }
                    if running[1..].iter().all(|on| !on) {
                        break;
                    }
                }
            }
            let worths: Vec<f64> = (0..picked.len()).map(|at| mean_of(&tries, at)).collect();
            if std::env::var_os("X_HALF").is_some() && std::env::var_os("X_LOG").is_some() {
                // Choose on the first half of the tries, score on the second.
                let half = tries.len() / 2;
                let mean = |rows: &[Vec<f64>], at: usize| {
                    rows.iter().map(|row| row[at]).sum::<f64>() / rows.len() as f64
                };
                let pick = (0..picked.len())
                    .max_by(|&a, &b| {
                        mean(&tries[..half], a)
                            .total_cmp(&mean(&tries[..half], b))
                            .then(b.cmp(&a))
                    })
                    .unwrap_or(0);
                eprintln!(
                    "XHALF {pid} {} {cid} {pick} {:.3} {:.3}",
                    g.turn,
                    mean(&tries[..half], pick) - mean(&tries[..half], 0),
                    mean(&tries[half..], pick) - mean(&tries[half..], 0)
                );
            }
            let best = (0..worths.len())
                .max_by(|&a, &b| worths[a].total_cmp(&worths[b]).then(b.cmp(&a)))
                .unwrap_or(0);
            let gain = worths[best] - worths[0];
            if std::env::var_os("X_LOG").is_some() {
                let named: Vec<String> = picked
                    .iter()
                    .zip(&worths)
                    .map(|(item, worth)| {
                        let name = match item {
                            Item::Unit { unit } => unit.to_string(),
                            Item::Building { building } => building.to_string(),
                            Item::District { district, .. } => district.to_string(),
                            _ => "other".to_string(),
                        };
                        format!("{name}:{:.3}", worth - worths[0])
                    })
                    .collect();
                let city = &g.cities[&cid];
                eprintln!(
                    "XLOOK {pid} {} {cid} {gain:.3} {} ms cities {} pop {} capital {} walkers {} | {}",
                    g.turn,
                    clock.elapsed().as_millis(),
                    g.player_city_ids(pid).len(),
                    city.pop,
                    city.is_capital,
                    Self::early_settler_census(g, pid).0,
                    named.join(" ")
                );
            }
            if best > 0
                && gain
                    > number(
                        "X_MARGIN",
                        if self.base.x_set("look_later") {
                            0.03
                        } else {
                            0.1
                        },
                    )
            {
                self.x_pins.insert(cid, (g.turn, picked[best].clone()));
            }
        }
    }

    /// `X_DRY=1`: what trial play from here comes to, beside the real game.
    pub(in crate::ai) fn x_compare_with_the_real_game(&self, g: &Game, view: &Game, pid: usize) {
        if self.x_rolling || std::env::var_os("X_DRY").is_none() || g.turn % 10 != 0 {
            return;
        }
        let Some(key) = self.base.x_key else { return };
        if g.turn > 80 {
            return;
        }
        eprintln!("XREAL {key} {} {:.1?}", g.turn, readings(g, pid));
        if g.turn < 10 || g.turn > 40 {
            return;
        }
        for (name, start) in [("view", view), ("board", g)] {
            let mut world = start.clone();
            world.set_planning_role(PlanningRole::Off);
            world.keep_own_yields(false);
            world.keep_rival_yields(false);
            let mut ai = self.clone();
            ai.x_rolling = true;
            ai.observed_player = false;
            ai.base.journal = Default::default();
            let mut last = g.turn;
            for _ in 0..4000 {
                if world.winner.is_some() || world.turn > g.turn + 40 {
                    break;
                }
                let seat = world.current;
                if seat == pid {
                    if world.turn != last && world.turn % 10 == 0 {
                        last = world.turn;
                        eprintln!(
                            "XROLL{name} {key} {} {} {:.1?}",
                            g.turn,
                            world.turn,
                            readings(&world, pid)
                        );
                    }
                    ai.plan_observed_turn(&mut world, pid);
                }
                if world.current == seat && world.apply(seat, &Action::EndTurn).is_err() {
                    break;
                }
            }
        }
    }

    fn x_roll(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        held: Option<&Item>,
        far: u32,
        again: u32,
    ) -> f64 {
        let mut world = g.clone();
        world.set_planning_role(PlanningRole::Off);
        world.keep_own_yields(false);
        world.keep_rival_yields(false);
        // No dice fall while the rivals stand still, so every try is shaken by its own
        // small losses and gains: the same ones for each option of a decision.
        let seed = u64::from(g.turn) << 32 ^ u64::from(cid) << 12 ^ u64::from(again);
        let mut dice = crate::rng::Rng::new(seed);
        let force = number("X_SHAKE", 1.0);
        shake(&mut world, pid, &mut dice, force);
        let mut ai = self.clone();
        ai.x_rolling = true;
        ai.observed_player = false;
        if let Some(item) = held {
            ai.x_pins.insert(cid, (g.turn, item.clone()));
        }
        ai.base.journal = Default::default();
        ai.x_hold_the_pins(&mut world, pid, &[]);
        let _ = world.apply(pid, &Action::EndTurn);
        let until = g.turn + far;
        let mut steps = 0;
        // The worth is the mean of the last `X_AVG` looks, five turns apart.
        let looks = number("X_AVG", 3.0) as u32;
        let (mut sum, mut seen, mut last) = (0.0, 0u32, 0);
        while world.winner.is_none() && world.turn < until && steps < 4000 {
            steps += 1;
            let seat = world.current;
            if seat == pid && world.turn != last {
                last = world.turn;
                let left = until - world.turn;
                if left % 3 == 0 {
                    shake(&mut world, pid, &mut dice, force);
                }
                if left > 0 && left % 5 == 0 && left / 5 < looks {
                    sum += position_worth(&world, pid, self.base.x_set("look_later"));
                    seen += 1;
                }
            }
            if seat == pid {
                ai.plan_observed_turn(&mut world, pid);
            }
            if world.current == seat && world.apply(seat, &Action::EndTurn).is_err() {
                break;
            }
        }
        (sum + position_worth(&world, pid, self.base.x_set("look_later"))) / f64::from(seen + 1)
    }
}
