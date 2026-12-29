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
//! city by city, until it is there.
//!
//! **And no more soldiers than live (2026-12-24).** A chair over the live army
//! was left alone, and its own AI builds on: at turn 80 the chairs had 40
//! soldiers, live rivals 28, with Warriors, Archers and Scouts of turn 10 still
//! among them. Nearly twice as many as live
//! stood within three tiles of our cities from turn 60 to 99, whatever the
//! assault rate, the approach rate or the length of the war footing. So a chair
//! with [`live_soldiers`] and the live army trains no more, upgrades its oldest,
//! and disbands the weakest over that number.
//!
//! **Old soldiers make way (2026-12-24).** At first such a chair trained no more
//! whatever its army was worth. Upgrades need Gold and the right technology, so
//! from turn 50 to 70 it stood at the live number with 13% to 15% less than the
//! live strength. Now it trains the best it can until it has that too, and its
//! weakest go the turn after.
//!
//! **A duel has its own army (2026-12-26).** With two civilizations the chair
//! keeps [`DUEL_ARMY`]: read off the six-player tables it had 40% more than the
//! live rival at King to turn 100.
//!
//! **A soldier our seat kills is missed for ten turns (2026-12-26).** A chair
//! under the live army turned every city's build into a soldier and bought more,
//! and a chair under the live number of soldiers kept every soldier its own play
//! trained, so it was back within the decade. `tools/rhai_refill.py` reads a
//! rival's army over the live curve before a decade, at its end and ten turns
//! on, by the soldiers our seat killed in it, and sets it against the rivals our
//! seat killed none of. A live RHAI v5 rival (46 six-player Deity games) stood
//! 18% and 8% under those after six or more kills (7.0 on average, 12 decades),
//! and 7% and 9% under after three to five (3.7, 31 decades). So a chair now
//! stays short of the live army and of the live number of soldiers by the
//! soldiers the measured seats killed, and [`LIVE_REFILL`] of what it is short
//! comes back a turn. See [`Losses`] and [`wanted`].
//!
//! **And for longer in a duel (2026-12-27).** A duel's chair was still back at
//! once, so a seat that beat an attack met the next one at full strength. In 50
//! live duels against v5 from Emperor up a rival that lost six or more soldiers
//! to our seat in ten turns stood 12% under the rivals that lost none at their
//! end, 8% ten turns on and level with them twenty turns on (52 decades); at
//! Prince and King, 14 duels, 35%, 40% and 29% (32). [`DUEL_REFILL`] and
//! [`LEAST_IN_A_DUEL`] are read off the kills and armies of those 64 duels.
//! [`DUEL_ARMY`] and [`DUEL_SOLDIERS`] are means over rivals that had lost
//! soldiers, so a chair that has lost none keeps more: both over [`DUEL_KEPT`].
//!
//! **The filmed match has its own army too (2026-12-27).** Six players at
//! Emperor and Quick speed ([`FILMED_ARMY`]) read the Online tables by raw turn,
//! so a chair was armed too early and stopped growing where the tables end:
//! 376, 810, 1362 and 1481 on turns 50, 100, 150 and 225, filmed 244, 553, 1294
//! and 2409. It was also back at once after a lost battle, so beating it was
//! worth nothing. It now misses its dead as a chair at Deity does.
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
/// without the treasury, 47 games of 2026-12-16..24 (33 at turn 50, 20 at turn
/// 150). The first point is extrapolated.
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

/// How many soldiers that army is: its strength over the mean strength of the
/// rival soldiers in sight in the same games, times 1.07, what the same sum
/// needs to give our own army's true number.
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

/// [`LIVE_ARMY`] at Prince: 39 filmed six-player Hot Seat games of
/// 2026-12-17..24 with three CIVVIS seats each. 42 to 75 rivals a point from
/// turn 50, 12 at turn 20; the first point is extrapolated.
const LIVE_ARMY_PRINCE: [(u32, f64); 9] = [
    (1, 40.0),
    (20, 64.0),
    (30, 89.0),
    (50, 213.0),
    (80, 460.0),
    (100, 557.0),
    (125, 709.0),
    (150, 895.0),
    (175, 1084.0),
];

/// [`LIVE_SOLDIERS`] at Prince: the rivals' own public count of military units
/// in the same games. For our seats that count is 3% over their true number.
/// The first point is extrapolated.
const LIVE_SOLDIERS_PRINCE: [(u32, f64); 8] = [
    (1, 4.0),
    (30, 6.1),
    (40, 8.7),
    (50, 10.0),
    (80, 14.8),
    (100, 15.8),
    (125, 17.7),
    (175, 18.5),
];

/// The mean army of a filmed RHAI v5 rival in a game of
/// [`super::rival_cities::filmed`]'s kind, by raw turn, without the treasury:
/// the games and rivals of its city curve. The tables above were read at Online
/// speed: at Quick a chair on them had half again the filmed army on turns 50
/// to 100, and three fifths of it on turn 225.
const FILMED_ARMY: [(u32, f64); 16] = [
    (1, 60.0),
    (20, 109.0),
    (30, 150.0),
    (40, 176.0),
    (50, 224.0),
    (60, 300.0),
    (80, 449.0),
    (100, 552.0),
    (110, 685.0),
    (125, 849.0),
    (140, 995.0),
    (150, 1287.0),
    (175, 1345.0),
    (200, 1731.0),
    (225, 2377.0),
    (240, 2996.0),
];

/// How many soldiers [`FILMED_ARMY`] is, as [`LIVE_SOLDIERS`] is of
/// [`LIVE_ARMY`]. Our own army's true number comes out 1% to 9% from it.
const FILMED_SOLDIERS: [(u32, f64); 11] = [
    (1, 4.0),
    (20, 6.6),
    (30, 10.2),
    (50, 13.4),
    (80, 15.4),
    (100, 18.2),
    (125, 23.2),
    (150, 28.0),
    (200, 29.5),
    (225, 34.2),
    (240, 39.9),
];

/// The mean army and number of soldiers of a filmed RHAI v5.224 rival in a game
/// of [`super::rival_cities::of_ten`]'s kind, by raw turn: the games and rivals
/// of its city curve, the soldiers from the 4 games whose viewer counted them.
const TEN_ARMY: [(u32, f64); 16] = [
    (1, 80.0),
    (10, 132.0),
    (20, 262.0),
    (30, 369.0),
    (40, 449.0),
    (50, 669.0),
    (60, 983.0),
    (70, 1265.0),
    (80, 1531.0),
    (90, 1849.0),
    (100, 2084.0),
    (110, 2336.0),
    (120, 2896.0),
    (130, 3341.0),
    (140, 4400.0),
    (150, 4558.0),
];
const TEN_SOLDIERS: [(u32, f64); 11] = [
    (1, 4.0),
    (10, 6.0),
    (20, 11.2),
    (30, 15.5),
    (40, 17.8),
    (50, 23.7),
    (60, 30.2),
    (70, 35.1),
    (100, 38.1),
    (130, 43.4),
    (150, 51.0),
];

