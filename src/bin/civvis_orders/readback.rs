//! What came back from the host about one order, judged by what the order asked for.
//!
//! An order is done when a later board shows it, not when the mod's call returned: a
//! purchase can be accepted and buy nothing. Where the host names a result in its log,
//! that counts too. An order that nothing can prove either way is `Unverifiable`; it
//! must not count as a failure, because three failures keep an order back for ten turns.

use civvis::mirror::{Snapshot, StateCity, StateGovernor, StateGreatWork, StateSnapshot};
use serde_json::Value;

use super::*;

/// One order, the boards on both sides of it and what the host logged between them.
#[derive(Clone, Copy)]
pub(super) struct Readback<'a> {
    pub order: &'a IssuedOrder,
    pub turn: u32,
    /// The board that the order was decided on.
    pub before: &'a StateSnapshot,
    /// The first board of the next turn.
    pub after: &'a StateSnapshot,
    pub tiles: &'a Snapshot,
    pub evidence: &'a [Value],
    pub later: Later<'a>,
}

/// What the later frames of the order's own turn say about it.
#[derive(Clone, Copy, Default)]
pub(super) struct Later<'a> {
    pub states: &'a [StateSnapshot],
    pub same_turn_orders: &'a [IssuedOrder],
    /// Which frame sent each order when one target was attacked twice.
    pub frames: &'a [PendingOrders],
    /// The person recruited stood on one of those boards.
    pub great_person: bool,
    /// The unit was fortified on one of them.
    pub fortified: bool,
    /// We moved the unit again, which overrides an earlier FORTIFY.
    pub moved: bool,
    /// The unit stood where the order sent it.
    pub move_reached: bool,
    /// Post-wake `host_move` callbacks moved the unit onto a different tile
    /// without refusal (e.g. a lateral detour around an obstacle at equal
    /// hex distance to the destination).
    pub move_progressed: bool,
    /// We sent another policy deck, and that is the one in force.
    pub policy_deck: bool,
}

impl Verdict {
    /// The host did it, or the order failed, and `why`.
    pub(super) fn of(done: bool, why: impl Into<String>) -> Verdict {
        if done {
            Verdict::Verified
        } else {
            Verdict::Failed(why.into())
        }
    }

    pub(super) fn failed(why: &str) -> Verdict {
        Verdict::Failed(why.to_string())
    }
}

