//! Defend and Relieve: our cities under pressure.

use super::*;

impl AdvancedAi {
    /// Read every city's hit points against the last sample, for the turns it
    /// has left at the damage it is taking.
    pub(super) fn note_city_health(&mut self, survey: &Survey) {
        let g = survey.g;
        let board = &mut self.objective_board_state;
        for (cid, _) in &survey.cities {
            let city = &g.cities[cid];
            let sample = CityHealthReading {
                turn: g.turn,
                center: city.hp.max(0),
                walls: city.wall_hp.max(0),
                native_wall_capacity: g.observed_city_max_wall_hp.get(cid).copied(),
            };
            let rate = board
                .city_health
                .insert(*cid, sample)
                .map_or(0.0, |prior| sample.damage_since(prior));
            if rate > 0.0 {
                board.damage_rate.insert(*cid, rate);
            } else if city.last_attacked == 0 || g.turn.saturating_sub(city.last_attacked) > 3 {
                board.damage_rate.remove(cid);
            }
        }
    }

    /// Every city under pressure, and what those near it cannot supply.
    pub(super) fn defend_rows(
        &self,
        survey: &Survey,
        screened_capital: Option<u32>,
    ) -> Vec<Objective> {
        // `duel-capital-keeps-the-guard`: in a duel our original capital
        // keeps its row every turn. `None` with the gene off.
        let duel_guard = self.duel_capital_guard(survey.g, survey.pid);
        let mut rows = Vec::new();
        for (cid, _) in &survey.cities {
            let screened = screened_capital == Some(*cid);
            let guarded = duel_guard == Some(*cid);
            if let Some(defend) = self.defend_row(survey, *cid, screened, guarded) {
                let relieve = relieve_row(survey, *cid, &defend);
                rows.push(defend);
                rows.extend(relieve);
            }
        }
        rows
    }

    fn defend_row(
        &self,
        survey: &Survey,
        cid: u32,
        screened: bool,
        guarded: bool,
    ) -> Option<Objective> {
        let &Survey {
            g,
            pid,
            plan,
            visible,
            ..
        } = survey;
        let city = &g.cities[&cid];
        let pressed = Self::city_pressure_with_visibility(g, pid, cid, visible) >= BASTION_PRESSURE();
        // `capital-defense-holds`: a damaged city with a hostile beside it
        // keeps its row through the pressure gate, and a capital we hold
        // with a hostile beside it, damaged or pressed, is an urgent
        // Defend. Damage counts the walls: a walled city keeps its hit
        // points whole until they fall. All three read false when off.
        let adjacent_contact =
            self.capital_defense_holds && self.capital_defense_contact(g, pid, city.pos, visible);
        let damaged = self.capital_defense_holds
            && (city.hp < CITY_MAX_HP() || city.wall_hp < g.city_max_wall_hp(city));
        let contact = adjacent_contact
            || (damaged && self.native_recovery_capital_contact(g, pid, plan, cid, visible));
        let breached_capital = Self::native_breached_capital_has_taker(g, pid, cid);
        if !(pressed || (contact && damaged) || screened || breached_capital || guarded) {
            return None;
        }
        let capital_under_attack = city.is_capital && contact && (damaged || pressed);
        let hostile = self.hostile_strength_near(g, pid, city.pos, THREAT_RELIEF_RADIUS(), visible);
        // `capital-defense-holds`: a damaged city answers for only the
        // share of its strength its hit points still hold. Bogota at 20
        // of 200 subtracted its full strength and asked for 24, two
        // bodies, where at turns 38-39 it had asked for 50-56.
        let own_strength = if damaged {
            g.city_strength(cid) * f64::from(city.hp.max(0)) / f64::from(CITY_MAX_HP())
        } else {
            g.city_strength(cid)
        };
        let mut deadline = self.defend_deadline(survey, cid);
        if screened {
            deadline = deadline.min(2);
        }
        // A capture attempt can end the game on the next enemy turn
        // even when the recorded bombardment trend just slowed down.
        if breached_capital {
            deadline = 1;
        }
        Some(Objective {
            requirement: ForceNeed {
                strength: (hostile * DEFEND_MARGIN() - own_strength).max(0.0),
                melee: 1,
                ranged: usize::from(guarded),
                siege: 0,
                bodies: if guarded {
                    Self::duel_capital_guard_bodies(survey.pool.len())
                } else {
                    0
                },
            },
            deadline: Some(deadline),
            urgent: breached_capital || capital_under_attack || screened,
            ..Objective::new(
                ObjectiveKind::Defend,
                ObjectiveKey::Defend(cid),
                city.pos,
                survey.city_value(cid),
                city.name.clone(),
            )
        })
    }

    /// The turns until the city falls at the damage it is taking or, not yet
    /// hit, until the nearest hostile reaches it.
    fn defend_deadline(&self, survey: &Survey, cid: u32) -> u32 {
        let board = &self.objective_board_state;
        if let Some(rate) = board.damage_rate.get(&cid).filter(|rate| **rate > 0.0) {
            let health = f64::from(board.city_health[&cid].combined());
            return ((health / rate).ceil() as u32).max(DEFEND_DEADLINE_FLOOR());
        }
        let at = survey.g.cities[&cid].pos;
        self.hostiles_near(
            survey.g,
            survey.pid,
            at,
            THREAT_RELIEF_RADIUS(),
            survey.visible,
        )
        .map(|unit| survey.g.wdist(unit.pos, at))
        .min()
        .map_or(THREAT_RELIEF_RADIUS() as u32, |distance| {
            turns_to_close(distance).max(DEFEND_DEADLINE_FLOOR())
        })
    }
}

/// Relieve: what the units within reach of the city cannot supply.
fn relieve_row(survey: &Survey, cid: u32, defend: &Objective) -> Option<Objective> {
    let g = survey.g;
    let local: f64 = survey
        .pool
        .iter()
        .filter(|uid| g.wdist(g.units[uid].pos, defend.at) <= THREAT_RELIEF_RADIUS())
        .map(|uid| UnitFacts::of(g, *uid).strength)
        .sum();
    let relief = defend.requirement.strength - local;
    (relief > 0.0).then(|| Objective {
        requirement: ForceNeed {
            strength: relief,
            ..ForceNeed::default()
        },
        deadline: defend.deadline,
        depends_on: Some(defend.key),
        ..Objective::new(
            ObjectiveKind::Relieve,
            ObjectiveKey::Relieve(cid),
            defend.at,
            defend.value,
            defend.label.clone(),
        )
    })
}
