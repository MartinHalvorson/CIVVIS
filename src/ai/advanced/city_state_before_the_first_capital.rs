//! `city-state-before-the-first-capital`: a Domination seat's early conquest
//! opening takes one nearby city-state as a stepping stone before, and
//! without spending, the opening on a rival capital.
//!
//! ## Why
//!
//! Deity domination has never won. At turn 50 the live Macedon seat has about
//! a quarter of a Deity rival's production and trades units at 0.45 kills per
//! loss, so `first-capital-before-the-walls` rarely even names a capital. What
//! the seat can beat early is a city-state. Over 110 retained live Deity games
//! on the live setup (Online, six players, Small Continents), a city-state
//! stood within twelve tiles of our capital in about 90% of them (nearest:
//! median 8 tiles, min 6). The nearest at turn 30: defence 24, Ancient Walls
//! (100, never more before about turn 70), population 4-5, about four
//! Warriors and no ranged strike; at turn 50 defence 35, population 6. A
//! suzerain sat on it in 14% of games at turn 30, 36% at 40, 62% at 50 and 83%
//! at 60. Nothing opened that war: the opening's scan skips minors, and the
//! armed `domination-ignores-city-states` keeps the mid-game campaign off
//! them (this gene leaves that alone).
//!
//! ## What the gene does
//!
//! Only on a seat assigned the Domination lane, only with
//! `early-conquest-opening` on, and only through that opening's machinery
//! (reservation, breaker reservation, rally, assembly, bill preview,
//! declaration, pinned campaign):
//!
//! 1. **The target** ([`AdvancedAi::city_state_stone_scan`]): a real
//!    city-state (not the Free Cities, not a barbarian) we have met, whose
//!    city centre we have charted, within [`STONE_REACH_TILES`] of our
//!    capital, walled to at most [`STONE_WALL_CEILING`], with no suzerain at
//!    all (a suzerain is handed the Protectorate War casus belli), one we may
//!    legally declare on, and whose visible field does not outclass our army
//!    (`outclassed_siege::field_outclasses`, the `city-state-harvest` test).
//!    Nearest first, then the lightest visible garrison. Tried only when the
//!    rival-capital scan names nothing, so a capital in hand comes first.
//! 2. **The clock**: named from the turn we hold [`STONE_CITIES`] cities
//!    (the capital trains the first Settler before anything is reserved)
//!    until standard turn [`STONE_NAMING_DEADLINE`] (50 on Online), never
//!    while a major is at war with us and never while `city-state-harvest`
//!    holds a name. A named stone's commit clock is at least that naming
//!    deadline plus the shipped approach grace, and while its force is still
//!    being raised (a body or the breaker missing) or walking to the rally,
//!    the clock does not release it at all before standard turn
//!    [`STONE_HOLD_DEADLINE`] (60 on Online), unless a major is at war with
//!    us ([`AdvancedAi::city_state_stone_commit_hold`]). Every other exit is
//!    unchanged, and a progress line is journalled every few turns.
//! 3. **The force**: [`STONE_MELEE`] melee bodies and [`STONE_RANGED`]
//!    shooters on top of each city's guard (the `first-capital-before-the-walls`
//!    guard rule), plus the shipped breaker reservation's Battering Ram
//!    against the walls, claimed ahead of the bodies once Masonry is known
//!    ([`AdvancedAi::city_state_stone_breaker_lead`]). The reservation trains
//!    whatever melee body scores best now (a Warrior, a Spearman, the unique
//!    line once it is in); the bill preview and the kill-time preview
//!    ([`AdvancedAi::city_state_stone_kill_time`]: the blows the melee bodies
//!    at the rally land before the centre kills them, against its health,
//!    walls and healing), not a unit list, decide readiness. From turn one, while a stone can still be named, research
//!    takes Masonry and then the technology of this civilization's own unique
//!    melee line when it out-fights a Warrior (read from `unique_to`/
//!    `replaces`: Macedon's Hypaspist, Iron Working) as a forced goal
//!    ([`AdvancedAi::city_state_stone_research_goal`]), behind only the
//!    capital-walls and opening-Archery emergencies; the `tech_value` credit
//!    (`conquest_research_value`) alone moved Masonry about ten points.
//!    The declaration waits for a standing breaker (the armed
//!    `opening-yields-to-walls` would otherwise stand the war down on its
//!    first turn). The shipped builder already opens a revealed strategic
//!    deposit (Iron) in our borders before any other tile
//!    (`BasicAi::unopened_strategic_source`), so nothing is added for it.
//! 4. **The declaration**: the shipped surprise war through `raid_opening`,
//!    with the shipped vetoes (bill preview, legality, `one-war-at-a-time`,
//!    treasury), never while a major is at war with us, and without
//!    production parity (a city-state has no handicap economy).
//! 5. **After**: the captured city is kept (never razed or liberated) and the
//!    opening closes WITHOUT closing the game's capital opening, so
//!    `first-capital-before-the-walls` names its target afterwards. Every
//!    other release is the shipped one; no second city-state is tried.
//! 6. While the war runs, [`AdvancedAi::apply_city_state_stone_to_strategy`]
//!    points the plan at the city and lifts a Recovery that has no threatened
//!    city and no major war (the `city-state-harvest` lesson: a small war read
//!    a power gap to an unfought major as "at war and losing ground").
//!
//! Live mirror city ids and minor seats are not stable from one frame to the
//! next, so the stone is keyed by its tile and its civilization and re-read
//! every turn ([`AdvancedAi::city_state_stone_maintain`]). The bridge spares
//! the stone from its envoy-reclaim peace (`civvis_orders`), and our own
//! envoys skip it while it stands.
//!
//! Inert with the flag off, without `early-conquest-opening`, and on any other
//! lane: every entry point returns before reading the board.

