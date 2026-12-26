//! Which units serve which row: the task forces, raised and filled in rank
//! order.

use super::*;
#[allow(unused_imports)]
use crate::chipcheck::{ChipCmp as _, PlatMath as _};

const DOMAINS: [ForceDomain; 2] = [ForceDomain::Land, ForceDomain::Sea];

/// The task forces while they are being filled, and the force each unit
/// stands in.
pub(super) struct Roster<'a> {
    g: &'a Game,
    /// The board, ranked.
    rows: &'a [Objective],
    /// Every unit the board may send.
    facts: &'a BTreeMap<u32, UnitFacts>,
    pub(super) forces: Vec<TaskForce>,
    /// By unit, an index into `forces`.
    post: BTreeMap<u32, usize>,
    pub(super) next_id: u32,
}

impl<'a> Roster<'a> {
    /// Last turn's forces, less the dead and the departed, each matched to a
    /// row: by key, a Destroy by where it was aimed, the Reserve always. A
    /// force whose row is gone dissolves.
    fn resume(
        g: &'a Game,
        rows: &'a [Objective],
        facts: &'a BTreeMap<u32, UnitFacts>,
        mut forces: Vec<TaskForce>,
        next_id: u32,
    ) -> Self {
        let mut taken: BTreeSet<(ObjectiveKey, bool)> = BTreeSet::new();
        for force in &mut forces {
            force.units.retain(|uid| facts.contains_key(uid));
            if force.objective_key == ObjectiveKey::Reserve {
                continue;
            }
            let sea = force.domain == ForceDomain::Sea;
            let open = |row: &&Objective| !taken.contains(&(row.key, sea));
            let row = rows
                .iter()
                .filter(open)
                .find(|row| row.key == force.objective_key)
                .or_else(|| {
                    if !matches!(force.objective_key, ObjectiveKey::Destroy(_)) {
                        return None;
                    }
                    rows.iter()
                        .filter(open)
                        .filter(|row| matches!(row.key, ObjectiveKey::Destroy(_)))
                        .filter(|row| g.wdist(row.at, force.aimed_at) <= DESTROY_REKEY_RADIUS)
                        .min_by_key(|row| (g.wdist(row.at, force.aimed_at), row.key))
                });
            match row {
                Some(row) => {
                    taken.insert((row.key, sea));
                    force.objective_key = row.key;
                }
                None => force.units.clear(),
            }
        }
        forces.retain(|force| {
            !force.units.is_empty() || force.objective_key == ObjectiveKey::Reserve
        });
        let post = forces
            .iter()
            .enumerate()
            .flat_map(|(index, force)| force.units.iter().map(move |uid| (*uid, index)))
            .collect();
        Roster {
            g,
            rows,
            facts,
            forces,
            post,
            next_id,
        }
    }

    fn force_for(&self, key: ObjectiveKey, domain: ForceDomain) -> Option<usize> {
        self.forces
            .iter()
            .position(|force| force.objective_key == key && force.domain == domain)
    }

    /// A new force, still empty.
    fn raise(
        &mut self,
        key: ObjectiveKey,
        domain: ForceDomain,
        at: Pos,
        posture: ForcePosture,
    ) -> usize {
        self.forces.push(TaskForce {
            id: self.next_id,
            objective_key: key,
            domain,
            units: Vec::new(),
            rally: at,
            doctrine_state: posture,
            aimed_at: at,
            formed: self.g.turn,
        });
        self.next_id += 1;
        self.forces.len() - 1
    }

    /// Move a unit out of the force it stands in and into another.
    fn join(&mut self, uid: u32, index: usize) {
        if let Some(left) = self.post.insert(uid, index) {
            if left == index {
                return;
            }
            self.forces[left].units.retain(|other| *other != uid);
        }
        self.forces[index].units.push(uid);
    }

    /// Whether a unit serves no row: it stands nowhere, or in the Reserve.
    fn is_spare(&self, uid: u32) -> bool {
        self.post
            .get(&uid)
            .is_none_or(|index| self.forces[*index].objective_key == ObjectiveKey::Reserve)
    }

