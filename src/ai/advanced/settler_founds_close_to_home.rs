//! `settler-founds-close-to-home`: a Settler that has been out for three
//! Online turns goes straight to the best known site near our cities.
//!
//! **The finding.** Ten filmed Hot Seat games against RHAI v5.2 (2026-12-24
//! to 26, three CIVVIS seats a table) trained 314 Settlers. 293 founded and
//! only 11 were lost, but the seats that ended weakest founded 6 or 7 cities
//! and their Settlers walked 16 to 22 turns. Game 9's seat 0 held three cities
//! from turn 50 to 80 with 17 to 32 legal sites within five tiles of them, and
//! Game 8's seat 1 three or four cities from turn 50 to 120 with 7 to 23. A
//! site stood two to five tiles away and the walk was turned back each turn by
//! another caution: the flight from a raider's reach, the safe step that
//! refuses every neighbour, the wait for a guard, the war shelter, a naval
//! escort for one tile of water.
//!
//! In the simulator, planting every waiting Settler at once is worth a city
//! and 7% of a seat's output at turn 100, and sites within five tiles of our
//! cities are worth as much as sites farther out.
//!
//! **The rule.** From [`CLOSE_TO_HOME_STANDARD_TURNS`] after its first turn a
//! Settler takes the best site within [`CLOSE_TO_HOME_RADIUS`] tiles of a city
//! of ours, each tile of the walk charged [`CLOSE_TO_HOME_WALK_PRICE`], keeps
//! it, walks there with all its movement and founds on arrival. This comes
//! before the flight, the shelter and the guard rules. One thing stops it: a
//! hostile soldier we can see beside the next tile. It then tries another tile
//! that is nearer to the site, and otherwise leaves the turn to the ordinary
//! routine.
//!
//! A site must be explored, legal, off the host's refused plots and another
//! Settler's site, no nearer to a rival's city than to ours, and able to hold
//! its Loyalty for [`STRANDED_SITE_MIN_HOLD_TURNS`] turns. Sites that the
//! cautious routine retired for this Settler are open to it again: most were
//! set aside for a raider that has moved on.
//!
//! With the gene off nothing changes.

use super::settler_never_idles::STRANDED_SITE_MIN_HOLD_TURNS;
use super::{AdvancedAi, SiteForecast};
use crate::game::{Action, Game};
use crate::think;
use crate::world::TileBits;
use crate::Pos;
use std::collections::BTreeSet;

/// Standard turns after its first one before a Settler turns to the sites
/// near home: three on Online speed.
pub(super) const CLOSE_TO_HOME_STANDARD_TURNS: u32 = 6;

/// How far from a city of ours the rule looks for a site.
pub(super) const CLOSE_TO_HOME_RADIUS: i32 = 5;

/// What a tile of the walk takes off a site's worth. The ordinary search
/// charges 1.25, against sites that differ by tens of points.
pub(super) const CLOSE_TO_HOME_WALK_PRICE: f64 = 4.0;

/// A Settler this near to the site it already walks to keeps that one.
pub(super) const CLOSE_TO_HOME_KEEPS_ITS_SITE: i32 = 3;

/// Steps in one turn at the most: a bound for the loop, not a rule.
const STEPS_IN_A_TURN: usize = 6;

/// HX_HOME=wait:price:keeps:radius for the seats with (seed + seat) even.
fn hx_home(pid: usize) -> Option<&'static [f64]> {
    static V: std::sync::OnceLock<Vec<f64>> = std::sync::OnceLock::new();
    let v = V.get_or_init(|| {
        std::env::var("HX_HOME")
            .map(|t| t.split(':').map(|x| x.parse().unwrap()).collect())
            .unwrap_or_default()
    });
    (!v.is_empty() && (crate::game::HX_TRUE_SEED.get() + pid as u64) % 2 == 0).then_some(v)
}

impl AdvancedAi {
    /// Whether a hostile soldier this seat can see stands beside `pos` or on it.
    fn raider_in_sight_beside(g: &Game, pid: usize, pos: Pos, visible: &TileBits) -> bool {
        g.wdisk(pos, 1).into_iter().any(|at| {
            g.sees(visible, at)
                && g.unit_ids_at(at).iter().any(|uid| {
                    let unit = &g.units[uid];
                    g.is_at_war(pid, unit.owner)
                        && g.rules.units[unit.kind].class == "military"
                        && g.unit_visible_to(*uid, pid)
                })
        })
    }

