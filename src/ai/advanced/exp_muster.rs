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

impl AdvancedAi {
    /// Called from `Ai::take_turn`, on the played board, before the plan.
    pub(super) fn exp_price_levers(&mut self, g: &mut Game, pid: usize) {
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
