//! `--rival-mod rhai-5-moods` (2026-12-22): `rhai-5-live` chairs whose wars and
//! friendships follow what they think of our seat, as RHAI v5's do.
//!
//! **Why.** `rhai-5-live` opens as many wars on our seat as live RHAI does, but
//! nearly blind to the relationship: a denouncement moves its odds by x1.27 and
//! a friendship is dealt by turn band, whatever we do. Live, against RHAI v5
//! (91 six-player games of 2026-12-20..22), no declared friend opened a war
//! before turn 100 in 1,177 rival-turns, and with distance, soldiers near us
//! and army ratio held a rival that has denounced us opens one at x2.2 the odds
//! of an Unfriendly one (z +3.9; x2.8, z +3.0 on the games held back). So no
//! friendship or deterrence rule could be read in the simulator.
//!
//! **What it does.** Each chair keeps an opinion of each measured seat and one
//! of the host's states, and publishes the state where the live bridge does
//! ([`Player::observed_diplomatic_state`]); the seat's planning view carries it
//! (`Game::player_decision_view`). The seat's own friendship, delegation,
//! garrison and wall rules that wait for that reading run here. On every other
//! simulated board it is empty.
//!
//! - *Opinion* ([`opinion`]): a drawn part that follows the live spread by
//!   turns since contact, plus what our seat did (Delegation +3, Embassy +5,
//!   Open Borders granted +3, declared friendship +8).
//! - *State* ([`next_mood`]): the live chance per turn of each change. A rival
//!   meets us Neutral. In 31% of contacts to turn 30 and 69% of later ones
//!   ([`WINDOW`]) the seat has time for a Delegation and an ask; in the rest the
//!   rival makes up its mind first. At
//!   -5 or better about half then warm, at -6 or worse nearly all turn
//!   Unfriendly, and stay so until +10. RHAI's own rule is in
//!   its `RH_Diplomacy.xml` (`DiplomaticStateTransitions`).
//! - *Friendship*: only our seat asks; the answer is drawn by state
//!   ([`accepts`]).
//! - *War* ([`turn_chance`]): the hazard refitted on RHAI games with the state
//!   in it. `--rival-war-pace 100` is the fit as it stands. RHAI's own Lua
//!   (`RH_m030.lua`) rolls every 18 turns, gathers for 10 and declares when
//!   ready near one city; the fit is that rule's outcome as seen on our side,
//!   which soldiers near our cities carry.
//! - *Joint wars* ([`joins`]): the live chance to declare the same turn another
//!   rival does. A friend never does.
//!
//! **Fitted on** the games whose tag does not hash to a held-back third (52 of
//! the 68 from Emperor to Deity); the rest were only checked against.
//! `docs/CHEAT_SCALE.md` has the check and what still differs.
//!
//! **Not modelled:** Gold gifts (no simulated seat sends one to a rival), first
//! impressions by leader, agendas, and grievances: the drawn part stands for
//! them all, so conduct that angers RHAI does not anger these chairs.
use std::collections::{BTreeMap, BTreeSet};

use crate::game::{Action, Game};
use serde::{Deserialize, Serialize};

use super::{keyed_roll, reach, NEAR_CITY_TILES};

/// [`keyed_roll`] salts: a state change, an answer, and the two normal draws
/// behind the opinion.
const STEP_SALT: u64 = 0x4D4F_4F44_5354_4550;
const ANSWER_SALT: u64 = 0x4D4F_4F44_414E_5357;
const OPINION_SALT: u64 = 0x4D4F_4F44_4F50_494E;
const WINDOW_SALT: u64 = 0x4D4F_4F44_5749_4E44;

/// The share of contacts that leave our seat time to act on a Neutral rival, by
/// [`EARLY`] and after. Live, our Delegation stood within three turns of 17 of
/// 54 contacts and of 119 of 173; once the rival was colder it landed in 4 of
/// about 6,000 rival-turns.
const WINDOW: [f64; 2] = [0.31, 0.69];
/// The last raw turn of the first [`WINDOW`].
const EARLY: u32 = 30;
/// The last raw turn on which no Neutral rival took our friendship: none of 20
/// asks. Nothing in RHAI's scripts names a turn; this is only what was seen.
const NO_NEUTRAL_FRIEND: u32 = 45;
/// The last raw turn on which every Friendly rival took it: 13 of 13.
const EVERY_FRIENDLY: u32 = 100;
/// Turns an open window lasts. A live turn has several decision frames; a
/// simulated one has one, and the seat sends its Delegation in one and asks
/// for the friendship in the next.
const WINDOW_TURNS: u32 = 2;

/// Turns a live rival's denouncement stands (`denounce_time_limit` on the
/// export); the engine's own runs 15 at Online.
const DENOUNCED_TURNS: u32 = 20;
/// Turns after a friendship lapsed in which an ask renews it.
const RENEWAL_TURNS: u32 = 3;

/// SCRATCH `--seat-gifts`: 1 the Gold gift the live bridge sends
/// (`bin/civvis_orders/friend_price.rs`), 2 with our Open Borders in it, 3 the
/// same with half of the grants refused.
pub static SEAT_GIFTS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
/// Gold a point, the most points Gold buys, how long they count, and the turns
/// between two gifts to one rival.
const GOLD_A_POINT: f64 = 30.0;
const GOLD_POINTS: f64 = 3.0;
const GOLD_COUNTS_TURNS: u32 = 10;
const GIFT_EVERY: u32 = 30;
const GIFT_SALT: u64 = 0x4D4F_4F44_4749_4654;

