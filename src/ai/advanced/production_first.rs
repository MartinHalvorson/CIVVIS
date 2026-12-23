//! `production-first`: experimental build, knobs from the environment.
use super::*;
use std::sync::OnceLock;

#[derive(Clone, Debug)]
pub(super) struct Knobs {
    /// Extra citizen appetite for Production.
    cit: f64,
    /// Extra citizen appetite for Food.
    food: f64,
    /// Builder claim: the longest payback, in turns. 0 is off.
    bld: f64,
    /// Queue planner: the longest payback, in turns. 0 is off.
    que: f64,
    /// Research path on.
    res: f64,
    /// The turn the opening ends, as a share of the clock.
    piv: f64,
    /// 1: no lane before the pivot.
    late: f64,
    /// Settler weight: the payback a new city is priced at. 0 is off.
    set: f64,
}

fn knobs() -> &'static Knobs {
    static K: OnceLock<Knobs> = OnceLock::new();
    K.get_or_init(|| {
        let mut k = Knobs {
            cit: 0.0,
            food: 0.0,
            bld: 0.0,
            que: 0.0,
            res: 0.0,
            piv: 0.48,
            late: 0.0,
            set: 0.0,
        };
        for part in std::env::var("PF").unwrap_or_default().split(',') {
            let Some((name, value)) = part.split_once('=') else {
                continue;
            };
            let value: f64 = value.parse().expect("PF value");
            match name {
                "cit" => k.cit = value,
                "food" => k.food = value,
                "bld" => k.bld = value,
                "que" => k.que = value,
                "res" => k.res = value,
                "piv" => k.piv = value,
                "late" => k.late = value,
                "set" => k.set = value,
                other => panic!("PF knob {other}"),
            }
        }
        k
    })
}

/// A yield bundle in Production.
fn worth(y: Yields) -> f64 {
    y.production + 0.5 * y.food + 0.3 * y.gold + 0.6 * y.science + 0.6 * y.culture + 0.2 * y.faith
}

impl AdvancedAi {
    pub(super) fn production_first_open(&self, g: &Game) -> bool {
        self.production_first
            && !self.base.minor
            && !self.base.barb
            && f64::from(g.turn) < knobs().piv * f64::from(g.max_turns)
    }

    pub(super) fn production_first_holds_the_lane(&self, g: &Game) -> bool {
        knobs().late > 0.0 && self.production_first_open(g)
    }

    /// Lean every city's citizens on Production while the opening lasts.
    pub(super) fn production_first_leans_the_citizens(&self, g: &mut Game, pid: usize) {
        if !self.production_first || (knobs().cit == 0.0 && knobs().food == 0.0) {
            return;
        }
        let open = self.production_first_open(g);
        let mut want = std::collections::BTreeMap::new();
        if open {
            for cid in g.player_city_ids(pid) {
                let mut directive = crate::game::CityDirective::default();
                directive.emphasis.production = knobs().cit;
                directive.emphasis.food = knobs().food;
                want.insert(cid, directive);
            }
        }
        if g.players[pid].city_directives != want {
            g.players[pid].city_directives = want;
            g.board_written();
        }
    }

    /// Every improvement a Builder could lay for a citizen, best first, in
    /// Production a turn.
    fn production_first_jobs(&self, g: &Game, pid: usize) -> Vec<f64> {
        let mut jobs = Vec::new();
        for cid in g.player_city_ids(pid) {
            let plan = g.city_citizen_plan(cid);
            for pos in &plan.worked_tiles {
                let Some(tile) = g.map.get(*pos) else {
                    continue;
                };
                if tile.improvement.is_some() && !tile.pillaged || tile.district.is_some() {
                    continue;
                }
                let best = g
                    .valid_improvements(pid, *pos)
                    .into_iter()
                    .filter(|name| g.rules.improvements[name].builder_buildable)
                    .map(|name| {
                        worth(g.improvement_yield_change(pid, *pos, name))
                            + 0.5 * g.rules.improvements[name].housing
                    })
                    .fold(0.0, f64::max);
                if best > 0.0 {
                    jobs.push(best);
                }
            }
        }
        jobs.sort_by(|a, b| b.total_cmp(a));
        jobs
    }

