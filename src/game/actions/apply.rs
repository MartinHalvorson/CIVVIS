//! Taking an action: whether the seat may, what it does, and what is brought up to date after it.
//!
//! What each action itself does is in its `do_*` function. Whose kept yields still stand after it
//! is in `reach.rs`.

use super::*;

/// What only the board before the action can tell.
struct Before {
    /// The city whose production menu alone can have changed; `None` for every menu.
    one_menu: Option<u32>,
    may_make_a_monopoly: bool,
    work_site: Option<Pos>,
    next_id: u32,
}

impl Action {
    /// The plot a blow lands on, for the actions that weary the people of who strikes it.
    fn blow_lands_on(&self) -> Option<Pos> {
        match self {
            Action::Attack { target, .. }
            | Action::Ranged { target, .. }
            | Action::AirStrike { target, .. }
            | Action::CityStrike { target, .. }
            | Action::WmdStrike { target, .. }
            | Action::EncampmentStrike { target, .. }
            | Action::DistrictStrike { target, .. } => Some(*target),
            _ => None,
        }
    }

    /// Whether what luxuries and city-states each empire has stays as it was. In a long game most
    /// successful actions are ordinary unit orders, and the monopoly census is expensive.
    fn leaves_holdings_alone(&self) -> bool {
        matches!(
            self,
            Action::Move { .. }
                | Action::MoveTo { .. }
                | Action::Ranged { .. }
                | Action::AirRebase { .. }
                | Action::Paradrop { .. }
                | Action::Jump { .. }
                | Action::AirStrike { .. }
                | Action::AirPatrol { .. }
                | Action::ContributeProject { .. }
                | Action::PerformConcert { .. }
                | Action::UpgradeUnit { .. }
                | Action::Fortify { .. }
                | Action::Promote { .. }
                | Action::Upgrade { .. }
                | Action::CombineUnits { .. }
                | Action::LinkUnits { .. }
                | Action::UnlinkUnits { .. }
                | Action::TradeRoute { .. }
                | Action::TransferTrader { .. }
                | Action::BuildRailroad { .. }
                | Action::BuildRoad { .. }
                | Action::PillageRoad { .. }
                | Action::RepairRoad { .. }
                | Action::RemoveImprovement { .. }
                | Action::Spread { .. }
                | Action::TheologicalAttack { .. }
                | Action::CondemnHeretic { .. }
                | Action::HealReligious { .. }
                | Action::RemoveHeresy { .. }
                | Action::LaunchInquisition { .. }
                | Action::EvangelizeBelief { .. }
                | Action::ConvertBarbarians { .. }
                | Action::CityStrike { .. }
                | Action::EncampmentStrike { .. }
                | Action::DistrictStrike { .. }
        )
    }

    /// Whether it can damage, create, transfer, upgrade or otherwise change what a seat's military
    /// strength counts.
    fn may_change_military_strength(&self) -> bool {
        matches!(
            self,
            Action::Attack { .. }
                | Action::Ranged { .. }
                | Action::Pillage { .. }
                | Action::CoastalRaid { .. }
                | Action::AirStrike { .. }
                | Action::AirPillage { .. }
                | Action::PriorityTarget { .. }
                | Action::Buy { .. }
                | Action::BuyBuilding { .. }
                | Action::BuyDistrict { .. }
                | Action::UpgradeUnit { .. }
                | Action::Upgrade { .. }
                | Action::CombineUnits { .. }
                | Action::Government { .. }
                | Action::SlotPolicy { .. }
                | Action::UnslotPolicy { .. }
                | Action::SendEnvoy { .. }
                | Action::LevyMilitary { .. }
                | Action::AssignGovernor { .. }
                | Action::AppointGovernor { .. }
                | Action::ReassignGovernor { .. }
                | Action::PromoteGovernor { .. }
                | Action::ConvertBarbarians { .. }
                | Action::CityStrike { .. }
                | Action::WmdStrike { .. }
                | Action::MassDriverStrike { .. }
                | Action::EncampmentStrike { .. }
                | Action::DistrictStrike { .. }
                | Action::KeepCity { .. }
                | Action::RazeCity { .. }
                | Action::LiberateCity { .. }
                | Action::RestoreCity { .. }
                | Action::RefuseCity { .. }
        )
    }
}