use super::early_conquest::{ConquestOpening, CONQUEST_ASSEMBLY_RADIUS};
use super::first_capital_before_the_walls::FIRST_CAPITAL_WALL_CEILING;
use super::outclassed_siege::field_outclasses;
use super::AdvancedAi;
use crate::game::{Action, ActionFamilies, Game};
use crate::name::Name;
use crate::think;
use crate::Pos;
use std::collections::BTreeSet;

/// How far from our capital the city-state's city may stand, in the wrapped
/// world distance the opening measures in. In 90% of the 110 live Deity games
/// a city-state stood this close.
pub(crate) const STONE_REACH_TILES: i32 = 12;

/// The most wall HP the city-state may hold: Ancient Walls. The nearest
/// city-state read 100 at turns 30-60 in every census game; a fifth had 200
/// by turn 70.
pub(crate) const STONE_WALL_CEILING: i32 = FIRST_CAPITAL_WALL_CEILING;

/// The last standard turn a stepping stone can be named: 50 on Online. A
/// suzerain sat on the nearest city-state in 62% of live games by turn 50.
pub(crate) const STONE_NAMING_DEADLINE: u32 = 75;

/// The cities the empire holds before a stone is named and the capital's
/// production reserved: the capital's first Settler is never deferred.
pub(crate) const STONE_CITIES: usize = 2;

/// Shooters in the reserved force. One: a shot at a walled centre lands
/// little, and the melee bodies are what open and take it.
pub(crate) const STONE_RANGED: usize = 1;

/// Melee bodies in the reserved force: they strike the walls beside the Ram
/// and take the centre against about four Warriors. Five, not three: over
/// the 47 live Deity games of 2026-11-11 the seat held a median four melee
/// bodies at turn 40 and no Hypaspist before turn 50 (first one at a median
/// turn 60, none by turn 80 in 24), so Warriors carry the strike. A Warrior
/// (20) against a centre of 25 deals about 25 a blow and takes about 37, so
/// it lands three blows: three Warriors deal about 220 against 100 of walls,
/// 200 of health and the centre's healing. The CI replay of the live
/// Auckland board (#5076: four Warriors, three Archers, the Ram beside the
/// walls in 10 of 10) opened the walls in 8 strikes and took the city in 1.
pub(crate) const STONE_MELEE: usize = 5;

