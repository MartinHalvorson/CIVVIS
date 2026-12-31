//! Whose kept yields an action leaves standing.
//!
//! What is kept (`Game::keep_rival_yields`) goes before an action and again after it, refused or
//! not: a refused action has usually changed nothing, but "usually" is the word every stale cache
//! here was built on. [`Watch`] is what is read beforehand to show afterwards that less had to go.
//! Where nothing shows it, everything goes: nothing here reasons about what a purchase, an envoy
//! or a deal can touch.
//!
//! **An order to a city** reaches no other seat's. `do_produce` writes the city's queue and banked
//! progress, the seat's strategic resource commitments, and for a district or wonder a foundation, which the
//! tile grid's epoch reports by itself. A city's own yields do read its queue: the citizen plan, a
//! running project, the envoy bonus. Starting or stopping Industrial Zone Logistics can power a
//! Factory serving other cities. Carnival changes local amenities and thus which cities get luxuries.
//!
//! **An ordinary step** keeps everything, unless it did one of the few things a step can do to a
//! city. A seat moves units far more often than it does anything else: of 35,303 major actions in
//! a 150-turn site game, 27,000 were `Move` or `MoveTo`, and while each dropped everything a
//! Builder's next step derived its whole empire's yields again. What a step can reach, read off
//! `do_move_step`:
//!
//! * tiles: a tribal village, a barbarian camp, a pillage on entry. Each
//!   writes the tile, and the tile grid's epoch drops what is kept on
//!   the next read (`Game::kept_derivations_for`), as for any action;
//! * a garrison: only a soldier of the city's owner, on the centre or
//!   a defending district, can earn an amenity. Use the same test for
//!   that effect as the public rates, checking both ends of the move;
//! * first contact (`meet_everyone_in`): a meeting can hand out
//!   an envoy and with it a suzerain's bonuses, so a move after which
//!   any seat has met anyone new drops everything;
//! * a capture (`resolve_entered_units`) or a unit leaving the board,
//!   and, belt and braces, a city changing hands: either drops
//!   everything.
//!
//! **Envoys, Governors, Alliances and a Religion** reach the cities of others, so any action
//! after which its seat's are not what they were drops everything. Culture it spent drops the
//! cities a Trade Route joins to its own (`felt_abroad`).
//!
//! **Who is culturally dominant over whom** pays the Trade Routes between two civilizations, and
//! a third one's Tourism or Culture can settle it (`dominant_routes`).
//!
//! The unit roster's epoch, the city roster's generation and the seats' epoch beyond sight tell
//! the last two, with the garrison plot at both ends. Anything else a step writes (the unit
//! itself, sight, trails, zone-of-control flags) no city yield reads.

use super::*;

/// What was read off the board before an action, to tell afterwards how far it reached.
enum Watch {
    /// Known before it is taken, whatever comes of it.
    Reaches(ActionReach),
    /// A card, which reaches the board unless it is refused.
    Card,
    /// One or two units step.
    Step {
        units: [Option<u32>; 2],
        from_a_garrison: bool,
        rosters: (u64, u64, u64),
    },
    /// A city is told what to build.
    Order { city: u32, stock: u64 },
    /// A strike in the field: what it reads of the others' cities, and of its own.
    Blow { others: u64, own: u64 },
    /// Work on a plot of the seat's own.
    Land {
        others: u64,
        epoch: u64,
        /// Tells which plots were written, where that is in doubt.
        chain: Option<u64>,
    },
    /// The turn passes to `next` within the same round.
    Close {
        next: usize,
        ending: usize,
        settings: u64,
        turn: u32,
        others: u64,
        epoch: u64,
        chain: u64,
        /// By Trade Route: whether its owner is culturally dominant over where it goes.
        dominant: Vec<bool>,
    },
}

impl Watch {
    /// What cannot be asked for while the action is half done.
    fn meanwhile(&self) -> ActionReach {
        match self {
            Watch::Reaches(reach) => *reach,
            Watch::Order { city, .. } => ActionReach::Production(*city),
            Watch::Land { .. } => ActionReach::OwnCities,
            Watch::Card | Watch::Step { .. } | Watch::Blow { .. } | Watch::Close { .. } => {
                ActionReach::UnitOnly
            }
        }
    }
}