/// What a chair is to a seat, in the host's words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mood {
    Neutral,
    Friendly,
    Unfriendly,
    Denounced,
    DeclaredFriend,
    Allied,
    War,
}

impl Mood {
    /// The host's name, as the live bridge writes it.
    pub fn host(self) -> &'static str {
        match self {
            Mood::Neutral => "NEUTRAL",
            Mood::Friendly => "FRIENDLY",
            Mood::Unfriendly => "UNFRIENDLY",
            Mood::Denounced => "DENOUNCED",
            Mood::DeclaredFriend => "DECLARED_FRIEND",
            Mood::Allied => "ALLIED",
            Mood::War => "WAR",
        }
    }
}

/// The state the engine itself holds between the two, which outranks opinion.
fn standing(g: &Game, chair: usize, seat: usize) -> Option<Mood> {
    if g.is_at_war(chair, seat) {
        Some(Mood::War)
    } else if g.are_allied(chair, seat) {
        Some(Mood::Allied)
    } else if g.are_friends(chair, seat) {
        Some(Mood::DeclaredFriend)
    } else if g.players[chair]
        .denounced_until
        .get(&seat)
        .is_some_and(|until| *until > g.turn)
    {
        Some(Mood::Denounced)
    } else {
        None
    }
}

/// A standard normal draw keyed like the war roll (Box-Muller).
fn normal(seed: u64, chair: usize, seat: usize, knot: u32) -> f64 {
    let draw = |at: u32| keyed_roll(seed, at, chair, seat, OPINION_SALT);
    let radius = (-2.0 * (1.0 - draw(2 * knot)).ln()).sqrt();
    radius * (std::f64::consts::TAU * draw(2 * knot + 1)).cos()
}

/// A walk from `from` to `to` over `share` in `[0, 1]` that keeps unit variance.
fn blend(from: f64, to: f64, share: f64) -> f64 {
    let angle = share.clamp(0.0, 1.0) * std::f64::consts::FRAC_PI_2;
    from * angle.cos() + to * angle.sin()
}

/// The live opinion on the contact turn, our gestures left out (227 contacts):
/// the share at or below each value. Mean -11, standard deviation 4.7, with a
/// long cold tail: 4% stand at -5 or better, where a leader may warm, and 24% at
/// -8, from where our Delegation carries it there.
const CONTACT: [(f64, f64); 14] = [
    (0.0, -36.0),
    (0.048, -17.5),
    (0.097, -14.5),
    (0.185, -13.5),
    (0.264, -12.5),
    (0.392, -11.5),
    (0.533, -10.5),
    (0.634, -9.5),
    (0.758, -8.5),
    (0.890, -7.5),
    (0.943, -6.5),
    (0.956, -5.5),
    (0.978, -3.5),
    (1.0, 4.0),
];

/// The live standard deviation by turns since contact.
const SPREAD: [(f64, f64); 6] = [
    (0.0, 4.7),
    (5.0, 5.0),
    (10.0, 8.1),
    (20.0, 9.3),
    (30.0, 12.6),
    (40.0, 13.4),
];

/// Read `points` at `x`, straight between them and flat past the ends.
fn line(points: &[(f64, f64)], x: f64) -> f64 {
    let after = points.partition_point(|&(at, _)| at <= x);
    match (after.checked_sub(1).map(|i| points[i]), points.get(after)) {
        (Some((x0, y0)), Some(&(x1, y1))) => y0 + (y1 - y0) * (x - x0) / (x1 - x0),
        (Some((_, y)), None) | (None, Some(&(_, y))) => y,
        (None, None) => 0.0,
    }
}

/// The part of the opinion our conduct does not set. Live, Emperor to Deity,
/// its mean is -11 throughout. The opinion at contact ([`CONTACT`]) holds for
/// about five turns and says little about the one 40 turns on (correlation
/// 0.09); from turn 20 on half of it stays with the pair (20 v 60: 0.55).
fn drawn_opinion(seed: u64, chair: usize, seat: usize, age: u32) -> f64 {
    const MEAN: f64 = -11.0;
    let knot = age / 20;
    let wander = blend(
        normal(seed, chair, seat, 2 + knot),
        normal(seed, chair, seat, 3 + knot),
        f64::from(age % 20) / 20.0,
    );
    let later = (normal(seed, chair, seat, 1) + wander) * std::f64::consts::FRAC_1_SQRT_2;
    let first = line(&CONTACT, keyed_roll(seed, 0, chair, seat, OPINION_SALT));
    let first = (first - MEAN) / SPREAD[0].1;
    let share = (f64::from(age) - 5.0) / 15.0;
    MEAN + line(&SPREAD, f64::from(age)) * blend(first, later, share)
}

/// `chair`'s opinion of `seat`, met on turn `met`, in the host's points.
pub fn opinion(g: &Game, seed: u64, chair: usize, seat: usize, met: u32) -> f64 {
    let mut opinion = drawn_opinion(seed, chair, seat, g.turn.saturating_sub(met));
    if let Some(mission) = g.diplomatic_mission_to(seat, chair) {
        opinion += if mission.kind == "embassy" { 5.0 } else { 3.0 };
    }
    if g.players[seat]
        .open_borders_until
        .get(&chair)
        .is_some_and(|until| *until > g.turn)
    {
        opinion += 3.0;
    }
    if g.are_friends(chair, seat) {
        opinion += 8.0;
    }
    opinion.round()
}