/// The most melee bodies the force grows to when the city asks for more than
/// [`STONE_MELEE`] ([`AdvancedAi::city_state_stone_bodies_needed`]). Over 150
/// live Deity games of 2026-11-11 the nearest city-state's centre read a
/// median 24 at turn 30 and 27 at turn 40, behind Ancient walls in every
/// game by turn 30: a Warrior lands three blows of about 23 on it, so the
/// 360 of walls, health and healing take six, not five. A centre past about
/// 32 asks for more Warriors than eight, and the kill-time hold keeps that
/// war undeclared.
pub(crate) const STONE_MELEE_MAX: usize = 8;

/// Bodies reserved beyond the ones the kill-time arithmetic asks for: the
/// preview prices the centre's own blows only, and the city-state's field
/// units (a median military of 123 at turn 30) and its ranged strike cost
/// the strike a body it does not count.
pub(crate) const STONE_SPARE_BODIES: usize = 1;

/// What a garrisoned soldier's strength gains in a city-state's capital
/// behind one wall level (+3 each, `game/city.rs`). Live Deity Gran Colombia
/// `civvis-20261111T202441Z` sized its force for Singapore at a centre of
/// about 27 at turn 30 and declared at 40; with Singapore's Swordsman inside
/// the centre read 42 at the assault and a Warrior's blow took 14 from the
/// walls. Six declarations on city-states in the 19 games after the strike's
/// fixes took none of them.
pub(crate) const STONE_GARRISON_BONUS: f64 = 6.0;

/// A land unit's full health.
const STONE_BODY_HEALTH: f64 = 100.0;

/// The most blows the kill-time preview counts for one melee body.
pub(crate) const STONE_STRIKE_TURNS: u32 = 4;

/// Turns of the centre's healing the kill-time preview charges.
pub(crate) const STONE_HEAL_TURNS: i32 = 3;

/// What a City Center heals a turn.
pub(crate) const STONE_CITY_HEAL: i32 = 20;

/// What keeping the captured stone is worth in the disposition ranking: it
/// outranks razing or liberating it under any strategy.
pub(crate) const STONE_KEEP_VALUE: f64 = 100_000.0;

/// The last standard turn the commit clock holds a stone whose force is
/// still being raised or walking to the rally: 60 on Online. Before it the
/// stone's own clock is its naming deadline ([`STONE_NAMING_DEADLINE`], 50
/// on Online) plus the shipped approach grace. Live Deity
/// civvis-20261111T061116Z named Hong Kong at turn 15 and released it at 40,
/// "the commit deadline passed before the force ever assembled", with its
/// Battering Ram reserved on turn 35 and three of five bodies pulled onto a
/// barbarian camp and the second city's defence; no suzerain ever came.
pub(crate) const STONE_HOLD_DEADLINE: u32 = 90;

/// The farthest a city buying the stone's Ram may stand from its rally: the
/// reach `breaker-bought-for-the-siege` buys within (`BREAKER_PURCHASE_REACH`).
pub(crate) const STONE_BREAKER_PURCHASE_REACH: i32 = 12;

/// The city-state city the opening stands on, keyed the way a live frame can
/// re-read it: its tile and its civilization.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct CityStateStone {
    /// The city's tile.
    pub(crate) pos: Pos,
    /// The city-state's civilization.
    pub(crate) civ: String,
    /// Whether a frame has read the war the opening declared.
    pub(crate) seen_at_war: bool,
    /// Whether the commit clock holds the stone this turn: its force is still
    /// being raised or walking, before [`STONE_HOLD_DEADLINE`] and with no
    /// major at war with us.
    pub(crate) held: bool,
    /// The melee bodies the force reserves: [`STONE_MELEE`] when named, and
    /// up to [`STONE_MELEE_MAX`] once the city's defence asks for more.
    pub(crate) melee: usize,
}

/// What one scan of the board found: the stone to name, or the nearest met
/// city-state and why it is not one.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct StoneScan {
    /// `(distance, garrison, city, city-state)` of the best stone.
    pub(crate) best: Option<(i32, i64, u32, usize)>,
    /// `(distance, city, reason)` of the nearest refused city.
    pub(crate) refused: Option<(i32, u32, &'static str)>,
    /// City-states we have met.
    pub(crate) met: usize,
}

