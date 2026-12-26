//! Siege: the plan's target city and the campaign's, or an arena's flag.

use super::super::super::siege_train::SiegeStage;
use super::*;
#[allow(unused_imports)]
use crate::chipcheck::{ChipCmp as _, PlatMath as _};

impl AdvancedAi {
    /// The Siege rows in order, each behind the one before it, and where the
    /// cities stand whose row is left out this assessment: those still cover
    /// their neighbourhood against Destroy rows.
    pub(super) fn siege_rows(&mut self, survey: &Survey) -> (Vec<Objective>, Vec<Pos>) {
        let &Survey {
            g, pid, plan, pool, ..
        } = survey;
        let mut cities = self.siege_cities(survey);
        let rates = self.order_on_the_forecast(survey, &mut cities);
        let walls_hold = self.siege_waits_for_our_walls(survey, &cities);
        // `recovery-holds-the-muster`: under Recovery (or within a few turns
        // of it) a siege the train has not invested raises no row. False
        // with the gene off. See `advanced/recovery_holds_the_muster.rs`.
        let recovery_hold = self.recovery_muster_held(g, plan);
        cities.retain(|cid| {
            g.cities
                .get(cid)
                .is_some_and(|city| city.owner != pid && g.is_at_war(pid, city.owner))
        });
        if recovery_hold && !walls_hold {
            self.journal_the_recovery_hold(g, &cities);
        }
        let mut rows: Vec<Objective> = Vec::new();
        let mut stood_down = Vec::new();
        for cid in cities {
            let city = &g.cities[&cid];
            if walls_hold
                || (recovery_hold && self.recovery_holds_the_siege(g, cid))
                // `outclassed-siege-stands-down`. False with the gene off.
                || self.siege_stands_down(g, pid, cid, pool)
                // `siege-goes-on-the-forecast`: a hopeless siege stands down
                // the same way. False with the gene off.
                || self.forecast_stood_down_at(g, city.pos)
                // `futile-siege-stands-down`: a staging siege that takes
                // nothing off an outmatching owner's city. False with the
                // gene off.
                || self.futile_siege_stood_down(g, pid, cid)
            {
                stood_down.push(city.pos);
                continue;
            }
            let mut requirement = self.siege_requirement(g, pid, cid);
            // `breakers-match-the-walls`: the campaign target's walls ask the
            // guns that breach and take it at our best gun's blow.
            if self.breakers_match_the_walls && plan.target_city == Some(cid) {
                requirement.siege = self.breakers_match_the_row(g, pid, cid, requirement.siege);
            }
            // `siege-goes-on-the-forecast`: a row whose score is value x P /
            // expected turns (`score` divides by `NO_DEADLINE_HORIZON`).
            let value = survey.city_value(cid);
            let value = rates
                .get(&cid)
                .map_or(value, |rate| value * rate * NO_DEADLINE_HORIZON);
            rows.push(Objective {
                requirement,
                state: self.siege_state(cid),
                depends_on: rows.last().map(|row| row.key),
                sea: BasicAi::city_is_coastal(g, cid),
                ..Objective::new(
                    ObjectiveKind::Siege,
                    ObjectiveKey::Siege(cid),
                    city.pos,
                    value,
                    city.name.clone(),
                )
            });
        }
        (rows, stood_down)
    }