/// The state after `mood` on a turn at `opinion`, by a uniform `roll`. Live
/// chances per turn, 62 games at every level (the first row is the contact
/// turn's: 171 of 178 met Neutral at -6 or worse turned Unfriendly). A change our
/// own ask made is left out: [`accepts`] draws that.
pub fn next_mood(mood: Mood, contact: bool, opinion: f64, roll: f64) -> Mood {
    use Mood::{Denounced, Friendly, Neutral, Unfriendly};
    // (to, chance), first match by the running sum.
    let odds: [(Mood, f64); 2] = match mood {
        Neutral if contact => match opinion {
            o if o < -10.0 => [(Unfriendly, 1.0), (Friendly, 0.0)],
            o if o < -5.0 => [(Unfriendly, 0.96), (Friendly, 0.0)],
            o if o < 0.0 => [(Friendly, 0.40), (Unfriendly, 0.50)],
            o if o < 5.0 => [(Friendly, 0.70), (Unfriendly, 0.20)],
            _ => [(Friendly, 0.95), (Unfriendly, 0.0)],
        },
        Neutral => match opinion {
            o if o < -10.0 => [(Unfriendly, 1.0), (Friendly, 0.0)],
            o if o < -5.0 => [(Unfriendly, 0.25), (Friendly, 0.07)],
            o if o < 0.0 => [(Unfriendly, 0.11), (Friendly, 0.45)],
            o if o < 5.0 => [(Friendly, 0.50), (Unfriendly, 0.0)],
            _ => [(Friendly, 0.95), (Unfriendly, 0.0)],
        },
        Unfriendly => match opinion {
            o if o <= -16.0 => [(Denounced, 0.092), (Neutral, 0.0)],
            o if o <= -11.0 => [(Denounced, 0.0093), (Neutral, 0.0)],
            o if o < 0.0 => [(Denounced, 0.0025), (Neutral, 0.0)],
            o if o < 5.0 => [(Denounced, 0.0040), (Neutral, 0.0040)],
            o if o < 10.0 => [(Denounced, 0.0), (Neutral, 0.039)],
            _ => [(Denounced, 0.0), (Neutral, 0.89)],
        },
        Friendly => match opinion {
            o if o < 0.0 => [(Neutral, 0.78), (Unfriendly, 0.0)],
            o if o < 5.0 => [(Neutral, 0.36), (Unfriendly, 0.0)],
            _ => [(Neutral, 0.01), (Unfriendly, 0.0)],
        },
        other => return other,
    };
    let mut from = 0.0;
    for (to, chance) in odds {
        from += chance;
        if roll < from {
            return to;
        }
    }
    mood
}

/// Whether a chair that met `seat` on turn `met` still waits for its first
/// Delegation and ask ([`WINDOW`]).
fn window_open(g: &Game, seed: u64, chair: usize, seat: usize, met: u32) -> bool {
    g.turn < met + WINDOW_TURNS
        && keyed_roll(seed, 0, chair, seat, WINDOW_SALT) < WINDOW[usize::from(met > EARLY)]
}

/// The chance a chair in `mood` accepts our friendship on `turn`. Live: a
/// renewal 46 of 46; Friendly 13 of 13 to turn 100 and 37 of 47 after; Neutral
/// none of 20 to turn 45, then 4 of 15 at -6 or worse and 11 of 19 above. The
/// order is RHAI's own (`RH_Diplomacy.xml`, `DIPLOACTION_DECLARE_FRIENDSHIP`:
/// worth 100 from Friendly, -50 from Neutral, -100 from Unfriendly). No
/// Unfriendly rival was asked.
pub fn accepts(mood: Mood, opinion: f64, renewal: bool, turn: u32) -> f64 {
    match mood {
        _ if renewal => 0.98,
        Mood::Friendly if turn <= EVERY_FRIENDLY => 0.95,
        Mood::Friendly => 0.79,
        Mood::Neutral if turn <= NO_NEUTRAL_FRIEND => 0.0,
        Mood::Neutral if opinion < -5.0 => 0.27,
        Mood::Neutral => 0.58,
        _ => 0.0,
    }
}

/// The chance a chair in `mood` joins a war another rival has just opened on
/// the seat. Live, of the rivals at peace when a war opened: Unfriendly 15 of
/// 140 declared the same turn, Denounced 8 of 47, declared friends 0 of 39.
pub fn joins(mood: Mood) -> f64 {
    match mood {
        Mood::Denounced => 0.17,
        Mood::Unfriendly | Mood::Neutral => 0.107,
        _ => 0.0,
    }
}

/// The state's own log-odds in the war hazard, over an Unfriendly rival's;
/// `None` opens no war. Live opened too few wars from Neutral and Friendly (6
/// in 843 rival-turns to turn 150) to fit, so those two take the ratio of
/// RHAI's own roll (`RH_EAR.REL`: 1.00 and 0.85 against 1.10).
pub fn mood_logit(mood: Mood) -> Option<f64> {
    match mood {
        Mood::Denounced => Some(0.77),
        Mood::Unfriendly => Some(0.0),
        Mood::Neutral => Some(-0.10),
        Mood::Friendly => Some(-0.26),
        Mood::DeclaredFriend | Mood::Allied | Mood::War => None,
    }
}

/// This turn's chance that `chair` opens a war on `seat`, its odds at `pct`
/// percent. Fitted on 116 first declarations in 10,214 rival-turns; unlike
/// [`super::hazard_logit`] this is a chance per turn.
pub fn turn_chance(g: &Game, chair: usize, seat: usize, mood: Mood, pct: u32) -> Option<f64> {
    let (nearest, soldiers, ln_power) = reach(g, chair, seat, true)?;
    let mut logit = -5.90 + mood_logit(mood)? + 0.14 * ln_power;
    logit += match nearest {
        Some(tiles) if tiles <= 7 => 1.32,
        Some(tiles) if tiles <= 10 => 1.01,
        _ => 0.0,
    };
    logit += 1.78 * soldiers.min(4) as f64 / 4.0;
    if g.turn > 100 {
        logit -= 0.24;
    }
    logit += (f64::from(pct) / 100.0).ln();
    Some(1.0 / (1.0 + (-logit).exp()))
}