fn mix(hash: u64, value: u64) -> u64 {
    const SEED: u64 = 0x9E37_79B9_7F4A_7C15;
    let state = (hash ^ value).wrapping_mul(SEED);
    state ^ (state >> 29)
}

/// Folds in what `p` has that reaches the cities of others: its Envoys, Governors, Alliances and
/// Religion.
fn fold_dealings(p: &Player, mut watch: u64) -> u64 {
    watch = mix(watch, u64::from(p.alive));
    watch = mix(watch, p.envoys.len() as u64);
    if !p.envoys.is_empty() {
        for &(cs, count) in &p.envoys {
            watch = mix(watch, ((cs as u64) << 32) ^ (count as u64));
        }
    }
    watch = mix(watch, p.governor_roster.len() as u64);
    if !p.governor_roster.is_empty() {
        for (gname, gstate) in &p.governor_roster {
            watch = mix(watch, u64::from(gname.id()));
            watch = mix(watch, u64::from(gstate.city.unwrap_or(u32::MAX)));
            watch = mix(watch, gstate.promotions.len() as u64);
            watch = mix(watch, u64::from(gstate.disabled_until));
        }
    }
    watch = mix(watch, p.alliances.len() as u64);
    if !p.alliances.is_empty() {
        for (&partner, state) in &p.alliances {
            watch = mix(watch, ((partner as u64) << 32) | (state.level as u64));
        }
    }
    watch = mix(watch, u64::from(p.religion.is_some()));
    mix(watch, p.religion_beliefs.len() as u64)
}

impl Game {
    pub fn apply(&mut self, pid: usize, action: &Action) -> Result<(), String> {
        if self.query_memo.keeps_rival_yields.get() {
            let line = format!(
                "{:p} {:?} turn {} p{pid} {action:?}",
                self, self.planning_role, self.turn
            );
            crate::game::city::trail(line);
        }
        let watch = self.watch(pid, action);
        let abroad = self.felt_abroad(pid);
        let steps = matches!(watch, Watch::Step { .. });
        self.query_memo.action_begins(watch.meanwhile());
        let may_earn = self.may_earn_a_boost(pid, action);
        let result = self.take(pid, action);
        if self.query_memo.keeps_rival_yields.get() {
            crate::game::city::trail(format!("  -> {result:?} {}", self.nan_madol_now()));
        }
        self.stop_watching(pid, watch, abroad, result.is_ok());
        if result.is_ok() {
            self.earn_boosts_at_once(pid, may_earn);
        }
        if self.audits_kept_yields() && !(steps && crate::game::city::audits_every_game()) {
            self.audit_kept_after(action);
        }
        result
    }