    fn strength_of(&self, force: &TaskForce) -> ForceNeed {
        let mut have = ForceNeed::default();
        for unit in force.units.iter().filter_map(|uid| self.facts.get(uid)) {
            have.add(unit);
        }
        have
    }

    /// What the row's force of one domain leaves unmet.
    fn unmet(&self, row: &Objective, domain: ForceDomain) -> ForceNeed {
        let have = self
            .force_for(row.key, domain)
            .map_or(ForceNeed::default(), |index| {
                self.strength_of(&self.forces[index])
            });
        row.requirement.unmet(&have)
    }

    /// What sending the unit to the row of this rank is worth: what it adds
    /// to the unmet need a turn of travel, less for every turn it comes late.
    /// `None` when it adds nothing, stands there already, or does more where
    /// it stands.
    fn bid(&self, uid: u32, rank: usize, domain: ForceDomain, unmet: &ForceNeed) -> Option<f64> {
        let (g, row, unit) = (self.g, &self.rows[rank], &self.facts[&uid]);
        let here = unit.contribution(unmet);
        if here <= 0.0 {
            return None;
        }
        let stop = match row.kind {
            ObjectiveKind::Defend | ObjectiveKind::Relieve => 2,
            ObjectiveKind::Siege => 3,
            _ => 1,
        };
        let travel = unit.travel_turns(g, row.at, stop);
        let late = row
            .deadline
            .map_or(0, |deadline| travel.saturating_sub(deadline));
        let arrival = LATE_FACTOR.powi(late as i32);
        let bid = here * arrival / (1.0 + f64::from(travel));
        let Some(there) = self.post.get(&uid).map(|index| &self.forces[*index]) else {
            return Some(bid);
        };
        if there.objective_key == ObjectiveKey::Reserve {
            return Some(bid);
        }
        if there.objective_key == row.key && there.domain == domain {
            return None;
        }
        // What the unit is worth where it stands: its contribution to what
        // its row would lack without it.
        let rank_there = self
            .rows
            .iter()
            .position(|other| other.key == there.objective_key);
        let need_there =
            rank_there.map_or(ForceNeed::default(), |rank| self.rows[rank].requirement);
        let mut have_there = self.strength_of(there);
        have_there.remove(unit);
        let contribution_there = unit.contribution(&need_there.unmet(&have_there));
        let travel_there = unit.travel_turns(g, there.aimed_at, 1);
        let worth_there = contribution_there / (1.0 + f64::from(travel_there));
        // Urgency may bypass reassignment hysteresis, but cannot take needed
        // defenders from a higher-ranked objective.
        let needed_higher =
            contribution_there > 0.0 && rank_there.is_some_and(|there| there < rank);
        let settled = !row.urgent && bid < HYSTERESIS_GAIN * worth_there;
        (!needed_higher && !settled).then_some(bid)
    }

    /// On an arena nothing is coming and there is nothing to hold, so the
    /// army is one force per domain, aimed at the top-ranked row — the
    /// shipped layer's own one-group doctrine, with the board choosing the
    /// objective. `central_position` found the alternative: two hostile
    /// bodies, two Destroy rows, and an army split between them lost 184 a
    /// seed against the one that struck the nearer body with everything.
    /// `false` when no force of this domain has a unit yet.
    fn gather(&mut self, domain: ForceDomain) -> bool {
        let leader = (0..self.forces.len())
            .filter(|index| {
                let force = &self.forces[*index];
                force.domain == domain && !force.units.is_empty()
            })
            .min_by_key(|index| {
                let force = &self.forces[*index];
                let rank = self
                    .rows
                    .iter()
                    .position(|row| row.key == force.objective_key);
                (rank.unwrap_or(usize::MAX), force.id)
            });
        let Some(leader) = leader else {
            return false;
        };
        let mut army: Vec<u32> = self
            .forces
            .iter()
            .filter(|force| force.domain == domain)
            .flat_map(|force| force.units.iter().copied())
            .collect();
        army.extend(self.leftovers(domain));
        for uid in army {
            self.join(uid, leader);
        }
        true
    }

