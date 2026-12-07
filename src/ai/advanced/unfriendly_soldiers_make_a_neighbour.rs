//! `unfriendly-soldiers-make-a-neighbour`: a met major at peace that is
//! unfriendly toward us or has denounced us, with one of its land soldiers
//! seen within [`UNFRIENDLY_DOOR_TILES`] of one of our cities, is a neighbour
//! to `near-rival-deterrence` even when none of its known cities stands
//! within ten tiles of ours; past the window it needs no buildup read
//! (`near-rival-deterrence-holds-late-2`) either. The claim itself is
//! unchanged: one land unit at a time while that neighbour out-guns us, with
//! every hold and exemption of the base gene.
//!
//! Native boards only: the attitude is the host's own
//! (`Player::observed_diplomatic_state`), which no simulated board carries,
//! so off them the gene is an exact no-op.
//!
//! **Why (45 live T11/T12 Deity six-player games, 2026-12-05..07).** 50 wars
//! were declared on us. In the 20 turns before each, the declarer had a known
//! city within ten tiles of ours in 32, the base gene's neighbour; in 12 more
//! it had none, but it was unfriendly or had denounced us, out-gunned us,
//! and had a soldier within five tiles of one of our cities; 6 had neither.
//! Over turns 20-180, 391 rival-turns at peace carried that sign with no
//! near city (34 of the 45 games), and 48 of them (12.3%) were followed by a
//! declaration on us within ten turns: 24 of 101 (23.8%) at turns 30-79 and
//! 17 of 264 (6.4%) from turn 80. The base gene's own neighbour, sampled
//! every fifth turn, declared within ten turns at 4.2% (59 of 1,411), and a
//! rival at peace with neither sign and a neutral or better attitude at 0.1%
//! (1 of 673). The radius barely matters (11.1% at three tiles, 11.0% at
//! eight); five keeps the sample of the census.
//!
//! The declarations cost: wars opened on us at 3x our power or more cost a
//! city within 30 turns in 17 of 24, and the games that lost a city to a
//! war's opening won 4 of 23 against 9 of 25. A rival's declaration rate rose
//! from 0.9% per ten turns below our power to 6.2% at four to six times it.
//! Examples: 20261207T023212Z, Norway at 6.3x with no known city, Warriors
//! two and three tiles from ours at t70, declared at t71;
//! 20261207T043303Z, Japan at 6.9x with its nearest known city 12 tiles off,
//! soldiers five to eight tiles off, declared at t104.

use super::near_rival_deterrence::DETERRENCE_NEAR_TILES;
use super::*;

/// How close to one of our cities the unfriendly major's soldier must stand.
pub(crate) const UNFRIENDLY_DOOR_TILES: i32 = 5;

impl AdvancedAi {
    /// The soldier of `rival` the seat sees nearest one of `ours` within
    /// [`UNFRIENDLY_DOOR_TILES`], with that distance, when `rival` is
    /// unfriendly toward us or has denounced us. `None` with the gene off,
    /// off a native board, and with no such soldier.
    pub(super) fn unfriendly_door_soldier(
        &self,
        g: &Game,
        pid: usize,
        ours: &[Pos],
        rival: usize,
    ) -> Option<(u32, i32)> {
        if !self.unfriendly_soldiers_make_a_neighbour || ours.is_empty() {
            return None;
        }
        let hostile = g.players.get(rival).is_some_and(|other| {
            matches!(
                other
                    .observed_diplomatic_state
                    .get(&pid)
                    .map(String::as_str),
                Some("UNFRIENDLY" | "DENOUNCED")
            )
        });
        if !hostile {
            return None;
        }
        let visible = g.player_vision_frame(pid);
        g.units
            .values()
            .filter(|unit| unit.owner == rival && Self::unfriendly_door_land_soldier(g, unit))
            .filter_map(|unit| {
                let gap = ours
                    .iter()
                    .map(|home| g.wdist_capped(*home, unit.pos, UNFRIENDLY_DOOR_TILES + 1))
                    .min()?;
                (gap <= UNFRIENDLY_DOOR_TILES
                    && g.sees(&visible, unit.pos)
                    && g.unit_visible_to(unit.id, pid))
                .then_some((unit.id, gap))
            })
            .min_by_key(|(id, gap)| (*gap, *id))
    }

    /// Whether `rival` is a neighbour by this gene's sign. See the module.
    pub(super) fn unfriendly_soldiers_at_the_door(
        &self,
        g: &Game,
        pid: usize,
        ours: &[Pos],
        rival: usize,
    ) -> bool {
        self.unfriendly_door_soldier(g, pid, ours, rival).is_some()
    }

    /// A land combat unit that is not a scout.
    fn unfriendly_door_land_soldier(g: &Game, unit: &crate::game::Unit) -> bool {
        g.rules.units.get(unit.kind).is_some_and(|spec| {
            spec.class == "military"
                && spec.domain.as_deref().is_none_or(|domain| domain == "land")
                && spec.promotion_class != "recon"
                && (spec.is_melee_capable() || spec.has_ranged_attack())
        })
    }

    /// The journal's reason when this gene, not a known city within ten
    /// tiles, made `rival` the deterrent's neighbour. `None` otherwise and
    /// with the gene off.
    pub(super) fn unfriendly_door_reason(
        &self,
        g: &Game,
        pid: usize,
        rival: usize,
    ) -> Option<String> {
        let ours: Vec<Pos> = g
            .player_city_ids(pid)
            .into_iter()
            .map(|cid| g.cities[&cid].pos)
            .collect();
        if Self::deterrence_city_near(g, &ours, rival) {
            return None;
        }
        let (uid, gap) = self.unfriendly_door_soldier(g, pid, &ours, rival)?;
        let state =
            g.players[rival]
                .observed_diplomatic_state
                .get(&pid)
                .map_or("unfriendly", |state| {
                    if state == "DENOUNCED" {
                        "denouncing us"
                    } else {
                        "unfriendly"
                    }
                });
        Some(format!(
            "{} is {state} and its {} stands {gap} tile(s) from our nearest city with none of its \
             known cities within {DETERRENCE_NEAR_TILES}; such a sign preceded a declaration on us \
             within ten turns in 12.3% of rival-turns in our Deity games",
            g.players[rival].civ,
            g.units[&uid].kind.as_str().replace('_', " ")
        ))
    }
}