    fn watch(&self, pid: usize, action: &Action) -> Watch {
        if !self.query_memo.keeps_rival_yields.get() {
            return Watch::Reaches(ActionReach::Board);
        }
        match action {
            Action::Move { unit, .. }
            | Action::MoveTo { unit, .. }
            | Action::AirRebase { unit, .. }
            | Action::Paradrop { unit, .. }
            | Action::Jump { unit, .. }
            | Action::AirPatrol { unit, .. } => return self.watch_step([Some(*unit), None]),
            Action::Swap { unit, other } => return self.watch_step([Some(*unit), Some(*other)]),
            Action::Produce { city, item } => return self.watch_order(pid, *city, item),
            Action::EndTurn => return self.watch_close(),
            _ if self.host_gate.is_some() => return Watch::Reaches(ActionReach::Board),
            _ => {}
        }
        match action {
            Action::SlotPolicy { .. } | Action::UnslotPolicy { .. } => Watch::Card,
            Action::Fortify { .. }
            | Action::Research { .. }
            | Action::Civic { .. }
            | Action::LinkUnits { .. }
            | Action::UnlinkUnits { .. }
            | Action::Promote { .. }
            | Action::CongressVote { .. }
            | Action::CallSpecialSession { .. }
            | Action::AssignSpy { .. }
            | Action::PromoteSpy { .. }
            | Action::SpyEscape { .. }
            | Action::RejectDeal { .. }
            | Action::ProposeDeal { .. }
            | Action::PeaceTerms { .. }
            | Action::Denounce { .. }
            | Action::RequestPromise { .. } => Watch::Reaches(ActionReach::UnitOnly),
            Action::Government { .. }
            | Action::ChooseDedication { .. }
            | Action::Upgrade { .. }
            | Action::UpgradeUnit { .. }
            | Action::Buy { .. }
            | Action::BuyBuilding { .. }
            | Action::SendDelegation { .. }
            | Action::SendEmbassy { .. } => Watch::Reaches(ActionReach::OwnCities),
            Action::AppointGovernor { governor, .. }
            | Action::ReassignGovernor { governor, .. }
            | Action::PromoteGovernor { governor, .. }
                if !governor_posts::goes_abroad(*governor) =>
            {
                Watch::Reaches(ActionReach::OwnCities)
            }
            Action::Attack { .. }
            | Action::Ranged { .. }
            | Action::CityStrike { .. }
            | Action::EncampmentStrike { .. }
            | Action::DistrictStrike { .. }
            | Action::AirStrike { .. }
            | Action::PriorityTarget { .. } => {
                let (others, own) = self.blow_stamps(pid);
                Watch::Blow { others, own }
            }
            Action::BuildRailroad { .. }
            | Action::BuildRoad { .. }
            | Action::PillageRoad { .. }
            | Action::RepairRoad { .. } => self.watch_land(pid, None),
            Action::Improve { unit, .. } | Action::RepairImprovement { unit }
                if self
                    .units
                    .get(unit)
                    .is_some_and(|unit| self.is_plain_land(unit.pos)) =>
            {
                self.watch_land(pid, Some(self.map.tiles.write_chain()))
            }
            Action::BuyPlot { pos, .. } if self.is_plain_land(*pos) => {
                self.watch_land(pid, Some(self.map.tiles.write_chain()))
            }
            _ => Watch::Reaches(ActionReach::Board),
        }
    }

    /// What `pid` has that is felt in the cities of others, whatever it does.
    ///
    /// * Its dealings. A unit bought or upgraded can be the one a city-state's quest asks
    ///   for: its Envoy may make `pid` the Suzerain, whose wars the city-state joins, and
    ///   those at war with a city-state lose what their own Envoys there pay.
    /// * The Culture it ever spent, which makes its tourists at home. A new civic takes
    ///   what waited for one, and a rival that is not culturally dominant over `pid` any
    ///   more gets 4 Gold less from each Trade Route it sends here.
    fn felt_abroad(&self, pid: usize) -> (u64, f64) {
        if !self.query_memo.keeps_rival_yields.get() {
            return (0, 0.0);
        }
        let seat = self.players.get(pid);
        seat.map_or((0, 0.0), |p| (fold_dealings(p, 0), p.culture_lifetime))
    }

    fn watch_step(&self, units: [Option<u32>; 2]) -> Watch {
        Watch::Step {
            units,
            from_a_garrison: self.stand_in_a_garrison(units),
            rosters: self.roster_stamps(),
        }
    }

    fn stand_in_a_garrison(&self, units: [Option<u32>; 2]) -> bool {
        units.iter().flatten().any(|uid| {
            self.units.get(uid).is_some_and(|unit| {
                // A linked escort can move with a civilian. Count the whole
                // company conservatively, as a swap can move it too.
                self.holds_a_garrison(unit.pos)
                    && ((self.unit_kind_is_military(unit.kind)
                        && self.garrison_can_pay_amenities(unit.owner))
                        || self.company_of(*uid).len() > 1)
            })
        })
    }

    fn roster_stamps(&self) -> (u64, u64, u64) {
        (
            self.units.roster_epoch(),
            self.cities.generation(),
            self.players.epoch_beyond_sight(),
        )
    }

    fn watch_order(&self, pid: usize, city: u32, item: &Item) -> Watch {
        // Check both ends of the change. A project that only converts production
        // or pays on completion has no effect on other cities while it runs.
        let wider_project = |item: &Item| {
            let Item::Project { project } = item else {
                return false;
            };
            self.rules.projects.get(project).is_none_or(|spec| {
                spec.full_power_while_active
                    || !spec.effects.is_empty()
                    || spec.requires_resource.is_some()
            })
        };
        let building = self.cities.get(&city).and_then(|held| held.queue.first());
        if matches!(item, Item::District { .. } | Item::Wonder { .. })
            || wider_project(item)
            || building.is_some_and(wider_project)
        {
            return Watch::Reaches(ActionReach::OwnCities);
        }
        Watch::Order {
            city,
            stock: self.stock_stamp(pid),
        }
    }

