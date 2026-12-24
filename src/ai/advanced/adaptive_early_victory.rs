//! Choose an opening race before the adaptive seat has progress to compare.
//!
//! Early Diplomatic points and a Prophet are both scarce. A strategy chosen
//! only after points or conversions appear misses the decisions that earn
//! them. Use the ordinary targeted player for the chosen race so its research,
//! city queues and spending all follow the same plan. When the only other
//! way to win before the tally is to take every capital, or there is none,
//! open for Score. The duel planner can still take a winning offensive.
//!
//! Which race depends on the lobby, because the roster agents that differ
//! only in the victory they are assigned win at very different rates in each
//! (`data/strategy_elo*`, and tables of the deployment genome with the victory
//! drawn per seat, 2026-12-23 and 12-24; `docs/VICTORY_GENES.md`, section 12,
//! has the tables):
//!
//! - **Religion** with up to four civilizations on level terms, and up to three
//!   at any difficulty. It is won 20 to 50 turns before any other race. Alone
//!   in it a seat won 83 of 100 four-player games; beside a second one, 12. So
//!   it leaves the race it opened on once a rival it has met holds to a faith
//!   of its own ([`AdvancedAi::leave_a_contested_religion`]).
//! - **Culture** next, and first with five or more civilizations. On level
//!   terms only: a rival with a difficulty bonus piles up the Culture that
//!   keeps its people at home.
//! - **Diplomacy** first against a difficulty bonus with four or more
//!   civilizations, where it is open. It went first at every table until the
//!   seats of a simulated Congress stopped moving their votes after seeing the
//!   others' (#9112, 2026-12-24), which had handed it most games.
//! - **Science** where Diplomacy is closed too, from the opening, which gives
//!   the first Campuses time to pay off. Emperor to Deity with four or more
//!   civilizations it won 86 of 266, against 42 of 250 opening on Religion and
//!   68 of 267 on Culture.
//!
//! A game that **starts in a later era** is won by Diplomacy, wherever it is
//! open: from the Classical era with four or more civilizations, the Medieval
//! with three, the Renaissance in teams and the Industrial in a duel
//! ([`AdvancedAi::diplomacy_opens_a_later_start`]). Seats there used to open on
//! nothing. In six-player games from the Medieval, Industrial and Atomic eras
//! that won 38 of 429 and Diplomacy 245 of 414.
//!
//! In a team one member founds a religion and stays with it; the others play
//! for Science in a team of three or more and for Culture in a pair
//! ([`AdvancedAi::team_opening`]). Teams used to open on nothing and turn to
//! Science at turn 120: at the same tables that won 14 of 47 games with three
//! a side and this 34 of 46, and 10 of 81 against 62 of 95 with two a side.
//!
//! A lobby can require **several victories**. A seat that has banked the one it
//! plays for goes on to the next ([`AdvancedAi::play_for_the_next_victory`]).
//!
//! Once assigned, leave other changes to the existing handovers.

use super::*;

/// The order of Prince, the difficulty that gives no major a bonus.
const LEVEL_TERMS_ORDER: usize = 3;
/// The most civilizations a crusade is the better opening among on level terms.
const CRUSADE_MAJORS: usize = 4;
/// Start eras, counted from the Ancient era at 0.
const CLASSICAL: usize = 1;
const MEDIEVAL: usize = 2;
const INDUSTRIAL: usize = 4;

