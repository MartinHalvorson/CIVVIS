//! `stalled-conquest-takes-science`: a Domination-target seat that holds no
//! rival's original capital by [`STALLED_CONQUEST_STANDARD`] plays Science.
//!
//! A Domination victory needs every rival capital. Live King, 11-01/02
//! (random-leader 6p Continents, the culture / religious / domination roll):
//! - Domination seats won 0 of 13 decided games and lost 8 to Science and 5
//!   to Culture, at a median tech gap of −5 at t150.
//! - Religion seats won 6 of 20, every one by Science, at a median gap of −6:
//!   `religion-lane-hands-over` retargets a seat that lost the Prophet race
//!   (closed near t47) to Science, so it plays the Science lane from then on.
//! - Of the 9 Domination seats with traces, 8 held no rival capital at t150
//!   and 9 held none at t100; the first capitals fell at t103, t172-211 or
//!   never, and none of those seats won.
//!
//! With the gene on, once the standard clock passes
//! [`STALLED_CONQUEST_STANDARD`] (live turn 119/120 at Online speed) **and**
//! `phase_specialization_active` has opened (aligning Emperor–Deity, where
//! `domination-specializes-earlier` does not apply and specialization opens at
//! halfway turn 125 instead of King's turn 100), if no city of ours is
//! a rival major's original capital, the seat retargets to Science (else
//! Culture) — except during a narrow [`STALLED_CONQUEST_SIEGE_GRACE_STANDARD`]
//! grace window (10 turns at Online speed) while our army is actively
//! besieging a rival major's original capital (damaged capital HP with a
//! melee taker within 2 tiles, damaged walls with besiegers in range, or an
//! active `Reduce`/`Take` siege train on that capital). A duel with only
//! Conquest and Score has an earlier decision:
//! after a quarter of a normal game, if we are at peace with no foothold
//! or military advantage, develop the empire for the score count. In
//! civvis-t12-20261215T174136Z the game ran all the way to that count.
//! The retarget is permanent. Off, nothing changes.
//!
//! **SiegeTheDay never leaves** (2027-01-01, `friendship_waits_for_the_war.rs`):
//! conquest is what that strategy is for. The seats below are those assigned
//! Domination by any other name.
//!
//! **Against several rivals a seat with nothing under way leaves early**
//! (2026-12-24, [`AdvancedAi::idle_conquest_leaves_early`]). At peace, and
//! holding no city a major founded, it goes from [`IDLE_CONQUEST_PERCENT`] of
//! the clock, turn 75 Online. On level terms it goes to Culture, which wins 20
//! turns before Science there, and so does every later hand-over: of six-player
//! seats at Prince 6 of 326 won under the old rule and 54 of 329 under this
//! one, and neither half of it does much alone. Above Prince it goes to
//! Science: at Immortal 11 of 441 won when they left at turn 125 and 50 of 477
//! at turn 75, and Culture did worse than that (16 of 216 against 25 of 209 in
//! the same games). `docs/VICTORY_GENES.md`, section 12, has the other tables.
//!
//! **With three to six players it goes to Diplomacy** where every victory is
//! open ([`AdvancedAi::a_race_given_up_goes_to_diplomacy`], 2026-12-27).
//!
//! **Among ten or more it goes to Science** on level terms too (2026-12-30,
//! [`AdvancedAi::the_space_race_decides`]).
//!
//! **A duel is left from turn 75 too**, where a better race than Science is open
//! ([`AdvancedAi::stalled_duel_lane`]).
//! In teams and on a live board nothing changes, nor for a bench seat told to
//! play as a filmed one (`gene_screen --assigned-lanes-stay`).
//!
//! **At a table of three a rival of the Workshop mod leaves early too**
//! (2026-12-29, [`AdvancedAi::conquest_among_several`]), if the other rival is a
//! CIVVIS one: to Culture on level terms and to Science above them. Never to
//! Diplomacy: there the mod casts the ballots, not this planner.
//!
//! **Alone among the host's players on a big bonus of its own it leaves early
//! too** (2026-12-29, [`AdvancedAi::science_lands_first`]). With Diplomacy closed
//! and Emperor's bonus or more, Science lands first there, and a conquest with
//! nothing taken by turn 75 only delays it. Six-player Deity seats dealt
//! Domination on Emperor's bonus, on the same 600 maps under the old rule and
//! this one: against RHAI 101 of 300 won and 115 do, against the Firaxis AI 245
//! and 260, eight turns sooner. On Deity's own bonus either wins at least 90 in
//! 100. Those that took a city by turn 75 stay on conquest.
//!
//! **Beside other CIVVIS rivals a conqueror far from the last capital leaves
//! too** (2026-12-29, [`AdvancedAi::conquest_is_spent`]). One capital taken used
//! to keep the seat on conquest to the end, with twelve to twenty-six cities and
//! four capitals to go.
//!
//! **On the live clock the air surge under way finishes** (2026-12-25). The
//! hand-over comes at turn 119, about when a conquest's first Bombers do, and
//! since #9919 a seat at peace that turns to Science drops its surge. In game
//! rhai5-ffa-20261224T213307Z, before that rule, seat 1 handed over at 119 with
//! its wing in production, opened its war at 122, held seven Persian cities by
//! 146 and won by Science at 178. Over 480 filmed-style
//! tables at Prince (540000000+ and 580000000+, 240 each) a Domination seat that
//! keeps that surge takes 1.18 cities against 1.03 (+0.15, 95% ±0.15, +0.15 in
//! each half); its side wins 409 against 406 (7 gained, 4 lost), and the seat's
//! own wins, cities lost and Science do not move. Only the surge appointed
//! before the hand-over is kept; one from a later campaign still ends. Off the
//! live clock this was not measured and nothing changes.

