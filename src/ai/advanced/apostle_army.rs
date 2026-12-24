//! The religious corps as a standing army. Two opt-in genes.
//!
//! **Why (live Russia Deity games of 2026-11-09/10).** In four games rival
//! Apostles attacked our religious units 231 times and killed 74 of them. 68
//! of the 74 were at 60 hit points or less when the killing blow landed, and
//! only 4 died from full health: a unit hit once kept spreading beside the
//! Apostle that hit it and died to the next blow. Every death hands the
//! winner's faith 250 pressure in each city within ten tiles and takes 250
//! from ours. Over the same games our Apostles started 56 fights against 231
//! received, because an Apostle walks to a city, spends its three charges and
//! is gone; it fights only when a rival happens to stand beside it.
//!
//! `corps-comes-home-alive`:
//!
//! - a religious unit at [`RETREAT_FLOOR`] or less walks to the nearest Holy
//!   Site of ours and stands in its ring until it is back to [`HEALED`];
//! - a unit already in such a ring below [`HEALED`] finishes healing first
//!   (an Inquisitor only at [`RETREAT_FLOOR`] or less, since it works there);
//! - a fight is started only when ours survives the blow back at the top of
//!   the roll, and a unit at [`RETREAT_FLOOR`] or less takes only a kill;
//! - a tile is unsafe when every rival that can strike it this turn would
//!   together kill the unit (see `apostle_evasion::every_blow_kills`).
//!
//! `last-charge-joins-the-army`, on a Religion seat with its own faith:
//!
//! - an Apostle keeps its last charge. Its strength does not depend on its
//!   charges, so it hunts rival religious units it can beat, and with none in
//!   sight it escorts our spreaders abroad;
//! - an Apostle with charges to spend fights a rival religious unit that
//!   stands beside it before it spreads: a Debater anywhere, any other within
//!   [`HOME_GROUND`] tiles of a city of ours. It walks after none
//!   ([`SPREADER_HUNT_RADIUS`]);
//! - a Missionary keeps its last charge and walks the fog, which is how the
//!   seat finds the rival cities it has never seen;
//! - neither counts against the corps caps, so the next spreader is still
//!   bought.
//!
//! **Until 2026-12-23 an Apostle with charges also walked after prey within
//! [`HUNT_RADIUS`].** In four live Deity games that was about 800 unit-turns
//! after turn 80, against 435 spreads ordered on the same boards. In the
//! simulator a hunt whose step was refused also ended the turn, often beside
//! the city the Apostle had come to convert. Over 864 paired six-player Deity
//! maps (Russia, Religion), stopping the walks converted 18% more rival cities
//! by turn 125 (z 6.0 and 6.4 on two sets of maps) with wins level (414 to
//! 418).
//!
//! **A kill in reach is still worth the walk** on a seat with
//! `religion-seat-presses-the-campaign`
//! ([`AdvancedAi::apostle_takes_the_kill_in_reach`]). A kill moves
//! [`KILL_SWING`] pressure in every city within [`KILL_RADIUS`] tiles and
//! spends no charge. A spread moves about 400 in one city: in 11 live Deity
//! games of 2026-12-23, 204 to us and 194 from the others. So an Apostle
//! walks to a fight it wins when this turn's moves reach it and the blow is
//! worth [`KILL_WORTH_THE_WALK`] over the cities still to convert. Over 800
//! paired six-player Deity maps (Russia, Religion) this converted 0.86 rival
//! civilizations by turn 125 against 0.74 (z 5.0), with 99 wins to 86.
//!
//! A rival unit inside its own City Center is no prey: neither the host nor
//! the engine lets an Apostle attack it there. The hunt used to pick it all
//! the same, and the refused attack ended the turn. In 24 simulated Deity
//! games Apostles with charges to spend stood that way for 13% of their turns
//! after turn 80, up to 38 in a row, beside a city they had come to convert.
//!
//! The first [`ARMY_CEILING`] Apostles and [`SCOUT_CEILING`] Missionaries are
//! kept; later ones spend the charge as before. A city of ours that needs
//! religious support within [`LOCAL_EMERGENCY`] tiles releases the charge.

use super::*;

/// At or below this a single even Apostle's blow can kill at the top of the
/// roll (mean about 45, roll up to 1.25, host edge on top).
pub(super) const RETREAT_FLOOR: i32 = 60;