impl AdvancedAi {
    /// A major civilization at war with us.
    fn city_state_stone_major_war(g: &Game, pid: usize) -> bool {
        g.players.iter().any(|player| {
            player.id != pid
                && player.alive
                && !player.is_minor
                && !player.is_barbarian
                && !player.is_free_city
                && g.is_at_war(pid, player.id)
        })
    }

    /// Breakers of ours standing on the board (not queued).
    fn city_state_stone_breakers_standing(g: &Game, pid: usize) -> usize {
        g.units
            .values()
            .filter(|unit| {
                unit.owner == pid && matches!(unit.kind.as_str(), "battering_ram" | "siege_tower")
            })
            .count()
    }

    fn city_state_stone_count(g: &mut Game, pid: usize, key: &str) {
        *g.players[pid]
            .counters
            .entry(format!("city_state_stone:{key}"))
            .or_insert(0) += 1;
    }

    /// ⭐ The scan: every met city-state's city, checked in the order the
    /// reasons are journalled.
    pub(crate) fn city_state_stone_scan(&self, g: &Game, pid: usize, home: Pos) -> StoneScan {
        let declarable: BTreeSet<usize> = g
            .legal_actions_within(pid, ActionFamilies::DIPLOMACY)
            .into_iter()
            .filter_map(|action| match action {
                Action::DeclareWar { player } => Some(player),
                _ => None,
            })
            .collect();
        let visible = self.battlefront_visibility(g, pid);
        let mut scan = StoneScan::default();
        for minor in g.players.iter().filter(|player| {
            player.id != pid
                && player.alive
                && player.is_minor
                && !player.is_barbarian
                && !player.is_free_city
                && g.has_met(pid, player.id)
        }) {
            scan.met += 1;
            let m = minor.id;
            for city in g.player_city_ids(m) {
                let pos = g.cities[&city].pos;
                let distance = g.wdist(home, pos);
                let refusal = if !g.players[pid].explored.contains(&pos) {
                    Some("its city is not charted")
                } else if distance > STONE_REACH_TILES {
                    Some("too far: past the 12 tiles a stepping stone reaches")
                } else if g.city_max_wall_hp(&g.cities[&city]) > STONE_WALL_CEILING {
                    Some("walled past Ancient Walls")
                } else if g.suzerain_of(m) == Some(pid) {
                    Some("we are its suzerain")
                } else if g.suzerain_of(m).is_some() {
                    Some("it has a suzerain")
                } else if !self.campaign_target_legal(g, pid, m) || !declarable.contains(&m) {
                    Some("we may not declare on it")
                } else if field_outclasses(g, pid, m, pos) {
                    Some("its field outclasses our army")
                } else {
                    None
                };
                match refusal {
                    Some(why) => {
                        if scan
                            .refused
                            .is_none_or(|(held, held_city, _)| (distance, city) < (held, held_city))
                        {
                            scan.refused = Some((distance, city, why));
                        }
                    }
                    None => {
                        let garrison =
                            Self::conquest_visible_garrison(g, pid, city, &visible) as i64;
                        let rank = (distance, garrison, city, m);
                        if scan.best.is_none_or(|held| rank < held) {
                            scan.best = Some(rank);
                        }
                    }
                }
            }
        }
        scan
    }

    /// Journal, once every few turns, why no stone is named.
    fn city_state_stone_note(&mut self, g: &Game, scan: &StoneScan, why: Option<&str>) {
        let note_due = self.city_state_stone_noted.is_none_or(|noted| {
            g.turn
                >= noted
                    + g.standard_duration(super::early_conquest::CONQUEST_FEASIBILITY_NOTE_TURNS)
        });
        if !note_due {
            return;
        }
        self.city_state_stone_noted = Some(g.turn);
        if let Some(why) = why {
            think!(self.journal(), Military, Strategy,
                   "City-state before the first capital: none named";
                   "{why}");
            return;
        }
        match scan.refused {
            _ if scan.met == 0 => {
                think!(self.journal(), Military, Strategy,
                       "City-state before the first capital: none named";
                       "no city-state is met");
            }
            None => {
                think!(self.journal(), Military, Strategy,
                       "City-state before the first capital: none named";
                       "no city of the {} met city-state(s) is on the board", scan.met);
            }
            Some((distance, city, why)) => {
                let walls = g.city_max_wall_hp(&g.cities[&city]);
                think!(self.journal(), Military, Strategy,
                       "City-state before the first capital: not {}", g.cities[&city].name;
                       "{} tiles from our capital, walls {}: {why}", distance, walls);
            }
        }
    }

