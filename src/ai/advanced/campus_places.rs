//! Citizens fill the free Campus places of a seat that does not play for Religion.
//!
//! A specialist in a Campus makes 3 Science under the league's rules and 4 beside
//! a Research Lab. Nobody asked for one: Civilization VI's city governor sends its
//! citizens to the land first, and so does the simulator's.
//! - In eleven filmed Series 5 games our cities filled 31% of their Campus places
//!   from turn 80 on, and 18% in a city of five to nine citizens, while seven in
//!   ten of these cities made five Food a turn or more than they ate.
//! - Seats that won by Science there were short of Science, not of Production:
//!   a fifth of their Production went into district projects.
//! - Filling the places from the citizens worth least brings 8% to 9% more Science
//!   from turn 80 to the end, for 2% to 3% of the Production.
//!
//! The seat counts the citizens it wants in each Campus
//! (`Player::specialist_locks`). The simulator's governor seats those first. On a
//! live board `civvis_orders` asks for them one by one, as a player does with a
//! click on the Campus in Manage Citizens (`civvis_orders/campus_places.rs`).
//!
//! Only at a large table without Barbarians, the one it was measured at, and only for
//! a person's seat or one measured beside handicapped rivals. The others stand for
//! Civilization VI's own players, whose output is fitted to films of them.

use super::*;
use crate::rules::Yields;

const CAMPUS: &str = "campus";

/// What a citizen's yields are worth beside one Science.
fn worth(yields: &Yields, growing: bool) -> f64 {
    // A city at its Housing hardly grows by more Food.
    let food = if growing { 0.45 } else { 0.1 };
    yields.science
        + yields.production * 0.8
        + yields.culture * 0.8
        + yields.faith * 0.4
        + yields.gold * 0.35
        + yields.food * food
}

impl AdvancedAi {
    /// Writes down how many citizens each Campus should hold.
    pub(super) fn fill_campus_places(&self, g: &mut Game, pid: usize) {
        if !(self.large_no_barbarians_planning_game(g)
            && (g.is_human_seat(pid) || g.is_handicap_exempt(pid)))
        {
            return;
        }
        let want: BTreeMap<u32, BTreeMap<String, usize>> =
            if self.active_victory_target(g) == Some(VictoryTarget::Religion) {
                BTreeMap::new()
            } else {
                g.player_city_ids(pid)
                    .into_iter()
                    .filter_map(|cid| {
                        let seats = Self::scientists_for(g, pid, cid)?;
                        Some((cid, BTreeMap::from([(CAMPUS.to_string(), seats)])))
                    })
                    .collect()
            };
        if g.players[pid].specialist_locks != want {
            g.players[pid].specialist_locks = want.into_iter().collect();
            g.board_written();
        }
    }

    /// The citizens one city's Campus should hold, or `None` for none: those it has,
    /// and one for each free place a citizen worth less can take without the city
    /// going hungry. A city that starves gives one back.
    fn scientists_for(g: &Game, pid: usize, cid: u32) -> Option<usize> {
        let city = g.cities.get(&cid)?;
        let jobs = g.city_specialist_jobs(city);
        let places = jobs.iter().filter(|(family, _)| family == CAMPUS).count();
        let (_, pays) = jobs.iter().find(|(family, _)| family == CAMPUS)?;
        let growing = g.city_housing(city) - f64::from(city.pop) >= 1.0;
        let plan = g.city_citizen_plan(cid);
        let (scientists, others): (Vec<_>, Vec<_>) =
            plan.specialists.iter().partition(|job| *job == CAMPUS);
        let mut seats = scientists.len();
        let mut spare = g.city_yields(cid).food - 2.0 * f64::from(city.pop);
        if spare < 0.0 {
            let asked = g.players[pid].specialist_locks.contains_key(&cid);
            return Some(seats.saturating_sub(usize::from(asked))).filter(|seats| *seats > 0);
        }
        let mut given: Vec<(f64, f64)> = plan
            .worked_tiles
            .iter()
            .map(|&pos| g.workable_tile_yields(pos))
            .chain(others.into_iter().filter_map(|job| {
                let (_, yields) = jobs.iter().find(|(family, _)| family == job)?;
                Some(*yields)
            }))
            .map(|yields| (worth(&yields, growing), yields.food))
            .collect();
        given.sort_by_shared(|a, b| a.0.total_cmp(&b.0));
        for (value, food) in given {
            if seats >= places || value >= worth(pays, growing) {
                break;
            }
            if food <= spare {
                spare -= food;
                seats += 1;
            }
        }
        (seats > 0).then_some(seats)
    }
}

#[cfg(test)]
mod tests;