    /// The Builder's claim: one a turn, in the city that trains it soonest.
    pub(super) fn claim_production_first_builder(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) {
        if knobs().bld <= 0.0 || !self.production_first_open(g) {
            return;
        }
        let builder = Item::Unit {
            unit: crate::name!("builder"),
        };
        let choice = {
            let _memo = g.query_memo();
            let jobs = self.production_first_jobs(g, pid);
            let cover = BasicAi::builder_charge_cover(g, pid).max(0) as usize;
            let charges = g.builder_charges(pid).max(1) as usize;
            let gain: f64 = jobs.iter().skip(cover).take(charges).sum();
            if gain <= 0.0 {
                return;
            }
            g.player_city_ids(pid)
                .into_iter()
                .filter(|cid| self.production_first_city_free(g, pid, *cid, plan))
                .filter(|cid| g.can_produce(pid, *cid, &builder))
                .filter_map(|cid| {
                    let cost = g.item_cost_for_city(pid, cid, &builder)
                        - g.item_invested_production(cid, &builder);
                    let turns = self.production_build_turns(g, pid, cid, &builder);
                    (cost / gain + turns <= knobs().bld).then_some((turns, cid))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))
        };
        if let Some((_, city)) = choice {
            let _ = g.apply(
                pid,
                &Action::Produce {
                    city,
                    item: builder,
                },
            );
        }
    }

    /// A safe city whose queue is empty.
    fn production_first_city_free(
        &self,
        g: &Game,
        _pid: usize,
        cid: u32,
        plan: &StrategicPlan,
    ) -> bool {
        let city = &g.cities[&cid];
        city.queue.is_empty()
            && plan.threatened_city != Some(cid)
            && !(city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4)
    }

    /// What `item` adds a turn once it stands, and what it still costs
    /// (with the building that makes a district pay).
    fn production_first_return(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        item: &Item,
        reach: &[(u32, Pos, bool, bool)],
    ) -> Option<(f64, f64)> {
        let city = &g.cities[&cid];
        let cost = g.item_cost_for_city(pid, cid, item) - g.item_invested_production(cid, item);
        let room = g.city_housing_headroom(city);
        let price = |name: &str| {
            g.item_cost_for_city(
                pid,
                cid,
                &Item::Building {
                    building: Name::new(name),
                },
            )
        };
        let gain = match item {
            Item::Building { building } => {
                let spec = &g.rules.buildings[building];
                if spec.wonder {
                    return None;
                }
                let mut y = spec.yields;
                let family = spec.replaces.unwrap_or(*building);
                let mut gain = 0.0;
                if family == "factory" {
                    // Regional: every own city in reach without one.
                    let new = reach
                        .iter()
                        .filter(|(_, pos, covered, _)| {
                            !covered && g.wdist(*pos, city.pos) <= spec.regional_range.max(6)
                        })
                        .count() as f64;
                    gain += new * spec.yields.production;
                    y.production = 0.0;
                } else if family == "coal_power_plant" || family == "oil_power_plant" {
                    let zone = city
                        .districts
                        .iter()
                        .find(|(d, _)| g.district_family(**d) == "industrial_zone")
                        .map_or(0.0, |(d, pos)| g.district_yields(d, *pos).production);
                    let powered = reach
                        .iter()
                        .filter(|(_, pos, covered, powered)| {
                            *covered && !powered && g.wdist(*pos, city.pos) <= 6
                        })
                        .count() as f64;
                    let own = if family == "coal_power_plant" {
                        zone
                    } else {
                        3.0
                    };
                    gain += powered * (3.0 + own);
                    y.production = 0.0;
                }
                gain += worth(y);
                if spec.housing > 0.0 && room < 2.0 {
                    gain += 1.0 * f64::from(spec.housing as f32).min(3.0);
                }
                gain
            }
            Item::District { district, pos } => {
                let y = g.district_site_yields(*district, *pos);
                let family = g.district_family(*district);
                match family.as_str() {
                    "industrial_zone" => {
                        let shop = price("workshop");
                        return Some((worth(y) + 3.0 + 1.0, cost + shop));
                    }
                    "campus" => {
                        let shop = price("library");
                        return Some((worth(y) + 0.6 * 2.0, cost + shop));
                    }
                    "commercial_hub" => {
                        let shop = price("market");
                        return Some((worth(y) + 0.3 * 3.0 + 3.0, cost + shop + 20.0));
                    }
                    "harbor" => {
                        let shop = price("lighthouse");
                        return Some((worth(y) + 0.5 + 3.0, cost + shop + 20.0));
                    }
                    "aqueduct" => {
                        if room >= 2.0 {
                            return None;
                        }
                        3.0
                    }
                    _ => return None,
                }
            }
            _ => return None,
        };
        (gain > 0.0).then_some((gain, cost.max(1.0)))
    }

