//! `duel-capital-ring-holds-the-one-blow`: in a duel at war, the heal
//! rotation leaves a healthy soldier beside our original capital on its post,
//! even where the danger field reads one blow there as removing it.
//!
//! The battle planner's rotation (`rotate_wounded`) walks a unit out "to
//! heal" when it is wounded (under `ROTATE_HP`) or exposed: the danger field
//! at its stand meets its health. The field charges every enemy blow that can
//! reach a tile to every unit at once, so against a Deity army every tile
//! around our capital reads lethal, even with the nearest enemy soldier seven
//! tiles off. The planner already keeps a healthy siege member, a healthy
//! explorer and a healthy defender of a city with an enemy soldier within two
//! (`defenders-hold-the-walls`) on their posts for that reason. In a
//! two-player game whose rules leave only Domination and Score, the rival needs
//! one city, our original capital, and the turn it falls is the turn we lose.
//! A soldier walked off its ring to a quiet tile is no defence there. A
//! soldier that holds takes a blow that would have landed on the city, keeps
//! an enemy off a tile it could take the city from, and shoots back. Most duel
//! wars end in peace after about nine turns (34 of 65 on 2026-12-05/06), so
//! each turn the capital holds is worth more than the unit.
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
//! - `civvis-t12-20261206T100951Z` t168: with the nearest enemy soldier seven
//!   tiles from Aachen, seven full-health soldiers within two of it (Field
//!   Cannons, an Artillery, Pike and Shot, a Cuirassier) rotated out "to heal"
//!   at danger 100, one of them eleven tiles away.
//! - `civvis-t11-20261207T022218Z` (Immortal, our power 812 against 810 at
//!   t150): full-health Crouching Tigers rotated out at t153-154 with two or
//!   three soldiers left within two of the capital, which fell at t154.
//!
//! **What the gene does.** With the gene on, in a native duel
//! (`DangerField::native_duel_city_trade`) at war with a major, while we hold
//! our original capital: the rotation does not walk out a land soldier of
//! ours that is exposed but not wounded and stands within
//! `WALL_DEFENDER_REACH` of that capital. It is left to the steps after the
//! rotation (the Anvil's posts, the ladder), as a defender holding the walls
//! is. The wounded still rotate, and nothing else about its strikes changes.
//!
//! Off, nothing changes. Grep the journal for
//! `duel-capital-ring-holds-the-one-blow:`.

use super::battle_planner::{DangerField, ROTATE_HP};
use super::defenders_hold_the_walls::WALL_DEFENDER_REACH;
use super::*;

impl AdvancedAi {
    /// Whether the heal rotation leaves `uid` on our original capital's ring:
    /// the gene is on, the game is a native duel, we are at war with a major,
    /// and `uid` is a healthy (at or over [`ROTATE_HP`]) land soldier of ours
    /// standing within [`WALL_DEFENDER_REACH`] of our original capital, which
    /// we hold. `danger` is the field's reading at its stand, for the journal.
    pub(super) fn duel_ring_holds(&self, g: &Game, pid: usize, uid: u32, danger: f64) -> bool {
        if !self.duel_capital_ring_holds_the_one_blow
            || !DangerField::native_duel_city_trade(g, pid)
        {
            return false;
        }
        let Some(unit) = g.units.get(&uid) else {
            return false;
        };
        let spec = &g.rules.units[unit.kind];
        if unit.owner != pid
            || unit.hp < ROTATE_HP
            || spec.class != "military"
            || matches!(spec.domain.as_deref(), Some("sea" | "air"))
            || g.is_embarked(unit)
        {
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
        let Some(capital) = g.player_city_ids(pid).into_iter().find(|cid| {
            let city = &g.cities[cid];
            city.is_capital && city.original_owner == pid
        }) else {
            return false;
        };
        let out = g.wdist(g.cities[&capital].pos, unit.pos);
        if !at_war || out > WALL_DEFENDER_REACH {
            return false;
        }
        crate::think!(self.journal(), Military, Decision,
            "Battle plan: the {} at {:?} holds our original capital's ring", unit.kind, unit.pos;
            "duel-capital-ring-holds-the-one-blow: {} hp, {out} tile(s) from {}, danger {danger:.0} at its stand; in a two-player game the capital's fall ends the game, so the rotation does not walk it out",
            unit.hp, g.cities[&capital].name;
            unit.pos);
        true
    }
}