use super::*;

/// Standard turns after which a capital-less conquest hands over: live turn
/// 120 at the seat's Online speed.
pub(crate) const STALLED_CONQUEST_STANDARD: u32 = 180;

/// Standard turns past the handover clock that an active siege on a rival
/// major's original capital may hold before pivoting to Science (10 turns at
/// Online speed).
pub(crate) const STALLED_CONQUEST_SIEGE_GRACE_STANDARD: u32 = 15;

/// The share of the clock, turn 75 Online, from which a conquest with nothing
/// under way is left.
const IDLE_CONQUEST_PERCENT: u32 = 30;

/// The share of the clock, turn 100 Online, from which a conqueror counts the
/// capitals it still lacks, and how many are too many.
const SPENT_CONQUEST_PERCENT: u32 = 40;
const SPENT_CONQUEST_CAPITALS: usize = 3;

/// How many rivals a CIVVIS rival in a live game must have to leave a conquest
/// early: two, a table of three. With four players the person won more games,
/// with five and six it gained nothing or the person won more.
const LIVE_EARLY_RIVALS: usize = 2;

/// How many rivals a seat may have for a race given up to go to Diplomacy. A
/// duel has a rule of its own, and larger tables were not measured.
const CONGRESS_RIVALS: std::ops::RangeInclusive<usize> = 2..=5;

/// How many rivals make a table at which a race given up for Culture is lost.
const SPACE_RACE_RIVALS: usize = 9;

/// Minimum total living majors on a large handicapped No-Barbarians table
/// where an outgunned zero-capture Domination seat pivots early at turn 75.
const LARGE_TABLE_CONQUEST_PIVOT_PLAYERS: usize = 8;

/// Military power ratio below the strongest met rival at which an active
/// defensive war still allows an outgunned zero-capture Domination seat on a
/// large handicapped No-Barbarians board to pivot to Science at turn 75.
const LARGE_TABLE_CONQUEST_OUTGUNNED_RATIO: f64 = 0.65;

impl AdvancedAi {
    /// Whether this seat plays by the rules of a live Civilization VI seat. A
    /// live board does, and so does a bench seat told to play as one
    /// (`gene_screen --assigned-lanes-stay`).
    pub(super) fn plays_as_a_live_seat(&self, g: &Game, pid: usize) -> bool {
        self.keeps_its_assignment || super::battle_planner::mirrored_board(g, pid)
    }

