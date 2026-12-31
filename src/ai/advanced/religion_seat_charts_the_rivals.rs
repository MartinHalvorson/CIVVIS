//! `religion-seat-charts-the-rivals`: a Religion-target founder keeps charting
//! until it knows enough of every rival's cities to hold a majority of them,
//! and takes Cartography sooner.
//!
//! **Why (live Deity Russia, 6 majors, Continents, Online, 2026-11-10).** A
//! Religious victory asks for a strict majority of cities in every living
//! major, and a spreader can only be sent to a city the seat has seen. Run
//! civvis-20261110T012017Z held four of five majors at t167 (Portugal 5 of 9
//! cities, America 7 of 13, Australia 4 of 7, Gran Colombia 10 of 15) and lost
//! to America's Science at t185 with Byzantium at 0 of 12: Byzantium was met
//! at t108, seven turns after Cartography (t101), and the seat knew 2 of its
//! 12 cities from t125 to t175 with a Caravel and two Galleys afloat. Nine
//! long games of 2026-11-09/10 met their overseas rivals at t102-136, knew
//! Cartography at t79-113 with Shipbuilding at t51-72, and at t100 knew 2-14
//! rival cities of the 14-37 their met rivals held; 005727Z had seen 18 of 54
//! at t199 and one rival's cities never.
//!
//! `contact-fleet` already holds a hull, lays one down and sails for foreign
//! landfall, but its gap closes on the first city of each major, which is
//! what a Spy or a ballot needs and one twelfth of what this seat needs.
//!
//! **What the gene does**, for a seat aiming at Religion that has founded:
//! - **Gap.** A met major is *under-charted* while the seat knows fewer of its
//!   cities than a strict majority of the host's public count plus
//!   [`CHARTED_SPARE_CITIES`] (never more than it has). While one is, the
//!   contact gap stays open ([`BasicAi::contact_gap_open`]), so every part of
//!   `contact-fleet` goes on: the hull hold, the sea scout's queue claim and
//!   the ocean-crossing landfall routing. It needs `contact-fleet` armed.
//! - **Research.** While a living major is unmet, unlocated or under-charted
//!   and the empire touches water, each technology on the way to Cartography
//!   is worth [`CARTOGRAPHY_VALUE`] more
//!   ([`AdvancedAi::religion_seat_cartography_value`]). In Gathering Storm
//!   that is Shipbuilding and the Currency line to Mathematics, then Buttress
//!   (`TECH_CARTOGRAPHY` requires `TECH_BUTTRESS`, `Expansion2`), which the
//!   live seats reached 28-47 turns after Shipbuilding.
//!
//! - **The hull.** The seat's last rivals are overseas, and the turn it
//!   meets them bounds the turn it can win: civvis-20261110T112233Z met its
//!   last three at t130-142 and lost at t193 holding four of five majors,
//!   its corps one to three tiles from the fifth's cities. Two rules:
//!   - *It keeps the head.* `sea-scout-claims-the-queue` lays the hull down
//!     and other queue claims take the head back. Over today's 17 long live
//!     games the journal has 73 such lines (Campus slot 29, bound Granary
//!     25, Campus building 7, backlog Builder 6, producer Industrial Zone
//!     5, Aqueduct 1); civvis-20261110T100022Z knew Cartography at t89,
//!     claimed at t91, t95, t97 and t101, lost the head 15 times and
//!     floated its first ship at t107. Those six claims now leave the
//!     committed hull alone ([`AdvancedAi::charting_hull_holds`], the
//!     `contact-fleet` commitment for this seat): one city, the hull that
//!     finishes soonest, until a ship of ours is charting.
//!   - *A technology early.* The claim waits for a ship that can cross
//!     Ocean, which is the turn Cartography lands, so the ship is a build
//!     behind. With Buttress known (`TECH_CARTOGRAPHY` requires
//!     `TECH_BUTTRESS`; 7 to 13 turns apart in four live games) the claim
//!     may lay the hull down
//!     ([`AdvancedAi::religion_seat_hull_before_cartography`]); Cartography
//!     gives every ship already afloat the Ocean.
//!   - *It is an eye, not a soldier.* civvis-20261110T123943Z floated its
//!     Galley at t77, eleven turns before Cartography, and met its last two
//!     rivals at t112 and t144. Between t77 and t133 the journal has its
//!     sea task forces on 206 lines (the reserve 127, a Settler's escort 50,
//!     Destroy missions 26, other 3), and that Galley never sailed more than
//!     32 tiles from the capital. civvis-20261110T112233Z lost its only ship
//!     at t110 striking for a Destroy mission at 0.8 local strength. The
//!     appointed unlinked warship of ours with water still to chart
//!     ([`AdvancedAi::religion_seat_charting_ship`]) is left out of the
//!     objective board's pool and is not bound as a Settler's naval guard,
//!     so the sea scout's turn has it. One ship: the rest of the fleet
//!     fights as before, and an embarked Settler waits for another hull.
//!     With ocean passage available, a healthy, fast hull is a better eye
//!     than the first one afloat. A healthy charting ship in open water takes
//!     a safe step toward the fog before a non-finishing swing at a barbarian, while
//!     there is still a major to meet, locate or chart. Russia 094623Z's Caravel
//!     took two swings at a Galley on t101–102 and traded 21 health. It
//!     met Georgia on t102 but still knew none of its cities at t125.
//! - **Across the water.** The charting goal was dry ground beside a rival
//!   city we know, or dry fog within reach of the unit, so a rival overseas
//!   with no city seen drew nobody. Six live games of 2026-11-10 on the armed
//!   rule set, counting our Missionaries and Apostles embarked at t90, t105,
//!   t120, t135 and t150: the two wins had 6, 12, 12, 11, 20 and 10, 13, 8,
//!   18, 10; the four losses had 0 to 4 at every mark before t150. The wins
//!   had explored 57% and 50% of the map by t125 and knew 41 of 43 and 56 of
//!   57 rival cities at the end; the losses had explored 24% to 37%, and
//!   civvis-20261110T125333Z ended at t185 with 34% explored, 22 of 50 rival
//!   cities known, none of two rivals met at t110-117, and 24 spreaders with
//!   75 charges standing. So with no dry goal left and a major still unmet
//!   or under-charted, a charting spreader takes the fog an explorer of ours
//!   would take from where it stands, water included
//!   ([`AdvancedAi::religion_seat_sea_charting_goal`]), and keeps it like any
//!   other charting goal.
//! - **Spreaders.** A Scout cannot enter a rival's closed borders and a
//!   religious unit can. In civvis-20261110T054430Z, with the gap and the
//!   research parts armed, the seat bought fifteen Apostles between t75 and
//!   t150 and sent no spread in those 75 turns: it knew 2-3 of Rome's 8-12
//!   cities, 0-2 of Byzantium's 6-9 and none of Arabia's 7-8, every one it
//!   knew already followed its faith, and 20 to 27 religious units stood idle
//!   while one last-charge Missionary scouted. So a spreader of ours with
//!   nothing left to convert walks to the nearest unexplored dry ground
//!   within [`CHARTING_RADIUS`] of a known city of an under-charted rival
//!   ([`AdvancedAi::religion_seat_spreader_charts`]), where its other cities
//!   stand, and when a rival under-charted has no known city at all it takes
//!   the long expedition `missionary-last-charge-explores-2` gives a
//!   last-charge Missionary. It keeps its charges; the next city it reveals
//!   is a target the turn it appears.
//! - **Scouts.** A corps that always has work never idles: in
//!   civvis-20261110T073607Z 60 of 102 spread charges went to our own cities
//!   under a neighbour's pressure, and at t157 the seat knew 0 of Australia's
//!   9 cities, 2 of France's 16, 2 of England's 8 and 4 of Brazil's 9. So
//!   while a met rival is under-charted, one spreader for each such rival, up
//!   to one in every [`SCOUT_SHARE`] of the corps, charts before it spreads
//!   ([`AdvancedAi::religion_seat_scout_charts`]): the spreaders with the
//!   fewest charges left, whose next spread is worth least.
//! - **A kept goal.** A goal chosen afresh each turn is a different tile
//!   each turn. In civvis-20261110T110341Z the journal has the corps
//!   charting on 1,638 lines between t75 and t150, and its units circled
//!   home: one walked 58 tiles between t78 and t112 for a net 16, another 52
//!   for 13; the seat knew 7 of 17 rival cities at t100, sent 8 spread
//!   orders from t50 to t125 with 28 religious units, and held its first
//!   major at t160. So a charting unit keeps its tile until it is seen or
//!   cannot be reached (`AdvancedAi::charting_goals`), and a new one is the
//!   unexplored ground nearest the under-charted rival city nearest the
//!   unit, the corps spread over the first [`CHARTING_ROUTE_TRIES`] of them.
//! - **Surplus.** A corps far larger than its known work is the same
//!   problem at scale. civvis-20261110T100022Z bought twenty Apostles
//!   between t75 and t125 and held 26 to 36 religious units while it knew 3
//!   of the 15 cities of the rivals it had met; its one priced target asked
//!   five charges and stood behind rival Apostles, and two or three scouts
//!   charted. It held no major until t144, four of five at t203, and lost to
//!   a rival's Science that turn eight Apostle charges short. So where the
//!   host's rows price the known work
//!   (`AdvancedAi::campaign_charges_known`), every spreader beyond
//!   [`SURPLUS_COVER`] charges for each charge that work asks can chart too.
//!   Reserve the actual charges of units left to spread before sending
//!   extra scouts. Keep the ordinary scout share even in a tight race.
//!
//! Off, for a seat aiming elsewhere, or before the founding, nothing changes.