impl AdvancedAi {
    /// Called after releasing any assignment the lobby disabled, before the
    /// first reader of the target. Also serves a controller restarted in the
    /// opening. Never redirect an enabled assignment or a counter-campaign.
    pub(super) fn choose_early_victory(&mut self, g: &Game, pid: usize) {
        if !self.adaptive_early_victory
            || !self.victory_planning
            || self.forced_target_player.is_some()
        {
            return;
        }
        if self.victory_target.is_some() {
            if !self.play_for_the_next_victory(g, pid) {
                self.leave_a_contested_religion(g, pid);
            }
            return;
        }
        if g.is_arena() {
            return;
        }
        // Use the game's clock. Durations such as a trade agreement scale
        // differently. Enter only during the first tenth and leave at least
        // four fifths of a normal game on the lobby's clock in total.
        let normal = g.game_speed.turn_limit();
        if g.turn > normal / 10 || g.turn_limit().is_none_or(|end| end < 4 * normal / 5) {
            return;
        }
        let us = &g.players[pid];
        if !us.alive || us.is_minor || us.is_barbarian {
            return;
        }
        let target = match Self::rivals_without_teams(g, pid).map(|rivals| rivals + 1) {
            None => Self::team_opening(g, pid),
            Some(majors) if Self::diplomacy_opens_a_later_start(g, majors) => {
                Some(VictoryTarget::Diplomacy)
            }
            // With Diplomacy closed the plans were level from here on.
            Some(CRUSADE_MAJORS..) if g.world_era > MEDIEVAL => None,
            Some(majors) if Self::religion_opens(g, pid, majors) => Some(VictoryTarget::Religion),
            Some(majors) => Self::opening_beside_religion(g, majors),
        };
        let Some(target) = target else {
            return;
        };
        think!(self.journal(), Strategy, Strategy,
            "Opening on {}", target.as_str();
            "adaptive-early-victory: no assigned race, {} turns available for the opening plan", g.max_turns.saturating_sub(g.turn));
        self.retarget(target);
        self.chose_its_lane = true;
    }

    /// The other majors, or `None` in a game this seat has a team in. Only the
    /// public lobby size matters here, never the strength, identity or
    /// location of a civilization we have yet to meet.
    fn rivals_without_teams(g: &Game, pid: usize) -> Option<usize> {
        let mut rivals = 0;
        for player in g.players.iter().filter(|p| !p.is_minor && !p.is_barbarian) {
            if g.same_team(pid, player.id) {
                return None;
            }
            rivals += usize::from(player.id != pid);
        }
        Some(rivals)
    }

    /// Whether Diplomacy goes first because the game starts in a later era,
    /// where the World Congress is open, or soon will be, before another
    /// victory can be built. With few rivals to convert, Religion holds longer.
    fn diplomacy_opens_a_later_start(g: &Game, majors: usize) -> bool {
        let from = match majors {
            ..=2 => INDUSTRIAL,
            3 => MEDIEVAL,
            _ => CLASSICAL,
        };
        g.victory_conditions.diplomatic && g.world_era >= from
    }

    /// The race a seat with teammates opens on: one member founds a religion
    /// and the rest build together for another victory. A team wins by
    /// Religion once its opponents follow any faith of its members, and one
    /// founder is enough to keep the other side from doing it to them.
    /// In a game that starts after the Medieval era the whole team plays for
    /// Diplomacy instead.
    fn team_opening(g: &Game, pid: usize) -> Option<VictoryTarget> {
        if g.victory_conditions.diplomatic && g.world_era > MEDIEVAL {
            return Some(VictoryTarget::Diplomacy);
        }
        if g.victory_conditions.religious && Self::team_founder(g, pid) == Some(pid) {
            return Some(VictoryTarget::Religion);
        }
        Self::team_lane_beside_the_founder(g, pid)
    }

    /// The member that races for a Prophet: the one that has it, else the
    /// first that could. A person on the team plays for what they like, so
    /// never count on them. `None` once no Prophet is left for the team.
    fn team_founder(g: &Game, pid: usize) -> Option<usize> {
        let members: Vec<usize> = g
            .team_members(pid)
            .into_iter()
            .filter(|&id| g.players[id].alive && !g.is_human_seat(id))
            .collect();
        let holds =
            |id: &usize| g.players[*id].religion.is_some() || g.players[*id].prophet_pending;
        members.iter().copied().find(holds).or_else(|| {
            members
                .into_iter()
                .find(|&id| g.players[id].civ != "Kongo" && !Self::religion_race_lost(g, id))
        })
    }