    /// Work that writes a plot. A `chain` to read the written plots from, or none for a
    /// railroad, which pays no city wherever it runs.
    fn watch_land(&self, pid: usize, chain: Option<u64>) -> Watch {
        if self.players.get(pid).is_none_or(|p| p.is_minor) {
            return Watch::Reaches(ActionReach::Board);
        }
        Watch::Land {
            others: self.others_stamp(pid, None),
            epoch: self.map.tiles.epoch(),
            chain,
        }
    }

    fn is_plain_land(&self, pos: Pos) -> bool {
        self.map
            .tiles
            .get(&pos)
            .is_some_and(Self::tile_safe_for_rival_yields)
    }

    fn watch_close(&self) -> Watch {
        let seats = self.players.len();
        let next = (1..=seats)
            .map(|step| (self.current + step) % seats)
            .find(|&seat| self.players[seat].alive)
            .filter(|&next| next > self.current);
        let Some(next) =
            next.filter(|_| self.planning_role != PlanningRole::Seat && !self.is_finished())
        else {
            return Watch::Reaches(ActionReach::Board);
        };
        Watch::Close {
            next,
            ending: self.current,
            settings: self.own_settings_stamp(self.current),
            turn: self.turn,
            others: self.others_stamp(next, Some(self.current)),
            epoch: self.map.tiles.epoch(),
            chain: self.map.tiles.write_chain(),
            dominant: self.dominant_routes(),
        }
    }

    /// By Trade Route: whether its owner is culturally dominant over the one it goes to,
    /// which pays 4 Gold. The visitors of anybody settle that, not only of those two:
    /// they come out of the tourists the other keeps at home. So a third seat's turn
    /// changes it (game 33 of 20261231000, turn 130: a city of seat 5 as seat 1's began).
    fn dominant_routes(&self) -> Vec<bool> {
        let _memo = self.query_memo();
        (self.routes.iter())
            .map(|route| {
                (self.cities.owner_of(route.dest))
                    .is_some_and(|over| self.culturally_dominates(route.owner, over))
            })
            .collect()
    }

    /// The action is over, `done` or refused: keep what it did not reach.
    fn stop_watching(&self, pid: usize, watch: Watch, before: (u64, f64), done: bool) {
        let memo = &self.query_memo;
        let epoch_now = self.map.tiles.epoch();
        let reach = match watch {
            Watch::Reaches(reach) => reach,
            Watch::Card if done => ActionReach::Board,
            Watch::Card => ActionReach::UnitOnly,
            Watch::Step {
                units,
                from_a_garrison,
                rosters,
            } => {
                if from_a_garrison
                    || self.roster_stamps() != rosters
                    || self.stand_in_a_garrison(units)
                {
                    ActionReach::Board
                } else {
                    ActionReach::UnitOnly
                }
            }
            Watch::Order { city, stock } if self.stock_stamp(pid) == stock => {
                ActionReach::Production(city)
            }
            Watch::Order { .. } => ActionReach::OwnCities,
            Watch::Blow { others, own } if done => match self.blow_stamps(pid) {
                (after, _) if after != others => ActionReach::Board,
                (_, after) if after != own => ActionReach::OwnCities,
                _ => ActionReach::UnitOnly,
            },
            Watch::Blow { .. } => ActionReach::Board,
            Watch::Land {
                others,
                epoch,
                chain,
            } => {
                if done
                    && self.others_stamp(pid, None) == others
                    && chain.is_none_or(|chain| {
                        epoch_now == epoch || self.tiles_written_only_for_owner(pid, chain)
                    })
                {
                    memo.finish_local_tile_action(epoch, epoch_now);
                    return;
                }
                ActionReach::Board
            }
            Watch::Close {
                next,
                ending,
                settings,
                turn,
                others,
                epoch,
                chain,
                dominant,
            } => {
                if done
                    && !self.is_finished()
                    && (self.current, self.turn) == (next, turn)
                    && self.others_stamp(next, Some(ending)) == others
                    && (epoch_now == epoch || self.tiles_written_only_for_owner(next, chain))
                {
                    memo.finish_end_turn_transition(next, &self.cities, settings, epoch, epoch_now);
                    // `next` may have learned something as its turn began.
                    self.forget_route_partners(next);
                    // The same routes: `others_stamp` reads who sends each of them where.
                    let now = self.dominant_routes();
                    for (route, _) in (self.routes.iter())
                        .zip(dominant.iter().zip(&now))
                        .filter(|(_, (was, is))| was != is)
                    {
                        memo.forget_kept_city(route.origin);
                    }
                    return;
                }
                ActionReach::Board
            }
        };
        let (dealings, culture) = self.felt_abroad(pid);
        let reach = if dealings == before.0 {
            reach
        } else {
            ActionReach::Board
        };
        memo.action_ends(reach);
        if reach == ActionReach::OwnCities || culture != before.1 {
            self.forget_route_partners(pid);
        }
        if culture != before.1 {
            self.forget_routes_abroad();
        }
    }