    /// The stone's centre as it will fight: its strength as last seen, or
    /// the strongest soldier of the city-state on the board with what a
    /// garrison gains in a walled capital ([`STONE_GARRISON_BONUS`]),
    /// whichever is more. At peace a centre reads its owner's best unit less
    /// ten; when the war opens that unit walks in and the centre reads the
    /// unit itself (`game/city.rs`).
    pub(crate) fn city_state_stone_centre(g: &Game, city: &crate::game::City) -> f64 {
        let garrison = g
            .units
            .values()
            .filter(|unit| unit.owner == city.owner)
            .map(|unit| &g.rules.units[unit.kind])
            .filter(|spec| spec.class == "military")
            .map(|spec| spec.strength + STONE_GARRISON_BONUS)
            .fold(0.0, f64::max);
        g.city_strength(city.id).max(garrison)
    }

    /// The melee bodies the strike on the stone needs, with what one of them
    /// lands before it falls and what the centre takes: the kill-time
    /// arithmetic of [`Self::city_state_stone_kill_time`] for full-health
    /// bodies of the force's weakest melee kind (a Warrior while it has
    /// none), against the centre as it reads today behind at least Ancient
    /// walls (every live city-state had raised them by turn 30), plus
    /// [`STONE_SPARE_BODIES`]. `None` for a vanished city.
    pub(crate) fn city_state_stone_bodies_needed(
        g: &Game,
        opening: &ConquestOpening,
    ) -> Option<(usize, f64, f64)> {
        let city = g.cities.get(&opening.city)?;
        let defence = Self::city_state_stone_centre(g, city);
        let fielded = opening
            .force
            .iter()
            .filter_map(|uid| g.units.get(uid))
            .filter(|unit| Self::conquest_melee_body(&g.rules.units[unit.kind]))
            .map(|unit| g.unit_strength(unit, false))
            .min_by(f64::total_cmp);
        let attack = fielded.or_else(|| g.rules.units.get("warrior").map(|spec| spec.strength))?;
        let dealt = crate::game::expected_damage(attack, defence);
        let taken = crate::game::expected_damage(defence, attack);
        let lands = (STONE_BODY_HEALTH / taken)
            .ceil()
            .min(f64::from(STONE_STRIKE_TURNS));
        let each = dealt * lands;
        let needed = f64::from(city.hp.max(0))
            + f64::from(city.wall_hp.max(STONE_WALL_CEILING))
            + f64::from(STONE_CITY_HEAL * STONE_HEAL_TURNS);
        let bodies = (needed / each).floor() as usize + 1 + STONE_SPARE_BODIES;
        Some((bodies, each, needed))
    }

    /// Grow the reserved melee bodies to what the city asks for, between
    /// [`STONE_MELEE`] and [`STONE_MELEE_MAX`]. It only grows: a force is
    /// not stood down for a centre that lost a point. A grown force is no
    /// longer assembled, so the commit clock holds the stone while the new
    /// body is trained and walks. Before the declaration only.
    fn city_state_stone_sizes_the_force(&mut self, g: &Game, opening: &ConquestOpening) {
        let Some((bodies, each, needed)) = Self::city_state_stone_bodies_needed(g, opening) else {
            return;
        };
        let want = bodies.clamp(STONE_MELEE, STONE_MELEE_MAX);
        if want <= STONE_MELEE {
            return;
        }
        let name = g
            .cities
            .get(&opening.city)
            .map(|city| city.name.clone())
            .unwrap_or_default();
        think!(self.journal(), Military, Strategy,
               "City-state before the first capital: the force for {} grows to {} melee bodies",
               name, want;
               "one lands about {each:.0} before it falls, against {needed:.0} of \
                health, walls and healing, and {bodies} would finish it with one to spare");
    }