impl<'a> Readback<'a> {
    pub fn verdict(&self) -> Verdict {
        let (order, verb) = (self.order, self.verb());
        let (before, after) = (self.before, self.after);
        match order.kind.as_str() {
            "levy" => self.levy(),
            kind if unverifiable_kind(kind) => Verdict::Unverifiable,
            "unit" => self.unit(),
            "combat_policy" => {
                let mut applied = self.events("combat_policy_applied");
                let ours = applied.any(|event| event["policy"].as_str() == Some(verb));
                Verdict::of(ours, "combat_policy_not_acknowledged")
            }

            "produce" => self.produce(),
            "purchase" | "purchase_faith" => self.purchase(),
            "swap_plot" => native_plot_swap::verify(order, before, after, self.tiles),
            "seat_citizen" => campus_places::verify(order, before, after),
            "buy_plot" => match order.pos.map(|pos| self.tiles.plot(pos)) {
                None => Verdict::failed("no_plot"),
                Some(None) => Verdict::failed("plot_unseen"),
                Some(Some(plot)) => {
                    Verdict::of(plot.o == after.seat.local_player, "plot_not_owned")
                }
            },
            "city_focus" => citizen_growth::verify_turn(self),
            "city" => verify_city_disposition(order, before, after),
            "city_strike" | "encampment_strike" | "district_strike" => self.city_strike(),
            // A silo's verb is `x:y:weapon`, its source tile and then the device.
            "wmd_strike" => {
                let weapon = verb.rsplit(':').next().unwrap_or("");
                let landed = launch_landed(weapon, before, after, order.pos);
                Verdict::of(landed, "device_not_spent")
            }

            "museum_swap" => self.work_verdict(self.work_moved(false)),
            "writing_evacuation" => self.work_verdict(self.work_moved(true)),
            "move_product" => self.product_moved(),
            "palace_rehang" => self.palace_rehang(),
            "gp_recruit" | "gp_patronize" | "gp_patronize_faith" => {
                // A person can arrive, act and be gone before the next turn.
                let came = great_person_arrived(verb, before, after) || self.later.great_person;
                Verdict::of(came, "no_great_person")
            }

            "envoy" => self.envoy(),
            "sell" | "buy" => trade_reply(self),
            // The next turn's `deals` board says whether it landed.
            "deal" => hotseat_deals::verify(order, self.turn, after, self.evidence),
            "peace" => verify_peace(order.subject, self.turn, before, after, self.evidence),
            "war" => match order.subject.and_then(|player| at_war_with(after, player)) {
                None => Verdict::failed("player_unseen"),
                Some(at_war) => Verdict::of(at_war, "not_at_war"),
            },
            // The host keeps the turn of our last denouncement of each rival, -1 for none.
            "denounce" => match order.subject.and_then(|p| our_denounce_turn_of(after, p)) {
                None => Verdict::failed("player_unseen"),
                Some(None) => Verdict::Unverifiable,
                Some(Some(since)) => Verdict::of(since >= i64::from(self.turn), "not_denounced"),
            },
            "friendship" | "alliance" => self.friendship(),

            "governor_appoint" | "governor_assign" => self.governor_seated(),
            "governor_promote" => {
                let (governor, promotion) = verb.split_once(',').unwrap_or((verb, ""));
                let promoted = governors(after).iter().any(|seated| {
                    seated.kind == governor && seated.promotions.iter().any(|p| p == promotion)
                });
                Verdict::of(promoted, "not_promoted")
            }

            "research" => {
                let now = after.research.as_deref();
                let done = now == Some(verb) || after.techs.iter().any(|tech| tech == verb);
                Verdict::of(done, format!("research={}", now.unwrap_or("nothing")))
            }
            "civic" => {
                let now = after.civic.as_deref();
                let done = now == Some(verb) || after.civics.iter().any(|civic| civic == verb);
                Verdict::of(done, format!("civic={}", now.unwrap_or("nothing")))
            }
            "policy_deck" => self.policy_deck(),
            "government" => {
                let now = after.government.as_deref();
                let why = format!("government={}", now.unwrap_or("nothing"));
                Verdict::of(now == Some(verb), why)
            }
            "dedication" => match &after.dedications {
                None => Verdict::Unverifiable,
                Some(chosen) => Verdict::of(chosen.iter().any(|d| d == verb), "not_dedicated"),
            },
            "pantheon" => Verdict::of(after.pantheon.as_deref() == Some(verb), "no_pantheon"),
            "religion" => self.religion(),
            _ => Verdict::Unverifiable,
        }
    }

