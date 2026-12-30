//! ⭐ `--rival-mod rhai-5-live` (2026-12-26): the rival chairs settle as wide
//! as live RHAI v5 does.
//!
//! **Why.** The chairs make what a live rival's citizen makes
//! (`--rival-live-yields`), so their size decides the rest: their Science and
//! Culture, when the world's eras turn and the World Congress sits, and how
//! much land is left for our seat. They play our deployment genome, which
//! stops settling when a new city no longer pays for itself, and
//! [`super::rival_army`] turns their builds into soldiers. RHAI keeps
//! settling. In 46 live six-player Deity games of 2026-12-16 to 12-24 a rival
//! our seat had met held 8.3 cities at turn 50, 12.2 at turn 100 and 13.5 at
//! turn 150. The chairs held 7.7, 9.5 and 10.6, with 14% fewer citizens at
//! turn 100, 13% less Science and 15% less Culture. So the world's eras ran
//! late: live every era lasts its shortest (Medieval from turn 51, Modern
//! from 111), and the Diplomatic Victory vote opens a session sooner than it
//! did here. `python3 tools/rhai_rival_size.py --rows FILE` prints both.
//!
//! **What it does.** At the start of its turn a chair with fewer cities than
//! [`live_cities`] says it should have [`LEAD`] turns from now starts a
//! Settler in the city that makes the most Production and may train one. It
//! goes ahead of the army: [`super::rival_army`] leaves a city alone that
//! trains a unit. A city that trains a siege unit keeps it: the siege train of
//! `host_tactics` has played by then. The Settler is then the chair's own to
//! walk and found.
//!
//! **One at a time, and only with room.** A chair with a Settler on the board
//! or in a queue starts no other, and a chair whose landmasses hold no tile a
//! city may stand on ([`has_room`]) starts none. Without the two a chair kept
//! 1.8 Settlers standing from turn 50 on and ended with 1.8 that never founded
//! (60 games to turn 150): by turn 100 the land a chair can walk to is full.
//!
//! **A chair short of the curve walks its Settlers itself** ([`walk`]). Left
//! to the chair, half of them had a Settler out for forty turns or more beyond
//! its twelfth: it sheltered, changed its site or stood, as our own seat's do,
//! and no other started meanwhile. So while the chair is short, the pace takes
//! each of its Settlers a turn's walk towards the nearest tile of its own
//! landmasses a city may stand on, and founds there. Live RHAI packs its
//! cities the same way: of 758 rival cities our seat saw by turn 150, 78%
//! stand four tiles from the nearest. A chair at the curve keeps its Settlers
//! to itself, and so does a chair whose Settler a raider can reach: the chair's
//! own AI knows how to save it.
//!
//! **What it is not.** It gives nothing away: the Settler costs the city its
//! Production and a citizen, as it costs RHAI. It does not hold a chair back
//! that is ahead of the curve, and it takes no part in what a chair conquers.
//!
//! **What is left.** The chairs still hold two cities fewer at turn 100
//! (10.0 against 12.2). The map is not the reason: a simulated map has as much
//! land as a live one (a mean 1,054 tiles without mountains; the two live maps
//! our seat saw whole had 876 and 1,076), and the chairs pack their cities as
//! tightly as RHAI does, four tiles from the nearest in 96% of their cities.
//! Live rivals have the land full by turn 100, the chairs by turn 150. What
//! holds a chair is a Settler that does not arrive: half of them have one out
//! for forty turns or more beyond its twelfth, and no other starts meanwhile.
//! The chairs with no such Settler hold 14.0 cities at turn 150, live 13.5;
//! the others 10.6. About a tenth of the live rivals' cities our seat saw
//! stand off their capital's landmass, where this pace sends no Settler.
//!
//! **A duel has its own curve** ([`DUEL_CITIES`], 2026-12-27, Prince to Deity).
//! Left to its own plan a duel's chair stopped at ten cities: at Emperor the
//! middle eight of ten games held 9 to 10 at turn 80, 10 to 11 at turn 100 and
//! 10 to 13 at turn 150, a mean of 11.3. A live Emperor rival held 11.1, 14.2
//! and 18.6 on those turns, about one of the 18.6 a city it had taken. The
//! curve only tells a chair to settle on; one ahead of it is not held back.
//!
//! **So has the filmed match** ([`FILMED_CITIES`], 2026-12-27: six players,
//! Emperor, Quick speed). Without one its chairs held 9.4, 10.1 and 10.4 cities
//! on turns 150, 200 and 225, where a filmed rival held 12.4, 15.3 and 17.7,
//! nearly all of them founded by itself. The three rivals of a game are not
//! alike, so its chairs take [`FILMED_SHARES`] of the curve in turn.
//!
//! **Nor are the five of a Deity game** ([`LIVE_SHARES`], 2026-12-27). All asked
//! for the mean, the largest chair held 1.19 times it on turn 100 and kept 1.18
//! times the mean army; the largest live rival held 1.33 and 1.56 times. The
//! means were right and no chair ever ran away with a game: at turn 125 the live
//! rival nearest a Culture victory had half its visitors in 8% of games, the
//! nearest chair in none of 300. So a chair keeps one place of five, from weak to
//! strong, in cities and in army ([`LIVE_ARMY_SHARES`]).
use super::rival_army::{in_a_duel, is_a_duel, on_the_line};
use crate::fast_map::FastSet;
use crate::game::{Action, Game, Item};
use crate::shared_sort::SharedSort;

/// The mean city count of a live RHAI v5 rival at Deity, by raw turn: every
/// rival our seat had met in 46 six-player games of 2026-12-16 to 12-24 (46
/// rivals at turn 30, 138 at turn 100, 93 at turn 150, 15 at turn 175). The
/// first two points are what Deity hands a rival and its first Settler.
pub const LIVE_CITIES: [(u32, f64); 14] = [
    (1, 3.0),
    (20, 3.7),
    (30, 4.87),
    (40, 6.76),
    (50, 8.26),
    (60, 9.35),
    (70, 10.25),
    (80, 10.85),
    (90, 11.72),
    (100, 12.23),
    (110, 12.68),
    (120, 13.02),
    (150, 13.51),
    (175, 13.73),
];

