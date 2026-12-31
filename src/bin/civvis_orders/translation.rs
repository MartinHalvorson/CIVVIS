//! Every decision of the planner, as the order the host takes.
//!
//! [`translate_with_pos`] is a table: one arm to each `Action`, in the shape the
//! mod's `applyOrder` reads. Names are spelled in `names`, ids looked up in
//! `targets`. Each operation and its parameters were read from the installed game;
//! where that is not plain from the name, the arm says which file.
//!
//! There is no attack operation: a melee strike, a theological one and the capture
//! of a civilian are all a `MOVE_TO` onto the defended plot with the ATTACK modifier
//! (`Base/Assets/UI/Civ6Common.lua:152-163`), which the mod adds for these verbs.
//! Without it the unit walks next to the plot and stops.

use civvis::game::{native_war_statement, Action, DealItems, MIRRORED_SEAT};
use civvis::mirror::{self, LiveMirror, StateCity, StateSnapshot, StateUnit};
use civvis::{hex, Pos};
use std::collections::BTreeMap;

use super::{border_buy_ceiling, own_unit, passage_sale_floor, sale_floor, sale_verb, Order};

#[path = "translation/names.rs"]
mod names;
#[path = "translation/product.rs"]
mod product;
#[path = "translation/targets.rs"]
mod targets;
#[path = "translation/work_sale.rs"]
pub(crate) mod work_sale;

pub(crate) use names::*;
pub(crate) use targets::*;

pub(crate) fn translate(
    action: &Action,
    mirror_state: &LiveMirror,
    state: &StateSnapshot,
) -> Option<Order> {
    translate_with_pos(action, mirror_state, state, &mut BTreeMap::new())
}

