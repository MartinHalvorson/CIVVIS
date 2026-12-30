//! Where the opening's Builders work: the run of jobs that adds the most a
//! turn, walking included.
//!
//! The shared rule weighs one job at a time and takes a hex for half a turn.
//! Mines go on hills, where a hex is a whole turn, so by turn 50 of an Online
//! game a seat's Builders had walked seventeen turns to use five charges, and
//! three improvements in ten stood where nobody worked. Here a walk costs
//! what the ground charges for it, a job is worth what a citizen would
//! collect ([`jobs`]), and the first step is the one that opens the best run
//! ([`Runs::best`]).

use super::*;
use crate::shared_sort::SharedSort;
use std::cell::OnceCell;

/// How far from its city a citizen works.
const WORK_RADIUS: i32 = 3;
/// How far a Builder looks for work, in hexes.
const SEARCH: i32 = 12;
/// How many jobs a run is planned over, and the most it strings together.
const SHORTLIST: usize = 12;
const LONGEST_RUN: usize = 3;
/// Turns a hex takes between two jobs of a run, on mixed ground.
const HEX_TURNS: f64 = 0.8;
/// Cities one copy of a luxury reaches.
const LUXURY_REACH: usize = 4;
/// What a first copy of a strategic resource is counted at.
const STRATEGIC: f64 = 1.0;

/// A tile a Builder could improve, the best improvement for it and its gain.
#[derive(Clone, Copy, Debug)]
pub(in crate::ai::advanced) struct Job {
    pub(super) at: Pos,
    pub(super) lay: Name,
    pub(super) gain: f64,
}

/// Every job in our land that adds something: what the improvement yields a
/// citizen who works the tile, or would move to it once it is laid, and what
/// a resource it opens brings the empire.
#[cfg(test)]
pub(super) fn jobs(g: &Game, pid: usize) -> Vec<Job> {
    jobs_with_synergy(g, pid, false)
}

fn jobs_with_synergy(g: &Game, pid: usize, synergize: bool) -> Vec<Job> {
    let _memo = g.query_memo();
    let price = |yields| returns::worth(yields, returns::LEARNING);
    let cities = g.player_city_ids(pid);
    let mut held: BTreeSet<Name> = BTreeSet::new();
    for pos in cities.iter().flat_map(|cid| &g.cities[cid].owned_tiles) {
        let tile = &g.map.tiles[pos];
        if tile.improvement.is_some() && !tile.pillaged {
            held.extend(tile.resource);
        }
    }
    // Read only for a tile that needs them: most steps price neither.
    let luxury = OnceCell::new();
    let cheered = || -> f64 {
        let mut cheered: Vec<f64> = cities
            .iter()
            .map(|cid| returns::cheer(g, *cid, 1.0, returns::LEARNING))
            .collect();
        cheered.sort_by_shared(|a, b| b.total_cmp(a));
        cheered.iter().take(LUXURY_REACH).sum()
    };
    let mut found = Vec::new();
    for cid in &cities {
        let city = &g.cities[cid];
        let plan = OnceCell::new();
        let worked = || &plan.get_or_init(|| g.city_citizen_plan(*cid)).worked_tiles;
        let poorest = OnceCell::new();
        let find_poorest = || {
            worked()
                .iter()
                .map(|pos| price(g.workable_tile_yields(*pos)))
                .fold(f64::INFINITY, f64::min)
        };
        let work_range = g.city_work_range(*cid).max(WORK_RADIUS);
        for pos in &city.owned_tiles {
            let tile = &g.map.tiles[pos];
            if g.wdist(city.pos, *pos) > work_range
                || tile.district.is_some()
                || (tile.improvement.is_some() && !tile.pillaged)
                || (!g.host_unmapped_improvements.is_empty()
                    && g.host_unmapped_improvements.contains(pos))
                || (!g.host_unmapped_districts.is_empty()
                    && g.host_unmapped_districts.contains(pos))
            {
                continue;
            }
            let opens = |lay: Name| {
                let Some(kind) = tile.resource.filter(|kind| !held.contains(kind)) else {
                    return 0.0;
                };
                let deposit = &g.rules.resources[&kind];
                match deposit.class.as_str() {
                    _ if deposit.improvement != lay.as_str() => 0.0,
                    "luxury" => *luxury.get_or_init(cheered),
                    "strategic" => STRATEGIC,
                    _ => 0.0,
                }
            };
            if synergize && tile.pillaged {
                if g.repairable_improvement_owner(*pos) != Some(pid) {
                    continue;
                }
                if let Some(imp) = tile.improvement {
                    let base = price(g.improvement_yield_change(pid, *pos, imp)).max(1.5);
                    let housing = 0.5 * g.rules.improvements[&imp].housing;
                    let gain = (base + housing + opens(imp))
                        * super::super::production_first_crews_repair_and_synergize::REPAIR_CHARGE_PRIORITY;
                    found.push(Job {
                        at: *pos,
                        lay: imp,
                        gain,
                    });
                    continue;
                }
            }
            let job = g
                .valid_builder_improvements(pid, *pos)
                .into_iter()
                .map(|lay| {
                    let adds = price(g.improvement_yield_change(pid, *pos, lay));
                    let collected = if worked().contains(pos) {
                        adds
                    } else {
                        // A citizen moves here once it beats the poorest tile.
                        (price(g.workable_tile_yields(*pos)) + adds
                            - poorest.get_or_init(find_poorest))
                        .max(0.0)
                        .min(adds)
                    };
                    let housing = 0.5 * g.rules.improvements[&lay].housing;
                    let synergy = if synergize {
                        super::super::production_first_crews_repair_and_synergize::crew_synergy_bonus(
                            g, pid, city, *pos, lay,
                        )
                    } else {
                        0.0
                    };
                    Job {
                        at: *pos,
                        lay,
                        gain: collected + housing + opens(lay) + synergy,
                    }
                })
                .max_by(|a, b| a.gain.total_cmp(&b.gain).then(b.lay.cmp(&a.lay)));
            found.extend(job.filter(|job| job.gain > 0.0));
        }
    }
    found
}

