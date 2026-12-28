//! The task forces as `force_groups`: where each stands and how it fights.

use super::super::siege_train::SiegeStage;
use super::*;

/// The turn-start frame every force is read against.
struct Frame<'a> {
    g: &'a Game,
    pid: usize,
    plan: &'a StrategicPlan,
    visible: std::sync::Arc<TileBits>,
    /// The civilizations at war with us.
    enemies: Vec<usize>,
    /// The enemies, and the barbarians.
    hostile_seats: Vec<usize>,
    objective_enemies: Vec<usize>,
    /// Every hostile soldier in the frame.
    hostiles: Vec<(Pos, u32)>,
}

/// One force on the ground.
struct Stand<'a> {
    key: ObjectiveKey,
    units: &'a [u32],
    medoid: Pos,
    /// The tile its row is about.
    objective: Pos,
    rally: Pos,
    /// A hostile stands within two tiles of a member.
    contact: bool,
    /// Its focus target is about to fall.
    forcing: bool,
}

impl AdvancedAi {
    /// `force_groups` from the task forces: one group per force, the row's
    /// tile as objective, the posture from the row's doctrine.
    pub(super) fn project_forces(&mut self, g: &Game, pid: usize, plan: &StrategicPlan) {
        self.force_groups.clear();
        let frame = self.force_frame(g, pid, plan);
        let mut forces = std::mem::take(&mut self.objective_board_state.forces);
        for force in &mut forces {
            force
                .units
                .retain(|uid| g.units.get(uid).is_some_and(|unit| unit.owner == pid));
            if !force.units.is_empty() {
                let group = self.project_force(&frame, force);
                self.force_groups.push(group);
            }
        }
        forces.retain(|force| !force.units.is_empty());
        self.objective_board_state.forces = forces;
        self.force_groups.sort_by_key_shared(|group| group.id);
        self.journal_force_groups();
        for group in &self.force_groups {
            self.census.count_posture(group.posture);
        }
    }

    fn force_frame<'a>(&self, g: &'a Game, pid: usize, plan: &'a StrategicPlan) -> Frame<'a> {
        let visible = self.battlefront_visibility(g, pid);
        let enemies: Vec<usize> = g
            .players
            .iter()
            .filter(|player| {
                player.id != pid
                    && player.alive
                    && !player.is_barbarian
                    && g.is_at_war(pid, player.id)
            })
            .map(|player| player.id)
            .collect();
        let mut hostile_seats = enemies.clone();
        if let Some(barb) = g.barb_pid.filter(|barb| !enemies.contains(barb)) {
            hostile_seats.push(barb);
        }
        // Read the hostile soldiers once, instead of scanning every unit in
        // the world for every unit in every force.
        let hostiles = g
            .units
            .values()
            .filter(|unit| {
                hostile_seats.contains(&unit.owner)
                    && g.rules.units[unit.kind].class == "military"
                    && self.observed(g, pid, &visible, unit)
            })
            .map(|unit| (unit.pos, unit.id))
            .collect();
        Frame {
            g,
            pid,
            plan,
            objective_enemies: self.one_war_objective_enemies(&enemies),
            visible,
            enemies,
            hostile_seats,
            hostiles,
        }
    }