    #[inline]
    fn tile_safe_for_rival_yields(tile: &crate::world::Tile) -> bool {
        tile.wonder.is_none()
            && tile.district.is_none()
            && tile.resource.is_none()
            && tile.improvement != Some(crate::name!("feitoria"))
    }

    /// Drop what is kept about the cities of others that a Trade Route joins to
    /// one of `pid`'s. A route is how one empire's affairs reach another's city:
    /// Democracy feeds the ally's city it trades with, and Peter's Grand Embassy
    /// pays by how far the other side's technologies are ahead.
    fn forget_route_partners(&self, pid: usize) {
        if !self.query_memo.keeps_rival_yields.get() {
            return;
        }
        for route in &self.routes {
            let theirs = |cid: u32| self.cities.owner_of(cid) != Some(pid);
            match (theirs(route.origin), theirs(route.dest)) {
                (true, false) => self.query_memo.forget_kept_city(route.origin),
                (false, true) => self.query_memo.forget_kept_city(route.dest),
                _ => {}
            }
        }
    }

    /// Drop what is kept about every city that sends a Trade Route abroad. More Culture
    /// makes more tourists, and once a civilization has fewer than are drawn from it,
    /// everybody's visitors grow with it: whoever draws them may become culturally
    /// dominant over a third one. A new civic that spends what waited for it is rare.
    fn forget_routes_abroad(&self) {
        for route in &self.routes {
            if self.cities.owner_of(route.origin) != self.cities.owner_of(route.dest) {
                self.query_memo.forget_kept_city(route.origin);
            }
        }
    }

    /// True when every tile written since `chain_before` leaves every other
    /// player's `city_yields`, citizen plans, and luxury splits untouched:
    /// owned by `owner` (or unowned), carrying no wonder/district/resource/
    /// feitoria, and strictly beyond distance 4 (worked ring 3 + neighbor
    /// appeal/adjacency ring 1) of every city owned by another seat.
    fn tiles_written_only_for_owner(&self, owner: usize, chain_before: u64) -> bool {
        if self.players.get(owner).is_none_or(|p| p.is_minor) {
            return false;
        }
        let Some(written) = self.map.tiles.writes_since(chain_before) else {
            return false;
        };
        for pos in written {
            let Some(tile) = self.map.tiles.get(&pos) else {
                return false;
            };
            if !Self::tile_safe_for_rival_yields(tile) {
                return false;
            }
            if let Some(cid) = tile.owner_city {
                if !self.cities.get(&cid).is_some_and(|c| c.owner == owner) {
                    return false;
                }
            }
            if self
                .cities
                .values()
                .any(|c| c.owner != owner && self.wdist(pos, c.pos) <= 4)
            {
                return false;
            }
        }
        true
    }