    pub fn verb(&self) -> &'a str {
        self.order.verb.as_deref().unwrap_or("")
    }

    /// What the host logged under `kind` on the order's turn.
    pub fn events(&self, kind: &'a str) -> impl Iterator<Item = &'a Value> {
        let turn = u64::from(self.turn);
        let logged = self.evidence.iter();
        logged.filter(move |event| event["kind"] == kind && event["turn"].as_u64() == Some(turn))
    }

    /// The host can spend Gold on upgrades or hire a second army between two frames. Only
    /// this very request, and more units on lease from its source, prove the levy.
    fn levy(&self) -> Verdict {
        let Some(source) = self.order.subject else {
            return Verdict::Unverifiable;
        };
        let frame = u64::from(self.before.frame);
        let requests: Vec<u64> = self
            .events("levy")
            .filter(|event| event["source"] == "civvis" && event["target"].as_i64() == Some(source))
            .filter_map(|event| event["frame"].as_u64())
            .collect();
        if requests.iter().filter(|sent| **sent == frame).count() != 1 {
            return Verdict::Unverifiable;
        }
        let next_request = requests.iter().filter(|sent| **sent > frame).min();
        let leased = |state: &StateSnapshot| {
            let leases = state.units.iter().filter_map(|unit| unit.levy);
            leases.filter(|lease| lease.from == source).count()
        };
        let had = leased(self.before);
        // The army can show in the middle of the turn and be gone by its end (Kandy, t102).
        // The board of a frame is read before that frame's own request goes out.
        let seen_this_turn = self.later.states.iter().any(|state| {
            let later = u64::from(state.frame);
            state.turn == self.turn
                && later > frame
                && next_request.is_none_or(|next| later <= *next)
                && leased(state) > had
        });
        if seen_this_turn || (next_request.is_none() && leased(self.after) > had) {
            Verdict::Verified
        } else {
            Verdict::Unverifiable
        }
    }

    fn produce(&self) -> Verdict {
        let (before, item) = (self.before, self.verb());
        let Some(city) = self.order.subject.and_then(|id| own_city(self.after, id)) else {
            return Verdict::failed("city_gone");
        };
        let builds = |city: &StateCity| city.producing.as_deref() == Some(item);
        if builds(city) {
            return Verdict::Verified;
        }
        if building_repair_status_unknown(before, city, item) {
            return Verdict::Unverifiable;
        }
        if city_holds(city, item) {
            return Verdict::Verified;
        }
        if unit_appeared_at_city(before, self.after, city, item) {
            let orders = self.later.same_turn_orders;
            let bought = production_unit_appearance_conflicts_with_purchase(self.order, orders);
            return Verdict::of(!bought, "unit_appearance_ambiguous_purchase");
        }
        // The host took the change if a later frame of the turn shows the item. A wall
        // that was shot at, or a wonder that another city finished, can empty the queue
        // before the next turn.
        let changed = own_city(before, city.id).is_none_or(|city| !builds(city));
        let queued_later = self.later.states.iter().any(|state| {
            state.turn == self.turn
                && state.frame > before.frame
                && own_city(state, city.id).is_some_and(builds)
        });
        if changed && queued_later {
            return Verdict::Verified;
        }
        finished_project(before, city, item).unwrap_or_else(|| {
            let now = city.producing.as_deref().unwrap_or("nothing");
            Verdict::Failed(format!("producing={now}"))
        })
    }

    fn purchase(&self) -> Verdict {
        let (before, after, item) = (self.before, self.after, self.verb());
        let Some(city) = self.order.subject.and_then(|id| own_city(after, id)) else {
            return Verdict::failed("city_gone");
        };
        let repair_unknown = building_repair_status_unknown(before, city, item);
        // A bought unit can walk off in a later frame, and income can hide the price. So
        // any new unit of the kind counts: nearly all of 150 `not_bought` units in 60
        // live logs had been bought (2026-11-10).
        let new_unit = after
            .units
            .iter()
            .any(|unit| unit.kind == item && own_unit(before, unit.id).is_none());
        let paid = if self.order.kind == "purchase_faith" {
            after.faith < before.faith
        } else {
            after.gold < before.gold
        };
        let there = (city_holds(city, item) && !repair_unknown)
            || unit_appeared_at_city(before, after, city, item);
        if there || new_unit || paid {
            Verdict::Verified
        } else if repair_unknown {
            Verdict::Unverifiable
        } else {
            Verdict::failed("not_bought")
        }
    }

    fn city_strike(&self) -> Verdict {
        let order = self.order;
        let harmed = order
            .pos
            .is_some_and(|pos| target_harmed(self.before, self.after, pos));
        let hit = || match order.subject {
            _ if order.kind == "city_strike" => city_fire::hit(self),
            Some(id) => combat_evidence(self.evidence, self.turn, id, order.pos),
            None => false,
        };
        Verdict::of(harmed || hit(), "target_unharmed")
    }

    fn work_verdict(&self, moved: Result<bool, &str>) -> Verdict {
        match moved {
            Ok(moved) => Verdict::of(moved, "museum_swap_not_observed"),
            Err(why) => Verdict::failed(why),
        }
    }

    /// Whether the work `verb` left its city for the slot that the order names. Two art
    /// museums swap works. An evacuated Writing goes to an empty slot.
    fn work_moved(&self, evacuating: bool) -> Result<bool, &'static str> {
        let (building, slots) = if evacuating {
            ("BUILDING_AMPHITHEATER", 2)
        } else {
            ("BUILDING_MUSEUM_ART", 3)
        };
        let (before, after, verb) = (self.before, self.after, self.verb());
        let in_slot = |works: &'a [StateGreatWork], slot: i32| {
            let mut held = works.iter();
            held.find(|work| work.building == building && work.slot == slot)
        };

        let source_id = self.order.subject.ok_or("museum_source_missing")?;
        let (city, slot) = self.order.pos.ok_or("museum_destination_missing")?;
        let destination_id = i64::from(city);
        if source_id == destination_id || !(0..slots).contains(&slot) || verb.is_empty() {
            return Err("museum_order_invalid");
        }
        let source_city = own_city(before, source_id).ok_or("museum_not_ours")?;
        let destination = own_city(before, destination_id).ok_or("museum_not_ours")?;
        let destination_after = own_city(after, destination_id).ok_or("museum_not_ours")?;
        let source = great_works(source_city)?;
        let destination = great_works(destination)?;
        let destination_after = great_works(destination_after)?;

        let work = source
            .iter()
            .find(|work| work.kind == verb && work.building == building)
            .ok_or("museum_source_work_missing")?;
        let other = in_slot(destination, slot).map(|work| work.kind.as_str());
        if evacuating && (other.is_some() || work.object != "GREATWORKOBJECT_WRITING") {
            return Err("writing_evacuation_order_invalid");
        }
        let arrived = in_slot(destination_after, slot).filter(|work| work.kind == verb);

        let Some(source_after) = own_city(after, source_id) else {
            // Kerma fell between turns 191 and 192. Its Writing had reached Dangeil, but
            // the inventory it left was gone. A new owner at the old site proves that,
            // together with the arrival.
            let site = (source_city.x, source_city.y);
            let fell = after.turn == self.turn.saturating_add(1)
                && own_city_at(after, site).is_none()
                && foreign_city_at(after, site).is_some();
            let saved = evacuating && fell && arrived.is_some_and(|w| w.object == work.object);
            return if saved {
                Ok(true)
            } else {
                Err("museum_not_ours")
            };
        };
        let source_after = great_works(source_after)?;
        let left_behind = in_slot(source_after, work.slot).map(|work| work.kind.as_str());
        // The old slot holds what the new one held. If that was empty, a Great Person can
        // have filled the old slot on the same turn: a Monet stood where a Hokusai had
        // left Astrakhan. A work that the source held before is no such new work.
        let vacated = match other {
            Some(_) => left_behind == other,
            None => left_behind.is_none_or(|kind| !source.iter().any(|work| work.kind == kind)),
        };
        let gone = !source_after.iter().any(|work| work.kind == verb);
        Ok(vacated && arrived.is_some() && gone)
    }

    /// A newly produced copy of the same luxury is no proof of a transfer.
    fn product_moved(&self) -> Verdict {
        let (Some(from), Some((to, instance))) = (self.order.subject, self.order.pos) else {
            return Verdict::failed("product_order_invalid");
        };
        let Ok(instance) = u32::try_from(instance) else {
            return Verdict::failed("product_order_invalid");
        };
        let held = |state: &StateSnapshot, id| {
            let works = own_city(state, id)?.great_works.as_deref()?;
            Some(works.iter().any(|work| {
                work.instance == Some(instance)
                    && work.object == "GREATWORKOBJECT_PRODUCT"
                    && work.kind == self.verb()
            }))
        };
        match (
            held(self.before, from),
            held(self.after, from),
            held(self.after, i64::from(to)),
        ) {
            (Some(was), Some(still), Some(there)) => {
                Verdict::of(was && !still && there, "product_not_moved")
            }
            _ => Verdict::Unverifiable,
        }
    }

    /// `palace-makes-room-for-the-music`: the work left the Palace for another city's slot.
    fn palace_rehang(&self) -> Verdict {
        let (Some(source), Some((city, slot))) = (self.order.subject, self.order.pos) else {
            return Verdict::failed("palace_rehang_order_invalid");
        };
        let works = |id| own_city(self.after, id).and_then(|city| city.great_works.as_deref());
        let (Some(source), Some(destination)) = (works(source), works(i64::from(city))) else {
            return Verdict::failed("palace_rehang_inventory_unknown");
        };
        let this = |work: &&StateGreatWork| work.kind == self.verb();
        let palace = |work: &StateGreatWork| work.building == "BUILDING_PALACE";
        let left = !source.iter().filter(this).any(palace);
        let mut there = destination.iter().filter(this);
        let arrived = there.any(|work| work.slot == slot && !palace(work));
        Verdict::of(
            left && arrived,
            format!("palace_rehang_not_moved:left={left},arrived={arrived}"),
        )
    }

    fn envoy(&self) -> Verdict {
        let (before, after) = (self.before, self.after);
        let there = |state: &StateSnapshot| {
            let mut minors = state.minors.iter();
            let minor = minors.find(|minor| Some(minor.player as i64) == self.order.subject)?;
            Some(minor.envoys)
        };
        let rose = matches!((there(before), there(after)), (Some(b), Some(a)) if a > b);
        let spent = matches!((before.envoys_free, after.envoys_free), (Some(b), Some(a)) if a < b);
        Verdict::of(rose || spent, "envoys_unchanged")
    }

    /// The mod's alliance step can land the alliance, or the friendship it needs first.
    fn friendship(&self) -> Verdict {
        let rival = self.order.subject.and_then(|player| {
            let mut rivals = self.after.rivals.iter();
            rivals.find(|rival| rival.player as i64 == player)
        });
        let Some(rival) = rival else {
            return Verdict::failed("player_unseen");
        };
        let named = rival.diplomatic_state.as_deref();
        let state = named.map(|name| name.strip_prefix("DIPLO_STATE_").unwrap_or(name));
        // The host can stamp this date on the day a friendship ends, so it counts only
        // while the state agrees. An old export names no state.
        let dated = rival.friendship_turn;
        let declared = dated.is_some_and(|since| since >= i64::from(self.turn))
            && matches!(state, None | Some("DECLARED_FRIEND" | "ALLIED"));
        let alliance = self.order.kind == "alliance";
        if !rival.at_war && (declared || (alliance && state == Some("ALLIED"))) {
            Verdict::Verified
        } else if alliance {
            Verdict::failed("not_allied")
        } else if dated.is_none() {
            Verdict::Unverifiable
        } else {
            Verdict::failed("not_friends")
        }
    }

    fn governor_seated(&self) -> Verdict {
        let (was, now, kind) = (governors(self.before), governors(self.after), self.verb());
        let this = |governor: &&StateGovernor| governor.kind == kind;
        let appoint = self.order.kind == "governor_appoint";
        let is_new = now.iter().any(|g| this(&g)) && !was.iter().any(|g| this(&g));
        if appoint && is_new {
            return Verdict::Verified;
        }
        // The host can replace an assignment before the next turn. On turn
        // four the next look showed Moksha there, then Victor took his place.
        let player = self.before.seat.local_player;
        let later = self.later.states.iter().filter(|state| {
            state.turn == self.turn
                && state.frame > self.before.frame
                && state.seat.local_player == player
        });
        // City ids are local to their owner. Amani can leave one 65536
        // for another. The order carries the intended owner in x.
        let owner = self.order.pos.map_or(player, |(x, _)| x);
        let mut unknown_owner = false;
        for governor in now.iter().chain(later.flat_map(governors)).filter(this) {
            if governor.city >= 0 && Some(governor.city) == self.order.subject {
                if owner < 0 || governor.city_player < 0 {
                    unknown_owner = true;
                } else if governor.city_player == owner {
                    return Verdict::Verified;
                }
            }
        }
        // A neutralized Governor cannot take a post, so its refusal says nothing about the
        // order.
        let mut either = was.iter().chain(now).filter(this);
        if unknown_owner || either.any(|governor| governor.neutralized_turns > 0) {
            Verdict::Unverifiable
        } else if appoint {
            Verdict::failed("not_appointed")
        } else {
            Verdict::failed("not_assigned")
        }
    }

    fn policy_deck(&self) -> Verdict {
        let in_force = &self.after.policies;
        let missing: Vec<&str> = self
            .verb()
            .split(',')
            .filter(|card| !card.is_empty() && !in_force.iter().any(|have| have == card))
            .collect();
        if missing.is_empty() {
            return Verdict::Verified;
        }
        if self.later.policy_deck {
            return Verdict::failed("superseded_by_policy_deck");
        }
        let why = policy_deck_deferred_reason(self.evidence, self.turn, self.order);
        Verdict::Failed(why.unwrap_or_else(|| format!("missing={}", missing.join("+"))))
    }

    /// The host founds a religion in two steps. First the Prophet is used up, and a tick
    /// later the mod can name the religion and its beliefs. If the Prophet acts on the last
    /// frame of a turn, the next board shows it gone and the choice still open.
    fn religion(&self) -> Verdict {
        let (before, after) = (self.before, self.after);
        let mut beliefs = self.verb().split(',').filter(|belief| !belief.is_empty());
        let held = beliefs.all(|belief| after.religion_beliefs.iter().any(|b| b == belief));
        let founded = after.founded_religion.is_some() && before.founded_religion.is_none();
        let prophet = |state: &StateSnapshot| {
            let mut units = state.units.iter();
            units.any(|unit| unit.kind.eq_ignore_ascii_case("UNIT_GREAT_PROPHET"))
        };
        let activated = prophet(before) && !prophet(after) && after.prophet_pending;
        Verdict::of(founded || held || activated, "not_founded")
    }
}