/// A healing unit goes back to work from here.
const HEALED: i32 = 90;

/// The top of the damage roll, as a factor on the mean blow.
pub(super) const ROLL_MARGIN: f64 = 1.25;

/// How far a hunter looks for prey: two turns of Apostle movement and the
/// ten tiles a kill's pressure carries.
const HUNT_RADIUS: i32 = 10;

/// This turn's reach for an Apostle on open ground.
const HUNT_REACH: i32 = 4;

/// How far an Apostle that still has charges to spread looks for prey: it
/// takes a fight beside it and walks after nothing.
const SPREADER_HUNT_RADIUS: i32 = 1;

/// How far a kill's pressure carries: Civ VI's
/// `RELIGION_SPREAD_RANGE_COMBAT_VICTORY`.
const KILL_RADIUS: i32 = 6;

/// How near a city of ours a rival religious unit is on home ground, where
/// every Apostle hunts it: each kill there pays 250 pressure into that city.
const HOME_GROUND: i32 = KILL_RADIUS;

/// What a kill moves in each city within [`KILL_RADIUS`]: 250 to our faith and
/// 250 from the loser's.
const KILL_SWING: f64 = 500.0;

/// The least a blow must be worth, in pressure over the cities still to
/// convert, for an Apostle to walk to it. A blow that takes 60% of the
/// defender's hit points near one such city is worth this much.
const KILL_WORTH_THE_WALK: f64 = 300.0;

/// How many last-charge Apostles stand in the army at once.
const ARMY_CEILING: usize = 8;

/// How many last-charge Missionaries scout at once.
const SCOUT_CEILING: usize = 3;

/// A city of ours needing support this close takes the last charge.
const LOCAL_EMERGENCY: i32 = 6;

/// `wounded-spreader-spends-far-from-home`: beyond this many tiles from a
/// healing ring, two turns of a spreader's four moves, the trip home and back
/// costs more turns than a wounded charge loses.
const FAR_FROM_HOME: i32 = 8;

/// `wounded-spreader-spends-far-from-home`: a target this near is one turn
/// of a spreader's movement on open ground.
const SPEND_REACH: i32 = 4;

/// How far from a religious unit a soldier at war with us is read. A unit
/// takes one step at a time, and no land soldier's turn carries it farther.
const CONDEMNER_RADIUS: i32 = 8;

/// Turns between searches for fog once a search has found none.
const SCOUT_SEARCH_REST: u32 = 5;

/// `MissionaryExplore::turns` marker: the last search found no fog.
const SCOUT_FOUND_NOTHING: u32 = u32::MAX;

impl AdvancedAi {
    /// The nearest Holy Site district tile of ours whose ring heals `uid`.
    fn nearest_healing_site(g: &Game, pid: usize, uid: u32) -> Option<Pos> {
        let from = g.units.get(&uid)?.pos;
        g.player_city_ids(pid)
            .into_iter()
            .flat_map(|cid| g.cities[&cid].owned_tiles.iter().copied())
            .filter(|pos| {
                g.map
                    .get(*pos)
                    .and_then(|tile| tile.district)
                    .is_some_and(|district| g.district_family(district) == "holy_site")
            })
            .filter(|pos| g.unit_heal_rate_at(uid, *pos) > 0)
            .min_by_key(|pos| (g.wdist(from, *pos), *pos))
    }

    /// Whether `uid` stands where the host heals a religious unit: on or
    /// beside a Holy Site of ours. The engine's rate alone is not that
    /// place. It is also positive beside an Apostle of ours with the
    /// Chaplain promotion, and the host gives nothing there. Live 122425Z: a
    /// Chaplain at 78 hit points and an Apostle at 72 beside it stood abroad
    /// from turn 144 to the end at 182 without gaining a point; 123943Z:
    /// five Apostles holding 17 charges stood around a Chaplain from turn
    /// 136 to 173. In three games 134 to 225 wounded unit-turns were spent
    /// standing still abroad with no health gained, against 4 to 17 that
    /// healed in a ring.
    pub(super) fn heals_in_a_ring_of_ours(g: &Game, pid: usize, uid: u32) -> bool {
        let Some(unit) = g.units.get(&uid) else {
            return false;
        };
        g.unit_heal_rate(uid) > 0
            && g.wdisk(unit.pos, 1).into_iter().any(|pos| {
                g.map.get(pos).is_some_and(|tile| {
                    tile.district
                        .is_some_and(|district| g.district_family(district) == "holy_site")
                        && tile
                            .owner_city
                            .and_then(|cid| g.cities.get(&cid))
                            .is_some_and(|city| city.owner == pid)
                })
            })
    }