/// The mean city count of a live RHAI v5 rival in a two-player game, Prince to
/// Deity, at the turns the duel tables of [`super::rival_army`] are read at:
/// 7, 7, 13, 13 and 24 duels of 2026-12-16..22 (Pangaea, Duel size, Online),
/// over the games still played on that turn that had met the rival. The first
/// point is the cities a level starts with, a mean of under four games late is
/// held level, and Immortal's points of turns 20 and 30, met by none and by
/// two, lie midway between Emperor and Deity.
/// `tools/rhai_rival_size.py --duels`.
const DUEL_CITIES: [[f64; 14]; 5] = [
    [
        1.0, 1.7, 3.0, 4.0, 5.0, 5.1, 6.9, 9.0, 9.9, 10.9, 11.2, 13.8, 13.8, 13.8,
    ],
    [
        1.0, 2.3, 2.8, 3.8, 4.4, 5.7, 7.7, 9.4, 11.3, 12.1, 13.3, 14.1, 14.3, 15.2,
    ],
    [
        2.0, 3.7, 4.8, 6.4, 7.3, 8.4, 11.1, 14.2, 16.3, 18.6, 21.8, 23.2, 23.2, 23.2,
    ],
    [
        2.0, 3.8, 5.1, 6.1, 7.5, 9.2, 11.9, 14.6, 17.9, 19.4, 21.4, 21.4, 21.8, 21.8,
    ],
    [
        3.0, 4.0, 5.4, 7.5, 8.9, 10.6, 13.6, 16.3, 18.8, 21.9, 22.5, 22.5, 22.5, 22.5,
    ],
];

/// A Settler started today stands as a city this many turns on: the turns to
/// train it, walk it and found.
pub const LEAD: u32 = 12;

/// [`LIVE_CITIES`] on a straight line between its points, flat outside them.
pub fn live_cities(turn: u32) -> f64 {
    let Some(after) = LIVE_CITIES.iter().position(|&(mark, _)| mark >= turn) else {
        return LIVE_CITIES[LIVE_CITIES.len() - 1].1;
    };
    let (to, high) = LIVE_CITIES[after];
    if after == 0 {
        return high;
    }
    let (from, low) = LIVE_CITIES[after - 1];
    low + (high - low) * f64::from(turn - from) / f64::from(to - from)
}

/// The curve was read at Deity among six players, in the turns of Online
/// speed: only such a game follows it. A duel keeps the pace of its one rival,
/// other rungs their own, and at another speed neither the curve's turns nor
/// the era clock of [`super::rival_eras`] are the game's.
pub fn follows(g: &Game) -> bool {
    g.difficulty == "deity"
        && g.speed == "online"
        && g.players.iter().filter(|p| p.is_major()).count() >= 4
}

/// The mean city count of a RHAI v5 rival in the filmed Hot Seat games of
/// "Series 3" (six players, Emperor, Quick speed, three CIVVIS seats), by raw
/// turn: the public count of every rival a seat of ours had met in 6 games of
/// 2026-12-26 and 12-27, 4 rivals at turn 20 and 10 to 15 from turn 40 to 225.
const FILMED_CITIES: [(u32, f64); 13] = [
    (1, 2.0),
    (20, 2.5),
    (30, 3.3),
    (40, 4.4),
    (60, 5.4),
    (80, 6.9),
    (100, 8.6),
    (125, 10.6),
    (150, 12.4),
    (175, 13.9),
    (200, 15.3),
    (225, 17.7),
    (240, 18.1),
];

/// The filmed rivals of one game are not alike: the largest held 1.4 times the
/// mean on turn 150 and the smallest about half of it, and a rival's army over
/// the mean on turn 80 to 150 is still its army over the mean 25 to 50 turns on
/// (correlation .46 to .83). So a game's chairs take these shares in turn.
const FILMED_SHARES: [f64; 3] = [1.4, 1.0, 0.6];

/// From this turn a chair of the filmed match is asked for 15% more cities than
/// the films: with the land filling up it ends that far under what it is asked
/// for (9.0 and 10.3 cities on turns 125 and 150, filmed 10.6 and 12.4).
const FILMED_LAND_FILLS: u32 = 100;

/// What the five chairs of a Deity game of six are asked for of the live mean.
/// The live rivals of one game are not alike: on turn 100 their cities over the
/// game's mean are 0.65, 0.85, 1.00, 1.13 and 1.30 at the middle of each fifth
/// (165 rivals of 39 games against RHAI v5, 2026-12-16 to 12-27, three rivals
/// met or more), where chairs all asked for the mean stood at 0.76, 0.94, 1.02,
/// 1.09 and 1.19. Land and luck part the chairs too, so they are asked for less
/// than the live distance on that turn. They go on parting: on turn 125 a live
/// rival's cities ran from 0.53 to 1.45.
const LIVE_SHARES: [f64; 5] = [0.60, 0.84, 1.0, 1.15, 1.41];

/// The army those chairs keep, of the live mean: 0.53, 0.74, 0.94, 1.20 and 1.58
/// live on turn 100, where the chairs' stood at 0.84 to 1.17. The rival with more
/// cities has the larger army (correlation .55 on turn 100, .77 on turn 125), so
/// a chair takes the same place in both.
const LIVE_ARMY_SHARES: [f64; 5] = [0.43, 0.70, 0.93, 1.24, 1.70];

/// Whether this is a game of the filmed kind: Emperor, Quick, four or more.
pub(super) fn filmed(g: &Game) -> bool {
    g.difficulty == "emperor"
        && g.speed == "quick"
        && g.players.iter().filter(|p| p.is_major()).count() >= 4
}

/// The mean city count of a live RHAI v5.224 rival in a filmed game of ten
/// ("Series 4" and "Series 5": Large Pangaea, Emperor, Online speed, no
/// Barbarians, five CIVVIS seats), by raw turn: 6 games of 2026-12-28 and
/// 12-29, 22 to 30 rivals a point from turn 30 to 130, 10 at turn 150.
const TEN_CITIES: [(u32, f64); 16] = [
    (1, 2.0),
    (10, 2.0),
    (20, 3.2),
    (30, 5.2),
    (40, 7.5),
    (50, 9.3),
    (60, 11.0),
    (70, 12.6),
    (80, 13.9),
    (90, 15.1),
    (100, 16.3),
    (110, 17.6),
    (120, 19.1),
    (130, 20.4),
    (140, 22.6),
    (150, 24.6),
];