    fn project_force(&self, frame: &Frame, force: &mut TaskForce) -> ForceGroup {
        let &Frame { g, pid, plan, .. } = frame;
        let row = self.objective_board_state.row(force.objective_key);
        let kind = row.map(|row| row.kind);
        let tiles: Vec<Pos> = force.units.iter().map(|uid| g.units[uid].pos).collect();
        let medoid = medoid(g, &tiles).unwrap_or(force.aimed_at);
        let objective = match row {
            Some(row) => row.at,
            // The reserve on an arena has one thing to do: the nearest
            // enemy, as the shipped objective falls back to it.
            None if g.is_arena() => frame
                .hostiles
                .iter()
                .min_by_key(|&&(pos, id)| (g.wdist(medoid, pos), id))
                .map_or(force.aimed_at, |&(pos, _)| pos),
            None => force.aimed_at,
        };
        let focus_target =
            self.force_focus_target(g, pid, &force.units, &frame.objective_enemies, plan);
        let local_strength_ratio =
            self.local_strength_ratio(g, pid, &force.units, &frame.hostile_seats, objective);
        force.rally = self.force_rally(frame, kind, objective, medoid, force.rally);
        let stand = Stand {
            key: force.objective_key,
            units: &force.units,
            medoid,
            objective,
            rally: force.rally,
            contact: tiles.iter().any(|at| {
                frame
                    .hostiles
                    .iter()
                    .any(|(enemy, _)| g.wdist(*at, *enemy) <= 2)
            }),
            forcing: focus_target
                .is_some_and(|target| self.about_to_fall(frame, &force.units, target)),
        };
        let (posture, anchor) = self.stance(frame, kind, &stand, force.aimed_at);
        force.doctrine_state = posture;
        // Where the group is sent: the row's tile, except that a Defend
        // that engages is sent at the threat, as the shipped objective
        // aims a relief at the nearest besieger.
        let sent_to = match (kind, posture) {
            (Some(ObjectiveKind::Defend | ObjectiveKind::Relieve), ForcePosture::Engage) => frame
                .hostiles
                .iter()
                .filter(|&&(pos, _)| {
                    g.wdist(pos, objective) <= THREAT_RELIEF_RADIUS + 2
                        && (!self.plays_planning_rules()
                            || force.domain != ForceDomain::Land
                            || g.map.get(pos).is_none_or(|tile| !g.rules.is_water(tile)))
                })
                .min_by_key(|&&(pos, id)| (g.wdist(pos, objective), g.wdist(pos, medoid), id))
                .map_or(objective, |&(pos, _)| pos),
            _ => objective,
        };
        ForceGroup {
            id: force.id,
            domain: force.domain,
            anchor,
            objective: sent_to,
            focus_target,
            posture,
            readiness: self.share_ready(g, &force.units, anchor),
            local_strength_ratio,
            units: force.units.clone(),
        }
    }

    /// The far side of a city from its enemies for a Siege, a Defend or a
    /// Relieve; the force's own middle for every other row.
    fn force_rally(
        &self,
        frame: &Frame,
        kind: Option<ObjectiveKind>,
        objective: Pos,
        medoid: Pos,
        prior: Pos,
    ) -> Pos {
        let Some(ObjectiveKind::Siege | ObjectiveKind::Defend | ObjectiveKind::Relieve) = kind
        else {
            return medoid;
        };
        let &Frame { g, pid, .. } = frame;
        let siege = kind == Some(ObjectiveKind::Siege);
        let fresh = self.far_side(g, pid, objective, medoid, &frame.visible, siege);
        if siege && self.siege_rally_holds {
            self.held_siege_rally(g, pid, objective, medoid, &frame.visible, prior, fresh)
        } else {
            fresh
        }
    }

    /// Whether the focus target is a unit one blow from death or a city a
    /// member can walk into.
    fn about_to_fall(&self, frame: &Frame, units: &[u32], target: Pos) -> bool {
        let &Frame { g, pid, .. } = frame;
        let low_hp_unit = g.unit_ids_at(target).iter().any(|uid| {
            let unit = &g.units[uid];
            frame.hostile_seats.contains(&unit.owner)
                && self.observed(g, pid, &frame.visible, unit)
                && unit.hp <= 35
        });
        low_hp_unit
            || g.city_at(target).is_some_and(|cid| {
                let city = &g.cities[&cid];
                frame.enemies.contains(&city.owner)
                    && (!self.battlefront_observation || g.sees(&frame.visible, target))
                    && city.hp <= 40
                    && city.wall_hp <= 0
                    && units.iter().any(|uid| {
                        g.rules.units[g.units[uid].kind].is_melee_capable()
                            && g.wdist(g.units[uid].pos, target) <= 1
                    })
            })
    }

    /// The share of the units fit to fight and within muster radius of `at`.
    fn share_ready(&self, g: &Game, units: &[u32], at: Pos) -> f64 {
        let radius = self.base.w.muster_radius.round().max(1.0) as i32;
        let ready = units
            .iter()
            .filter(|uid| {
                let unit = &g.units[uid];
                g.wdist(unit.pos, at) <= radius && f64::from(unit.hp) > self.base.w.withdraw_hp
            })
            .count();
        ready as f64 / units.len().max(1) as f64
    }