    /// Whether a city of ours on or beside `uid`'s tile needs its faith back
    /// and `uid` has a charge to give it.
    fn defends_a_city_from_here(g: &Game, pid: usize, uid: u32, religion: &str) -> bool {
        let unit = &g.units[&uid];
        unit.charges > 0
            && g.rules.units[unit.kind].religious_spread > 0.0
            && std::iter::once(unit.pos)
                .chain(g.nbrs(unit.pos))
                .filter_map(|position| g.city_at(position))
                .any(|cid| Self::city_needs_religious_support(g, pid, &g.cities[&cid], religion))
    }

    /// `corps-comes-home-alive`: a wounded religious unit leaves the field.
    /// `Some(false)` holds it in a healing ring, `Some(moved)` walks it to
    /// one, and `None` leaves the turn to the caller: the gene is off, the
    /// unit is healthy, a Guru can heal itself, a city of ours beside it
    /// needs the charge, or we own no Holy Site that heals.
    pub(super) fn wounded_preacher_goes_home(
        &self,
        g: &mut Game,
        pid: usize,
        uid: u32,
    ) -> Option<bool> {
        if !self.corps_comes_home_alive {
            return None;
        }
        let unit = g.units.get(&uid)?;
        if unit.owner != pid || g.rules.units[unit.kind].class != "religious" || unit.hp >= HEALED {
            return None;
        }
        if unit.kind == "guru" && unit.charges > 0 {
            return None;
        }
        let healing_here = Self::heals_in_a_ring_of_ours(g, pid, uid);
        // An Inquisitor works at home, where the ring is: holding it there
        // above the floor would keep it from the heresy it was bought for.
        let stays_to_finish = healing_here && unit.kind != "inquisitor";
        if unit.hp > RETREAT_FLOOR && !stays_to_finish {
            return None;
        }
        let religion = unit
            .religion
            .clone()
            .or_else(|| g.players[pid].religion.clone())?;
        if Self::defends_a_city_from_here(g, pid, uid, &religion) {
            return None;
        }
        let (kind, hp) = (unit.kind, unit.hp);
        if healing_here {
            think!(self.journal(), Faith, Detail,
                "{} {} heals at a Holy Site", kind.as_str(), uid;
                "corps-comes-home-alive: {} hit points, and a rival Apostle kills what it finds at {} or less", hp, RETREAT_FLOOR);
            return Some(false);
        }
        let site = Self::nearest_healing_site(g, pid, uid)?;
        // `wounded-spreader-spends-far-from-home`: see
        // `wounded_spreader_spends_where_it_is`.
        if self.wounded_spreader_spends_where_it_is(g, pid, uid, site, &religion) {
            return Some(true);
        }
        think!(self.journal(), Faith, Decision,
            "{} {} walks home to heal", kind.as_str(), uid;
            "corps-comes-home-alive: {} hit points; 68 of 74 units rival Apostles killed were at {} or less, and each death hands the rival faith 250 pressure around it", hp, RETREAT_FLOOR;
            site);
        let stepped = self.religious_step_toward_range(g, pid, uid, site, 1);
        Some(stepped || self.preacher_runs_for_home(g, pid, uid))
    }