    /// What the members beside the founder play for. Three together finish the
    /// space race; see the module for the tables.
    fn team_lane_beside_the_founder(g: &Game, pid: usize) -> Option<VictoryTarget> {
        use VictoryTarget::{Culture, Diplomacy, Science};
        let order = if g.team_members(pid).len() >= 3 {
            [Science, Culture, Diplomacy]
        } else {
            [Culture, Diplomacy, Science]
        };
        order
            .into_iter()
            .find(|lane| g.victory_conditions.is_enabled(lane.as_str()))
    }

    /// Whether this seat opens on the Prophet race.
    fn religion_opens(g: &Game, pid: usize, majors: usize) -> bool {
        let rules = &g.victory_conditions;
        let us = &g.players[pid];
        if !rules.religious || majors < 2 {
            return false;
        }
        // More rivals to convert, and more of them with a faith to defend.
        if majors > CRUSADE_MAJORS && (rules.culture || rules.diplomatic) && Self::on_level_terms(g)
        {
            return false;
        }
        // Against a difficulty bonus the seat that opened on Science won twice
        // as often as the one that opened here. See the module.
        if majors >= CRUSADE_MAJORS
            && !Self::on_level_terms(g)
            && matches!(
                Self::opening_beside_religion(g, majors),
                Some(VictoryTarget::Science | VictoryTarget::Diplomacy)
            )
        {
            return false;
        }
        if us.religion.is_some() || us.prophet_pending {
            return true;
        }
        // Only risk a contested founding when we can switch out if the last
        // Prophet goes elsewhere. The model has a civilization but no separate
        // leader identity for Kongo, so do not presume its leader can found
        // without evidence of our own Prophet.
        Self::race_after_religion(g, majors).is_some()
            && us.civ != "Kongo"
            && !Self::religion_race_lost(g, pid)
    }

    /// No major plays with a difficulty bonus.
    fn on_level_terms(g: &Game) -> bool {
        g.difficulty_spec().order <= LEVEL_TERMS_ORDER
    }

    /// The race this lobby favours with Religion left out of it.
    fn opening_beside_religion(g: &Game, majors: usize) -> Option<VictoryTarget> {
        let rules = &g.victory_conditions;
        if majors < 2 {
            None
        } else if rules.culture && (Self::on_level_terms(g) || !(rules.science || rules.diplomatic))
        {
            Some(VictoryTarget::Culture)
        } else if rules.diplomatic {
            Some(VictoryTarget::Diplomacy)
        } else if rules.science {
            (majors >= 4 && rules.score).then_some(VictoryTarget::Science)
        } else {
            // A points economy needs time to grow. More capitals to capture
            // make that plan at least as relevant as it is in a duel.
            (rules.score && !rules.religious).then_some(VictoryTarget::Score)
        }
    }

    /// Where a seat goes when the Religion it opened on is contested. Culture
    /// before Diplomacy, at any difficulty: in duels above Prince 12 of the 13
    /// games won from a Religion opening were won there.
    fn race_beside_a_crusade(g: &Game, majors: usize) -> Option<VictoryTarget> {
        if g.victory_conditions.culture && g.victory_conditions.diplomatic {
            return Some(VictoryTarget::Culture);
        }
        Self::opening_beside_religion(g, majors)
    }

    /// The same once no Prophet is left, when any race will do.
    fn race_after_religion(g: &Game, majors: usize) -> Option<VictoryTarget> {
        Self::race_beside_a_crusade(g, majors).or_else(|| Self::religion_handover_lane(g))
    }

