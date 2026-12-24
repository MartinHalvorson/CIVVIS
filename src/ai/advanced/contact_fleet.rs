//! `contact-fleet`: while the seat still has someone to meet or locate across
//! the water, the sea scout it lays down keeps its queue, sails for foreign
//! landfall, and is the faster hull when one is in reach.
//!
//! **Why (live Immortal, 6 majors, Continents, 2026-10-31).** Run
//! civvis-20261031T003455Z (Ottoman, Diplomatic target, 229 turns) held no
//! ship in any state frame: three of its five rivals stood at 0 known cities
//! from t200 to the end (Japan 0/14, Norway 0/11, America 0/7, all running
//! space projects), Norway won on Science at t229 unlocated, and only three
//! of nine city-states were met by t150. `naval-recon` was live and asked for
//! a sea scout seven times (`reserve_idle_naval_recon`), and six of the seven
//! were gone the same turn: the strategic governor rescores every committed
//! queue (`advanced_production`), and a hull's ordinary worth is small (11,
//! 30, 34) or vetoed outright (-2000), so the next Industrial Zone, Catapult,
//! Bombard, Lighthouse or Machine Gun displaced it — t75 Quadrireme at 11
//! against an Industrial Zone at 78. Cartography (t67) was not the gate: it
//! grants every naval and embarked unit Ocean (`Game::traversal_class`). The
//! land scouts cannot do the job either: an embarked land unit plans only
//! toward fog the LAND prior marks (`mirror::grow_frontier`), so once the
//! home continent is charted the scout walks to a picket post.
//!
//! **What the gene does.** The *contact gap* is open while a living major is
//! unmet, a met major has no city we know (on the board on a tile we have
//! explored, or in `remembered_cities`), or a city-state is unmet
//! (`BasicAi::city_state_contacts_remain`). While it is open:
//! - **Hold.** A sea military unit at the head of one coastal queue keeps it
//!   against the governor's rescoring ([`AdvancedAi::naval_eye_holds`]): no
//!   charting ship of ours is afloat, the city is not threatened or attacked
//!   in the last four turns, it can launch into water that still hides
//!   something, and the build is legal. One city at a time — the one that
//!   finishes its hull soonest.
//! - **Routing.** Once our ships can cross Ocean
//!   (`BasicAi::naval_recon_can_cross_ocean`: Cartography, Mana, or Knarr
//!   with Shipbuilding), a ship's exploration goal takes the long look-ahead
//!   and the foreign-landfall ranking `island-exploration` gives a full home
//!   continent (`BasicAi::exploration_goal`), so it crosses the ocean toward
//!   land that is not ours instead of shaving the home coast. A Galley before
//!   Cartography cannot reach another continent and keeps the ordinary sweep.
//! - **Hull.** Among the hulls costing up to twice the cheapest, the one with
//!   the most moves, when this city finishes it within
//!   [`CONTACT_FLEET_FAST_HULL_MAX_STANDARD`] standard turns
//!   ([`BasicAi::contact_fleet_fast_hull`]) — a Caravel over a Quadrireme in
//!   a working city, the Quadrireme in a two-Production one.
//!
//! What a contact buys the Diplomatic seat: a met major can be named on the
//! World Congress ballot (#4251: the ballot never falls back to a target on
//! us when its leader is unmet), takes a delegation, an embassy and a trade
//! route, and — once one of its cities is located — gives a Spy a pad to
//! Disrupt Rocketry and the denial counters a city to aim at. A met
//! city-state takes Envoys toward suzerainty and its Favor. In 003455Z the
//! rivals entered the seat's view at t16 (Russia) and t29 (Phoenicia), then
//! not until t154 (Japan), t177 (America) and t195 (Norway, the Science
//! winner at t229) — and none of the last three was ever located.
//!
//! The gap closes, and every part stops, once every living major is met and
//! located and no city-state is unmet; the hold also stops as soon as one
//! ship of ours is charting, and when the city has no water left to chart.
//! It runs on every lane: the cost is one hull at a time, and a Domination
//! seat needs the unlocated capitals found as much as a Diplomatic seat needs
//! the city-states (`find-the-capital` is land-only and needs ground already
//! seen). Off, nothing changes.
//!
//! **`sea-scout-claims-the-queue`.** The hold above keeps a hull that is
//! already queued; nothing lays one down in a working empire, because
//! `reserve_idle_naval_recon` reads only empty queues and a busy seat's are
//! never empty. 30 live Deity games of 2026-11-05 knew Cartography at a median
//! t91 and had revealed a median 17.5% of the map at t100, 32.5% at t150, and
//! met 4 of 9 city-states by t100. Ten of them had no ship at Cartography and
//! took a mean 28 turns to start one (215700Z: Cartography t93, started t104 in
//! whichever city was idle, at 33.3 turns; afloat t118; Hong Kong met t127).
//! Each Scientific city-state pays +1 per Library, +2 per University and +3
//! per Research Lab at 1, 3 and 6 Envoys, which the same games show on every
//! Campus building; a late one cost a mean 544 Science a game and up to 3,029.
//! So once a hull can cross Ocean and the contact gap is open, the coastal city
//! that finishes it soonest puts it at the head of its queue, if nothing there
//! outranks it ([`AdvancedAi::claim_queue_for_the_sea_scout`]). Off, nothing
//! changes.
//!
//! **`sea-scout-claims-the-queue-2`** carries that claim and stops it fighting
//! the others for a head: it leaves their work alone and stands off from a city
//! that took the hull back. See `advanced/space_people_call_the_projects.rs`.

