//! EXPERIMENT ONLY, never to be committed (`CIVVIS_EXP_MUSTER`): while a major
//! at war with us holds at least `RATIO` times our military power and the plan
//! reads Recovery, every city whose queue is not already a land soldier or a
//! wall trains the strongest shooter or front-line unit it can (two shooters
//! to one front-liner), until our power reaches `ENOUGH` of that enemy's.
//!
//! `CIVVIS_EXP_MUSTER=1` is that; `=2` drops the Recovery condition (any war
//! with a major that much stronger).
use super::{AdvancedAi, GrandStrategy, StrategicPlan};
use crate::game::{Action, Game, Item};
use crate::think;

const RATIO: f64 = 1.5;
const ENOUGH: f64 = 0.8;

fn mode() -> u8 {
    static MODE: std::sync::OnceLock<u8> = std::sync::OnceLock::new();
    *MODE.get_or_init(|| {
        std::env::var("CIVVIS_EXP_MUSTER")
            .ok()
            .and_then(|text| text.parse().ok())
            .unwrap_or(0)
    })
}

/// A land soldier of the line: not a ship, an aircraft, a siege gun, a scout
/// or a support unit.
fn soldier(g: &Game, unit: crate::name::Name) -> Option<bool> {
    let spec = g.rules.units.get(unit)?;
    let line = spec.class == "military"
        && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
        && !spec.siege
        && spec.promotion_class.as_str() != "recon"
        && (spec.is_melee_capable() || spec.has_ranged_attack());
    line.then(|| spec.has_ranged_attack())
}

impl AdvancedAi {
    pub(super) fn exp_total_war_muster(&mut self, g: &mut Game, pid: usize, plan: &StrategicPlan) {
        let mode = mode();
        if mode == 0 || !self.plays_planning_rules() {
            return;
        }
        if mode == 1 && plan.strategy != GrandStrategy::Recovery {
            return;
        }
        let ours = g.military_power(pid);
        let enemy = g
            .players
            .iter()
            .filter(|other| other.alive && other.is_major() && g.is_at_war(pid, other.id))
            .map(|other| g.military_power(other.id))
            .fold(0.0_f64, f64::max);
        if enemy < RATIO * ours.max(1.0) || ours >= ENOUGH * enemy {
            return;
        }
        // The mix we hold and have queued.
        let mut shooters = 0usize;
        let mut front = 0usize;
        let mut count = |ranged: bool| {
            if ranged {
                shooters += 1;
            } else {
                front += 1;
            }
        };
        for unit in g.units.values().filter(|unit| unit.owner == pid) {
            if let Some(ranged) = soldier(g, unit.kind) {
                count(ranged);
            }
        }
        let city_ids = g.player_city_ids(pid);
        for cid in &city_ids {
            if let Some(Item::Unit { unit }) = g.cities[cid].queue.first() {
                if let Some(ranged) = soldier(g, *unit) {
                    count(ranged);
                }
            }
        }
        for cid in city_ids {
            let holds = match g.cities[&cid].queue.first() {
                Some(Item::Unit { unit }) => soldier(g, *unit).is_some(),
                Some(Item::Building { building }) => {
                    let name = building.to_string();
                    name.contains("walls")
                }
                _ => false,
            };
            if holds {
                continue;
            }
            let want_ranged = shooters < 2 * front + 2;
            let mut best: [Option<(f64, Item)>; 2] = [None, None];
            for item in g.producible_items(pid, cid) {
                let Item::Unit { unit } = &item else {
                    continue;
                };
                let Some(ranged) = soldier(g, *unit) else {
                    continue;
                };
                let spec = &g.rules.units[*unit];
                let power = spec.strength.max(spec.ranged_attack_strength());
                let slot = &mut best[usize::from(ranged)];
                if slot.as_ref().is_none_or(|(old, _)| power > *old) {
                    *slot = Some((power, item));
                }
            }
            let [melee, ranged] = best;
            let pick = if want_ranged { ranged.or(melee) } else { melee.or(ranged) };
            let Some((_, item)) = pick else {
                continue;
            };
            let is_ranged = matches!(&item, Item::Unit { unit } if soldier(g, *unit) == Some(true));
            if g.apply(pid, &Action::Produce { city: cid, item: item.clone() }).is_ok() {
                if is_ranged {
                    shooters += 1;
                } else {
                    front += 1;
                }
                think!(self.journal(), Military, Decision,
                    "{} musters {} for the losing war", g.cities[&cid].name, Self::plain_item(&item);
                    "EXPERIMENT: our power {ours:.0} against {enemy:.0} at war with us");
            }
        }
    }
}

