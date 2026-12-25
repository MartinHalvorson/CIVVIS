//! Walking in behind the blast: every rival city a strike or a siege has
//! emptied calls the nearest soldiers that can take it, wherever the campaign
//! is pointed.

use super::*;

/// Soldiers sent to one opened city.
const TAKERS_PER_CITY: usize = 2;

/// Tiles from an open city at which a soldier takes the shortest way in,
/// fallout or not: the thermonuclear blast radius and a tile to start from.
const FALLOUT_CROSSING: i32 = 3;

/// Turns of marching past which a soldier is left to the campaign. A ruined
/// city cannot be repaired, or heal, until its fallout is gone: ten turns at
/// least.
const TAKER_TURNS: i32 = 8;

/// Tiles from every rival city past which a soldier is out of the war and is
/// marched back into it. Nearer, the campaign's own groups have it: marching
/// everybody past [`MARCH_STAGE`] fed the front one soldier at a time, and
/// three worlds of twelve did not end in 300 turns where all twelve do
/// without.
const MARCH_FROM: i32 = 14;

/// Rival cities a march tries, nearest first, before it is given up.
const MARCH_CHOICES: usize = 3;

/// Tiles from a rival city a marching soldier stops at.
const MARCH_STAGE: i32 = 5;

/// Tiles from a rival city a launcher stops at, inside a device's range.
const LAUNCHER_STAGE: i32 = 9;

/// Soldiers sent to look at a city last seen under a civilization that has
/// since died, while a rival city we do know of still stands.
const SCOUTS_PER_LOST_CITY: usize = 2;

/// Tiles from which any soldier sees a city: the sight of the shortest-sighted.
const LOOK_FROM: i32 = 2;

/// Tiles between the places two soldiers search for a rival nobody has found.
const SEARCH_SPACING: i32 = 4;

/// Tiles within which a visible enemy keeps a soldier for the fight at hand.
const MARCH_CONTACT: i32 = 4;

impl AdvancedAi {
    /// Rival cities standing open: no walls, and no health left worth a blow.
    /// Known because we see the city or because the blast that opened it was
    /// seen around the world.
    fn final_war_open_cities(g: &Game, pid: usize) -> Vec<(u32, Pos)> {
        let frame = g.player_vision_frame(pid);
        g.cities
            .values()
            .filter(|city| {
                final_war_enemy(g, pid, city.owner)
                    && g.is_at_war(pid, city.owner)
                    && city.wall_hp <= 0
                    && city.hp <= 20
                    && (g.sees(&frame, city.pos) || g.fallout_at(city.pos))
            })
            .map(|city| (city.id, city.pos))
            .collect()
    }

    /// Whether `uid` is a soldier fit to walk into a city `gap` tiles away. A
    /// City Center's zone of control stops it beside the city for a turn, in
    /// the fallout: it sets out with the health for that, and one already
    /// there goes in on whatever it has left.
    fn final_war_can_take(g: &Game, pid: usize, uid: u32, gap: i32) -> bool {
        let unit = &g.units[&uid];
        let spec = &g.rules.units[unit.kind];
        unit.owner == pid
            && spec.class == "military"
            && spec.is_melee_capable()
            && unit.moves_left > 0.0
            && (gap <= 1 || unit.hp > g.fallout_damage(unit))
    }