use super::*;

/// The longest the faster hull may take in the launching city, in standard
/// turns. A Caravel's fourth move saves a few turns of a long voyage; it is
/// not worth twice the build in a city that makes 2 Production.
pub(crate) const CONTACT_FLEET_FAST_HULL_MAX_STANDARD: u32 = 12;

/// The longest `sea-scout-claims-the-queue` lets the claiming city take, in
/// standard turns. The soonest city is chosen, so this only stops a seat whose
/// every coast makes a couple of Production from giving up a district for it.
const SEA_SCOUT_CLAIM_MAX_STANDARD: u32 = 24;

/// This claim's name in [`AdvancedAi::note_queue_claim`].
const SEA_SCOUT_CLAIM: &str = "sea-scout";

impl BasicAi {
    /// Whether `pid` knows a city of `rival`: one on the board on a tile it
    /// has explored, or one in its city memory. The live board carries only
    /// known cities and the native board every city, so the explored test is
    /// what makes the two agree.
    pub(crate) fn contact_fleet_city_known(g: &Game, pid: usize, rival: usize) -> bool {
        let Some(seat) = g.players.get(pid) else {
            return false;
        };
        g.cities
            .values()
            .any(|city| city.owner == rival && seat.explored.contains(&city.pos))
            || seat
                .remembered_cities
                .values()
                .any(|city| city.owner == rival)
    }

    /// Living majors `pid` has not met, and met majors it has not located.
    pub(crate) fn contact_fleet_missing_majors(g: &Game, pid: usize) -> (usize, usize) {
        g.players
            .iter()
            .filter(|rival| {
                rival.id != pid
                    && rival.alive
                    && !rival.is_minor
                    && !rival.is_barbarian
                    && !rival.is_free_city
                    && !g.same_team(pid, rival.id)
            })
            .fold((0, 0), |(unmet, unlocated), rival| {
                if !g.has_met(pid, rival.id) {
                    (unmet + 1, unlocated)
                } else if !Self::contact_fleet_city_known(g, pid, rival.id) {
                    (unmet, unlocated + 1)
                } else {
                    (unmet, unlocated)
                }
            })
    }

    /// The contact gap: a living major unmet or unlocated, or a city-state
    /// unmet. See the module.
    pub(crate) fn contact_fleet_gap(g: &Game, pid: usize) -> bool {
        Self::city_state_contacts_remain(g, pid) || {
            let (unmet, unlocated) = Self::contact_fleet_missing_majors(g, pid);
            unmet + unlocated > 0
        }
    }