/// `action` as an order, or `None` for one that is not sent; the caller counts those
/// by name in the turn's `skipped` note.
///
/// `running_pos` is where the units stand after the orders before this one.
pub(crate) fn translate_with_pos(
    action: &Action,
    mirror_state: &LiveMirror,
    state: &StateSnapshot,
    running_pos: &mut BTreeMap<u32, Pos>,
) -> Option<Order> {
    let mut bridge = Bridge {
        mirror: mirror_state,
        state,
        running_pos,
    };
    match action {
        // ---- a unit moves
        Action::MoveTo { unit, to } | Action::Move { unit, to } => bridge.step(*unit, *to),
        // Both landings set the origin of the next order. Each has its own
        // command (WorldInput_Expansion1.lua:36-42, WorldInput_Expansion2.lua:97-108).
        Action::Paradrop { unit, to } | Action::Jump { unit, to } => {
            let verb = if matches!(action, Action::Jump { .. }) {
                "MOVE_JUMP"
            } else {
                "PARADROP"
            };
            let landing = bridge.aim(*unit, verb, *to)?;
            bridge.running_pos.insert(*unit, *to);
            Some(landing)
        }
        Action::Swap { unit, other } => bridge.swap(*unit, *other),
        Action::AirRebase { unit, to } => bridge.aim(*unit, "REBASE", *to),
        // The shipped "Deploy": a fighter flies to a plot and intercepts from there.
        Action::AirPatrol { unit, to } => bridge.aim(*unit, "PATROL", *to),
        Action::LinkUnits { unit, with } => bridge.join(*unit, "ENTER_FORMATION", *with),
        Action::UnlinkUnits { unit } => bridge.act(*unit, "EXIT_FORMATION"),
        // Two standard units make a Corps and a third an Army
        // (`Game::can_combine_units`); the host has a command for each.
        Action::CombineUnits { unit, with } => {
            let verb = if bridge.is_standard(*unit) && bridge.is_standard(*with) {
                "FORM_CORPS"
            } else {
                "FORM_ARMY"
            };
            bridge.join(*unit, verb, *with)
        }

        // ---- a unit fights
        Action::Attack { unit, target } | Action::TheologicalAttack { unit, target } => {
            bridge.aim(*unit, "ATTACK", *target)
        }
        Action::Ranged { unit, target } => bridge.ranged(*unit, *target),
        // A ranged shot would hit the escort. The player targets its
        // support with the plot command in WorldInput_Expansion1.lua:100-106.
        Action::PriorityTarget { unit, target } => {
            bridge.aim_when_settled(*unit, "PRIORITY_TARGET", *target)
        }
        // Strategic bombing is an air attack too (`UnitPanel.lua:3629`).
        Action::AirStrike { unit, target } | Action::AirPillage { unit, target } => {
            bridge.aim(*unit, "AIR_ATTACK", *target)
        }
        Action::CoastalRaid { unit, target } => bridge.aim(*unit, "COASTAL_RAID", *target),
        // The host command has no parameters. Send the planned site as a
        // guard against plundering the wrong route after a shortened walk.
        Action::PlunderTradeRoute { unit } => {
            bridge.aim_when_settled(*unit, "PLUNDER_TRADE_ROUTE", bridge.stands(*unit)?)
        }
        Action::Pillage { unit } => bridge.act_when_settled(*unit, "PILLAGE"),
        Action::Fortify { unit } => bridge.fortify(*unit),
        Action::CityStrike { city, target } => {
            bridge.city("city_strike", *city, None, Some(plot(*target)))
        }
        // The mod finds the Encampment among the city's districts.
        Action::EncampmentStrike { city, target } => {
            bridge.city("encampment_strike", *city, None, Some(plot(*target)))
        }
        Action::DistrictStrike {
            city,
            source,
            target,
        } => bridge.district_strike(*city, *source, *target),
        Action::WmdStrike {
            city,
            target,
            thermonuclear,
        } => bridge.launch(*city, *target, *thermonuclear),

        // ---- a unit works
        Action::FoundCity { unit } => bridge.act_when_settled(*unit, "FOUND_CITY"),
        Action::Improve { unit, improvement } => {
            bridge.act_when_settled(*unit, civ6_improve_verb(improvement))
        }
        Action::ImproveBeside {
            unit,
            improvement,
            pos,
        } => bridge.aim_when_settled(*unit, civ6_improve_verb(improvement), *pos),
        Action::RepairImprovement { unit } => bridge.act_when_settled(*unit, "REPAIR"),
        Action::BuildRailroad { unit } => bridge.aim(*unit, "BUILD_RAILROAD", bridge.stands(*unit)?),
        Action::BuildRoad { unit } => bridge.aim(*unit, "BUILD_ROAD", bridge.stands(*unit)?),
        Action::PillageRoad { unit } => bridge.aim(*unit, "PILLAGE_ROUTE", bridge.stands(*unit)?),
        Action::RepairRoad { unit } => bridge.aim(*unit, "REPAIR_ROUTE", bridge.stands(*unit)?),
        Action::RemoveImprovement { unit } => {
            let at = bridge.stands(*unit)?;
            let old = bridge.mirror.game.map.get(at)?.improvement?;
            let name = civ6_improvement_type(&old);
            bridge.aim(*unit, format!("REMOVE_IMPROVEMENT:{name}"), at)
        }
        Action::ClearContamination { unit } => bridge.act(*unit, "CLEAR_CONTAMINATION"),
        Action::ContributeProject { unit, city } => bridge.contribute_project(*unit, *city),
        Action::ContributeDistrict { unit, city } => bridge.contribute_district(*unit, *city),
        // The host takes the plot of the city a Trader goes to.
        Action::TradeRoute { unit, city } => {
            bridge.aim(*unit, "TRADE_ROUTE", bridge.city_pos(*city)?)
        }
        Action::TransferTrader { unit, city } => {
            bridge.aim(*unit, "TELEPORT_TO_CITY", bridge.city_pos(*city)?)
        }
        Action::PerformConcert { unit } => bridge.act_when_settled(*unit, "TOURISM_BOMB"),
        Action::RetireGreatPerson { unit } => bridge.act(*unit, "ACTIVATE_GREAT_PERSON"),
        Action::UpgradeUnit { unit } => bridge.act_when_settled(*unit, "UPGRADE"),
        Action::DisbandUnit { unit } => bridge.act(*unit, "DELETE"),
        // A Spy's id is its unit's (`seat_live_spies`).
        Action::Promote { unit, promotion }
        | Action::PromoteSpy {
            spy: unit,
            promotion,
        } => {
            let promotion = civ6_unit_promotion_name(promotion.as_str());
            bridge.act(*unit, format!("PROMOTE:{promotion}"))
        }
        Action::AssignSpy { spy, city } => {
            bridge.aim(*spy, "SPY_TRAVEL_NEW_CITY", bridge.city_pos(*city)?)
        }
        // The engine's missions are the host's, in small letters. Without the plot
        // a mission does nothing and says nothing.
        Action::SpyMission {
            spy,
            mission,
            target,
        } => bridge.aim(*spy, format!("SPY_{}", mission.to_uppercase()), *target),

        // ---- a religious unit acts where it stands, so nothing else crosses
        Action::Spread { unit } => bridge.act(*unit, "SPREAD_RELIGION"),
        Action::HealReligious { unit } => bridge.act(*unit, "RELIGIOUS_HEAL"),
        Action::RemoveHeresy { unit } => bridge.act(*unit, "REMOVE_HERESY"),
        Action::CondemnHeretic { unit, .. } => bridge.act(*unit, "CONDEMN_HERETIC"),
        Action::LaunchInquisition { unit } => bridge.act(*unit, "LAUNCH_INQUISITION"),
        Action::ConvertBarbarians { unit } => bridge.act(*unit, "CONVERT_BARBARIANS"),
        // The host then asks which belief; the mod answers with this one.
        Action::EvangelizeBelief { unit, belief } => {
            let belief = civ6_belief_type(belief);
            bridge.act(*unit, format!("EVANGELIZE_BELIEF:{belief}"))
        }

        // ---- a city
        Action::Produce { city, item } => {
            let name = civ6_live_build_name(item, &mirror_state.game, *city)?;
            bridge.city("produce", *city, Some(name), civ6_build_pos(item))
        }
        // For a unit `x` is the formation: 0 standard, 1 Corps, 2 Army.
        Action::Buy {
            city,
            unit,
            formation,
            currency,
        } => {
            let formation = Some((*formation as i32, -1));
            bridge.buy(*city, currency, civ6_unit_type(unit), formation)
        }
        Action::BuyBuilding {
            city,
            building,
            currency,
        } => bridge.buy(*city, currency, civ6_building_type(building), None),
        Action::BuyDistrict {
            city,
            district,
            pos,
            currency,
        } => bridge.buy(
            *city,
            currency,
            civ6_district_type(district),
            Some(plot(*pos)),
        ),
        Action::SwapTile { city, pos } => bridge.swap_tile(*city, *pos),
        Action::BuyPlot { city, pos, cost } => {
            let cap = format!("GOLD_CAP={cost:.6}");
            bridge.city("buy_plot", *city, Some(cap), Some(plot(*pos)))
        }
        Action::KeepCity { city } => bridge.dispose(*city, "KEEP"),
        Action::RazeCity { city } => bridge.dispose(*city, "RAZE"),
        Action::LiberateCity { city } => bridge.dispose(*city, "LIBERATE"),
        Action::RestoreCity { city } => bridge.dispose(*city, "RESTORE"),

        // ---- the empire
        Action::Research { tech, .. } => seat("research", civ6_tech_name(tech.as_str())),
        Action::Civic { civic, .. } => seat("civic", civ6_civic_name(civic.as_str())),
        Action::Government { government } => {
            seat("government", civ6_government_name(government))
        }
        Action::ChoosePantheon { belief } => seat("pantheon", civ6_belief_type(belief)),
        Action::ChooseDedication { dedication } => {
            seat("dedication", civ6_dedication_name(dedication.as_str())?)
        }
        // The host founds where its Prophet stands, so the city is not sent.
        Action::FoundReligion {
            follower, founder, third, ..
        } => {
            // CivvisReligionFounding.confirm sends exactly two ADD_BELIEF
            // operations. Never silently discard a simulator-only third.
            if third.is_some() || !host_prophet_ready_to_found(state) {
                return None;
            }
            let (follower, founder) = (civ6_belief_type(follower), civ6_belief_type(founder));
            seat("religion", format!("{follower},{founder}"))
        }
        // CIVVIS pays for a Merchant and upgrades the Industry in one action.
        // Recruitment is a separate step in Civ VI. Carry the site with the
        // recruit, even though the simulated map already has the Corporation.
        Action::FoundCorporation { pos } => {
            super::corporation::enabled(state).then_some(())?;
            order(
                "gp_recruit",
                None,
                civ6_great_person_class("merchant"),
                Some(plot(*pos)),
            )
        }
        // The mod finds which person the class offers now.
        Action::RecruitGreatPerson { kind } => seat("gp_recruit", civ6_great_person_class(kind)),
        Action::PatronizeGreatPerson { kind, currency } if currency == "faith" => {
            seat("gp_patronize_faith", civ6_great_person_class(kind))
        }
        Action::PatronizeGreatPerson { kind, .. } => {
            seat("gp_patronize", civ6_great_person_class(kind))
        }
        // The mod passes on nobody but the person named.
        Action::PassGreatPerson { kind } => {
            let offers = state.great_person_offers.as_ref()?;
            let offer = offers.get(&civ6_great_person_class(kind))?;
            seat("gp_pass", offer.individual.clone()?)
        }
        Action::AppointGovernor { governor, city } => {
            let governor = mirror::civ6_governor_name(governor.as_str())?;
            let (city, owner) = host_city_target(mirror_state, state, *city)?;
            order("governor_appoint", Some(city), governor, Some((owner, -1)))
        }
        Action::ReassignGovernor { governor, city } => {
            let governor = mirror::civ6_governor_name(governor.as_str())?;
            let (city, owner) = host_city_target(mirror_state, state, *city)?;
            order("governor_assign", Some(city), governor, Some((owner, -1)))
        }
        Action::PromoteGovernor {
            governor,
            promotion,
        } => {
            let governor = mirror::civ6_governor_name(governor.as_str())?;
            let promotion = mirror::civ6_governor_promotion_for_ruleset(
                mirror_state.game.base_ruleset,
                promotion.as_str(),
            )?;
            seat("governor_promote", format!("{governor},{promotion}"))
        }

        // ---- the other players
        Action::DeclareWar { player } => bridge.player("war", *player, "DECLARE"),
        // The casus belli crosses: Canada may not declare a surprise war.
        Action::DeclareWarWithCasusBelli {
            player,
            casus_belli,
        } => bridge.player("war", *player, native_war_statement(casus_belli)?),
        Action::MakePeace { player } => bridge.player("peace", *player, "MAKE_PEACE"),
        Action::ProposeJointWar { player, target } => {
            super::joint_war::invite(mirror_state, state, *player, *target)
        }
        // The planner makes peace, friends and allies by a deal, so that the other
        // side's own valuation answers. The host has a session for each; an alliance
        // asks for the friendship first while there is none
        // (`DiplomacyActionView_Expansion1.lua:141-217`). No other deal crosses.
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
        } => {
            let free = [give_gold, give_gpt, request_gold, request_gpt]
                .iter()
                .all(|gold| **gold <= 0.0);
            match alliance {
                _ if *peace => bridge.player("peace", *player, "MAKE_PEACE"),
                _ if !free => None,
                Some(kind) => {
                    if kind == "military" && state.seat.no_military_alliance == Some(true) {
                        return None;
                    }
                    bridge.player("alliance", *player, civ6_alliance_type(kind)?)
                }
                None if *friendship && !open_borders => {
                    bridge.player("friendship", *player, "DECLARE_FRIEND")
                }
                None => None,
            }
        }
        Action::Trade {
            player,
            offer,
            request,
        } => bridge.trade(*player, offer, request),
        Action::SendDelegation { player } => {
            bridge.player("delegation", *player, "DIPLOMATIC_DELEGATION")
        }
        Action::SendEmbassy { player } => {
            bridge.player("delegation", *player, "RESIDENT_EMBASSY")
        }
        Action::Denounce { player } => bridge.player("denounce", *player, "DENOUNCE"),
        // One order to an envoy.
        Action::SendEnvoy { player } => bridge.minor("envoy", *player, "GIVE_INFLUENCE_TOKEN"),
        // The mod pays the host's own price, or refuses.
        Action::LevyMilitary { player } => bridge.minor("levy", *player, "LEVY_MILITARY"),
        // Only the host's current, unblocked offer for our own civilization
        // crosses. Calling a hostile Emergency can put its members at war.
        Action::CallSpecialSession { request } => {
            let cost = civvis::game::SPECIAL_SESSION_FAVOR;
            if *request != mirror::HOST_AID_REQUEST
                || state.frame != 0
                || state.request_aid_cost != Some(cost)
                || !state.favor.is_some_and(|f| f.is_finite() && f >= cost)
            {
                return None;
            }
            seat("request_aid", "WC_EMERGENCY_REQUEST_AID")
        }

        Action::MoveProduct { from, to, product } => product::transfer(&bridge, *from, *to, product),

        // ---- not sent
        //
        // No wildcard: a new `Action` does not compile until it has an arm above or
        // a reason here. Air strikes, swaps, coastal raids and nuclear strikes each
        // reached the live board as nothing at all while this match ended in `_`.
        //
        // The mod answers the host's popups and posts its own Governors, and the
        // harness ends the turn.
        Action::AcceptDeal { .. }
        | Action::RejectDeal { .. }
        | Action::CongressVote { .. }
        | Action::EndTurn
        | Action::AssignGovernor { .. }
        // The caller folds every policy change into one order for the deck.
        | Action::SlotPolicy { .. }
        | Action::UnslotPolicy { .. }
        // CivvisK.leadSociety spends the host's Governor Title before planning.
        | Action::ChooseSecretSociety { .. }
        // CIVVIS's own Future Era.
        | Action::AimMassDriver { .. }
        | Action::MassDriverStrike { .. }
        // Orders the host has and the bridge does not send yet.
        | Action::DemandGold { .. }
        | Action::PeaceTerms { .. }
        | Action::RefuseCity { .. }
        | Action::ProposeDefensivePact { .. }
        | Action::RequestPromise { .. }
        | Action::SpyEscape { .. }
        | Action::Upgrade { .. } => None,
    }
}