    /// Every idle, safe city builds what returns its Production soonest.
    pub(super) fn claim_production_first_queues(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) {
        if knobs().que <= 0.0 || !self.production_first_open(g) {
            return;
        }
        for cid in g.player_city_ids(pid) {
            if !self.production_first_city_free(g, pid, cid, plan) {
                continue;
            }
            let choice = {
                let _memo = g.query_memo();
                let own = g.player_city_ids(pid);
                let works: Vec<(Pos, bool)> = own
                    .iter()
                    .flat_map(|c| {
                        let city = &g.cities[c];
                        let has = |f: &str| {
                            city.buildings
                                .iter()
                                .any(|b| g.rules.buildings[b].replaces.unwrap_or(*b) == f)
                        };
                        let mut v = Vec::new();
                        if has("factory") {
                            v.push((city.pos, false));
                        }
                        if has("coal_power_plant") || has("oil_power_plant") {
                            v.push((city.pos, true));
                        }
                        v
                    })
                    .collect();
                let reach: Vec<(u32, Pos, bool, bool)> = own
                    .iter()
                    .map(|c| {
                        let pos = g.cities[c].pos;
                        (
                            *c,
                            pos,
                            works
                                .iter()
                                .any(|(p, plant)| !plant && g.wdist(*p, pos) <= 6),
                            works
                                .iter()
                                .any(|(p, plant)| *plant && g.wdist(*p, pos) <= 6),
                        )
                    })
                    .collect();
                let made = g.city_yields(cid).production.max(1.0);
                g.producible_items(pid, cid)
                    .into_iter()
                    .filter_map(|item| {
                        let (gain, cost) =
                            self.production_first_return(g, pid, cid, &item, &reach)?;
                        // Payback: the build's own time, then its cost earned back.
                        let back = cost / made * 0.5 + cost / gain;
                        (back <= knobs().que).then_some((back, item))
                    })
                    .min_by(|a, b| {
                        a.0.total_cmp(&b.0)
                            .then_with(|| format!("{:?}", a.1).cmp(&format!("{:?}", b.1)))
                    })
            };
            if let Some((_, item)) = choice {
                let _ = g.apply(pid, &Action::Produce { city: cid, item });
            }
        }
    }

    /// The technology the opening studies toward, or none when its own order
    /// has nothing left.
    pub(super) fn production_first_tech_goal(&self, g: &Game, pid: usize) -> Option<&'static str> {
        if knobs().res <= 0.0 || !self.production_first_open(g) {
            return None;
        }
        let path: &[&'static str] = match knobs().res as i32 {
            1 => &["mining"],
            2 => &["mining", "construction"],
            3 => &["mining", "construction", "apprenticeship"],
            4 => &[
                "mining",
                "construction",
                "apprenticeship",
                "industrialization",
            ],
            5 => &["mining", "apprenticeship", "industrialization"],
            6 => &[
                "mining",
                "writing",
                "construction",
                "apprenticeship",
                "industrialization",
            ],
            7 => &[
                "mining",
                "writing",
                "apprenticeship",
                "construction",
                "industrialization",
            ],
            _ => &["mining", "apprenticeship", "construction"],
        };
        path.iter()
            .copied()
            .find(|tech| !g.players[pid].techs.contains(&Name::new(tech)))
    }
}