/// Order kinds the next frame cannot answer, each with the reason. Every kind
/// `translate` can emit is either checked in `Readback::verdict` or listed here;
/// `every_issued_order_kind_is_checked_or_declared_unverifiable` enforces it.
pub(super) const UNVERIFIABLE_ORDER_KINDS: &[(&str, &str)] = &[
    // A deferred lease the mod holds until the host queue finishes; the later
    // `build` event is its actuation proof, and the mod already keeps it out of
    // the applied count as `orders_deferred`.
    (
        "produce_next",
        "deferred lease; the `build` event is its proof",
    ),
    // The frame exports no diplomatic-mission table (delegations, embassies),
    // and the 25-gold fee is indistinguishable from ordinary spending.
    ("delegation", "no mission table in the frame"),
    (
        "joint_war",
        "the next board cannot attribute a war to this invitation or distinguish refusal from a pending offer",
    ),
    (
        "request_aid",
        "an offer can disappear on lockout or expiry and the next board does not identify who called a session",
    ),
    // Aid is a contribution to an emergency score the host reveals late and
    // rounds; the frame has no per-turn contribution field to compare.
    ("aid_gift", "no contribution field in the frame"),
    (
        "favor_market",
        "quote scan may validly make no trade; native quotes and acceptance requests are logged separately",
    ),
    (
        "luxury_market",
        "a scan can decline every bid; luxury_market_quote records the final bid and acceptance request",
    ),
    // A unit that is missing proves no refusal. `Readback::levy` can prove that one came.
    ("levy", "no attributable transfer in the available frames"),
    // A question, not an act: the mod answers it at issue time with a
    // `preview` event (the host's `SimulateAttackInto` reading, filed on the
    // board as `Game::host_previews`) and changes nothing the next frame
    // could show.
    (
        "preview",
        "answered by the host's `preview` event at issue time; nothing changes on the frame",
    ),    // `stranded-scientist-passes-the-claim`: a pass changes nothing the frame
    // exports. The person stays on offer (now to the rivals) and our points
    // drop only by the host's reject cost, which banked accrual hides.
    (
        "gp_pass",
        "the frame carries no passed-over list; the person stays on offer and points keep accruing",
    ),
    // `air_assault` asks for one more frame, so that a move or sortie the host
    // rejected cannot strand the cavalry behind it.
    (
        "observe",
        "asks the mod for a newer board and changes nothing on it",
    ),
    // A computer player's seat tells the other engines whose friendship it would take.
    (
        "pact_welcome",
        "an announcement to the other CIVVIS seats; nothing changes on the frame",
    ),
];