/// The five rivals of a filmed game of ten over their mean, by rank, in cities
/// (turn 100 of 6 games) and in army.
const TEN_SHARES: [f64; 5] = [0.79, 0.90, 1.0, 1.09, 1.22];
const TEN_ARMY_SHARES: [f64; 5] = [0.58, 0.75, 0.94, 1.09, 1.64];

/// Whether this is a filmed game of ten: Emperor, Online, eight majors or more.
pub(crate) fn of_ten(g: &Game) -> bool {
    g.difficulty == "emperor"
        && g.speed == "online"
        && g.players.iter().filter(|p| p.is_major()).count() >= 8
}

fn ten_share(g: &Game, pid: usize) -> f64 {
    share_of(g, pid, &TEN_SHARES, (20, 100))
}

pub(super) fn ten_army_share(g: &Game, pid: usize) -> f64 {
    share_of(g, pid, &TEN_ARMY_SHARES, (20, 100))
}

/// The share of the filmed mean this chair grows to: all of it to turn 40, its
/// own of [`FILMED_SHARES`] from turn 100.
pub(super) fn filmed_share(g: &Game, pid: usize) -> f64 {
    share_of(g, pid, &FILMED_SHARES, (40, 100))
}

/// The turns the chairs of a Deity game of six part over.
const LIVE_PARTING: (u32, u32) = (20, 125);

/// The share of the live mean this chair grows to at Deity among six: all of it
/// to turn 20, its own of [`LIVE_SHARES`] from turn 125.
fn live_share(g: &Game, pid: usize) -> f64 {
    share_of(g, pid, &LIVE_SHARES, LIVE_PARTING)
}

/// The share of the live army this chair keeps at Deity among six.
pub(super) fn live_army_share(g: &Game, pid: usize) -> f64 {
    share_of(g, pid, &LIVE_ARMY_SHARES, LIVE_PARTING)
}

/// The chair's own of `shares`, which a game's chairs take in turn from a place
/// its seed picks: none of it to turn `ramp.0`, all of it from turn `ramp.1`.
fn share_of(g: &Game, pid: usize, shares: &[f64], ramp: (u32, u32)) -> f64 {
    let ahead = g
        .players
        .iter()
        .take(pid)
        .filter(|p| p.is_major() && !g.is_handicap_exempt(p.id))
        .count();
    let first = (g.seed % shares.len() as u64) as usize;
    let share = shares[(ahead + first) % shares.len()];
    let (from, to) = (f64::from(ramp.0), f64::from(ramp.1));
    let along = ((f64::from(g.turn) - from) / (to - from)).clamp(0.0, 1.0);
    1.0 + (share - 1.0) * along
}

/// The cities a live rival of this game's kind holds on raw `turn`, or `None`
/// for a game no live curve was read for: another speed, another table size, or
/// below Prince.
pub fn live_count(g: &Game, turn: u32) -> Option<f64> {
    if follows(g) {
        return Some(live_cities(turn));
    }
    if filmed(g) {
        return Some(on_the_line(&FILMED_CITIES, turn));
    }
    if of_ten(g) {
        return Some(on_the_line(&TEN_CITIES, turn));
    }
    let order = g.difficulty_spec().order;
    (is_a_duel(g) && g.speed == "online" && order >= 3)
        .then(|| in_a_duel(&DUEL_CITIES, order, turn))
}

/// Whether `item` is a Settler.
fn is_settler(item: &Item) -> bool {
    matches!(item, Item::Unit { unit } if unit.as_str() == "settler")
}

/// Whether city `city` has a siege unit at the head of its queue.
fn trains_siege(g: &Game, city: u32) -> bool {
    matches!(g.cities[&city].queue.first(), Some(Item::Unit { unit }) if g.rules.units[unit].siege)
}

/// The Settlers chair `pid` has on the board and at the head of its queues.
pub fn settlers_out(g: &Game, pid: usize) -> usize {
    let walking = g
        .player_unit_ids(pid)
        .into_iter()
        .filter(|uid| g.units.get(uid).is_some_and(|unit| unit.kind == "settler"))
        .count();
    let training = g
        .player_city_ids(pid)
        .iter()
        .filter(|city| g.cities[city].queue.first().is_some_and(is_settler))
        .count();
    walking + training
}

/// Whether a landmass chair `pid` has a city on still holds a tile a city may
/// stand on: land the rules allow, out of every city's range and inside no
/// other player's borders.
pub fn has_room(g: &Game, pid: usize) -> bool {
    let areas = g.founding_land_areas();
    let grid = &g.map.tiles;
    let area_of = |pos| grid.index_of(pos).map_or(0, |slot| areas[slot]);
    let home: Vec<u32> = g
        .player_city_ids(pid)
        .iter()
        .map(|city| area_of(g.cities[city].pos))
        .filter(|&area| area != 0)
        .collect();
    grid.iter().any(|(pos, tile)| {
        home.contains(&area_of(*pos))
            && g.terrain_allows_founding(tile)
            && tile
                .owner_city
                .and_then(|city| g.cities.get(&city))
                .is_none_or(|city| city.owner == pid)
            && !g.within_city_range(*pos)
    })
}

/// The tiles a city of chair `pid` may stand on, on the landmasses it holds a
/// city on: what [`has_room`] asks about.
pub fn open_sites(g: &Game, pid: usize) -> FastSet<crate::Pos> {
    let areas = g.founding_land_areas();
    let grid = &g.map.tiles;
    let area_of = |pos| grid.index_of(pos).map_or(0, |slot| areas[slot]);
    let home: Vec<u32> = g
        .player_city_ids(pid)
        .iter()
        .map(|city| area_of(g.cities[city].pos))
        .filter(|&area| area != 0)
        .collect();
    grid.iter()
        .filter(|(pos, tile)| {
            home.contains(&area_of(**pos))
                && g.terrain_allows_founding(tile)
                && tile
                    .owner_city
                    .and_then(|city| g.cities.get(&city))
                    .is_none_or(|city| city.owner == pid)
                && !g.within_city_range(**pos)
        })
        .map(|(pos, _)| *pos)
        .collect()
}

