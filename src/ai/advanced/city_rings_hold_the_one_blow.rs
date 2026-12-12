//! `city-rings-hold-the-one-blow`: at war with a major, the heal rotation
//! leaves a healthy land soldier within two tiles of any city of ours on its
//! post, even where the danger field reads one blow there as removing it.
//!
//! The battle planner's rotation (`rotate_wounded`) walks a unit out "to
//! heal" when it is wounded (under `ROTATE_HP`) or exposed: the danger field
//! at its stand meets its health. The field charges every enemy blow that can
//! reach a tile to every unit at once, so against a Deity army every tile
//! around a city on the front reads lethal. A soldier walked out joins a
//! recovery formation, so the city's defence task force loses it too.
//! `defenders-hold-the-walls` keeps a healthy defender only once an enemy
//! soldier stands within two of the city, and `walls-release-the-one-blow`
//! hands a one-blow-lethal defender back to the rotation even then.
//! `duel-capital-ring-holds-the-one-blow` holds the ring, but only at our
//! original capital and only in a duel.
//!
//! **Why (Deity proxy, 2026-12-12).** `gene_screen` with five Deity chairs
//! declaring at the live odds (`--rival-war-pace 100`, Diplomatic and
//! Religious Victory off), 400 games: cities lost read at r -0.77 against the
//! seat's score share, and the games that lost three or more cities lost
//! 28.4 units to majors against 4.5, from the same walls, production, cities
//! and military at t50 and t100. Journals of seven Deity-proxy games: 232 of
//! 383 heal rotations walked out a unit at 50 hp or more, 58 of 77 in the
//! warriest game. In seed 2026121290262 (Mali) Maya declared at t110 with 1.4
//! times our power. That turn six full-health soldiers "rotate out to heal |
//! 100 hp, danger 100 where it stood" (88 hp for one swordsman). The Defend
//! Walata force of seven placed one unit, and the Anvil left "1 on the ring,
//! crossbowman in the city". Walata fell by t111.
//!
//! **What the gene does.** At war with a major, the rotation does not walk
//! out a land soldier of ours that is exposed but not wounded (at or over
//! `ROTATE_HP`) and stands within `WALL_DEFENDER_REACH` of a city of ours. It
//! is left to the steps after the rotation (the Anvil's posts, the ladder), as
//! the duel gene leaves its capital's ring. The wounded still rotate, and
//! nothing else changes. Off, nothing changes. Grep the journal for
//! `city-rings-hold-the-one-blow:`.

use super::battle_planner::ROTATE_HP;
use super::defenders_hold_the_walls::WALL_DEFENDER_REACH;
use super::*;

impl AdvancedAi {
    /// Whether the heal rotation leaves `uid` on a city's ring: the gene is
    /// on, we are at war with a major, and `uid` is a healthy (at or over
    /// [`ROTATE_HP`]) land soldier of ours standing within
    /// [`WALL_DEFENDER_REACH`] of a city of ours. `danger` is the field's
    /// reading at its stand, for the journal.
    pub(super) fn city_ring_holds(&self, g: &Game, pid: usize, uid: u32, danger: f64) -> bool {
        if !self.city_rings_hold_the_one_blow {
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
        if !at_war {
            return false;
        }
        let Some((out, cid)) = g
            .player_city_ids(pid)
            .into_iter()
            .map(|cid| (g.wdist(g.cities[&cid].pos, unit.pos), cid))
            .filter(|(out, _)| *out <= WALL_DEFENDER_REACH)
            .min()
        else {
            return false;
        };
        crate::think!(self.journal(), Military, Decision,
            "Battle plan: the {} at {:?} holds {}'s ring", unit.kind, unit.pos, g.cities[&cid].name;
            "city-rings-hold-the-one-blow: {} hp, {out} tile(s) from the city, danger {danger:.0} at its stand; at war a healthy soldier on a city's ring is its defence, so the rotation does not walk it out",
            unit.hp;
            unit.pos);
        true
    }
}