/// The turns [`DUEL_ARMY`] and [`DUEL_SOLDIERS`] are read at.
const DUEL_TURNS: [u32; 14] = [1, 20, 30, 40, 50, 60, 80, 100, 125, 150, 175, 200, 225, 249];

/// The mean army of a live RHAI v5 rival in a two-player game, Prince to
/// Deity: its strength without the treasury in 7, 7, 13, 13 and 24 duels of
/// 2026-12-16..22 (Pangaea, Duel size, Online), over the games still played on
/// that turn. The first point is extrapolated, a mean that falls again is held
/// level, and so is one of under three games. No Immortal game had met the
/// rival by turn 20 and two by turn 30: those points lie midway between
/// Emperor and Deity.
///
/// ⚠ `rival_mods` tells RHAI's versions apart: `rhai` is 3.2.8. Until
/// 2026-12-27 the duel tables were means over 64 games of it as well, and v5 is
/// far stronger: at Emperor on turn 100 an army of 1349 against 871, and 14.2
/// cities against 10.7.
const DUEL_ARMY: [[f64; 14]; 5] = [
    [
        30., 69., 107., 190., 263., 323., 467., 503., 625., 685., 878., 878., 878., 878.,
    ],
    [
        50., 137., 152., 238., 287., 370., 602., 755., 1011., 1011., 1370., 1370., 1391., 1543.,
    ],
    [
        70., 199., 259., 337., 443., 626., 884., 1349., 1460., 2121., 2694., 2694., 3527., 3527.,
    ],
    [
        85., 217., 298., 332., 484., 657., 1191., 1499., 2066., 3142., 3283., 3283., 4252., 6918.,
    ],
    [
        100., 234., 337., 485., 687., 938., 1402., 1725., 2292., 3529., 5067., 7202., 7364., 10711.,
    ],
];

/// The soldiers of [`DUEL_ARMY`], by the rival's own public count.
const DUEL_SOLDIERS: [[f64; 14]; 5] = [
    [
        2.0, 4.0, 6.7, 10.4, 13.4, 14.6, 16.3, 16.3, 16.3, 16.3, 16.3, 16.3, 16.3, 16.3,
    ],
    [
        3.0, 8.0, 9.2, 12.4, 13.4, 14.8, 19.9, 21.0, 23.3, 23.3, 23.3, 23.3, 23.3, 23.3,
    ],
    [
        4.0, 10.3, 14.2, 15.1, 16.5, 21.2, 25.9, 30.2, 30.2, 30.4, 37.0, 37.0, 39.3, 39.3,
    ],
    [
        5.0, 11.3, 14.0, 15.3, 18.0, 21.8, 29.7, 31.5, 31.7, 38.1, 38.1, 38.1, 45.6, 73.0,
    ],
    [
        6.0, 12.3, 16.9, 19.7, 25.4, 30.0, 34.1, 34.6, 34.6, 41.8, 50.0, 79.0, 79.0, 91.0,
    ],
];

/// The share of a duel chair's missing soldiers that comes back in a turn. From
/// 64 live duels against v5, each rival's army beside the soldiers our seat had
/// killed: of 3%, 5% and 8% it fits best at Prince and King, and as well as 8%
/// from Emperor up.
pub const DUEL_REFILL: f64 = 0.05;

/// The least of its army a duel chair's losses leave it wanting, fitted with
/// [`DUEL_REFILL`].
const LEAST_IN_A_DUEL: f64 = 0.5;

/// How far over the army it wants a duel's chair may stand before it drops
/// soldiers.
const DUEL_ARMY_SLACK: f64 = 1.05;

/// The mean share of its soldiers a live duel rival had kept from our seat by
/// [`DUEL_TURNS`], on [`DUEL_REFILL`] and [`LEAST_IN_A_DUEL`]: Prince and King
/// (14 duels), then Emperor to Deity (50).
const DUEL_KEPT: [[f64; 14]; 2] = [
    [
        1.00, 1.00, 1.00, 0.99, 1.00, 0.94, 0.91, 0.89, 0.80, 0.69, 0.69, 0.58, 0.64, 0.69,
    ],
    [
        1.00, 1.00, 1.00, 1.00, 0.99, 0.98, 0.96, 0.92, 0.87, 0.88, 0.91, 0.92, 0.98, 1.00,
    ],
];

/// Whether two civilizations started this game: [`DUEL_ARMY`]'s setup.
pub(super) fn is_a_duel(g: &Game) -> bool {
    g.players.iter().filter(|player| player.is_major()).count() == 2
}

/// A duel table's row for `order` (Prince 3, Deity 7) on raw `turn`.
pub(super) fn in_a_duel(table: &[[f64; 14]; 5], order: usize, turn: u32) -> f64 {
    on_duel_turns(&table[order.clamp(3, 7) - 3], turn)
}

/// [`DUEL_KEPT`] for `order` on raw `turn`.
fn duel_kept(order: usize, turn: u32) -> f64 {
    on_duel_turns(&DUEL_KEPT[usize::from(order >= 5)], turn)
}

/// `row`, read at [`DUEL_TURNS`], on raw `turn`.
fn on_duel_turns(row: &[f64; 14], turn: u32) -> f64 {
    let mut points = [(0, 0.0); 14];
    for (point, at) in points.iter_mut().zip(DUEL_TURNS.into_iter().zip(*row)) {
        *point = at;
    }
    on_the_line(&points, turn)
}

/// The live army on raw `turn` at `order` on the ladder (Prince 3, Deity 7).
pub fn live_army(order: usize, turn: u32) -> f64 {
    at_level(order, &LIVE_ARMY_PRINCE, &LIVE_ARMY, turn)
}

/// The live number of soldiers at `order` on raw `turn`, whole soldiers.
fn live_soldiers(order: usize, turn: u32) -> usize {
    at_level(order, &LIVE_SOLDIERS_PRINCE, &LIVE_SOLDIERS, turn).round() as usize
}

/// No live RHAI has been read between Prince and Deity: a level there is as far
/// between the two as it is on the ladder, and one below Prince plays Prince's.
fn at_level(order: usize, prince: &[(u32, f64)], deity: &[(u32, f64)], turn: u32) -> f64 {
    let (low, high) = (on_the_line(prince, turn), on_the_line(deity, turn));
    low + (high - low) * (order.clamp(3, 7) - 3) as f64 / 4.0
}