/// One chair's relationships with the measured seats.
#[derive(Clone, Debug, Default)]
pub struct Moods {
    met: BTreeMap<usize, u32>,
    /// The seats this chair has made up its mind about since contact.
    judged: BTreeSet<usize>,
    mood: BTreeMap<usize, Mood>,
    /// The turn each lapsed friendship was last seen standing.
    friends_on: BTreeMap<usize, u32>,
    /// SCRATCH: the last gift of each seat: its turn and the points its Gold bought.
    gifts: BTreeMap<usize, (u32, f64)>,
}

impl Moods {
    /// The state this chair last took toward `seat`.
    pub fn toward(&self, seat: usize) -> Mood {
        self.mood.get(&seat).copied().unwrap_or(Mood::Neutral)
    }

    /// The state that decides whether this chair opens a war: a friendship that
    /// has just lapsed still holds while an ask would renew it.
    pub fn stance(&self, seat: usize, turn: u32) -> Mood {
        if self.lapsed_lately(seat, turn) && self.toward(seat) == Mood::Neutral {
            Mood::DeclaredFriend
        } else {
            self.toward(seat)
        }
    }

    /// Whether a friendship with `seat` stood within [`RENEWAL_TURNS`].
    fn lapsed_lately(&self, seat: usize, turn: u32) -> bool {
        self.friends_on
            .get(&seat)
            .is_some_and(|on| turn.saturating_sub(*on) <= RENEWAL_TURNS)
    }

    /// The start of the chair's turn: answer the seats' friendship asks in the
    /// state they were asked in, then move each state on one turn, denounce
    /// where it says so, and publish. Returns the friendships struck and the
    /// bonds turned down.
    pub fn begin(&mut self, g: &mut Game, chair: usize, seats: &[usize], seed: u64) -> (u32, u32) {
        let mut answered = (0, 0);
        for &seat in seats {
            if seat == chair || !g.players[seat].alive {
                continue;
            }
            if !g.has_met(chair, seat) {
                self.publish(g, chair, seat, Mood::Neutral);
                continue;
            }
            let met = *self.met.entry(seat).or_insert(g.turn);
            self.take_gift(g, chair, seat, seed, met);
            let opinion = opinion(g, seed, chair, seat, met) + self.gold_points(seat, g.turn);
            let (struck, refused) = self.answer(g, chair, seat, seed, opinion);
            answered.0 += struck;
            answered.1 += refused;
            let held = standing(g, chair, seat);
            if held == Some(Mood::DeclaredFriend) {
                self.friends_on.insert(seat, g.turn);
            }
            let mood = held.unwrap_or_else(|| {
                // A lapsed friendship leaves a rival Neutral; a war or a
                // denouncement that ran out, Unfriendly.
                let before = match self.toward(seat) {
                    Mood::DeclaredFriend | Mood::Allied => return Mood::Neutral,
                    Mood::War | Mood::Denounced => return Mood::Unfriendly,
                    mood => mood,
                };
                let contact = !self.judged.contains(&seat);
                if contact && window_open(g, seed, chair, seat, met) {
                    return Mood::Neutral;
                }
                let roll = keyed_roll(seed, g.turn, chair, seat, STEP_SALT);
                next_mood(before, contact, opinion, roll)
            });
            if !window_open(g, seed, chair, seat, met) {
                self.judged.insert(seat);
            }
            let mood = if mood == Mood::Denounced && held.is_none() {
                self.denounce(g, chair, seat)
            } else {
                mood
            };
            self.publish(g, chair, seat, mood);
        }
        answered
    }

    /// SCRATCH: the points a gift of Gold still counts for.
    fn gold_points(&self, seat: usize, turn: u32) -> f64 {
        self.gifts
            .get(&seat)
            .filter(|(on, _)| turn < on + GOLD_COUNTS_TURNS)
            .map_or(0.0, |(_, points)| *points)
    }

    /// SCRATCH: the gift `friend_price::choose` would send this chair on this
    /// board, taken before it makes up its mind. A closed window at contact
    /// leaves no time for one, as for a Delegation.
    fn take_gift(&mut self, g: &mut Game, chair: usize, seat: usize, seed: u64, met: u32) {
        let mode = SEAT_GIFTS.load(std::sync::atomic::Ordering::Relaxed);
        if mode == 0
            || standing(g, chair, seat).is_some()
            || self
                .gifts
                .get(&seat)
                .is_some_and(|(on, _)| g.turn < on + GIFT_EVERY)
            || g.military_power(chair) <= g.military_power(seat)
        {
            return;
        }
        let neutral = match self.toward(seat) {
            Mood::Neutral => true,
            Mood::Unfriendly => false,
            _ => return,
        };
        if neutral && !self.judged.contains(&seat) && !window_open(g, seed, chair, seat, met) {
            return;
        }
        let borders = mode >= 2
            && g.players[seat].civics.contains("early_empire")
            && !g.has_open_borders(chair, seat);
        let total = opinion(g, seed, chair, seat, met);
        let purse = g.players[seat].gold;
        let aims: &[f64] = if neutral { &[1.0, -5.0] } else { &[10.0] };
        let Some((gold, points)) = aims.iter().find_map(|aim| {
            let short = aim - total;
            let points = if borders { short - 3.0 } else { short };
            let gold = if points <= 0.0 {
                purse.clamp(0.0, 10.0)
            } else {
                (points.ceil() * GOLD_A_POINT * 8.0 / 7.0 / 10.0).ceil() * 10.0
            };
            (short > 0.0 && points <= GOLD_POINTS && gold >= 1.0 && gold <= purse)
                .then_some((gold, points.max(0.0).ceil()))
        }) else {
            return;
        };
        if borders && mode == 3 && keyed_roll(seed, g.turn, chair, seat, GIFT_SALT) < 0.5 {
            // Refused as a whole: nothing changes hands.
            self.gifts.insert(seat, (g.turn, 0.0));
            return;
        }
        g.players[seat].gold -= gold;
        g.players[chair].gold += gold;
        self.gifts.insert(seat, (g.turn, points));
        if borders {
            let until = g.turn + GIFT_EVERY;
            g.players[seat].open_borders_until.insert(chair, until);
        }
    }

