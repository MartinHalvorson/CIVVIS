//! `duel-capital-ring-holds-the-one-blow`: in a duel at war, a healthy
//! soldier beside our threatened original capital keeps holding its walls
//! even where one blow at the top of the roll would remove it.
//!
//! `defenders-hold-the-walls` keeps a healthy soldier within two of a
//! threatened city of ours on its post: the heal rotation leaves it there and
//! the danger at its stand dooms none of its blows.
//! `walls-release-the-one-blow` releases from that hold any such soldier
//! whose own tile one visible blow at the top of its roll removes, so the
//! rotation walks it out "to heal" at full health. In a six-player game that
//! saves the unit for the next city. In a two-player game whose rules leave
//! only Domination and Score, the rival needs one city, our original capital,
//! and the turn it falls is the turn we lose. Against a Deity army every tile
//! around the capital reads one-blow lethal, so the release empties the whole
//! ring at once. A soldier that dies on the ring still takes a blow that would
//! have landed on the city and keeps an enemy off a tile it could take the
//! city from. Most duel wars end in peace after about nine turns (34 of 65 on
//! 2026-12-05/06), so each turn the capital holds is worth more than the unit.
//!
//! **Why (live T11/T12 Lv 8 Deity duels, 2026-12-05..07).**
//! - Deity duels went 3 for 84; 53 of the losses were the rival's Conquest.
//!   In about half of them the capital fell within 14 turns of the rival's
//!   last declaration (`civvis-t12-20261206T065354Z` 1 turn,
//!   `civvis-t11-20261206T125237Z` 3, `civvis-t11-20261206T032408Z` 4).
//! - In 13 of the 19 Conquest losses still on disk, in their last 12 turns,
//!   the Anvil at our original capital let 264 members keep a tile four to 14
//!   out, where the rotation had already walked them that turn.
//! - `civvis-t12-20261206T091813Z` (India, 2.6x our power), t141: "Battle
//!   plan: the musketman at (24, 10) rotates out to heal | 100 hp, danger 100
//!   where it stood" took a full-health Musketman from beside Angkor Thom into
//!   Chaturmukha, four tiles out; t142 did the same to a Knight. Soldiers
//!   within two of the capital went 5, 3, 2, 1 while the army stayed at 15
//!   to 17, and the capital fell at t146.
//! - `civvis-t12-20261207T022808Z` (Mapuche), with
//!   `duel-capital-calls-the-garrisons` on: Warriors at 100 hp rotated out
//!   at danger 100. The Anvil read "0 on the ring, crossbowman in the city"
//!   on the turn Wak Kab'nal fell (t100).
//!
//! **What the gene does.** With the gene on, in a native duel
//! (`DangerField::native_duel_city_trade`) at war with a major, while we hold
//! our original capital and a hostile land soldier stands within
//! `WALL_THREAT_REACH` of it: a soldier `walls-release-the-one-blow` listed,
//! standing within `WALL_DEFENDER_REACH` of that capital, still holds the
//! walls (`holds_the_walls`). It still needs the health and class that
//! `defenders-hold-the-walls` asks of any defender, so a wounded soldier
//! (under `ROTATE_HP`) still rotates out.
//!
//! Off, nothing changes. Grep the journal for
//! `duel-capital-ring-holds-the-one-blow:`.

use super::battle_planner::DangerField;
use super::defenders_hold_the_walls::WALL_DEFENDER_REACH;
use super::*;

impl AdvancedAi {
    /// Whether `uid` holds our original capital's walls in a duel at war,
    /// although one blow removes it there: the gene is on, the game is a
    /// native duel, we are at war with a major, `uid` stands within
    /// [`WALL_DEFENDER_REACH`] of our original capital, and a hostile land
    /// soldier threatens that capital. False otherwise.
    pub(super) fn duel_ring_holds_the_one_blow(&self, g: &Game, pid: usize, uid: u32) -> bool {
        if !self.duel_capital_ring_holds_the_one_blow
            || !DangerField::native_duel_city_trade(g, pid)
        {
            return false;
        }
        let Some(unit) = g.units.get(&uid) else {
            return false;
        };
        if unit.owner != pid {
            return false;
        }
        let at_war = g.players.iter().any(|other| {
            other.id != pid
                && other.alive
                && !other.is_minor
                && !other.is_barbarian
                && !other.is_free_city
                && g.is_at_war(pid, other.id)
        });
        at_war
            && g.player_city_ids(pid).into_iter().any(|cid| {
                let city = &g.cities[&cid];
                city.is_capital
                    && city.original_owner == pid
                    && g.wdist(city.pos, unit.pos) <= WALL_DEFENDER_REACH
                    && Self::walls_threatened(g, pid, city.pos)
            })
    }

    /// The journal line for a soldier the heal rotation leaves on our
    /// original capital's ring because of this gene: listed by
    /// `walls-release-the-one-blow` and held all the same. Nothing for any
    /// other soldier or with the gene off.
    pub(super) fn note_duel_ring_hold(&self, g: &Game, pid: usize, uid: u32, danger: f64) {
        if !(self.walls_release_the_one_blow
            && self.walls_one_blow.contains(&uid)
            && self.duel_ring_holds_the_one_blow(g, pid, uid))
        {
            return;
        }
        let Some(unit) = g.units.get(&uid) else {
            return;
        };
        crate::think!(self.journal(), Military, Decision,
            "Battle plan: the {} at {:?} holds our original capital's ring", unit.kind, unit.pos;
            "duel-capital-ring-holds-the-one-blow: {} hp, danger {danger:.0} at its stand; in a two-player game the capital's fall ends the game, so walls-release-the-one-blow does not walk it out",
            unit.hp;
            unit.pos);
    }
}