    /// The faster hull `cid` would lay down for the open contact gap: among
    /// the producible sea military units costing at most twice the cheapest,
    /// the most moves, then the cheaper, then the name — if this city
    /// finishes it within [`CONTACT_FLEET_FAST_HULL_MAX_STANDARD`] standard
    /// turns. `None` leaves `best_naval_recon` to its cheapest hull.
    pub(crate) fn contact_fleet_fast_hull(&self, g: &Game, pid: usize, cid: u32) -> Option<String> {
        if !self.contact_fleet || !self.contact_gap_open(g, pid) {
            return None;
        }
        let hulls: Vec<(f64, f64, String)> = g
            .rules
            .units
            .iter()
            .filter(|(name, spec)| {
                spec.class == "military"
                    && spec.domain.as_deref() == Some("sea")
                    && g.can_produce(pid, cid, &Item::Unit { unit: **name })
            })
            .map(|(name, spec)| (spec.cost, spec.moves, name.to_string()))
            .collect();
        let cheapest = hulls.iter().map(|(cost, _, _)| *cost).reduce(f64::min)?;
        let (_, _, unit) = hulls
            .into_iter()
            .filter(|(cost, _, _)| *cost <= 2.0 * cheapest + f64::EPSILON)
            .min_by(|a, b| {
                b.1.total_cmp(&a.1)
                    .then_with(|| a.0.total_cmp(&b.0))
                    .then_with(|| a.2.cmp(&b.2))
            })?;
        let item = Item::Unit {
            unit: Name::new(&unit),
        };
        let turns = g.host_production_turns(cid, &item).unwrap_or_else(|| {
            g.item_remaining_cost_for_city(pid, cid, &item) / g.city_yields(cid).production.max(0.5)
        });
        (turns <= g.standard_duration(CONTACT_FLEET_FAST_HULL_MAX_STANDARD) as f64).then_some(unit)
    }
}

impl AdvancedAi {
    /// Whether an unfinished, unlocated space race still needs an ocean eye.
    /// The host's paid queue is handled by the native bridge. This does not
    /// ask production for another ship or raise the existing fleet target.
    pub fn native_unlocated_launch_needs_contact_hull(&self, g: &Game, pid: usize) -> bool {
        if pid != crate::game::MIRRORED_SEAT
            || g.host_observed.is_empty()
            || g.is_arena()
            || g.difficulty != "deity"
            || g.game_speed != crate::setup::GameSpeed::Online
            || g.map_script != crate::setup::MapScript::Continents
            || crate::mirror::modeled_major_player_count(g) != 6
            || !g.victory_conditions.science
            || !self.denial_charts_the_racer
            || !self.base.contact_fleet
            || !self.base.naval_recon_on()
            || !BasicAi::naval_recon_can_cross_ocean(g, pid)
            || !g
                .spies
                .values()
                .any(|spy| spy.owner == pid && spy.captured_by.is_none())
        {
            return false;
        }
        let rival = |other: &crate::game::Player| {
            other.id != pid
                && other.alive
                && !other.is_minor
                && !other.is_barbarian
                && !other.is_free_city
                && !g.same_team(pid, other.id)
        };
        let rivals: Vec<_> = g.players.iter().filter(|other| rival(other)).collect();
        if rivals.iter().any(|other| g.is_at_war(pid, other.id)) {
            return false;
        }
        let own = Self::science_denial_stages(g, pid);
        let frontier = rivals
            .iter()
            .filter(|other| g.has_met(pid, other.id))
            .map(|other| Self::science_denial_stages(g, other.id))
            .max()
            .unwrap_or(0);
        if frontier <= own
            || !rivals.iter().any(|other| {
                g.has_met(pid, other.id)
                    && Self::science_denial_stages(g, other.id) == frontier
                    && !other.science_projects.contains("exoplanet_expedition")
                    && !BasicAi::contact_fleet_city_known(g, pid, other.id)
            })
        {
            return false;
        }
        // Version two asks for two ships in peace. Its second paid hull must
        // be able to finish even though the first one is already charting.
        let wanted = if self.base.naval_recon_2 { 2 } else { 1 };
        let mut charts = crate::ai::naval::WaterwayCharts::new(g, pid);
        let mut sailing = 0usize;
        if let Some(ids) = g.units.by_owner_arc().get(pid) {
            for id in ids {
                let Some(unit) = g.units.get(id) else {
                    continue;
                };
                if unit.linked_to.is_none()
                    && BasicAi::naval_recon_ship_can_chart_charted(g, unit.id, &mut charts)
                {
                    sailing += 1;
                    if sailing >= wanted {
                        return false;
                    }
                }
            }
        }
        true
    }