    /// Whether the Settler may walk to `site` and found there under this rule.
    fn close_to_home_site_stands(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        site: Pos,
        visible: &TileBits,
    ) -> bool {
        self.base.valid_settle_site(g, pid, site)
            && !Self::plot_is_unseen(g, site)
            && !g.blocked_city_sites.contains(&site)
            && !self.settler_target_reserved_by_other(g, pid, uid, site)
            && !self.named_site_spaced_out(g, pid, uid, site)
            && !Self::inside_rival_sphere(g, pid, site)
            && !Self::raider_in_sight_beside(g, pid, site, visible)
            && (g.units[&uid].pos == site || g.route_step(uid, site, 0).is_some())
            && self
                .unheld_site_revolt(g, pid, site, &SiteForecast::new())
                .is_none_or(|(_, turns)| turns >= STRANDED_SITE_MIN_HOLD_TURNS)
    }

    /// The best site near our cities and its worth, net of the walk.
    pub(super) fn close_to_home_site(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        visible: &TileBits,
    ) -> Option<(Pos, f64)> {
        let here = g.units[&uid].pos;
        let mut plots = BTreeSet::new();
        for cid in g.player_city_ids(pid) {
            plots.extend(g.wdisk(g.cities[&cid].pos, hx_home(pid).map_or(CLOSE_TO_HOME_RADIUS, |v| v[3] as i32)));
        }
        plots
            .into_iter()
            .filter(|pos| g.players[pid].explored.contains(pos))
            .filter(|pos| self.close_to_home_site_stands(g, pid, uid, *pos, visible))
            .map(|pos| {
                let walk = f64::from(g.wdist(here, pos)) * hx_home(pid).map_or(CLOSE_TO_HOME_WALK_PRICE, |v| v[1]);
                (pos, self.settle_value(g, pid, pos) - walk)
            })
            .max_by(|a, b| a.1.total_cmp(&b.1).then_with(|| b.0.cmp(&a.0)))
    }

    /// The next tile of the walk: the route's, or another one nearer to the
    /// site when a hostile soldier stands beside that one.
    fn close_to_home_next_tile(
        g: &Game,
        pid: usize,
        uid: u32,
        site: Pos,
        visible: &TileBits,
    ) -> Option<Pos> {
        let at = g.units[&uid].pos;
        let open = |pos: &Pos| {
            g.can_move(uid, *pos) && !Self::raider_in_sight_beside(g, pid, *pos, visible)
        };
        g.route_step(uid, site, 0).filter(open).or_else(|| {
            let left = g.wdist(at, site);
            g.nbrs(at)
                .into_iter()
                .filter(|pos| g.wdist(*pos, site) < left)
                .filter(open)
                .min()
        })
    }