    /// `wounded-spreader-spends-far-from-home`: a wounded Missionary or
    /// Apostle whose nearest healing ring is more than [`FAR_FROM_HOME`] tiles
    /// away spends its charge at the nearest city it would convert within
    /// [`SPEND_REACH`] tiles: on the spot when the city is on or beside it,
    /// else one safe step toward it. `false` leaves the walk home to the
    /// caller: the gene is off, the unit keeps its last charge for the army,
    /// the ring is near, no target is in reach, or no safe step closes on it.
    ///
    /// Live Deity Lv 8 benchmark, 2026-11-26/27, eight reviewed games: a
    /// spreader at 60 hit points or less was a median 12 to 23 tiles from
    /// its ring, so a heal cost ten to fifteen turns out and back, and 100 of
    /// those trips lost the unit (most within a turn) against 157 that
    /// arrived. In the same games 70 to 90 wounded spreader-turns a game
    /// were spent more than 8 tiles from home with a city of another faith
    /// within 4 tiles. A charge spent at 40 hit points buys 40% of a charge
    /// now; the last one spent takes the unit off the board, so no rival's
    /// kill can hand its faith the 250 pressure a death gives.
    pub(super) fn wounded_spreader_spends_where_it_is(
        &self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        site: Pos,
        religion: &str,
    ) -> bool {
        if !self.wounded_spreader_spends_far_from_home {
            return false;
        }
        let Some(unit) = g.units.get(&uid) else {
            return false;
        };
        if !matches!(unit.kind.as_str(), "missionary" | "apostle")
            || unit.charges <= 0
            || g.rules.units[unit.kind].religious_spread <= 0.0
            || g.players[pid].religion.as_deref() != Some(religion)
            || self.keeps_its_last_charge(g, pid, uid)
        {
            return false;
        }
        let (here, kind, hp) = (unit.pos, unit.kind, unit.hp);
        let home = g.wdist(here, site);
        if home <= FAR_FROM_HOME {
            return false;
        }
        // The same cities the spreader's own target list would take with an
        // offensive posture: ours that need the faith back, and rivals' at
        // peace that do not already hold it.
        let Some((target, name)) = g
            .cities
            .values()
            .filter(|city| g.wdist(here, city.pos) <= SPEND_REACH)
            .filter(|city| {
                Self::city_needs_religious_support(g, pid, city, religion)
                    || (city.owner != pid
                        && self.religion_target_war_allowed(g, pid, city.owner, religion)
                        && g.city_religion(city) != Some(religion)
                        && self.religion_campaign_needs_city(g, pid, city, religion))
            })
            .min_by_key(|city| (g.wdist(here, city.pos), city.id))
            .map(|city| (city.pos, city.name.clone()))
        else {
            return false;
        };
        if g.wdist(here, target) <= 1 {
            think!(self.journal(), Faith, Decision,
                "{} {} spends its charge on {} instead of walking home", kind.as_str(), uid, name;
                "wounded-spreader-spends-far-from-home: {} hit points and {} tiles from a healing ring, so the trip out and back costs more than the charge loses here", hp, home;
                target);
            return g.apply(pid, &Action::Spread { unit: uid }).is_ok();
        }
        if !self.religious_step_toward_range(g, pid, uid, target, 1) {
            return false;
        }
        think!(self.journal(), Faith, Decision,
            "{} {} walks to {} to spend its charge instead of walking home", kind.as_str(), uid, name;
            "wounded-spreader-spends-far-from-home: {} hit points and {} tiles from a healing ring, and {} is {} tiles away", hp, home, name, g.wdist(here, target);
            target);
        true
    }

    /// `corps-comes-home-alive`: with no safe step left, a religious unit
    /// still does not stand and wait for the blow. It takes this turn's
    /// reachable tile the fewest rivals reach, nearest our healing ring (or
    /// our nearest city when no ring heals), if that betters where it is.
    /// Live, 2026-11-09: two Apostles at 46 and 51 hit points, each with two
    /// rivals in reach, were refused every step and held in the open.
    pub(super) fn preacher_runs_for_home(&self, g: &mut Game, pid: usize, uid: u32) -> bool {
        if !self.corps_comes_home_alive {
            return false;
        }
        let Some((current, moves)) = g.units.get(&uid).map(|unit| (unit.pos, unit.moves_left))
        else {
            return false;
        };
        if moves <= 0.0 {
            return false;
        }
        let Some(home) = Self::nearest_healing_site(g, pid, uid).or_else(|| {
            g.player_city_ids(pid)
                .into_iter()
                .map(|city| g.cities[&city].pos)
                .min_by_key(|pos| (g.wdist(current, *pos), *pos))
        }) else {
            return false;
        };
        let threats = self.theological_threats(g, pid, uid);
        let soldiers = self.condemners_near(g, pid, uid);
        let rank = |pos: Pos| {
            (
                Self::religious_tile_in_reach(g, pid, pos, &soldiers),
                Self::theological_threats_reaching(g, uid, pos, &threats),
                g.wdist(pos, home),
            )
        };
        let here = rank(current);
        let Some((there, goal)) = g
            .reachable(uid)
            .into_iter()
            .map(|pos| (rank(pos), pos))
            .min()
        else {
            return false;
        };
        if there >= here {
            return false;
        }
        let Some(next) = g
            .route_step(uid, goal, 0)
            .filter(|next| g.can_move(uid, *next))
        else {
            return false;
        };
        let kind = g.units[&uid].kind;
        think!(self.journal(), Faith, Decision,
            "{} {} runs for home", kind.as_str(), uid;
            "corps-comes-home-alive: no step is safe, {} rivals reach it here and {} where it is going, and standing still is the one sure way to be found", here.0, there.0;
            goal);
        self.base.path_move(g, pid, uid, next)
    }

