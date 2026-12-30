//! At a table of our own seats the computer defends its cities against
//! conversion.
//!
//! A Religious Victory needs every other civilization to follow the faith. The
//! fewer there are, the sooner that is done: a player who kept to Religion won 28
//! of 89 games against three default seats, 17 of 54 against two and 108 of 177
//! duels. With this it wins 3 of 67, 7 of 59 and 89 of 177.
//!
//! `faith-war-at-match-point-2` is the answer that already existed: hunt the
//! spreaders at our cities, open a defensive war when they are about to turn
//! our majority, keep two soldiers at home for it. It is off by default because
//! the screen that sets defaults seats six, where one rival's faith rarely
//! decides a game. This turns it on for the whole of a table, unless it is
//! played in teams. `docs/VICTORY_GENES.md`, section 12, has the tables.
//!
//! It did so with four civilizations or fewer until 2026-12-30: "on level terms
//! one rarely decides so large a game". One seat that keeps to Religion does.
//! Against five of our strategies it won 238 of 300 games, against nine 64 of
//! 150. The war alone does not stop it: the last civilization it lacked was its
//! friend or its ally, so the seat also refuses a founder whose faith holds a
//! third of the others every pact (`converter-gets-no-pact`).
//!
//! That answer waits until the faith is one civilization from winning. Against
//! a computer with a higher level's bonuses it comes too late: at King one such
//! Religion seat beat three of ours in 49 of 80 games, around turn 109, and at
//! Deity in 53 of 60, around turn 80. Its Missionaries are among us from turn 25
//! and by then we have signed a friendship with it, which keeps our soldiers
//! from removing them. So with three civilizations or more a founder with more
//! bonuses than ours gets no friendship, the war opens at the first city that
//! turns, and there is a soldier at home for each city while its spreaders are
//! near. On level terms that costs more than it saves and nothing changes.
//!
//! Where the other seats leave Religion to one of theirs beside a person
//! (`one_faith_at_the_table`), five or more still leave that seat's crusade
//! alone and answer the person's faith, at once and at any size: with fewer
//! founders about, theirs spreads faster.
//!
//! Part of `adaptive-early-victory`. A live Civilization VI seat keeps the
//! genes it was given, and so does a bench seat that stands for one
//! (`gene_screen --assigned-lanes-stay`): Prince pays the host's players 20%
//! Production, so a founder there has more bonuses than ours. Rivals that were
//! told their table (`a_race_each`) and leave Religion to one of theirs do
//! answer the person's faith.
use super::*;

/// The most civilizations, ourselves included, at which a seat answers every
/// founder even beside a person whose table leaves Religion to one of its own.
const SMALL_TABLE: usize = 4;

impl AdvancedAi {
    /// Read once a turn: the defence is asked for in places that do not see the
    /// board.
    pub(super) fn reads_the_table(&mut self, g: &Game, pid: usize) {
        let stronger_founder = || {
            g.players.iter().any(|rival| {
                rival.alive
                    && rival.is_major()
                    && rival.religion.is_some()
                    && g.has_met(pid, rival.id)
                    && Self::has_more_bonuses(g, pid, rival.id)
                    && Self::another_is_no_stronger(g, pid, rival.id)
            })
        };
        self.guards_its_faith = self.adaptive_early_victory
            && g.victory_conditions.religious
            && Self::rivals_without_teams(g, pid).is_some_and(|rivals| {
                rivals > 0
                    && (self.has_met_the_persons_faith(g, pid)
                        || (!self.plays_as_a_live_seat(g, pid)
                            && (rivals < SMALL_TABLE
                                || self.answers_founders_at_a_large_table()
                                || stronger_founder())))
            });
    }

    /// Whether `rival` plays with more of a level's bonuses than we do. Less than
    /// nothing is no bonus: `gene_screen --rival-live-yields` holds a rival chair
    /// to what a live one makes, 10.8% under its rung's Production for RHAI at
    /// Prince, and to that chair every seat without the discount read as a
    /// stronger founder and got its early war.
    pub(super) fn has_more_bonuses(g: &Game, pid: usize, rival: usize) -> bool {
        let bonus = |seat: usize| g.handicap_yield_pct(seat).production.max(0.0);
        bonus(rival) > bonus(pid)
    }

    /// Whether this seat answers the faith `rival` founded: with the gene or at
    /// a table anybody's. On a larger live board, and beside a person at a larger
    /// table that leaves Religion to one of its own, only the person's or a
    /// stronger rival's. Never the faith our own table plays for.
    pub(super) fn answers_the_faith_of(&self, g: &Game, pid: usize, rival: usize) -> bool {
        !self.is_our_tables_faith(g, rival)
            && (self.faith_war_at_match_point_2
                || (self.guards_its_faith
                    && ((self.answers_founders_at_a_large_table()
                        && !self.plays_as_a_live_seat(g, pid))
                        || Self::rivals_without_teams(g, pid)
                            .is_some_and(|rivals| rivals < SMALL_TABLE)
                        || self.meets_the_converter_early(g, pid, rival))))
    }

    /// Whether five civilizations or more are a table that answers every founder.
    /// Not where Religion is left to one of the table's own seats, and not for
    /// the chairs that stand for RHAI (`set_rival_rules_frozen`): they keep the
    /// rules they were measured with. It reached them for some hours on
    /// 2026-12-30, and our Religion seat won 9 of 192 Series 5 tables, not 21.
    fn answers_founders_at_a_large_table(&self) -> bool {
        !self.table_has_one_faith && !self.rival_rules_frozen
    }

    /// Whether this seat plays `faith-war-at-match-point-2` against anybody:
    /// with the gene, at a table, or for a person's faith.
    pub(super) fn fights_the_converter(&self) -> bool {
        self.faith_war_at_match_point_2 || self.guards_its_faith
    }

    /// Whether a third civilization has no more bonuses than we do, so that we
    /// are not alone against a stronger rival.
    pub(super) fn another_is_no_stronger(g: &Game, pid: usize, rival: usize) -> bool {
        g.players.iter().any(|third| {
            third.alive
                && third.is_major()
                && third.id != pid
                && third.id != rival
                && !Self::has_more_bonuses(g, pid, third.id)
        })
    }

    /// Whether `rival`, once we know it, is answered before its faith is close
    /// to winning: it plays with more bonuses than we do, and we are not alone
    /// against it, or it is the person whose table plays for one faith. The
    /// early war won no more duels, and cost a seat among three King rivals
    /// games and cities.
    pub(super) fn meets_the_converter_early(&self, g: &Game, pid: usize, rival: usize) -> bool {
        self.guards_its_faith
            && g.has_met(pid, rival)
            && (self.is_the_persons_faith(g, rival)
                || (!self.large_no_barbarians_planning_game(g)
                    && Self::has_more_bonuses(g, pid, rival)
                    && Self::another_is_no_stronger(g, pid, rival)))
    }

    /// Whether `faith`, which `rival` founded, has begun to turn the table and
    /// has not turned us: a city of ours leans to it, or a third civilization
    /// follows it.
    pub(super) fn conversion_has_begun(g: &Game, pid: usize, rival: usize, faith: &str) -> bool {
        !g.civ_follows_religion(pid, faith)
            && (Self::our_cities_on_the_faith(g, pid, faith) > 0
                || g.players.iter().any(|other| {
                    other.alive
                        && other.is_major()
                        && other.id != pid
                        && other.id != rival
                        && g.civ_follows_religion(other.id, faith)
                }))
    }
}

#[cfg(test)]
mod tests;