use super::*;

/// Cities beyond a strict majority the seat wants to know of each rival, so
/// one city that will not flip does not end the campaign against its owner.
pub(crate) const CHARTED_SPARE_CITIES: usize = 1;

/// How far from a known city of an under-charted rival its unexplored ground
/// is searched. Rival cities stand four to six tiles apart and a city's
/// pressure reaches ten (`RELIGION_SPREAD_ADJACENT_CITY_DISTANCE`).
pub(super) const CHARTING_RADIUS: i32 = 9;

/// The first reachable unexplored tiles, nearest the rival's city first.
/// A unit takes one of them by its id, so a corps fans out instead of
/// queueing for one tile.
const CHARTING_ROUTE_TRIES: usize = 8;

/// One spreader in this many may be a scout. A corps of three sends none.
pub(super) const SCOUT_SHARE: usize = 4;

/// The charges the corps keeps for each charge the cities it can see still
/// ask of it, before the rest chart. Two: a spread can be lost to a death on
/// the way or undone by a rival's visit.
pub(super) const SURPLUS_COVER: u32 = 2;

/// Charges a fresh spreader carries, for turning surplus charges into units.
const CHARGES_PER_SPREADER: u32 = 3;

const CHARTING_SHIP_MIN_HP: i32 = 70;

