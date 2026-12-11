//! `faith-war-yields-at-our-walls`: a faith war stops vetoing peace once the
//! rival's army has reached our cities.
//!
//! **Why (live Deity, 6-player Continents, Diplomatic victory on,
//! `civvis-t11-20261211T060828Z`, Egypt).** At t92
//! `faith-strike-wipes-the-spreaders` declared on Sweden to condemn its
//! Missionaries (435 power against their steady 370). From t94
//! `own-flip-faith-war-asks-no-power` kept that war on every turn to t151,
//! because four of our six cities followed Sweden's faith ("a peace now lets
//! its spreaders back in"). Sweden's power ran 363 → 492 → 593 → 1151 against
//! our 262 → 293 → 190 → 435. Its army reached Aleppo at t108, Medina at
//! t111 (47 of 100 walls, "losing 62 a turn"), and took Medina at t116,
//! Jeddah at 135, Cairo (the capital) at 140 and Damietta at 145; Homs
//! flipped on loyalty at 147. One peace request went out in those 57 turns
//! (t113, while Medina read as falling; refused). The keep's only exits are a
//! city of ours "falling" (hit within two turns and at or under 100 health)
//! and the one-war rule's rout, and a walled city reads 191 of 200 health
//! until the turn or two before it falls, so the keep was back the turn after
//! each loss. Sweden signed the first peace asked after the keep lapsed (t152).
//! The seat ended at 18 of 20 Diplomatic points with one city when Inca won
//! on Science at t193.
//!
//! `own-flip-faith-war-asks-no-power` was built on 4-player Tiny Pangaea
//! games where a founder's faith war cost 0.22 cities in 30 turns: there the
//! founder fought with Missionaries, not an army. This gene keeps that war,
//! and every other reason the family keeps a faith war, until the army comes.
//!
//! **What the gene does.** [`AdvancedAi::faith_war_at_our_walls`] reads a
//! city that `rival` holds and we founded, or a city of ours hit within
//! [`WALLS_HIT_TURNS`] turns with a land soldier of `rival` within
//! [`WALLS_REACH`] tiles. While it holds, `faith_war_keeps_the_war` no longer
//! keeps the war on a converting city, the small-world reading or the
//! own-flip reading; the peace desk decides as it does without a faith war,
//! and the rival is free to refuse. `faith-war-at-match-point`'s keep (the
//! founder one step from a Religious Victory) is untouched. The release is
//! journalled once a turn under the gene's tag. Off: unchanged.

use super::*;

/// Turns since a city of ours was hit that still count as an assault.
pub(crate) const WALLS_HIT_TURNS: u32 = 2;

/// Tiles from a city of ours within which the rival's land soldier counts as
/// the assault on it.
pub(crate) const WALLS_REACH: i32 = 2;

impl AdvancedAi {
    /// `faith-war-yields-at-our-walls`: the city of ours where `rival`'s war
    /// has reached us, and how: one we founded that `rival` now holds, or one
    /// hit within [`WALLS_HIT_TURNS`] turns with a land soldier of `rival`
    /// within [`WALLS_REACH`] tiles. `None` with the gene off.
    pub(crate) fn faith_war_at_our_walls(
        &self,
        g: &Game,
        pid: usize,
        rival: usize,
    ) -> Option<(String, &'static str)> {
        if !self.faith_war_yields_at_our_walls {
            return None;
        }
        if let Some(city) = g
            .cities
            .values()
            .filter(|city| city.owner == rival && city.original_owner == pid)
            .min_by_key(|city| city.id)
        {
            return Some((city.name.clone(), "taken"));
        }
        let soldiers: Vec<Pos> = g
            .units
            .values()
            .filter(|unit| unit.owner == rival && !g.is_embarked(unit))
            .filter(|unit| {
                g.rules.units.get(&unit.kind).is_some_and(|spec| {
                    spec.class == "military"
                        && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
                })
            })
            .map(|unit| unit.pos)
            .collect();
        g.player_city_ids(pid)
            .into_iter()
            .filter_map(|cid| g.cities.get(&cid))
            .filter(|city| {
                city.last_attacked > 0
                    && g.turn.saturating_sub(city.last_attacked) <= WALLS_HIT_TURNS
                    && soldiers
                        .iter()
                        .any(|pos| g.wdist(*pos, city.pos) <= WALLS_REACH)
            })
            .min_by_key(|city| city.id)
            .map(|city| (city.name.clone(), "under assault"))
    }

    /// `faith-war-yields-at-our-walls`: whether the faith war with `rival`
    /// is released from its keep, journalled once a turn per rival. `false`
    /// with the gene off.
    pub(crate) fn faith_war_yields(&self, g: &Game, pid: usize, rival: usize) -> bool {
        let Some((city, how)) = self.faith_war_at_our_walls(g, pid, rival) else {
            return false;
        };
        let mut memo = self.faith_war_yield_memo.borrow_mut();
        if memo.0 != g.turn {
            *memo = (g.turn, BTreeSet::new());
        }
        if memo.1.insert(rival) {
            let civ = &g.players[rival].civ;
            let ours = g.military_power(pid);
            let theirs = self.steady_rival_power(g, rival).max(1.0);
            think!(self.journal(), Diplomacy, Decision,
                   "The faith war with {civ} no longer holds the peace";
                   "faith-war-yields-at-our-walls: {city} is {how} by its army; {ours:.0} power against their steady {theirs:.0} ({:.2}x); the peace desk decides as without a faith war",
                   ours / theirs);
        }
        true
    }
}
