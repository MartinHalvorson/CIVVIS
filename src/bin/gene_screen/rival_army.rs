//! ⭐ `--rival-mod rhai-5-live` (2026-12-22): the rival chairs keep the army
//! live RHAI v5 keeps.
//!
//! **Why.** The field `--rival-mod rhai-5 --rival-host-tactics
//! --rival-war-pace 1500` opens as many wars on our seat as live RHAI does
//! (1.9 a game by turn 100) and its games match the live ones to about turn
//! 60. Then it stops hurting: by turn 100 our seat had lost 0.55 cities a game
//! and lived in 94% of games, against 2.03 and 64% in the 33 live 6-player
//! Deity games of 12-20..22. The chairs play our deployment genome, which
//! techs and builds wonders; RHAI arms. At turn 50 the chairs' army stood at
//! 365 against the live 637.
//!
//! **What it does.** At the start of its turn a chair whose army is below
//! [`live_army`] raises its oldest soldiers with Gold over [`RESERVE`], buys
//! soldiers or ships with it, then turns the builds of its cities into soldiers,
//! city by city, until it is there. A chair at the live army is left alone.
use civvis::game::{Action, Game, Item};
use civvis::name::Name;

use super::rival_war_pace::roll;

/// Gold a chair keeps: the live treasury stands near 50.
const RESERVE: f64 = 60.0;

/// `Game::military_power` counts the treasury at this rate; the live curve
/// was read without it.
const GOLD_IN_POWER: f64 = 0.0835;

/// The mean army of a live RHAI v5 rival at Deity, by raw turn: strength
/// without the treasury, 33 games of 2026-12-20..22. The first and last points
/// are extrapolated.
const LIVE_ARMY: [(u32, f64); 7] = [
    (1, 100.0),
    (20, 220.0),
    (30, 320.0),
    (50, 637.0),
    (70, 1002.0),
    (100, 1275.0),
    (150, 1700.0),
];

/// [`LIVE_ARMY`] on raw `turn`, straight between its points.
pub fn live_army(turn: u32) -> f64 {
    let after = LIVE_ARMY.partition_point(|&(at, _)| at < turn);
    if after == 0 {
        return LIVE_ARMY[0].1;
    }
    let Some(&(to, high)) = LIVE_ARMY.get(after) else {
        return LIVE_ARMY[after - 1].1;
    };
    let (from, low) = LIVE_ARMY[after - 1];
    low + (high - low) * f64::from(turn - from) / f64::from(to - from)
}

/// The chair's army, as [`LIVE_ARMY`] counts it.
pub fn army(g: &Game, pid: usize) -> f64 {
    g.military_power(pid) - g.players[pid].gold.max(0.0) * GOLD_IN_POWER
}

/// Bring chair `pid` toward [`live_army`]. See the module.
pub fn raise(g: &mut Game, pid: usize, seed: u64) {
    raise_to(g, pid, seed, live_army(g.turn));
}

fn raise_to(g: &mut Game, pid: usize, seed: u64, want: f64) {
    if army(g, pid) >= want {
        return;
    }
    upgrade_the_oldest(g, pid);
    for (index, city) in g.player_city_ids(pid).into_iter().enumerate() {
        if army(g, pid) >= want {
            return;
        }
        let picks = soldiers(g, pid, city, roll(seed, g.turn, pid, index));
        // An unaffordable ship must not crowd out any of the three
        // land purchases the chair would have tried at this port.
        let ships = picks
            .iter()
            .take_while(|&&u| g.rules.units[u].domain.as_deref() == Some("sea"))
            .count();
        for &unit in picks.iter().take(ships + 3) {
            if g.players[pid].gold < RESERVE {
                break;
            }
            let buy = Action::Buy {
                city,
                unit,
                formation: 0,
                currency: "gold".into(),
            };
            if g.apply(pid, &buy).is_ok() {
                break;
            }
        }
        let arming = g
            .cities
            .get(&city)
            .is_some_and(|c| matches!(c.queue.first(), Some(Item::Unit { .. })));
        if let (false, true, Some(&unit)) = (arming, army(g, pid) < want, picks.first()) {
            let item = Item::Unit { unit };
            let _ = g.apply(pid, &Action::Produce { city, item });
        }
    }
}

