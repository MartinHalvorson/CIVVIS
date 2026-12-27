//! `settler-site-gate`: a city starts a Settler only while the map still holds
//! an acceptable site for it — worth founding, outside every visible rival's
//! Loyalty sphere, and not already the target of a Settler in flight.
//!
//! ## The live evidence (Emperor, run `civvis-20260901T182050Z`, Rome, Continents/Small)
//!
//! Cities stalled at 5–6 from t45 to t105 while two to four Settlers stood
//! alive the whole time. Settler 1703949 took 37 `MOVE_TO` orders to 31
//! distinct targets between t60 and t105 and never founded; two more were
//! lost on the road (t97, t103). Its targets were sites worth 13.8, 18.9 and
//! 24.1 — founded sites on the same map were worth 96–140 — and every site
//! nearer home was retired on approach as a rival city came into view
//! (*"within five tiles of a visible rival city and would lose 19.0 Loyalty a
//! turn"*, *"Stranded Settler sets aside 5 site(s) inside a rival's sphere"*).
//! Meanwhile the production arm kept paying `920 + 4 × site` for a Settler
//! whenever ANY site existed within eleven tiles: at t80 and t90 three cities
//! were building Settlers at once, and at t100 Antium paused a project for
//! another (*"worth 64; the peaceful science plan has 6 cities and wants
//! 15"*). Each was ~100 production spent on a unit with nowhere to go.
//!
//! ## What the gate does
//!
//! It asks the walker's questions before the Settler exists. The city's site
//! list is taken best-first; sites the walker would refuse are dropped
//! (`exhaustion_site_unpriceable`, `inside_rival_sphere`); then seats are
//! counted the way `map_settlement_room` counts them — a seat must stand
//! [`SETTLEMENT_SPACING`] from every target a live Settler already holds and
//! from every seat counted before it. A new Settler is priced only when the
//! seats outnumber the Settlers that still need one and the best seat is
//! worth at least [`SETTLER_SITE_GATE_FLOOR`]; otherwise the arm returns its
//! ordinary veto and journals why, once per city per review.
//!
//! Off (the default) nothing here runs; the arm prices exactly as before.
use super::{AdvancedAi, SETTLEMENT_SPACING};
use crate::game::Game;
use crate::Pos;

/// The least a site may be worth before a city will build a Settler for it.
///
/// On the run above the sites Settlers were sent to and never founded were
/// worth 13.8, 18.9 and 24.1; the seven that were founded were worth 96–140.
/// The arm's own price adds `4 × worth`, so this floor is the point where
/// the site contributes less than a fifth of the Settler's base value.
#[allow(non_snake_case)]
#[inline(always)]
pub(super) fn SETTLER_SITE_GATE_FLOOR() -> f64 { crate::ai::knobs::f(1565, 40.0) }

/// The floor while the empire is still small. The first live game on the gate
/// (run `civvis-20260901T201841Z`) held Rome's third Settler at t16–t18 with the
/// best free seat worth 29.9 — a seat the ordinary walker would have taken and
/// that an empire of two cities cannot afford to wait on: the early cities are
/// the ones that build everything after them. Under [`SETTLER_SITE_GATE_SMALL_EMPIRE`]
/// cities the floor is half the late one.
#[allow(non_snake_case)]
#[inline(always)]
pub(super) fn SETTLER_SITE_GATE_EARLY_FLOOR() -> f64 { crate::ai::knobs::f(1564, 20.0) }

/// Below this many cities the early floor applies.
#[allow(non_snake_case)]
#[inline(always)]
pub(super) fn SETTLER_SITE_GATE_SMALL_EMPIRE() -> usize { crate::ai::knobs::z(1566, 4) }

impl AdvancedAi {
    /// The floor for an empire of `cities` cities.
    pub(super) fn settler_site_gate_floor(cities: usize) -> f64 {
        if cities < SETTLER_SITE_GATE_SMALL_EMPIRE() {
            SETTLER_SITE_GATE_EARLY_FLOOR()
        } else {
            SETTLER_SITE_GATE_FLOOR()
        }
    }
}

/// Why a city was not allowed to start a Settler.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum SettlerSiteGateHold {
    /// No site the walker would accept lies within the search radius.
    NoSite,
    /// Every acceptable seat is spoken for by a Settler already alive.
    AllClaimed { seats: usize, unseated: usize },
    /// The best free seat is not worth a Settler.
    BelowFloor { worth: f64, floor: f64 },
}

impl SettlerSiteGateHold {
    pub(super) fn describe(&self) -> String {
        match self {
            Self::NoSite => "no site the walker would accept lies within reach".to_string(),
            Self::AllClaimed { seats, unseated } => format!(
                "{seats} free seat(s) for {unseated} settler(s) still without one; a new \
                 settler would have nowhere to go"
            ),
            Self::BelowFloor { worth, floor } => format!(
                "the best free seat is worth {worth:.1}, under the {floor:.0} floor; founded \
                 sites on this rung are worth 96–140"
            ),
        }
    }
}