    /// A lobby can ask for several kinds of victory. Once ours is banked it
    /// counts no further, so play for the next one still open: Diplomacy,
    /// then Culture, Science and Score. True when the seat changed plans.
    fn play_for_the_next_victory(&mut self, g: &Game, pid: usize) -> bool {
        if g.is_finished() || g.effective_required_victories() < 2 {
            return false;
        }
        let team = g.team_members(pid);
        let banked = |lane: VictoryTarget| {
            team.iter().any(|member| {
                g.victories_won
                    .get(member)
                    .is_some_and(|won| won.contains(lane.as_str()))
            })
        };
        let Some(done) = self.victory_target.filter(|&lane| banked(lane)) else {
            return false;
        };
        let open = &g.victory_conditions;
        let Some(next) = [
            (VictoryTarget::Diplomacy, open.diplomatic),
            (VictoryTarget::Culture, open.culture),
            (VictoryTarget::Science, open.science),
            (VictoryTarget::Score, open.score),
        ]
        .into_iter()
        .find_map(|(lane, open)| (open && !banked(lane)).then_some(lane)) else {
            return false;
        };
        think!(self.journal(), Strategy, Strategy,
            "Playing for {} next", next.as_str();
            "adaptive-early-victory: {} is banked and this game takes {} victories", done.as_str(), g.effective_required_victories());
        self.retarget(next);
        true
    }

    /// A seat that chose Religion for itself leaves it when no religion of its
    /// own can be founded any more, or when a rival it has met holds to a
    /// faith of its own while nobody has taken ours. Read from a fifth of the
    /// speed's clock (turn 50 Online), when a rival set on the same race has
    /// founded, to two fifths, after which there is no time to change plans.
    ///
    /// In 4-player games with Diplomacy closed a Religion seat that met no
    /// such rival by turn 60 went on to win 18 of 29, one that did 1 of 13.
    fn leave_a_contested_religion(&mut self, g: &Game, pid: usize) {
        if !self.chose_its_lane || self.victory_target != Some(VictoryTarget::Religion) {
            return;
        }
        let normal = g.game_speed.turn_limit();
        let majors = Self::rivals_without_teams(g, pid).map(|rivals| rivals + 1);
        // The host can report the last Prophet gone for one frame as our own
        // arrives, so a lost race has to read lost on a later turn too. A
        // contested one is only left for a victory worth opening on.
        let lane = if Self::religion_race_lost(g, pid) {
            if *self.religion_race_lost_since.get_or_insert(g.turn) == g.turn {
                return;
            }
            match majors {
                Some(majors) => Self::race_after_religion(g, majors),
                None => Self::team_lane_beside_the_founder(g, pid),
            }
        } else {
            self.religion_race_lost_since = None;
            // A team's founder stays: its faith is what holds the other side's.
            let Some(majors) = majors else {
                return;
            };
            if !(normal / 5..=2 * normal / 5).contains(&g.turn)
                || !Self::religion_is_contested(g, pid)
            {
                return;
            }
            Self::race_beside_a_crusade(g, majors)
        };
        let Some(lane) = lane else {
            return;
        };
        think!(self.journal(), Strategy, Strategy,
            "Leaving the Religion race for {}", lane.as_str();
            "adaptive-early-victory: {} of {} religions founded, and a rival holds to its own", g.religions_founded(), g.max_religions());
        self.retarget(lane);
    }

    /// Whether a rival major follows the religion it founded while no rival
    /// follows ours.
    fn religion_is_contested(g: &Game, pid: usize) -> bool {
        let follows = |id: usize, faith: &Option<String>| {
            faith
                .as_deref()
                .is_some_and(|faith| g.civ_follows_religion(id, faith))
        };
        let ours = &g.players[pid].religion;
        let mut held = false;
        for rival in g
            .players
            .iter()
            .filter(|p| p.id != pid && p.alive && !p.is_minor && !p.is_barbarian)
        {
            if follows(rival.id, ours) {
                return false;
            }
            held |= follows(rival.id, &rival.religion);
        }
        held
    }
}

#[cfg(test)]
mod tests;