/// Added to a technology on the way to Cartography. The shipped water goal
/// pays 150-230 for the same step when it applies (`research_value`).
pub(super) const CARTOGRAPHY_VALUE: f64 = 300.0;

impl BasicAi {
    /// The cities of `rival` that `pid` knows: on the board on a tile it has
    /// explored, or in its city memory and no longer on the board.
    pub(crate) fn rival_cities_known(g: &Game, pid: usize, rival: usize) -> usize {
        let Some(seat) = g.players.get(pid) else {
            return 0;
        };
        let live_known = g.cities.with_ids_for_owner(rival, |cids| {
            cids.iter()
                .filter(|cid| seat.explored.contains(&g.cities[cid].pos))
                .count()
        });
        live_known
            + seat
                .remembered_cities
                .values()
                .filter(|city| city.owner == rival && !g.cities.contains_key(&city.id))
                .count()
    }

    /// Whether `pid` knows too few of `rival`'s cities to convert a majority
    /// of them. The count is the host's public figure, because a live board
    /// holds only the cities this seat has seen; a simulated board holds all.
    pub(crate) fn rival_is_under_charted(g: &Game, pid: usize, rival: usize) -> bool {
        let count = g
            .observed_public_empire_stats
            .get(&rival)
            .and_then(|stats| stats.city_count)
            .unwrap_or_else(|| g.player_city_ids(rival).len());
        let wanted = (count / 2 + 1 + CHARTED_SPARE_CITIES).min(count);
        Self::rival_cities_known(g, pid, rival) < wanted
    }

    /// Living majors `pid` has met, still needs to convert (when `pid` has
    /// founded a religion), and knows too few cities of.
    pub(crate) fn under_charted_majors(g: &Game, pid: usize) -> usize {
        let own_faith = g.players[pid].religion.as_deref();
        g.players
            .iter()
            .filter(|rival| {
                rival.id != pid
                    && rival.alive
                    && rival.is_major()
                    && !g.same_team(pid, rival.id)
                    && g.has_met(pid, rival.id)
                    && !own_faith.is_some_and(|faith| {
                        AdvancedAi::religion_campaign_has_converted_civ(g, rival.id, faith)
                    })
                    && Self::rival_is_under_charted(g, pid, rival.id)
            })
            .count()
    }