    /// The plan's target city, the campaign's cities in order, and on an
    /// arena every city of the enemy's.
    fn siege_cities(&self, survey: &Survey) -> Vec<u32> {
        let &Survey { g, pid, plan, .. } = survey;
        let mut cities: Vec<u32> = Vec::new();
        if let Some(target) = plan.target_city {
            // `city-campaign-3`: one objective per war, and none in a war
            // that reads no-go. `false` with the gene off. See
            // `advanced/city_campaign.rs`.
            if self.campaign_withholds_the_siege(g, pid, target) {
                think!(self.journal(), Military, Detail,
                "No Siege row on {}", g.cities[&target].name;
                "city-campaign-3: {} — the army holds rather than walk into the walls a unit at a time",
                if self.campaign.as_ref().is_some_and(|campaign| campaign.target == g.cities[&target].owner) {
                    "the campaign takes another city of theirs first, everything at once"
                } else {
                    "no city of theirs is one the field army can take and hold"
                });
            } else {
                cities.push(target);
            }
        }
        let mut also = |more: Vec<u32>| {
            for cid in more {
                if !cities.contains(&cid) {
                    cities.push(cid);
                }
            }
        };
        if self.city_campaign_stands(g, pid) {
            if let Some(campaign) = self.campaign.as_ref() {
                also(campaign.cities.clone());
            }
        }
        if g.is_arena() {
            // An arena poses at most a city or two, and the fight is over it.
            let mut theirs: Vec<u32> = g
                .cities
                .values()
                .filter(|city| city.owner != pid && g.is_at_war(pid, city.owner))
                .map(|city| city.id)
                .collect();
            theirs.sort_unstable();
            also(theirs);
        }
        cities
    }

    /// `siege-goes-on-the-forecast`: Siege rows rank by value x P /
    /// expected turns, read with the board's pool. The cities are put in
    /// that order first, since each Siege row depends on the one before
    /// it. Returns the captures a turn it read, none with the gene off. See
    /// `advanced/assault_forecast.rs`.
    fn order_on_the_forecast(&self, survey: &Survey, cities: &mut [u32]) -> BTreeMap<u32, f64> {
        let &Survey { g, pid, pool, .. } = survey;
        if !self.siege_goes_on_the_forecast || g.is_arena() {
            return BTreeMap::new();
        }
        let rates: BTreeMap<u32, f64> = cities
            .iter()
            .filter_map(|cid| Some((*cid, self.forecast_siege_rate(g, pid, *cid, pool)?)))
            .collect();
        let weight = |cid: &u32| {
            rates
                .get(cid)
                .map_or(0.0, |rate| survey.city_value(*cid) * rate)
        };
        cities.sort_by_shared(|a, b| weight(b).chip_cmp(&weight(a)));
        if !rates.is_empty() {
            let read: Vec<String> = cities
                .iter()
                .filter_map(|cid| {
                    let (name, value) = (&g.cities[cid].name, survey.city_value(*cid));
                    Some(format!("{name} {:.2} a turn x {value:.0}", rates.get(cid)?))
                })
                .collect();
            think!(self.journal(), Military, Detail,
                "Siege rows rank on the forecast";
                "siege-goes-on-the-forecast: captures a turn x value: {}", read.join(", "));
        }
        rates
    }

    /// `siege-at-the-walls-dies-first`: while a gun or a taker stands at
    /// our walls, outside a Conquest plan, no Siege row is raised and the
    /// army stays to kill it. False with the gene off. See
    /// `advanced/siege_at_the_walls_dies_first.rs`.
    fn siege_waits_for_our_walls(&self, survey: &Survey, cities: &[u32]) -> bool {
        let &Survey {
            g,
            pid,
            plan,
            visible,
            ..
        } = survey;
        let waits = self.siege_at_the_walls_dies_first
            && !g.is_arena()
            && plan.strategy != GrandStrategy::Conquest
            && g.units.values().any(|unit| {
                self.observed(g, pid, visible, unit)
                    && self.wall_threat_scale(g, pid, unit.id) > 0.0
            });
        if waits && !cities.is_empty() {
            think!(self.journal(), Military, Decision,
                "Siege rows stand down: a gun or a taker stands at our walls";
                "siege-at-the-walls-dies-first: {} Siege row(s) held while it lives; the army stays home",
                cities.len());
        }
        waits
    }