    /// The posture, and where a standing force stands. On an arena nothing
    /// stands still (the shipped ladder's own exception).
    fn stance(
        &self,
        frame: &Frame,
        kind: Option<ObjectiveKind>,
        stand: &Stand,
        aimed_at: Pos,
    ) -> (ForcePosture, Pos) {
        use ForcePosture::*;
        let g = frame.g;
        let arena = g.is_arena();
        let hp = stand.units.iter().map(|uid| g.units[uid].hp).sum::<i32>();
        let average_hp = f64::from(hp) / stand.units.len().max(1) as f64;
        if !arena && average_hp <= self.base.w.withdraw_hp + 10.0 {
            return (Recover, stand.medoid);
        }
        match kind {
            // The defence engages the threat on contact and holds the city
            // until then.
            Some(ObjectiveKind::Defend | ObjectiveKind::Relieve) => {
                let engaged = arena || stand.contact || stand.forcing;
                (if engaged { Engage } else { Hold }, stand.objective)
            }
            Some(ObjectiveKind::Siege) => self.siege_stance(g, stand),
            Some(ObjectiveKind::Destroy) => self.destroy_stance(frame, stand),
            Some(ObjectiveKind::ClearCamp | ObjectiveKind::Recon) => {
                (if stand.forcing { Engage } else { Advance }, stand.medoid)
            }
            Some(ObjectiveKind::Escort) => (Hold, stand.objective),
            Some(ObjectiveKind::Deter) | None if arena => (Engage, stand.medoid),
            Some(ObjectiveKind::Deter) | None => (Hold, aimed_at),
        }
    }

    /// The siege train's stage when that gene runs the siege; else muster,
    /// advance, and engage on contact.
    fn siege_stance(&self, g: &Game, stand: &Stand) -> (ForcePosture, Pos) {
        use ForcePosture::*;
        let stage = match stand.key {
            ObjectiveKey::Siege(cid) if self.siege_train_on() => {
                self.sieges.get(&cid).map(|siege| siege.stage)
            }
            _ => None,
        };
        match stage {
            Some(SiegeStage::Stage) => (Muster, stand.rally),
            Some(SiegeStage::Invest) => (Advance, stand.medoid),
            Some(SiegeStage::Reduce | SiegeStage::Take) => (Engage, stand.medoid),
            Some(SiegeStage::Hold) => (Hold, stand.objective),
            None if stand.contact || stand.forcing => (Engage, stand.medoid),
            None => {
                let scattered = !g.is_arena()
                    && stand.units.len() > 1
                    && self.share_ready(g, stand.units, stand.rally) + 1e-9
                        < self.base.w.muster_readiness
                    && g.wdist(stand.medoid, stand.objective) > THREAT_RELIEF_RADIUS;
                if scattered {
                    (Muster, stand.rally)
                } else {
                    (Advance, stand.medoid)
                }
            }
        }
    }

    /// Engage at [`DESTROY_ENGAGE_EXCHANGE`]; below it hold defensive ground.
    fn destroy_stance(&self, frame: &Frame, stand: &Stand) -> (ForcePosture, Pos) {
        let &Frame { g, pid, .. } = frame;
        let hostile =
            self.hostile_strength_near(g, pid, stand.objective, FORCE_LINK, &frame.visible);
        let ours: f64 = stand
            .units
            .iter()
            .map(|uid| defending_strength(g, *uid))
            .sum();
        let exchange = if hostile <= 0.0 {
            f64::INFINITY
        } else {
            ours / hostile
        };
        if g.is_arena() || stand.forcing || exchange >= DESTROY_ENGAGE_EXCHANGE {
            return (ForcePosture::Engage, stand.medoid);
        }
        if !stand.contact {
            return (ForcePosture::Hold, stand.medoid);
        }
        // Hold defensive ground: the nearest city of ours within reach, else
        // where the force stands.
        let ground = g
            .cities
            .values()
            .filter(|city| city.owner == pid)
            .map(|city| city.pos)
            .filter(|pos| g.wdist(*pos, stand.medoid) <= THREAT_RELIEF_RADIUS)
            .min_by_key(|pos| (g.wdist(*pos, stand.medoid), *pos))
            .unwrap_or(stand.medoid);
        (ForcePosture::Hold, ground)
    }

    fn journal_force_groups(&self) {
        if !self.journal().wants(crate::reasoning::Level::Decision) {
            return;
        }
        let board = &self.objective_board_state;
        for group in &self.force_groups {
            let what = board
                .forces
                .iter()
                .find(|force| force.id == group.id)
                .and_then(|force| board.row(force.objective_key))
                .map_or("the reserve".to_string(), |row| {
                    format!("{} {}", row.kind.as_str(), row.label)
                });
            think!(self.journal(), Military, Decision,
                "Task force #{}: a {} force of {} will {} for {what}",
                group.id, group.domain.as_str(), group.units.len(), group.posture.as_str();
                "objective {:?}, anchor {:?}, {:.0}% ready, {:.2} local strength",
                group.objective, group.anchor, group.readiness * 100.0, group.local_strength_ratio;
                group.objective);
        }
    }
}