/// `CIVVIS_EXP_PRICE`: `walls` (every city of ours holds Ancient Walls from the
/// turn after it is founded), `archersN` (N of the strongest shooters we can
/// train appear in the capital on the turn a major's war on us is first seen),
/// or both, joined by a comma.
fn price() -> (bool, usize) {
    static PRICE: std::sync::OnceLock<(bool, usize)> = std::sync::OnceLock::new();
    *PRICE.get_or_init(|| {
        let text = std::env::var("CIVVIS_EXP_PRICE").unwrap_or_default();
        let mut walls = false;
        let mut archers = 0usize;
        for part in text.split(',') {
            if part == "walls" {
                walls = true;
            } else if let Some(n) = part.strip_prefix("archers") {
                archers = n.parse().unwrap_or(0);
            }
        }
        (walls, archers)
    })
}

/// `CIVVIS_EXP_PRICE=<form>N`: from turn N every city of ours holds, for free: `tiers` all three
/// wall tiers; `med` the first two; `legal` each tier whose technology the seat knows; `war` all
/// three, while the seat is at war with a major; `cap` all three, in the capital alone.
fn tiers_from() -> Option<(&'static str, u32)> {
    static FROM: std::sync::OnceLock<Option<(&'static str, u32)>> = std::sync::OnceLock::new();
    *FROM.get_or_init(|| {
        let text = std::env::var("CIVVIS_EXP_PRICE").unwrap_or_default();
        ["tiers", "med", "legal", "war", "cap"].into_iter().find_map(|form| {
            let from = text.strip_prefix(form)?.parse().ok()?;
            Some((form, from))
        })
    })
}

/// `CIVVIS_EXP_PRICE=pay<who>N`: from turn N a city of ours that can build its next wall tier
/// within `PAY_TURNS` turns builds it, paid in full from its queue: `payall`, every city;
/// `payfront`, a city with a stronger rival's city or soldier within nine tiles (no friend, ally
/// or peace treaty); `paywar`, the same while we are at war with that rival; `payfree`, as
/// `payfront` with Castles and Siege Tactics handed over on turn N; `paytech`, as `payfront` with
/// Castles, then Siege Tactics, researched first while such a rival is near any city.
fn pay_from() -> Option<(&'static str, u32)> {
    static FROM: std::sync::OnceLock<Option<(&'static str, u32)>> = std::sync::OnceLock::new();
    *FROM.get_or_init(|| {
        let text = std::env::var("CIVVIS_EXP_PRICE").unwrap_or_default();
        ["payall", "payfront", "paywar", "payfree", "paytech"].into_iter().find_map(|form| {
            let from = text.split('+').next()?.strip_prefix(form)?.parse().ok()?;
            Some((form, from))
        })
    })
}

/// `+limes` after a `pay` form: the Limes card leads the deck while a wall is in a queue, at
/// peace as in war.
pub(super) fn pay_limes(turn: u32) -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    pay_from().is_some_and(|(_, from)| turn >= from)
        && *ON.get_or_init(|| std::env::var("CIVVIS_EXP_PRICE").is_ok_and(|text| text.contains("+limes")))
}

const PAY_TURNS: f64 = 12.0;
const PAY_TILES: i32 = 9;

/// `CIVVIS_EXP_PRICE=refund`: our seat builds its walls when it would, and each
/// city that has them gets their Production back, no more than its active build
/// still needs a turn, until the whole cost has been paid.
fn refund() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("CIVVIS_EXP_PRICE").is_ok_and(|text| text == "refund"))
}