/// Upgrade the weakest soldiers first while the treasury stands over
/// [`RESERVE`]; the engine refuses what cannot be upgraded.
fn upgrade_the_oldest(g: &mut Game, pid: usize) {
    let mut oldest: Vec<(f64, u32)> = g
        .player_unit_ids(pid)
        .into_iter()
        .filter_map(|uid| {
            let spec = &g.rules.units[g.units.get(&uid)?.kind];
            (spec.class == "military").then(|| (spec.strength.max(spec.ranged_strength), uid))
        })
        .collect();
    oldest.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    for (_, unit) in oldest {
        if g.players[pid].gold < RESERVE {
            break;
        }
        let _ = g.apply(pid, &Action::UpgradeUnit { unit });
    }
}

/// One siege, two ranged and two melee draws in five. At an open port
/// one ranged draw and one melee draw prefer a ship of that role. Keep
/// the original land choices as fallback when ships are locked or a
/// purchase fails. No extra purchase, queue or army allowance.
fn soldiers(g: &Game, pid: usize, city: u32, draw: f64) -> Vec<Name> {
    let slot = (draw * 5.0) as u32;
    let port = matches!(slot, 1 | 3)
        && g.nbrs(g.cities[&city].pos).into_iter().any(|p| {
            g.map.get(p).is_some_and(|tile| {
                matches!(tile.terrain.as_str(), "coast" | "ocean") && g.rules.is_passable(tile)
            })
        });
    let mut picks: Vec<_> = g
        .rules
        .units
        .iter()
        .filter_map(|(&name, spec)| {
            if spec.class != "military" || spec.strength <= 0.0 {
                return None;
            }
            let ship = match spec.domain.as_deref() {
                None | Some("land") => false,
                Some("sea") if port => true,
                _ => return None,
            };
            let role = if ship {
                matches!(
                    (slot, spec.promotion_class.as_str()),
                    (1, "naval_ranged") | (3, "naval_melee")
                )
            } else {
                match slot {
                    0 => spec.siege,
                    1 | 2 => spec.ranged_strength > 0.0 && !spec.siege,
                    _ => spec.ranged_strength <= 0.0,
                }
            };
            (role && g.can_produce(pid, city, &Item::Unit { unit: name })).then_some((
                name,
                ship,
                spec.strength.max(spec.ranged_strength),
            ))
        })
        .collect();
    picks.sort_by(|a, b| {
        b.1.cmp(&a.1)
            .then_with(|| b.2.total_cmp(&a.2))
            .then_with(|| a.0.as_str().cmp(b.0.as_str()))
    });
    picks.into_iter().map(|(name, _, _)| name).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chair_with_a_city(turn: u32) -> Game {
        let mut g = Game::new_full(2, 40, 30, 44_800_000, 250, 0, false);
        g.current = 1;
        let settler = g
            .player_unit_ids(1)
            .into_iter()
            .find(|uid| g.units[uid].kind == "settler")
            .expect("fixture: a settler");
        g.apply(1, &Action::FoundCity { unit: settler })
            .expect("fixture: a city");
        // A city with a soldier in it has no room for a bought one.
        let home = g.cities[&g.player_city_ids(1)[0]].pos;
        for unit in g.player_unit_ids(1) {
            let _ = civvis::hex::neighbors(home)
                .into_iter()
                .find(|&to| g.apply(1, &Action::Move { unit, to }).is_ok());
        }
        g.turn = turn;
        g
    }

    /// A seed whose draw for the chair's first city on turn 50 is a
    /// front-liner: a city with no siege tech trains nothing on a siege draw.
    fn front_line_seed() -> u64 {
        (0..)
            .find(|&seed| roll(seed, 50, 1, 0) >= 0.6)
            .expect("a front-line draw")
    }

    #[test]
    fn the_curve_reads_its_points_and_runs_straight_between_them() {
        for (turn, army) in LIVE_ARMY {
            assert_eq!(live_army(turn), army);
        }
        assert_eq!(live_army(0), 100.0);
        assert_eq!(live_army(40), (320.0 + 637.0) / 2.0);
        assert_eq!(live_army(400), 1700.0);
    }

    #[test]
    fn a_chair_short_of_the_live_army_buys_and_trains_soldiers() {
        let mut g = chair_with_a_city(50);
        g.players[1].gold = 1_000.0;
        let before = (army(&g, 1), g.player_unit_ids(1).len());
        raise(&mut g, 1, front_line_seed());
        assert!(army(&g, 1) > before.0, "{} -> {}", before.0, army(&g, 1));
        assert!(g.player_unit_ids(1).len() > before.1);
        assert!(g.players[1].gold < 1_000.0);
        let city = g.player_city_ids(1)[0];
        assert!(
            matches!(g.cities[&city].queue.first(), Some(Item::Unit { unit })
                if g.rules.units[*unit].class == "military"),
            "{:?}",
            g.cities[&city].queue.first()
        );
    }

    #[test]
    fn a_chair_with_the_army_it_wants_is_left_alone() {
        let mut g = chair_with_a_city(50);
        g.players[1].gold = 1_000.0;
        let before = g.player_unit_ids(1).len();
        let has = army(&g, 1);
        raise_to(&mut g, 1, 7, has);
        assert_eq!(g.player_unit_ids(1).len(), before);
        assert_eq!(g.players[1].gold, 1_000.0);
        raise(&mut g, 1, front_line_seed());
        assert!(g.players[1].gold < 1_000.0, "short of the live army");
    }

    #[test]
    fn only_an_open_coast_can_trade_a_land_draw_for_a_ship() {
        let mut g = chair_with_a_city(50);
        let city = g.player_city_ids(1)[0];
        let near = g.nbrs(g.cities[&city].pos);
        for &p in near.iter() {
            let tile = g.map.tiles.get_mut(&p).unwrap();
            tile.terrain = civvis::name!("plains");
            tile.feature = None;
        }
        let draw = |g: &Game, slot: u32| soldiers(g, 1, city, (slot as f64 + 0.5) / 5.0);
        let land = draw(&g, 3);
        assert!(!land.is_empty());
        g.map.tiles.get_mut(&near[0]).unwrap().terrain = civvis::name!("coast");
        assert_eq!(draw(&g, 3), land, "no Sailing");
        g.players[1].techs.insert(civvis::name!("sailing"));
        let first = draw(&g, 3);
        assert_eq!(g.rules.units[first[0]].promotion_class, "naval_melee");
        assert_eq!(&first[1..], land.as_slice());
        assert_eq!(draw(&g, 4), land);
        assert_eq!(draw(&g, 1), draw(&g, 2), "no Shipbuilding");
        g.players[1].techs.insert(civvis::name!("shipbuilding"));
        let shooters = draw(&g, 1);
        assert_eq!(g.rules.units[shooters[0]].promotion_class, "naval_ranged");
        assert_eq!(&shooters[1..], draw(&g, 2).as_slice());
        g.map.tiles.get_mut(&near[0]).unwrap().feature = Some(civvis::name!("ice"));
        assert_eq!(draw(&g, 3), land);
        g.map.tiles.get_mut(&near[0]).unwrap().terrain = civvis::name!("lake");
        g.map.tiles.get_mut(&near[0]).unwrap().feature = None;
        assert_eq!(draw(&g, 3), land);
    }

    #[test]
    fn a_galley_counts_toward_the_same_budget_and_army() {
        let mut g = chair_with_a_city(50);
        let city = g.player_city_ids(1)[0];
        let shore = g
            .nbrs(g.cities[&city].pos)
            .into_iter()
            .find(|p| !g.units.values().any(|u| u.pos == *p))
            .unwrap();
        let tile = g.map.tiles.get_mut(&shore).unwrap();
        tile.terrain = civvis::name!("coast");
        tile.feature = None;
        g.players[1].techs.insert(civvis::name!("sailing"));
        g.players[1].gold = 1_000.0;
        let seed = (0..)
            .find(|&s| (0.6..0.8).contains(&roll(s, 50, 1, 0)))
            .unwrap();
        let count = g.player_unit_ids(1).len();
        let target = army(&g, 1) + 1.0;
        let queue = g.cities[&city].queue.clone();
        raise_to(&mut g, 1, seed, target);
        assert_eq!(g.player_unit_ids(1).len(), count + 1);
        assert!(g
            .units
            .values()
            .any(|u| u.owner == 1 && g.rules.units[u.kind].promotion_class == "naval_melee"));
        assert!(g.players[1].gold < 1_000.0);
        assert!(army(&g, 1) >= target);
        assert_eq!(g.cities[&city].queue, queue);
    }
}
