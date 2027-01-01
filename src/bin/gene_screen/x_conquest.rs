//! Experiment only, never merged: hands a Domination seat a named army on a
//! named turn and writes its campaign, one line a turn.
//!
//! - `CIVVIS_X_LOG=DIR` turns the wrapper on; rows go to `DIR/<seed>.jsonl`.
//! - `CIVVIS_X_ARMY=40:archer*4+swordsman*3,66:knight*4` gives soldiers at the capital.
//! - `CIVVIS_X_UPKEEP=GOLD` pays this much Gold a turn from the first gift on.
//! - `CIVVIS_X_PLAN=1` gives the seat SiegeTheDay's own plan.

use super::*;
use civvis::ai::Ai;
use civvis::Pos;
use std::io::Write;

pub(super) struct ConquestSeat {
    pub(super) inner: AdvancedAi,
    measured: bool,
    gifts: Vec<(u32, String, usize)>,
    upkeep: f64,
    out: Option<std::fs::File>,
    held: BTreeMap<u32, usize>,
}

pub(super) fn wanted() -> bool {
    std::env::var_os("CIVVIS_X_LOG").is_some()
}

fn gifts() -> Vec<(u32, String, usize)> {
    let Ok(text) = std::env::var("CIVVIS_X_ARMY") else {
        return Vec::new();
    };
    let mut gifts = Vec::new();
    for dated in text.split(',').filter(|part| !part.is_empty()) {
        let (turn, army) = dated.split_once(':').expect("CIVVIS_X_ARMY wants TURN:KIND*N");
        for kind in army.split('+') {
            let (kind, count) = kind.split_once('*').unwrap_or((kind, "1"));
            gifts.push((turn.parse().unwrap(), kind.to_string(), count.parse().unwrap()));
        }
    }
    gifts
}

impl ConquestSeat {
    pub(super) fn new(mut inner: AdvancedAi, pid: usize, measured: bool, seed: u64) -> Self {
        let out = measured.then(|| {
            let dir = std::env::var("CIVVIS_X_LOG").unwrap();
            std::fs::File::create(format!("{dir}/{seed}-{pid}.jsonl")).expect("the campaign log")
        });
        if measured && std::env::var_os("CIVVIS_X_PLAN").is_some() {
            inner.plan_wars_around_pacts();
        }
        ConquestSeat {
            inner,
            measured,
            gifts: if measured { gifts() } else { Vec::new() },
            upkeep: std::env::var("CIVVIS_X_UPKEEP").map_or(0.0, |gold| gold.parse().unwrap()),
            out,
            held: BTreeMap::new(),
        }
    }

    fn give(&mut self, g: &mut Game, pid: usize) {
        if self.gifts.iter().any(|(turn, _, _)| g.turn >= *turn) {
            g.players[pid].gold += self.upkeep;
        }
        let homes: Vec<Pos> = (g.player_city_ids(pid).iter())
            .map(|cid| g.cities[cid].pos)
            .collect();
        for (turn, kind, left) in &mut self.gifts {
            for home in &homes {
                while g.turn >= *turn && *left > 0 && g.place_new_unit(kind, pid, *home).is_some() {
                    *left -= 1;
                }
            }
        }
    }

    fn write(&mut self, g: &Game, pid: usize) {
        let Some(out) = &mut self.out else { return };
        let soldiers: Vec<&civvis::game::Unit> = g
            .player_unit_ids(pid)
            .into_iter()
            .map(|uid| &g.units[&uid])
            .filter(|unit| g.rules.units[unit.kind].class == "military")
            .collect();
        let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
        for unit in &soldiers {
            *kinds.entry(unit.kind.to_string()).or_default() += 1;
        }
        let rivals: Vec<_> = (0..g.players.len())
            .filter(|&id| id != pid && g.players[id].is_major() && g.players[id].alive)
            .map(|id| {
                let near = g
                    .player_city_ids(id)
                    .iter()
                    .flat_map(|cid| {
                        let theirs = g.cities[cid].pos;
                        g.player_city_ids(pid)
                            .into_iter()
                            .map(move |ours| g.wdist(g.cities[&ours].pos, theirs))
                    })
                    .min();
                serde_json::json!({
                    "id": id, "power": g.military_power(id).round(), "war": g.is_at_war(pid, id),
                    "pact": g.are_friends(pid, id) || g.alliance_with(pid, id).is_some(), "met": g.has_met(pid, id),
                    "cities": g.player_city_ids(id).len(), "near": near,
                    "techs": g.players[id].techs.len(),
                })
            })
            .collect();
        let plan = self.inner.current_plan();
        let target = plan.and_then(|plan| plan.target_city).and_then(|cid| {
            let city = g.cities.get(&cid)?;
            let within = |tiles: i32| {
                let near = soldiers.iter();
                near.filter(|unit| g.wdist(unit.pos, city.pos) <= tiles).count()
            };
            Some(serde_json::json!({
                "city": cid, "owner": city.owner, "hp": city.hp, "walls": city.wall_hp,
                "strength": g.city_strength(cid).round(), "in2": within(2), "in4": within(4),
                "in8": within(8), "capital": city.is_capital,
                "defenders": g.wdisk(city.pos, 3).iter().flat_map(|pos| g.units_at(*pos))
                    .filter(|uid| g.units[uid].owner == city.owner
                        && g.rules.units[g.units[uid].kind].class == "military").count(),
            }))
        });
        let held: BTreeMap<u32, usize> = g
            .player_city_ids(pid)
            .into_iter()
            .map(|cid| (cid, g.cities[&cid].original_owner))
            .collect();
        let taken: Vec<_> = held
            .iter()
            .filter(|(cid, founder)| **founder != pid && !self.held.contains_key(cid))
            .map(|(cid, founder)| {
                serde_json::json!([cid, founder, g.cities[cid].is_capital])
            })
            .collect();
        let gone: Vec<u32> = (self.held.keys())
            .filter(|cid| !held.contains_key(cid))
            .copied()
            .collect();
        let ledger = g.combat_ledger(pid);
        let row = serde_json::json!({
            "t": g.turn, "power": g.military_power(pid).round(), "cities": held.len(),
            "soldiers": soldiers.len(), "kinds": kinds, "gold": g.players[pid].gold.round(),
            "techs": g.players[pid].techs.len(),
            "plan": plan.map(|plan| format!("{:?}", plan.strategy)),
            "rival": plan.and_then(|plan| plan.target_player), "target": target,
            "taken": taken, "gone": gone, "rivals": rivals,
            "killed": ledger.units_killed, "lost": ledger.units_lost,
        });
        writeln!(out, "{row}").unwrap();
        self.held = held;
    }
}

impl Ai for ConquestSeat {
    fn uses_player_observation(&self) -> bool {
        self.inner.uses_player_observation()
    }

    fn take_turn(&mut self, g: &mut Game, pid: usize) {
        if self.measured {
            self.give(g, pid);
        }
        self.inner.take_turn(g, pid);
        if self.measured {
            self.write(g, pid);
        }
    }
}