    /// Send the nearest soldiers into every open city. Returns the units that
    /// took their orders here.
    pub(in crate::ai::advanced) fn final_war_walk_in(
        &mut self,
        g: &mut Game,
        pid: usize,
        claimed: &BTreeSet<u32>,
    ) -> BTreeSet<u32> {
        let mut ordered = BTreeSet::new();
        if !fights_the_final_war(g, pid) {
            return ordered;
        }
        let open = Self::final_war_open_cities(g, pid);
        if open.is_empty() {
            return ordered;
        }
        let mut pairs: Vec<(i32, i32, u32, u32, Pos)> = Vec::new();
        for uid in g.player_unit_ids(pid) {
            if claimed.contains(&uid) {
                continue;
            }
            let unit = &g.units[&uid];
            let spec = &g.rules.units[unit.kind];
            let pace = (spec.moves as i32).max(1);
            for (cid, pos) in &open {
                let gap = g.wdist(unit.pos, *pos);
                let turns = (gap + pace - 1) / pace;
                if turns <= TAKER_TURNS && Self::final_war_can_take(g, pid, uid, gap) {
                    pairs.push((turns, gap, uid, *cid, *pos));
                }
            }
        }
        pairs.sort_unstable();
        let mut sent: BTreeMap<u32, usize> = BTreeMap::new();
        for (turns, _, uid, cid, pos) in pairs {
            if ordered.contains(&uid) || sent.get(&cid).copied().unwrap_or(0) >= TAKERS_PER_CITY {
                continue;
            }
            if g.cities.get(&cid).is_none_or(|city| city.owner == pid) {
                continue;
            }
            if self.final_war_march_in(g, pid, uid, cid, pos) {
                ordered.insert(uid);
                *sent.entry(cid).or_default() += 1;
                if g.cities.get(&cid).is_some_and(|city| city.owner == pid) {
                    self.force_groups_dirty = true;
                }
                let kind = g.units.get(&uid).map(|unit| unit.kind);
                think!(self.journal(), Military, Decision,
                    "{} goes for {}", kind.map_or("The taker".to_string(), |k| plain_name(k.as_str())), g.cities[&cid].name;
                    "its walls and garrison are gone and we are {turns} turns out";
                    pos);
            }
        }
        ordered
    }

    /// Bring the strike group up to [`strikes::STRIKE_STAGE`] tiles from the
    /// city the next device is for, and hold it there: the launch orders of
    /// the next turn wait for two soldiers a day or two out. Returns the units
    /// that took their orders here.
    pub(in crate::ai::advanced) fn final_war_stages_the_strike(
        &self,
        g: &mut Game,
        pid: usize,
        claimed: &BTreeSet<u32>,
    ) -> BTreeSet<u32> {
        let mut ordered = BTreeSet::new();
        if !lever(6) || !fights_the_final_war(g, pid) {
            return ordered;
        }
        let Some((target, group)) = self.final_war_strike_target(g, pid) else {
            return ordered;
        };
        let frame = g.player_vision_frame(pid);
        let hostiles: Vec<Pos> = g
            .units
            .values()
            .filter(|unit| {
                unit.owner != pid
                    && g.is_at_war(pid, unit.owner)
                    && g.rules.units[unit.kind].class == "military"
                    && g.sees(&frame, unit.pos)
            })
            .map(|unit| unit.pos)
            .collect();
        let stage = strikes::STRIKE_STAGE;
        for uid in group {
            if claimed.contains(&uid) {
                continue;
            }
            for _ in 0..12 {
                let Some(unit) = g.units.get(&uid) else { break };
                // The fight at hand comes first.
                if unit.moves_left <= 0.0
                    || g.wdist(unit.pos, target) <= stage
                    || hostiles.iter().any(|pos| g.wdist(*pos, unit.pos) <= 1)
                    || !self.final_war_step(g, pid, uid, target, stage)
                {
                    break;
                }
                ordered.insert(uid);
            }
            let waits = g.units.get(&uid).is_some_and(|unit| {
                g.wdist(unit.pos, target) <= stage
                    && !hostiles.iter().any(|pos| g.wdist(*pos, unit.pos) <= 2)
            });
            if waits {
                ordered.insert(uid);
            }
        }
        if !ordered.is_empty() {
            self.note_the_strike_group(g, target, ordered.len());
        }
        ordered
    }

    fn note_the_strike_group(&self, g: &Game, target: Pos, soldiers: usize) {
        let city = g
            .city_at(target)
            .map(|cid| g.cities[&cid].name.clone())
            .unwrap_or_default();
        think!(self.journal(), Military, Decision,
            "{soldiers} soldiers gather for the strike on {city}";
            "a device opens a city for a few turns; they wait outside the blast to walk in behind it";
            target);
    }