    /// Whether the stone's force is still coming: a reserved body is still
    /// missing, the walls stand and no breaker of ours does yet (reserved,
    /// queued, being trained or waiting on Masonry), or a named body is not
    /// yet at the rally.
    fn city_state_stone_in_progress(
        &self,
        g: &Game,
        pid: usize,
        opening: &ConquestOpening,
    ) -> bool {
        let counts = self.counts(g, pid);
        let (ranged, melee) = self.first_capital_shortfall(g, pid, &counts);
        let walled = g
            .cities
            .get(&opening.city)
            .is_some_and(|city| g.city_max_wall_hp(city) > 0);
        let breaker_coming = walled && Self::city_state_stone_breakers_standing(g, pid) == 0;
        let walking = opening.force.iter().any(|uid| {
            g.units.get(uid).is_some_and(|unit| {
                g.wdist(unit.pos, opening.rally) > super::early_conquest::CONQUEST_ASSEMBLY_RADIUS
            })
        });
        ranged + melee > 0 || breaker_coming || walking
    }

    /// The breaker's state, for the progress line.
    fn city_state_stone_breaker_state(g: &Game, pid: usize, opening: &ConquestOpening) -> String {
        let walled = g
            .cities
            .get(&opening.city)
            .is_some_and(|city| g.city_max_wall_hp(city) > 0);
        if !walled {
            return "not needed".to_string();
        }
        if let Some(ram) = g.units.values().find(|unit| {
            unit.owner == pid && matches!(unit.kind.as_str(), "battering_ram" | "siege_tower")
        }) {
            return format!(
                "standing {} from the rally",
                g.wdist(ram.pos, opening.rally)
            );
        }
        if Self::conquest_breakers_held(g, pid) > 0 {
            return "in training".to_string();
        }
        let masonry = g
            .rules
            .units
            .get("battering_ram")
            .and_then(|ram| ram.tech)
            .is_none_or(|tech| g.players[pid].techs.contains(&tech));
        if masonry {
            "not yet queued".to_string()
        } else {
            "waiting on Masonry".to_string()
        }
    }

