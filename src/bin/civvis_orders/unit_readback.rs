//! What came back from the host about one unit's order, judged by its verb.

use civvis::mirror::StateUnit;
use serde_json::Value;

use super::*;

type Hex = (i32, i32);

/// A [`Readback`] with the unit it is about, found on both boards.
struct UnitReadback<'a> {
    all: &'a Readback<'a>,
    id: i64,
    /// The verb up to its colon, and what follows it: `IMPROVE`, `IMPROVEMENT_FARM`.
    op: &'a str,
    arg: &'a str,
    was: Option<&'a StateUnit>,
    now: Option<&'a StateUnit>,
}

impl Readback<'_> {
    pub(super) fn unit(&self) -> Verdict {
        let Some(id) = self.order.subject else {
            return Verdict::failed("no_subject");
        };
        let verb = self.verb();
        let (op, arg) = verb.split_once(':').unwrap_or((verb, ""));
        if unverifiable_unit_verb(op) {
            return Verdict::Unverifiable;
        }
        let unit = UnitReadback {
            all: self,
            id,
            op,
            arg,
            was: own_unit(self.before, id),
            now: own_unit(self.after, id),
        };
        unit.verdict()
    }
}

fn hex(unit: &StateUnit) -> Hex {
    (unit.x, unit.y)
}

/// The tile that an event of the host's log names.
fn event_hex(event: &Value) -> Option<Hex> {
    let read = |key: &str| i32::try_from(event[key].as_i64()?).ok();
    Some((read("x")?, read("y")?))
}

fn gone() -> Verdict {
    Verdict::failed("unit_gone")
}