    /// What a `Produce` must leave alone for its seat's other cities' kept
    /// yields to stand: the seat's strategic stockpile and its counters,
    /// folded.
    fn stock_stamp(&self, pid: usize) -> u64 {
        let Some(seat) = self.players.get(pid) else {
            return 0;
        };
        let stockpile = seat.strategic_resources.iter().fold(
            seat.strategic_resources.len() as u64,
            |hash, (resource, amount)| mix(mix(hash, u64::from(resource.id())), amount.to_bits()),
        );
        mix(
            mix(stockpile, seat.counters.len() as u64),
            seat.era_score as u64,
        )
    }

    /// Folds the units on `city`'s defending districts into a watch. They
    /// garrison it as those on its City Center do.
    fn fold_fort_garrisons(&self, city: &City, mut watch: u64) -> u64 {
        if city.districts.0.is_empty() {
            return watch;
        }
        for plot in self.garrison_plots(city).skip(1) {
            watch = mix(watch, 1);
            for &uid in self.unit_ids_at(plot) {
                watch = mix(watch, u64::from(uid));
            }
        }
        watch
    }

    /// Folds in what `p` has set for its own cities.
    fn fold_settings(&self, p: &Player, mut watch: u64) -> u64 {
        watch = mix(watch, self.war_weariness_stamp(p.id));
        watch = mix(watch, u64::from(p.gold < 0.0));
        watch = mix(watch, p.policies.len() as u64);
        watch = mix(watch, u64::from(p.pantheon.is_some()));
        watch = mix(watch, p.techs.len() as u64);
        watch = mix(watch, p.civics.len() as u64);
        watch = mix(watch, p.counters.len() as u64);
        watch = mix(watch, p.open_borders_until.len() as u64);
        watch = mix(watch, p.age.len() as u64);
        watch = mix(watch, u64::from(p.anarchy_turns));
        watch
    }

    /// Split `(rival_hash, own_hash)` snapshot around combat actions so field
    /// skirmishes that touch no tiles, cities, garrisons, religious pressure,
    /// war weariness, contacts, or counters preserve kept city yields.
    fn blow_stamps(&self, pid: usize) -> (u64, u64) {
        let mut rh = self.map.tiles.epoch();
        rh = mix(rh, self.cities.len() as u64);
        rh = mix(rh, self.at_war.len() as u64);
        let mut oh = rh;
        let mut met_sum = 0usize;
        for p in &self.players {
            met_sum += p.met.len();
            let entry = mix(
                mix(
                    mix(
                        mix(
                            mix(
                                mix(u64::from(p.alive), self.war_weariness_stamp(p.id)),
                                u64::from(p.gold < 0.0),
                            ),
                            p.counters.len() as u64,
                        ),
                        p.envoys.len() as u64,
                    ),
                    ((p.techs.len() as u64) << 16) | (p.civics.len() as u64),
                ),
                p.era_score as u64,
            );
            rh = mix(rh, u64::from(p.alive));
            rh = mix(rh, p.envoys.len() as u64);
            if p.id == pid {
                oh = mix(oh, entry);
            } else {
                rh = mix(rh, entry);
            }
        }
        rh = mix(rh, met_sum as u64);
        oh = mix(oh, met_sum as u64);
        for c in self.cities.values() {
            let mut ch = mix(u64::from(c.id), c.owner as u64);
            ch = mix(ch, c.pop as u64);
            ch = mix(ch, c.loyalty.to_bits());
            ch = mix(ch, c.occupied_from.unwrap_or(usize::MAX) as u64);
            ch = mix(ch, c.palace_key());
            ch = mix(ch, c.pillaged_buildings.len() as u64);
            if !c.ruined.is_empty() {
                ch = mix(ch, c.ruined.len() as u64);
            }
            ch = mix(
                ch,
                u64::from(c.encampment_pillaged) | (u64::from(c.center_pillaged) << 1),
            );
            // Byzantium's Taxis: a kill presses its Religion on the cities about.
            for &val in c.pressure.values() {
                ch = mix(ch, val.to_bits());
            }
            let occ = self.unit_ids_at(c.pos);
            ch = mix(ch, occ.len() as u64);
            for &uid in occ {
                ch = mix(ch, u64::from(uid));
            }
            ch = self.fold_fort_garrisons(c, ch);
            if c.owner == pid {
                oh = mix(oh, ch);
            } else {
                rh = mix(rh, ch);
            }
        }
        (rh, oh)
    }