/// The most steps a Settler takes in one turn of [`walk`]: its two moves, and
/// room for a road.
const STEPS: usize = 4;

/// How near a raider keeps the pace's hands off a Settler and off a site:
/// what a soldier on foot covers in a turn and a tile more, and about as far
/// as the Settler itself sees.
const REACH: i32 = 3;

/// Where the soldiers stand that would take a Settler of chair `pid`: the
/// barbarians', and those of a player at war with it.
fn raiders(g: &Game, pid: usize) -> Vec<crate::Pos> {
    g.units
        .values()
        .filter(|unit| unit.owner != pid && g.rules.units[unit.kind].strength > 0.0)
        .filter(|unit| g.players[unit.owner].is_barbarian || g.is_at_war(pid, unit.owner))
        .map(|unit| unit.pos)
        .collect()
}

/// Whether one of `raiders` stands within [`REACH`] of `pos`.
fn in_reach(g: &Game, raiders: &[crate::Pos], pos: crate::Pos) -> bool {
    raiders
        .iter()
        .any(|raider| g.wdist_capped(*raider, pos, REACH) <= REACH)
}

/// The `sites` Settler `uid` of chair `pid` may head for: those nobody stands
/// on, out of the reach of `raiders`, and out of the range of another Settler
/// of the chair's that stands on one and founds there next turn.
fn free_sites(
    g: &Game,
    pid: usize,
    uid: u32,
    sites: &FastSet<crate::Pos>,
    raiders: &[crate::Pos],
) -> FastSet<crate::Pos> {
    let taken: Vec<crate::Pos> = g
        .player_unit_ids(pid)
        .into_iter()
        .filter(|other| *other != uid)
        .filter_map(|other| g.units.get(&other))
        .filter(|unit| unit.kind == "settler" && sites.contains(&unit.pos))
        .map(|unit| unit.pos)
        .collect();
    sites
        .iter()
        .filter(|site| g.unit_ids_at(**site).is_empty())
        .filter(|site| !in_reach(g, raiders, **site))
        .filter(|site| !taken.iter().any(|held| g.founding_conflict(*held, **site)))
        .copied()
        .collect()
}

/// Take the Settlers of chair `pid` a turn's walk towards the nearest of its
/// [`open_sites`] and found where one stands on a site, until the chair holds
/// `want` cities. How many cities it founded.
///
/// The chair's own AI plays after this. A Settler the pace has stepped is out
/// of moves, so the AI does not walk it back, and one in formation with an
/// escort is parted from it first: a follower goes where its escort leads. A
/// Settler with no way to a site, on a landmass with no city of the chair's,
/// or of a chair with no city yet, is left to the AI as it was. So is one a
/// raider can reach, which the AI knows how to save, and the pace takes none
/// a step into a raider's reach: walked without that rule, a chair lost a
/// Settler a game to the barbarians.
pub fn walk(g: &mut Game, pid: usize, want: usize) -> usize {
    let settlers: Vec<u32> = g
        .player_unit_ids(pid)
        .into_iter()
        .filter(|uid| g.units.get(uid).is_some_and(|unit| unit.kind == "settler"))
        .collect();
    let mut founded = 0;
    // Read once a turn, and again after a founding: nothing else moves them
    // while the chair plays.
    let mut sites: Option<FastSet<crate::Pos>> = None;
    let raiders = raiders(g, pid);
    for uid in settlers {
        if g.player_city_ids(pid).len() >= want {
            break;
        }
        let open = sites.get_or_insert_with(|| open_sites(g, pid));
        let Some(here) = g.units.get(&uid).map(|unit| unit.pos) else {
            continue;
        };
        if open.contains(&here) {
            // Out of moves it founds next turn: it stands where it is.
            if g.can_found_city(uid) && g.apply(pid, &Action::FoundCity { unit: uid }).is_ok() {
                founded += 1;
                sites = None;
            }
            continue;
        }
        if in_reach(g, &raiders, here) {
            continue;
        }
        let goals = free_sites(g, pid, uid, open, &raiders);
        if g.route_step_to_any(uid, &goals)
            .is_none_or(|to| in_reach(g, &raiders, to))
        {
            continue;
        }
        if g.units[&uid].linked_to.is_some() {
            let _ = g.apply(pid, &Action::UnlinkUnits { unit: uid });
        }
        let mut stepped = false;
        for _ in 0..STEPS {
            let Some(unit) = g.units.get(&uid) else {
                break;
            };
            if unit.moves_left <= 0.0 || goals.contains(&unit.pos) {
                break;
            }
            let Some(to) = g.route_step_to_any(uid, &goals) else {
                break;
            };
            if in_reach(g, &raiders, to) || g.apply(pid, &Action::Move { unit: uid, to }).is_err() {
                break;
            }
            stepped = true;
        }
        // On a site with a move left it founds now, and with none next turn.
        let arrived = g
            .units
            .get(&uid)
            .is_some_and(|unit| goals.contains(&unit.pos));
        if arrived
            && g.can_found_city(uid)
            && g.apply(pid, &Action::FoundCity { unit: uid }).is_ok()
        {
            founded += 1;
            sites = None;
        } else if stepped {
            // The chair's AI plays next: it does not walk the Settler back.
            if let Some(unit) = g.units.get_mut(&uid) {
                unit.moves_left = 0.0;
            }
        }
    }
    founded
}

/// The cities chair `pid` should hold [`LEAD`] turns from now.
fn wanted(g: &Game, pid: usize) -> Option<usize> {
    let share = match filmed(g) {
        true if g.turn >= FILMED_LAND_FILLS => 1.15 * filmed_share(g, pid),
        true => filmed_share(g, pid),
        false if follows(g) => live_share(g, pid),
        false if of_ten(g) => ten_share(g, pid),
        false => 1.0,
    };
    live_count(g, g.turn + LEAD).map(|cities| (cities * share).round() as usize)
}