    fn journal_the_recovery_hold(&self, g: &Game, cities: &[u32]) {
        let held: Vec<&str> = cities
            .iter()
            .filter(|cid| self.recovery_holds_the_siege(g, **cid))
            .map(|cid| g.cities[cid].name.as_str())
            .collect();
        if !held.is_empty() {
            think!(self.journal(), Military, Decision,
                "Siege rows stand down: losing ground at home";
                "recovery-holds-the-muster: no muster for {} while the plan reads Recovery; the army stays home",
                held.join(", "));
        }
    }

    /// The siege train's stage for the city, when that gene runs the siege.
    fn siege_state(&self, cid: u32) -> RowState {
        if !self.siege_train_on() {
            return RowState::Open;
        }
        match self.sieges.get(&cid).map(|siege| siege.stage) {
            Some(SiegeStage::Stage) => RowState::Staging,
            Some(SiegeStage::Invest) => RowState::Investing,
            Some(SiegeStage::Reduce) => RowState::Reducing,
            Some(SiegeStage::Take) => RowState::Taking,
            Some(SiegeStage::Hold) => RowState::Held,
            None => RowState::Open,
        }
    }

    /// The Siege requirement: the campaign's own bill for the city, times
    /// [`SIEGE_MARGIN`], a melee taker, and siege if the city has walls.
    pub(in crate::ai::advanced) fn siege_requirement(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
    ) -> ForceNeed {
        let city = &g.cities[&cid];
        let owner = city.owner;
        let appraisal = self.appraise_neighbour(g, pid, owner).unwrap_or_else(|| {
            let mine = g.player_city_ids(pid);
            let distance = mine
                .iter()
                .map(|ours| g.wdist(g.cities[ours].pos, city.pos))
                .min()
                .unwrap_or(0);
            NeighbourAppraisal {
                rival: owner,
                power_ratio: g.military_power(pid) / g.military_power(owner).max(1.0),
                tech_lead: g.players[pid].techs.len() as i64
                    - g.players
                        .get(owner)
                        .map_or(0, |player| player.techs.len() as i64),
                distance,
            }
        });
        let army = self.campaign_field_army(g, pid);
        let average_body = if army.is_empty() {
            DEFAULT_BODY_STRENGTH
        } else {
            Self::campaign_strength_of(g, &army) / army.len() as f64
        };
        let bill = self.campaign_city_requirement(g, pid, cid, &appraisal, average_body);
        ForceNeed {
            strength: bill.strength * SIEGE_MARGIN,
            melee: 1,
            ranged: 0,
            siege: if self.siege_needs_a_breaker {
                breaker_guns_wanted(city)
            } else {
                usize::from(city.wall_hp > 0)
            },
            bodies: 0,
        }
    }
}

/// The arena's flag.
pub(super) fn flag_row(survey: &Survey) -> Option<Objective> {
    let g = survey.g;
    let from = survey.pool.first().map_or((0, 0), |uid| g.units[uid].pos);
    let flag = g.arena_enemy_flag(survey.pid, from)?;
    Some(Objective {
        requirement: ForceNeed {
            melee: 1,
            ..ForceNeed::default()
        },
        ..Objective::new(
            ObjectiveKind::Siege,
            ObjectiveKey::Flag(flag),
            flag,
            1_000.0,
            "the flag".to_string(),
        )
    })
}

/// `siege-needs-a-breaker`: the siege guns a Siege row asks for against a
/// city's standing walls — one a hundred points, at least one and at most
/// [`BREAKER_GUNS_MAX`]. One gun before Medieval Walls is the one target the
/// city strikes every turn it stands at range: live King
/// civvis-20261003T135713Z's one assigned Bombard spent ten of Kwadukuza's
/// turns healing while the two built after it waited in the Reserve.
pub(in crate::ai::advanced) fn breaker_guns_wanted(city: &City) -> usize {
    if city.wall_hp <= 0 {
        return 0;
    }
    (city.wall_hp as usize)
        .div_ceil(100)
        .clamp(1, BREAKER_GUNS_MAX)
}