impl AdvancedAi {
    /// The pure verdict: `sites` best-first as `settle_sites` returns them,
    /// `claimed` the targets live Settlers already hold, `settlers` how many
    /// Settlers are alive (claimed ones included), `floor` the least the best
    /// free seat may be worth (`settler_site_gate_floor`).
    pub(super) fn settler_site_gate_verdict(
        g: &Game,
        sites: &[(Pos, f64)],
        claimed: &[Pos],
        settlers: usize,
        floor: f64,
    ) -> Result<(Pos, f64), SettlerSiteGateHold> {
        if sites.is_empty() {
            return Err(SettlerSiteGateHold::NoSite);
        }
        let mut seats: Vec<(Pos, f64)> = Vec::new();
        for &(pos, worth) in sites {
            let free = claimed
                .iter()
                .chain(seats.iter().map(|(seat, _)| seat))
                .all(|taken| g.wdist(*taken, pos) >= SETTLEMENT_SPACING());
            if free {
                seats.push((pos, worth));
            }
        }
        // A Settler that already holds a target has its seat; the rest queue
        // for the free ones ahead of any Settler this city would start now.
        let unseated = settlers.saturating_sub(claimed.len());
        if seats.len() <= unseated {
            return Err(SettlerSiteGateHold::AllClaimed {
                seats: seats.len(),
                unseated,
            });
        }
        let best = seats[unseated];
        if best.1 < floor {
            return Err(SettlerSiteGateHold::BelowFloor {
                worth: best.1,
                floor,
            });
        }
        Ok(best)
    }

    /// The gate for one city: its acceptable sites within the ordinary radius
    /// (the whole map once Shipbuilding is known), the targets its live
    /// Settlers hold, and the verdict.
    pub(super) fn settler_site_gate(
        &self,
        g: &Game,
        pid: usize,
        from: Pos,
        settlers: usize,
    ) -> Result<(Pos, f64), SettlerSiteGateHold> {
        let mut sites = self.settle_sites(g, pid, from, 11);
        if sites.is_empty() && g.players[pid].techs.contains(&crate::name!("shipbuilding")) {
            sites = self.settle_sites(g, pid, from, g.map.width + g.map.height);
        }
        if sites.is_empty() {
            return Err(SettlerSiteGateHold::NoSite);
        }
        let claimed: Vec<Pos> = self
            .settler_targets
            .iter()
            .filter(|(uid, _)| {
                g.units
                    .get(uid)
                    .is_some_and(|unit| unit.owner == pid && unit.kind == "settler")
            })
            .map(|(_, target)| *target)
            .collect();
        let unseated = settlers.saturating_sub(claimed.len());
        let floor = Self::settler_site_gate_floor(g.player_city_ids(pid).len());
        let mut seats: Vec<(Pos, f64)> = Vec::new();
        let mut blocked_unchecked: Vec<Pos> = Vec::new();
        for &(pos, worth) in &sites {
            let free = claimed
                .iter()
                .chain(seats.iter().map(|(seat, _)| seat))
                .all(|taken| g.wdist(*taken, pos) >= SETTLEMENT_SPACING());
            if !free {
                if seats.is_empty() {
                    blocked_unchecked.push(pos);
                }
                continue;
            }
            if self.exhaustion_site_unpriceable(g, pid, pos).is_some()
                || Self::inside_rival_sphere(g, pid, pos)
            {
                continue;
            }
            seats.push((pos, worth));
            if seats.len() > unseated {
                let best = seats[unseated];
                return if best.1 < floor {
                    Err(SettlerSiteGateHold::BelowFloor {
                        worth: best.1,
                        floor,
                    })
                } else {
                    Ok(best)
                };
            }
        }
        if seats.is_empty()
            && !blocked_unchecked.into_iter().any(|pos| {
                self.exhaustion_site_unpriceable(g, pid, pos).is_none()
                    && !Self::inside_rival_sphere(g, pid, pos)
            })
        {
            return Err(SettlerSiteGateHold::NoSite);
        }
        Err(SettlerSiteGateHold::AllClaimed {
            seats: seats.len(),
            unseated,
        })
    }

    /// The verdict's inputs for one city: its acceptable sites best-first,
    /// the targets live Settlers hold, and the floor.
    pub(super) fn settler_site_gate_inputs(
        &self,
        g: &Game,
        pid: usize,
        from: Pos,
    ) -> (Vec<(Pos, f64)>, Vec<Pos>, f64) {
        let mut sites = self.settle_sites(g, pid, from, 11);
        if sites.is_empty() && g.players[pid].techs.contains(&crate::name!("shipbuilding")) {
            sites = self.settle_sites(g, pid, from, g.map.width + g.map.height);
        }
        let claimed: Vec<Pos> = self
            .settler_targets
            .iter()
            .filter(|(uid, _)| {
                g.units
                    .get(uid)
                    .is_some_and(|unit| unit.owner == pid && unit.kind == "settler")
            })
            .map(|(_, target)| *target)
            .collect();
        let floor = Self::settler_site_gate_floor(g.player_city_ids(pid).len());
        // Only `settler_site_gate_cap` consumes these inputs, and it stops at
        // the first refused seat (`worth < floor` or spaced out by `claimed` /
        // earlier accepted seats). Skip below-floor and spaced-out plots before
        // paying for loyalty/rival-sphere checks.
        let mut accepted: Vec<(Pos, f64)> = Vec::new();
        for (site, worth) in sites {
            if worth < floor {
                continue;
            }
            if !claimed
                .iter()
                .chain(accepted.iter().map(|(seat, _)| seat))
                .all(|taken| g.wdist(*taken, site) >= SETTLEMENT_SPACING())
            {
                continue;
            }
            if self.exhaustion_site_unpriceable(g, pid, site).is_none()
                && !Self::inside_rival_sphere(g, pid, site)
            {
                accepted.push((site, worth));
            }
        }
        (accepted, claimed, floor)
    }
}
