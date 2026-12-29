//! Connect new units and cities in a private plan to the same creations
//! on the committing board, without reserving ids or exposing later state.
use super::{Action, Game};
use crate::actionlog::Placement;

struct Expected {
    /// Zero for upkeep. Otherwise the number of orders through the one
    /// that produced this piece, including refused orders.
    after: usize,
    planned: u32,
    placement: Placement,
    actual: Option<u32>,
}

#[derive(Default)]
pub(super) struct Bindings(Vec<Expected>);

impl Bindings {
    /// The observed plan starts with an empty journal. A creation in the
    /// preceding upkeep still needs to bind before the first order, even
    /// when another seat used its provisional id in the meantime.
    pub(super) fn include_upkeep(&mut self, upkeep: Self) {
        self.0
            .extend(upkeep.0.into_iter().filter(|item| item.after == 0));
    }

    pub(super) fn from_plan(world: &Game, seat: usize, mark: usize) -> Self {
        Self(
            world
                .log
                .creations()
                .iter()
                .filter(|c| c.owner == seat)
                .map(|c| Expected {
                    after: (c.index + 1).saturating_sub(mark),
                    planned: c.id,
                    placement: c.placement,
                    actual: None,
                })
                .collect(),
        )
    }

    /// Only this upkeep or this successful order may supply the match.
    /// A later purchase can never fill a gap left by a refused one.
    pub(super) fn bind(&mut self, g: &Game, seat: usize, after: usize, first: u32) {
        for i in 0..self.0.len() {
            let at = self.0[i].placement;
            if self.0[i].after != after {
                continue;
            }
            // Identical siblings on either board are ambiguous.
            if self.0.iter().any(|other| {
                other.after == after && other.placement == at && other.planned != self.0[i].planned
            }) {
                continue;
            }
            let mut matches =
                (first..g.next_id).filter(|&id| Placement::at(g, id) == Some((seat, at)));
            let actual = matches.next();
            if matches.next().is_none() {
                self.0[i].actual = actual;
            }
        }
    }