impl Game {
    /// Take `action` for `pid`, or say why it is refused.
    pub(super) fn take(&mut self, pid: usize, action: &Action) -> Result<(), String> {
        self.may_take(pid, action)?;
        if !action.leaves_holdings_alone() {
            self.query_memo.monopoly_context.borrow_mut().take();
        }
        let before = Before {
            one_menu: self.one_menu_changed_by(action),
            may_make_a_monopoly: self.may_make_a_monopoly(action),
            work_site: self.work_site(action),
            next_id: self.next_id,
        };
        let blow = action
            .blow_lands_on()
            .and_then(|target| self.blow_at(pid, target));
        self.carry_out(pid, action)?;
        self.end_broken_levies();
        self.count_from_this_offer(pid, action);
        self.weary_of(pid, action, blow);
        self.settle(pid, action, before);
        Ok(())
    }

    fn may_take(&mut self, pid: usize, action: &Action) -> Result<(), String> {
        if self.is_finished() {
            return Err("game over".into());
        }
        if self.current != pid {
            return Err("not your turn".into());
        }
        // Its last city can revolt as its own turn begins. What is left of that
        // turn is nobody's: one such civilization offered an Alliance, and a
        // rival signed it.
        if !self.players[pid].alive && *action != Action::EndTurn {
            return Err("this civilization is out of the game".into());
        }
        // ⭐ `--rival-host-tactics` (`host_tactics.rs`): set only while a
        // harness-governed rival chair plays its turn; never otherwise.
        if self.host_gate.is_some() {
            if let Some(reason) = self.check_host_gate(pid, action) {
                return Err(reason.into());
            }
        }
        let has_pending_capture = self.cities.with_ids_for_owner(pid, |cids| {
            cids.iter()
                .any(|cid| self.cities[cid].captured_from.is_some())
        });
        if has_pending_capture {
            let capture_actions = self.pending_city_capture_actions(pid);
            if !capture_actions.is_empty() && !capture_actions.contains(action) {
                return Err("resolve the captured city's fate first".into());
            }
        }
        if self.offers_too_soon(pid, action) {
            return Err("the last offer to them was too short a time ago".into());
        }
        // The empire game is off on a battlefield, for every seat alike —
        // refused here as well as left out of `legal_actions`, so an AI that
        // picks its own research or sues for its own peace gets the same
        // answer a player would. See `Action::off_the_battlefield`.
        if self.is_arena() && action.off_the_battlefield() {
            return Err("not on a battlefield: an arena is decided by the fighting".into());
        }
        if self.held_by_zone_of_control(action) {
            return Err("non-combat unit cannot act after entering zone of control".into());
        }
        Ok(())
    }

    fn held_by_zone_of_control(&self, action: &Action) -> bool {
        match action {
            Action::Move { unit, .. }
            | Action::MoveTo { unit, .. }
            | Action::Attack { unit, .. }
            | Action::Ranged { unit, .. }
            | Action::FoundCity { unit }
            | Action::Improve { unit, .. }
            | Action::ImproveBeside { unit, .. }
            | Action::ContributeProject { unit, .. }
            | Action::ContributeDistrict { unit, .. }
            | Action::PerformConcert { unit }
            | Action::RetireGreatPerson { unit }
            | Action::Pillage { unit }
            | Action::RepairImprovement { unit }
            | Action::ClearContamination { unit }
            | Action::BuildRailroad { unit }
            | Action::BuildRoad { unit }
            | Action::PillageRoad { unit }
            | Action::RepairRoad { unit }
            | Action::RemoveImprovement { unit }
            | Action::CoastalRaid { unit, .. }
            | Action::AirRebase { unit, .. }
            | Action::Paradrop { unit, .. }
            | Action::Jump { unit, .. }
            | Action::AirStrike { unit, .. }
            | Action::AirPillage { unit, .. }
            | Action::PriorityTarget { unit, .. }
            | Action::AirPatrol { unit, .. }
            | Action::Fortify { unit }
            | Action::UpgradeUnit { unit }
            | Action::Promote { unit, .. }
            | Action::Upgrade { unit, .. }
            | Action::UnlinkUnits { unit }
            | Action::TradeRoute { unit, .. }
            | Action::TransferTrader { unit, .. }
            | Action::Spread { unit }
            | Action::TheologicalAttack { unit, .. }
            | Action::CondemnHeretic { unit, .. }
            | Action::PlunderTradeRoute { unit }
            | Action::HealReligious { unit }
            | Action::RemoveHeresy { unit }
            | Action::LaunchInquisition { unit }
            | Action::EvangelizeBelief { unit, .. }
            | Action::ConvertBarbarians { unit } => self.noncombat_action_blocked_by_zoc(*unit),
            Action::CombineUnits { unit, with } | Action::LinkUnits { unit, with } => {
                self.noncombat_action_blocked_by_zoc(*unit)
                    || self.noncombat_action_blocked_by_zoc(*with)
            }
            _ => false,
        }
    }

