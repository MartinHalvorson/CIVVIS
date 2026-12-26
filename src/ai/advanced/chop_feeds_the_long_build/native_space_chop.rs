//! Use a Builder already standing on a legal chop to accelerate a native
//! first Spaceport or serial launch. No Builder reroute or new production.

#[allow(unused_imports)]
use crate::chipcheck::ChipCmp as _;
use super::*;
use crate::ai::VictoryTarget;

impl AdvancedAi {
    pub(super) fn native_space_chop_is_scoped(&self, g: &Game, pid: usize) -> bool {
        self.chop_feeds_the_space_race
            && !self.chop_feeds_the_long_build
            && pid == crate::game::MIRRORED_SEAT
            && !g.host_observed.is_empty()
    }

    /// Capture the authoritative queue before any simulated production writer
    /// or movement can invent an earlier launch or a Builder on another tile.
    pub fn observe_native_space_chop(&mut self, g: &Game, pid: usize) {
        self.native_space_chop = None;
        if !self.native_space_chop_is_scoped(g, pid)
            || !g.victory_conditions.science
            || self.active_victory_target(g) != Some(VictoryTarget::Science)
            || !g.players[pid].techs.contains(&crate::name!("rocketry"))
            || self.native_space_chop_spent_turn == Some(g.turn)
        {
            return;
        }
        let cities = g.player_city_ids(pid);
        let standing_pad = cities.iter().any(|cid| Self::city_has_spaceport(g, *cid));
        let Some((_, city, head)) = cities
            .into_iter()
            .filter_map(|cid| {
                let city = &g.cities[&cid];
                let head = city.queue.first()?;
                let ready = match head {
                    Item::Project { project } => Game::is_space_project(project.as_str()),
                    Item::District { district, .. } => {
                        !standing_pad
                            && *district == "spaceport"
                            && Self::city_has_spaceport_foundation(g, cid)
                    }
                    _ => false,
                };
                let turns = g.host_production_turns(cid, head)?;
                (ready && city.hp == 200 && turns.is_finite() && turns > 1.0)
                    .then_some((turns, cid, head))
            })
            .min_by(|a, b| a.0.chip_cmp(&b.0).then(a.1.cmp(&b.1)))
        else {
            return;
        };
        let ready: BTreeMap<_, _> = g
            .units
            .values()
            .filter(|unit| {
                unit.owner == pid
                    && unit.kind == "builder"
                    && unit.charges > 0
                    && unit.moves_left > 0.0
                    && g.host_observed.contains(&unit.pos)
                    && g.map
                        .get(unit.pos)
                        .is_some_and(|tile| tile.owner_city == Some(city))
            })
            .map(|unit| (unit.id, unit.pos))
            .collect();
        if !ready.is_empty() {
            self.native_space_chop = Some(NativeSpaceChop {
                turn: g.turn,
                log_start: g.log.len(),
                city,
                head: head.clone(),
                ready,
                pick: None,
            });
        }
    }

    /// Called in the ordinary Builder priority chain, after retreats, escorts,
    /// harvests for Settlers and Royal Society contributions.
    /// Do not clear it on the planning clone: other Builders still need to
    /// make their ordinary decisions on the existing terrain.
    pub(super) fn note_native_ready_space_chop(
        &mut self,
        g: &Game,
        pid: usize,
        uid: u32,
    ) -> Option<()> {
        let observed = self.native_space_chop.as_ref()?;
        let city = g.cities.get(&observed.city)?;
        let pos = g.units.get(&uid)?.pos;
        if observed.turn != g.turn || self.native_space_chop_spent_turn == Some(g.turn)
            || observed.pick.is_some()
            || observed.ready.get(&uid) != Some(&pos)
            || g.map.get(pos)?.owner_city != Some(observed.city)
            || city.queue.first() != Some(&observed.head)
            // Even a simulated switch followed by a switch back might acquire
            // the host's city lease before this independent Builder order.
            || g.log.since(observed.log_start).any(|(seat, action)| {
                *seat == pid && matches!(action, Action::Produce { city, .. } if *city == observed.city)
            })
            || self.conversion_preserves_woods(g, pos)
        {
            return None;
        }
        let build = self.chop_long_build(g, pid, observed.city)?;
        let host_turns = g.host_production_turns(observed.city, &observed.head)?;
        let per_turn = build.per_turn.max(build.remaining / host_turns).max(1.0);
        let (operation, payout) = g
            .builder_operations(pid, pos)
            .into_iter()
            .filter(|operation| CHOP_OPERATIONS.contains(&operation.as_str()))
            .map(|op| {
                let payout = self.chop_production_payout(g, pid, pos, &op);
                (op, payout)
            })
            .filter(|(_, payout)| *payout >= per_turn)
            .max_by(|left, right| {
                left.1
                    .chip_cmp(&right.1)
                    .then_with(|| right.0.cmp(&left.0))
            })?;
        self.native_space_chop.as_mut()?.pick = Some((uid, Name::new(&operation), pos));
        think!(self.journal(), Economy, Decision,
               "A ready Builder can chop for {}'s observed space queue", city.name;
               "{payout:.0} Production, about {:.1} turns of output, with no Builder travel", payout / per_turn; pos);
        Some(())
    }

    /// Return a ready chop only to the turn and city that proved it. The
    /// bridge may trade the Builder's ordinary order for it after planning.
    pub fn native_space_chop_choice(&self, turn: u32) -> Option<(u32, u32, Name, Pos)> {
        let observed = self.native_space_chop.as_ref()?;
        if observed.turn != turn || self.native_space_chop_spent_turn == Some(turn) {
            return None;
        }
        let (uid, op, pos) = observed.pick?;
        Some((observed.city, uid, op, pos))
    }

    pub fn note_native_space_chop_order(&mut self, turn: u32, uid: u32) {
        if self
            .native_space_chop_choice(turn)
            .is_some_and(|(_, planned, _, _)| planned == uid)
        {
            self.native_space_chop_spent_turn = Some(turn);
            self.builder_targets.remove(&uid);
        }
    }
}
