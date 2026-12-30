//! `find-the-capital`: a Domination plan cannot finish while a rival's
//! original capital it needs has never been seen.
//!
//! ★★★ THE LAST CAPITAL WAS NEVER ON THE BOARD. Live King
//! civvis-20261005T081917Z (game 112) took Amsterdam at turn 73 and Xanadu at
//! 118 (retaken at 138), holding two of three rival original capitals, and
//! lost to Kongo's Diplomatic Victory at 202 without once seeing Kongo's
//! capital. By 196 eight Kongo cities were known and none was its original
//! capital: their revealed ground ringed a fogged pocket in the middle of the
//! cluster. The lead scout stood at Kongo's sealed border
//! (`scout_distance::rival_lead_goal`) and the passage purchase that opens it
//! held 47 times as `border_buy_hold:treasury` — not for want of Gold (201
//! at turn 67) but because `Game::passage_gold_value` books Open Borders at
//! 28 + 0.35 × tourism a turn, under the lane's 30 Gold minimum ask, for
//! a seat with no tourism. Nothing else sends a unit inside.
//!
//! Under the gene:
//! - the passage to such a rival, while we are at peace with it, is worth
//!   [`FIND_CAPITAL_PASSAGE_GOLD`] to the border-buy lane, which then asks;
//! - once that rival's ground is open to us (Open Borders granted, or war)
//!   the Board carries one Recon row aimed at the fog nearest the middle of
//!   their known ground, which a Scout or a fast land unit may take.
//!
//! "Never seen" is the seat's own knowledge: no city on the board and none in
//! `remembered_cities` is that rival's original capital (`is_capital` with
//! the rival as `original_owner`). A capital held by the Free Cities before
//! we ever saw it is not exported as a city at all — the live export carries
//! majors' and city-states' cities only, the Free Cities' only as owned
//! plots — so it reads as unseen here too. The row then still points at the
//! fog beside that rival's ground, which is where such a city would stand.
use super::objective_board::{ForceNeed, Objective, ObjectiveKey, ObjectiveKind};
use super::{AdvancedAi, Game, VictoryTarget};
use crate::shared_sort::SharedSort;
use crate::Pos;

/// What the passage to a rival whose needed capital we have never seen is
/// worth, in Gold. The border-buy lane still bounds its ask by the treasury
/// (less its reserve) and its own cap, so this only lifts the book above the
/// lane's minimum and to a price a reluctant AI may take.
pub const FIND_CAPITAL_PASSAGE_GOLD: f64 = 150.0;
/// The hunt row's value, against a sector Recon row's (a Scout's cost):
/// finding the last capital is worth more than any one sector.
const FIND_CAPITAL_ROW_VALUE: f64 = 300.0;
/// Fog this close to a rival's known ground can hold one of its cities.
const FIND_CAPITAL_FOG_REACH: i32 = 4;
/// Unattributed foreign ground this close to a rival's known city is read as
/// that rival's; a city owns plots out to five rings.
const FIND_CAPITAL_GROUND_REACH: i32 = 6;
/// Reserve a spotter while there is still time to reduce walls and move a taker.
pub(super) const NATIVE_FINISH_SIGHT_WINDOW: std::ops::RangeInclusive<u32> = 4..=40;
const NATIVE_SPOTTER_HP: i32 = 55;
const NATIVE_SPOTTER_POSTS: usize = 4;
const NATIVE_SPOTTER_CANDIDATES: usize = 3;

impl AdvancedAi {
    /// `unseen-capital-is-unseen`: whether the decider re-takes the seat's
    /// city memory after the host's capital and founder facts land
    /// (`mirror::refresh_city_memory`). Without it the memory crowns every
    /// rival's first planted city, so this module never saw an unseen
    /// capital live.
    pub fn unseen_capital_is_unseen(&self) -> bool {
        self.unseen_capital_is_unseen
    }