/// The most cities a chair of the filmed match plans for, and one of the weak
/// chairs of a Deity game of six: the same number. Left to its own plan a filmed
/// chair held 8.4 cities on turn 75, a filmed rival 5.9.
pub(super) fn city_cap(g: &Game, pid: usize) -> Option<usize> {
    if filmed(g) || (follows(g) && live_share(g, pid) < 1.0) {
        wanted(g, pid)
    } else {
        None
    }
}

/// Start a Settler for chair `pid` when it is short of the live curve
/// [`LEAD`] turns ahead, has none out and has room, and walk the Settlers of a
/// chair that is short ([`walk`]). Whether it started one. A game with no live
/// curve ([`live_count`]) is left alone. See the module.
pub fn keep(g: &mut Game, pid: usize) -> bool {
    let Some(want) = wanted(g, pid) else {
        return false;
    };
    if g.player_city_ids(pid).len() < want {
        walk(g, pid, want);
    }
    if g.player_city_ids(pid).len() >= want || settlers_out(g, pid) > 0 || !has_room(g, pid) {
        return false;
    }
    let item = Item::Unit {
        unit: crate::name!("settler"),
    };
    let mut cities: Vec<(f64, u32)> = g
        .player_city_ids(pid)
        .into_iter()
        .filter(|&city| g.can_produce(pid, city, &item))
        // A wonder under way is not put off either: `rival_wonders` started
        // it for the live count, and another city can train the Settler.
        .filter(|city| !matches!(g.cities[city].queue.first(), Some(Item::Wonder { .. })))
        // The siege train (`host_tactics`) plays ahead of this hook and looks
        // for its unit at the head of a queue: taking that queue would have
        // the two swap it every turn.
        .filter(|&city| !trains_siege(g, city))
        .map(|city| (g.city_yields(city).production, city))
        .collect();
    cities.sort_by_shared(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    cities.into_iter().any(|(_, city)| {
        g.apply(
            pid,
            &Action::Produce {
                city,
                item: item.clone(),
            },
        )
        .is_ok()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two majors; seat 1 is the chair, with its capital founded.
    fn chair(turn: u32) -> Game {
        let mut g = Game::new_full(2, 40, 30, 44_800_100, 250, 0, false);
        g.difficulty = "deity".into();
        g.speed = "online".into();
        g.current = 1;
        let settler = g
            .player_unit_ids(1)
            .into_iter()
            .find(|uid| g.units[uid].kind == "settler")
            .expect("fixture: a settler");
        g.apply(1, &Action::FoundCity { unit: settler })
            .expect("fixture: a city");
        let city = g.player_city_ids(1)[0];
        g.cities.get_mut(&city).unwrap().pop = 6;
        g.turn = turn;
        g
    }

    #[test]
    fn a_table_of_ten_grows_as_the_filmed_one() {
        let mut g = Game::new_full(10, 96, 60, 5_600_000, 250, 0, false);
        g.speed = "online".into();
        g.difficulty = "emperor".into();
        assert!(of_ten(&g));
        assert_eq!(live_count(&g, 100), Some(16.3));
        // The five shares are of their own mean, so the field keeps it.
        for shares in [TEN_SHARES, TEN_ARMY_SHARES] {
            assert!((shares.iter().sum::<f64>() / 5.0 - 1.0).abs() < 0.01);
        }
        g.difficulty = "deity".into();
        assert!(!of_ten(&g), "read at Emperor alone");
        let mut six = Game::new_full(6, 74, 46, 5_600_000, 250, 0, false);
        six.speed = "online".into();
        six.difficulty = "emperor".into();
        assert!(!of_ten(&six));
    }

    #[test]
    fn the_curve_passes_through_the_live_points() {
        assert_eq!(live_cities(0), 3.0);
        assert_eq!(live_cities(1), 3.0);
        assert_eq!(live_cities(50), 8.26);
        assert_eq!(live_cities(100), 12.23);
        assert!(
            (live_cities(75) - 10.55).abs() < 1e-9,
            "halfway from 70 to 80"
        );
        assert_eq!(live_cities(175), 13.73);
        assert_eq!(live_cities(400), 13.73);
        let rising = (1..250).all(|turn| live_cities(turn + 1) >= live_cities(turn));
        assert!(rising, "a live rival never plans for fewer cities");
    }

    #[test]
    fn a_chair_short_of_the_curve_trains_one_settler() {
        let mut g = chair(60);
        let city = g.player_city_ids(1)[0];
        assert_eq!(settlers_out(&g, 1), 0);
        assert!(has_room(&g, 1), "fixture: a second city fits on this land");
        assert!(keep(&mut g, 1), "one city where live RHAI has ten");
        assert!(g.cities[&city].queue.first().is_some_and(is_settler));
        assert_eq!(settlers_out(&g, 1), 1, "the Settler in the queue counts");
        assert!(!keep(&mut g, 1), "one at a time");
    }

    #[test]
    fn a_chair_with_a_settler_on_the_board_trains_no_other() {
        let mut g = chair(60);
        let city = g.player_city_ids(1)[0];
        let before = g.cities[&city].queue.clone();
        let home = g.cities[&city].pos;
        g.spawn_unit("settler", 1, home);
        assert_eq!(settlers_out(&g, 1), 1);
        assert!(!keep(&mut g, 1));
        assert_eq!(g.cities[&city].queue, before);
    }

    #[test]
    fn a_chair_with_no_room_trains_none() {
        let mut g = chair(60);
        let city = g.player_city_ids(1)[0];
        // Every free tile goes inside the borders of seat 0's city.
        let settler = g
            .player_unit_ids(0)
            .into_iter()
            .find(|uid| g.units[uid].kind == "settler")
            .expect("fixture: seat 0's settler");
        g.current = 0;
        g.apply(0, &Action::FoundCity { unit: settler })
            .expect("fixture: seat 0's city");
        g.current = 1;
        let theirs = g.player_city_ids(0)[0];
        let free: Vec<crate::Pos> = g
            .map
            .tiles
            .iter()
            .filter(|(_, tile)| tile.owner_city.is_none())
            .map(|(pos, _)| *pos)
            .collect();
        for pos in free {
            g.map.tiles.get_mut(&pos).unwrap().owner_city = Some(theirs);
        }
        assert!(!has_room(&g, 1));
        assert!(!keep(&mut g, 1));
        assert!(!g.cities[&city].queue.first().is_some_and(is_settler));
    }

    #[test]
    fn a_chair_at_the_curve_is_left_alone() {
        let mut g = chair(1);
        let city = g.player_city_ids(1)[0];
        let before = g.cities[&city].queue.clone();
        // Live RHAI has four in a duel by turn 13; give the chair three more.
        let mut sites: Vec<crate::Pos> = g
            .map
            .tiles
            .iter()
            .filter(|(_, tile)| g.terrain_allows_founding(tile))
            .map(|(pos, _)| *pos)
            .collect();
        sites.sort_unstable();
        for _ in 0..3 {
            let site = sites
                .iter()
                .copied()
                .find(|&pos| !g.within_city_range(pos))
                .expect("fixture: room for four cities");
            let settler = g.spawn_unit("settler", 1, site);
            g.apply(1, &Action::FoundCity { unit: settler })
                .expect("fixture: a city");
        }
        assert_eq!(g.player_city_ids(1).len(), 4);
        assert!(!keep(&mut g, 1));
        assert_eq!(g.cities[&city].queue, before);
    }

    #[test]
    fn a_city_that_trains_a_siege_unit_keeps_it() {
        let mut g = chair(60);
        let city = g.player_city_ids(1)[0];
        let gun = Item::Unit {
            unit: crate::name!("catapult"),
        };
        g.cities.get_mut(&city).unwrap().queue = vec![gun.clone()];
        assert!(!keep(&mut g, 1), "the siege train queued it this turn");
        assert_eq!(g.cities[&city].queue, vec![gun]);
        // Any other unit gives way: the army comes after the Settler.
        g.cities.get_mut(&city).unwrap().queue = vec![Item::Unit {
            unit: crate::name!("warrior"),
        }];
        assert!(keep(&mut g, 1));
        assert!(g.cities[&city].queue.first().is_some_and(is_settler));
    }

    #[test]
    fn a_city_that_builds_a_wonder_keeps_it() {
        let mut g = chair(60);
        let city = g.player_city_ids(1)[0];
        let wonder = g
            .rules
            .wonders
            .keys()
            .next()
            .copied()
            .expect("fixture: a wonder");
        let pos = g.cities[&city].pos;
        let building = Item::Wonder { wonder, pos };
        g.cities.get_mut(&city).unwrap().queue = vec![building.clone()];
        assert!(!keep(&mut g, 1), "the chair's one city is on a wonder");
        assert_eq!(g.cities[&city].queue, vec![building]);
    }

    #[test]
    fn only_a_deity_game_of_four_or_more_at_online_speed_follows() {
        let mut g = Game::new_full(4, 40, 30, 44_800_101, 250, 0, false);
        g.difficulty = "deity".into();
        g.speed = "online".into();
        assert!(follows(&g));
        g.speed = "standard".into();
        assert!(
            !follows(&g),
            "the curve and the era clock are in Online turns"
        );
        g.speed = "online".into();
        g.difficulty = "immortal".into();
        assert!(!follows(&g), "read at Deity");
        let mut duel = Game::new_full(2, 40, 30, 44_800_101, 250, 0, false);
        duel.difficulty = "deity".into();
        duel.speed = "online".into();
        assert!(!follows(&duel), "a duel has its own curve");
        assert_eq!(live_count(&duel, 100), Some(16.3));
        g.difficulty = "deity".into();
        assert_eq!(live_count(&g, 100), Some(12.23));
    }

    #[test]
    fn a_duel_from_prince_up_at_online_speed_has_its_own_curve() {
        let mut g = Game::new_full(2, 40, 30, 44_800_101, 250, 0, false);
        g.speed = "online".into();
        for (level, at_80, at_150) in [
            ("prince", 6.9, 10.9),
            ("king", 7.7, 12.1),
            ("emperor", 11.1, 18.6),
            ("immortal", 11.9, 19.4),
            ("deity", 13.6, 21.9),
        ] {
            g.difficulty = level.into();
            assert_eq!(live_count(&g, 80), Some(at_80), "{level}");
            assert_eq!(live_count(&g, 150), Some(at_150), "{level}");
            let rising = (1..250).all(|turn| live_count(&g, turn + 1) >= live_count(&g, turn));
            assert!(rising, "{level}: a live rival never plans for fewer cities");
        }
        g.difficulty = "warlord".into();
        assert_eq!(live_count(&g, 80), None, "no duel below Prince was read");
        g.difficulty = "king".into();
        g.speed = "standard".into();
        assert_eq!(live_count(&g, 80), None, "the curve is in Online turns");
        let mut four = Game::new_full(4, 40, 30, 44_800_101, 250, 0, false);
        four.speed = "online".into();
        four.difficulty = "king".into();
        assert_eq!(live_count(&four, 80), None, "read at Deity among more");
    }

    #[test]
    fn an_emperor_game_of_four_or_more_at_quick_speed_has_the_filmed_curve() {
        let mut g = Game::new_full(6, 60, 38, 44_800_102, 330, 0, false);
        g.difficulty = "emperor".into();
        g.speed = "quick".into();
        assert!(filmed(&g) && !follows(&g));
        assert_eq!(live_count(&g, 1), Some(2.0));
        assert_eq!(live_count(&g, 150), Some(12.4));
        assert_eq!(live_count(&g, 330), Some(18.1), "flat after the last point");
        for (difficulty, speed) in [("deity", "quick"), ("emperor", "online")] {
            g.difficulty = difficulty.into();
            g.speed = speed.into();
            assert!(!filmed(&g) && live_count(&g, 150).is_none());
        }
        let mut duel = chair(100);
        duel.difficulty = "emperor".into();
        duel.speed = "quick".into();
        assert!(!filmed(&duel));
    }

    #[test]
    fn a_filmed_games_chair_plans_for_the_cities_it_is_asked_for() {
        let mut g = Game::new_full(6, 60, 38, 44_800_102, 330, 0, false);
        g.difficulty = "emperor".into();
        g.speed = "quick".into();
        g.seed = 3;
        g.handicap_exempt = [0, 2, 4].into_iter().collect();
        // The middling chair: the mean itself, twelve turns ahead.
        g.turn = 68;
        assert_eq!(city_cap(&g, 3), Some(7), "6.9 cities on turn 80");
        g.turn = 113;
        assert_eq!(city_cap(&g, 3), Some(12), "15% over 10.6 on turn 125");
        g.difficulty = "immortal".into();
        assert_eq!(city_cap(&g, 3), None, "no live curve, no cap");
    }

    #[test]
    fn a_filmed_games_chairs_part_into_a_strong_a_middling_and_a_weak_one() {
        let mut g = Game::new_full(6, 60, 38, 44_800_102, 330, 0, false);
        g.handicap_exempt = [0, 2, 4].into_iter().collect();
        for (seed, order) in [(3, [1.4, 1.0, 0.6]), (4, [1.0, 0.6, 1.4])] {
            g.seed = seed;
            g.turn = 40;
            assert!([1, 3, 5].iter().all(|&pid| filmed_share(&g, pid) == 1.0));
            g.turn = 70;
            assert!((filmed_share(&g, 1) - (1.0 + order[0]) / 2.0).abs() < 1e-9);
            g.turn = 200;
            let shares = [1, 3, 5].map(|pid| filmed_share(&g, pid));
            assert!(shares
                .iter()
                .zip(order)
                .all(|(have, want)| (have - want).abs() < 1e-9));
        }
    }

    #[test]
    fn a_deity_games_chairs_keep_one_place_of_five_in_cities_and_in_army() {
        let mut g = Game::new_full(6, 60, 38, 44_800_103, 250, 0, false);
        g.difficulty = "deity".into();
        g.speed = "online".into();
        g.handicap_exempt = [0].into_iter().collect();
        assert!(follows(&g));
        for shares in [LIVE_SHARES, LIVE_ARMY_SHARES] {
            assert!((shares.iter().sum::<f64>() / 5.0 - 1.0).abs() < 1e-9);
            assert!(shares.windows(2).all(|pair| pair[0] < pair[1]));
        }
        for seed in 0..5_u64 {
            g.seed = seed;
            g.turn = 20;
            assert!((1..6).all(|pid| live_share(&g, pid) == 1.0), "alike so far");
            g.turn = 125;
            for pid in 1..6 {
                let place = (pid - 1 + seed as usize) % 5;
                assert!((live_share(&g, pid) - LIVE_SHARES[place]).abs() < 1e-9);
                assert!((live_army_share(&g, pid) - LIVE_ARMY_SHARES[place]).abs() < 1e-9);
                let cities = (live_cities(125 + LEAD) * LIVE_SHARES[place]).round() as usize;
                let weak = LIVE_SHARES[place] < 1.0;
                assert_eq!(city_cap(&g, pid), weak.then_some(cities));
            }
        }
    }

    #[test]
    fn a_game_without_a_curve_is_left_alone() {
        let mut g = chair(60);
        g.speed = "standard".into();
        let city = g.player_city_ids(1)[0];
        let before = g.cities[&city].queue.clone();
        assert!(!keep(&mut g, 1));
        assert_eq!(g.cities[&city].queue, before);
    }

    /// A tile of the chair's landmass a city may stand on, the first in map
    /// order.
    fn a_site(g: &Game) -> crate::Pos {
        let mut sites: Vec<crate::Pos> = open_sites(g, 1).into_iter().collect();
        sites.sort_unstable();
        *sites.first().expect("fixture: an open site")
    }

    #[test]
    fn a_settler_on_an_open_site_founds_there() {
        let mut g = chair(60);
        let site = a_site(&g);
        let settler = g.spawn_unit("settler", 1, site);
        assert_eq!(walk(&mut g, 1, 10), 1);
        assert!(!g.units.contains_key(&settler));
        assert_eq!(g.player_city_ids(1).len(), 2);
        assert!(g.cities.values().any(|city| city.pos == site));
        assert!(
            !open_sites(&g, 1).contains(&site),
            "a city stands there now"
        );
    }

    #[test]
    fn a_settler_at_home_walks_towards_the_nearest_site_turn_after_turn() {
        let mut g = chair(60);
        let home = g.cities[&g.player_city_ids(1)[0]].pos;
        let settler = g.spawn_unit("settler", 1, home);
        assert!(
            !open_sites(&g, 1).contains(&home),
            "a city's own tile is no site"
        );
        assert_eq!(walk(&mut g, 1, 10), 0, "not there in one turn");
        assert_ne!(g.units[&settler].pos, home);
        assert_eq!(
            g.units[&settler].moves_left, 0.0,
            "the chair's AI plays next and does not walk it back"
        );
        // The turns after: its moves come back, and it founds within a few.
        for _ in 0..12 {
            if !g.units.contains_key(&settler) {
                break;
            }
            g.units.get_mut(&settler).unwrap().moves_left = 2.0;
            walk(&mut g, 1, 10);
        }
        assert!(!g.units.contains_key(&settler), "it founded");
        assert_eq!(g.player_city_ids(1).len(), 2);
    }

    #[test]
    fn a_chair_short_of_the_curve_walks_its_settler_and_one_at_the_curve_does_not() {
        let mut g = chair(60);
        let home = g.cities[&g.player_city_ids(1)[0]].pos;
        let settler = g.spawn_unit("settler", 1, home);
        assert!(!keep(&mut g, 1), "a Settler is out: none is started");
        assert_ne!(
            g.units[&settler].pos, home,
            "one city where live RHAI has ten"
        );
        // Turn 1: live RHAI has four cities in a duel by turn 13, and so has this
        // chair.
        let mut g = chair(1);
        for _ in 0..3 {
            let site = a_site(&g);
            let founder = g.spawn_unit("settler", 1, site);
            g.apply(1, &Action::FoundCity { unit: founder })
                .expect("fixture: a city");
        }
        let home = g.cities[&g.player_city_ids(1)[0]].pos;
        let settler = g.spawn_unit("settler", 1, home);
        keep(&mut g, 1);
        assert_eq!(g.units[&settler].pos, home, "its Settler is its own");
    }

    #[test]
    fn a_settler_in_formation_is_parted_from_its_escort_and_walked() {
        let mut g = chair(60);
        let home = g.cities[&g.player_city_ids(1)[0]].pos;
        let settler = g.spawn_unit("settler", 1, home);
        let escort = g.spawn_unit("warrior", 1, home);
        g.apply(
            1,
            &Action::LinkUnits {
                unit: escort,
                with: settler,
            },
        )
        .expect("fixture: a formation");
        assert_eq!(g.units[&settler].linked_to, Some(escort));
        walk(&mut g, 1, 10);
        assert_ne!(g.units[&settler].pos, home, "a follower would have stood");
        assert_eq!(g.units[&settler].linked_to, None);
        assert_eq!(g.units[&escort].linked_to, None);
    }

    #[test]
    fn a_chair_with_no_city_founds_its_capital_itself() {
        let mut g = Game::new_full(2, 40, 30, 44_800_100, 250, 0, false);
        g.difficulty = "deity".into();
        g.speed = "online".into();
        g.current = 1;
        let settler = g
            .player_unit_ids(1)
            .into_iter()
            .find(|uid| g.units[uid].kind == "settler")
            .expect("fixture: a settler");
        let (pos, moves) = (g.units[&settler].pos, g.units[&settler].moves_left);
        assert!(open_sites(&g, 1).is_empty(), "no landmass is its own yet");
        assert_eq!(walk(&mut g, 1, 3), 0);
        assert_eq!(g.units[&settler].pos, pos);
        assert_eq!(g.units[&settler].moves_left, moves, "the AI's to play");
    }

    #[test]
    fn a_site_somebody_stands_on_or_another_settler_holds_is_not_headed_for() {
        let mut g = chair(60);
        let sites = open_sites(&g, 1);
        let home = g.cities[&g.player_city_ids(1)[0]].pos;
        let walker = g.spawn_unit("settler", 1, home);
        let before = free_sites(&g, 1, walker, &sites, &[]);
        let mut order: Vec<crate::Pos> = before.iter().copied().collect();
        order.sort_unstable();
        let (held, claimed) = (order[0], order[order.len() - 1]);
        g.spawn_unit("warrior", 0, held);
        let free = free_sites(&g, 1, walker, &sites, &raiders(&g, 1));
        assert!(!free.contains(&held), "a rival's soldier stands there");
        assert_eq!(free.len(), before.len() - 1, "and only there");
        // A Settler of the chair's own on a site founds there next turn: the
        // sites its city rules out are not worth the walk.
        g.spawn_unit("settler", 1, claimed);
        let free = free_sites(&g, 1, walker, &sites, &[]);
        assert!(!free.contains(&claimed));
        assert!(free.iter().all(|site| !g.founding_conflict(claimed, *site)));
        assert!(free.len() < before.len() - 1);
    }

    /// A barbarian soldier on `pos`.
    fn a_raider(g: &mut Game, pos: crate::Pos) -> u32 {
        let barbarians = g
            .players
            .iter()
            .position(|player| player.is_barbarian)
            .expect("fixture: the barbarians");
        g.spawn_unit("warrior", barbarians, pos)
    }

    #[test]
    fn a_settler_a_raider_can_reach_is_left_to_the_chair() {
        let mut g = chair(60);
        let home = g.cities[&g.player_city_ids(1)[0]].pos;
        let settler = g.spawn_unit("settler", 1, home);
        let sites = open_sites(&g, 1);
        let goals = free_sites(&g, 1, settler, &sites, &[]);
        let step = g
            .route_step_to_any(settler, &goals)
            .expect("fixture: a way to a site");
        let moves = g.units[&settler].moves_left;
        a_raider(&mut g, step);
        assert!(in_reach(&g, &raiders(&g, 1), home));
        assert_eq!(walk(&mut g, 1, 10), 0);
        assert_eq!(g.units[&settler].pos, home, "the pace keeps its hands off");
        assert_eq!(g.units[&settler].moves_left, moves, "the AI's to save");
    }

    #[test]
    fn a_site_in_a_raiders_reach_is_not_headed_for() {
        let mut g = chair(60);
        let sites = open_sites(&g, 1);
        let home = g.cities[&g.player_city_ids(1)[0]].pos;
        let walker = g.spawn_unit("settler", 1, home);
        let before = free_sites(&g, 1, walker, &sites, &[]);
        let mut order: Vec<crate::Pos> = before.iter().copied().collect();
        order.sort_unstable();
        let camp = order[order.len() - 1];
        a_raider(&mut g, camp);
        let free = free_sites(&g, 1, walker, &sites, &raiders(&g, 1));
        assert!(free.len() < before.len());
        assert!(free.iter().all(|site| g.wdist(*site, camp) > REACH));
        // A soldier of a player at peace with the chair is no raider.
        let peaceful = g.spawn_unit("warrior", 0, order[0]);
        assert!(!raiders(&g, 1).contains(&g.units[&peaceful].pos));
    }

    #[test]
    fn a_chair_that_reaches_the_curve_keeps_its_other_settlers() {
        let mut g = chair(60);
        let home = g.cities[&g.player_city_ids(1)[0]].pos;
        let site = a_site(&g);
        let first = g.spawn_unit("settler", 1, site);
        let second = g.spawn_unit("settler", 1, home);
        assert!(first < second, "fixture: the one on the site plays first");
        assert_eq!(walk(&mut g, 1, 2), 1, "two cities are what it wants");
        assert_eq!(g.units[&second].pos, home, "the second is its own again");
    }

    #[test]
    fn a_city_too_small_for_a_settler_trains_none() {
        let mut g = chair(60);
        let city = g.player_city_ids(1)[0];
        g.cities.get_mut(&city).unwrap().pop = 1;
        assert!(!keep(&mut g, 1));
        assert!(!g.cities[&city].queue.first().is_some_and(is_settler));
    }
}
