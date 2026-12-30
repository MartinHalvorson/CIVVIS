//! `defender-gold-outlasts-the-full-garrison`: `watched-capital-keeps-its-defender-gold`
//! lapses once [`CAPITAL_GARRISON`] of our soldiers stand at the unwalled
//! capital. With this gene, while the watched major fields
//! [`FULL_GARRISON_RESERVE_RATIO`] times our power or more and the host reads
//! it unfriendly toward us or denouncing us, the bank keeps one more
//! defender's price past the full garrison. It holds Gold, nothing more: no
//! queue, no unit, no move; the city-saving lanes (the emergency and the door
//! purchases, which read the plain upkeep floor) can spend all of it, and
//! the reserve still lapses with the watch or when the Walls stand.
//!
//! Native boards only: the attitude is the host's own
//! (`Player::observed_diplomatic_state`), which no simulated board carries,
//! so off them the gene is an exact no-op.
//!
//! **Why (41 live T11/T12 Deity six-player games, 2026-12-05..07 07:30Z).**
//! Over turns 10-60, with the capital unwalled and two or more of our
//! soldiers within two tiles of it, a met major at peace with a soldier
//! within eight tiles of the capital (soldier: the watch's own test, a land
//! combat unit that is not a scout) declared on us within 15 turns:
//!
//! | its power / ours | attitude | rival-turns | games | declared | capital lost in 25 |
//! |---|---|---:|---:|---:|---:|
//! | 3x or more | unfriendly or denouncing | 35 | 13 | 18 (51%) | 14 |
//! | 2-3x | unfriendly or denouncing | 13 | 8 | 3 (23%) | 1 |
//! | 2x or more | any other | 9 | 3 | 0 | 0 |
//!
//! Both unfriendly bands together: 21 of 48 (44%), in 18 games. That is the
//! case the reserve lapses in; the line sits at twice our power, the capital
//! watch's own, because the ratio flickers turn to turn (Inca read 3.9x, 2.9x
//! and 3.1x at t16-18 below). Three of the 41 games were lost
//! to an elimination before turn 35, and in two of them
//! `gold-buys-the-idle-trader` spent 80 Gold on a Trader in exactly it:
//! 20261206T165935Z t16 (Japan 3.7x, unfriendly, a soldier three tiles from
//! Buda, three of ours beside it; war t20, Buda fell t26 after the emergency
//! lane could buy one Warrior) and 20261207T014612Z t17 (Inca 2.9x,
//! denouncing, a soldier beside Aduatuca, two of ours there; war t20, the
//! reserve wanted 70 Gold for the door defender from t20 and the bank held
//! 23 to 54; Aduatuca fell t24).

use super::capital_walls_before_the_surprise::CAPITAL_GARRISON;
use super::*;

/// The watched major's power over ours at or above which an unfriendly or
/// denouncing major keeps one defender's Gold past a full garrison.
pub(crate) const FULL_GARRISON_RESERVE_RATIO: f64 = 2.0;

impl AdvancedAi {
    /// Whether the watch's `rival`, at `ratio` times our power, keeps one
    /// defender's price in the bank though the garrison is full. Auto-armed on
    /// large No-Barbarians planning boards; otherwise false with the gene off
    /// and off a native board.
    pub(super) fn defender_gold_outlasts_the_garrison(
        &self,
        g: &Game,
        pid: usize,
        rival: usize,
        ratio: f64,
    ) -> bool {
        (self.defender_gold_outlasts_the_full_garrison || self.large_no_barbarians_planning_game(g))
            && ratio >= FULL_GARRISON_RESERVE_RATIO
            && Self::full_garrison_attitude(g, pid, rival).is_some()
    }

    /// The host's word for `rival`'s standing toward us when it is
    /// unfriendly or denouncing.
    fn full_garrison_attitude(g: &Game, pid: usize, rival: usize) -> Option<&'static str> {
        match g
            .players
            .get(rival)?
            .observed_diplomatic_state
            .get(&pid)
            .map(String::as_str)
        {
            Some("UNFRIENDLY") => Some("unfriendly"),
            Some("DENOUNCED") => Some("denouncing us"),
            _ => None,
        }
    }

    /// Journal the reserve this gene holds. Called by
    /// `note_watched_capital_defender_reserve` when the garrison is full.
    pub(super) fn note_full_garrison_reserve(
        &self,
        g: &Game,
        pid: usize,
        rival: usize,
        ratio: f64,
        reserve: f64,
    ) {
        let attitude = Self::full_garrison_attitude(g, pid, rival).unwrap_or("unfriendly");
        think!(self.journal(), Economy, Detail,
            "The treasury keeps a defender's Gold past the full garrison";
            "defender-gold-outlasts-the-full-garrison: {} is {attitude} and fields {ratio:.1}x our \
             power near the unwalled capital; {CAPITAL_GARRISON} of ours stand at it, and {reserve:.0} \
             of {:.0} Gold stays for one more; such a watch preceded its declaration within 15 turns \
             in 44% of rival-turns in our Deity games",
            g.players[rival].civ, g.players[pid].gold);
    }
}