    /// The units of a domain that no row took.
    ///
    /// ⚠ Last turn's Reserve members still stand in the Reserve, which is
    /// rewritten from these. Counting them as taken dropped them from every
    /// force: live King civvis-20261001T080758Z's Reserve alternated
    /// [36, 37, 39, 41, 42] and [38, 40] every turn (turns 32-36), and the
    /// dropped units drifted with no orders while the opening's force never
    /// gathered.
    fn leftovers(&self, domain: ForceDomain) -> Vec<u32> {
        let reserve = self.force_for(ObjectiveKey::Reserve, domain);
        self.facts
            .iter()
            .filter(|(uid, unit)| {
                unit.domain == domain
                    && self
                        .post
                        .get(uid)
                        .is_none_or(|index| Some(*index) == reserve)
            })
            .map(|(uid, _)| *uid)
            .collect()
    }

    fn fill_the_reserve(&mut self, domain: ForceDomain, at: Pos) {
        let units = self.leftovers(domain);
        let index = match self.force_for(ObjectiveKey::Reserve, domain) {
            Some(index) => index,
            None if units.is_empty() => return,
            None => self.raise(ObjectiveKey::Reserve, domain, at, ForcePosture::Hold),
        };
        let reserve = &mut self.forces[index];
        reserve.units = units;
        reserve.aimed_at = at;
        reserve.rally = at;
    }

    /// `siege-needs-a-breaker`: every free Battering Ram and Siege Tower
    /// whose effect works on the city of the top-ranked Siege row with walls
    /// a melee blow cannot open joins that row's land force, if it has one.
    ///
    /// A ram or tower is no body by strength, so it never met a row's need
    /// and never counted as surplus: it waited in the Reserve while a siege
    /// against the walls it opens went without it (live King
    /// civvis-20261003T135713Z, Kwadukuza's Medieval Walls).
    fn breach_support_joins_the_siege(&mut self) {
        let g = self.g;
        let Some((key, cid)) = self.rows.iter().find_map(|row| match row.key {
            ObjectiveKey::Siege(cid) if row.kind == ObjectiveKind::Siege && row.land => {
                let city = g.cities.get(&cid)?;
                let max = g.city_max_wall_hp(city);
                (max > 0
                    && f64::from(city.wall_hp)
                        > super::super::siege_train::MELEE_WALL_FRACTION * f64::from(max))
                .then_some((row.key, cid))
            }
            _ => None,
        }) else {
            return;
        };
        let Some(index) = self.force_for(key, ForceDomain::Land) else {
            return;
        };
        // A ram or tower works only for a melee or anti-cavalry blow; a
        // force with no such member would march it to the walls alone.
        let users = self.forces[index].units.iter().any(|uid| {
            g.units.get(uid).is_some_and(|unit| {
                crate::ai::siege_support::eligible_attacker(&g.rules.units[unit.kind])
            })
        });
        if !users {
            return;
        }
        for (uid, facts) in self.facts {
            let unit = &g.units[uid];
            if facts.domain == ForceDomain::Land
                && matches!(unit.kind.as_str(), "battering_ram" | "siege_tower")
                && unit.linked_to.is_none()
                && g.city_allows_siege_support(cid, unit.kind.as_str())
                && self.is_spare(*uid)
            {
                self.join(*uid, index);
            }
        }
    }

    /// The row each unit's force serves.
    fn errands(forces: &[TaskForce]) -> BTreeMap<u32, ObjectiveKey> {
        forces
            .iter()
            .flat_map(|force| {
                force
                    .units
                    .iter()
                    .map(move |uid| (*uid, force.objective_key))
            })
            .collect()
    }