    /// Met major rivals whose original capital a Domination plan still needs
    /// and that this seat has never seen. Empty with the gene off or on any
    /// other lane.
    pub(super) fn unfound_capital_rivals(&self, g: &Game, pid: usize) -> Vec<usize> {
        if !self.find_the_capital
            || self.active_victory_target(g) != Some(VictoryTarget::Domination)
        {
            return Vec::new();
        }
        g.players
            .iter()
            .filter(|rival| {
                rival.id != pid
                    && rival.alive
                    && rival.is_major()
                    && !g.same_team(pid, rival.id)
                    && g.has_met(pid, rival.id)
            })
            .map(|rival| rival.id)
            .filter(|rival| !Self::original_capital_known(g, pid, *rival))
            .collect()
    }

    /// Whether this seat knows where `rival`'s original capital stands, on
    /// the board or in its memory of cities it has seen.
    pub(super) fn original_capital_known(g: &Game, pid: usize, rival: usize) -> bool {
        g.cities
            .values()
            .any(|city| city.is_capital && city.original_owner == rival)
            || g.players.get(pid).is_some_and(|seat| {
                seat.remembered_cities
                    .values()
                    .any(|city| city.is_capital && city.original_owner == rival)
            })
    }

    /// The passage price the border-buy lane may pay `seat` for Open Borders:
    /// [`FIND_CAPITAL_PASSAGE_GOLD`] while we are at peace with a rival whose
    /// needed capital we have never seen, with the Science racer
    /// ([`Self::passage_racer`]), or — under `racer-chart-buys-the-passage`
    /// past Online turn 80 — with a met major neighbour blocking transit while
    /// [`Self::denial_racer`] charts an unseen Science racer; `None` otherwise
    /// (the lane keeps the engine's own book).
    pub fn find_the_capital_passage_gold(&self, g: &Game, pid: usize, seat: usize) -> Option<f64> {
        let racer_transit = seat != pid
            && g.players
                .get(seat)
                .is_some_and(|player| player.alive && player.is_major())
            && g.has_met(pid, seat)
            && g.turn
                >= super::city_state_harvest::harvest_floor(
                    g,
                    super::passage_waits_past_the_opening::PASSAGE_OPENING_ONLINE_TURNS,
                )
            && self.racer_chart_waiver(g, pid).is_some();
        (!g.is_at_war(pid, seat)
            && (self.hunted_rivals(g, pid).contains(&seat)
                || self.passage_racer(g, pid) == Some(seat)
                || racer_transit))
            .then_some(FIND_CAPITAL_PASSAGE_GOLD)
    }

    /// The rivals the hunt aims at: those [`Self::unfound_capital_rivals`]
    /// names, then, under `denial-charts-the-racer`, the leading Science
    /// rival whose cities we have not all seen
    /// (`advanced/denial_charts_the_racer.rs`).
    pub(super) fn hunted_rivals(&self, g: &Game, pid: usize) -> Vec<usize> {
        let mut rivals = self.unfound_capital_rivals(g, pid);
        if let Some(racer) = self.denial_racer(g, pid) {
            if !rivals.contains(&racer) {
                rivals.push(racer);
            }
        }
        // `duel-scout-charts-the-rival`: the one rival of a duel whose cities
        // we have not all seen (`advanced/duel_scout_charts_the_rival.rs`).
        if let Some(rival) = self.duel_rival_to_chart(g, pid) {
            if !rivals.contains(&rival) {
                rivals.push(rival);
            }
        }
        rivals
    }

    /// Whether our land units may walk into `rival`'s ground now: we are at
    /// war with them, or they granted us Open Borders that still run.
    fn rival_ground_open(g: &Game, pid: usize, rival: usize) -> bool {
        g.is_at_war(pid, rival)
            || g.players
                .get(rival)
                .and_then(|player| player.open_borders_until.get(&pid))
                .is_some_and(|until| *until > g.turn)
    }

