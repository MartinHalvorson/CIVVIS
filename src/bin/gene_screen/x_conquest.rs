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
    seed: u64,
    gifts: Vec<(u32, String, usize)>,
    upkeep: f64,
    metal: f64,
    /// The turn on which the nearest rival's cities fall to it for nothing.
    prize: Option<u32>,
    out: Option<std::fs::File>,
    held: BTreeMap<u32, usize>,
    dawn: Vec<serde_json::Value>,
}

pub(super) fn wanted() -> bool {
    std::env::var_os("CIVVIS_X_LOG").is_some() || std::env::var_os("CIVVIS_X_CAMPAIGN").is_some()
}

/// Whether the Domination seats play SiegeTheDay's own plan.
pub(super) fn plans() -> bool {
    std::env::var_os("CIVVIS_X_PLAN").is_some()
}

/// GitHub's runners pass flags on, not environment variables.
pub(super) fn from_flags(args: &[String]) {
    let value = |flag: &str| args.iter().position(|arg| arg == flag).and_then(|at| args.get(at + 1));
    for (flag, name) in [
        ("--x-first", "CIVVIS_X_FIRST"),
        ("--x-army", "CIVVIS_X_ARMY"),
        ("--x-metal", "CIVVIS_X_METAL"),
    ] {
        if let Some(text) = value(flag) {
            std::env::set_var(name, text);
        }
    }
    if present(args, "--x-campaign") {
        std::env::set_var("CIVVIS_X_CAMPAIGN", "1");
        std::env::set_var("CIVVIS_X_PLAN", "1");
    }
}

/// What a seat's row says of its campaign: turns of wars, captures, losses and Bombers.
#[derive(Default)]
struct Campaign {
    took: Vec<u32>,
    lost: Vec<u32>,
    wars: Vec<(u32, usize)>,
    fighting: Vec<usize>,
    bombers: [Option<u32>; 2],
    wing: usize,
    metal: Vec<[f64; 3]>,
    techs: Vec<usize>,
    power: Vec<f64>,
}

static CAMPAIGNS: std::sync::Mutex<BTreeMap<(u64, usize), Campaign>> =
    std::sync::Mutex::new(BTreeMap::new());