    /// `settler-founds-close-to-home`: `Some(true)` when the Settler founded or
    /// walked, `None` to leave its turn to the ordinary routine.
    pub(super) fn settler_founds_close_to_home_step(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
    ) -> Option<bool> {
        if !self.settler_founds_close_to_home || g.player_city_ids(pid).is_empty() {
            return None;
        }
        self.settler_home_sites
            .retain(|other, _| g.units.contains_key(other));
        let (began, _) = self.note_settler_walk(g, pid, uid);
        let patience = hx_home(pid).map_or_else(|| g.standard_duration(CLOSE_TO_HOME_STANDARD_TURNS).max(1), |v| v[0] as u32);
        if g.turn.saturating_sub(began) < patience {
            return None;
        }
        let visible = self.battlefront_visibility(g, pid);
        let here = g.units[&uid].pos;
        let named = self.settler_targets.get(&uid).copied();
        let kept = self
            .settler_home_sites
            .get(&uid)
            .copied()
            .or(named.filter(|site| g.wdist(here, *site) <= hx_home(pid).map_or(CLOSE_TO_HOME_KEEPS_ITS_SITE, |v| v[2] as i32)))
            .filter(|site| self.close_to_home_site_stands(g, pid, uid, *site, &visible));
        let site = match kept {
            Some(site) => site,
            None => {
                self.settler_home_sites.remove(&uid);
                let (site, worth) = self.close_to_home_site(g, pid, uid, &visible)?;
                think!(self.journal(), Expansion, Detail,
                       "Settler turns to {site:?} close to home";
                       "settler-founds-close-to-home: {} turns since it set out; the site is {} \
                        tiles away and worth {worth:.1} net of the walk",
                       g.turn - began, g.wdist(here, site); site);
                site
            }
        };
        self.settler_home_sites.insert(uid, site);
        self.settler_targets.insert(uid, site);
        self.settler_relaxed_targets.insert(uid, site);
        self.settler_stalls.remove(&uid);
        self.settler_closest.remove(&uid);
        let mut walked = false;
        for _ in 0..STEPS_IN_A_TURN {
            let Some(at) = g.units.get(&uid).map(|unit| unit.pos) else {
                return Some(true);
            };
            if at == site {
                return (self.founds_close_to_home(g, pid, uid, site) || walked).then_some(true);
            }
            let visible = self.battlefront_visibility(g, pid);
            let route = g.route_step(uid, site, 0);
            if std::env::var_os("HX_SETL").is_some() {
                let mut around = String::new();
                for n in g.nbrs(at) {
                    let tried = g.clone().apply(pid, &Action::Move { unit: uid, to: n }).map(|_| "ok".to_string()).unwrap_or_else(|e| format!("{e:?}"));
                    around += &format!(" {n:?} can {} -> {tried};", g.can_move(uid, n));
                }
                think!(self.journal(), Expansion, Detail, "TRY {uid} from {at:?} moves {} techs sail {} ship {}:{around}", g.units[&uid].moves_left,
                    g.players[pid].techs.contains(&crate::name!("sailing")), g.players[pid].techs.contains(&crate::name!("shipbuilding")); "x");
            }
            let Some(to) = Self::close_to_home_next_tile(g, pid, uid, site, &visible) else {
                think!(self.journal(), Expansion, Detail, "HOME {uid} at {at:?} site {site:?} route {route:?} can {:?} raider {:?}",
                    route.map(|r| g.can_move(uid, r)), route.map(|r| Self::raider_in_sight_beside(g, pid, r, &visible)); "x");
                break;
            };
            if let Err(e) = g.apply(pid, &Action::Move { unit: uid, to }) {
                think!(self.journal(), Expansion, Detail, "HOME {uid} at {at:?} site {site:?} to {to:?} refused {e:?}"; "x");
                break;
            }
            think!(self.journal(), Expansion, Detail, "HOME {uid} at {at:?} site {site:?} stepped {to:?}"; "x");
            for from in [at, to] {
                let mut around = String::new();
                for n in g.nbrs(from) {
                    let t = g.map.get(n);
                    let who: Vec<String> = g.unit_ids_at(n).iter().map(|u| format!("{}/{}", g.units[u].owner, g.units[u].kind)).collect();
                    around += &format!(" {:?}:{} {:?} can{} own{:?} {:?};", n, t.map(|t| t.terrain.to_string()).unwrap_or_default(),
                        t.and_then(|t| t.feature.map(|f| f.to_string())), g.can_move(uid, n), t.and_then(|t| t.owner_city).map(|c| g.cities[&c].owner), who);
                }
                think!(self.journal(), Expansion, Detail, "NBRS of {from:?} (unit at {:?}):{around}", g.units[&uid].pos; "x");
            }
            walked = true;
        }
        walked.then_some(true)
    }

    fn founds_close_to_home(&mut self, g: &mut Game, pid: usize, uid: u32, site: Pos) -> bool {
        let worth = self.settle_value(g, pid, site);
        let founded =
            g.can_found_city(uid) && g.apply(pid, &Action::FoundCity { unit: uid }).is_ok();
        if founded {
            self.settler_home_sites.remove(&uid);
            self.settler_targets.remove(&uid);
            self.settler_relaxed_targets.remove(&uid);
            think!(self.journal(), Expansion, Decision, "Founding a city at {site:?}";
                   "settler-founds-close-to-home: the site is worth {worth:.1}; the empire now \
                    holds {} cities", g.player_city_ids(pid).len(); site);
        }
        founded
    }
}

#[cfg(test)]
mod tests;
