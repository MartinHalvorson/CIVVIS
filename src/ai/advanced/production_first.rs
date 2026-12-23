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
    /// 1: a city due a Settler is left to train it.
    sdu: f64,
    /// Turns of a yield one cleared tile is weighed against. 0 is off.
    chop: f64,
    /// Farthest a Builder walks to clear.
    crad: f64,
    /// Factor on the policy deck's appetite for Production.
    pol: f64,
    /// Factor on what a wonder is worth. 0 leaves wonders alone.
    won: f64,
    /// The victory taken when the opening ends: 0 the seat's own, 1 Science,
    /// 2 Science unless Diplomacy is well on its way.
    fin: f64,
    /// Turns of Production a purchase may take to return its Gold. 0 is off.
    gold: f64,
    /// Turns a pantheon's tiles are counted over. 0 leaves the choice alone.
    pan: f64,
    /// Points from which Diplomacy is well on its way.
    dvp: f64,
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
            sdu: 0.0,
            chop: 0.0,
            crad: 3.0,
            pol: 1.0,
            won: 0.0,
            gold: 0.0,
            pan: 0.0,
            fin: 0.0,
            dvp: 8.0,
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
                "sdu" => k.sdu = value,
                "chop" => k.chop = value,
                "crad" => k.crad = value,
                "pol" => k.pol = value,
                "won" => k.won = value,
                "gold" => k.gold = value,
                "pan" => k.pan = value,
                "fin" => k.fin = value,
                "dvp" => k.dvp = value,
                other => panic!("PF knob {other}"),
            }
        }
        k
    })
}

/// The empire's cities, Factories and fuelled plants.
#[derive(Default)]
struct Works {
    cities: Vec<(u32, Pos)>,
    factories: Vec<(Pos, bool)>,
    plants: Vec<Pos>,
}

impl Works {
    /// The Factory Production that reaches a city at `pos` now.
    fn supplied(&self, g: &Game, pos: Pos) -> f64 {
        self.factories
            .iter()
            .filter(|(at, _)| g.wdist(*at, pos) <= 6)
            .map(|(_, powered)| if *powered { 6.0 } else { 3.0 })
            .fold(0.0, f64::max)
    }
}