impl AdvancedAi {
    /// A stronger rival's city (seen or remembered) or visible soldier within `PAY_TILES`.
    fn exp_wall_threat(g: &Game, pid: usize, cid: u32, war: bool) -> bool {
        let pos = g.cities[&cid].pos;
        let ours = g.military_power(pid).max(1.0);
        let counts = |other: usize| {
            Self::border_rival(g, pid, other)
                && g.military_power(other) >= ours
                && (!war || g.is_at_war(pid, other))
        };
        let near = |at| g.wdist(pos, at) <= PAY_TILES;
        let visible = g.player_vision_frame(pid);
        g.cities.values().any(|city| near(city.pos) && counts(city.owner))
            || g.players[pid]
                .remembered_cities
                .values()
                .any(|city| near(city.pos) && counts(city.owner))
            || g.units.values().any(|unit| {
                unit.owner != pid
                    && near(unit.pos)
                    && g.rules.units.get(unit.kind).is_some_and(|spec| spec.class == "military")
                    && g.sees(&visible, unit.pos)
                    && g.unit_visible_to(unit.id, pid)
                    && counts(unit.owner)
            })
    }

    /// `paytech`: Castles, then Siege Tactics, ahead of any other research.
    pub(super) fn exp_wall_research(&self, g: &mut Game, pid: usize) {
        let Some(("paytech", from)) = pay_from() else {
            return;
        };
        if g.turn < from || !self.plays_planning_rules() || !g.players[pid].is_major() {
            return;
        }
        let known = |tech| g.players[pid].techs.contains(&tech);
        let (castles, siege) = (crate::name!("castles"), crate::name!("siege_tactics"));
        let tech = if !known(castles) {
            if !known(crate::name!("construction")) {
                return;
            }
            castles
        } else if !known(siege) {
            siege
        } else {
            return;
        };
        if g.player_city_ids(pid)
            .into_iter()
            .any(|cid| Self::exp_wall_threat(g, pid, cid, false))
        {
            let _ = g.apply(pid, &Action::Research { tech });
        }
    }

    /// Called beside `claim_walls_for_the_war_front`, on the seat's own view.
    pub(super) fn exp_paid_walls(&self, g: &mut Game, pid: usize) {
        let Some((form, from)) = pay_from() else {
            return;
        };
        if g.turn < from || !self.plays_planning_rules() || !g.players[pid].is_major() {
            return;
        }
        for cid in g.player_city_ids(pid) {
            let Some(wall) = ["walls", "medieval_walls", "renaissance_walls"]
                .iter()
                .find_map(|family| crate::ai::BasicAi::civ_building(g, pid, cid, family))
            else {
                continue;
            };
            let invested = g.item_invested_production(cid, &wall) > 0.0;
            if form != "payall" && !invested && !Self::exp_wall_threat(g, pid, cid, form == "paywar") {
                continue;
            }
            let output = g.city_yields(cid).production.max(0.1);
            if !invested && g.item_remaining_cost_for_city(pid, cid, &wall) / output > PAY_TURNS {
                continue;
            }
            let head = g.cities[&cid].queue.first().cloned();
            let keeps = head.as_ref().is_some_and(|item| {
                let kept = match item {
                    Item::Wonder { .. } => true,
                    Item::Building { building } => building.to_string().contains("walls"),
                    Item::Project { project } => {
                        let name = project.to_string();
                        ["send_aid", "train_", "repair_", "launch_", "exoplanet", "laser"]
                            .iter()
                            .any(|part| name.contains(part))
                    }
                    Item::Unit { unit } => unit.to_string().contains("settler"),
                    _ => false,
                };
                let left = g.item_remaining_cost_for_city(pid, cid, item) / output;
                kept || left <= 1.0 || (Self::war_front_defender(g, item) && left <= 2.0)
            });
            if keeps {
                continue;
            }
            let _ = g.apply(pid, &Action::Produce { city: cid, item: wall });
        }
    }