    /// The contact gap as this seat reads it: `contact-fleet`'s own, or, for
    /// a seat `religion-seat-charts-the-rivals` acts for, a met major still
    /// under-charted, or a lane charting gene's own gap
    /// (`domination-charts-every-capital`: a rival capital never seen). See
    /// the module and `advanced/domination_charts_every_capital.rs`.
    pub(crate) fn contact_gap_open(&self, g: &Game, pid: usize) -> bool {
        Self::contact_fleet_gap(g, pid)
            || (self.charts_rival_majorities && Self::under_charted_majors(g, pid) > 0)
            || self.lane_charting_gap
    }
}

impl AdvancedAi {
    /// Whether the gene acts for this seat: on (or auto-armed on large
    /// No-Barbarians planning games), aiming at Religion, founded.
    pub(super) fn religion_seat_charts_the_rivals_active(&self, g: &Game, pid: usize) -> bool {
        (self.religion_seat_charts_the_rivals || self.large_no_barbarians_planning_game(g))
            && self.active_victory_target(g) == Some(VictoryTarget::Religion)
            && g.players[pid].religion.is_some()
    }

    /// Whether the hull at the head of `cid` is this seat's committed contact
    /// ship, which other queue claims leave to finish: the gene acts for the
    /// seat and `contact-fleet` holds the hull
    /// ([`Self::naval_eye_commitment`]). See the module.
    pub(super) fn charting_hull_holds(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
        item: &Item,
    ) -> bool {
        self.seat_charts_the_water(g, pid) && self.naval_eye_commitment(g, pid, cid, plan, item)
    }

    /// The seat's charting ship, while the gene acts and the contact gap is
    /// open. Prefer a healthy, faster ocean-going hull for Religion once
    /// ocean passage opens. Before that (and for other lanes), keep the
    /// first reachable hull. The board and the Settler's guard leave it alone.
    pub(super) fn religion_seat_charting_ship(&self, g: &Game, pid: usize) -> Option<u32> {
        if !self.seat_charts_the_water(g, pid) || !self.base.contact_gap_open(g, pid) {
            return None;
        }
        let mut charts = crate::ai::naval::WaterwayCharts::new(g, pid);
        let mut hulls = g.player_unit_ids(pid).into_iter().filter(|uid| {
            let unit = &g.units[uid];
            let spec = &g.rules.units[unit.kind];
            spec.class == "military"
                && spec.domain.as_deref() == Some("sea")
                && unit.linked_to.is_none()
                && BasicAi::naval_recon_ship_can_chart_charted(g, *uid, &mut charts)
        });
        if !self.religion_seat_charts_the_rivals_active(g, pid)
            || !BasicAi::naval_recon_can_cross_ocean(g, pid)
        {
            return hulls.next();
        }
        hulls.max_by(|left, right| {
            let healthy = |uid: &u32| g.units[uid].hp >= CHARTING_SHIP_MIN_HP;
            healthy(left)
                .cmp(&healthy(right))
                .then_with(|| g.unit_max_moves(*left).total_cmp(&g.unit_max_moves(*right)))
                .then(right.cmp(left))
        })
    }