    /// `corps-comes-home-alive`: whether `uid` passes up a fight that reads
    /// `(dealt, received, defender_hp)` at the mean. It does when the blow
    /// back could kill it at the top of the roll, or when it is wounded and
    /// the fight is not a kill.
    pub(super) fn corps_declines_the_fight(
        &self,
        g: &Game,
        uid: u32,
        (dealt, received, defender_hp): (f64, f64, i32),
    ) -> bool {
        if !self.corps_comes_home_alive {
            return false;
        }
        let Some(unit) = g.units.get(&uid) else {
            return false;
        };
        let hp = f64::from(unit.hp);
        hp <= received * ROLL_MARGIN || (unit.hp <= RETREAT_FLOOR && dealt < f64::from(defender_hp))
    }

    /// Whether `last-charge-joins-the-army` applies to this seat at all.
    fn army_doctrine_live(&self, g: &Game, pid: usize) -> bool {
        self.last_charge_joins_the_army
            && self.active_victory_target(g) == Some(VictoryTarget::Religion)
            && g.players[pid].religion.is_some()
    }

    /// Our units of `kind` and of our own faith on their last charge, oldest
    /// first, up to `ceiling`.
    fn last_charge_roster(g: &Game, pid: usize, kind: &str, ceiling: usize) -> Vec<u32> {
        let faith = &g.players[pid].religion;
        let mut roster: Vec<u32> = g
            .units
            .values()
            .filter(|unit| {
                unit.owner == pid
                    && unit.kind == kind
                    && unit.charges == 1
                    && unit.religion == *faith
            })
            .map(|unit| unit.id)
            .collect();
        roster.sort_unstable();
        roster.truncate(ceiling);
        roster
    }

    /// `last-charge-joins-the-army`: whether `uid` holds its last charge
    /// instead of spending it.
    pub(super) fn keeps_its_last_charge(&self, g: &Game, pid: usize, uid: u32) -> bool {
        if !self.army_doctrine_live(g, pid) {
            return false;
        }
        let Some(unit) = g.units.get(&uid) else {
            return false;
        };
        let ceiling = match unit.kind.as_str() {
            "apostle" => ARMY_CEILING,
            "missionary" => SCOUT_CEILING,
            _ => return false,
        };
        if unit.owner != pid || unit.charges != 1 || unit.religion != g.players[pid].religion {
            return false;
        }
        let Some(religion) = unit.religion.as_deref() else {
            return false;
        };
        let emergency = g.player_city_ids(pid).into_iter().any(|cid| {
            let city = &g.cities[&cid];
            g.wdist(unit.pos, city.pos) <= LOCAL_EMERGENCY
                && Self::city_needs_religious_support(g, pid, city, religion)
        });
        !emergency && Self::last_charge_roster(g, pid, unit.kind.as_str(), ceiling).contains(&uid)
    }