    /// The one city whose production menu `action` can change. A building, a project, a repair, or
    /// a unit that takes no strategic resource and is not limited in number touches no other
    /// city's. Every other successful action may change any menu.
    fn one_menu_changed_by(&self, action: &Action) -> Option<u32> {
        let Action::Produce { city, item } = action else {
            return None;
        };
        // The empire has only so many of these, the ones in its queues included.
        let is_counted = |unit: Name| unit == crate::name!("spy") || unit == crate::name!("trader");
        let gives_up_a_counted_unit = self.cities.get(city).is_some_and(|c| {
            c.queue
                .iter()
                .any(|q| matches!(q, Item::Unit { unit } if is_counted(*unit)))
        });
        let reaches_every_menu = match item {
            Item::District { .. } | Item::Wonder { .. } | Item::Product { .. } => true,
            Item::Unit { unit } | Item::Formation { unit, .. } => {
                let spec = self.rules.units.get_interned(*unit);
                is_counted(*unit) || spec.is_none_or(|spec| spec.requires_resource.is_some())
            }
            Item::Building { .. } | Item::Project { .. } | Item::Repair { .. } => false,
        };
        (!gives_up_a_counted_unit && !reaches_every_menu).then_some(*city)
    }

    /// Whether somebody can come to hold a luxury or a city-state through it.
    ///
    /// An ordinary unit step cannot alter connected resources, ownership, resource-reveal
    /// prerequisites, or Suzerain status. A tribal village is the exception: its reward may
    /// complete a technology and reveal a luxury. Epic Quest makes a cleared Barbarian Outpost
    /// grant the same reward. Either is gone once `do_move` has run.
    fn may_make_a_monopoly(&self, action: &Action) -> bool {
        self.game_mode("monopolies")
            && match action {
                Action::Move { to, .. } => {
                    self.barb_camps.contains_key(to)
                        || self.map.get(*to).is_some_and(|tile| {
                            tile.improvement.is_some_and(|imp| {
                                imp == crate::name!("goody_hut")
                                    || imp == crate::name!("meteor_goody")
                                    || imp == crate::name!("barbarian_camp")
                            })
                        })
                }
                _ => true,
            }
    }

    /// Where a civilian is about to spend a charge or hold its concert, if the log keeps that: it
    /// may be gone afterwards.
    fn work_site(&self, action: &Action) -> Option<Pos> {
        if !self.log.tracks_work_sites() {
            return None;
        }
        match action {
            Action::PerformConcert { unit } => self.units.get(unit).map(|unit| unit.pos),
            Action::Improve { unit, .. }
            | Action::ImproveBeside { unit, .. }
            | Action::RepairImprovement { unit } => self
                .units
                .get(unit)
                .filter(|unit| {
                    matches!(
                        unit.kind.as_str(),
                        "builder" | "archaeologist" | "naturalist"
                    )
                })
                .map(|unit| unit.pos),
            _ => None,
        }
    }

