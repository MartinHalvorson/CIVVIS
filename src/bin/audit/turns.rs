//! What one player's turn did to the board, checked against the rules.
//!
//! `audit_turn` in the parent looks at the board once a round. A rule about who
//! may do what to whom leaves nothing on that board to see: a soldier that takes
//! a peaceful neighbour's Builder leaves a legal board behind it. It stood in
//! the engine until 2026-12-24 (#9171) and happened in 30 of 36 self-play
//! games. So this compares the board before and after each player's turn.
//!
//! `take_turn` also closes the turn: the next player's upkeep has run when it
//! returns, and after the last player so have the world's own systems (storms,
//! barbarians, Congress). What those can explain is not charged to the player.
use std::collections::{BTreeMap, BTreeSet, HashSet};

use civvis::game::{Action, Game, Unit};
use civvis::name::Name;
use civvis::name_set::NameSet;
use civvis::Pos;

use super::pieces::audit_pieces;
use super::Findings;

struct UnitBefore {
    owner: usize,
    kind: Name,
    pos: Pos,
    hp: i32,
    /// The city-state it was on loan from.
    levied_from: Option<usize>,
}

/// The parts of the board a turn is held to, as they stood before it.
pub(super) struct Before {
    pub(super) pid: usize,
    pub(super) turn: u32,
    wars: BTreeSet<usize>,
    units: BTreeMap<u32, UnitBefore>,
    /// Owner and hit points of every city.
    cities: BTreeMap<u32, (usize, i32)>,
    pub(super) population: BTreeMap<u32, i32>,
    centres: BTreeMap<Pos, String>,
    /// Whose land each tile was, and who let this player in. Borders grow, and
    /// leave lapses, after the player has moved.
    land: BTreeMap<Pos, usize>,
    open: BTreeSet<usize>,
    /// A player that was a city-state's Suzerain for part of the turn may have
    /// moved in then.
    suzerains: BTreeMap<usize, Option<usize>>,
    /// Orders given so far, to tell this turn's from the rest.
    orders: usize,
    /// The strategic resources every player holds, and the cap of each.
    stockpiles: Vec<(BTreeMap<Name, f64>, f64)>,
    /// What each city's queue has taken out of a stockpile, by order.
    committed: BTreeMap<(u32, String), f64>,
    techs: NameSet,
    civics: NameSet,
    /// Specialty Districts in each of the player's cities.
    specialty: BTreeMap<u32, usize>,
    routes: i64,
    capacity: i64,
    pub(super) spies: usize,
    accidents: i64,
}

/// Nuclear accidents so far, anybody's. One hurts whoever stands near.
fn accidents(g: &Game) -> i64 {
    let counters = g.players.iter().flat_map(|player| player.counters.iter());
    counters
        .filter(|(key, _)| key.starts_with("reactor_accident:"))
        .map(|(_, count)| *count)
        .sum()
}

fn suzerains(g: &Game) -> BTreeMap<usize, Option<usize>> {
    let city_states = g.players.iter().filter(|player| player.is_city_state());
    city_states
        .map(|player| (player.id, g.suzerain_of(player.id)))
        .collect()
}

fn enemies(g: &Game, pid: usize) -> BTreeSet<usize> {
    (0..g.players.len())
        .filter(|other| *other != pid && g.is_at_war(pid, *other))
        .collect()
}

impl Before {
    /// Whose a unit was before this turn, and where it stood.
    pub(super) fn unit(&self, id: u32) -> Option<(usize, Pos)> {
        self.units.get(&id).map(|unit| (unit.owner, unit.pos))
    }

    pub(super) fn read(g: &Game, pid: usize) -> Self {
        Before {
            pid,
            turn: g.turn,
            wars: enemies(g, pid),
            units: g
                .units
                .iter()
                .map(|(id, unit)| {
                    let was = UnitBefore {
                        owner: unit.owner,
                        kind: unit.kind,
                        pos: unit.pos,
                        hp: unit.hp,
                        levied_from: unit.levied_from,
                    };
                    (*id, was)
                })
                .collect(),
            cities: g
                .cities
                .iter()
                .map(|(id, city)| (*id, (city.owner, city.hp)))
                .collect(),
            population: g.cities.iter().map(|(id, city)| (*id, city.pop)).collect(),
            centres: g
                .cities
                .values()
                .map(|city| (city.pos, city.name.clone()))
                .collect(),
            land: g
                .cities
                .values()
                .flat_map(|city| city.owned_tiles.iter().map(|pos| (*pos, city.owner)))
                .collect(),
            open: (0..g.players.len())
                .filter(|host| g.has_open_borders(pid, *host))
                .collect(),
            suzerains: suzerains(g),
            orders: g.log.len(),
            stockpiles: (g.players.iter())
                .map(|player| {
                    let cap = g.strategic_stockpile_capacity(player.id);
                    (player.strategic_resources.clone(), cap)
                })
                .collect(),
            committed: committed(g),
            techs: g.players[pid].techs.clone(),
            civics: g.players[pid].civics.clone(),
            specialty: g
                .player_city_ids(pid)
                .into_iter()
                .map(|id| (id, g.city_specialty_district_count(&g.cities[&id])))
                .collect(),
            routes: g.active_routes(pid),
            capacity: g.trade_capacity(pid),
            spies: g.spy_agents(pid),
            accidents: accidents(g),
        }
    }

    /// Whose land `pos` was, if anyone's.
    pub(super) fn landowner(&self, pos: Pos) -> Option<usize> {
        self.land.get(&pos).copied()
    }

    /// Where `owner`'s unit stood when the turn began.
    pub(super) fn position_of(&self, id: u32, owner: usize) -> Option<Pos> {
        self.units
            .get(&id)
            .filter(|was| was.owner == owner)
            .map(|was| was.pos)
    }