    /// Whether this seat keeps the live game's hand-over: turn 119 and Science.
    pub(super) fn conquest_keeps_the_live_clock(&self, g: &Game, pid: usize) -> bool {
        self.plays_as_a_live_seat(g, pid)
    }

    /// A free-for-all against two rivals or more: the tables a conquest is left
    /// early at. In a live Civilization VI game only beside another CIVVIS rival
    /// and against [`LIVE_EARLY_RIVALS`], or alone among the host's players where
    /// Science lands first ([`Self::science_lands_first`]).
    fn conquest_among_several(&self, g: &Game, pid: usize) -> bool {
        Self::rivals_without_teams(g, pid).is_some_and(|rivals| {
            rivals > 1
                && if !self.conquest_keeps_the_live_clock(g, pid) {
                    true
                } else if self.table_seats.len() > 1 {
                    rivals == LIVE_EARLY_RIVALS
                } else {
                    self.science_lands_first(g, pid, rivals + 1)
                }
        })
    }

    /// Whether a conquest given up among [`CONGRESS_RIVALS`] goes to Diplomacy (a
    /// Science seat that trails did too until 2026-12-31, and now stays): on
    /// level terms with every victory open, off a live board. The World Congress
    /// is won first there since its leader outbids (#10525).
    ///
    /// With three players, on the same 300 maps at Prince, a Domination seat won
    /// 121 this way and 73 by Culture. In 1,000 games each with half of the
    /// Domination and Science seats going this way, those won 292 of 1,135 with
    /// six players against 154 of 1,138, and 231 of 751 with four against 171 of
    /// 759. Five were not played apart. It pays by how many others are on
    /// Diplomacy: with six players 50% against 13% where none is, 25% against 10%
    /// beside one, and nothing beside two or more. No seat can count them in time:
    /// with three players at turn 75, 28% of the rivals on Diplomacy show more
    /// Diplomatic points, and 7% of the others.
    pub(super) fn a_race_given_up_goes_to_diplomacy(&self, g: &Game, pid: usize) -> bool {
        let rules = &g.victory_conditions;
        rules.diplomatic
            && rules.religious
            && Self::on_level_terms(g)
            && Self::rivals_without_teams(g, pid)
                .is_some_and(|rivals| CONGRESS_RIVALS.contains(&rivals))
            && !self.conquest_keeps_the_live_clock(g, pid)
    }

    /// Whether a stalled conquest here goes to Culture rather than Science: on
    /// level terms only. Above them Science won more.
    fn stalled_conquest_plays_culture(&self, g: &Game, pid: usize) -> bool {
        g.victory_conditions.culture
            && Self::on_level_terms(g)
            && self.conquest_among_several(g, pid)
            && !Self::the_space_race_decides(g, pid)
    }

    /// Whether so many play that Culture is no race to change to while Science is
    /// open. Its leader has to out-draw the best of nine or more others, and has
    /// all of them to answer it. Both hand-overs to Culture were measured with
    /// three to eight players. At ten, Prince, every victory open, on the same 200
    /// maps with and without this:
    ///
    /// | Table | Seat | Won before | Now | z |
    /// |---|---|---:|---:|---:|
    /// | League | assigned Science | 12.8% | 21.0% | 3.3 |
    /// | League | assigned Domination | 2.4% | 10.0% | 4.0 |
    /// | Standard | MoonshotMaxxer | 6.9% | 19.3% | 5.1 |
    /// | Standard | SiegeTower | 0.0% | 11.5% | 6.3 |
    pub(super) fn the_space_race_decides(g: &Game, pid: usize) -> bool {
        g.victory_conditions.science
            && Self::on_level_terms(g)
            && Self::many_rivals_without_teams(g, pid)
    }

    /// Whether it is a free-for-all with as many rivals as that was measured with.
    pub(super) fn many_rivals_without_teams(g: &Game, pid: usize) -> bool {
        Self::rivals_without_teams(g, pid).is_some_and(|rivals| rivals >= SPACE_RACE_RIVALS)
    }