impl<'a> UnitReadback<'a> {
    fn verdict(&self) -> Verdict {
        let Readback {
            order,
            turn,
            before,
            after,
            tiles,
            evidence,
            later,
        } = *self.all;
        match self.op {
            "MOVE_TO" | "CAPTURE" | "SWAP" | "REBASE" | "TELEPORT_TO_CITY" => match order.pos {
                Some(want) => self.walked_to(want),
                None => Verdict::failed("no_destination"),
            },
            "FOUND_CITY" => self.founded(),

            "ATTACK" | "RANGE_ATTACK" | "AIR_ATTACK" | "PRIORITY_TARGET" => self.strike(),
            "PARADROP" | "MOVE_JUMP" => match order.pos {
                Some(at) => self.still_ours(|unit| {
                    let reason = if self.op == "MOVE_JUMP" {
                        "not_jumped"
                    } else {
                        "not_paradropped"
                    };
                    Verdict::of(hex(unit) == at, reason)
                }),
                None => Verdict::failed("no_destination"),
            },
            "BUILD_RAILROAD" => {
                let Some(site) = order.pos else {
                    return Verdict::failed("no_railroad_site");
                };
                // A route from the opening sweep predates the order. The
                // Engineer spends no charge on rail, so only a later plot
                // observation can tell us what was actually built.
                let plot = tiles
                    .plot_later_in_turn(site, turn, before.frame)
                    .or_else(|| tiles.plot_observed_since(site, turn.saturating_add(1)));
                plot.map_or(Verdict::Unverifiable, |p| {
                    Verdict::of(
                        p.rt.as_deref() == Some("ROUTE_RAILROAD") && !p.rp,
                        "no_railroad",
                    )
                })
            }
            "BUILD_ROAD" | "PILLAGE_ROUTE" | "REPAIR_ROUTE" | "REMOVE_IMPROVEMENT" => {
                let Some(site) = order.pos else {
                    return Verdict::failed("no_work_site");
                };
                // A walk may precede the work. Neither the starting tile nor
                // the loss of the unit proves anything about the destination.
                let Some(p) = tiles
                    .plot_later_in_turn(site, turn, before.frame)
                    .or_else(|| tiles.plot_observed_since(site, turn.saturating_add(1)))
                    .filter(|p| p.vis)
                else {
                    return Verdict::Unverifiable;
                };
                let route = p.rt.as_deref().is_some_and(|rt| !rt.is_empty());
                match self.op {
                    "BUILD_ROAD" => Verdict::of(
                        !p.rp
                            && matches!(
                                p.rt.as_deref(),
                                Some(
                                    "ROUTE_ANCIENT_ROAD"
                                        | "ROUTE_MEDIEVAL_ROAD"
                                        | "ROUTE_INDUSTRIAL_ROAD"
                                        | "ROUTE_MODERN_ROAD"
                                )
                            ),
                        "no_road",
                    ),
                    "PILLAGE_ROUTE" => Verdict::of(route && p.rp, "route_not_pillaged"),
                    "REPAIR_ROUTE" => Verdict::of(route && !p.rp, "route_not_repaired"),
                    _ => Verdict::of(p.im.is_none() && !p.np, "not_removed"),
                }
            }
            "COASTAL_RAID" => {
                // The raider stays at sea. The proof is the shore tile it named.
                let shore = order.pos.and_then(|pos| tiles.plot(pos));
                Verdict::of(shore.is_some_and(|plot| plot.p), "not_pillaged")
            }
            // A raider walks first and pillages where it ends, so either tile proves it.
            "PILLAGE" => {
                let pillaged = |unit: &StateUnit| tiles.plot(hex(unit)).is_some_and(|plot| plot.p);
                let done = self.was.is_some_and(pillaged) || self.now.is_some_and(pillaged);
                Verdict::of(done, "not_pillaged")
            }
            "WMD_NUCLEAR_DEVICE" | "WMD_THERMONUCLEAR_DEVICE" => Verdict::of(
                launch_landed(self.op, before, after, order.pos),
                "device_not_spent",
            ),

            "FORTIFY" => self.fortify(),
            "UPGRADE" => self.upgrade(),
            "PROMOTE" => self.promotion(),
            "DELETE" => Verdict::of(self.now.is_none(), "still_exists"),
            // Corps and Armies are single units, so their tier proves them and the number of
            // members does not. A missing tier proves nothing.
            "FORM_CORPS" | "FORM_ARMY" => self.still_ours(|unit| match unit.formation {
                Some(tier @ 0..=2) => {
                    let wanted = if self.op == "FORM_CORPS" { 1 } else { 2 };
                    Verdict::of(tier >= wanted, "military_formation_tier_too_low")
                }
                _ => Verdict::Unverifiable,
            }),
            "ENTER_FORMATION" => {
                self.still_ours(|unit| Verdict::of(unit.formation_count > 1, "not_in_formation"))
            }
            "EXIT_FORMATION" => self.exit_formation(),

            "REPAIR" => {
                verify_builder_repair(turn, before.frame, self.id, order.pos, tiles, evidence)
            }
            // A Merchant can also disappear by using its normal effect.
            // Only the requested upgrade proves the Corporation was founded.
            "IMPROVE" if self.arg == "IMPROVEMENT_CORPORATION" => {
                let Some(site) = order.pos else {
                    return Verdict::failed("no_destination");
                };
                match tiles
                    .plot_later_in_turn(site, turn, before.frame)
                    .or_else(|| tiles.plot_observed_since(site, turn.saturating_add(1)))
                {
                    Some(plot) => {
                        Verdict::of(plot.im.as_deref() == Some(self.arg), "no_improvement")
                    }
                    None => Verdict::Unverifiable,
                }
            }
            "IMPROVE" if self.work_did_not_start() => Verdict::Unverifiable,
            "IMPROVE"
            | "DESIGNATE_PARK"
            | "EXCAVATE"
            | "REMOVE_FEATURE"
            | "HARVEST_RESOURCE"
            | "PLANT_FOREST"
            | "CLEAR_CONTAMINATION" => Verdict::of(self.worked_the_land(), "no_improvement"),
            "TRADE_ROUTE" => {
                host_trade_route_receipts::verify(self.id, order.pos, before, after, later.states)
            }

            // `generals-lead-the-army`: the General is still ours after the frame.
            "KEEP_GREAT_PERSON" => Verdict::of(self.now.is_some(), "general_gone"),
            "ACTIVATE_GREAT_PERSON" => {
                let charges = |unit: &StateUnit| Some(unit.great_person.as_ref()?.charges);
                let done = self.spent(charges) || great_work_made(self.was, before, after);
                Verdict::of(done, "not_activated")
            }
            // A Guru heals from a pool of its own. Its spread charges read 0.
            "RELIGIOUS_HEAL" => self.religious_charge(|unit| unit.heal_charges),
            "SPREAD_RELIGION" | "REMOVE_HERESY" => {
                self.religious_charge(|unit| unit.spread_charges)
            }
            "LAUNCH_INQUISITION" | "CONVERT_BARBARIANS" => {
                Verdict::of(self.spent(|unit| unit.spread_charges), "charge_not_spent")
            }
            // A soldier has no charge to read. The host logs the unit it removed; a target
            // out of sight, or a lost soldier, would prove nothing.
            "CONDEMN_HERETIC" => {
                let removed = self.events("condemn_removed").any(|event| {
                    event["target_player"].as_u64().is_some() && event["target"].as_u64().is_some()
                });
                Verdict::of(removed, "no_condemn_removal")
            }
            _ => Verdict::Unverifiable,
        }
    }