    /// Apply the ordinary launch, legality and city-safety checks to a host
    /// queue the bridge has confirmed is already paid.
    pub fn native_contact_hull_has_safe_launch(&self, g: &Game, pid: usize, cid: u32) -> bool {
        let Some(plan) = self.current_plan() else {
            return false;
        };
        g.cities
            .get(&cid)
            .and_then(|city| city.queue.first())
            .is_some_and(|item| self.contact_fleet_hull_may_hold(g, pid, cid, plan, item))
    }

    /// Infrastructure can wait for this one hull. Defense, military units,
    /// wonders and projects keep their normal right to replace the head.
    pub fn routine_contact_hull_displacement(g: &Game, item: &Item) -> bool {
        match item {
            Item::Building { building } => g.rules.buildings.get(building).is_some_and(|spec| {
                !spec.wonder
                    && spec.outer_defense == 0
                    && !spec.district.is_some_and(|district| {
                        matches!(
                            g.district_family(district).as_str(),
                            "encampment" | "aerodrome" | "spaceport"
                        )
                    })
            }),
            Item::District { district, .. } => matches!(
                g.district_family(*district).as_str(),
                "campus"
                    | "theater_square"
                    | "holy_site"
                    | "commercial_hub"
                    | "harbor"
                    | "aqueduct"
                    | "neighborhood"
                    | "industrial_zone"
                    | "entertainment_complex"
                    | "water_park"
            ),
            _ => false,
        }
    }

    /// Whether `item` is a sea military unit `cid` may keep at the head of its
    /// queue for the contact gap: legal, unthreatened, launching into water
    /// that still hides something, with no charting ship of ours afloat.
    fn contact_fleet_hull_may_hold_charted(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
        item: &Item,
        charts: &mut crate::ai::naval::WaterwayCharts,
    ) -> bool {
        let Item::Unit { unit } = item else {
            return false;
        };
        let Some(spec) = g.rules.units.get(unit.as_str()) else {
            return false;
        };
        let Some(city) = g.cities.get(&cid) else {
            return false;
        };
        spec.class == "military"
            && spec.domain.as_deref() == Some("sea")
            && city.owner == pid
            && plan.threatened_city != Some(cid)
            && !(city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4)
            && Self::production_commitment_is_legal(g, pid, cid, item)
            && BasicAi::city_has_naval_recon_launch_charted(g, cid, charts)
    }

    fn contact_fleet_hull_may_hold(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
        item: &Item,
    ) -> bool {
        let Item::Unit { unit } = item else {
            return false;
        };
        let Some(spec) = g.rules.units.get(unit.as_str()) else {
            return false;
        };
        let Some(city) = g.cities.get(&cid) else {
            return false;
        };
        spec.class == "military"
            && spec.domain.as_deref() == Some("sea")
            && city.owner == pid
            && plan.threatened_city != Some(cid)
            && !(city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4)
            && Self::production_commitment_is_legal(g, pid, cid, item)
            && BasicAi::city_has_naval_recon_launch(g, pid, cid)
    }