    /// The tiles the player ordered its unit `id` to, one after another.
    pub(super) fn steps_of(&self, g: &Game, id: u32) -> Vec<Pos> {
        let orders = g.log.since(self.orders);
        orders
            .filter_map(|(seat, order)| match order {
                Action::Move { unit, to } if *seat == self.pid && *unit == id => Some(*to),
                _ => None,
            })
            .collect()
    }

    /// Every tile its unit `id` came over this turn, also those that one order for a whole
    /// walk does not name.
    pub(super) fn ground_walked(&self, g: &Game, id: u32) -> Vec<Pos> {
        let trails = g.chronicle.unit_move_trails.iter();
        let walks = trails.filter(|trail| trail.unit == id && trail.turn == self.turn);
        let mut ground = self.steps_of(g, id);
        ground.extend(walks.flat_map(|trail| trail.path.iter().copied()));
        ground
    }
}

/// Reports each standing fault once, not once for every turn it stands.
#[derive(Default)]
pub(super) struct Reported(HashSet<(&'static str, String)>);

impl Reported {
    /// Whether the game has not shown this before.
    fn first_seen(&mut self, key: &'static str, which: impl Into<String>) -> bool {
        self.0.insert((key, which.into()))
    }

    pub(super) fn violation(
        &mut self,
        found: &mut Findings,
        key: &'static str,
        which: impl Into<String>,
        detail: impl Into<String>,
    ) {
        if self.0.insert((key, which.into())) {
            found.violation(key, detail);
        }
    }
}

/// Whether the player has the wonder in one of its cities.
fn holds(g: &Game, pid: usize, wonder: &str) -> bool {
    let mut own = g.cities.values().filter(|city| city.owner == pid);
    own.any(|city| city.wonders.keys().any(|built| built.as_str() == wonder))
}

fn is_religious(g: &Game, kind: Name) -> bool {
    g.rules.units[kind].class == "religious"
}

/// A Levy hands a city-state's soldiers over and back without a war. They go home in the
/// moment another player wins the city-state, who may levy them again in the same turn.
fn is_levy(g: &Game, was: &UnitBefore, unit: &Unit) -> bool {
    let minor = |owner: usize| g.players[owner].is_minor;
    let hired_anew = was.levied_from.is_some() && was.levied_from == unit.levied_from;
    g.rules.units[was.kind].class == "military"
        && (minor(was.owner) || minor(unit.owner) || hired_anew)
}

/// Holds the turn `before.pid` has just played to the rules.
pub(super) fn audit_player_turn(
    g: &Game,
    before: &Before,
    reported: &mut Reported,
    found: &mut Findings,
) {
    let pid = before.pid;
    let civ = &g.players[pid].civ;
    let turn = before.turn;
    // The player whose upkeep closed this call, and whether the world's own
    // systems ran in it, or a reactor blew.
    let next = g.current;
    let world_ran = g.turn != before.turn || accidents(g) != before.accidents;
    // A city-state is at war with whom its Suzerain is. One that changed hands during the turn
    // may have been led by an enemy in between and be at peace at both ends: on 20270101112
    // Amani left Nazca, a rival at war with the player led it from then on, the player killed
    // its Musketman, and by the end of the turn nobody led it.
    let now = suzerains(g);
    let at_peace = |other: usize| {
        other != pid
            && !before.wars.contains(&other)
            && !g.is_at_war(pid, other)
            && g.players[other].alive
            && before.suzerains.get(&other) == now.get(&other)
    };
    // The next player's upkeep closed this call. It touches that player's own
    // units, and Gran Colombia's Ribas, retired there, those of its enemies.
    let upkeep_could = |owner: usize| owner == next || g.is_at_war(next, owner);
    // A levied soldier may have gone home before that, so its city-state's upkeep may
    // have hurt it, or dismissed it for want of Gold.
    let upkeep_could_reach =
        |was: &UnitBefore| upkeep_could(was.owner) || was.levied_from.is_some_and(upkeep_could);

    for (id, was) in &before.units {
        // Theological combat is legal at peace.
        if was.owner == pid || !at_peace(was.owner) || is_religious(g, was.kind) {
            continue;
        }
        let victim = &g.players[was.owner].civ;
        match g.units.get(id) {
            Some(unit) if unit.owner != was.owner => {
                // The taker need not be the player who acted: Free Cities, at war
                // with everyone, may take one in the upkeep that follows.
                if !g.is_at_war(was.owner, unit.owner) && !is_levy(g, was, unit) {
                    found.violation(
                        "a unit changed hands at peace",
                        format!(
                            "t{turn} {civ}: {} {id} of {victim} now belongs to {}",
                            was.kind, g.players[unit.owner].civ
                        ),
                    );
                }
            }
            Some(unit) if unit.hp < was.hp && !world_ran && !upkeep_could_reach(was) => found
                .violation(
                    "a unit was hurt at peace",
                    format!(
                        "t{turn} {civ}: {} {id} of {victim} went from {} to {} HP",
                        was.kind, was.hp, unit.hp
                    ),
                ),
            None if !world_ran && !upkeep_could_reach(was) => found.violation(
                "a unit was lost at peace",
                format!(
                    "t{turn} {civ}: {} {id} of {victim} at {:?}",
                    was.kind, was.pos
                ),
            ),
            _ => {}
        }
    }
    for (id, (owner, hp)) in &before.cities {
        if *owner == pid || !at_peace(*owner) || world_ran || *owner == next {
            continue;
        }
        let Some(city) = g.cities.get(id) else {
            found.violation(
                "a city was lost at peace",
                format!("t{turn} {civ}: city {id} of {}", g.players[*owner].civ),
            );
            continue;
        };
        if city.hp < *hp {
            found.violation(
                "a city was hurt at peace",
                format!(
                    "t{turn} {civ}: {} went from {hp} to {} HP",
                    city.name, city.hp
                ),
            );
        }
    }

    audit_moves(g, before, found);
    audit_growth(g, before, found);
    audit_holdings(g, before, reported, found);
    audit_board(g, before, reported, found);
    audit_pieces(g, before, reported, found);
    super::standing::audit_standing(g, before, reported, found);
}

/// Where the player's own units ended up.
fn audit_moves(g: &Game, before: &Before, found: &mut Findings) {
    let pid = before.pid;
    let now = suzerains(g);
    // The Envoys sent this turn may have made the player Suzerain until a rival's
    // turn, or its Spy's Fabricate Scandal, took that away again.
    let sent: BTreeSet<usize> = g
        .log
        .since(before.orders)
        .filter_map(|(seat, order)| match order {
            Action::SendEnvoy { player } if *seat == pid => Some(*player),
            _ => None,
        })
        .collect();
    for id in g.player_unit_ids(pid) {
        let unit = &g.units[&id];
        let Some(was) = before.units.get(&id).filter(|was| was.owner == pid) else {
            continue;
        };
        if was.pos == unit.pos {
            continue;
        }
        let owner_at = |pos: Pos| {
            g.map
                .get(pos)
                .and_then(|tile| tile.owner_city)
                .and_then(|city| g.cities.get(&city))
                .map(|city| city.owner)
        };
        let Some(host) = owner_at(unit.pos) else {
            continue;
        };
        // Religious units, Traders and Rock Bands cross any border, Archaeologists
        // with the Terracotta Army behind them, and a melee attacker follows its
        // victim in: a live Horseman did on turn 112 of
        // civvis-t12-20261222T080057Z. It is the one clean case in 600 logs.
        if host == pid
            || owner_at(was.pos) == Some(host)
            || is_religious(g, unit.kind)
            || unit.kind == "trader"
            || unit.kind == "rock_band"
            || (unit.kind == "archaeologist" && holds(g, pid, "terracotta_army"))
            || before.wars.contains(&host)
            || g.is_at_war(pid, host)
            || before.open.contains(&host)
            || g.has_open_borders(pid, host)
            || before.suzerains.get(&host) != now.get(&host)
            || sent.contains(&host)
            || before.land.get(&unit.pos) != Some(&host)
            || before
                .units
                .values()
                .any(|other| other.pos == unit.pos && before.wars.contains(&other.owner))
        {
            continue;
        }
        found.violation(
            "a unit entered closed borders at peace",
            format!(
                "t{} {}: {} {id} from {:?} to {:?} in {}",
                before.turn, g.players[pid].civ, unit.kind, was.pos, unit.pos, g.players[host].civ
            ),
        );
    }
}

/// Limits that bind when something is added. Losing Population or a card later
/// may leave a player over one, which the game allows.
fn audit_growth(g: &Game, before: &Before, found: &mut Findings) {
    let pid = before.pid;
    let civ = &g.players[pid].civ;
    let routes = g.active_routes(pid);
    // Reyna takes her routes along when she moves on, after the Trader has set out.
    let capacity = g.trade_capacity(pid).max(before.capacity);
    if routes > before.routes && routes > capacity {
        found.violation(
            "a Trade Route started above capacity",
            format!(
                "t{} {civ}: {routes} routes, {capacity} allowed",
                before.turn
            ),
        );
    }
    for (id, had) in &before.specialty {
        let Some(city) = g.cities.get(id).filter(|city| city.owner == pid) else {
            continue;
        };
        let has = g.city_specialty_district_count(city);
        // Reyna's Contractor and Moksha's Divine Architect buy more at once.
        let orders = g.log.since(before.orders);
        let bought = orders
            .filter(|(seat, order)| {
                *seat == pid && matches!(order, Action::BuyDistrict { city, .. } if city == id)
            })
            .count();
        if has > had + 1 + bought {
            found.violation(
                "a city gained two specialty Districts in one turn",
                format!("t{} {civ}: {} {had} to {has}", before.turn, city.name),
            );
        }
    }
}

fn committed(g: &Game) -> BTreeMap<(u32, String), f64> {
    let orders = g.cities.values().flat_map(|city| {
        let taken = city.strategic_resource_commitments.iter();
        taken.map(|(order, amount)| ((city.id, order.clone()), *amount))
    });
    orders.collect()
}

/// What the player holds at the end of its turn.
fn audit_holdings(g: &Game, before: &Before, reported: &mut Reported, found: &mut Findings) {
    let (pid, turn) = (before.pid, before.turn);
    let player = &g.players[pid];
    if player.is_barbarian || !player.alive {
        return;
    }
    let civ = &player.civ;
    let who = pid.to_string();
    for (what, amount) in [
        ("Faith below zero", player.faith),
        ("Diplomatic Favor below zero", player.diplomatic_favor),
        ("envoys below zero", player.envoys_free as f64),
    ] {
        if amount < -1e-6 {
            reported.violation(
                found,
                what,
                who.as_str(),
                format!("t{turn} {civ}: {amount}"),
            );
        }
    }
    // Deals, villages and refunds can overfill a stockpile until the next
    // income. A victory can end play before that income runs (20261228041).
    // A lost Encampment can also lower the cap just after income, and a unit
    // that grew obsolete in the queue gives its resource back after it.
    let next = &g.players[g.current];
    if next.is_major() {
        let now = committed(g);
        let left = |order| now.get(order).copied().unwrap_or(0.0);
        let mut returned = 0.0;
        for (order, taken) in &before.committed {
            if g.cities.get(&order.0).is_some_and(|c| c.owner == next.id) {
                returned += (taken - left(order)).max(0.0);
            }
        }
        let (stock, cap) = &before.stockpiles[next.id];
        let cap = cap.max(g.strategic_stockpile_capacity(next.id));
        for (resource, held) in &next.strategic_resources {
            let had = stock.get(resource);
            let had = had.copied().unwrap_or(0.0);
            let most = cap + returned + 1e-6;
            if *held < -1e-6 || (!g.is_finished() && held.min(had) > most) {
                reported.violation(
                    found,
                    "strategic stockpile out of range",
                    format!("{} {resource}", next.id),
                    format!(
                        "t{turn} {}: {held} {resource}, capacity {cap}, had {had}",
                        next.civ
                    ),
                );
            }
        }
    }
    if !player.is_minor {
        let slots = g.gov_slots(pid);
        let room = slots.military + slots.economic + slots.diplomatic + slots.wildcard;
        if player.policies.len() as i64 > room {
            reported.violation(
                found,
                "more policy cards than slots",
                format!("{pid} {:?}", player.government),
                format!(
                    "t{turn} {civ}: {} cards, {room} slots in {:?}: {:?}",
                    player.policies.len(),
                    player.government,
                    player.policies
                ),
            );
        }
        if player.governor_titles_spent > g.governor_titles(pid) {
            reported.violation(
                found,
                "more Governor Titles spent than earned",
                who.as_str(),
                format!(
                    "t{turn} {civ}: {} spent, {} earned",
                    player.governor_titles_spent,
                    g.governor_titles(pid)
                ),
            );
        }
        let mut seats = BTreeMap::new();
        for (name, governor) in player.governor_roster.iter() {
            let Some(city) = governor.city else { continue };
            if let Some(other) = seats.insert(city, name.to_string()) {
                reported.violation(
                    found,
                    "two Governors of one player in one city",
                    format!("{pid} {city}"),
                    format!("t{turn} {civ}: {name} and {other} in city {city}"),
                );
            }
        }
    }
    // Babylon's Eurekas teach the whole technology, and a Great Person may
    // teach one by name (Zhang Heng); neither asks for the prerequisites.
    let taught = |name: &Name| {
        player.civ == "Babylon"
            || g.rules.great_people.values().any(|person| {
                person.boost_targets.as_ref().is_some_and(|targets| {
                    targets.grant_if_boosted && targets.technologies.contains(name)
                })
            })
    };
    for (known, had, tree, what) in [
        (
            &player.techs,
            &before.techs,
            &g.rules.techs,
            "a technology without its prerequisite",
        ),
        (
            &player.civics,
            &before.civics,
            &g.rules.civics,
            "a civic without its prerequisite",
        ),
    ] {
        for name in known.difference(had).filter(|name| !taught(name)) {
            for needed in &tree[*name].requires {
                if !known.contains(needed) {
                    found.violation(what, format!("t{turn} {civ}: {name} without {needed}"));
                }
            }
        }
    }
    for (other, until) in player.friends_until.iter() {
        if *until > g.turn && g.is_at_war(pid, *other) {
            reported.violation(
                found,
                "declared friends at war",
                format!("{pid} {other}"),
                format!("t{turn} {civ} and {}", g.players[*other].civ),
            );
        }
    }
    for (other, alliance) in player.alliances.iter() {
        if alliance.ends > g.turn && g.is_at_war(pid, *other) {
            reported.violation(
                found,
                "allies at war",
                format!("{pid} {other}"),
                format!("t{turn} {civ} and {}", g.players[*other].civ),
            );
        }
    }
}

fn is_air(g: &Game, unit: &Unit) -> bool {
    g.rules.units[unit.kind].domain.as_deref() == Some("air")
}

/// What no order may leave behind, whoever gave it.
fn audit_board(g: &Game, before: &Before, reported: &mut Reported, found: &mut Findings) {
    let turn = before.turn;
    let acting = &g.players[before.pid].civ;
    let mut standing: BTreeMap<Pos, Vec<u32>> = BTreeMap::new();
    for (id, unit) in &g.units {
        standing.entry(unit.pos).or_default().push(*id);
        let Some(tile) = g.map.get(unit.pos) else {
            continue;
        };
        let sea = g.rules.units[unit.kind].domain.as_deref() == Some("sea");
        // A ship passes a Canal, and the Panama Canal, which is a Wonder.
        if sea
            && !g.rules.is_water(tile)
            && g.city_at(unit.pos).is_none()
            && tile.district.is_none()
            && tile.wonder.is_none()
        {
            reported.violation(
                found,
                "a ship on dry land",
                id.to_string(),
                format!(
                    "t{turn} after {acting}: {} {id} of {} at {:?}, was {:?} at {:?}",
                    unit.kind,
                    g.players[unit.owner].civ,
                    unit.pos,
                    before.centres.get(&unit.pos),
                    before
                        .units
                        .get(id)
                        .map(|was| (was.pos, &g.players[was.owner].civ)),
                ),
            );
        }
    }
    for (pos, ids) in standing {
        for (at, a) in ids.iter().enumerate() {
            for b in &ids[at + 1..] {
                let (one, two) = (&g.units[a], &g.units[b]);
                // A Trader is on its route and holds no tile (#9171).
                let trader = one.kind == "trader" || two.kind == "trader";
                let (key, clash) = if one.owner == two.owner {
                    ("two of one player's units in one layer of a tile", !trader)
                } else {
                    let faith = is_religious(g, one.kind) != is_religious(g, two.kind);
                    // Judged when it forms, not each turn after. A levied unit
                    // stays where it stood, be it on a Builder of its
                    // city-state's, as a live levy showed, and it goes back
                    // where it stands.
                    let stood = |id: &u32, unit: &Unit| {
                        before.units.get(id).is_some_and(|was| {
                            was.pos == pos && (was.owner == unit.owner || is_levy(g, was, unit))
                        })
                    };
                    let formed = !stood(a, one) || !stood(b, two);
                    // Civilians stay in a city that changes hands, whoever's they are
                    // (docs/FIDELITY.md), and the conqueror walks in.
                    let civilian = |unit: &Unit| g.rules.units[unit.kind].class == "civilian";
                    let taken = (civilian(one) || civilian(two))
                        && (g.city_at(pos)).is_some_and(|city| {
                            let was = before.cities.get(&city);
                            was.is_some_and(|was| was.0 != g.cities[&city].owner)
                        });
                    (
                        "two players' units share a tile",
                        !trader && !faith && formed && !taken,
                    )
                };
                let layered = one.owner != two.owner || g.units_share_stacking_layer(*a, *b);
                if clash && layered && !is_air(g, one) && !is_air(g, two) {
                    reported.violation(
                        found,
                        key,
                        format!("{a} {b}"),
                        format!(
                            "t{turn} after {acting}: {} {a} of {} and {} {b} of {} at {pos:?}, were at {:?} and {:?}",
                            one.kind,
                            g.players[one.owner].civ,
                            two.kind,
                            g.players[two.owner].civ,
                            before.units.get(a).map(|was| was.pos),
                            before.units.get(b).map(|was| was.pos),
                        ),
                    );
                }
            }
        }
    }

    let mut wonders: BTreeMap<Name, u32> = BTreeMap::new();
    let mut claimed: BTreeMap<Pos, u32> = BTreeMap::new();
    let cities: Vec<_> = g.cities.values().collect();
    for (at, city) in cities.iter().enumerate() {
        for other in &cities[at + 1..] {
            // Three tiles are enough with water between the two shores. Judged when the
            // second city stands, not each turn after: land that comes out of the melting
            // ice may join the shores later, as on turn 236 of 20270102164.
            let apart = g.wdist(city.pos, other.pos);
            if apart <= 3
                && reported.first_seen("neighbouring cities", format!("{} {}", city.id, other.id))
                && g.founding_conflict(city.pos, other.pos)
            {
                reported.violation(
                    found,
                    "two cities closer than they may be founded",
                    format!("{} {}", city.id, other.id),
                    format!("t{turn} {} and {}: {apart}", city.name, other.name),
                );
            }
        }
        for pos in &city.owned_tiles {
            if let Some(other) = claimed.insert(*pos, city.id) {
                reported.violation(
                    found,
                    "a tile owned twice",
                    format!("{pos:?}"),
                    format!("t{turn} {pos:?}: city {other} and city {}", city.id),
                );
            }
            let named = g.map.get(*pos).and_then(|tile| tile.owner_city);
            if named != Some(city.id) {
                reported.violation(
                    found,
                    "a city lists a tile the map gives to another",
                    format!("{pos:?} {}", city.id),
                    format!(
                        "t{turn} {pos:?}: {} lists it, the map says {named:?}",
                        city.name
                    ),
                );
            }
        }
        for wonder in city.wonders.keys() {
            if let Some(other) = wonders.insert(*wonder, city.id) {
                reported.violation(
                    found,
                    "a World Wonder stands twice",
                    wonder.to_string(),
                    format!("t{turn} {wonder}: city {other} and city {}", city.id),
                );
            }
        }
        for (district, pos) in &city.districts {
            let Some(tile) = g.map.get(*pos) else {
                continue;
            };
            let fault = if tile.owner_city != Some(city.id) {
                "a District on a tile its city does not own"
            } else if tile.district != Some(*district) && *pos != city.pos {
                "a District the map does not show"
            } else if tile.improvement.is_some() {
                "an improvement under a District"
            } else {
                continue;
            };
            reported.violation(
                found,
                fault,
                format!("{pos:?}"),
                format!(
                    "t{turn} {district} of {} at {pos:?}: map shows {:?}, {:?}, city {:?}",
                    city.name, tile.district, tile.improvement, tile.owner_city
                ),
            );
        }
        for building in &city.buildings {
            let Some(home) = g.rules.buildings[*building].district else {
                continue;
            };
            if home != "city_center" && !g.city_has_district_family(city, home) {
                reported.violation(
                    found,
                    "a building without its District",
                    format!("{} {building}", city.id),
                    format!("t{turn} {building} in {} needs {home}", city.name),
                );
            }
        }
    }
    for route in &g.routes {
        let (Some(from), Some(to)) = (g.cities.get(&route.origin), g.cities.get(&route.dest))
        else {
            reported.violation(
                found,
                "a Trade Route to or from a city that is gone",
                format!("{} {} {}", route.owner, route.origin, route.dest),
                format!("t{turn} {} to {}", route.origin, route.dest),
            );
            continue;
        };
        // The game stops on the winning blow, before the routes of its war end.
        if g.is_finished() {
            continue;
        }
        if from.owner != route.owner || g.is_at_war(route.owner, to.owner) {
            reported.violation(
                found,
                "a Trade Route from a lost city or to an enemy",
                format!("{} {} {}", route.owner, route.origin, route.dest),
                format!(
                    "t{turn} {}: {} to {} of {}",
                    g.players[route.owner].civ, from.name, to.name, g.players[to.owner].civ
                ),
            );
        }
    }
    let mut people: BTreeMap<&String, usize> = BTreeMap::new();
    let mut beliefs: BTreeMap<String, usize> = BTreeMap::new();
    for player in &g.players {
        for person in &player.great_people {
            if let Some(other) = people.insert(person, player.id) {
                reported.violation(
                    found,
                    "a Great Person recruited twice",
                    person.as_str(),
                    format!(
                        "t{turn} {person}: {} and {}",
                        g.players[other].civ, player.civ
                    ),
                );
            }
        }
        let held = player
            .religion_beliefs
            .iter()
            .map(|belief| belief.to_string());
        for belief in held.chain(player.pantheon.clone()) {
            if let Some(other) = beliefs.insert(belief.clone(), player.id) {
                reported.violation(
                    found,
                    "a belief taken twice",
                    belief.as_str(),
                    format!(
                        "t{turn} {belief}: {} and {}",
                        g.players[other].civ, player.civ
                    ),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use civvis::game::{Action, Game, GameOptions, TradeRoute};
    use civvis::name::Name;

    use super::{audit_player_turn, Before, Findings, Reported};

    /// A two-player board with a Builder of player 1 on it, and player 0 to act.
    fn board() -> (Game, u32) {
        let g = Game::new_with(GameOptions::new(2, 24, 16, 6_106, 250, 0));
        let theirs = g.player_unit_ids(1)[0];
        (g, theirs)
    }

    fn violations(g: &Game, before: &Before) -> Vec<String> {
        let mut found = Findings::default();
        audit_player_turn(g, before, &mut Reported::default(), &mut found);
        found.violations.into_keys().collect()
    }

    #[test]
    fn a_quiet_turn_breaks_no_rule() {
        let (g, _) = board();
        assert!(violations(&g, &Before::read(&g, 0)).is_empty());
    }

    #[test]
    fn a_route_may_fill_a_place_that_is_lost_later_in_the_turn() {
        let fault = "a Trade Route started above capacity".to_string();
        for (first, last, over) in [(1, 1, false), (1, 0, false), (0, 1, false), (0, 0, true)] {
            let (mut g, _) = board();
            let settler = (g.player_unit_ids(0).into_iter())
                .find(|id| g.units[id].kind == "settler")
                .expect("a Settler to begin with");
            g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
            let city = g.player_city_ids(0)[0];
            g.observed_trade_capacity = Arc::new([(0, first)].into());
            let before = Before::read(&g, 0);
            g.routes.push(TradeRoute {
                origin: city,
                dest: city,
                owner: 0,
                ends: 99,
            });
            g.observed_trade_capacity = Arc::new([(0, last)].into());
            let found = violations(&g, &before).contains(&fault);
            assert_eq!(found, over, "{first} places, then {last}");
        }
    }

    #[test]
    fn a_levied_unit_may_share_a_tile_with_its_city_states_units() {
        let shared = "two players' units share a tile".to_string();
        let (mut g, theirs) = board();
        let mut units = g.player_unit_ids(0).into_iter();
        let ours = units
            .find(|id| g.units[id].kind == "warrior")
            .expect("a Warrior to begin with");
        let pos = g.units[&theirs].pos;
        // Walking onto a Settler of another player's is an error.
        let before = Before::read(&g, 0);
        g.units.get_mut(&ours).unwrap().pos = pos;
        assert!(violations(&g, &before).contains(&shared));
        // The Warrior its city-state had there may be levied, and go back.
        g.players[1].is_minor = true;
        for (from, to) in [(1, 0), (0, 1)] {
            g.units.get_mut(&ours).unwrap().owner = from;
            let before = Before::read(&g, 0);
            g.units.get_mut(&ours).unwrap().owner = to;
            assert!(!violations(&g, &before).contains(&shared));
        }
    }

    #[test]
    fn an_army_may_be_levied_from_one_suzerain_to_the_next_in_a_turn() {
        for (before_it, after_it, legal) in [(1, 1, true), (1, 2, false)] {
            let mut g = Game::new_with(GameOptions::new(3, 24, 16, 6_106, 250, 0));
            let warrior = (g.player_unit_ids(2).into_iter())
                .find(|id| g.units[id].kind == "warrior")
                .expect("a Warrior to begin with");
            g.units.get_mut(&warrior).unwrap().levied_from = Some(before_it);
            let before = Before::read(&g, 0);
            let unit = g.units.get_mut(&warrior).unwrap();
            (unit.owner, unit.levied_from) = (0, Some(after_it));
            assert_eq!(violations(&g, &before).is_empty(), legal);
        }
    }

    #[test]
    fn land_may_join_two_cities_that_were_founded_across_water() {
        let fault = "two cities closer than they may be founded".to_string();
        for water_at_first in [true, false] {
            let (mut g, _) = board();
            let settler = (g.player_unit_ids(0).into_iter())
                .find(|id| g.units[id].kind == "settler")
                .expect("a Settler to begin with");
            let home = g.units[&settler].pos;
            let island = (g.map.tiles.keys().copied())
                .find(|pos| g.wdist(home, *pos) == 3)
                .expect("a tile three away");
            for tile in g.map.tiles.values_mut() {
                let shore = tile.pos == home || tile.pos == island;
                let ground = if shore { "plains" } else { "coast" };
                (tile.terrain, tile.feature) = (Name::new(ground), None);
            }
            g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
            let settler = g.spawn_unit("settler", 0, island);
            g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
            let mut reported = Reported::default();
            let mut found = Findings::default();
            if water_at_first {
                audit_player_turn(&g, &Before::read(&g, 0), &mut reported, &mut found);
                assert!(!found.violations.contains_key(&fault));
            }
            for tile in g.map.tiles.values_mut() {
                tile.terrain = civvis::name!("plains");
            }
            audit_player_turn(&g, &Before::read(&g, 0), &mut reported, &mut found);
            assert_eq!(found.violations.contains_key(&fault), !water_at_first);
        }
    }

    #[test]
    fn a_builder_stays_in_a_city_that_changes_hands() {
        let shared = "two players' units share a tile".to_string();
        let (mut g, theirs) = board();
        let ours = g.player_unit_ids(0)[1];
        let pos = g.units[&theirs].pos;
        g.current = 1;
        g.apply(1, &Action::FoundCity { unit: theirs }).unwrap();
        let city = g.player_city_ids(1)[0];
        let stays = g.player_unit_ids(1)[0];
        let builder = g.units.get_mut(&stays).unwrap();
        (builder.kind, builder.pos) = (civvis::name!("builder"), pos);
        for taken in [false, true] {
            let mut g = g.clone();
            let before = Before::read(&g, 0);
            g.units.get_mut(&ours).unwrap().pos = pos;
            if taken {
                g.cities.get_mut(&city).unwrap().owner = 0;
            }
            assert_eq!(violations(&g, &before).contains(&shared), !taken);
        }
    }

    #[test]
    fn closed_borders_are_crossed_only_by_one_that_sent_envoys() {
        let crossed = "a unit entered closed borders at peace".to_string();
        for sent in [false, true] {
            let mut g = Game::new_with(GameOptions::new(2, 24, 16, 6_106, 250, 1));
            let city = g.cities.values().next().expect("a city-state's city");
            let (minor, inside) = (city.owner, city.pos);
            g.players[minor].borders_enforced = Some(true);
            g.players[0].envoys_free = 1;
            g.players[0].met.insert(minor);
            let before = Before::read(&g, 0);
            if sent {
                g.apply(0, &Action::SendEnvoy { player: minor }).unwrap();
            }
            let ours = g.player_unit_ids(0)[0];
            g.units.get_mut(&ours).unwrap().pos = inside;
            assert_eq!(violations(&g, &before).contains(&crossed), !sent);
        }
    }

    #[test]
    fn the_income_cuts_a_stockpile_to_its_cap() {
        let fault = "strategic stockpile out of range".to_string();
        let iron = civvis::name!("iron");
        let (mut g, _) = board();
        let cap = g.strategic_stockpile_capacity(1);
        for (had, held, wrong) in [
            (cap, cap + 9.0, false),
            (cap + 9.0, cap, false),
            (cap + 9.0, cap + 9.0, true),
            (0.0, -1.0, true),
        ] {
            g.players[1].strategic_resources.insert(iron, had);
            let before = Before::read(&g, 0);
            g.players[1].strategic_resources.insert(iron, held);
            g.current = 1;
            assert_eq!(violations(&g, &before).contains(&fault), wrong);
        }
    }

    /// Two turns running, Line Infantry became Infantry in the queue and gave its
    /// Niter back after the income (map 20270305042).
    #[test]
    fn a_queue_may_give_back_what_it_took_after_the_income() {
        let fault = "strategic stockpile out of range".to_string();
        let niter = civvis::name!("niter");
        let (mut g, theirs) = board();
        g.current = 1;
        g.apply(1, &Action::FoundCity { unit: theirs }).unwrap();
        let city = g.player_city_ids(1)[0];
        let cap = g.strategic_stockpile_capacity(1);
        g.players[1].strategic_resources.insert(niter, cap + 20.0);
        let order = "unit:line_infantry".to_string();
        let taken = &mut g
            .cities
            .get_mut(&city)
            .unwrap()
            .strategic_resource_commitments;
        taken.insert(order.clone(), 10.0);
        let before = Before::read(&g, 0);
        for (returned, held, wrong) in
            [(false, 10.0, true), (true, 10.0, false), (true, 11.0, true)]
        {
            let mut g = g.clone();
            g.players[1].strategic_resources.insert(niter, cap + held);
            if returned {
                let city = g.cities.get_mut(&city).unwrap();
                city.strategic_resource_commitments.remove(&order);
            }
            assert_eq!(violations(&g, &before).contains(&fault), wrong);
        }
    }

    #[test]
    fn victory_before_the_next_income_leaves_an_overfull_stockpile_alone() {
        let (mut g, _) = board();
        let iron = civvis::name!("iron");
        let fault = "strategic stockpile out of range".to_string();
        let excess = g.strategic_stockpile_capacity(0) + 10.0;
        g.players[0].strategic_resources.insert(iron, excess);
        let before = Before::read(&g, 0);

        // The last religious conversion ends the game during the player's turn.
        g.winner = Some(0);
        g.victory_type = Some("religious".into());
        assert!(!violations(&g, &before).contains(&fault));

        g.players[0].strategic_resources.insert(iron, -1.0);
        assert!(violations(&g, &before).contains(&fault));
    }

    #[test]
    fn the_terracotta_army_lets_archaeologists_across_closed_borders() {
        let crossed = "a unit entered closed borders at peace".to_string();
        for built in [false, true] {
            let mut g = Game::new_with(GameOptions::new(2, 24, 16, 6_106, 250, 1));
            let city = g.cities.values().next().expect("a city-state's city");
            let (minor, inside) = (city.owner, city.pos);
            g.players[minor].borders_enforced = Some(true);
            let settler = g.player_unit_ids(0)[0];
            g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
            let home = g.player_city_ids(0)[0];
            if built {
                let home = g.cities.get_mut(&home).unwrap();
                let army = civvis::name!("terracotta_army");
                home.wonders.insert(army, home.pos);
            }
            let ours = g.player_unit_ids(0)[0];
            g.units.get_mut(&ours).unwrap().kind = civvis::name!("archaeologist");
            let before = Before::read(&g, 0);
            g.units.get_mut(&ours).unwrap().pos = inside;
            assert_eq!(violations(&g, &before).contains(&crossed), !built);
        }
    }

    #[test]
    fn a_units_route_is_read_from_this_turns_orders() {
        let (mut g, _) = board();
        let step = |g: &Game| {
            let mut orders = g.legal_actions(0).into_iter();
            orders.find_map(|order| match order {
                Action::Move { unit, to } => Some((unit, to)),
                _ => None,
            })
        };
        let (unit, to) = step(&g).expect("a step to begin with");
        let before = Before::read(&g, 0);
        assert!(before.steps_of(&g, unit).is_empty());
        g.apply(0, &Action::Move { unit, to }).unwrap();
        assert_eq!(before.steps_of(&g, unit), [to]);
        assert!(Before::read(&g, 0).steps_of(&g, unit).is_empty());
    }

    #[test]
    fn a_walk_in_one_order_names_the_tiles_between() {
        let (mut g, _) = board();
        let (unit, from) = (g.player_unit_ids(0).into_iter())
            .map(|id| (id, g.units[&id].pos))
            .find(|(_, pos)| g.nbrs(*pos).len() == 6)
            .unwrap();
        for tile in g.map.tiles.values_mut() {
            tile.terrain = civvis::name!("grassland");
            tile.feature = None;
            tile.hills = false;
        }
        let to = (from.0 + 2, from.1);
        g.units.get_mut(&unit).unwrap().moves_left = 2.0;
        let before = Before::read(&g, 0);
        g.apply(0, &Action::MoveTo { unit, to }).unwrap();
        assert!(before.steps_of(&g, unit).is_empty());
        let walked = before.ground_walked(&g, unit);
        assert_eq!((walked.first(), walked.last()), (Some(&from), Some(&to)));
        assert_eq!(walked.len(), 3);
    }

    #[test]
    fn harm_at_peace_is_a_reactors_or_reported() {
        let hurt = "a unit was hurt at peace".to_string();
        for accident in [false, true] {
            let mut g = Game::new_with(GameOptions::new(3, 24, 16, 6_106, 250, 0));
            let theirs = g.player_unit_ids(2)[0];
            let before = Before::read(&g, 0);
            g.current = 1;
            g.units.get_mut(&theirs).unwrap().hp = 60;
            if accident {
                g.players[1]
                    .counters
                    .insert("reactor_accident:2".to_string(), 1);
            }
            assert_eq!(violations(&g, &before).contains(&hurt), !accident);
        }
    }

    #[test]
    fn a_unit_that_changes_hands_is_reported_at_peace_only() {
        for at_war in [false, true] {
            let (mut g, theirs) = board();
            if at_war {
                g.at_war.insert((0, 1));
            }
            let before = Before::read(&g, 0);
            g.units.get_mut(&theirs).unwrap().owner = 0;
            let found = violations(&g, &before);
            assert_eq!(
                found
                    .iter()
                    .any(|key| key == "a unit changed hands at peace"),
                !at_war,
                "{found:?}"
            );
        }
    }

    #[test]
    fn a_wound_at_peace_is_reported_unless_upkeep_could_have_dealt_it() {
        let (mut g, theirs) = board();
        g.current = 0;
        let before = Before::read(&g, 0);
        g.units.get_mut(&theirs).unwrap().hp -= 20;
        assert_eq!(violations(&g, &before), ["a unit was hurt at peace"]);
        // Player 1 up next: its own upkeep has run and may explain the loss.
        g.current = 1;
        assert!(violations(&g, &before).is_empty());
    }

    #[test]
    fn a_city_state_that_changed_hands_may_have_been_at_war_in_between() {
        for changed in [false, true] {
            let mut g = Game::new_with(GameOptions::new(2, 24, 16, 6_106, 250, 1));
            let minor = g.cities.values().next().expect("a city-state's city").owner;
            let theirs = g.player_unit_ids(minor)[0];
            g.current = 0;
            g.players[0].envoys = vec![(minor, 6)];
            let before = Before::read(&g, 0);
            assert_eq!(before.suzerains[&minor], Some(0));
            if changed {
                g.players[0].envoys = vec![(minor, 2)];
            }
            g.units.remove(&theirs);
            let lost = violations(&g, &before).contains(&"a unit was lost at peace".to_string());
            assert_eq!(lost, !changed);
        }
    }

    #[test]
    fn a_levied_soldier_may_be_dismissed_at_home() {
        let mut g = Game::new_with(GameOptions::new(3, 24, 16, 6_106, 250, 0));
        let theirs = g.player_unit_ids(1)[0];
        g.current = 0;
        g.units.get_mut(&theirs).unwrap().levied_from = Some(2);
        let before = Before::read(&g, 0);
        g.units.remove(&theirs);
        assert_eq!(violations(&g, &before), ["a unit was lost at peace"]);
        // Its city-state up next: the levy ended, and the upkeep there has run.
        g.current = 2;
        assert!(violations(&g, &before).is_empty());
    }

    #[test]
    fn a_wound_may_come_from_the_next_players_war() {
        for at_war in [false, true] {
            let mut g = Game::new_with(GameOptions::new(3, 24, 16, 6_106, 250, 0));
            let theirs = g.player_unit_ids(2)[0];
            if at_war {
                g.at_war.insert((1, 2));
            }
            let before = Before::read(&g, 0);
            g.current = 1;
            g.units.get_mut(&theirs).unwrap().hp -= 30;
            let found = violations(&g, &before);
            assert_eq!(found.is_empty(), at_war, "{found:?}");
        }
    }

    #[test]
    fn a_technology_needs_its_prerequisite_except_for_babylon() {
        let (mut g, _) = board();
        let before = Before::read(&g, 0);
        g.players[0].techs.insert(civvis::name!("guidance_systems"));
        for (civ, reported) in [("Rome", true), ("Babylon", false)] {
            g.players[0].civ = civ.into();
            let found = violations(&g, &before);
            assert_eq!(
                found
                    .iter()
                    .any(|key| key == "a technology without its prerequisite"),
                reported,
                "{civ}: {found:?}"
            );
        }
    }
}