    /// A free, healthy charting hull can take a safe step toward its fog
    /// rather than spend the turn on a non-finishing barbarian attack.
    /// The tactical caller keeps urgent home defense, recovery, and kills.
    pub(super) fn charting_ship_sails_past_the_skirmish(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
    ) -> bool {
        let unit = &g.units[&uid];
        if !self.religion_seat_charts_the_rivals_active(g, pid)
            || !self.base.contact_fleet
            || unit.hp < CHARTING_SHIP_MIN_HP
            || !BasicAi::naval_recon_can_cross_ocean(g, pid)
            || g.at_war_with_a_major(pid)
            || g.player_city_ids(pid)
                .into_iter()
                .any(|city| g.wdist(unit.pos, g.cities[&city].pos) <= 3)
        {
            return false;
        }
        let (unmet, unlocated) = BasicAi::contact_fleet_missing_majors(g, pid);
        let under_charted = BasicAi::under_charted_majors(g, pid);
        if unmet + unlocated + under_charted == 0
            || self.religion_seat_charting_ship(g, pid) != Some(uid)
        {
            return false;
        }
        let goal = self.base.exploration_goal(g, pid, uid, false);
        // This is charting, not an attack through the danger envelope. Ask
        // the engine's visible move-and-strike forecast for the actual stop.
        // A safe large-scale destination does not justify an unsafe step.
        let max_reply = f64::from((unit.hp - 60).min(20));
        let mut danger = self.danger_field(g, pid, true);
        let mut safe = |next| g.can_move(uid, next) && danger.danger(next, uid) <= max_reply;
        let next = goal.and_then(|goal| {
            let next = g.route_step(uid, goal, 0)?;
            if safe(next) {
                return Some(next);
            }
            // Check only this step's possible endpoints. A safe detour is
            // re-priced on every subsequent step as vision changes.
            let avoid = g
                .nbrs(unit.pos)
                .into_iter()
                .filter(|pos| !safe(*pos))
                .collect();
            g.route_step_avoiding_tiles(uid, goal, &avoid)
                .filter(|pos| safe(*pos))
        });
        // The best global landfall may have no route across the visible
        // coast. The Russian Caravel's t101 plan stopped here and fell
        // through to combat. If the long route cannot start, search for any
        // reachable fog in a bounded local horizon before spending the hull.
        let next = next.or_else(|| {
            let radius = g.unit_max_moves(uid).ceil().clamp(1.0, 8.0) as i32 + 3;
            let frontier: crate::fast_map::FastSet<_> = g
                .wdisk(unit.pos, radius)
                .into_iter()
                .filter(|pos| {
                    !g.players[pid].explored.contains(pos) && g.unit_can_traverse(uid, *pos)
                })
                .collect();
            g.route_step_to_any(uid, &frontier).filter(|pos| safe(*pos))
        });
        let Some(next) = next else {
            return false;
        };
        if !self.base.path_move(g, pid, uid, next) {
            return false;
        }
        think!(self.journal(), Military, Decision,
               "The charting {} keeps sailing", plain(g.units[&uid].kind.as_str());
               "a safe step toward unexplored water before a non-finishing barbarian attack, with {unmet} major(s) unmet, {unlocated} unlocated and {under_charted} under-charted"; next);
        true
    }

    /// Whether the sea scout's queue claim may lay a hull down before a ship
    /// can cross Ocean: the gene acts for this seat and Buttress, the last
    /// technology before Cartography, is known. See the module.
    pub(super) fn religion_seat_hull_before_cartography(&self, g: &Game, pid: usize) -> bool {
        if !self.seat_charts_the_water(g, pid) {
            return false;
        }
        if g.rules.techs.contains_key("buttress") {
            g.players[pid].techs.contains(&crate::name!("buttress"))
        } else {
            g.rules.techs.get("cartography").is_some_and(|spec| {
                !spec.requires.is_empty()
                    && spec
                        .requires
                        .iter()
                        .all(|req| g.players[pid].techs.contains(&Name::new(req)))
            })
        }
    }

    /// When the founder has spreaders ready for a sea crossing, make
    /// Cartography a goal. A score bonus cannot compete against a named
    /// peacetime upgrade. Persia (T12 20261215T113524Z) had converted both
    /// known rivals by turn 90. It knew Cartography on turn 104 and met
    /// the last of the five on turn 126, with a large corps already out.
    /// Only count our faith's units with a charge beyond the one they
    /// keep for scouting or religious combat.
    pub(super) fn religion_corps_needs_ocean(&self, g: &Game, pid: usize) -> bool {
        let player = &g.players[pid];
        if !self.religion_seat_charts_the_rivals_active(g, pid)
            || player.techs.contains(&crate::name!("cartography"))
            || g.at_war_with_a_major(pid)
            || BasicAi::contact_fleet_missing_majors(g, pid).0 == 0
        {
            return false;
        }
        let ready = g.units.values().filter(|unit| {
            unit.owner == pid
                && unit.charges > 1
                && matches!(unit.kind.as_str(), "missionary" | "apostle")
                && unit.religion == player.religion
        });
        ready.take(2).count() == 2
            && player.explored.iter().any(|pos| {
                g.map
                    .tiles
                    .get(pos)
                    .is_some_and(|tile| tile.terrain == crate::name!("ocean"))
            })
    }