    /// What every row the forces leave short still lacks.
    pub(super) fn requisitions(&self, pid: usize) -> Vec<Requisition> {
        let g = self.g;
        let strengths: Vec<f64> = self
            .facts
            .values()
            .map(|unit| unit.strength)
            .filter(|strength| *strength > 0.0)
            .collect();
        let average_body = if strengths.is_empty() {
            DEFAULT_BODY_STRENGTH
        } else {
            strengths.iter().sum::<f64>() / strengths.len() as f64
        };
        let short = |row: &Objective| {
            let mut have = ForceNeed::default();
            for force in self
                .forces
                .iter()
                .filter(|force| force.objective_key == row.key)
            {
                have.combine(&self.strength_of(force));
            }
            let unmet = row.requirement.unmet(&have);
            if unmet.is_zero() {
                return None;
            }
            let counted = unmet.melee + unmet.ranged + unmet.siege + unmet.bodies;
            let by_strength = (unmet.strength / average_body.max(1.0)).ceil() as usize;
            Some(Requisition {
                kind: row.kind,
                count: counted.max(by_strength).max(1),
                by_turn: row.deadline.map(|deadline| g.turn + deadline),
                city: g
                    .player_city_ids(pid)
                    .into_iter()
                    .min_by_key(|cid| (g.wdist(g.cities[cid].pos, row.at), *cid)),
                unmet,
                have,
                sea_only: row.sea && !row.land,
                label: row.label.clone(),
            })
        };
        self.rows
            .iter()
            .filter(|row| row.wants_a_force())
            .filter_map(short)
            .collect()
    }
}