    /// Where a duel's stalled conquest goes. With Religion closed, Culture: it
    /// won 91 of 122 at Prince and 63 of 73 at Immortal, where the usual clock
    /// and Science won 12 of 105 and 20 of 78. With Religion open, Diplomacy on
    /// level terms: 73 of 97 against 33 of 94. `None` leaves the usual clock and
    /// lanes. No plan won more than those with Religion open against a bonus or
    /// with Diplomacy closed. A Science seat that trails in a duel takes it too
    /// (`science_leaves_for_culture.rs`).
    pub(super) fn stalled_duel_lane(&self, g: &Game, pid: usize) -> Option<VictoryTarget> {
        if Self::rivals_without_teams(g, pid) != Some(1)
            || self.conquest_keeps_the_live_clock(g, pid)
        {
            return None;
        }
        let rules = &g.victory_conditions;
        if !rules.religious {
            return rules.culture.then_some(VictoryTarget::Culture);
        }
        (Self::on_level_terms(g) && Self::congress_decides_a_duel(g, pid))
            .then_some(VictoryTarget::Diplomacy)
    }

    /// How many rivals a seat may have for a race given up to go to Diplomacy. A
    /// duel has a rule of its own, and larger tables were not measured.
    /// (Re-declared below for clarity in `a_race_given_up_goes_to_diplomacy`.)
    ///
    /// On an 8+ player No-Barbarians table against rivals with a difficulty
    /// bonus (e.g. Series 4/5 10p FFA), a Domination seat that reaches turn 75
    /// Online (`IDLE_CONQUEST_PERCENT`) with zero rival-founded cities, no
    /// active capital siege or Formal War denouncement, and either at peace or
    /// heavily outgunned (`< 65%` of the strongest met rival's public military
    /// power) pivots to Science instead of idling until turn 125.
    fn hopeless_large_table_conquest_leaves_early(&self, g: &Game, pid: usize) -> bool {
        if !self.large_no_barbarians_planning_game(g)
            || Self::on_level_terms(g)
            || self.forced_target_player.is_some()
            || !Self::rivals_without_teams(g, pid)
                .is_some_and(|rivals| rivals + 1 >= LARGE_TABLE_CONQUEST_PIVOT_PLAYERS)
            || 100 * g.turn < IDLE_CONQUEST_PERCENT * g.game_speed.turn_limit()
        {
            return false;
        }
        let major = |id: usize| id != pid && g.players.get(id).is_some_and(|p| p.is_major());
        if g.player_city_ids(pid)
            .iter()
            .any(|cid| major(g.cities[cid].original_owner))
        {
            return false;
        }
        if self.active_capital_siege(g, pid).is_some()
            || self.active_war_denouncement(g, pid).is_some()
        {
            return false;
        }
        if !g.at_war_with_a_major(pid) {
            return true;
        }
        let my_power = g.military_power(pid);
        let strongest_met = g
            .players
            .iter()
            .filter(|other| {
                other.id != pid
                    && other.alive
                    && other.is_major()
                    && !g.same_team(pid, other.id)
                    && g.has_met(pid, other.id)
            })
            .map(|other| g.military_power(other.id))
            .fold(0.0, f64::max);
        strongest_met > 0.0 && my_power < strongest_met * LARGE_TABLE_CONQUEST_OUTGUNNED_RATIO
    }

    /// Whether such a seat leaves conquest before the usual clock: it is at
    /// peace with every major and holds no city one of them founded.
    fn idle_conquest_leaves_early(&self, g: &Game, pid: usize) -> bool {
        let major = |id: usize| id != pid && g.players.get(id).is_some_and(|p| p.is_major());
        (self.conquest_among_several(g, pid) || self.stalled_duel_lane(g, pid).is_some())
            && self.forced_target_player.is_none()
            && 100 * g.turn >= IDLE_CONQUEST_PERCENT * g.game_speed.turn_limit()
            && !g.at_war_with_a_major(pid)
            && !g
                .player_city_ids(pid)
                .iter()
                .any(|cid| major(g.cities[cid].original_owner))
    }