    /// The tiles we know `rival` holds: its known cities, the plots they own,
    /// and unattributed major ground (`Game::unseen_major_borders`) near one
    /// of those cities — or all of it when no city of theirs is known.
    fn rival_known_ground(g: &Game, rival: usize) -> Vec<Pos> {
        let mut rival_cids: Vec<u32> = Vec::new();
        let mut cities: Vec<Pos> = Vec::new();
        for city in g.cities.values() {
            if city.owner == rival {
                rival_cids.push(city.id);
                cities.push(city.pos);
            }
        }
        let mut ground: Vec<Pos> = cities.clone();
        if !rival_cids.is_empty() {
            for tile in g.map.tiles.values() {
                if tile.owner_city.is_some_and(|cid| rival_cids.contains(&cid)) {
                    ground.push(tile.pos);
                }
            }
        }
        for pos in &g.unseen_major_borders {
            if cities.is_empty()
                || cities
                    .iter()
                    .any(|city| g.wdist(*city, *pos) <= FIND_CAPITAL_GROUND_REACH)
            {
                ground.push(*pos);
            }
        }
        ground.sort_unstable();
        ground.dedup();
        ground
    }

    /// Where to look for `rival`'s capital: the unexplored tile nearest the
    /// middle (medoid) of its known ground, among fog within
    /// [`FIND_CAPITAL_FOG_REACH`] of that ground. A first city is founded
    /// before the others and the rest grow around it, so the middle of a
    /// cluster is where an unseen capital most often stands; in game 112 the
    /// last fog inside Kongo's eight known cities was a pocket in their
    /// middle.
    pub(super) fn find_capital_goal(&self, g: &Game, pid: usize, rival: usize) -> Option<Pos> {
        let ground = Self::rival_known_ground(g, rival);
        let centre = ground.iter().copied().min_by_key(|pos| {
            (
                ground
                    .iter()
                    .map(|other| g.wdist(*pos, *other))
                    .sum::<i32>(),
                *pos,
            )
        })?;
        let explored = &g.players.get(pid)?.explored;
        let mut best: Option<(i32, Pos)> = None;
        for tile in g.map.tiles.values() {
            let pos = tile.pos;
            let dist = g.wdist(centre, pos);
            if let Some((bd, bp)) = best {
                if dist > bd || (dist == bd && pos >= bp) {
                    continue;
                }
            }
            if explored.contains(&pos) {
                continue;
            }
            if ground
                .iter()
                .any(|known| g.wdist(*known, pos) <= FIND_CAPITAL_FOG_REACH)
            {
                best = Some((dist, pos));
            }
        }
        best.map(|(_, pos)| pos)
    }

    /// Shaka t237 had three healthy Jet Bombers in range of Uruk, the only
    /// capital still needed, but the native board kept its location in fog.
    /// The generic hunt does not revisit a known city and the wing went on
    /// raiding infrastructure. Give the unit that can actually reach a
    /// lookout its own assignment before trying to order a strike.
    pub(super) fn native_fogged_finishing_capital(&self, g: &Game, pid: usize) -> Option<u32> {
        let win = &g.victory_conditions;
        if !self.find_the_capital
            || pid != crate::game::MIRRORED_SEAT
            || g.host_observed.is_empty()
            || g.difficulty != "deity"
            || g.map_script != crate::setup::MapScript::Pangaea
            || g.game_speed != crate::setup::GameSpeed::Online
            || !win.domination
            || !win.score
            || win.science
            || win.culture
            || win.religious
            || win.diplomatic
            || crate::mirror::modeled_major_player_count(g) != 2
            || self.active_victory_target(g) != Some(VictoryTarget::Domination)
            || !NATIVE_FINISH_SIGHT_WINDOW.contains(&g.max_turns.saturating_sub(g.turn))
        {
            return None;
        }
        let needed = Self::domination_capitals_needed(g, pid)?;
        let [cid] = needed.as_slice() else {
            return None;
        };
        let city = &g.cities[cid];
        // Re-observe the known rival capital, not our own lost capital or a
        // rebel city. Keep unobserved targets out of the host's attack list.
        if city.original_owner != city.owner
            || !g.is_at_war(pid, city.owner)
            || g.host_observed.contains(&city.pos)
            || !g.players[pid].explored.contains(&city.pos)
        {
            return None;
        }
        g.player_unit_ids(pid)
            .into_iter()
            .any(|uid| {
                let unit = &g.units[&uid];
                let spec = &g.rules.units[unit.kind];
                let origin = unit.air_patrol_pos.unwrap_or(unit.pos);
                spec.promotion_class == "air_bomber"
                    && unit.hp >= NATIVE_SPOTTER_HP
                    && g.wdist(origin, city.pos) <= g.unit_attack_range(uid)
            })
            .then_some(*cid)
    }