    /// Denounce `seat` for as long as a live rival does. An engine that refuses
    /// leaves the pair Unfriendly.
    fn denounce(&self, g: &mut Game, chair: usize, seat: usize) -> Mood {
        if g.apply(chair, &Action::Denounce { player: seat }).is_err() {
            return Mood::Unfriendly;
        }
        let until = g.turn + DENOUNCED_TURNS;
        g.players[chair].denounced_until.insert(seat, until);
        Mood::Denounced
    }

    /// Answer every bond `seat` has on the table with `chair`: a friendship by
    /// [`accepts`], one draw a turn; an alliance or a pact is turned down.
    fn answer(
        &self,
        g: &mut Game,
        chair: usize,
        seat: usize,
        seed: u64,
        opinion: f64,
    ) -> (u32, u32) {
        let renewal = self.lapsed_lately(seat, g.turn);
        let yes = keyed_roll(seed, g.turn, chair, seat, ANSWER_SALT)
            < accepts(self.toward(seat), opinion, renewal, g.turn);
        let asks: Vec<(u32, bool)> = g
            .pending_deals
            .iter()
            .filter(|deal| deal.from == seat && deal.to == chair)
            .filter(|deal| deal.friendship || deal.alliance.is_some())
            .map(|deal| {
                let plain = deal.alliance.is_none();
                (deal.id, plain && yes)
            })
            .collect();
        let (mut struck, mut refused) = (0, 0);
        for (deal, take) in asks {
            if take {
                struck += u32::from(g.apply(chair, &Action::AcceptDeal { deal }).is_ok());
            } else {
                refused += u32::from(g.apply(chair, &Action::RejectDeal { deal }).is_ok());
            }
        }
        (struck, refused)
    }

    /// Set the state and write it where the live bridge does.
    fn publish(&mut self, g: &mut Game, chair: usize, seat: usize, mood: Mood) {
        self.mood.insert(seat, mood);
        g.players[chair]
            .observed_diplomatic_state
            .insert(seat, mood.host().into());
    }

    /// The end of the chair's turn: publish what its own turn changed (a war,
    /// a peace, a denouncement of its own), and make up its mind about a seat it
    /// has just met where the contact leaves that seat no time.
    pub fn settle(&mut self, g: &mut Game, chair: usize, seats: &[usize], seed: u64) {
        for &seat in seats {
            if let Some(held) = standing(g, chair, seat) {
                self.publish(g, chair, seat, held);
            } else if seat != chair && g.has_met(chair, seat) && !self.met.contains_key(&seat) {
                self.met.insert(seat, g.turn);
                if !window_open(g, seed, chair, seat, g.turn) {
                    self.judged.insert(seat);
                    let opinion = opinion(g, seed, chair, seat, g.turn);
                    let roll = keyed_roll(seed, g.turn, chair, seat, STEP_SALT);
                    let mood = next_mood(Mood::Neutral, true, opinion, roll);
                    self.publish(g, chair, seat, mood);
                }
            }
        }
    }
}

/// The last raw turn of each period of the census but the open last one.
pub const PERIODS: [u32; 3] = [30, 60, 100];

/// One state's rival-turns at peace with a measured seat and the wars that
/// opened out of it, by period: turns 1-30, 31-60, 61-100 and 101 on.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MoodRow {
    pub mood: String,
    pub turns: [u32; 4],
    pub wars: [u32; 4],
}

/// A war as it opened on a measured seat.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Opening {
    pub turn: u32,
    pub rival: usize,
    /// The rival's state the turn before.
    pub mood: String,
    /// The most of its land fighters within six tiles of one of our cities,
    /// and of those our seat sees: the live ledger counts only these.
    pub fighters: u32,
    pub seen: u32,
    /// Its army over ours.
    pub power: f64,
}

/// A measured seat's first meeting with a chair.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Contact {
    pub turn: u32,
    pub rival: usize,
    /// Its opinion of the seat as its first Neutral spell ended, where the
    /// field keeps one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opinion: Option<f64>,
    /// The turn the two first stood as declared friends.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub friends: Option<u32>,
    /// The first turn a city of its that our seat has seen stood within
    /// [`NEAR_CITY_TILES`] of one of our cities.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub near: Option<u32>,
}