    /// Journal, once every few turns before the war, where the stone's force
    /// stands: bodies at the rally, the board rows holding the rest, the
    /// breaker and the bill.
    fn city_state_stone_progress_note(
        &mut self,
        g: &Game,
        pid: usize,
        opening: &ConquestOpening,
        held: bool,
    ) {
        let note_due = self.city_state_stone_noted.is_none_or(|noted| {
            g.turn
                >= noted
                    + g.standard_duration(super::early_conquest::CONQUEST_FEASIBILITY_NOTE_TURNS)
        });
        if !note_due || !self.journal().wants(crate::reasoning::Level::Strategy) {
            return;
        }
        self.city_state_stone_noted = Some(g.turn);
        let Some(city) = g.cities.get(&opening.city) else {
            return;
        };
        let reserved = self.conquest_force_size();
        let up = opening
            .force
            .iter()
            .filter_map(|uid| g.units.get(uid))
            .filter(|unit| {
                g.wdist(unit.pos, opening.rally) <= super::early_conquest::CONQUEST_ASSEMBLY_RADIUS
            })
            .count();
        // The board rows holding the named bodies that are not at the rally.
        let board = self.objective_board();
        let mut elsewhere: std::collections::BTreeMap<String, usize> =
            std::collections::BTreeMap::new();
        for uid in &opening.force {
            let near = g.units.get(uid).is_some_and(|unit| {
                g.wdist(unit.pos, opening.rally) <= super::early_conquest::CONQUEST_ASSEMBLY_RADIUS
            });
            if near {
                continue;
            }
            let row = board
                .forces
                .iter()
                .find(|force| force.units.contains(uid))
                .and_then(|force| {
                    board
                        .rows
                        .iter()
                        .find(|row| row.key == force.objective_key)
                        .map(|row| format!("{:?}", row.kind))
                })
                .unwrap_or_else(|| "walking".to_string());
            *elsewhere.entry(row).or_insert(0) += 1;
        }
        let elsewhere = if elsewhere.is_empty() {
            "none elsewhere".to_string()
        } else {
            elsewhere
                .iter()
                .map(|(row, n)| format!("{row} {n}"))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let bill = "not priced (no body named)".to_string();
        let clock = if held {
            format!(
                "the clock holds it to turn {} at most",
                g.standard_duration(STONE_HOLD_DEADLINE)
            )
        } else {
            format!(
                "the clock runs to turn {}",
                self.conquest_commit_due(g, opening)
            )
        };
        think!(self.journal(), Military, Strategy,
               "City-state before the first capital: {} of {} bodies at the rally for {}",
               up, reserved, city.name;
               "{} named, away: {elsewhere}; breaker {}; bill {bill}; {clock}",
               opening.force.len(), Self::city_state_stone_breaker_state(g, pid, opening);
               opening.rally);
    }

    /// The kill-time preview of the stone's strike: the melee bodies of the
    /// force within the assembly radius of the rally, the blows they would
    /// land on the centre before it kills them (each body's mean blow, the
    /// engine's `expected_damage`, times the blows it survives to land, at
    /// most [`STONE_STRIKE_TURNS`]), and what the centre takes to fall: its
    /// health, its walls and [`STONE_HEAL_TURNS`] turns of healing. `None`
    /// for a vanished city. The bill preview prices strength against
    /// strength and read three Warriors as enough (live
    /// civvis-20261111T072641Z declared at "86 strength"); this prices the
    /// blows.
    pub(crate) fn city_state_stone_kill_time(
        g: &Game,
        opening: &ConquestOpening,
    ) -> Option<(usize, f64, f64)> {
        let city = g.cities.get(&opening.city)?;
        let defence = Self::city_state_stone_centre(g, city);
        let mut bodies = 0;
        let mut blows = 0.0;
        for unit in opening.force.iter().filter_map(|uid| g.units.get(uid)) {
            if g.wdist(unit.pos, opening.rally) > CONQUEST_ASSEMBLY_RADIUS
                || !Self::conquest_melee_body(&g.rules.units[unit.kind])
            {
                continue;
            }
            let attack = crate::game::effective_strength(g.unit_strength(unit, false), unit.hp);
            let dealt = crate::game::expected_damage(attack, defence);
            let taken = crate::game::expected_damage(defence, attack);
            let lands = (f64::from(unit.hp.max(1)) / taken)
                .ceil()
                .min(f64::from(STONE_STRIKE_TURNS));
            bodies += 1;
            blows += dealt * lands;
        }
        let needed = f64::from(city.hp.max(0))
            + f64::from(city.wall_hp.max(0))
            + f64::from(STONE_CITY_HEAL * STONE_HEAL_TURNS);
        Some((bodies, blows, needed))
    }

    /// The technologies the stone's force wants: the breaker's (Masonry) and
    /// the technology of this civilization's own unique melee line when that
    /// unit out-fights a Warrior (Macedon's Hypaspist: Iron Working). Read
    /// from the rules' `unique_to`/`replaces`, cheapest unique first.
    pub(crate) fn city_state_stone_research_goals(g: &Game, pid: usize) -> Vec<Name> {
        let mut goals: Vec<Name> = g
            .rules
            .units
            .get("battering_ram")
            .and_then(|ram| ram.tech)
            .into_iter()
            .collect();
        let civ = &g.players[pid].civ;
        let warrior = g
            .rules
            .units
            .get("warrior")
            .map_or(20.0, |spec| spec.strength);
        let unique = g
            .rules
            .units
            .values()
            .filter(|spec| {
                spec.buildable
                    && spec.unique_to.as_ref() == Some(civ)
                    && spec.replaces.is_some()
                    && spec.promotion_class == "melee"
                    && Self::conquest_melee_body(spec)
                    && spec.strength > warrior
            })
            .filter_map(|spec| spec.tech.map(|tech| (spec.cost, tech)))
            .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))
            .map(|(_, tech)| tech);
        goals.extend(unique);
        goals.retain(|tech| !g.players[pid].techs.contains(tech));
        goals
    }
}

#[cfg(test)]
mod tests;