pub(super) fn campaign(seed: u64, seat: usize) -> Option<serde_json::Value> {
    let c = CAMPAIGNS.lock().unwrap().remove(&(seed, seat))?;
    Some(serde_json::json!({
        "took": c.took, "lost": c.lost, "wars": c.wars, "bomber": c.bombers[0],
        "bomber3": c.bombers[1], "wing": c.wing, "metal": c.metal, "techs": c.techs, "power": c.power,
    }))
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
        let out = std::env::var("CIVVIS_X_LOG").ok().filter(|_| measured).map(|dir| {
            std::fs::File::create(format!("{dir}/{seed}-{pid}.jsonl")).expect("the campaign log")
        });
        if measured && std::env::var_os("CIVVIS_X_PLAN").is_some() {
            inner.plan_wars_around_pacts();
        }
        ConquestSeat {
            inner,
            measured,
            seed,
            gifts: if measured { gifts() } else { Vec::new() },
            upkeep: std::env::var("CIVVIS_X_UPKEEP").map_or(0.0, |gold| gold.parse().unwrap()),
            prize: std::env::var("CIVVIS_X_PRIZE").ok().map(|turn| turn.parse().unwrap()),
            metal: std::env::var("CIVVIS_X_METAL").map_or(0.0, |units| units.parse().unwrap()),
            out,
            held: BTreeMap::new(),
            dawn: Vec::new(),
        }
    }

    fn give(&mut self, g: &mut Game, pid: usize) {
        if self.prize.is_some_and(|turn| g.turn >= turn) {
            self.prize = None;
            let ours: Vec<Pos> = (g.player_city_ids(pid).iter()).map(|cid| g.cities[cid].pos).collect();
            let nearest = (g.cities.values())
                .filter(|city| city.owner != pid && g.players[city.owner].is_major())
                .filter_map(|city| Some((ours.iter().map(|home| g.wdist(*home, city.pos)).min()?, city.owner)))
                .min();
            if let Some((_, rival)) = nearest {
                let mut cities = g.player_city_ids(rival);
                cities.sort_by_key(|cid| (g.cities[cid].is_capital, *cid));
                let fell = cities.into_iter().filter(|cid| g.priced_lever_takes_city(*cid, pid)).count();
                eprintln!("PRIZE seed{} t{} rival{rival} cities{fell} ours{}", self.seed, g.turn, ours.len());
            }
        }
        // Aluminum it did not mine, from the turn it can see the metal.
        let aluminum = civvis::name::Name::new("aluminum");
        if self.metal > 0.0 && g.resource_visible_to(pid, "aluminum") {
            let held = g.strategic_stockpile(pid, aluminum);
            let cap = g.strategic_stockpile_capacity(pid);
            (g.players[pid].strategic_resources).insert(aluminum, (held + self.metal).min(cap));
        }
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

    /// Each Bomber with its health, its base, and whether that base is pillaged.
    fn planes(g: &Game, pid: usize) -> Vec<serde_json::Value> {
        (g.player_unit_ids(pid).into_iter())
            .map(|uid| (uid, &g.units[&uid]))
            .filter(|(_, unit)| matches!(unit.kind.as_str(), "bomber" | "jet_bomber"))
            .map(|(uid, unit)| {
                let pillaged = g.map.get(unit.pos).is_some_and(|tile| tile.pillaged);
                let flew = unit.attacks_left == 0 || unit.moves_left <= 0.0;
                serde_json::json!([uid, unit.hp, unit.pos.0, unit.pos.1, pillaged, flew])
            })
            .collect()
    }

    /// Every Aluminum tile within 12 tiles of its cities: tiles out, whose it is
    /// (-1 nobody, -2 a city-state), whether it is improved, and its position.
    fn ore(g: &Game, pid: usize) -> Vec<serde_json::Value> {
        let homes: Vec<Pos> = (g.player_city_ids(pid).iter()).map(|cid| g.cities[cid].pos).collect();
        let mut ore: Vec<(i32, i64, bool, Pos)> = (g.map.tiles.iter())
            .filter(|(_, tile)| tile.resource == Some(civvis::name::Name::new("aluminum")))
            .filter_map(|(pos, tile)| {
                let out = homes.iter().map(|home| g.wdist(*home, *pos)).min()?;
                let owner = (tile.owner_city).and_then(|cid| g.cities.get(&cid)).map_or(-1, |city| {
                    if g.players[city.owner].is_major() { city.owner as i64 } else { -2 }
                });
                (out <= 12).then_some((out, owner, tile.improvement.is_some(), *pos))
            })
            .collect();
        ore.sort_unstable();
        (ore.into_iter().take(8))
            .map(|(out, owner, built, pos)| {
                let tile = &g.map.tiles[&pos];
                let on = format!("{:?} {:?} {:?} {:?}", tile.terrain, tile.feature, tile.district, tile.improvement);
                serde_json::json!([out, owner, built, pos.0, pos.1, on])
            })
            .collect()
    }

    fn write(&mut self, g: &Game, pid: usize) {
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
                "city": cid, "at": [city.pos.0, city.pos.1], "owner": city.owner,
                "wing": Self::planes(g, pid).iter().map(|plane| {
                    g.wdist(city.pos, (plane[2].as_i64().unwrap() as i32, plane[3].as_i64().unwrap() as i32))
                }).collect::<Vec<_>>(),
                "seen": g.players[pid].explored.contains(&city.pos), "hp": city.hp, "walls": city.wall_hp,
                "strength": g.city_strength(cid).round(), "in2": within(2), "in4": within(4),
                "in8": within(8), "capital": city.is_capital,
                "defenders": g.wdisk(city.pos, 3).iter().flat_map(|pos| g.units_at(*pos))
                    .filter(|uid| g.units[uid].owner == city.owner
                        && g.rules.units[g.units[uid].kind].class == "military").count(),
            }))
        });
        // Who stands where around the city it wants: kind, tiles out, x, y, health, moves left.
        let around = |owner: Option<usize>, tiles: i32| -> Vec<serde_json::Value> {
            let Some(city) = plan
                .and_then(|plan| plan.target_city)
                .and_then(|cid| g.cities.get(&cid))
            else {
                return Vec::new();
            };
            let owner = owner.unwrap_or(city.owner);
            let mut near: Vec<(i32, u32)> = g
                .player_unit_ids(owner)
                .into_iter()
                .filter(|uid| g.rules.units[g.units[uid].kind].class != "civilian")
                .map(|uid| (g.wdist(g.units[&uid].pos, city.pos), uid))
                .filter(|(out, _)| *out <= tiles)
                .collect();
            near.sort_unstable();
            near.into_iter()
                .map(|(out, uid)| {
                    let unit = &g.units[&uid];
                    serde_json::json!([
                        uid, unit.kind.to_string(), out, unit.pos.0, unit.pos.1, unit.hp,
                        unit.moves_left, unit.attacks_left
                    ])
                })
                .collect()
        };
        let (ours, theirs) = (around(Some(pid), 12), around(None, 5));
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
            "income": g.players[pid].gold_per_turn.round(), "dawn": self.dawn, "planes": Self::planes(g, pid),
            "debt": g.players[pid].bankruptcy_amenity_penalty,
            "ore": if g.turn % 10 == 0 { Self::ore(g, pid) } else { Vec::new() },
            "metal": g.strategic_stockpile(pid, civvis::name::Name::new("aluminum")).round(),
            "plan": plan.map(|plan| format!("{:?}", plan.strategy)),
            "rival": plan.and_then(|plan| plan.target_player), "target": target,
            "taken": taken, "gone": gone, "rivals": rivals,
            "ours": ours, "theirs": theirs,
            "killed": ledger.units_killed, "lost": ledger.units_lost,
        });
        if let Some(out) = &mut self.out {
            writeln!(out, "{row}").unwrap();
        }
        let wing: usize = (soldiers.iter())
            .filter(|unit| matches!(unit.kind.as_str(), "bomber" | "jet_bomber"))
            .count();
        let fighting: Vec<usize> = (0..g.players.len())
            .filter(|&id| id != pid && g.players[id].is_major() && g.is_at_war(pid, id))
            .collect();
        let mut campaigns = CAMPAIGNS.lock().unwrap();
        let c = campaigns.entry((self.seed, pid)).or_default();
        c.took.extend(taken.iter().map(|_| g.turn));
        c.lost.extend(gone.iter().map(|_| g.turn));
        c.wars.extend(fighting.iter().filter(|id| !c.fighting.contains(id)).map(|&id| (g.turn, id)));
        c.fighting = fighting;
        c.wing = c.wing.max(wing);
        for (slot, least) in c.bombers.iter_mut().zip([1, 3]) {
            if wing >= least {
                slot.get_or_insert(g.turn);
            }
        }
        if g.turn % 20 == 0 {
            c.techs.push(g.players[pid].techs.len());
            // Aluminum: banked, a turn, and the most another major banks.
            let aluminum = civvis::name::Name::new("aluminum");
            let richest = (0..g.players.len())
                .filter(|&id| id != pid && g.players[id].is_major() && g.players[id].alive)
                .map(|id| g.strategic_stockpile(id, aluminum))
                .fold(0.0, f64::max);
            c.metal.push([
                g.strategic_stockpile(pid, aluminum).round(),
                g.strategic_resource_rate(pid, "aluminum").round(),
                richest.round(),
            ]);
            let best = (0..g.players.len())
                .filter(|&id| id != pid && g.players[id].is_major() && g.players[id].alive)
                .map(|id| g.military_power(id))
                .fold(1.0, f64::max);
            c.power.push((g.military_power(pid) / best * 100.0).round() / 100.0);
        }
        drop(campaigns);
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
            self.dawn = Self::planes(g, pid);
        }
        self.inner.take_turn(g, pid);
        if self.measured {
            self.write(g, pid);
        }
    }
}
