//! `every-lane-fights-the-conversion`: the defence by force against a rival
//! faith answers on every victory lane, not on the Domination lane alone.
//!
//! **Why (the strategy Elo tables, `data/strategy_elo_games.jsonl`, 2,880
//! pool tables of 2026-11-24 to 11-28).** A Religious Victory ends 49% of the
//! four-major tables (1,410 of 2,880) at a median turn of 123, and it is the
//! one victory no seat at the table stops. HolyRoller wins 83% of the tables
//! it sits at (944 of 1,144), and with it at the table the other Deployment
//! agents win 3% to 17% of theirs, against 21% to 60% without it. ByTheBook,
//! with no opt-in gene at all, wins 20% of the tables HolyRoller is away from,
//! every one of them on Religion. The rung tables read the same way: the
//! Emperor, Immortal and Deity stand-ins win 46%, 40% and 36% of their tables
//! on Religion (median turns 97, 86 and 80).
//!
//! A traced sample (192 tables, 2026-12-04) shows how the last holdout goes:
//! in 57 of 105 Religious endings two losers had already flipped ten turns
//! before the end, and the third lost its majority inside those ten turns
//! (one Expansion seat went from 6 of 16 cities to 16 of 16 between turns
//! 130 and 141). The founder walks its Apostles in at peace and nothing
//! meets them.
//!
//! The answers exist and each reads the lane. `do_spread` has no target-side
//! gate, and a seat's soldiers may condemn a spreader only at war with its
//! owner, so the defence is a war fought at home:
//!
//! - the faith war (`faith-war-before-the-flip-2`, on in the deployment
//!   genome) opens only where `faith_war_lane` allows it: the Domination
//!   lane, and the Diplomacy lane under `faith-war-defends-the-diplomat`;
//! - the heretic hunt (`advanced/air_surge/heretic_hunt.rs`), the pass that
//!   walks a soldier onto a spreader up to a move away, runs for a
//!   Domination seat only, so in a war any other seat does open (the heretic
//!   strike) its soldiers condemn only a spreader that ends its walk beside
//!   one of them (`condemn_step`);
//! - the religious interception, the match-point declaration that condemns a
//!   spreader standing beside a soldier, is a Domination seat's too.
//!
//! A Science, Culture, Diplomacy or untargeted seat therefore watches the
//! spreaders it could remove convert the cities whose majority is its whole
//! veto on that victory.
//!
//! **What the gene does.** The three seams stop reading the lane:
//!
//! - `faith_war_lane` answers every lane but Religion, so the faith war
//!   opens there under the family's own trigger and gates (a spreader within
//!   six tiles of our cities, a city of ours on the faith, our majority still
//!   out; the power floor, the rout ratio, the war limit, the treasury and
//!   the income; legality; version 2's founder rule and cooldown) and ends
//!   by the family's own exit;
//! - the heretic hunt runs for every seat at war with a spreader's owner,
//!   the Religion lane included, without `air-surge-2`: a spreader condemned
//!   inside our own borders costs no lane anything;
//! - the religious interception opens and holds for every lane but Religion.
//!
//! The Religion lane keeps its peace: its own Missionaries work the same
//! rival's cities, and a war hands them to that rival's soldiers. Its
//! defence is the lane's own (`religion-seat-defends-its-faith`).
//!
//! Nothing here is tuned to the tables above. No threshold is added or
//! moved; the gene only lets the gates that were measured on the Domination
//! lane's live games (`advanced/faith_war_before_the_flip.rs`,
//! `advanced/holdout_faith_war.rs`: a founder's spreaders reached our cities
//! at 0.26 a turn at war against 1.47 at peace) decide on the other lanes.
//!
//! **Measured (strategy Elo rung tables played on the CI runner, 2026-12-04;
//! the seven Deployment agents switched together, the same tables in every
//! arm).**
//! - 56 Emperor, 36 Immortal and 8 King tables: the level's stand-in won 68
//!   of 100 with the gene off and 58 with it on; the Deployment agents won
//!   30 and 40. With `faith-war-at-match-point`, `faith-war-on-a-small-world`
//!   and `own-flip-faith-war-asks-no-power` on as well, 48 and 50. The
//!   stand-in's Religious wins: Emperor 27, 21 and 10; Immortal 23, 20 and
//!   11. Condemnations by the agents' soldiers: 26, 193 and 333.
//! - Those three genes without this one, on 24 Immortal tables: the agents
//!   won 3 against 2 with everything off, and 8 with all four. Two of the
//!   three ride the faith war this gene opens, and none of them walks a
//!   soldier onto a spreader.
//! - The wars cost cities: the agents lost 41, 55 and 93 on the Emperor and
//!   Immortal tables, and took 84, 131 and 195.
//! - At Deity (32 tables, all four genes) the stand-in's Religious wins fell
//!   from 14 to 6 and it won on Culture or Science instead (13 to 20); the
//!   agents won 6 against 5.
//! - 48 pool tables (four roster agents at Prince): `holy`, which wins by
//!   conversion, won 16 of the 20 it sat at with the gene off, 12 with it on
//!   and 10 with all four; the other six Deployment agents won 31, 36 and
//!   38. Religious endings: 23, 16 and 13.
//!
//! Off: unchanged.

use super::*;

impl AdvancedAi {
    /// Whether the gene opens the faith war and the religious interception
    /// to this seat's lane: on, and the lane is not Religion.
    pub(super) fn every_lane_fights(&self, g: &Game) -> bool {
        // WIP study switch, removed before this pull request is ready.
        static RELIGION_FIGHTS: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        let religion_fights = *RELIGION_FIGHTS
            .get_or_init(|| std::env::var("ELO_RELIGION_FIGHTS").is_ok_and(|on| !on.is_empty()));
        self.every_lane_fights_the_conversion
            && (religion_fights || self.active_victory_target(g) != Some(VictoryTarget::Religion))
    }

    /// Whether the religious interception answers this seat's lane: the
    /// Domination lane, and every lane but Religion under the gene.
    pub(super) fn interception_lane(&self, g: &Game) -> bool {
        self.active_victory_target(g) == Some(VictoryTarget::Domination)
            || self.every_lane_fights(g)
    }

    /// Whether the heretic hunt runs for this seat: a Domination seat under
    /// `air-surge-2`, and every seat under the gene.
    pub(super) fn heretic_hunt_runs(&self, g: &Game) -> bool {
        self.every_lane_fights_the_conversion
            || (self.air_surge_2
                && self.active_victory_target(g) == Some(VictoryTarget::Domination))
    }
}

#[cfg(test)]
mod tests;