    /// The original capitals Domination still needs: every major's capital,
    /// ours included, that a city of ours does not hold. `None` where the
    /// count is not the plain Domination one (teams, Require-N, a finished or
    /// played-on game, Domination off).
    fn domination_capitals_needed(g: &Game, pid: usize) -> Option<Vec<u32>> {
        if g.players
            .get(pid)
            .is_none_or(|player| !player.alive || !player.is_major())
            || g.players[pid].team.is_some()
            || !g.effective_victory_conditions().domination
            || g.effective_required_victories() > 1
            || g.is_finished()
            || g.played_on()
        {
            return None;
        }
        let majors: Vec<usize> = g
            .players
            .iter()
            .filter(|player| player.is_major())
            .map(|player| player.id)
            .collect();
        if majors.len() < 2 {
            return None;
        }
        let mut needed = Vec::new();
        for major in majors {
            match g
                .cities
                .values()
                .find(|city| city.is_capital && city.original_owner == major)
            {
                Some(capital) => {
                    if capital.owner != pid {
                        needed.push(capital.id);
                    }
                }
                // A living major whose original capital we have never seen
                // still holds a capital to take, so the count is unknown.
                // `capture_completes_domination` reads it the same way.
                None if g.players[major].alive => return None,
                None => {}
            }
        }
        Some(needed)
    }

    pub(super) fn native_spotter_available(&self, g: &Game, pid: usize, uid: u32) -> bool {
        let Some(unit) = g.units.get(&uid) else {
            return false;
        };
        let spec = &g.rules.units[unit.kind];
        unit.owner == pid
            && unit.hp >= NATIVE_SPOTTER_HP
            && unit.linked_to.is_none()
            && !g.is_embarked(unit)
            && spec.class == "military"
            && !spec.siege
            && !matches!(spec.domain.as_deref(), Some("air" | "sea"))
            && !self.guard_is_bound_to_any_settler(uid)
            && !self.builder_guard_reserved(uid)
            && !self.guard_is_reserved_for_civilian(uid)
    }