/// Unit verbs the next frame cannot answer, each with the reason. `SPY_*`
/// covers every espionage mission: they run for many turns and the frame
/// carries no mission state.
pub(super) const UNVERIFIABLE_UNIT_VERBS: &[(&str, &str)] = &[
    (
        "PLUNDER_TRADE_ROUTE",
        "a Trader can leave the tile naturally and the board does not attribute a lost route to this unit",
    ),
    (
        "CONTRIBUTE_PROJECT",
        "no per-command project-production attribution; builder disappearance alone is not proof of contribution",
    ),
    (
        "CONTRIBUTE_DISTRICT",
        "no per-command district-production attribution; interleaved builds can also change the available charges",
    ),
    (
        "CONTRIBUTE_BUILDING",
        "no per-command building-production attribution; losing an Engineer charge alone does not prove a barrier contribution",
    ),
    (
        "CONTRIBUTE_WONDER",
        "no per-command Wonder-production attribution; a Builder charge can also be spent on improvements",
    ),
    (
        "SKIP_TURN",
        "a skipped turn changes nothing the frame exports",
    ),
    ("SLEEP", "sleep is not exported"),
    ("ALERT", "alert is not exported"),
    ("HEAL", "healing is indistinguishable from resting"),
    (
        "AUTOMATE_EXPLORE",
        "the host owns the unit's route from here on",
    ),
    (
        "SPY_*",
        "espionage missions run for many turns and the frame carries none",
    ),
    // A fighter's patrol is the shipped `UNITOPERATION_DEPLOY`: the aircraft
    // flies to the plot and intercepts from there, and the frame exports no
    // patrol state — neither the plot it watches nor whether the host has
    // recalled it to base by the next turn's opening frame.
    (
        "PATROL",
        "the frame carries no patrol state; where a deployed fighter stands next frame is the host's",
    ),
    // A Rock Band's concert is the shipped `UNITOPERATION_TOURISM_BOMB`
    // (`DLC/Expansion2/Data/Expansion2_UnitOperations.xml:11`). The frame
    // exports no band level and no per-unit tourism, so the only consequence
    // it can show is the player's whole-turn tourism — which the passive rate
    // moves every turn anyway. Same shape as HEAL: real, and not separable
    // from doing nothing. Declared rather than checked, so that a verb which
    // genuinely cannot be verified says so instead of vanishing through the
    // fallthrough.
    (
        "TOURISM_BOMB",
        "the frame carries no band level and a whole-turn tourism delta cannot separate a concert from the passive rate",
    ),
];