/// The relationship census of the measured seats, for any `--rival-mod` field:
/// the live ledger's own count, one row a rival-turn.
#[derive(Clone, Debug, Default)]
pub struct Census {
    /// The game's seed in a field whose chairs keep an opinion.
    opinions: Option<u64>,
    before: BTreeMap<(usize, usize), String>,
    /// The pairs whose first Neutral spell has ended.
    judged: BTreeSet<(usize, usize)>,
    rows: BTreeMap<usize, BTreeMap<String, MoodRow>>,
    openings: BTreeMap<usize, Vec<Opening>>,
    contacts: BTreeMap<usize, Vec<Contact>>,
}

impl Census {
    /// A census that also reads each chair's opinion at contact, drawn on `seed`.
    pub fn with_opinions(seed: Option<u64>) -> Self {
        Self {
            opinions: seed,
            ..Self::default()
        }
    }

    /// Read one round: `seat` against each of `chairs`.
    pub fn note(&mut self, g: &Game, seat: usize, chairs: impl Iterator<Item = usize>) {
        for chair in chairs {
            let open = g.players[seat].alive && g.players[chair].alive && g.has_met(seat, chair);
            if !open {
                self.before.remove(&(seat, chair));
                continue;
            }
            let state = if g.is_at_war(seat, chair) {
                "WAR".to_string()
            } else {
                g.players[chair]
                    .observed_diplomatic_state
                    .get(&seat)
                    .cloned()
                    .unwrap_or_else(|| g.relationship_state(chair, seat).to_ascii_uppercase())
            };
            let contacts = self.contacts.entry(seat).or_default();
            let known = contacts.iter().position(|contact| contact.rival == chair);
            let at = known.unwrap_or_else(|| {
                contacts.push(Contact {
                    turn: g.turn,
                    rival: chair,
                    opinion: None,
                    friends: None,
                    near: None,
                });
                contacts.len() - 1
            });
            let before = self.before.insert((seat, chair), state.clone());
            let contact = &mut contacts[at];
            if contact.near.is_none() && neighbors(g, seat, chair) {
                contact.near = Some(g.turn);
            }
            if g.are_friends(chair, seat) {
                contact.friends.get_or_insert(g.turn);
            } else if known.is_none()
                || (before.as_deref() == Some("NEUTRAL") && !self.judged.contains(&(seat, chair)))
            {
                contact.opinion = self
                    .opinions
                    .map(|seed| opinion(g, seed, chair, seat, contact.turn));
            }
            if state != "NEUTRAL" {
                self.judged.insert((seat, chair));
            }
            let Some(before) = before.filter(|before| before != "WAR") else {
                continue;
            };
            let period = PERIODS.iter().filter(|&&end| g.turn - 1 > end).count();
            let row = self
                .rows
                .entry(seat)
                .or_default()
                .entry(before.clone())
                .or_insert_with(|| MoodRow {
                    mood: before.clone(),
                    ..MoodRow::default()
                });
            row.turns[period] += 1;
            if state == "WAR" {
                row.wars[period] += 1;
                self.openings.entry(seat).or_default().push(Opening {
                    turn: g.turn,
                    rival: chair,
                    mood: before,
                    fighters: gathered(g, chair, seat, false),
                    seen: gathered(g, chair, seat, true),
                    power: g.military_power(chair).max(1.0) / g.military_power(seat).max(1.0),
                });
            }
        }
    }

    /// Hand over what was counted for `seat`.
    pub fn take(&mut self, seat: usize) -> (Vec<MoodRow>, Vec<Opening>, Vec<Contact>) {
        let rows = self.rows.remove(&seat).unwrap_or_default();
        let openings = self.openings.remove(&seat).unwrap_or_default();
        let contacts = self.contacts.remove(&seat).unwrap_or_default();
        (rows.into_values().collect(), openings, contacts)
    }
}

/// Whether a city of `chair` that `seat` has seen stands within
/// [`NEAR_CITY_TILES`] of a city of `seat`.
fn neighbors(g: &Game, seat: usize, chair: usize) -> bool {
    let of = |owner: usize| g.cities.values().filter(move |city| city.owner == owner);
    of(chair)
        .filter(|city| g.players[seat].explored.contains(&city.pos))
        .any(|city| of(seat).any(|ours| g.wdist(ours.pos, city.pos) <= NEAR_CITY_TILES))
}

