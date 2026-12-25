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
//! land soldiers with it, then turns the builds of its cities into soldiers,
//! city by city, until it is there. A chair at the live army is left alone.
use crate::game::{Action, Game, Item};
use crate::name::Name;
use crate::shared_sort::SharedSort;

use super::roll;

/// Gold a chair keeps: the live treasury stands near 50.
const RESERVE: f64 = 60.0;

/// `Game::military_power` counts the treasury at this rate; the live curve
/// was read without it.
const GOLD_IN_POWER: f64 = 0.0835;

/// The mean army of a live RHAI v5 rival at Deity, by raw turn: strength
/// without the treasury, 33 games of 2026-12-20..22. The first and last points
/// are extrapolated.
const LIVE_ARMY: [(u32, f64); 12] = [
    (1, 100.0),
    (20, 230.0),
    (30, 324.0),
    (40, 456.0),
    (50, 637.0),
    (60, 828.0),
    (80, 1063.0),
    (100, 1265.0),
    (120, 1624.0),
    (140, 2132.0),
    (150, 2301.0),
    (160, 2364.0),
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

/// How many soldiers a live RHAI v5 rival has at Deity, by raw turn: its
/// strength over the mean strength of those in sight, 47 games of 12-20..24.
const LIVE_SOLDIERS: [(u32, f64); 8] = [
    (1, 6.0),
    (10, 8.0),
    (20, 13.0),
    (30, 20.0),
    (40, 22.0),
    (60, 26.0),
    (100, 27.0),
    (150, 32.0),
];

/// Bring chair `pid` toward [`live_army`]. See the module.
pub fn raise(g: &mut Game, pid: usize, seed: u64) {
    let heads = super::scratch_dial("CIVVIS_HEADS", 0.0);
    if heads > 0.0 {
        let most = (heads * between(&LIVE_SOLDIERS, g.turn)).round() as usize;
        let mut force: Vec<(f64, u32)> = g
            .player_unit_ids(pid)
            .into_iter()
            .filter_map(|uid| {
                let spec = &g.rules.units[g.units.get(&uid)?.kind];
                // Its Scouts go last: they find our seat.
                let last = if spec.promotion_class == "recon" { 1_000.0 } else { 0.0 };
                (spec.strength > 0.0).then(|| (last + spec.strength.max(spec.ranged_strength), uid))
            })
            .collect();
        if force.len() >= most {
            force.sort_by_shared(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            for &(_, unit) in force.iter().take(force.len() - most) {
                let _ = g.apply(pid, &Action::DisbandUnit { unit });
            }
            if super::scratch_dial("CIVVIS_SWAP", 0.0) > 0.0 && army(g, pid) < live_army(g.turn) {
                raise_to(g, pid, seed, live_army(g.turn));
                return;
            }
            upgrade_the_oldest(g, pid);
            return;
        }
    }
    raise_to(g, pid, seed, live_army(g.turn));
}

fn between(points: &[(u32, f64)], turn: u32) -> f64 {
    let after = points.partition_point(|&(at, _)| at < turn);
    if after == 0 {
        return points[0].1;
    }
    let Some(&(to, high)) = points.get(after) else {
        return points[after - 1].1;
    };
    let (from, low) = points[after - 1];
    low + (high - low) * f64::from(turn - from) / f64::from(to - from)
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
        for &unit in picks.iter().take(3) {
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
    oldest.sort_by_shared(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    for (_, unit) in oldest {
        if g.players[pid].gold < RESERVE {
            break;
        }
        let _ = g.apply(pid, &Action::UpgradeUnit { unit });
    }
}

/// The land soldiers `city` can train, strongest first, of the kind `draw`
/// (in `[0, 1)`) names: siege one time in five, a shooter two, a front-liner
/// two.
fn soldiers(g: &Game, pid: usize, city: u32, draw: f64) -> Vec<Name> {
    let slot = (draw * 5.0) as u32;
    let mut picks: Vec<(Name, f64)> = g
        .rules
        .units
        .iter()
        .filter(|(_, spec)| {
            let land = spec.domain.as_deref().is_none_or(|domain| domain == "land");
            spec.class == "military" && land && spec.strength > 0.0
        })
        .filter(|(_, spec)| match slot {
            0 => spec.siege,
            1 | 2 => spec.ranged_strength > 0.0 && !spec.siege,
            _ => spec.ranged_strength <= 0.0,
        })
        .map(|(name, spec)| (*name, spec.strength.max(spec.ranged_strength)))
        .filter(|(name, _)| g.can_produce(pid, city, &Item::Unit { unit: *name }))
        .collect();
    picks.sort_by_shared(|a, b| {
        b.1.total_cmp(&a.1)
            .then_with(|| a.0.as_str().cmp(b.0.as_str()))
    });
    picks.into_iter().map(|(name, _)| name).collect()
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
            let _ = crate::hex::neighbors(home)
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
}