    /// Whether any city of ours is a rival major's original capital. The
    /// engine keeps `is_capital` on a captured capital with its
    /// `original_owner` (the Domination check in `Game::transfer_city` reads
    /// capitals the same way).
    pub(super) fn holds_a_rival_capital(g: &Game, pid: usize) -> bool {
        Self::rival_capitals_held(g, pid) > 0
    }

    fn rival_capitals_held(g: &Game, pid: usize) -> usize {
        g.player_city_ids(pid)
            .into_iter()
            .filter(|cid| {
                let city = &g.cities[cid];
                city.is_capital
                    && city.original_owner != pid
                    && g.players
                        .get(city.original_owner)
                        .is_some_and(|owner| owner.is_major())
            })
            .count()
    }

    /// Whether a conqueror is better off with another victory: it plays in
    /// Civilization VI beside other CIVVIS rivals, has taken a capital, and at
    /// turn 100 of an Online game still lacks three or more. Those games end
    /// around turn 130 and no such seat came near the last capital.
    fn conquest_is_spent(&self, g: &Game, pid: usize) -> bool {
        let Some(rivals) = Self::rivals_without_teams(g, pid) else {
            return false;
        };
        if self.table_seats.len() < 2
            || !self.conquest_keeps_the_live_clock(g, pid)
            || self.forced_target_player.is_some()
            || 100 * g.turn < SPENT_CONQUEST_PERCENT * g.game_speed.turn_limit()
        {
            return false;
        }
        let held = Self::rival_capitals_held(g, pid);
        held > 0 && rivals >= held + SPENT_CONQUEST_CAPITALS
    }

    /// The lane a stalled conquest takes: a duel's own
    /// ([`Self::stalled_duel_lane`]), Diplomacy with three to six players
    /// ([`Self::a_race_given_up_goes_to_diplomacy`]), Culture where that wins most
    /// ([`Self::stalled_conquest_plays_culture`]), then Science, then Culture.
    pub(super) fn stalled_conquest_lane(&self, g: &Game, pid: usize) -> Option<VictoryTarget> {
        if let Some(lane) = self.stalled_duel_lane(g, pid) {
            return Some(lane);
        }
        if self.a_race_given_up_goes_to_diplomacy(g, pid) {
            return Some(VictoryTarget::Diplomacy);
        }
        if self.stalled_conquest_plays_culture(g, pid) {
            return Some(VictoryTarget::Culture);
        }
        [VictoryTarget::Science, VictoryTarget::Culture]
            .into_iter()
            .find(|lane| g.victory_conditions.is_enabled(lane.as_str()))
    }

    /// Give conquest its opening. Decide while investment can still pay
    /// back, without abandoning an ongoing assault or a winning buildup.
    fn stalled_duel_can_score(&self, g: &Game, pid: usize) -> bool {
        let v = &g.victory_conditions;
        if !(v.domination && v.score)
            || v.science
            || v.culture
            || v.religious
            || v.diplomatic
            || self.forced_target_player.is_some()
            || g.is_arena()
        {
            return false;
        }
        let normal = g.game_speed.turn_limit();
        if !(normal / 4..=normal / 3).contains(&g.turn)
            || g.turn_limit().is_none_or(|end| end < 4 * normal / 5)
            || !super::duel_lead_keeps_the_offensive::two_major_world(g, pid)
            || !Self::holds_our_capital(g, pid)
            || g.player_city_ids(pid)
                .iter()
                .any(|cid| g.cities[cid].original_owner != pid)
        {
            return false;
        }
        g.players.iter().any(|other| {
            let id = other.id;
            id != pid && other.is_major()
                && !g.same_team(pid, id)
                && !g.is_at_war(pid, id)
                // No contact means no target. Never inspect the strength of
                // an unmet rival. Once met, keep a lead for the campaign.
                && (!g.has_met(pid, id) || (other.alive && g.military_power(pid) <= g.military_power(id)))
        })
    }