    /// Snapshot of every board and diplomatic field read by `city_yields`,
    /// citizen plans, and luxury splits for seats other than `skip_pid`.
    /// Checked before and after a non-wrapping `do_end_turn()` or local tile
    /// action. For seats neither `skip_pid` nor `exact_pid`, folds the per-seat
    /// non-sight write epoch (`seat_epoch`) and `cities.owner_generation`,
    /// avoiding `Arc<Player>` dereferences and envoy/governor/alliance scans.
    fn others_stamp(&self, skip_pid: usize, exact_pid: Option<usize>) -> u64 {
        let mut h = self.turn as u64;
        h = mix(h, self.cities.len() as u64);
        h = mix(h, self.at_war.len() as u64);
        for &(a, b) in &self.at_war {
            h = mix(h, ((a as u64) << 16) | b as u64);
        }
        h = mix(h, self.active_trade_deals.len() as u64);
        for deal in &self.active_trade_deals {
            h = mix(h, u64::from(deal.id));
        }
        h = mix(h, self.routes.len() as u64);
        for route in &self.routes {
            h = mix(
                h,
                ((route.owner as u64) << 40)
                    | ((u64::from(route.origin)) << 20)
                    | u64::from(route.dest),
            );
        }
        h = mix(h, self.active_congress_effects.len() as u64);
        h = mix(h, self.active_emergencies.len() as u64);
        let n_players = self.players.len();
        if n_players > 32 {
            return self.others_stamp_at_a_large_table(skip_pid, h);
        }
        for pid in 0..n_players {
            if pid == skip_pid {
                h = fold_dealings(&self.players[pid], h);
            } else if exact_pid == Some(pid) {
                let p = &self.players[pid];
                h = fold_dealings(p, h);
                h = mix(h, self.cities.owner_generation(pid));
                h = self.fold_settings(p, h);
            } else {
                h = mix(h, self.players.seat_epoch(pid).unwrap_or(0));
                h = mix(h, self.cities.owner_generation(pid));
            }
        }
        for c in self.cities.values() {
            if c.owner != skip_pid {
                let occ = self.unit_ids_at(c.pos);
                if !occ.is_empty() {
                    h = mix(h, (u64::from(c.id) << 32) | (occ.len() as u64));
                    for &uid in occ {
                        h = mix(h, u64::from(uid));
                    }
                }
                h = self.fold_fort_garrisons(c, h);
            } else {
                h = mix(h, c.great_person_foreign_route_gold.to_bits());
            }
        }
        h
    }

    #[cold]
    #[inline(never)]
    fn others_stamp_at_a_large_table(&self, skip_pid: usize, mut h: u64) -> u64 {
        for p in &self.players {
            h = fold_dealings(p, h);
            if p.id != skip_pid {
                h = self.fold_settings(p, h);
            }
        }
        for c in self.cities.values() {
            if c.owner != skip_pid {
                h = mix(h, u64::from(c.id));
                h = mix(h, c.owner as u64);
                h = mix(h, c.pop as u64);
                h = mix(h, c.owned_tiles.len() as u64);
                h = mix(h, c.loyalty.to_bits());
                h = mix(h, c.buildings.len() as u64);
                h = mix(h, c.districts.len() as u64);
                h = mix(h, c.pillaged_buildings.len() as u64);
                if !c.ruined.is_empty() {
                    h = mix(h, c.ruined.len() as u64);
                }
                h = mix(
                    h,
                    u64::from(c.encampment_pillaged) | (u64::from(c.center_pillaged) << 1),
                );
                h = mix(h, c.pressure.len() as u64);
                for (rel, &val) in &c.pressure {
                    h = mix(h, rel.len() as u64);
                    h = mix(h, val.to_bits());
                }
                h = mix(h, c.atheist_pressure.to_bits());
                h = mix(h, c.occupied_from.unwrap_or(usize::MAX) as u64);
                h = mix(h, c.palace_key());
                let occ = self.unit_ids_at(c.pos);
                h = mix(h, occ.len() as u64);
                for &uid in occ {
                    h = mix(h, u64::from(uid));
                }
                h = self.fold_fort_garrisons(c, h);
            } else {
                h = mix(h, c.great_person_foreign_route_gold.to_bits());
            }
        }
        h
    }
}