/// The runs of jobs a Builder could string together.
pub(super) struct Runs<'a> {
    /// Each job with the turn it would be done on, were it the first.
    open: &'a [(f64, Job)],
    /// How many jobs may follow the first.
    more: usize,
    /// The turns from each job to each other.
    walks: [[f64; SHORTLIST]; SHORTLIST],
    /// The fewest turns another job takes, the walk to it included.
    quickest: f64,
    /// The most that one more job adds, and that two more add.
    richest: [f64; LONGEST_RUN - 1],
}

impl<'a> Runs<'a> {
    pub(super) fn new(
        open: &'a [(f64, Job)],
        more: usize,
        turns: impl Fn(Pos, Pos) -> f64,
    ) -> Self {
        let mut walks = [[0.0; SHORTLIST]; SHORTLIST];
        let mut nearest = f64::INFINITY;
        let linked = if more > 0 { open } else { &[] };
        for (a, (_, from)) in linked.iter().enumerate() {
            for (b, (_, to)) in linked[..a].iter().enumerate() {
                let turns = turns(from.at, to.at);
                walks[a][b] = turns;
                walks[b][a] = turns;
                nearest = nearest.min(turns);
            }
        }
        let mut gains: Vec<f64> = open.iter().map(|(_, job)| job.gain).collect();
        gains.sort_by_shared(|a, b| b.total_cmp(a));
        let mut sum = 0.0;
        let richest = std::array::from_fn(|more| {
            sum += gains.get(more).copied().unwrap_or(0.0);
            sum
        });
        Self {
            open,
            more,
            walks,
            quickest: nearest + 1.0,
            richest,
        }
    }

    /// The job that opens the run that adds the most a turn, the earliest of
    /// equals.
    pub(super) fn opener(&self) -> Option<Job> {
        let mut found = None;
        let mut best = f64::NEG_INFINITY;
        for (first, &(turns, job)) in self.open.iter().enumerate() {
            let run = self.best(1 << first, first, turns, job.gain, self.more, best);
            if run > best {
                best = run;
                found = Some(job);
            }
        }
        found
    }

    /// The most a run of up to `more` jobs further adds for each turn spent on
    /// it, one that has already added `gain` in `turns`, did the jobs `done`
    /// and ends on `last`; or `beaten` when none adds more.
    fn best(&self, done: u32, last: usize, turns: f64, gain: f64, more: usize, beaten: f64) -> f64 {
        let mut best = beaten.max(gain / turns);
        // The richest jobs, each the shortest walk away, would add this much.
        // A hair is added so that rounding never rules out a run.
        let (mut most, mut spent) = (0.0_f64, turns);
        for richest in &self.richest[..more] {
            spent += self.quickest;
            most = most.max((gain + richest) / spent);
        }
        if more == 0 || most * (1.0 + 1e-9) <= best {
            return best;
        }
        for (next, &(_, job)) in self.open.iter().enumerate() {
            if done & 1 << next == 0 {
                let turns = turns + self.walks[last][next] + 1.0;
                best = self.best(
                    done | 1 << next,
                    next,
                    turns,
                    gain + job.gain,
                    more - 1,
                    best,
                );
            }
        }
        best
    }
}