    /// The earliest turn on which the non-duel handover clock is eligible to
    /// fire (the later of [`STALLED_CONQUEST_STANDARD`] and the turn
    /// `phase_specialization_active` opens for a Domination seat).
    pub(super) fn stalled_conquest_handover_turn(&self, g: &Game) -> u32 {
        let base = g.standard_duration(STALLED_CONQUEST_STANDARD);
        if !self.plays_planning_rules() || g.max_turns == 0 {
            return base;
        }
        let clock = g.max_turns.min(g.game_speed.turn_limit());
        let spec_turn = if self.domination_specializes_earlier
            && g.difficulty_spec().order <= DOMINATION_SPECIALIZATION_MAX_ORDER
        {
            (clock * DOMINATION_SPECIALIZATION_PERCENT).div_ceil(100)
        } else {
            clock.div_ceil(2)
        };
        base.max(spec_turn)
    }

    /// Whether our army is actively besieging a rival major's original capital
    /// right now: visible, at war, and either (a) the capital has taken city
    /// HP damage with a friendly melee taker within 2 tiles (imminent
    /// capture), (b) its walls are damaged with at least two healthy combat
    /// units within 3 tiles including a wall-breaker/shooter in range or an
    /// adjacent melee attacker, or (c) our siege train is actively in
    /// `Reduce` or `Take` on that capital with besiegers present.
    pub(super) fn active_capital_siege(&self, g: &Game, pid: usize) -> Option<u32> {
        let visible = g.player_vision_frame(pid);
        g.cities.values().find_map(|city| {
            if city.owner == pid
                || !city.is_capital
                || city.original_owner == pid
                || !g.is_at_war(pid, city.owner)
                || !g
                    .players
                    .get(city.original_owner)
                    .is_some_and(|owner| owner.is_major())
                || !g.sees(&visible, city.pos)
            {
                return None;
            }
            let mut close_combat = 0usize;
            let mut adjacent_melee = 0usize;
            let mut taker_within_2 = 0usize;
            let mut siege_or_ranged_in_range = 0usize;
            let mut has_adjacent_ram_or_tower = false;

            for unit in g.units.values() {
                if unit.owner != pid || unit.hp < 25 {
                    continue;
                }
                let dist = g.wdist(unit.pos, city.pos);
                if matches!(unit.kind.as_str(), "battering_ram" | "siege_tower") && dist <= 1 {
                    has_adjacent_ram_or_tower = true;
                    continue;
                }
                let spec = &g.rules.units[unit.kind];
                if spec.class != "military" {
                    continue;
                }
                let is_air = spec.domain.as_deref() == Some("air");
                if !is_air && dist <= 3 {
                    close_combat += 1;
                }
                if spec.is_melee_capable() {
                    if dist <= 2 {
                        taker_within_2 += 1;
                    }
                    if dist <= 1 {
                        adjacent_melee += 1;
                    }
                }
                if spec.has_ranged_attack() {
                    let reach = spec.range.max(2);
                    if dist <= reach && (spec.siege || !is_air) {
                        siege_or_ranged_in_range += 1;
                    }
                }
            }

            let imminent_capture = city.hp < 200 && taker_within_2 >= 1;
            let wall_max = g.city_max_wall_hp(city);
            let breaching_walls = wall_max > 0
                && city.wall_hp < wall_max
                && close_combat >= 2
                && (siege_or_ranged_in_range >= 1
                    || adjacent_melee >= 1
                    || (has_adjacent_ram_or_tower && taker_within_2 >= 1));
            let active_train = self.sieges.get(&city.id).is_some_and(|siege| {
                matches!(
                    siege.stage,
                    super::siege_train::SiegeStage::Reduce | super::siege_train::SiegeStage::Take
                ) && g.turn.saturating_sub(siege.assessed) <= 1
            }) && (close_combat >= 2 || siege_or_ranged_in_range >= 1);

            (imminent_capture || breaching_walls || active_train).then_some(city.id)
        })
    }