    fn carry_out(&mut self, pid: usize, action: &Action) -> Result<(), String> {
        match action {
            Action::Move { unit, to } => self.do_move(pid, *unit, *to),
            Action::MoveTo { unit, to } => self.do_move_to(pid, *unit, *to),
            Action::Swap { unit, other } => self.do_swap(pid, *unit, *other),
            Action::Attack { unit, target } => self.do_attack(pid, *unit, *target),
            Action::Ranged { unit, target } => self.do_ranged(pid, *unit, *target),
            Action::FoundCity { unit } => self.do_found_city(pid, *unit),
            Action::Improve { unit, improvement } => self.do_improve(pid, *unit, improvement),
            Action::ImproveBeside {
                unit,
                improvement,
                pos,
            } => self.do_improve_beside(pid, *unit, *improvement, *pos),
            Action::FoundCorporation { pos } => self.do_found_corporation(pid, *pos),
            Action::MoveProduct { from, to, product } => {
                self.do_move_product(pid, *from, *to, product)
            }
            Action::ContributeProject { unit, city } => {
                self.do_contribute_project(pid, *unit, *city)
            }
            Action::ContributeDistrict { unit, city } => {
                self.do_contribute_district(pid, *unit, *city)
            }
            Action::PerformConcert { unit } => self.do_perform_concert(pid, *unit),
            Action::RetireGreatPerson { unit } => self.do_retire_great_person(pid, *unit),
            Action::Pillage { unit } => self.do_pillage(pid, *unit),
            Action::RepairImprovement { unit } => self.do_repair_improvement(pid, *unit),
            Action::ClearContamination { unit } => self.do_clear_contamination(pid, *unit),
            Action::CoastalRaid { unit, target } => self.do_coastal_raid(pid, *unit, *target),
            Action::AirRebase { unit, to } => self.do_air_rebase(pid, *unit, *to),
            Action::Paradrop { unit, to } => self.do_paradrop(pid, *unit, *to),
            Action::Jump { unit, to } => self.do_jump(pid, *unit, *to),
            Action::AirStrike { unit, target } => self.do_air_strike(pid, *unit, *target),
            Action::AirPillage { unit, target } => self.do_air_pillage(pid, *unit, *target),
            Action::PriorityTarget { unit, target } => self.do_priority_target(pid, *unit, *target),
            Action::AirPatrol { unit, to } => self.do_air_patrol(pid, *unit, *to),
            Action::Produce { city, item } => self.do_produce(pid, *city, item),
            Action::Buy {
                city,
                unit,
                formation,
                currency,
            } => self.do_buy_formation(pid, *city, unit, *formation, currency),
            Action::BuyBuilding {
                city,
                building,
                currency,
            } => self.do_buy_building(pid, *city, building, currency),
            Action::BuyDistrict {
                city,
                district,
                pos,
                currency,
            } => self.do_buy_district(pid, *city, district, *pos, currency),
            Action::BuyPlot { city, pos, .. } => self.do_buy_plot(pid, *city, *pos),
            Action::SwapTile { city, pos } => self.do_swap_tile(pid, *city, *pos),
            Action::Research { tech } => self.do_research(pid, tech),
            Action::Civic { civic } => self.do_civic(pid, civic),
            Action::DeclareWar { player } => self.do_declare_war(pid, *player),
            Action::DeclareWarWithCasusBelli {
                player,
                casus_belli,
            } => self.do_declare_war_with_casus_belli(pid, *player, casus_belli),
            Action::MakePeace { player } => self.do_sign_with_city_state(pid, *player),
            Action::Denounce { player } => self.do_denounce(pid, *player),
            Action::SendDelegation { player } => self.do_send_delegation(pid, *player),
            Action::SendEmbassy { player } => self.do_send_embassy(pid, *player),
            Action::ProposeDefensivePact { .. } => {
                Err("an Alliance is the only Defensive Pact there is".into())
            }
            Action::ProposeJointWar { player, target } => {
                self.do_propose_joint_war(pid, *player, *target)
            }
            Action::RequestPromise { player, promise } => {
                self.do_request_promise(pid, *player, promise)
            }
            Action::DemandGold { player, gold } => self.do_demand_gold(pid, *player, *gold),
            Action::ProposeDeal {
                player,
                give_gold,
                give_gpt,
                request_gold,
                request_gpt,
                open_borders,
                friendship,
                peace,
                alliance,
            } => self.do_propose_deal(
                pid,
                *player,
                *give_gold,
                *give_gpt,
                *request_gold,
                *request_gpt,
                *open_borders,
                *friendship,
                *peace,
                alliance.as_deref(),
            ),
            Action::PeaceTerms {
                player,
                offer,
                request,
            } => self.do_offer_peace_terms(pid, *player, offer, request),
            Action::AcceptDeal { deal } => self.do_accept_deal(pid, *deal),
            Action::RejectDeal { deal } => self.do_reject_deal(pid, *deal),
            Action::Trade {
                player,
                offer,
                request,
            } => self.do_trade(pid, *player, offer, request),
            Action::CongressVote {
                resolution,
                choice,
                votes,
            } => self.do_congress_vote(pid, resolution, choice, *votes),
            Action::CallSpecialSession { request } => self.do_call_special_session(pid, *request),
            Action::AssignSpy { spy, city } => self.do_assign_spy(pid, *spy, *city),
            Action::SpyMission {
                spy,
                mission,
                target,
            } => self.do_spy_mission(pid, *spy, mission, *target),
            Action::PromoteSpy { spy, promotion } => self.do_promote_spy(pid, *spy, promotion),
            Action::SpyEscape { spy, by } => self.do_spy_escape(pid, *spy, *by),
            Action::ChooseDedication { dedication } => self.do_choose_dedication(pid, dedication),
            Action::Fortify { unit } => self.do_fortify(pid, *unit),
            Action::UpgradeUnit { unit } => self.do_upgrade_unit(pid, *unit),
            Action::DisbandUnit { unit } => self.do_disband_unit(pid, *unit),
            Action::Promote { unit, promotion } => self.do_promote(pid, *unit, promotion),
            Action::Upgrade { unit, to } => self.do_upgrade(pid, *unit, to),
            Action::CombineUnits { unit, with } => self.do_combine_units(pid, *unit, *with),
            Action::LinkUnits { unit, with } => self.do_link_units(pid, *unit, *with),
            Action::UnlinkUnits { unit } => self.do_unlink_units(pid, *unit),
            Action::Government { government } => self.do_government(pid, government),
            Action::SlotPolicy { policy } => self.do_slot_policy(pid, *policy),
            Action::UnslotPolicy { policy } => self.do_unslot_policy(pid, policy),
            Action::TradeRoute { unit, city } => self.do_trade_route(pid, *unit, *city),
            Action::TransferTrader { unit, city } => self.do_transfer_trader(pid, *unit, *city),
            Action::SendEnvoy { player } => self.do_send_envoy(pid, *player),
            Action::LevyMilitary { player } => self.do_levy_military(pid, *player),
            Action::RecruitGreatPerson { kind } => self.do_recruit_great_person(pid, kind),
            Action::PatronizeGreatPerson { kind, currency } => {
                self.do_patronize_great_person(pid, kind, currency)
            }
            Action::PassGreatPerson { kind } => self.do_pass_great_person(pid, kind),
            Action::ChoosePantheon { belief } => self.do_choose_pantheon(pid, belief),
            Action::ChooseSecretSociety { society } => self.do_choose_secret_society(pid, society),
            Action::AssignGovernor { city } => self.do_assign_governor(pid, *city),
            Action::AppointGovernor { governor, city } => {
                self.do_appoint_governor(pid, governor, *city)
            }
            Action::ReassignGovernor { governor, city } => {
                self.do_reassign_governor(pid, governor, *city)
            }
            Action::PromoteGovernor {
                governor,
                promotion,
            } => self.do_promote_governor(pid, governor, promotion),
            Action::FoundReligion {
                follower,
                founder,
                city,
                third,
            } => self.do_found_religion(pid, follower, founder, *city, *third),
            Action::Spread { unit } => self.do_spread(pid, *unit),
            Action::TheologicalAttack { unit, target } => {
                self.do_theological_attack(pid, *unit, *target)
            }
            Action::CondemnHeretic { unit, target_unit } => {
                self.do_condemn_heretic(pid, *unit, *target_unit)
            }
            Action::PlunderTradeRoute { unit } => self.do_plunder_trade_route(pid, *unit),
            Action::HealReligious { unit } => self.do_heal_religious(pid, *unit),
            Action::RemoveHeresy { unit } => self.do_remove_heresy(pid, *unit),
            Action::LaunchInquisition { unit } => self.do_launch_inquisition(pid, *unit),
            Action::EvangelizeBelief { unit, belief } => {
                self.do_evangelize_belief(pid, *unit, belief)
            }
            Action::ConvertBarbarians { unit } => self.do_convert_barbarians(pid, *unit),
            Action::CityStrike { city, target } => self.do_city_strike(pid, *city, *target),
            Action::WmdStrike {
                city,
                target,
                thermonuclear,
            } => self.do_wmd_strike(pid, *city, *target, *thermonuclear),
            Action::AimMassDriver { site, ore } => self.do_aim_mass_driver(pid, *site, *ore),
            Action::MassDriverStrike { target } => self.do_mass_driver_strike(pid, *target),
            Action::BuildRailroad { unit } => self.do_build_railroad(pid, *unit),
            Action::BuildRoad { unit } => self.do_build_road(pid, *unit),
            Action::PillageRoad { unit } => self.do_pillage_road(pid, *unit),
            Action::RepairRoad { unit } => self.do_repair_road(pid, *unit),
            Action::RemoveImprovement { unit } => self.do_remove_improvement(pid, *unit),
            Action::EncampmentStrike { city, target } => {
                self.do_encampment_strike(pid, *city, *target)
            }
            Action::DistrictStrike {
                city,
                source,
                target,
            } => self.do_defending_district_strike(pid, *city, *source, *target),
            Action::KeepCity { city } => self.do_keep_city(pid, *city),
            Action::RazeCity { city } => self.do_raze_city(pid, *city),
            Action::LiberateCity { city } => self.do_liberate_city(pid, *city),
            Action::RestoreCity { city } => self.do_restore_city(pid, *city),
            Action::RefuseCity { city } => self.do_refuse_city(pid, *city),
            Action::EndTurn => {
                self.do_end_turn();
                Ok(())
            }
        }
    }