impl AdvancedAi {
    /// The job Builder `uid` should do or walk to next.
    ///
    /// The jobs are listed once a turn and again after each one done: listing
    /// them asks every city where its citizens stand, and a Builder's step
    /// does not change the answer.
    pub(super) fn production_first_job(&mut self, g: &Game, pid: usize, uid: u32) -> Option<Job> {
        let synergize =
            self.production_first_crews_repair_and_synergize && self.plays_planning_rules();
        let listed = match self.production_first_jobs.take() {
            Some((turn, listed)) if turn == g.turn => listed,
            _ => jobs_with_synergy(g, pid, synergize),
        };
        let job = self.production_first_pick(g, pid, uid, &listed);
        self.production_first_jobs = Some((g.turn, listed));
        job
    }

    /// The next job of this turn's list once `refused` could not be walked to.
    fn production_first_job_but(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        refused: &[Pos],
    ) -> Option<Job> {
        if refused.len() >= SHORTLIST {
            return None;
        }
        let (_, listed) = self.production_first_jobs.as_ref()?;
        let open: Vec<Job> = listed
            .iter()
            .copied()
            .filter(|job| !refused.contains(&job.at))
            .collect();
        self.production_first_pick(g, pid, uid, &open)
    }

    fn production_first_pick(&self, g: &Game, pid: usize, uid: u32, listed: &[Job]) -> Option<Job> {
        let unit = &g.units[&uid];
        let here = unit.pos;
        let avoided = self
            .builder_avoid
            .get(&uid)
            .filter(|(_, until)| g.turn < *until)
            .map(|(tile, _)| *tile);
        let taken: BTreeSet<Pos> = self
            .builder_targets
            .iter()
            .filter(|(other, _)| **other != uid && g.units.contains_key(other))
            .map(|(_, pos)| *pos)
            .chain(avoided)
            .collect();
        let reach = self
            .builder_reach_safety_on_for(g)
            .then(|| self.builder_reach(g, pid, here, civilian_safety::REACH_SCAN_RADIUS));
        let walk = Self::settle_sooner_walk_flood(g, uid, SEARCH);
        let moves = g.unit_max_moves(uid).max(1.0);
        // Each job with the turn it would be done on.
        let mut open: Vec<(f64, Job)> = listed
            .iter()
            .copied()
            .filter(|job| !taken.contains(&job.at))
            .filter(|job| {
                reach
                    .as_ref()
                    .is_none_or(|reach| self.builder_job_out_of_reach(g, pid, uid, job.at, reach))
            })
            .filter_map(|job| {
                let cost = if job.at == here {
                    0.0
                } else {
                    walk.get(g, job.at)?
                };
                Some((1.0 + (cost / moves).ceil(), job))
            })
            .collect();
        open.sort_by_shared(|a, b| {
            (b.1.gain / b.0)
                .total_cmp(&(a.1.gain / a.0))
                .then(a.1.at.cmp(&b.1.at))
        });
        open.truncate(SHORTLIST);
        let more = (unit.charges.max(1) as usize).min(LONGEST_RUN) - 1;
        let walk = |from, to| (f64::from(g.wdist(from, to)) * HEX_TURNS).ceil();
        Runs::new(&open, more, walk).opener()
    }

    /// One step of a Builder in the opening, or `None` to leave it to the
    /// ordinary governor.
    pub(in crate::ai::advanced) fn production_first_builder_step(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
    ) -> Option<bool> {
        if !self.production_first_open(g, pid) || g.units[&uid].moves_left <= 0.0 {
            return None;
        }
        let mut job = self.production_first_job(g, pid, uid)?;
        // A step refused, as one into a hostile's reach is, opens the next best
        // run; with none left the Builder keeps its first job and waits.
        let first = job.at;
        let mut refused = Vec::new();
        while job.at != g.units[&uid].pos {
            self.builder_targets.insert(uid, job.at);
            if self.builder_step_toward_job(g, pid, uid, job.at) {
                return Some(true);
            }
            refused.push(job.at);
            let Some(next) = self.production_first_job_but(g, pid, uid, &refused) else {
                self.builder_targets.insert(uid, first);
                return Some(false);
            };
            job = next;
        }
        self.builder_targets.remove(&uid);
        self.production_first_jobs = None;
        let repair_pillaged = self.production_first_crews_repair_and_synergize
            && self.plays_planning_rules()
            && g.repairable_improvement_owner(job.at) == Some(pid);
        let action = if repair_pillaged {
            Action::RepairImprovement { unit: uid }
        } else {
            Action::Improve {
                unit: uid,
                improvement: job.lay,
            }
        };
        g.apply(pid, &action).is_ok().then_some(true)
    }
}