    /// What the gene adds to `tech` in the research score: zero, or
    /// [`CARTOGRAPHY_VALUE`] for a step toward Cartography while a living
    /// major is unmet, unlocated or under-charted and the empire is coastal.
    pub(super) fn religion_seat_cartography_value(&self, g: &Game, pid: usize, tech: &str) -> f64 {
        if !self.seat_charts_the_water(g, pid)
            || g.players[pid].techs.contains(&crate::name!("cartography"))
            || !self.tech_leads_to(g, tech, "cartography")
            || !BasicAi::empire_is_coastal(g, pid)
        {
            return 0.0;
        }
        // `congress-cartography-outranks-the-plan`: a Congress seat's credit
        // stands over a Religion founder's own. `None` with the gene off.
        if let Some(credit) = self.congress_cartography_credit(g, pid) {
            return credit;
        }
        // `domination-charts-every-capital`: a lane charting gene's seat
        // reads its own schedule.
        if !self.religion_seat_charts_the_rivals_active(g, pid) {
            return self.lane_cartography_value(g, pid);
        }
        let (unmet, unlocated) = BasicAi::contact_fleet_missing_majors(g, pid);
        if unmet + unlocated + BasicAi::under_charted_majors(g, pid) == 0 {
            return 0.0;
        }
        CARTOGRAPHY_VALUE
    }
}

/// Rank by distance to the city, then distance from it, then tile.
/// Cities equally far from the unit must share one list. Once we have
/// eight routes, no ground near a more distant city can enter that list.
fn charting_choices(
    g: &Game,
    origin: Pos,
    anchors: &[Pos],
    mut open: impl FnMut(Pos) -> bool,
    mut reachable: impl FnMut(Pos) -> bool,
) -> Vec<Pos> {
    let mut cities: Vec<_> = anchors.iter().map(|&p| (g.wdist(origin, p), p)).collect();
    cities.sort_unstable();
    let mut candidates = Vec::new();
    let mut seen = BTreeSet::new();
    let mut near = Vec::new();
    for group in cities.chunk_by(|a, b| a.0 == b.0) {
        for &(_, anchor) in group {
            g.map.for_each_disk(anchor, CHARTING_RADIUS, |p| {
                if open(p)
                    && g.map
                        .get(p)
                        .is_some_and(|tile| g.rules.is_passable(tile) && !g.rules.is_water(tile))
                {
                    candidates.push((g.wdist(anchor, p), p));
                }
            });
        }
        candidates.sort_unstable();
        for (_, p) in candidates.drain(..) {
            // A tile shared by disks, or visited twice across the seam,
            // gets just one route check, even when that check fails.
            if seen.insert(p) && reachable(p) {
                near.push(p);
                if near.len() == CHARTING_ROUTE_TRIES {
                    return near;
                }
            }
        }
    }
    near
}

impl AdvancedAi {
    /// Where a charting spreader sails when no dry ground it knows of is left
    /// to chart and a major is still unmet or under-charted: the fog an
    /// explorer of ours would take from here, water included, outside every
    /// visible raider's reach and on a route this unit can follow. `None`
    /// before the seat can embark, and once every major is met and charted.
    /// See the module.
    fn religion_seat_sea_charting_goal(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        threats: &[BarbarianCaptureThreat],
    ) -> Option<Pos> {
        let unmet = g.players.iter().any(|rival| {
            rival.id != pid
                && rival.alive
                && rival.is_major()
                && !g.same_team(pid, rival.id)
                && !g.has_met(pid, rival.id)
        });
        if !unmet && BasicAi::under_charted_majors(g, pid) == 0 {
            return None;
        }
        self.base
            .exploration_goal(g, pid, uid, false)
            .filter(|goal| !Self::religious_tile_in_reach(g, pid, *goal, threats))
            .filter(|goal| g.route_step(uid, *goal, 0).is_some())
            // No unseen tile is open to it: see `spreaders_look_past_the_shore`.
            .or_else(|| self.water_edge_goal(g, pid, uid, threats))
    }

    /// A spreader of ours with nothing left to convert walks into an
    /// under-charted rival's ground: unexplored dry ground within
    /// [`CHARTING_RADIUS`] of the rival city nearest it, outside every
    /// visible raider's reach, kept from turn to turn until it is seen. With
    /// no known city of an under-charted rival to start from it takes the
    /// long expedition instead. False when the gene does not act for this
    /// seat, off the offensive, for another faith's spreader, when every met
    /// rival is charted, or when no such ground can be reached.
    pub(super) fn religion_seat_spreader_charts(
        &self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        religion: &str,
        offensive: bool,
    ) -> bool {
        let Some((goal, raiders)) = self.charting_course(g, pid, uid, religion, offensive) else {
            return false;
        };
        think!(self.journal(), Faith, Decision,
            "{} spreader charts a rival's ground", religion;
            "religion-seat-charts-the-rivals: nothing we know is left to convert and a rival holds cities we have not seen; a religious unit crosses closed borders and the sea, so it makes for unexplored ground {} tiles away",
            g.wdist(g.units[&uid].pos, goal));
        let stop = self.charting_stop_range(g, uid, goal);
        let ctx = self.march_with_raiders(g, pid, uid, Some(raiders));
        self.religious_step_toward_range_with_context(g, pid, uid, goal, stop, &ctx)
    }