    /// Charge the people of `pid` for a blow that was struck.
    fn weary_of(&mut self, pid: usize, action: &Action, blow: Option<war_weariness::Blow>) {
        match action {
            Action::Attack { unit, .. }
            | Action::Ranged { unit, .. }
            | Action::AirStrike { unit, .. } => self.weary_of_blow(pid, *unit, blow),
            // Launching is the single most expensive thing you can do to your own people.
            Action::WmdStrike { .. } => self.weary_of_launch(pid, blow),
            _ => self.weary_of_city_shot(pid, blow),
        }
        self.weary_of_being_struck(pid, blow);
    }

    /// The action is done: bring up to date what hangs on it, and log it.
    fn settle(&mut self, pid: usize, action: &Action, before: Before) {
        // `producible_items` is intentionally retained across short
        // read-only decision helpers, rather than only one `QueryMemo`.
        // Any one of its prerequisites may have changed now.
        let mut menus = self.query_memo.producible.borrow_mut();
        match before.one_menu {
            Some(city) => menus.retain(|&(_, of), _| of != city),
            None => menus.clear(),
        }
        drop(menus);
        let ends_the_turn = matches!(action, Action::EndTurn);
        // A planning world's EndTurn keeps only what planning reads.
        // On a seat's private copy the close is the last thing the world
        // ever does: the plan harvest reads the actions logged before it,
        // so the monopoly census and the every-seat visibility sweep
        // below would be for nobody. On the rolling prepare world the
        // walk is an upkeep-only forward: with fog memory off the sweep's
        // one gameplay product is contact recording, and the authoritative
        // commit runs the very same sweep on the real world; a contact
        // that would first arise from mid-walk upkeep reaches the next
        // cycle's planning worlds one cycle later instead. Mid-turn
        // actions keep everything — the planning agent still reads its
        // own world while deliberating.
        let discarded_close = ends_the_turn && self.planning_role != PlanningRole::Off;
        if before.may_make_a_monopoly && !discarded_close {
            self.note_first_monopoly_moments();
        }
        // The war infobox is live during a turn, not only after End Turn.
        // Headless rollouts switch that off and rely on the unconditional syncs
        // at declarations, peaces, and turn boundaries.
        if self.track_war_ledger && action.may_change_military_strength() {
            self.sync_war_log();
        }
        if !discarded_close {
            // Of a live plan's close only what its own side sees is read.
            self.defer_or_refresh_visibility(pid, ends_the_turn && !self.close_unread);
        }
        if let Some(position) = before.work_site {
            self.log.record_work_site(position);
        }
        if before.next_id != self.next_id && self.log.tracks_creations() {
            for id in before.next_id..self.next_id {
                if let Some((owner, placement)) = crate::actionlog::Placement::at(self, id) {
                    self.log.record_creation(id, owner, placement);
                }
            }
        }
        self.log.push(pid, action.clone());
    }
}