    fn exp_refund_walls(&mut self, g: &mut Game, pid: usize) {
        let item = Item::Building {
            building: crate::name!("walls"),
        };
        for cid in g.player_city_ids(pid) {
            if g.cities[&cid].buildings.contains(&crate::name!("walls"))
                && !self.exp_walls_owed.contains_key(&cid)
            {
                let cost = g.item_cost_for_city(pid, cid, &item);
                self.exp_walls_owed.insert(cid, cost);
            }
            let owed = self.exp_walls_owed.get(&cid).copied().unwrap_or(0.0);
            let Some(active) = g.cities[&cid].queue.first().cloned() else {
                continue;
            };
            let needs = g.item_cost_for_city(pid, cid, &active) - g.cities[&cid].production;
            let pay = owed.min(needs.max(0.0));
            if pay > 0.0 {
                g.cities.get_mut(&cid).unwrap().production += pay;
                self.exp_walls_owed.insert(cid, owed - pay);
            }
        }
    }

    /// Called from `Ai::take_turn`, on the played board, before the plan.
    pub(super) fn exp_price_levers(&mut self, g: &mut Game, pid: usize) {
        if let Some(("payfree", from)) = pay_from() {
            if g.turn >= from && self.plays_planning_rules() && g.players[pid].is_major() {
                for tech in [crate::name!("castles"), crate::name!("siege_tactics")] {
                    if !g.players[pid].techs.contains(&tech) {
                        g.grant_free_technology(pid, tech);
                    }
                }
            }
        }
        if let Some((form, from)) = tiers_from() {
            let at_war = g
                .players
                .iter()
                .any(|other| other.id != pid && other.alive && other.is_major() && g.is_at_war(pid, other.id));
            if g.turn >= from
                && self.plays_planning_rules()
                && g.players[pid].is_major()
                && (form != "war" || at_war)
            {
                for cid in g.player_city_ids(pid) {
                    if form == "cap" && !g.cities[&cid].is_capital {
                        continue;
                    }
                    for (wall, tech) in [
                        (crate::name!("walls"), crate::name!("masonry")),
                        (crate::name!("medieval_walls"), crate::name!("castles")),
                        (crate::name!("renaissance_walls"), crate::name!("siege_tactics")),
                    ] {
                        if (form == "med" && wall == crate::name!("renaissance_walls"))
                            || (form == "legal" && !g.players[pid].techs.contains(&tech))
                            || g.cities[&cid].buildings.contains(&wall)
                        {
                            continue;
                        }
                        g.exp_complete_item(pid, cid, &Item::Building { building: wall });
                    }
                }
            }
        }
        if refund() && self.plays_planning_rules() && g.players[pid].is_major() {
            self.exp_refund_walls(g, pid);
            return;
        }
        let (walls, archers) = price();
        if (!walls && archers == 0) || !self.plays_planning_rules() || !g.players[pid].is_major() {
            return;
        }
        if walls {
            let wall = crate::name!("walls");
            for cid in g.player_city_ids(pid) {
                if !g.cities[&cid].buildings.contains(&wall) {
                    g.exp_complete_item(pid, cid, &Item::Building { building: wall });
                }
            }
        }
        if archers > 0 {
            let fresh = g
                .players
                .iter()
                .filter(|other| other.id != pid && other.alive && other.is_major())
                .any(|other| {
                    g.is_at_war(pid, other.id)
                        && self.exp_war_seen.get(&other.id) == Some(&false)
                });
            let seen: Vec<(usize, bool)> = g
                .players
                .iter()
                .filter(|other| other.id != pid && other.alive && other.is_major())
                .map(|other| (other.id, g.is_at_war(pid, other.id)))
                .collect();
            self.exp_war_seen.extend(seen);
            if fresh {
                let Some(capital) = g
                    .player_city_ids(pid)
                    .into_iter()
                    .find(|cid| g.cities[cid].is_capital)
                    .or_else(|| g.player_city_ids(pid).into_iter().next())
                else {
                    return;
                };
                let mut best: Option<(f64, Item)> = None;
                for item in g.producible_items(pid, capital) {
                    let Item::Unit { unit } = &item else {
                        continue;
                    };
                    if soldier(g, *unit) != Some(true) {
                        continue;
                    }
                    let power = g.rules.units[*unit].ranged_attack_strength();
                    if best.as_ref().is_none_or(|(old, _)| power > *old) {
                        best = Some((power, item));
                    }
                }
                if let Some((_, item)) = best {
                    for _ in 0..archers {
                        g.exp_complete_item(pid, capital, &item);
                    }
                }
            }
        }
    }
}