    /// Cap the extra scouts by what the remaining units can actually cover.
    /// Persia had 130 charges on 34 units in civvis-t12-20261215T113524Z.
    /// Pricing each scout at three could send even the last Apostle away.
    /// The corps is sorted by charges, so reserve from the full end first.
    fn surplus_scouts(&self, corps: &[(i32, u32)], seekers: &[u32], demand: u32) -> usize {
        let supply: u32 = corps.iter().map(|(charges, _)| *charges as u32).sum();
        let mut reserve = SURPLUS_COVER.saturating_mul(demand);
        let estimate = (supply.saturating_sub(reserve) / CHARGES_PER_SPREADER) as usize;
        if estimate == 0 {
            return 0;
        }
        let mut slots = corps.len();
        for &(charges, id) in corps.iter().rev() {
            if reserve == 0 {
                break;
            }
            if !seekers.contains(&id) {
                reserve = reserve.saturating_sub(charges as u32);
            }
            slots -= 1;
        }
        estimate.min(slots)
    }

    /// Whether `uid` is one of the corps' scouts this turn and has ground to
    /// chart, in which case it walks there instead of spreading. The scouts
    /// are the spreaders of our faith with the fewest charges left (then the
    /// oldest), one for each met rival still under-charted, capped at one in
    /// every [`SCOUT_SHARE`] of the corps, plus any larger surplus the
    /// observed pressure leaves available.
    pub(super) fn religion_seat_scout_charts(
        &self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        religion: &str,
        offensive: bool,
    ) -> bool {
        if !offensive
            || !self.religion_seat_charts_the_rivals_active(g, pid)
            || g.players[pid].religion.as_deref() != Some(religion)
        {
            return false;
        }
        let under_charted = BasicAi::under_charted_majors(g, pid);
        if under_charted == 0 {
            return false;
        }
        let by_owner = g.units.by_owner_arc();
        let mut corps: Vec<(i32, u32)> = by_owner
            .get(pid)
            .map(|uids| {
                uids.iter()
                    .filter_map(|&id| {
                        let unit = &g.units[&id];
                        (matches!(unit.kind.as_str(), "missionary" | "apostle")
                            && unit.charges > 0
                            && unit.religion.as_deref() == Some(religion))
                        .then_some((unit.charges, unit.id))
                    })
                    .collect()
            })
            .unwrap_or_default();
        corps.sort();
        let seekers = self.charting_seekers(g, pid, religion, offensive);
        let surplus = Self::campaign_charges_known(g, pid, religion)
            .map_or(0, |demand| {
                // EXPERIMENT, arm 255: see `game/x_merge.rs`.
                let demand = if g.max_turns == 255 { demand * 3 } else { demand };
                self.surplus_scouts(&corps, &seekers, demand)
            });
        let scouts = under_charted
            .min(corps.len() / SCOUT_SHARE)
            .saturating_sub(seekers.len())
            .max(surplus);
        let picked = corps.iter().take(scouts).any(|(_, id)| *id == uid);
        if !picked {
            return false;
        }
        self.religion_seat_spreader_charts(g, pid, uid, religion, offensive)
    }

    /// Where [`AdvancedAi::religion_seat_spreader_charts`] sends `uid`, if
    /// anywhere.
    pub(super) fn religion_seat_charting_goal(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        religion: &str,
        offensive: bool,
    ) -> Option<Pos> {
        self.charting_course(g, pid, uid, religion, offensive)
            .map(|(goal, _)| goal)
    }