/// The most land fighters `chair` has within six tiles of one city of `seat`:
/// where RHAI's readiness test counts them (`RH_H2.GATHER_RADIUS`).
fn gathered(g: &Game, chair: usize, seat: usize, seen_only: bool) -> u32 {
    let fighters: Vec<_> = g
        .units
        .values()
        .filter(|unit| {
            let spec = &g.rules.units[unit.kind];
            unit.owner == chair
                && spec.strength > 0.0
                && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
                && (!seen_only || g.player_can_see(seat, unit.pos))
        })
        .map(|unit| unit.pos)
        .collect();
    g.cities
        .values()
        .filter(|city| city.owner == seat)
        .map(|city| {
            fighters
                .iter()
                .filter(|&&pos| g.wdist(pos, city.pos) <= 6)
                .count() as u32
        })
        .max()
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two majors, met on `turn`, the chair (player 1) to move.
    fn pair(turn: u32) -> Game {
        let mut g = Game::new_full(2, 40, 30, 44_800_000, 250, 0, false);
        g.players[0].met.insert(1);
        g.players[1].met.insert(0);
        g.turn = turn;
        g.current = 1;
        g
    }

    /// Both majors found their first city.
    fn settled(turn: u32) -> Game {
        let mut g = pair(turn);
        for pid in [0, 1] {
            let settler = g
                .player_unit_ids(pid)
                .into_iter()
                .find(|uid| g.units[uid].kind == "settler")
                .expect("fixture: a settler");
            g.current = pid;
            g.apply(pid, &Action::FoundCity { unit: settler })
                .expect("fixture: a city");
        }
        g
    }

    fn ask_friendship(g: &mut Game) {
        g.current = 0;
        g.apply(
            0,
            &Action::ProposeDeal {
                player: 1,
                give_gold: 0.0,
                give_gpt: 0.0,
                request_gold: 0.0,
                request_gpt: 0.0,
                open_borders: false,
                friendship: true,
                peace: false,
                alliance: None,
            },
        )
        .expect("fixture: a friendship ask");
        g.current = 1;
    }

    #[test]
    fn the_drawn_opinion_follows_the_live_spread() {
        for (age, spread) in [(0, 4.7), (10, 8.1), (30, 12.6), (90, 13.4)] {
            let draws: Vec<f64> = (0..4_000)
                .map(|seed| drawn_opinion(seed, 1, 0, age))
                .collect();
            let mean = draws.iter().sum::<f64>() / 4_000.0;
            let sd = (draws.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / 4_000.0).sqrt();
            assert!((mean + 11.0).abs() < 0.8, "age {age}: mean {mean}");
            assert!((sd / spread - 1.0).abs() < 0.06, "age {age}: sd {sd}");
        }
    }

    #[test]
    fn a_delegation_at_contact_opens_the_door_as_often_as_live() {
        let share = |at: f64| {
            let near = |seed: &u64| drawn_opinion(*seed, 1, 0, 0).round() >= at;
            (0..4_000).filter(near).count() as f64 / 4_000.0
        };
        assert!((share(-5.0) - 0.044).abs() < 0.015, "{}", share(-5.0));
        assert!((share(-8.0) - 0.242).abs() < 0.03, "{}", share(-8.0));
    }

    #[test]
    fn a_later_contact_leaves_time_for_a_delegation_and_an_ask_more_often() {
        let mut g = pair(30);
        for (turn, share) in [(30, WINDOW[0]), (31, WINDOW[1])] {
            g.turn = turn;
            let open = (0..4_000)
                .filter(|&seed| window_open(&g, seed, 1, 0, turn))
                .count() as f64;
            assert!((open / 4_000.0 - share).abs() < 0.03, "turn {turn}: {open}");
        }
        g.turn = 30;
        // Which contacts, by a seed of each kind. Both rivals stand cold.
        let cold = |open: bool| {
            (0..4_000)
                .find(|&seed| {
                    window_open(&g, seed, 1, 0, 30) == open && opinion(&g, seed, 1, 0, 30) < -10.0
                })
                .expect("fixture: a seed of each kind")
        };
        let (open, shut) = (cold(true), cold(false));
        // A shut one has judged us by the end of the turn it met us on.
        let mut moods = Moods::default();
        moods.settle(&mut g, 1, &[0], shut);
        assert_eq!(moods.toward(0), Mood::Unfriendly);
        // An open one holds Neutral for two of the seat's turns, then judges.
        let mut moods = Moods::default();
        moods.settle(&mut g, 1, &[0], open);
        assert_eq!(moods.toward(0), Mood::Neutral);
        g.turn = 31;
        moods.begin(&mut g, 1, &[0], open);
        assert_eq!(moods.toward(0), Mood::Neutral);
        g.turn = 32;
        moods.begin(&mut g, 1, &[0], open);
        assert_ne!(moods.toward(0), Mood::Neutral);
    }

    #[test]
    fn a_friendship_that_just_lapsed_opens_no_war() {
        let mut moods = Moods::default();
        moods.friends_on.insert(0, 60);
        moods.mood.insert(0, Mood::Neutral);
        assert_eq!(moods.stance(0, 61), Mood::DeclaredFriend);
        assert_eq!(moods.stance(0, 61 + RENEWAL_TURNS), Mood::Neutral);
        moods.mood.insert(0, Mood::Denounced);
        assert_eq!(moods.stance(0, 61), Mood::Denounced);
    }

    #[test]
    fn our_conduct_moves_the_opinion() {
        let mut g = pair(30);
        let before = opinion(&g, 7, 1, 0, 30);
        g.current = 0;
        g.players[0].gold = 100.0;
        g.apply(0, &Action::SendDelegation { player: 1 })
            .expect("fixture: a delegation");
        assert_eq!(opinion(&g, 7, 1, 0, 30), before + 3.0);
        g.players[0].open_borders_until.insert(1, 60);
        assert_eq!(opinion(&g, 7, 1, 0, 30), before + 6.0);
    }

    #[test]
    fn contact_is_the_door() {
        let warm = |opinion: f64| {
            (0..1_000)
                .filter(|&k| {
                    next_mood(Mood::Neutral, true, opinion, f64::from(k) / 1_000.0)
                        == Mood::Friendly
                })
                .count()
        };
        assert_eq!(warm(-6.0), 0, "one point short turns nobody");
        assert_eq!(warm(-5.0), 400);
        // Once cold, a rival stays cold below +5 and warms at +10.
        let cold = |opinion| next_mood(Mood::Unfriendly, false, opinion, 0.5);
        assert_eq!(cold(4.0), Mood::Unfriendly);
        assert_eq!(cold(10.0), Mood::Neutral);
    }

    /// The seat plans on its own view of the board, not on the board.
    #[test]
    fn the_seat_reads_the_state_where_it_plans() {
        let mut g = pair(30);
        let mut moods = Moods::default();
        for mood in [Mood::Neutral, Mood::Unfriendly] {
            moods.publish(&mut g, 1, 0, mood);
            let view = g.player_decision_view(0);
            assert_eq!(view.players[1].observed_diplomatic_state[&0], mood.host());
        }
    }

    #[test]
    fn an_unmet_chair_reads_neutral_so_contact_can_be_acted_on() {
        let mut g = pair(30);
        g.players[0].met.clear();
        g.players[1].met.clear();
        Moods::default().begin(&mut g, 1, &[0], 7);
        assert_eq!(g.players[1].observed_diplomatic_state[&0], "NEUTRAL");
    }

    #[test]
    fn the_answer_follows_the_state_it_was_asked_in() {
        let mut asked = pair(60);
        ask_friendship(&mut asked);
        // One board for every seed: a map takes far longer to build than to copy.
        let struck = |mood: Mood| {
            (0..100u64)
                .filter(|&seed| {
                    let mut g = asked.clone();
                    let mut moods = Moods::default();
                    moods.met.insert(0, 60);
                    moods.mood.insert(0, mood);
                    moods.begin(&mut g, 1, &[0], seed);
                    let friends = g.are_friends(0, 1);
                    assert_eq!(friends, moods.toward(0) == Mood::DeclaredFriend);
                    assert!(g.pending_deals.is_empty());
                    friends
                })
                .count()
        };
        let (friendly, neutral) = (struck(Mood::Friendly), struck(Mood::Neutral));
        assert!((88..=100).contains(&friendly), "{friendly}");
        assert!((15..=45).contains(&neutral), "{neutral}");
        assert_eq!(struck(Mood::Unfriendly), 0);
        assert_eq!(accepts(Mood::Neutral, 0.0, false, NO_NEUTRAL_FRIEND), 0.0);
    }

    #[test]
    fn a_friend_opens_no_war_and_a_denouncer_opens_twice_an_unfriendly_ones() {
        let g = settled(60);
        let chance = |mood| turn_chance(&g, 1, 0, mood, 100);
        assert_eq!(chance(Mood::DeclaredFriend), None);
        assert_eq!(chance(Mood::Allied), None);
        assert_eq!(joins(Mood::DeclaredFriend), 0.0);
        let odds = |p: Option<f64>| p.map(|p| p / (1.0 - p)).expect("a chance");
        let ratio = odds(chance(Mood::Denounced)) / odds(chance(Mood::Unfriendly));
        assert!((ratio - 0.77_f64.exp()).abs() < 1e-9, "{ratio}");
    }

    #[test]
    fn a_denouncement_stands_for_the_live_time_and_leaves_the_pair_cold() {
        let mut g = pair(60);
        let mut moods = Moods::default();
        assert_eq!(moods.denounce(&mut g, 1, 0), Mood::Denounced);
        assert_eq!(g.players[1].denounced_until[&0], 60 + DENOUNCED_TURNS);
        moods.met.insert(0, 20);
        moods.begin(&mut g, 1, &[0], 7);
        assert_eq!(moods.toward(0), Mood::Denounced);
        g.turn = 60 + DENOUNCED_TURNS;
        moods.begin(&mut g, 1, &[0], 7);
        assert_eq!(moods.toward(0), Mood::Unfriendly);
    }

    #[test]
    fn a_contact_notes_when_the_rival_became_a_neighbor() {
        let mut g = settled(30);
        let (ours, theirs) = (g.player_city_ids(0)[0], g.player_city_ids(1)[0]);
        let home = g.cities[&ours].pos;
        let at = |g: &Game, away: i32| {
            let tiles = g.map.tiles.keys().copied();
            let mut ring = tiles.filter(|&pos| g.wdist(pos, home) == away);
            ring.next().expect("fixture: a tile that far away")
        };
        let mut census = Census::default();
        let mut near = |g: &mut Game, turn: u32, away: i32, seen: bool| {
            let pos = at(g, away);
            g.cities.get_mut(&theirs).expect("fixture: a city").pos = pos;
            g.players[0].explored.remove(&pos);
            if seen {
                g.players[0].explored.insert(pos);
            }
            g.turn = turn;
            census.note(g, 0, std::iter::once(1));
            census.contacts[&0][0].near
        };
        assert_eq!(near(&mut g, 30, NEAR_CITY_TILES + 1, true), None);
        assert_eq!(near(&mut g, 34, NEAR_CITY_TILES, false), None, "not seen");
        assert_eq!(near(&mut g, 36, NEAR_CITY_TILES, true), Some(36));
        assert_eq!(near(&mut g, 50, NEAR_CITY_TILES, true), Some(36));
    }

    #[test]
    fn the_census_counts_a_war_under_the_state_before_it() {
        let mut g = pair(40);
        let mut moods = Moods::default();
        moods.publish(&mut g, 1, 0, Mood::Unfriendly);
        let mut census = Census::default();
        census.note(&g, 0, std::iter::once(1));
        g.turn = 41;
        census.note(&g, 0, std::iter::once(1));
        g.apply(1, &Action::DeclareWar { player: 0 })
            .expect("fixture: a war");
        g.turn = 42;
        census.note(&g, 0, std::iter::once(1));
        g.turn = 43;
        census.note(&g, 0, std::iter::once(1));
        let (rows, openings, contacts) = census.take(0);
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert_eq!(rows[0].mood, "UNFRIENDLY");
        assert_eq!((rows[0].turns[1], rows[0].wars[1]), (2, 1));
        assert_eq!((openings[0].turn, openings[0].rival), (42, 1));
        assert_eq!((contacts.len(), contacts[0].turn), (1, 40));
        assert_eq!((contacts[0].opinion, contacts[0].friends), (None, None));
    }
}