impl AdvancedAi {
    /// Serve the ranked rows from last turn's forces and the units at hand:
    /// the roster, and how many units changed row.
    pub(super) fn raise_forces<'a>(
        &mut self,
        g: &'a Game,
        pid: usize,
        rows: &'a [Objective],
        facts: &'a BTreeMap<u32, UnitFacts>,
    ) -> (Roster<'a>, u32) {
        let board = &mut self.objective_board_state;
        let last_turn = std::mem::take(&mut board.forces);
        let errands_before = Roster::errands(&last_turn);
        let mut roster = Roster::resume(g, rows, facts, last_turn, board.next_force_id.max(1));

        let duel_guard = self.duel_capital_guard(g, pid);
        for rank in 0..rows.len() {
            self.serve_row(&mut roster, rank, duel_guard);
        }
        // Every force re-aimed at its row.
        for force in &mut roster.forces {
            if let Some(row) = rows.iter().find(|row| row.key == force.objective_key) {
                force.aimed_at = row.at;
            }
        }
        let arena = g.is_arena();
        let reserve_at = self.reserve_tile(g, pid, rows);
        if !arena {
            self.surplus_joins_the_campaign(&mut roster, pid, reserve_at);
            if self.siege_needs_a_breaker {
                roster.breach_support_joins_the_siege();
            }
        }
        for domain in DOMAINS {
            if !(arena && roster.gather(domain)) {
                roster.fill_the_reserve(domain, reserve_at);
            }
        }

        roster.forces.retain(|force| !force.units.is_empty());
        for force in &mut roster.forces {
            force.units.sort_unstable();
        }
        roster.forces.sort_by_key_shared(|force| force.id);
        let reassigned = Roster::errands(&roster.forces)
            .iter()
            .filter(|(uid, key)| errands_before.get(uid).is_some_and(|before| before != *key))
            .count() as u32;
        (roster, reassigned)
    }

    /// Bring units to the row, the best bid first, until its need is met or
    /// nobody bids.
    fn serve_row(&self, roster: &mut Roster, rank: usize, duel_guard: Option<u32>) {
        let row = &roster.rows[rank];
        if !row.wants_a_force() {
            return;
        }
        for domain in DOMAINS {
            if !row.open_to(domain) {
                continue;
            }
            loop {
                let unmet = roster.unmet(row, domain);
                if unmet.is_zero() {
                    break;
                }
                let mut best: Option<(f64, u32)> = None;
                for (uid, unit) in roster.facts {
                    if unit.domain != domain || !self.may_serve(roster, *uid, unit, row, duel_guard)
                    {
                        continue;
                    }
                    let Some(bid) = roster.bid(*uid, rank, domain, &unmet) else {
                        continue;
                    };
                    if best.is_none_or(|(highest, _)| bid > highest) {
                        best = Some((bid, *uid));
                    }
                }
                let Some((_, uid)) = best else {
                    break;
                };
                let index = roster
                    .force_for(row.key, domain)
                    .unwrap_or_else(|| roster.raise(row.key, domain, row.at, ForcePosture::Muster));
                roster.join(uid, index);
                roster.forces[index].aimed_at = row.at;
            }
        }
    }

    /// Whether the row may ask for this unit at all.
    fn may_serve(
        &self,
        roster: &Roster,
        uid: u32,
        unit: &UnitFacts,
        row: &Objective,
        duel_guard: Option<u32>,
    ) -> bool {
        if row.kind == ObjectiveKind::Recon {
            return self.may_scout(uid, unit, row.key);
        }
        if unit.recon && row.requirement.strength > 0.0 && unit.strength < 15.0 {
            // A scout is not a body for a fight.
            return false;
        }
        let distance = roster.g.wdist(unit.pos, row.at);
        match row.kind {
            // `duel-capital-keeps-the-guard`: the guard calls its bodies home
            // from anywhere; the army far from the capital is the case it
            // answers.
            ObjectiveKind::Defend => {
                row.urgent
                    || distance <= THREAT_RELIEF_RADIUS
                    || duel_guard.is_some_and(|cid| row.key == ObjectiveKey::Defend(cid))
            }
            ObjectiveKind::Relieve => distance > THREAT_RELIEF_RADIUS,
            // See `SIEGE_MEMBER_STRIKE_REACH`.
            ObjectiveKind::Destroy | ObjectiveKind::Escort | ObjectiveKind::ClearCamp => {
                row.urgent
                    || distance <= SIEGE_MEMBER_STRIKE_REACH
                    || !self.stays_with_its_siege(roster, uid)
            }
            _ => true,
        }
    }

    /// A Recon row takes scouts; the hunt for a rival's capital takes more.
    fn may_scout(&self, uid: u32, unit: &UnitFacts, key: ObjectiveKey) -> bool {
        match key {
            ObjectiveKey::SpotCapital(_, spotter) => spotter == uid,
            // `find-the-capital`: a fast body may hunt it too.
            // `unseen-capital-is-unseen`: so may any land body but a siege
            // gun. Replayed G090439Z t130 and G201550Z t170, the hunt rows
            // for Cree's and Hungary's capitals read "no force" at war.
            ObjectiveKey::FindCapital(_) => {
                unit.recon || unit.mobile || (self.unseen_capital_is_unseen && !unit.siege)
            }
            _ => unit.recon,
        }
    }

    /// `siege-force-keeps-its-members`, and `edge-unit-takes-the-soft-city`
    /// for its mustering force. `false` with both genes off.
    fn stays_with_its_siege(&self, roster: &Roster, uid: u32) -> bool {
        (self.siege_force_keeps_its_members
            && roster.post.get(&uid).is_some_and(|index| {
                matches!(roster.forces[*index].objective_key, ObjectiveKey::Siege(_))
            }))
            || self.edge_unit_force_member(roster.g, uid)
    }

    /// A Domination war's surplus marches with the campaign. A Siege row
    /// is met on paper by the campaign bill, and every body the bill does
    /// not name used to wait at the Reserve tile for a threat that never
    /// came: on King `civvis-20260930T211803Z` turn 205, ten land units
    /// held the Reserve at home while the Siege of Istanbul had six, one
    /// of them staged, against a 5x power lead. The Reserve keeps
    /// [`CAMPAIGN_SURPLUS_HOME_KEEP`] bodies, and nothing moves while a
    /// Deter row says a neighbour outguns us or a Defend or Relieve row is
    /// still short.
    ///
    /// Last turn's Reserve members are the surplus too, not taken bodies.
    /// Live King civvis-20261003T115745Z declared on Hungary at turn 72 with
    /// the army already sitting in the Reserve from peacetime: the Siege of
    /// Pest held two to four bodies while seven to eight stayed home, and
    /// only a fresh board (every replay, and the tests) moved them.
    fn surplus_joins_the_campaign(&self, roster: &mut Roster, pid: usize, reserve_at: Pos) {
        let Some(row) = self.campaign_row(roster, pid) else {
            return;
        };
        let index = roster
            .force_for(row.key, ForceDomain::Land)
            .unwrap_or_else(|| {
                roster.raise(row.key, ForceDomain::Land, row.at, ForcePosture::Muster)
            });
        let mut surplus: Vec<u32> = roster
            .facts
            .iter()
            .filter(|(uid, unit)| {
                unit.domain == ForceDomain::Land
                    && !unit.recon
                    && unit.strength >= CAMPAIGN_SURPLUS_MIN_STRENGTH
                    && roster.is_spare(**uid)
            })
            .map(|(uid, _)| *uid)
            .collect();
        // `siege-needs-a-breaker`: the bodies kept home are not the guns. The
        // two nearest the Reserve tile are usually the newest units, and live
        // King civvis-20261003T135713Z's newest were the Bombards a walled
        // siege was waiting for.
        surplus.sort_by_key_shared(|uid| {
            let unit = &roster.facts[uid];
            (
                self.siege_needs_a_breaker && unit.siege,
                roster.g.wdist(unit.pos, reserve_at),
                *uid,
            )
        });
        for uid in surplus.into_iter().skip(CAMPAIGN_SURPLUS_HOME_KEEP) {
            roster.join(uid, index);
        }
    }

    /// The top-ranked Siege row, when a Domination war's surplus should march
    /// on it: the seat is on the Domination lane, the row aims at a major it
    /// is at war with, no Deter row stands and every Defend and Relieve row
    /// is served.
    fn campaign_row<'a>(&self, roster: &Roster<'a>, pid: usize) -> Option<&'a Objective> {
        let (g, rows) = (roster.g, roster.rows);
        // `score-seat-takes-what-pays`: or a Score seat's paying city.
        if !(self.active_victory_target(g) == Some(VictoryTarget::Domination)
            || self.score_take_names_a_city(g))
        {
            return None;
        }
        let home_is_short = rows.iter().any(|row| match row.kind {
            ObjectiveKind::Deter => true,
            ObjectiveKind::Defend | ObjectiveKind::Relieve => {
                row.land && !roster.unmet(row, ForceDomain::Land).is_zero()
            }
            _ => false,
        });
        if home_is_short {
            return None;
        }
        let row = rows
            .iter()
            .find(|row| row.kind == ObjectiveKind::Siege && row.land)?;
        let ObjectiveKey::Siege(cid) = row.key else {
            return None;
        };
        let owner = g.cities.get(&cid)?.owner;
        (g.players.get(owner)?.is_major() && g.is_at_war(pid, owner)).then_some(row)
    }

    /// Where the Reserve stands: the Deter row's tile, else the frontier
    /// city nearest the strongest met rival, else the capital.
    fn reserve_tile(&self, g: &Game, pid: usize, rows: &[Objective]) -> Pos {
        if let Some(row) = rows.iter().find(|row| row.kind == ObjectiveKind::Deter) {
            return row.at;
        }
        // `edge-unit-takes-the-soft-city`: the same while its force musters
        // at the soft city. `None` with the gene off.
        if let Some(rally) = self.edge_unit_staging_rally(g, pid) {
            return rally;
        }
        let ours = g.player_city_ids(pid);
        let strongest = g
            .players
            .iter()
            .filter(|player| {
                player.id != pid && player.alive && player.is_major() && g.has_met(pid, player.id)
            })
            .max_by(|a, b| {
                g.military_power(a.id)
                    .chip_cmp(&g.military_power(b.id))
                    .then_with(|| b.id.cmp(&a.id))
            })
            .map(|player| player.id);
        if let Some(rival) = strongest {
            let theirs: Vec<Pos> = g
                .player_city_ids(rival)
                .into_iter()
                .map(|cid| g.cities[&cid].pos)
                .collect();
            if let Some(frontier) = ours
                .iter()
                .filter_map(|cid| {
                    let pos = g.cities[cid].pos;
                    theirs
                        .iter()
                        .map(|other| g.wdist(pos, *other))
                        .min()
                        .map(|distance| (distance, *cid, pos))
                })
                .min()
            {
                return frontier.2;
            }
        }
        ours.iter()
            .find(|cid| g.cities[cid].is_capital)
            .or(ours.first())
            .map(|cid| g.cities[cid].pos)
            .or_else(|| {
                let units = g.player_unit_ids(pid);
                let tiles: Vec<Pos> = units.iter().map(|uid| g.units[uid].pos).collect();
                medoid(g, &tiles)
            })
            .unwrap_or((0, 0))
    }
}