    /// `sea-scout-claims-the-queue`: whether `cid` may give its queue head to
    /// the sea scout: safe, and holding nothing a steal Spy would not displace
    /// either (no Wonder, Project, walls, Settler, Spy or soldier). Version 2
    /// also leaves other claims' work alone and stands off a city that took
    /// the hull back.
    fn sea_scout_may_claim(&self, g: &Game, plan: &StrategicPlan, cid: u32) -> bool {
        let city = &g.cities[&cid];
        let attacked = city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4;
        let careful = self.sea_scout_claims_the_queue_2;
        plan.threatened_city != Some(cid)
            && !attacked
            && city.queue.first().is_none_or(|head| {
                if careful {
                    Self::queue_claim_may_displace(g, head)
                } else {
                    Self::spy_displaces(g, head)
                }
            })
            && (!careful || self.queue_claim_open(g, SEA_SCOUT_CLAIM, cid))
    }

    /// EXPERIMENT ONLY: every second turn, what stands between the seat and a
    /// ship that looks for the rivals it has not found.
    fn seat_contact_log(&self, g: &Game, pid: usize, plan: &StrategicPlan) {
        if !g.is_handicap_exempt(pid) || g.turn % 2 != 0 || std::env::var("CIVVIS_SEA_LOG").is_err()
        {
            return;
        }
        let (unmet, unlocated) = BasicAi::contact_fleet_missing_majors(g, pid);
        let cities = g.player_city_ids(pid);
        let coastal = cities
            .iter()
            .filter(|cid| BasicAi::city_is_coastal(g, **cid))
            .count();
        let hulls = cities
            .iter()
            .filter(|cid| self.base.best_naval_recon(g, pid, **cid).is_some())
            .count();
        let claim = cities
            .iter()
            .filter(|cid| self.sea_scout_may_claim(g, plan, **cid))
            .count();
        let queued = cities
            .iter()
            .filter(|cid| {
                g.cities[cid].queue.first().is_some_and(|item| {
                    matches!(item, Item::Unit { unit }
                        if g.rules.units[*unit].domain.as_deref() == Some("sea"))
                })
            })
            .count();
        let ships_at: Vec<Pos> = g
            .player_unit_ids(pid)
            .into_iter()
            .map(|uid| &g.units[&uid])
            .filter(|unit| {
                g.rules.units[unit.kind].domain.as_deref() == Some("sea")
                    && g.rules.units[unit.kind].class == "military"
            })
            .map(|unit| unit.pos)
            .collect();
        let ships: Vec<String> = g
            .player_unit_ids(pid)
            .into_iter()
            .map(|uid| &g.units[&uid])
            .filter(|unit| {
                g.rules.units[unit.kind].domain.as_deref() == Some("sea")
                    && g.rules.units[unit.kind].class == "military"
            })
            .map(|unit| {
                let goal = self.base.exploration_goal_for_log(g, pid, unit.id);
                format!(
                    "{}:{}@{},{}:{}:{}:{}",
                    unit.id,
                    unit.kind,
                    unit.pos.0,
                    unit.pos.1,
                    unit.hp,
                    u8::from(unit.linked_to.is_some()),
                    goal.map_or("none".into(), |goal| format!("{}", g.wdist(unit.pos, goal)))
                )
            })
            .collect();
        let hidden = crate::game::HIDDEN_RIVAL_CITIES.lock().unwrap().clone();
        let explored = &g.players[pid].explored;
        let rivals: Vec<String> = g
            .players
            .iter()
            .filter(|rival| {
                rival.id != pid
                    && rival.alive
                    && !rival.is_minor
                    && !rival.is_barbarian
                    && !rival.is_free_city
            })
            .map(|rival| {
                let border = g
                    .map
                    .tiles
                    .values()
                    .filter(|tile| {
                        explored.contains(&tile.pos)
                            && tile
                                .owner_city
                                .and_then(|cid| g.cities.get(&cid))
                                .is_some_and(|city| city.owner == rival.id)
                    })
                    .count();
                let near = ships_at
                    .iter()
                    .flat_map(|ship| {
                        hidden
                            .iter()
                            .filter(|(owner, _)| *owner == rival.id)
                            .map(move |(_, city)| g.wdist(*ship, *city))
                    })
                    .min()
                    .unwrap_or(-1);
                format!(
                    "{}:{}:{}:{}:{border}:{near}",
                    rival.id,
                    u8::from(g.has_met(pid, rival.id)),
                    BasicAi::rival_cities_known(g, pid, rival.id),
                    hidden
                        .iter()
                        .filter(|(owner, _)| *owner == rival.id)
                        .count()
                )
            })
            .collect();
        eprintln!(
            "RIVALS t{} charted {} [{}]",
            g.turn,
            explored.len(),
            rivals.join(" ")
        );
        eprintln!(
            "SEAT t{} unmet {unmet} unlocated {unlocated} under {} cities {} coastal {coastal} hulls {hulls} claim {claim} queued {queued} cross {} early {} gap {} missing {} yields {} war {} ships [{}]",
            g.turn,
            BasicAi::under_charted_majors(g, pid),
            cities.len(),
            u8::from(BasicAi::naval_recon_can_cross_ocean(g, pid)),
            u8::from(self.religion_seat_hull_before_cartography(g, pid)),
            u8::from(self.base.contact_gap_open(g, pid)),
            u8::from(self.base.naval_recon_is_the_missing_arm(g, pid)),
            u8::from(self.base.naval_recon_yields_to_land_recon(g, pid)),
            u8::from(self.live_war_economy_requires_recovery(g, pid, &self.counts(g, pid))),
            ships.join(" ")
        );
    }