    /// Pass the raiders used for this goal straight to its first step.
    /// Only the position stays in charting_goals across moves.
    fn charting_course(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        religion: &str,
        offensive: bool,
    ) -> Option<(Pos, Vec<BarbarianCaptureThreat>)> {
        if !offensive
            || !self.religion_seat_charts_the_rivals_active(g, pid)
            || g.players[pid].religion.as_deref() != Some(religion)
        {
            return None;
        }
        let origin = g.units[&uid].pos;
        let threats = self.religious_raider_threats(g, pid);
        let open = |position: Pos| {
            position != origin
                && !g.players[pid].explored.contains(&position)
                && !Self::religious_tile_in_reach(g, pid, position, &threats)
        };
        let mut unlocated = false;
        let mut all_anchors: Vec<Pos> = Vec::new();
        {
            let seat = &g.players[pid];
            for rival in g.players.iter().filter(|rival| {
                rival.id != pid
                    && rival.alive
                    && rival.is_major()
                    && !g.same_team(pid, rival.id)
                    && g.has_met(pid, rival.id)
                    && !self.religion_campaign_releases_civ(g, rival.id, religion)
                    && BasicAi::rival_is_under_charted(g, pid, rival.id)
            }) {
                let before = all_anchors.len();
                g.cities.with_ids_for_owner(rival.id, |cids| {
                    all_anchors.extend(cids.iter().filter_map(|cid| {
                        let pos = g.cities[cid].pos;
                        seat.explored.contains(&pos).then_some(pos)
                    }));
                });
                all_anchors.extend(
                    seat.remembered_cities
                        .values()
                        .filter(|city| city.owner == rival.id && !g.cities.contains_key(&city.id))
                        .map(|city| city.pos),
                );
                unlocated |= all_anchors.len() == before;
            }
        }
        let unmet = g.players.iter().any(|rival| {
            rival.id != pid
                && rival.alive
                && rival.is_major()
                && !g.same_team(pid, rival.id)
                && !g.has_met(pid, rival.id)
        });
        if !unmet && all_anchors.is_empty() && !unlocated {
            self.charting_goals.borrow_mut().remove(&uid);
            return None;
        }
        // A goal already taken is kept while it is still worth the walk and
        // still serves an unconverted under-charted rival (so flipping a rival
        // releases spreaders immediately instead of walking into its backfield).
        let kept = self.charting_goals.borrow().get(&uid).copied();
        let sails = all_anchors.is_empty() && self.looks_past_the_shore(g, pid, uid);
        if let Some(goal) = kept.filter(|goal| {
            open(*goal)
                && (!sails || g.map.get(*goal).is_some_and(|tile| tile.assumed_navigable))
                && g.route_step(uid, *goal, self.charting_stop_range(g, uid, *goal))
                    .is_some()
                && (all_anchors.is_empty()
                    || (self.x_gap_search(g) && (unlocated || unmet))
                    || all_anchors
                        .iter()
                        .any(|anchor| g.wdist(*anchor, *goal) <= CHARTING_RADIUS))
        }) {
            return Some((goal, threats));
        }
        // A unit keeping its goal only needs the cities above. Wait to
        // search the ground around each city until the goal falls through.
        let near = charting_choices(g, origin, &all_anchors, open, |p| {
            g.route_step(uid, p, 0).is_some()
        });
        // EXPERIMENT, arm 256: half of the units that search look for the unseen one.
        let index = crate::ai::unit_turn::scouting_index(g, pid, uid);
        let next = (!near.is_empty()).then(|| near[index % near.len()]);
        let far = self.x_far_search(g, uid, next);
        let gap = ((unlocated || unmet) && (near.is_empty() || index % 2 == 0 || far))
            .then(|| {
                self.x_gap_goal(g, pid, uid, false, |p| {
                    open(p) && g.route_step(uid, p, self.charting_stop_range(g, uid, p)).is_some()
                })
            })
            .flatten();
        let goal = if gap.is_some() {
            gap
        } else if near.is_empty() {
            self.far_shore_goal(g, pid, uid, &threats)
                .or_else(|| {
                    unlocated
                        .then(|| Self::missionary_expedition_goal(g, pid, uid, &threats))
                        .flatten()
                })
                // No dry ground it knows of is left: it crosses the water.
                .or_else(|| self.religion_seat_sea_charting_goal(g, pid, uid, &threats))
        } else {
            Some(near[crate::ai::unit_turn::scouting_index(g, pid, uid) % near.len()])
        };
        let mut goals = self.charting_goals.borrow_mut();
        goals.retain(|other, _| g.units.contains_key(other));
        match goal {
            Some(goal) => {
                goals.insert(uid, goal);
            }
            None => {
                goals.remove(&uid);
            }
        }
        goal.map(|destination| (destination, threats))
    }
}

#[cfg(test)]
mod tests;