pub(super) fn unverifiable_kind(kind: &str) -> bool {
    UNVERIFIABLE_ORDER_KINDS.iter().any(|(k, _)| *k == kind)
}

pub(super) fn unverifiable_unit_verb(op: &str) -> bool {
    op.starts_with("SPY_") || UNVERIFIABLE_UNIT_VERBS.iter().any(|(v, _)| *v == op)
}

fn great_works(city: &StateCity) -> Result<&[StateGreatWork], &'static str> {
    let works = city.great_works.as_deref();
    works.ok_or("museum_inventory_unknown")
}

fn governors(state: &StateSnapshot) -> &[StateGovernor] {
    state.governors.as_deref().unwrap_or_default()
}

/// The verdict on one order with nothing known of the rest of its turn.
#[cfg(test)]
pub(super) fn verify_order(
    order: &IssuedOrder,
    turn: u32,
    before: &StateSnapshot,
    after: &StateSnapshot,
    tiles: &Snapshot,
    evidence: &[Value],
) -> Verdict {
    verify_order_later(
        order,
        turn,
        before,
        after,
        tiles,
        evidence,
        Later::default(),
    )
}

#[cfg(test)]
pub(super) fn verify_order_later(
    order: &IssuedOrder,
    turn: u32,
    before: &StateSnapshot,
    after: &StateSnapshot,
    tiles: &Snapshot,
    evidence: &[Value],
    later: Later,
) -> Verdict {
    let readback = Readback {
        order,
        turn,
        before,
        after,
        tiles,
        evidence,
        later,
    };
    readback.verdict()
}