    /// Before the cycle the boards share an id space. After it opens only
    /// an unambiguous creation belonging to this seat can be substituted.
    /// Never guess an enemy id or redirect an order to a surviving sibling.
    pub(super) fn resolve(
        &self,
        g: &Game,
        action: &mut Action,
        cycle_start: u32,
        order: usize,
    ) -> Option<()> {
        let lookup = |id: u32| {
            if id < cycle_start {
                Some(id)
            } else {
                self.0.iter().find(|item| item.planned == id)?.actual
            }
        };
        match action {
            Action::FoundCity { unit } => {
                *unit = lookup(*unit)?;
                // A settler whose last step failed must not found a city
                // on the wrong tile just because it is legal there too.
                let at = Placement::City(g.units.get(unit)?.pos);
                self.0
                    .iter()
                    .find(|c| c.after == order && c.placement == at)?;
            }
            Action::CondemnHeretic { unit, target_unit } => {
                (*target_unit < cycle_start).then_some(())?;
                *unit = lookup(*unit)?;
            }
            Action::Swap {
                unit: first,
                other: second,
            }
            | Action::LinkUnits {
                unit: first,
                with: second,
            }
            | Action::CombineUnits {
                unit: first,
                with: second,
            }
            | Action::MoveProduct {
                from: first,
                to: second,
                ..
            }
            | Action::ContributeProject {
                unit: first,
                city: second,
                ..
            }
            | Action::ContributeDistrict {
                unit: first,
                city: second,
                ..
            }
            | Action::AssignSpy {
                spy: first,
                city: second,
                ..
            }
            | Action::TradeRoute {
                unit: first,
                city: second,
                ..
            }
            | Action::TransferTrader {
                unit: first,
                city: second,
                ..
            } => {
                (*first, *second) = (lookup(*first)?, lookup(*second)?);
            }
            Action::FoundReligion { city: Some(id), .. }
            | Action::Move { unit: id, .. }
            | Action::MoveTo { unit: id, .. }
            | Action::Attack { unit: id, .. }
            | Action::Ranged { unit: id, .. }
            | Action::Improve { unit: id, .. }
            | Action::ImproveBeside { unit: id, .. }
            | Action::PerformConcert { unit: id, .. }
            | Action::RetireGreatPerson { unit: id, .. }
            | Action::UpgradeUnit { unit: id, .. }
            | Action::DisbandUnit { unit: id, .. }
            | Action::Pillage { unit: id, .. }
            | Action::RepairImprovement { unit: id, .. }
            | Action::ClearContamination { unit: id, .. }
            | Action::CoastalRaid { unit: id, .. }
            | Action::AirRebase { unit: id, .. }
            | Action::Paradrop { unit: id, .. }
            | Action::Jump { unit: id, .. }
            | Action::AirStrike { unit: id, .. }
            | Action::AirPillage { unit: id, .. }
            | Action::PriorityTarget { unit: id, .. }
            | Action::AirPatrol { unit: id, .. }
            | Action::Produce { city: id, .. }
            | Action::Buy { city: id, .. }
            | Action::BuyBuilding { city: id, .. }
            | Action::BuyDistrict { city: id, .. }
            | Action::BuyPlot { city: id, .. }
            | Action::SwapTile { city: id, .. }
            | Action::SpyMission { spy: id, .. }
            | Action::PromoteSpy { spy: id, .. }
            | Action::SpyEscape { spy: id, .. }
            | Action::Fortify { unit: id, .. }
            | Action::Promote { unit: id, .. }
            | Action::Upgrade { unit: id, .. }
            | Action::UnlinkUnits { unit: id, .. }
            | Action::PlunderTradeRoute { unit: id, .. }
            | Action::AssignGovernor { city: id, .. }
            | Action::AppointGovernor { city: id, .. }
            | Action::ReassignGovernor { city: id, .. }
            | Action::Spread { unit: id, .. }
            | Action::TheologicalAttack { unit: id, .. }
            | Action::HealReligious { unit: id, .. }
            | Action::RemoveHeresy { unit: id, .. }
            | Action::LaunchInquisition { unit: id, .. }
            | Action::EvangelizeBelief { unit: id, .. }
            | Action::ConvertBarbarians { unit: id, .. }
            | Action::CityStrike { city: id, .. }
            | Action::WmdStrike { city: id, .. }
            | Action::BuildRailroad { unit: id, .. }
            | Action::BuildRoad { unit: id, .. }
            | Action::PillageRoad { unit: id, .. }
            | Action::RepairRoad { unit: id, .. }
            | Action::RemoveImprovement { unit: id, .. }
            | Action::EncampmentStrike { city: id, .. }
            | Action::DistrictStrike { city: id, .. }
            | Action::KeepCity { city: id, .. }
            | Action::RazeCity { city: id, .. }
            | Action::LiberateCity { city: id, .. }
            | Action::RestoreCity { city: id, .. }
            | Action::RefuseCity { city: id, .. } => *id = lookup(*id)?,
            Action::Trade { offer, request, .. } | Action::PeaceTerms { offer, request, .. } => {
                for id in &mut offer.cities {
                    *id = lookup(*id)?;
                }
                request
                    .cities
                    .iter()
                    .chain(&request.captured_spies)
                    .chain(&offer.captured_spies)
                    .all(|&id| id < cycle_start)
                    .then_some(())?;
            }
            // Emergency proposals share this allocator too. Do not vote
            // on another proposal if the plan saw a newly created one.
            Action::CallSpecialSession { request } => {
                (*request < cycle_start).then_some(())?;
            }
            Action::FoundReligion { city: None, .. }
            | Action::FoundCorporation { .. }
            | Action::Research { .. }
            | Action::Civic { .. }
            | Action::DeclareWar { .. }
            | Action::DeclareWarWithCasusBelli { .. }
            | Action::MakePeace { .. }
            | Action::Denounce { .. }
            | Action::SendDelegation { .. }
            | Action::SendEmbassy { .. }
            | Action::ProposeDefensivePact { .. }
            | Action::ProposeJointWar { .. }
            | Action::RequestPromise { .. }
            | Action::DemandGold { .. }
            | Action::ProposeDeal { .. }
            | Action::AcceptDeal { .. }
            | Action::RejectDeal { .. }
            | Action::CongressVote { .. }
            | Action::ChooseDedication { .. }
            | Action::Government { .. }
            | Action::SlotPolicy { .. }
            | Action::UnslotPolicy { .. }
            | Action::SendEnvoy { .. }
            | Action::LevyMilitary { .. }
            | Action::RecruitGreatPerson { .. }
            | Action::PatronizeGreatPerson { .. }
            | Action::PassGreatPerson { .. }
            | Action::ChoosePantheon { .. }
            | Action::ChooseSecretSociety { .. }
            | Action::PromoteGovernor { .. }
            | Action::AimMassDriver { .. }
            | Action::MassDriverStrike { .. }
            | Action::EndTurn => {}
        }
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::Ai;
    use crate::setup::TurnStructure;
    use crate::simultaneous::{
        run_simultaneous_observed, step_cycle, PlannedSeat, SimultaneousCensus,
    };

    struct Buyer;
    impl Ai for Buyer {
        fn take_turn(&mut self, g: &mut Game, pid: usize) {
            if pid >= 2 || !g.player_city_ids(pid).is_empty() {
                return;
            }
            let unit = g
                .player_unit_ids(pid)
                .into_iter()
                .find(|uid| g.units[uid].kind == "settler")
                .unwrap();
            g.apply(pid, &Action::FoundCity { unit }).unwrap();
            buy_and_disband(g, pid);
        }
    }

    fn buy_and_disband(g: &mut Game, pid: usize) {
        let city = g.player_city_ids(pid)[0];
        let unit = g.next_id;
        g.apply(
            pid,
            &Action::Buy {
                city,
                unit: crate::name!("builder"),
                currency: "gold".into(),
                formation: 0,
            },
        )
        .unwrap();
        // Consume the unit. Looking only at the final snapshot would miss it.
        g.apply(pid, &Action::DisbandUnit { unit }).unwrap();
    }

    fn market() -> Game {
        let mut g = Game::new_full(2, 24, 16, 912_241, 2, 0, false);
        g.turn_structure = TurnStructure::Simultaneous;
        for seat in 0..2 {
            g.players[seat].gold = 5000.0;
        }
        g
    }

    #[test]
    fn both_seats_can_use_the_city_and_builder_they_just_created() {
        let mut reference = None;
        for (jobs, pipelined) in [(1, false), (2, false), (2, true)] {
            let mut g = market();
            let mut ais = g.players.iter().map(|_| Buyer).collect::<Vec<_>>();
            let census = if pipelined {
                run_simultaneous_observed(&mut g, &mut ais, jobs, |_| {})
            } else {
                let mut census = SimultaneousCensus::default();
                assert!(step_cycle(&mut g, &mut ais, jobs, &mut census));
                census
            };
            assert_eq!((census.planned, census.applied, census.dropped), (6, 6, 0));
            assert!(!census.aborted);
            assert!(g.log.creations().is_empty());
            let actions = g
                .log
                .iter()
                .filter(|(_, a)| !matches!(a, Action::EndTurn))
                .cloned()
                .collect::<Vec<_>>();
            assert_eq!(reference.get_or_insert_with(|| actions.clone()), &actions);
            let mut replay = market();
            for (seat, action) in g.log.iter() {
                replay.apply(*seat, action).unwrap();
            }
            for seat in 0..2 {
                assert_eq!(replay.player_city_ids(seat), g.player_city_ids(seat));
                assert_eq!(replay.player_city_ids(seat).len(), 1);
                assert!(!replay
                    .player_unit_ids(seat)
                    .iter()
                    .any(|id| replay.units[id].kind == "builder"));
            }
        }
    }

    #[test]
    fn a_settler_stopped_short_does_not_fall_back_to_another_legal_site() {
        let mut g = market();
        let cycle = g.next_id;
        let mut world = g.clone();
        world.log.track_creations();
        let plan = PlannedSeat::record(world, 0, &mut Buyer);
        let Action::FoundCity { unit } = plan.actions[0] else {
            panic!("expected a settlement")
        };
        let site = g.units[&unit].pos;
        let elsewhere = g
            .nbrs(site)
            .into_iter()
            .find(|&p| {
                let mut test = g.clone();
                test.relocate(unit, p);
                test.apply(0, &Action::FoundCity { unit }).is_ok()
            })
            .expect("a second legal site");
        g.relocate(unit, elsewhere);
        let mut census = SimultaneousCensus::default();
        census.commit_plan(&mut g, 0, plan, cycle, cycle, &mut []);
        assert_eq!((census.applied, census.dropped), (0, 3));
        assert_eq!(g.units[&unit].pos, elsewhere);
        assert!(g.player_city_ids(0).is_empty());
    }

    #[test]
    fn failed_purchase_cannot_disband_an_unrelated_friendly_unit() {
        struct Purchase;
        impl Ai for Purchase {
            fn take_turn(&mut self, g: &mut Game, pid: usize) {
                buy_and_disband(g, pid);
            }
        }
        let mut g = market();
        g.found_city_for(0, (6, 6), None);
        let cycle = g.next_id;
        let mut world = g.clone();
        world.log.track_creations();
        let plan = PlannedSeat::record(world, 0, &mut Purchase);
        assert_eq!(plan.bindings.0.len(), 1);
        let other = g.spawn_test_unit("builder", 0, (7, 6));
        assert_eq!(other, cycle);
        g.players[0].gold = 0.0;
        let mut census = SimultaneousCensus::default();
        let upkeep = g.next_id;
        census.commit_plan(&mut g, 0, plan, cycle, upkeep, &mut []);
        assert_eq!((census.applied, census.dropped), (0, 2));
        assert!(g.units.contains_key(&other));
        assert!(g.log.is_empty());
    }

    #[test]
    fn upkeep_uses_owner_kind_and_tile_and_rejects_ambiguous_matches() {
        let mut g = market();
        let old = g.player_unit_ids(0)[0];
        let cycle = g.next_id;
        let mut world = g.clone();
        world.log.track_creations();
        let pos = (6, 6);
        let first = world.spawn_test_unit("warrior", 0, pos);
        let second = world.spawn_test_unit("builder", 0, pos);
        for id in [first, second] {
            let (owner, at) = Placement::at(&world, id).unwrap();
            world.log.record_creation(id, owner, at);
        }
        world.log.push(1, Action::EndTurn);
        let mut ids = Bindings::from_plan(&world, 0, world.log.len());
        let prior = g.spawn_test_unit("warrior", 0, pos);
        assert_eq!(first, prior);
        let upkeep = g.next_id;
        g.spawn_test_unit("warrior", 1, pos);
        g.spawn_test_unit("warrior", 0, (7, 6));
        g.spawn_test_unit("builder", 0, pos);
        let right = g.spawn_test_unit("warrior", 0, pos);
        ids.bind(&g, 0, 0, upkeep);
        let mut link = Action::LinkUnits {
            unit: first,
            with: second,
        };
        ids.resolve(&g, &mut link, cycle, 1).unwrap();
        assert_eq!(
            link,
            Action::LinkUnits {
                unit: right,
                with: right - 1
            }
        );
        let mut swap = Action::Swap {
            unit: old,
            other: first,
        };
        ids.resolve(&g, &mut swap, cycle, 1).unwrap();
        assert_eq!(
            swap,
            Action::Swap {
                unit: old,
                other: right
            }
        );
        let mut enemy = Action::CondemnHeretic {
            unit: first,
            target_unit: second,
        };
        assert!(ids.resolve(&g, &mut enemy, cycle, 1).is_none());
        g.spawn_test_unit("warrior", 0, pos);
        let mut ambiguous = Bindings::from_plan(&world, 0, world.log.len());
        ambiguous.bind(&g, 0, 0, upkeep);
        let mut census = SimultaneousCensus::default();
        let step = Action::Move {
            unit: first,
            to: (5, 6),
        };
        census.commit_orders(
            &mut g,
            0,
            &mut [step.clone(), step],
            ambiguous,
            cycle,
            &mut [],
        );
        assert_eq!(census.step_refusals.first["unmatched_new_unit"], 1);
        assert_eq!(census.step_refusals.later["unmatched_new_unit"], 1);
        assert_eq!(g.units[&prior].pos, pos);
    }

    #[test]
    fn discarded_branches_and_saves_do_not_share_private_creations() {
        let mut g = market();
        g.log.track_creations();
        let mut branch = g.clone();
        Buyer.take_turn(&mut branch, 0);
        assert_eq!(branch.log.creations().len(), 2);
        assert!(g.log.creations().is_empty());
        let encoded = serde_json::to_vec(&branch.log).unwrap();
        let restored: crate::actionlog::ActionLog = serde_json::from_slice(&encoded).unwrap();
        assert_eq!(branch.log, restored);
        assert!(restored.creations().is_empty());
    }
}