    /// Whether a Domination seat at peace has just denounced a clearly weaker,
    /// reachable rival major to open a Formal War (inside the 5-turn Formal
    /// War waiting period). Holding Domination through the existing bounded
    /// handover grace stops `stalled-conquest-takes-science` from aborting a
    /// war two turns after the seat denounced its target.
    pub(super) fn active_war_denouncement(&self, g: &Game, pid: usize) -> Option<usize> {
        if !self.plays_planning_rules() || g.at_war_with_a_major(pid) {
            return None;
        }
        let my_power = g.military_power(pid);
        if my_power < 100.0 {
            return None;
        }
        g.players
            .iter()
            .filter(|rival| {
                rival.id != pid
                    && rival.alive
                    && rival.is_major()
                    && !g.same_team(pid, rival.id)
                    && !g.is_at_war(pid, rival.id)
                    && g.denounced_active(pid, rival.id)
                    && g.players[pid]
                        .denounced_since
                        .get(&rival.id)
                        .is_some_and(|&since| g.turn.saturating_sub(since) <= 6)
                    && my_power >= g.military_power(rival.id) * 1.5
                    && g.player_city_ids(rival.id)
                        .into_iter()
                        .any(|cid| Self::city_within_declaration_range(g, pid, g.cities[&cid].pos))
            })
            .map(|rival| rival.id)
            .min()
    }

    /// See the module. Runs once a turn, before the turn reads its target.
    pub(super) fn hand_over_a_stalled_conquest(&mut self, g: &Game, pid: usize) {
        if self.conquers_for_points()
            || self.conquers_to_the_end
            || !self.stalled_conquest_takes_science
            || self.victory_target != Some(VictoryTarget::Domination)
            || self.on_a_neighbour_campaign()
        {
            return;
        }
        if self.stalled_duel_can_score(g, pid) {
            think!(self.journal(), Strategy, Strategy,
                   "Playing the quiet duel for Score";
                   "stalled-conquest-takes-science: no captured city or known military lead by turn {}, score counts on turn {}",
                   g.turn, g.max_turns);
            self.retarget(VictoryTarget::Score);
            return;
        }
        let spent = self.conquest_is_spent(g, pid);
        if !spent
            && !self.idle_conquest_leaves_early(g, pid)
            && !self.hopeless_large_table_conquest_leaves_early(g, pid)
            && (g.turn < g.standard_duration(STALLED_CONQUEST_STANDARD)
                || !self.phase_specialization_active(g)
                || Self::holds_a_rival_capital(g, pid))
        {
            return;
        }
        let grace_until = self
            .stalled_conquest_handover_turn(g)
            .saturating_add(g.standard_duration(STALLED_CONQUEST_SIEGE_GRACE_STANDARD));
        if g.turn < grace_until {
            if let Some(capital) = self.active_capital_siege(g, pid) {
                think!(self.journal(), Strategy, Strategy,
                       "Holding Domination through active capital siege on {}",
                       g.cities[&capital].name;
                       "stalled-conquest-takes-science: turn {} within active-siege grace (until turn {})",
                       g.turn, grace_until);
                return;
            }
            if let Some(rival) = self.active_war_denouncement(g, pid) {
                think!(self.journal(), Strategy, Strategy,
                       "Holding Domination through live denouncement on {}",
                       g.players[rival].civ;
                       "stalled-conquest-takes-science: turn {} within Formal War opening grace (until turn {})",
                       g.turn, grace_until);
                return;
            }
        }
        let Some(lane) = self.stalled_conquest_lane(g, pid) else {
            return;
        };
        think!(self.journal(), Strategy, Strategy,
               "Handing the Domination lane to {}", lane.as_str();
               "stalled-conquest-takes-science: turn {} and {} rival capital(s) ours; a Domination victory needs every one",
               g.turn, Self::rival_capitals_held(g, pid));
        self.conquest_surge_appointed = self
            .air_surge_plan
            .as_ref()
            .filter(|_| self.conquest_keeps_the_live_clock(g, pid))
            .map(|surge| surge.appointed_turn);
        self.retarget(lane);
    }
}

#[cfg(test)]
mod tests;