    /// March every soldier the war has left behind to the edge of the nearest
    /// rival city: outside the reach of its guns and of our own next strike on
    /// it, and close enough to walk in behind one. The force groups otherwise
    /// muster where they stand: 94 soldiers of the last great power waited 12
    /// to 26 tiles from the two cities left to take for 54 turns (seed 22).
    /// Launchers sail until a rival city is inside a device's range.
    pub(in crate::ai::advanced) fn final_war_march(
        &mut self,
        g: &mut Game,
        pid: usize,
        claimed: &BTreeSet<u32>,
    ) -> BTreeSet<u32> {
        let mut ordered = BTreeSet::new();
        if !fights_the_final_war(g, pid) {
            return ordered;
        }
        let cities: Vec<(Pos, bool)> = g
            .cities
            .values()
            .filter(|city| {
                final_war_enemy(g, pid, city.owner) && g.players[pid].explored.contains(&city.pos)
            })
            .map(|city| {
                let coastal = g
                    .nbrs(city.pos)
                    .into_iter()
                    .any(|pos| g.map.get(pos).is_some_and(|tile| g.rules.is_water(tile)));
                (city.pos, coastal)
            })
            .collect();
        let frame = g.player_vision_frame(pid);
        let hostiles: Vec<Pos> = g
            .units
            .values()
            .filter(|unit| {
                unit.owner != pid
                    && g.is_at_war(pid, unit.owner)
                    && g.rules.units[unit.kind].class == "military"
                    && g.sees(&frame, unit.pos)
            })
            .map(|unit| unit.pos)
            .collect();
        let objective = self
            .plan
            .as_ref()
            .and_then(|plan| plan.target_city)
            .and_then(|cid| g.cities.get(&cid))
            .map(|city| city.pos);
        let looking = self.final_war_search(g, pid, claimed, &hostiles, cities.is_empty());
        ordered.extend(looking.iter().copied());
        for uid in g.player_unit_ids(pid) {
            if claimed.contains(&uid) || looking.contains(&uid) {
                continue;
            }
            let unit = &g.units[&uid];
            let spec = &g.rules.units[unit.kind];
            let sea = spec.domain.as_deref() == Some("sea");
            if spec.class != "military"
                || spec.domain.as_deref() == Some("air")
                || unit.moves_left <= 0.0
                || unit.hp < 60
                || hostiles
                    .iter()
                    .any(|pos| g.wdist(*pos, unit.pos) <= MARCH_CONTACT)
            {
                continue;
            }
            let stage = if spec.wmd_capable {
                LAUNCHER_STAGE
            } else {
                MARCH_STAGE
            };
            let here = unit.pos;
            let from = if spec.wmd_capable { stage } else { MARCH_FROM };
            let mut targets: Vec<(i32, i32, Pos)> = cities
                .iter()
                .filter(|(_, coastal)| !sea || spec.wmd_capable || *coastal)
                .map(|(pos, _)| {
                    let gap = g.wdist(here, *pos);
                    // The campaign's own objective counts as a little nearer.
                    let lean = if Some(*pos) == objective {
                        FINAL_WAR_OBJECTIVE_SLACK
                    } else {
                        0
                    };
                    (gap - lean, gap, *pos)
                })
                .collect();
            targets.sort_unstable();
            if targets.first().is_none_or(|(_, gap, _)| *gap <= from) {
                continue;
            }
            // The nearest may be across water a ship of ours cannot reach.
            let mut moved = false;
            for (_, _, target) in targets.into_iter().take(MARCH_CHOICES) {
                for _ in 0..12 {
                    let Some(unit) = g.units.get(&uid) else { break };
                    if unit.moves_left <= 0.0
                        || g.wdist(unit.pos, target) <= stage
                        || !self.final_war_step(g, pid, uid, target, stage)
                    {
                        break;
                    }
                    moved = true;
                }
                if moved {
                    break;
                }
            }
            if moved {
                ordered.insert(uid);
            }
        }
        if !ordered.is_empty() {
            self.force_groups_dirty = true;
        }
        if ordered.len() > looking.len() {
            think!(self.journal(), Military, Decision,
                "{} units march on the nearest rival cities", ordered.len() - looking.len();
                "nothing at home can end this war; they stage {MARCH_STAGE} tiles out, clear of our own next strike");
        }
        ordered
    }