    /// What the host logged under `kind` about this unit on the order's turn.
    fn events(&self, kind: &'a str) -> impl Iterator<Item = &'a Value> {
        let id = self.id;
        let logged = self.all.events(kind);
        logged.filter(move |event| event["unit"].as_i64() == Some(id))
    }

    fn still_ours(&self, judge: impl FnOnce(&StateUnit) -> Verdict) -> Verdict {
        self.now.map_or_else(gone, judge)
    }

    fn stands_on(&self, hex_: Hex) -> bool {
        self.now.is_some_and(|unit| hex(unit) == hex_)
    }

    /// Whether the unit has fewer charges, or used its last one and is gone.
    fn spent<T: PartialOrd>(&self, charges: impl Fn(&StateUnit) -> Option<T>) -> bool {
        let left = (self.was.and_then(&charges), self.now.and_then(&charges));
        self.now.is_none() || matches!(left, (Some(before), Some(after)) if after < before)
    }

    fn new_city_at(&self, site: Hex) -> bool {
        own_city_at(self.all.after, site).is_some() && own_city_at(self.all.before, site).is_none()
    }

    fn founded(&self) -> Verdict {
        let all = self.all;
        let Some(site) = all.order.pos.or_else(|| self.was.map(hex)) else {
            return Verdict::Unverifiable;
        };
        // The host checks the requested plot even if the walk ends one tile
        // short. A city elsewhere could be a conquest or another Settler's.
        if !self.new_city_at(site) {
            // Older rows omit the destination. The Settler could have
            // walked before founding, so its starting tile is only a hint.
            if all.order.pos.is_none()
                && self.now.is_none()
                && all.after.cities.len() > all.before.cities.len()
            {
                return Verdict::Unverifiable;
            }
            return Verdict::failed("no_city");
        }
        // A second look can predate the new city. Without a receipt naming
        // the issuing frame we cannot tell which request founded it.
        let mut possible = all
            .later
            .frames
            .iter()
            .filter(|frame| own_city_at(&frame.before, site).is_none())
            .flat_map(|frame| {
                frame.orders.iter().filter(move |order| {
                    order.kind == "unit"
                        && order.verb == all.order.verb
                        && order.subject.is_some_and(|id| {
                            order.pos.or_else(|| own_unit(&frame.before, id).map(hex)) == Some(site)
                        })
                })
            });
        if possible.nth(1).is_some() {
            Verdict::Unverifiable
        } else {
            Verdict::Verified
        }
    }

    fn improved(&self, site: Hex) -> bool {
        let mut improved = self.all.events("improved");
        improved.any(|event| event_hex(event) == Some(site))
    }

    fn walked_to(&self, want: Hex) -> Verdict {
        // A move that ended there is done, even if we moved the unit on in a later frame, or
        // lost it.
        let reached = self.was.is_some() && self.all.later.move_reached;
        let there = self.stands_on(want);
        match self.op {
            "MOVE_TO" if there || reached => Verdict::Verified,
            "MOVE_TO" => self.fell_short_of(want),
            "CAPTURE" if there || reached || self.civilian_taken_at(want) => Verdict::Verified,
            "CAPTURE" => self.still_ours(|_| Verdict::failed("not_captured")),
            // Either half proves a swap.
            "SWAP" if there || self.partner_took_our_tile(want) => Verdict::Verified,
            "SWAP" => self.still_ours(|_| match self.was {
                Some(_) => Verdict::failed("not_swapped"),
                None => Verdict::Unverifiable,
            }),
            "REBASE" => self.still_ours(|_| Verdict::of(there, "not_rebased")),
            _ => self.still_ours(|unit| {
                let at_home =
                    unit.kind == "UNIT_TRADER" && own_city_at(self.all.after, want).is_some();
                Verdict::of(there && at_home, "trade_origin_not_changed")
            }),
        }
    }

    /// A `MOVE_TO` whose unit does not stand on `want`.
    fn fell_short_of(&self, want: Hex) -> Verdict {
        // A later route can end closer to a forbidden tile. Check the
        // issuing frame before inferring progress from the final position.
        if self
            .events("order_refused")
            .any(|event| host_move_refusal::would_declare_war(event, self.all.before.frame, want))
        {
            return Verdict::failed("would_declare_war");
        }
        let (was, now) = match (self.was, self.now) {
            (Some(was), Some(now)) => (was, now),
            // A Settler founds where it walked to, and a Builder spends its last charge
            // there. Both are used up by what they walked for.
            (Some(was), None) => {
                let built = was.kind == "UNIT_BUILDER" && self.also_builds() && self.improved(want);
                return Verdict::of(built || self.new_city_at(want), "unit_gone");
            }
            // First seen on a later board, so there is no start to measure from.
            (None, _) => return Verdict::Unverifiable,
        };
        let Readback {
            order,
            turn,
            before,
            evidence,
            later,
            ..
        } = *self.all;
        let (start, end) = (
            offset_distance(hex(was), want),
            offset_distance(hex(now), want),
        );
        let fled = was.kind == "UNIT_SETTLER"
            && settler_capture_escape_reached(evidence, turn, self.id, want, hex(now));
        if fled || start == 0 {
            return Verdict::Verified;
        }
        // Another plan can move the unit nearer to a tile it could not
        // reach or farther away. Keep the first leg's explicit refusal.
        // An actual visit to the target was checked before fell_short_of.
        if later.moved
            && hex(now) != hex(was)
            && self
                .events("order_refused")
                .any(|event| host_move_refusal::no_path_from(event, before.frame, hex(was), want))
            && host_move_refusal::unique_target(order, later.same_turn_orders)
        {
            return Verdict::failed("host_refused_no_path");
        }
        if end < start {
            return Verdict::Verified;
        }
        if end > start {
            return Verdict::failed("moved_away");
        }
        if later.moved {
            // The end alone cannot tell our own later move from a step that never happened.
            return Verdict::failed("superseded_by_move");
        }
        let step = host_move_refusal::Key {
            turn,
            frame: before.frame,
            unit: self.id,
            to: want,
        };
        let only_one = host_move_refusal::unique_target(order, later.same_turn_orders);
        if let Some(why) = host_move_refusal::reason(evidence, step, hex(was), only_one) {
            return Verdict::Failed(why);
        }
        // A lateral detour around an obstacle/river/unit at equal hex distance
        // genuinely actuated the move (`host_move` moved the unit to a
        // different tile without refusal) and must not feed false `did_not_move`
        // strikes into `HostOrderRefusals`. Standstills and bounce-backs
        // (`hex(now) == hex(was)`) still fail as `did_not_move`.
        if hex(now) != hex(was) && later.move_progressed {
            return Verdict::Verified;
        }
        Verdict::failed("did_not_move")
    }

    /// Whether we also told the unit to work the land on this turn.
    fn also_builds(&self) -> bool {
        self.all.later.same_turn_orders.iter().any(|order| {
            let verb = order.verb.as_deref().unwrap_or("");
            order.subject == Some(self.id)
                && order.kind == "unit"
                && (verb.starts_with("IMPROVE:")
                    || matches!(
                        verb,
                        "REMOVE_FEATURE"
                            | "HARVEST_RESOURCE"
                            | "PLANT_FOREST"
                            | "CLEAR_CONTAMINATION"
                    ))
        })
    }

    /// Whether the civilian on `want` is ours, dead, or put to flight: some retreat home
    /// when they are captured.
    fn civilian_taken_at(&self, want: Hex) -> bool {
        let Readback {
            turn,
            before,
            after,
            later,
            ..
        } = *self.all;
        target_harmed(before, after, want)
            || retreating_civilian_displaced(before, turn, want, later.states, after)
    }

    fn partner_took_our_tile(&self, want: Hex) -> bool {
        let Some(was) = self.was else { return false };
        let partner = |unit: &StateUnit| own_unit(self.all.before, unit.id).map(hex) == Some(want);
        let mut units = self.all.after.units.iter();
        units.any(|unit| unit.id != self.id && hex(unit) == hex(was) && partner(unit))
    }

    /// A blow has to be this unit's, on this target: someone else can harm the same plot
    /// between two frames. Only an air strike rests on the harm alone, because the host
    /// can resolve one without logging who fought.
    fn strike(&self) -> Verdict {
        let Readback {
            order,
            turn,
            before,
            after,
            evidence,
            ..
        } = *self.all;
        let (id, pos, verb) = (self.id, order.pos, self.all.verb());
        let by_air = verb == "AIR_ATTACK";
        let by_land = matches!(verb, "ATTACK" | "RANGE_ATTACK");
        let harmed = pos.is_some_and(|pos| target_harmed(before, after, pos));
        let mut refusal = strike_refusal_reason(evidence, turn, id, pos);
        if let Some(reason) = refusal
            .as_ref()
            .filter(|reason| verb == "RANGE_ATTACK" && reason.starts_with("host_refused_"))
        {
            if let Some(frame) = self.refused_shot_frame() {
                if before.frame == frame {
                    return Verdict::Failed(reason.clone());
                }
                refusal = None;
            }
        }
        if combat_evidence(evidence, turn, id, pos)
            || (by_air && refusal.is_none() && (harmed || self.city_hit_before_healing()))
        {
            return Verdict::Verified;
        }
        // The host kept the blow in reserve, or logged an air fight without its target.
        let unsaid = (by_land && strike_reserve_released(evidence, turn, id, verb, pos))
            || (by_air
                && (anonymous_air_combat(evidence, turn, id) || self.spent_terrain_sortie()));
        // Another unit of ours had killed the target.
        let overkill = by_land
            && matches!(refusal.as_deref(), None | Some("host_refused_strike"))
            && sibling_killed_target_at(evidence, turn, before, after, id, pos);
        if overkill
            || (refusal.is_none()
                && (unsaid || unseen_fights::could_have_landed(self.all, id, harmed)))
        {
            return Verdict::Unverifiable;
        }
        if verb == "RANGE_ATTACK" && refusal.is_none() && self.cancelled_after_move() {
            return Verdict::Unverifiable;
        }
        let unproven = by_land && harmed;
        Verdict::Failed(refusal.unwrap_or_else(|| {
            let why = if unproven {
                "attacker_unproven"
            } else {
                "target_unharmed"
            };
            why.to_string()
        }))
    }

    /// A failed approach drops its queued follow-up in CivvisQueue.refuseRest.
    /// Only the move failed. Require the original frame and destination, as
    /// the host can shorten a move or drain the queue on a later frame.
    fn cancelled_after_move(&self) -> bool {
        let before = self.all.before;
        if !before.seat.order_queue || self.events("strike").next().is_some() {
            return false;
        }
        let Some(frame) = self.all.later.frames.iter().find(|f| {
            f.turn == self.all.turn && f.frame == before.frame && f.before.frame == before.frame
        }) else {
            return false;
        };
        let mut sequence = frame
            .orders
            .iter()
            .filter(|o| o.kind == "unit" && o.subject == Some(self.id));
        let Some(walk) = sequence.next() else {
            return false;
        };
        if walk.verb.as_deref() != Some("MOVE_TO")
            || sequence.next() != Some(self.all.order)
            || sequence.next().is_some()
        {
            return false;
        }
        let Some(to) = walk.pos else { return false };
        let Some(was) = self.was else { return false };
        if self.op == "IMPROVE" && (self.all.order.pos != Some(to) || hex(was) == to) {
            return false;
        }
        let mut rejected = self
            .events("order_refused")
            .filter(|e| e["issued_frame"] == before.frame);
        let Some(event) = rejected.next() else {
            return false;
        };
        event["ctx"] == "agent"
            && event["verb"] == "MOVE_TO"
            && (event["why"] == "move_no_path"
                || (self.op == "IMPROVE"
                    && was.kind == "UNIT_BUILDER"
                    && event["why"] == "builder_barbarian_capture_hold"))
            && event["unit_kind"] == was.kind
            && event["issued_want"] == serde_json::json!(to)
            && event["after_fallback"] != true
            && rejected.next().is_none()
    }

    /// A single refusal for two shots on the same city or unit. The queue's
    /// `order_refused` names the frame, while `range_attack_refused` gives
    /// the reason. Only split them when each attempt and the one refusal
    /// have an exact match. The other frame still needs its own proof.
    fn refused_shot_frame(&self) -> Option<u32> {
        // Unit IDs are local to a player. An occupied city, a stack or a
        // replacement on the same tile cannot identify a single defender.
        fn lone_unit(state: &civvis::mirror::StateSnapshot, at: Hex) -> Option<(i64, i64, &str)> {
            let mut targets = foreign_units_by_owner(state).filter(|(_, u)| hex(u) == at);
            let (owner, u) = targets.next()?;
            (targets.next().is_none()
                && owner >= 0
                && owner != i64::from(state.seat.local_player)
                && u.id > 0
                && !u.kind.is_empty()
                && own_city_at(state, at).is_none()
                && foreign_city_at(state, at).is_none())
            .then_some((owner, u.id, u.kind.as_str()))
        }

        let at = self.all.order.pos?;
        let mut attempts = self.all.later.frames.iter().flat_map(|frame| {
            frame
                .orders
                .iter()
                .filter(|o| *o == self.all.order)
                .map(move |_| frame)
        });
        let (first, second) = (attempts.next()?, attempts.next()?);
        if attempts.next().is_some()
            || first.frame == second.frame
            || first.frame != first.before.frame
            || second.frame != second.before.frame
        {
            return None;
        }
        if let Some(owner) = foreign_city_owner_at(&first.before, at) {
            if foreign_city_owner_at(&second.before, at) != Some(owner) {
                return None;
            }
        } else {
            let target = lone_unit(&first.before, at)?;
            if first.before.turn != self.all.turn
                || second.before.turn != self.all.turn
                || !host_move_postconditions::same_seat(&first.before.seat, &second.before.seat)
                || lone_unit(&second.before, at) != Some(target)
            {
                return None;
            }
        }
        let here = |event: &&Value| event_hex(event) == Some(at);
        let shot = |event: &&Value| here(event) && event["verb"] == "RANGE_ATTACK";
        if self.events("strike").filter(shot).count() != 2
            || self.events("range_attack_refused").filter(here).count() != 1
        {
            return None;
        }
        let mut receipts = self.events("order_refused").filter(shot);
        let receipt = receipts.next()?;
        let refused = u32::try_from(receipt["frame"].as_u64()?).ok()?;
        (receipt["ctx"] == "agent"
            && receipt["why"] == "RANGE_ATTACK"
            && receipts.next().is_none()
            && (refused == first.frame || refused == second.frame))
            .then_some(refused)
    }

    /// A city can heal before the next turn's readback. At Brundisium
    /// the same Jet Fighter took the city from 20 HP to zero three turns
    /// running. All three mornings it was back at 20 HP, which grounded
    /// the plane against this target for ten turns.
    fn city_hit_before_healing(&self) -> bool {
        let Readback {
            order,
            before,
            turn,
            ..
        } = *self.all;
        let Some(at) = order.pos else {
            return false;
        };
        let (Some(city), Some(owner)) = (
            foreign_city_at(before, at),
            foreign_city_owner_at(before, at),
        ) else {
            return false;
        };
        // One plane's spent attack and a different unit's damage cannot
        // establish which shot landed. Keep the existing verdict if shared.
        if before.turn != turn || !unseen_fights::lone_shot(self.all, self.id, at) {
            return false;
        }
        self.spent_sortie(|state| {
            foreign_city_owner_at(state, at) == Some(owner)
                && foreign_city_at(state, at).is_some_and(|now| {
                    now.id == city.id
                        && (now.damage > city.damage || now.wall_damage > city.wall_damage)
                })
        })
    }

    /// AirPillage and AirStrike both cross as AIR_ATTACK. A raid may take
    /// out a building without pillaging its district. With no defender's HP
    /// to check, spending the attack proves neither damage nor refusal.
    fn spent_terrain_sortie(&self) -> bool {
        let Some(pos) = self.all.order.pos else {
            return false;
        };
        let before = self.all.before;
        foreign_city_at(before, pos).is_none()
            && !foreign_units(before).any(|unit| hex(unit) == pos)
            && self.spent_sortie(|_| true)
    }

    fn spent_sortie(&self, observed: impl Fn(&civvis::mirror::StateSnapshot) -> bool) -> bool {
        let Readback {
            order,
            turn,
            before,
            evidence,
            later,
            ..
        } = *self.all;
        let (Some(pos), Some(plane)) = (order.pos, self.was) else {
            return false;
        };
        let Some(attacks) = plane.attacks_remaining.filter(|&n| n > 0) else {
            return false;
        };
        // Two launches cannot share the evidence of one spent attack.
        let mut launches = evidence.iter().filter(|event| {
            event["kind"] == "strike" && event["turn"] == turn && event["unit"] == self.id
        });
        let Some(sent) = launches.next() else {
            return false;
        };
        if launches.next().is_some()
            || sent["verb"] != "AIR_ATTACK"
            || sent["x"] != pos.0
            || sent["y"] != pos.1
        {
            return false;
        }
        later.states.iter().any(|state| {
            state.turn == turn
                && state.frame > before.frame
                && host_move_postconditions::same_seat(&state.seat, &before.seat)
                && own_unit(state, self.id).is_some_and(|now| {
                    now.kind == plane.kind
                        && now
                            .attacks_remaining
                            .is_some_and(|n| (0..attacks).contains(&n))
                })
                && observed(state)
        })
    }

    fn exit_formation(&self) -> Verdict {
        let all = self.all;
        if self.events("order_refused").any(|event| {
            event["ctx"] == "agent"
                && event["verb"] == self.op
                && event["frame"].as_u64() == Some(u64::from(all.before.frame))
        }) {
            return Verdict::failed("host_refused_exit_formation");
        }
        // The computer can pair a Settler and its guard again between turns.
        // A later board of the issuing turn can show the split even if the
        // next turn opens with the pair linked again, or the Settler spent.
        if let Some(was) = self.was.filter(|unit| unit.formation_count > 1) {
            let separated = |state: &civvis::mirror::StateSnapshot| {
                state.turn == all.turn
                    && state.frame > all.before.frame
                    && own_unit(state, self.id).is_some_and(|unit| {
                        unit.kind == was.kind
                            && unit.player == was.player
                            && unit.formation_count == 1
                    })
            };
            if all.later.states.iter().any(separated) {
                return Verdict::Verified;
            }
        }
        self.still_ours(|unit| Verdict::of(unit.formation_count <= 1, "still_in_formation"))
    }

    fn religious_charge(&self, charges: fn(&StateUnit) -> Option<i32>) -> Verdict {
        let all = self.all;
        // A spread queued behind a walk can be refused on a different
        // frame. The frame of the refusal alone cannot identify the order.
        let refused = |frame: u32| {
            self.events("order_refused").any(|event| {
                event["ctx"] == "agent"
                    && event["verb"] == all.verb()
                    && event["issued_frame"].as_u64() == Some(u64::from(frame))
            })
        };
        let requests = |frame: &PendingOrders| {
            frame
                .orders
                .iter()
                .filter(|order| {
                    order.kind == "unit"
                        && order.subject == Some(self.id)
                        && order.verb == all.order.verb
                })
                .count()
        };
        if refused(all.before.frame) {
            if all
                .later
                .frames
                .iter()
                .any(|frame| frame.frame == all.before.frame && requests(frame) > 1)
            {
                return Verdict::Unverifiable;
            }
            return Verdict::failed("charge_refused");
        }
        let Some(start) = self.was.and_then(charges).filter(|n| *n > 0) else {
            return Verdict::Unverifiable;
        };
        // A unit can die between turns. A lower count on another board
        // this turn still witnesses the spend. Disappearance alone can
        // only account for the last charge.
        let remaining = self.now.and_then(charges);
        let next = all
            .later
            .frames
            .iter()
            .map(|frame| &frame.before)
            .chain(all.later.states)
            .filter(|state| state.turn == all.turn && state.frame > all.before.frame)
            .filter_map(|state| own_unit(state, self.id).and_then(charges))
            .chain(remaining)
            .filter(|n| (0..start).contains(n))
            .max();
        let spent = match next {
            Some(after) => (start - after) as usize,
            None if self.now.is_none() && start == 1 => 1,
            None if remaining.is_some_and(|n| n >= start) => {
                return Verdict::failed("charge_not_spent");
            }
            None => return Verdict::Unverifiable,
        };
        let mut possible = 0;
        for frame in all.later.frames {
            // A request from four charges cannot explain the fifth.
            if own_unit(&frame.before, self.id).and_then(charges) != Some(start) {
                continue;
            }
            let count = requests(frame);
            possible += count;
            if count != 0 && frame.frame != all.before.frame && refused(frame.frame) {
                possible -= 1;
            }
        }
        if possible > spent {
            Verdict::Unverifiable
        } else {
            Verdict::Verified
        }
    }

    fn promotion(&self) -> Verdict {
        let all = self.all;
        let refused = |frame: u32| {
            self.events("order_refused").any(|event| {
                event["ctx"] == "agent"
                    && event["verb"] == all.verb()
                    && event["frame"].as_u64() == Some(u64::from(frame))
            })
        };
        if refused(all.before.frame) {
            return Verdict::failed("promotion_refused");
        }
        let held = |unit: &StateUnit| {
            unit.promotions
                .iter()
                .flatten()
                .any(|name| name == self.arg)
        };
        self.still_ours(|unit| {
            if !held(unit) {
                return Verdict::failed("not_promoted");
            }
            // A promotion can still be available on the next look before the
            // host applies it. One new badge proves at most one request.
            let mut possible = all.later.frames.iter().flat_map(|frame| {
                frame.orders.iter().filter(move |order| {
                    order.kind == "unit"
                        && order.subject == all.order.subject
                        && order.verb == all.order.verb
                        && !refused(frame.frame)
                        && !own_unit(&frame.before, self.id).is_some_and(held)
                })
            });
            if self.was.is_some_and(held) || possible.nth(1).is_some() {
                Verdict::Unverifiable
            } else {
                Verdict::Verified
            }
        })
    }

    fn fortify(&self) -> Verdict {
        let all = self.all;
        // The unit can stand fortified for another reason, so a refusal comes first.
        if host_refused_fortify(all.evidence, all.turn, all.before.frame, self.id) {
            return Verdict::failed("host_refused_fortify");
        }
        let fortified = |unit: &StateUnit| unit.fortified || unit.fortify_turns > 0;
        // A later move ends it before the turn does. That it held on a later frame counts
        // only for a unit that was not fortified already.
        if all.later.fortified && self.was.is_some_and(|unit| !fortified(unit)) {
            return Verdict::Verified;
        }
        self.still_ours(|unit| match fortified(unit) {
            false if all.later.moved => Verdict::failed("superseded_by_move"),
            holds => Verdict::of(holds, "not_fortified"),
        })
    }

    fn upgrade(&self) -> Verdict {
        match (self.was, self.now) {
            (Some(was), Some(now)) => Verdict::of(was.kind != now.kind, "same_unit_type"),
            // The host can give the upgraded unit a new id.
            (Some(was), None) => {
                let replaces = |unit: &StateUnit| {
                    hex(unit) == hex(was)
                        && unit.kind != was.kind
                        && own_unit(self.all.before, unit.id).is_none()
                };
                Verdict::of(self.all.after.units.iter().any(replaces), "unit_gone")
            }
            (None, Some(_)) => Verdict::Unverifiable,
            (None, None) => gone(),
        }
    }

    /// The host abandoned the follow-up before it tried the improvement.
    /// A dropped walk says nothing about whether the host would accept
    /// that job. A second request for the same work may have succeeded.
    fn work_did_not_start(&self) -> bool {
        let Some(site) = self.all.order.pos else {
            return false;
        };
        // A Builder held back from a barbarian has no walk to finish.
        // Its queue records just the refusal of the original move.
        let dropped = self.events("queue_follow_up_unlanded").any(|event| {
            event["next_verb"] == self.all.verb()
                && event["want"][0] == site.0
                && event["want"][1] == site.1
        });
        (dropped || self.cancelled_after_move())
            && self
                .all
                .later
                .same_turn_orders
                .iter()
                .filter(|o| *o == self.all.order)
                .count()
                == 1
    }

    /// Whether the plot, the unit's charges or the host's log shows the work done. A unit
    /// that spends its last charge is used up.
    fn worked_the_land(&self) -> bool {
        self.spent(|unit| unit.build_charges)
            || self.was.is_some_and(|unit| {
                let start = hex(unit);
                if self.op == "IMPROVE" && !self.arg.is_empty() {
                    // The turn 192 Builder left a Turtles reef with boats
                    // for another one. The original boats prove nothing
                    // about the site named in the plan.
                    if let Some(site) = self.all.order.pos.filter(|&p| p != start) {
                        let turn = self.all.turn;
                        let tiles = self.all.tiles;
                        let fresh = tiles
                            .plot_later_in_turn(site, turn, self.all.before.frame)
                            .or_else(|| tiles.plot_observed_since(site, turn.saturating_add(1)));
                        return fresh.is_some_and(|plot| plot.im.as_deref() == Some(self.arg))
                            || self
                                .all
                                .events("improved")
                                .any(|e| event_hex(e) == Some(site) && e["im"] == self.arg);
                    }
                }
                let plot = self.all.tiles.plot(start);
                let built = plot.and_then(|plot| plot.im.as_deref());
                let wanted = match self.op {
                    "IMPROVE" if !self.arg.is_empty() => Some(self.arg),
                    "DESIGNATE_PARK" => Some("IMPROVEMENT_NATIONAL_PARK"),
                    _ => None,
                };
                (wanted.is_some() && built == wanted) || self.improved(start)
            })
            || (self.op == "EXCAVATE" && self.artifact_found())
            || (self.op == "IMPROVE" && !self.arg.is_empty() && self.old_improvement_cleared())
    }

    /// An Archaeologist has no Builder's charge and leaves nothing on the plot. The host
    /// logs who dug and what was found.
    fn artifact_found(&self) -> bool {
        let player = self.all.before.seat.local_player;
        let digger = self
            .was
            .is_some_and(|unit| unit.kind == "UNIT_ARCHAEOLOGIST");
        digger
            && player >= 0
            && self.events("artifact_extraction_pending").any(|event| {
                event["player"].as_i64() == Some(i64::from(player))
                    && event["artifact"].as_i64().is_some_and(|index| index >= 0)
            })
    }

    /// Another improvement stood on a newly revealed resource. Clearing it costs a turn and
    /// no charge; the new one follows on the next.
    fn old_improvement_cleared(&self) -> bool {
        let mut started = self.events("improvement_replacement_started");
        started.any(|event| {
            event["want"].as_str() == Some(self.arg)
                && event_hex(event).is_some_and(|site| {
                    if self.all.order.pos.is_some_and(|target| target != site) {
                        return false;
                    }
                    let old = event["previous"].as_str();
                    let plot = self.all.tiles.plot(site);
                    plot.is_none_or(|plot| old.is_none_or(|old| plot.im.as_deref() != Some(old)))
                })
        })
    }
}