fn plot(pos: Pos) -> (i32, i32) {
    hex::axial_to_offset(pos.0, pos.1)
}

fn order(
    kind: &'static str,
    subject: Option<i64>,
    verb: impl Into<String>,
    pos: Option<(i32, i32)>,
) -> Option<Order> {
    Some(Order {
        kind,
        subject,
        verb: Some(verb.into()),
        pos,
    })
}

/// An order of the empire's own, with nothing to point at.
fn seat(kind: &'static str, verb: impl Into<String>) -> Option<Order> {
    order(kind, None, verb, None)
}

/// What a decision is translated with: the planning board, the host's own frame, and
/// where the units stand by now.
struct Bridge<'a> {
    mirror: &'a LiveMirror,
    state: &'a StateSnapshot,
    running_pos: &'a mut BTreeMap<u32, Pos>,
}

impl Bridge<'_> {
    fn unit(&self, unit: u32, verb: impl Into<String>, pos: Option<(i32, i32)>) -> Option<Order> {
        let unit = *self.mirror.civ6_of.get(&unit)?;
        order("unit", Some(unit), verb, pos)
    }

    /// A unit's order that needs nothing but the unit.
    fn act(&self, unit: u32, verb: impl Into<String>) -> Option<Order> {
        self.unit(unit, verb, None)
    }

    /// A unit's order aimed at a plot.
    fn aim(&self, unit: u32, verb: impl Into<String>, at: Pos) -> Option<Order> {
        self.unit(unit, verb, Some(plot(at)))
    }

    /// Whether an unfortified unit without a move earlier in this plan still
    /// has an in-flight host walk on a replan frame (`frame > 0`).
    fn busy_host_walk(&self, unit: u32, host_unit: i64) -> bool {
        self.state.frame > 0
            && !self.running_pos.contains_key(&unit)
            && own_unit(self.state, host_unit).is_some_and(|actor| {
                actor.activity.as_deref() == Some("operation")
                    && !actor.fortified
                    && actor.fortify_turns == 0
            })
    }

    fn act_when_settled(&self, unit: u32, verb: impl Into<String>) -> Option<Order> {
        let order = self.act(unit, verb)?;
        (!self.busy_host_walk(unit, order.subject?)).then_some(order)
    }

    fn aim_when_settled(&self, unit: u32, verb: impl Into<String>, at: Pos) -> Option<Order> {
        let order = self.aim(unit, verb, at)?;
        (!self.busy_host_walk(unit, order.subject?)).then_some(order)
    }

    /// A unit's order aimed at another of our units: not a plot, but that unit's
    /// owner and id.
    fn join(&self, unit: u32, verb: &str, with: u32) -> Option<Order> {
        let with = *self.mirror.civ6_of.get(&with)?;
        self.unit(
            unit,
            verb,
            Some((self.state.seat.local_player, with as i32)),
        )
    }

    fn city(
        &self,
        kind: &'static str,
        city: u32,
        verb: Option<String>,
        pos: Option<(i32, i32)>,
    ) -> Option<Order> {
        Some(Order {
            kind,
            subject: Some(host_city_id(self.mirror, city)?),
            verb,
            pos,
        })
    }

    // The donor's host id binds this to the purchase city at planning
    // time. The dispatcher checks both the current offer and idle status.
    fn swap_tile(&self, city: u32, at: Pos) -> Option<Order> {
        if !self.state.seat.plot_swap || !self.state.seat.tile_delta {
            return None;
        }
        let to = host_city_id(self.mirror, city)?;
        let donor = self.mirror.game.map.get(at)?.owner_city?;
        let from = host_city_id(self.mirror, donor)?;
        let cities = &self.state.cities;
        let target = cities.iter().find(|c| c.id == to)?;
        let pos = plot(at);
        if from == to
            || !cities.iter().any(|c| c.id == from)
            || target
                .swap_plots
                .as_ref()
                .is_some_and(|plots| !plots.contains(&pos))
        {
            return None;
        }
        order("swap_plot", Some(to), format!("FROM={from}"), Some(pos))
    }

    /// An order about another player. One the host has not shown us crosses without
    /// a subject, and the mod refuses it by name.
    fn player(&self, kind: &'static str, player: usize, verb: &str) -> Option<Order> {
        let player = host_player_target(self.mirror, self.state, player);
        order(kind, player, verb, None)
    }

    fn minor(&self, kind: &'static str, player: usize, verb: &str) -> Option<Order> {
        let minor = host_minor_target(self.mirror, self.state, player)?;
        order(kind, Some(minor), verb, None)
    }

    fn city_pos(&self, city: u32) -> Option<Pos> {
        Some(self.mirror.game.cities.get(&city)?.pos)
    }

    /// Neither a Corps nor an Army, by the tier the host reported.
    fn is_standard(&self, unit: u32) -> bool {
        let unit = self.mirror.game.units.get(&unit);
        unit.is_none_or(|unit| unit.formation == 0)
    }

    /// Where a unit stands after the orders before this one.
    fn stands(&self, unit: u32) -> Option<Pos> {
        let opening = || self.mirror.game.units.get(&unit).map(|unit| unit.pos);
        self.running_pos.get(&unit).copied().or_else(opening)
    }

    /// A move onto the unit's own tile is not sent: the host refuses it and the unit
    /// loses its turn. The way back in `A -> B -> A` is no such move.
    fn step(&mut self, unit: u32, to: Pos) -> Option<Order> {
        if self.stands(unit) == Some(to) {
            return None;
        }
        let verb = if move_captures(&self.mirror.game, unit, to) {
            "CAPTURE"
        } else {
            "MOVE_TO"
        };
        let order = self.aim(unit, verb, to)?;
        self.running_pos.insert(unit, to);
        Some(order)
    }

    /// `UNITOPERATION_SWAP_UNITS` takes the partner's plot (`Civ6Common.lua:160`).
    fn swap(&mut self, unit: u32, other: u32) -> Option<Order> {
        let partner = self.stands(other)?;
        let order = self.aim(unit, "SWAP", partner)?;
        if let Some(here) = self.stands(unit) {
            self.running_pos.insert(unit, partner);
            self.running_pos.insert(other, here);
        }
        Some(order)
    }

    /// The host refuses a unit that has no movement left, is embarked, or stands
    /// fortified or alert already. On a replan an `operation` is still under way,
    /// and will use the movement up.
    fn fortify(&self, unit: u32) -> Option<Order> {
        let order = self.act(unit, "FORTIFY")?;
        let refused = own_unit(self.state, order.subject?).is_some_and(|actor| {
            actor.moves <= 0.0
                || actor.embarked == Some(true)
                || actor.fortified
                || actor.fortify_turns > 0
                || match actor.activity.as_deref() {
                    Some("sentry" | "hold") => true,
                    Some("operation") => self.state.frame > 0,
                    _ => false,
                }
        });
        (!refused).then_some(order)
    }

    /// On a replan frame (`frame > 0`), an unfortified unit still reading
    /// `activity == "operation"` has an in-flight host walk whose movement
    /// drain may not have flushed yet (`Base/Assets/UI/Civ6Common.lua:148`,
    /// `UnitManager.CanStartOperation(..., UnitOperationTypes.RANGE_ATTACK)`
    /// refuses or drops the shot while the move operation is still active).
    /// Fortified units (`fortified || fortify_turns > 0`) also report
    /// `activity == "operation"` (`UNITOPERATION_FORTIFY`) and legitimately
    /// wake to fire, so only unfortified mid-operation units wait for their
    /// walk to finish.
    fn ranged(&self, unit: u32, target: Pos) -> Option<Order> {
        self.aim_when_settled(unit, "RANGE_ATTACK", target)
    }

    /// Only spend a charge observed by the host. A simulated arrival or
    /// newly purchased unit must wait for the next board.
    fn contributor_and_city(&self, unit: u32, city: u32) -> Option<(&StateUnit, &StateCity)> {
        let actor = own_unit(self.state, *self.mirror.civ6_of.get(&unit)?)?;
        if actor.build_charges? <= 0 {
            return None;
        }
        let city = host_city_id(self.mirror, city)?;
        let city = self.state.cities.iter().find(|host| host.id == city)?;
        Some((actor, city))
    }

    /// The Royal Society's `PROJECT_PRODUCTION` acts where the Builder stands and
    /// takes no parameter; the plot crosses for the mod to check.
    fn contribute_project(&self, unit: u32, city: u32) -> Option<Order> {
        let (actor, city) = self.contributor_and_city(unit, city)?;
        if actor.kind != "UNIT_BUILDER" {
            return None;
        }
        let here = (actor.x, actor.y);
        let runs = city.producing.as_deref()?.starts_with("PROJECT_");
        let on_district = city
            .districts
            .iter()
            .any(|d| d.complete && !d.pillaged && (d.x, d.y) == here);
        if !runs || !on_district {
            return None;
        }
        self.unit(unit, "CONTRIBUTE_PROJECT", Some(here))
    }

    /// Gathering Storm lists Engineer targets in District_BuildChargeProductions
    /// and Building_BuildChargeProductions. The barrier and Qin's early Wonders
    /// each have their own command. A repair can share a new build's location.
    fn contribute_district(&self, unit: u32, cid: u32) -> Option<Order> {
        // The plan may already have changed the queue and moved from an
        // eligible plot to another. Require a fresh observation after movement
        // so the old site cannot spend a charge meant for the new one.
        if self.running_pos.contains_key(&unit) {
            return None;
        }
        let (actor, city) = self.contributor_and_city(unit, cid)?;
        if actor.moves <= 0.0 {
            return None;
        }
        let here = (actor.x, actor.y);
        let head = city.producing.as_deref()?;
        match actor.kind.as_str() {
            "UNIT_BUILDER" if self.state.seat.civ == "CIVILIZATION_AZTEC" => {}
            "UNIT_BUILDER" if self.state.seat.leader == "LEADER_QIN" => {
                let game = &self.mirror.game;
                let site = game.first_emperor_site(MIRRORED_SEAT, cid)?;
                let item = game.cities[&cid].queue.first()?;
                if here != plot(site)
                    || here == (city.x, city.y)
                    || civ6_build_name(item).as_deref() != Some(head)
                    || city.wonders.iter().any(|w| w.kind == head)
                {
                    return None;
                }
                return self.unit(unit, "CONTRIBUTE_WONDER", Some(here));
            }
            "UNIT_MILITARY_ENGINEER" => match head {
                "BUILDING_FLOOD_BARRIER" => {
                    if here != (city.x, city.y) || city.buildings.iter().any(|b| b == head) {
                        return None;
                    }
                    return self.unit(unit, "CONTRIBUTE_BUILDING", Some(here));
                }
                "DISTRICT_AQUEDUCT" | "DISTRICT_BATH" | "DISTRICT_CANAL" | "DISTRICT_DAM" => {}
                _ => return None,
            },
            _ => return None,
        }
        let on_foundation = city
            .districts
            .iter()
            .any(|d| d.kind == head && !d.complete && !d.pillaged && (d.x, d.y) == here);
        if !on_foundation {
            return None;
        }
        self.unit(unit, "CONTRIBUTE_DISTRICT", Some(here))
    }

    fn buy(
        &self,
        city: u32,
        currency: &str,
        name: String,
        pos: Option<(i32, i32)>,
    ) -> Option<Order> {
        match currency {
            "gold" => self.city("purchase", city, Some(name), pos),
            "faith" => self.city("purchase_faith", city, Some(name), pos),
            _ => None,
        }
    }

    /// A captured city's fate: one host command with a flag for each answer
    /// (`Base/Assets/UI/Popups/RazeCity.lua:17-48`). LIBERATE gives it to its
    /// founder. The plot crosses so that the next frame can say who holds it.
    fn dispose(&self, city: u32, verb: &str) -> Option<Order> {
        let pos = plot(self.city_pos(city)?);
        self.city("city", city, Some(verb.to_string()), Some(pos))
    }

    fn district_strike(&self, city: u32, source: Pos, target: Pos) -> Option<Order> {
        let live = self.mirror.game.cities.get(&city)?;
        let gun = live.defending_districts.iter().find(|d| d.pos == source)?;
        let stands = |(kind, pos): (&_, &Pos)| *kind == gun.kind && *pos == source;
        if !live.districts.iter().any(stands) {
            return None;
        }
        let (x, y) = plot(source);
        let source = Some(format!("{x}:{y}"));
        self.city("district_strike", city, source, Some(plot(target)))
    }

    /// A carrier drops the device as a unit; a silo fires it as its city's command,
    /// aimed from the silo's plot (`WorldInput.lua:2162`, `:2264`). The engine picks
    /// the platform.
    fn launch(&self, city: u32, target: Pos, thermonuclear: bool) -> Option<Order> {
        let weapon = if thermonuclear {
            "WMD_THERMONUCLEAR_DEVICE"
        } else {
            "WMD_NUCLEAR_DEVICE"
        };
        let game = &self.mirror.game;
        let platforms = game.wmd_platforms(MIRRORED_SEAT, Some(city), target, thermonuclear);
        let platform = platforms.first()?;
        if let Some(carrier) = platform.unit {
            return self.aim(carrier, weapon, target);
        }
        let (x, y) = plot(platform.from);
        let verb = Some(format!("{x}:{y}:{weapon}"));
        self.city("wmd_strike", city, verb, Some(plot(target)))
    }

    /// A sale for the rival's gold, with the least we take in `x`, or a purchase
    /// of passage or one luxury, with the most we pay. A grant goes in the opposite
    /// direction from the passage we buy, even if both sides can already trade.
    fn trade(&self, player: usize, offer: &DealItems, request: &DealItems) -> Option<Order> {
        let game = &self.mirror.game;
        let seat = &self.state.seat;
        if seat.no_trading_all == Some(true) {
            return None;
        }
        let touches_gold = offer.gold > 0.0
            || offer.gold_per_turn > 0.0
            || request.gold > 0.0
            || request.gold_per_turn > 0.0;
        if seat.no_trading_gold == Some(true) && touches_gold {
            return None;
        }
        if seat.no_trading_favor == Some(true)
            && (offer.diplomatic_favor > 0.0 || request.diplomatic_favor > 0.0)
        {
            return None;
        }
        if seat.no_trading_strategics == Some(true)
            && offer
                .resources
                .keys()
                .chain(request.resources.keys())
                .any(|res| {
                    game.rules
                        .resources
                        .get(res.as_str())
                        .is_some_and(|spec| spec.class == "strategic")
                })
        {
            return None;
        }
        if seat.no_trading_luxuries == Some(true)
            && offer
                .resources
                .keys()
                .chain(request.resources.keys())
                .any(|res| {
                    game.rules
                        .resources
                        .get(res.as_str())
                        .is_some_and(|spec| spec.class == "luxury")
                })
        {
            return None;
        }
        if seat.no_trading_greatworks == Some(true)
            && (!offer.great_works.is_empty() || !request.great_works.is_empty())
        {
            return None;
        }
        if seat.no_trading_agreements == Some(true) && (offer.open_borders || request.open_borders)
        {
            return None;
        }
        if seat.no_trading_cities == Some(true)
            && (!offer.cities.is_empty() || !request.cities.is_empty())
        {
            return None;
        }
        let rival = || host_player_target(self.mirror, self.state, player);
        if !request.resources.is_empty() {
            return self.luxury_purchase(player, offer, request);
        }
        if !offer.great_works.is_empty() {
            return self.work_sale(player, offer, request);
        }
        if offer.open_borders {
            let target = mirror::host_rival_for_seat(
                self.state,
                player,
                mirror::modeled_major_player_count(game),
            )?;
            if target.at_war
                || target.person == Some(true)
                || target.open_borders_granted != Some(false)
            {
                return None;
            }
            let worth = game
                .trade_utilities(MIRRORED_SEAT, player, offer, request)
                .0;
            let floor = passage_sale_floor(offer, request, worth)?;
            return order(
                "sell",
                Some(target.player as i64),
                "OPEN_BORDERS",
                Some((floor, 0)),
            );
        }
        if let Some(goods) = sale_verb(offer) {
            let worth = game
                .trade_utilities(MIRRORED_SEAT, player, offer, request)
                .0;
            let floor = sale_floor(request, worth)?;
            return order("sell", rival(), goods, Some((floor, 0)));
        }
        let worth = game.passage_gold_value(MIRRORED_SEAT);
        let ceiling = border_buy_ceiling(offer, request, worth)?;
        order("buy", rival(), "OPEN_BORDERS", Some((ceiling, 0)))
    }

    /// The engine has already chosen a seller, a copy and a price. A generic
    /// luxury ask could substitute a different resource or commit future income.
    fn luxury_purchase(
        &self,
        player: usize,
        offer: &DealItems,
        request: &DealItems,
    ) -> Option<Order> {
        let game = &self.mirror.game;
        let (resource, &copies) = request.resources.first_key_value()?;
        if copies != 1
            || request.resources.len() != 1
            || game.rules.resources.get(resource)?.class != "luxury"
            || *request
                != (DealItems {
                    resources: request.resources.clone(),
                    ..Default::default()
                })
        {
            return None;
        }
        let target = mirror::host_rival_for_seat(
            self.state,
            player,
            mirror::modeled_major_player_count(game),
        )?;
        let name = format!("RESOURCE_{}", resource.to_ascii_uppercase());
        if target.at_war
            || target.person == Some(true)
            || target.luxury_asks_unpriced
            || !target.tradeable_luxuries.as_ref()?.contains(&name)
            || self
                .state
                .luxury_counts
                .as_ref()?
                .get(&name)
                .copied()
                .unwrap_or(0.0)
                != 0.0
        {
            return None;
        }
        let (ceiling, cash, gpt) = super::luxury_bid(self.state, offer)?;
        let gain = game
            .trade_utilities(MIRRORED_SEAT, player, offer, request)
            .0;
        if !gain.is_finite() || gain <= 0.25 {
            return None;
        }
        order(
            "buy",
            Some(target.player as i64),
            format!("{name};GPT_CAP={gpt}"),
            Some((ceiling, cash)),
        )
    }
}

/// Whether the host can take a `religion` order on this frame.
///
/// `UNITOPERATION_FOUND_RELIGION` wants a Pantheon and a Great Prophet with movement
/// left on an activation plot, and then uses the Prophet up. No Prophet at all is
/// therefore the state after that, when the host waits for the beliefs.
fn host_prophet_ready_to_found(state: &StateSnapshot) -> bool {
    let mut saw_prophet = false;
    let mut ready_prophet = false;
    for unit in &state.units {
        if !unit.kind.eq_ignore_ascii_case("UNIT_GREAT_PROPHET") {
            continue;
        }
        saw_prophet = true;
        let on_activation_plot = unit.great_person.as_ref().is_none_or(|gp| {
            gp.activation_plots
                .iter()
                .any(|p| p.distance == 0 || (p.x, p.y) == (unit.x, unit.y))
        });
        if unit.moves > 0.0 && on_activation_plot {
            ready_prophet = true;
            break;
        }
    }
    if !saw_prophet {
        return true;
    }
    state.pantheon.is_some() && ready_prophet
}