    /// `sea-scout-claims-the-queue`: lay down the sea scout the contact gap is
    /// waiting on, in the city that finishes it soonest, instead of waiting for
    /// a queue to fall idle. Fires only once a hull can cross Ocean (a
    /// technology sooner for a charting Religion founder), with the
    /// gap open and no ship afloat or queued (`naval_recon_is_the_missing_arm`
    /// counts both), so one claim stands until that ship is lost. `naval_eye_holds`
    /// keeps it from there, which is why `contact-fleet` is required. See the
    /// module.
    pub(super) fn claim_queue_for_the_sea_scout(
        &mut self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) {
        self.seat_contact_log(g, pid, plan);
        if !(self.sea_scout_claims_the_queue || self.sea_scout_claims_the_queue_2)
            || !self.base.contact_fleet
            // `religion-seat-charts-the-rivals`: a Religion founder lays the
            // hull down one technology early, so it is afloat at Cartography.
            || !(BasicAi::naval_recon_can_cross_ocean(g, pid)
                || self.religion_seat_hull_before_cartography(g, pid))
            || !self.base.contact_gap_open(g, pid)
            || !self.base.naval_recon_is_the_missing_arm(g, pid)
            || self.base.naval_recon_yields_to_land_recon(g, pid)
            || self.live_war_economy_requires_recovery(g, pid, &self.counts(g, pid))
        {
            return;
        }
        let claim = g
            .player_city_ids(pid)
            .into_iter()
            .filter(|cid| self.sea_scout_may_claim(g, plan, *cid))
            .filter_map(|cid| {
                let unit = self.base.best_naval_recon(g, pid, cid)?;
                let item = Item::Unit {
                    unit: Name::new(&unit),
                };
                let turns = g.host_production_turns(cid, &item).unwrap_or_else(|| {
                    g.item_remaining_cost_for_city(pid, cid, &item)
                        / g.city_yields(cid).production.max(0.5)
                });
                Some((turns, cid, item))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        let Some((turns, city, item)) = claim else {
            return;
        };
        if turns > g.standard_duration(SEA_SCOUT_CLAIM_MAX_STANDARD) as f64 {
            return;
        }
        let displaced = g.cities[&city]
            .queue
            .first()
            .map(Self::plain_item)
            .unwrap_or_else(|| "nothing".to_string());
        if g.apply(
            pid,
            &Action::Produce {
                city,
                item: item.clone(),
            },
        )
        .is_ok()
        {
            self.note_queue_claim(g, SEA_SCOUT_CLAIM, city);
            *g.players[pid]
                .counters
                .entry("sea_scout_claims".to_string())
                .or_insert(0) += 1;
            let (unmet, unlocated) = BasicAi::contact_fleet_missing_majors(g, pid);
            think!(self.journal(), Economy, Decision,
                   "{} starts {} for the contact fleet", g.cities[&city].name,
                   Self::plain_item(&item);
                   "sea-scout-claims-the-queue: it goes ahead of {displaced} ({turns:.1} turns): \
                    our hulls can cross Ocean, no ship of ours is charting, and {unmet} major(s) \
                    are unmet, {unlocated} unlocated, or a city-state is still out there");
        }
    }

    /// `contact-fleet`'s hold: the sea scout at the head of `cid` finishes
    /// while the contact gap is open and no ship of ours is charting. Of the
    /// coastal cities that qualify, only the one that finishes its hull
    /// soonest holds. Always false with the gene off. See the module.
    pub(super) fn naval_eye_holds(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
        item: &Item,
    ) -> bool {
        if !self.naval_eye_commitment(g, pid, cid, plan, item) {
            return false;
        }
        if self.journal().wants(crate::reasoning::Level::Detail) {
            let (unmet, unlocated) = BasicAi::contact_fleet_missing_majors(g, pid);
            let city_states = g
                .players
                .iter()
                .filter(|other| {
                    other.alive
                        && other.is_minor
                        && !other.is_barbarian
                        && !other.is_free_city
                        && !g.has_met(pid, other.id)
                })
                .count();
            let turns = g.item_remaining_cost_for_city(pid, cid, item)
                / g.city_yields(cid).production.max(1.0);
            think!(self.journal(), Economy, Detail,
                   "{} keeps its {} for the contact fleet", g.cities[&cid].name,
                   Self::plain_item(item);
                   "contact-fleet: {unmet} major(s) unmet, {unlocated} met but unlocated, \
                    {city_states} city-state(s) unmet, and no ship of ours is charting; \
                    {turns:.1} turns to launch");
        }
        true
    }

    /// [`Self::naval_eye_holds`] without its journal line, for the callers
    /// that ask every frame whether a hull at the head is the committed one.
    pub(super) fn naval_eye_commitment(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
        item: &Item,
    ) -> bool {
        if !self.base.contact_fleet || !self.base.naval_recon_on() {
            return false;
        }
        let Item::Unit { unit } = item else {
            return false;
        };
        if !g
            .rules
            .units
            .get(unit.as_str())
            .is_some_and(|spec| spec.class == "military" && spec.domain.as_deref() == Some("sea"))
        {
            return false;
        }
        let mut charts = crate::ai::naval::WaterwayCharts::new(g, pid);
        if !self.contact_fleet_hull_may_hold_charted(g, pid, cid, plan, item, &mut charts)
            || !self.base.contact_gap_open(g, pid)
        {
            return false;
        }
        let charting = g.units.by_owner_arc().get(pid).is_some_and(|ids| {
            ids.iter().any(|id| {
                g.units.get(id).is_some_and(|unit| {
                    unit.linked_to.is_none()
                        && g.rules.units[unit.kind].class == "military"
                        && g.rules.units[unit.kind].domain.as_deref() == Some("sea")
                        && BasicAi::naval_recon_ship_can_chart_charted(g, unit.id, &mut charts)
                })
            })
        });
        if charting {
            return false;
        }
        let turns = |city: u32, head: &Item| {
            g.item_remaining_cost_for_city(pid, city, head)
                / g.city_yields(city).production.max(1.0)
        };
        g.cities
            .values()
            .filter(|city| city.owner == pid)
            .filter_map(|city| {
                let head = city.queue.first()?;
                self.contact_fleet_hull_may_hold_charted(g, pid, city.id, plan, head, &mut charts)
                    .then(|| (turns(city.id, head), city.id))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)))
            .map(|(_, city)| city)
            == Some(cid)
    }
}

#[cfg(test)]
mod tests;