    /// `corps-comes-home-alive`: the visible soldiers and warships at war
    /// with us within [`CONDEMNER_RADIUS`] of `uid`, each with the tiles it
    /// can stand on before our unit moves again. A soldier that enters a
    /// religious unit's tile condemns it, and the unit's faith loses pressure
    /// in the cities around. A warship does it to an embarked unit, so its
    /// tiles are the water ones: a unit on the shore is out of its reach.
    /// Barbarians are `religious_raider_threats`' to read. Empty with the
    /// gene off.
    ///
    /// Live Russia 102036Z (2026-11-10): the Khmer were at war with us from
    /// turn 132 to the end at 176 and 23 religious units of ours vanished in
    /// or beside their land holding two or more charges, against 6 lost to
    /// theological combat. 100022Z lost 7 that way beside Sumer in 35 turns.
    /// 120557Z, at war with Canada from turn 155: eight Missionaries and
    /// Apostles bought at home from turn 182 to 188 each embarked beside the
    /// five Battleships off St. Petersburg and were gone the next turn.
    pub(super) fn condemners_near(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
    ) -> Vec<BarbarianCaptureThreat> {
        if !self.corps_comes_home_alive {
            return Vec::new();
        }
        let Some(origin) = g.units.get(&uid).map(|unit| unit.pos) else {
            return Vec::new();
        };
        g.units
            .values()
            .filter(|soldier| {
                soldier.owner != pid
                    && Some(soldier.owner) != g.barb_pid
                    && soldier.hp > 0
                    && g.wdist(origin, soldier.pos) <= CONDEMNER_RADIUS
                    && g.is_at_war(pid, soldier.owner)
                    && self.battlefront_unit_visible(g, pid, soldier.id)
            })
            .filter(|soldier| {
                let spec = &g.rules.units[soldier.kind];
                spec.class == "military" && spec.domain.as_deref() != Some("air")
            })
            .map(|soldier| {
                let mut capture_tiles = g.threat_reach(soldier.id);
                capture_tiles.push(soldier.pos);
                if g.rules.units[soldier.kind].domain.as_deref() == Some("sea") {
                    capture_tiles
                        .retain(|pos| g.map.get(*pos).is_some_and(|tile| g.rules.is_water(tile)));
                }
                // `sea` stays false: that flag is the Builder's rule, a
                // raider taking the shore tile from the water beside it.
                BarbarianCaptureThreat {
                    capture_tiles,
                    sea: false,
                }
            })
            .collect()
    }

    /// Whether `pos` lies in the land of a player at war with `pid`, where
    /// any soldier condemns a religious unit.
    fn hostile_land(g: &Game, pid: usize, pos: Pos) -> bool {
        g.map
            .get(pos)
            .and_then(|tile| tile.owner_city)
            .and_then(|cid| g.cities.get(&cid))
            .is_some_and(|city| city.owner != pid && g.is_at_war(pid, city.owner))
    }

    /// Whether `pos` is within [`HOME_GROUND`] tiles of a city of ours.
    fn home_ground(g: &Game, pid: usize, pos: Pos) -> bool {
        g.player_city_ids(pid)
            .into_iter()
            .any(|city| g.wdist(g.cities[&city].pos, pos) <= HOME_GROUND)
    }

    /// The rival religious unit this hunter goes for: visible, of another
    /// faith, within `radius`, outside hostile land, in the open and one it
    /// beats.
    /// The weakest of those in this turn's reach, else the nearest. A home
    /// guard takes only prey on home ground.
    fn army_prey(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        home_only: bool,
        radius: i32,
    ) -> Option<Pos> {
        let hunter = g.units.get(&uid)?;
        let faith = hunter.religion.as_deref()?;
        g.units
            .values()
            .filter(|other| {
                other.owner != pid
                    && other.hp > 0
                    && g.rules.units[other.kind].class == "religious"
                    && other.religion.as_deref().is_some_and(|r| r != faith)
                    && g.wdist(hunter.pos, other.pos) <= radius
                    && !Self::hostile_land(g, pid, other.pos)
                    && (!home_only || Self::home_ground(g, pid, other.pos))
                    && Self::prey_is_in_the_open(g, uid, other.pos)
                    && self.battlefront_unit_visible(g, pid, other.id)
                    && self.theology_fight_is_winnable(g, uid, other.pos)
            })
            .min_by_key(|other| {
                let distance = g.wdist(hunter.pos, other.pos);
                (distance.max(HUNT_REACH), other.hp, distance, other.id)
            })
            .map(|other| other.pos)
    }