static PRODUCTION_FIRST_DECK: OnceLock<f64> = OnceLock::new();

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

    /// The policy deck's appetite for Production under the opening.
    pub(super) fn production_first_deck(&mut self, g: &Game) {
        if knobs().pol != 1.0 && self.production_first {
            let base = PRODUCTION_FIRST_DECK.get_or_init(|| self.base.w.pol_production);
            self.base.w.pol_production = if self.production_first_open(g) {
                base * knobs().pol
            } else {
                *base
            };
        }
    }

    /// The opening is over: name the victory the industry now serves.
    pub(super) fn production_first_names_its_victory(&mut self, g: &Game, pid: usize) {
        if knobs().fin <= 0.0
            || !self.production_first
            || self.production_first_named
            || self.base.minor
            || self.base.barb
            || self.production_first_open(g)
        {
            return;
        }
        self.production_first_named = true;
        let near = g.victory_conditions.diplomatic && g.players[pid].dvp as f64 >= knobs().dvp;
        if g.victory_conditions.science && !(knobs().fin >= 2.0 && near) {
            self.retarget(VictoryTarget::Science);
        }
    }

    pub(super) fn production_first_holds_the_lane(&self, g: &Game) -> bool {
        knobs().late > 0.0 && self.production_first_open(g)
    }

    /// Found the pantheon that pays this land the most Production.
    pub(super) fn production_first_pantheon(&self, g: &mut Game, pid: usize) {
        if knobs().pan <= 0.0
            || !self.production_first_open(g)
            || g.players[pid].pantheon.is_some()
            || g.players[pid].faith < g.pantheon_faith_cost()
        {
            return;
        }
        let Some(home) = g.player_city_ids(pid).first().copied() else {
            return;
        };
        let cost = |unit: &str| {
            g.item_cost_for_city(
                pid,
                home,
                &Item::Unit {
                    unit: Name::new(unit),
                },
            )
        };
        let mut ranked: Vec<(f64, String)> = g
            .rules
            .beliefs
            .pantheon
            .iter()
            .map(|(belief, spec)| {
                let value: f64 = spec
                    .effects
                    .iter()
                    .map(|(effect, amount)| match effect.as_str() {
                        "free_settler" => 1.5 * cost("settler"),
                        "free_builder" => cost("builder"),
                        "growth_pct" => 2.0 * amount,
                        "early_military_production_pct" => amount.to_owned(),
                        "first_district_production_pct" => amount.to_owned(),
                        _ => {
                            let unit = match effect.rsplit('_').next().unwrap_or("") {
                                "production" => 1.0,
                                "food" => 0.5,
                                "gold" => 0.3,
                                "culture" => 0.6,
                                "faith" => 0.2,
                                _ => 0.0,
                            };
                            unit * amount
                                * self.base.pantheon_effect_reach(g, pid, effect)
                                * knobs().pan
                        }
                    })
                    .sum();
                (value, belief.to_string())
            })
            .collect();
        ranked.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
        for (_, belief) in ranked {
            let order = Action::ChoosePantheon {
                belief: Name::new(&belief),
            };
            if g.apply(pid, &order).is_ok() {
                return;
            }
        }
    }

    /// Lean every city's citizens on Production while the opening lasts.
    pub(super) fn production_first_leans_the_citizens(&self, g: &mut Game, pid: usize) {
        self.production_first_pantheon(g, pid);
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
        if knobs().chop > 0.0 {
            for cid in g.player_city_ids(pid) {
                let plan = g.city_citizen_plan(cid);
                for pos in &g.cities[&cid].owned_tiles {
                    let paid = self.production_first_clearing(g, pid, *pos, &plan.worked_tiles);
                    if paid.0 > 0.0 {
                        jobs.push(paid.0 / knobs().chop);
                    }
                }
            }
        }
        jobs.sort_by(|a, b| b.total_cmp(a));
        jobs
    }

    /// What clearing `pos` pays in Production, and the order that does it.
    /// Nothing for a tile a citizen works, one with a resource, or one that
    /// stands improved.
    fn production_first_clearing(
        &self,
        g: &Game,
        pid: usize,
        pos: Pos,
        worked: &[Pos],
    ) -> (f64, Option<String>) {
        let Some(tile) = g.map.get(pos) else {
            return (0.0, None);
        };
        if tile.feature.is_none()
            || tile.improvement.is_some()
            || tile.resource.is_some()
            || worked.contains(&pos)
        {
            return (0.0, None);
        }
        g.builder_operations(pid, pos)
            .into_iter()
            .filter(|op| op == "chop_woods" || op == "chop_rainforest")
            .map(|op| {
                let paid: f64 = g
                    .builder_operation_payout(pid, pos, &op)
                    .into_iter()
                    .map(|(kind, amount)| match kind.as_str() {
                        "production" => amount,
                        "food" => 0.5 * amount,
                        _ => 0.0,
                    })
                    .sum();
                (paid, Some(op))
            })
            .fold((0.0, None), |a, b| if b.0 > a.0 { b } else { a })
    }

    /// A Builder clears Woods nobody works, where that beats the improvement
    /// it could lay in the same time.
    pub(super) fn production_first_clears(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
    ) -> Option<bool> {
        if knobs().chop <= 0.0 || !self.production_first_open(g) {
            return None;
        }
        let horizon = knobs().chop;
        let (from, moves) = {
            let unit = g.units.get(&uid)?;
            (unit.pos, unit.moves_left)
        };
        if moves <= 0.0 {
            return None;
        }
        let taken: Vec<Pos> = self
            .builder_targets
            .iter()
            .filter(|(other, _)| **other != uid)
            .map(|(_, pos)| *pos)
            .collect();
        let best = {
            let _memo = g.query_memo();
            let mut best: Option<(f64, Pos, Option<String>)> = None;
            for cid in g.player_city_ids(pid) {
                let city = &g.cities[&cid];
                if g.wdist(from, city.pos) > 3 + knobs().crad as i32
                    || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4)
                {
                    continue;
                }
                let plan = g.city_citizen_plan(cid);
                for pos in &city.owned_tiles {
                    let far = g.wdist(from, *pos);
                    if far > knobs().crad as i32 || taken.contains(pos) {
                        continue;
                    }
                    let walk = 1.0 + (f64::from(far) * 0.75);
                    let mut offer =
                        self.production_first_clearing(g, pid, *pos, &plan.worked_tiles);
                    if plan.worked_tiles.contains(pos) {
                        let tile = &g.map.tiles[pos];
                        if tile.improvement.is_none() && tile.district.is_none() {
                            let gain = g
                                .valid_improvements(pid, *pos)
                                .into_iter()
                                .filter(|name| g.rules.improvements[name].builder_buildable)
                                .map(|name| {
                                    worth(g.improvement_yield_change(pid, *pos, name))
                                        + 0.5 * g.rules.improvements[name].housing
                                })
                                .fold(0.0, f64::max);
                            offer = (gain * horizon, None);
                        }
                    }
                    let rate = offer.0 / walk;
                    if rate > 0.0
                        && best.as_ref().is_none_or(|(old, at, _)| {
                            rate > *old + 1e-9 || ((rate - old).abs() <= 1e-9 && pos < at)
                        })
                    {
                        best = Some((rate, *pos, offer.1));
                    }
                }
            }
            best
        };
        // An improvement is the ordinary step's to lay.
        let (_, target, order) = best?;
        let order = order?;
        if target == from {
            let done = g
                .apply(
                    pid,
                    &Action::Improve {
                        unit: uid,
                        improvement: Name::new(&order),
                    },
                )
                .is_ok();
            if done {
                self.builder_targets.remove(&uid);
                return Some(true);
            }
            return None;
        }
        let stepped = if self.builder_reach_safety_on() {
            self.builder_step_out_of_reach(g, pid, uid, target)
        } else {
            self.builder_step_toward_barbarian_safe(g, pid, uid, target)
        };
        if stepped {
            self.builder_targets.insert(uid, target);
            return Some(true);
        }
        None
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

    /// Idle Gold buys the building or Builder that returns it soonest.
    pub(super) fn production_first_buys(&self, g: &mut Game, pid: usize, plan: &StrategicPlan) {
        if knobs().gold <= 0.0
            || !self.production_first_open(g)
            || plan.threatened_city.is_some()
            || g.players.iter().any(|other| {
                other.id != pid
                    && other.alive
                    && !other.is_minor
                    && !other.is_barbarian
                    && g.is_at_war(pid, other.id)
            })
        {
            return;
        }
        let cities = g.player_city_ids(pid);
        let purse = g.players[pid].gold - 30.0 - 5.0 * cities.len() as f64;
        if purse <= 0.0 {
            return;
        }
        let builder = Item::Unit {
            unit: crate::name!("builder"),
        };
        let choice = {
            let _memo = g.query_memo();
            let works = self.production_first_works(g, pid);
            let mut best: Option<(f64, u32, Item)> = None;
            let mut offer = |back: f64, cid: u32, item: Item| {
                if back <= knobs().gold && best.as_ref().is_none_or(|(old, ..)| back < *old - 1e-9)
                {
                    best = Some((back, cid, item));
                }
            };
            for cid in &cities {
                for (building, spec) in &g.rules.buildings {
                    let item = Item::Building {
                        building: *building,
                    };
                    if spec.wonder
                        || g.cities[cid].queue.first() == Some(&item)
                        || !g.can_produce(pid, *cid, &item)
                        || g.purchase_is_blocked(*cid, &item)
                    {
                        continue;
                    }
                    let Some(price) = g.building_purchase_cost(pid, *cid, building, "gold") else {
                        continue;
                    };
                    if price > purse {
                        continue;
                    }
                    if let Some((gain, _)) =
                        self.production_first_return(g, pid, *cid, &item, &works)
                    {
                        offer(0.25 * price / gain, *cid, item);
                    }
                }
            }
            let jobs = self.production_first_jobs(g, pid);
            let cover = BasicAi::builder_charge_cover(g, pid).max(0) as usize;
            let charges = g.builder_charges(pid).max(1) as usize;
            let gain: f64 = jobs.iter().skip(cover).take(charges).sum();
            if gain > 0.0 {
                for cid in &cities {
                    if g.can_produce(pid, *cid, &builder) && !g.purchase_is_blocked(*cid, &builder)
                    {
                        if let Some(price) = g.unit_purchase_cost(pid, *cid, "builder", "gold") {
                            if price <= purse {
                                offer(0.25 * price / gain, *cid, builder.clone());
                            }
                        }
                    }
                }
            }
            best
        };
        let Some((_, city, item)) = choice else {
            return;
        };
        let order = match item {
            Item::Building { building } => Action::BuyBuilding {
                city,
                building,
                currency: "gold".into(),
            },
            _ => Action::Buy {
                formation: 0,
                city,
                unit: crate::name!("builder"),
                currency: "gold".into(),
            },
        };
        let _ = g.apply(pid, &order);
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

    /// The empire's Factories and plants, by the tile they reach from.
    fn production_first_works(&self, g: &Game, pid: usize) -> Works {
        let mut works = Works::default();
        let fuelled = |fuel: &str| g.strategic_stockpile(pid, Name::new(fuel)) >= 1.0;
        for cid in g.player_city_ids(pid) {
            let city = &g.cities[&cid];
            works.cities.push((cid, city.pos));
            let Some(zone) = Self::production_first_zone(g, city) else {
                continue;
            };
            for building in &city.buildings {
                match g.rules.buildings[building]
                    .replaces
                    .unwrap_or(*building)
                    .as_str()
                {
                    "factory" => works.factories.push((zone, g.city_is_powered(city))),
                    "coal_power_plant" if fuelled("coal") => works.plants.push(zone),
                    "oil_power_plant" if fuelled("oil") => works.plants.push(zone),
                    "nuclear_power_plant" if fuelled("uranium") => works.plants.push(zone),
                    _ => {}
                }
            }
        }
        works
    }

    /// Where `city`'s Industrial Zone stands.
    fn production_first_zone(g: &Game, city: &crate::game::City) -> Option<Pos> {
        city.districts
            .iter()
            .find(|(name, _)| g.district_family(**name) == "industrial_zone")
            .map(|(_, pos)| *pos)
    }

    /// Yield, in Production, that `more` Amenities would free in `cid`.
    fn production_first_cheer(&self, g: &Game, cid: u32, more: f64) -> f64 {
        let city = &g.cities[&cid];
        let now = g.city_amenity_surplus(city);
        let factor = |surplus: i64| match surplus {
            5.. => 1.2,
            3..=4 => 1.1,
            0..=2 => 1.0,
            -2..=-1 => 0.9,
            -4..=-3 => 0.8,
            -6..=-5 => 0.7,
            _ => 0.6,
        };
        let mut yields = g.city_yields(cid);
        // Food carries the growth factor instead; count it at the same rate.
        yields.food = 0.0;
        worth(yields) * (factor(now + more as i64) / factor(now) - 1.0)
    }

    /// What `item` adds a turn once it stands, in Production, and what it
    /// still costs (with the building that makes a district pay).
    fn production_first_return(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        item: &Item,
        works: &Works,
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
            Item::Wonder { wonder, .. } if knobs().won > 0.0 => {
                let spec = &g.rules.buildings[wonder];
                let gain = match wonder.as_str() {
                    "colosseum" => works
                        .cities
                        .iter()
                        .filter(|(_, pos)| g.wdist(*pos, city.pos) <= 6)
                        .map(|(near, _)| self.production_first_cheer(g, *near, 2.0) + 0.3)
                        .sum::<f64>(),
                    "pyramids" => 6.0,
                    "ruhr_valley" => 0.2 * g.city_yields(cid).production + 4.0,
                    "temple_artemis" => 3.5,
                    _ => return None,
                };
                if cost > 12.0 * g.city_yields(cid).production {
                    return None;
                }
                (gain + worth(spec.yields)) * knobs().won
            }
            Item::Building { building } => {
                let spec = &g.rules.buildings[building];
                if spec.wonder {
                    return None;
                }
                let mut y = spec.yields;
                let mut gain = 0.0;
                match spec.replaces.unwrap_or(*building).as_str() {
                    "factory" => {
                        let zone = Self::production_first_zone(g, city)?;
                        let full = spec
                            .effects
                            .get("powered_production")
                            .copied()
                            .unwrap_or(0.0);
                        let lit = works.plants.iter().any(|at| g.wdist(*at, city.pos) <= 6);
                        let after = y.production + if lit { full } else { 0.0 };
                        gain += works
                            .cities
                            .iter()
                            .filter(|(_, pos)| g.wdist(zone, *pos) <= 6)
                            .map(|(_, pos)| (after - works.supplied(g, *pos)).max(0.0))
                            .sum::<f64>();
                        y.production = 0.0;
                    }
                    "coal_power_plant" | "oil_power_plant" | "nuclear_power_plant" => {
                        let zone = Self::production_first_zone(g, city)?;
                        let fuel = match building.as_str() {
                            "oil_power_plant" => "oil",
                            "nuclear_power_plant" => "uranium",
                            _ => "coal",
                        };
                        if g.strategic_stockpile(pid, Name::new(fuel)) < 2.0 {
                            return None;
                        }
                        gain += works
                            .cities
                            .iter()
                            .filter(|(_, pos)| {
                                works.supplied(g, *pos) == 3.0
                                    && works.factories.iter().any(|(at, _)| {
                                        g.wdist(*at, *pos) <= 6 && g.wdist(*at, zone) <= 6
                                    })
                            })
                            .count() as f64
                            * 3.0;
                        if spec
                            .effects
                            .contains_key("production_equal_industrial_adjacency")
                        {
                            let (name, pos) = city
                                .districts
                                .iter()
                                .find(|(name, _)| g.district_family(**name) == "industrial_zone")?;
                            gain += g.district_yields(name, *pos).production;
                        }
                    }
                    "water_mill" => gain += 0.5,
                    "market" | "lighthouse" => gain += 3.0,
                    _ => {}
                }
                gain += worth(y);
                if spec.amenity > 0.0 {
                    gain += self.production_first_cheer(g, cid, spec.amenity);
                }
                if spec.housing > 0.0 && room < 2.0 {
                    gain += spec.housing.min(3.0);
                }
                gain
            }
            Item::District { district, pos } => {
                let y = g.district_site_yields(*district, *pos);
                match g.district_family(*district).as_str() {
                    "industrial_zone" => return Some((worth(y) + 4.0, cost + price("workshop"))),
                    "campus" => return Some((worth(y) + 1.2, cost + price("library"))),
                    "commercial_hub" => {
                        return Some((worth(y) + 3.9, cost + price("market") + 20.0))
                    }
                    "harbor" => return Some((worth(y) + 3.5, cost + price("lighthouse") + 20.0)),
                    "entertainment_complex" => {
                        return Some((
                            self.production_first_cheer(g, cid, 3.0),
                            cost + price("arena"),
                        ))
                    }
                    "aqueduct" if room < 2.0 => 3.0,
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
        let counts = self.counts(g, pid);
        let n_cities = g.player_city_ids(pid).len();
        for cid in g.player_city_ids(pid) {
            if !self.production_first_city_free(g, pid, cid, plan)
                || (knobs().sdu > 0.0
                    && self
                        .base
                        .settler_due(g, pid, cid, n_cities, counts.settlers))
            {
                continue;
            }
            let choice = {
                let _memo = g.query_memo();
                let works = self.production_first_works(g, pid);
                let made = g.city_yields(cid).production.max(1.0);
                g.producible_items(pid, cid)
                    .into_iter()
                    .filter_map(|item| {
                        let (gain, cost) =
                            self.production_first_return(g, pid, cid, &item, &works)?;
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
        let knows = |tech: &str| g.players[pid].techs.contains(&Name::new(tech));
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
            // The rest wait for the ordinary order to reach the named step.
            9 if knows("education") => &["industrialization"],
            10 if knows("apprenticeship") => &["industrialization"],
            11 if knows("education") => &["apprenticeship", "industrialization", "steam_power"],
            12 if knows("construction") => &["apprenticeship", "education", "industrialization"],
            13 if knows("currency") => &["apprenticeship", "education", "industrialization"],
            14 if knows("education") => &["industrialization", "steam_power", "electricity"],
            16 if !knows("mining") => &["mining"],
            16 if knows("education") => &["industrialization"],
            15 if knows("education") => &["industrialization", "chemistry"],
            9..=16 => return None,
            _ => &["mining", "apprenticeship", "construction"],
        };
        path.iter()
            .copied()
            .find(|tech| !g.players[pid].techs.contains(&Name::new(tech)))
    }
}