    /// Look for the rivals we have lost sight of. A city remembered under a
    /// civilization that has since died was taken by somebody, and whoever
    /// goes to look learns by whom. With no rival city known at all
    /// (`nothing_known`) every soldier looks: at those cities first, and then
    /// at land nobody of ours can see. Returns the units that took their
    /// orders here.
    ///
    /// The last two cities of one world were remembered as a dead rival's, so
    /// they were nobody's to attack: 80 soldiers stood at home for 476 turns
    /// (seed 45).
    fn final_war_search(
        &self,
        g: &mut Game,
        pid: usize,
        claimed: &BTreeSet<u32>,
        hostiles: &[Pos],
        nothing_known: bool,
    ) -> BTreeSet<u32> {
        let mut ordered = BTreeSet::new();
        let frame = g.player_vision_frame(pid);
        let lost: Vec<Pos> = g
            .cities
            .values()
            .filter(|city| {
                city.owner != pid && !g.players[city.owner].alive && !g.sees(&frame, city.pos)
            })
            .map(|city| city.pos)
            .collect();
        let rival_lives = (0..g.players.len()).any(|owner| final_war_enemy(g, pid, owner));
        if !rival_lives || lost.is_empty() && !nothing_known {
            return ordered;
        }
        let soldiers: Vec<(u32, Pos)> = g
            .player_unit_ids(pid)
            .into_iter()
            .filter(|uid| !claimed.contains(uid))
            .filter_map(|uid| {
                let unit = &g.units[&uid];
                let spec = &g.rules.units[unit.kind];
                (spec.class == "military"
                    && spec.domain.as_deref().unwrap_or("land") == "land"
                    && unit.moves_left > 0.0
                    && unit.hp >= 60
                    && !hostiles
                        .iter()
                        .any(|pos| g.wdist(*pos, unit.pos) <= MARCH_CONTACT))
                .then_some((uid, unit.pos))
            })
            .collect();
        let mut pairs: Vec<(i32, u32, Pos)> = lost
            .iter()
            .flat_map(|city| soldiers.iter().map(|(uid, at)| (*uid, *at, *city)))
            .map(|(uid, at, city)| (g.wdist(at, city), uid, city))
            .collect();
        pairs.sort_unstable();
        let mut sent: BTreeMap<Pos, usize> = BTreeMap::new();
        for (_, uid, city) in pairs {
            if ordered.contains(&uid)
                || sent.get(&city).copied().unwrap_or(0) >= SCOUTS_PER_LOST_CITY && !nothing_known
            {
                continue;
            }
            if self.final_war_go_and_look(g, pid, uid, city) {
                ordered.insert(uid);
                *sent.entry(city).or_default() += 1;
            }
        }
        if nothing_known && lost.is_empty() {
            let unseen: Vec<Pos> = g
                .map
                .tiles
                .iter()
                .filter(|(pos, tile)| !g.rules.is_water(tile) && !g.sees(&frame, **pos))
                .map(|(pos, _)| *pos)
                .collect();
            let mut searched: Vec<Pos> = Vec::new();
            for (uid, at) in soldiers {
                let place = unseen
                    .iter()
                    .copied()
                    .filter(|pos| searched.iter().all(|s| g.wdist(*s, *pos) >= SEARCH_SPACING))
                    .min_by_key(|pos| (g.wdist(at, *pos), *pos));
                if let Some(place) = place {
                    if self.final_war_go_and_look(g, pid, uid, place) {
                        searched.push(place);
                        ordered.insert(uid);
                    }
                }
            }
        }
        if !ordered.is_empty() {
            think!(self.journal(), Military, Decision,
                "{} units search for the last rivals", ordered.len();
                "{} cities were last seen under a civilization that is gone; somebody holds them", lost.len());
        }
        ordered
    }