    /// `religion-seat-presses-the-campaign`: an Apostle walks to the rival
    /// religious unit whose death would move the most pressure in cities we
    /// still have to convert, when it wins that fight and this turn's moves
    /// reach it. Whether it stepped; false with the gene off, or with no fight
    /// worth [`KILL_WORTH_THE_WALK`]. The blow itself, once beside it, is
    /// [`Self::religion_seat_apostle_fights_first`]'s.
    pub(super) fn apostle_takes_the_kill_in_reach(
        &self,
        g: &mut Game,
        pid: usize,
        uid: u32,
    ) -> bool {
        if !self.religion_seat_presses_on(g, pid) {
            return false;
        }
        let Some(hunter) = g.units.get(&uid) else {
            return false;
        };
        let Some(faith) = hunter.religion.as_deref() else {
            return false;
        };
        if hunter.kind != "apostle"
            || hunter.moves_left <= 0.0
            || g.players[pid].religion.as_deref() != Some(faith)
        {
            return false;
        }
        let (here, moves) = (hunter.pos, hunter.moves_left);
        let prey = g
            .units
            .values()
            .filter(|other| {
                let distance = g.wdist(here, other.pos);
                other.owner != pid
                    && other.hp > 0
                    && g.rules.units[other.kind].class == "religious"
                    && other.religion.as_deref().is_some_and(|r| r != faith)
                    && (2..=HUNT_REACH).contains(&distance)
                    && f64::from(distance - 1) < moves
                    && !Self::hostile_land(g, pid, other.pos)
                    && Self::prey_is_in_the_open(g, uid, other.pos)
                    && self.battlefront_unit_visible(g, pid, other.id)
                    && self.theology_fight_is_winnable(g, uid, other.pos)
            })
            .filter_map(|other| {
                let (dealt, _, hp) = g.theological_exchange_preview(uid, other.pos)?;
                let to_convert = g
                    .cities
                    .values()
                    .filter(|city| {
                        g.wdist(city.pos, other.pos) <= KILL_RADIUS
                            && !g.players[city.owner].is_minor
                            && g.city_religion(city) != Some(faith)
                            && g.players[pid].explored.contains(&city.pos)
                    })
                    .count();
                let share = (dealt / f64::from(hp.max(1))).min(1.0);
                let worth = KILL_SWING * to_convert as f64 * share;
                (worth >= KILL_WORTH_THE_WALK).then_some((
                    worth as i64,
                    std::cmp::Reverse(g.wdist(here, other.pos)),
                    std::cmp::Reverse(other.id),
                    other.pos,
                ))
            })
            .max();
        let Some((worth, _, _, at)) = prey else {
            return false;
        };
        let stepped = self.religious_step_toward_range(g, pid, uid, at, 1);
        if stepped {
            think!(self.journal(), Faith, Decision,
                "Apostle {} goes for the rival preacher at {:?}", uid, at;
                "religion-seat-presses-the-campaign: it wins this fight, and the kill is worth {worth} pressure in the cities still to convert");
        }
        stepped
    }

    /// Whether `uid` could fight a unit at `at`: never in another player's
    /// City Center, which it cannot enter, and beside it only on a plot it can
    /// enter now ([`Game::theological_target_open`]).
    fn prey_is_in_the_open(g: &Game, uid: u32, at: Pos) -> bool {
        let hunter = &g.units[&uid];
        if g.wdist(hunter.pos, at) <= 1 {
            return g.theological_target_open(uid, at);
        }
        g.city_at(at)
            .is_none_or(|city| g.cities[&city].owner == hunter.owner)
    }

    /// Where an army Apostle stands with no prey in sight: beside the nearest
    /// spreader of ours working outside our borders, else at the Holy City.
    fn army_post(g: &Game, pid: usize, uid: u32) -> Option<Pos> {
        let hunter = g.units.get(&uid)?;
        let abroad = |pos: Pos| {
            !g.map
                .get(pos)
                .and_then(|tile| tile.owner_city)
                .and_then(|cid| g.cities.get(&cid))
                .is_some_and(|city| city.owner == pid)
        };
        g.units
            .values()
            .filter(|other| {
                other.owner == pid
                    && other.id != uid
                    && other.charges > 1
                    && g.rules.units[other.kind].religious_spread > 0.0
                    && abroad(other.pos)
                    && !Self::hostile_land(g, pid, other.pos)
            })
            .min_by_key(|other| (g.wdist(hunter.pos, other.pos), other.id))
            .map(|other| other.pos)
            .or_else(|| {
                g.players[pid]
                    .holy_city
                    .and_then(|cid| g.cities.get(&cid))
                    .map(|city| city.pos)
            })
    }