    fn native_capital_observer_goal(&self, g: &Game, pid: usize, at: Pos) -> Option<(u32, Pos)> {
        let mut units: Vec<_> = g
            .player_unit_ids(pid)
            .into_iter()
            .filter(|uid| self.native_spotter_available(g, pid, *uid))
            .filter_map(|uid| {
                let distance = g.wdist(g.units[&uid].pos, at);
                let turns = f64::from(distance) / g.unit_max_moves(uid).max(1.0);
                (turns <= 5.0).then_some((turns, uid))
            })
            .collect();
        units.sort_by_shared(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let mut best = None;
        for (_, uid) in units.into_iter().take(NATIVE_SPOTTER_CANDIDATES) {
            let origin = g.units[&uid].pos;
            let sight = g.unit_sight(uid);
            let mut posts: Vec<_> = g
                .wdisk(at, sight)
                .into_iter()
                .filter(|pos| {
                    *pos != origin
                        && g.wdist(*pos, at) >= 2
                        && g.players[pid].explored.contains(pos)
                        && g.city_at(*pos).is_none()
                        && g.unit_ids_at(*pos).is_empty()
                        && g.map.get(*pos).is_some_and(|tile| !g.rules.is_water(tile))
                        && g.unit_can_traverse(uid, *pos)
                        && g.unit_would_see_from(uid, *pos, at)
                })
                .collect();
            // Same-length approach prefers sight from outside the city's
            // normal bombardment range. Bound expensive route queries here.
            posts.sort_unstable_by_key_shared(|pos| {
                (g.wdist(origin, *pos), g.wdist(*pos, at) <= 2, *pos)
            });
            for post in posts.into_iter().take(NATIVE_SPOTTER_POSTS) {
                let Some(steps) = g.route_distance(uid, post, 0) else {
                    continue;
                };
                let turns = steps as f64 / g.unit_max_moves(uid).max(1.0);
                if turns > 4.0 {
                    continue;
                }
                let key = (
                    (turns * 100.0).ceil() as u32,
                    g.wdist(post, at) <= 2,
                    post,
                    uid,
                );
                if best.is_none_or(|old| key < old) {
                    best = Some(key);
                }
            }
        }
        best.map(|(_, _, post, uid)| (uid, post))
    }

    /// The Board's hunt row: one Recon row for the nearest rival (to our
    /// cities) whose needed capital is unseen and whose ground is open to
    /// us, aimed at [`Self::find_capital_goal`].
    pub(super) fn find_capital_row(&self, g: &Game, pid: usize) -> Option<Objective> {
        if let Some(capital) = self.native_fogged_finishing_capital(g, pid) {
            let city = &g.cities[&capital];
            if let Some((spotter, goal)) = self.native_capital_observer_goal(g, pid, city.pos) {
                return Some(Self::capital_recon_row(
                    ObjectiveKey::SpotCapital(city.owner, spotter),
                    goal,
                    format!("sight of {}", city.name),
                ));
            }
        }
        let unfound = self.unfound_capital_rivals(g, pid);
        let mut hunted = unfound.clone();
        if let Some(racer) = self.denial_racer(g, pid) {
            if !hunted.contains(&racer) {
                hunted.push(racer);
            }
        }
        if let Some(rival) = self.duel_rival_to_chart(g, pid) {
            if !hunted.contains(&rival) {
                hunted.push(rival);
            }
        }
        hunted.retain(|rival| Self::rival_ground_open(g, pid, *rival));
        if hunted.is_empty() {
            return None;
        }
        let ours: Vec<Pos> = g
            .player_city_ids(pid)
            .into_iter()
            .map(|cid| g.cities[&cid].pos)
            .collect();
        hunted
            .into_iter()
            .filter_map(|rival| {
                let goal = self.find_capital_goal(g, pid, rival)?;
                let home = ours
                    .iter()
                    .map(|pos| g.wdist(*pos, goal))
                    .min()
                    .unwrap_or(i32::MAX);
                Some((home, rival, goal))
            })
            .min()
            .map(|(_, rival, goal)| {
                let label = if unfound.contains(&rival) {
                    format!("{}'s capital", g.players[rival].civ)
                } else {
                    format!("{}'s cities", g.players[rival].civ)
                };
                Self::capital_recon_row(ObjectiveKey::FindCapital(rival), goal, label)
            })
    }

    fn capital_recon_row(key: ObjectiveKey, goal: Pos, label: String) -> Objective {
        Objective {
            requirement: ForceNeed {
                bodies: 1,
                ..ForceNeed::default()
            },
            ..Objective::new(
                ObjectiveKind::Recon,
                key,
                goal,
                FIND_CAPITAL_ROW_VALUE,
                label,
            )
        }
    }
}

#[cfg(test)]
mod tests;