    /// One soldier's turn toward a place it has to see.
    fn final_war_go_and_look(&self, g: &mut Game, pid: usize, uid: u32, place: Pos) -> bool {
        let mut moved = false;
        for _ in 0..12 {
            let Some(unit) = g.units.get(&uid) else { break };
            if unit.moves_left <= 0.0
                || g.wdist(unit.pos, place) <= LOOK_FROM
                || !self.final_war_step(g, pid, uid, place, LOOK_FROM)
            {
                break;
            }
            moved = true;
        }
        moved
    }

    /// One step of a march, along the whole route: the ordinary step looks at
    /// the tiles around it and stops at a coast (152 soldiers and 16 devices
    /// never crossed to the last three cities of a rival without a soldier,
    /// seed 23). The ordinary step has it where the route enters fallout.
    fn final_war_step(
        &self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        target: Pos,
        stop_range: i32,
    ) -> bool {
        let unit = &g.units[&uid];
        let safe = g.fallout_damage(unit) == 0;
        if let Some(to) = g
            .route_step(uid, target, stop_range)
            .filter(|to| safe || !g.fallout_at(*to))
        {
            if g.apply(pid, &Action::Move { unit: uid, to }).is_ok() {
                return true;
            }
        }
        self.base.step_toward_range(g, pid, uid, target, stop_range)
    }

    /// One soldier's turn toward an open city: in, if it can get there, and
    /// otherwise as near as it can stand without dying of the fallout.
    fn final_war_march_in(
        &self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        cid: u32,
        target: Pos,
    ) -> bool {
        let mut acted = false;
        for _ in 0..12 {
            let Some(unit) = g.units.get(&uid) else {
                return true;
            };
            if unit.moves_left <= 0.0 || g.cities.get(&cid).is_none_or(|city| city.owner == pid) {
                break;
            }
            let here = unit.pos;
            if g.wdist(here, target) <= 1 {
                let entered = g.can_move(uid, target)
                    && g.apply(
                        pid,
                        &Action::Move {
                            unit: uid,
                            to: target,
                        },
                    )
                    .is_ok()
                    || g.units.get(&uid).is_some_and(|unit| unit.attacks_left > 0)
                        && g.apply(pid, &Action::Attack { unit: uid, target }).is_ok();
                acted |= entered;
                if !entered || g.units.get(&uid).is_none_or(|unit| unit.pos == target) {
                    break;
                }
                continue;
            }
            // Fallout takes half a soldier's health a turn, so it is crossed
            // in one: a soldier that would end the turn in it waits outside
            // until it can reach the city in the turn it enters.
            let left = unit.moves_left as i32;
            let hurt = g.fallout_damage(unit);
            if hurt > 0
                && !g.fallout_at(here)
                && g.nbrs(here)
                    .into_iter()
                    .any(|pos| g.fallout_at(pos) && g.wdist(pos, target) < g.wdist(here, target))
                && g.wdist(here, target) > left
                && unit.hp <= 2 * hurt
                && left < unit_pace(g, uid)
            {
                break;
            }
            // The ordinary step will not enter fallout at all. The last tiles
            // to an empty city are worth the half of a soldier they cost. No
            // path leads onto a rival's city, so the route ends beside it.
            let close = g.wdist(here, target) <= FALLOUT_CROSSING;
            let stepped = close
                && g.route_step(uid, target, 1)
                    .is_some_and(|to| g.apply(pid, &Action::Move { unit: uid, to }).is_ok())
                || self.final_war_step(g, pid, uid, target, 1);
            if !stepped {
                break;
            }
            acted = true;
        }
        acted
    }
}

fn unit_pace(g: &Game, uid: u32) -> i32 {
    g.rules.units[g.units[&uid].kind].moves as i32
}

fn plain_name(kind: &str) -> String {
    let words = kind.replace('_', " ");
    let mut letters = words.chars();
    letters
        .next()
        .map(|first| first.to_uppercase().collect::<String>() + letters.as_str())
        .unwrap_or_default()
}