/// `points` on raw `turn`, straight between them and level outside.
pub(super) fn on_the_line(points: &[(u32, f64)], turn: u32) -> f64 {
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

/// The chair's army, as [`LIVE_ARMY`] counts it.
pub fn army(g: &Game, pid: usize) -> f64 {
    g.military_power(pid) - g.players[pid].gold.max(0.0) * GOLD_IN_POWER
}

/// The share of the soldiers a chair is short, for the ones the measured seats
/// killed, that comes back in a turn. Kills spread over a decade leave 71% of
/// themselves at its end and 31% ten turns on. Live, seven kills of a rival's 25
/// soldiers left 18% and 8% of its army missing; at this rate that is 20% and
/// 9%.
pub const LIVE_REFILL: f64 = 0.08;

/// The least of the live army and of the live number of soldiers a chair's
/// losses leave it wanting. The live rivals our seat killed six or more
/// soldiers of in a decade ended it at 69% of the live curve.
const LEAST_OF_LIVE: f64 = 0.4;

/// The soldiers a chair is short of the live number for the ones the measured
/// seats killed. See the module.
#[derive(Clone, Debug, Default)]
pub struct Losses {
    /// The chair's soldiers the measured seats had killed by its last turn.
    killed: u32,
    /// The soldiers it is short.
    short: f64,
}

impl Losses {
    /// The soldiers the chair is short of the live number.
    pub fn short(&self) -> f64 {
        self.short
    }

    /// Take this turn's share back, `refill`, and add the soldiers the measured
    /// seats killed since the chair's last turn
    /// (`CombatLedger::units_lost_to_seat`).
    fn settle(&mut self, g: &Game, pid: usize, targets: &[usize], refill: f64) {
        let killed_now: u32 = targets
            .iter()
            .filter(|&&target| target != pid)
            .map(|&target| g.units_lost_to_seat(pid, target))
            .sum();
        let killed = killed_now.saturating_sub(self.killed);
        self.killed = killed_now;
        self.short = self.short * (1.0 - refill) + f64::from(killed);
    }
}

/// The share of its `most` soldiers a chair that is `short` of them keeps,
/// never under `least`.
fn share_kept(most: f64, short: f64, least: f64) -> f64 {
    (1.0 - short / most).max(least)
}

/// The army and the number of soldiers a chair that is `short` soldiers wants
/// of the live `army` and the live number `most`: both less the same share.
///
/// The number matters as much as the army. A chair's own play trains soldiers
/// all game (a quarter of its cities have one in hand on any turn) and the
/// pace drops the weakest over the live number. So a chair that lost eight of
/// its 23 soldiers in ten turns and was only asked for a smaller army ended
/// them with 83% of the live number and 9% under the chairs that lost none,
/// where a live rival is 18% under.
fn wanted(army: f64, most: usize, short: f64) -> (f64, usize) {
    let kept = share_kept(most.max(1) as f64, short, LEAST_OF_LIVE);
    (army * kept, ((most as f64 * kept).round() as usize).max(1))
}

/// The army and the number of soldiers a duel's chair wants: the live means over
/// the share the live rivals had kept, times the share this chair has.
fn duel_wanted(order: usize, turn: u32, short: f64) -> (f64, usize) {
    let most = in_a_duel(&DUEL_SOLDIERS, order, turn);
    let kept = share_kept(most, short, LEAST_IN_A_DUEL) / duel_kept(order, turn);
    (
        in_a_duel(&DUEL_ARMY, order, turn) * kept,
        (most * kept).round().max(3.0) as usize,
    )
}

/// The army and the number of soldiers a chair of the filmed match wants: its
/// own share of the filmed means, less its dead.
fn filmed_wanted(g: &Game, pid: usize, losses: &Losses) -> (f64, usize) {
    let share = super::rival_cities::filmed_share(g, pid);
    wanted(
        on_the_line(&FILMED_ARMY, g.turn) * share,
        (on_the_line(&FILMED_SOLDIERS, g.turn) * share).round() as usize,
        losses.short,
    )
}

/// Bring chair `pid` toward [`live_army`] and hold it to [`live_soldiers`]. See
/// the module. `targets` are the measured seats.
pub fn keep(g: &mut Game, pid: usize, seed: u64, losses: &mut Losses, targets: &[usize]) {
    let order = g.difficulty_spec().order;
    let mix = super::rival_cities::follows(g);
    // The live refill was read in duels and where the live curves were:
    // elsewhere a chair is back at once, as before.
    let (want, most) = if is_a_duel(g) {
        losses.settle(g, pid, targets, DUEL_REFILL);
        duel_wanted(order, g.turn, losses.short)
    } else if super::rival_cities::filmed(g) {
        losses.settle(g, pid, targets, LIVE_REFILL);
        filmed_wanted(g, pid, losses)
    } else if super::rival_cities::of_ten(g) {
        losses.settle(g, pid, targets, LIVE_REFILL);
        let share = super::rival_cities::ten_army_share(g, pid);
        wanted(
            on_the_line(&TEN_ARMY, g.turn) * share,
            (on_the_line(&TEN_SOLDIERS, g.turn) * share).round() as usize,
            losses.short,
        )
    } else {
        let (want, most) = (live_army(order, g.turn), live_soldiers(order, g.turn));
        if mix {
            losses.settle(g, pid, targets, LIVE_REFILL);
            let share = super::rival_cities::live_army_share(g, pid);
            wanted(
                want * share,
                (most as f64 * share).round() as usize,
                losses.short,
            )
        } else {
            (want, most)
        }
    };
    let full = hold_to(g, pid, most, mix);
    // One that drops soldiers for their strength arms no city on that turn.
    if is_a_duel(g) && trim_to(g, pid, want * DUEL_ARMY_SLACK) {
        return;
    }
    if full && army(g, pid) >= want {
        upgrade_the_oldest(g, pid);
    } else {
        raise_to(g, pid, seed, want, mix);
    }
}

/// The share of a live rival's land soldiers that is siege, shooters and the
/// front line: what our seat saw of them from turn 40 to turn 60 in 44 live
/// Deity games (Catapults 8% then 15% of them, Crossbowmen, Archers and
/// Skirmishers 23% then 17%).
const LIVE_MIX: [f64; 3] = [0.12, 0.22, 0.66];

/// The share of a live rival's fighters that is a ship, by raw turn: its
/// military units in our seat's sight, each counted once a game in each ten
/// turns (`tools/rhai_fleet.py`, 31 to 44 live Deity games from turn 20; the
/// last point is turns 80 to 99 together). None in the 16 games that saw a
/// rival's unit before turn 20. Galleys first, Quadriremes from turn 40,
/// Caravels from turn 60, Frigates from turn 90.
const LIVE_SHIPS: [(u32, f64); 8] = [
    (15, 0.0),
    (25, 0.09),
    (35, 0.08),
    (45, 0.15),
    (55, 0.18),
    (65, 0.20),
    (75, 0.28),
    (85, 0.31),
];

/// Siege, shooters, the front line and ships as shares of a chair's fighters
/// on raw `turn`: [`LIVE_MIX`] of what [`LIVE_SHIPS`] leaves.
fn shares(turn: u32) -> [f64; 4] {
    let ships = on_the_line(&LIVE_SHIPS, turn);
    let land = 1.0 - ships;
    [
        LIVE_MIX[0] * land,
        LIVE_MIX[1] * land,
        LIVE_MIX[2] * land,
        ships,
    ]
}

/// Which of [`LIVE_MIX`] a land unit is.
fn part(spec: &crate::rules::UnitSpec) -> usize {
    if spec.siege {
        0
    } else if spec.ranged_strength > 0.0 {
        1
    } else {
        2
    }
}

/// Which of [`shares`] a unit is: a ship is the fourth.
fn kind_of(spec: &crate::rules::UnitSpec) -> usize {
    if spec.domain.as_deref() == Some("sea") {
        3
    } else {
        part(spec)
    }
}

/// Which kind goes first when two are as far from their share: the front line
/// (what any city can train again), then ships, shooters and siege.
fn on_a_tie(kind: usize) -> usize {
    [0, 1, 3, 2][kind]
}

/// The ships `city` can train, strongest first. None for a city off the coast.
fn ships_of(g: &Game, pid: usize, city: u32) -> Vec<Name> {
    let mut picks: Vec<(Name, f64)> = g
        .rules
        .units
        .iter()
        .filter(|(_, spec)| {
            spec.class == "military" && spec.domain.as_deref() == Some("sea") && spec.strength > 0.0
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

/// Disband a duel chair's weakest soldiers until its army is no more than
/// `most`, down to the fewest a duel's chair keeps. Whether any went.
///
/// The number alone did not hold it: what our seat kills is the front line, and
/// what a chair drops over the number is its Warriors. In 100 duels at King it
/// stood 24% under the chairs that had lost none after six or more kills, and
/// 16% ten turns on, where a live rival is 39% and 46% under.
fn trim_to(g: &mut Game, pid: usize, most: f64) -> bool {
    let before = soldier_count(g, pid);
    let mut left = before;
    while left > 3 && army(g, pid) > most {
        hold_to(g, pid, left - 1, false);
        let now = soldier_count(g, pid);
        if now >= left {
            break;
        }
        left = now;
    }
    left < before
}

/// How many soldiers `pid` has, as [`hold_to`] counts them.
fn soldier_count(g: &Game, pid: usize) -> usize {
    g.player_unit_ids(pid)
        .into_iter()
        .filter(|uid| {
            g.units
                .get(uid)
                .is_some_and(|unit| g.rules.units[unit.kind].strength > 0.0)
        })
        .count()
}

/// Disband the chair's soldiers over `most`, its Scouts last. Whether it now
/// has that many.
///
/// The weakest go first, by the stronger of a unit's two ratings. With `mix`
/// (a game of the live curves) the weakest of the part it has most too many
/// of by [`LIVE_MIX`] goes first: by rating alone a chair dropped its Warriors
/// before its Archers and its Catapults before its Swordsmen, and stood on
/// turn 50 with 45% shooters and 2% siege.
fn hold_to(g: &mut Game, pid: usize, most: usize, mix: bool) -> bool {
    if mix {
        return hold_the_mix_to(g, pid, most);
    }
    let mut soldiers: Vec<(bool, f64, u32)> = g
        .player_unit_ids(pid)
        .into_iter()
        .filter_map(|uid| {
            let spec = &g.rules.units[g.units.get(&uid)?.kind];
            let scout = spec.promotion_class == "recon";
            let best = spec.strength.max(spec.ranged_strength);
            (spec.strength > 0.0).then_some((scout, best, uid))
        })
        .collect();
    let over = soldiers.len().saturating_sub(most);
    soldiers.sort_by_shared(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.2.cmp(&b.2)));
    for &(_, _, unit) in soldiers.iter().take(over) {
        let _ = g.apply(pid, &Action::DisbandUnit { unit });
    }
    soldiers.len() >= most
}

/// [`hold_to`] for a game of the live curves.
fn hold_the_mix_to(g: &mut Game, pid: usize, most: usize) -> bool {
    // Scout, part, rating, unit.
    let mut kept: Vec<(bool, usize, f64, u32)> = g
        .player_unit_ids(pid)
        .into_iter()
        .filter_map(|uid| {
            let spec = &g.rules.units[g.units.get(&uid)?.kind];
            let scout = spec.promotion_class == "recon";
            let best = spec.strength.max(spec.ranged_strength);
            (spec.strength > 0.0).then_some((scout, kind_of(spec), best, uid))
        })
        .collect();
    let total = kept.len();
    let shares = shares(g.turn);
    for _ in 0..total.saturating_sub(most) {
        let mut counts = [0usize; 4];
        for soldier in kept.iter().filter(|soldier| !soldier.0) {
            counts[soldier.1] += 1;
        }
        let fighters: usize = counts.iter().sum();
        let over = |kind: usize| counts[kind] as f64 - shares[kind] * fighters as f64;
        // The front line on a tie: it is what the chair can train again.
        let too_many = (0..4).filter(|&kind| counts[kind] > 0).max_by(|&a, &b| {
            over(a)
                .total_cmp(&over(b))
                .then(on_a_tie(a).cmp(&on_a_tie(b)))
        });
        let goes = kept
            .iter()
            .enumerate()
            .filter(|(_, soldier)| match too_many {
                Some(part) => !soldier.0 && soldier.1 == part,
                None => true,
            })
            .min_by(|a, b| a.1 .2.total_cmp(&b.1 .2).then(a.1 .3.cmp(&b.1 .3)))
            .map(|(at, _)| at);
        let Some(at) = goes else {
            break;
        };
        let (_, _, _, unit) = kept.remove(at);
        let _ = g.apply(pid, &Action::DisbandUnit { unit });
    }
    total >= most
}

fn raise_to(g: &mut Game, pid: usize, seed: u64, want: f64, mix: bool) {
    if army(g, pid) >= want {
        return;
    }
    upgrade_the_oldest(g, pid);
    for (index, city) in g.player_city_ids(pid).into_iter().enumerate() {
        if army(g, pid) >= want {
            return;
        }
        let picks = soldiers(g, pid, city, roll(seed, g.turn, pid, index), mix);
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
///
/// With `mix` (a game of the live curves) no draw names the kind: it is the
/// one the chair is most short of by [`LIVE_MIX`], and one its city cannot
/// train yet gives way to the next. A draw by the live shares was tried and
/// left the chairs' siege at 3% on turn 50 and 5% on turn 60: a chair at the
/// live number of soldiers trains little, so what it stood with before
/// Engineering stayed. This way it stands at 10% and 11%, as live rivals do
/// from turn 50.
fn soldiers(g: &Game, pid: usize, city: u32, draw: f64, mix: bool) -> Vec<Name> {
    if !mix {
        let wanted = [0, 1, 1, 2, 2][((draw * 5.0) as usize).min(4)];
        return soldiers_of(g, pid, city, wanted, false);
    }
    let mut counts = [0usize; 4];
    for uid in g.player_unit_ids(pid) {
        let Some(unit) = g.units.get(&uid) else {
            continue;
        };
        let spec = &g.rules.units[unit.kind];
        if spec.strength > 0.0 && spec.promotion_class != "recon" {
            counts[kind_of(spec)] += 1;
        }
    }
    // With the one it is about to train.
    let fighters = (counts.iter().sum::<usize>() + 1) as f64;
    let shares = shares(g.turn);
    let short = |kind: usize| shares[kind] * fighters - counts[kind] as f64;
    // The front line on a tie.
    let mut kinds = [0usize, 1, 2, 3];
    kinds.sort_by_shared(|&a, &b| {
        short(b)
            .total_cmp(&short(a))
            .then(on_a_tie(b).cmp(&on_a_tie(a)))
    });
    kinds
        .into_iter()
        // No ship before the live rivals have one.
        .filter(|&kind| shares[kind] > 0.0)
        .map(|kind| {
            if kind == 3 {
                ships_of(g, pid, city)
            } else {
                soldiers_of(g, pid, city, kind, true)
            }
        })
        .find(|picks| !picks.is_empty())
        .unwrap_or_default()
}

/// The land soldiers of one kind (0 siege, 1 shooters, 2 the front line) that
/// `city` can train, strongest first. A siege unit has no ranged rating, and
/// without `mix` it stands among the front-liners too, as it always did.
fn soldiers_of(g: &Game, pid: usize, city: u32, wanted: usize, mix: bool) -> Vec<Name> {
    let mut picks: Vec<(Name, f64)> = g
        .rules
        .units
        .iter()
        .filter(|(_, spec)| {
            let land = spec.domain.as_deref().is_none_or(|domain| domain == "land");
            spec.class == "military" && land && spec.strength > 0.0
        })
        .filter(|(_, spec)| match wanted {
            0 => spec.siege,
            1 => spec.ranged_strength > 0.0 && !spec.siege,
            _ => spec.ranged_strength <= 0.0 && !(mix && spec.siege),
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
        chair_with_a_city_on(44_800_000, turn)
    }

    /// The first of twenty maps whose chair, given Sailing, can train a
    /// Galley in its city.
    fn chair_with_a_port(turn: u32) -> Game {
        (44_800_000..44_800_020)
            .map(|map| {
                let mut g = chair_with_a_city_on(map, turn);
                g.players[1].techs.insert(Name::new("sailing"));
                g
            })
            .find(|g| {
                let unit = Name::new("galley");
                g.can_produce(1, g.player_city_ids(1)[0], &Item::Unit { unit })
            })
            .expect("fixture: a city on the coast")
    }

    fn chair_with_a_city_on(map: u64, turn: u32) -> Game {
        let mut g = Game::new_full(2, 40, 30, map, 250, 0, false);
        // The numbers these tests count on are Deity's.
        g.difficulty = "deity".into();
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
            assert_eq!(live_army(7, turn), army);
        }
        assert_eq!(live_army(7, 0), 100.0);
        assert_eq!(live_army(7, 45), (456.0 + 637.0) / 2.0);
        assert_eq!(live_army(7, 400), 2364.0);
        assert_eq!(live_soldiers(7, 50), 24);
    }

    #[test]
    fn a_harder_level_arms_more_and_below_prince_is_prince() {
        for (turn, army) in LIVE_ARMY_PRINCE {
            assert_eq!(live_army(3, turn), army);
            assert_eq!(live_army(0, turn), army);
            let armies = [3, 4, 5, 6, 7].map(|order| live_army(order, turn));
            assert!(armies.windows(2).all(|two| two[0] < two[1]), "{armies:?}");
            assert!(live_soldiers(3, turn) < live_soldiers(7, turn));
        }
        assert_eq!(live_army(5, 100), (557.0 + 1265.0) / 2.0);
        assert_eq!((live_soldiers(3, 100), live_soldiers(7, 100)), (16, 27));
    }

    #[test]
    fn a_filmed_games_chair_wants_the_filmed_army_and_misses_its_dead() {
        assert_eq!(on_the_line(&FILMED_ARMY, 100), 552.0);
        assert_eq!(on_the_line(&FILMED_ARMY, 330), 2996.0);
        for table in [&FILMED_ARMY[..], &FILMED_SOLDIERS[..]] {
            assert!(table
                .windows(2)
                .all(|pair| pair[0].0 < pair[1].0 && pair[0].1 <= pair[1].1));
        }
        let mut g = Game::new_full(6, 60, 38, 44_800_102, 330, 0, false);
        g.difficulty = "emperor".into();
        g.speed = "quick".into();
        g.turn = 100;
        g.seed = 3;
        g.handicap_exempt = [0, 2, 4].into_iter().collect();
        // The second chair of this seed is the middling one: the mean itself.
        let mut losses = Losses::default();
        assert_eq!(filmed_wanted(&g, 3, &losses), (552.0, 18));
        losses.short = 9.0;
        assert_eq!(filmed_wanted(&g, 3, &losses), (276.0, 9));
        let (strong, weak) = (
            filmed_wanted(&g, 1, &Losses::default()),
            filmed_wanted(&g, 5, &Losses::default()),
        );
        assert!((strong.0 / 552.0 - 1.4).abs() < 1e-9 && strong.1 == 25);
        assert!((weak.0 / 552.0 - 0.6).abs() < 1e-9 && weak.1 == 11);
    }

    #[test]
    fn a_duel_reads_its_own_curve() {
        for (order, army, soldiers) in [(3, 503.0, 16.3), (4, 755.0, 21.0), (7, 1725.0, 34.6)] {
            assert_eq!(in_a_duel(&DUEL_ARMY, order, 100), army);
            assert_eq!(in_a_duel(&DUEL_SOLDIERS, order, 100), soldiers);
        }
        assert_eq!(in_a_duel(&DUEL_ARMY, 4, 35), (152.0 + 238.0) / 2.0);
        assert_eq!(in_a_duel(&DUEL_ARMY, 7, 400), 10711.0);
        assert!(is_a_duel(&chair_with_a_city(1)));
        let six = Game::new_full(6, 40, 30, 44_800_000, 250, 0, false);
        assert!(!is_a_duel(&six));
    }

    #[test]
    fn a_chair_short_of_the_live_army_buys_and_trains_soldiers() {
        let mut g = chair_with_a_city(50);
        g.players[1].gold = 1_000.0;
        let before = (army(&g, 1), g.player_unit_ids(1).len());
        keep(&mut g, 1, front_line_seed(), &mut Losses::default(), &[0]);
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
    fn a_chair_over_the_live_number_drops_its_weakest_and_its_scouts_last() {
        let mut g = chair_with_a_city(1);
        let home = g.cities[&g.player_city_ids(1)[0]].pos;
        for kind in ["scout", "warrior", "slinger", "swordsman"] {
            for _ in 0..3 {
                g.spawn_unit(kind, 1, home);
            }
        }
        let count = |g: &Game, kind: &str| {
            g.units
                .values()
                .filter(|unit| unit.owner == 1 && unit.kind == kind)
                .count()
        };
        hold_to(&mut g, 1, 6, false);
        assert_eq!(count(&g, "scout"), 3, "Scouts go last");
        assert_eq!(count(&g, "swordsman"), 3);
        assert_eq!(count(&g, "warrior") + count(&g, "slinger"), 0);
        assert!(hold_to(&mut g, 1, 6, false), "it has the live number");
        assert!(!hold_to(&mut g, 1, 7, false), "it is one short");
    }

    #[test]
    fn at_the_live_curves_a_chair_drops_what_it_has_too_many_of() {
        let mut g = chair_with_a_city(1);
        let home = g.cities[&g.player_city_ids(1)[0]].pos;
        for (kind, many) in [("scout", 3), ("warrior", 4), ("archer", 6), ("catapult", 1)] {
            for _ in 0..many {
                g.spawn_unit(kind, 1, home);
            }
        }
        let count = |g: &Game, kind: &str| {
            g.units
                .values()
                .filter(|unit| unit.owner == 1 && unit.kind == kind)
                .count()
        };
        let soldiers = |g: &Game| {
            g.units
                .values()
                .filter(|unit| unit.owner == 1 && g.rules.units[unit.kind].strength > 0.0)
                .count()
        };
        let (warriors, most) = (count(&g, "warrior"), soldiers(&g) - 4);
        // By rating alone the four that go are Warriors: an Archer's stronger
        // rating is 25 and a Catapult's 25, a Warrior's 20.
        let mut by_rating = g.clone();
        assert!(hold_to(&mut by_rating, 1, most, false));
        assert_eq!(count(&by_rating, "warrior"), warriors - 4);
        assert_eq!(count(&by_rating, "archer"), 6);
        // By the live mix they are Archers: six shooters among eleven or
        // twelve is more than twice the live share.
        assert!(hold_to(&mut g, 1, most, true));
        assert_eq!(count(&g, "archer"), 2);
        assert_eq!(count(&g, "warrior"), warriors);
        assert_eq!(count(&g, "catapult"), 1);
        assert_eq!(count(&g, "scout"), 3, "Scouts go last");
        assert_eq!(soldiers(&g), most);
        assert!(!hold_to(&mut g, 1, most + 1, true), "it is one short");
    }

    #[test]
    fn at_the_live_curves_a_chair_trains_the_kind_it_is_most_short_of() {
        let mut g = chair_with_a_city(50);
        let city = g.player_city_ids(1)[0];
        let home = g.cities[&city].pos;
        for unit in g.player_unit_ids(1) {
            if g.rules.units[g.units[&unit].kind].strength > 0.0 {
                g.apply(1, &Action::DisbandUnit { unit })
                    .expect("fixture: no soldier of its own");
            }
        }
        fn is(g: &Game, picks: &[Name], wanted: usize) -> bool {
            !picks.is_empty()
                && picks
                    .iter()
                    .all(|unit| part(&g.rules.units[*unit]) == wanted)
        }
        // No soldier: the front line is two thirds of the live mix.
        let front = soldiers(&g, 1, city, 0.0, true);
        assert!(is(&g, &front, 2), "{front:?}");
        // Four Warriors and nothing else: a shooter.
        for _ in 0..4 {
            g.spawn_unit("warrior", 1, home);
        }
        let shooters = soldiers(&g, 1, city, 0.0, true);
        assert!(is(&g, &shooters, 1), "{shooters:?}");
        // Two Slingers beside them: siege is what it lacks most, and before
        // Engineering its city trains none, so the next kind it is short of.
        for _ in 0..2 {
            g.spawn_unit("slinger", 1, home);
        }
        assert_eq!(soldiers(&g, 1, city, 0.0, true), front);
        assert!(soldiers(&g, 1, city, 0.05, false).is_empty());
        g.players[1].techs.insert(Name::new("engineering"));
        let catapult = vec![Name::new("catapult")];
        assert_eq!(soldiers(&g, 1, city, 0.0, true), catapult);
        // No draw changes it.
        assert_eq!(soldiers(&g, 1, city, 0.99, true), catapult);
        // With a Catapult among seven it has its share of siege.
        g.spawn_unit("catapult", 1, home);
        assert_eq!(soldiers(&g, 1, city, 0.0, true), front);
        assert!(!front.contains(&Name::new("catapult")));
        // Off the live curves the draw names the kind, and a Catapult still
        // stands among the front-liners.
        assert_eq!(soldiers(&g, 1, city, 0.05, false), catapult);
        assert!(soldiers(&g, 1, city, 0.9, false).contains(&Name::new("catapult")));
    }

    #[test]
    fn the_live_share_of_ships_starts_after_turn_fifteen_and_leaves_the_land_mix_its_proportions() {
        assert_eq!(shares(1), [LIVE_MIX[0], LIVE_MIX[1], LIVE_MIX[2], 0.0]);
        assert_eq!(shares(15)[3], 0.0);
        assert!((shares(20)[3] - 0.045).abs() < 1e-9);
        assert!((shares(50)[3] - 0.165).abs() < 1e-9);
        assert_eq!(shares(85)[3], 0.31);
        assert_eq!(shares(200)[3], 0.31, "flat past the last point");
        for turn in [1, 20, 50, 85, 200] {
            let shares = shares(turn);
            assert!((shares.iter().sum::<f64>() - 1.0).abs() < 1e-9);
            assert!((shares[0] / shares[2] - LIVE_MIX[0] / LIVE_MIX[2]).abs() < 1e-9);
            assert!((shares[1] / shares[2] - LIVE_MIX[1] / LIVE_MIX[2]).abs() < 1e-9);
        }
    }

    #[test]
    fn at_the_live_curves_a_chair_on_the_coast_trains_the_ships_it_is_short_of() {
        let mut g = chair_with_a_port(50);
        let city = g.player_city_ids(1)[0];
        let home = g.cities[&city].pos;
        for unit in g.player_unit_ids(1) {
            if g.rules.units[g.units[&unit].kind].strength > 0.0 {
                g.apply(1, &Action::DisbandUnit { unit })
                    .expect("fixture: no soldier of its own");
            }
        }
        let ships = |g: &Game, picks: &[Name]| {
            !picks.is_empty()
                && picks
                    .iter()
                    .all(|unit| g.rules.units[*unit].domain.as_deref() == Some("sea"))
        };
        // Four Warriors and two Slingers on turn 50: a sixth of seven fighters
        // is 1.2 ships, and it is short of no soldier it can train by as much.
        for kind in [
            "warrior", "warrior", "warrior", "warrior", "slinger", "slinger",
        ] {
            g.spawn_unit(kind, 1, home);
        }
        let picks = soldiers(&g, 1, city, 0.0, true);
        assert!(ships(&g, &picks), "{picks:?}");
        assert_eq!(
            picks,
            ships_of(&g, 1, city),
            "the strongest it can train first"
        );
        // The same army before any live rival has a ship: a soldier.
        let mut early = g.clone();
        early.turn = 15;
        let picks = soldiers(&early, 1, city, 0.0, true);
        assert!(!picks.is_empty() && !ships(&early, &picks), "{picks:?}");
        // A chair that cannot train one (no Sailing) trains a soldier.
        let mut inland = g.clone();
        inland.players[1].techs.remove(&Name::new("sailing"));
        assert!(ships_of(&inland, 1, city).is_empty());
        let picks = soldiers(&inland, 1, city, 0.0, true);
        assert!(!picks.is_empty() && !ships(&inland, &picks), "{picks:?}");
        // With two Galleys among nine it has its share.
        for _ in 0..2 {
            g.spawn_unit("galley", 1, home);
        }
        let picks = soldiers(&g, 1, city, 0.0, true);
        assert!(!picks.is_empty() && !ships(&g, &picks), "{picks:?}");
        // Off the live curves a chair trains no ship.
        assert!(!ships(&g, &soldiers(&g, 1, city, 0.05, false)));
    }

    #[test]
    fn at_the_live_curves_a_chair_over_the_number_drops_the_ships_over_their_share() {
        let count = |g: &Game, kind: &str| {
            g.units
                .values()
                .filter(|unit| unit.owner == 1 && unit.kind == kind)
                .count()
        };
        let fleet = |turn: u32| {
            let mut g = chair_with_a_city(turn);
            let home = g.cities[&g.player_city_ids(1)[0]].pos;
            for unit in g.player_unit_ids(1) {
                if g.rules.units[g.units[&unit].kind].strength > 0.0 {
                    g.apply(1, &Action::DisbandUnit { unit })
                        .expect("fixture: no soldier of its own");
                }
            }
            for (kind, many) in [("warrior", 6), ("archer", 2), ("galley", 4)] {
                for _ in 0..many {
                    g.spawn_unit(kind, 1, home);
                }
            }
            g
        };
        // Turn 10: no live rival has a ship, so the two that go are Galleys.
        let mut early = fleet(10);
        assert!(hold_to(&mut early, 1, 10, true));
        assert_eq!(count(&early, "galley"), 2);
        assert_eq!(count(&early, "warrior"), 6);
        // Turn 100: four ships among twelve is the live share (31%), and six
        // Warriors is not too many either; the two that go are the ones
        // furthest over, one of each.
        let mut late = fleet(100);
        assert!(hold_to(&mut late, 1, 10, true));
        assert_eq!(count(&late, "galley") + count(&late, "warrior"), 8);
        assert!(count(&late, "galley") >= 3, "{}", count(&late, "galley"));
        assert_eq!(count(&late, "archer"), 2);
    }

    #[test]
    fn a_chair_with_the_live_number_of_old_soldiers_trains_better_ones() {
        let mut g = chair_with_a_city(50);
        let home = g.cities[&g.player_city_ids(1)[0]].pos;
        let trains = |g: &Game| {
            let city = g.player_city_ids(1)[0];
            matches!(g.cities[&city].queue.first(), Some(Item::Unit { unit })
                if g.rules.units[*unit].class == "military")
        };
        for _ in 0..live_soldiers(7, 50) {
            g.spawn_unit("warrior", 1, home);
        }
        assert!(army(&g, 1) < live_army(7, 50));
        g.players[1].gold = 0.0;
        let mut strong = g.clone();
        keep(&mut g, 1, front_line_seed(), &mut Losses::default(), &[0]);
        assert!(trains(&g), "the number is there, the strength is not");

        for _ in 0..live_soldiers(7, 50) {
            strong.spawn_unit("knight", 1, home);
        }
        keep(
            &mut strong,
            1,
            front_line_seed(),
            &mut Losses::default(),
            &[0],
        );
        assert!(!trains(&strong), "it has both");
    }

    #[test]
    fn a_chair_with_the_army_it_wants_is_left_alone() {
        let mut g = chair_with_a_city(50);
        g.players[1].gold = 1_000.0;
        let before = g.player_unit_ids(1).len();
        let has = army(&g, 1);
        raise_to(&mut g, 1, 7, has, false);
        assert_eq!(g.player_unit_ids(1).len(), before);
        assert_eq!(g.players[1].gold, 1_000.0);
        keep(&mut g, 1, front_line_seed(), &mut Losses::default(), &[0]);
        assert!(g.players[1].gold < 1_000.0, "short of the live army");
    }

    /// Chair 1 with a city on turn `turn` of a game of the live curves.
    fn a_game_of_the_live_curves(turn: u32) -> Game {
        let mut g = Game::new_full(4, 40, 30, 44_800_101, 250, 0, false);
        g.difficulty = "deity".into();
        g.speed = "online".into();
        assert!(super::super::rival_cities::follows(&g));
        g.current = 1;
        let settler = g
            .player_unit_ids(1)
            .into_iter()
            .find(|uid| g.units[uid].kind == "settler")
            .expect("fixture: a settler");
        g.apply(1, &Action::FoundCity { unit: settler })
            .expect("fixture: a city");
        let home = g.cities[&g.player_city_ids(1)[0]].pos;
        for unit in g.player_unit_ids(1) {
            let _ = crate::hex::neighbors(home)
                .into_iter()
                .find(|&to| g.apply(1, &Action::Move { unit, to }).is_ok());
        }
        g.turn = turn;
        g
    }

    #[test]
    fn a_chair_is_short_the_soldiers_the_seat_killed_and_a_share_comes_back_a_turn() {
        let mut g = a_game_of_the_live_curves(50);
        let mut losses = Losses::default();
        losses.settle(&g, 1, &[0], LIVE_REFILL);
        assert_eq!(losses.short(), 0.0, "nothing lost yet");
        g.players[1].combat_ledger.units_lost_to_seat[0] = 3;
        losses.settle(&g, 1, &[0], LIVE_REFILL);
        assert_eq!(losses.short(), 3.0);
        losses.settle(&g, 1, &[0], LIVE_REFILL);
        assert!((losses.short() - 3.0 * (1.0 - LIVE_REFILL)).abs() < 1e-9);
        // Ten turns on over two fifths is still missing.
        for _ in 0..9 {
            losses.settle(&g, 1, &[0], LIVE_REFILL);
        }
        let left = losses.short() / 3.0;
        assert!((0.40..0.47).contains(&left), "{left}");
    }

    #[test]
    fn only_the_soldiers_a_measured_seat_killed_are_missed() {
        let mut g = a_game_of_the_live_curves(50);
        let mut losses = Losses::default();
        // Lost to another chair and to the barbarians: no measured seat's kill.
        g.players[1].combat_ledger.units_lost_to_seat[2] = 4;
        g.players[1].combat_ledger.units_lost_to_majors = 4;
        g.players[1].combat_ledger.units_lost_to_barbarians = 2;
        losses.settle(&g, 1, &[0], LIVE_REFILL);
        assert_eq!(losses.short(), 0.0);
        // Every measured seat's kills count, and the chair's own seat is none.
        g.players[1].combat_ledger.units_lost_to_seat[0] = 1;
        g.players[1].combat_ledger.units_lost_to_seat[3] = 2;
        g.players[1].combat_ledger.units_lost_to_seat[1] = 9;
        losses.settle(&g, 1, &[0, 1, 3], LIVE_REFILL);
        assert_eq!(losses.short(), 3.0);
    }

    #[test]
    fn a_chair_wants_the_live_army_and_number_less_its_share_and_never_under_the_floor() {
        assert_eq!(wanted(600.0, 24, 0.0), (600.0, 24));
        assert_eq!(wanted(600.0, 24, 6.0), (450.0, 18));
        assert_eq!(wanted(600.0, 24, 500.0), (600.0 * LEAST_OF_LIVE, 10));
        assert_eq!(wanted(600.0, 0, 2.0).1, 1);
    }

    #[test]
    fn a_duel_chair_that_lost_none_keeps_more_than_the_mean_and_one_that_lost_many_less() {
        for (order, turn) in [(4, 150), (5, 125), (7, 100)] {
            let mean = in_a_duel(&DUEL_ARMY, order, turn);
            let soldiers = in_a_duel(&DUEL_SOLDIERS, order, turn);
            let kept = duel_kept(order, turn);
            let (whole, most) = duel_wanted(order, turn, 0.0);
            assert!((whole - mean / kept).abs() < 1e-9 && whole > mean);
            assert_eq!(most, (soldiers / kept).round() as usize);
            // Short the live rivals' own share of them, it wants the live mean.
            let (usual, _) = duel_wanted(order, turn, soldiers * (1.0 - kept));
            assert!((usual - mean).abs() < 1e-6, "{usual} against {mean}");
            // And half of a whole army is the least it wants.
            let (least, _) = duel_wanted(order, turn, 500.0);
            assert!((least - whole * LEAST_IN_A_DUEL).abs() < 1e-9);
        }
        // Few soldiers fall before turn 50, so nothing is added there.
        assert_eq!(duel_wanted(4, 30, 0.0).0, in_a_duel(&DUEL_ARMY, 4, 30));
    }

    #[test]
    fn a_duel_chair_is_short_what_the_seat_killed_and_a_twentieth_comes_back_a_turn() {
        let mut g = a_game_of_the_live_curves(50);
        while g.players.iter().filter(|player| player.is_major()).count() > 2 {
            let last = g.players.iter().rposition(|p| p.is_major()).unwrap();
            g.players[last].is_minor = true;
        }
        assert!(is_a_duel(&g));
        g.players[1].combat_ledger.units_lost_to_seat[0] = 4;
        let mut losses = Losses::default();
        keep(&mut g, 1, front_line_seed(), &mut losses, &[0]);
        assert_eq!(losses.short(), 4.0);
        keep(&mut g, 1, front_line_seed(), &mut losses, &[0]);
        assert!((losses.short() - 4.0 * (1.0 - DUEL_REFILL)).abs() < 1e-9);
    }

    #[test]
    fn a_duel_chair_drops_its_weakest_until_its_army_is_the_one_it_wants() {
        let mut g = chair_with_a_city(50);
        g.difficulty = "king".into();
        assert!(is_a_duel(&g));
        let home = g.cities[&g.player_city_ids(1)[0]].pos;
        for kind in ["warrior", "warrior", "swordsman", "swordsman", "swordsman"] {
            g.spawn_unit(kind, 1, home);
        }
        let of = |g: &Game, kind: &str| {
            g.units
                .values()
                .filter(|unit| unit.owner == 1 && unit.kind == kind)
                .count()
        };
        let before = army(&g, 1);
        assert!(!trim_to(&mut g, 1, before));
        assert_eq!(army(&g, 1), before, "no more than it wants: nothing goes");
        let swords = of(&g, "swordsman");
        assert!(trim_to(&mut g, 1, before * 0.75));
        assert!(army(&g, 1) <= before * 0.75);
        assert_eq!(of(&g, "swordsman"), swords, "the weakest went first");
        trim_to(&mut g, 1, 0.0);
        assert_eq!(
            soldier_count(&g, 1),
            3,
            "and three are left whatever it wants"
        );
    }

    #[test]
    fn a_chair_that_is_short_trains_no_soldier_for_it_and_keeps_no_more_than_it_wants() {
        // Fifteen Swordsmen on turn 50: over four fifths of the live army.
        let fixture = || {
            let mut g = a_game_of_the_live_curves(50);
            g.players[1].gold = 1_000.0;
            let home = g.cities[&g.player_city_ids(1)[0]].pos;
            for _ in 0..15 {
                g.spawn_unit("swordsman", 1, home);
            }
            g
        };
        let live = live_army(7, 50);
        let most = live_soldiers(7, 50);
        let held = army(&fixture(), 1);
        assert!(held > 0.7 * live && held < 0.95 * live, "{held} of {live}");
        let soldiers = |g: &Game| {
            g.player_unit_ids(1)
                .into_iter()
                .filter(|uid| g.rules.units[g.units[uid].kind].strength > 0.0)
                .count()
        };
        let arming = |g: &Game| {
            let city = g.player_city_ids(1)[0];
            matches!(g.cities[&city].queue.first(), Some(Item::Unit { unit })
                if g.rules.units[*unit].class == "military")
        };

        let mut whole = fixture();
        let before = soldiers(&whole);
        assert!(before < most, "{before} of {most}");
        keep(
            &mut whole,
            1,
            front_line_seed(),
            &mut Losses::default(),
            &[0],
        );
        assert!(
            soldiers(&whole) > before || arming(&whole),
            "a chair under the live army arms"
        );

        // Short three tenths of its soldiers it wants seven tenths of the army.
        let mut short = fixture();
        let mut losses = Losses {
            short: 0.3 * most as f64,
            ..Losses::default()
        };
        keep(&mut short, 1, front_line_seed(), &mut losses, &[0]);
        assert_eq!(soldiers(&short), before, "it buys no soldier");
        assert!(!arming(&short), "and trains none");
        assert!((losses.short() - 0.3 * most as f64 * (1.0 - LIVE_REFILL)).abs() < 1e-9);

        // Short half of them it keeps the rest of the live number, a turn's share
        // back: the weakest go.
        let mut over = fixture();
        let mut losses = Losses {
            short: 0.5 * most as f64,
            ..Losses::default()
        };
        keep(&mut over, 1, front_line_seed(), &mut losses, &[0]);
        let (_, kept) = wanted(live, most, losses.short());
        assert!(kept < before && kept > most / 2, "{kept}");
        assert_eq!(soldiers(&over), kept);
        assert!(
            over.units
                .values()
                .all(|unit| unit.owner != 1 || unit.kind != "warrior"),
            "the weakest went"
        );

        // Six players below Deity are no game the losses were read in: there the
        // chair is back at once, as before.
        let mut lower = a_game_of_the_live_curves(50);
        lower.difficulty = "king".into();
        assert!(!is_a_duel(&lower) && !super::super::rival_cities::follows(&lower));
        lower.players[1].gold = 1_000.0;
        let before = lower.player_unit_ids(1).len();
        let mut losses = Losses {
            short: 500.0,
            ..Losses::default()
        };
        keep(&mut lower, 1, front_line_seed(), &mut losses, &[0]);
        assert!(lower.player_unit_ids(1).len() > before);
        assert_eq!(losses.short(), 500.0, "the losses are not read there");
    }
}