    /// `last-charge-joins-the-army`, the Apostle: hunt, else escort. `None`
    /// for any unit the doctrine does not hold, and for an Apostle with
    /// charges to spend and no prey beside it, which spreads as usual: a
    /// Debater takes that fight anywhere, any other Apostle of our faith only
    /// on home ground. An
    /// Apostle on its kept charge always gets `Some`, so it never reaches
    /// the spread.
    pub(super) fn army_apostle_step(&self, g: &mut Game, pid: usize, uid: u32) -> Option<bool> {
        let unit = g.units.get(&uid)?;
        if unit.kind != "apostle" || !self.army_doctrine_live(g, pid) {
            return None;
        }
        let keeps = self.keeps_its_last_charge(g, pid, uid);
        let ours = unit.religion == g.players[pid].religion;
        let debater = ours && unit.promotions.contains(&crate::name!("debater"));
        if !keeps && !ours {
            return None;
        }
        let home_only = !keeps && !debater;
        let radius = if keeps {
            HUNT_RADIUS
        } else {
            SPREADER_HUNT_RADIUS
        };
        let here = unit.pos;
        if let Some(prey) = self.army_prey(g, pid, uid, home_only, radius) {
            if g.wdist(here, prey) <= 1 {
                let fought = g
                    .apply(
                        pid,
                        &Action::TheologicalAttack {
                            unit: uid,
                            target: prey,
                        },
                    )
                    .is_ok();
                if fought {
                    think!(self.journal(), Faith, Decision,
                        "Apostle {} strikes the heretic", uid;
                        "last-charge-joins-the-army: the exchange wins, and a kill moves 250 pressure to our faith in every city within ten tiles";
                        prey);
                }
                return Some(fought);
            }
            think!(self.journal(), Faith, Detail,
                "Apostle {} hunts a rival religious unit", uid;
                "last-charge-joins-the-army: an Apostle fights at full strength on any number of charges, and this fight is one it wins";
                prey);
            return Some(self.religious_step_toward_range(g, pid, uid, prey, 1));
        }
        if !keeps {
            return None;
        }
        let Some(post) = Self::army_post(g, pid, uid) else {
            return Some(false);
        };
        if g.wdist(here, post) <= 1 {
            return Some(false);
        }
        think!(self.journal(), Faith, Detail,
            "Apostle {} keeps its last charge and covers the corps", uid;
            "last-charge-joins-the-army: no rival it can beat is in sight, so it stands with the spreaders a rival Apostle would come for";
            post);
        Some(self.religious_step_toward_range(g, pid, uid, post, 1))
    }

    /// `last-charge-joins-the-army`, the Missionary: walk the fog, and wait at
    /// the Holy City once none can be reached. `None` for any other unit.
    pub(super) fn scout_missionary_step(&self, g: &mut Game, pid: usize, uid: u32) -> Option<bool> {
        if g.units.get(&uid)?.kind != "missionary" || !self.keeps_its_last_charge(g, pid, uid) {
            return None;
        }
        let threats = self.religious_raider_threats(g, pid);
        let turn = g.turn;
        let goal = {
            let mut memory = self.missionary_explore.borrow_mut();
            memory.retain(|other, _| g.units.contains_key(other));
            let entry = memory.entry(uid).or_default();
            let explored = &g.players[pid].explored;
            let held = entry
                .goal
                .filter(|goal| !explored.contains(goal) && g.route_step(uid, *goal, 0).is_some());
            let resting = entry.turns == SCOUT_FOUND_NOTHING
                && turn < entry.last_turn.saturating_add(SCOUT_SEARCH_REST);
            let goal = held.or_else(|| {
                if resting {
                    None
                } else {
                    Self::missionary_expedition_goal(g, pid, uid, &threats)
                }
            });
            if goal.is_none() && !resting {
                entry.turns = SCOUT_FOUND_NOTHING;
                entry.last_turn = turn;
            }
            entry.goal = goal;
            goal
        };
        if let Some(goal) = goal {
            think!(self.journal(), Faith, Detail,
                "Missionary {} keeps its last charge and scouts", uid;
                "last-charge-joins-the-army: the charge is the unit's life, it crosses closed borders, and a rival city we have never seen cannot be converted";
                goal);
            return Some(self.religious_step_toward_range(g, pid, uid, goal, 0));
        }
        let home = g.players[pid]
            .holy_city
            .and_then(|cid| g.cities.get(&cid))
            .map(|city| city.pos);
        Some(home.is_some_and(|home| self.religious_step_toward_range(g, pid, uid, home, 1)))
    }
}

#[cfg(test)]
mod tests;
