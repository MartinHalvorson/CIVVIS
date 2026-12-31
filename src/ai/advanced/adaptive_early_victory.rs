//! Choose an opening race before the adaptive seat has progress to compare.
//!
//! Early Diplomatic points and a Prophet are both scarce. A strategy chosen
//! only after points or conversions appear misses the decisions that earn
//! them. Use the ordinary targeted player for the chosen race so its research,
//! city queues and spending all follow the same plan. When the only other
//! way to win before the tally is to take every capital, or there is none,
//! open for Score. The duel planner can still take a winning offensive.
//!
//! **Computer seats split the races** ([`AdvancedAi::split_opening`]). With three
//! or more civilizations one plays for Diplomacy, one for Religion and the rest
//! for Culture, dealt by their place in the lobby. Until 2026-12-24 each seat
//! opened on the race that won most often for one seat at a mixed table, so all
//! of them opened on the same one. That is the wrong table to sit down at:
//! a race for Diplomatic points or converts pays one seat (alone in it a seat
//! won 45 to 60 in 100 six-player games, with two others 10 to 16), and the
//! races nobody played for were free for an opponent. A seat on a plan drawn at
//! random won 41 of 137 six-player games against the old table and 9 of 131
//! against this one; `docs/VICTORY_GENES.md`, section 12, has every lobby.
//!
//! **Among ten or more** the rest play for Science, not Culture, and among eight or
//! nine without Religion and Diplomacy they build first (`big_table_opening.rs`).
//!
//! With **three civilizations from Emperor up, or four from Immortal up**, nobody
//! plays for Diplomacy: Culture ends the game before the World Congress can. One
//! more seat on Culture leaves an opponent on it less.
//!
//! Where **Science is the only race open**, every seat runs it from the first
//! turn. Until 2026-12-25 it opened on nothing without the Score victory or with
//! two or three civilizations, and turned to Science at turn 120. Where
//! **conquest is the only victory**, every seat plays for that. It opened on
//! nothing there too. Nor does it make friends or allies, whom it could not
//! attack ([`AdvancedAi::conquest_bars_pacts`]). Where **Religion is the only
//! victory**, every seat that can still found one races for a Prophet; it used
//! to need another victory to fall back on.
//!
//! A game that **starts in a later era** has its World Congress open from the
//! first turns, so a third seat plays for Diplomacy as well.
//!
//! A **live Civilization VI board** has nobody to split with either: its other
//! seats are the host's players. That seat opens on Religion where it can found one
//! ([`AdvancedAi::opening_among_strangers`]), and among four or more keeps it while
//! a rival holds to another: rivals that are not after it seldom take it back. Only
//! at Prince with Diplomacy open does it still open on Culture among five or more,
//! where every race wins nearly every game. On the same maps against rivals held to
//! real ones' yields (`docs/GENE_SCREEN.md`), a seat assigned Religion won 26 of 60
//! games at Deity and 46 of 59 at Emperor, and one assigned Science 4 and 31 of 60;
//! with Diplomacy open and rivals that vote against it, 48 and 82 of 99, and one
//! assigned Diplomacy 13 and 60. The same rule applies regardless of which rival AI
//! mod is installed. Where it founds none and Diplomacy is closed, it plays for
//! Science. Until 2026-12-30 that was Culture, and at Prince so was the opening
//! itself with five or more. `docs/VICTORY_GENES.md` has what both cost.
//!
//! That is a seat without a bonus. One that was given Emperor's or more itself
//! opens on Science with Diplomacy closed, among five or more. Of 150 Deity games
//! each with Emperor's against RHAI, Science and Religion won:
//!
//! | Players | Science | Religion |
//! |---|---:|---:|
//! | 4, three sets of maps | 90, 88 and 87 | **125, 118 and 122** |
//! | 6 | 82 | 88 |
//! | 8 | **81** | 49 |
//! | 10 | **77** | 28 |
//!
//! Three rivals are converted before a ship lands and seven are not. With King's,
//! among six, Religion still won more: 51 to 27, and 139 to 119 against Firaxis's
//! AI. `docs/VICTORY_GENES.md` has every lobby. With Diplomacy open the four races won 80 to 90 of 96, and nothing changes.
//!
//! In a **duel** there is nobody to split with, and Diplomacy opens it. Religion
//! did until both sides defended against it (`table_guards_its_faith`): from
//! then on it won 91 of 201 duels and Diplomacy 137 of 189. A live seat, whose
//! rival is the host's, still opens on Religion before an Industrial start, and
//! so does any seat with Diplomacy closed. With Religion closed it is Culture. A
//! live seat plays for that on level terms only, and for Diplomacy against a
//! difficulty bonus, which piles up the Culture that keeps a rival's people at
//! home.
//!
//! Beside a person the other computer seats leave Religion to the one dealt it,
//! and it stays (`one_faith_at_the_table.rs`).
//!
//! Beside **named players** that run one of these races the free seats share out
//! the rest, and in a person's chair one plays for Diplomacy
//! (`reads_the_line_up.rs`).
//!
//! The **Workshop's rivals** are told who else of theirs is at the table. Those
//! without an assigned victory leave Religion to one that plays for it, and it
//! is the only one to found a religion (`a_race_each.rs`).
//!
//! A seat leaves the Religion it opened on once a rival it has met holds to a
//! faith of its own ([`AdvancedAi::leave_a_contested_religion`]). So does a
//! seat assigned Religion, for Culture, on level terms and among three. Among
//! four or more it leaves only once it can no longer found one.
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
/// Emperor's place on the scale of cheating (`Game::seat_cheat_level`).
const LAUNCH_BONUS_LEVEL: usize = 2;
/// The most civilizations a crusade is the better opening among on level terms.
pub(super) const CRUSADE_MAJORS: usize = 4;
/// Start eras, counted from the Ancient era at 0.
pub(super) const MEDIEVAL: usize = 2;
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
        let dealt = self.races_dealt(g);
        // A seat that is alone at the table has nobody to leave it the Prophets,
        // nor anybody whose race it could double.
        let in_company = dealt.len() > 1;
        if in_company {
            self.table_has_one_faith = dealt.contains(&Some(VictoryTarget::Religion));
        }
        if self.victory_target.is_some() {
            if !self.play_for_the_next_victory(g, pid) {
                self.leave_a_contested_religion(g, pid);
                self.leave_a_trailing_science_race(g, pid);
                self.leave_a_congress_race(g, pid);
                self.leave_a_trailing_culture_race(g, pid);
            }
            return;
        }
        // ProdMaxxer opens on no race and names its victory later
        // (`production_first`).
        if self.plays_industry_first || g.is_arena() {
            return;
        }
        // Use the game's clock. Durations such as a trade agreement scale
        // differently. Enter only during the first tenth and leave at least
        // four fifths of a normal game on the lobby's clock in total. A race
        // dealt at a table of ours is the same whenever the game was loaded, and
        // a seat alone at its table opens as among strangers on any turn.
        let normal = g.game_speed.turn_limit();
        let opens = g.turn <= normal / 10;
        let dealt = dealt.get(self.place_at_the_table).copied().flatten();
        if dealt.is_none() && !opens || g.turn_limit().is_none_or(|end| end < 4 * normal / 5) {
            return;
        }
        let us = &g.players[pid];
        if !us.alive || us.is_minor || us.is_barbarian {
            return;
        }
        let mut from_the_line_up = false;
        let target = match Self::rivals_without_teams(g, pid).map(|rivals| rivals + 1) {
            Some(_) if in_company && dealt.is_some() => dealt,
            None => Self::team_opening(g, pid),
            Some(majors) if majors > 2 && self.plays_as_a_live_seat(g, pid) => {
                self.opening_among_strangers(g, pid, majors)
            }
            // With Diplomacy closed the plans were level from here on.
            Some(CRUSADE_MAJORS..)
                if g.world_era > MEDIEVAL && !g.victory_conditions.diplomatic =>
            {
                None
            }
            Some(majors) if majors > 1 && Self::only_space_is_raced_for(g, pid) => {
                Some(VictoryTarget::Science)
            }
            Some(majors) if majors > 1 && Self::only_conquest_wins(g, pid) => {
                Some(VictoryTarget::Domination)
            }
            Some(majors) if majors > 2 => {
                let read = self.opening_from_the_line_up(g, pid, majors);
                from_the_line_up = matches!(read, Some(VictoryTarget::Religion));
                read.or_else(|| Self::split_opening(g, pid, majors))
            }
            Some(2) if Self::congress_decides_a_duel(g, pid) => Some(VictoryTarget::Diplomacy),
            Some(2) if Self::may_found(g, pid, 2) => Some(VictoryTarget::Religion),
            Some(2)
                if g.victory_conditions.culture
                    && !super::battle_planner::mirrored_board(g, pid) =>
            {
                Some(VictoryTarget::Culture)
            }
            Some(majors) => Self::opening_beside_religion(g, majors),
        };
        let Some(target) = target else {
            return;
        };
        self.table_has_one_faith |= Self::a_computer_plays_for_religion(g, pid);
        let target = if Self::races_for_space_at_a_big_table(g, pid, target) {
            VictoryTarget::Science
        } else {
            target
        };
        if self.builds_first_at_a_big_table(g, pid, target) {
            return;
        }
        think!(self.journal(), Strategy, Strategy,
            "Opening on {}", target.as_str();
            "adaptive-early-victory: no assigned race, {} turns available for the opening plan", g.max_turns.saturating_sub(g.turn));
        self.retarget(target);
        // It plays the race a named player would have, and stays in it as one does.
        self.chose_its_lane = !from_the_line_up;
    }

    /// Whether the space race is the one race this lobby leaves open. Every
    /// seat ends up in it, so it is played for from the first turn. A game from
    /// a Renaissance start on was not measured and opens as before.
    fn only_space_is_raced_for(g: &Game, pid: usize) -> bool {
        let rules = &g.victory_conditions;
        rules.science
            && !(rules.culture || rules.diplomatic || rules.religious)
            && g.world_era <= MEDIEVAL
            && !super::battle_planner::mirrored_board(g, pid)
    }

    /// Whether taking every capital is the one way to win. A live board was not
    /// measured and opens as before.
    fn only_conquest_wins(g: &Game, pid: usize) -> bool {
        let rules = &g.victory_conditions;
        rules.domination
            && !(rules.science || rules.culture || rules.diplomatic || rules.religious)
            && !rules.score
            && !super::battle_planner::mirrored_board(g, pid)
    }

    /// Whether converting every civilization is the one way to win. A live board
    /// was not measured and opens as before.
    fn only_religion_wins(g: &Game, pid: usize) -> bool {
        let rules = &g.victory_conditions;
        rules.religious
            && !(rules.science || rules.culture || rules.diplomatic || rules.domination)
            && !rules.score
            && !super::battle_planner::mirrored_board(g, pid)
    }

    /// Whether this seat makes no friends or allies because every rival has to
    /// be conquered: a friendship bars both sides from declaring war, and
    /// seats renewed theirs all game.
    pub(super) fn conquest_bars_pacts(&self, g: &Game, pid: usize) -> bool {
        self.adaptive_early_victory && Self::only_conquest_wins(g, pid)
    }

    /// Whether a duel opens on Diplomacy. A rival that defends its cities
    /// (`table_guards_its_faith`) is seldom converted before the World Congress
    /// is won. The host's players on a live board do not, until the Congress is
    /// near from the start.
    pub(super) fn congress_decides_a_duel(g: &Game, pid: usize) -> bool {
        g.victory_conditions.diplomatic
            && (g.world_era >= INDUSTRIAL
                || g.victory_conditions.religious && !super::battle_planner::mirrored_board(g, pid))
    }

    /// The other majors, or `None` in a game this seat has a team in. Only the
    /// public lobby size matters here, never the strength, identity or
    /// location of a civilization we have yet to meet.
    pub(super) fn rivals_without_teams(g: &Game, pid: usize) -> Option<usize> {
        let mut rivals = 0;
        for player in g.players.iter().filter(|p| p.is_major()) {
            if g.same_team(pid, player.id) {
                return None;
            }
            rivals += usize::from(player.id != pid);
        }
        Some(rivals)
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
                .find(|&id| !g.seats_mvemba(id) && !Self::religion_race_lost(g, id))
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

    /// Diplomacy and Religion each pay one seat at a table: a second one in the
    /// race takes its votes or its converts and hands the game to somebody
    /// else. A race nobody plays for is a race an opponent has to itself. So the
    /// last computer seats take one each and the rest play for Culture. All
    /// they need to know of each other is the list of seats in the lobby.
    pub(super) fn split_opening(g: &Game, pid: usize, majors: usize) -> Option<VictoryTarget> {
        use VictoryTarget::{Culture, Diplomacy, Religion, Science};
        let rules = &g.victory_conditions;
        let seats_after = g
            .players
            .iter()
            .skip(pid + 1)
            .filter(|p| p.is_major() && !g.is_human_seat(p.id))
            .count();
        // TRIAL, not for merging: among three beside a person our second seat plays for
        // Culture at every level. The person's own chair keeps its choice.
        let beside_a_person = majors == 3 && !g.human_seats.is_empty() && !g.is_human_seat(pid);
        let races = if beside_a_person && rules.culture && g.world_era < MEDIEVAL {
            &[Religion][..]
        } else {
            Self::scarce_races(g, majors)
        };
        let taken = races
            .iter()
            .copied()
            .filter(|lane| rules.is_enabled(lane.as_str()))
            .nth(seats_after);
        match taken {
            Some(Diplomacy) => return taken,
            Some(Religion) if Self::may_found(g, pid, majors) => return taken,
            _ => {}
        }
        if rules.culture {
            Some(Culture)
        } else if rules.science && rules.score && majors >= CRUSADE_MAJORS {
            Some(Science)
        } else {
            Self::opening_beside_religion(g, majors)
                .or_else(|| Self::may_found(g, pid, majors).then_some(Religion))
        }
    }

    /// The races that pay one seat, for the last computer seat first. A game that
    /// starts with its World Congress open is decided there, so a third seat keeps
    /// an opponent from having the Congress to itself. A lone computer seat among
    /// people takes the race its table is most often won by. The bigger the bonus
    /// and the smaller the table, the sooner Culture ends it: before the Congress
    /// can, among three from Emperor (order 5) up and among four from Immortal (6)
    /// up.
    pub(super) fn scarce_races(g: &Game, majors: usize) -> &'static [VictoryTarget] {
        use VictoryTarget::{Diplomacy, Religion};
        if g.world_era >= MEDIEVAL {
            &[Diplomacy, Religion, Diplomacy]
        } else if majors <= CRUSADE_MAJORS
            && g.victory_conditions.culture
            && g.difficulty_spec().order >= majors + 2
        {
            &[Religion]
        } else if majors <= CRUSADE_MAJORS {
            &[Religion, Diplomacy]
        } else {
            &[Diplomacy, Religion]
        }
    }

    /// On a live Civilization VI board the other seats are the host's own
    /// players and split nothing with us, so take the race that wins most
    /// often for one seat: Science where it lands first among five or more
    /// ([`Self::science_lands_first`]) or ten would have to be converted, else
    /// Religion. A seat that can found none takes Science with Diplomacy closed
    /// as well, and what the lobby favours otherwise. So does a seat among five
    /// or more on level terms with Diplomacy open.
    fn opening_among_strangers(
        &self,
        g: &Game,
        pid: usize,
        majors: usize,
    ) -> Option<VictoryTarget> {
        use VictoryTarget::{Culture, Religion, Science};
        let rules = &g.victory_conditions;
        if majors > CRUSADE_MAJORS && self.science_lands_first(g, pid, majors) {
            return Some(Science);
        }
        // On a large table (8+ majors) with Diplomatic Victory closed, converting
        // 8-10 civilizations is a low-odds crusade compared with racing Science
        // (or Culture).
        if self.plays_planning_rules() && majors >= 8 && !rules.diplomatic {
            if rules.science {
                return Some(Science);
            }
            if rules.culture {
                return Some(Culture);
            }
        }
        if (majors <= CRUSADE_MAJORS || self.crusade_among_strangers(g, pid, majors))
            && Self::may_found(g, pid, majors)
        {
            return Some(Religion);
        }
        if self.strangers_leave_religion_for_science(g, pid, majors) {
            return Some(Science);
        }
        Self::opening_beside_religion(g, majors)
    }

    /// Whether a live seat that founds no religion plays for Science: with
    /// Diplomacy closed, among four or more.
    fn strangers_leave_religion_for_science(&self, g: &Game, pid: usize, majors: usize) -> bool {
        let rules = &g.victory_conditions;
        rules.science && !rules.diplomatic && self.crusade_among_strangers(g, pid, majors)
    }

    /// A live board of four or more civilizations where Religion is the race to
    /// take. A Religion seat stays in it while a rival holds to its own faith: the
    /// host's players seldom take a convert back. On level terms with Diplomacy
    /// open every race wins nearly every game, so nothing changes there.
    fn crusade_among_strangers(&self, g: &Game, pid: usize, majors: usize) -> bool {
        majors >= CRUSADE_MAJORS
            && !(Self::on_level_terms(g) && g.victory_conditions.diplomatic)
            && self.plays_as_a_live_seat(g, pid)
    }

    /// Whether Science is this seat's best race among the host's players: they
    /// have a difficulty bonus, it has one big enough to land first, and
    /// Diplomacy is closed. An idle conquest leaves for it early too
    /// (`stalled_conquest_takes_science.rs`).
    pub(super) fn science_lands_first(&self, g: &Game, pid: usize, majors: usize) -> bool {
        g.victory_conditions.science
            && !g.victory_conditions.diplomatic
            && !Self::on_level_terms(g)
            && self.crusade_among_strangers(g, pid, majors)
            && Self::launches_on_its_own_bonus(g, pid)
    }

    /// Whether this seat has a bonus of its own big enough to land first. Without
    /// one our space race lands around turn 205 at every difficulty and theirs
    /// sooner the higher it is, at a median turn 188 at Deity. With Emperor's,
    /// ours lands around turn 150 and theirs around 165 to 180; with King's the
    /// two races won alike. The live board says which it was given
    /// (`apply_cheat_levels`).
    fn launches_on_its_own_bonus(g: &Game, pid: usize) -> bool {
        g.seat_cheat_level(pid)
            .is_some_and(|level| level >= LAUNCH_BONUS_LEVEL)
    }

    /// Whether this seat can enter the Prophet race.
    pub(super) fn may_found(g: &Game, pid: usize, majors: usize) -> bool {
        let us = &g.players[pid];
        if !g.victory_conditions.religious {
            return false;
        }
        if us.religion.is_some() || us.prophet_pending {
            return true;
        }
        // Only risk a contested founding when we can switch out if the last
        // Prophet goes elsewhere, or when nothing else wins the game anyway.
        // The model has a civilization but no separate
        // leader identity for Kongo, so do not presume its leader can found
        // without evidence of our own Prophet.
        (Self::race_after_religion(g, majors).is_some() || Self::only_religion_wins(g, pid))
            && !g.seats_mvemba(pid)
            && !Self::religion_race_lost(g, pid)
    }

    /// No major plays with a difficulty bonus.
    pub(super) fn on_level_terms(g: &Game) -> bool {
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

    /// A seat that chose Religion for itself, or an assigned one whose table
    /// allows it ([`Self::assigned_crusade_may_end`]), leaves it when no
    /// religion of its own can be founded any more. One that chose it, or that
    /// was assigned it among up to three, also leaves when a rival it has met
    /// holds to a faith of its own while nobody has taken ours. Read from a
    /// fifth of the speed's clock (turn 50 Online), when a rival set on the
    /// same race has founded, to two fifths, after which there is no time to
    /// change plans.
    ///
    /// In 4-player games with Diplomacy closed a Religion seat that met no
    /// such rival by turn 60 went on to win 18 of 29, one that did 1 of 13.
    fn leave_a_contested_religion(&mut self, g: &Game, pid: usize) {
        let for_the_congress = Self::duel_crusade_takes_the_congress(g, pid);
        let may_end = for_the_congress || Self::assigned_crusade_may_end(g, pid);
        if self.victory_target != Some(VictoryTarget::Religion)
            || !(self.chose_its_lane || may_end && !self.keeps_its_assignment)
        {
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
                Some(majors) if self.strangers_leave_religion_for_science(g, pid, majors) => {
                    Some(VictoryTarget::Science)
                }
                Some(majors) => Self::race_after_religion(g, majors),
                None => Self::team_lane_beside_the_founder(g, pid),
            }
        } else {
            self.religion_race_lost_since = None;
            // A team's founder stays: its faith is what holds the other side's.
            // So does the one computer seat on Religion beside a person.
            let Some(majors) = majors.filter(|_| !self.table_has_one_faith) else {
                return;
            };
            // Among four or more an assigned seat with a religion plays it out:
            // see `assigned_crusade_may_end`.
            if !(self.chose_its_lane || for_the_congress || majors == 3)
                || self.crusade_among_strangers(g, pid, majors)
                || !(normal / 5..=2 * normal / 5).contains(&g.turn)
                || !Self::religion_is_contested(g, pid)
            {
                return;
            }
            Self::race_beside_a_crusade(g, majors)
        };
        let lane = if for_the_congress {
            Some(VictoryTarget::Diplomacy)
        } else {
            lane
        };
        let Some(lane) = lane else {
            return;
        };
        think!(self.journal(), Strategy, Strategy,
            "Leaving the Religion race for {}", lane.as_str();
            "adaptive-early-victory: {} of {} religions founded, and a rival holds to its own", g.religions_founded(), g.max_religions());
        self.retarget(lane);
    }

    /// Whether a seat assigned Religion may leave a race it has lost, with no
    /// religion of its own left to found: for Culture, on level terms, without
    /// teams and among three civilizations or more. Six-player seats at Prince
    /// that founded no religion won 76 of 397 with this and 11 of 118 without.
    /// Among three a merely contested race is left too: 63 of 120 against 50 of
    /// 107. Until 2026-12-25 so it was among more. That took seven in ten seats
    /// with a religion out of the race, and they won 2045 of 10868 against 746 of
    /// 3648: `docs/VICTORY_GENES.md`, section 12. A live Civilization VI seat
    /// keeps its assignment.
    fn assigned_crusade_may_end(g: &Game, pid: usize) -> bool {
        g.victory_conditions.culture
            && Self::on_level_terms(g)
            && Self::rivals_without_teams(g, pid).is_some_and(|rivals| rivals >= 2)
            && !super::battle_planner::mirrored_board(g, pid)
    }

    /// Whether a Religion seat in a duel may leave a lost or contested race for
    /// Diplomacy: on level terms with that victory open, off a live board. At
    /// Prince 100 of 151 won with this, 34 of 119 when they stayed and 51 of 132 when
    /// they left for Culture. At Immortal none of the three won more.
    fn duel_crusade_takes_the_congress(g: &Game, pid: usize) -> bool {
        Self::rivals_without_teams(g, pid) == Some(1)
            && Self::on_level_terms(g)
            && Self::congress_decides_a_duel(g, pid)
            && !super::battle_planner::mirrored_board(g, pid)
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
            .filter(|p| p.id != pid && p.alive && p.is_major())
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
